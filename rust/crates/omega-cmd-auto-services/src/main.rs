//! Rust port of the `auto-services` binary (Go: `omega/cmd/auto-services/main.go`).
//!
//! Go's entry point is two lines: apply the memory limit, then exit with
//! `autosvc.Main(os.Args)`. This port does the same, with `install`,
//! `uninstall` and `config` dispatched here because `omega_agent_studio::cli::main`
//! does not wire them (`providers` is wired in both, and dispatched here too
//! so it runs before any config load), and the rest delegated to it.
//!
//! ## What is wired and what is not (the gaps)
//!
//! Wired and working:
//! - `version`, `status`, `update`, `env refresh`, `token`, `media-fix`,
//!   `run`, `once`, `help` — via [`omega_agent_studio::cli::main`].
//! - `install` / `uninstall` — via [`omega_agent_studio::installcmd::run_installer_command`],
//!   mirroring Go's dispatch order (before the config load).
//! - `config` — via [`omega_agent_studio::configcmd::run_config_command`], the whole
//!   `configcmd.go` group (`path`, `show`, `get`, `set`, `unset`, `validate`,
//!   `init`, `reset-defaults`).
//! - `providers` — via [`omega_agent_studio::configcmd::run_providers_command`], the
//!   command-driven way to add a provider family (`providers add`), in the same
//!   position before the config load so a settings file that does not load yet
//!   cannot block adding the family that fixes it.
//! - **All eight client writers** — `write_crushrc`, `write-zed`,
//!   `write-codex`, `write-hermes`, `write-antigravity`, `write-goose`,
//!   `write-deepai` and `write-claude` are ported and registered by
//!   [`omega_agent_studio::clients::client_writers`]. Crush RC is one of the eight,
//!   not the only one.
//!
//! `feed`, `project`, `register`, `recover`, `agents` and `repair` are wired
//! inside [`omega_agent_studio::cli::main`], which loads the configuration those
//! commands need themselves. The bridge runtime is wired below: when the
//! settings enable it, `omega_bridge::Server` is wrapped in the
//! [`BridgeRuntime`] impl and passed to [`DaemonSurfaces`]; otherwise
//! `bridge` stays `None` and an enabled bridge logs a warning in
//! `cli::start_bridge` and the daemon runs without it.

use std::sync::Arc;

use omega_agent_studio::cli::{BridgeRuntime, DaemonSurfaces};
use omega_agent_studio::config::{Config, Provider};
use omega_agent_studio::service::Service;
use omega_logging::Logger;
use omega_runtime::apply_memory_limit;

fn main() {
    // Go: omega.ApplyMemoryLimit(os.Getenv("OMEGA_MEMORY_LIMIT_MIB")).
    let _ = apply_memory_limit(&std::env::var("OMEGA_MEMORY_LIMIT_MIB").unwrap_or_default());

    let args: Vec<String> = std::env::args().collect();
    let logger = Logger::default_logger();

    // Go dispatches install/uninstall before the config load; cli::main does
    // not wire them, so they are handled here, in the same position.
    if let Some(command) = args.get(1).map(String::as_str) {
        if command == "install" || command == "uninstall" {
            std::process::exit(omega_agent_studio::installcmd::run_installer_command(
                command,
                &args[2..],
                &logger,
            ));
        }
        // configcmd.go's whole group: `config path|show|get|set|unset|
        // validate|init|reset-defaults`, dispatched here because
        // cli::main does not wire it, exactly like install/uninstall.
        if command == "config" {
            std::process::exit(omega_agent_studio::configcmd::run_config_command(
                &args[2..],
                &logger,
            ));
        }
        // The port's own group: `providers add --prefix <PREFIX> --base-url
        // <URL> --wire-api <chat|responses> [...]`, which is the only way to
        // add a provider family. Same position and same reason as config: the
        // command edits the settings file and needs nothing else loaded.
        if command == "providers" {
            std::process::exit(omega_agent_studio::configcmd::run_providers_command(
                &args[2..],
                &logger,
            ));
        }
    }

    // The bridge ships enabled (AGENTS.md rule 55): mint and pin its auth
    // token before the config is loaded, so the bridge runtime built below and
    // every client config written serve and join the same bridge. Only the
    // commands that start the bridge or write client configs need it; read-only
    // commands (status, config, version, ...) never trigger a write.
    if matches!(
        args.get(1).map(String::as_str),
        Some(
            "run"
                | "once"
                | "bridge"
                | "write-rc"
                | "write-crushrc"
                | "write-zed"
                | "write-codex"
                | "write-hermes"
                | "write-antigravity"
                | "write-goose"
                | "write-deepai"
                | "write-claude"
        )
    ) {
        if let Err(error) = omega_agent_studio::config::ensure_bridge_token() {
            eprintln!("omega-auto-services: {error}");
            std::process::exit(2);
        }
    }

    let cfg = match Config::load() {
        Ok(cfg) => cfg,
        Err(error) => {
            eprintln!("omega-auto-services: configuration error: {error}");
            std::process::exit(2);
        }
    };
    // The bridge binds before the daemon lock and the client-config writes,
    // mirroring Go's start order in `internal/autosvc/bridgecmd.go`; build it
    // while `cfg` is still borrowed, before `Service::new` consumes it.
    // Built unconditionally: the daemon's `surface.bridge` is what a settings
    // reload rebuilds the bridge from, so a bridge that is disabled at
    // startup but enabled by an edit still starts. The `bridge.enabled` gate
    // is applied where the bridge is started, not here.
    let bridge = Some(bridge_runtime(&cfg));

    let service = match Service::new(cfg, logger) {
        Ok(service) => service,
        Err(error) => {
            eprintln!("omega-auto-services: could not create service: {error}");
            std::process::exit(2);
        }
    };

    let surfaces = DaemonSurfaces {
        service,
        writers: omega_agent_studio::clients::client_writers(),
        bridge,
    };
    std::process::exit(omega_agent_studio::cli::main(&args, surfaces));
}

