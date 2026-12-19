//! Codex CLI — `[mcp_servers.<name>]` TOML tables in `$CODEX_HOME/config.toml`.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §3 (verified `codex-rs/config/src/mcp_edit.rs:10-29`):
//! `[mcp_servers.<name>]` tables in `$CODEX_HOME/config.toml` (default
//! `~/.codex/config.toml`); stdio {command, args[], env{}} and URL transports
//! {url, headers{}, bearer_token_env_var}. The descriptor's `mcp_servers` row
//! renders one TOML table per server.
//!
//! # Hazards honoured
//!
//! * **Inline `bearer_token` is REFUSED** — `mcp_edit.rs:39-56`: "uses
//!   unsupported `bearer_token`; set `bearer_token_env_var`". A server whose
//!   `extra` carries `bearer_token` is skipped by name; the token travels as
//!   an env-var reference only (write discipline 6).
//! * **No backup/restore — any rewrite is from nothing** (Section A). The
//!   `<path>.bak` this harness leaves beside the file is the tool's own
//!   insurance, and the merge replaces only the tool's own tables: every
//!   other table, key and comment is copied out verbatim.
//! * **Project layer denylisted for provider keys** (`PROJECT_LOCAL_CONFIG_
//!   DENYLIST`, `beh:codex-cli:20-21`): `openai_base_url`, `chatgpt_base_url`,
//!   `model_provider`, `model_providers`, `notify`, `profile`, `otel` and the
//!   `experimental_realtime_*_base_url` keys are refused at project scope —
//!   the client drops them by design, so the tool refuses the write and says
//!   why.
//! * **SSE is not in the verified surface** (the entry's transport list is
//!   stdio + streamable_http); the renderer's transport gate skips it by name.
//! * `CODEX_HOME` relocates the whole directory — the module reads it in its
//!   uniform `write` and exposes the seam for hermetic tests.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Refusal, RefusalCode, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::{Desired, Skipped};

/// The inventory slug this module serves.
pub const SLUG: &str = "codex-cli";

/// The keys `PROJECT_LOCAL_CONFIG_DENYLIST` refuses from a project layer
/// (`beh:codex-cli:20-21`).
const PROJECT_DENYLIST: &[&str] = &[
    "openai_base_url",
    "chatgpt_base_url",
    "model_provider",
    "model_providers",
    "notify",
    "profile",
    "otel",
];

/// Whether a section key is denylisted from a project layer.
fn project_denied(key: &str) -> bool {
    PROJECT_DENYLIST.contains(&key)
        || (key.starts_with("experimental_realtime_") && key.ends_with("_base_url"))
}

/// The descriptor from the settings entry, relocated when `CODEX_HOME` names
/// a different directory (the client's own override).
#[must_use]
pub fn descriptor_relocated(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    codex_home: Option<&str>,
) -> Descriptor {
    let mut d = Descriptor::resolve(entry, home, platform);
    if let Some(dir) = codex_home.map(str::trim).filter(|s| !s.is_empty())
        && d.refusal.is_none()
    {
        let dir = dir.trim_end_matches(['/', '\\']);
        d.path = format!("{dir}/config.toml");
        d.raw_path = format!("{dir}/config.toml");
    }
    d
}

/// Writes the `[mcp_servers.<name>]` tables at `scope`.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    write_relocated(
        entry,
        home,
        platform,
        scope,
        desired,
        logger,
        std::env::var("CODEX_HOME").ok().as_deref(),
    )
}

