//! recovery — the port's central operator tool's repair half.
//!
//! The daemon rewrites the client configs, so those files stop working the
//! moment it is not running. This module is the registry that notices, the
//! adapters that name the artifacts, the runner that repairs them under the
//! evidence invariant, and the report that tells the operator what happened and
//! what is left for them to do.
//!
//! Three surfaces read one shape ([`report::Report`]): the CLI
//! (`omega-auto-services repair`), the status file, and the bridge MCP's
//! `recovery` tool — the one instance every client already joins.
//!
//! Contract: `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md`.

pub mod adapters;
pub mod classify;
pub mod mcp;
pub mod registry;
pub mod report;
pub mod runner;

use std::path::Path;

pub use report::{Finding, Report};

/// The shared home resolution, so every adapter resolves the same one.
pub fn home() -> String {
    crate::env::default_lookup()("HOME")
}

/// A JSON string literal, quoted and escaped, for a report's machine form.
pub fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Whether the bytes parse and their top level is the shape a JSON config
/// needs. Exposed for a test to prove the semantic check bites on its own,
/// without running a repair.
pub fn json_is_whole(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    let Ok(text) = std::str::from_utf8(bytes).map(str::trim) else {
        return false;
    };
    if !text.starts_with('{') {
        return false;
    }
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut saw_any = false;
    for character in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '{' if !in_string => {
                depth += 1;
                saw_any = true;
            }
            '}' if !in_string => {
                depth = depth.saturating_sub(1);
                if depth == 0 && saw_any {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// The tool's own quarantine directory for an artifact.
///
/// The tool owns it, and it is the only backup set the tool may prune on its own
/// schedule — every other set belongs to a client with its own rule.
pub fn quarantine_root(artifact: &str) -> std::path::PathBuf {
    Path::new(artifact)
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_default()
        .join(".omega-recovery")
}

/// Whether the bytes at a path are a client's own backup.
pub fn path_is_backup(path: &Path) -> bool {
    path.file_name()
        .map(|name| adapters::matches_backup_pattern(&name.to_string_lossy(), "config-backup-"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole-or-not check is the semantic check the client lacks: Chatbox's
    /// `checkConfigValid` is parseability only, so a config whose top level is
    /// an array or a string passes it and breaks every later read.
    #[test]
    fn the_shape_check_rejects_what_parses_but_is_not_whole() {
        assert!(json_is_whole(b"{\"a\":1}"), "an object is whole");
        assert!(
            json_is_whole(b"  {\"a\":1}  "),
            "surrounding space is ignored"
        );
        assert!(
            json_is_whole(b""),
            "an empty file is the client's own default"
        );
        assert!(
            !json_is_whole(b"[{\"a\":1}]"),
            "an array parses but is not the shape"
        );
        assert!(
            !json_is_whole(b"\"a string\""),
            "a string parses but is not the shape"
        );
        assert!(
            !json_is_whole(b"{\"a\":"),
            "a truncated object is not whole"
        );
        assert!(!json_is_whole(b"not json at all"), "no JSON is not whole");
        assert!(
            json_is_whole(b"{\"a\":\"{\\\"b\\\":1}\"}"),
            "a brace inside a string is not the top level's"
        );
    }

    /// A backup's name is the client's own pattern, not any file beside it.
    #[test]
    fn only_the_clients_own_pattern_is_a_backup() {
        assert!(path_is_backup(Path::new(
            "/home/x/config-backup-2026-12-15T10.json"
        )));
        assert!(!path_is_backup(Path::new("/home/x/config.json")));
        assert!(!path_is_backup(Path::new("/home/x/other.json")));
    }
}
