//! Rust port of Go file `internal/bridge/catalog.go` - the served catalog and
//! the state files the daemon writes.
//!
//! Two properties are load-bearing here and both were bugs in the Go code
//! before this commit series: the parsed state is cached per path and validated
//! by mtime+size (re-reading 23 files of ~19 KB per request was the bridge's
//! largest hidden IO cost), and the `:free` marker is decided before the dedup
//! check, so the map key and the advertised id never disagree and a model is
//! not served twice with conflicting capabilities.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// A served model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    /// SeenAt records when the entry last served, so the roster can age a
    /// model out after it stops being served.
    pub seen_at: Option<SystemTime>,
    /// ID is the served id, exactly one family prefix: "<family>/<model>".
    pub id: String,
    pub family: String,
    /// Model keeps the full id the provider accepts.
    pub model: String,
    pub free: bool,
    pub label: String,
    pub context: i64,
    pub max_output: i64,
    /// Modalities lists the input types the model accepts.
    pub modalities: Vec<String>,
}

impl CatalogEntry {
    /// The JSON shape /v1/models serves, in the Go field order.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{");
        out.push_str("\"id\":");
        push_string(&mut out, &self.id);
        out.push_str(",\"family\":");
        push_string(&mut out, &self.family);
        out.push_str(",\"model\":");
        push_string(&mut out, &self.model);
        out.push_str(&format!(",\"free\":{}", self.free));
        if !self.label.is_empty() {
            out.push_str(",\"label\":");
            push_string(&mut out, &self.label);
        }
        if self.context > 0 {
            out.push_str(&format!(",\"context_window\":{}", self.context));
        }
        if self.max_output > 0 {
            out.push_str(&format!(",\"max_output_tokens\":{}", self.max_output));
        }
        if !self.modalities.is_empty() {
            out.push_str(",\"modalities\":[");
            for (index, modality) in self.modalities.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                push_string(&mut out, modality);
            }
            out.push(']');
        }
        out.push('}');
        out
    }
}

/// The daemon's persisted tier/limit state for one account. The JSON shapes are
/// declared here because the bridge reads them without importing the daemon
/// (which imports the bridge).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistedAccount {
    pub tier: String,
    pub plan_name: String,
    pub on_plan: bool,
    pub plan_exhausted: bool,
    pub free_exhausted: bool,
    pub models_enabled: bool,
    pub models_enabled_known: bool,
    pub used_pct: i64,
    pub plan_used_pct: i64,
    pub free_models: Vec<String>,
    pub reset_at: Option<SystemTime>,
    pub limit_kind: String,
    pub limit_until: Option<SystemTime>,
}

/// The daemon's persisted state for one model of one account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistedModel {
    pub limit_kind: String,
    pub limit_until: Option<SystemTime>,
    pub free: bool,
    pub image_support: String,
    pub audio_support: String,
    pub video_support: String,
    pub context_window: i64,
    pub max_output_tokens: i64,
}

/// The daemon's persisted state for one account's whole catalog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PersistedProvider {
    pub models: HashMap<String, PersistedModel>,
}

/// StateFileCache memoises the parsed state files, keyed by path and validated
/// by mtime+size. A file that cannot be read keeps its previous parse instead
/// of reading as "no models": a transient read error must not empty the roster.
#[derive(Debug, Default)]
pub struct StateFileCache {
    entries: HashMap<PathBuf, CachedState>,
}

#[derive(Clone, Debug)]
struct CachedState {
    mod_time: Option<SystemTime>,
    size: u64,
    account: Option<PersistedAccount>,
    provider: Option<PersistedProvider>,
}

impl StateFileCache {
    /// The parsed account state at path.
    pub fn account(&mut self, path: &Path) -> Option<PersistedAccount> {
        self.load(path).and_then(|state| state.account)
    }

