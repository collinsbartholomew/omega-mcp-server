//! avantenvim.rs — avante.nvim: a Neovim plugin whose *configuration* is a Lua
//! module and whose *state* is a JSON file. Only the second one is declared.
//!
//! ## The question that decides this file
//!
//! `avantenvim/README.md:10-13` gives the config path on all three platforms as
//! the same prose: ``require("avante").setup{...}`` (no dedicated file)`, format
//! **Lua**. There is therefore no config file to point an artifact at, and even
//! if there were, **there is no `Shape` variant for a Lua module** — and a
//! variant is not the missing piece anyway. `classify.rs`'s detectors read JSON,
//! JSONC, TOML, SQLite headers and `NAME=value` env files. Nothing here parses
//! Lua, so a `Shape::Lua` would be a declaration the registry cannot act on:
//! the lie `codeium.rs` refuses to tell. **This adapter declares no Lua
//! artifact**, and the config surface is named here as a refusal instead.
//!
//! What avante *does* write is JSON, and it is the one artifact worth declaring:
//!
//! - **`stdpath("state")/avante/config.json`** — the last-used-model state.
//!   `M.save_last_model` writes `last_model`, `last_provider` and
//!   `save_provider`; `M.get_last_used_model` reads them back and
//!   `apply_model_selection` **overwrites the configured provider and model
//!   with them** (`avantenvim/behaviours.md:13`). So the *effective* provider at
//!   the first request can differ from the configured one, and the file is the
//!   only copy of that choice. It is `Shape::Json`, the registry can parse it,
//!   and `detect_config_corrupt` fires on it.
//!
//! ## `stdpath("state")`, resolved per platform (rule 54)
//!
//! Neovim's own `starting.txt`, *Standard Paths*, STATE DIRECTORY row:
//!
//! > Unix: `~/.local/state` → `~/.local/state/nvim`
//! > Windows: `~/AppData/Local` → `~/AppData/Local/nvim-data`
//!
//! with `$XDG_STATE_HOME` replacing the left column when set. macOS follows the
//! Unix column — the table's two columns are *Unix* and *Windows*, and Neovim
//! applies XDG on macOS unchanged. `$NVIM_APPNAME` then replaces the
//! `nvim`/`nvim-data` leaf: "setting `$NVIM_APPNAME` to 'foo' … will cause Nvim
//! to look for configuration files in `$XDG_CONFIG_HOME/foo` instead of
//! `$XDG_CONFIG_HOME/nvim`" (same section). Hardcoding `~/.local/state/nvim`
//! would be wrong on Windows and silently wrong for every operator who isolates
//! their config, which is why both are resolved here rather than assumed.
//!
//! ## The client heals this file itself, and that is a licence with a limit
//!
//! `avantenvim/behaviours.md:14` documents three recoveries, all of them the
//! client's own and all of them lossy-but-safe: an empty file warns and is
//! `os.remove`d; invalid JSON or a wrong shape warns and is **renamed to
//! `<path>.bad`, kept rather than deleted**; an unknown `last_provider` warns,
//! the file is removed and defaults are used
//! (`avantenvim/messages.md:34-36`). So `CONFIG-CORRUPT` is a `self_heal`: the
//! client performs it unattended.
//!
//! **But the `.bad` sibling is not declared as a `Backups` set, and that is the
//! load-bearing decision in this file.** `Backups.pattern` feeds
//! `runner::backups_newest_first`, which treats a match as a *restore source*,
//! and `detect_stale_backup`, which condemns a match past 30 days for pruning —
//! and `STALE-BACKUP` carries an automatic verb. A `.bad` file is by definition
//! the document that failed to parse. Declaring it would let the tool restore
//! corruption over a working file and then delete the only evidence of what the
//! operator lost. Quarantine is not a backup set. `backups: None` is therefore
//! the honest declaration, and it costs nothing: with no declared set the
//! runner finds no candidates and takes its refusal branch, which snapshots and
//! writes nothing.
//!
//! `resets_to_empty` stays `false` for the same reason in reverse. The client
//! *removes* the file; it does not write an empty document. Writing `{}` would
//! be a recovery the client does not perform, and avante regenerates the file
//! on the next `save_last_model` anyway.
//!
//! ## Two vocabularies, kept apart
//!
//! Only the software vocabulary is carried. avante is a plugin with **no process
//! exit codes** (`avantenvim/status-codes.md:52`), and the only HTTP status its
//! source branches on is the `/models` listing
//! (`status-codes.md:42-48`: the chat path does not branch on status at all).
//! A provider 401 relayed through a chat turn is `CREDENTIAL-INVALID` and names
//! the provider account; a spend-cap 429 is `PROVIDER-QUOTA-EXHAUSTED` and names
//! the account's billing. Neither is ever phrased as avante crashing, and no
//! quota class is invented for a client that reads no `x-ratelimit-*` header
//! (`behaviours.md:47`).
//!
//! avante's own agent surface is **ACP over stdio, not MCP**
//! (`PLUGIN-MCP-SURFACE.md` §31, verdict UNKNOWN for MCP), so no MCP key is
//! declared and `PLUGIN-MCP-BROKEN` is not claimed. Its ACP failures —
//! `Timed out stopping ACP client`, `session/new returned an invalid sessionId`,
//! a two-second cancel grace — are real, and they are runtime failures of a
//! child process rather than anything a file repair reaches.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// Neovim's own sub-directory of the state base when `$NVIM_APPNAME` is unset.
///
/// The two spellings are not a stylistic difference: `starting.txt`'s STATE
/// DIRECTORY row gives `nvim` on Unix and `nvim-data` on Windows, and the
/// Windows one is shared with `stdpath("data")`. A single hardcoded leaf is
/// wrong on one of the two.
const NVIM_STATE_LEAF: &str = "nvim";
const NVIM_DATA_LEAF: &str = "nvim-data";

