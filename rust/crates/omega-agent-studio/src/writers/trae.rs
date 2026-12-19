//! Trae — `.trae/mcp.json`, the PROJECT-only file: the global store is
//! app-held and its format is undocumented.
//!
//! # The contract
//!
//! `WRITABLE-SURFACE.md` Section D item 2 and `PLUGIN-MCP-SURFACE.md` §19
//! (`beh:trae:23,134-135`): only the project `.trae/mcp.json` is established,
//! and only after the operator's Enable-Project-MCP toggle; the global and
//! marketplace channels are GUI, and the global store's internal `mcp.json`
//! format is not documented. The inventory ships the entry with no user-global
//! path for exactly that reason. The module therefore keeps the entry's own
//! stance: **no user-global file exists, and none is guessed**.
//!
//! # Hazards honoured
//!
//! * **A space in the stdio `command` is a documented parse failure**
//!   (`beh:trae:36`: "must not contain spaces, otherwise parsing errors will
//!   occur") — such a registration is skipped by name with the citation,
//!   because writing it would hand the client a file it cannot parse.
//! * **The file is loaded only after Enable-Project-MCP** (`beh:trae:23`) —
//!   the write cannot check the toggle; the outcome names it so a report does
//!   not claim the server is in effect.
//! * **Project config files are executable policy, not inert data**
//!   (`beh:trae:27` warns about untrusted sources) — the project-trust gate
//!   stays `Required`: an untrusted folder's file is refused by name.
//! * The stdio shape is {command, args, env} and only `${workspaceFolder}`
//!   expands (`beh:trae:36,39`) — the shared entry renders exactly those
//!   fields; no variable the client does not support is emitted.

use omega_logging::{Attr, Logger};
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, ProjectTrust, Refusal, RefusalCode, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::{Desired, Skipped, Transport};

/// The inventory slug this module serves.
pub const SLUG: &str = "trae";

/// The descriptor from the settings entry, project-scope only: the entry's
/// user-global path column is empty because the research established none,
/// and the module does not invent one.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    let mut d = Descriptor::resolve(entry, home, platform);
    // The entry ships disabled because no USER-GLOBAL path exists; the
    // project channel IS established (the row's own `project_path`), so the
    // disabled switch is lifted for the project scope only — the empty user
    // path keeps a user-scope write refusing honestly.
    d.enabled = true;
    d.refusal = None;
    d.path = String::new();
    d.raw_path = String::new();
    // The trust gate stays Required: an untrusted project's config is not
    // read, and trae's own docs warn the files are executable policy.
    d.project_trust = ProjectTrust::Required;
    d
}

/// Writes the `.trae/mcp.json` registration at `scope`. A user-scope write
/// refuses by name: the global store is app-held and undocumented.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    let d = descriptor(entry, home, platform);
    if matches!(scope, Scope::User) {
        return Ok(vec![harness::refused(
            &d,
            Refusal {
                code: RefusalCode::NoPathOnPlatform,
                reason: format!(
                    "{}: the global store is app-held and its internal mcp.json format is \
                     undocumented (WRITABLE-SURFACE.md Section D item 2; beh:trae:134-135); \
                     only the project .trae/mcp.json is established, after the operator's \
                     Enable-Project-MCP toggle — the tool does not guess a global path",
                    d.name
                ),
            },
        )]);
    }

    // The space guard: a space in the stdio command is a documented parse
    // failure (beh:trae:36).
    let mut skipped: Vec<Skipped> = Vec::new();
    let mut servers = Vec::new();
    for server in &desired.servers {
        if server.transport == Transport::Stdio && server.command.contains(' ') {
            skipped.push(Skipped {
                what: format!("MCP server {:?} for {}", server.name, d.name),
                reason: format!(
                    "a space in the stdio command is a documented parse failure \
                     (beh:trae:36); the registration was not written — use a full path \
                     without spaces or wrap it in an args array",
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

    if let Scope::Project { root, .. } = scope {
        logger.info(
            "trae reads .trae/mcp.json only after the operator's Enable-Project-MCP toggle",
            &[Attr::string(
                "path",
                harness::join_child(root, &d.project_path),
            )],
        );
    }
    let mut outcome = harness::write(&d, &filtered, scope, logger)?;
    outcome.skipped.extend(skipped);
    Ok(vec![outcome])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, quiet};
    use std::fs;

    fn check(bytes: &str) {
        assert!(bytes.contains("\"mcpServers\""), "{bytes}");
        assert!(bytes.contains("\"omega\""), "{bytes}");
        assert!(bytes.contains("omega-auto-services"), "{bytes}");
    }

    fn project_entry() -> omega_settings::settings::SoftwareTarget {
        // The real trae entry ships no user-global path (defaults.rs): the
        // global store is app-held and undocumented.
        testutil::entry(SLUG, "json", "", "mcpServers", ".trae/mcp.json")
    }

    #[test]
    fn a_user_scope_write_refuses_because_the_global_store_is_app_held() {
        let dir = tempfile::tempdir().unwrap();
        let entry = project_entry();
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
        assert!(refusal.reason.contains("app-held"), "{}", refusal.reason);
        assert!(
            refusal.reason.contains("undocumented"),
            "{}",
            refusal.reason
        );
    }

    #[test]
    fn the_project_file_is_written_only_when_the_folder_is_trusted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        fs::create_dir_all(&root).unwrap();
        let entry = testutil::entry(SLUG, "json", "", "mcpServers", ".trae/mcp.json");
        let d = descriptor(&entry, "/home/op", Platform::Linux);

        let untrusted = write(
            &entry,
            "/home/op",
            Platform::Linux,
            &Scope::Project {
                root: root.to_string_lossy().to_string(),
                trusted: false,
            },
            &testutil::desired("/usr/bin/omega"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(untrusted[0].status, crate::writers::WriteStatus::Refused);
        assert_eq!(
            untrusted[0].refused.as_ref().map(|r| r.code),
            Some(crate::writers::RefusalCode::UntrustedProject)
        );
        assert!(!root.join(".trae").exists());

        let trusted = write(
            &entry,
            "/home/op",
            Platform::Linux,
            &Scope::Project {
                root: root.to_string_lossy().to_string(),
                trusted: true,
            },
            &testutil::desired("/usr/bin/omega-auto-services"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(trusted[0].status, crate::writers::WriteStatus::Created);
        check(&fs::read_to_string(root.join(".trae").join("mcp.json")).unwrap());
    }

    #[test]
    fn a_space_in_the_stdio_command_is_skipped_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        fs::create_dir_all(&root).unwrap();
        let entry = testutil::entry(SLUG, "json", "", "mcpServers", ".trae/mcp.json");
        let mut want = testutil::desired("/usr/bin/my omega bridge");
        want.servers[0].args = vec![];
        let outcomes = write(
            &entry,
            "/home/op",
            Platform::Linux,
            &Scope::Project {
                root: root.to_string_lossy().to_string(),
                trusted: true,
            },
            &want,
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Refused);
        let refusal = outcomes[0].refused.as_ref().expect("a refusal names why");
        assert!(
            refusal.reason.contains("parse failure"),
            "{}",
            refusal.reason
        );
        assert!(
            !root.join(".trae").exists(),
            "the unparseable registration was written"
        );
    }
}
