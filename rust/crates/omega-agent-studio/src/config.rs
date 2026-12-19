//! The daemon's runtime configuration, ported from
//! `internal/autosvc/config.go`.
//!
//! The daemon has two configuration layers. `omega-settings` owns the file:
//! defaults, the JSON file, environment overrides, validation, live reload.
//! This module owns the *runtime view* the daemon works with: the settings
//! tree mapped onto flat fields, plus the provider accounts that were
//! resolved from the environment, the settings file's `providers.accounts`
//! map and the optional keys file.
//!
//! Precedence, lowest to highest: `omega-settings` defaults, the settings
//! file, the process environment. [`load_config`] then resolves the home
//! directory (a system unit has no `HOME`, and the passwd database is what
//! lets the daemon find its settings there) and rejects a relative home,
//! because every state path is derived from it.

use std::collections::BTreeMap;
use std::time::Duration;

use omega_settings::home;
use omega_settings::json::Json;
use omega_settings::settings::{Agents, Clients, Memory, Settings};

use crate::env::{
    default_lookup, discover_providers, legacy_key_file_providers, parse_env_assignments,
    read_file_quietly,
};
use crate::keyfile::read_key_file;
use crate::paths;

pub use crate::updatecmd::decode_signing_key;

/// One provider account, as the daemon uses it.
///
/// Go: `type Provider struct`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Provider {
    pub id: String,
    pub name: String,
    /// Inline API key (from the environment or a key file).
    pub key: String,
    /// Path of the legacy `*.env` key file, when the account came from one.
    pub key_file: String,
    /// `KeyVar` is the exported variable name that holds the key. For
    /// environment accounts it is the `<FAMILY>_AGENT_<N>` variable, which
    /// the pi writer keeps as a `$VAR` reference instead of embedding the
    /// secret.
    pub key_var: String,
    /// The family-level override of `providers.models` (empty = inherit the
    /// global setting).
    pub models_policy: String,
    /// The prefix every credential of this family must carry (`nvapi-` for
    /// NVIDIA, `thk_` for Token Harbor). Crush reads the environment variable
    /// itself, so the generated rc file uses it to refuse a key that belongs
    /// to a different family.
    pub key_prefix: String,
    pub base_url: String,
    /// The endpoint editors and pi should talk to directly. The daemon may
    /// use a tunnel for `BaseURL`, but a client config must point at the real
    /// provider unless the family itself is the endpoint.
    pub client_base_url: String,
    pub primary: String,
    pub small: String,
    /// `FreeOnly` keeps only free models from the provider's catalog: an
    /// entry is free when its id ends in `:free` or every pricing field is
    /// zero. Paid routes therefore never reach a Crush allowlist.
    pub free_only: bool,
    /// Emitted as `--default-max-tokens` for every chat model when positive;
    /// zero leaves the flag out (NVIDIA behaviour).
    pub default_max_tokens: i64,
    /// Emitted as `--reasoning-effort` for chat models without toggleable
    /// reasoning. Empty means "the historical default": `max` for a normal
    /// provider, and no flag at all for a `FreeOnly` provider so a model whose
    /// reasoning surface is unknown is never sent a value the gateway might
    /// reject.
    pub reasoning_effort: String,
    /// Reports the account plan/tier; empty means the family is free by
    /// definition (NVIDIA).
    pub tier_url: String,
    /// Marks free models with the `:free` suffix when the provider mixes free
    /// and paid ids (Token Harbor).
    ///
    /// **`Family.free_marker` has no field here, and that is the seam.** The
    /// settings tree carries a per-family `free_marker` string (`:free`,
    /// `-free`, `both`, or nothing) whose own doc comment says the consumer
    /// must read the row rather than a table in its source. The only consumer
    /// that builds or recognises a free id is the bridge's catalog, and
    /// `omega-bridge` deliberately imports no settings crate — so the settings
    /// row cannot reach it, and `omega-bridge/src/catalog.rs` keeps an interim
    /// `FREE_MARKERS` table as the source of truth instead. This struct does
    /// not carry the row either: `Provider` is the daemon's own view, and
    /// nothing on the daemon side spells a free id.
    ///
    /// So an operator who sets `providers.families.<n>.free_marker` changes how
    /// the bridge builds a free id not at all; the bridge's table is what
    /// decides. Closing the seam needs the bridge to be handed the row through a
    /// runtime struct (it takes no settings), and until then the table is the
    /// only answer.
    pub free_suffix: bool,
    /// Means the tier endpoint lists the free model ids the key may call right
    /// now (Token Harbor's allowance API).
    pub free_models_field: bool,
    /// Means the catalog carries per-model pricing.
    pub has_pricing: bool,
    /// The client API shape for this family (`chat` | `responses`).
    pub wire_api: String,
    /// The header the family's key is sent in, named by
    /// `providers.families.<n>.api_key_header` (`x-api-key` for an
    /// Anthropic-shaped gateway). Empty means the historical bearer default:
    /// `Authorization: Bearer <key>`, which is what every family got before
    /// the setting existed.
    pub api_key_header: String,
    /// Headers every request to this family carries beside the credential,
    /// from `providers.families.<n>.extra_headers` (the `anthropic-version`
    /// and friends an Anthropic-shaped gateway insists on). Empty means "no
    /// extra headers", the historical behaviour.
    pub extra_headers: BTreeMap<String, String>,
}

impl Provider {
    /// The family this account belongs to: the id lowercased with its
    /// trailing digits removed.
    ///
    /// Go: `strings.ToLower(strings.TrimSuffix(id, digitsOf(id)))`.
    pub fn family(&self) -> String {
        paths::family_of(&self.id)
    }

    /// Resolves the account's credential: the inline key first, then the key
    /// file the discovery fell back to.
    ///
    /// Go: `func loadProviderKey(provider Provider, logger *slog.Logger)
    /// (string, error)`. Key files name their variable after the account
    /// (`NVIDIA_NIM_API_KEY`, `NVIDIA_NIM_API_KEY_2`, ... and
    /// `TOKEN_HARBOR_API_KEY[_N]` for Token Harbor); the historical default
    /// `NVIDIA_NIM_API_KEY` keeps providers without an explicit `KeyVar`
    /// working.
    ///
    /// # Errors
    ///
    /// The Go message
    /// `"no API key configured for provider <id> (no env key, no key file)"`
    /// when neither source is available, or the read error prefixed with the
    /// provider id.
    pub fn load_key(&self, logger: &omega_logging::Logger) -> Result<String, String> {
        if !self.key.is_empty() {
            return Ok(self.key.clone());
        }
        if self.key_file.is_empty() {
            return Err(format!(
                "no API key configured for provider {} (no env key, no key file)",
                self.id
            ));
        }
        let mut var_name = self.key_var.clone();
        if var_name.is_empty() {
            var_name = "NVIDIA_NIM_API_KEY".to_string();
        }
        crate::keyfile::check_key_permissions(&self.key_file, logger);
        read_key_file(&self.key_file, &var_name)
            .map_err(|error| format!("provider {}: {}", self.id, error))
    }
}

/// The in-process model feed's configuration.
///
/// Go: `type ModelFeedConfig struct`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelFeedConfig {
    pub enabled: bool,
    pub port: i64,
    pub base_url: String,
    pub auth_token: String,
    pub read_timeout: Duration,
    pub write_timeout: Duration,
    pub cors_origins: Vec<String>,
    pub rate_limit_rps: i64,
    pub rate_limit_burst: i64,
    pub rate_limit_max_ips: i64,
}

/// The feed's key health pool configuration.
///
/// Go: `type KeyPoolConfig struct`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyPoolConfig {
    pub cooldown_duration: Duration,
    pub max_failures: i64,
}

/// Where the daemon logs, and at what level.
///
/// Go: `type LoggingConfig struct`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoggingConfig {
    pub level: String,
    /// `"stderr"`, `"stdout"`, or a file path.
    pub output: String,
}

/// One family's probe shape as the operator configures it: what this
/// family's liveness answer looks like, and what the daemon must conclude
/// from it.
///
/// A row is keyed by family prefix in [`ProbesShapesConfig`] — the id an
/// account spells minus its trailing digits (`qianfan` for `qianfan2`), so
/// the family is the key and the row does not repeat it. Each field mirrors
/// the [`FamilyProbe`](crate::service::probeshape::FamilyProbe) row of the same
/// name in `provider-probes.json`, which is where the shipped rows still
/// live.
///
/// A settings row replaces that family's row wholesale — the same
/// semantics the operator's own `provider-probes.json` has always had — so
/// a row that sets one flag and omits the note resets the note too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbeShapeRow {
    /// The route this family's liveness answer is read from. `None` (the key
    /// absent, or JSON null) keeps the daemon's own catalog route, which is
    /// what every family whose list lives on the default route carries; a
    /// route that is named must be a non-empty string.
    pub liveness_route: Option<String>,
    /// The family's liveness answer is a health answer that carries no model
    /// data, so neither a 200 nor a 404 on that route is evidence that the
    /// account serves anything.
    pub liveness_is_health_answer: bool,
    /// The gateway answers a rate limit before the credential check, so a
    /// 429 on the liveness route is a limit and a rate-limit body on a
    /// `401`/`403` is a limit too — never a verdict on the key.
    pub rate_limit_before_auth: bool,
    /// The JSON paths (dot-separated) that carry this family's context
    /// window inside each model-list entry, tried in order. An empty list
    /// keeps the shipped read policy; a row may also narrow it to the
    /// family's own spelling (rule 39: the endpoint shape is data).
    pub context_fields: Vec<String>,
    /// The documented route a window is fetched from when the model list
    /// does not carry one. `None` keeps "the list is all there is"; a route
    /// that is named must be a non-empty string, and `{id}` marks a
    /// per-model fetch while a route without one is an account-level answer.
    pub context_route: Option<String>,
    /// Where in the secondary answer the window lives, as a dot-separated
    /// path from the answer root. Required when [`Self::context_route`]
    /// names a route.
    pub context_path: Option<String>,
    /// The consequence the operator reads in the log line, and the evidence
    /// behind it.
    pub note: String,
}

