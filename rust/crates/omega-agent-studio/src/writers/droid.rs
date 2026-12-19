//! Droid — `mcp` definitions in `~/.factory/mcp.json`, where org-locked
//! names are add-only and the org `mcpPolicy` always wins.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §15 and `droid/behaviours.md:50`
//! (/docs/harness/mcp#configuration-file): `mcp.json` at three levels — user
//! `~/.factory/mcp.json`, folder `.factory/mcp.json`, project
//! `.factory/mcp.json`; **one definition per server name**; org-managed
//! servers and the MCP policy always take precedence. The inventory's droid
//! row names `~/.factory/settings.json` — that is the `customModels` file
//! (behaviours.md:41); the MCP definitions live in the sibling `mcp.json`
//! the contract's table names, so the module retargets within the entry's
//! directory and the mismatch is reported to the inventory's owner.
//!
//! # Hazards honoured
//!
//! * **Objects are locked keys — add, never edit, an org-locked name**
//!   (Section C3; behaviours.md:45 "Objects, locked keys — keys defined
//!   higher are locked (MCP server definitions)"). The merge's ownership rule
//!   is the file-level half of that: the tool owns only the names the caller
//!   declares (its own `omega`), and every other definition — an org-locked
//!   name the operator's file mirrors — survives byte-for-byte, edited by
//!   nothing.
//! * **Org `mcpPolicy` always wins** (behaviours.md:92): an allowlist-only
//!   gate matched by host/command, empty-with-enforcement blocks all. No file
//!   write can lift it; the report says so rather than claiming the server is
//!   in effect.
//! * **Unreadable/malformed config**: the client logs and treats org policy as
//!   unavailable (behaviours.md:47); the tool refuses the file instead of
//!   writing past it.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope};
use crate::writers::harness::{self, Results, with_file_name};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "droid";

/// The MCP definitions file, beside the entry's settings.json.
const MCP_FILE: &str = "mcp.json";

/// The key the contract's table names for the definitions.
const MCP_KEY: &str = "mcp";

/// The descriptor from the settings entry, retargeted to the sibling
/// `mcp.json` and its `mcp` definitions key.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    let mut d = Descriptor::resolve(entry, home, platform);
    if d.refusal.is_none() && !d.path.is_empty() {
        d.path = with_file_name(&d.path, MCP_FILE);
        d.raw_path = with_file_name(&d.raw_path, MCP_FILE);
        d.mcp_key = MCP_KEY.to_string();
    }
    d
}

/// Writes the `mcp` definitions at `scope`.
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
        assert!(bytes.contains("\"mcp\""), "the key must be mcp: {bytes}");
        assert!(bytes.contains("\"omega\""), "{bytes}");
        assert!(bytes.contains("omega-auto-services"), "{bytes}");
    }

    #[test]
    fn the_contract_holds_for_droid() {
        contract(
            Case {
                slug: SLUG,
                format: "json",
                mcp_key: "mcpServers",
                filename: "mcp.json",
                operator: "{\n  \"mcp\": {\n    \"org-locked\": { \"command\": \"keep-me\", \"args\": [\"stay\"] }\n  }\n}\n",
                broken: "{\n  \"mcp\": [\n]\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn an_org_locked_name_is_added_around_never_edited() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("mcp.json");
        let original =
            "{\n  \"mcp\": {\n    \"org-locked\": { \"command\": \"keep-me\" }\n  }\n}\n";
        fs::write(&path, original).unwrap();
        let entry = testutil::entry(
            SLUG,
            "json",
            &home.join("settings.json").to_string_lossy(),
            "mcpServers",
            ".factory/mcp.json",
        );
        let d = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        // The entry's settings.json is retargeted to the sibling mcp.json.
        assert_eq!(d.path, path.to_string_lossy().to_string(), "{}", d.raw_path);
        let outcome = harness::write(
            &d,
            &testutil::desired("/usr/bin/omega"),
            &Scope::User,
            &testutil::quiet(),
        )
        .unwrap();
        assert_eq!(outcome.status, crate::writers::WriteStatus::Updated);
        let written = fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&written).unwrap();
        // The locked definition survived byte-for-byte inside its own text;
        // the tool's entry was added beside it.
        assert_eq!(parsed["mcp"]["org-locked"]["command"], "keep-me");
        assert!(
            written.contains("\"org-locked\": { \"command\": \"keep-me\" }"),
            "{written}"
        );
        assert!(parsed["mcp"]["omega"]["command"].is_string());
        // And the tool does not own it: it is not in managed, so a later
        // write removes nothing.
        assert!(outcome.managed.contains(&"omega".to_string()));
        assert!(!outcome.managed.contains(&"org-locked".to_string()));
        assert!(outcome.removed.is_empty());
    }
}
