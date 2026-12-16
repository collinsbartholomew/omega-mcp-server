//! Antigravity — the MCP config (`mcp_config.json`) the daemon registers the
//! omega bridge in, plus the CLI settings file it points at the bridge's Gemini
//! surface.
//!
//! Fixtures: `antigravity/schema.settings.json` (an excerpt of the Gemini CLI
//! settings schema Antigravity shares, covering the `mcpServers` surface the
//! daemon owns), `antigravity/valid.mcp_config.json` and
//! `antigravity/invalid.mcp_config.json`.

use crate::support::{expand_home, inventory, run_writer, targets, validate_with_root};

use omega_settings::paths;

/// The MCP registration is the surface the fixture validates: a `mcpServers`
/// entry is an `MCPServerConfig` with a command, an args list of strings and an
/// env map of strings, and nothing else.
#[test]
fn the_vendored_examples_are_the_mcp_contract() {
    let schema = crate::support::fixture_json("antigravity", "schema.settings.json");
    let mcp_servers = &schema["properties"]["mcpServers"];
    assert_eq!(
        mcp_servers["additionalProperties"]["$ref"], "#/$defs/MCPServerConfig",
        "the excerpt must keep the server-entry reference: {mcp_servers}"
    );
    let server = &schema["$defs"]["MCPServerConfig"];
    assert_eq!(
        server["additionalProperties"], false,
        "a server entry carries only the keys the schema declares: {server}"
    );

    let valid = crate::support::fixture_json("antigravity", "valid.mcp_config.json");
    validate_with_root(&schema, &valid)
        .expect("the valid example must satisfy the settings schema");

    let invalid = crate::support::fixture_json("antigravity", "invalid.mcp_config.json");
    let problems = validate_with_root(&schema, &invalid)
        .expect_err("the invalid example must be refused by the settings schema");
    let joined = problems.join("\n");
    assert!(
        joined.contains("allowTools"),
        "the refusal must name the key the schema does not permit: {joined}"
    );
    assert!(
        joined.contains("additionalProperties: false"),
        "the refusal must be the schema's strictness: {joined}"
    );
}

/// The registration the writer emits must be an entry the schema accepts, with
/// the omega bridge's command and its subcommands.
#[test]
fn the_written_mcp_config_satisfies_the_vendored_schema() {
    let harness = targets("antigravity-writer");
    run_writer("antigravity config", &harness.config).expect("the antigravity writer must succeed");

    let text = harness.read("gemini/config/mcp_config.json");
    let written: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    let schema = crate::support::fixture_json("antigravity", "schema.settings.json");
    validate_with_root(&schema, &written).unwrap_or_else(|problems| {
        panic!("the generated MCP config must satisfy the schema: {problems:?}\n{text}")
    });

    let entry = &written["mcpServers"]["omega"];
    assert_eq!(entry["args"], serde_json::json!(["bridge", "mcp"]));
    assert!(
        entry["command"]
            .as_str()
            .is_some_and(|command| !command.is_empty()),
        "an MCP entry needs the command that starts the bridge: {entry:?}"
    );
    assert_eq!(
        entry["env"]["OMEGA_SETTINGS_FILE"], harness.config.settings_path,
        "the entry must carry the settings file the bridge reads"
    );
}

/// The CLI settings the writer maintains point at the bridge's Gemini surface,
/// with family-qualified ids so the bridge can route them.
#[test]
fn the_cli_settings_point_at_the_bridges_gemini_surface() {
    let harness = targets("antigravity-cli");
    run_writer("antigravity config", &harness.config).expect("the antigravity writer must succeed");

    let text = harness.read("gemini/antigravity-cli/settings.json");
    let written: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
    assert_eq!(
        written["modelProvider"], "gemini",
        "the provider the CLI resolves from"
    );
    assert_eq!(
        written["customModelsConfig"]["omegaManaged"], true,
        "the block is marked so a later sync knows it owns it"
    );
    let models = written["customModelsConfig"]["customModels"]
        .as_array()
        .expect("a custom model list");
    assert_eq!(models.len(), 2, "one entry per bridge model:\n{text}");
    for model in models {
        let name = model["modelName"].as_str().expect("a model name");
        assert!(
            name.starts_with("gemini-api://") && name.contains("/models/"),
            "a Gemini-compatible id is a gemini-api:// URL: {name}"
        );
    }

    // The vendored settings schema does not define `customModelsConfig` or
    // `modelProvider` (it is the settings schema of the Gemini CLI Antigravity
    // shares, and its root is strict). The port's CLI-settings surface is
    // therefore a documented contract rather than a schema-validated one; the
    // divergence is recorded here and in the fixture README so it cannot grow
    // silently.
    let schema = crate::support::fixture_json("antigravity", "schema.settings.json");
    let declared = schema["properties"].as_object().expect("schema properties");
    assert!(
        !declared.contains_key("customModelsConfig"),
        "the vendored schema still does not declare customModelsConfig: {declared:?}"
    );
}

/// The MCP config lives under the `.gemini` directory the inventory records for
/// the Gemini CLI family on Linux.
#[test]
fn the_mcp_config_path_is_under_the_gemini_directory() {
    let row = inventory("Gemini CLI");
    let documented = expand_home(
        &crate::support::first_path_token(&row.linux_path),
        "/home/operator",
    );
    let mcp_config = paths::antigravity_mcp_path("/home/operator");
    assert_eq!(
        std::path::Path::new(&mcp_config)
            .parent()
            .and_then(|p| p.parent()),
        std::path::Path::new(&documented).parent(),
        "the MCP config sits beside the settings file the inventory records: {mcp_config}"
    );
    let settings = paths::antigravity_settings_path("/home/operator");
    assert!(
        std::path::Path::new(&settings).starts_with(
            std::path::Path::new(&documented)
                .parent()
                .unwrap_or(std::path::Path::new(""))
        ),
        "the CLI settings sit under the same .gemini directory: {settings}"
    );
}
