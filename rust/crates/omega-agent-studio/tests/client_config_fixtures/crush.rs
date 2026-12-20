//! Crush — `crushrc` + `crush.json`, the only client that expresses all four
//! provider capabilities (base URL, key, model metadata, enabled flag).
//!
//! Fixtures: `crush/schema.json` (an excerpt of crush's own `schema.json`,
//! which is the de-facto schema of `crush.json`), `crush/valid.crush.json` and
//! `crush/invalid.crush.json`.

use crate::support::{expand_home, inventory, run_writer, targets, validate_with_root};

use omega_settings::paths;

/// The schema excerpt is real JSON Schema, and the two example configs are the
/// contract: one satisfies it, the other is refused because a provider entry
/// carries a key the schema does not define.
#[test]
fn the_vendored_examples_are_the_schemas_verdict() {
    let schema = crate::support::fixture_json("crush", "schema.json");
    let valid = crate::support::fixture_json("crush", "valid.crush.json");
    validate_with_root(&schema, &valid).expect("the valid example must satisfy crush's schema");

    let invalid = crate::support::fixture_json("crush", "invalid.crush.json");
    let problems = validate_with_root(&schema, &invalid)
        .expect_err("the invalid example must be refused by crush's schema");
    let joined = problems.join("\n");
    assert!(
        joined.contains("api_key_env"),
        "the refusal must name the key crush's schema does not define: {joined}"
    );
    assert!(
        joined.contains("additionalProperties: false"),
        "the refusal must be the schema's strictness, not a guess: {joined}"
    );
}

/// The schema declares the provider attributes; the writer's generated
/// registrations must set exactly those, or Crush refuses the file.
#[test]
fn the_writer_emits_the_provider_fields_the_schema_declares() {
    let schema = crate::support::fixture_json("crush", "schema.json");
    let provider_properties = schema["$defs"]["ProviderConfig"]["properties"]
        .as_object()
        .expect("ProviderConfig properties");
    for field in ["id", "name", "base_url", "api_key", "type"] {
        assert!(
            provider_properties.contains_key(field),
            "the vendored schema no longer declares {field}: {provider_properties:?}"
        );
    }
    let model_required: Vec<String> = schema["$defs"]["Model"]["required"]
        .as_array()
        .expect("Model.required")
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_string())
        .collect();
    for field in ["id", "name", "context_window", "default_max_tokens"] {
        assert!(
            model_required.iter().any(|candidate| candidate == field),
            "the vendored schema no longer requires {field}: {model_required:?}"
        );
    }

    let harness = targets("crush-writer");
    run_writer("crush rc", &harness.config).expect("the crushrc writer must succeed");

    let rc = harness.read("crush/crushrc");
    let models = harness.read("crush/omega-models.sh");

    // The registrations live in the managed file beside the crushrc, and the
    // crushrc only references it.
    assert!(
        rc.contains("omega-models.sh"),
        "the crushrc must source the managed registrations file:\n{rc}"
    );
    assert!(
        !rc.contains("provider add"),
        "the operator's crushrc must stop being a rewrite target:\n{rc}"
    );

    for family in ["nvidia", "tokenharbor"] {
        assert!(
            models.contains(&format!("provider add '{family}'")),
            "the bridge provider for {family} is missing:\n{models:?}"
        );
    }
    assert!(
        models.contains(&format!(
            "--base-url '{}'",
            crate::support::bridge_base_url(&harness.config)
        )),
        "the provider must point at the bridge the schema calls base_url:\n{models:?}"
    );
    assert!(
        models.contains("--type completions"),
        "--type completions is one of the schema's provider types:\n{models:?}"
    );

    // Every model registration the writer emits carries the attributes the
    // schema requires of a Model: a name, a context window and a max-tokens.
    let mut registrations = 0;
    for line in models.lines().filter(|line| line.contains("model add ")) {
        registrations += 1;
        for flag in ["--name ", "--context-window ", "--default-max-tokens "] {
            assert!(
                line.contains(flag),
                "a model registration without {flag} would be refused by Crush:\n{line}"
            );
        }
    }
    assert_eq!(
        registrations, 2,
        "one registration per allowlist model:\n{models:?}"
    );
}