/// The plugin's own directory under `stdpath("state")`.
///
/// `get_config_dir_path()` is `vim.fs.joinpath(vim.fn.stdpath("state"),
/// "avante")`, and the same directory holds chat history, pasted images and ACP
/// session metadata (`avantenvim/behaviours.md:30`).
pub const AVANTE_STATE_DIR: &str = "avante";

/// The last-used-model state file: `stdpath("state")/avante/config.json`.
pub const LAST_USED_MODEL_FILE: &str = "config.json";

/// `stdpath("state")`, resolved per platform and per environment.
///
/// Three inputs, in the order the client reads them: `$XDG_STATE_HOME` replaces
/// the platform's base directory whenever it is set; the platform then
/// contributes its leaf (`nvim` on Unix including macOS, `nvim-data` on
/// Windows); and `$NVIM_APPNAME` replaces that leaf when set, which is how an
/// operator isolates one Neovim configuration from another.
///
/// Neither variable is directory-tested here, because neither is by Neovim:
/// `stdpath` takes `os.getenv(...) or <default>`, so a set-but-absent
/// `$XDG_STATE_HOME` still wins and the plugin creates the directory itself.
/// That is the opposite of the Copilot credential lookup in
/// `codecompanionnvim.rs`, which does test every candidate — the two are not
/// interchangeable and the difference is recorded rather than smoothed over.
///
/// Every argument is supplied by the caller so the path logic carries no
/// `cfg(windows)`-only branch and no machine-specific path (rule 54). An empty
/// home is no target, never a relative path in the working directory.
pub fn nvim_state_dir(home: &str, xdg_state_home: &str, app_name: &str) -> String {
    if home.is_empty() {
        return String::new();
    }
    let base = if xdg_state_home.is_empty() {
        if cfg!(windows) {
            home_path(home, "AppData/Local")
        } else {
            home_path(home, ".local/state")
        }
    } else {
        // Trailing separators are trimmed rather than passed through: `home_path`
        // joins verbatim, so `$XDG_STATE_HOME=/tmp/state/` would otherwise
        // produce a doubled separator in the middle of the path.
        let trimmed = xdg_state_home.trim_end_matches(['/', '\\']);
        if trimmed.is_empty() {
            return String::new();
        }
        trimmed.to_string()
    };
    let leaf = if app_name.is_empty() {
        if cfg!(windows) {
            NVIM_DATA_LEAF
        } else {
            NVIM_STATE_LEAF
        }
    } else {
        app_name
    };
    home_path(&base, leaf)
}

