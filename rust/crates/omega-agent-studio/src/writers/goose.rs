//! Goose — the `extensions:` YAML sequence, with `cmd`/`envs`/`uri` field
//! names, **no SSE**, and the client's own corrupt-file write path named as
//! the counter-example this module must not imitate.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §43 (`beh:goose:84-88`;
//! `documentation/docs/guides/config-files.md:131-147`): goose's MCP client
//! registration is the `extensions:` block of `<config_dir>/config.yaml` —
//! "A new MCP server is a YAML edit, not a separate file to write". Per
//! extension: `name`, `type` ∈ builtin|platform|stdio|streamable_http,
//! `cmd` + `args` + `env_keys` + `envs` (stdio) or `uri` + `headers`
//! (streamable_http), `enabled`, `timeout` (seconds), `available_tools`.
//! The chain's last entry — the user's `config.yaml` — "is where changes will
//! be written" (`beh:goose:23`), which is exactly the file the descriptor
//! names.
//!
//! # Hazards honoured
//!
//! * **The client's own write path treats a corrupt user file as an empty
//!   mapping and silently overwrites** (`beh:goose:30`; `WRITABLE-SURFACE.md`
//!   Section A: "snapshot and stop, never imitate it"). The harness refuses
//!   an unparseable file by name and leaves the bytes untouched; the
//!   `<path>.bak` beside a successful write is the snapshot the client never
//!   takes.
//! * **SSE is not supported** — "migrate old SSE configurations to
//!   `streamable_http`" (`beh:goose:85`). The entry's transport list carries
//!   no SSE and this module skips an SSE registration by name with that
//!   citation.
//! * **`extensions` is a sequence, not a map**: the merge's sequence path
//!   (`yaml_seq_children`) replaces the tool's item in place — a second
//!   install never duplicates it — and the operator's own items survive
//!   byte-for-byte because the tool owns only the names it declares.
//! * Env plumbing is `envs` (a literal map) — a GUI-launched goose inherits
//!   none of the shell's exports (`beh:goose:78`), so the registration
//!   carries the values the caller put in the spec, never a bare name.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::merge::{Named, SectionPatch};
use crate::writers::render::{self, Desired, ServerSpec, Skipped, Transport};

/// The inventory slug this module serves.
pub const SLUG: &str = "goose";

/// One server's registration as a sequence item: the `- `-led lines with
/// `name` as a field, in goose's own field names.
fn render_item(server: &ServerSpec) -> String {
    let mut lines: Vec<String> = vec![format!("- name: {}", yaml_scalar(&server.name))];
    match server.transport {
        Transport::Stdio => {
            lines.push("  type: stdio".to_string());
            lines.push(format!("  cmd: {}", yaml_scalar(&server.command)));
            if !server.args.is_empty() {
                lines.push("  args:".to_string());
                for arg in &server.args {
                    lines.push(format!("    - {}", yaml_scalar(arg)));
                }
            }
            if !server.env.is_empty() {
                lines.push("  envs:".to_string());
                for (key, value) in &server.env {
                    lines.push(format!("    {}: {}", key, yaml_scalar(value)));
                }
            }
        }
        Transport::Sse | Transport::StreamableHttp => {
            lines.push("  type: streamable_http".to_string());
            if let Some(url) = &server.url {
                lines.push(format!("  uri: {}", yaml_scalar(url)));
            }
            if !server.headers.is_empty() {
                lines.push("  headers:".to_string());
                for (key, value) in &server.headers {
                    lines.push(format!("    {}: {}", key, yaml_scalar(value)));
                }
            }
        }
    }
    // goose's own flag, spelled `enabled` — not the shared cluster's
    // `disabled`: set the flag, never delete.
    lines.push(format!("  enabled: {}", !server.disabled));
    if let Some(timeout) = server.timeout_seconds {
        lines.push(format!("  timeout: {timeout}"));
    }
    for (key, value) in &server.extra {
        lines.push(format!("  {}: {}", key, yaml_value(value)));
    }
    lines.join("\n")
}

/// One `extra` value as a YAML scalar: a string takes the same quoting rules
/// as every other scalar, a number or boolean renders as itself, and anything
/// else renders as a quoted JSON literal.
fn yaml_value(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => yaml_scalar(text),
        serde_json::Value::Null => "null".to_string(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        other => serde_json::Value::String(other.to_string()).to_string(),
    }
}

/// A YAML scalar, quoted when a bare one would be misread. (The renderer's
/// own scalers are private; this is the same rule, kept here so goose's item
/// lines are self-contained.)
fn yaml_scalar(value: &str) -> String {
    if value.is_empty() {
        return "\"\"".to_string();
    }
    let looks_number = value.parse::<f64>().is_ok();
    let reserved = matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
    );
    let special = value.starts_with([
        '*', '&', '!', '|', '>', '{', '[', '#', '\'', '"', '%', '@', '`',
    ]) || value.contains(": ")
        || value.contains(" #")
        || value.ends_with(':');
    if looks_number || reserved || special {
        serde_json::Value::String(value.to_string()).to_string()
    } else {
        value.to_string()
    }
}

