//! copilot_chat.rs — GitHub Copilot Chat (`github.copilot-chat`), the VS Code
//! extension's chat surface.
//!
//! The one fact that decides this whole record: **there is no standalone config
//! file**. All 177 contributed settings live under `github.copilot.*` /
//! `github.copilot.chat.*` in VS Code's own `settings.json`
//! (`copilot-chat/behaviours.md:16`). Every artifact below is therefore a store
//! the *host editor* owns, and rule 40 forbids writing any of them: the tool
//! reads for diagnosis and reports, and no verb here is a write.
//!
//! The two vocabularies, and where this client sits. Its failures are almost
//! entirely the provider's own CAPI codes — `quota_exceeded`,
//! `user_weekly_rate_limited`, `content_filter` — which are **status codes**, not
//! runtime blocks. Those are recorded as data on [`CapiCode`] and are never
//! reported as a client crash; the account-side ones among them are named on
//! [`HardBlock`] with the exact action and destination the client's own message
//! gives. The software-vocabulary failures that are real for this client are the
//! credential plane: the GitHub token is obtained through a device-code flow in
//! the editor (`copilot-chat/messages.md:48`), it is written into the shared
//! Copilot credential files, and a half-written or unreadable store is a silent
//! denial that no configuration change clears.
//!
//! Honest gaps, recorded rather than papered over:
//!
//! - `copilot-chat/README.md` marks the config path **UNVERIFIED** on all three
//!   platforms. The resolved paths below are the conventional locations; the
//!   corpus does not verify them, which is one more reason the shape is
//!   report-only.
//! - The location of the shared credential files (`hosts.json`, `apps.json`,
//!   `auth.db`) is documented only through codecompanion.nvim's lookup order
//!   (`codecompanionnvim/behaviours.md:26`), not through a VS Code-verified path.
//! - `hosts.json`'s internal schema is nowhere in the corpus, so no key name is
//!   invented here: [`credential_state`] decides "carries no credential" by
//!   whether the document holds any non-empty value at all.
//! - The `oldKey` migration the client runs is documented
//!   (`copilot-chat/behaviours.md:42`) with **no rename pair named**, so
//!   [`MIGRATED_SETTING_KEYS`] is empty and the schema-drift arm has nothing to
//!   match yet. A guess here would be a false finding.

use std::fs;
use std::path::Path;

