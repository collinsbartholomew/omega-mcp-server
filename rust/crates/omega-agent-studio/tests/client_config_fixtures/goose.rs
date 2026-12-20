//! goose — one declarative custom-provider JSON file per family under
//! `<config dir>/custom_providers/`, plus the `config.yaml` that names the
//! active provider.
//!
//! Fixtures: `goose/schema.declarative-providers.rs` (an excerpt of the vendored
//! goose sources: the `DeclarativeProviderConfig` re-export, the
//! `custom_providers_dir()` path rule, and `ConfigKey`/`ModelInfo` from
//! `oi-kit-provider-types`), `goose/valid.custom_provider.json`,
//! `goose/invalid.custom_provider.json`, `goose/valid.config.yaml` and
//! `goose/invalid.config.yaml`.

use crate::support::{expand_home, run_writer, targets};

use omega_settings::paths;

/// The fixture pair is the contract: a provider file names an environment
/// variable (`api_key_env`), and the invalid one carries a literal key, which is
/// the shape goose has no field for.
#[test]
fn the_vendored_examples_are_the_provider_contract() {
    let schema = crate::support::fixture("goose", "schema.declarative-providers.rs");
    for field in [
        "pub use oi_kit_providers::declarative::*;",
        "pub struct ConfigKey",
        "pub struct ModelInfo",
        "custom_providers_dir",
    ] {
        assert!(
            schema.contains(field),
            "the vendored goose excerpt no longer records {field}: {schema}"
        );
    }

    let valid = crate::support::fixture_json("goose", "valid.custom_provider.json");
    assert_eq!(valid["api_key_env"], "OMEGA_BRIDGE_AUTH_TOKEN");
    assert_eq!(valid["base_url"], "http://127.0.0.1:8091/v1");
    assert_eq!(valid["models"][0]["name"], "nvidia/z-ai/glm-5.3-flash");
    assert_eq!(valid["models"][0]["context_limit"], 1_048_576);

    let invalid = crate::support::fixture_json("goose", "invalid.custom_provider.json");
    assert!(
        invalid.get("api_key").is_some() && invalid.get("api_key_env").is_none(),
        "the invalid fixture must be the literal-key shape: {invalid:?}"
    );
}

/// The writer's provider files must be the shape the fixture documents, with the
/// bridge's endpoint, a variable reference instead of a key, and per-model
/// metadata.
#[test]
fn the_writer_emits_provider_files_in_the_vendored_shape() {
    let harness = targets("goose-writer");
    // The goose writer exports the bridge credential into the operator's shell
    // rc files; the whole test runs against a scratch HOME.
    let _home = crate::support::EnvGuard::new(&[("HOME", harness.path("home").to_str().unwrap())]);
    run_writer("goose config", &harness.config).expect("the goose writer must succeed");

    let bridge = crate::support::bridge_base_url(&harness.config);
    for family in ["nvidia", "tokenharbor"] {
        let path = harness.path(&format!(
            "home/.config/goose/custom_providers/{family}.json"
        ));
        let text = crate::support::read(&path);
        let provider: serde_json::Value = serde_json::from_str(&text).expect("valid JSON");
        assert_eq!(
            provider["engine"], "openai",
            "{family}: the engine goose resolves it as"
        );
        assert_eq!(provider["name"], family, "{family}: the provider id");
        assert_eq!(
            provider["base_url"], bridge,
            "{family}: the endpoint the fixture records as base_url"
        );
        assert_eq!(
            provider["api_key_env"], "OMEGA_BRIDGE_AUTH_TOKEN",
            "{family}: a credential is a variable name, never a literal"
        );
        assert_eq!(provider["supports_streaming"], true);
        assert_eq!(provider["requires_auth"], true);
        let models = provider["models"].as_array().expect("a model list");
        assert_eq!(models.len(), 1, "{family}: one entry per allowlist model");
        assert_eq!(models[0]["name"], format!("{family}/{}", model_id(family)));
        assert_eq!(
            models[0]["context_limit"],
            if family == "nvidia" {
                1_048_576
            } else {
                128_000
            },
            "{family}: ModelInfo.context_limit"
        );
        // The literal credential must never reach a provider file.
        assert!(
            !text.contains(&harness.config.bridge_token)
                && !text.contains("nvapi-fixture-key")
                && !text.contains("thk_fixture-key"),
            "{family}: no literal credential may land in a provider file:\n{text}"
        );
    }

    // A provider file alone is not enough: goose refuses to start without an
    // active provider, which is what config.yaml carries.
    let config = harness.read("home/.config/goose/config.yaml");
    let parsed: serde_yaml::Value = serde_yaml::from_str(&config).expect("valid YAML");
    let active = parsed["active_provider"].as_str().unwrap_or_default();
    assert!(
        !active.is_empty(),
        "goose needs an active_provider or it refuses to start:\n{config}"
    );
    let entry = &parsed["providers"][active];
    assert_eq!(
        entry["enabled"], true,
        "the active provider must be enabled:\n{config}"
    );
    assert_eq!(
        entry["configured"], true,
        "the active provider must be configured:\n{config}"
    );
    assert!(
        entry["model"]
            .as_str()
            .is_some_and(|model| !model.is_empty()),
        "the active provider needs a model:\n{config}"
    );

    // The shape the fixture documents for config.yaml.
    let documented = serde_yaml::from_str::<serde_yaml::Value>(&crate::support::fixture(
        "goose",
        "valid.config.yaml",
    ))
    .expect("the fixture is YAML");
    for key in ["active_provider", "providers"] {
        assert!(
            parsed.get(key).is_some() && documented.get(key).is_some(),
            "both the written config and the fixture carry {key}"
        );
    }
}