/// `stdpath("state")` on the host this binary was built for.
///
/// Read from the environment rather than compiled in, so the same binary is
/// right wherever it runs. A test drives the parameter form so every platform
/// variant is provable on whichever host compiles it.
pub fn nvim_state_dir_here(home: &str) -> String {
    let lookup = crate::env::default_lookup();
    nvim_state_dir(home, &lookup("XDG_STATE_HOME"), &lookup("NVIM_APPNAME"))
}

/// The last-used-model state file, `stdpath("state")/avante/config.json`.
pub fn last_used_model_path(state_dir: &str) -> String {
    if state_dir.is_empty() {
        return String::new();
    }
    home_path(
        &home_path(state_dir, AVANTE_STATE_DIR),
        LAST_USED_MODEL_FILE,
    )
}

/// avante.nvim — one declared artifact, because one is the only one this
/// registry can act on.
pub fn avantenvim(home: &str) -> Adapter {
    let state = nvim_state_dir_here(home);
    Adapter {
        slug: "avantenvim",
        display: "avante.nvim",
        artifacts: vec![Artifact {
            // The last-used-model state: JSON, parseable, and the file whose
            // contents override the configured provider at the first request.
            id: "last-used-model",
            path: last_used_model_path(&state),
            shape: Shape::Json,
            gate_installed: true,
            // PATH-RELOCATED, and it is the variable that matters most here:
            // `$NVIM_APPNAME` replaces the `nvim`/`nvim-data` leaf of every
            // `stdpath`, so an operator who isolates their config has avante's
            // state under a different directory entirely. `$XDG_STATE_HOME`
            // replaces the base. Both are listed with the defaults they would
            // shadow, so setting one to where it already points is not a
            // finding.
            relocation_vars: &["NVIM_APPNAME", "XDG_STATE_HOME"],
            default_roots: &[
                ".local/state",
                ".local/state/nvim",
                "AppData/Local",
                "AppData/Local/nvim-data",
            ],
            ..Artifact::bare()
        }],
        self_heals: vec![FailureClass::ConfigCorrupt],
        degrades_silently: vec![
            FailureClass::PathRelocated,
            FailureClass::CredentialInvalid,
            FailureClass::ProviderEndpointDead,
        ],
        fatal: vec![],
        unresearched: false,
    }
}