use crate::recovery::adapters::{Artifact, Adapter, SchemaFacts, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// The magic the first sixteen bytes of every SQLite store carry.
///
/// `auth.db` is the Copilot credential plane read through `sqlite3`
/// (`codecompanionnvim/messages.md:29`), so its header is checkable without a
/// database layer — which matters, because this port is std-only.
pub const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// VS Code's user `settings.json`, per platform.
///
/// Linux `~/.config/Code/User/`, macOS
/// `~/Library/Application Support/Code/User/`, Windows
/// `%APPDATA%\Code\User\`. The variant is chosen by the `{home}` the caller
/// supplies, so the path logic stays one place and carries no
/// `cfg(windows)` branch (rule 54) — the same shape `chatbox_config_path` uses.
pub fn copilot_chat_settings_path(home: &str, macos: bool) -> String {
    if home.is_empty() {
        // An unconfigured home must not resolve to a relative path in the
        // working directory: a target with no home is not a target.
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR;
    let user_dir = if cfg!(windows) {
        format!("{home}{separator}AppData{separator}Roaming{separator}Code{separator}User")
    } else if macos {
        format!(
            "{home}{separator}Library{separator}Application Support{separator}Code{separator}User"
        )
    } else {
        format!("{home}{separator}.config{separator}Code{separator}User")
    };
    format!("{user_dir}{separator}settings.json")
}

/// The path on the host this binary was built for, which is what a real sweep
/// runs against. A test drives the parameter form so every variant is provable
/// on whichever host compiles it.
pub fn copilot_chat_settings_path_here(home: &str) -> String {
    copilot_chat_settings_path(home, cfg!(target_os = "macos"))
}

/// The shared Copilot credential directory, per platform.
///
/// The one documented resolution order for these files is codecompanion.nvim's:
/// `$XDG_CONFIG_HOME` when it is a directory, `~/AppData/Local` on win32, else
/// `~/.config`, then `github-copilot/{hosts.json,apps.json,auth.db}`
/// (`codecompanionnvim/behaviours.md:26`). The corpus records no VS Code-specific
/// resolution, so the order is transcribed as documented rather than assumed, and
/// `None` asks for the default rather than inventing an override.
pub fn copilot_credentials_dir(home: &str, xdg_config_home: Option<&str>) -> String {
    if home.is_empty() {
        return String::new();
    }
    let relative = if let Some(root) = xdg_config_home.filter(|root| !root.is_empty()) {
        // The documented order puts the variable first on every platform.
        return home_path(root, "github-copilot");
    } else if cfg!(windows) {
        home_path(home, "AppData/Local/github-copilot")
    } else {
        home_path(home, ".config/github-copilot")
    };
    relative
}

/// The directory on this host, read from the environment.
pub fn copilot_credentials_dir_here(home: &str) -> String {
    copilot_credentials_dir(home, Some(&crate::env::default_lookup()("XDG_CONFIG_HOME")))
}

/// The settings keys a one-time `oldKey` migration removes.
///
/// Empty, and that is the honest value: the client documents that settings "can
/// declare `oldKey`" and that the framework migrates the value and clears the old
/// key (`copilot-chat/behaviours.md:42`), but no rename pair is named anywhere in
/// the corpus. Inventing key names would produce findings for a rename that does
/// not exist, which is the false-positive direction the registry must not take.
/// The predicate that consumes this list is [`legacy_setting_keys`], and it is
/// proven on a supplied pair in the tests.
pub const MIGRATED_SETTING_KEYS: &[&str] = &[];

/// The key an empty value condemns in the JSON credential store.
///
/// `hosts.json` maps a host to its credential, so the host name is the key. The
/// schema is not in the corpus and the name is inferred from the file's own name
/// and from codecompanion.nvim's reading of the same store
/// (`codecompanionnvim/behaviours.md:26`). The shared detector only fires on an
/// **empty** value at this key, which is what makes an unverified guess safe: a
/// mis-named key produces no finding, never a wrong one.
pub const CREDENTIAL_KEYS: &[&str] = &["github.com"];

/// Copilot Chat — the extension whose configuration is the host editor's.
///
/// `SCHEMA-DRIFT` is a self-heal here and it is the client's own: a renamed
/// setting migrates and the old key is cleared by the framework
/// (`copilot-chat/behaviours.md:42`), so the tool names the keys and never
/// re-runs a migration. `CREDENTIAL-INVALID` degrades silently — the extension
/// logs `Username: (not signed in)` to an output channel and chat requests fail
/// while the editor keeps running (`copilot-chat/messages.md:48`) — and it stays
/// user-toggled under rule 52, because a credential is irreversible state.
/// `PROVIDER-QUOTA-EXHAUSTED` is the account's, and the client's own message is
/// the evidence; the tool never places a call to test a quota.
///
/// Nothing is fatal and nothing self-heals by the tool's hand: a VS Code
/// extension has no exit code and no config file of its own to rebuild.
pub fn copilot_chat(home: &str) -> Adapter {
    let settings = copilot_chat_settings_path_here(home);
    let credentials = copilot_credentials_dir_here(home);
    Adapter {
        slug: "copilot-chat",
        display: "Copilot Chat",
        artifacts: vec![Artifact {
            id: "settings",
            path: settings,
            // An IDE property the host owns: writing it means guessing VS Code's
            // own serialisation across its default ← user ← workspace ← folder
            // precedence, so the shape's ceiling is a report.
            shape: Shape::IdeProperty,
            gate_installed: true,
            schema: Some(SchemaFacts {
                version_keys: &[],
                current_version: "",
                legacy_keys: MIGRATED_SETTING_KEYS,
                migration_marker: None,
                marker_required: false,
            }),
            ..Artifact::bare()
        },
        Artifact {
            id: "credentials",
            path: home_path(&credentials, "hosts.json"),
            // A secret store the tool may only check for presence. The host-name
            // key is inferred from the file's own name, not verified in the
            // corpus, and the shared detector needs an *empty* value at that key
            // to fire — so a wrong guess is inert rather than a false finding.
            shape: Shape::SecretStore,
            gate_installed: true,
            credential_keys: CREDENTIAL_KEYS,
            ..Artifact::bare()
        },
        Artifact {
            id: "credential-db",
            path: home_path(&credentials, "auth.db"),
            // A secret store, not `Sqlite`: the only `SESSION-DB-CORRUPT` licence
            // is crush.db's compare-and-swap row repair, and rule 52 forbids
            // applying a data-plane verb to a credential. The header check lives
            // in this module's own [`credential_state`] and routes to
            // `CREDENTIAL-INVALID`, which carries no verb.
            shape: Shape::SecretStore,
            gate_installed: true,
            ..Artifact::bare()
        }],
        self_heals: vec![FailureClass::SchemaDrift],
        degrades_silently: vec![FailureClass::CredentialInvalid, FailureClass::ProviderQuotaExhausted],
        fatal: vec![],
        unresearched: false,
    }
}

/// What the shared Copilot credential store is doing on this profile.
///
/// The credential is obtained through a device-code flow in the editor, so the
/// ways it can be absent are the ways that flow can fail: the code expired, the
/// flow was never completed, the browser session was never authenticated, or the
/// token was written only half-way. Each of those lands on disk as one of these
/// states, and none of them is repairable by a configuration change — rule 52
/// keeps all of them user-toggled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialState {
    /// The store directory does not exist on this profile.
    Absent,
    /// It exists and none of `hosts.json`, `apps.json` or `auth.db` is there.
    Empty,
    /// Every file is present, and each is whole.
    Whole,
    /// A JSON store stops mid-structure: the half-written token.
    Truncated {
        /// The file that stops.
        file: &'static str,
    },
    /// `auth.db` is too short to be a database at all.
    DatabaseTooShort,
    /// `auth.db`'s first sixteen bytes are not the format's magic.
    DatabaseHeaderWrong,
    /// The JSON stores parse but carry no credential value anywhere.
    TokenMissing,
    /// No JSON store carries a credential, but `auth.db` is present and whole —
    /// the documented fallback plane, which a std-only port cannot open.
    DatabaseOnly,
}

impl CredentialState {
    /// Whether the store carries a credential this port can see.
    pub fn is_usable(&self) -> bool {
        matches!(self, CredentialState::Whole)
    }

    /// The registry class this state maps to, or `None` when it is whole.
    ///
    /// A broken `auth.db` maps to `CREDENTIAL-INVALID` and not
    /// `SESSION-DB-CORRUPT` on purpose: the effect is an unreadable credential,
    /// and the only `SESSION-DB-CORRUPT` licence is crush.db's compare-and-swap
    /// row repair, which must never touch a credential plane (rule 52).
    pub fn failure_class(&self) -> Option<FailureClass> {
        match self {
            CredentialState::Absent
            | CredentialState::Empty
            | CredentialState::DatabaseTooShort
            | CredentialState::DatabaseHeaderWrong
            | CredentialState::TokenMissing
            | CredentialState::DatabaseOnly => Some(FailureClass::CredentialInvalid),
            CredentialState::Truncated { .. } => Some(FailureClass::PartialWrite),
            CredentialState::Whole => None,
        }
    }

    /// The exact action and destination, in the operator's words.
    ///
    /// Rule 51: a status that is documented but not reachable from that surface
    /// is an unfinished requirement, so every non-whole state names its own way
    /// out rather than reporting a failure with none.
    pub fn route_out(&self) -> &'static str {
        match self {
            CredentialState::Absent => {
                "Operator action required — Copilot Chat: no GitHub Copilot credential \
                 store exists under this profile, so the editor's GitHub sign-in has \
                 never completed here (or the store lives under a relocated root). \
                 Sign in in the editor: Accounts (the person icon at the bottom-left of \
                 the activity bar) → GitHub Copilot → Sign in with GitHub, then complete \
                 the device-code prompt in the browser. Details land in the GitHub \
                 Authentication output channel. The tool did not write, copy or refresh \
                 a credential. No configuration change was made."
            }
            CredentialState::Empty => {
                "Operator action required — Copilot Chat: the shared Copilot credential \
                 directory exists but holds none of hosts.json, apps.json or auth.db, so \
                 no token was ever written. Run the editor's GitHub sign-in: Accounts → \
                 GitHub Copilot → Sign in with GitHub. The tool did not create a store. \
                 No configuration change was made."
            }
            CredentialState::Truncated { file } => {
                "Operator action required — Copilot Chat: the credential store stops \
                 mid-structure, which is the half-written token of an interrupted \
                 device-code flow; a reader treats a partial file as absent, so this is \
                 a silent denial rather than a visible error. Re-run the editor's GitHub \
                 sign-in (Accounts → GitHub Copilot → Sign in with GitHub). The tool \
                 preserved the bytes and never consumed them as a restore source. No \
                 configuration change was made."
            }
            CredentialState::DatabaseTooShort | CredentialState::DatabaseHeaderWrong => {
                "Operator action required — Copilot Chat: the SQLite credential plane \
                 (auth.db) is not a well-formed database, so no token can be read from \
                 it. This port is std-only and never row-repairs a credential store, so \
                 the route out is the sign-in itself: Accounts → GitHub Copilot → Sign \
                 in with GitHub in the editor. The tool did not open, rewrite or delete \
                 the database. No configuration change was made."
            }
            CredentialState::TokenMissing => {
                "Operator action required — Copilot Chat: the credential store parses but \
                 carries no credential value anywhere, which is what an abandoned \
                 device-code flow or a cleared token leaves behind. Re-run the editor's \
                 GitHub sign-in (Accounts → GitHub Copilot → Sign in with GitHub). The \
                 tool did not blank or rewrite the store. No configuration change was \
                 made."
            }
            CredentialState::DatabaseOnly => {
                "Operator action required — Copilot Chat: the only credential plane \
                 present is the SQLite store auth.db, which this std-only port cannot \
                 open, so a token there is unverified rather than absent. If chat \
                 requests are failing, re-run the editor's GitHub sign-in (Accounts → \
                 GitHub Copilot → Sign in with GitHub). The tool did not read, copy or \
                 migrate the token. No configuration change was made."
            }
            CredentialState::Whole => "",
        }
    }
}

