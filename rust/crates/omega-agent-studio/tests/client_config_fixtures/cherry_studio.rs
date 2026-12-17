//! Cherry Studio — `~/.config/CherryStudio/` for the packaged app, with
//! `~/.cherrystudio/boot-config.json` the file a deployment can write before the
//! first run. Provider data itself lives in a SQLite database, so the boot
//! config is the file-based surface.
//!
//! Fixtures: `cherry-studio/schema.constants.ts` (an excerpt of
//! `src/main/core/paths/constants.ts`, which names both directories),
//! `cherry-studio/valid.boot-config.json` and `cherry-studio/invalid.boot-config.json`.

use crate::support::{assert_fixture_set, assert_no_writer, expand_home, inventory};

/// The constants file names both directories: the boot directory under home and
/// the packaged app's own data directory.
#[test]
fn the_vendored_excerpt_records_both_directories() {
    assert_fixture_set(
        "cherry-studio",
        "schema.constants.ts",
        "valid.boot-config.json",
        "invalid.boot-config.json",
    );
    let schema = crate::support::fixture("cherry-studio", "schema.constants.ts");
    for constant in ["CHERRY_HOME_DIRNAME", "CHERRY_HOME", "BOOT_CONFIG_PATH"] {
        assert!(
            schema.contains(constant),
            "the excerpt must name {constant}: {schema}"
        );
    }
    assert!(
        schema.contains("export const CHERRY_HOME = path.join(os.homedir(), CHERRY_HOME_DIRNAME)"),
        "the boot directory is the home directory plus .cherrystudio: {schema}"
    );
}

/// The boot config's provider list is an array of records with a host, a key and
/// their models.
#[test]
fn a_valid_boot_config_is_a_list_of_provider_records() {
    let valid = crate::support::fixture_json("cherry-studio", "valid.boot-config.json");
    let provider = &valid["providers"][0];
    assert_eq!(provider["id"], "omega");
    assert_eq!(provider["apiHost"], "http://127.0.0.1:8091/v1");
    assert_eq!(provider["apiKey"], "bridge-credential");
    assert_eq!(provider["models"][0]["id"], "nvidia/z-ai/glm-5.3-flash");
    assert_eq!(provider["models"][0]["contextWindow"], 1_048_576);

    let invalid = crate::support::fixture_json("cherry-studio", "invalid.boot-config.json");
    assert!(
        invalid["providers"].is_object(),
        "the invalid fixture must be a map where a list belongs: {invalid:?}"
    );
}

/// The port has no Cherry Studio writer: the test names it and states what the
/// config must contain.
#[test]
fn the_missing_cherry_studio_writer_must_write_the_boot_config() {
    assert_no_writer(
        "cherry studio config",
        &["boot-config.json providers[] with apiHost, apiKey and models"],
    );

    let valid = crate::support::fixture_json("cherry-studio", "valid.boot-config.json");
    let provider = &valid["providers"][0];
    for field in ["apiHost", "apiKey", "models"] {
        assert!(
            !provider[field].is_null(),
            "a Cherry Studio writer must set {field}: {provider:?}"
        );
    }
}

/// The Linux path the inventory records.
#[test]
fn the_documented_linux_path_is_the_cherry_studio_directories() {
    let row = inventory("Cherry Studio");
    let path = crate::support::first_path_token(&row.linux_path);
    assert_eq!(
        expand_home(&path, "/home/operator"),
        "/home/operator/.config/CherryStudio"
    );
    assert!(
        row.linux_path.contains(".cherrystudio"),
        "the inventory records the boot directory beside it: {}",
        row.linux_path
    );
}
