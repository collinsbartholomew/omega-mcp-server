//! Claude Code — `settings.json`, whose `env` block is the only supported
//! non-Anthropic endpoint mechanism.
//!
//! Fixtures: `claude/valid.settings.json` (an example settings file in the shape
//! `examples/settings/settings-strict.json` establishes, plus the `env` block the
//! daemon owns) and `claude/invalid.settings.json` (a hand-edited file that is not
//! valid JSON). The schema file records which file names Claude Code treats as
//! settings files, which is its path contract.
//!
//! The valid fixture deliberately carries NO `mcpServers` block. Claude Code reads
//! user-scope MCP servers from its state file, `~/.claude.json`, not from
//! `settings.json` — the corpus records it as observable behaviour, "a command
//! adding/removing a `user` or `local` MCP server keeps trying for the lock on
//! `~/.claude.json`". A fixture that showed the block here taught the shape the
//! writer must NOT produce, which is how the registration ended up in a file nobody
//! reads.

use crate::support::{expand_home, inventory, run_writer, targets};

use omega_settings::paths;

/// The path contract comes from Claude Code's own settings-file name guards: a
/// settings file is `settings.json` under a `.claude` folder or the folder
/// `CLAUDE_CONFIG_DIR` names. The port must resolve the global one, not a
/// project-local one.
#[test]
fn the_settings_path_is_the_one_the_inventory_and_the_client_record() {
    let schema = crate::support::fixture("claude", "schema.names-settings-file.ts");
    assert!(
        schema.contains("UNDER_CLAUDE"),
        "the vendored guard must name the .claude settings file: {schema}"
    );
    assert!(
        schema.contains("CLAUDE_CONFIG_DIR"),
        "the vendored guard must name the override variable: {schema}"
    );

    let row = inventory("Claude Code");
    let documented = expand_home(
        &crate::support::first_path_token(&row.linux_path),
        "/home/operator",
    );
    let mut env = crate::support::EnvGuard::new(&[("CLAUDE_CONFIG_DIR", "")]);
    assert_eq!(
        paths::claude_path("/home/operator"),
        documented,
        "software.40.md records {documented:?} for Claude Code on Linux"
    );

    env.redirect("CLAUDE_CONFIG_DIR", "/opt/claude");
    assert_eq!(
        paths::claude_path("/home/operator"),
        "/opt/claude/settings.json",
        "CLAUDE_CONFIG_DIR still wins, the way Claude Code resolves it"
    );
}

/// The env block the writer owns: the bridge endpoint and its credential, and
/// nothing that leaks an account key.
#[test]
fn the_written_settings_carry_the_bridge_endpoint_and_nothing_else() {
    let valid = crate::support::fixture_json("claude", "valid.settings.json");
    assert_eq!(valid["env"]["ANTHROPIC_BASE_URL"], "http://127.0.0.1:8091");

    let harness = targets("claude-writer");
    run_writer("claude config", &harness.config).expect("the claude writer must succeed");

    let text = harness.read("claude/settings.json");
    let written: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    assert_eq!(
        written["env"]["ANTHROPIC_BASE_URL"],
        crate::support::bridge_base_url(&harness.config).trim_end_matches('/'),
        "Claude Code only takes a non-Anthropic endpoint through this variable"
    );
    assert_eq!(
        written["env"]["ANTHROPIC_AUTH_TOKEN"], harness.config.bridge_token,
        "the bridge credential is the one Claude Code sends"
    );
    for secret in ["nvapi-fixture-key", "thk_fixture-key"] {
        assert!(
            !text.contains(secret),
            "{secret} must not land in the settings:\n{text}"
        );
    }

    // The MCP server is NOT in `settings.json`, and that is the point.
    //
    // Claude Code reads user-scope MCP servers from its state file, `~/.claude.json`
    // — the corpus records it as observable behaviour, "a command adding/removing a
    // `user` or `local` MCP server keeps trying for the lock on `~/.claude.json`".
    // `settings.json` carries settings: env, permissions, hooks, the model chain.
    //
    // Writing the entry here registered a server nobody reads, on an install where
    // `mcp_enabled` defaults to true — the headline integration was absent on every
    // machine, silently, with nothing anywhere to say so.
    assert!(
        written.get("mcpServers").is_none(),
        "the server list belongs in the state file, not settings: {written:?}"
    );

    // And it IS in the state file, in the shape Claude Code reads, under the home
    // the config was built against rather than the machine running the suite.
    let state_path = format!("{}/.claude.json", harness.config.home);
    let state_text = std::fs::read_to_string(&state_path)
        .unwrap_or_else(|e| panic!("the state file must exist at {state_path}: {e}"));
    let state: serde_json::Value = serde_json::from_str(&state_text).expect("valid JSON");
    assert_eq!(
        state["mcpServers"]["omega"]["args"],
        serde_json::json!(["bridge", "mcp"]),
        "the MCP registration must name the bridge subcommands"
    );
    assert!(
        state["mcpServers"]["omega"]["command"].is_string(),
        "an MCP entry needs a command: {state_text}"
    );
}

/// The merge is what protects the operator's settings: a foreign key survives,
/// and a file the port cannot parse is refused rather than replaced with a
/// generated stub. That refusal is the invalid fixture's case.
#[test]
fn an_unparseable_settings_file_is_refused_not_replaced() {
    let invalid = crate::support::fixture("claude", "invalid.settings.json");
    // The fixture is deliberately not valid JSON (a trailing comma).
    assert!(
        serde_json::from_str::<serde_json::Value>(&invalid).is_err(),
        "the invalid fixture must be unparseable, which is the case it stands for"
    );

    let harness = targets("claude-invalid");
    harness.write("claude/settings.json", &invalid);

    let error = run_writer("claude config", &harness.config)
        .expect_err("the writer must refuse a settings file it cannot parse");
    assert!(
        error.contains("not valid JSON"),
        "the refusal must say why: {error}"
    );
    assert_eq!(
        harness.read("claude/settings.json"),
        invalid,
        "the operator's file must be left exactly as it was"
    );
}

/// A merge-only writer keeps the operator's foreign settings, and a second sync
/// is byte-identical.
#[test]
fn the_operators_own_settings_survive_and_the_writer_is_idempotent() {
    let harness = targets("claude-idempotent");
    harness.write(
        "claude/settings.json",
        "{\n  \"theme\": \"light\",\n  \"permissions\": {\"deny\": [\"WebFetch\"]}\n}\n",
    );

    run_writer("claude config", &harness.config).expect("first write");
    let first = harness.read("claude/settings.json");
    let parsed: serde_json::Value = serde_json::from_str(&first).expect("valid JSON");
    assert_eq!(parsed["theme"], "light", "a foreign setting must survive");
    assert_eq!(
        parsed["permissions"]["deny"][0], "WebFetch",
        "a foreign setting must survive"
    );

    run_writer("claude config", &harness.config).expect("second write");
    assert_eq!(
        harness.read("claude/settings.json"),
        first,
        "the settings are stable across syncs"
    );
}
