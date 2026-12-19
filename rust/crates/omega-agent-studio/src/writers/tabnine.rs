//! Tabnine — top-level `mcpServers` in `~/.tabnine/agent/settings.json`, with
//! enablement in a separate file whose flag is set, never deleted.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §27 and `tabnine/behaviours.md:33-34`: the user
//! legacy-CLI settings are `~/.tabnine/agent/settings.json`, carrying a
//! top-level `mcpServers` whose entries are {command, args, env, cwd, timeout
//! (default 600000 ms)} or {url, type, headers}, plus `trust`, `description`,
//! `includeTools`, `excludeTools`. MCP uses a **shallow merge**: workspace
//! and user servers merge, same name → higher scope wins (`beh:tabnine:41,44`).
//!
//! The inventory's tabnine row names `~/.tabnine/mcp_servers.json` — the IDE
//! Agent file, whose project-vs-home precedence is **undocumented**
//! (`beh:tabnine:46`). The contract's table names `~/.tabnine/agent/settings.json`
//! plus the enablement file, and that surface's entry shape IS pinned; the
//! module targets it, derived from the entry's directory, and the mismatch is
//! reported to the inventory's owner.
//!
//! # Hazards honoured
//!
//! * **Set the enablement flag, never delete** (`beh:tabnine:45`: a separate
//!   file `~/.tabnine/agent/mcp-server-enablement.json`; "Servers are enabled
//!   by default"; disabling does not delete config). The enablement file's
//!   *field shape* is not pinned by the research — only its path and its
//!   role. This module therefore never guesses it: a requested disable is
//!   refused by name with the documented CLI channel (`tabnine mcp disable
//!   <name>`) named, and the settings write removes nothing it does not own.
//! * **Shallow merge, same name → higher scope** (Section C3's "rest"): a
//!   workspace entry named `omega` wins over this file; the report says so.
//! * The documented channel is the CLI (`tabnine mcp add`, verdict CLI) —
//!   the file write is the scripting path beside it, and the module names the
//!   CLI in the outcome's report rather than pretending the file is the only
//!   door.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Refusal, RefusalCode, Scope};
use crate::writers::harness::{self, Results, join_child, parent_dir};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "tabnine";

/// The enablement file beside the settings file (`beh:tabnine:45`).
pub const ENABLEMENT_FILE: &str = "mcp-server-enablement.json";

/// The descriptor from the settings entry, retargeted to the user
/// legacy-CLI settings file the contract names.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    let mut d = Descriptor::resolve(entry, home, platform);
    if d.refusal.is_none() && !d.path.is_empty() {
        let dir = parent_dir(&d.path);
        let agent = join_child(&dir, "agent");
        d.path = join_child(&agent, "settings.json");
        d.raw_path = join_child(
            &join_child(&parent_dir(&d.raw_path), "agent"),
            "settings.json",
        );
    }
    d
}

/// The enablement file beside the settings file this module writes: the
/// settings path this module retargets is already `agent/settings.json`, so the
/// enablement file is its sibling — joining `agent` again would name a
/// directory that does not exist.
#[must_use]
pub fn enablement_path(descriptor: &Descriptor) -> String {
    join_child(&parent_dir(&descriptor.path), ENABLEMENT_FILE)
}

/// Writes the `mcpServers` registration at `scope`.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    let d = descriptor(entry, home, platform);

    // A requested disable routes to the enablement file, whose field shape
    // the research does not pin — so it is refused by name with the
    // documented channel, never written as a guess and never a deletion.
    let disabled: Vec<&str> = desired
        .servers
        .iter()
        .filter(|s| s.disabled)
        .map(|s| s.name.as_str())
        .collect();
    if !disabled.is_empty() {
        let names = disabled.join(", ");
        return Ok(vec![harness::refused(
            &d,
            Refusal {
                code: RefusalCode::NotFileInstallable,
                reason: format!(
                    "{}: disabling {names} routes to the enablement file {} whose field shape \
                     the research does not pin (beh:tabnine:45 names the file, not its fields); \
                     the tool refuses to guess a shape and never deletes an entry — use \
                     `tabnine mcp disable <name>`, the documented channel",
                    d.name,
                    enablement_path(&d)
                ),
            },
        )]);
    }

    Ok(vec![harness::write(&d, desired, scope, logger)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, Case, contract, quiet};
    use std::fs;

    fn check(bytes: &str) {
        assert!(bytes.contains("\"mcpServers\""), "{bytes}");
        assert!(bytes.contains("\"omega\""), "{bytes}");
        assert!(bytes.contains("omega-auto-services"), "{bytes}");
    }

    #[test]
    fn the_contract_holds_for_tabnine() {
        contract(
            Case {
                slug: SLUG,
                format: "json",
                mcp_key: "mcpServers",
                filename: "mcp_servers.json",
                operator: "{\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\", \"trust\": true }\n  }\n}\n",
                broken: "{\n  \"mcpServers\": {\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn the_target_is_the_agent_settings_file_not_the_ide_agent_file() {
        let entry = testutil::entry(
            SLUG,
            "json",
            "~/.tabnine/mcp_servers.json",
            "mcpServers",
            "",
        );
        let d = descriptor(&entry, "/home/op", Platform::Linux);
        assert_eq!(
            d.path, "/home/op/.tabnine/agent/settings.json",
            "{}",
            d.raw_path
        );
        assert_eq!(
            enablement_path(&d),
            "/home/op/.tabnine/agent/mcp-server-enablement.json"
        );
    }

    #[test]
    fn a_requested_disable_is_refused_with_the_documented_channel() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let tabnine = home.join(".tabnine");
        fs::create_dir_all(&tabnine).unwrap();
        let entry = testutil::entry(
            SLUG,
            "json",
            &tabnine.join("mcp_servers.json").to_string_lossy(),
            "mcpServers",
            "",
        );
        let mut want = testutil::desired("/usr/bin/omega");
        want.servers[0].disabled = true;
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
        assert!(
            refusal.reason.contains("mcp-server-enablement.json"),
            "{}",
            refusal.reason
        );
        assert!(
            refusal.reason.contains("tabnine mcp disable"),
            "{}",
            refusal.reason
        );
        // Nothing was written, and the enablement file was not guessed.
        assert!(!tabnine.join("agent").exists());
    }
}
