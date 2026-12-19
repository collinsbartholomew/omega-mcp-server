//! roo_code.rs — Roo Code (VS Code extension + `roo` CLI): a config store that is
//! **not a file**, a SQLite state database it cannot repair, and a CLI that exits 1
//! on a malformed settings file.
//!
//! Three stores matter, and only two of them are files (`rust/docs/software/roo-code/`):
//!
//! 1. **`~/.roo/cli-settings.json`** — the CLI's own settings. It carries no
//!    credentials and no provider profiles (`behaviours.md:33`), and only `ENOENT`
//!    returns `{}`; every other error, invalid JSON included, is thrown out of
//!    `loadSettings` into `run()`'s catch, so the CLI emits `[CLI] Error:` and
//!    exits 1 before any model call (`behaviours.md:55`).
//! 2. **VS Code `settings.json`** — the `roo-cline.*` keys: `customStoragePath`,
//!    `autoImportSettingsPath`, `apiRequestTimeout` (`behaviours.md:41`).
//! 3. **VS Code `state.vscdb`** and the extension's secrets — the SQLite store
//!    behind `context.secrets`, where the named provider profiles (`apiConfigs`,
//!    `currentApiConfigName`, `modeApiConfigs`) actually live
//!    (`behaviours.md:35`, scope prefix `roo_cline_config_`). A data-inconsistency
//!    code here is not reversible, so the SESSION-DB-CORRUPT artifact below is
//!    reported and never rewritten (rule 52).
//!
//! Nothing in this client self-heals and preserves evidence. The partial-profile
//! merge drops the offending `apiConfigs` entries and keeps the rest
//! (`behaviours.md:37`), and `initialize()` rewrites the store only when dirty
//! (`behaviours.md:38`) — both are *lossy* recoveries, not the licence §4 names,
//! so `CONFIG-CORRUPT` is declared in `fatal` (the CLI) and `degrades_silently`
//! (the extension, whose constructor catches and logs so the extension keeps
//! running, `behaviours.md:53`), never in `self_heals`. The unreadable profile
//! store throws `Failed to read provider profiles from secrets: <err>`
//! (`messages.md:111`), which is the operator's to clear: the store is VS Code's,
//! not a file the tool may rewrite (rule 40).
//!
//! Two vocabularies, kept apart. Roo Code serves no HTTP API of its own
//! (`status-codes.md:11`); it *relays* provider statuses. So a 402 arriving
//! through a profile is `PROVIDER-QUOTA-EXHAUSTED` and names the provider
//! account; a 401 is `CREDENTIAL-INVALID` and names the profile or the env var.
//! Neither is ever phrased as a crash, and the client's 429 backoff
//! (`behaviours.md:67-68`) is the client's own pacing, not a limit to bench.
//!
//! What is not established, and is reported rather than filled in: the physical
//! path of VS Code `globalStorage` is not named in this client's four documents
//! (only in `storage.ts`'s behaviour), and `customStoragePath` relocates it
//! (`behaviours.md:42`) — a *setting*, which today's `Artifact` has no field for.

