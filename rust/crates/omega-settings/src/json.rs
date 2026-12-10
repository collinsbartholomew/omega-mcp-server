//! Minimal JSON reader/writer used by the settings crate.
//!
//! Ported from `omega/internal/settings/settings.go` (`Duration`/`Size`
//! `UnmarshalJSON`/`MarshalJSON`) and `omega/internal/settings/load.go`,
//! `omega/internal/settings/overlay.go` (strict document decoding).
//!
//! The crate is dependency-free, `encoding/json` is not available, so this
//! module implements the subset the settings loader needs: a small
//! serde-free value model with an ordered object (Go's `encoding/json`
//! decodes an object into a map, and the loader only ever looks keys up by
//! name), strict unknown-field detection at the struct level (see
//! `json::decode`), duplicate-key last-wins, and an indenting writer that
//! reproduces `json.MarshalIndent(doc, "", "  ")` including Go's HTML-safe
//! string escaping.

use std::collections::BTreeMap;
use std::fmt;

/// A JSON value as produced by [`parse`].
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// A JSON number, kept as text so `i64`/`f64` spellings round-trip.
    Number(String),
    String(String),
    Array(Vec<Json>),
    /// A JSON object. Duplicate keys keep the last value, like Go's
    /// `encoding/json`.
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Looks a key up in an object value, like Go's `map[string]any` index.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Returns the object entries, or `None` when the value is not an object.
    pub fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Object(entries) => Some(entries),
            _ => None,
        }
    }

    /// Returns the string value, or `None` when the value is not a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }

    /// Returns the bool value, or `None` when the value is not a bool.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Returns the number value, or `None` when the value is not a number.
    pub fn as_number(&self) -> Option<&str> {
        match self {
            Json::Number(n) => Some(n),
            _ => None,
        }
    }

    /// Interprets the value as `f64`, which is what Go's `encoding/json`
    /// produces for `any` (`float64`).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(n) => n.parse::<f64>().ok(),
            _ => None,
        }
    }

    /// Interprets the value as `i64`.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Number(n) => n.parse::<i64>().ok(),
            _ => None,
        }
    }
}

/// An error produced while parsing JSON text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseError {}

/// Parses a JSON document, mirroring the accept/reject behaviour of
/// `encoding/json` for the shapes the settings files use.
///
/// The settings loader calls this with `DisallowUnknownFields`, which this
/// crate models at the struct level in [`decode`]; this function itself
/// rejects the syntax errors the Go decoder reports. A document that is not
/// valid JSON is an error, including trailing content after the first value
/// (Go's `json.Decoder.Decode` also fails on trailing garbage in this
/// position because `json.Unmarshal` is what the loader uses for the raw
/// map).
pub fn parse(data: &[u8]) -> Result<Json, ParseError> {
    let text = std::str::from_utf8(data)
        .map_err(|_| ParseError("invalid character in JSON text".to_string()))?;
    let mut parser = Parser {
        chars: text.as_bytes(),
        pos: 0,
    };
    parser.skip_ws();
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.chars.len() {
        return Err(parser.error("trailing data after JSON value"));
    }
    Ok(value)
}

