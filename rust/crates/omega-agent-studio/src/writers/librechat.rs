//! LibreChat — `mcpServers` in `librechat.yaml`, the PROJECT-ROOT file under
//! a **strict schema** that rejects unknown keys and exits 1.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §35 (verified `packages/api/src/admin/reentry.ts:68`
//! `MCP_SERVER_SECTIONS = ['mcpServers', 'mcpConfig']`; `docs/mcp-overrides.md`)
//! and the upstream e2e configs (`e2e/config/librechat.real.yaml`,
//! `librechat.example.yaml`): the `mcpServers` map in `librechat.yaml`
//! (`CONFIG_PATH` relocates it), entries stdio {type: "stdio", command, args,
//! env, title, description, timeout} or remote {type?, url, headers, proxy,
//! timeout}. The entry's own note: the file has **no home-directory
//! location**, so no per-platform config path exists — the module keeps that
//! stance and writes the project file only.
//!
//! # Hazards honoured
//!
//! * **Strict schema — unknown keys are rejected, logging the full issue list
//!   and exiting 1** unless `CONFIG_BYPASS_VALIDATION=true` (`beh:librechat:14`).
//!   The module emits only the keys the cited sources establish (type,
//!   command, args, env, url, headers, proxy, timeout, title, description,
//!   plus the caller's `extra`, which is by definition a key the schema
//!   accepts) and reports every dropped field by name. A key it cannot place
//!   is a key that would take the server down.
//! * **The timeout is named in milliseconds** (`librechat.example.yaml`:
//!   "timeout: 60000 # 1 minute timeout") while the shared spec names seconds
//!   — the module converts explicitly; a silent unit error would be a wrong
//!   write.
//! * **Admin tombstones can hide a server** (`docs/mcp-overrides.md:9-11,
//!   56-62`), and stdio servers can never be hidden — a file write can be
//!   masked by an admin overlay; the report names the file it wrote, which is
//!   the honest scope. There is no per-server disable key in the file, so a
//!   requested disable is reported, not written.
//! * **No folder-trust gate exists client-side** — LibreChat is a server app
//!   and `librechat.yaml` is its config, not an IDE workspace file; the
//!   discipline-7 trust list does not name it, so the project write is not
//!   trust-gated (the descriptor's `NotRequired` override says so).

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, ProjectTrust, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::merge::{Named, SectionPatch};
use crate::writers::render::{self, Desired, ServerSpec, Skipped, Transport};

/// The inventory slug this module serves.
pub const SLUG: &str = "librechat";

/// The keys the cited sources establish for a registration. Anything else is
/// a key the strict schema rejects.
const ESTABLISHED_KEYS: &[&str] = &[
    "type",
    "command",
    "args",
    "env",
    "url",
    "headers",
    "proxy",
    "timeout",
    "title",
    "description",
];

/// The descriptor from the settings entry, project-scope only: the entry
/// ships disabled because no home-directory location exists, and the project
/// channel is the established one.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    let mut d = Descriptor::resolve(entry, home, platform);
    d.enabled = true;
    d.refusal = None;
    d.path = String::new();
    d.raw_path = String::new();
    // No client-side trust gate: a server app's config file is not an IDE
    // workspace file (the discipline-7 trust list does not name LibreChat).
    d.project_trust = ProjectTrust::NotRequired;
    d
}

/// One server's registration as a YAML mapping block under its name, in the
/// keys the strict schema accepts.
fn render_entry(server: &ServerSpec, skipped: &mut Vec<Skipped>) -> Option<String> {
    let mut lines: Vec<String> = vec![format!("{}:", server.name)];
    let push = |lines: &mut Vec<String>, key: &str, value: &str| {
        lines.push(format!("  {key}: {value}"));
    };
    match server.transport {
        Transport::Stdio => {
            push(&mut lines, "type", "stdio");
            if server.command.trim().is_empty() {
                skipped.push(Skipped {
                    what: format!("MCP server {:?} for librechat", server.name),
                    reason: "a stdio registration needs a command; it was not written".to_string(),
                });
                return None;
            }
            push(&mut lines, "command", &quoted(&server.command));
            if !server.args.is_empty() {
                lines.push("  args:".to_string());
                for arg in &server.args {
                    lines.push(format!("    - {}", quoted(arg)));
                }
            }
            if !server.env.is_empty() {
                lines.push("  env:".to_string());
                for (key, value) in &server.env {
                    lines.push(format!("    {key}: {}", quoted(value)));
                }
            }
        }
        Transport::Sse | Transport::StreamableHttp => {
            let Some(url) = server.url.as_ref().filter(|u| !u.trim().is_empty()) else {
                skipped.push(Skipped {
                    what: format!("MCP server {:?} for librechat", server.name),
                    reason: "a remote registration needs a url; it was not written".to_string(),
                });
                return None;
            };
            push(&mut lines, "type", server.transport.wire());
            push(&mut lines, "url", &quoted(url));
            if !server.headers.is_empty() {
                lines.push("  headers:".to_string());
                for (key, value) in &server.headers {
                    lines.push(format!("    {key}: {}", quoted(value)));
                }
            }
        }
    }
    if server.disabled {
        skipped.push(Skipped {
            what: format!("MCP server {:?} disabled flag for librechat", server.name),
            reason: "librechat hides servers through the admin tombstone API, not a file key, \
                     and stdio servers can never be hidden (docs/mcp-overrides.md:9-11,56-62); \
                     the flag was not written"
                .to_string(),
        });
    }
    if let Some(timeout) = server.timeout_seconds {
        // The client's own unit, converted explicitly: 60000 is one minute
        // (librechat.example.yaml).
        push(
            &mut lines,
            "timeout",
            &(timeout.saturating_mul(1000)).to_string(),
        );
    }
    for (key, value) in &server.extra {
        if !ESTABLISHED_KEYS.contains(&key.as_str()) {
            // The caller declared it a key the client's schema accepts; the
            // strict schema is the arbiter and it exits 1 on a wrong key, so
            // an unestablished key is rendered only because the caller owns
            // the claim — reported here so the report carries it.
            skipped.push(Skipped {
                what: format!("extra key {key:?} on {:?} for librechat", server.name),
                reason: "rendered because the caller declared it schema-accepted; the strict \
                         schema rejects unknown keys and exits 1 (beh:librechat:14)"
                    .to_string(),
            });
        }
        if let Ok(text) = serde_json::to_string(value) {
            push(&mut lines, key, &text);
        }
    }
    Some(lines.join("\n"))
}