/// The ported bridge as the daemon's `BridgeRuntime`.
///
/// Go: `bridgecmd.go` (`startBridge`, `bridge.New`). The catalog is built
/// from the daemon's persisted state files before the listener binds, and
/// the listener serves until the stop guard returned by
/// [`omega_agent_studio::cli::start_bridge`] drops.
struct BridgeServer(omega_bridge::Server);

impl BridgeRuntime for BridgeServer {
    /// Go: `server.RefreshCatalog(ctx)` — local state-file reads only.
    fn refresh_catalog(&self) -> Result<(), String> {
        self.0.refresh_catalog()
    }
    /// Serves the catalog the last cycle wrote, so the listener binds already
    /// knowing the models rather than answering `unknown model` until the fetch
    /// lands.
    fn seed_catalog_from_state(&self) {
        self.0.seed_catalog_from_state()
    }
    /// Go: `server.Run(ctx)` — binds and serves until the listener closes.
    /// Maps [`std::io::Error`] into the trait's [`String`] error.
    fn serve(&self) -> Result<(), String> {
        self.0.run().map_err(|error| error.to_string())
    }
    /// Tells the accept loop to return so the listener closes and the port is
    /// released instead of hanging until the next client or `kill -9`.
    /// Go: the `ctx.Done()` side of `server.Run(ctx)`.
    fn restart(&self) {
        self.0.restart()
    }

    fn stop(&self) {
        self.0.stop();
    }
    /// Builds a fresh server from the reloaded configuration. The daemon
    /// stopped the previous one before this runs, so reusing it would hand
    /// the freshly reloaded policy a bridge that is already stopped.
    fn rebuild(&self, cfg: &Config) -> Option<Arc<dyn BridgeRuntime>> {
        Some(bridge_runtime(cfg))
    }
}

/// The bridge account for one discovered provider.
///
/// The family's key header and its extra headers travel from
/// `providers.families.<n>.api_key_header` / `.extra_headers` through the
/// daemon's `Provider` (both discovery paths map them) into this account,
/// so a family whose gateway wants `x-api-key` and its version headers gets
/// exactly that instead of the bearer default. An empty header keeps the
/// `Authorization: Bearer` shape every family had before the setting existed.
fn bridge_account(provider: &Provider) -> omega_bridge::Account {
    omega_bridge::Account {
        id: provider.id.clone(),
        family: provider.family(),
        base_url: provider.client_base_url.clone(),
        key: provider.key.clone(),
        free_suffix: provider.free_suffix,
        api_key_header: provider.api_key_header.clone(),
        extra_headers: provider.extra_headers.clone(),
    }
}

