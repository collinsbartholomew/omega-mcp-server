//! Rust port of `omega/internal/mcp/sanitize.go`.
//!
//! This module provides sanitization middleware that:
//! - Strips C0 control bytes (keeping tab, newline, carriage return) from tool output
//! - Caps output to a configurable character limit
//! - Marks truncation so clients know output is partial

use omega_settings::json::{self, Json};

/// DefaultToolOutputCap is the per-result text budget (characters). It matches
/// the value that proved out in practice for agent sessions: generous enough
/// for a real result, small enough that a session stays cheap.
pub const DEFAULT_TOOL_OUTPUT_CAP: usize = 30_000;

/// SanitizeText strips C0 control bytes (keeping tab, newline and carriage
/// return) and caps the result, marking a truncation so the client knows the
/// output is partial rather than ending mid-token.
pub fn sanitize_text(text: &str, cap: usize) -> String {
    let effective_cap = if cap == 0 {
        DEFAULT_TOOL_OUTPUT_CAP
    } else {
        cap
    };
    let clean = strip_controls(text);

    if clean.chars().count() <= effective_cap {
        return clean;
    }

    let truncated: String = clean.chars().take(effective_cap).collect();
    format!(
        "{}\n...[output truncated at {} characters]",
        truncated, effective_cap
    )
}

/// sanitize_value walks a tool result payload and strips control bytes from
/// every string it contains, leaving structure and numbers untouched.
///
/// The structured payload is cleaned before the text is re-encoded from it, so
/// a control byte cannot survive as a `\u00xx` escape in the text a client
/// reads.
pub fn sanitize_value(value: Json) -> Json {
    match value {
        Json::String(text) => Json::String(strip_controls(&text)),
        Json::Array(items) => Json::Array(items.into_iter().map(sanitize_value).collect()),
        Json::Object(entries) => Json::Object(
            entries
                .into_iter()
                .map(|(key, inner)| (strip_controls(&key), sanitize_value(inner)))
                .collect(),
        ),
        other => other,
    }
}

/// strip_controls removes C0 control bytes from text, preserving tab, newline
/// and carriage return. All other control bytes (0x00-0x1F except \t\n\r and 0x7F)
/// are removed.
pub fn strip_controls(text: &str) -> String {
    // Fast path: check if any controls exist first
    if !text.chars().any(is_control) {
        return text.to_string();
    }

    let mut result = String::with_capacity(text.len());
    for r in text.chars() {
        if !is_control(r) {
            result.push(r);
        }
    }
    result
}

/// is_control returns true for C0 control characters that should be stripped.
/// Tab (0x09), newline (0x0A), and carriage return (0x0D) are preserved.
#[inline]
pub fn is_control(r: char) -> bool {
    match r {
        '\t' | '\n' | '\r' => false,
        '\u{0000}'..='\u{001F}' => true, // C0 controls except \t\n\r
        '\u{007F}' => true,              // DEL character
        _ => false,
    }
}

/// The sending middleware every outgoing tool result passes through.
///
/// This is the port of the Go server's `SanitizeSending`: a single place that
/// owns the two things a client must never receive raw — control bytes inside
/// the payload, and a result too large for the session — so a handler cannot
/// opt out of them by constructing its own envelope.
///
/// The middleware works in two steps, in this order:
/// 1. the structured payload is cleaned in place ([`sanitize_value`]), so a
///    control byte cannot survive as a `\u00xx` escape once the payload is
///    re-encoded as text;
/// 2. the re-encoded text is capped ([`sanitize_text`]), and a truncation is
///    marked so the client knows the output is partial.
#[derive(Clone, Copy, Debug)]
pub struct SanitizeSending {
    cap: usize,
}

impl SanitizeSending {
    /// A middleware that caps tool-output text at `cap` characters. A
    /// non-positive cap falls back to [`DEFAULT_TOOL_OUTPUT_CAP`].
    pub fn new(cap: usize) -> Self {
        Self {
            cap: if cap == 0 {
                DEFAULT_TOOL_OUTPUT_CAP
            } else {
                cap
            },
        }
    }

    /// The effective per-result text budget, in characters.
    pub fn cap(&self) -> usize {
        self.cap
    }

    /// Cap and control-strip a free-standing piece of text (an error message,
    /// a progress note) the way the middleware treats every string it emits.
    pub fn sanitize_text(&self, text: &str) -> String {
        sanitize_text(text, self.cap)
    }

