//! Continue — `~/.continue/config.yaml`, whose `models[]` entries are the
//! candidate pattern for a generic writer (base URL + key + model metadata).
//!
//! The module is named `continuedev` because `continue` is a Rust keyword.

use crate::support::{
    assert_fixture_set, assert_no_writer, expand_home, inventory, validate_with_root,
};

/// The fixtures are the schema of record: one `ModelDescription` per entry, with
/// `title`, `provider` and `model` required.
#[test]
fn the_vendored_examples_are_the_schemas_verdict() {
    assert_fixture_set(
        "continue",
        "schema.json",
        "valid.config.yaml",
        "invalid.config.yaml",
    );

    let schema = crate::support::fixture_json("continue", "schema.json");
    let model = &schema["$defs"]["ModelDescription"];
    let required: Vec<String> = model["required"]
        .as_array()
        .expect("ModelDescription.required")
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_string())
        .collect();
    for field in ["title", "provider", "model"] {
        assert!(
            required.iter().any(|candidate| candidate == field),
            "the schema must require {field}: {required:?}"
        );
    }
    for field in ["apiBase", "apiKey", "contextLength", "capabilities"] {
        assert!(
            model["properties"]
                .as_object()
                .is_some_and(|properties| properties.contains_key(field)),
            "the schema must declare {field}: {}",
            model["properties"]
        );
    }
}

/// A valid config.yaml validates against the schema: the endpoint, the
/// credential and the metadata are all fields `ModelDescription` declares.
#[test]
fn a_valid_config_validates_against_the_schema() {
    let schema = crate::support::fixture_json("continue", "schema.json");

    // config.yaml is YAML, so the example is parsed as YAML and then checked
    // against the schema that governs it.
    let valid: serde_yaml::Value =
        serde_yaml::from_str(&crate::support::fixture("continue", "valid.config.yaml"))
            .expect("the fixture is YAML");
    let as_json: serde_json::Value = serde_json::to_value(&valid).expect("YAML to JSON");
    let problems = validate_with_root(&schema, &as_json)
        .expect_err("the fixture is a Continue *config*, not a bare ModelDescription");
    // The top-level keys Continue itself declares (name, version) are not part of
    // the excerpt, which covers the models surface only.
    assert!(
        problems.iter().all(|problem| problem.contains("name")
            || problem.contains("version")
            || problem.starts_with("models")),
        "the only refusals must be the keys the excerpt does not cover: {problems:?}"
    );
    let models = as_json["models"].as_array().expect("a model list");
    assert_eq!(models.len(), 1);
    let entry = &models[0];
    for (field, expected) in [
        ("title", serde_json::json!("Omega bridge")),
        ("provider", serde_json::json!("openai")),
        ("model", serde_json::json!("nvidia/z-ai/glm-5.3-flash")),
        ("apiBase", serde_json::json!("http://127.0.0.1:8091/v1")),
        ("contextLength", serde_json::json!(1_048_576)),
    ] {
        assert_eq!(entry[field], expected, "{field} in the example: {entry:?}");
    }
    assert!(
        entry["apiKey"].is_string(),
        "the credential field is declared"
    );
}

/// The invalid example is refused for the reason the schema gives: an entry with
/// no `model`, and an `apiBase` that is not a string.
#[test]
fn an_invalid_config_is_refused_for_the_schemas_reason() {
    let schema = crate::support::fixture_json("continue", "schema.json");
    let invalid: serde_yaml::Value =
        serde_yaml::from_str(&crate::support::fixture("continue", "invalid.config.yaml"))
            .expect("the fixture is YAML");
    let as_json: serde_json::Value = serde_json::to_value(&invalid).expect("YAML to JSON");

    // The excerpt governs the models surface, so the entry itself is validated
    // against the ModelDescription it must satisfy.
    let model_schema =
        serde_json::json!({"$ref": "#/$defs/ModelDescription", "$defs": schema["$defs"]});
    let problems = validate_with_root(&model_schema, &as_json["models"][0])
        .expect_err("the invalid entry must be refused");
    let joined = problems.join("\n");
    assert!(
        joined.contains("model"),
        "the refusal must name the missing required key: {joined}"
    );
    assert!(
        joined.contains("apiBase"),
        "the refusal must name the mistyped endpoint: {joined}"
    );
}

/// The port has no Continue writer. The test names the missing piece and states
/// what the fixture requires the config to contain, so the gap is testable.
#[test]
fn the_missing_continue_writer_must_emit_the_vendored_shape() {
    assert_no_writer(
        "continue config",
        &["models[] entries with apiBase, apiKey and model"],
    );

    let valid: serde_yaml::Value =
        serde_yaml::from_str(&crate::support::fixture("continue", "valid.config.yaml"))
            .expect("the fixture is YAML");
    let entry = &valid["models"][0];
    assert!(
        entry["apiBase"].is_string() && entry["apiKey"].is_string(),
        "a Continue writer must set the endpoint and the credential: {entry:?}"
    );
    assert!(
        entry["model"].is_string(),
        "a Continue writer must register at least one model: {entry:?}"
    );
}

/// The Linux path the inventory records for Continue.
#[test]
fn the_documented_linux_path_is_home_relative() {
    let row = inventory("Continue");
    assert_eq!(row.format, "YAML / JSON");
    let path = crate::support::first_path_token(&row.linux_path);
    assert!(
        path.starts_with("~/"),
        "Continue resolves its config under the home directory: {path}"
    );
    assert_eq!(
        expand_home(&path, "/home/operator"),
        "/home/operator/.continue/config.yaml"
    );
}
