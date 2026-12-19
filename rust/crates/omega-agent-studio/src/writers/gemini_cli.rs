//! Gemini CLI — `mcpServers` in `~/.gemini/settings.json`.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §12 (verified in-repo: `packages/core/src/config/
//! config.ts:300-306`, `agents/types.ts:260-263`): the `mcpServers` map in
//! `~/.gemini/settings.json`, workspace `.gemini/settings.json` loaded only
//! when trusted. The shared entry shape (stdio `command`/`args`/`env`, remote
//! `url`/`headers`) is the cluster the descriptor's `mcpServers` row renders.
//!
//! # Hazards honoured
//!
//! * **Workspace settings load ONLY when trusted; writes to an untrusted
//!   workspace exit 52** (Section A table). The default write is the
//!   user-global file; a project-scope write goes through the descriptor's
//!   trust gate and is refused by name when the folder is untrusted — the
//!   writer never lands in a file the client exits on.
//! * **No base-URL channel exists** (Section B1) — the module writes the MCP
//!   registration only; a provider section would be the operator's own
//!   knowledge, and the gap is reported, not papered over.
//! * Invalid JSON is collected as startup warnings, not a crash
//!   (`beh:gemini-cli:19`) — but the merge still refuses an unparseable file:
//!   a warning the client logs is not a licence for the tool to consume the
//!   only copy (write discipline 4).

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "gemini-cli";

/// The descriptor from the settings entry, unadjusted: the entry's path,
/// format and key are exactly the contract's.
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
    use crate::writers::harness::testutil::{self, Case, contract};
    use std::fs;

    fn check(bytes: &str) {
        assert!(bytes.contains("\"mcpServers\""), "{bytes}");
        assert!(bytes.contains("\"omega\""), "{bytes}");
        assert!(bytes.contains("omega-auto-services"), "{bytes}");
    }

    #[test]
    fn the_contract_holds_for_gemini_cli() {
        contract(
            Case {
                slug: SLUG,
                format: "json",
                mcp_key: "mcpServers",
                filename: "settings.json",
                operator: "{\n  \"theme\": \"dark\",\n  \"context\": \"FILE_DISCOVERY\",\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n",
                broken: "{\n  \"mcpServers\": {\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn an_untrusted_project_write_is_refused_and_exit_52_is_avoided() {
        let dir = tempfile::tempdir().unwrap();
        let entry = testutil::entry(
            SLUG,
            "json",
            "~/.gemini/settings.json",
            "mcpServers",
            ".gemini/settings.json",
        );
        let d = descriptor(&entry, "/home/op", Platform::Linux);
        let outcome = harness::write(
            &d,
            &testutil::desired("/usr/bin/omega"),
            &Scope::Project {
                root: dir.path().to_string_lossy().to_string(),
                trusted: false,
            },
            &testutil::quiet(),
        )
        .unwrap();
        assert_eq!(outcome.status, crate::writers::WriteStatus::Refused);
        assert_eq!(
            outcome.refused.map(|r| r.code),
            Some(crate::writers::RefusalCode::UntrustedProject)
        );
        assert!(
            !dir.path().join(".gemini").exists(),
            "an untrusted workspace's file was written; the client would exit 52 on it"
        );
    }
}