/// The relocation seam: `codex_home` is `None` in a hermetic test and
/// `CODEX_HOME` in production.
pub fn write_relocated(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
    codex_home: Option<&str>,
) -> Result<Results, String> {
    let d = descriptor_relocated(entry, home, platform, codex_home);

    // The project-layer denylist: a provider/endpoint section at project
    // scope is refused by the client's own design; the tool refuses it too
    // rather than writing a key the client will drop.
    if matches!(scope, Scope::Project { .. }) {
        for section in &desired.sections {
            if project_denied(&section.key) {
                return Ok(vec![harness::refused(
                    &d,
                    Refusal {
                        code: RefusalCode::NotFileInstallable,
                        reason: format!(
                            "{}: section {:?} is on PROJECT_LOCAL_CONFIG_DENYLIST — a project \
                             layer cannot carry provider/endpoint keys (beh:codex-cli:20-21); \
                             write it at user scope",
                            d.name, section.key
                        ),
                    },
                )]);
            }
        }
    }

    // The inline-token refusal: codex rejects `bearer_token` in an
    // mcp_servers table (mcp_edit.rs:39-56).
    let mut skipped: Vec<Skipped> = Vec::new();
    let mut servers = Vec::new();
    for server in &desired.servers {
        if server
            .extra
            .iter()
            .any(|(key, value)| key == "bearer_token" && !value.is_null())
        {
            skipped.push(Skipped {
                what: format!("MCP server {:?} for {}", server.name, d.name),
                reason: format!(
                    "{} refuses an inline bearer_token (mcp_edit.rs:39-56); set \
                     bearer_token_env_var instead — the registration was not written",
                    d.name
                ),
            });
            continue;
        }
        servers.push(server.clone());
    }
    if servers.is_empty() && !skipped.is_empty() && !desired.servers.is_empty() {
        return Ok(vec![harness::all_skipped(&d, &skipped)]);
    }
    let filtered = Desired {
        servers,
        sections: desired.sections.clone(),
        owned_mcp_names: desired.owned_mcp_names.clone(),
    };

    let mut outcome = harness::write(&d, &filtered, scope, logger)?;
    outcome.skipped.extend(skipped);
    Ok(vec![outcome])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, Case, contract, quiet};
    use std::fs;

    fn check(bytes: &str) {
        assert!(bytes.contains("[mcp_servers.omega]"), "{bytes}");
        assert!(bytes.contains("command = "), "{bytes}");
        assert!(bytes.contains("\"bridge\""), "{bytes}");
        assert!(
            !bytes.contains("mcpServers"),
            "TOML tables, not a JSON key: {bytes}"
        );
    }

    #[test]
    fn the_contract_holds_for_codex_cli() {
        contract(
            Case {
                slug: SLUG,
                format: "toml",
                mcp_key: "mcp_servers",
                filename: "config.toml",
                operator: "model = \"gpt-6\"\n\n[model_providers.myprovider]\nname = \"Mine\"\nbase_url = \"https://example.test/v1\"\n\n[tui]\nnotifications = true\n",
                broken: "model = \"gpt-6\"\n[mcp_servers.omega\n",
                check,
            },
            |e, h, p, s, d, l| write_relocated(e, h, p, s, d, l, None),
        );
    }

    #[test]
    fn the_omega_table_is_replaced_in_place_and_other_tables_survive() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("config.toml");
        // `mcp_servers.omega` is the table the tool wrote last time: this write
        // replaces it where it stands, and `theirs` — the operator's own — is
        // never in the tool's owned list, so it is never touched.
        fs::write(
            &path,
            "model = \"gpt-6\"\n\n[model_providers.myprovider]\nname = \"Mine\"\nbase_url = \"https://example.test/v1\"\n\n[mcp_servers.theirs]\ncommand = \"keep-me\"\n\n[mcp_servers.omega]\ncommand = \"outdated\"\n\n[tui]\nnotifications = true\n",
        )
        .unwrap();
        let entry = testutil::entry(
            SLUG,
            "toml",
            &path.to_string_lossy(),
            "mcp_servers",
            ".codex/config.toml",
        );
        let d = descriptor_relocated(&entry, home.to_str().unwrap(), Platform::Linux, None);
        let want = testutil::desired("/usr/bin/omega-auto-services");
        let outcome = harness::write(&d, &want, &Scope::User, &quiet()).unwrap();
        assert_eq!(outcome.status, crate::writers::WriteStatus::Updated);
        let written = fs::read_to_string(&path).unwrap();
        // The tool-owned table was replaced in place...
        assert!(written.contains("[mcp_servers.omega]"), "{written}");
        assert!(written.contains("omega-auto-services"), "{written}");
        // ...every other table, key and the operator's ordering survive.
        assert!(!written.contains("outdated"), "{written}");
        assert!(written.contains("model = \"gpt-6\""), "{written}");
        assert!(
            written.contains("[model_providers.myprovider]"),
            "{written}"
        );
        assert!(
            written.contains("base_url = \"https://example.test/v1\""),
            "{written}"
        );
        assert!(written.contains("[mcp_servers.theirs]"), "{written}");
        assert!(written.contains("[tui]"), "{written}");
        assert!(written.contains("notifications = true"), "{written}");
    }

    #[test]
    fn codex_home_relocates_the_whole_directory() {
        let dir = tempfile::tempdir().unwrap();
        let entry = testutil::entry(
            SLUG,
            "toml",
            "~/.codex/config.toml",
            "mcp_servers",
            ".codex/config.toml",
        );
        let d = descriptor_relocated(
            &entry,
            "/home/op",
            Platform::Linux,
            Some(dir.path().to_str().unwrap()),
        );
        assert_eq!(
            d.path,
            format!(
                "{}/config.toml",
                dir.path().to_string_lossy().trim_end_matches('/')
            )
        );
    }

    #[test]
    fn an_inline_bearer_token_is_skipped_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("config.toml");
        let entry = testutil::entry(SLUG, "toml", &path.to_string_lossy(), "mcp_servers", "");
        let mut want = testutil::desired("/usr/bin/omega");
        want.servers[0].extra.push((
            "bearer_token".to_string(),
            serde_json::json!("inline-secret"),
        ));
        let outcomes = write_relocated(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &want,
            &quiet(),
            None,
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Refused);
        let refusal = outcomes[0].refused.as_ref().expect("a refusal names why");
        assert!(
            refusal.reason.contains("bearer_token"),
            "{}",
            refusal.reason
        );
        assert!(!path.exists(), "the refused write landed on disk");
    }

    #[test]
    fn a_provider_key_at_project_scope_is_refused_by_the_denylist() {
        let dir = tempfile::tempdir().unwrap();
        let entry = testutil::entry(
            SLUG,
            "toml",
            "~/.codex/config.toml",
            "mcp_servers",
            ".codex/config.toml",
        );
        let d = descriptor_relocated(&entry, "/home/op", Platform::Linux, None);
        let want = Desired {
            sections: vec![crate::writers::render::SectionSpec {
                key: "model_providers".to_string(),
                value: serde_json::json!({"mine": {"base_url": "https://example.test"}}),
            }],
            ..Default::default()
        };
        let outcomes = write_relocated(
            &entry,
            "/home/op",
            Platform::Linux,
            &Scope::Project {
                root: dir.path().to_string_lossy().to_string(),
                trusted: true,
            },
            &want,
            &quiet(),
            None,
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Refused);
        assert!(
            outcomes[0]
                .refused
                .as_ref()
                .expect("a refusal names why")
                .reason
                .contains("PROJECT_LOCAL_CONFIG_DENYLIST")
        );
    }
}
