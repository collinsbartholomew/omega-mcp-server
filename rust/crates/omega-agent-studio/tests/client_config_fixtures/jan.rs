//! Jan — `~/.jan/config.toml`, the Jan Agent's user-wide provider config.
//!
//! Fixtures: `jan/schema.global_config.rs` (an excerpt of
//! `src-tauri/src/core/agent/global_config.rs`, whose `GlobalConfigToml` is the
//! schema of record for the file), `jan/valid.config.toml` and
//! `jan/invalid.config.toml`.

use crate::support::{assert_fixture_set, assert_no_writer, expand_home, inventory, toml};

/// The schema of record is a serde struct: a flat settings header followed by a
/// map of provider tables. A missing file is an empty provider set, not an error.
#[test]
fn the_vendored_excerpt_records_the_struct() {
    assert_fixture_set(
        "jan",
        "schema.global_config.rs",
        "valid.config.toml",
        "invalid.config.toml",
    );
    let schema = crate::support::fixture("jan", "schema.global_config.rs");
    assert!(
        schema.contains("struct GlobalConfigToml"),
        "the excerpt must name the struct: {schema}"
    );
    assert!(
        schema.contains("providers: HashMap<String, GlobalProviderEntry>"),
        "the excerpt must record the provider map: {schema}"
    );
    assert!(
        schema.contains("[providers.my-provider]") && schema.contains("api_key = \"sk-...\""),
        "the excerpt must carry the template's provider table: {schema}"
    );
}

/// A valid config.toml is the template's shape: `default_model`, then one
/// provider table with `api_key`, `base_url` and `models`.
#[test]
fn a_valid_config_is_the_templates_shape() {
    let valid = toml::parse(&crate::support::fixture("jan", "valid.config.toml"))
        .expect("the fixture is TOML");
    assert_eq!(valid["default_model"], "nvidia/z-ai/glm-5.3-flash");
    let provider = &valid["providers"]["omega"];
    assert_eq!(provider["api_key"], "bridge-credential");
    assert_eq!(provider["base_url"], "http://127.0.0.1:8091/v1");
    assert_eq!(provider["models"][0], "nvidia/z-ai/glm-5.3-flash");

    let invalid = toml::parse(&crate::support::fixture("jan", "invalid.config.toml"))
        .expect("the fixture is TOML");
    assert!(
        invalid["providers"].is_array(),
        "the invalid fixture must be a list where a map of tables belongs: {invalid:?}"
    );
}

/// The port has no Jan writer: the test names it and states what the config must
/// contain.
#[test]
fn the_missing_jan_writer_must_write_provider_tables() {
    assert_no_writer(
        "jan config",
        &["config.toml [providers.<id>] with api_key, base_url and models"],
    );

    let valid = toml::parse(&crate::support::fixture("jan", "valid.config.toml"))
        .expect("the fixture is TOML");
    let provider = &valid["providers"]["omega"];
    for field in ["api_key", "base_url", "models"] {
        assert!(
            !provider[field].is_null(),
            "a Jan writer must set {field}: {provider:?}"
        );
    }
}

/// The Linux path the inventory records, including the per-project layout.
#[test]
fn the_documented_linux_path_is_the_jan_home() {
    let row = inventory("Jan");
    let path = crate::support::first_path_token(&row.linux_path);
    assert_eq!(
        expand_home(&path, "/home/operator"),
        "/home/operator/.jan/config.toml"
    );
    assert!(
        row.linux_path.contains("~/.jan/projects/"),
        "the inventory records the per-project agent.toml beside it: {}",
        row.linux_path
    );
}
