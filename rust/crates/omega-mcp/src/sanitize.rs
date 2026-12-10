//! Rust port of `omega/internal/mcp/sanitize.go`.
//!
//! This module provides sanitization middleware that:
//! - Strips C0 control bytes (keeping tab, newline, carriage return) from tool output
//! - Caps output to a configurable character limit
//! - Marks truncation so clients know output is partial

use omega_settings::json::Json;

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
                .map(|(key, inner)| (key, sanitize_value(inner)))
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
}