/// A YAML scalar, quoted unless it is plainly a bare string.
fn quoted(value: &str) -> String {
    if value.is_empty() {
        return "\"\"".to_string();
    }
    let reserved = matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
    );
    let special = value.parse::<f64>().is_ok()
        || value.starts_with([
            '*', '&', '!', '|', '>', '{', '[', '#', '\'', '"', '%', '@', '`',
        ])
        || value.contains(": ")
        || value.contains(" #")
        || value.ends_with(':');
    if reserved || special {
        serde_json::Value::String(value.to_string()).to_string()
    } else {
        value.to_string()
    }
}

/// Writes the `mcpServers` registrations at `scope`.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    write_relocated(entry, home, platform, scope, desired, logger, None)
}

/// The relocation seam: `config_path` is `CONFIG_PATH` — the operator's own
/// relocation of the file — and `None` in the project-root default.
pub fn write_relocated(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
    config_path: Option<&str>,
) -> Result<Results, String> {
    let d = descriptor(entry, home, platform);
    if matches!(scope, Scope::User) && config_path.is_none() {
        return Ok(vec![harness::refused(
            &d,
            crate::writers::descriptor::Refusal {
                code: crate::writers::descriptor::RefusalCode::NoPathOnPlatform,
                reason: format!(
                    "{}: librechat.yaml is a PROJECT-ROOT file with no home-directory \
                     location (the inventory's own note; PLUGIN-MCP-SURFACE.md §35); write it \
                     at project scope, or set CONFIG_PATH to relocate it",
                    d.name
                ),
            },
        )]);
    }

    let mut skipped: Vec<Skipped> = Vec::new();
    let mut entries: Vec<Named> = Vec::new();
    for server in &desired.servers {
        if !d.accepts(server.transport) {
            skipped.push(Skipped {
                what: format!("MCP server {:?} for {}", server.name, d.name),
                reason: format!(
                    "{} accepts {} but not {}",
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
        if let Some(text) = render_entry(server, &mut skipped) {
            entries.push(Named {
                name: server.name.clone(),
                text,
            });
        }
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
            .map(|e| e.text.replace('\n', "\n  "))
            .collect::<Vec<_>>()
            .join("\n");
        format!("mcpServers:\n  {body}")
    };

    let mut patches = vec![SectionPatch {
        key: "mcpServers".to_string(),
        owned,
        entries,
        fresh,
        block: None,
    }];
    // The caller's sections (endpoints.custom and friends) ride the generic
    // YAML renderer with the key blanked.
    let (blanked, sections) = harness::sections_only(&d, desired);
    let rendered_sections = render::render(&blanked, &sections);
    patches.extend(rendered_sections.patches);
    skipped.extend(rendered_sections.skipped);

    let mut d = d;
    if let Some(path) = config_path.map(str::trim).filter(|s| !s.is_empty()) {
        // CONFIG_PATH is the operator's own relocation; it names the file, so
        // the write targets it directly at user scope.
        d.path = path.to_string();
        d.raw_path = path.to_string();
        skipped.push(Skipped {
            what: "CONFIG_PATH relocation".to_string(),
            reason: format!(
                "the write targeted the CONFIG_PATH file {path} rather than a project root"
            ),
        });
        return harness::write_patches(&d, &patches, &skipped, &Scope::User, logger)
            .map(|o| vec![o]);
    }

    Ok(vec![harness::write_patches(
        &d, &patches, &skipped, scope, logger,
    )?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, quiet};
    use std::fs;

    fn check(bytes: &str) {
        assert!(bytes.contains("mcpServers:"), "{bytes}");
        assert!(bytes.contains("omega:"), "{bytes}");
        assert!(bytes.contains("type: stdio"), "{bytes}");
        assert!(bytes.contains("command:"), "{bytes}");
        // The strict schema's keys only: no shared-cluster key that librechat
        // does not know would take the server down (exit 1).
        assert!(!bytes.contains("disabled"), "{bytes}");
        assert!(!bytes.contains("disabled_tools"), "{bytes}");
    }

    fn project_write(
        entry: &omega_settings::settings::SoftwareTarget,
        root: &str,
        want: &Desired,
    ) -> crate::writers::harness::Results {
        write(
            entry,
            "/home/op",
            Platform::Linux,
            &Scope::Project {
                root: root.to_string(),
                trusted: true,
            },
            want,
            &quiet(),
        )
        .unwrap()
    }

    #[test]
    fn the_project_file_is_written_and_the_strict_keys_hold() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("site");
        fs::create_dir_all(&root).unwrap();
        fs::write(
            root.join("librechat.yaml"),
            "version: 1.2.0\ncache: true\n# the operator's own comment\n",
        )
        .unwrap();
        let entry = testutil::entry(SLUG, "yaml", "", "mcpServers", "librechat.yaml");
        let outcomes = project_write(
            &entry,
            root.to_str().unwrap(),
            &testutil::desired("/usr/bin/omega"),
        );
        assert_eq!(
            outcomes[0].status,
            crate::writers::WriteStatus::Updated,
            "{}",
            outcomes[0].summary()
        );
        let written = fs::read_to_string(root.join("librechat.yaml")).unwrap();
        check(&written);
        // The operator's own document survives byte-for-byte.
        assert!(written.contains("version: 1.2.0"), "{written}");
        assert!(written.contains("cache: true"), "{written}");
        assert!(
            written.contains("# the operator's own comment"),
            "{written}"
        );

        // Already-present.
        let again = project_write(
            &entry,
            root.to_str().unwrap(),
            &testutil::desired("/usr/bin/omega"),
        );
        assert_eq!(
            again[0].status,
            crate::writers::WriteStatus::Unchanged,
            "{}",
            again[0].summary()
        );
        assert_eq!(
            fs::read_to_string(root.join("librechat.yaml")).unwrap(),
            written
        );
    }

    #[test]
    fn a_user_scope_write_refuses_because_there_is_no_home_location() {
        let dir = tempfile::tempdir().unwrap();
        let entry = testutil::entry(SLUG, "yaml", "", "mcpServers", "librechat.yaml");
        let outcomes = write(
            &entry,
            dir.path().to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Refused);
        let refusal = outcomes[0].refused.as_ref().expect("a refusal names why");
        assert!(
            refusal.reason.contains("PROJECT-ROOT"),
            "{}",
            refusal.reason
        );
    }

    #[test]
    fn an_unparseable_yaml_is_refused_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("site");
        fs::create_dir_all(&root).unwrap();
        let broken = "version: 1.2.0\nmcpServers: [\n";
        fs::write(root.join("librechat.yaml"), broken).unwrap();
        let entry = testutil::entry(SLUG, "yaml", "", "mcpServers", "librechat.yaml");
        let outcomes = project_write(
            &entry,
            root.to_str().unwrap(),
            &testutil::desired("/usr/bin/omega"),
        );
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Refused);
        assert_eq!(
            fs::read_to_string(root.join("librechat.yaml")).unwrap(),
            broken
        );
    }

    #[test]
    fn config_path_relocates_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let relocated = dir.path().join("elsewhere").join("librechat.yaml");
        fs::create_dir_all(relocated.parent().unwrap()).unwrap();
        let entry = testutil::entry(SLUG, "yaml", "", "mcpServers", "librechat.yaml");
        let outcomes = write_relocated(
            &entry,
            "/home/op",
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega"),
            &quiet(),
            Some(relocated.to_str().unwrap()),
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Created);
        assert_eq!(outcomes[0].path, relocated.to_string_lossy().to_string());
        check(&fs::read_to_string(&relocated).unwrap());
    }

    #[test]
    fn the_timeout_is_converted_to_milliseconds_explicitly() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("site");
        fs::create_dir_all(&root).unwrap();
        let entry = testutil::entry(SLUG, "yaml", "", "mcpServers", "librechat.yaml");
        let mut want = testutil::desired("/usr/bin/omega");
        want.servers[0].timeout_seconds = Some(60);
        let outcomes = project_write(&entry, root.to_str().unwrap(), &want);
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Created);
        let written = fs::read_to_string(root.join("librechat.yaml")).unwrap();
        // 60 s is 60000 ms — the client's own unit (librechat.example.yaml).
        assert!(written.contains("timeout: 60000"), "{written}");
    }
}
