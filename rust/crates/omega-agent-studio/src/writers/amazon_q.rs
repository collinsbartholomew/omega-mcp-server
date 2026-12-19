//! Amazon Q — `mcpServers` in `~/.aws/amazonq/mcp.json`, behind a client
//! that **fails open** on an unreadable config.
//!
//! # The contract
//!
//! `PLUGIN-MCP-SURFACE.md` §24 (`beh:amazon-q:27,29`; `util/paths.rs:44,48,
//! 60-61`): global `~/.aws/amazonq/mcp.json`, workspace `.amazonq/mcp.json`,
//! `{"mcpServers": {name: {command, args, env, timeout}}}`; agent-level
//! `mcpServers` in the agent JSON sits above. The shared cluster renders the
//! entry.
//!
//! # Hazards honoured
//!
//! * **Unreadable config FAILS OPEN** — the client logs "Failed to check MCP
//!   configuration, defaulting to enabled" and continues (`beh:amazon-q:56`).
//!   The tool does the opposite and refuses: an unreadable file is evidence,
//!   not an invitation to write past it (write discipline 4).
//! * **Same-name servers in a higher scope win** (agent > workspace > global,
//!   `beh:amazon-q:46`) — this module writes the global file and owns only
//!   the names the caller declares; every other entry survives byte-for-byte.
//! * **The timeout is named in milliseconds** (default 120 000 ms,
//!   `beh:amazon-q:69`) while the shared spec names seconds. A
//!   `timeout_seconds` on a server is therefore dropped with a named reason
//!   and the millisecond value travels through the server's `extra` as
//!   `("timeout", ms)` — a silent unit conversion would be a wrong write.

use omega_logging::Logger;
use omega_settings::settings::SoftwareTarget;

use crate::writers::descriptor::{Descriptor, Platform, Scope};
use crate::writers::harness::{self, Results};
use crate::writers::render::{Desired, ServerSpec, Skipped};

/// The inventory slug this module serves.
pub const SLUG: &str = "amazon-q";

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
    // The unit guard: seconds would land in a millisecond field.
    let mut skipped: Vec<Skipped> = Vec::new();
    let mut servers: Vec<ServerSpec> = Vec::new();
    for server in &desired.servers {
        let mut server = server.clone();
        if server.timeout_seconds.is_some() {
            server.timeout_seconds = None;
            skipped.push(Skipped {
                what: format!("MCP server {:?} timeout for {}", server.name, d.name),
                reason: format!(
                    "{} names the registration timeout in milliseconds (default 120 000 ms, \
                     beh:amazon-q:69) and the shared spec names seconds; the seconds value was \
                     not converted silently — pass the millisecond figure through the server's \
                     `extra` as (\"timeout\", ms)",
                    d.name
                ),
            });
        }
        servers.push(server);
    }
    let filtered = Desired {
        servers,
        sections: desired.sections.clone(),
        owned_mcp_names: desired.owned_mcp_names.clone(),
    };
    let mut outcome = harness::write(&d, &filtered, scope, logger)?;
    outcome.skipped.extend(skipped);
    Ok(vec![outcome])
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
    fn the_contract_holds_for_amazon_q() {
        contract(
            Case {
                slug: SLUG,
                format: "json",
                mcp_key: "mcpServers",
                filename: "mcp.json",
                operator: "{\n  \"mcpServers\": {\n    \"theirs\": { \"command\": \"keep-me\", \"timeout\": 120000 }\n  }\n}\n",
                broken: "{\n  \"mcpServers\": 42\n}\n",
                check,
            },
            write,
        );
    }

    #[test]
    fn a_seconds_timeout_is_reported_not_silently_converted() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let path = home.join("mcp.json");
        let entry = crate::writers::harness::testutil::entry(
            SLUG,
            "json",
            &path.to_string_lossy(),
            "mcpServers",
            ".amazonq/mcp.json",
        );
        let d = descriptor(&entry, home.to_str().unwrap(), Platform::Linux);
        let mut want = crate::writers::harness::testutil::desired("/usr/bin/omega");
        want.servers[0].timeout_seconds = Some(120);
        let outcomes = write(
            &entry,
            home.to_str().unwrap(),
            Platform::Linux,
            &Scope::User,
            &want,
            &crate::writers::harness::testutil::quiet(),
        )
        .unwrap();
        let outcome = &outcomes[0];
        assert_eq!(outcome.status, crate::writers::WriteStatus::Created);
        assert_eq!(outcome.skipped.len(), 1, "{:?}", outcome.skipped);
        assert!(outcome.skipped[0].reason.contains("milliseconds"));
        let parsed: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(
            parsed["mcpServers"]["omega"].get("timeout").is_none(),
            "a seconds value must not land in a millisecond field: {parsed}"
        );
    }
}
