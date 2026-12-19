//! Kilo Code — the `mcp` map with a local/remote union whose `command`
//! carries command+args in ONE array.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §6 (verified `packages/core/src/v1/config/mcp.ts`;
//! vendored checkout `repos-src/kilo-code`): local
//! `{type:"local", command: [cmd, arg…], cwd, environment (alias env),
//! enabled, timeout}`, remote `{type:"remote", url, headers{}, oauth, enabled,
//! timeout}`. The global files deep-merge in read order
//! `kilo.jsonc`, `kilo.json`, `opencode.jsonc`, `opencode.json`, `config.json`
//! — the contract's table names the same list: the first existing file is
//! written, else the first name is created.
//!
//! # Hazards honoured
//!
//! * **`null` is a delete sentinel that propagates to every layered file**
//!   (Section C3) — the tool never emits a null: an entry is written or the
//!   owned name is removed by the merge's own ownership rule, and removal
//!   touches nothing the caller did not declare owned.
//! * **`$schema` auto-injection rewrites the file on first load** (Section
//!   C1) — the fixture itself carries `$schema`; the merge leaves it alone
//!   because the tool does not own it, and a client-inserted `$schema` never
//!   makes the second write differ from the first (the already-present state
//!   survives it).
//! * **SSE is not in the schema** (the entry's transports are local stdio +
//!   remote URL) — an SSE registration is skipped by name.
//! * **The MCP timeout default is unresolved** (Section D item 7: 5000 ms
//!   schema comment vs 30 000 ms behaviours row) — the tool emits no timeout;
//!   a `timeout_seconds` on a server is reported, not guessed.
//! * Invalid JSONC is fatal **per source** and the rest of the chain still
//!   loads (`beh:kilo-code:58-59`) — the merge still refuses the unparseable
//!   file: the evidence invariant outranks the client's per-source tolerance.

use std::path::Path;

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope};
use crate::writers::harness::{self, Results, join_child, parent_dir};
use crate::writers::merge::{Named, SectionPatch};
use crate::writers::render::{self, Desired, ServerSpec, Skipped, Transport};

/// The inventory slug this module serves.
pub const SLUG: &str = "kilo-code";

/// The five global file names in read order (PLUGIN-MCP-SURFACE.md §6); the
/// first existing one is written, else the first is created.
pub const CANDIDATES: [&str; 5] = [
    "kilo.jsonc",
    "kilo.json",
    "opencode.jsonc",
    "opencode.json",
    "config.json",
];

/// The descriptor from the settings entry, retargeted to the first existing
/// candidate in the entry's directory.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    let mut d = Descriptor::resolve(entry, home, platform);
    if d.refusal.is_none() && !d.path.is_empty() {
        let dir = parent_dir(&d.path);
        for name in CANDIDATES {
            let candidate = join_child(&dir, name);
            if Path::new(&candidate).exists() {
                d.path = candidate;
                d.raw_path = join_child(&parent_dir(&d.raw_path), name);
                break;
            }
        }
        // None exists: the entry's own path (kilo.jsonc, the first candidate)
        // stands as the fresh target.
    }
    d
}

/// One server's registration in kilo's union, as a `"name": value` pair.
///
/// `command` carries command+args in ONE array (`type:"local"`); a remote
/// server carries `url` + `headers` (`type:"remote"`). The environment field
/// is the schema's own `environment`; `env` is its documented alias and the
/// shared cluster's spelling, so both are accepted as input and the canonical
/// one is emitted.
///
/// The value is serialized **compact** (`serde_json::to_string`), not pretty:
/// the merge's section-append path reindents a multi-line rendered section,
/// which would store the operator's first append flattened and make the
/// second write a formatting change instead of the already-present no-op.
/// Compact text has no continuation lines for the reindent to move, so the
/// entry is byte-stable across writes in every path: fresh, append and
/// replace. (Amp's nested member takes the same decision for the same
/// reason.)
fn render_entry(server: &ServerSpec) -> String {
    let mut value = serde_json::Map::new();
    match server.transport {
        Transport::Stdio => {
            value.insert("type".to_string(), serde_json::json!("local"));
            let mut command = vec![serde_json::json!(server.command)];
            command.extend(server.args.iter().map(|arg| serde_json::json!(arg)));
            value.insert("command".to_string(), serde_json::Value::Array(command));
            let env: serde_json::Map<String, serde_json::Value> = server
                .env
                .iter()
                .map(|(k, v)| (k.clone(), serde_json::json!(v)))
                .collect();
            if !env.is_empty() {
                value.insert("environment".to_string(), serde_json::Value::Object(env));
            }
        }
        Transport::Sse | Transport::StreamableHttp => {
            value.insert("type".to_string(), serde_json::json!("remote"));
            if let Some(url) = &server.url {
                value.insert("url".to_string(), serde_json::json!(url));
            }
            let headers: serde_json::Map<String, serde_json::Value> = server
                .headers
                .iter()
                .map(|(k, v)| (k.clone(), serde_json::json!(v)))
                .collect();
            if !headers.is_empty() {
                value.insert("headers".to_string(), serde_json::Value::Object(headers));
            }
        }
    }
    // Set the flag, never delete: a disabled server is `enabled: false`, and
    // kilo honours it at load (packages/opencode/src/mcp/index.ts:491).
    if server.disabled {
        value.insert("enabled".to_string(), serde_json::json!(false));
    }
    for (key, extra_value) in &server.extra {
        value.insert(key.clone(), extra_value.clone());
    }
    format!(
        "{}: {}",
        serde_json::Value::String(server.name.clone()),
        serde_json::to_string(&serde_json::Value::Object(value))
            .unwrap_or_else(|_| "null".to_string())
    )
}