/// The per-family probe shapes as the operator configures them: the rows of
/// [`probeshape`](crate::service::probeshape) as settings, keyed by family prefix.
///
/// Go has no counterpart — this is the Rust port's answer to the docs wave
/// (AGENTS.md rules 8, 38 and 39: a provider family is a settings entry, a
/// capability is probed rather than hardcoded, and nothing here carries a
/// literal provider value). What the section adds to the embedded data file
/// is the operator's `config set` path: a row can be written from the tool
/// and the daemon's own validation sees it, instead of only the file beside
/// the allowlists the daemon writes.
///
/// The section starts empty: the shipped rows in `provider-probes.json`
/// remain the floor, so a fresh configuration loads them exactly as before
/// and a family with no row is classified by status alone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProbesShapesConfig {
    rows: BTreeMap<String, ProbeShapeRow>,
}

impl ProbesShapesConfig {
    /// Decodes the `probes` section of a settings document.
    ///
    /// This is the document the settings loader hands the daemon once
    /// `omega-settings` declares the key (a map of family prefix to row),
    /// and it reads it the way the loader's own decoder does: a key the
    /// section does not declare is refused, a value that does not fit its
    /// field is refused, and every message names the settings path —
    /// `Settings.probes.qianfan.liveness_is_health_answer` — so what an
    /// operator reads here is what the loader will print. A document with
    /// no `probes` key decodes to a section with no rows, which is what
    /// every settings file written before the key existed carries.
    ///
    /// # Errors
    ///
    /// The parse error, or the first field that does not fit, naming the
    /// settings path of the row and the field.
    pub fn from_document(document: &str) -> Result<Self, String> {
        let text = omega_settings::json::parse(document.as_bytes())
            .map_err(|error| format!("settings: {error}"))?;
        let Some(probes) = text.get("probes") else {
            return Ok(Self::default());
        };
        let Some(rows) = probes.as_object() else {
            return Err(format!(
                "cannot unmarshal {} into Settings.probes of type map[string]settings.ProbeShape",
                json_kind(probes)
            ));
        };
        let mut section = Self::default();
        for (family, row) in rows {
            let path = format!("Settings.probes.{family}");
            let mut shape = ProbeShapeRow::default();
            if let Some(fields) = row.as_object() {
                for (key, value) in fields {
                    match key.as_str() {
                        "liveness_route" => {
                            shape.liveness_route = row_string(value, &path, key)?;
                        }
                        "liveness_is_health_answer" => {
                            shape.liveness_is_health_answer = row_bool(value, &path, key)?;
                        }
                        "rate_limit_before_auth" => {
                            shape.rate_limit_before_auth = row_bool(value, &path, key)?;
                        }
                        "context_fields" => {
                            shape.context_fields = row_string_list(value, &path, key)?;
                        }
                        "context_route" => {
                            shape.context_route = row_string(value, &path, key)?;
                        }
                        "context_path" => {
                            shape.context_path = row_string(value, &path, key)?;
                        }
                        "note" => {
                            shape.note = row_string(value, &path, key)?.unwrap_or_default();
                        }
                        other => {
                            return Err(format!("unknown field \"{other}\" in {path}"));
                        }
                    }
                }
            } else if !matches!(row, Json::Null) {
                return Err(format!(
                    "cannot unmarshal {} into {path} of type settings.ProbeShape",
                    json_kind(row)
                ));
            }
            section.rows.insert(family.clone(), shape);
        }
        Ok(section)
    }

    /// The rows as the operator wrote them, keyed by family prefix.
    ///
    /// This is the seam the probe engine merges through
    /// ([`ProbeShapes::override_with_settings`](crate::service::probeshape::ProbeShapes::override_with_settings)):
    /// the key is the family, whatever spelling it carries, and the row is
    /// that family's whole statement.
    pub fn settings_rows(&self) -> impl Iterator<Item = (&String, &ProbeShapeRow)> {
        self.rows.iter()
    }

    /// The row governing `family`, when the section has one. Any spelling
    /// resolves to the same key, because [`paths::family_of`] normalises it
    /// (`QIANFAN2` and `qianfan` reach the same row).
    pub fn row(&self, family: &str) -> Option<&ProbeShapeRow> {
        self.rows.get(&paths::family_of(family))
    }

    /// Reports whether the operator configured any row at all, which is what
    /// the startup log line can carry.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// How many families the operator configured, for the startup log line.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Checks the section against the families the shipped data knows.
    ///
    /// The flags are booleans and the note is a string by construction, so a
    /// malformed value is refused by the decoder that fills the section
    /// naming the field; what can only be a semantic mistake is checked
    /// here:
    ///
    /// * a row for a family no shipped row covers is refused naming the
    ///   accepted set, because a row that silently matches no account reads
    ///   as live data to the operator while the daemon trusts a 200 again,
    ///   and
    /// * a route that is named but empty is refused, because an absent
    ///   route already means "the daemon's own catalog route".
    ///
    /// A family that opts in for the first time still adds its row to
    /// `<config dir>/provider-probes.json`, which the daemon reads beside
    /// the allowlists it writes; the accepted set is the shipped families
    /// an operator row can override.
    ///
    /// # Errors
    ///
    /// The first problem found, naming the family and the field.
    pub fn validate(&self) -> Result<(), String> {
        let accepted = crate::service::probeshape::ProbeShapes::shipped().families();
        for (key, row) in &self.rows {
            let family = paths::family_of(key);
            if !accepted.contains(&family) {
                return Err(format!(
                    "unknown probe shape family {:?}; the accepted families are {}",
                    key,
                    accepted.join(", ")
                ));
            }
            if let Some(route) = &row.liveness_route
                && route.trim().is_empty()
            {
                return Err(format!(
                    "probe shape {key}: liveness_route must be a non-empty string"
                ));
            }
            if let Some(route) = &row.context_route
                && route.trim().is_empty()
            {
                return Err(format!(
                    "probe shape {key}: context_route must be a non-empty string"
                ));
            }
            if let Some(path) = &row.context_path
                && path.trim().is_empty()
            {
                return Err(format!(
                    "probe shape {key}: context_path must be a non-empty string"
                ));
            }
        }
        Ok(())
    }
}

/// The JSON kind of a value, the word the settings decoder's messages use
/// for what a value is.
fn json_kind(value: &Json) -> &'static str {
    match value {
        Json::Null => "null",
        Json::Bool(_) => "bool",
        Json::Number(_) => "number",
        Json::String(_) => "string",
        Json::Array(_) => "array",
        Json::Object(_) => "object",
    }
}

/// Reads one string field of a probe-shape row. A JSON null leaves the
/// field at the value the row already carries, the way the settings
/// decoder's own setters do, and any other type is refused naming the
/// settings path and the field.
fn row_string(value: &Json, path: &str, key: &str) -> Result<Option<String>, String> {
    match value {
        Json::Null => Ok(None),
        Json::String(text) => Ok(Some(text.clone())),
        other => Err(format!(
            "cannot unmarshal {} into {path}.{key} of type string",
            json_kind(other)
        )),
    }
}

/// Reads one flag of a probe-shape row: a boolean, a null that keeps the
/// row's own value, and every other type refused naming the settings path
/// and the field.
fn row_bool(value: &Json, path: &str, key: &str) -> Result<bool, String> {
    match value {
        Json::Null => Ok(false),
        Json::Bool(flag) => Ok(*flag),
        other => Err(format!(
            "cannot unmarshal {} into {path}.{key} of type bool",
            json_kind(other)
        )),
    }
}

/// Reads one string list of a probe-shape row: an array of strings, a null
/// that keeps the row's own value (the empty list — the shipped read policy),
/// and every other type refused naming the settings path and the field.
fn row_string_list(value: &Json, path: &str, key: &str) -> Result<Vec<String>, String> {
    match value {
        Json::Null => Ok(Vec::new()),
        Json::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    Json::String(text) => out.push(text.clone()),
                    other => {
                        return Err(format!(
                            "cannot unmarshal {} into an entry of {path}.{key} of type []string",
                            json_kind(other)
                        ));
                    }
                }
            }
            Ok(out)
        }
        other => Err(format!(
            "cannot unmarshal {} into {path}.{key} of type []string",
            json_kind(other)
        )),
    }
}

