//! Kilo Code — `~/.config/kilo/kilo.json` (or `.jsonc`), plus the project-level
//! `.kilocode`/`.kilo` directories walked upward.
//!
//! Fixtures: `kilo-code/schema.global.ts` (an excerpt of
//! `packages/core/src/global.ts` and `packages/opencode/src/config/paths.ts`,
//! which together define the config directory and the discovery order),
//! `kilo-code/valid.kilo.json` and `kilo-code/invalid.kilo.json`.

use crate::support::{assert_fixture_set, assert_no_writer, expand_home, inventory};

/// The config directory is `xdgConfig` plus the app name, and the files
/// discovered under it are `kilo.json`/`kilo.jsonc`.
#[test]
fn the_vendored_excerpt_records_the_config_directory() {
    assert_fixture_set(
        "kilo-code",
        "schema.global.ts",
        "valid.kilo.json",
        "invalid.kilo.json",
    );
    let schema = crate::support::fixture("kilo-code", "schema.global.ts");
    assert!(
        schema.contains("const app = \"kilo\""),
        "the excerpt must name the app directory: {schema}"
    );
    assert!(
        schema.contains("const config = path.join(clean(xdgConfig)!, app)"),
        "the excerpt must record the XDG config resolution: {schema}"
    );
    assert!(
        schema.contains("targets: [\".kilocode\", \".kilo\"]"),
        "the excerpt must record the project-level discovery: {schema}"
    );
}

/// A kilo.json `provider` block is a map of provider records, each with its
/// options and models.
#[test]
fn a_valid_config_is_a_mapping_of_provider_records() {
    let valid = crate::support::fixture_json("kilo-code", "valid.kilo.json");
    let provider = &valid["provider"]["omega"];
    assert_eq!(provider["name"], "Omega bridge");
    assert_eq!(provider["options"]["baseURL"], "http://127.0.0.1:8091/v1");
    assert_eq!(provider["options"]["apiKey"], "${OMEGA_BRIDGE_AUTH_TOKEN}");
    assert_eq!(
        valid["provider"]["omega"]["models"]["nvidia/z-ai/glm-5.3-flash"]["name"],
        "GLM 5.3 Flash"
    );

    let invalid = crate::support::fixture_json("kilo-code", "invalid.kilo.json");
    assert!(
        invalid["provider"].is_array(),
        "the invalid fixture must be the non-mapping provider block: {invalid:?}"
    );
}

/// The port has no Kilo Code writer: the test names it and states what the
/// config must contain.
#[test]
fn the_missing_kilo_code_writer_must_write_a_provider_block() {
    assert_no_writer(
        "kilo code config",
        &["kilo.json provider.<id>{options.baseURL, options.apiKey, models}"],
    );

    let valid = crate::support::fixture_json("kilo-code", "valid.kilo.json");
    let provider = &valid["provider"]["omega"];
    assert!(
        provider["options"]["baseURL"].is_string(),
        "a Kilo Code writer must set the endpoint: {provider:?}"
    );
    assert!(
        provider["models"].is_object(),
        "a Kilo Code writer must register its models: {provider:?}"
    );
}

/// The Linux path the inventory records.
#[test]
fn the_documented_linux_path_is_the_kilo_config_directory() {
    let row = inventory("Kilo Code");
    // The inventory records both file names the client accepts.
    let path = crate::support::first_path_token(&row.linux_path);
    assert_eq!(path, "~/.config/kilo/kilo.json|kilo.jsonc");
    assert_eq!(
        expand_home(&path, "/home/operator"),
        "/home/operator/.config/kilo/kilo.json|kilo.jsonc",
        "the config directory is XDG config plus the app name"
    );
    assert!(
        row.linux_path.contains(".kilocode") && row.linux_path.contains(".kilo"),
        "the inventory records the project-level discovery alongside it: {}",
        row.linux_path
    );
}
