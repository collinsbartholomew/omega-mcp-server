//! Roo Code — `~/.roo/cli-settings.json` plus the extension's `roo-cline.*`
//! VS Code settings keys.
//!
//! Fixtures: `roo-code/schema.provider-settings.ts` (an excerpt of
//! `packages/types/src/provider-settings.ts`, whose zod union is the schema of
//! record), `roo-code/valid.cli-settings.json` and `roo-code/invalid.cli-settings.json`.

use crate::support::{assert_fixture_set, assert_no_writer, expand_home, inventory};

/// The schema of record is a discriminated union on `apiProvider`, so an entry
/// naming a provider outside the union is refused.
#[test]
fn the_vendored_excerpt_records_the_discriminated_union() {
    assert_fixture_set(
        "roo-code",
        "schema.provider-settings.ts",
        "valid.cli-settings.json",
        "invalid.cli-settings.json",
    );
    let schema = crate::support::fixture("roo-code", "schema.provider-settings.ts");
    assert!(
        schema.contains("z.discriminatedUnion(\"apiProvider\""),
        "the excerpt must name the union: {schema}"
    );
    assert!(
        schema.contains("openAiNativeSchema") && schema.contains("openAiSchema"),
        "the excerpt must name the flat schema the writer has to fill: {schema}"
    );
}

/// A profile entry is the union's shape: a named profile with a provider, its
/// endpoint and its model.
#[test]
fn a_valid_settings_file_carries_a_resolvable_profile() {
    let valid = crate::support::fixture_json("roo-code", "valid.cli-settings.json");
    let profiles = &valid["providerProfiles"];
    assert_eq!(profiles["current"], "omega");
    let entry = &profiles["profiles"][0];
    assert_eq!(entry["apiProvider"], "openai");
    assert_eq!(entry["openAiBaseUrl"], "http://127.0.0.1:8091/v1");
    assert_eq!(entry["openAiNativeApiKey"], "bridge-credential");
    assert_eq!(entry["openAiModelId"], "nvidia/z-ai/glm-5.3-flash");

    let invalid = crate::support::fixture_json("roo-code", "invalid.cli-settings.json");
    let broken = &invalid["providerProfiles"]["profiles"][0];
    assert_eq!(
        broken["apiProvider"], "omega-bridge",
        "the invalid fixture must name a provider outside the union: {broken:?}"
    );
    assert!(
        broken.get("openAiBaseUrl").is_none(),
        "and carry no endpoint to fall back to: {broken:?}"
    );
}

/// The port has no Roo Code writer: the test names it and states what the config
/// must contain.
#[test]
fn the_missing_roo_code_writer_must_write_a_profile() {
    assert_no_writer(
        "roo code config",
        &["cli-settings.json providerProfiles.profiles[] with apiProvider, base URL and model"],
    );

    let valid = crate::support::fixture_json("roo-code", "valid.cli-settings.json");
    let entry = &valid["providerProfiles"]["profiles"][0];
    for field in ["apiProvider", "openAiBaseUrl", "openAiModelId"] {
        assert!(
            entry[field].is_string(),
            "a Roo Code writer must set {field}: {entry:?}"
        );
    }
}

/// The Linux path the inventory records.
#[test]
fn the_documented_linux_path_is_the_roo_directory() {
    let row = inventory("Roo Code");
    let path = crate::support::first_path_token(&row.linux_path);
    assert_eq!(
        expand_home(&path, "/home/operator"),
        "/home/operator/.roo/cli-settings.json"
    );
    assert!(
        row.has_providers_section.contains("provider profiles")
            && row.schema_doc_url.contains("Roo-Code-Docs"),
        "the inventory records Roo's provider section: {}",
        row.has_providers_section
    );
}
