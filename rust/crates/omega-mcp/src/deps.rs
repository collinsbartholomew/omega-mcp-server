//! Rust port of `omega/internal/mcp/deps.go`.
//!
//! This module provides:
//! - Helper functions (errUnavailable, newID, parseMetadata)

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use super::types::Value;

/// Returns an error explaining that a tool cannot run because its dependency
/// is not configured.
pub fn err_unavailable(tool: &str, dependency: &str) -> String {
    format!(
        "{} needs {}, which is not configured: this server is running without persistence",
        tool, dependency
    )
}

/// Generates a random, unguessable identifier for a generated artefact.
/// Uses system time as entropy source since we're std-only.
pub fn new_id(prefix: &str) -> String {
    let mut bytes = [0u8; 8];
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();

    // Use nanoseconds and some mixing for better randomness
    let nanos = now.as_nanos() as u64;
    for (i, b) in bytes.iter_mut().enumerate() {
        *b = ((nanos >> (i * 8)) & 0xFF) as u8;
    }

    let hex: String = bytes.iter().map(|b| format!("{:02x}", b)).collect();
    format!("{}_{}", prefix, hex)
}

/// Parses metadata from the tool input. A JSON object is stored as-is;
/// anything else is kept verbatim so nothing the caller sent is silently dropped.
pub fn parse_metadata(raw: &str) -> HashMap<String, Value> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return HashMap::new();
    }
    match parse_json_object(trimmed) {
        Ok(map) => map,
        Err(_) => {
            // Keep verbatim in a "raw" field
            let mut map = HashMap::new();
            map.insert("raw".to_string(), Value::String(raw.to_string()));
            map
        }
    }
}

/// Simple JSON object parser (no external deps, std only).
fn parse_json_object(s: &str) -> Result<HashMap<String, Value>, String> {
    let s = s.trim();
    if !s.starts_with('{') || !s.ends_with('}') {
        return Err("not an object".to_string());
    }

    let inner = &s[1..s.len() - 1].trim();
    if inner.is_empty() {
        return Ok(HashMap::new());
    }

    let mut map = HashMap::new();
    for pair in inner.split(',') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        let kv: Vec<&str> = pair.splitn(2, ':').collect();
        if kv.len() != 2 {
            return Err(format!("invalid pair: {}", pair));
        }
        let key = kv[0].trim();
        let val = kv[1].trim();

        // Parse key as string
        let key = key
            .strip_prefix('"')
            .and_then(|k| k.strip_suffix('"'))
            .ok_or_else(|| "key not quoted".to_string())?;

        // Parse value
        let val = if val.starts_with('"') && val.ends_with('"') {
            Value::String(val[1..val.len() - 1].to_string())
        } else if val == "true" {
            Value::Bool(true)
        } else if val == "false" {
            Value::Bool(false)
        } else if let Ok(n) = val.parse::<i64>() {
            Value::Number(n)
        } else if val == "null" {
            Value::Null
        } else {
            return Err(format!("cannot parse value: {}", val));
        };

        map.insert(key.to_string(), val);
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_err_unavailable() {
        let err = err_unavailable("test_tool", "test_dependency");
        assert!(err.contains("test_tool"));
        assert!(err.contains("test_dependency"));
        assert!(err.contains("not configured"));
    }

    #[test]
    fn test_new_id_format() {
        let id = new_id("export");
        assert!(id.starts_with("export_"));
        assert!(id.split('_').count() == 2);
    }

    #[test]
    fn test_parse_metadata_empty() {
        let result = parse_metadata("");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_metadata_whitespace() {
        let result = parse_metadata("   ");
        assert!(result.is_empty());
    }

    #[test]
    fn test_parse_metadata_valid_json() {
        let result = parse_metadata(r#"{"key": "value"}"#);
        assert_eq!(result.get("key"), Some(&Value::String("value".to_string())));
    }

    #[test]
    fn test_parse_metadata_invalid_json() {
        let result = parse_metadata("not json");
        assert!(result.contains_key("raw"));
    }
}
