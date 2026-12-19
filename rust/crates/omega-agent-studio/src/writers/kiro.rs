//! Kiro — `mcpServers` in `~/.kiro/settings/mcp.json`, where same-name
//! entries override completely and a lower-scope `disabled:true` suppresses.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §20 (kiro.dev/docs/mcp/configuration;
//! `beh:kiro:30-32`): the global file is `~/.kiro/settings/mcp.json`, the
//! workspace copy `.kiro/settings/mcp.json`, local entries
//! {command, args[], env{}, disabled, autoApprove[], disabledTools[],
//! timeout}. The shared `mcpServers` cluster renders the entry.
//!
//! # Hazards honoured
//!
//! * **Same-name entries override completely** (Agent > Workspace > Global,
//!   Section C3) — a workspace entry named `omega` would defeat this write.
//!   Nothing the user-global writer does can prevent that; the report names
//!   it. What the writer *can* do is never touch an entry it does not own:
//!   the merge's ownership rule leaves every other name byte-for-byte alone.
//! * **A lower-scope `disabled:true` SUPPRESSES the same name from a higher
//!   scope** (Section C3) — so this module never writes `disabled: true` for
//!   a server the caller did not mark disabled, and a disable the caller did
//!   ask for lands as the entry's own flag (set the flag, never delete, write
//!   discipline 5).
//! * The org IdP `identityProvider{}` block lives in the user file only —
//!   this module never writes it and never removes it.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "kiro";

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
    fn the_contract_holds_for_kiro() {
        contract(
            Case {
                slug: SLUG,
                format: "json",
                mcp_key: "mcpServers",
                filename: "mcp.json",
                operator: "{\n  \"identityProvider\": { \"issuer\": \"https://id.example.test\" },\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n",
                broken: "{\n  \"mcpServers\": [\n]\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn a_same_name_the_tool_does_not_own_is_never_touched() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let path = home.join("mcp.json");
        std::fs::write(
            &path,
            "{\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\", \"disabled\": true }\n  }\n}\n",
        )
        .unwrap();
        let entry = crate::writers::harness::testutil::entry(
            SLUG,
            "json",
            &path.to_string_lossy(),
            "mcpServers",
            "",
        );
        let d = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        let outcome = crate::writers::harness::write(
            &d,
            &crate::writers::harness::testutil::desired("/usr/bin/omega"),
            &Scope::User,
            &crate::writers::harness::testutil::quiet(),
        )
        .unwrap();
        assert_eq!(outcome.status, crate::writers::WriteStatus::Updated);
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        // The operator's disabled entry keeps its flag; the tool added its own.
        assert_eq!(parsed["mcpServers"]["theirs"]["command"], "keep-me");
        assert_eq!(parsed["mcpServers"]["theirs"]["disabled"], true);
        assert!(parsed["mcpServers"]["omega"]["command"].is_string());
    }
}