    /// Strip control bytes from every string in the payload, keys included,
    /// leaving the structure and the non-string leaves untouched.
    pub fn sanitize_value(&self, value: Json) -> Json {
        sanitize_value(value)
    }

    /// The full middleware for a successful tool call: sanitise the structured
    /// payload, re-encode it as text through the cap, and build the MCP result
    /// envelope (`content` + `structuredContent` + `isError: false`).
    pub fn tool_result(&self, value: Json) -> Json {
        let cleaned = sanitize_value(value);
        let text = sanitize_text(&json::marshal_compact(&cleaned), self.cap);
        json::object(vec![
            (
                "content".to_string(),
                Json::Array(vec![json::object(vec![
                    ("type".to_string(), Json::String("text".to_string())),
                    ("text".to_string(), Json::String(text)),
                ])]),
            ),
            ("structuredContent".to_string(), cleaned),
            ("isError".to_string(), Json::Bool(false)),
        ])
    }

    /// The full middleware for a failed tool call: the reason is
    /// control-stripped and capped, and the failure travels in the result
    /// (`isError: true`), never as a silent success or a raw JSON-RPC error.
    pub fn tool_error(&self, message: &str) -> Json {
        json::object(vec![
            (
                "content".to_string(),
                Json::Array(vec![json::object(vec![
                    ("type".to_string(), Json::String("text".to_string())),
                    (
                        "text".to_string(),
                        Json::String(self.sanitize_text(message)),
                    ),
                ])]),
            ),
            ("isError".to_string(), Json::Bool(true)),
        ])
    }
}

