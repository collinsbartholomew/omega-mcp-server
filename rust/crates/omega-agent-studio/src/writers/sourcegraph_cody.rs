//! Sourcegraph Cody — **status, not a writer**: the `cody.mcpServers` entry
//! schema is unverified.
//!
//! # Why this module refuses
//!
//! `WRITABLE-SURFACE.md` Section A ("the clients whose MCP surface is
//! established but shape-unverified") and Section D item 6: `cody.mcpServers`
//! exists — an object, default `{}`, contributed by `vscode/package.json`
//! (`PLUGIN-MCP-SURFACE.md` §26) — but **the per-server shape is not in the
//! docs read**, and state/concurrency is untraced. Section A's rule is
//! explicit: "These ship **status, not a writer** until a source establishes
//! the surface. Writing into a shape you have not read is how a tool breaks a
//! client."
//!
//! Two further facts point the same way:
//!
//! * the registration is a **VS Code settings key**, not a file Cody owns —
//!   the inventory ships no path for it, and the descriptor's own refusal
//!   (no path on any platform) stands;
//! * a wrong write into the host editor's settings would take the editor's
//!   whole configuration, not just Cody's section, down with it.
//!
//! The module's contribution is the honest status: the key, the file the
//! operator would edit, and the citation that names what is missing. When a
//! source pins the entry shape, this module grows a writer; until then it
//! reports.

use omega_logging::{Attr, Logger};
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Refusal, RefusalCode, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "sourcegraph-cody";

/// The descriptor from the settings entry. The entry ships no path (the
/// registration is a VS Code settings key, not a file Cody owns), so the
/// descriptor refuses on its own terms; this module's status stands on top of
/// that refusal.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    Descriptor::resolve(entry, home, platform)
}

/// Reports the status. Nothing is written, at any scope: the entry schema is
/// unverified and the file is the host editor's settings, not Cody's.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    _scope: &Scope,
    _desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    let d = descriptor(entry, home, platform);
    logger.warn(
        "sourcegraph-cody: status, not a writer — the cody.mcpServers entry schema is unverified",
        &[
            Attr::string("client", d.name.clone()),
            Attr::string("slug", SLUG.to_string()),
            Attr::string(
                "citation",
                "WRITABLE-SURFACE.md Section A + Section D item 6; PLUGIN-MCP-SURFACE.md Section 26",
            ),
        ],
    );
    Ok(vec![harness::refused(
        &d,
        Refusal {
            code: RefusalCode::NotFileInstallable,
            reason: format!(
                "{}: status, not a writer — the registration is the VS Code settings key \
                 `cody.mcpServers` (an object, default {{}}), but the per-server entry schema \
                 is unverified (WRITABLE-SURFACE.md Section D item 6; PLUGIN-MCP-SURFACE.md \
                 §26: \"the entry schema is unverified\") and the file is the host editor's \
                 settings, which the inventory ships no path for. The tool reports the key and \
                 the citation instead of writing into a shape nobody has read.",
                d.name
            ),
        },
    )])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, quiet};

    #[test]
    fn the_status_reports_instead_of_writing() {
        let dir = tempfile::tempdir().unwrap();
        // Even a path-bearing entry does not turn the status into a writer.
        let entry = testutil::entry(
            SLUG,
            "json",
            &dir.path().join("settings.json").to_string_lossy(),
            "mcpServers",
            ".vscode/cody.json",
        );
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
        assert!(
            refusal.reason.contains("status, not a writer"),
            "{}",
            refusal.reason
        );
        assert!(refusal.reason.contains("unverified"), "{}", refusal.reason);
        assert!(
            !dir.path().join("settings.json").exists(),
            "the status module wrote a file"
        );
    }

    #[test]
    fn the_inventory_entry_ships_no_path_so_the_descriptor_refuses_too() {
        // The real entry (defaults.rs) carries no editor settings path.
        let entry = testutil::entry(SLUG, "json", "", "mcpServers", ".vscode/cody.json");
        let d = descriptor(&entry, "/home/op", Platform::Linux);
        assert!(d.path.is_empty());
        assert!(d.refusal.is_some());
    }
}
