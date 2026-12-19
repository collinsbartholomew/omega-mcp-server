//! wave.rs — Wave Terminal: a JSON config tree the app reloads live, an atomic
//! writer with no backup set, and an AI surface split across three parts of
//! that tree.
//!
//! Wave Terminal (Apache-2.0, `github.com/wavetermdev/waveterm`) is a Go app
//! whose whole configuration is a directory of JSON parts. Every part of
//! `FullConfigType` is read as *defaults + `<part>.json` + `<part>/*.json`*
//! (`wave/behaviours.md`, "Config parts"), so the AI surface this registry
//! cares about lives in three files:
//!
//! - `<config>/settings.json` — the `ai:*` widget keys, including the legacy
//!   `AiSettingsType` block (`ai:baseurl`, `ai:apitoken`, `ai:model`,
//!   `ai:orgid`, `ai:apiversion`, `ai:maxtokens` (default 4000),
//!   `ai:timeoutms` (60000), `ai:proxyurl`, `display:*`) plus `ai:preset`
//!   (default `ai@global`), `app:hideaibutton` and the autoupdate keys.
//! - `<config>/waveai.json` — the AI modes. `schema/waveai.json` requires
//!   `display:name` per mode and constrains `ai:provider` ∈
//!   google/groq/openrouter/nanogpt/openai/azure/azure-legacy/custom and
//!   `ai:apitype` ∈ google-gemini/openai-responses/openai-chat.
//! - `<config>/presets/ai.json` — the presets part, which ships the one mode
//!   every install has: `ai@global`, "Global default".
//!
//! `<config>` is `wavebase.GetWaveConfigDir()`: `$WAVETERM_CONFIG_HOME` when
//! the launcher exported it, `~/.waveterm/config` otherwise, and
//! `%APPDATA%\waveterm\config\` on Windows (`wave/README.md` identity table).
//! An **unset** variable is a startup error (`WAVETERM_CONFIG_HOME not set`)
//! and there is no fallback search path, so the launcher's directory is the
//! only placement a deployment has.
//!
//! ## What the client does to itself, which bounds every verb
//!
//! - **Parse errors are collected, not raised.** `FullConfigType.ConfigErrors`
//!   accumulates `{File, Err}` and startup continues with that part missing
//!   ("Config error reporting"), emitting
//!   `json syntax error at line %d, col %d: %v` — with a dedicated
//!   trailing-comma variant, because Wave reads **JSON, not JSONC**
//!   (`wave/status-codes.md`). So `CONFIG-CORRUPT` is a *silent degrader*
//!   here: the app runs on the embedded defaults with the operator's part
//!   silently dropped. That is a lossy fallback, not the licence design §4
//!   names — hence no `self_heals` entry and no `resets_to_empty` claim.
//! - **Writes are atomic.** `WriteWaveHomeConfigFile` serialises in
//!   schema-declared key order, `fileutil.AtomicWriteFile` at mode 0644, under
//!   a process-wide `configWriteLock`. A half-written part is therefore not
//!   observable; the observable half of `PARTIAL-WRITE` is a leftover staging
//!   sibling, which is reported and never swept.
//! - **Merging is ordered and lossy.** Within a part directory, `<name>.json`
//!   files are sorted **descending** and merged in that order (last merged =
//!   the alphabetically-smallest name wins), `<part>.json` merges over the
//!   directory, `simpleMerge` lets a JSON `null` *delete* a key, `Settings`
//!   deep-merges (`merge:"meta"`) and `ai:*: true` (AiClear) **replaces** the
//!   whole AI settings block instead of merging. A mode shadowed this way is a
//!   configuration fact the tool reports, never repairs.
//! - **Secrets ride in the same blob.** `ai:apitoken` lives inside the config
//!   parts themselves, so any snapshot of a part is 0600 with the original
//!   mode preserved (chatbox's precedent).
//! - **No backup, no quarantine, no version marker, no migration.** Wave keeps
//!   nothing of its own, so a restore has no client-owned source: the runner's
//!   own negative case refuses and reports rather than inventing one. Only
//!   `settings.json` and `waveai.json` affect AI routing; the other parts
//!   (`connections`, `backgrounds`, `widgets`, `bookmarks`, `termthemes`,
//!   `mimetypes`, `defaultwidgets`) share the same parse path and are named
//!   here rather than declared as artifacts.
//!
//! ## The two vocabularies, kept apart
//!
//! Wave *relays* provider statuses and never owns them: any non-200 becomes
//! `openai <status-line>: <error.message>`, `anthropic <status-line>: …`, or
//! `Gemini API error (<code>): <message>` (`wave/messages.md`), and
//! `pkg/aiusechat` reads no `x-ratelimit-*` and no `retry-after` — the corpus
//! records rate-limit semantics as **not established** ("Behaviours — Not
//! established"). So a 402 or a spend-limit 429 is the provider vocabulary's
//! hard block and lands in `fatal` with an account destination; a 401/403 is
//! `CREDENTIAL-INVALID` naming the mode's `ai:apitoken`; neither is ever
//! phrased as a crash. Wave's one retry — a 400 whose body matches
//! `isReasoningSummaryError`, retried once and then remembered per model — is
//! the client's own pacing, not a limit to bench, and `MakeHTTPClient` sets
//! `Timeout: 0`, so a long silence is a legitimate stream rather than a defect.
//!
//! ## Named absences (rule 51: named, with the route out — never claimed)
//!
//! Each of these is documented for Wave and **not** detectable by today's
//! registry. They are recorded here and in the adapter's tests so a future
//! reader cannot mistake an absence for a decision:
//!
//! - `ENV-CONFIG-INVALID` — the documented `$ENV:VAR` / `$ENV:VAR:fallback`
//!   substitution (any string value, recursively, unset → empty string or the
//!   literal fallback) has no detector arm: `detect_env_config_invalid` gates
//!   on `Shape::Env`, which is a `NAME=value` file, and Wave has none.
//! - `PROVIDER-ENDPOINT-DEAD` — the artifact arm reads
//!   `apiHost|base_url|baseUrl|url|uri`; Wave spells them `ai:endpoint` and
//!   `ai:baseurl`, so a dead host inside a mode is invisible until the shared
//!   key set names them. The recorded-404 arm still reaches the class.
//! - `CREDENTIAL-INVALID` — only the recorded-401/403 arm reaches it: that
//!   arm runs before any shape gate, but the present-but-empty and
//!   missing-value arms are gated on `SecretStore`/`KeychainEntry` shapes, and
//!   Wave's token lives inside a `Shape::Json` part. So an empty or missing
//!   `ai:apitoken` is condemned only when a denial was already recorded; the
//!   Gemini pre-flight names the field *required*, and no read of the file
//!   alone condemns its absence.
//! - `CONFIG-CORRUPT` — corrected against the registry's current code, with a
//!   test pinning it: `json_is_whole` is a full `serde_json` parse plus a
//!   top-level-object check, not the brace-balance check this header once
//!   recorded, so Wave's *dedicated* documented error — a trailing comma,
//!   because Wave reads JSON, not JSONC — fails the parse and is caught. What
//!   remains invisible is the schema layer: a part that parses but breaks
//!   `schema/waveai.json` (additionalProperties false) trips no detector,
//!   because the Go code collects parse errors and never validates against
//!   the schema (`status-codes.md`, "Not established").
//! - No class carries `invalid AI mode: %s` (a preset naming an absent mode),
//!   `unsupported API type: %s`, the chat-mismatch set (`chat not found`,
//!   `API type/model/API version mismatch`, `cannot continue with a different
//!   model`), the SSE `StopKind*` taxonomy (`stream ended unexpectedly without
//!   completion`, `client_disconnect`, `Content blocked`), the attachment
//!   validations, or `WAVETERM_CONFIG_HOME not set`.
//! - `LOCK-HELD` — `configWriteLock` is documented as *process-wide*, but the
//!   corpus does not establish whether it is an OS file or an in-process
//!   `sync` primitive, so no lock artifact is declared.
//! - No MCP surface, no trust or fingerprint store, no session database, no
//!   documented retention window over chat state, and `schema/settings.json`
//!   has no validation-error surface the Go code was seen to reach.
//! - A corpus contradiction, recorded rather than resolved silently:
//!   `status-codes.md` lists `aipresets.json` among the parts that can emit a
//!   syntax error, while `behaviours.md`'s `FullConfigType` names the parts
//!   `presets` and `waveai` and no `aipresets`.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// The AI credential key both config parts carry.
///
/// The legacy `AiSettingsType` block holds `ai:apitoken` in `settings.json`
/// (`behaviours.md`, "Legacy widget settings") and the Gemini backend's
/// pre-flight names it required alongside `ai:model` and `ai:endpoint`
/// (`status-codes.md`). It is the one credential this client keeps in a file
/// the tool can *read*, which is why it is also the one it never writes.
pub const AI_API_TOKEN_KEY: &str = "ai:apitoken";