struct Parser<'a> {
    chars: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn error(&self, message: &str) -> ParseError {
        ParseError(format!("invalid JSON at offset {}: {}", self.pos, message))
    }

    fn peek(&self) -> Option<u8> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek();
        if byte.is_some() {
            self.pos += 1;
        }
        byte
    }

    fn skip_ws(&mut self) {
        while let Some(byte) = self.peek() {
            match byte {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), ParseError> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(&format!("expected '{}'", byte as char)))
        }
    }

    fn literal(&mut self, word: &str) -> Result<(), ParseError> {
        if self.chars[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(())
        } else {
            Err(self.error(&format!("expected '{}'", word)))
        }
    }

    fn parse_value(&mut self) -> Result<Json, ParseError> {
        self.skip_ws();
        match self.peek() {
            Some(b'n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            Some(b't') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some(b'"') => Ok(Json::String(self.parse_string()?)),
            Some(b'[') => self.parse_array(),
            Some(b'{') => self.parse_object(),
            Some(byte) if byte == b'-' || byte.is_ascii_digit() => self.parse_number(),
            _ => Err(self.error("expected a JSON value")),
        }
    }

    fn parse_array(&mut self) -> Result<Json, ParseError> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            let value = self.parse_value()?;
            items.push(value);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b']') => break,
                _ => return Err(self.error("expected ',' or ']' in array")),
            }
        }
        Ok(Json::Array(items))
    }

    fn parse_object(&mut self) -> Result<Json, ParseError> {
        self.expect(b'{')?;
        let mut entries: Vec<(String, Json)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(self.error("expected an object key string"));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect(b':')?;
            let value = self.parse_value()?;
            // Go's encoding/json keeps the last value for a duplicate key.
            if let Some(slot) = entries.iter_mut().find(|(existing, _)| *existing == key) {
                slot.1 = value;
            } else {
                entries.push((key, value));
            }
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => break,
                _ => return Err(self.error("expected ',' or '}' in object")),
            }
        }
        Ok(Json::Object(entries))
    }

    fn parse_number(&mut self) -> Result<Json, ParseError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(byte) = self.peek() {
            match byte {
                b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-' => self.pos += 1,
                _ => break,
            }
        }
        let text = std::str::from_utf8(&self.chars[start..self.pos])
            .map_err(|_| self.error("invalid number"))?;
        if text.is_empty() {
            return Err(self.error("expected a number"));
        }
        Ok(Json::Number(text.to_string()))
    }

    /// Decodes the bytes into a string, replacing invalid UTF-8 with the
    /// Unicode replacement character the way Go's `encoding/json` does.
    fn decode_bytes(bytes: &[u8]) -> String {
        match std::str::from_utf8(bytes) {
            Ok(text) => text.to_string(),
            Err(_) => String::from_utf8_lossy(bytes).into_owned(),
        }
    }

    fn parse_string(&mut self) -> Result<String, ParseError> {
        self.expect(b'"')?;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let byte = match self.bump() {
                Some(byte) => byte,
                None => return Err(self.error("unterminated string")),
            };
            match byte {
                b'"' => return Ok(Self::decode_bytes(&out)),
                b'\\' => {
                    let escape = match self.bump() {
                        Some(byte) => byte,
                        None => return Err(self.error("unterminated escape")),
                    };
                    match escape {
                        b'"' => out.push(b'"'),
                        b'\\' => out.push(b'\\'),
                        b'/' => out.push(b'/'),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0C),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..0xDC00).contains(&code) {
                                // A high surrogate must be followed by its low
                                // half, exactly like encoding/json.
                                if self.peek() == Some(b'\\') {
                                    self.pos += 1;
                                    if self.bump() != Some(b'u') {
                                        return Err(self.error("expected a low surrogate"));
                                    }
                                    let low = self.parse_hex4()?;
                                    if !(0xDC00..0xE000).contains(&low) {
                                        return Err(self.error("invalid low surrogate"));
                                    }
                                    let combined = 0x10000
                                        + ((code as u32) - 0xD800) * 0x400
                                        + ((low as u32) - 0xDC00);
                                    let ch = char::from_u32(combined)
                                        .ok_or_else(|| self.error("invalid surrogate pair"))?;
                                    let mut buffer = [0u8; 4];
                                    out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                                } else {
                                    return Err(self.error("missing low surrogate"));
                                }
                            } else if (0xDC00..0xE000).contains(&code) {
                                return Err(self.error("unexpected low surrogate"));
                            } else {
                                let ch = char::from_u32(code as u32)
                                    .ok_or_else(|| self.error("invalid \\u escape"))?;
                                let mut buffer = [0u8; 4];
                                out.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
                            }
                        }
                        _ => return Err(self.error("invalid escape character")),
                    }
                }
                0x00..=0x1F => return Err(self.error("control character in string")),
                _ => {
                    // Multi-byte UTF-8 sequences pass through unchanged.
                    out.push(byte);
                    let extra = utf8_len(byte).saturating_sub(1);
                    for _ in 0..extra {
                        match self.bump() {
                            Some(next) => out.push(next),
                            None => return Err(self.error("unterminated string")),
                        }
                    }
                }
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, ParseError> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let digit = match self.bump() {
                Some(byte) => byte,
                None => return Err(self.error("unterminated \\u escape")),
            };
            let nibble = match digit {
                b'0'..=b'9' => digit - b'0',
                b'a'..=b'f' => digit - b'a' + 10,
                b'A'..=b'F' => digit - b'A' + 10,
                _ => return Err(self.error("invalid \\u escape")),
            };
            value = value * 16 + nibble as u16;
        }
        Ok(value)
    }
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

