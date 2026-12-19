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
    // The same resolver the writers use.
    //
    // This read `HOME` and then `USERPROFILE`, and stopped. The writers resolve
    // through `omega_settings::home::resolve_home`, which adds a third step: the
    // operator's passwd entry, found via `$USER` or `$LOGNAME`. That step exists
    // because a system unit runs with an almost empty environment, so `HOME` is
    // unset there — which is exactly the case this function met.
    //
    // The two halves of one binary therefore disagreed about where the operator's
    // home is. The writers wrote to correctly-resolved paths while `repair` and the
    // MCP `recovery` tool resolved to `""`, and `runner::repair` skips every
    // artifact on its empty-path guard — so a corrupt config under a systemd-run
    // daemon reported **"nothing to repair"** on every client.
    crate::clients::daemon_home()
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
    serde_json::from_slice::<serde_json::Value>(bytes).is_ok_and(|document| document.is_object())
}

/// A JSONC document's comments and trailing commas removed, leaving text a
/// strict JSON parser accepts — or `None` when it carries an unterminated block
/// comment, the single form every JSONC parser rejects (so the tool must never
/// silently complete one).
///
/// This is the one tolerant transform. Every JSONC reader here — the classifiers'
/// shared [`jsonc_document`] and [`jsonc_is_whole`], and the per-client adapters
/// (Cody, Copilot Chat) that used to hand-roll their own — build on it, so the
/// port strips JSONC in exactly one place and its edge cases are the reason:
/// `//` inside a URL, `/* */` inside a string, an escaped quote, and a trailing
/// comma before `}` or `]` all survive.
pub(crate) fn strip_jsonc_text(text: &str) -> Option<String> {
    let without_comments = strip_jsonc_comments(text)?;
    Some(strip_jsonc_trailing_commas(&without_comments))
}

/// A JSONC document with comments and trailing commas accepted, or `None`
/// when the bytes are not a JSONC document.
pub fn jsonc_document(bytes: &[u8]) -> Option<serde_json::Value> {
    let candidate = strip_jsonc_text(std::str::from_utf8(bytes).ok()?)?;
    if candidate.trim().is_empty() {
        // A comment-only or blank document is the editor's own "nothing
        // configured yet": no document, never a finding against nothing.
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
    let Some(cleaned) = strip_jsonc_text(text) else {
        return false;
    };
    if cleaned.trim().is_empty() {
        return true;
    }
    serde_json::from_str::<serde_json::Value>(&cleaned).is_ok_and(|document| document.is_object())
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

    /// Sarah's minimum: the tolerant reader survives the shapes a naive comment
    /// stripper breaks. A `//` inside a URL, a `/* */` inside a string, an
    /// escaped quote, and trailing commas before both a `]` and a `}` are all
    /// part of real host settings files, and every one must reach the parse
    /// intact.
    #[test]
    fn the_tolerant_reader_survives_strings_that_look_like_syntax() {
        let body = "{\n  // a line comment with a brace: {\n  \
                    \"endpoint\": \"https://example.com/a//b\",\n  \
                    \"note\": \"/* not a comment */\",\n  \
                    \"quoted\": \"he said \\\"hi\\\"\",\n  \
                    \"list\": [ 1, 2, ],\n}";
        let document = jsonc_document(body.as_bytes()).expect("a JSONC object");
        assert_eq!(document["endpoint"], "https://example.com/a//b");
        assert_eq!(document["note"], "/* not a comment */");
        assert_eq!(document["quoted"], "he said \"hi\"");
        assert_eq!(document["list"], serde_json::json!([1, 2]));
        assert!(jsonc_is_whole(body.as_bytes()), "and it is a whole object");
    }

    /// A trailing comma is accepted; a real error is not. Tolerance must not
    /// swallow a genuinely malformed document — the same bytes a strict parse
    /// rejects for a reason other than comments return `None`, and read as
    /// corrupt rather than as whole.
    #[test]
    fn a_trailing_is_accepted_but_a_real_error_is_rejected() {
        assert!(jsonc_document(b"{\"a\": 1,}").is_some(), "trailing comma");
        assert!(jsonc_document(b"[1, 2,]").is_some(), "before a bracket too");
        assert!(
            jsonc_document(b"{\"a\": nope}").is_none(),
            "a bare word is not a value"
        );
        assert!(
            jsonc_document(b"not json at all").is_none(),
            "not a document"
        );
        assert!(
            !jsonc_is_whole(b"{\"enabled\": nope}"),
            "the malformed body is never reported whole, so the classifier can call it corrupt"
        );
    }

    /// A comment-only document is no document, and an unterminated block comment
    /// is rejected rather than silently completed — the one form a real JSONC
    /// parser also refuses, so reporting it as broken is honest.
    #[test]
    fn a_comment_only_or_unterminated_document_is_no_document() {
        assert!(jsonc_document(b"// nothing configured yet\n").is_none());
        assert!(jsonc_document(b"/* just a comment */").is_none());
        assert!(jsonc_document("/* not closed".as_bytes()).is_none());
        assert!(!jsonc_is_whole("{\"a\":1} /* not closed".as_bytes()));
        assert!(
            jsonc_is_whole(b"// nothing configured yet\n"),
            "and it is whole"
        );
    }
}