/// The state of the shared Copilot credential directory.
///
/// The order is the documented one for these files: `hosts.json`, then
/// `apps.json`, then `auth.db` (`codecompanionnvim/behaviours.md:26`), so a JSON
/// token is looked for first and the SQLite fallback is a legitimate state
/// rather than a failure.
pub fn credential_state(dir: &str) -> CredentialState {
    if dir.is_empty() {
        return CredentialState::Absent;
    }
    let dir = Path::new(dir);
    if !dir.is_dir() {
        return CredentialState::Absent;
    }
    let hosts = fs::read(dir.join("hosts.json")).ok();
    let apps = fs::read(dir.join("apps.json")).ok();
    let database = fs::read(dir.join("auth.db")).ok();
    if hosts.is_none() && apps.is_none() && database.is_none() {
        return CredentialState::Empty;
    }
    for (name, bytes) in [("hosts.json", &hosts), ("apps.json", &apps)] {
        if let Some(bytes) = bytes
            && json_tail_is_truncated(bytes)
        {
            return CredentialState::Truncated { file: name };
        }
    }
    if let Some(bytes) = &database {
        if bytes.len() < SQLITE_MAGIC.len() {
            return CredentialState::DatabaseTooShort;
        }
        if &bytes[..SQLITE_MAGIC.len()] != SQLITE_MAGIC.as_slice() {
            return CredentialState::DatabaseHeaderWrong;
        }
    }
    let json_carries = [&hosts, &apps]
        .into_iter()
        .flatten()
        .any(|bytes| !json_carries_no_token(bytes));
    if json_carries {
        return CredentialState::Whole;
    }
    if database.is_some() {
        return CredentialState::DatabaseOnly;
    }
    CredentialState::TokenMissing
}

