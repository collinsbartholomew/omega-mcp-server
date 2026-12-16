//! LibreChat — `<project-root>/librechat.yaml`, whose `endpoints.custom[]`
//! entries carry a base URL, a key and a model list.
//!
//! Fixtures: `librechat/schema.loadCustomConfig.js` (an excerpt of
//! `api/server/services/Config/loadCustomConfig.js`, which resolves the file from
//! the project root), `librechat/valid.librechat.yaml` and
//! `librechat/invalid.librechat.yaml`.

use crate::support::{assert_fixture_set, assert_no_writer, inventory};

/// The config file is resolved from the project root, not from the user's home.
#[test]
fn the_vendored_excerpt_records_the_project_root_resolution() {
    assert_fixture_set(
        "librechat",
        "schema.loadCustomConfig.js",
        "valid.librechat.yaml",
        "invalid.librechat.yaml",
    );
    let schema = crate::support::fixture("librechat", "schema.loadCustomConfig.js");
    assert!(
        schema.contains("const defaultConfigPath = path.resolve(projectRoot, 'librechat.yaml');"),
        "the excerpt must record the file's resolution: {schema}"
    );
    assert!(
        schema.contains("loadLocal: loadYaml"),
        "the excerpt must record that the file is YAML: {schema}"
    );
}

/// A custom endpoint carries the base URL, the credential and its models.
#[test]
fn a_valid_config_carries_a_custom_endpoint() {
    let valid: serde_yaml::Value = serde_yaml::from_str(&crate::support::fixture(
        "librechat",
        "valid.librechat.yaml",
    ))
    .expect("the fixture is YAML");
    let endpoint = &valid["endpoints"]["custom"][0];
    assert_eq!(endpoint["name"], "Omega bridge");
    assert_eq!(endpoint["baseURL"], "http://127.0.0.1:8091/v1");
    assert_eq!(endpoint["apiKey"], "${OMEGA_BRIDGE_AUTH_TOKEN}");
    assert_eq!(
        endpoint["models"]["default"][0],
        "nvidia/z-ai/glm-5.3-flash"
    );

    let invalid: serde_yaml::Value = serde_yaml::from_str(&crate::support::fixture(
        "librechat",
        "invalid.librechat.yaml",
    ))
    .expect("the fixture is YAML");
    assert!(
        invalid["endpoints"]["custom"].is_string(),
        "the invalid fixture must be a string where a list of endpoints belongs: {invalid:?}"
    );
}

/// The port has no LibreChat writer: the test names it and states what the
/// config must contain.
#[test]
fn the_missing_librechat_writer_must_write_a_custom_endpoint() {
    assert_no_writer(
        "librechat config",
        &["librechat.yaml endpoints.custom[] with baseURL, apiKey and models"],
    );

    let valid: serde_yaml::Value = serde_yaml::from_str(&crate::support::fixture(
        "librechat",
        "valid.librechat.yaml",
    ))
    .expect("the fixture is YAML");
    let endpoint = &valid["endpoints"]["custom"][0];
    for field in ["baseURL", "apiKey", "models"] {
        assert!(
            !endpoint[field].is_null(),
            "a LibreChat writer must set {field}: {endpoint:?}"
        );
    }
}

/// LibreChat's path is the project root, which the inventory records as such
/// rather than as a home-relative file.
#[test]
fn the_documented_path_is_the_project_root() {
    let row = inventory("LibreChat");
    let path = crate::support::first_path_token(&row.linux_path);
    assert_eq!(
        path, "<project-root>/librechat.yaml",
        "the inventory must keep recording it as a project file: {path}"
    );
    assert_eq!(row.format, "YAML");
}