/// The launcher's config-home variable: the whole config tree relocates with
/// it, and an unset one is a startup error rather than a fallback
/// (`wavebase.go`, `CacheAndRemoveEnvVars`).
pub const CONFIG_HOME_VAR: &str = "WAVETERM_CONFIG_HOME";

/// The default config root the variable shadows, named in a `PATH-RELOCATED`
/// report so the operator sees what moved.
pub const DEFAULT_CONFIG_ROOT: &str = ".waveterm/config";

/// Wave's config directory, per platform.
///
/// The corpus's own rows: Linux `~/.waveterm/config/settings.json` (with
/// `WAVETERM_CONFIG_HOME` overriding), macOS `~/.waveterm/config/`, Windows
/// `%APPDATA%\waveterm\config\` (`wave/README.md`) — so the dot-file root is
/// the documented one on both Unix platforms and only Windows moves under
/// `AppData`. The corpus also records the *launcher* as the source of truth
/// (`wavebase.GetWaveConfigDir()`), which is why [`CONFIG_HOME_VAR`] is the
/// relocation variable below: the directory a deployment must write to is the
/// one the launcher exported, not this default.
///
/// Rule 54: resolved from the home the caller already has, so there is no
/// machine-specific path here, and an empty home resolves to nothing rather
/// than to a relative path in the working directory.
pub fn wave_config_dir(home: &str, windows: bool) -> String {
    if home.is_empty() {
        return String::new();
    }
    if windows {
        home_path(home, "AppData/Roaming/waveterm/config")
    } else {
        home_path(home, DEFAULT_CONFIG_ROOT)
    }
}

