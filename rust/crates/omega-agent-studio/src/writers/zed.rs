//! Zed — `context_servers` in `settings.json`, the one client whose top-level
//! MCP key is not `mcpServers`.
//!
//! # The contract
//!
//! `WRITABLE-SURFACE.md` Section A: settings.json lives at
//! `~/.config/zed/settings.json` on macOS **and** Linux — not
//! `~/Library/Application Support/Zed`, which is data only (citation: Zed's
//! own `crates/paths/src/paths.rs:64-65,122-142`). The inventory's darwin
//! column carries the Application Support path, so this module overrides the
//! Darwin column from the entry; the override is reported to the inventory's
//! owner rather than silently propagated.
//!
//! Writing an `mcpServers`-shaped blob into Zed's settings.json is a broken
//! connection (`PLUGIN-MCP-SURFACE.md` Outliers §1), so the key is the
//! descriptor's own `context_servers` and nothing in this module names a key
//! of its own.
//!
//! # Hazards honoured
//!
//! * **Objects merge key-by-key, lists replace** (Section A). The merge is
//!   `crate::writers::merge`'s byte-span merge; this module rewrites no list
//!   and touches no byte it does not own.
//! * **A parse failure keeps the previous good content in the store — the
//!   file on disk is not what is in effect** (Section A). The harness refuses
//!   an unparseable file rather than writing a second copy of a truth the
//!   client will ignore; `settings_backup.json` is one generation and is
//!   never read (Section C1).
//! * **JSON with `//` comments is allowed** (Section A), so the format is
//!   widened to JSONC: a commented settings.json merges with the operator's
//!   comments intact instead of being refused.
//! * Project settings are gated by `session.trust_all_worktrees` (default
//!   false) — the entry ships no project path, and the descriptor's
//!   project-trust gate is the universal rule; an untrusted project file is
//!   refused by name.
//! * The `theme` key is not established in the research (Section D item 12);
//!   this module never writes it.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{ConfigFormat, Descriptor, Platform, Scope, expand_path};
use crate::writers::harness::{self, Results};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "zed";

/// The path the contract establishes on macOS and Linux alike.
const SETTINGS_JSON: &str = "~/.config/zed/settings.json";

/// The descriptor from the settings entry, with Zed's two adjustments: the
/// Darwin path override and the JSONC widening.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    let mut d = Descriptor::resolve(entry, home, platform);
    if d.refusal.is_none() {
        // The inventory's darwin column names the data-only Application
        // Support directory; the contract and Zed's own paths.rs name
        // ~/.config/zed/settings.json on every platform but Windows.
        if platform == Platform::Darwin {
            if let Some(expanded) = expand_path(SETTINGS_JSON, home) {
                d.path = expanded;
                d.raw_path = SETTINGS_JSON.to_string();
            }
        }
        // Zed's settings.json allows `//` comments; a strict-JSON merge would
        // refuse the operator's commented file the client reads fine.
        d.format = ConfigFormat::Jsonc;
    }
    d
}

/// Writes Zed's `context_servers` registration at `scope`.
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
        assert!(
            bytes.contains("\"context_servers\""),
            "the key must be context_servers: {bytes}"
        );
        assert!(
            !bytes.contains("mcpServers"),
            "an mcpServers blob in Zed settings is a broken connection: {bytes}"
        );
        assert!(bytes.contains("\"omega\""), "{bytes}");
        assert!(bytes.contains("omega-auto-services"), "{bytes}");
    }

    #[test]
    fn the_contract_holds_for_zed() {
        contract(
            Case {
                slug: SLUG,
                format: "json",
                mcp_key: "context_servers",
                filename: "settings.json",
                operator: "{\n  // my own comment\n  \"theme\": \"dark\",\n  \"context_servers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n",
                broken: "{\n  \"theme\": \"dark\",\n  \"context_servers\": {\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn the_darwin_column_is_overridden_to_the_config_path() {
        let dir = tempfile::tempdir().unwrap();
        let entry = testutil::entry(
            SLUG,
            "json",
            "~/Library/Application Support/Zed/settings.json",
            "context_servers",
            "",
        );
        let d = descriptor(&entry, "/home/op", Platform::Darwin);
        assert_eq!(
            d.path, "/home/op/.config/zed/settings.json",
            "{}",
            d.raw_path
        );
        // The Linux column already names the contract path and stands.
        let linux = descriptor(&entry, "/home/op", Platform::Linux);
        assert_eq!(
            linux.path,
            "/home/op/Library/Application Support/Zed/settings.json"
        );
    }

    #[test]
    fn a_commented_settings_json_merges_with_the_comment_intact() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let path = home.join("settings.json");
        fs::write(
            &path,
            "{\n  // the operator's own comment\n  \"theme\": \"dark\"\n}\n",
        )
        .unwrap();
        let entry = testutil::entry(SLUG, "json", &path.to_string_lossy(), "context_servers", "");
        let d = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        let outcome = harness::write(
            &d,
            &testutil::desired("/usr/bin/omega-auto-services"),
            &Scope::User,
            &testutil::quiet(),
        )
        .unwrap();
        assert_eq!(
            outcome.status,
            crate::writers::WriteStatus::Updated,
            "{}",
            outcome.summary()
        );
        let written = fs::read_to_string(&path).unwrap();
        assert!(
            written.contains("// the operator's own comment"),
            "{written}"
        );
        assert!(written.contains("\"theme\": \"dark\""), "{written}");
        check(&written);
    }

    #[test]
    fn a_project_write_is_refused_by_name_not_fallen_back_to_the_user_file() {
        let dir = tempfile::tempdir().unwrap();
        // The real Zed entry ships no project path (defaults.rs), so a
        // project-scope write must refuse rather than write the user file.
        let entry = testutil::entry(
            SLUG,
            "json",
            "~/.config/zed/settings.json",
            "context_servers",
            "",
        );
        let d = descriptor(&entry, "/home/op", Platform::Linux);
        let outcome = harness::write(
            &d,
            &testutil::desired("/usr/bin/omega"),
            &Scope::Project {
                root: dir.path().to_string_lossy().to_string(),
                trusted: true,
            },
            &testutil::quiet(),
        )
        .unwrap();
        assert_eq!(outcome.status, crate::writers::WriteStatus::Refused);
        let refusal = outcome.refused.expect("a refusal names why");
        assert!(
            refusal.reason.contains("project-scoped"),
            "{}",
            refusal.reason
        );
    }
}
