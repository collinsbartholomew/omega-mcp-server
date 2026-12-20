//! Zed — `settings.json`, whose `language_models.openai_compatible` map is the
//! custom-endpoint surface.
//!
//! Fixtures: `zed/schema.settings.rs` (an excerpt of the structs Zed
//! deserializes settings into, from `crates/language_models/src/settings.rs` and
//! `provider/open_ai_compatible.rs`), `zed/valid.settings.json` and
//! `zed/invalid.settings.json`.

use crate::support::{expand_home, inventory, run_writer, targets};

use omega_settings::paths;

/// Zed publishes no JSON Schema for its settings; the structs are the schema of
/// record, and the fixture records which fields they declare. The port's writer
/// must fill exactly those fields.
#[test]
fn the_vendored_struct_excerpt_declares_the_fields_the_writer_fills() {
    let schema = crate::support::fixture("zed", "schema.settings.rs");
    for field in [
        "openai_compatible",
        "OpenAiCompatibleSettings",
        "api_url",
        "available_models",
    ] {
        assert!(
            schema.contains(field),
            "the vendored Zed excerpt no longer declares {field}: {schema}"
        );
    }
    assert!(
        schema.contains("pub use settings::OpenAiCompatibleAvailableModel as AvailableModel;"),
        "the excerpt must name the model struct the writer fills: {schema}"
    );
}

/// A written settings.json must satisfy the same shape the fixture's valid
/// example does: `language_models.openai_compatible.<id>` with an `api_url` and
/// an `available_models` list of objects that each carry a `name`.
#[test]
fn the_written_settings_match_the_vendored_shape() {
    let valid = crate::support::fixture_json("zed", "valid.settings.json");
    let provider = &valid["language_models"]["openai_compatible"]["omega"];
    assert_eq!(provider["api_url"], "http://127.0.0.1:8091/v1");
    assert_eq!(
        valid["language_models"]["openai_compatible"]["omega"]["available_models"][0]["name"],
        "nvidia/z-ai/glm-5.3-flash"
    );

    let harness = targets("zed-writer");
    run_writer("zed settings", &harness.config).expect("the zed writer must succeed");

    let written: serde_json::Value =
        serde_json::from_str(&harness.read("zed/settings.json")).expect("valid JSON");
    let bridge = &written["language_models"]["openai_compatible"]["omega"];
    assert_eq!(
        bridge["api_url"],
        crate::support::bridge_base_url(&harness.config),
        "the provider entry must point at the bridge"
    );
    let models = bridge["available_models"].as_array().expect("a model list");
    assert_eq!(models.len(), 2, "one entry per allowlist model: {bridge}");
    for model in models {
        assert!(
            model["name"].is_string() && !model["name"].as_str().unwrap_or("").is_empty(),
            "Zed's AvailableModel is keyed by name: {model}"
        );
        assert!(
            model["max_tokens"].is_number(),
            "the fixture's example carries max_tokens: {model}"
        );
    }
}

/// The shape the fixture marks invalid must not be what the writer produces: an
/// `available_models` that is a string cannot be deserialized, so a writer that
/// emitted one would break Zed at startup.
#[test]
fn the_writer_does_not_emit_the_shape_the_fixture_refuses() {
    let invalid = crate::support::fixture_json("zed", "invalid.settings.json");
    let invalid_models =
        &invalid["language_models"]["openai_compatible"]["omega"]["available_models"];
    assert!(
        !invalid_models.is_array(),
        "the fixture's invalid example must be the non-list shape: {invalid_models}"
    );

    let harness = targets("zed-invalid");
    run_writer("zed settings", &harness.config).expect("the zed writer must succeed");
    let written: serde_json::Value =
        serde_json::from_str(&harness.read("zed/settings.json")).expect("valid JSON");
    assert!(
        written["language_models"]["openai_compatible"]["omega"]["available_models"].is_array(),
        "the writer must never emit the shape the fixture refuses"
    );
}

/// A merge-only writer must preserve the operator's own settings, and a second
/// sync must be byte-identical.
#[test]
fn the_operators_own_settings_survive_and_the_writer_is_idempotent() {
    let harness = targets("zed-idempotent");
    harness.write(
        "zed/settings.json",
        "{\n  \"theme\": \"One Light\",\n  \"buffer_font_size\": 14\n}\n",
    );

    run_writer("zed settings", &harness.config).expect("first write");
    let first = harness.read("zed/settings.json");
    let parsed: serde_json::Value = serde_json::from_str(&first).expect("valid JSON");
    assert_eq!(
        parsed["theme"], "One Light",
        "a foreign setting must survive"
    );
    assert_eq!(
        parsed["buffer_font_size"], 14,
        "a foreign setting must survive"
    );

    run_writer("zed settings", &harness.config).expect("second write");
    assert_eq!(
        harness.read("zed/settings.json"),
        first,
        "the settings are stable across syncs"
    );
}

/// The Linux path the port resolves is the one the operator's inventory records.
#[test]
fn the_zed_path_is_the_one_the_inventory_records() {
    // With a lookup that answers nothing, the resolution is the XDG-style
    // config dir under home on Linux.
    let row = inventory("Zed");
    let documented = expand_home(
        &crate::support::first_path_token(&row.linux_path),
        "/home/operator",
    );
    let resolved = paths::zed_settings_path("/home/operator", &|_key: &str| String::new());
    assert_eq!(
        resolved, documented,
        "software.40.md records {documented:?} for Zed on Linux"
    );

    // With `XDG_CONFIG_HOME` set, Zed reads from there and the port must
    // resolve there too: `docs/software/zed/behaviours.md` records the
    // user settings as `$XDG_CONFIG_HOME/zed/settings.json`.
    let xdg = paths::zed_settings_path("/home/operator", &|key: &str| {
        if key == "XDG_CONFIG_HOME" {
            "/xdg/config".to_string()
        } else {
            String::new()
        }
    });
    assert_eq!(
        xdg, "/xdg/config/zed/settings.json",
        "an operator with XDG_CONFIG_HOME set runs Zed against that base"
    );
}
