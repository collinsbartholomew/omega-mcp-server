//! Chatbox — `config.json` in the Electron userData directory
//! (`~/.config/xyz.chatboxapp.ce/config.json` on Linux).
//!
//! Fixtures: `chatbox/schema.settings-schema.ts` (an excerpt of
//! `packages/chatbox-core/src/domain/settings/settings-schema.ts`, whose zod
//! schemas are the settings contract), `chatbox/valid.config.json` and
//! `chatbox/invalid.config.json`.

use crate::support::{assert_fixture_set, assert_no_writer, expand_home, inventory};

/// The settings contract is a record of provider entries keyed by provider id.
#[test]
fn the_vendored_excerpt_records_the_provider_record() {
    assert_fixture_set(
        "chatbox",
        "schema.settings-schema.ts",
        "valid.config.json",
        "invalid.config.json",
    );
    let schema = crate::support::fixture("chatbox", "schema.settings-schema.ts");
    assert!(
        schema.contains("export const ProviderSettingsSchema"),
        "the excerpt must name the provider schema: {schema}"
    );
    for field in ["apiKey", "apiHost", "models"] {
        assert!(
            schema.contains(field),
            "the excerpt must declare {field}: {schema}"
        );
    }
    assert!(
        schema.contains("providers: z.record(z.string(), ProviderSettingsSchema)"),
        "the excerpt must record providers as a record keyed by id: {schema}"
    );
}

/// A provider entry carries the host, the key and the model list with its
/// metadata.
#[test]
fn a_valid_config_is_a_record_of_provider_entries() {
    let valid = crate::support::fixture_json("chatbox", "valid.config.json");
    let provider = &valid["settings"]["providers"]["chatbox-ai"];
    assert_eq!(provider["apiHost"], "http://127.0.0.1:8091/v1");
    assert_eq!(provider["apiKey"], "bridge-credential");
    let model = &provider["models"][0];
    assert_eq!(model["modelId"], "nvidia/z-ai/glm-5.3-flash");
    assert_eq!(model["contextWindow"], 1_048_576);

    let invalid = crate::support::fixture_json("chatbox", "invalid.config.json");
    assert!(
        invalid["settings"]["providers"].is_array(),
        "the invalid fixture must be a list where a record belongs: {invalid:?}"
    );
}

/// The port has no Chatbox writer: the test names it and states what the config
/// must contain.
#[test]
fn the_missing_chatbox_writer_must_write_a_provider_record() {
    assert_no_writer(
        "chatbox config",
        &["config.json settings.providers.<id>{apiHost, apiKey, models}"],
    );

    let valid = crate::support::fixture_json("chatbox", "valid.config.json");
    let provider = &valid["settings"]["providers"]["chatbox-ai"];
    for field in ["apiHost", "apiKey", "models"] {
        assert!(
            !provider[field].is_null(),
            "a Chatbox writer must set {field}: {provider:?}"
        );
    }
}

/// The Linux path the inventory records.
#[test]
fn the_documented_linux_path_is_the_electron_user_data_directory() {
    let row = inventory("Chatbox");
    let path = crate::support::first_path_token(&row.linux_path);
    assert_eq!(
        expand_home(&path, "/home/operator"),
        "/home/operator/.config/xyz.chatboxapp.ce/config.json"
    );
    assert!(
        row.linux_path.contains("Electron userData"),
        "the inventory records how the path is resolved: {}",
        row.linux_path
    );
}