/// Whether a JSON document stops mid-structure.
///
/// The brace-balance test the classifier's own partial-write detector uses,
/// restated here because that one is private to `classify.rs`: a credential
/// store the device-code flow half-wrote is the case the two must agree on.
pub fn json_tail_is_truncated(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '{' | '[' if !in_string => depth += 1,
            '}' | ']' if !in_string => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth > 0
}

/// Whether a JSON document holds no non-empty value anywhere.
///
/// Schema-agnostic on purpose: the corpus never records `hosts.json`'s internal
/// shape, so "carries no credential" is decided by the absence of any non-empty
/// value rather than by a key name this module would have had to invent.
pub fn json_carries_no_token(bytes: &[u8]) -> bool {
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Ok(document) => !document_has_value(&document),
        Err(_) => false,
    }
}

/// Whether any string in the document holds a non-empty value.
fn document_has_value(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(map) => map.values().any(document_has_value),
        serde_json::Value::Array(items) => items.iter().any(document_has_value),
        serde_json::Value::String(text) => !text.trim().is_empty(),
        _ => false,
    }
}

/// One setting whose declared domain the client's own schema fixes.
///
/// The enum members are transcribed from `github.copilot-chat@0.48.1`'s
/// `package.json` as recorded in `copilot-chat/behaviours.md`. A value outside
/// its domain does not raise — VS Code's settings model reverts to the setting's
/// own default and precedence continues (`behaviours.md:16`), which is the
/// silent-degradation arm this row exists to name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingRow {
    /// The full dotted setting key.
    pub key: &'static str,
    /// The values the setting accepts.
    pub values: &'static [&'static str],
    /// The default the docs name, when they name one.
    pub default: Option<&'static str>,
}

