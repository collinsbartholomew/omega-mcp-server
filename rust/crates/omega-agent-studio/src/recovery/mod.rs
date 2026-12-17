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
mod shape;

use std::path::Path;

pub use report::{Finding, Report};

/// The shared home resolution, so every adapter resolves the same one.
///
/// `HOME` alone is not enough, and the shortfall is silent. A Windows host
/// normally has no `HOME`, so the lookup returned the empty string, `home_path`
/// honoured its own "no home resolves to nothing" guard, and **every adapter's
/// artifact path came out empty and every one was skipped** — the sweep
/// reported a client with a corrupt configuration as healthy, on the one platform
/// where no operator was looking. AGENTS.md rule 54: nothing in this port targets
/// one machine, and nothing may.
///
/// `USERPROFILE` is the Windows equivalent and is consulted only when `HOME` is
/// absent, so a host that sets both keeps the existing behaviour. A host that
/// sets neither still resolves to nothing, which is the honest answer: an
/// adapter with no home has no artifacts to inspect, and saying so is better
/// than guessing a directory.
pub fn home() -> String {
    let from_home = crate::env::default_lookup()("HOME");
    if !from_home.is_empty() {
        return from_home;
    }
    crate::env::default_lookup()("USERPROFILE")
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
    serde_json::from_slice::<serde_json::Value>(bytes)
        .is_ok_and(|document| document.is_object())
}

/// A JSONC document with comments and trailing commas accepted, or `None`
/// when the bytes are not a JSONC document.
pub fn jsonc_document(bytes: &[u8]) -> Option<serde_json::Value> {
    let text = std::str::from_utf8(bytes).ok()?;
    let without_comments = strip_jsonc_comments(text)?;
    let candidate = strip_jsonc_trailing_commas(&without_comments);
    if candidate.trim().is_empty() {
        return None;
    }
    serde_json::from_str(&candidate).ok()
}

/// Whether bytes are a JSONC object, the shape the host editors actually read.
pub fn jsonc_is_whole(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let Some(without_comments) = strip_jsonc_comments(text) else {
        return false;
    };
    if without_comments.trim().is_empty() {
        return true;
    }
    let candidate = strip_jsonc_trailing_commas(&without_comments);
    serde_json::from_str::<serde_json::Value>(&candidate)
        .is_ok_and(|document| document.is_object())
}

/// Remove JSONC comments without touching comment markers inside strings.
/// An unterminated block comment is rejected rather than silently completed.
pub(crate) fn strip_jsonc_comments(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;
    while let Some(character) = characters.next() {
        if in_string {
            out.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => {
                in_string = true;
                out.push(character);
            }
            '/' if characters.peek() == Some(&'/') => {
                characters.next();
                for next in characters.by_ref() {
                    if next == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if characters.peek() == Some(&'*') => {
                characters.next();
                let mut terminated = false;
                while let Some(next) = characters.next() {
                    if next == '*' && characters.peek() == Some(&'/') {
                        characters.next();
                        terminated = true;
                        break;
                    }
                }
                if !terminated {
                    return None;
                }
                out.push(' ');
            }
            other => out.push(other),
        }
    }
    Some(out)
}

/// Remove commas whose next non-whitespace character closes a container.
fn strip_jsonc_trailing_commas(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut escaped = false;
    let mut index = 0usize;
    while index < characters.len() {
        let character = characters[index];
        if in_string {
            out.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
        } else if character == '"' {
            in_string = true;
            out.push(character);
        } else if character == ',' {
            let mut ahead = index + 1;
            while ahead < characters.len() && characters[ahead].is_whitespace() {
                ahead += 1;
            }
            if ahead < characters.len() && !matches!(characters[ahead], '}' | ']') {
                out.push(character);
            }
        } else {
            out.push(character);
        }
        index += 1;
    }
    out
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
