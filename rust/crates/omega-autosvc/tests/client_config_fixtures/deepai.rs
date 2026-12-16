//! deepai-code — the embedded pi agent's `models.json` and `auth.json`.
//!
//! The app ships no public source, so its fixtures are *documented-shape*
//! fixtures: the shape `omega/tests/clientconf/SOURCES.md` records for pi
//! (a `$VAR` reference in models.json, the literal credential in the 0600
//! auth.json) and the port's writer enforces.

use crate::support::{run_writer, targets};

use omega_settings::paths;

/// The documented shape: models.json carries the endpoint and a variable
/// reference, auth.json carries the literal, and the two must not be confused.
#[test]
fn the_documented_shape_is_the_contract() {
    let schema = crate::support::fixture("deepai", "schema.models.json");
    for field in ["\"baseUrl\"", "\"apiKey\"", "${<FAMILY>_AGENT_<N>}"] {
        assert!(
            schema.contains(field),
            "the documented shape must record {field}: {schema}"
        );
    }

    let valid = crate::support::fixture_json("deepai", "valid.models.json");
    let provider = &valid["providers"]["nvidia1"];
    assert_eq!(provider["baseUrl"], "https://integrate.api.nvidia.com/v1");
    assert_eq!(provider["apiKey"], "${NVIDIA_AGENT_1}");
    assert_eq!(
        valid["providers"]["nvidia1"]["models"][0]["id"],
        "z-ai/glm-5.3-flash"
    );

    let invalid = crate::support::fixture_json("deepai", "invalid.models.json");
    assert!(
        invalid["providers"].is_array(),
        "the invalid fixture must be the non-mapping providers section: {invalid:?}"
    );
}

/// Bridge routing writes the bridge's endpoint and a variable reference into
/// models.json, and the literal into auth.json — and never the other way round.
#[test]
fn the_writer_splits_the_endpoint_from_the_credential() {
    let harness = targets("deepai-writer");
    run_writer("deepai-code config", &harness.config).expect("the deepai-code writer must succeed");

    let models_text = harness.read("pi/agent/models.json");
    let models: serde_json::Value = serde_json::from_str(&models_text).expect("valid JSON");
    let bridge = &models["providers"]["omega"];
    assert_eq!(
        bridge["baseUrl"],
        crate::support::bridge_base_url(&harness.config).trim_end_matches('/'),
        "the endpoint the app reads for the provider"
    );
    assert_eq!(
        bridge["apiKey"], "$OMEGA_BRIDGE_AUTH_TOKEN",
        "a variable reference, never the literal"
    );
    assert_eq!(bridge["name"], "Omega (bridge)");
    let entries = bridge["models"].as_array().expect("a model list");
    assert_eq!(
        entries.len(),
        2,
        "one entry per bridge model:\n{models_text}"
    );
    for entry in entries {
        assert!(
            entry["id"].is_string(),
            "the model id the app dispatches on: {entry:?}"
        );
        assert!(entry["input"].is_array(), "the input modalities: {entry:?}");
    }

    let auth_text = harness.read("pi/agent/auth.json");
    let auth: serde_json::Value = serde_json::from_str(&auth_text).expect("valid JSON");
    assert_eq!(auth["omega"]["type"], "api_key");
    assert_eq!(
        auth["omega"]["key"], harness.config.bridge_token,
        "the literal credential lives in auth.json"
    );
    assert!(
        !models_text.contains(&harness.config.bridge_token),
        "models.json must never carry the literal credential:\n{models_text}"
    );
}

/// Direct routing writes one provider per account, each referencing that
/// account's own credential variable.
#[test]
fn direct_routing_references_each_accounts_variable() {
    let mut harness = targets("deepai-direct");
    harness.config.clients.deepai_code.rotation = "direct".to_string();
    run_writer("deepai-code config", &harness.config).expect("the deepai-code writer must succeed");

    let models_text = harness.read("pi/agent/models.json");
    let models: serde_json::Value = serde_json::from_str(&models_text).expect("valid JSON");
    let providers = models["providers"]
        .as_object()
        .expect("a providers mapping");
    assert_eq!(providers.len(), 2, "one entry per account: {providers:?}");
    for account in ["nvidia1", "tokenharbor1"] {
        let provider = &providers[account];
        assert_eq!(
            provider["apiKey"],
            format!("${}_AGENT_1", account.to_uppercase().replace('1', "")),
            "{account}: the variable auth.json defines"
        );
        assert!(
            provider["baseUrl"]
                .as_str()
                .is_some_and(|url| !url.is_empty()),
            "{account}: the account's own endpoint"
        );
    }
    assert!(
        !models_text.contains("nvapi-fixture-key"),
        "no literal key in models.json"
    );

    let auth_text = harness.read("pi/agent/auth.json");
    assert!(
        auth_text.contains("nvapi-fixture-key") && auth_text.contains("thk_fixture-key"),
        "auth.json carries the literals:\n{auth_text}"
    );
}

/// A `providers` section the writer cannot merge into is rebuilt rather than
/// trusted: the app rewrites these files itself, so a stale shape must not be
/// carried forward.
#[test]
fn a_providers_section_that_is_not_a_mapping_is_rebuilt() {
    let invalid = crate::support::fixture("deepai", "invalid.models.json");
    assert!(
        invalid.contains("\"providers\": ["),
        "the fixture is the non-mapping shape"
    );

    let harness = targets("deepai-invalid");
    harness.write("pi/agent/models.json", &invalid);

    run_writer("deepai-code config", &harness.config).expect("the writer must succeed");
    let models: serde_json::Value =
        serde_json::from_str(&harness.read("pi/agent/models.json")).expect("valid JSON");
    assert!(
        models["providers"].is_object(),
        "the rebuilt section must be a mapping of accounts: {models:?}"
    );
    assert!(
        models["providers"]["omega"]["baseUrl"].is_string(),
        "the bridge entry must be written over the unusable one: {models:?}"
    );
}

/// The pi agent directory is `<home>/.pi/agent`.
#[test]
fn the_agent_directory_is_the_documented_one() {
    assert_eq!(
        paths::deepai_code_path("/home/operator"),
        "/home/operator/.pi/agent"
    );
}