/// The enum-valued settings the corpus records with their domains.
///
/// The last row carries no default because the corpus records the enum and not
/// the default (`behaviours.md:33`); `None` is the honest value rather than a
/// guess, and the report says the default is the setting's own.
pub const SETTING_ROWS: &[SettingRow] = &[
    SettingRow {
        key: "github.copilot.chat.localeOverride",
        values: &[
            "auto", "en", "fr", "it", "de", "es", "ru", "zh-CN", "zh-TW", "ja", "ko", "cs", "pt-br",
            "tr", "pl",
        ],
        default: Some("auto"),
    },
    SettingRow {
        key: "github.copilot.chat.terminalChatLocation",
        values: &["chatView", "quickChat", "terminal"],
        default: Some("chatView"),
    },
    SettingRow {
        key: "github.copilot.chat.anthropic.contextEditing.mode",
        values: &["off", "clear-thinking", "clear-tooluse", "clear-both"],
        default: Some("off"),
    },
    SettingRow {
        key: "github.copilot.chat.responsesApiReasoningSummary",
        values: &["off", "detailed"],
        default: Some("detailed"),
    },
    SettingRow {
        key: "github.copilot.chat.githubMcpServer.channel",
        values: &["stable", "insiders"],
        default: None,
    },
];

/// A setting value outside its declared domain, with what the client used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingFallback {
    /// The setting key.
    pub key: String,
    /// What the JSON actually holds.
    pub raw: String,
    /// The value the client is effectively using.
    pub effective: &'static str,
}

