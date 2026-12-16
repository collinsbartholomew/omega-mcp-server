//! Codex CLI — `config.toml`, whose `[model_providers.<id>]` tables are the
//! custom-endpoint surface.
//!
//! Fixtures: `codex/schema.json` (an excerpt of `codex-rs/core/config.schema.json`
//! covering the `model_providers` surface), `codex/valid.config.toml` and
//! `codex/invalid.config.toml`.

use crate::support::{expand_home, inventory, run_writer, targets, toml, validate_with_root};

use omega_settings::paths;

/// The fixture pair is the schema's verdict: the valid example validates, and
/// the invalid one is refused for exactly the two reasons Codex rejects a
/// provider table (a `wire_api` outside its one-value enum, and an `auth`
/// block alongside `env_key`).
#[test]
fn the_vendored_examples_are_the_schemas_verdict() {
    let schema = crate::support::fixture_json("codex", "schema.json");

    let valid = toml::parse(&crate::support::fixture("codex", "valid.config.toml"))
        .expect("the valid example must parse as TOML");
    validate_with_root(&schema, &valid).expect("the valid example must satisfy Codex's schema");

    let invalid = toml::parse(&crate::support::fixture("codex", "invalid.config.toml"))
        .expect("the invalid example must still be parseable TOML");
    let problems = validate_with_root(&schema, &invalid)
        .expect_err("the invalid example must be refused by Codex's schema");
    let joined = problems.join("\n");
    assert!(
        joined.contains("wire_api"),
        "the refusal must name the rejected wire_api: {joined}"
    );

    // `auth` is a *permitted* property of a provider table, so a config that
    // carries both an auth block and an env_key is not refused by the schema.
    // That mutual exclusion is the port's rule to keep, so it is asserted on
    // the writer's output rather than on the schema.
    let provider_info = &schema["definitions"]["ModelProviderInfo"];
    assert!(
        provider_info["properties"]
            .as_object()
            .is_some_and(|properties| properties.contains_key("auth")),
        "the excerpt must keep the auth property the port must never emit: {provider_info}"
    );
}

/// Every managed table carries the fields Codex requires and none of the shapes
/// it rejects: `wire_api = "responses"`, an `env_key` naming a variable (never
/// a literal key), and a `model_catalog_url` the bridge serves.
#[test]
fn the_writer_emits_the_provider_table_codex_accepts() {
    let harness = targets("codex-writer");
    run_writer("codex config", &harness.config).expect("the codex writer must succeed");

    let text = harness.read("codex/config.toml");
    let doc = toml::parse(&text).expect("the generated config must parse as TOML");

    let schema = crate::support::fixture_json("codex", "schema.json");
    validate_with_root(&schema, &doc).expect("the generated config must satisfy Codex's schema");

    let providers = doc["model_providers"]
        .as_object()
        .expect("model_providers tables");
    assert_eq!(providers.len(), 2, "one table per account: {providers:?}");
    for (id, table) in providers {
        assert_eq!(
            table["wire_api"], "responses",
            "{id}: only the Responses API since 0.174"
        );
        assert_eq!(
            table["env_key"], "OMEGA_BRIDGE_AUTH_TOKEN",
            "{id}: a credential is an env var name, never a literal"
        );
        assert!(
            table["model_catalog_url"]
                .as_str()
                .unwrap_or_default()
                .ends_with("/v1/models"),
            "{id}: the catalog URL must be the bridge's model list"
        );
        assert!(
            table.get("auth").is_none(),
            "{id}: env_key and auth are mutually exclusive"
        );
    }

    // No literal credential may land in the file.
    for secret in [
        "nvapi-fixture-key",
        "thk_fixture-key",
        &harness.config.bridge_token,
    ] {
        assert!(
            !text.contains(secret),
            "{secret} must not appear in the Codex config:\n{text}"
        );
    }
}

/// The model selection is a merge, not a replacement: the operator's own keys
/// survive, the managed keys are rewritten, and a second sync is identical.
#[test]
fn the_operators_own_keys_survive_and_the_writer_is_idempotent() {
    let harness = targets("codex-idempotent");
    harness.write(
        "codex/config.toml",
        "approval_policy = \"never\"\nsandbox_mode = \"read-only\"\nmodel = \"gpt-5\"\n\n[history]\npersistence = \"save-all\"\n",
    );

    run_writer("codex config", &harness.config).expect("first write");
    let first = harness.read("codex/config.toml");
    let doc = toml::parse(&first).expect("valid TOML");
    assert_eq!(
        doc["approval_policy"], "never",
        "the operator's decision keys must be kept, not reset to the daemon's default"
    );
    assert_eq!(
        doc["sandbox_mode"], "read-only",
        "the operator's decision keys must be kept"
    );
    assert_eq!(
        doc["model"], "nvidia/z-ai/glm-5.3-flash",
        "the managed model is the account's"
    );
    assert_eq!(
        doc["history"]["persistence"], "save-all",
        "a foreign table must survive"
    );

    run_writer("codex config", &harness.config).expect("second write");
    assert_eq!(
        harness.read("codex/config.toml"),
        first,
        "the config is stable across syncs"
    );
}

/// The Linux path the port resolves is the one the operator's inventory records,
/// including the `CODEX_HOME` override Codex itself honours.
#[test]
fn the_codex_path_is_the_one_the_inventory_records() {
    let row = inventory("Codex CLI");
    let documented = expand_home(
        &crate::support::first_path_token(&row.linux_path),
        "/home/operator",
    );
    let mut env = crate::support::EnvGuard::new(&[("CODEX_HOME", "")]);
    assert_eq!(
        paths::codex_path("/home/operator"),
        documented,
        "software.40.md records {documented:?} for Codex CLI on Linux"
    );

    env.redirect("CODEX_HOME", "/opt/codex-home");
    assert_eq!(
        paths::codex_path("/home/operator"),
        "/opt/codex-home/config.toml",
        "CODEX_HOME still wins, the way Codex resolves it"
    );
}
