//! Warp — `mcpServers` written to **both** files: `~/.warp/.mcp.json` for the
//! app and `~/.warp_cli/.mcp.json` for the CLI.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §29 (`beh:warp:17,43`; docs.warp.dev
//! /terminal/settings/file-locations and /agents/cli/configuration): the app
//! reads `~/.warp/.mcp.json` — the home-directory path on every platform,
//! shared by Stable and Preview channels — and the CLI reads only
//! `~/.warp_cli/.mcp.json`. Same `mcpServers` format.
//!
//! # Hazards honoured
//!
//! * **The two are independent trees; the CLI detects no project-scoped MCP
//!   files** (Section A table, Outliers §3 — "a real routing gap"). A write
//!   to one says nothing about the other, so this module writes both and
//!   returns one outcome per file: a report that named only the app file
//!   would hide the CLI's absence, and vice versa.
//! * **Credentials never migrate between the trees** (`/tui-migrate-setup`
//!   copies definitions but never credentials or OAuth state, `beh:warp:44`)
//!   — each file carries the registration only, no secret material.
//! * The CLI hot-reloads (invalid value → log + default; unparsable file →
//!   defaults, `beh:warp:21`) — the merge still refuses an unparsable file:
//!   a client that falls back to defaults is not a client whose broken file
//!   the tool may consume (write discipline 4).

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope, expand_path};
use crate::writers::harness::{self, Results};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "warp";

/// The CLI's own file: the second, independent tree.
const CLI_MCP_JSON: &str = "~/.warp_cli/.mcp.json";

/// The descriptor for the app tree — the entry's own path.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    Descriptor::resolve(entry, home, platform)
}

/// The descriptor for the CLI tree: `~/.warp_cli/.mcp.json`, derived from the
/// same home. When no home can be resolved the descriptor refuses with the
/// path empty — a guessed CLI path is worse than none.
#[must_use]
pub fn cli_descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    let mut d = descriptor(entry, home, platform);
    if d.refusal.is_none()
        && let Some(expanded) = expand_path(CLI_MCP_JSON, home)
    {
        d.path = expanded;
        d.raw_path = CLI_MCP_JSON.to_string();
    }
    d
}

/// Writes the `mcpServers` registration to **both** trees, one outcome per
/// file.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    let app = descriptor(entry, home, platform);
    let cli = cli_descriptor(entry, home, platform);
    // The CLI tree is user-global only: the CLI detects no project-scoped MCP
    // files (beh:warp:20), so a project-scope request writes the app file and
    // refuses the CLI one by name rather than inventing a project path.
    let cli_scope = match scope {
        Scope::Project { .. } => Scope::User,
        user => user.clone(),
    };
    let app_outcome = harness::write(&app, desired, scope, logger)?;
    let cli_outcome = if matches!(scope, Scope::Project { .. }) {
        harness::refused(
            &cli,
            crate::writers::descriptor::Refusal {
                code: crate::writers::descriptor::RefusalCode::NoPathOnPlatform,
                reason: format!(
                    "{} CLI tree: the CLI detects no project-scoped MCP files (beh:warp:20); \
                     the project-scope write went to the app file and the CLI file was left \
                     alone",
                    app.name
                ),
            },
        )
    } else {
        harness::write(&cli, desired, &cli_scope, logger)?
    };
    Ok(vec![app_outcome, cli_outcome])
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

    #[test]
    fn the_contract_holds_for_the_app_tree() {
        // The engine drives the module's uniform write, which returns two
        // outcomes; the app tree is the first. The CLI tree has its own test.
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        fs::create_dir_all(&home).unwrap();
        let entry = testutil::entry(
            SLUG,
            "json",
            &home.join(".warp").join(".mcp.json").to_string_lossy(),
            "mcpServers",
            "",
        );
        let outcomes = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega-auto-services"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(outcomes.len(), 2, "one outcome per tree");
        assert_eq!(outcomes[0].status, crate::writers::WriteStatus::Created);
        assert_eq!(outcomes[1].status, crate::writers::WriteStatus::Created);
        check(&fs::read_to_string(&outcomes[0].path).unwrap());
        check(&fs::read_to_string(&outcomes[1].path).unwrap());
        assert_ne!(
            outcomes[0].path, outcomes[1].path,
            "the trees are independent"
        );
        assert!(
            outcomes[1].path.ends_with(".warp_cli/.mcp.json"),
            "{}",
            outcomes[1].path
        );

        // Already-present: both trees unchanged.
        let again = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega-auto-services"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(again[0].status, crate::writers::WriteStatus::Unchanged);
        assert_eq!(again[1].status, crate::writers::WriteStatus::Unchanged);

        // Merge: the app file's operator keys survive, both backups land.
        fs::write(
            &outcomes[0].path,
            "{\n  \"theme\": \"dark\",\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\" }\n  }\n}\n",
        )
        .unwrap();
        let merged = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega-auto-services"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(merged[0].status, crate::writers::WriteStatus::Updated);
        let written = fs::read_to_string(&outcomes[0].path).unwrap();
        check(&written);
        assert!(written.contains("\"theme\": \"dark\""), "{written}");
        assert!(
            written.contains("\"theirs\": { \"command\": \"keep-me\" }"),
            "{written}"
        );
        assert_eq!(
            fs::read_to_string(format!("{}.bak", outcomes[0].path)).unwrap(),
            format!(
                "{{\n  \"theme\": \"dark\",\n  \"mcpServers\": {{\n    \"theirs\": {{ \"command\": \"keep-me\" }}\n  }}\n}}\n"
            )
        );

        // Refuse: an unparsable app file is left exactly as it was.
        let broken = "{\n  \"mcpServers\": {\n}\n";
        fs::write(&outcomes[0].path, broken).unwrap();
        let refused = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &testutil::desired("/usr/bin/omega-auto-services"),
            &quiet(),
        )
        .unwrap();
        assert_eq!(refused[0].status, crate::writers::WriteStatus::Refused);
        assert_eq!(fs::read_to_string(&outcomes[0].path).unwrap(), broken);
    }
}