/// Classes this client could be mis-read as exhibiting, each with the reason it
/// is not borrowed merely to fill the registry.
///
/// Every entry is a documented fact about avante.nvim, not a gap in the
/// research: these are the classes the corpus proves the client does **not**
/// produce in a form the registry can detect. Pinning them in a test is what
/// keeps a later edit from adding one back.
pub const CLASSES_NOT_EXHIBITED: &[(FailureClass, &str)] = &[
    (
        FailureClass::PartialWrite,
        "avante writes the state file with vim.fn.writefile in one call and documents no staging sibling, no .tmp and no .new name; the shared debris detector has nothing of this client's to match",
    ),
    (
        FailureClass::SchemaDrift,
        "the state file carries no version key, no legacy key and no migration marker — it is three fields written and rewritten wholesale, so there is no drift for the detector to name",
    ),
    (
        FailureClass::StateLoss,
        "detect_state_loss needs retention_days plus a named setting, and the only cap avante documents is prompt_logger.max_entries = 100, an entry count in stdpath(\"cache\") rather than a day window over a file",
    ),
    (
        FailureClass::SessionDbCorrupt,
        "chat history and ACP session metadata live as files under stdpath(\"state\")/avante; no SQLite store and no data-inconsistency code is documented for this client",
    ),
    (
        FailureClass::StaleBackup,
        "the .bad sibling is quarantine of a document that failed to parse, never a restore source, and avante documents no rotation rule over it; declaring it would put corruption in the restore path and its evidence in the prune",
    ),
    (
        FailureClass::LockHeld,
        "no lock file is documented; avante serialises nothing on disk, and the ACP token fetch it does serialise is a Lua flag plus vim.wait inside one process",
    ),
    (
        FailureClass::TrustApprovalLoss,
        "no trust store and no transport fingerprint exist. behaviour.auto_approve_tool_permissions defaults true, which removes approvals rather than persisting them",
    ),
    (
        FailureClass::EnvConfigInvalid,
        "detect_env_config_invalid reads a Shape::Env file of NAME=value lines. avante reads process environment only — AVANTE_<NAME>, then api_key_name, then a cmd: command — and caches a cmd: result for the session, so there is no file to read",
    ),
    (
        FailureClass::PluginMcpBroken,
        "PLUGIN-MCP-SURFACE.md §31 records the verdict as UNKNOWN, not absent: avante's documented agent surface is acp_providers, which is ACP over stdio and not MCP, and no MCP registration was found in the cited sources. Naming a key that was not observed would be a guess",
    ),
    (
        FailureClass::ProviderQuotaExhausted,
        "the corpus records that avante reads no x-ratelimit-* header and has no 429 branch in its chat path, so no quota evidence originates here; a spend-cap 429 is reported against the provider that emitted it",
    ),
];