/// Builds the bridge runtime from the daemon configuration, mirroring
/// Go's `bridgeConfig` (`internal/autosvc/bridgecmd.go`): one account per
/// provider (`ID`, family lowercased with trailing digits stripped,
/// `ClientBaseURL`, resolved key, `FreeSuffix`), plus `Bind`/`Port`,
/// `AuthToken`, `AllowAnonymous`, `StateDir` (the provider dir) and
/// `Cooldown` and the nine runtime tunables the operator set in
/// `settings.bridge` (`bridge_tunables`).
///
/// The runtime is built regardless of `cfg.bridge_enabled`: that flag is
/// enforced where a bridge is started, not here, so a daemon whose settings
/// reload enables the bridge can start it from the runtime it already holds.
fn bridge_runtime(cfg: &Config) -> Arc<dyn BridgeRuntime> {
    let accounts: Vec<omega_bridge::Account> = cfg
        .providers
        .iter()
        .map(|provider| bridge_account(provider))
        .collect();
    let config = omega_bridge::Config {
        bind: cfg.bridge_bind.clone(),
        port: cfg.bridge_port as u16,
        auth_token: cfg.bridge_token.clone(),
        allow_anonymous: cfg.bridge_allow_anonymous,
        state_dir: cfg.provider_dir.clone(),
        accounts,
        cooldown: cfg.bridge_cooldown,
        // The operator's model policy, resolved against `providers.models`
        // when it says "inherit" (config.rs `bridge_models_policy`), so the
        // catalog serves what the operator set rather than what the bridge
        // assumed (the NAMED GAP this closes).
        models_policy: cfg.bridge_models_policy.clone(),
        // The nine tunables the operator set in the settings file. An
        // operator who touches none of them gets exactly the values the
        // bridge has always used, because the settings defaults carry them.
        tunables: bridge_tunables(cfg),
    };
    Arc::new(BridgeServer(omega_bridge::Server::new(config)))
}