/// Writes the `mcp` registrations at `scope`.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    let d = descriptor(entry, home, platform);

    let mut skipped: Vec<Skipped> = Vec::new();
    let mut entries: Vec<Named> = Vec::new();
    for server in &desired.servers {
        if server.transport == Transport::Sse {
            skipped.push(Skipped {
                what: format!("MCP server {:?} for {}", server.name, d.name),
                reason: format!(
                    "{}'s schema has no SSE arm (local stdio + remote URL only, \
                     PLUGIN-MCP-SURFACE.md §6); the registration was not written",
                    d.name
                ),
            });
            continue;
        }
        if server.timeout_seconds.is_some() {
            skipped.push(Skipped {
                what: format!("MCP server {:?} timeout for {}", server.name, d.name),
                reason: format!(
                    "the MCP timeout default is unresolved (5000 ms schema comment vs \
                     30 000 ms behaviours row, WRITABLE-SURFACE.md Section D item 7); \
                     the tool emits no timeout rather than guessing one",
                ),
            });
        }
        entries.push(Named {
            name: server.name.clone(),
            text: render_entry(server),
        });
    }
    if entries.is_empty() && !skipped.is_empty() && !desired.servers.is_empty() {
        return Ok(vec![harness::all_skipped(&d, &skipped)]);
    }

    let mut owned: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    for name in &desired.owned_mcp_names {
        if !owned.contains(name) {
            owned.push(name.clone());
        }
    }
    let fresh = if entries.is_empty() {
        String::new()
    } else {
        let body = entries
            .iter()
            .map(|e| format!("    {}", e.text.replace('\n', "\n    ")))
            .collect::<Vec<_>>()
            .join(",\n");
        format!("\"mcp\": {{\n{body}\n  }}")
    };

    let mut patches = vec![SectionPatch {
        key: "mcp".to_string(),
        owned,
        entries,
        fresh,
        block: None,
    }];
    // The caller's provider/model sections ride the generic renderer with the
    // key blanked: kilo's same file carries opencode-style `provider` blocks
    // (PLUGIN-MCP-SURFACE.md §6.5), and they are top-level sections.
    let (blanked, sections) = harness::sections_only(&d, desired);
    let rendered_sections = render::render(&blanked, &sections);
    patches.extend(rendered_sections.patches);
    skipped.extend(rendered_sections.skipped);

    // `write_patches` carries `skipped` into every outcome it returns.
    Ok(vec![harness::write_patches(
        &d, &patches, &skipped, scope, logger,
    )?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, Case, contract, quiet};
    use std::fs;

    /// The command the shared contract scenario writes, and the one `check`
    /// asserts back. It was written out twice — once in
    /// `the_contract_holds_for_kilo_code`'s `desired(...)` and once inside
    /// `check` — so the two could drift, and they did: `check` asserted
    /// `/usr/bin/omega-auto-services` while a test that declared its own
    /// `/usr/bin/omega` failed on a name it had never asked for. One name, one
    /// place.
    const CAMPAIGN_COMMAND: &str = "/usr/bin/omega-auto-services";

    /// The assertions `check` makes, with the command the caller asked the
    /// writer to register named rather than assumed.
    fn check_at(bytes: &str, command: &str) {
        assert!(bytes.contains("\"mcp\""), "the key must be mcp: {bytes}");
        assert!(bytes.contains("\"omega\""), "{bytes}");
        // The command carries command+args in ONE array. Kilo's file is
        // JSONC, so the comments are stripped before the strict parse.
        let parsed: serde_json::Value =
            serde_json::from_str(&crate::writers::merge::strip_json_comments(bytes)).unwrap();
        let command_array = parsed["mcp"]["omega"]["command"]
            .as_array()
            .unwrap_or_else(|| panic!("command must be ONE array: {bytes}"));
        assert_eq!(command_array[0], command, "{bytes}");
        assert_eq!(command_array[1], "bridge", "{bytes}");
        assert_eq!(command_array[2], "mcp", "{bytes}");
        assert_eq!(parsed["mcp"]["omega"]["type"], "local", "{bytes}");
    }

    /// The shared contract's assertions: the campaign binary is what the
    /// contract scenario writes.
    fn check(bytes: &str) {
        check_at(bytes, CAMPAIGN_COMMAND);
    }

    #[test]
    fn the_contract_holds_for_kilo_code() {
        contract(
            Case {
                slug: SLUG,
                format: "jsonc",
                mcp_key: "mcp",
                filename: "kilo.jsonc",
                operator: "{\n  \"$schema\": \"https://opencode.ai/config.json\",\n  \"provider\": {\n    \"mine\": { \"name\": \"Mine\" }\n  },\n  \"mcp\": {\n    \"theirs\": { \"type\": \"local\", \"command\": [\"keep-me\"] }\n  }\n}\n",
                broken: "{\n  \"mcp\": {\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn the_first_existing_candidate_is_the_target() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let cfg = home.join(".config").join("kilo");
        fs::create_dir_all(&cfg).unwrap();
        // kilo.json exists ahead of the later candidates but after kilo.jsonc,
        // which does not: kilo.jsonc is first in read order, so it wins only
        // when it exists. Here it does not, and kilo.json is the target.
        fs::write(cfg.join("kilo.json"), "{\n  \"theme\": \"dark\"\n}\n").unwrap();
        let entry = testutil::entry(
            SLUG,
            "jsonc",
            &cfg.join("kilo.jsonc").to_string_lossy(),
            "mcp",
            "kilo.jsonc",
        );
        let d = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        assert_eq!(d.path, cfg.join("kilo.json").to_string_lossy().to_string());

        // With kilo.jsonc present too, the first candidate wins.
        fs::write(cfg.join("kilo.jsonc"), "{}\n").unwrap();
        let d2 = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        assert_eq!(
            d2.path,
            cfg.join("kilo.jsonc").to_string_lossy().to_string()
        );
    }

    #[test]
    fn the_schema_member_and_the_operator_s_provider_survive() {
        // The command this test registers, which is deliberately not the
        // campaign binary: the assertions must answer to what was written, not
        // to a name copied from a neighbouring test.
        const OWN_COMMAND: &str = "/usr/bin/omega";
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("kilo.jsonc");
        fs::write(
            &path,
            "{\n  // the operator's own comment\n  \"$schema\": \"https://opencode.ai/config.json\",\n  \"provider\": {\n    \"mine\": { \"name\": \"Mine\" }\n  }\n}\n",
        )
        .unwrap();
        let entry = testutil::entry(SLUG, "jsonc", &path.to_string_lossy(), "mcp", "kilo.jsonc");
        let outcomes = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired(OWN_COMMAND),
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Updated);
        let written = fs::read_to_string(&path).unwrap();
        // The JSONC comment, the auto-injected $schema and the operator's
        // provider block all survive; the tool's entry lands beside them.
        assert!(
            written.contains("// the operator's own comment"),
            "{written}"
        );
        assert!(written.contains("$schema"), "{written}");
        assert!(
            written.contains("\"mine\": { \"name\": \"Mine\" }"),
            "{written}"
        );
        check_at(&written, OWN_COMMAND);

        // Already-present WITH the client-inserted $schema in place: the
        // second write is still a no-op.
        let again = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired(OWN_COMMAND),
            &quiet(),
        )
        .unwrap();
        assert_eq!(
            again[0].status,
            crate::writers::WriteStatus::Unchanged,
            "{}",
            again[0].summary()
        );
    }

    #[test]
    fn an_sse_registration_is_skipped_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let entry = testutil::entry(
            SLUG,
            "jsonc",
            &home.join("kilo.jsonc").to_string_lossy(),
            "mcp",
            "kilo.jsonc",
        );
        let d = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        let mut want = testutil::desired("/usr/bin/omega");
        want.servers[0].transport = Transport::Sse;
        want.servers[0].url = Some("https://example.test/sse".to_string());
        let outcomes = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &want,
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Refused);
        assert!(
            outcomes[0]
                .refused
                .as_ref()
                .expect("a refusal names why")
                .reason
                .contains("SSE"),
            "{:?}",
            outcomes[0].refused
        );
        assert!(!home.join("kilo.jsonc").exists());
    }
}