/// The operator's route out, with the exact action and destination named.
///
/// Rule 51: a class the tool cannot fix says so *and* says where to go. Every
/// entry below is a software remedy that stays inside the operator's Neovim, or
/// a provider remedy that stays inside the provider's account — the two
/// vocabularies never borrow each other's mechanism.
pub fn operator_action(class: FailureClass) -> &'static str {
    match class {
        FailureClass::ConfigCorrupt => {
            "avante already quarantined this file as <path>.bad and fell back to your defaults, so the plugin will run again untouched; nothing was written. To pick the model back up, choose it once in the avante sidebar and avante rewrites the state file; to see what was lost, open the .bad sibling. No configuration change was made."
        }
        FailureClass::PathRelocated => {
            "NVIM_APPNAME or XDG_STATE_HOME moves avante's whole state tree, so every artifact above now lives elsewhere. Re-run the sweep with that variable set in the environment so it resolves the real path; do not copy state between two app names, because avante would read one and write the other. No configuration change was made."
        }
        FailureClass::CredentialInvalid => {
            "Set the provider's key in the environment variable avante reads — AVANTE_<NAME> first, then the provider's api_key_name — or run the cmd: command that api_key_name names and confirm it exits 0. Note that a cmd: result is cached for the session, so a rotated key needs a restart. Destination: your shell environment, or the provider's own account console if the key was revoked. No credential was written."
        }
        FailureClass::ProviderEndpointDead => {
            "Check the provider's status page, then correct providers.<name>.endpoint in your require(\"avante\").setup{} call if the endpoint moved. Note that avante passes no --location to curl, so an endpoint that now redirects is invisible to it. No configuration change was made."
        }
        _ => {
            "Read the reported avante.nvim message and use :checkhealth avante, which is the client's own diagnosis surface. No configuration change was made."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The record is one JSON artifact and nothing else, because one is the only
    /// surface this registry can parse. The refusal of a Lua shape is not a
    /// comment: it is the absence of a second artifact, and this test is what
    /// makes that absence a decision rather than an oversight.
    #[test]
    fn the_record_names_one_json_artifact_and_no_backup_set() {
        let adapter = avantenvim("/nonexistent-home");
        assert_eq!(adapter.slug, "avantenvim");
        assert_eq!(adapter.display, "avante.nvim");
        assert!(!adapter.unresearched);
        assert_eq!(adapter.artifacts.len(), 1, "no Lua artifact is declared");

        let state = &adapter.artifacts[0];
        assert_eq!(state.id, "last-used-model");
        assert_eq!(state.shape, Shape::Json, "the state file is JSON");
        assert!(state.gate_installed);
        // The load-bearing refusal: the client's `.bad` quarantine is not a
        // restore source and must never enter the restore or prune path.
        assert!(state.backups.is_none());
        assert!(
            !state.resets_to_empty,
            "the client removes, it does not empty"
        );
        assert!(!state.irreversible);
        assert!(state.schema.is_none());
        assert!(state.retention_days.is_none());
        assert!(state.retention_setting.is_none());
        assert!(state.db_error_code.is_none());
        assert!(state.lock_name.is_none());
        assert!(state.env_rows.is_empty());
        assert!(state.credential_keys.is_empty());
    }

    /// `stdpath("state")` resolves per platform from `starting.txt`'s STATE
    /// DIRECTORY row. The leaf is asserted from the constant rather than a
    /// literal so the test holds on the host that compiles it.
    #[test]
    fn stdpath_state_uses_the_platforms_own_leaf() {
        let expected_leaf = if cfg!(windows) {
            NVIM_DATA_LEAF
        } else {
            NVIM_STATE_LEAF
        };
        let state = nvim_state_dir("/nonexistent-home", "", "");
        let separator = std::path::MAIN_SEPARATOR;
        assert!(
            state.ends_with(&format!("{separator}{expected_leaf}")),
            "{state} must end in the platform's own leaf {expected_leaf}"
        );
        assert!(
            state.starts_with("/nonexistent-home"),
            "and must be under the home it was given"
        );
    }

    /// `$XDG_STATE_HOME` replaces the base and `$NVIM_APPNAME` replaces the
    /// leaf — the two variables that move every avante artifact at once.
    #[test]
    fn the_state_base_and_leaf_are_each_overridable() {
        let separator = std::path::MAIN_SEPARATOR;
        assert_eq!(
            nvim_state_dir("/nonexistent-home", "/var/state", ""),
            format!(
                "/var/state{separator}{}",
                if cfg!(windows) {
                    NVIM_DATA_LEAF
                } else {
                    NVIM_STATE_LEAF
                }
            )
        );
        let app_named = nvim_state_dir("/nonexistent-home", "", "isolated");
        assert!(
            app_named.ends_with(&format!("{separator}isolated")),
            "{app_named} must carry the app name, not the nvim leaf"
        );
        assert!(
            !app_named.ends_with(NVIM_STATE_LEAF) && !app_named.ends_with(NVIM_DATA_LEAF),
            "an app name replaces the leaf rather than sitting under it"
        );
    }

    /// Rule 54 and rule 26: no machine-specific path, and an unconfigured home
    /// is no target rather than a relative path in the working directory.
    #[test]
    fn an_empty_home_is_no_target_and_a_trailing_separator_does_not_double() {
        assert!(nvim_state_dir("", "", "").is_empty());
        assert!(nvim_state_dir("", "/var/state", "foo").is_empty());
        assert!(last_used_model_path("").is_empty());

        let joined = nvim_state_dir("/nonexistent-home", "/var/state/", "");
        assert!(
            !joined.contains("//"),
            "{} must not carry a doubled separator",
            joined
        );
    }

    /// `get_config_dir_path()` is `stdpath("state")/avante`, and the state file
    /// is `config.json` inside it.
    #[test]
    fn the_state_file_is_under_the_plugins_own_directory() {
        let separator = std::path::MAIN_SEPARATOR;
        let path = last_used_model_path("/nonexistent-home/.local/state/nvim");
        assert_eq!(
            path,
            format!(
                "/nonexistent-home{separator}.local{separator}state{separator}nvim{separator}avante{separator}config.json"
            )
        );
    }

    /// Each refusal is pinned: the class is not declared anywhere on the record,
    /// and the reason names the evidence gap rather than waving at it.
    #[test]
    fn classes_without_evidence_are_not_claimed() {
        let adapter = avantenvim("/nonexistent-home");
        for (class, reason) in CLASSES_NOT_EXHIBITED {
            assert!(
                reason.len() > 40,
                "{class}: name the evidence gap, do not wave at it"
            );
            assert!(!adapter.self_heals.contains(class), "{class}");
            assert!(!adapter.fatal.contains(class), "{class}");
            assert!(!adapter.degrades_silently.contains(class), "{class}");
        }
        assert!(
            !CLASSES_NOT_EXHIBITED
                .iter()
                .any(|(class, _)| *class == FailureClass::ConfigCorrupt),
            "CONFIG-CORRUPT is the one class this client does exhibit"
        );
    }

    /// Every declared class carries a route out with a destination named, which
    /// is rule 51: not a failure, but the way past it. Each route also states
    /// whether the tool wrote anything, in the vocabulary of the thing it would
    /// have written — a credential route says "no credential was written" and a
    /// database route says "no database state was changed", and neither should
    /// be forced into the config route's wording.
    #[test]
    fn every_declared_class_has_a_route_out() {
        let adapter = avantenvim("/nonexistent-home");
        let declared = adapter
            .self_heals
            .iter()
            .chain(adapter.degrades_silently.iter())
            .chain(adapter.fatal.iter());
        for class in declared {
            let action = operator_action(*class).to_ascii_lowercase();
            assert!(
                action.len() > 60,
                "{class}: name the action and the destination"
            );
            assert!(
                [
                    "no configuration change was made",
                    "no credential was written",
                    "no database state was changed",
                ]
                .iter()
                .any(|phrase| action.contains(phrase)),
                "{class}: say plainly whether the tool wrote anything"
            );
        }
    }

    /// The client's own recovery is a licence to report, never to restore. This
    /// drives the runner end to end over a corrupt state file with a `.bad`
    /// sibling beside it, and proves the tool writes neither one: the `.bad`
    /// file is the quarantined document that failed to parse, so a restore from
    /// it would overwrite corruption with corruption, and a prune would delete
    /// the only evidence of what the operator lost.
    #[test]
    fn the_quarantined_bad_file_is_never_a_restore_source() {
        let directory = tempfile::tempdir().unwrap();
        let state = directory.path().join("state");
        let avante = state.join(AVANTE_STATE_DIR);
        std::fs::create_dir_all(&avante).unwrap();

        let corrupt = "{\"last_model\": \"gpt-5\", \"last_pro";
        let quarantined = "{\"last_model\": \"claude-x\", \"last_pro";
        std::fs::write(avante.join(LAST_USED_MODEL_FILE), corrupt).unwrap();
        std::fs::write(
            avante.join(format!("{LAST_USED_MODEL_FILE}.bad")),
            quarantined,
        )
        .unwrap();

        let mut adapter = avantenvim(directory.path().to_str().unwrap());
        // The record resolves its own path from the environment; the test drives
        // the parameter form so it runs against the temporary home.
        adapter.artifacts[0].path = last_used_model_path(&state.to_string_lossy());
        let artifact = adapter.artifacts[0].clone();

        let logger = omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {});
        let outcome = crate::recovery::runner::repair(
            &adapter,
            &artifact,
            false,
            crate::files::PASS_LOCK_WAIT,
            &logger,
        );

        assert_eq!(outcome.repaired, 0, "nothing is restored");
        assert!(outcome.failed.is_empty(), "and nothing fails");
        assert_eq!(outcome.findings.len(), 1, "one detection is reported");
        assert!(
            !outcome.findings[0].automatic,
            "and it is not an automatic act"
        );
        assert_eq!(
            std::fs::read_to_string(&artifact.path).unwrap(),
            corrupt,
            "the corrupt file is the evidence and is preserved byte for byte"
        );
        assert_eq!(
            std::fs::read_to_string(avante.join(format!("{LAST_USED_MODEL_FILE}.bad"))).unwrap(),
            quarantined,
            "the quarantine is untouched: never restored from, never pruned"
        );
    }
}