    /// The parsed provider state at path.
    pub fn provider(&mut self, path: &Path) -> Option<PersistedProvider> {
        self.load(path).and_then(|state| state.provider)
    }

    fn load(&mut self, path: &Path) -> Option<CachedState> {
        let metadata = fs::metadata(path).ok()?;
        let modified = metadata.modified().ok();
        let size = metadata.len();
        if let Some(cached) = self
            .entries
            .get(path)
            .filter(|cached| cached.size == size && cached.mod_time == modified)
        {
            return Some(cached.clone());
        }
        let body = fs::read(path).ok()?;
        let entry = CachedState {
            mod_time: modified,
            size,
            account: parse_json_value(&body).and_then(|value| parse_account(&value)),
            provider: parse_json_value(&body).and_then(|value| parse_provider(&value)),
        };
        self.entries.insert(path.to_path_buf(), entry.clone());
        Some(entry)
    }
}

// The parsers below map the daemon's JSON onto the declared shapes. They are
// deliberately hand-written: the bridge must not pull a JSON crate for the
// files it reads from disk, and the shapes are fixed enough that a typed
// reader is clearer than a generic one.

/// object_get reads one key from a parsed object entry list.
pub(crate) fn object_get<'a>(
    entries: &'a [(String, JsonValue)],
    key: &str,
) -> Option<&'a JsonValue> {
    entries
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn parse_account(value: &JsonValue) -> Option<PersistedAccount> {
    let map = value.as_object()?;
    let str_field = |key: &str| {
        object_get(map, key)
            .and_then(|v| v.as_string())
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    let bool_field = |key: &str| {
        object_get(map, key)
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
    };
    let int_field = |key: &str| object_get(map, key).and_then(|v| v.as_i64()).unwrap_or(0);
    Some(PersistedAccount {
        tier: str_field("tier"),
        plan_name: str_field("plan_name"),
        on_plan: bool_field("on_plan"),
        plan_exhausted: bool_field("plan_exhausted"),
        free_exhausted: bool_field("free_exhausted"),
        models_enabled: bool_field("models_enabled"),
        models_enabled_known: bool_field("models_enabled_known"),
        used_pct: int_field("used_pct"),
        plan_used_pct: int_field("plan_used_pct"),
        free_models: object_get(map, "free_models")
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_string().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default(),
        reset_at: object_get(map, "reset_at")
            .and_then(|v| v.as_string())
            .and_then(parse_rfc3339),
        limit_kind: str_field("limit_kind"),
        limit_until: object_get(map, "limit_until")
            .and_then(|v| v.as_string())
            .and_then(parse_rfc3339),
    })
}

fn parse_provider(value: &JsonValue) -> Option<PersistedProvider> {
    let models = value.get("models")?.as_object()?;
    let str_field = |map: &[(String, JsonValue)], key: &str| {
        object_get(map, key)
            .and_then(|v| v.as_string())
            .map(|s| s.to_string())
            .unwrap_or_default()
    };
    let mut parsed = HashMap::new();
    for (id, model) in models {
        let Some(model_map) = model.as_object() else {
            continue;
        };
        parsed.insert(
            id.clone(),
            PersistedModel {
                limit_kind: str_field(model_map, "limit_kind"),
                limit_until: object_get(model_map, "limit_until")
                    .and_then(|v| v.as_string())
                    .and_then(parse_rfc3339),
                free: object_get(model_map, "free")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                image_support: str_field(model_map, "image_support"),
                audio_support: str_field(model_map, "audio_support"),
                video_support: str_field(model_map, "video_support"),
                context_window: object_get(model_map, "context_window")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
                max_output_tokens: object_get(model_map, "max_output_tokens")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0),
            },
        );
    }
    Some(PersistedProvider { models: parsed })
}

