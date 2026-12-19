//! Group 4 write-path scenarios (PRODUCTION-SCENARIOS.md, W-01…W-30) that are
//! cross-cutting across every client writer rather than belonging to one client.
//!
//! These exercise the shared write machinery every writer routes through —
//! `omega_agent_studio::clients::backup_and_write` — in a temp home (rule 26), read
//! back from disk. The per-client guarantees (refuse-unparseable, operator-key
//! survival, idempotence, the written shape) are proved in the per-client fixture
//! modules; this module proves the two write-path invariants those modules do
//! not yet assert:
//!
//! * **a `.bak` beside every write** — the pre-write bytes survive verbatim beside
//!   the file the writer owns (AGENTS.md rule 52: "a repair never consumes the
//!   only copy of the evidence"), and
//! * **an absent file is created** — with no `.bak`, because there was nothing to
//!   back up.
//!
//! STATUS: written against the current writers in `omega-agent-studio::clients`
//! (`write_claude` routes through `backup_and_write`). These tests cannot RUN
//! until the crate's lib compiles — `cargo check -p omega-agent-studio` is red on the
//! fleet's in-flight `writers/` + `recovery/` work (DISPUTED.MD D-011) — so they
//! are the test-target's first proof, not yet a green run. They are hermetic and
//! machine-independent: a temp home, a file read back, no network, no operator
//! `$HOME`, no prebuilt binary.

use crate::support::{run_writer, targets};

/// W: "a `.bak` beside every write." A writer that owns an existing file leaves
/// the operator's pre-write bytes verbatim in `<file>.bak`, so the only copy of
/// what was there before the sync is never consumed (rule 52).
///
/// The Claude writer parses the existing settings, merges the `env` and
/// `mcpServers` blocks it owns, and writes through `backup_and_write`, which
/// copies the current bytes to `{path}.bak` before replacing the file. Seeding a
/// parseable file that the writer will change therefore must produce a `.bak`
/// holding exactly the seed.
#[test]
fn every_write_leaves_a_bak_holding_the_pre_write_file() {
    let harness = targets("claude-bak");
    // A parseable file the writer will change (it adds `env` and `mcpServers`),
    // so `backup_and_write` sees current != content and backs the old bytes up.
    let seed = "{\n  \"theme\": \"light\"\n}\n";
    harness.write("claude/settings.json", seed);

    run_writer("claude config", &harness.config).expect("the claude writer must succeed");

    // The live file was rewritten: the writer added the blocks it owns.
    let written = harness.read("claude/settings.json");
    assert_ne!(
        written, seed,
        "the writer must have changed the file for a backup to be meaningful"
    );
    let parsed: serde_json::Value =
        serde_json::from_str(&written).expect("the written file is strict JSON");
    assert!(
        parsed["env"]["ANTHROPIC_BASE_URL"].is_string(),
        "the writer owned the env block: {parsed}"
    );

    // The pre-write bytes survived verbatim beside it.
    let bak = harness.read("claude/settings.json.bak");
    assert_eq!(
        bak, seed,
        "the .bak must hold the operator's pre-write file verbatim (rule 52)"
    );
}

/// W: "absent file created." A writer whose target file does not exist creates
/// it, and leaves NO `.bak` — there was no pre-write file to back up. This is the
/// first-sync-on-a-fresh-machine case.
#[test]
fn an_absent_config_file_is_created_and_leaves_no_bak() {
    let harness = targets("claude-absent");
    // Nothing seeded: `claude/settings.json` does not exist yet.
    assert!(
        !harness.path("claude/settings.json").exists(),
        "the fixture starts with no claude settings file"
    );

    run_writer("claude config", &harness.config).expect("the writer creates an absent file");

    let created = harness.path("claude/settings.json");
    assert!(
        created.exists(),
        "the writer must create the file it owns when it is absent"
    );
    let written = harness.read("claude/settings.json");
    let parsed: serde_json::Value =
        serde_json::from_str(&written).expect("the created file is strict JSON");
    assert!(
        parsed["env"]["ANTHROPIC_BASE_URL"].is_string(),
        "the created file carries the bridge endpoint: {parsed}"
    );

    // No `.bak`: there was no pre-write file to back up.
    assert!(
        !harness.path("claude/settings.json.bak").exists(),
        "an absent file has nothing to back up, so no .bak may appear"
    );
}