/// The daemon's whole runtime configuration.
///
/// Go: `type Config struct` — the 60-field runtime view the daemon, the
/// writers and the bridge all read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    pub base_url: String,
    pub interval: Duration,
    pub model_list_refresh_interval: Duration,
    pub probe_timeout: Duration,
    pub provider_timeout: Duration,
    pub full_rerun_interval: Duration,
    pub models_timeout: Duration,
    pub media_probe_timeout: Duration,
    pub concurrency: i64,
    pub max_probe_concurrency: i64,
    pub healthy_recheck_interval: Duration,
    pub media_recheck_interval: Duration,
    pub overload_cooldown: Duration,
    /// `ProbingEnabled` controls whether the daemon talks to the provider
    /// endpoints at all. When it is off the daemon only maintains the session
    /// media fix, so it cannot interfere with how Crush connects to a provider
    /// or rewrite the model allowlists Crush reads.
    pub probing_enabled: bool,
    pub config_dir: String,
    pub state_dir: String,
    pub provider_dir: String,
    pub lock_file: String,
    pub status_file: String,
    /// The goose custom-provider directory from the legacy
    /// `settings.auto_services.goose.config_dir` key.
    ///
    /// **This is a mirror, not the setting the writers read.** The goose
    /// writers take their directory from [`Config::clients`] (`clients.goose`),
    /// which is the key `config show` documents and the one the shipped
    /// defaults fill in. This field existed as a second copy of the same path
    /// that nothing read, so an operator who set it saw `config show` echo the
    /// new value and the writer keep using the old directory.
    ///
    /// [`config_from_settings`] now resolves it as the fallback for
    /// `clients.goose.dir`: when the canonical key is empty and this one is
    /// not, this one wins. An install that never blanks `clients.goose.dir` —
    /// which the defaults always fill — is served by exactly the directory it
    /// was served by before.
    pub goose_config_dir: String,
    /// The goose provider name from the legacy
    /// `settings.auto_services.goose.provider_name` key.
    ///
    /// **Unread, and deliberately so.** The goose writers name the provider
    /// after the account (`clients.rs`, `write_goose_active`: the `config.yaml`
    /// `providers.` key and the `active_provider` it selects are per-account),
    /// so there is no single daemon-wide name for this field to carry. The
    /// Go tree carried `GooseProviderName` for the same shape of reason and
    /// read it nowhere either. Setting it changes nothing; the per-account
    /// name is what goose uses.
    pub goose_provider_name: String,
    pub zed_enabled: bool,
    /// Selects bridge (the default) or direct routing for Zed.
    pub zed_rotation: String,
    pub zed_settings_path: String,
    /// How often the running daemon re-reads the settings file. Zero disables
    /// live reload.
    pub reload_interval: Duration,
    /// The file the live settings came from.
    pub settings_path: String,
    /// The home directory the configuration was loaded with. The client
    /// writers resolve the installations they configure from this, so a
    /// process whose `HOME` later changes under a test (or under the
    /// operator's shell) still writes the directory the config was built
    /// against, never whichever directory the process happens to land in.
    pub home: String,
    /// `"free_only"` (default) or `"all"`: whether paid models may be
    /// registered when an account is on a paid plan.
    pub models_policy: String,
    /// How often account plans are refreshed.
    pub tier_recheck_interval: Duration,
    /// Live limit tracking (`settings.limits`).
    pub limits_enabled: bool,
    pub limit_monitor_interval: Duration,
    pub limit_model_cooldown: Duration,
    pub limit_account_cooldown: Duration,
    pub honor_retry_after: bool,
    pub drop_limited_models: bool,
    /// Bridge (in-process OpenAI/Gemini-compatible provider bridge + MCP).
    pub bridge_enabled: bool,
    pub bridge_bind: String,
    pub bridge_port: i64,
    pub bridge_token: String,
    pub bridge_allow_anonymous: bool,
    /// The bridge's account-rotation policy (`settings.bridge.rotation`).
    ///
    /// **Unread by the port's bridge, by design.** The Go bridge took a
    /// `Rotation` string and switched on it; the Rust bridge rotates
    /// structurally — least-used account per family — and carries no mode
    /// switch, so there is nothing here to turn. `omega-bridge` deliberately
    /// imports no settings crate, which is why the value stops at this struct
    /// instead of reaching the router: the seam is this field, and the operator
    /// who sets it is choosing between behaviours the port does not offer.
    /// Setting it changes nothing.
    pub bridge_rotation: String,
    pub bridge_cooldown: Duration,
    /// The bridge's runtime tunables (`settings.bridge`): the values the
    /// bridge reads in place of the constants it was compiled with. They sit
    /// beside `bridge_cooldown` because they answer the same question — how
    /// the bridge behaves at runtime — and they are the operator's to set.
    /// An unset file leaves each one where the bridge has always been,
    /// because the settings defaults carry exactly those numbers.
    pub bridge_call_timeout: Duration,
    /// How long one attempt may take to receive response headers, bounded
    /// separately from the whole-call budget so one hung account cannot consume
    /// the request.
    pub bridge_header_timeout: Duration,
    pub bridge_warmup_budget: Duration,
    pub bridge_overload_bench: Duration,
    pub bridge_accept_poll: Duration,
    pub bridge_max_connections: i64,
    pub bridge_read_timeout: Duration,
    pub bridge_write_timeout: Duration,
    pub bridge_roster_ttl: Duration,
    pub bridge_models_timeout: Duration,
    /// The rate-limit queue's four knobs, each threaded straight through from
    /// `settings.bridge`: the gate a throttle stands down for when the
    /// provider states no wait (the operator's sub-five-second measurement),
    /// the deadline a request may be held for, the bound on how many requests
    /// may wait at once, and the bound on the re-offers one request may spend.
    pub bridge_throttle_gate: Duration,
    pub bridge_limit_queue: Duration,
    pub bridge_limit_queue_capacity: i64,
    pub bridge_limit_queue_retries: i64,
    /// The model policy the bridge registers under
    /// (`settings.bridge.models`, resolved through
    /// [`omega_settings::settings::Bridge::model_policy_effective`] so
    /// `"inherit"` already fell back to `providers.models`).
    ///
    /// **Now read by the bridge.** `omega-bridge`'s `Config::models_policy`
    /// carries this value into the catalog fold, where `tier_eligible`
    /// applies it per entry — the NAMED GAP that assumed `"all"` at the fold
    /// is closed, so an operator who set `free_only` now gets a free-only
    /// bridge catalog instead of a paid one they never asked for.
    pub bridge_models_policy: String,
    /// The MCP context-management policy.
    pub memory: Memory,
    /// The per-client writer targets.
    pub clients: Clients,
    /// Selects the account and model the downstream coding agents default to
    /// (`settings.agents`).
    pub agents: Agents,
    /// Self-update policy (`internal/updater`).
    pub update_enabled: bool,
    pub update_manifest_url: String,
    pub update_check_interval: Duration,
    pub update_auto_apply: bool,
    pub update_allow_prerelease: bool,
    pub update_require_checksum: bool,
    /// The pinned release signing key (base64). Empty means the checksum is
    /// the only verification available.
    pub update_public_key: Vec<u8>,
    pub providers: Vec<Provider>,
    /// Provider-discovery problems (a broken or duplicate key, a malformed
    /// legacy key file). They are logged and surfaced in the status file
    /// instead of failing the whole run.
    pub warnings: Vec<String>,
    pub model_feed: ModelFeedConfig,
    pub key_pool: KeyPoolConfig,
    pub logging: LoggingConfig,
    pub media_fix: crate::mediafix::MediaFixConfig,
    /// The global MCP switch (`settings.mcp.enabled`).
    pub mcp_enabled: bool,
    /// Scopes which models the MCP surfaces expose (empty = all).
    ///
    /// Live: the daemon's MCP surface reads this (`bridgemcp.rs`, which builds
    /// its model scope from it), and an empty list is the documented
    /// "serve everything".
    pub mcp_models: Vec<String>,
    /// Bounds every MCP tool result in characters
    /// (`settings.mcp.tool_output_cap`).
    ///
    /// **Live for the standalone server, unread on the daemon path.**
    /// `omega-cmd-media-mcp` builds its `McpServer` from this field, so the
    /// knob caps tool output there. The daemon's own MCP surface
    /// (`bridgemcp.rs`) takes its cap from the memory policy instead —
    /// `memory.compaction.tool_output_cap_bytes` — because a tool result that
    /// is about to enter a session is bounded by the compaction budget rather
    /// than by a transport limit. `omega-bridge` deliberately imports no
    /// settings crate, so the daemon cannot pass this field to it without
    /// first giving the bridge a runtime struct to carry it in; until then,
    /// an operator who sets `mcp.tool_output_cap` and runs the bridge's `mcp`
    /// command sees the memory policy's number, not this one.
    pub mcp_tool_output_cap: i64,
    /// The per-family probe shapes the operator configured
    /// (`settings.probes`), keyed by family prefix. Empty until the settings
    /// file carries a row, and the shipped rows in `provider-probes.json`
    /// stay the floor the probe engine reads.
    pub probe_shapes: ProbesShapesConfig,
}
impl Config {
    /// Loads the runtime configuration from the settings system: defaults,
    /// then the settings file, then environment overrides.
    ///
    /// Go: `func DefaultConfig() (Config, error)`.
    ///
    /// # Errors
    ///
    /// The error of resolving the home directory or loading the settings.
    pub fn load() -> Result<Self, String> {
        let lookup = default_lookup();
        load_config(&*lookup)
    }

    /// Checks the configuration for required values.
    ///
    /// Go: `func (c *Config) Validate() error`. Note that clamps are applied
    /// while validating, exactly like Go: a fast refresh slower than the full
    /// cycle is pulled back to the cycle's own interval.
    ///
    /// # Errors
    ///
    /// The first problem found, with Go's message text. The order of the
    /// checks is the order of the Go function, so the reported problem is the
    /// same one an operator would see on the Go daemon.
    pub fn validate(&mut self) -> Result<(), String> {
        if self.base_url.is_empty() {
            return Err("base URL is required".to_string());
        }
        if !is_secure_base_url(&self.base_url) {
            return Err(
                "base URL must use https:// (http:// allowed only for localhost)".to_string(),
            );
        }
        if self.interval.is_zero() {
            return Err("interval must be positive".to_string());
        }
        if self.model_list_refresh_interval.is_zero() {
            return Err("model list refresh interval must be positive".to_string());
        }
        if self.model_list_refresh_interval > self.interval {
            // Fast refresh must not be slower than the full cycle.
            self.model_list_refresh_interval = self.interval;
        }
        if self.probe_timeout.is_zero() {
            return Err("probe timeout must be positive".to_string());
        }
        if !(1..=64).contains(&self.concurrency) {
            return Err("concurrency must be between 1 and 64".to_string());
        }
        if !(1..=64).contains(&self.max_probe_concurrency) {
            return Err("max probe concurrency must be between 1 and 64".to_string());
        }
        if self.healthy_recheck_interval.is_zero() {
            return Err("healthy recheck interval must be positive".to_string());
        }
        if self.media_recheck_interval.is_zero() {
            return Err("media recheck interval must be positive".to_string());
        }
        // Go: `if c.OverloadCooldown < 0`. A std::time::Duration is unsigned,
        // so a negative setting is already clamped to zero by `duration()`
        // and the Go error branch cannot be reached here.
        if self.config_dir.is_empty() {
            return Err("config directory is required".to_string());
        }
        if self.state_dir.is_empty() {
            return Err("state directory is required".to_string());
        }

        // Every provider must point at an endpoint that is safe to send a
        // credential to, and probing needs at least one usable account. A
        // media-fix-only daemon (probing disabled) may run without any key.
        for provider in &self.providers {
            if !provider.base_url.is_empty() && !is_secure_base_url(&provider.base_url) {
                return Err(format!(
                    "provider {}: base URL must use https:// (http:// allowed only for localhost)",
                    provider.id
                ));
            }
        }
        if self.probing_enabled && self.providers.is_empty() {
            return Err("no provider credentials found; export NVIDIA_AGENT_1 / TOKENHARBOR_AGENT_1 (or set providers.keys_file in the settings file)".to_string());
        }

        // The per-family probe shapes the operator configured. They are
        // checked here rather than only where the engine reads them, so a
        // typo in a settings row is refused by `config validate` and by
        // every daemon start instead of quietly running rows the operator
        // believes are live.
        self.probe_shapes.validate()?;

        if self.model_feed.enabled {
            if self.model_feed.auth_token.is_empty() {
                return Err(
                    "feed auth token is required when the model feed is enabled".to_string()
                );
            }
            if !(1..=65535).contains(&self.model_feed.port) {
                return Err("model feed port must be between 1 and 65535".to_string());
            }
            if self.model_feed.read_timeout.is_zero() {
                return Err("model feed read timeout must be positive".to_string());
            }
            if self.model_feed.write_timeout.is_zero() {
                return Err("model feed write timeout must be positive".to_string());
            }
        }
        Ok(())
    }

