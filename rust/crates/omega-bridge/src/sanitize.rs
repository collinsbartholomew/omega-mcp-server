//! Rust port of Go file `internal/bridge/sanitize.go`.
//!
//! The bridge must never forward a tool call the provider will refuse: a
//! conversation's tool-call arguments have to be a JSON object string, and a
//! client may send them as an object, as null, or as an empty string - and a
//! client replaying a stored session replays whatever that session recorded,
//! which is how one bad row made every later request fail with the provider's
//! 400 "must be a valid JSON object string".
//!
//! The edit is byte-preserving: the JsonValue type keeps the field order it
//! parsed with and re-encodes untouched values verbatim, so only the
//! arguments values change.

use crate::catalog::{JsonValue, parse_json_value};

/// Rewrites a conversation's tool-call arguments so every one of them is a
/// JSON object string. A body that parses to nothing tool-call-shaped is
/// returned unchanged.
pub fn sanitize_tool_call_arguments(body: &str) -> String {
    match parse_and_sanitize(body) {
        Some(rewritten) => rewritten,
        None => body.to_string(),
    }
}

fn parse_and_sanitize(body: &str) -> Option<String> {
    let mut doc = parse_json_value(body.as_bytes())?;
    if !sanitize_messages(&mut doc) {
        return None;
    }
    Some(json_write(&doc))
}

fn sanitize_messages(root: &mut JsonValue) -> bool {
    let entries = match root.as_object_mut() {
        Some(entries) => entries,
        None => return false,
    };
    let messages_index = match entries.iter().position(|(key, _)| key == "messages") {
        Some(index) => index,
        None => return false,
    };
    // messages is an array; each element is a message object.
    let calls = match entries[messages_index].1.as_array_mut() {
        Some(items) => items,
        None => return false,
    };
    let mut changed = false;
    for message in calls.iter_mut() {
        let message_fields = match message.as_object_mut() {
            Some(fields) => fields,
            None => continue,
        };
        let tool_calls_index = match message_fields
            .iter()
            .position(|(key, _)| key == "tool_calls")
        {
            Some(index) => index,
            None => continue,
        };
        // Each element's mutability runs through a clone written back, because
        // the borrow checker cannot see through two levels of Vec fields.
        let mut tool_calls = message_fields[tool_calls_index].1.clone();
        if let Some(call_fields) = tool_calls.as_array_mut() {
            for call in call_fields.iter_mut() {
                if sanitize_one_call(call) {
                    changed = true;
                }
            }
        }
        message_fields[tool_calls_index].1 = tool_calls;
    }
    changed
}

fn sanitize_one_call(call: &mut JsonValue) -> bool {
    let call_fields = match call.as_object_mut() {
        Some(fields) => fields,
        None => return false,
    };
    let function_index = match call_fields.iter().position(|(key, _)| key == "function") {
        Some(index) => index,
        None => return false,
    };
    let mut function = call_fields[function_index].1.clone();
    let function_fields = match function.as_object_mut() {
        Some(fields) => fields,
        None => {
            call_fields[function_index].1 = function;
            return false;
        }
    };
    let arguments_index = match function_fields
        .iter()
        .position(|(key, _)| key == "arguments")
    {
        Some(index) => index,
        None => {
            function_fields.push((
                "arguments".to_string(),
                JsonValue::String("{}".to_string()),
            ));
            call_fields[function_index].1 = function;
            return true;
        }
    };
    let normalized = normalize_arguments(&function_fields[arguments_index].1);
    let changed = normalized != function_fields[arguments_index].1;
    function_fields[arguments_index].1 = normalized;
    call_fields[function_index].1 = function;
    changed
}

/// normalizeArguments returns the arguments value as a JSON object string, and
/// reports whether it changed. A string that already carries an object is left
/// alone; a parsed object is re-quoted; null, empty and non-object values
/// become an empty object.
fn normalize_arguments(value: &JsonValue) -> JsonValue {
    let object = || JsonValue::String("{}".to_string());
    match value {
        JsonValue::Object(_) => JsonValue::String(json_write(value)),
        JsonValue::Array(_) => object(),
        JsonValue::String(text) => {
            let inner = text.trim();
            if inner.is_empty() || inner == "null" || !inner.starts_with('{') {
                return object();
            }
            value.clone()
        }
        _ => object(),
    }
}

