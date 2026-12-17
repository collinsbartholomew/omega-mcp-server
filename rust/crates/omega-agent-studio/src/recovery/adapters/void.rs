//! void.rs — Void: a VS Code fork whose provider settings are an encrypted
//! storage row, not a settings file.
//!
//! The inventory row names `~/.void-editor/User/settings.json`, but the source
//! read says the provider config is not a file — `void/behaviours.md:16`:
//! "Settings storage is not a file". It is the row `void.settingsServiceStorageII`,
//! encrypted, inside VS Code's Application/User storage database
//! `<userData>/globalStorage/state.vscdb` (`:17`, `:20`). Both shapes are
//! declared below: `settings.json` is the IDE's own user settings; the SQLite
//! store is where credentials and MCP state actually live.
//!
//! ## Rule 52 — this client destroys the evidence by design
//!
//! `void/behaviours.md:21`: "The whole `_readState` body is wrapped in a
//! try/catch whose catch sets readS = defaultState() — a decrypt or JSON failure
//! silently resets all provider settings to defaults with no message"
//! (`void/messages.md:78`: no message at all; `:22`: "no state yet" also
//! legitimately reads as defaults). Void keeps no backups of its own, so the
//! encrypted row is the **only** copy of the operator's provider keys. Hence:
//! `self_heals` is empty (no verb is licensed — a restore would find no source,
//! and a reset-to-default would be the client's own destruction re-run by the
//! tool), no artifact declares a backup set, and the store is `irreversible`;
//! any later verb runs the runner's snapshot-first invariant over the whole
//! file before touching it, because the keys ride in the same bytes. Migration
//! is by key rename with no version field — `void.settingsServiceStorage` →
//! `I` → `II`, `void.chatThreadStorage` → `I` → `II` (`:17-18`) — so a legacy
//! key with the current one absent is either that silent reset or a first run,
//! and the orphaned row holds the only copy.
//!
//! ## Two vocabularies, kept apart
//!
//! Only the software vocabulary is carried — runtime blocks, crashes, errors.
//! The provider statuses Void relays (a 401's `Invalid <Title> API key.`, a 429
//! detected by **substring**, everything else stringified —
//! `void/messages.md:16-18`) are recorded evidence for `CREDENTIAL-INVALID`,
//! never a crash and never a subscription: no quota or spend-limit handling is
//! documented here (`void/status-codes.md:77`), so no provider-quota class is
//! declared against this client.

use crate::recovery::adapters::{Adapter, Artifact, Shape};
use crate::recovery::registry::FailureClass;

/// The storage row holding every provider's settings, keys included
/// (`void/behaviours.md:17`); threads ride `void.chatThreadStorageII` in the
/// same database (`:18`), and `void.app.optOutAll` is the telemetry opt-out a
/// silent reset returns to defaults (`:19`).
pub const SETTINGS_STORAGE_KEY: &str = "void.settingsServiceStorageII";

/// Void — detect-and-report only, on three shapes: the SQLite store
/// (`SESSION-DB-CORRUPT`, `LOCK-HELD`: reported, never rebuilt, never opened by
/// a repair while the editor may hold it); the same bytes as the credential
/// surface (presence-only — the row is encrypted, "a plain-text writer will not
/// work" (`:16`), so the recorded 401/403 arm is the only `CREDENTIAL-INVALID`
/// evidence available, and the MCP registrations `mcpUserStateOfName` (`:34`)
/// are named, never parsed and never written); and the IDE's own
/// `settings.json`, where a parse failure is a `CONFIG-CORRUPT` report, Void
/// documenting no recovery for it.
pub fn void(home: &str) -> Adapter {
    let user = void_user_data_path_here(home);
    let store = under(&user, "globalStorage/state.vscdb");
    Adapter {
        slug: "void",
        display: "Void",
        artifacts: vec![
            Artifact {
                id: "state-store",
                path: store.clone(),
                shape: Shape::Sqlite,
                gate_installed: true,
                // Rule 52: the reset is one-way and "no state yet" also reads as
                // defaults — nothing here is ever restored, pruned or re-created.
                irreversible: true,
                ..Artifact::bare()
            },
            Artifact {
                // The credential view of the same bytes: presence-check only.
                id: "provider-settings",
                path: store,
                shape: Shape::SecretStore,
                gate_installed: true,
                credential_keys: &[SETTINGS_STORAGE_KEY],
                mcp_entry_key: Some("mcpUserStateOfName"),
                ..Artifact::bare()
            },
            Artifact {
                // The IDE's own settings, not where providers live: a writer aimed
                // here repairs nothing Void reads for providers.
                id: "settings-json",
                path: under(&user, "settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
        ],
        // No licence: the client's own recovery is the destruction, and it
        // keeps no backup set a restore could read. Everything this client has
        // degrades silently or is GUI-held: the reset has no message, the
        // credentials are encrypted, and MCP has no plaintext file.
        self_heals: vec![],
        degrades_silently: vec![
            FailureClass::ConfigCorrupt,
            FailureClass::SchemaDrift,
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
            FailureClass::LockHeld,
            FailureClass::CredentialInvalid,
            FailureClass::PluginMcpBroken,
            FailureClass::ProviderEndpointDead,
        ],
        // Nothing in the docs stops the editor starting.
        fatal: vec![],
        unresearched: false,
    }
}

/// Void's user data directory: `dataFolderName: '.void-editor'`, `win32DirName:
/// 'Void'` (`:54`) — Linux `~/.void-editor/User`, macOS
/// `~/Library/Application Support/Void/User`, Windows `%APPDATA%\Void\User`; the
/// caller passes the platform's already-resolved home, as Chatbox's path logic
/// does. An empty home resolves to nothing, never a relative path in the
/// working directory.
pub fn void_user_data_path(home: &str, macos: bool) -> String {
    if home.is_empty() {
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR;
    let user_data = if cfg!(windows) {
        format!("{home}{separator}Void")
    } else if macos {
        format!(
            "{home}{separator}Library{separator}Application Support{separator}Void"
        )
    } else {
        format!("{home}{separator}.void-editor")
    };
    format!("{user_data}{separator}User")
}

/// The path on the host this binary was built for, which is what a real repair
/// runs against; a test drives the parameter form.
pub fn void_user_data_path_here(home: &str) -> String {
    void_user_data_path(home, cfg!(target_os = "macos"))
}

/// Join under the user data dir with the host's separator. Empty in, empty out.
fn under(user: &str, relative: &str) -> String {
    if user.is_empty() {
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR.to_string();
    format!("{user}{separator}{}", relative.replace('/', &separator))
}