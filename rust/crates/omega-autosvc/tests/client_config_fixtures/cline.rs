//! Cline — `~/.cline`, the home directory every platform resolves the same way,
//! holding the CLI's `settings/providers.json`.
//!
//! Fixtures: `cline/schema.disk.ts` (an excerpt of
//! `apps/vscode/src/core/storage/disk.ts`, whose `getClineHomePath()` is the path
//! contract), `cline/valid.providers.json` (a real example from the repo's CLI
//! test fixtures, reshaped to a provider entry) and `cline/invalid.providers.json`.

use crate::support::{assert_fixture_set, assert_no_writer, expand_home, inventory};

/// The path contract is `getClineHomePath()`: the home directory plus `.cline`,
/// on every platform.
#[test]
fn the_vendored_excerpt_records_the_path_contract() {
    assert_fixture_set(
        "cline",
        "schema.disk.ts",
        "valid.providers.json",
        "invalid.providers.json",
    );
    let schema = crate::support::fixture("cline", "schema.disk.ts");
    assert!(
        schema.contains("function getClineHomePath(): string {"),
        "the excerpt must name the resolver: {schema}"
    );
    assert!(
        schema.contains("path.join(os.homedir(), \".cline\")"),
        "the resolver must be the home directory plus .cline: {schema}"
    );
    assert!(
        schema.contains("settings/providers.json"),
        "the excerpt must record the CLI settings layout: {schema}"
    );
}

/// A providers.json is a versioned record with a `providers` map whose entries
/// carry `settings`; the fixture's valid example is that shape.
#[test]
fn a_valid_providers_file_is_a_mapping_of_provider_records() {
    let valid = crate::support::fixture_json("cline", "valid.providers.json");
    assert_eq!(valid["version"], 1);
    let providers = valid["providers"].as_object().expect("a providers mapping");
    let entry = &providers["omega"];
    assert_eq!(entry["settings"]["provider"], "openai");
    assert_eq!(entry["settings"]["model"], "nvidia/z-ai/glm-5.3-flash");
    assert_eq!(entry["settings"]["baseUrl"], "http://127.0.0.1:8091/v1");

    let invalid = crate::support::fixture_json("cline", "invalid.providers.json");
    let broken = invalid["providers"]
        .as_object()
        .expect("a providers mapping");
    assert!(
        broken["omega"].get("settings").is_none(),
        "the invalid fixture must be the entry with no settings object: {broken:?}"
    );
}

/// The port has no Cline writer: the test names it and states what the config
/// must contain.
#[test]
fn the_missing_cline_writer_must_write_a_providers_record() {
    assert_no_writer(
        "cline config",
        &["settings/providers.json with providers.<id>.settings{provider, model, baseUrl}"],
    );

    let valid = crate::support::fixture_json("cline", "valid.providers.json");
    let entry = &valid["providers"]["omega"]["settings"];
    for field in ["provider", "model", "baseUrl"] {
        assert!(
            entry[field].is_string(),
            "a Cline writer must set {field}: {entry:?}"
        );
    }
}

/// The Linux path the inventory records.
#[test]
fn the_documented_linux_path_is_the_cline_home_directory() {
    let row = inventory("Cline");
    let path = crate::support::first_path_token(&row.linux_path);
    assert_eq!(path, "~/.cline");
    assert_eq!(
        expand_home(&path, "/home/operator"),
        "/home/operator/.cline"
    );
}