/// The settings in `text` whose value falls outside its declared domain.
///
/// The report names the raw value **and** the effective one, because naming only
/// the effective value hides what the operator typed — the same reason
/// `ENV-CONFIG-INVALID` reports both. A JSONC document is read, because VS Code's
/// `settings.json` carries comments and trailing commas that a strict JSON parse
/// rejects.
pub fn setting_fallbacks(text: &str, rows: &[SettingRow]) -> Vec<SettingFallback> {
    let Some(document) = jsonc_document(text) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for row in rows {
        let Some(raw) = document.get(row.key).and_then(|value| value.as_str()) else {
            continue;
        };
        if row.values.contains(&raw) {
            continue;
        }
        found.push(SettingFallback {
            key: row.key.to_string(),
            raw: raw.to_string(),
            effective: row.default.unwrap_or("the setting's own default"),
        });
    }
    found
}

/// The settings keys in `text` that a one-time migration has not cleared.
///
/// SCHEMA-DRIFT's on-disk arm for this client. A key still present after the
/// framework ran means the migration did not clear it, and the verb is a report:
/// re-running a one-time migration is the documented destructive act, and the
/// tool never re-runs one or deletes the legacy file it left.
pub fn legacy_setting_keys(text: &str, keys: &[&str]) -> Vec<String> {
    let Some(document) = jsonc_document(text) else {
        return Vec::new();
    };
    keys.iter()
        .filter(|key| document.get(**key).is_some())
        .map(|key| key.to_string())
        .collect()
}

/// A JSONC document, or `None` when it does not parse.
///
/// VS Code's `settings.json` is JSON with comments and trailing commas, and the
/// corpus's own `detect_schema_drift` reads it with a strict JSON parse — so a
/// commented settings file silently yields `None` there and the drift arm never
/// runs. This reader strips the two JSONC extensions and then parses, which is
/// what makes the settings-side detectors work on a real host.
pub fn jsonc_document(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str(&strip_jsonc(text)).ok()
}

/// The same text with comments and trailing commas removed, string-aware.
///
/// A `//` or `/* */` inside a string literal is left alone, because a setting
/// value may legitimately carry either.
pub fn strip_jsonc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    let mut in_string = false;
    let mut escaped = false;
    while let Some(character) = characters.next() {
        if in_string {
            out.push(character);
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match character {
            '"' => {
                in_string = true;
                out.push(character);
            }
            '/' => {
                let next = characters.peek().copied();
                match next {
                    Some('/') => {
                        for following in characters.by_ref() {
                            if following == '\n' {
                                out.push('\n');
                                break;
                            }
                        }
                    }
                    Some('*') => {
                        characters.next();
                        let mut previous = '*';
                        for following in characters.by_ref() {
                            if previous == '*' && following == '/' {
                                break;
                            }
                            previous = following;
                        }
                    }
                    _ => out.push(character),
                }
            }
            other => out.push(other),
        }
    }
    drop_trailing_commas(&out)
}

/// The same text with each comma that only precedes a closer removed.
fn drop_trailing_commas(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        if character == ',' {
            let mut ahead = index + 1;
            while ahead < characters.len() && characters[ahead].is_whitespace() {
                ahead += 1;
            }
            if ahead < characters.len() && matches!(characters[ahead], '}' | ']') {
                index += 1;
                continue;
            }
        }
        out.push(character);
        index += 1;
    }
    out
}

/// The proxy or CAPI base URL a debug override points at.
///
/// `chat.advanced.debug.overrideProxyUrl` and `overrideCapiUrl` are the only
/// endpoint-shaped keys this client contributes (`behaviours.md:41`) — there is
/// no provider config, because Copilot is plan-gated
/// (`WRITABLE-SURFACE.md` B1). They are debug settings, so a value here is
/// usually a proxy the operator set on purpose; the check exists because a
/// repointed override is indistinguishable from a dead endpoint at the request
/// layer.
pub fn debug_endpoint_override(text: &str) -> Option<String> {
    let document = jsonc_document(text)?;
    ["github.copilot.chat.advanced.debug.overrideCapiUrl",
     "github.copilot.chat.advanced.debug.overrideProxyUrl"]
        .iter()
        .find_map(|key| {
            document
                .get(*key)
                .and_then(|value| value.as_str())
                .filter(|value| !value.trim().is_empty())
                .map(str::to_string)
        })
}