    /// Reports whether live limit tracking should run.
    ///
    /// Go: `func limitsEnabled(cfg Config) bool`.
    pub fn limits_enabled(&self) -> bool {
        self.limits_enabled && !self.limit_monitor_interval.is_zero()
    }

    /// The limit monitor interval with a sane fallback.
    ///
    /// Go: `func limitIntervalOr(cfg Config) time.Duration`.
    pub fn limit_interval_or(&self) -> Duration {
        if !self.limit_monitor_interval.is_zero() {
            return self.limit_monitor_interval;
        }
        Duration::from_secs(300)
    }

    /// Reports whether the daemon should poll the release manifest.
    ///
    /// Go: `func updatesEnabled(cfg Config) bool`.
    pub fn updates_enabled(&self) -> bool {
        self.update_enabled
            && !self.update_manifest_url.trim().is_empty()
            && !self.update_check_interval.is_zero()
    }

    /// The update interval with a sane fallback.
    ///
    /// Go: `func updateIntervalOr(cfg Config, fallback time.Duration)
    /// time.Duration`.
    pub fn update_interval_or(&self, fallback: Duration) -> Duration {
        if !self.update_check_interval.is_zero() {
            return self.update_check_interval;
        }
        fallback
    }

    /// Identifies the set of configured accounts, so the daemon can tell when
    /// a settings reload added or removed one. Every client's config is then
    /// rewritten: an account that appeared after startup must reach all the
    /// software configs, not only the ones that happen to be written later.
    ///
    /// Go: `func providerSignature(cfg Config) string`.
    pub fn provider_signature(&self) -> String {
        let mut ids: Vec<String> = Vec::with_capacity(self.providers.len());
        for provider in &self.providers {
            let policy = format!(
                "{}|{}|{}|{}|{}|{}",
                provider.models_policy,
                provider.free_only,
                provider.default_max_tokens,
                provider.reasoning_effort,
                provider.wire_api,
                provider.tier_url
            );
            ids.push(format!(
                "{}|{}|{}|{}",
                provider.id, provider.key_var, provider.base_url, policy
            ));
        }
        ids.sort();
        ids.join(",")
    }
}

/// Reports whether a base URL is safe to send an API key to: https anywhere,
/// http only for loopback (local dev).
///
/// Go: `func isSecureBaseURL(raw string) bool`.
pub fn is_secure_base_url(raw: &str) -> bool {
    if raw.starts_with("https://") {
        return true;
    }
    for prefix in ["http://localhost", "http://127.0.0.1", "http://[::1]"] {
        if raw.starts_with(prefix) {
            return true;
        }
    }
    false
}

/// Builds the runtime configuration from the settings system: defaults, then
/// the settings file, then environment overrides.
///
/// Go: `func loadConfig(lookup func(string) string) (Config, error)`.
///
/// A system unit starts with no `HOME`, and Go's `os.UserHomeDir` only reads
/// `HOME` back, so the passwd database is what lets the daemon find its
/// settings under a bare environment.
///
/// # Errors
///
/// The home-resolution error, the `"HOME must be an absolute path, got %q"`
/// error for a relative home, or the settings load error.
/// Mints and pins the bridge token when the bridge is enabled and no token is
/// set (AGENTS.md rule 55).
///
/// The command layer calls this before [`Config::load`] for the commands that
/// serve the bridge or write client configs, so the token exists by the time
/// the config (and the bridge runtime built from it) is read. It is a no-op
/// when the bridge is disabled, anonymous access is allowed, or a token is
/// already set in the file or by the environment.
pub fn ensure_bridge_token() -> Result<(), String> {
    let lookup = default_lookup();
    omega_settings::ensure_bridge_token(&*lookup)
}

pub fn load_config(lookup: &dyn Fn(&str) -> String) -> Result<Config, String> {
    let home = home::resolve_home(lookup)?;
    if !paths::is_abs(&home) {
        return Err(format!("HOME must be an absolute path, got {:?}", home));
    }
    let path = omega_settings::settings_path(lookup);
    let loaded = omega_settings::load(&path, lookup)?;
    Ok(config_from_settings(loaded, lookup, &path))
}

/// Maps the shared settings tree onto the daemon runtime view and resolves
/// the provider accounts.
///
/// Go: `func configFromSettings(s settings.Settings, lookup func(string)
/// string, path string) Config`.
pub fn config_from_settings(
    settings: Settings,
    lookup: &dyn Fn(&str) -> String,
    path: &str,
) -> Config {
    let keys_file_env = parse_env_assignments(&read_file_quietly(&settings.providers.keys_file));
    let agent_lookup = |name: &str| -> String {
        let value = lookup(name).trim().to_string();
        if !value.is_empty() {
            return value;
        }
        if !crate::env::is_agent_credential_var(name) {
            return String::new();
        }
        let value = settings
            .providers
            .accounts
            .get(name)
            .map(|value| value.trim().to_string())
            .unwrap_or_default();
        if !value.is_empty() {
            return value;
        }
        keys_file_env.get(name).cloned().unwrap_or_default()
    };

    let (providers, warnings) = discover_providers(
        &agent_lookup,
        &settings.providers.families,
        settings.providers.max_accounts,
        &settings.auto_services.base_url,
    );
    let (legacy, legacy_warnings) = legacy_key_file_providers(
        &settings.auto_services.config_dir,
        &settings.providers.families,
        &providers,
        &settings.auto_services.base_url,
    );

    let feed_port = settings.feed.port;
    let mut feed_base_url = settings.feed.base_url.trim().to_string();
    if feed_base_url.is_empty() {
        feed_base_url = format!("http://localhost:{}", feed_port);
    }

    let mut cfg = Config {
        provider_dir: String::new(),
        lock_file: String::new(),
        status_file: String::new(),
        base_url: settings.auto_services.base_url.clone(),
        interval: duration(&settings.auto_services.interval),
        model_list_refresh_interval: duration(&settings.auto_services.model_list_refresh_interval),
        probe_timeout: duration(&settings.auto_services.probe_timeout),
        provider_timeout: duration(&settings.auto_services.provider_timeout),
        full_rerun_interval: duration(&settings.auto_services.full_rerun_interval),
        models_timeout: duration(&settings.auto_services.models_timeout),
        media_probe_timeout: duration(&settings.auto_services.media_probe_timeout),
        concurrency: settings.auto_services.concurrency,
        max_probe_concurrency: settings.auto_services.max_probe_concurrency,
        healthy_recheck_interval: duration(&settings.auto_services.healthy_recheck_interval),
        media_recheck_interval: duration(&settings.auto_services.media_recheck_interval),
        overload_cooldown: duration(&settings.auto_services.overload_cooldown),
        probing_enabled: settings.auto_services.probing_enabled,
        config_dir: paths::clean(&settings.auto_services.config_dir),
        state_dir: paths::clean(&settings.auto_services.state_dir),
        goose_config_dir: settings.auto_services.goose.config_dir.clone(),
        goose_provider_name: settings.auto_services.goose.provider_name.clone(),
        zed_enabled: settings.auto_services.zed.enabled,
        zed_settings_path: paths::clean(&settings.auto_services.zed.path),
        zed_rotation: settings.auto_services.zed.rotation.clone(),
        reload_interval: duration(&settings.auto_services.reload_interval),
        settings_path: path.to_string(),
        home: home::resolve_home(lookup).unwrap_or_default(),
        models_policy: settings.providers.models.clone(),
        tier_recheck_interval: duration(&settings.providers.tier_recheck_interval),
        limits_enabled: settings.limits.enabled,
        limit_monitor_interval: duration(&settings.limits.monitor_interval),
        limit_model_cooldown: duration(&settings.limits.model_cooldown),
        limit_account_cooldown: duration(&settings.limits.account_cooldown),
        honor_retry_after: settings.limits.honor_retry_after,
        drop_limited_models: settings.limits.drop_limited_models,
        bridge_enabled: settings.bridge.enabled,
        bridge_bind: settings.bridge.bind.clone(),
        bridge_port: settings.bridge.port,
        bridge_token: settings.bridge.auth_token.clone(),
        bridge_allow_anonymous: settings.bridge.allow_anonymous,
        bridge_rotation: settings.bridge.rotation.clone(),
        bridge_cooldown: duration(&settings.bridge.cooldown),
        bridge_call_timeout: duration(&settings.bridge.call_timeout),
        bridge_header_timeout: duration(&settings.bridge.header_timeout),
        bridge_warmup_budget: duration(&settings.bridge.warmup_budget),
        bridge_overload_bench: duration(&settings.bridge.overload_bench),
        bridge_accept_poll: duration(&settings.bridge.accept_poll),
        bridge_max_connections: settings.bridge.max_connections,
        bridge_read_timeout: duration(&settings.bridge.read_timeout),
        bridge_write_timeout: duration(&settings.bridge.write_timeout),
        bridge_roster_ttl: duration(&settings.bridge.roster_ttl),
        bridge_models_timeout: duration(&settings.bridge.models_timeout),
        bridge_throttle_gate: duration(&settings.bridge.throttle_gate),
        bridge_limit_queue: duration(&settings.bridge.limit_queue),
        bridge_limit_queue_capacity: settings.bridge.limit_queue_capacity,
        bridge_limit_queue_retries: settings.bridge.limit_queue_retries,
        bridge_models_policy: settings
            .bridge
            .model_policy_effective(&settings.providers.models),
        memory: settings.memory.clone(),
        clients: clients_with_goose_fallback(
            settings.clients.clone(),
            &settings.auto_services.goose,
        ),
        agents: settings.agents.clone(),
        update_enabled: settings.update.enabled,
        update_manifest_url: settings.update.manifest_url.clone(),
        update_check_interval: duration(&settings.update.check_interval),
        update_auto_apply: settings.update.auto_apply,
        update_allow_prerelease: settings.update.allow_prerelease,
        update_require_checksum: settings.update.require_checksum,
        update_public_key: decode_signing_key(&settings.update.public_key),
        providers: [providers, legacy].concat(),
        warnings: [warnings, legacy_warnings].concat(),
        model_feed: ModelFeedConfig {
            enabled: settings.feed.enabled,
            port: feed_port,
            base_url: feed_base_url,
            auth_token: settings.feed.auth_token.clone(),
            read_timeout: duration(&settings.feed.read_timeout),
            write_timeout: duration(&settings.feed.write_timeout),
            cors_origins: settings.feed.cors_origins.clone(),
            rate_limit_rps: settings.feed.rate_limit_rps,
            rate_limit_burst: settings.feed.rate_burst,
            rate_limit_max_ips: settings.feed.max_ips,
        },
        key_pool: KeyPoolConfig {
            cooldown_duration: duration(&settings.feed.key_pool.cooldown),
            max_failures: settings.feed.key_pool.max_failures,
        },
        logging: LoggingConfig {
            level: settings.logging.level.clone(),
            output: settings.logging.output.clone(),
        },
        mcp_tool_output_cap: settings.mcp.tool_output_cap,
        mcp_enabled: settings.mcp.enabled,
        mcp_models: settings.mcp.models.clone(),
        media_fix: crate::mediafix::media_fix_from_settings(&settings.media_fix),
        // The operator's probe-shape rows, mapped from the settings tree.
        // This is where `omega-settings` hands the section over once it
        // declares the `probes` key: `settings.probes` is a map of family
        // prefix to row carrying the same keys [`ProbeShapeRow`] does,
        // so the mapping is 1:1 (a route spelled as a string maps to its
        // `Some`, an absent one to `None`). Until the key exists the loader
        // refuses a file that names it, so the section stays empty and the
        // shipped data file is the floor.
        probe_shapes: ProbesShapesConfig::default(),
    };
    cfg.provider_dir = paths::join(&[&cfg.state_dir, "providers"]);
    cfg.lock_file = paths::join(&[&cfg.state_dir, "lock"]);
    cfg.status_file = paths::join(&[&cfg.state_dir, "status.json"]);
    apply_agent_defaults(&mut cfg);
    cfg
}

