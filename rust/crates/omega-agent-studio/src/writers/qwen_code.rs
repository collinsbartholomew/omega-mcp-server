//! Qwen Code — **status, not a writer**: the `mcpServers` shape is gemini-
//! lineage inherited, and the fork's own schema was not read.
//!
//! # Why this module refuses
//!
//! `WRITABLE-SURFACE.md` Section A ("the clients whose MCP surface is
//! established but shape-unverified") names qwen-code: the gemini-lineage
//! shape is **inherited, not re-verified** — `PLUGIN-MCP-SURFACE.md` §13
//! records that the fork's 704-line `settingsSchema.ts` was not fully read,
//! so the key is "gemini-lineage-inherited, not re-verified". Section A's
//! rule: "These ship **status, not a writer** until a source establishes the
//! surface. Writing into a shape you have not read is how a tool breaks a
//! client."
//!
//! The hazard column adds a client-side reason: qwen-code **rewrites a corrupt
//! workspace settings file to `{}`** (evidence kept in `.corrupted`,
//! `beh:qwen-code:17-18`) — a client that self-heals by destruction is not a
//! client whose file a tool may act on a guess about.
//!
//! The module's contribution is the honest status: the inherited shape, the
//! `QWEN_HOME` relocation, and the citation that names what is missing. When
//! the fork's schema is read, this module grows a writer; until then it
//! reports.

use omega_logging::{Attr, Logger};
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Refusal, RefusalCode, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "qwen-code";

/// The descriptor from the settings entry.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    Descriptor::resolve(entry, home, platform)
}

/// Reports the status. Nothing is written, at any scope: the shape is
/// inherited, not verified.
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
        "qwen-code: status, not a writer — the mcpServers shape is gemini-lineage inherited, \
         not re-verified",
        &[
            Attr::string("client", d.name.clone()),
            Attr::string("slug", SLUG.to_string()),
            Attr::string(
                "citation",
                "WRITABLE-SURFACE.md Section A; PLUGIN-MCP-SURFACE.md Section 13; beh:qwen-code:17-18",
            ),
        ],
    );
    Ok(vec![harness::refused(
        &d,
        Refusal {
            code: RefusalCode::NotFileInstallable,
            reason: format!(
                "{}: status, not a writer — the `mcpServers` shape in ~/.qwen/settings.json \
                 (`QWEN_HOME` relocates the directory) is gemini-lineage inherited, not \
                 re-verified: the fork's 704-line settingsSchema.ts was not fully read \
                 (PLUGIN-MCP-SURFACE.md §13; WRITABLE-SURFACE.md Section A). The client also \
                 rewrites a corrupt workspace settings file to {{}} (beh:qwen-code:17-18). The \
                 tool reports the inherited shape and the citation instead of writing into a \
                 shape nobody has read.",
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
        // status, because the shape is inherited, not verified.
        let entry = testutil::entry(
            SLUG,
            "json",
            &dir.path().join("settings.json").to_string_lossy(),
            "mcpServers",
            ".qwen/settings.json",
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
        assert!(refusal.reason.contains("inherited"), "{}", refusal.reason);
        assert!(
            !dir.path().join("settings.json").exists(),
            "the status module wrote a file"
        );
    }
}