/// goose's own path rule is its config directory plus `custom_providers`, and
/// goose deliberately ignores `XDG_CONFIG_HOME` for it. The port must not
/// substitute an XDG path a goose install would never read. The relocation is
/// `GOOSE_PATH_ROOT` — the variable goose documents, and the one
/// `recovery::adapters::goose` declares — not the `GOOSE_CONFIG_ROOT` the Go
/// port invented.
#[test]
fn the_goose_path_is_the_one_goose_itself_resolves() {
    let schema = crate::support::fixture("goose", "schema.declarative-providers.rs");
    assert!(
        schema.contains("Paths::config_dir().join(\"custom_providers\")"),
        "the fixture must record the path rule: {schema}"
    );

    let mut env = crate::support::EnvGuard::new(&[
        ("XDG_CONFIG_HOME", "/xdg/config"),
        ("GOOSE_PATH_ROOT", ""),
    ]);
    assert_eq!(
        paths::goose_providers_dir("/home/operator"),
        "/home/operator/.config/goose/custom_providers",
        "goose ignores XDG_CONFIG_HOME for its config dir, so the port must too"
    );

    env.redirect("GOOSE_PATH_ROOT", "/opt/goose");
    assert_eq!(
        paths::goose_providers_dir("/home/operator"),
        "/opt/goose/custom_providers",
        "GOOSE_PATH_ROOT still wins, the way goose resolves it"
    );

    // goose's `validated_path_root` ignores a relative root, so the writer
    // must not follow one either (docs/software/goose/behaviours.md).
    env.redirect("GOOSE_PATH_ROOT", "opt/goose");
    assert_eq!(
        paths::goose_providers_dir("/home/operator"),
        "/home/operator/.config/goose/custom_providers",
        "a relative GOOSE_PATH_ROOT is ignored by goose and by the port"
    );

    let _ = expand_home("/home/operator", "");
}

/// A `config.yaml` the writer cannot merge into — a root that is not a mapping —
/// is refused rather than replaced, which is the invalid fixture's case.
#[test]
fn a_config_yaml_without_a_mapping_root_is_refused() {
    let invalid = crate::support::fixture("goose", "invalid.config.yaml");
    assert!(
        serde_yaml::from_str::<serde_yaml::Value>(&invalid)
            .expect("the fixture is YAML")
            .is_sequence(),
        "the invalid fixture must be the non-mapping root: {invalid:?}"
    );

    let harness = targets("goose-invalid");
    let _home = crate::support::EnvGuard::new(&[("HOME", harness.path("home").to_str().unwrap())]);
    harness.write("home/.config/goose/config.yaml", &invalid);

    let error = run_writer("goose config", &harness.config)
        .expect_err("the writer must refuse a config.yaml it cannot merge into");
    assert!(
        error.contains("mapping root"),
        "the refusal must say why: {error}"
    );
    assert_eq!(
        harness.read("home/.config/goose/config.yaml"),
        invalid,
        "the operator's file must be left exactly as it was"
    );
}

/// The bridge credential export is the one place the writer reaches for the
/// operator's shell rc files. Under a scratch HOME it must land in a delimited
/// block that leaves the rest of the file alone.
#[test]
fn the_bridge_credential_export_is_delimited_and_idempotent() {
    let harness = targets("goose-export");
    let home = harness.path("home");
    let _home = crate::support::EnvGuard::new(&[("HOME", home.to_str().unwrap())]);
    std::fs::write(home.join(".zshrc"), "# my shell\nexport EDITOR=vim\n")
        .expect("seed the rc file");

    run_writer("goose config", &harness.config).expect("first write");
    let first = crate::support::read(&home.join(".zshrc"));
    assert!(
        first.contains("# my shell") && first.contains("export EDITOR=vim"),
        "the operator's own rc lines must survive:\n{first}"
    );
    assert!(
        first.contains(">>> omega bridge credential") && first.contains("OMEGA_BRIDGE_AUTH_TOKEN="),
        "the export must be a delimited block:\n{first}"
    );

    run_writer("goose config", &harness.config).expect("second write");
    assert_eq!(
        crate::support::read(&home.join(".zshrc")),
        first,
        "the rc file is stable across syncs"
    );
}

fn model_id(family: &str) -> &'static str {
    match family {
        "nvidia" => "z-ai/glm-5.3-flash",
        _ => "deepseek-v4-flash:free",
    }
}
