//! Rust port of the `auto-services` binary (Go: `omega/cmd/auto-services/main.go`).
//!
//! Go's entry point is two lines: apply the memory limit, then exit with
//! `autosvc.Main(os.Args)`. This port does the same, with three commands
//! dispatched here because `omega_autosvc::cli::main` does not wire them, and
//! the rest delegated to it.
//!
//! ## What is wired and what is not (the gaps)
//!
//! Wired and working:
//! - `version`, `status`, `update`, `env refresh`, `token`, `media-fix`,
//!   `write-*`, `run`, `once`, `help` — via [`omega_autosvc::cli::main`].
//! - `install` / `uninstall` — via [`omega_autosvc::installcmd::run_installer_command`],
//!   mirroring Go's dispatch order (before the config load).
//!
//! Named gaps, all of them honest failures rather than silent no-ops:
//! - **The probing service is not ported.** Go's `service.go` (the engine that
//!   probes every provider and rewrites allowlists) has no Rust counterpart,
//!   so [`PendingService`] is installed as the [`DaemonService`]. Every
//!   service-backed command therefore fails loudly: `once` reports a provider
//!   failure and exits 1, `media-fix` exits 1, and the `run` loop logs the
//!   gap every cycle instead of pretending to probe.
//! - **The client writers are not ported.** `clients.go`, `zed.go`,
//!   `goose.go`, `claude.go`, `crushrc.go`, `providerjson.go` and
//!   `deepai.go` have no Rust counterpart, so every [`ClientWriter`] fails
//!   with an error; `write-*` exits 1 and the daemon's write phase logs the
//!   failure instead of rewriting nothing and reporting success.
//! - **The `config` command is not ported.** `configcmd.go` has no Rust
//!   module, so `config` prints an error and exits 2.
//! - Not reachable here at all: `feed`, `bridge`, `project` (handled inside
//!   `cli::main` with a not-ported message), and `register`, `recover`,
//!   `agents` (usage error). The bridge runtime is not installed, so an
//!   enabled bridge logs a warning and the daemon runs without it.

use std::sync::Arc;
use std::time::Instant;

use omega_autosvc::cli::{
    ClientWriter, ClientWriters, CycleReport, DaemonService, DaemonSurfaces, ProviderReport,
};
use omega_autosvc::mediafix::MediaFixConfig;
use omega_logging::Logger;
use omega_runtime::apply_memory_limit;

/// The gap every service-backed command reports.
const SERVICE_GAP: &str = "the probing service (internal/autosvc/service.go) is not ported yet";
/// The gap every client writer reports.
const WRITERS_GAP: &str =
    "the client writers (internal/autosvc/clients.go and friends) are not ported yet";

/// Stand-in for the probing service until `service.go` is ported.
///
/// Every method reports the gap; nothing is faked. `run_cycle` yields one
/// failed provider report so `once` exits 1 through the normal failure path,
/// and the media-fix entry points return an error for the same reason.
struct PendingService;

impl DaemonService for PendingService {
    fn run_cycle(&self) -> CycleReport {
        CycleReport {
            providers: vec![ProviderReport {
                id: "probing-service".to_string(),
                error: Some(SERVICE_GAP.to_string()),
                ..ProviderReport::default()
            }],
            timed_out: false,
        }
    }

    fn run_model_list_refresh(&self) {
        eprintln!("omega-auto-services: model list refresh: {SERVICE_GAP}");
    }

    fn run_limit_recheck(&self) {
        eprintln!("omega-auto-services: limit recheck: {SERVICE_GAP}");
    }

    fn run_media_fix(&self, _cfg: &MediaFixConfig) -> Result<i64, String> {
        Err(SERVICE_GAP.to_string())
    }

    fn run_media_fix_before(
        &self,
        _cfg: &MediaFixConfig,
        _deadline: Instant,
    ) -> Result<i64, String> {
        Err(SERVICE_GAP.to_string())
    }

    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// The writers Go's `writeClientConfigs` refreshes, in Go's order, each wired
/// to fail loudly until the writer modules are ported. `zed settings` keeps
/// Go's conditional (it only runs when Zed is enabled).
fn pending_writers() -> ClientWriters {
    const WRITERS: &[(&str, bool)] = &[
        ("crush rc", false),
        ("zed settings", true),
        ("codex config", false),
        ("hermes config", false),
        ("antigravity config", false),
        ("goose config", false),
        ("deepai-code config", false),
        ("claude config", false),
    ];
    ClientWriters {
        writers: WRITERS
            .iter()
            .map(|&(name, conditional)| ClientWriter {
                name,
                conditional,
                write: Box::new(|_cfg, _logger| Err(WRITERS_GAP.to_string())),
            })
            .collect(),
    }
}

fn main() {
    // Go: omega.ApplyMemoryLimit(os.Getenv("OMEGA_MEMORY_LIMIT_MIB")).
    let _ = apply_memory_limit(&std::env::var("OMEGA_MEMORY_LIMIT_MIB").unwrap_or_default());

    let args: Vec<String> = std::env::args().collect();
    let logger = Logger::default_logger();

    // Go dispatches install/uninstall before the config load; cli::main does
    // not wire them, so they are handled here, in the same position.
    if let Some(command) = args.get(1).map(String::as_str) {
        if command == "install" || command == "uninstall" {
            std::process::exit(omega_autosvc::installcmd::run_installer_command(
                command,
                &args[2..],
                &logger,
            ));
        }
        // configcmd.go has no Rust counterpart; fail honestly instead of
        // falling through to a usage error that hides the gap.
        if command == "config" {
            eprintln!(
                "omega-auto-services config: the config command (internal/autosvc/configcmd.go) is not ported yet"
            );
            std::process::exit(2);
        }
    }

    let surfaces = DaemonSurfaces {
        service: Arc::new(PendingService),
        writers: pending_writers(),
        bridge: None,
    };
    std::process::exit(omega_autosvc::cli::main(&args, surfaces));
}
