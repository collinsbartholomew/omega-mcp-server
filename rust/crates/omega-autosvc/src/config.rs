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

use std::time::Duration;

use omega_settings::home;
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
    pub free_suffix: bool,
    /// Means the tier endpoint lists the free model ids the key may call right
    /// now (Token Harbor's allowance API).
    pub free_models_field: bool,
    /// Means the catalog carries per-model pricing.
    pub has_pricing: bool,
    /// The client API shape for this family (`chat` | `responses`).
    pub wire_api: String,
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
    pub goose_config_dir: String,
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
    pub bridge_rotation: String,
    pub bridge_cooldown: Duration,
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
    pub mcp_models: Vec<String>,
    /// Bounds every MCP tool result in characters.
    pub mcp_tool_output_cap: i64,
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
        bridge_models_policy: settings
            .bridge
            .model_policy_effective(&settings.providers.models),
        memory: settings.memory.clone(),
        clients: settings.clients.clone(),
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
        assert_eq!(cfg.probe_timeout, Duration::from_secs(900));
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
        assert_eq!(cfg.probe_timeout, Duration::from_secs(900));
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

    #[test]
    fn load_config_without_home_env() {
        let dir = tempfile::tempdir().unwrap();
        let settings_path = dir.path().join("settings.json");
        std::fs::write(&settings_path, b"{}").unwrap();
        // SAFETY: no other thread reads HOME while this test runs.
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
        let mut cfg = cfg;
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
}