/// Writes a JSON value the way Go's `json.MarshalIndent(doc, "", "  ")`
/// does for a **struct**: field order is the declaration order, the
/// indentation is two spaces, and strings carry Go's HTML-safe escaping.
///
/// Go sorts the keys of a `map[string]any`; that case is
/// [`marshal_indent_sorted`].
pub fn marshal_indent(value: &Json) -> String {
    let mut out = String::new();
    write_indent(value, 0, &mut out, false);
    out
}

/// Writes a JSON value the way Go's `json.MarshalIndent` does for a
/// **`map[string]any`**: every object's keys are sorted, recursively.
pub fn marshal_indent_sorted(value: &Json) -> String {
    let mut out = String::new();
    write_indent(value, 0, &mut out, true);
    out
}

/// Writes a value without any indentation, the way `json.Marshal` does for
/// a compact document.
pub fn marshal_compact(value: &Json) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

fn write_value(value: &Json, out: &mut String) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(number) => out.push_str(number),
        Json::String(text) => write_string(text, out),
        Json::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        Json::Object(entries) => {
            out.push('{');
            for (index, (key, item)) in entries.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(item, out);
            }
            out.push('}');
        }
    }
}

fn write_indent(value: &Json, depth: usize, out: &mut String, sorted: bool) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(true) => out.push_str("true"),
        Json::Bool(false) => out.push_str("false"),
        Json::Number(number) => out.push_str(number),
        Json::String(text) => write_string(text, out),
        Json::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&"  ".repeat(depth + 1));
                write_indent(item, depth + 1, out, sorted);
            }
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
            out.push(']');
        }
        Json::Object(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            let mut ordered: Vec<&(String, Json)> = entries.iter().collect();
            if sorted {
                // Go sorts map keys when marshaling; the overlay writer
                // only ever marshals generic documents, so sorting here
                // reproduces the Go bytes.
                ordered.sort_by(|a, b| a.0.cmp(&b.0));
            }
            out.push_str("{\n");
            for (index, (key, item)) in ordered.iter().enumerate() {
                if index > 0 {
                    out.push_str(",\n");
                }
                out.push_str(&"  ".repeat(depth + 1));
                write_string(key, out);
                out.push_str(": ");
                write_indent(item, depth + 1, out, sorted);
            }
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
            out.push('}');
        }
    }
}

/// Writes a JSON string with Go's HTML-safe escaping (`<`, `>`, `&` become
/// `\u003c`, `\u003e`, `\u0026`), which is what `json.Marshal` emits by
/// default.
pub fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{0008}' => out.push_str("\\u0008"),
            '\u{000C}' => out.push_str("\\u000c"),
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Builds a JSON object from key/value pairs, replacing a repeated key's
/// value the way Go's `encoding/json` would.
pub fn object(entries: Vec<(String, Json)>) -> Json {
    let mut out: Vec<(String, Json)> = Vec::new();
    for (key, value) in entries {
        if let Some(slot) = out.iter_mut().find(|(existing, _)| *existing == key) {
            slot.1 = value;
        } else {
            out.push((key, value));
        }
    }
    Json::Object(out)
}

/// Builds a JSON object from an ordered iterator of key/value pairs.
pub fn object_from_iter<I, K, V>(entries: I) -> Json
where
    I: IntoIterator<Item = (K, V)>,
    K: Into<String>,
    V: Into<Json>,
{
    let mut collected = Vec::new();
    for (key, value) in entries {
        collected.push((key.into(), value.into()));
    }
    object(collected)
}

/// Converts a `BTreeMap` of strings into a JSON object with sorted keys.
pub fn object_from_map(map: &BTreeMap<String, String>) -> Json {
    Json::Object(
        map.iter()
            .map(|(k, v)| (k.clone(), Json::String(v.clone())))
            .collect(),
    )
}

/// Quotes a string the way Go's `strconv.Quote` does, which is what
/// `Duration.MarshalJSON` uses for its value.
pub fn quote(text: &str) -> String {
    let mut out = String::new();
    write_string(text, &mut out);
    out
}

/// Removes the surrounding quotes of a Go-quoted string literal, mirroring
/// `strconv.Unquote`'s success case. A value that is not a quoted literal
/// (a bare number, `null`, an object, ...) yields `None`.
pub fn unquote(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let quote_char = trimmed.chars().next()?;
    if quote_char != '"' && quote_char != '`' {
        return None;
    }
    let inner = &trimmed[1..trimmed.len().checked_sub(1)?];
    if !inner.contains(quote_char) {
        return Some(inner.to_string());
    }
    // A quoted literal carrying escapes (or an unterminated one) is not a
    // success for strconv.Unquote here; leave the caller to fail on it.
    None
}
