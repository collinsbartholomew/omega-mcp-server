//! Junie — `mcpServers` in `~/.junie/mcp/mcp.json`, where the project config
//! is trusted-only and an untrusted project loses MCP servers entirely.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §23 (junie.jetbrains.com docs; `beh:junie:31`):
//! user `~/.junie/mcp/mcp.json`, project `.junie/mcp/mcp.json` (trusted
//! projects only); stdio {command, args[], env{}}, HTTP {url, headers{},
//! timeout, oauth{…}}. The shared `mcpServers` cluster renders the entry.
//!
//! # Hazards honoured
//!
//! * **Project config is trusted-only; an untrusted project loses MCP servers
//!   entirely** (Section A table) — the default write is the user-global file,
//!   and a project-scope write goes through the descriptor's trust gate and is
//!   refused by name when the folder is untrusted.
//! * **Two-file split with no cross-channel precedence** (Section C3's
//!   "rest"): the user file is written; the project file only when the
//!   operator asks for that scope and the folder is trusted.
//! * Unknown keymap/customizations keys are startup warnings only
//!   (`beh:junie:72-74`) — the merge still refuses an unparseable file: the
//!   evidence invariant outranks the client's tolerance.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "junie";

/// The descriptor from the settings entry, unadjusted.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    Descriptor::resolve(entry, home, platform)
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
    Ok(vec![harness::write(&d, desired, scope, logger)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{Case, contract};

    fn check(bytes: &str) {
        assert!(bytes.contains("\"mcpServers\""), "{bytes}");
        assert!(bytes.contains("\"omega\""), "{bytes}");
        assert!(bytes.contains("omega-auto-services"), "{bytes}");
    }

    #[test]
    fn the_contract_holds_for_junie() {
        contract(
            Case {
                slug: SLUG,
                format: "json",
                mcp_key: "mcpServers",
                filename: "mcp.json",
                operator: "{\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n",
                broken: "{\n  \"mcpServers\": \"not-an-object\"\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn an_untrusted_project_write_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let entry = crate::writers::harness::testutil::entry(
            SLUG,
            "json",
            "~/.junie/mcp/mcp.json",
            "mcpServers",
            ".junie/mcp/mcp.json",
        );
        let d = descriptor(&entry, "/home/op", Platform::Linux);
        let outcome = crate::writers::harness::write(
            &d,
            &crate::writers::harness::testutil::desired("/usr/bin/omega"),
            &Scope::Project {
                root: dir.path().to_string_lossy().to_string(),
                trusted: false,
            },
            &crate::writers::harness::testutil::quiet(),
        )
        .unwrap();
        assert_eq!(outcome.status, crate::writers::WriteStatus::Refused);
        assert_eq!(
            outcome.refused.map(|r| r.code),
            Some(crate::writers::RefusalCode::UntrustedProject)
        );
        assert!(!dir.path().join(".junie").exists());
    }
}