impl Default for SanitizeSending {
    fn default() -> Self {
        Self::new(DEFAULT_TOOL_OUTPUT_CAP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_text_preserves_whitespace() {
        let result = sanitize_text("keep\ttabs\nand\rnewlines", 0);
        assert_eq!(result, "keep\ttabs\nand\rnewlines");
    }

    #[test]
    fn test_sanitize_text_strips_control_bytes() {
        // 0x7F (DEL) and 0x08 (backspace) are control characters
        let result = sanitize_text("ab\u{7F}c", 0);
        assert_eq!(result, "abc");
    }

    #[test]
    fn test_sanitize_text_caps_output() {
        let input = "x".repeat(500);
        let result = sanitize_text(&input, 100);

        // Should have exactly 100 x's before truncation marker
        assert!(result.starts_with(&"x".repeat(100)));
        assert!(result.contains("truncated"));
    }

    #[test]
    fn test_strip_controls_removes_all_controls() {
        // Test various control characters
        assert_eq!(strip_controls(""), "");
        assert_eq!(strip_controls("normal text"), "normal text");
        assert_eq!(strip_controls("a\u{00}b"), "ab"); // NUL
        assert_eq!(strip_controls("a\u{01}b"), "ab"); // SOH
        assert_eq!(strip_controls("a\u{7F}b"), "ab"); // DEL
        assert_eq!(strip_controls("a\u{08}b"), "ab"); // BS
    }

    #[test]
    fn test_is_control() {
        // Preserved whitespace
        assert!(!is_control('\t'));
        assert!(!is_control('\n'));
        assert!(!is_control('\r'));

        // Control characters that should be stripped
        assert!(is_control('\u{0000}')); // NUL
        assert!(is_control('\u{0001}')); // SOH
        assert!(is_control('\u{001F}')); // US
        assert!(is_control('\u{007F}')); // DEL

        // Normal characters
        assert!(!is_control('a'));
        assert!(!is_control(' '));
        assert!(!is_control('!'));
    }

    #[test]
    fn test_sanitize_text_uses_default_cap_when_zero() {
        let input = "test";
        let result = sanitize_text(input, 0);
        assert_eq!(result, input);
    }

    #[test]
    fn test_sanitize_text_exact_cap() {
        let input = "x".repeat(100);
        let result = sanitize_text(&input, 100);
        // Exactly at cap, no truncation marker
        assert_eq!(result, input);
    }

    #[test]
    fn test_strip_controls_preserves_newlines_tabs_cr() {
        let input = "line1\nline2\rtab\there";
        assert_eq!(strip_controls(input), input);
    }

    #[test]
    fn test_strip_controls_multibyte() {
        // Multibyte UTF-8 characters should be preserved
        let input = "héllo wörld 🎉";
        assert_eq!(strip_controls(input), input);
    }

    /// Go: `TestSanitizeValueWalksPayloads` in
    /// `internal/mcp/sanitize_test.go` — the payload's strings are cleaned
    /// in place while the structure and numbers stay untouched, and the
    /// re-encoded document carries no `\u00xx` escape.
    #[test]
    fn test_sanitize_value_walks_payloads() {
        use omega_settings::json;

        let payload = json::parse(
            br#"{"job":{"id":"abcd","labels":["a\u007fb",3,true,{"nested":"xy"}]},"count":2}"#,
        )
        .expect("payload parses");

        let cleaned = sanitize_value(payload);
        let Json::Object(entries) = cleaned else {
            panic!("cleaned payload is not an object")
        };
        let job = entries
            .iter()
            .find(|(key, _)| key == "job")
            .map(|(_, value)| value.clone())
            .expect("job entry");
        let job = match job {
            Json::Object(job) => job,
            other => panic!("job is not an object: {other:?}"),
        };
        let id = job
            .iter()
            .find(|(key, _)| key == "id")
            .map(|(_, value)| value)
            .expect("id entry");
        assert_eq!(id.as_str(), Some("abcd"));

        let labels = job
            .iter()
            .find(|(key, _)| key == "labels")
            .map(|(_, value)| value.clone())
            .expect("labels entry");
        let Json::Array(labels) = labels else {
            panic!("labels is not an array")
        };
        assert_eq!(labels[0].as_str(), Some("ab"));
        assert_eq!(labels[1].as_i64(), Some(3));
        assert_eq!(labels[2].as_bool(), Some(true));
        let nested = labels[3]
            .get("nested")
            .and_then(Json::as_str)
            .expect("nested entry");
        assert_eq!(nested, "xy");

        let count = entries
            .iter()
            .find(|(key, _)| key == "count")
            .map(|(_, value)| value)
            .expect("count entry");
        assert_eq!(count.as_i64(), Some(2));

        // The cleaned payload re-encodes without any \u00xx escape.
        let encoded = json::marshal_compact(&Json::Object(entries));
        assert!(
            !encoded.contains("\\u00"),
            "escapes survived the re-encode: {encoded}"
        );
    }

    #[test]
    fn test_sanitize_value_nested_structures_keep_shape() {
        use omega_settings::json;

        // Deeply nested mix of objects, arrays, numbers, bools, null and
        // strings with control bytes at every level.
        let payload = json::parse(
            br#"{"a":{"b":{"c":["x\u0007y",{"d":"e\u001b[0mf"},1,true,null]}},"s":"top\u0001level"}"#,
        )
        .expect("payload parses");
        let cleaned = sanitize_value(payload);

        // Shape is preserved: same keys, same nesting, same scalar types.
        let items = match cleaned
            .get("a")
            .and_then(|a| a.get("b"))
            .and_then(|b| b.get("c"))
        {
            Some(Json::Array(items)) => items.clone(),
            other => panic!("expected nested array, got {other:?}"),
        };
        assert_eq!(items[0], Json::String("xy".to_string()));
        assert_eq!(
            items[1],
            Json::Object(vec![("d".to_string(), Json::String("e[0mf".to_string()))])
        );
        assert_eq!(items[2], Json::Number("1".to_string()));
        assert_eq!(items[3], Json::Bool(true));
        assert_eq!(items[4], Json::Null);
        assert_eq!(cleaned.get("s").and_then(Json::as_str), Some("toplevel"));
    }

    #[test]
    fn test_sanitize_value_sanitizes_object_keys() {
        use omega_settings::json;

        let payload = json::parse(br#"{"ke\u0007y":"va\u0007lue"}"#).expect("payload parses");
        let cleaned = sanitize_value(payload);
        let Json::Object(entries) = cleaned else {
            panic!("expected an object")
        };
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].0, "key");
        assert_eq!(entries[0].1, Json::String("value".to_string()));
        // The re-encoded document carries no escape for the stripped byte.
        let encoded = json::marshal_compact(&Json::Object(entries));
        assert!(!encoded.contains("\\u00"), "escapes survived: {encoded}");
    }

    #[test]
    fn test_sanitize_value_empty_inputs() {
        use omega_settings::json;

        assert_eq!(sanitize_value(Json::Null), Json::Null);
        assert_eq!(sanitize_value(Json::Bool(true)), Json::Bool(true));
        assert_eq!(
            sanitize_value(Json::Number("42".to_string())),
            Json::Number("42".to_string())
        );
        assert_eq!(
            sanitize_value(Json::String(String::new())),
            Json::String(String::new())
        );
        assert_eq!(sanitize_value(Json::Array(vec![])), Json::Array(vec![]));
        assert_eq!(sanitize_value(Json::Object(vec![])), Json::Object(vec![]));
        // An empty object inside a nested structure keeps its place.
        let payload = json::parse(br#"{"outer":{"inner":{}},"list":[]}"#).expect("payload parses");
        let cleaned = sanitize_value(payload);
        assert_eq!(
            cleaned.get("outer").and_then(|o| o.get("inner")),
            Some(&Json::Object(vec![]))
        );
        assert_eq!(cleaned.get("list"), Some(&Json::Array(vec![])));
    }

    #[test]
    fn test_sanitize_text_empty_input() {
        assert_eq!(sanitize_text("", 0), "");
        assert_eq!(sanitize_text("", 10), "");
        assert_eq!(strip_controls(""), "");
    }

    #[test]
    fn test_truncation_marker_format_is_exact() {
        let input = "y".repeat(50);
        let result = sanitize_text(&input, 8);
        assert_eq!(
            result,
            format!("{}\n...[output truncated at 8 characters]", "y".repeat(8))
        );
        // The marker is exactly "\n...[output truncated at N characters]" —
        // clients split on it to know the output is partial.
        let marker = result.rsplit('\n').next().unwrap_or("");
        assert_eq!(marker, "...[output truncated at 8 characters]");
    }

    #[test]
    fn test_sanitize_text_only_truncates_after_stripping() {
        // Control bytes are stripped before the cap is applied, so the cap
        // counts visible characters, not bytes that were going to vanish.
        let input = format!("{}\u{0}\u{1}{}", "a".repeat(90), "b".repeat(20));
        let result = sanitize_text(&input, 100);
        let expected_prefix = "a".repeat(90) + &"b".repeat(10);
        assert!(result.starts_with(&expected_prefix), "{result}");
        assert!(result.ends_with("...[output truncated at 100 characters]"));
    }

    #[test]
    fn test_sanitize_sending_caps_and_strips() {
        let sending = SanitizeSending::new(4);
        let out = sending.sanitize_text("abcdefghij\u{1}");
        assert_eq!(out, "abcd\n...[output truncated at 4 characters]");
        // A zero cap selects the default, never an unbounded budget.
        assert_eq!(SanitizeSending::new(0).cap(), DEFAULT_TOOL_OUTPUT_CAP);
    }

    #[test]
    fn test_sanitize_sending_tool_result_envelope() {
        let sending = SanitizeSending::new(0);
        let value = json::parse(br#"{"note":"a\u0007b","n":7}"#).expect("payload parses");
        let envelope = sending.tool_result(value);
        assert_eq!(
            envelope.get("isError"),
            Some(&Json::Bool(false)),
            "success envelope"
        );
        let structured = envelope
            .get("structuredContent")
            .expect("structuredContent");
        assert_eq!(structured.get("note").and_then(Json::as_str), Some("ab"));
        assert_eq!(structured.get("n").and_then(Json::as_i64), Some(7));
        let content = match envelope.get("content") {
            Some(Json::Array(items)) => items,
            other => panic!("content is not an array: {other:?}"),
        };
        let text = content[0].get("text").and_then(Json::as_str).expect("text");
        assert!(text.contains("\"note\":\"ab\""), "text re-encoded: {text}");
        assert!(!text.contains('\\'), "no escapes needed: {text}");
    }

    #[test]
    fn test_sanitize_sending_tool_error_strips_and_reports() {
        let sending = SanitizeSending::new(0);
        let envelope = sending.tool_error("engine\u{7} unavailable");
        assert_eq!(
            envelope.get("isError"),
            Some(&Json::Bool(true)),
            "failure envelope"
        );
        let content = match envelope.get("content") {
            Some(Json::Array(items)) => items,
            other => panic!("content is not an array: {other:?}"),
        };
        let text = content[0].get("text").and_then(Json::as_str).expect("text");
        assert_eq!(text, "engine unavailable");
    }
}