/// The bridge's runtime tunables as the daemon's config carries them: the
/// operator's `settings.bridge` values, each threaded straight through.
///
/// Go has no counterpart: its bridge reads its own constants and the
/// settings tree carries no tunables. The port moved those values into
/// settings (`omega-settings`' `Bridge` section, each clamped on load to the
/// point below which it stops bounding anything), so this is the last link
/// that lets an operator's value reach the bridge.
///
/// The field-for-field pairing with the bridge's own table is tested in both
/// directions. `omega_bridge::BridgeTunables::defaults()`
/// (`crates/omega-bridge/src/server.rs`) stays the library's zero-config
/// fallback — the bridge's own tests build a server from it — and the
/// settings defaults carry exactly those numbers, so a file that names none
/// of the nine hands the bridge precisely what it defaults to. A number
/// changed in one place and not the other shows up as a failing test rather
/// than as a setting that quietly does nothing.
fn bridge_tunables(cfg: &Config) -> omega_bridge::BridgeTunables {
    omega_bridge::BridgeTunables {
        call_timeout: cfg.bridge_call_timeout,
        header_timeout: cfg.bridge_header_timeout,
        warmup_budget: cfg.bridge_warmup_budget,
        overload_bench: cfg.bridge_overload_bench,
        // The rate-limit queue: the operator's sub-five-second gate, the
        // deadline a request may be held for, the capacity bound and the
        // re-offer bound, each the settings file's own value.
        throttle_gate: cfg.bridge_throttle_gate,
        limit_queue: cfg.bridge_limit_queue,
        limit_queue_capacity: cfg.bridge_limit_queue_capacity.max(0) as usize,
        limit_queue_retries: cfg.bridge_limit_queue_retries.max(0) as usize,
        accept_poll: cfg.bridge_accept_poll,
        // An `i64` in the settings tree (a JSON number) and a `usize` here.
        // The loader clamps the setting to at least one, so a negative count
        // can only come from a hand-built config; saturate instead of
        // wrapping, so the bridge keeps serving connections.
        max_connections: cfg.bridge_max_connections.max(0) as usize,
        read_timeout: cfg.bridge_read_timeout,
        write_timeout: cfg.bridge_write_timeout,
        roster_ttl: cfg.bridge_roster_ttl,
        models_timeout: cfg.bridge_models_timeout,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A fresh directory under the system temp dir, named uniquely per call.
    /// `tempfile` is not a dependency of this binary crate, and the test
    /// needs nothing from it beyond a unique path; the test removes the tree
    /// when it is done reading it.
    fn test_dir(tag: &str) -> std::path::PathBuf {
        let unique = format!(
            "omega-cmd-auto-services-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_nanos())
                .unwrap_or_default()
        );
        let dir = std::env::temp_dir().join(unique);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the temp dir");
        dir
    }

    /// The daemon's mapping, field for field: every value the operator can
    /// set travels to the tunable the bridge reads it from, so a transposed
    /// pair fails here instead of quietly swapping two budgets in a running
    /// daemon. Each value is distinct for that reason.
    #[test]
    fn the_tunables_carry_the_daemon_configs_fields() {
        let cfg = Config {
            bridge_call_timeout: Duration::from_secs(90),
            bridge_warmup_budget: Duration::from_secs(11),
            bridge_overload_bench: Duration::from_secs(12),
            bridge_accept_poll: Duration::from_millis(250),
            bridge_max_connections: 64,
            bridge_read_timeout: Duration::from_secs(13),
            bridge_write_timeout: Duration::from_secs(14),
            bridge_roster_ttl: Duration::from_secs(15),
            bridge_models_timeout: Duration::from_secs(16),
            bridge_throttle_gate: Duration::from_secs(17),
            bridge_limit_queue: Duration::from_secs(18),
            bridge_limit_queue_capacity: 19,
            bridge_limit_queue_retries: 20,
            ..Config::default()
        };
        let tunables = bridge_tunables(&cfg);
        assert_eq!(tunables.call_timeout, Duration::from_secs(90));
        assert_eq!(tunables.warmup_budget, Duration::from_secs(11));
        assert_eq!(tunables.overload_bench, Duration::from_secs(12));
        assert_eq!(tunables.accept_poll, Duration::from_millis(250));
        assert_eq!(tunables.max_connections, 64);
        assert_eq!(tunables.read_timeout, Duration::from_secs(13));
        assert_eq!(tunables.write_timeout, Duration::from_secs(14));
        assert_eq!(tunables.roster_ttl, Duration::from_secs(15));
        assert_eq!(tunables.models_timeout, Duration::from_secs(16));
        // The rate-limit queue's four knobs, each distinct for the same
        // reason the nine are: a transposed pair fails here instead of
        // quietly swapping two budgets in a running daemon.
        assert_eq!(tunables.throttle_gate, Duration::from_secs(17));
        assert_eq!(tunables.limit_queue, Duration::from_secs(18));
        assert_eq!(tunables.limit_queue_capacity, 19);
        assert_eq!(tunables.limit_queue_retries, 20);
    }

    /// A negative count cannot reach the bridge from the settings loader —
    /// `max_connections` is clamped to at least one there — so the daemon
    /// saturates rather than wrapping it into an enormous ceiling.
    #[test]
    fn a_negative_connection_ceiling_saturates_instead_of_wrapping() {
        let cfg = Config {
            bridge_max_connections: -1,
            ..Config::default()
        };
        assert_eq!(bridge_tunables(&cfg).max_connections, 0);
    }

    /// The operator's live file carries an AGENTROUTER family whose gateway
    /// auths Anthropic-style, and that family's auth is the exact shape the
    /// bridge must send: the load of the file through the daemon to the
    /// built account, end to end, with no host touched. A daemon that drops
    /// the header here is a WAF rejection on both model discovery and the
    /// chat turn.
    #[test]
    fn the_operator_files_family_auth_reaches_the_bridge_account() {
        let dir = test_dir("agentrouter-auth");
        let settings_path = dir.join("settings.json");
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
        let settings_file = settings_path.to_string_lossy().into_owned();
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let home = home.to_string_lossy().into_owned();
        let values = [
            ("HOME", home.as_str()),
            ("OMEGA_SETTINGS_FILE", settings_file.as_str()),
        ];
        let lookup = |name: &str| -> String {
            values
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_string())
                .unwrap_or_default()
        };
        let cfg =
            omega_agent_studio::config::load_config(&lookup).expect("the operator's file loads");

        let agentrouter = cfg
            .providers
            .iter()
            .find(|provider| provider.family() == "agentrouter")
            .expect("the family's account was discovered");
        assert_eq!(agentrouter.key, "sk-live-one");

        let account = bridge_account(agentrouter);
        assert_eq!(account.key, "sk-live-one");
        assert_eq!(account.api_key_header, "x-api-key");
        assert_eq!(
            account.extra_headers.len(),
            3,
            "{:?}",
            account.extra_headers
        );
        assert_eq!(account.extra_headers["anthropic-version"], "2023-06-01");
        assert_eq!(
            account.extra_headers["User-Agent"],
            "claude-cli/2.1.258 (external, sdk-cli)"
        );
        assert_eq!(
            account.extra_headers["anthropic-beta"],
            "max-tokens-2024-04-09"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A family that names neither field — every shipped family today — keeps
    /// the bearer default the bridge has always sent, so an existing
    /// install changes nothing.
    #[test]
    fn a_default_family_leaves_the_bearer_default() {
        let provider = Provider {
            id: "nvidia1".to_string(),
            key: "nvapi-live".to_string(),
            client_base_url: "https://integrate.api.nvidia.com/v1".to_string(),
            ..Provider::default()
        };
        let account = bridge_account(&provider);
        assert_eq!(account.family, "nvidia");
        assert!(account.api_key_header.is_empty());
        assert!(account.extra_headers.is_empty());
    }
}