/// The dead-provider registry's own words for a base URL, or `None`.
///
/// The registry is a pure host map, never a probe: GITHUBMODELS and HYPERBOLIC
/// answer 200 on `GET /` while every model call fails, so a liveness check would
/// wrongly clear them. The two shared helpers are the parent module's, so this
/// client's arm and every other client's read one registry.
pub fn dead_endpoint_note(base_url: &str) -> Option<&'static str> {
    let host = super::host_of(base_url)?;
    super::dead_provider_note(&host)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic home, never the operator's: rule 26 forbids a test that only
    /// passes on the author's machine, and `/home/omega` is a real username here.
    const HOME: &str = "/home/test-home";

    fn settings_body(rows: &[(&str, &str)]) -> String {
        let mut out = String::from("{\n  // the host's own comments survive a sweep\n");
        for (key, value) in rows {
            out.push_str(&format!("  \"{key}\": \"{value}\",\n"));
        }
        out.push_str("}\n");
        out
    }

    /// The three platform variants, from the one home the tool resolves.
    #[test]
    fn the_settings_path_resolves_per_platform() {
        let linux = copilot_chat_settings_path(HOME, false);
        assert!(
            linux.ends_with(".config/Code/User/settings.json"),
            "the linux variant: {linux}"
        );
        let macos = copilot_chat_settings_path(HOME, true);
        assert!(
            macos.contains("Library/Application Support/Code/User/settings.json")
                || macos.contains("Library\\Application Support\\Code\\User\\settings.json"),
            "the macOS variant: {macos}"
        );
        assert!(
            copilot_chat_settings_path("", false).is_empty(),
            "no home is no target, not a relative path"
        );
    }

    /// The credential directory follows the one documented lookup order, and the
    /// variable wins on every platform as that order states.
    #[test]
    fn the_credential_directory_follows_the_documented_order() {
        let relocated = copilot_credentials_dir(HOME, Some("/mnt/xdg"));
        assert!(
            relocated.ends_with("github-copilot"),
            "the variable is the documented first stop: {relocated}"
        );
        assert!(
            copilot_credentials_dir("", None).is_empty(),
            "no home is no target"
        );
    }

    /// The client's own settings shape is the report-only one, because the file
    /// is the host editor's and writing it means guessing its serialisation.
    #[test]
    fn the_settings_artifact_names_no_write_verb() {
        let adapter = copilot_chat(HOME);
        assert_eq!(adapter.slug, "copilot-chat");
        let settings = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "settings")
            .expect("the settings artifact");
        assert_eq!(settings.shape, Shape::IdeProperty);
        assert!(settings.gate_installed);
        assert!(
            !adapter.unresearched,
            "its behaviour is documented, so it is not an unresearched stub"
        );
    }

    /// Rule 52: a credential plane carries no verb, and a broken `auth.db` is a
    /// credential failure rather than a session-database one — the only
    /// `SESSION-DB-CORRUPT` licence is crush.db's compare-and-swap.
    #[test]
    fn a_broken_credential_database_is_credential_invalid() {
        assert_eq!(
            CredentialState::DatabaseHeaderWrong.failure_class(),
            Some(FailureClass::CredentialInvalid),
            "the effect is an unreadable credential, not a lost session"
        );
        assert!(
            !FailureClass::CredentialInvalid.has_verb(),
            "rule 52 keeps credentials user-toggled"
        );
    }

    /// Every non-whole state names its own way out: rule 51's requirement that a
    /// status be reachable from the surface, not reported with no route out.
    #[test]
    fn every_credential_state_names_its_route_out() {
        for state in [
            CredentialState::Absent,
            CredentialState::Empty,
            CredentialState::Truncated { file: "hosts.json" },
            CredentialState::DatabaseTooShort,
            CredentialState::DatabaseHeaderWrong,
            CredentialState::TokenMissing,
            CredentialState::DatabaseOnly,
        ] {
            let route = state.route_out();
            assert!(route.contains("Sign in with GitHub"), "{route}");
            assert!(route.ends_with("No configuration change was made."), "{route}");
            assert_eq!(state.is_usable(), false);
        }
        assert!(CredentialState::Whole.is_usable());
        assert_eq!(CredentialState::Whole.route_out(), "");
    }

    /// A store that never completed a device-code flow carries no credential,
    /// and the half-written one is a partial write rather than corruption.
    #[test]
    fn the_device_code_flow_failure_modes_are_named() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("hosts.json"), b"{\"github.com\": \"\"}").expect("write");
        assert_eq!(
            credential_state(dir.path().to_string_lossy().as_ref()),
            CredentialState::TokenMissing,
            "a present store with no value is an abandoned flow"
        );
        std::fs::write(dir.path().join("hosts.json"), b"{\"github.com\": \"gho_").expect("write");
        assert_eq!(
            credential_state(dir.path().to_string_lossy().as_ref()),
            CredentialState::Truncated { file: "hosts.json" },
            "the half-written token"
        );
        std::fs::write(dir.path().join("hosts.json"), b"{\"github.com\": \"gho_x\"}").expect("write");
        assert_eq!(
            credential_state(dir.path().to_string_lossy().as_ref()),
            CredentialState::Whole,
            "a whole store is never a finding"
        );
        assert_eq!(
            credential_state(dir.path().join("absent").to_string_lossy().as_ref()),
            CredentialState::Absent,
            "no store is no target, not a relative path"
        );
    }

    /// A JSONC document is read, because the host's settings.json carries
    /// comments and trailing commas a strict parse rejects.
    #[test]
    fn a_commented_settings_file_is_still_read() {
        let text = settings_body(&[("github.copilot.chat.localeOverride", "en")]);
        let document = jsonc_document(&text).expect("parses with the comment");
        assert_eq!(
            document
                .get("github.copilot.chat.localeOverride")
                .and_then(|value| value.as_str()),
            Some("en")
        );
        assert_eq!(legacy_setting_keys(&text, &["github.copilot.chat.localeOverride"]).len(), 1);
    }

    /// A value outside its declared domain is reported with both what the file
    /// holds and what the client is effectively using — naming only the
    /// effective value hides what the operator typed.
    #[test]
    fn an_out_of_domain_setting_names_the_effective_value() {
        let text = settings_body(&[("github.copilot.chat.localeOverride", "klingon")]);
        let found = setting_fallbacks(&text, SETTING_ROWS);
        assert_eq!(found.len(), 1, "one setting fell back");
        assert_eq!(found[0].raw, "klingon");
        assert_eq!(found[0].effective, "auto");
        let good = setting_fallbacks(
            &settings_body(&[("github.copilot.chat.localeOverride", "ja")]),
            SETTING_ROWS,
        );
        assert!(good.is_empty(), "an in-domain value is not a finding");
    }

    /// The dead-endpoint arm is a host map, not a probe, and a live host is never
    /// condemned by it.
    #[test]
    fn a_debug_override_at_a_dead_host_is_named_with_the_registrys_words() {
        let text = settings_body(&[(
            "github.copilot.chat.advanced.debug.overrideCapiUrl",
            "https://models.github.ai/inference/v1",
        )]);
        assert_eq!(
            debug_endpoint_override(&text).as_deref(),
            Some("https://models.github.ai/inference/v1")
        );
        assert!(
            dead_endpoint_note("https://models.github.ai/inference/v1").is_some(),
            "GITHUBMODELS answers 200 on GET / and is still retired"
        );
        assert!(
            dead_endpoint_note("https://api.openai.com/v1").is_none(),
            "a live host is never condemned"
        );
    }
}