/// The operator's own lines are the reason the managed block is delimited, and
/// a second sync must be byte-identical so a daemon that rewrites every cycle
/// never churns the file.
#[test]
fn the_operators_own_lines_survive_and_the_writer_is_idempotent() {
    let harness = targets("crush-idempotent");
    harness.write(
        "crush/crushrc",
        "#!/usr/bin/env bash\n\nhook add PostToolUse --name mine --command \"true\"\n",
    );

    run_writer("crush rc", &harness.config).expect("first write");
    let first_rc = harness.read("crush/crushrc");
    let first_models = harness.read("crush/omega-models.sh");

    assert!(
        first_rc.contains("hook add PostToolUse --name mine"),
        "the operator's own line must survive:\n{first_rc}"
    );
    assert!(
        first_rc.contains(">>> omega managed providers"),
        "the managed region must be delimited:\n{first_rc}"
    );

    run_writer("crush rc", &harness.config).expect("second write");
    assert_eq!(
        harness.read("crush/crushrc"),
        first_rc,
        "the crushrc is stable across syncs"
    );
    assert_eq!(
        harness.read("crush/omega-models.sh"),
        first_models,
        "the registrations are stable across syncs"
    );
}

/// A discovery failure must not erase a working file: with no usable provider
/// the writer leaves the operator's crushrc exactly as it is.
#[test]
fn an_empty_catalog_leaves_the_operators_crushrc_alone() {
    let mut harness = targets("crush-empty");
    let seeded = "#!/usr/bin/env bash\n\noption request-timeout 1500\n";
    harness.write("crush/crushrc", seeded);
    harness.config.providers.clear();

    run_writer("crush rc", &harness.config).expect("the writer must succeed with no providers");
    assert_eq!(
        harness.read("crush/crushrc"),
        seeded,
        "a discovery failure must not erase a working file"
    );
}

/// The Linux path the port resolves is the one the operator's inventory
/// records for Crush.
#[test]
fn the_crushrc_path_is_the_one_the_inventory_records() {
    // Crush honours CRUSH_GLOBAL_CONFIG and XDG_CONFIG_HOME; the test clears
    // both so the resolution is the platform default and not whatever the
    // operator has exported.
    let _env = crate::support::EnvGuard::new(&[
        ("CRUSH_GLOBAL_CONFIG", ""),
        ("XDG_CONFIG_HOME", ""),
    ]);
    let row = inventory("Crush");
    let documented = expand_home(
        &crate::support::first_path_token(&row.linux_path),
        "/home/operator",
    );
    let resolved = paths::crush_rc_path("/home/operator");
    assert_eq!(
        resolved, documented,
        "software.40.md records {documented:?} for Crush on Linux"
    );
}

/// The inventory half follows the writer half on `XDG_CONFIG_HOME`: the
/// clients whose research documents the variable (crush, zed, kilo-code)
/// resolve their `~/.config` inventory rows under it, and goose — which
/// documents that it does NOT read the variable — keeps the literal base.
/// The writer half (`paths::crush_rc_path`) has always honoured the variable;
/// before this fix the inventory half ignored it and the two halves wrote two
/// different files, both logged as success.
#[test]
fn the_inventory_half_follows_the_writer_half_on_xdg() {
    let resolve = |slug: &str| {
        let settings =
            omega_settings::defaults::defaults_for("/home/operator", &|_: &str| String::new());
        let entry = settings
            .software
            .into_iter()
            .find(|entry| entry.slug == slug)
            .unwrap_or_else(|| panic!("{slug} is not in the inventory"));
        omega_agent_studio::writers::Descriptor::resolve(
            &entry,
            "/home/operator",
            omega_agent_studio::writers::Platform::Linux,
        )
        .path
    };

    // No variable: the researched literals stand.
    let mut env = crate::support::EnvGuard::new(&[("XDG_CONFIG_HOME", "")]);
    assert_eq!(resolve("crush"), "/home/operator/.config/crush/crushrc");
    assert_eq!(
        resolve("goose"),
        "/home/operator/.config/goose/config.yaml",
        "goose does not read XDG at all"
    );

    // Variable set: crush, zed and kilo-code move under it — the same base
    // `paths::crush_rc_path` and `paths::zed_settings_path` resolve to —
    // while goose's row stays literal.
    env.redirect("XDG_CONFIG_HOME", "/xdg/config");
    assert_eq!(resolve("crush"), "/xdg/config/crush/crushrc");
    assert_eq!(resolve("zed"), "/xdg/config/zed/settings.json");
    assert_eq!(resolve("kilo-code"), "/xdg/config/kilo/kilo.jsonc");
    assert_eq!(
        resolve("goose"),
        "/home/operator/.config/goose/config.yaml",
        "goose documents that it does not read XDG_CONFIG_HOME"
    );

    // And the writer half agrees with the inventory half for crush: one base,
    // one leaf, one file.
    assert_eq!(
        paths::crush_rc_path("/home/operator"),
        "/xdg/config/crush/crushrc",
        "the two halves of the binary must point at one file"
    );
}
