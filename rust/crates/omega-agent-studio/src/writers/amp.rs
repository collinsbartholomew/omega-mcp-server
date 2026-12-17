//! Amp — `amp.mcpServers`, the flat dotted member inside a settings file
//! whose schema is closed at both levels.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §14 (`beh:amp:86-93`; ampcode.com/docs/customize/
//! mcp): the registration is `amp.mcpServers` in `~/.config/amp/settings.json`
//! (user) and `.amp/settings.json` (workspace); local stdio
//! {command (required), args[], env{}}, remote {url (required), headers{},
//! transport ∈ http|sse|http-first}; **`additionalProperties: false` per
//! server**; `${VAR}` interpolation anywhere in the block.
//!
//! The on-disk shape of that key is settled by Amp's own settings schema
//! (`beh:amp:48`; `https://ampcode.com/cli-settings.schema.json`):
//! `patternProperties: {"^amp\\."}` with `additionalProperties: false`, and
//! the schema's own example is `{"$schema": "…", "amp.showCosts": true}` —
//! **flat dotted members**. A bare nested `amp` object matches no pattern, so
//! the client rejects the file; the registration is therefore written as the
//! one top-level member `"amp.mcpServers"`. The inventory row's note ("the
//! key is nested as `amp.mcpServers`") says *nested*, but the schema's own
//! notation is the dotted key, and the schema is what the client validates
//! against — the module follows the schema, and refuses a file that carries
//! the nested shape instead of writing beside it.
//!
//! # Hazards honoured
//!
//! * **`additionalProperties: false` per server** — a registration carrying
//!   keys amp does not name would be rejected by the client. The module
//!   filters each entry to the documented shape ({command, args, env} stdio;
//!   {url, headers, transport} remote; plus the caller's `extra`, which is by
//!   definition a key the client's schema accepts) and reports every dropped
//!   field by name instead of writing it.
//! * **The seven settings the docs call six are user-or-managed only**
//!   (`beh:amp:47` names `amp.url`, `amp.proxy`, `amp.runner.env.enabled`,
//!   `amp.dangerouslyAllowAll`, `amp.mcpPermissions`, `amp.mcpTrustedServers`,
//!   `amp.workspaces` — seven names under the sentence "Six settings are
//!   user-or-managed only"; the recovery adapter's
//!   `the_documented_ignored_keys_are_seven_names_the_docs_call_six` test pins
//!   the same fact) — the module writes no key of its own but
//!   `amp.mcpServers`; every other top-level member, the operator's `amp.*`
//!   settings included, survives byte-for-byte alone.
//! * **Workspace servers need `amp mcp approve`** (`beh:amp:95`) — a
//!   project-scope write is gated by the descriptor's trust rule, and the
//!   outcome names the approval step for the report.
//! * **The operator's own servers inside `amp.mcpServers` survive** — the
//!   merge's ownership is per server name: the tool owns exactly the names it
//!   writes plus the names it believes it wrote before (`owned_mcp_names`),
//!   and every other member of that object is preserved byte-for-byte in
//!   place. Everything outside the member — the operator's `amp.*` siblings,
//!   the document's other members, every comment in a JSONC file — is
//!   untouched.
//! * **A nested `amp` object is refused, not rewritten** — a file carrying
//!   one (the shape this module wrote before the schema above was read
//!   against it) matches no pattern of Amp's settings schema, so the client
//!   rejects it. Writing a flat key beside it would leave the file refused,
//!   and flattening the operator's own object unasked is a rewrite the tool
//!   does not own; the write is refused by name and the file is left exactly
//!   as it was.
//!
//! # The compact-serialization note
//!
//! Each server's value is serialized **compact** (`serde_json::to_string`),
//! not pretty. The merge's replace and append paths reindent a rendered
//! value to the depth its members sit at, which would store the operator's
//! first append flattened and make the second write a formatting change
//! instead of the already-present no-op. Compact text has no continuation
//! lines for the reindent to move, so every entry is byte-stable across
//! writes in every path: fresh, append and replace.