/// The config directory on the host this binary was built for, which is what a
/// real sweep runs against. A test drives the parameter form so every variant
/// is provable on whichever host compiles it.
pub fn wave_config_dir_here(home: &str) -> String {
    wave_config_dir(home, cfg!(windows))
}

/// Wave Terminal — three JSON config parts carry the AI surface, all under one
/// relocatable root, and the record declares exactly those three.
///
/// The posture is the two vocabularies kept apart, exactly as the header above
/// states them: Wave *relays* provider statuses and never owns them, so a 402
/// or a spend-limit 429 is `fatal` with the provider's account as the
/// destination and is never phrased as a Wave failure; a part that will not
/// parse is dropped silently and the app runs on embedded defaults, so
/// `CONFIG-CORRUPT` degrades rather than stops; and because Wave keeps no
/// backup, quarantine, version marker or migration of its own, `self_heals`
/// is empty — there is no client-owned restore source, and the runner's own
/// negative case refuses and reports rather than inventing one.
///
/// [`CONFIG_HOME_VAR`] is declared as the relocation variable: it moves the
/// whole config tree, so a relocated config is detected rather than reported
/// as absent, and the roots it shadows are named so the report can say what
/// moved. An **unset** variable is a startup error (`WAVETERM_CONFIG_HOME not
/// set`), not a fallback, which is why the launcher's exported directory —
/// not this default — is the only placement a deployment has.
pub fn wave(home: &str) -> Adapter {
    let config = wave_config_dir_here(home);
    Adapter {
        slug: "wave",
        display: "Wave",
        artifacts: vec![
            Artifact {
                // `<config>/settings.json` — the `ai:*` widget keys: the legacy
                // `AiSettingsType` block (`ai:baseurl`, `ai:apitoken`,
                // `ai:model`, `ai:orgid`, `ai:apiversion`, `ai:maxtokens`,
                // `ai:timeoutms`, `ai:proxyurl`, `display:*`) plus `ai:preset`
                // (default `ai@global`) and `app:hideaibutton`. The token is
                // the one credential Wave keeps in a file the tool can read,
                // which is why it is declared here and never written. The
                // relocation pair rides on this artifact: the variable moves
                // the entire tree, so one declaration makes the class
                // reachable and the report names the effective root.
                id: "settings",
                path: home_path(&config, "settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                credential_keys: &[AI_API_TOKEN_KEY],
                relocation_vars: &[CONFIG_HOME_VAR],
                // The second root mirrors `wave_config_dir`'s Windows branch,
                // so a Windows deployment pointing the variable at its own
                // documented default is not reported as relocated. A test pins
                // the pair against the resolver.
                default_roots: &[DEFAULT_CONFIG_ROOT, "AppData/Roaming/waveterm/config"],
                ..Artifact::bare()
            },
            Artifact {
                // `<config>/waveai.json` — the AI modes. `schema/waveai.json`
                // requires `display:name` per mode and constrains
                // `ai:provider` and `ai:apitype`; the config watcher
                // re-resolves modes on every save, so an edit here changes
                // live routing without a restart. No credential key is
                // declared: the schema the corpus records names none per mode.
                id: "waveai",
                path: home_path(&config, "waveai.json"),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // `<config>/presets/ai.json` — the presets part, which ships
                // the one mode every install has: `ai@global`, "Global
                // default", the value `ai:preset` defaults to. The other parts
                // (connections, backgrounds, widgets, bookmarks, termthemes,
                // mimetypes, defaultwidgets) share the same parse path and the
                // same silent degradation, and are named in the header rather
                // than declared: they do not carry the AI surface.
                id: "presets-ai",
                path: home_path(&config, "presets/ai.json"),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
        ],
        // Empty, deliberately: Wave's parse-error path is a lossy fallback (the
        // part is dropped, the app runs on embedded defaults), not the
        // evidence-preserving recovery design §4 licenses, and Wave keeps no
        // backup of its own to restore from.
        self_heals: vec![],
        degrades_silently: vec![
            // The app keeps running with the operator's part silently dropped.
            FailureClass::ConfigCorrupt,
            // Atomic writes make a half-written part unobservable; what a crash
            // can leave is the staging sibling, reported and never swept.
            FailureClass::PartialWrite,
            // The launcher's variable moves the whole tree.
            FailureClass::PathRelocated,
            // Provider vocabulary: a relayed 401/403 is the provider's
            // rejection of the mode's credential, never a Wave crash. The
            // recorded arm reaches it; the file-only arms are gated on
            // SecretStore/KeychainEntry shapes (named in the header).
            FailureClass::CredentialInvalid,
            // Provider vocabulary: a recorded 404 from a mode's endpoint. The
            // artifact arm cannot see `ai:endpoint`/`ai:baseurl` — Wave's
            // spellings are not in the shared URL key set — so only the
            // recorded arm reaches the class (named in the header).
            FailureClass::ProviderEndpointDead,
        ],
        // The provider hard block, named: a 402 or a spend-limit 429 is the
        // provider's account condition. Wave reads no `x-ratelimit-*` and no
        // `retry-after`, so nothing on this machine clears it by waiting on a
        // timer; the destination is the provider's own billing console.
        fatal: vec![FailureClass::ProviderQuotaExhausted],
        unresearched: false,
    }
}

/// Classes this client could be mis-read as exhibiting, each with the reason it
/// is not borrowed merely to fill the registry.
///
/// Every entry is a documented fact about Wave Terminal, not a gap in the
/// research: these are the classes the corpus proves the client either does not
/// produce or produces in a form today's detectors cannot reach. Pinning them
/// in a test is what keeps a later edit from adding one back.
pub const CLASSES_NOT_EXHIBITED: &[(FailureClass, &str)] = &[
    (
        FailureClass::SchemaDrift,
        "no version marker, no migration marker and no legacy-key list is documented: \
         Wave keeps no backup, no quarantine, no version marker and no migration, so \
         SCHEMA-DRIFT has nothing to read",
    ),
    (
        FailureClass::StateLoss,
        "no retention window over chat state is documented on any platform, and \
         detect_state_loss needs retention_days plus a named setting; the corpus \
         records the absence explicitly",
    ),
    (
        FailureClass::SessionDbCorrupt,
        "no session database exists: chat state is not a SQLite store and no \
         data-inconsistency code is documented, so there is nothing for the \
         shape-gated detector to sweep",
    ),
    (
        FailureClass::StaleBackup,
        "Wave keeps no backup, quarantine or rotation set of its own on any platform, \
         so there is nothing to prune and no client-owned rule the tool could prune \
         under — the runner's negative case refuses rather than inventing a source",
    ),
    (
        FailureClass::PluginMcpBroken,
        "no MCP surface is documented for this client: no registration map exists in \
         any config part, so mcp_entry_key would name a key no file carries",
    ),
    (
        FailureClass::LockHeld,
        "configWriteLock is documented as process-wide, but the corpus does not \
         establish whether it is an OS file or an in-process sync primitive, and no \
         lock file naming exists to declare",
    ),
    (
        FailureClass::TrustApprovalLoss,
        "no trust store, no fingerprint binding and no approval-restoration state is \
         documented; tool approval is per-request data (ToolApproval in the tool-use \
         payload), not a persisted artifact",
    ),
    (
        FailureClass::EnvConfigInvalid,
        "the documented $ENV:VAR / $ENV:VAR:fallback substitution applies to any \
         string value inside the JSON parts, but detect_env_config_invalid gates on \
         Shape::Env — a NAME=value file — and Wave has none",
    ),
];

/// The operator's route out, with the exact action and destination named.
///
/// Rule 51: a class the tool cannot fix says so *and* says where to go. Every
/// software remedy below stays inside the operator's config tree or the
/// launcher; every provider remedy stays inside the provider's account — the
/// two vocabularies never borrow each other's mechanism, and a relayed
/// provider status is never phrased as a Wave crash.
pub fn operator_action(class: FailureClass) -> &'static str {
    match class {
        FailureClass::ConfigCorrupt => {
            "Wave collected the parse error and kept running with that part missing, so the app started on its embedded defaults with the operator's part silently dropped. Open the reported file at the reported line and column — Wave's own error names both — and fix the JSON; Wave reads JSON, not JSONC, so a trailing comma is the dedicated documented failure. The config watcher re-resolves on save, so the fix applies without a restart. No configuration change was made."
        }
        FailureClass::PartialWrite => {
            "Wave writes every part atomically (staging file, then rename, under a process-wide lock), so a half-written part is not observable; what a crash can leave is the leftover staging sibling, which the tool reported and never swept. Confirm no Wave process is still running, then delete the staging sibling beside the part by hand — it is debris, never a restore source. No configuration change was made."
        }
        FailureClass::PathRelocated => {
            "WAVETERM_CONFIG_HOME moved Wave's whole config tree away from ~/.waveterm/config, so every artifact above now lives elsewhere. Re-run the sweep with the launcher's exported value so it resolves the real root, or relaunch through the app launcher, which is the only thing that exports the variable; an unset variable is a startup error, not a fallback. Do not copy the tree between roots by hand: the launcher owns the directory. No configuration change was made."
        }
        FailureClass::CredentialInvalid => {
            "The relayed 401/403 is the provider's rejection of the mode's credential, not a Wave failure. Find the mode in <config>/waveai.json (or the legacy ai: block in <config>/settings.json) and correct its ai:apitoken; if the key itself is dead or revoked, reissue it in the provider's own account console — the account behind the mode's ai:provider. Note the Gemini pre-flight requires ai:model, ai:apitoken and ai:endpoint together. No credential was written."
        }
        FailureClass::ProviderEndpointDead => {
            "The recorded 404 is the endpoint behind the mode, not the mode's config being wrong in some other way. Check ai:endpoint (or ai:baseurl) in <config>/waveai.json against the provider's current base URL and repoint the mode there; the config watcher applies it without a restart. Note Wave's endpoint spellings are not in the shared dead-host scan's key set, so this class reaches the operator through a recorded response. No configuration change was made."
        }
        FailureClass::ProviderQuotaExhausted => {
            "The 402 or spend-limit 429 is the provider's hard block, not a Wave limit and not a throttle: Wave reads no x-ratelimit-* or retry-after header, so nothing on this machine clears it by waiting on a timer. Go to the provider's own billing console — the account behind the mode's ai:apitoken — and top up, raise the spend limit, or wait for the period to reset there. No configuration change was made and none would help."
        }
        _ => {
            "Read the reported Wave message and the config parts under WAVETERM_CONFIG_HOME (default ~/.waveterm/config): the app keeps running on its embedded defaults with the failing part dropped, so the fix is in the part named by the error. No configuration change was made."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::classify::{Probe, Recorded};

    /// The record: slug, display, three JSON artifacts, and the buckets the
    /// corpus's own verdicts imply. Rule 26: the synthetic home, never a
    /// developer's.
    #[test]
    fn the_record_names_three_json_parts_and_the_two_vocabularies() {
        let adapter = wave("/nonexistent-home");
        assert_eq!(adapter.slug, "wave");
        assert_eq!(adapter.display, "Wave", "the docs title it Wave");
        assert!(!adapter.unresearched, "186 documented lines is not a stub");
        assert_eq!(adapter.artifacts.len(), 3, "settings, waveai, presets/ai");

        let settings = &adapter.artifacts[0];
        assert_eq!(settings.id, "settings");
        assert_eq!(settings.shape, Shape::Json, "Wave reads JSON, not JSONC");
        assert!(settings.gate_installed);
        assert_eq!(
            settings.credential_keys,
            &[AI_API_TOKEN_KEY],
            "the one credential Wave keeps in a file the tool can read"
        );
        assert_eq!(
            settings.relocation_vars,
            &[CONFIG_HOME_VAR],
            "a relocated config is detected, not reported as absent"
        );
        assert_eq!(
            settings.default_roots,
            [DEFAULT_CONFIG_ROOT, "AppData/Roaming/waveterm/config"],
            "both documented defaults, so the launcher's own value is not a finding"
        );

        assert_eq!(adapter.artifacts[1].id, "waveai");
        assert_eq!(adapter.artifacts[1].shape, Shape::Json);
        assert!(adapter.artifacts[1].credential_keys.is_empty());
        assert_eq!(adapter.artifacts[2].id, "presets-ai");
        assert_eq!(adapter.artifacts[2].shape, Shape::Json);

        // The postures: the app keeps running with a dropped part, so nothing
        // stops it outright except the provider's own hard block; nothing is
        // self-healed, because Wave owns no restore source.
        assert!(adapter.self_heals.is_empty());
        assert!(
            adapter
                .degrades_silently
                .contains(&FailureClass::ConfigCorrupt)
        );
        assert!(
            adapter
                .degrades_silently
                .contains(&FailureClass::PartialWrite)
        );
        assert!(
            adapter
                .degrades_silently
                .contains(&FailureClass::PathRelocated)
        );
        assert!(
            adapter
                .degrades_silently
                .contains(&FailureClass::CredentialInvalid),
            "a relayed 401/403 is the provider's rejection of the mode's credential"
        );
        assert!(
            !adapter.fatal.contains(&FailureClass::ConfigCorrupt),
            "the part is dropped and the app runs on defaults: it degrades, it does not stop"
        );
        assert_eq!(
            adapter.fatal,
            vec![FailureClass::ProviderQuotaExhausted],
            "the provider hard block is the one thing that stops the AI surface"
        );
    }

    /// No artifact carries evidence for a class the corpus does not document
    /// for Wave: no backup set, no schema markers, no retention, no lock, no
    /// database code, no env rows, no MCP key, no trust binding — and the
    /// lossy fallback licenses no reset.
    #[test]
    fn every_artifact_declares_only_the_evidence_it_has() {
        let adapter = wave("/nonexistent-home");
        for artifact in &adapter.artifacts {
            assert!(
                artifact.backups.is_none(),
                "{}: Wave keeps no backup set",
                artifact.id
            );
            assert!(
                artifact.schema.is_none(),
                "{}: no version or migration marker",
                artifact.id
            );
            assert!(
                artifact.retention_days.is_none() && artifact.retention_setting.is_none(),
                "{}: no retention window is documented",
                artifact.id
            );
            assert!(
                artifact.lock_name.is_none(),
                "{}: no lock file naming",
                artifact.id
            );
            assert!(
                artifact.db_error_code.is_none(),
                "{}: no database store",
                artifact.id
            );
            assert!(
                artifact.env_rows.is_empty(),
                "{}: no NAME=value file",
                artifact.id
            );
            assert!(
                artifact.mcp_entry_key.is_none(),
                "{}: no MCP surface",
                artifact.id
            );
            assert!(
                artifact.trust_fingerprint_key.is_none() && artifact.trust_classes.is_empty(),
                "{}: no trust store",
                artifact.id
            );
            assert!(
                !artifact.resets_to_empty,
                "{}: the lossy fallback is not the licence design §4 names",
                artifact.id
            );
            assert!(!artifact.irreversible, "{}", artifact.id);
        }
    }

    /// The tracker's "done" clause: a test that fails if the adapter is
    /// removed. `by_slug` walks `all()`, so removing the `all()` entry — the
    /// exact defect the adapters.rs comment records — makes this fail.
    #[test]
    fn the_adapter_is_registered() {
        assert!(
            crate::recovery::adapters::all("/nonexistent-home")
                .iter()
                .any(|adapter| adapter.slug == "wave"),
            "wave is wired into all(), so the sweep can reach it"
        );
        let by_name = crate::recovery::adapters::by_slug("/nonexistent-home", "wave")
            .expect("the --client filter reaches wave");
        assert_eq!(by_name.display, "Wave");
    }

    /// The config root per platform, from the docs' own rows: the dot-file
    /// root on **both** Unix platforms — the README places macOS at
    /// `~/.waveterm/config/`, not under Library/Application Support — and
    /// AppData only on Windows. No machine-specific path (rule 54); an empty
    /// home is no target.
    #[test]
    fn the_config_root_follows_the_docs_not_the_terminal_app_convention() {
        let separator = std::path::MAIN_SEPARATOR;
        let unix = wave_config_dir("/nonexistent-home", false);
        assert!(
            unix.ends_with(&format!(".waveterm{separator}config")),
            "the Unix default, macOS included: {unix}"
        );
        let windows = wave_config_dir("/nonexistent-home", true);
        assert!(
            windows.ends_with(&format!(
                "AppData{separator}Roaming{separator}waveterm{separator}config"
            )),
            "the Windows default: {windows}"
        );
        assert!(
            wave_config_dir("", false).is_empty(),
            "no home is no target"
        );
        assert!(wave_config_dir("", true).is_empty());
        assert!(
            !unix.contains("Library"),
            "Wave is a terminal app: the VS Code-fork macOS branch is wrong here"
        );
    }

    /// The declared default roots mirror the resolver, so a relocation to the
    /// documented Windows default is not reported as a relocation.
    #[test]
    fn the_declared_default_roots_mirror_the_resolver() {
        let adapter = wave("/nonexistent-home");
        let settings = &adapter.artifacts[0];
        let separator = std::path::MAIN_SEPARATOR;
        let resolved = wave_config_dir("/nonexistent-home", true);
        assert!(
            resolved.ends_with(&settings.default_roots[1].replace('/', &separator.to_string())),
            "{} vs {}",
            resolved,
            settings.default_roots[1]
        );
        let unix = wave_config_dir("/nonexistent-home", false);
        assert!(
            unix.ends_with(&settings.default_roots[0].replace('/', &separator.to_string())),
            "{} vs {}",
            unix,
            settings.default_roots[0]
        );
    }

    /// A relocated config is detected rather than reported as absent: the
    /// launcher's variable moves the whole tree, and the detector reads it
    /// from the probe. Pointing the variable at the documented default is not
    /// a finding.
    #[test]
    fn a_relocated_config_home_is_detected() {
        let adapter = wave("/nonexistent-home");
        let settings = adapter.artifacts[0].clone();
        let moved = Probe {
            env: vec![(CONFIG_HOME_VAR.to_string(), "/opt/wave-config".to_string())],
            ..Probe::bare()
        };
        assert_eq!(
            crate::recovery::classify::classify_with(&settings, "/nonexistent-home", &moved),
            Some(FailureClass::PathRelocated),
            "the tree moved away from every declared default"
        );
        let at_default = Probe {
            env: vec![(
                CONFIG_HOME_VAR.to_string(),
                wave_config_dir("/nonexistent-home", false),
            )],
            ..Probe::bare()
        };
        assert_eq!(
            crate::recovery::classify::classify_with(&settings, "/nonexistent-home", &at_default),
            None,
            "the default location is the default, not a relocation"
        );
    }

    /// The provider vocabulary reaches the record through recorded evidence
    /// only, exactly as the two-vocabulary rule requires: a relayed 401/403,
    /// 402, spend-limit 429 and 404 name the account or the endpoint, never a
    /// Wave crash.
    #[test]
    fn recorded_provider_statuses_land_in_the_right_buckets() {
        let adapter = wave("/nonexistent-home");
        let settings = adapter.artifacts[0].clone();

        let denied = Probe {
            recorded: Some(Recorded {
                status: 401,
                ..Recorded::default()
            }),
            ..Probe::bare()
        };
        assert_eq!(
            crate::recovery::classify::classify_with(&settings, "/nonexistent-home", &denied),
            Some(FailureClass::CredentialInvalid),
            "the recorded arm runs before any shape gate"
        );

        let spent = Probe {
            recorded: Some(Recorded {
                status: 402,
                ..Recorded::default()
            }),
            ..Probe::bare()
        };
        assert_eq!(
            crate::recovery::classify::classify_with(&settings, "/nonexistent-home", &spent),
            Some(FailureClass::ProviderQuotaExhausted),
            "402 is the provider's hard block, never a Wave condition"
        );

        // The spend-limit 429 is marked, not waited on.
        let spend_cap = Probe {
            recorded: Some(Recorded {
                status: 429,
                headers: vec![("x-should-retry".to_string(), "false".to_string())],
                ..Recorded::default()
            }),
            ..Probe::bare()
        };
        assert_eq!(
            crate::recovery::classify::classify_with(&settings, "/nonexistent-home", &spend_cap),
            Some(FailureClass::ProviderQuotaExhausted),
            "a throttle wears the 429's clothes; the marker tells them apart"
        );

        let dead = Probe {
            recorded: Some(Recorded {
                status: 404,
                ..Recorded::default()
            }),
            ..Probe::bare()
        };
        assert_eq!(
            crate::recovery::classify::classify_with(&settings, "/nonexistent-home", &dead),
            Some(FailureClass::ProviderEndpointDead),
            "the recorded-404 arm reaches the class the artifact arm cannot"
        );
    }

    /// Wave's *dedicated* documented parse failure — a trailing comma, because
    /// Wave reads JSON, not JSONC — is caught, not guessed at: the whole-check
    /// is a full parse. A file that stops mid-structure is the truncation that
    /// design §1 keeps as `PARTIAL-WRITE`, not corruption.
    #[test]
    fn a_trailing_comma_is_caught_and_a_truncated_tail_is_partial_write() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().to_string_lossy().into_owned();
        let config = wave_config_dir_here(&root);
        std::fs::create_dir_all(&config).unwrap();
        let settings = std::path::Path::new(&config).join("settings.json");

        std::fs::write(&settings, "{\"ai:preset\": \"ai@global\",}").unwrap();
        let adapter = wave(&root);
        assert_eq!(
            crate::recovery::classify::classify_with(&adapter.artifacts[0], &root, &Probe::bare(),),
            Some(FailureClass::ConfigCorrupt),
            "a trailing comma fails the parse and is reported"
        );

        std::fs::write(&settings, "{\"ai:preset\": \"ai@global\"").unwrap();
        assert_eq!(
            crate::recovery::classify::classify_with(&adapter.artifacts[0], &root, &Probe::bare(),),
            Some(FailureClass::PartialWrite),
            "a file that stops mid-structure is the writer's debris, not corruption"
        );
    }

    /// The evidence invariant, end to end (rule 52): a corrupt part is
    /// reported and never written. Wave keeps no backup of its own, so the
    /// runner's negative case refuses; the corrupt bytes are the evidence of
    /// the silent degradation and are preserved byte for byte.
    #[test]
    fn a_corrupt_part_is_reported_and_never_written() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().to_string_lossy().into_owned();
        let config = wave_config_dir_here(&root);
        std::fs::create_dir_all(&config).unwrap();
        let settings = std::path::Path::new(&config).join("settings.json");
        let corrupt = "{\"ai:preset\": \"ai@global\",,\"ai:model\": \"gpt-5\"}";
        std::fs::write(&settings, corrupt).unwrap();

        let adapter = wave(&root);
        let artifact = adapter.artifacts[0].clone();

        let logger = omega_logging::Logger::new(omega_logging::Level::Info, |_line: &str| {});
        let outcome = crate::recovery::runner::repair(
            &adapter,
            &artifact,
            false,
            crate::files::PASS_LOCK_WAIT,
            &logger,
        );

        assert_eq!(
            outcome.repaired, 0,
            "nothing is restored: Wave owns no backup"
        );
        assert!(outcome.failed.is_empty(), "and nothing fails");
        assert_eq!(outcome.findings.len(), 1, "one detection is reported");
        assert!(
            !outcome.findings[0].automatic,
            "and it is not an automatic act"
        );
        assert_eq!(
            outcome.findings[0].class,
            FailureClass::ConfigCorrupt,
            "the class the report names"
        );
        assert_eq!(
            std::fs::read_to_string(&settings).unwrap(),
            corrupt,
            "the corrupt bytes are the evidence and are preserved"
        );
    }

    /// Each refusal is pinned: the class is declared nowhere on the record,
    /// and the reason names the evidence gap rather than waving at it.
    #[test]
    fn classes_without_evidence_are_not_claimed() {
        let adapter = wave("/nonexistent-home");
        for (class, reason) in CLASSES_NOT_EXHIBITED {
            assert!(
                reason.len() > 40,
                "{class}: name the evidence gap, do not wave at it"
            );
            assert!(!adapter.self_heals.contains(class), "{class}");
            assert!(!adapter.fatal.contains(class), "{class}");
            assert!(!adapter.degrades_silently.contains(class), "{class}");
        }
    }

    /// The fourteen classes, each accounted for: declared on the record or
    /// named as a refusal. A class that is neither is the gap rule 51 exists
    /// to prevent, and a class in both lists is a contradiction.
    #[test]
    fn every_class_is_either_declared_or_named() {
        let fourteen = [
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::SchemaDrift,
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
            FailureClass::CredentialInvalid,
            FailureClass::StaleBackup,
            FailureClass::PluginMcpBroken,
            FailureClass::LockHeld,
            FailureClass::TrustApprovalLoss,
            FailureClass::ProviderEndpointDead,
            FailureClass::EnvConfigInvalid,
            FailureClass::ProviderQuotaExhausted,
            FailureClass::PathRelocated,
        ];
        let adapter = wave("/nonexistent-home");
        let declared: Vec<FailureClass> = adapter
            .self_heals
            .iter()
            .chain(adapter.degrades_silently.iter())
            .chain(adapter.fatal.iter())
            .copied()
            .collect();
        for class in fourteen {
            let named = CLASSES_NOT_EXHIBITED
                .iter()
                .any(|(other, _)| *other == class);
            assert!(
                declared.contains(&class) || named,
                "{class}: neither declared nor named as a refusal"
            );
            assert!(
                !(declared.contains(&class) && named),
                "{class}: declared and named at once is a contradiction"
            );
        }
    }

    /// Every declared class carries a route out with a destination named,
    /// which is rule 51: not a failure, but the way past it. Each route also
    /// states whether the tool wrote anything, in the vocabulary of the thing
    /// it would have written.
    #[test]
    fn every_declared_class_has_a_route_out() {
        let adapter = wave("/nonexistent-home");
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

    /// The two vocabularies never borrow each other's mechanism: the software
    /// routes name files, lines and the launcher; the provider routes name the
    /// account and the billing console; neither calls one the other's failure.
    #[test]
    fn operator_routes_keep_provider_and_software_remedies_apart() {
        let software = operator_action(FailureClass::ConfigCorrupt);
        assert!(software.contains("line and column"));
        assert!(software.contains("trailing comma"));
        assert!(!software.contains("billing"));
        assert!(!software.contains("subscription"));
        let provider = operator_action(FailureClass::ProviderQuotaExhausted);
        assert!(provider.contains("billing console"));
        assert!(provider.contains("spend limit"));
        assert!(!provider.contains("corrupt"));
        assert!(!provider.contains("parse"));
        assert!(!provider.contains("restart"));
        let credential = operator_action(FailureClass::CredentialInvalid);
        assert!(credential.contains("ai:apitoken"));
        assert!(credential.contains("account console"));
        assert!(!credential.contains("corrupt"));
        let relocated = operator_action(FailureClass::PathRelocated);
        assert!(relocated.contains("WAVETERM_CONFIG_HOME"));
        assert!(!relocated.contains("billing"));
    }
}
