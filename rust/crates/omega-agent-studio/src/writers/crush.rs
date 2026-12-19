//! Crush — the `mcp` map in `crush.json`, with the `type` its `MCPConfig`
//! requires, beside a `crushrc` sibling that outranks it.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §1 (verified on Sourcegraph, charmbracelet/crush
//! `internal/config/config.go:744,1162`): the registration is the `mcp` key
//! in `~/.config/crush/crush.json`; entry shape `MCPConfig` = {command,
//! args[], env{}, type (stdio|sse|http, **required**, default stdio), url,
//! disabled, disabled_tools[], enabled_tools[], timeout}. The descriptor's
//! `mcp` shape supplies the required `type` (render.rs `SHAPES`).
//!
//! The inventory's crush row names the `crushrc` sibling as its path, but
//! `crushrc` is **executed code** (`WRITABLE-SURFACE.md` Section A: `$(...)`
//! expands) — a JSON object written there would run as a shell. The module
//! therefore targets the JSON sibling in the entry's directory
//! (`crush.json`), per the contract's table; the mismatch is reported to the
//! inventory's owner.
//!
//! # Hazards honoured
//!
//! * **In one directory `crushrc` wins over `crush.json`**, and a project
//!   `.crushrc` outranks everything the tool writes globally (Section A, C3;
//!   `beh:crush:15-22` warns `conflicting_keys`). The tool's crushrc channel
//!   is `crate::clients::write_crushrc`, not this module; when a crushrc
//!   sibling exists the write still lands in `crush.json`, and the log names
//!   the precedence so a report can explain why a project file wins.
//! * **Invalid JSON anywhere is fatal, exit 1** (`beh:crush:35`) — the merge
//!   refuses an unparseable file instead of writing a second copy of a truth
//!   the client will not read.
//! * The workspace data config `<data-dir>/crush.json` loads LAST and wins
//!   (Section C1) — a fact for the report, not something this module can
//!   write; it names no data directory.

use std::path::Path;

use omega_logging::{Attr, Logger};
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope};
use crate::writers::harness::{self, Results, with_file_name};
use crate::writers::render::Desired;

/// The inventory slug this module serves.
pub const SLUG: &str = "crush";

/// The JSON file the `mcp` map lives in, beside the crushrc.
const JSON_FILE: &str = "crush.json";

/// The descriptor from the settings entry, retargeted from the executed
/// `crushrc` to the JSON sibling the contract names.
#[must_use]
pub fn descriptor(entry: &SoftwareTarget, home: &str, platform: Platform) -> Descriptor {
    let mut d = Descriptor::resolve(entry, home, platform);
    if d.refusal.is_none() && !d.path.is_empty() {
        d.path = with_file_name(&d.path, JSON_FILE);
        d.raw_path = with_file_name(&d.raw_path, JSON_FILE);
    }
    d
}

/// Writes Crush's `mcp` registration at `scope`.
pub fn write(
    entry: &SoftwareTarget,
    home: &str,
    platform: Platform,
    scope: &Scope,
    desired: &Desired,
    logger: &Logger,
) -> Result<Results, String> {
    let d = descriptor(entry, home, platform);
    if d.refusal.is_none()
        && let Some(expanded) = d.target(scope)
        && Path::new(&with_file_name(&expanded, "crushrc")).exists()
    {
        // The hazard, named at the moment of the write: a crushrc in the same
        // directory beats this file, and a project .crushrc beats both.
        logger.warn(
            "a crushrc sibling outranks the crush.json this module writes",
            &[
                Attr::string("path", expanded),
                Attr::string(
                    "note",
                    "in one directory crushrc wins over crush.json (beh:crush:15-22); \
                     a project .crushrc outranks every global write",
                ),
            ],
        );
    }
    Ok(vec![harness::write(&d, desired, scope, logger)?])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writers::harness::testutil::{self, Case, contract};
    use std::fs;

    fn check(bytes: &str) {
        assert!(bytes.contains("\"mcp\""), "the key must be mcp: {bytes}");
        // MCPConfig requires an explicit type (config.go:223-230).
        assert!(bytes.contains("\"type\": \"stdio\""), "{bytes}");
        assert!(bytes.contains("\"omega\""), "{bytes}");
        assert!(bytes.contains("omega-auto-services"), "{bytes}");
        assert!(
            !bytes.contains("mcpServers"),
            "crush's key is mcp, not mcpServers: {bytes}"
        );
    }

    #[test]
    fn the_contract_holds_for_crush() {
        contract(
            Case {
                slug: SLUG,
                format: "json",
                mcp_key: "mcp",
                filename: "crush.json",
                operator: "{\n  \"theme\": \"dark\",\n  \"providers\": {\n    \"mine\": { \"base_url\": \"https://example.test/v1\" }\n  },\n  \"mcp\": {\n    \"theirs\": { \"command\": \"keep-me\", \"type\": \"stdio\" }\n  }\n}\n",
                broken: "{\n  \"mcp\": {\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn the_target_is_the_json_sibling_not_the_executed_crushrc() {
        let entry = testutil::entry(
            SLUG,
            "json",
            "~/.config/crush/crushrc",
            "mcp",
            ".crush.json",
        );
        let d = descriptor(&entry, "/home/op", Platform::Linux);
        assert_eq!(
            d.path, "/home/op/.config/crush/crush.json",
            "{}",
            d.raw_path
        );
        // The entry's own format (strict JSON) stands: invalid JSON is fatal.
        assert_eq!(d.format, crate::writers::descriptor::ConfigFormat::Json);
    }

    #[test]
    fn a_crushrc_sibling_is_reported_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let cfg = home.join(".config").join("crush");
        fs::create_dir_all(&cfg).unwrap();
        fs::write(cfg.join("crushrc"), "mcp add theirs --command keep-me\n").unwrap();
        let path = cfg.join("crush.json");
        let entry = testutil::entry(
            SLUG,
            "json",
            &cfg.join("crushrc").to_string_lossy(),
            "mcp",
            "",
        );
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
            crate::writers::WriteStatus::Created,
            "{}",
            outcome.summary()
        );
        // The crushrc itself is untouched: the module never writes it.
        assert_eq!(
            fs::read_to_string(cfg.join("crushrc")).unwrap(),
            "mcp add theirs --command keep-me\n"
        );
        check(&fs::read_to_string(&path).unwrap());
    }
}