use crate::recovery::adapters::{Adapter, Artifact, EnvKind, EnvRow, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// Roo Code — two binaries, three stores, one of them a database.
///
/// The artifact set is deliberately small and every path is on-disk truth:
/// the CLI settings file, the VS Code settings file that steers it, the MCP
/// registration file, and the state database. The provider-profile store
/// itself is named in the module doc and reported, not declared as an artifact,
/// because it is VS Code's secrets and no path in the corpus resolves it.
pub fn roo_code(home: &str) -> Adapter {
    Adapter {
        slug: "roo-code",
        display: "Roo Code",
        artifacts: vec![
            Artifact {
                // `~/.roo/cli-settings.json`. Malformed JSON throws out of
                // `loadSettings` and exits 1 (`behaviours.md:55`), which is the
                // one place this client stops outright. Holds no credentials
                // (`behaviours.md:33`), so a snapshot is cheap.
                id: "cli-settings",
                path: home_path(home, ".roo/cli-settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // `roo-cline.*` keys: `customStoragePath` (default "") moves the
                // whole task tree when set, and an unusable one produces a
                // warning and a fallback (`behaviours.md:42`, `messages.md:105`);
                // `apiRequestTimeout` defaults 600 s, min 0, max 3600
                // (`behaviours.md:62`, `package.json:361-367`), and a
                // non-number/NaN coerces to 600 while `<= 0` becomes `undefined` —
                // a silent coercion, which is ENV-CONFIG-INVALID.
                id: "vscode-settings",
                path: vscode_settings_path_here(home),
                shape: Shape::Jsonc,
                gate_installed: true,
                env_rows: &[EnvRow {
                    name: "roo-cline.apiRequestTimeout",
                    kind: EnvKind::PositiveInteger,
                }],
                ..Artifact::bare()
            },
            Artifact {
                // `mcp_settings.json` under the settings directory: VS Code
                // globalStorage, or `roo-cline.customStoragePath`, or `~/.roo`
                // for the CLI (`behaviours.md` §Config resolution, and
                // `rust/verify/research/PLUGIN-MCP-SURFACE.md:84`). Entry shape is
                // `{"mcpServers": {}}`, Cline-compatible.
                id: "mcp-settings",
                path: home_path(home, ".roo/mcp_settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                mcp_entry_key: Some("mcpServers"),
                ..Artifact::bare()
            },
            Artifact {
                // VS Code's `state.vscdb`: the SQLite store the extension's
                // `context.secrets` and `ContextProxy` live behind
                // (`behaviours.md:44,118`). Wrong header, an integrity failure or
                // a lock is SESSION-DB-CORRUPT, and a database is irreversible
                // state: reported, never rebuilt, never deleted (rule 52).
                // `customStoragePath` relocates the extension's tree but VS Code's
                // own globalStorage is not relocated by it, so the path is
                // resolved from the VS Code user directory.
                id: "state-db",
                path: vscode_storage_path_here(home, "state.vscdb"),
                shape: Shape::Sqlite,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // Per-task state: `tasks/<taskId>/{api_conversation_history,
                // ui_messages,task_metadata,history_item}.json` plus `settings/`,
                // `cache/` and `_index.json` (`behaviours.md:117`), under the
                // same relocatable storage base. No retention window is
                // documented, so nothing is pruned; a missing session is a
                // report, never a write.
                id: "tasks",
                path: vscode_storage_path_here(home, "tasks"),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
        ],
        // No licence: the partial-profile merge and the init-time migration are
        // lossy, and a database repair is out of bounds entirely.
        self_heals: vec![],
        degrades_silently: vec![
            // The extension catches and logs an unreadable profile store and an
            // `initialize()` failure, so a broken config never blocks startup
            // (`behaviours.md:53`) — the tool is the only alarm.
            FailureClass::ConfigCorrupt,
            // A truncated CLI settings file (partial write) or a leftover
            // staging sibling: `saveSettings` shallow-merges and writes 0600
            // (`behaviours.md:56`), and a truncated file does not parse.
            FailureClass::PartialWrite,
            // `apiRequestTimeout` coerced in silence; `customStoragePath` unusable
            // with a warning and a fallback (`messages.md:105-106`).
            FailureClass::EnvConfigInvalid,
            // `customStoragePath` set relocates the whole tree: every artifact
            // above now lives somewhere else, and a relocation is a state
            // migration, not a repair.
            FailureClass::PathRelocated,
            // No documented retention over `tasks/**`, so a session that fell
            // out of the client's own window is reported, never pruned.
            FailureClass::StateLoss,
            // `state.vscdb` header/integrity/lock.
            FailureClass::SessionDbCorrupt,
            // An unresolvable stdio command or an unparseable URL in
            // `mcp_settings.json`.
            FailureClass::PluginMcpBroken,
        ],
        fatal: vec![
            // The CLI's exit-1 path: usage errors, no API key, and a malformed
            // `cli-settings.json` (`status-codes.md:31-32`).
            FailureClass::ConfigCorrupt,
            // No `--api-key` and no env var: the run aborts before any provider
            // call (`behaviours.md:89`), or the handler throws
            // `API key is required` at construction (`behaviours.md:86`).
            FailureClass::CredentialInvalid,
        ],
        unresearched: false,
    }
}

/// VS Code's user `settings.json`, per platform, on the host this binary targets.
///
/// The `roo-cline.*` keys live there (`behaviours.md:41`); the paths are the
/// corpus's own VS Code convention (`bridgemcp.rs:1419-1421`). An empty home is
/// no target, never a relative path in the working directory (rule 54).
pub fn vscode_settings_path(home: &str, macos: bool) -> String {
    if home.is_empty() {
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR;
    let user = if cfg!(windows) {
        format!("{home}{separator}AppData{separator}Roaming{separator}Code{separator}User")
    } else if macos {
        format!(
            "{home}{separator}Library{separator}Application Support{separator}Code{separator}User"
        )
    } else {
        format!("{home}{separator}.config{separator}Code{separator}User")
    };
    format!("{user}{separator}settings.json")
}

/// VS Code's storage directory for this extension's own files, per platform.
///
/// `globalStorage` is the default storage base when `roo-cline.customStoragePath`
/// is empty (`behaviours.md:42`); the setting relocates it. The corpus names the
/// behaviour and not the physical path, so this is the tool's own platform
/// resolution of it — the one guess in this file, flagged as such.
pub fn vscode_storage_path(home: &str, macos: bool, relative: &str) -> String {
    if home.is_empty() {
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR;
    let user = if cfg!(windows) {
        format!("{home}{separator}AppData{separator}Roaming{separator}Code{separator}User")
    } else if macos {
        format!(
            "{home}{separator}Library{separator}Application Support{separator}Code{separator}User"
        )
    } else {
        format!("{home}{separator}.config{separator}Code{separator}User")
    };
    home_path(&user, relative)
}

/// The path on the host this binary was built for. A test drives the parameter
/// form so every variant is provable without a second machine.
pub fn vscode_settings_path_here(home: &str) -> String {
    vscode_settings_path(home, cfg!(target_os = "macos"))
}

/// The storage path on the host this binary was built for.
pub fn vscode_storage_path_here(home: &str, relative: &str) -> String {
    vscode_storage_path(home, cfg!(target_os = "macos"), relative)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slug and the display name are what a report and a `client` filter
    /// both use (`rust/verify/research/ADAPTER-BUILD-TRACKER.md`, "done" #5).
    #[test]
    fn the_adapter_is_addressable_by_its_slug() {
        let adapter = roo_code("/nonexistent-home");
        assert_eq!(adapter.slug, "roo-code");
        assert_eq!(adapter.display, "Roo Code");
        assert!(!adapter.unresearched, "the four documents are cited");
        assert!(adapter.self_heals.is_empty(), "no class carries a licence");
    }

    /// An unconfigured home is no target, not a relative path in the working
    /// directory. `junie.rs` drops the separator here; this does not.
    #[test]
    fn an_empty_home_is_no_target_not_a_relative_path() {
        let adapter = roo_code("");
        for artifact in &adapter.artifacts {
            assert!(
                artifact.path.is_empty(),
                "{} escaped the empty home",
                artifact.path
            );
        }
    }

    /// Every artifact path is per-platform and contains no absolute path from
    /// any developer's machine (rule 54): the synthetic home is the only root.
    #[test]
    fn every_path_resolves_under_the_synthetic_home() {
        let separator = std::path::MAIN_SEPARATOR;
        for (home, macos) in [("/nonexistent-home", false), ("/Users/nobody", true)] {
            let expected = if cfg!(windows) {
                format!("{home}{separator}AppData{separator}Roaming{separator}Code{separator}User")
            } else if macos {
                format!(
                    "{home}{separator}Library{separator}Application Support{separator}Code{separator}User"
                )
            } else {
                format!("{home}{separator}.config{separator}Code{separator}User")
            };
            assert_eq!(
                vscode_settings_path(home, macos),
                format!("{expected}{separator}settings.json")
            );
            assert!(vscode_storage_path(home, macos, "state.vscdb").starts_with(&expected));
        }
    }

    /// The CLI settings file is the one resolvable Roo-owned artifact, and the
    /// database artifact is the SQLite one: rule 52's user-toggled,
    /// irreversible state, which is why it is reported rather than repaired.
    #[test]
    fn the_cli_settings_file_and_the_database_are_both_named() {
        let separator = std::path::MAIN_SEPARATOR;
        let adapter = roo_code("/nonexistent-home");
        let settings = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "cli-settings")
            .expect("cli-settings");
        assert_eq!(settings.shape, Shape::Json);
        assert_eq!(
            settings.path,
            format!("/nonexistent-home{separator}.roo{separator}cli-settings.json")
        );
        let database = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "state-db")
            .expect("state-db");
        assert_eq!(database.shape, Shape::Sqlite);
    }

    /// No artifact declares a client backup set: Roo Code documents no
    /// quarantine or backup walk, so no prune or restore may run over its tree.
    /// The revert that breaks this test: an agent adds a `Backups` record so a
    /// restore verb has "something to restore from" — and the tool starts
    /// reading files Roo never wrote.
    #[test]
    fn no_artifact_declares_a_client_backup_set() {
        let adapter = roo_code("/nonexistent-home");
        assert!(
            adapter.artifacts.iter().all(|a| a.backups.is_none()),
            "an unowned backup set has no rule, and no rule is not a licence"
        );
    }

    /// The two vocabularies, encoded as a test so a future edit cannot mix
    /// them. A 402 arriving through a provider profile is the provider family's
    /// class and names the account; it is never this client's crash. The
    /// client's own 429 backoff (`behaviours.md:67-68`) is pacing, not a limit.
    #[test]
    fn the_provider_vocabulary_is_never_a_client_crash() {
        let adapter = roo_code("/nonexistent-home");
        assert!(
            !adapter
                .degrades_silently
                .contains(&FailureClass::ProviderQuotaExhausted),
            "a quota is the provider registry's class: reporting it here would \
             tell the operator to buy a subscription for the client's bug"
        );
        assert!(
            !adapter
                .degrades_silently
                .contains(&FailureClass::StaleBackup),
            "no backup set is owned, so STALE-BACKUP has nothing to condemn"
        );
        assert!(
            adapter.fatal.contains(&FailureClass::CredentialInvalid),
            "no key aborts the run before any provider call"
        );
        assert!(
            adapter
                .degrades_silently
                .contains(&FailureClass::SessionDbCorrupt),
            "state.vscdb is the database case, and it stays reported"
        );
    }
}