use std::fs;

use omega_logging::{Attr, Logger};
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Refusal, RefusalCode, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::merge::{Named, SectionPatch};
use crate::writers::render::{Desired, ServerSpec, Skipped, Transport};

/// The inventory slug this module serves.
pub const SLUG: &str = "amp";

/// The registration key: Amp's settings schema matches every setting against
/// `patternProperties: {"^amp\\."}` (`beh:amp:48`), so the member the client
/// reads is the flat dotted key — the inventory's `mcpServers` qualified by
/// the slug. A nested `amp` object is not this key's spelling, and the client
/// rejects a file that carries one.
const OWNED_KEY: &str = "amp.mcpServers";

/// One server's registration within amp's closed per-server shape, or the
/// reason it could not be expressed.
fn entry_value(server: &ServerSpec, skipped: &mut Vec<Skipped>) -> Option<serde_json::Value> {
    let mut value = serde_json::Map::new();
    match server.transport {
        Transport::Stdio => {
            if server.command.trim().is_empty() {
                skipped.push(Skipped {
                    what: format!("MCP server {:?} for amp", server.name),
                    reason: "amp's stdio arm requires `command`; the registration was not written".to_string(),
                });
                return None;
            }
            value.insert("command".to_string(), serde_json::json!(server.command));
            if !server.args.is_empty() {
                value.insert("args".to_string(), serde_json::json!(server.args));
            }
            let env: serde_json::Map<String, serde_json::Value> = server
                .env
                .iter()
                .map(|(k, v)| (k.clone(), serde_json::json!(v)))
                .collect();
            if !env.is_empty() {
                value.insert("env".to_string(), serde_json::Value::Object(env));
            }
        }
        Transport::Sse | Transport::StreamableHttp => {
            let Some(url) = server.url.as_ref().filter(|u| !u.trim().is_empty()) else {
                skipped.push(Skipped {
                    what: format!("MCP server {:?} for amp", server.name),
                    reason: "amp's remote arm requires `url`; the registration was not written".to_string(),
                });
                return None;
            };
            value.insert("url".to_string(), serde_json::json!(url));
            if !server.headers.is_empty() {
                value.insert("headers".to_string(), serde_json::json!(server.headers));
            }
            // amp's own transport vocabulary: http | sse | http-first.
            value.insert("transport".to_string(), serde_json::json!(server.transport.wire()));
        }
    }
    // `additionalProperties: false`: the fields amp does not name are
    // reported, never written.
    if server.disabled {
        skipped.push(Skipped {
            what: format!("MCP server {:?} disabled flag for amp", server.name),
            reason: "amp has no per-server `disabled` key in its documented shape — per-tool \
                     policies (`amp.tools.disable`) and workspace approval gate servers instead \
                     (beh:amp:95,99); the flag was not written"
                .to_string(),
        });
    }
    if server.timeout_seconds.is_some() {
        skipped.push(Skipped {
            what: format!("MCP server {:?} timeout for amp", server.name),
            reason: "amp's documented per-server shape carries no timeout key; it was not written"
                .to_string(),
        });
    }
    if !server.disabled_tools.is_empty() || !server.enabled_tools.is_empty() {
        skipped.push(Skipped {
            what: format!("MCP server {:?} tool filters for amp", server.name),
            reason: "amp's per-server shape is closed (`additionalProperties: false`) and names \
                     no tool-filter keys; they were not written"
                .to_string(),
        });
    }
    for (key, extra_value) in &server.extra {
        value.insert(key.clone(), extra_value.clone());
    }
    Some(serde_json::Value::Object(value))
}

