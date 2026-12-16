//! Wave — `~/.waveterm/config/settings.json`, whose `ai:*` keys carry the AI
//! mode's endpoint and credential.
//!
//! Fixtures: `wave/schema.json` (an excerpt of `schema/settings.json`, covering
//! the `ai:*` keys), `wave/valid.settings.json` and `wave/invalid.settings.json`.

use crate::support::{
    assert_fixture_set, assert_no_writer, expand_home, inventory, validate_with_root,
};

/// The settings schema is strict about its key spellings: the `ai:*` keys are
/// declared and nothing else is permitted.
#[test]
fn the_vendored_example_is_the_schemas_verdict() {
    assert_fixture_set(
        "wave",
        "schema.json",
        "valid.settings.json",
        "invalid.settings.json",
    );

    let schema = crate::support::fixture_json("wave", "schema.json");
    let settings = &schema["$defs"]["SettingsType"];
    assert_eq!(
        settings["additionalProperties"], false,
        "the settings schema refuses an undeclared key: {settings}"
    );
    for key in [
        "ai:baseurl",
        "ai:apitoken",
        "ai:model",
        "ai:preset",
        "ai:apitype",
    ] {
        assert!(
            settings["properties"]
                .as_object()
                .is_some_and(|properties| properties.contains_key(key)),
            "the schema must declare {key}: {}",
            settings["properties"]
        );
    }

    let valid = crate::support::fixture_json("wave", "valid.settings.json");
    validate_with_root(&schema, &valid)
        .expect("the valid example must satisfy the settings schema");

    let invalid = crate::support::fixture_json("wave", "invalid.settings.json");
    let problems = validate_with_root(&schema, &invalid)
        .expect_err("the invalid example must be refused by the settings schema");
    let joined = problems.join("\n");
    assert!(
        joined.contains("ai:base_url"),
        "the refusal must name the misspelled key: {joined}"
    );
    assert!(
        joined.contains("additionalProperties: false"),
        "the refusal must be the schema's strictness: {joined}"
    );
}

/// The port has no Wave writer: the test names it and states what the config
/// must contain.
#[test]
fn the_missing_wave_writer_must_set_the_ai_mode_keys() {
    assert_no_writer(
        "wave config",
        &["settings.json ai:baseurl, ai:apitoken and ai:model for the AI mode"],
    );

    let valid = crate::support::fixture_json("wave", "valid.settings.json");
    for key in ["ai:baseurl", "ai:apitoken", "ai:model"] {
        assert!(
            valid[key].is_string(),
            "a Wave writer must set {key}: {valid:?}"
        );
    }
}

/// The Linux path the inventory records, including the config-home override.
#[test]
fn the_documented_linux_path_is_the_waveterm_config_directory() {
    let row = inventory("Wave");
    let path = crate::support::first_path_token(&row.linux_path);
    assert_eq!(
        expand_home(&path, "/home/operator"),
        "/home/operator/.waveterm/config/settings.json"
    );
    assert!(
        row.linux_path.contains("WAVETERM_CONFIG_HOME"),
        "the inventory records the override beside the path: {}",
        row.linux_path
    );
    assert_eq!(row.format, "JSON");
}
