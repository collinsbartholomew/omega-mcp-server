//! Hermes Agent — `~/.hermes/config.yaml` and its companion `.env`.
//!
//! Hermes is not one of the 41 inventory clients and has no public repository on
//! this disk, so its fixtures are *documented-shape* fixtures: the shape
//! `omega/docs/user/04-clients.md` records and the port's writer emits. The
//! fixture README says so plainly; the tests treat the shape as the contract
//! until an upstream source is reachable.

use crate::support::{run_writer, targets};

/// The documented shape: a `providers` map whose entries carry the endpoint, a
/// `${VAR}` reference and a model list, with the literal credential in the
/// companion `.env`.
#[test]
fn the_documented_shape_is_the_contract() {
    let schema = crate::support::fixture("hermes", "schema.config.yaml");
    assert!(
        schema.contains("api_key: ${<FAMILY>_AGENT_<N>}"),
        "the shape must record the variable-reference form: {schema}"
    );
    assert!(
        schema.contains("discover_models") && schema.contains("models"),
        "the shape must record the provider entry's keys: {schema}"
    );

    let valid: serde_yaml::Value =
        serde_yaml::from_str(&crate::support::fixture("hermes", "valid.config.yaml"))
            .expect("the fixture is YAML");
    let entry = &valid["providers"]["nvidia1"];
    assert_eq!(entry["api"], "https://integrate.api.nvidia.com/v1");
    assert_eq!(entry["api_key"], "${NVIDIA_AGENT_1}");
    assert_eq!(entry["discover_models"], false);

    let invalid: serde_yaml::Value =
        serde_yaml::from_str(&crate::support::fixture("hermes", "invalid.config.yaml"))
            .expect("the fixture is YAML");
    assert!(
        invalid["providers"].is_sequence(),
        "the invalid fixture must be the non-mapping providers section: {invalid:?}"
    );
}

/// Bridge routing writes exactly one provider, pointed at the bridge, with the
/// bridge credential named by variable.
#[test]
fn the_writer_emits_the_documented_providers_table() {
    let harness = targets("hermes-writer");
    run_writer("hermes config", &harness.config).expect("the hermes writer must succeed");

    let text = harness.read("hermes/config.yaml");
    let written: serde_yaml::Value = serde_yaml::from_str(&text).expect("valid YAML");
    let providers = written["providers"]
        .as_mapping()
        .expect("a providers mapping");
    assert_eq!(
        providers.len(),
        1,
        "bridge routing writes one provider:\n{text}"
    );

    let bridge = &written["providers"]["omega"];
    assert_eq!(
        bridge["api"],
        crate::support::bridge_base_url(&harness.config),
        "the endpoint the fixture records as api"
    );
    assert_eq!(
        bridge["api_key"], "${OMEGA_BRIDGE_AUTH_TOKEN}",
        "a credential is a variable reference, never a literal"
    );
    assert_eq!(bridge["discover_models"], false);
    let models = bridge["models"].as_sequence().expect("a model list");
    assert_eq!(models.len(), 2, "one entry per bridge model:\n{text}");
    assert!(
        !text.contains(&harness.config.bridge_token),
        "no literal credential:\n{text}"
    );
}

/// Direct routing writes one provider per account and puts the literal keys in
/// the `.env` the reference names — the documented split between the two files.
#[test]
fn direct_routing_puts_the_literals_in_the_env_file() {
    let mut harness = targets("hermes-direct");
    harness.config.clients.hermes.rotation = "direct".to_string();
    run_writer("hermes config", &harness.config).expect("the hermes writer must succeed");

    let text = harness.read("hermes/config.yaml");
    let written: serde_yaml::Value = serde_yaml::from_str(&text).expect("valid YAML");
    for account in ["nvidia1", "tokenharbor1"] {
        let entry = &written["providers"][account];
        assert!(
            entry["api"].as_str().is_some_and(|api| !api.is_empty()),
            "{account}: the endpoint the fixture records as api:\n{text}"
        );
        assert_eq!(
            entry["api_key"],
            format!("${{{}_AGENT_1}}", account.to_uppercase().replace("1", "")),
            "{account}: the variable the .env must define"
        );
    }
    assert!(
        !text.contains("nvapi-fixture-key"),
        "no literal key in config.yaml:\n{text}"
    );

    let env = harness.read("hermes/.env");
    assert!(
        env.contains("NVIDIA_AGENT_1=nvapi-fixture-key"),
        "the .env carries the literal the reference names:\n{env}"
    );
    assert!(
        env.contains("TOKENHARBOR_AGENT_1=thk_fixture-key"),
        "the .env carries the literal the reference names:\n{env}"
    );
}

/// A `providers` section that is not a mapping would silently drop every
/// account, so the writer refuses it instead of merging.
#[test]
fn direct_routing_refuses_a_providers_section_that_is_not_a_mapping() {
    let invalid = crate::support::fixture("hermes", "invalid.config.yaml");
    let mut harness = targets("hermes-invalid");
    harness.config.clients.hermes.rotation = "direct".to_string();
    harness.write("hermes/config.yaml", &invalid);

    let error = run_writer("hermes config", &harness.config)
        .expect_err("the writer must refuse a providers section it cannot merge into");
    assert!(
        error.contains("non-mapping providers section"),
        "the refusal must say why: {error}"
    );
    assert_eq!(
        harness.read("hermes/config.yaml"),
        invalid,
        "the operator's file must be left exactly as it was"
    );
}

/// Bridge routing has no per-account sections to merge, so it replaces an
/// unusable `providers` section with the single bridge entry instead of
/// refusing — the documented split between the two rotations.
#[test]
fn bridge_routing_replaces_a_providers_section_it_cannot_merge() {
    let invalid = crate::support::fixture("hermes", "invalid.config.yaml");
    let harness = targets("hermes-repair");
    harness.write("hermes/config.yaml", &invalid);

    run_writer("hermes config", &harness.config).expect("bridge routing repairs the section");
    let written: serde_yaml::Value =
        serde_yaml::from_str(&harness.read("hermes/config.yaml")).expect("valid YAML");
    assert!(
        written["providers"].is_mapping(),
        "the unusable section must be replaced by a mapping: {written:?}"
    );
    assert!(
        written["providers"]["omega"]["api"].is_string(),
        "the bridge entry must be the one that survives: {written:?}"
    );
}

/// The documented layout is `~/.hermes/config.yaml` beside `~/.hermes/.env`.
#[test]
fn the_hermes_paths_are_the_documented_pair() {
    let (config, env) = omega_settings::paths::hermes_paths("/home/operator");
    assert_eq!(config, "/home/operator/.hermes/config.yaml");
    assert_eq!(env, "/home/operator/.hermes/.env");
}
