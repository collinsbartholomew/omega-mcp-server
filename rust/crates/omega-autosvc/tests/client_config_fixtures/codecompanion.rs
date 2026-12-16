//! codecompanion.nvim — Neovim config: there is no config file, the user calls
//! `require("codecompanion").setup{...}`, and the `adapters` table is the schema.
//!
//! Fixtures: `codecompanion/schema.config.lua` (an excerpt of
//! `lua/codecompanion/config.lua`, `lua/codecompanion/schema.lua` and
//! `lua/codecompanion/adapters/http/openai.lua`), `codecompanion/valid.config.lua`
//! and `codecompanion/invalid.config.lua`.

use crate::support::{assert_fixture_set, assert_no_writer, inventory};

/// The schema of record is the adapter catalogue plus the per-adapter schema
/// table.
#[test]
fn the_vendored_excerpt_records_the_adapters_table() {
    assert_fixture_set(
        "codecompanion",
        "schema.config.lua",
        "valid.config.lua",
        "invalid.config.lua",
    );
    let schema = crate::support::fixture("codecompanion", "schema.config.lua");
    assert!(
        schema.contains("adapters = {") && schema.contains("http = {"),
        "the excerpt must name the adapters.http catalogue: {schema}"
    );
    for field in ["url =", "env = {", "api_key"] {
        assert!(
            schema.contains(field),
            "the excerpt must declare {field}: {schema}"
        );
    }
    assert!(
        schema.contains("lua/codecompanion/schema.lua"),
        "the excerpt must name the schema module the validator reads: {schema}"
    );
}

/// An adapter entry is the fixture's shape: a URL and the credential variable.
#[test]
fn a_valid_config_is_an_adapter_entry() {
    let valid = crate::support::fixture("codecompanion", "valid.config.lua");
    assert!(
        valid.contains("url = \"http://127.0.0.1:8091/v1/responses\""),
        "the endpoint the fixture records: {valid:?}"
    );
    assert!(
        valid.contains("api_key = \"OMEGA_BRIDGE_AUTH_TOKEN\""),
        "the credential is an environment variable *name*: {valid:?}"
    );

    let invalid = crate::support::fixture("codecompanion", "invalid.config.lua");
    assert!(
        invalid.contains("http = { \"omega\" }"),
        "the invalid fixture must be the non-table adapters value: {invalid:?}"
    );
}

/// The port has no codecompanion.nvim writer: the test names it and states what
/// the config must contain.
#[test]
fn the_missing_codecompanion_writer_must_write_an_adapter_entry() {
    assert_no_writer(
        "codecompanion config",
        &["an adapters.http entry with url and env.api_key"],
    );

    let valid = crate::support::fixture("codecompanion", "valid.config.lua");
    for field in ["url =", "api_key ="] {
        assert!(
            valid.contains(field),
            "a codecompanion writer must set {field}: {valid:?}"
        );
    }
}

/// codecompanion.nvim has no dedicated config file, which the inventory records
/// as such on every platform.
#[test]
fn the_inventory_records_that_there_is_no_config_file() {
    let row = inventory("codecompanion.nvim");
    assert!(
        row.linux_path.contains("Neovim config"),
        "the inventory must keep recording the absence of a file: {}",
        row.linux_path
    );
    assert_eq!(row.format, "Lua");
}
