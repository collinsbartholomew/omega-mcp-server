//! avante.nvim — Neovim config: there is no config file, the user calls
//! `require("avante").setup{...}`, and the `providers` table is the schema.
//!
//! Fixtures: `avante/schema.config.lua` (an excerpt of `lua/avante/config.lua`
//! and `lua/avante/providers/openai.lua`), `avante/valid.config.lua` and
//! `avante/invalid.config.lua`.
//!
//! Lua cannot be parsed by the port, so these tests assert what the fixtures
//! record the config must contain — which is exactly the contract a future
//! writer has to satisfy.

use crate::support::{assert_fixture_set, assert_no_writer, inventory};

/// The schema of record is the defaults table plus the per-provider definitions.
#[test]
fn the_vendored_excerpt_records_the_providers_table() {
    assert_fixture_set(
        "avante",
        "schema.config.lua",
        "valid.config.lua",
        "invalid.config.lua",
    );
    let schema = crate::support::fixture("avante", "schema.config.lua");
    assert!(
        schema.contains("providers = {"),
        "the excerpt must name the providers table: {schema}"
    );
    for field in ["endpoint", "api_key_name", "model"] {
        assert!(
            schema.contains(field),
            "the excerpt must declare {field}: {schema}"
        );
    }
    assert!(
        schema.contains("provider_conf.endpoint:gsub(\"/+$\", \"\")"),
        "the excerpt must record that the endpoint is normalised: {schema}"
    );
}

/// A provider entry is the fixture's shape: an endpoint, a credential variable
/// name and a model.
#[test]
fn a_valid_config_is_a_provider_table_entry() {
    let valid = crate::support::fixture("avante", "valid.config.lua");
    assert!(
        valid.contains("endpoint = \"http://127.0.0.1:8091/v1\""),
        "the endpoint the fixture records: {valid:?}"
    );
    assert!(
        valid.contains("api_key_name = \"OMEGA_BRIDGE_AUTH_TOKEN\""),
        "the credential is an environment variable *name*: {valid:?}"
    );
    assert!(
        valid.contains("model = \"nvidia/z-ai/glm-5.3-flash\""),
        "the model the provider serves: {valid:?}"
    );

    let invalid = crate::support::fixture("avante", "invalid.config.lua");
    assert!(
        invalid.contains("providers = { \"omega\" }"),
        "the invalid fixture must be the non-table providers value: {invalid:?}"
    );
}

/// The port has no avante.nvim writer: the test names it and states what the
/// config must contain.
#[test]
fn the_missing_avante_writer_must_write_a_provider_table_entry() {
    assert_no_writer(
        "avante config",
        &["a providers table entry with endpoint, api_key_name and model"],
    );

    let valid = crate::support::fixture("avante", "valid.config.lua");
    for field in ["endpoint =", "api_key_name =", "model ="] {
        assert!(
            valid.contains(field),
            "an avante writer must set {field}: {valid:?}"
        );
    }
}

/// avante.nvim has no dedicated config file, which the inventory records as such
/// on every platform.
#[test]
fn the_inventory_records_that_there_is_no_config_file() {
    for row in [inventory("avante.nvim")] {
        assert!(
            row.linux_path.contains("Neovim config"),
            "the inventory must keep recording the absence of a file: {}",
            row.linux_path
        );
        assert_eq!(row.format, "Lua");
    }
}
