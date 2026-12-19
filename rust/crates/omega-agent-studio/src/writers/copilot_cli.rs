//! Copilot CLI — `mcpServers` in `~/.copilot/mcp-config.json`, under a
//! priority stack this module sits at the bottom of.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §21 (`beh:copilot-cli:33`;
//! `cli-command-reference.md` §MCP server loading priority): user
//! `~/.copilot/mcp-config.json`, workspace `.mcp.json`/`.github/mcp.json`
//! (trusted folders only), the `--additional-mcp-config` flag and plugin
//! servers; priority flag > plugin > workspace > user. `COPILOT_HOME`
//! replaces the whole path (the inventory's note).
//!
//! # Hazards honoured
//!
//! * **Stale permission entries are auto-removed by later writes — lossy by
//!   design, and the tool must not imitate it** (Section C1). This module
//!   removes nothing it does not own: the merge's ownership rule leaves every
//!   entry and every sibling file (`permissions-config.json` and the rest of
//!   `~/.copilot/`) byte-for-byte alone.
//! * **`--additional-mcp-config` > plugin > workspace > user** (Section C3):
//!   a plugin-provided server outranks this file. A report that claims the
//!   registration "is" in effect would be a lie; the outcome names the file
//!   it wrote, which is the honest scope.
//! * An invalid workspace entry is skipped per entry by the client
//!   (`beh:copilot-cli:52`) — the user file this module writes is strict
//!   JSON and the merge refuses what it cannot parse.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "copilot-cli";

/// The descriptor from the settings entry, relocated when `COPILOT_HOME`
/// replaces the whole path (the client's own override).
#[must_use]
pub fn descriptor_relocated(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    copilot_home: Option<&str>,
) -> Descriptor {
    let mut d = Descriptor::resolve(entry, home, platform);
    if let Some(dir) = copilot_home.map(str::trim).filter(|s| !s.is_empty())
        && d.refusal.is_none()
    {
        d.path = crate::writers::harness::join_child(dir, "mcp-config.json");
        d.raw_path = format!("{dir}/mcp-config.json");
    }
    d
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
    write_relocated(
        entry,
        home,
        platform,
        scope,
        desired,
        logger,
        std::env::var("COPILOT_HOME").ok().as_deref(),
    )
}

/// The relocation seam: `copilot_home` is `None` in a hermetic test and
/// `COPILOT_HOME` in production.
pub fn write_relocated(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
    copilot_home: Option<&str>,
) -> Result<Results, String> {
    let d = descriptor_relocated(entry, home, platform, copilot_home);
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
    fn the_contract_holds_for_copilot_cli() {
        contract(
            Case {
                slug: SLUG,
                format: "json",
                mcp_key: "mcpServers",
                filename: "mcp-config.json",
                operator: "{\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n",
                broken: "{\n  \"mcpServers\": {\n}\n",
                check,
            },
            |e, h, p, s, d, l| write_relocated(e, h, p, s, d, l, None),
        );
    }

    #[test]
    fn copilot_home_replaces_the_whole_path() {
        let dir = tempfile::tempdir().unwrap();
        let entry = crate::writers::harness::testutil::entry(
            SLUG,
            "json",
            "~/.copilot/mcp-config.json",
            "mcpServers",
            ".mcp.json",
        );
        let d = descriptor_relocated(
            &entry,
            "/home/op",
            Platform::Linux,
            Some(dir.path().to_str().unwrap()),
        );
        assert_eq!(
            d.path,
            crate::writers::harness::join_child(dir.path().to_str().unwrap(), "mcp-config.json")
        );
    }
}
