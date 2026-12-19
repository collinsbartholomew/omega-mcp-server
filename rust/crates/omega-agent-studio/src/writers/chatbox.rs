//! Chatbox — **status, not a writer**: the `settings.mcp.servers[]` element
//! schema is not pinned field-by-field.
//!
//! # Why this module refuses
//!
//! `WRITABLE-SURFACE.md` Section A ("the clients whose MCP surface is
//! established but shape-unverified"): chatbox's registration is
//! `settings.mcp.servers[]` plus `settings.mcp.enabledBuiltinServers[]` in
//! the Electron `config.json` (`PLUGIN-MCP-SURFACE.md` §41, verified
//! `AgentModePanel.tsx:254-259, 887-916`) — a **nested list**, not the
//! inventory's flat `mcpServers` key — and the element schema is **not pinned
//! field-by-field** (transports "not fully verified per entry"). Section A's
//! rule: "These ship **status, not a writer** until a source establishes the
//! surface."
//!
//! The hazard column makes a wrong write worse than for other clients:
//! **a corrupt `config.json` is recovered by copying the newest valid backup
//! over the broken file** (`beh:chatbox:16-19`, `clearInvalidConfig: true`).
//! A writer acting on a guessed element shape could push the app's whole
//! config into that recovery path — the tool would have broken the client and
//! the client's own repair would have hidden it.
//!
//! The module's contribution is the honest status: the key path, the
//! recovery hazard, and the citation that names what is missing.

use omega_logging::{Attr, Logger};
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Refusal, RefusalCode, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "chatbox";

/// The descriptor from the settings entry.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    Descriptor::resolve(entry, home, platform)
}

/// Reports the status. Nothing is written, at any scope: the element schema
/// is unpinned and the client's own corrupt-config recovery would mask a bad
/// write.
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
        "chatbox: status, not a writer — the settings.mcp.servers[] element schema is unpinned",
        &[
            Attr::string("client", d.name.clone()),
            Attr::string("slug", SLUG.to_string()),
            Attr::string(
                "citation",
                "WRITABLE-SURFACE.md Section A; PLUGIN-MCP-SURFACE.md Section 41; beh:chatbox:16-19",
            ),
        ],
    );
    Ok(vec![harness::refused(
        &d,
        Refusal {
            code: RefusalCode::NotFileInstallable,
            reason: format!(
                "{}: status, not a writer — the registration is `settings.mcp.servers[]` \
                 (a nested LIST, not the inventory's flat mcpServers key) and its element \
                 schema is not pinned field-by-field (PLUGIN-MCP-SURFACE.md §41; \
                 WRITABLE-SURFACE.md Section A). A corrupt config.json is recovered by \
                 copying the newest valid backup over the broken file (beh:chatbox:16-19), so \
                 a guessed write could break the app and let its own repair hide it. The tool \
                 reports the key and the citation instead of writing into a shape nobody has \
                 read.",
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
        // The real entry is enabled and path-bearing — and still gets a
        // status, because the element schema is unpinned.
        let entry = testutil::entry(
            SLUG,
            "json",
            &dir.path().join("config.json").to_string_lossy(),
            "mcpServers",
            "",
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
        assert!(
            refusal.reason.contains("settings.mcp.servers[]"),
            "{}",
            refusal.reason
        );
        assert!(
            !dir.path().join("config.json").exists(),
            "the status module wrote a file"
        );
    }
}