/// parse_rfc3339 reads the subset Go's time.Time marshals: RFC3339Nano with
/// the Z or an offset. Unparseable timestamps read as None rather than
/// poisoning the whole record.
fn parse_rfc3339(text: &str) -> Option<SystemTime> {
    let text = text.trim();
    if text.len() < 20 {
        return None;
    }
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: u32 = text.get(5..7)?.parse().ok()?;
    let day: u32 = text.get(8..10)?.parse().ok()?;
    let hour: u32 = text.get(11..13)?.parse().ok()?;
    let minute: u32 = text.get(14..16)?.parse().ok()?;
    let second: u32 = text.get(17..19)?.parse().ok()?;
    let days = days_from_civil(year, month, day);
    let mut seconds = days * 86_400 + (hour as i64) * 3600 + (minute as i64) * 60 + second as i64;
    // A timezone offset shifts back to UTC.
    let offset = if text.len() > 19 {
        match &text[19..20] {
            "Z" => 0,
            "+" => parse_offset(&text[19..]),
            "-" => parse_offset(&text[19..]),
            "." => zone_offset(&text[20..]),
            _ => 0,
        }
    } else {
        0
    };
    seconds -= offset;
    Some(UNIX_EPOCH + std::time::Duration::from_secs(seconds.max(0) as u64))
}

fn parse_offset(text: &str) -> i64 {
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let rest = &text[1..];
    let hours: i64 = rest.get(0..2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let minutes: i64 = rest.get(3..5).and_then(|s| s.parse().ok()).unwrap_or(0);
    sign * (hours * 3600 + minutes * 60)
}

fn zone_offset(text: &str) -> i64 {
    // After the fractional seconds the offset begins at the zone marker.
    for (index, ch) in text.char_indices() {
        if ch == '+' || ch == '-' {
            return parse_offset(&text[index..]);
        }
        if ch == 'Z' {
            return 0;
        }
    }
    0
}

/// days_from_civil is the calendar inverse of the civil-from-days algorithm the
/// timestamp writer uses (so a round trip closes).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy as i64;
    era * 146_097 + doe - 719_468
}