/// Writes the `extensions:` registrations at `scope`.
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
                    "{} does not support SSE — \"migrate old SSE configurations to \
                     streamable_http\" (beh:goose:85); the registration was not written",
                    d.name
                ),
            });
            continue;
        }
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
        entries.push(Named {
            name: server.name.clone(),
            text: render_item(server),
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
            .map(|e| e.text.replace('\n', "\n  "))
            .collect::<Vec<_>>()
            .join("\n");
        format!("extensions:\n  {body}")
    };

    let mut patches = vec![SectionPatch {
        key: "extensions".to_string(),
        owned,
        entries,
        fresh,
        block: None,
    }];
    // The caller's sections (goose's `active_provider` and friends) ride the
    // generic YAML renderer with the key blanked.
    let (blanked, sections) = harness::sections_only(&d, desired);
    let rendered_sections = render::render(&blanked, &sections);
    patches.extend(rendered_sections.patches);
    skipped.extend(rendered_sections.skipped);

    Ok(vec![harness::write_patches(
        &d, &patches, &skipped, scope, logger,
    )?])
}

/// The descriptor from the settings entry, unadjusted: the entry's path is
/// the chain's last entry, which is where changes land (`beh:goose:23`).
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    Descriptor::resolve(entry, home, platform)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, Case, contract, quiet};
    use std::fs;

    fn check(bytes: &str) {
        assert!(bytes.contains("extensions:"), "{bytes}");
        assert!(bytes.contains("- name: omega"), "{bytes}");
        assert!(bytes.contains("type: stdio"), "{bytes}");
        assert!(
            bytes.contains("cmd: "),
            "goose names the executable `cmd`: {bytes}"
        );
        assert!(!bytes.contains("command:"), "{bytes}");
        assert!(
            !bytes.contains("env:"),
            "goose names the environment `envs`: {bytes}"
        );
        // Exactly one omega item: the sequence replaced, never duplicated.
        assert_eq!(bytes.matches("- name: omega").count(), 1, "{bytes}");
    }

    const OPERATOR: &str = "# the operator's own comment\nactive_provider: openai\nproviders:\n  openai:\n    model: gpt-6\nextensions:\n  - name: theirs\n    type: stdio\n    cmd: keep-me\n";
    #[test]
    fn the_contract_holds_for_goose() {
        contract(
            Case {
                slug: SLUG,
                format: "yaml",
                mcp_key: "extensions",
                filename: "config.yaml",
                operator: OPERATOR,
                broken: "extensions: [\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn the_omega_item_is_replaced_not_duplicated_and_the_operator_s_items_survive() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("config.yaml");
        fs::write(&path, OPERATOR).unwrap();
        let entry = testutil::entry(SLUG, "yaml", &path.to_string_lossy(), "extensions", "");
        let d = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        let outcome = harness::write(
            &d,
            &testutil::desired("/usr/bin/omega"),
            &Scope::User,
            &quiet(),
        )
        .unwrap();
        assert_eq!(
            outcome.status,
            crate::writers::WriteStatus::Updated,
            "{}",
            outcome.summary()
        );
        let written = fs::read_to_string(&path).unwrap();
        check(&written);
        // The operator's own item, comment, provider and active provider all
        // survive byte-for-byte.
        assert!(
            written.contains("# the operator's own comment"),
            "{written}"
        );
        assert!(written.contains("active_provider: openai"), "{written}");
        assert!(written.contains("cmd: keep-me"), "{written}");
        assert!(written.contains("- name: theirs"), "{written}");

        // A second install is the already-present state: still one omega item.
        let again = harness::write(
            &d,
            &testutil::desired("/usr/bin/omega"),
            &Scope::User,
            &quiet(),
        )
        .unwrap();
        assert_eq!(
            again.status,
            crate::writers::WriteStatus::Unchanged,
            "{}",
            again.summary()
        );
        assert_eq!(
            fs::read_to_string(&path)
                .unwrap()
                .matches("- name: omega")
                .count(),
            1
        );
    }

    #[test]
    fn a_corrupt_config_is_refused_never_treated_as_empty() {
        // The client's own write path treats a corrupt user file as an empty
        // mapping and silently overwrites (beh:goose:30). This module does
        // the opposite: snapshot (refuse) and stop.
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("config.yaml");
        let corrupt = "extensions:\n  - name: omega\n   type: stdio\n  bad-indent: [\n";
        fs::write(&path, corrupt).unwrap();
        let entry = testutil::entry(SLUG, "yaml", &path.to_string_lossy(), "extensions", "");
        let d = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        let outcome = harness::write(
            &d,
            &testutil::desired("/usr/bin/omega"),
            &Scope::User,
            &quiet(),
        )
        .unwrap();
        assert_eq!(
            outcome.status,
            crate::writers::WriteStatus::Refused,
            "{}",
            outcome.summary()
        );
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            corrupt,
            "the only copy was consumed"
        );
        assert!(
            !std::path::Path::new(&format!("{}.bak", path.display())).exists(),
            "a refused write leaves no backup: nothing was overwritten"
        );
    }

    #[test]
    fn sse_is_excluded_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let entry = testutil::entry(
            SLUG,
            "yaml",
            &home.join("config.yaml").to_string_lossy(),
            "extensions",
            "",
        );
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
        let refusal = outcomes[0].refused.as_ref().expect("a refusal names why");
        assert!(refusal.reason.contains("SSE"), "{}", refusal.reason);
        assert!(!home.join("config.yaml").exists());
    }

    #[test]
    fn a_remote_registration_uses_uri_not_url() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("config.yaml");
        let entry = testutil::entry(SLUG, "yaml", &path.to_string_lossy(), "extensions", "");
        let mut want = testutil::desired("/usr/bin/omega");
        want.servers[0].transport = Transport::StreamableHttp;
        want.servers[0].url = Some("https://example.test/mcp".to_string());
        let outcomes = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &want,
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Created);
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains("type: streamable_http"), "{written}");
        assert!(
            written.contains("uri: https://example.test/mcp"),
            "{written}"
        );
        assert!(
            !written.contains("url:"),
            "goose says uri, not url: {written}"
        );
    }
}