/// Converts a settings `Duration` (nanoseconds) into a `std` duration.
///
/// Go: the implicit `time.Duration(...)` conversion on every assignment.
fn duration(value: &omega_settings::Duration) -> Duration {
    let nanos = value.nanos();
    if nanos <= 0 {
        return Duration::ZERO;
    }
    Duration::from_nanos(nanos as u64)
}

/// Makes the configured default account's primary model the one every client
/// picks. It only rewrites the in-memory provider so the Crush allowlist
/// (model large), zed and the Codex model selection agree; a model that is
/// not in the account's allowlist is ignored at write time.
///
/// Go: `func applyAgentDefaults(cfg *Config)`.
fn apply_agent_defaults(cfg: &mut Config) {
    let account = cfg.agents.default_account.trim().to_string();
    let model = cfg.agents.default_model.trim().to_string();
    if account.is_empty() || model.is_empty() {
        return;
    }
    for provider in &mut cfg.providers {
        if provider.id == account {
            provider.primary = model.clone();
        }
    }
}

/// Fills an empty `clients.goose.dir` from the legacy
/// `auto_services.goose.config_dir` mirror.
///
/// The goose writers read `clients.goose.dir` and nothing else, so a settings
/// file that named only the legacy key left the writer on the shipped default
/// while `config show` printed the operator's own path. The mirror is resolved
/// here — the one place both keys are in scope — so it becomes the directory
/// the writer uses.
///
/// The defaults always fill `clients.goose.dir` (from
/// `omega_settings::paths::goose_providers_dir`, which also honours
/// `GOOSE_CONFIG_ROOT` and the Windows app-data location), so this fallback
/// never fires on a default install and the resolved configuration is
/// byte-for-byte what it was before.
fn clients_with_goose_fallback(
    mut clients: Clients,
    goose: &omega_settings::settings::Goose,
) -> Clients {
    if clients.goose.dir.trim().is_empty() && !goose.config_dir.trim().is_empty() {
        clients.goose.dir = goose.config_dir.trim().to_string();
    }
    clients
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup_from<'a>(values: &'a [(&str, &str)]) -> impl Fn(&str) -> String + 'a {
        move |key: &str| {
            values
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.to_string())
                .unwrap_or_default()
        }
    }

    /// Go: `testHome()` — an absolute home directory on the host OS.
    fn test_home() -> String {
        if cfg!(windows) {
            r"C:\home\test".to_string()
        } else {
            "/home/test".to_string()
        }
    }

    fn load(values: &[(&str, &str)]) -> Result<Config, String> {
        load_config(&lookup_from(values))
    }

    #[test]
    fn load_config_defaults() {
        let home = test_home();
        let cfg = load(&[
            ("HOME", home.as_str()),
            ("NVIDIA_AGENT_1", "nvapi-test-1"),
            ("NVIDIA_AGENT_2", "nvapi-test-2"),
            ("TOKENHARBOR_AGENT_1", "thk_live_test"),
        ])
        .unwrap();

        assert_eq!(cfg.interval, Duration::from_secs(600));
        assert_eq!(cfg.probe_timeout, Duration::from_secs(45));
        // Each modality probe carries its own deadline, Go's 5 minutes: a
        // hung media endpoint must not hold a provider slot for the cycle.
        assert_eq!(cfg.media_probe_timeout, Duration::from_secs(300));
        assert_eq!(cfg.models_timeout, Duration::from_secs(60));
        assert_eq!(cfg.concurrency, 3);
        assert_eq!(cfg.max_probe_concurrency, 6);
        assert_eq!(cfg.healthy_recheck_interval, Duration::from_secs(3600));
        assert_eq!(cfg.media_recheck_interval, Duration::from_secs(6 * 3600));
        assert_eq!(cfg.overload_cooldown, Duration::from_secs(120));
        assert_eq!(cfg.base_url, "https://integrate.api.nvidia.com/v1");
        assert_eq!(cfg.config_dir, paths::join(&[&home, ".config", "crush"]));
        assert_eq!(
            cfg.state_dir,
            paths::join(&[&home, ".local", "state", "omega-auto-services"])
        );
        assert_eq!(
            cfg.provider_dir,
            paths::join(&[&cfg.state_dir, "providers"])
        );
        assert_eq!(cfg.lock_file, paths::join(&[&cfg.state_dir, "lock"]));
        assert_eq!(
            cfg.status_file,
            paths::join(&[&cfg.state_dir, "status.json"])
        );
        assert_eq!(
            cfg.zed_settings_path,
            paths::join(&[&home, ".config", "zed", "settings.json"])
        );

        assert_eq!(cfg.providers.len(), 3, "{:?}", cfg.providers);
        let first = &cfg.providers[0];
        assert_eq!(first.id, "nvidia1");
        assert_eq!(first.name, "NVIDIA 1");
        assert_eq!(first.key, "nvapi-test-1");
        assert_eq!(first.key_var, "NVIDIA_AGENT_1");
        assert_eq!(first.base_url, "https://integrate.api.nvidia.com/v1");
        assert_eq!(first.primary, "nvidia/nemotron-3.5-super-vl-120b-a12b");
        assert_eq!(first.small, "nvidia/nemotron-3.5-lightning-30b-a3b");
        let second = &cfg.providers[1];
        assert_eq!(second.id, "nvidia2");
        assert_eq!(second.key_var, "NVIDIA_AGENT_2");
        let third = &cfg.providers[2];
        assert_eq!(third.id, "tokenharbor");
        assert_eq!(third.name, "Token Harbor 1");
        assert_eq!(third.base_url, "https://tokenharbor.ai/v1");
        assert!(third.free_only);
        assert_eq!(third.default_max_tokens, 128000);
    }

    #[test]
    fn load_config_legacy_key_files_still_work() {
        let dir = tempfile::tempdir().unwrap();
        for (name, body) in [
            (
                "tokenharbor.env",
                "export TOKEN_HARBOR_API_KEY=thk_live_one\n",
            ),
            (
                "tokenharbor2.env",
                "export TOKEN_HARBOR_API_KEY_2=thk_live_two\n",
            ),
            (
                "tokenharborX.env",
                "export TOKEN_HARBOR_API_KEY_X=thk_live_x\n",
            ),
        ] {
            std::fs::write(dir.path().join(name), body).unwrap();
        }
        let home = test_home();
        let config_dir = dir.path().to_string_lossy().into_owned();
        let cfg = load(&[
            ("HOME", home.as_str()),
            ("OMEGA_CONFIG_DIR", config_dir.as_str()),
        ])
        .unwrap();
        let ids: Vec<&str> = cfg.providers.iter().map(|p| p.id.as_str()).collect();
        assert!(ids.contains(&"tokenharbor"), "{}", ids.join(","));
        assert!(ids.contains(&"tokenharbor2"), "{}", ids.join(","));
        assert!(
            !ids.contains(&"tokenharbor3"),
            "tokenharbor3 must not appear without a key"
        );
        assert!(
            !cfg.warnings.is_empty(),
            "the malformed tokenharborX.env should have produced a warning"
        );
    }

    #[test]
    fn load_config_env_beats_legacy_key_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("tokenharbor.env"),
            "export TOKEN_HARBOR_API_KEY=thk_live_legacy\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("tokenharbor2.env"),
            "export TOKEN_HARBOR_API_KEY_2=thk_live_legacy_two\n",
        )
        .unwrap();
        let home = test_home();
        let config_dir = dir.path().to_string_lossy().into_owned();
        let cfg = load(&[
            ("HOME", home.as_str()),
            ("OMEGA_CONFIG_DIR", config_dir.as_str()),
            ("TOKENHARBOR_AGENT_1", "thk_live_env"),
        ])
        .unwrap();
        assert_eq!(cfg.providers.len(), 1, "{:?}", cfg.providers);
        assert_eq!(
            cfg.providers[0].key, "thk_live_env",
            "environment key did not win"
        );
        assert!(cfg.providers[0].key_file.is_empty());
    }

    #[test]
    fn provider_families_can_be_disabled() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("tokenharbor.env"),
            "export TOKEN_HARBOR_API_KEY=thk_live_one\n",
        )
        .unwrap();
        let home = test_home();
        let config_dir = dir.path().to_string_lossy().into_owned();
        let cfg = load(&[
            ("HOME", home.as_str()),
            ("OMEGA_CONFIG_DIR", config_dir.as_str()),
            ("TOKENHARBOR_AGENT_1", "thk_live_env"),
            ("OMEGA_TOKENHARBOR_ENABLED", "false"),
            ("OMEGA_NVIDIA_ENABLED", "false"),
            ("NVIDIA_AGENT_1", "nvapi-test-1"),
        ])
        .unwrap();
        assert!(
            cfg.providers.is_empty(),
            "disabled families still produced providers: {:?}",
            cfg.providers
        );
    }

    #[test]
    fn load_config_xdg_and_overrides() {
        let home = test_home();
        let values = [
            ("HOME", home.as_str()),
            ("XDG_CONFIG_HOME", "/xdg-config"),
            ("XDG_STATE_HOME", "/xdg-state"),
            ("OMEGA_CONFIG_DIR", "/custom/config"),
            ("OMEGA_STATE_DIR", "/custom/state"),
            ("OMEGA_BASE_URL", "http://127.0.0.1:1234/v1"),
            ("OMEGA_INTERVAL_SECONDS", "120"),
            ("OMEGA_PROBE_TIMEOUT_SECONDS", "600"),
            ("OMEGA_MODELS_TIMEOUT_SECONDS", "30"),
            ("OMEGA_CONCURRENCY", "6"),
            ("NVIDIA_AGENT_1", "nvapi-test-1"),
        ];
        let cfg = load(&values).unwrap();
        assert_eq!(cfg.config_dir, "/custom/config");
        assert_eq!(cfg.state_dir, "/custom/state");
        assert_eq!(cfg.interval, Duration::from_secs(120));
        assert_eq!(cfg.probe_timeout, Duration::from_secs(600));
        assert_eq!(cfg.models_timeout, Duration::from_secs(30));
        assert_eq!(cfg.concurrency, 6);
        for provider in &cfg.providers {
            assert_eq!(provider.base_url, "http://127.0.0.1:1234/v1");
        }

        let without = [
            ("HOME", home.as_str()),
            ("XDG_CONFIG_HOME", "/xdg-config"),
            ("XDG_STATE_HOME", "/xdg-state"),
        ];
        let cfg = load(&without).unwrap();
        assert_eq!(cfg.config_dir, paths::join(&["/xdg-config", "crush"]));
        assert_eq!(
            cfg.state_dir,
            paths::join(&["/xdg-state", "omega-auto-services"])
        );
    }

    #[test]
    fn load_config_clamps_minimums_and_maximums() {
        let home = test_home();
        let cfg = load(&[
            ("HOME", home.as_str()),
            ("OMEGA_INTERVAL_SECONDS", "1"),
            ("OMEGA_PROBE_TIMEOUT_SECONDS", "1"),
            ("OMEGA_MODELS_TIMEOUT_SECONDS", "1"),
            ("OMEGA_CONCURRENCY", "1000"),
        ])
        .unwrap();
        assert_eq!(cfg.interval, Duration::from_secs(30));
        assert_eq!(cfg.probe_timeout, Duration::from_secs(30));
        assert_eq!(cfg.models_timeout, Duration::from_secs(5));
        assert_eq!(cfg.concurrency, 64);
    }

    #[test]
    fn load_config_rejects_invalid_values() {
        let cases = [
            ("interval text", "OMEGA_INTERVAL_SECONDS", "soon"),
            ("interval zero", "OMEGA_INTERVAL_SECONDS", "0"),
            ("interval negative", "OMEGA_INTERVAL_SECONDS", "-5"),
            ("probe text", "OMEGA_PROBE_TIMEOUT_SECONDS", "later"),
            ("probe zero", "OMEGA_PROBE_TIMEOUT_SECONDS", "0"),
            ("models text", "OMEGA_MODELS_TIMEOUT_SECONDS", "quick"),
            ("models zero", "OMEGA_MODELS_TIMEOUT_SECONDS", "0"),
            ("concurrency text", "OMEGA_CONCURRENCY", "many"),
            ("concurrency zero", "OMEGA_CONCURRENCY", "0"),
        ];
        for (name, key, value) in cases {
            let home = test_home();
            let result = load(&[("HOME", home.as_str()), (key, value)]);
            assert!(result.is_err(), "{name}: expected an error");
        }
    }

    #[test]
    fn load_config_empty_values_use_defaults() {
        let home = test_home();
        let cfg = load(&[
            ("HOME", home.as_str()),
            ("OMEGA_INTERVAL_SECONDS", "   "),
            ("OMEGA_PROBE_TIMEOUT_SECONDS", ""),
            ("OMEGA_MODELS_TIMEOUT_SECONDS", ""),
            ("OMEGA_CONCURRENCY", ""),
        ])
        .unwrap();
        assert_eq!(cfg.interval, Duration::from_secs(600));
        assert_eq!(cfg.probe_timeout, Duration::from_secs(45));
        assert_eq!(cfg.models_timeout, Duration::from_secs(60));
        assert_eq!(cfg.concurrency, 3);
    }

    #[test]
    fn load_config_rejects_relative_home() {
        assert!(
            load(&[("HOME", "relative/home")]).is_err(),
            "expected error for relative HOME"
        );
    }

    /// The cold-start scenario: a system unit runs with an almost empty
    /// environment — no HOME at all — and the account database is the only
    /// source that knows where the operator's config lives. The test empties
    /// HOME for the duration of the load and asserts the config still
    /// resolves, the way the daemon resolves it under systemd.
    #[test]
    fn load_config_without_home_env() {
        // The lock serialises this test with `env.rs`'s
        // `default_lookup_precedence`, the crate's other env-mutating test:
        // an empty HOME observed mid-mutation would send the other test
        // reading the operator's own environment (rule 26).
        let _env = crate::env::tests::env_test_lock();
        let dir = tempfile::tempdir().unwrap();
        let settings_path = dir.path().join("settings.json");
        std::fs::write(&settings_path, b"{}").unwrap();
        // SAFETY: the env test lock is held, so no other thread in this
        // binary mutates or reads HOME while the test runs.
        unsafe {
            std::env::set_var("HOME", "");
        }
        let settings_file = settings_path.to_string_lossy().into_owned();
        let values = [("OMEGA_SETTINGS_FILE", settings_file.as_str())];
        let lookup = lookup_from(&values);
        let cfg = load_config(&lookup).unwrap();
        unsafe {
            std::env::remove_var("HOME");
        }
        assert_eq!(
            cfg.interval,
            Duration::from_secs(600),
            "want the 10m default"
        );
        assert!(!cfg.state_dir.is_empty(), "state dir was not resolved");
    }

    #[test]
    fn validate_rejects_broken_config() {
        let cfg = Config {
            base_url: "https://integrate.api.nvidia.com/v1".to_string(),
            interval: Duration::from_secs(60),
            model_list_refresh_interval: Duration::from_secs(30),
            probe_timeout: Duration::from_secs(60),
            concurrency: 2,
            max_probe_concurrency: 2,
            healthy_recheck_interval: Duration::from_secs(60),
            media_recheck_interval: Duration::from_secs(60),
            config_dir: "/tmp/config".to_string(),
            state_dir: "/tmp/state".to_string(),
            ..Config::default()
        };
        let mut cfg = cfg;
        cfg.validate().unwrap();
        assert_eq!(cfg.model_list_refresh_interval, Duration::from_secs(30));

        // A fast refresh slower than the cycle is pulled back to the cycle.
        cfg.model_list_refresh_interval = Duration::from_secs(120);
        cfg.validate().unwrap();
        assert_eq!(cfg.model_list_refresh_interval, cfg.interval);

        let mut insecure = cfg.clone();
        insecure.base_url = "http://example.com/v1".to_string();
        assert_eq!(
            insecure.validate().unwrap_err(),
            "base URL must use https:// (http:// allowed only for localhost)"
        );

        let mut empty = cfg.clone();
        empty.base_url = String::new();
        assert_eq!(empty.validate().unwrap_err(), "base URL is required");

        // A media-fix-only daemon (probing off) may run without any key.
        let mut no_keys = cfg.clone();
        no_keys.probing_enabled = true;
        assert!(no_keys.validate().is_err());
        no_keys.probing_enabled = false;
        assert!(no_keys.validate().is_ok());
    }

    #[test]
    fn a_fresh_config_keeps_the_shipped_probe_shapes_as_the_floor() {
        let home = test_home();
        let mut cfg = load(&[("HOME", home.as_str()), ("NVIDIA_AGENT_1", "nvapi-test-1")]).unwrap();
        // The section carries no row of its own on a fresh install: the
        // shipped data file is the floor, and it reaches the probe engine
        // through the merge, not through the settings file.
        assert!(
            cfg.probe_shapes.is_empty(),
            "a fresh config configured no probe shape row"
        );
        cfg.validate().unwrap();

        let mut shapes = crate::service::probeshape::ProbeShapes::shipped();
        shapes.override_with_settings(&cfg.probe_shapes);
        assert_eq!(
            shapes,
            crate::service::probeshape::ProbeShapes::shipped(),
            "an empty section changed the shipped rows"
        );
        assert!(
            shapes
                .row("githubmodels1")
                .expect("the retired family's row")
                .liveness_is_health_answer
        );
        assert!(
            shapes.row("nvidia1").is_none(),
            "a family with no row must stay status-only"
        );
    }

    /// The settings file carries the rows under a `probes` key once
    /// `omega-settings` declares it; this is that document, shape for shape.
    const PROBE_SHAPES_DOCUMENT: &str = r#"{
      "probes": {
        "qianfan": {
          "rate_limit_before_auth": true,
          "note": "operator row: the gateway answers a limit first"
        },
        "hyperbolic": {
          "liveness_route": "/v1/models",
          "note": "operator row: the list lives off the default route"
        }
      }
    }"#;

    /// A configuration that passes `validate`, for the probe-shape tests.
    fn valid_config() -> Config {
        Config {
            base_url: "https://integrate.api.nvidia.com/v1".to_string(),
            interval: Duration::from_secs(60),
            model_list_refresh_interval: Duration::from_secs(30),
            probe_timeout: Duration::from_secs(60),
            concurrency: 2,
            max_probe_concurrency: 2,
            healthy_recheck_interval: Duration::from_secs(60),
            media_recheck_interval: Duration::from_secs(60),
            config_dir: "/tmp/config".to_string(),
            state_dir: "/tmp/state".to_string(),
            probing_enabled: false,
            ..Config::default()
        }
    }

    #[test]
    fn a_settings_probe_shape_row_round_trips_into_the_config() {
        let section = ProbesShapesConfig::from_document(PROBE_SHAPES_DOCUMENT).unwrap();
        assert_eq!(section.len(), 2);
        let row = section.row("qianfan2").expect("the qianfan row");
        assert!(row.rate_limit_before_auth);
        assert_eq!(row.note, "operator row: the gateway answers a limit first");

        let mut cfg = valid_config();
        cfg.probe_shapes = section;
        cfg.validate().unwrap();

        // The engine reads the rows through the merge, and a family with no
        // row of its own keeps the shipped one exactly as it is.
        let mut shapes = crate::service::probeshape::ProbeShapes::shipped();
        shapes.override_with_settings(&cfg.probe_shapes);
        let qianfan = shapes.row("qianfan2").expect("the operator's row");
        assert!(qianfan.rate_limit_before_auth);
        assert_eq!(
            qianfan.note,
            "operator row: the gateway answers a limit first"
        );
        let hyperbolic = shapes.row("hyperbolic").expect("the operator's row");
        assert_eq!(hyperbolic.liveness_route, "/v1/models");
        let github = shapes.row("githubmodels1").expect("the untouched row");
        assert!(github.liveness_is_health_answer);
        assert_eq!(
            github.note,
            crate::service::probeshape::ProbeShapes::shipped()
                .row("githubmodels1")
                .unwrap()
                .note
        );
        assert!(
            shapes.row("nvidia1").is_none(),
            "a family with no row behaves exactly as today"
        );
    }

    #[test]
    fn a_malformed_probe_shape_flag_is_refused_naming_the_field() {
        let error = ProbesShapesConfig::from_document(
            r#"{"probes":{"qianfan":{"liveness_is_health_answer":"yes"}}}"#,
        )
        .expect_err("a flag that is not a boolean must not pass");
        assert!(
            error.contains("liveness_is_health_answer"),
            "the error names the field: {error}"
        );
        assert!(
            error.contains("qianfan"),
            "the error names the family: {error}"
        );
        // A key the section does not declare is refused the same way.
        let error = ProbesShapesConfig::from_document(r#"{"probes":{"qianfan":{"note_typo":""}}}"#)
            .expect_err("an unknown key must not pass");
        assert!(
            error.contains("note_typo"),
            "the error names the key: {error}"
        );
    }

    #[test]
    fn a_malformed_probe_shape_route_is_refused_naming_the_field() {
        // A route that is named must be a non-empty string; an absent one
        // keeps the daemon's own catalog route.
        let section =
            ProbesShapesConfig::from_document(r#"{"probes":{"qianfan":{"liveness_route":""}}}"#)
                .unwrap();
        let error = section.validate().expect_err("an empty route is a typo");
        assert!(
            error.contains("liveness_route"),
            "the error names the field: {error}"
        );
        let error =
            ProbesShapesConfig::from_document(r#"{"probes":{"qianfan":{"liveness_route":7}}}"#)
                .expect_err("a route that is not a string must not pass");
        assert!(
            error.contains("liveness_route"),
            "the error names the field: {error}"
        );
        // Absent and null both keep the default route.
        let section = ProbesShapesConfig::from_document(r#"{"probes":{"qianfan":{}}}"#).unwrap();
        section.validate().unwrap();
        let section = ProbesShapesConfig::from_document(r#"{"probes":{"qianfan":null}}"#).unwrap();
        section.validate().unwrap();
        // A settings file with no probes key at all is a section with no
        // rows, which is every file written before the key existed.
        let section = ProbesShapesConfig::from_document(r#"{"providers":{}}"#).unwrap();
        assert!(section.is_empty());
    }

    /// The context-window fields ride the same settings path as the liveness
    /// flags: a row can name the family's own field list and the documented
    /// secondary route, and the merge carries them into the engine's rows.
    #[test]
    fn a_settings_row_carries_the_context_window_fields() {
        let section = ProbesShapesConfig::from_document(
            r#"{"probes":{"hms":{
              "context_route":"/api/status",
              "context_path":"model.context_length",
              "context_fields":["model.context_length"],
              "note":"operator row: the status feed carries the window"
            }}}"#,
        )
        .unwrap();
        let row = section.row("hms1").expect("the operator's row");
        assert_eq!(row.context_route.as_deref(), Some("/api/status"));
        assert_eq!(row.context_path.as_deref(), Some("model.context_length"));
        assert_eq!(row.context_fields, vec!["model.context_length".to_string()]);

        let mut cfg = valid_config();
        cfg.probe_shapes = section;
        cfg.validate().unwrap();
        let mut shapes = crate::service::probeshape::ProbeShapes::shipped();
        shapes.override_with_settings(&cfg.probe_shapes);
        let hms = shapes.row("hms1").expect("the merge carries the row");
        assert!(hms.has_context_route());
        assert_eq!(
            hms.effective_context_fields(),
            vec!["model.context_length".to_string()],
            "the row's own field list is what the reader uses"
        );

        // A named route or path must be a non-empty string, and a field list
        // must be a list of strings — the same discipline as the liveness
        // fields.
        let error = ProbesShapesConfig::from_document(r#"{"probes":{"hms":{"context_route":""}}}"#)
            .unwrap()
            .validate()
            .expect_err("an empty context route is a typo");
        assert!(error.contains("context_route"), "{error}");
        let error = ProbesShapesConfig::from_document(r#"{"probes":{"hms":{"context_path":""}}}"#)
            .unwrap()
            .validate()
            .expect_err("an empty context path is a typo");
        assert!(error.contains("context_path"), "{error}");
        let error = ProbesShapesConfig::from_document(
            r#"{"probes":{"hms":{"context_fields":"context_window"}}}"#,
        )
        .expect_err("a field list that is not a list must not pass");
        assert!(error.contains("context_fields"), "{error}");
    }

    #[test]
    fn an_unknown_probe_shape_family_is_refused_naming_the_accepted_set() {
        let section =
            ProbesShapesConfig::from_document(r#"{"probes":{"githubmodel":{}}}"#).unwrap();
        let error = section.validate().expect_err("a typo must not pass");
        assert!(
            error.contains("githubmodel"),
            "the error names what the operator wrote: {error}"
        );
        for family in ["githubmodels", "hyperbolic", "qianfan"] {
            assert!(
                error.contains(family),
                "the error names the accepted set ({family}): {error}"
            );
        }
    }

    #[test]
    fn validate_refuses_a_broken_probe_shape_section() {
        let mut cfg = valid_config();
        cfg.validate().unwrap();

        cfg.probe_shapes = ProbesShapesConfig::from_document(
            r#"{"probes":{"qianfan":{"rate_limit_before_auth":true}}}"#,
        )
        .unwrap();
        cfg.validate().unwrap();

        cfg.probe_shapes =
            ProbesShapesConfig::from_document(r#"{"probes":{"qianfan":{"liveness_route":""}}}"#)
                .unwrap();
        assert_eq!(
            cfg.validate().unwrap_err(),
            "probe shape qianfan: liveness_route must be a non-empty string"
        );

        cfg.probe_shapes =
            ProbesShapesConfig::from_document(r#"{"probes":{"nosuchfamily":{}}}"#).unwrap();
        assert!(
            cfg.validate().unwrap_err().contains("nosuchfamily"),
            "the daemon refuses a row for a family it does not know"
        );
    }

    #[test]
    fn provider_signature_tracks_the_account_set() {
        let cfg = Config {
            providers: vec![
                Provider {
                    id: "nvidia2".to_string(),
                    key_var: "NVIDIA_AGENT_2".to_string(),
                    base_url: "https://a/v1".to_string(),
                    models_policy: "all".to_string(),
                    ..Provider::default()
                },
                Provider {
                    id: "nvidia1".to_string(),
                    key_var: "NVIDIA_AGENT_1".to_string(),
                    base_url: "https://b/v1".to_string(),
                    models_policy: "free_only".to_string(),
                    ..Provider::default()
                },
            ],
            ..Config::default()
        };
        let signature = cfg.provider_signature();
        // Go sorts the joined ids, so account 1 comes first.
        assert!(
            signature.starts_with("nvidia1|NVIDIA_AGENT_1|https://b/v1|"),
            "{signature}"
        );
        assert!(
            signature.contains("nvidia2|NVIDIA_AGENT_2|https://a/v1|"),
            "{signature}"
        );
    }

    #[test]
    fn is_secure_base_url_allows_loopback() {
        assert!(is_secure_base_url("https://example.com/v1"));
        assert!(is_secure_base_url("http://localhost:8080/v1"));
        assert!(is_secure_base_url("http://127.0.0.1:8091/v1"));
        assert!(is_secure_base_url("http://[::1]/v1"));
        assert!(!is_secure_base_url("http://example.com/v1"));
        assert!(!is_secure_base_url("ftp://example.com"));
    }

    #[test]
    fn limits_and_update_interval_fallbacks() {
        let mut cfg = Config::default();
        assert!(!cfg.limits_enabled());
        assert_eq!(cfg.limit_interval_or(), Duration::from_secs(300));
        cfg.limits_enabled = true;
        cfg.limit_monitor_interval = Duration::from_secs(30);
        assert!(cfg.limits_enabled());
        assert_eq!(cfg.limit_interval_or(), Duration::from_secs(30));
        assert!(!cfg.updates_enabled());
        assert_eq!(
            cfg.update_interval_or(Duration::from_secs(6 * 3600)),
            Duration::from_secs(6 * 3600)
        );
        cfg.update_enabled = true;
        cfg.update_manifest_url = "https://example.com/latest.json".to_string();
        cfg.update_check_interval = Duration::from_secs(60);
        assert!(cfg.updates_enabled());
        assert_eq!(
            cfg.update_interval_or(Duration::from_secs(6 * 3600)),
            Duration::from_secs(60)
        );
    }

    /// The nine bridge tunables cross the settings tree into the daemon's
    /// view: an operator who writes two of them has them, and the seven they
    /// leave out stay where the bridge has always been. This is the half of
    /// the last mile that lives in this crate;
    /// `omega-cmd-auto-services`'s `bridge_tunables` is the half that hands
    /// them to the bridge.
    #[test]
    fn the_bridge_tunables_come_from_the_settings_file() {
        let dir = tempfile::tempdir().unwrap();
        let settings_path = dir.path().join("settings.json");
        std::fs::write(
            &settings_path,
            br#"{"bridge":{"call_timeout":"90s","max_connections":64}}"#,
        )
        .unwrap();
        let home = test_home();
        let settings_file = settings_path.to_string_lossy().into_owned();
        let cfg = load(&[
            ("HOME", home.as_str()),
            ("OMEGA_SETTINGS_FILE", settings_file.as_str()),
        ])
        .unwrap();

        assert_eq!(
            cfg.bridge_call_timeout,
            Duration::from_secs(90),
            "call_timeout did not reach the daemon"
        );
        assert_eq!(
            cfg.bridge_max_connections, 64,
            "max_connections did not reach the daemon"
        );

        // The seven the file leaves out are not zeroed by the two it names:
        // the settings defaults carry the bridge's own numbers.
        let bridge = omega_bridge::BridgeTunables::default();
        assert_eq!(cfg.bridge_warmup_budget, bridge.warmup_budget);
        assert_eq!(cfg.bridge_overload_bench, bridge.overload_bench);
        assert_eq!(cfg.bridge_accept_poll, bridge.accept_poll);
        assert_eq!(cfg.bridge_read_timeout, bridge.read_timeout);
        assert_eq!(cfg.bridge_write_timeout, bridge.write_timeout);
        assert_eq!(cfg.bridge_roster_ttl, bridge.roster_ttl);
        assert_eq!(cfg.bridge_models_timeout, bridge.models_timeout);
        // The rate-limit queue's four knobs, the same default-carrying
        // mechanism: an unset file leaves each where the bridge has it.
        assert_eq!(cfg.bridge_throttle_gate, bridge.throttle_gate);
        assert_eq!(cfg.bridge_limit_queue, bridge.limit_queue);
        assert_eq!(
            cfg.bridge_limit_queue_capacity,
            i64::try_from(bridge.limit_queue_capacity).unwrap_or_default()
        );
        assert_eq!(
            cfg.bridge_limit_queue_retries,
            i64::try_from(bridge.limit_queue_retries).unwrap_or_default()
        );
    }

    /// The operator's live settings file, carried by a family whose gateway
    /// auths Anthropic-style: the file loads through the settings tree and
    /// every account of that family arrives at the daemon already carrying
    /// `api_key_header` plus the extra headers the WAF demands. A daemon
    /// that dropped them here could read the operator's config but could not
    /// route through it — both the model fetch and the chat turn would be
    /// answered with the bearer default.
    #[test]
    fn the_operator_files_family_auth_reaches_the_daemons_providers() {
        let dir = tempfile::tempdir().unwrap();
        let settings_path = dir.path().join("settings.json");
        std::fs::write(
            &settings_path,
            br#"{"providers":{"families":[
            {"prefix":"AGENTROUTER","display_name":"AgentRouter","key_prefix":"sk-",
             "base_url":"https://agentrouter.org/v1","client_base_url":"https://agentrouter.org/v1",
             "enabled":true,
             "api_key_header":"x-api-key",
             "extra_headers":{
                "User-Agent":"claude-cli/2.1.258 (external, sdk-cli)",
                "anthropic-version":"2023-06-01",
                "anthropic-beta":"max-tokens-2024-04-09"}}],
             "accounts":{"AGENTROUTER_AGENT_1":"sk-live-one"}}}"#,
        )
        .unwrap();
        let home = test_home();
        let settings_file = settings_path.to_string_lossy().into_owned();
        let cfg = load(&[
            ("HOME", home.as_str()),
            ("OMEGA_SETTINGS_FILE", settings_file.as_str()),
        ])
        .unwrap();

        let agentrouter = cfg
            .providers
            .iter()
            .find(|provider| provider.family() == "agentrouter")
            .expect("the agentrouter account was discovered");
        assert_eq!(
            agentrouter.key, "sk-live-one",
            "the key itself still resolves"
        );
        assert_eq!(agentrouter.api_key_header, "x-api-key");
        assert_eq!(
            agentrouter.extra_headers.len(),
            3,
            "{:?}",
            agentrouter.extra_headers
        );
        assert_eq!(
            agentrouter
                .extra_headers
                .get("anthropic-version")
                .map(String::as_str),
            Some("2023-06-01")
        );
        assert_eq!(
            agentrouter
                .extra_headers
                .get("User-Agent")
                .map(String::as_str),
            Some("claude-cli/2.1.258 (external, sdk-cli)")
        );
        assert_eq!(
            agentrouter
                .extra_headers
                .get("anthropic-beta")
                .map(String::as_str),
            Some("max-tokens-2024-04-09")
        );

        // The save/load round trip keeps both fields, so a reload — the
        // daemon watching the file, or `config show --raw` reading it back —
        // shows the same family the operator wrote.
        let settings =
            omega_settings::load(&settings_file, &lookup_from(&[("HOME", home.as_str())]))
                .expect("the operator's settings reload");
        assert_eq!(
            settings
                .providers
                .families
                .iter()
                .find(|family| family.prefix == "AGENTROUTER")
                .map(|family| family.api_key_header.as_str()),
            Some("x-api-key")
        );
        let saved = dir.path().join("saved.json");
        omega_settings::save(saved.to_str().expect("path"), &settings).expect("save");
        let reloaded = omega_settings::load(
            saved.to_str().expect("path"),
            &lookup_from(&[("HOME", home.as_str())]),
        )
        .expect("reload");
        let family = reloaded
            .providers
            .families
            .iter()
            .find(|family| family.prefix == "AGENTROUTER")
            .expect("agentrouter family survives the round trip");
        assert_eq!(family.api_key_header, "x-api-key");
        assert_eq!(family.extra_headers.len(), 3, "{:?}", family.extra_headers);
        assert_eq!(
            family
                .extra_headers
                .get("anthropic-version")
                .map(String::as_str),
            Some("2023-06-01")
        );
    }

    /// A file that names none of the nine leaves the daemon holding exactly
    /// the bridge's own table, field for field — the assertion that keeps the
    /// settings defaults and `omega_bridge::BridgeTunables::defaults()` from
    /// drifting apart, so "the operator changed nothing" still means "the
    /// behaviour did not change".
    #[test]
    fn an_unset_file_leaves_the_bridge_tunables_at_the_bridge_defaults() {
        let home = test_home();
        let cfg = load(&[("HOME", home.as_str())]).unwrap();

        let bridge = omega_bridge::BridgeTunables::default();
        assert_eq!(cfg.bridge_call_timeout, bridge.call_timeout);
        assert_eq!(cfg.bridge_warmup_budget, bridge.warmup_budget);
        assert_eq!(cfg.bridge_overload_bench, bridge.overload_bench);
        assert_eq!(cfg.bridge_accept_poll, bridge.accept_poll);
        assert_eq!(
            usize::try_from(cfg.bridge_max_connections).unwrap(),
            bridge.max_connections
        );
        assert_eq!(cfg.bridge_read_timeout, bridge.read_timeout);
        assert_eq!(cfg.bridge_write_timeout, bridge.write_timeout);
        assert_eq!(cfg.bridge_roster_ttl, bridge.roster_ttl);
        assert_eq!(cfg.bridge_models_timeout, bridge.models_timeout);
        // The rate-limit queue's four knobs, the same default-carrying
        // mechanism: an unset file leaves each where the bridge has it.
        assert_eq!(cfg.bridge_throttle_gate, bridge.throttle_gate);
        assert_eq!(cfg.bridge_limit_queue, bridge.limit_queue);
        assert_eq!(
            usize::try_from(cfg.bridge_limit_queue_capacity).unwrap(),
            bridge.limit_queue_capacity
        );
        assert_eq!(
            usize::try_from(cfg.bridge_limit_queue_retries).unwrap(),
            bridge.limit_queue_retries
        );
    }

    /// The legacy `auto_services.goose.config_dir` mirror reaches the writer:
    /// with `clients.goose.dir` blank, the mirror becomes the directory the
    /// goose writers use. Reverting the wiring (a bare `settings.clients`)
    /// leaves the directory empty and fails the first assertion.
    #[test]
    fn the_goose_mirror_fills_an_empty_client_directory() {
        let goose = omega_settings::settings::Goose {
            config_dir: "/legacy/goose/custom_providers".to_string(),
            provider_name: "nvidia_nim".to_string(),
        };

        let mut clients = Clients::default();
        clients.goose.dir = String::new();
        let resolved = clients_with_goose_fallback(clients.clone(), &goose);
        assert_eq!(
            resolved.goose.dir, "/legacy/goose/custom_providers",
            "the mirror must become the writer's directory"
        );

        // The canonical key wins when both are set, so a default install —
        // where the defaults always fill `clients.goose.dir` — is unchanged.
        clients.goose.dir = "/canonical/goose".to_string();
        let resolved = clients_with_goose_fallback(clients, &goose);
        assert_eq!(resolved.goose.dir, "/canonical/goose");
    }

    /// A blank mirror with a blank canonical directory stays blank rather than
    /// inventing a path: the writer's own error is the operator's signal.
    #[test]
    fn a_blank_goose_mirror_does_not_invent_a_directory() {
        let goose = omega_settings::settings::Goose::default();
        let clients = Clients::default();
        let resolved = clients_with_goose_fallback(clients.clone(), &goose);
        assert_eq!(resolved, clients, "nothing to resolve");
    }
}