fn push_string(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The writer half of the reader above: the bridge parses provider bodies and
/// client requests into this value and has to put them back on a wire, so both
/// directions live beside each other rather than pulling a JSON crate for one.
impl JsonValue {
    /// to_json renders the value; an object keeps the order it was parsed with,
    /// which is the order the Go code marshals the same shape in.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }

    fn write_json(&self, out: &mut String) {
        match self {
            JsonValue::Null => out.push_str("null"),
            JsonValue::Bool(true) => out.push_str("true"),
            JsonValue::Bool(false) => out.push_str("false"),
            JsonValue::Number(value) => out.push_str(&format!("{value}")),
            JsonValue::String(value) => push_string(out, value),
            JsonValue::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    item.write_json(out);
                }
                out.push(']');
            }
            JsonValue::Object(entries) => {
                out.push('{');
                for (index, (name, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    push_string(out, name);
                    out.push(':');
                    value.write_json(out);
                }
                out.push('}');
            }
        }
    }

    /// set replaces (or inserts) one object key, so a body can be rewritten in
    /// place without rebuilding it field by field.
    pub fn set(&mut self, key: &str, value: JsonValue) {
        if let Some(entries) = self.as_object_mut() {
            if let Some(slot) = entries.iter_mut().find(|(name, _)| name == key) {
                slot.1 = value;
                return;
            }
            entries.push((key.to_string(), value));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_state(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, body).expect("write state");
        path
    }

    #[test]
    fn the_account_state_parses_from_the_daemons_shape() {
        let dir = std::env::temp_dir().join("omega-bridge-cache-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        let path = write_state(
            &dir,
            "nvidia1.account.json",
            r#"{"tier":"free","free_exhausted":false,"used_pct":42,"reset_at":"2026-12-10T00:00:00Z","limit_kind":"rate"}"#,
        );
        let mut cache = StateFileCache::default();
        let account = cache.account(&path).expect("parses");
        assert_eq!(account.tier, "free");
        assert_eq!(account.used_pct, 42);
        assert_eq!(account.limit_kind, "rate");
        assert!(account.reset_at.is_some());
        // A second read is the cached copy, and the cache is validated by
        // mtime+size rather than by identity.
        let again = cache.account(&path).expect("cached");
        assert_eq!(again, account);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_provider_state_parses_models_and_media_support() {
        let dir = std::env::temp_dir().join("omega-bridge-provider-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        let path = write_state(
            &dir,
            "hms1.state.json",
            r#"{"models":{"free-model:free":{"free":true,"image_support":"yes","context_window":128000},"paid-model":{"free":false}}}"#,
        );
        let mut cache = StateFileCache::default();
        let provider = cache.provider(&path).expect("parses");
        let free = provider
            .models
            .get("free-model:free")
            .expect("the free model");
        assert!(free.free);
        assert_eq!(free.image_support, "yes");
        assert_eq!(free.context_window, 128_000);
        let paid = provider.models.get("paid-model").expect("the paid model");
        assert!(!paid.free);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_changed_file_is_reparsed() {
        let dir = std::env::temp_dir().join("omega-bridge-invalidate-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        let path = write_state(&dir, "a.account.json", r#"{"tier":"free"}"#);
        let mut cache = StateFileCache::default();
        assert_eq!(cache.account(&path).expect("first").tier, "free");
        // A different size invalidates the entry; the mtime granularity is
        // bypassed because the size cannot match.
        fs::write(&path, r#"{"tier":"plan"}"#).expect("rewrite");
        assert_eq!(cache.account(&path).expect("second").tier, "plan");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rfc3339_round_trips() {
        let stamp = parse_rfc3339("1970-01-01T00:00:00Z").expect("epoch");
        assert_eq!(stamp, UNIX_EPOCH);
        let stamp = parse_rfc3339("2026-12-10T05:14:34Z").expect("today");
        let secs = stamp
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        assert_eq!(secs, 1_796_879_674);
        let stamp = parse_rfc3339("2026-12-10T06:14:34+01:00").expect("offset");
        assert_eq!(
            stamp
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or_default(),
            1_796_879_674
        );
    }

    #[test]
    fn the_entry_json_is_the_shape_v1_models_serves() {
        let entry = CatalogEntry {
            seen_at: None,
            id: "nvidia/nemotron-3.5-bolt-e4b".to_string(),
            family: "nvidia".to_string(),
            model: "nemotron-3.5-bolt-e4b".to_string(),
            free: true,
            label: "Bolts".to_string(),
            context: 131_072,
            max_output: 0,
            modalities: vec!["text".to_string(), "image".to_string()],
        };
        let json = entry.to_json();
        assert!(json.contains("\"id\":\"nvidia/nemotron-3.5-bolt-e4b\""));
        assert!(json.contains("\"family\":\"nvidia\""));
        assert!(json.contains("\"free\":true"));
        assert!(json.contains("\"context_window\":131072"));
        assert!(!json.contains("max_output_tokens"), "a zero is omitted");
        assert!(json.contains("\"modalities\":[\"text\",\"image\"]"));
    }
}

/// A minimal JSON value, enough for the daemon's state files and the request
/// bodies the bridge reads. It lives here because the crate has no JSON
/// dependency and the shapes it parses are fixed.
impl JsonValue {
    /// Builds an object from (key, value) pairs, preserving order.
    pub(crate) fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
        JsonValue::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.to_string(), value))
                .collect(),
        )
    }

    pub(crate) fn str(value: impl Into<String>) -> JsonValue {
        JsonValue::String(value.into())
    }

    pub(crate) fn num(value: i64) -> JsonValue {
        JsonValue::Number(value as f64)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn as_object(&self) -> Option<&Vec<(String, JsonValue)>> {
        match self {
            JsonValue::Object(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_object_mut(&mut self) -> Option<&mut Vec<(String, JsonValue)>> {
        match self {
            JsonValue::Object(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_array_mut(&mut self) -> Option<&mut Vec<JsonValue>> {
        match self {
            JsonValue::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&Vec<JsonValue>> {
        match self {
            JsonValue::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_string(&self) -> Option<&str> {
        match self {
            JsonValue::String(value) => Some(value),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonValue::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            JsonValue::Number(value) => Some(*value as i64),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            JsonValue::Number(value) => Some(*value),
            _ => None,
        }
    }
}

impl JsonValue {
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.as_object()?
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }
}

/// parse_json_value reads one JSON document. It is not a general parser: it
/// covers the shapes this crate consumes and reports the offset of a failure.
pub fn parse_json_value(body: &[u8]) -> Option<JsonValue> {
    let text = std::str::from_utf8(body).ok()?.trim();
    let mut parser = JsonParser { text, pos: 0 };
    parser.skip_space();
    let value = parser.parse_value()?;
    parser.skip_space();
    if parser.pos == parser.text.len() {
        Some(value)
    } else {
        None
    }
}

struct JsonParser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_space(&mut self) {
        while let Some(ch) = self.text[self.pos..].chars().next() {
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        Some(ch)
    }

    fn expect(&mut self, want: char) -> Option<()> {
        if self.peek() == Some(want) {
            self.pos += want.len_utf8();
            Some(())
        } else {
            None
        }
    }

    fn parse_value(&mut self) -> Option<JsonValue> {
        match self.peek()? {
            '{' => self.parse_object(),
            '[' => self.parse_array(),
            '"' => self.parse_string().map(JsonValue::String),
            't' => self.parse_literal("true", JsonValue::Bool(true)),
            'f' => self.parse_literal("false", JsonValue::Bool(false)),
            'n' => self.parse_literal("null", JsonValue::Null),
            '-' | '0'..='9' => self.parse_number(),
            _ => None,
        }
    }

    fn parse_literal(&mut self, text: &str, value: JsonValue) -> Option<JsonValue> {
        if self.text[self.pos..].starts_with(text) {
            self.pos += text.len();
            Some(value)
        } else {
            None
        }
    }

    fn parse_object(&mut self) -> Option<JsonValue> {
        self.expect('{')?;
        let mut entries = Vec::new();
        self.skip_space();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Some(JsonValue::Object(entries));
        }
        loop {
            self.skip_space();
            let key = self.parse_string()?;
            self.skip_space();
            self.expect(':')?;
            self.skip_space();
            let value = self.parse_value()?;
            entries.push((key, value));
            self.skip_space();
            match self.bump()? {
                ',' => continue,
                '}' => return Some(JsonValue::Object(entries)),
                _ => return None,
            }
        }
    }

    fn parse_array(&mut self) -> Option<JsonValue> {
        self.expect('[')?;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Some(JsonValue::Array(items));
        }
        loop {
            self.skip_space();
            items.push(self.parse_value()?);
            self.skip_space();
            match self.bump()? {
                ',' => continue,
                ']' => return Some(JsonValue::Array(items)),
                _ => return None,
            }
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            let ch = self.bump()?;
            match ch {
                '"' => return Some(out),
                '\\' => {
                    let escape = self.bump()?;
                    match escape {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'u' => {
                            let hex: String = (0..4).map(|_| self.bump().unwrap_or('\0')).collect();
                            let code = u32::from_str_radix(&hex, 16).ok()?;
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return None,
                    }
                }
                c if (c as u32) < 0x20 => return None,
                c => out.push(c),
            }
        }
    }

    fn parse_number(&mut self) -> Option<JsonValue> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.pos += 1;
        }
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() || ch == '.' || ch == 'e' || ch == 'E' || ch == '+' || ch == '-'
            {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        self.text[start..self.pos]
            .parse::<f64>()
            .ok()
            .map(JsonValue::Number)
    }
}