/// Blanks out JSONC comments so the document can be fed to a strict JSON
/// parser for the pre-read, without moving any byte the merge will edit.
/// (`crate::writers::merge`'s own stripper is private; a nested-key client
/// needs one, and this is the same rule. Reported to the merge's owner.)
fn strip_comments(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            out.push(b as char);
            if b == b'\\' && i + 1 < bytes.len() {
                out.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => {
                in_string = true;
                out.push(b as char);
                i += 1;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i < bytes.len()
                    && !(bytes[i] == b'*' && bytes.get(i + 1) == Some(&b'/'))
                {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            _ => {
                out.push(b as char);
                i += 1;
            }
        }
    }
    out
}

/// The descriptor from the settings entry, unadjusted: the entry's path, its
/// JSONC format and its `mcpServers` key are the contract's; the dotted
/// qualification is this module's.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    Descriptor::resolve(entry, home, platform)
}

/// Writes the `amp.mcpServers` registration at `scope`.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    let d = descriptor(entry, home, platform);

    // 1. The registrations, filtered to amp's closed shape.
    let mut skipped: Vec<Skipped> = Vec::new();
    let mut entries: Vec<(String, serde_json::Value)> = Vec::new();
    for server in &desired.servers {
        if !d.accepts(server.transport) {
            skipped.push(Skipped {
                what: format!("MCP server {:?} for {}", server.name, d.name),
                reason: format!(
                    "{} accepts {} but not {} (amp's remote transports are http, sse and \
                     http-first; beh:amp:90)",
                    d.name,
                    d.transports
                        .iter()
                        .map(|t| t.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    server.transport.as_str()
                ),
            });
            continue;
        }
        if let Some(value) = entry_value(server, &mut skipped) {
            entries.push((server.name.clone(), value));
        }
    }
    if entries.is_empty() && !skipped.is_empty() && !desired.servers.is_empty() {
        return Ok(vec![harness::all_skipped(&d, &skipped)]);
    }

    // 2. The pre-read: the merge preserves the operator's own servers inside
    //    `amp.mcpServers` byte-for-byte in place — its ownership is per
    //    server name — so the pre-read rebuilds nothing. It checks the two
    //    file shapes the client's schema rejects before a byte is written.
    let path = match d.can_write(scope) {
        Ok(path) => path,
        Err(refusal) => return Ok(vec![harness::refused(&d, refusal)]),
    };
    let original = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => {
            return Ok(vec![harness::refused(
                &d,
                Refusal {
                    code: RefusalCode::UnresolvablePath,
                    reason: format!("{path} could not be read, so it will not be replaced: {err}"),
                },
            )])
        }
    };

    if let Some(text) = &original {
        let doc: serde_json::Value = match serde_json::from_str(&strip_comments(text)) {
            Ok(doc) => doc,
            Err(err) => {
                return Ok(vec![harness::refused(
                    &d,
                    Refusal {
                        code: RefusalCode::UnsupportedFormat,
                        reason: format!("{path}: the existing file does not parse: {err}"),
                    },
                )])
            }
        };
        // A bare nested `amp` member is the shape this module wrote before
        // the schema was read against it: Amp's settings schema matches only
        // dotted `amp.` keys (beh:amp:48), so the client rejects the file.
        // Writing the flat key beside it would leave the file rejected all
        // the same, and flattening the operator's own object unasked is a
        // rewrite the tool does not own — refused by name, the file left
        // exactly as it was.
        if doc.get("amp").is_some() {
            return Ok(vec![harness::refused(
                &d,
                Refusal {
                    code: RefusalCode::NotFileInstallable,
                    reason: format!(
                        "{path}: the file carries an `amp` member, but Amp's settings schema \
                         matches only dotted `amp.`-prefixed keys (beh:amp:48: \
                         patternProperties \"^amp\\\\.\", additionalProperties: false), so the \
                         client rejects the file — refused by name, not overwritten; flatten \
                         the nested members to dotted keys (e.g. \"amp.mcpServers\") first"
                    ),
                },
            )]);
        }
        match doc.get(OWNED_KEY) {
            None | Some(serde_json::Value::Object(_)) => {}
            Some(_) => {
                return Ok(vec![harness::refused(
                    &d,
                    Refusal {
                        code: RefusalCode::NotFileInstallable,
                        reason: format!(
                            "{path}: {OWNED_KEY} is not an object — refused by name, not \
                             overwritten (the antigravity guard pattern, cw:2035-2080)"
                        ),
                    },
                )])
            }
        }
    }

    // 3. The patch: the tool owns its own server names inside
    //    `amp.mcpServers` — the ones it writes now, plus the names it
    //    believes it wrote before — and nothing else. Every other member of
    //    that object (the operator's own servers) and every other top-level
    //    key, the seven settings the docs call six included, survive
    //    byte-for-byte.
    let mut pairs: Vec<(String, String)> = Vec::with_capacity(entries.len());
    for (name, value) in &entries {
        let rendered = serde_json::to_string(value).map_err(|e| {
            format!("amp's registration for {name:?} could not be serialized: {e}")
        })?;
        pairs.push((name.clone(), rendered));
    }
    let fresh = if pairs.is_empty() {
        format!("\"{OWNED_KEY}\": {{}}")
    } else {
        let body: Vec<String> = pairs
            .iter()
            .map(|(name, rendered)| format!("\"{name}\": {rendered}"))
            .collect();
        format!("\"{OWNED_KEY}\": {{ {} }}", body.join(", "))
    };
    let patch = SectionPatch {
        key: OWNED_KEY.to_string(),
        owned: desired.owned_mcp_names.clone(),
        entries: pairs
            .into_iter()
            .map(|(name, rendered)| Named {
                name: name.clone(),
                text: format!("\"{name}\": {rendered}"),
            })
            .collect(),
        fresh,
        block: None,
    };

    if matches!(scope, Scope::Project { .. }) {
        logger.info(
            "amp workspace servers need `amp mcp approve` before they run",
            &[Attr::string("path", path.clone())],
        );
    }
    Ok(vec![harness::write_patches(&d, &[patch], &skipped, scope, logger)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, Case, contract, quiet};
    use std::fs;

    fn check(bytes: &str) {
        // The registration is the flat dotted member: Amp's settings schema
        // matches only `amp.`-prefixed keys (beh:amp:48), so a nested `amp`
        // object would be rejected by the client.
        assert!(bytes.contains("\"amp.mcpServers\""), "{bytes}");
        let parsed: serde_json::Value =
            serde_json::from_str(&strip_comments(bytes)).unwrap();
        assert!(parsed.get("amp").is_none(), "no nested amp object: {bytes}");
        assert_eq!(
            parsed["amp.mcpServers"]["omega"]["command"],
            "/usr/bin/omega-auto-services"
        );
    }

    #[test]
    fn the_contract_holds_for_amp() {
        contract(
            Case {
                slug: SLUG,
                format: "jsonc",
                mcp_key: "mcpServers",
                filename: "settings.json",
                operator: "{\n  // the operator's own comment\n  \"theme\": \"dark\",\n  \"amp.url\": \"https://amp.example.test\",\n  \"amp.mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n",
                broken: "{\n  \"amp.mcpServers\": {\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn the_operator_s_own_servers_and_amp_siblings_survive() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("settings.json");
        fs::write(
            &path,
            "{\n  // the operator's own comment\n  \"theme\": \"dark\",\n  \"amp.url\": \"https://amp.example.test\",\n  \"amp.mcpPermissions\": [],\n  \"amp.mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\", \"env\": { \"MINE\": \"1\" } }\n  }\n}\n",
        )
        .unwrap();
        let entry = testutil::entry(
            SLUG, "jsonc", &path.to_string_lossy(), "mcpServers", ".amp/settings.json",
        );
        let outcome = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega-auto-services"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcome[0].status, crate::writers::WriteStatus::Updated, "{}", outcome[0].summary());
        let written = fs::read_to_string(&path).unwrap();
        // Every byte outside the member survives, including the comment and
        // the user-or-managed-only `amp.*` siblings, which are top-level
        // dotted keys in the schema's own shape.
        assert!(written.contains("// the operator's own comment"), "{written}");
        assert!(written.contains("\"theme\": \"dark\""), "{written}");
        assert!(written.contains("\"amp.url\": \"https://amp.example.test\""), "{written}");
        assert!(written.contains("\"amp.mcpPermissions\": []"), "{written}");
        let parsed: serde_json::Value = serde_json::from_str(&strip_comments(&written)).unwrap();
        // The operator's own server survives by value.
        assert_eq!(parsed["amp.mcpServers"]["theirs"]["command"], "keep-me");
        assert_eq!(parsed["amp.mcpServers"]["theirs"]["env"]["MINE"], "1");
        assert_eq!(parsed["amp.mcpServers"]["omega"]["command"], "/usr/bin/omega-auto-services");

        // Already-present: the compact member is byte-stable, so the second
        // write changes nothing.
        let again = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega-auto-services"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(again[0].status, crate::writers::WriteStatus::Unchanged, "{}", again[0].summary());
        assert_eq!(fs::read_to_string(&path).unwrap(), written);
    }

    #[test]
    fn a_closed_shape_field_is_reported_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("settings.json");
        let entry = testutil::entry(
            SLUG, "jsonc", &path.to_string_lossy(), "mcpServers", ".amp/settings.json",
        );
        let d = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        let mut want = testutil::desired("/usr/bin/omega-auto-services");
        want.servers[0].disabled = true;
        want.servers[0].timeout_seconds = Some(60);
        want.servers[0]
            .disabled_tools
            .push("dangerous_tool".to_string());
        let outcomes = write(&entry, home.to_str().unwrap(), Platform::Linux, &Scope::User, &want, &quiet()).unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Created);
        assert_eq!(outcomes[0].skipped.len(), 3, "{:?}", outcomes[0].skipped);
        let parsed: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let omega = &parsed["amp.mcpServers"]["omega"];
        assert!(omega.get("disabled").is_none(), "{omega}");
        assert!(omega.get("timeout").is_none(), "{omega}");
        assert!(omega.get("disabled_tools").is_none(), "{omega}");
        assert_eq!(omega["command"], "/usr/bin/omega-auto-services");
    }

    #[test]
    fn a_non_object_mcpServers_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("settings.json");
        fs::write(&path, "{\n  \"amp.mcpServers\": \"not-an-object\"\n}\n").unwrap();
        let entry = testutil::entry(
            SLUG, "jsonc", &path.to_string_lossy(), "mcpServers", ".amp/settings.json",
        );
        let outcome = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcome[0].status, crate::writers::WriteStatus::Refused);
        let refusal = outcome[0].refused.as_ref().expect("a refusal names why");
        assert!(refusal.reason.contains("not an object"), "{}", refusal.reason);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "{\n  \"amp.mcpServers\": \"not-an-object\"\n}\n",
            "the file was consumed"
        );
    }

    /// A file carrying the nested `amp` object — the shape this module wrote
    /// before the settings schema was read against it — is refused by name.
    ///
    /// Amp's settings schema matches only dotted `amp.` keys
    /// (`patternProperties: {"^amp\\."}`, `additionalProperties: false`,
    /// beh:amp:48), so the client rejects a bare `amp` member. Writing the
    /// flat key beside it would leave the file rejected all the same, and
    /// flattening the operator's own object unasked is a rewrite the tool
    /// does not own; the refusal names the migration instead.
    #[test]
    fn a_nested_amp_object_is_refused_by_name_not_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("settings.json");
        let nested = "{\n  \"amp\": { \"mcpServers\": { \"theirs\": { \"command\": \"keep-me\" } } }\n}\n";
        fs::write(&path, nested).unwrap();
        let entry = testutil::entry(
            SLUG, "jsonc", &path.to_string_lossy(), "mcpServers", ".amp/settings.json",
        );
        let outcome = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcome[0].status, crate::writers::WriteStatus::Refused);
        let refusal = outcome[0].refused.as_ref().expect("a refusal names why");
        assert!(refusal.reason.contains("`amp` member"), "{}", refusal.reason);
        assert!(refusal.reason.contains("flatten"), "{}", refusal.reason);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            nested,
            "the file was consumed"
        );
    }
}