/// json_write re-encodes a value the way the caller wrote it: an object's
/// fields in their parsed order, a leaf's text.
fn json_write(value: &JsonValue) -> String {
    match value {
        JsonValue::Null => "null".to_string(),
        JsonValue::Bool(b) => b.to_string(),
        JsonValue::Number(n) => n.to_string(),
        JsonValue::String(s) => json_string(s),
        JsonValue::Array(items) => {
            let parts: Vec<String> = items.iter().map(json_write).collect();
            format!("[{}]", parts.join(","))
        }
        JsonValue::Object(entries) => {
            let parts: Vec<String> = entries
                .iter()
                .map(|(key, value)| format!("{}:{}", json_string(key), json_write(value)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
    }
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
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
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_is_re_quoted() {
        let body = r#"{"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":{"city":"Oslo"}}}]}]}"#;
        let got = sanitize_tool_call_arguments(body);
        assert!(
            got.contains(r#""arguments":"{\"city\":\"Oslo\"}""#),
            "{got}"
        );
        // Everything else is untouched.
        assert!(got.contains(r#""id":"c1","type":"function","function":{"name":"f""#), "{got}");
    }

    // The empty JSON string: r#"..."# holding the two bytes a quoted empty has.
    const EMPTY: &str = r#""""#;

    #[test]
    fn null_empty_and_non_object_values_become_an_empty_object() {
        for arguments in [r#""null""#, EMPTY, r#""[1,2]""#] {
            let body = format!(
                r#"{{"model":"m","messages":[{{"role":"assistant","tool_calls":[{{"function":{{"name":"f","arguments":{arguments}}}}}]}}]}}"#
            );
            let got = sanitize_tool_call_arguments(&body);
            assert!(
                got.contains(r#""arguments":"{}""#),
                "{arguments} did not normalise: {got}"
            );
        }
    }

    #[test]
    fn a_bare_object_without_a_string_wrapper_becomes_a_string() {
        let body = r#"{"model":"m","messages":[{"role":"assistant","tool_calls":[{"function":{"name":"f","arguments":{"a":1}}}]}]}"#;
        let got = sanitize_tool_call_arguments(body);
        assert!(got.contains(r#""arguments":"{\"a\":1}""#), "{got}");
    }

    #[test]
    fn a_missing_arguments_defaults_to_an_empty_object() {
        let body = r#"{"model":"m","messages":[{"role":"assistant","tool_calls":[{"function":{"name":"f"}}]}]}"#;
        let got = sanitize_tool_call_arguments(body);
        assert!(got.contains(r#""arguments":"{}""#), "{got}");
    }

    #[test]
    fn a_correct_body_is_left_alone() {
        let body = r#"{"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":"{\"city\":\"Oslo\"}"}}]}],"stream":false}"#;
        assert_eq!(sanitize_tool_call_arguments(body), body);
        let plain = r#"{"model":"m","messages":[{"role":"user","content":"hi"}]}"#;
        assert_eq!(sanitize_tool_call_arguments(plain), plain);
        let broken = r#"{"model": malformed"#;
        assert_eq!(sanitize_tool_call_arguments(broken), broken);
    }

    #[test]
    fn the_field_order_and_values_survive() {
        let body = r#"{"model":"m","messages":[{"role":"assistant","tool_calls":[{"function":{"name":"f","arguments":null}}]}],"stream":false,"temperature":0}"#;
        let got = sanitize_tool_call_arguments(body);
        let want = r#"{"model":"m","messages":[{"role":"assistant","tool_calls":[{"function":{"name":"f","arguments":"{}"}}]}],"stream":false,"temperature":0}"#;
        assert_eq!(got, want);
    }
}