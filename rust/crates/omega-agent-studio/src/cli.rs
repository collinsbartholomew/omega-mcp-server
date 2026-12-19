//! The daemon's command line and run loop, ported from
//! `internal/autosvc/cli.go`.
//!
//! Three things live here:
//!
//! 1. **The command surface** ([`main`]): `run|once|status|feed|write-*|
//!    media-fix|config|providers|update|install|uninstall|version` plus `env`,
//!    `token`, `recover`, `agents`, `project` and `bridge`. The usage text is
//!    Go's, line for line, because operators and the docs quote it; `providers`
//!    is the one line the port had to add, because Go's `config set` cannot add
//!    a provider family (see [`crate::configcmd::providers_usage`]).
//! 2. **The run loop** ([`run_daemon`]): the six-input idle `select` — settings
//!    reload, limit recheck, self-update check, model-list refresh, media fix
//!    and the full cycle — with *nil-channel* gating when probing is off, a
//!    per-pass daemon lock (`daemon_pass`), provider-signature change
//!    detection that rewrites every client config, and the bridge started
//!    before the client-config writes so the port is unavailable for as little
//!    of startup as possible.
//! 3. **The logging and reporting helpers** ([`build_logger`],
//!    [`log_startup`], [`log_report`], [`provider_failures`],
//!    [`any_applied`]).
//!
//! ## Where Go's `select` is approximated
//!
//! Go's loop blocks in `select {}` over five tickers, two nil-able channels
//! and `ctx.Done()`, waking on whichever is ready. A std-only port has no
//! `select`, so the loop is one thread that:
//!
//! * computes the nearest wake-up deadline from the six intervals,
//! * blocks in [`std::sync::mpsc::Receiver::recv_timeout`] for at most that
//!   long (the settings-reload channel is a real `mpsc` receiver, exactly like
//!   Go's `chan settings.Settings`),
//! * and treats a nil-able input as a `None` that is skipped, which is what
//!   Go's nil channel does.
//!
//! The consequences are behavioural, not cosmetic, and are called out on
//! [`run_daemon`]: the deadline is recomputed after every pass (Go's
//! `Reset` calls), the media fix runs on its own thread instead of a
//! goroutine, and the shutdown check is a poll of a flag set by the signal
//! handler rather than a case in the `select`.
//!
//! `service.go` (the probing engine) and the client writers belong to later
//! milestones, so the loop talks to them through the [`DaemonService`] and
//! [`ClientWriters`] traits: the lock choreography, the gating and the reload
//! path are all real, and only the two halves behind the traits are stubbed.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use omega_logging::{Attr, Level, Logger};
use omega_version as version;

use crate::config::Config;
use crate::files;
use crate::mediafix::MediaFixConfig;

/// How often the idle loop checks whether a shutdown was asked for.
///
/// Go: the `ctx.Done()` case fires the instant the signal arrives. A std-only
/// loop polls, so the wake-up is quantised to this slice. The daemon's
/// shutdown path only logs and returns, so a 250 ms granularity is
/// behaviourally identical to Go's.
const SHUTDOWN_POLL_INTERVAL: Duration = Duration::from_millis(250);

/// One provider's report from a cycle.
///
/// Go: `type ProviderReport struct` (in `service.go`, which is a later
/// milestone). The fields the CLI and its tests read are declared here so the
/// loop and the failure accounting are the real ones; the producer is the
/// [`DaemonService`] a later milestone implements.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProviderReport {
    pub id: String,
    pub total: i64,
    pub available: i64,
    pub observed_available: i64,
    pub previous_available: i64,
    pub applied: bool,
    /// A provider that was not updated and kept its previous state: nothing
    /// was due, or it was transiently unavailable. Deferred providers are not
    /// failures.
    pub deferred: bool,
    pub reason: String,
    pub tier: String,
    /// The error text, or `None` when the provider succeeded.
    pub error: Option<String>,
}

/// The outcome of one probing cycle.
///
/// Go: `type CycleReport struct` (in `service.go`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CycleReport {
    pub providers: Vec<ProviderReport>,
    /// The cycle hit the probe deadline; completed probe results were applied.
    pub timed_out: bool,
}

/// What the daemon's probing engine must provide.
///
/// Go: `*Service` and its methods in `internal/autosvc/service.go`. The trait
/// is the port seam: M3 implements the lock choreography and the loop, and the
/// service itself arrives with its milestone. The method signatures mirror the
/// Go ones so the substitution is mechanical.
pub trait DaemonService: Send + Sync + 'static {
    /// Go: `service.RunCycle(ctx)`.
    fn run_cycle(&self) -> CycleReport;
    /// Go: `service.RunModelListRefresh(ctx)`.
    fn run_model_list_refresh(&self);
    /// Go: `service.RunLimitRecheck(ctx)`.
    fn run_limit_recheck(&self);
    /// Go: `service.RunMediaFix(ctx, cfg)` — acquires the single-sweep slot and
    /// returns the number of sessions fixed.
    fn run_media_fix(&self, cfg: &MediaFixConfig) -> Result<i64, String>;
    /// The same sweep bounded by a deadline: Go's `context.WithTimeout(ctx,
    /// cfg.MediaFix.Interval)` around the daemon's own call.
    fn run_media_fix_before(&self, cfg: &MediaFixConfig, deadline: Instant) -> Result<i64, String>;
    /// The monotonic clock the daemon schedules with.
    ///
    /// Go: `service.now()` (injectable so tests can pin the cycle timer).
    fn now(&self) -> Instant;
    /// Aborts in-flight upstream work when the daemon is stopping, so a
    /// SIGTERM does not wait out a provider timeout. Go's context passed into
    /// every service method cancels the HTTP client the same way. The default
    /// is a no-op for fakes.
    fn abort(&self) {}
    /// Builds a replacement service for reloaded settings. Returning
    /// `Ok(None)` keeps the current service (the test fakes' behaviour);
    /// production [`crate::service::Service`] returns a fresh one so a reload
    /// actually reaches probing, mirroring Go's `NewService` swap.
    fn rebuild(
        &self,
        _cfg: &Config,
        _logger: &Logger,
    ) -> Result<Option<Arc<dyn DaemonService>>, String> {
        Ok(None)
    }
    /// Lets a test see which concrete service came back from a rebuild.
    /// Every implementor returns `self`.
    fn as_any(&self) -> &dyn std::any::Any;
}

/// Where the client configs are written.
///
/// Go: the eight exported writers (`WriteCrushrc`, `WriteZedSettings`, ...) in
/// `clients.go` and friends. Each entry is one writer with the name the log
/// lines use, so a broken config is reported with the same words Go uses.
pub type WriterFn = Box<dyn Fn(&Config, &Logger) -> Result<(), String> + Send + Sync>;

/// One client writer with its log name.
///
/// Go: the literal sequence in `writeClientConfigs`.
pub struct ClientWriter {
    /// The name the Error-severity log line carries ("crush rc",
    /// "zed settings", ...).
    pub name: &'static str,
    /// Whether this writer runs only when the corresponding client is
    /// enabled (Zed).
    pub conditional: bool,
    pub write: WriterFn,
}

/// The writers the da refreshes after a cycle.
///
/// Go: `writeClientConfigs`' body, order included.
pub struct ClientWriters {
    pub writers: Vec<ClientWriter>,
}

impl ClientWriters {
    /// A registry with no writers: the daemon logs and carries on until a
    /// later milestone fills it in.
    pub fn empty() -> Self {
        Self {
            writers: Vec::new(),
        }
    }

    /// Refreshes the downstream client configs, logging every failure at Error
    /// level so a broken client config does not persist silently.
    ///
    /// Go: `func writeClientConfigs(cfg Config, logger *slog.Logger) error`.
    /// Returns the first failure, exactly like Go, because the `once` command
    /// turns it into a non-zero exit while the daemon's periodic rewrites are
    /// non-fatal (a cycle must not die because one client config is
    /// unreadable).
    pub fn write_all(&self, cfg: &Config, logger: &Logger) -> Result<(), String> {
        // Every writer runs; a failure is recorded and the loop continues.
        //
        // Returning on the first error meant one unreadable client config froze
        // every writer AFTER it in the list, for the life of the process. In the
        // daemon's periodic path that is a silent stall: a single bad config meant
        // no client further down was ever refreshed again, with one Error line per
        // cycle and nothing saying the fleet had stopped being maintained.
        //
        // A client that cannot be written is that client's problem, and the
        // operator is told which. The remaining clients are independent of it and
        // must still be kept current.
        let mut failures: Vec<&str> = Vec::new();
        for writer in &self.writers {
            if writer.conditional && !cfg.zed_enabled {
                continue;
            }
            if let Err(error) = (writer.write)(cfg, logger) {
                logger.error(
                    "client config write failed",
                    &[
                        Attr::string("client", writer.name),
                        Attr::string("error", error.clone()),
                    ],
                );
                failures.push(writer.name);
            }
        }
        if failures.is_empty() {
            return Ok(());
        }
        Err(format!(
            "{} client config(s) could not be written: {}",
            failures.len(),
            failures.join(", ")
        ))
    }
}

/// The in-process bridge the daemon can serve alongside its probing.
///
/// Go: `bridgecmd.go` (`startBridge`, `bridgeConfig`, `bridge.New`). The
/// crate that owns the bridge arrives with its milestone; the seam keeps the
/// ordering this daemon depends on: the catalog is built from local state and
/// the listener binds only after it, because a bridge that answers "unknown
/// model" for a model whose entry is already on disk is worse than one that
/// binds a few milliseconds later.
pub trait BridgeRuntime: Send + Sync + 'static {
    /// Builds the served catalog from the daemon's persisted state files.
    ///
    /// Go: `server.RefreshCatalog(ctx)`.
    fn refresh_catalog(&self) -> Result<(), String>;
    /// Serves the catalog the last cycle wrote, with no provider traffic.
    ///
    /// Called before [`BridgeRuntime::refresh_catalog`] so the listener binds
    /// already knowing the models. Without it a restart served an empty catalog
    /// and a client asking for a model it had been configured with was told
    /// `unknown model` until the fetch finished.
    fn seed_catalog_from_state(&self);
    /// Binds the listener and serves until the returned guard is dropped.
    ///
    /// Go: `server.Run(ctx)`.
    fn serve(&self) -> Result<(), String>;
    /// Tells the accept loop to return, so the listener closes and the port is
    /// released instead of hanging until the next client or a `kill -9`.
    ///
    /// Go: the `ctx.Done()` side of `server.Run(ctx)`.
    fn stop(&self);

    /// Clears the stop flags so the same runtime can serve again.
    ///
    /// A stopped runtime can never serve twice: the accept loop's condition is
    /// already false, so it binds, returns `Ok`, and the listener goes with it.
    /// The config-reload path hands the SAME runtime to a new thread, because
    /// `surfaces.bridge.clone()` clones the `Arc` rather than the server — so
    /// without this the "restart" is a permanent kill, and it fires about 250 ms
    /// after every start because the reload watcher's first poll always reports a
    /// change.
    fn restart(&self);
    /// Builds a fresh runtime from the reloaded configuration.
    ///
    /// The production runtime returns one built from `cfg`, because the
    /// runtime the daemon started with has been stopped by this point and
    /// cannot be reused; a runtime that cannot rebuild (the test fakes)
    /// returns `None` and the daemon falls back to reusing it.
    fn rebuild(&self, _cfg: &Config) -> Option<Arc<dyn BridgeRuntime>> {
        None
    }
}

/// How long a stop path waits for one worker thread before detaching it, so a
/// stop stays inside systemd's eight-second SIGTERM window even if a thread is
/// stuck in an OS call cancellation cannot reach. The process exits when the
/// main thread returns, so a detached worker cannot outlive the process.
pub(crate) const JOIN_BUDGET: Duration = Duration::from_secs(2);

/// Joins `handle` while it finishes inside `budget`, otherwise detaches it.
/// Returns whether the thread finished and was joined.
pub(crate) fn join_with_budget(handle: JoinHandle<()>, budget: Duration) -> bool {
    let deadline = Instant::now() + budget;
    while !handle.is_finished() {
        if Instant::now() >= deadline {
            drop(handle);
            return false;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = handle.join();
    true
}

/// The bridge behind a `run` command.
///
/// Go: `startBridge(ctx, cfg, logger) context.CancelFunc`.
pub struct StartedBridge {
    running: Arc<AtomicBool>,
    /// The runtime the thread serves through, kept so `stop` can end the
    /// serve loop. The `running` flag alone cannot: the thread reads it
    /// once, before `serve`, and the accept loop inside checks no other
    /// flag but the runtime's own stop. Without this field a stop that
    /// lands while the bridge is serving joins a thread that can never
    /// finish — the deadlock that froze a running daemon's first settings
    /// reload, which is how one deployment stopped applying config, stopped
    /// probing and stopped discovering providers while its bridge kept
    /// serving the stale catalog.
    runtime: Option<Arc<dyn BridgeRuntime>>,
    /// The catalog fetch thread, kept so `stop` can join it instead of
    /// detaching it to keep fetching after the bridge is gone. It is stopped
    /// by the runtime's own stop aborting the server's upstream pool.
    fetch: Option<JoinHandle<()>>,
    handle: Option<JoinHandle<()>>,
}

impl StartedBridge {
    /// Stops the bridge and waits (bounded) for its threads, the way Go's
    /// cancel function followed by a goroutine exit does.
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::SeqCst);
        // The flag stops the thread only before it serves; once inside the
        // accept loop, the runtime's own stop is what returns it. Go's
        // cancel function reaches the server through the context; this is
        // the port's equivalent reach.
        if let Some(runtime) = &self.runtime {
            runtime.stop();
        }
        if let Some(fetch) = self.fetch.take() {
            join_with_budget(fetch, Duration::from_secs(1));
        }
        if let Some(handle) = self.handle.take() {
            join_with_budget(handle, JOIN_BUDGET);
        }
    }
}

/// Starts the bridge when it is enabled, and returns the guard that stops it.
///
/// Go: `func startBridge(ctx context.Context, cfg Config, logger *slog.Logger)
/// context.CancelFunc`. A disabled bridge returns a no-op cancel, exactly like
/// Go's `return func() {}`.
pub fn start_bridge(
    cfg: &Config,
    logger: &Arc<Logger>,
    runtime: Option<Arc<dyn BridgeRuntime>>,
) -> StartedBridge {
    if !cfg.bridge_enabled {
        return StartedBridge {
            running: Arc::new(AtomicBool::new(true)),
            runtime: None,
            fetch: None,
            handle: None,
        };
    }
    let Some(runtime) = runtime else {
        logger.warn(
            "bridge is enabled but no bridge runtime is installed; the daemon runs without it",
            &[],
        );
        return StartedBridge {
            running: Arc::new(AtomicBool::new(true)),
            runtime: None,
            fetch: None,
            handle: None,
        };
    };
    let running = Arc::new(AtomicBool::new(true));
    let runtime = Arc::clone(&runtime);
    // The guard keeps a handle on the runtime so `stop` can reach the serve
    // loop; the clone above belongs to the thread.
    let guard_runtime = Arc::clone(&runtime);
    let cfg = cfg.clone();
    let logger = Arc::clone(logger);

    // The listener binds FIRST and the catalog is fetched alongside it,
    // not before it.
    //
    // The old order built the catalog and then bound. That read as
    // tidiness — a client asking immediately gets a populated catalog
    // rather than an empty one — and it cost far more than it bought.
    // The fetch asks the provider for every account's model list, so it
    // is slow, and on a config reload the sequence is: stop the old
    // bridge (which closes the listener), start a new one (which does not
    // bind until the fetch finishes). Anything that made the fetch fail
    // or take minutes left the process running, systemd reporting a
    // healthy unit, and every client on a refused connection.
    //
    // That is exactly what the operator saw, and it is what the thread
    // ceiling turned into: the fetch spawns a thread per account, the
    // unit carries TasksMax=64, and past the ceiling the OS refuses.
    // Binding first means a client that asks during the fetch gets the
    // catalog already on disk from the last cycle, which is a real answer
    // rather than a closed port. Rule 36 asks for instant startup and
    // rule 11 asks the bridge to answer rather than fail silently; this
    // ordering is the one that does both.
    let fetch = {
        let fetch_flag = Arc::clone(&running);
        let fetch_runtime = Arc::clone(&runtime);
        let bind_logger = Arc::clone(&logger);
        let bind_cfg = cfg.clone();
        std::thread::Builder::new()
            .name("omega-bridge-catalog".to_string())
            .spawn(move || {
                if !fetch_flag.load(Ordering::SeqCst) {
                    return;
                }
                // Serve what the last cycle learned BEFORE asking anyone.
                // The daemon writes its probe results to disk and exits; the
                // next start reads them back.
                fetch_runtime.seed_catalog_from_state();
                match fetch_runtime.refresh_catalog() {
                    Ok(()) => bind_logger.info(
                        "bridge catalog refreshed",
                        &[num("port", bind_cfg.bridge_port)],
                    ),
                    Err(error) => bind_logger.warn(
                        "bridge catalog refresh failed; serving the catalog on disk",
                        &[Attr::string("error", error)],
                    ),
                }
            })
            .ok()
    };
    let serve_flag = Arc::clone(&running);
    let serve_cfg = cfg.clone();
    let serve_logger = Arc::clone(&logger);
    let handle = std::thread::Builder::new()
        .name("omega-bridge".to_string())
        .spawn(move || {
            // A runtime that was stopped cannot serve again when the reload
            // path falls back to reusing one (`surfaces.bridge.clone()` clones
            // the `Arc`). Clear the stop flags so a reused runtime serves
            // instead of binding and returning immediately.
            runtime.restart();
            serve_logger.info(
                "bridge started",
                &[
                    Attr::string("bind", serve_cfg.bridge_bind.clone()),
                    num("port", serve_cfg.bridge_port),
                ],
            );
            if !serve_flag.load(Ordering::SeqCst) {
                return;
            }
            if let Err(error) = runtime.serve() {
                serve_logger.error("bridge stopped", &[Attr::string("error", error)]);
            }
        })
        .ok();
    StartedBridge {
        running,
        runtime: Some(guard_runtime),
        fetch,
        handle,
    }
}

/// Watches the daemon's shutdown flag and aborts the current service's
/// in-flight upstream work the moment it is set. The main loop only observes
/// shutdown between passes, and a pass can be blocked inside one HTTP call for
/// the provider timeout; this thread closes that gap so SIGTERM completes
/// inside the unit's stop window. It also follows a service replaced by a
/// settings reload.
struct ShutdownWatcher {
    stop: Option<Sender<()>>,
    handle: Option<JoinHandle<()>>,
    service: Arc<Mutex<Arc<dyn DaemonService>>>,
}

impl ShutdownWatcher {
    fn spawn(service: Arc<dyn DaemonService>, shutdown: &'static AtomicBool) -> Self {
        let current = Arc::new(Mutex::new(service));
        let observer = Arc::clone(&current);
        let (stop_tx, stop_rx) = channel::<()>();
        let handle = std::thread::Builder::new()
            .name("omega-shutdown-watch".to_string())
            .spawn(move || {
                loop {
                    if shutdown.load(Ordering::SeqCst) {
                        let service = observer
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .clone();
                        service.abort();
                        return;
                    }
                    match stop_rx.recv_timeout(Duration::from_millis(25)) {
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                }
            })
            .ok();
        ShutdownWatcher {
            stop: Some(stop_tx),
            handle,
            service: current,
        }
    }

    fn replace(&self, service: Arc<dyn DaemonService>) {
        *self
            .service
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = service;
    }

    fn current(&self) -> Arc<dyn DaemonService> {
        self.service
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn finish(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(handle) = self.handle.take() {
            join_with_budget(handle, Duration::from_millis(500));
        }
    }
}

/// The threads and guards one daemon run owns, stopped on every return path
/// (shutdown, reload-channel disconnect, or a panic) rather than only the
/// happy path. Before this guard the daemon returned its bridge and media
/// thread without stopping them: the bridge kept listening after the loop
/// exited, and the detached media sweep could still write sessions after the
/// stop request.
struct DaemonResources {
    bridge: Option<StartedBridge>,
    media_thread: Option<JoinHandle<()>>,
    watcher: ShutdownWatcher,
    shutdown: &'static AtomicBool,
}

impl DaemonResources {
    fn set_service(&self, service: Arc<dyn DaemonService>) {
        self.watcher.replace(service);
    }
}

impl Drop for DaemonResources {
    fn drop(&mut self) {
        if self.shutdown.load(Ordering::SeqCst) {
            self.watcher.current().abort();
        }
        if let Some(mut bridge) = self.bridge.take() {
            bridge.stop();
        }
        if let Some(handle) = self.media_thread.take() {
            join_with_budget(handle, Duration::from_secs(1));
        }
        self.watcher.finish();
    }
}

/// One pass of the idle loop, under the daemon lock.
///
/// Go:
///
/// ```go
/// daemonPass := func(what string, fn func()) {
///     passLock, err := acquireLockWait(currentCfg.LockFile, 30*time.Second)
///     if err != nil {
///         logger.Warn("skipping pass: could not acquire the daemon lock", "pass", what, "error", err)
///         return
///     }
///     defer passLock.Unlock()
///     fn()
/// }
/// ```
///
/// The daemon deliberately does not hold the lock while idle so the periodic
/// `once` sync can take it; each pass takes it for its own duration and
/// releases it before the loop blocks again.
fn daemon_pass(
    cfg: &Config,
    logger: &Logger,
    what: &str,
    shutdown: &AtomicBool,
    body: &mut dyn FnMut(),
) {
    let mut lock =
        match files::acquire_lock_wait_cancellable(&cfg.lock_file, files::PASS_LOCK_WAIT, shutdown)
        {
            Ok(lock) => lock,
            Err(files::LockError::Cancelled) => return,
            Err(error) => {
                logger.warn(
                    "skipping pass: could not acquire the daemon lock",
                    &[
                        Attr::string("pass", what),
                        Attr::string("error", error.to_string()),
                    ],
                );
                return;
            }
        };
    if shutdown.load(Ordering::SeqCst) {
        let _ = lock.unlock();
        return;
    }
    body();
    let _ = lock.unlock();
}

/// Runs the media fix sweep under the sweep slot and the daemon lock.
///
/// Go: the `runMediaFix` closure inside `runCommand`, which:
/// * claims the single-sweep slot (`AcquireMediaFix`) and leaves it alone when
///   it cannot — a sweep that waited for a previous one must not release a lock
///   it never held,
/// * waits 30 s for the daemon lock (the daemon is idle between passes and the
///   periodic sync pass needs the lock then),
/// * bounds the sweep with the media-fix interval so a large home or a locked
///   database cannot hold the lock indefinitely.
fn run_media_fix_pass(
    cfg: &Config,
    logger: &Logger,
    service: &dyn DaemonService,
    sweep_slot: &Mutex<bool>,
    shutdown: &AtomicBool,
) {
    if !cfg.media_fix.enabled || shutdown.load(Ordering::SeqCst) {
        return;
    }
    {
        // Go: `if !svc.AcquireMediaFix() { return }` — a TryLock.
        let mut slot = sweep_slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !*slot {
            return;
        }
        *slot = false;
    }
    let sweep_lock =
        match files::acquire_lock_wait_cancellable(&cfg.lock_file, files::PASS_LOCK_WAIT, shutdown)
        {
            Ok(lock) => lock,
            Err(files::LockError::Cancelled) => {
                *sweep_slot
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
                return;
            }
            Err(error) => {
                logger.warn(
                    "skipping the session sweep: could not acquire the daemon lock",
                    &[Attr::string("error", error.to_string())],
                );
                *sweep_slot
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
                return;
            }
        };
    if shutdown.load(Ordering::SeqCst) {
        drop(sweep_lock);
        *sweep_slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
        return;
    }
    // Go: `sweepCtx, stopSweep := context.WithTimeout(ctx, cfg.MediaFix.Interval)`.
    let deadline = Instant::now() + cfg.media_fix.interval;
    let fixed = service.run_media_fix_before(&cfg.media_fix, deadline);
    drop(sweep_lock);
    *sweep_slot
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
    match fixed {
        Ok(0) => {}
        Ok(count) => logger.info(
            "media-fix: stripped images from sessions",
            &[num("sessions", count)],
        ),
        Err(error) => logger.warn("media-fix failed", &[Attr::string("error", error)]),
    }
}

/// Counts providers whose cycle genuinely failed.
///
/// Go: `func providerFailures(report CycleReport) int`. A deferred provider
/// (nothing due, or transiently unavailable with its previous allowlist kept)
/// is not a failure: counting those made every overloaded pass fail the sync
/// unit even though the cycle did exactly what it should.
pub fn provider_failures(report: &CycleReport) -> i64 {
    let mut count = 0;
    for provider in &report.providers {
        if provider.error.is_some() && !provider.applied && !provider.deferred {
            count += 1;
        }
    }
    count
}

/// Reports whether the cycle applied at least one provider update.
///
/// Go: `func anyApplied(report CycleReport) bool`.
pub fn any_applied(report: &CycleReport) -> bool {
    report.providers.iter().any(|provider| provider.applied)
}

/// Prints one line per provider from the cycle.
///
/// Go: `func logReport(report CycleReport, logger *slog.Logger)`.
pub fn log_report(report: &CycleReport, logger: &Logger) {
    if report.timed_out {
        logger.warn(
            "cycle hit the probe deadline; completed probe results were applied",
            &[],
        );
    }
    for provider in &report.providers {
        let mut attrs = vec![
            Attr::string("provider", provider.id.clone()),
            num("total", provider.total),
            num("available", provider.available),
            num("observed", provider.observed_available),
            num("previous", provider.previous_available),
            flag("applied", provider.applied),
            Attr::string("reason", provider.reason.clone()),
            Attr::string("tier", provider.tier.clone()),
        ];
        if let Some(error) = &provider.error {
            attrs.push(Attr::string("error", error.clone()));
        }
        logger.info("provider report", &attrs);
    }
}

/// Reports the effective configuration so a misconfigured daemon is obvious
/// from the first lines of the log.
///
/// Go: `func logStartup(cfg Config, logger *slog.Logger)`.
pub fn log_startup(cfg: &Config, logger: &Logger) {
    logger.info(
        "service started",
        &[
            Attr::string("settings", cfg.settings_path.clone()),
            Attr::string("interval", cfg.interval.as_secs().to_string()),
            Attr::string(
                "model_list_refresh",
                cfg.model_list_refresh_interval.as_secs().to_string(),
            ),
            Attr::string("probe_timeout", cfg.probe_timeout.as_secs().to_string()),
            Attr::string(
                "provider_timeout",
                cfg.provider_timeout.as_secs().to_string(),
            ),
            Attr::string("models_timeout", cfg.models_timeout.as_secs().to_string()),
            num("concurrency", cfg.concurrency),
            num("max_probe_concurrency", cfg.max_probe_concurrency),
            Attr::string("reload_interval", cfg.reload_interval.as_secs().to_string()),
            flag("probing", cfg.probing_enabled),
            num("providers", cfg.providers.len() as i64),
        ],
    );
    for warning in &cfg.warnings {
        logger.warn(
            "provider discovery",
            &[Attr::string("warning", warning.clone())],
        );
    }
}

/// Applies the configured log level and destination (stderr, stdout, or a file
/// path).
///
/// Go: `func buildLogger(cfg Config, fallback *slog.Logger) (*slog.Logger,
/// io.Closer)`. The Go version writes text; this port keeps the crate's JSON
/// handler, which is the logging port's own decision (RUST-PORT-PLAN.md §5.1).
pub fn build_logger(
    cfg: &Config,
    fallback: &Logger,
) -> (Arc<Logger>, Option<Arc<Mutex<std::fs::File>>>) {
    let level = match cfg.logging.level.trim().to_lowercase().as_str() {
        "debug" => Level::Debug,
        "warn" | "warning" => Level::Warn,
        "error" => Level::Error,
        _ => Level::Info,
    };
    let output = cfg.logging.output.trim();
    match output {
        "" | "stderr" => (Arc::new(Logger::new(level, std::io::stderr())), None),
        "stdout" => (
            Arc::new(Logger::new(level, |line: &str| {
                let stdout = std::io::stdout();
                let mut handle = stdout.lock();
                let _ = handle.write_all(line.as_bytes());
                let _ = handle.flush();
            })),
            None,
        ),
        path => match std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            Ok(file) => {
                let file = Arc::new(Mutex::new(file));
                let sink = Arc::clone(&file);
                (
                    Arc::new(Logger::new(level, move |line: &str| {
                        if let Ok(mut handle) = sink.lock() {
                            let _ = handle.write_all(line.as_bytes());
                        }
                    })),
                    Some(file),
                )
            }
            Err(error) => {
                fallback.warn(
                    "could not open log file; using stderr",
                    &[
                        Attr::string("path", path.to_string()),
                        Attr::string("error", error.to_string()),
                    ],
                );
                (Arc::new(Logger::new(level, std::io::stderr())), None)
            }
        },
    }
}

/// The command surface's usage text, Go's line for line.
///
/// Go: `func usage()`.
pub fn usage() {
    let lines = [
        "usage: omega-auto-services <run|once|status|feed|write-rc|write-crushrc|write-zed|write-codex|write-hermes|write-antigravity|write-goose|write-deepai|env|token|recover|agents|project|config|providers|bridge|media-fix|update|install|uninstall|version>",
        "  run          refresh model allowlists continuously (includes media-fix)",
        "  once         refresh once and exit",
        "  status       print the last cycle status",
        "  feed         start the model feed HTTP server for Omega Production MCP integration",
        "  write-rc     regenerate Crush allowlists from current state (no API calls)",
        "  write-crushrc regenerate the managed Crush provider block (no API calls)",
        "  write-zed    populate Zed settings.json from the Crush allowlists (no API calls)",
        "  write-codex  populate Codex config.toml providers (no API calls)",
        "  write-hermes populate Hermes config.yaml providers + .env credentials",
        "  write-antigravity register the Omega MCP in Antigravity mcp_config.json",
        "  write-goose  write goose custom_providers JSON files (no API calls)",
        "  write-deepai refresh the deepai-code pi agent config (models.json + auth.json, no API calls)",
        "  env          manage environment credentials",
        "    refresh    re-export every managed credential for the current user",
        "  token        print one credential for the config writers (Codex auth.command)",
        "  recover      revert every managed client config to its backup and turn the MCP off",
        "  agents       list the permanent roster of named agents and run one turn through a chosen agent",
        "  project      inspect or edit per-project configuration",
        "  config       inspect or edit the settings file (init, show, get, set, unset, validate)",
        "  providers    add a provider family to the settings file (add --prefix <PREFIX> --base-url <URL> --wire-api <chat|responses>)",
        "  bridge       run the OpenAI/Gemini-compatible provider bridge or its MCP server",
        "  media-fix    strip base64 images from Crush session history to prevent 422 errors",
        "  update       check, apply or describe self-updates",
        "  install      install the daemon as a privileged system service (--dry-run to preview)",
        "  uninstall    remove the installed service",
        "  version      print the build version and platform",
    ];
    let mut stderr = std::io::stderr().lock();
    for line in lines {
        let _ = writeln!(stderr, "{}", line);
    }
}

/// A numeric attribute.
///
/// Go: `slog.Int(key, value)` — the rendered JSON text is the number itself,
/// which is what `omega_logging::Attr` carries.
fn num(key: &str, value: i64) -> Attr {
    Attr {
        key: key.to_string(),
        value: value.to_string(),
    }
}

/// A boolean attribute.
///
/// Go: `slog.Bool(key, value)`.
fn flag(key: &str, value: bool) -> Attr {
    Attr {
        key: key.to_string(),
        value: value.to_string(),
    }
}

/// The daemon's surfaces: the probing service, the client writers and the
/// optional bridge runtime.
///
/// Go passes these around as package-level constructors; the Rust port injects
/// them so the CLI can be tested without a live provider.
pub struct DaemonSurfaces {
    pub service: Arc<dyn DaemonService>,
    pub writers: ClientWriters,
    pub bridge: Option<Arc<dyn BridgeRuntime>>,
}

/// The CLI entry point. Returns the process exit code.
///
/// Go: `func Main(args []string) int`. The dispatch order is Go's: `config`,
/// `version`, `install`/`uninstall`, `register`, `recover`, `agents`,
/// `env refresh` and `token` are handled before the switch that loads the
/// configuration, so those commands do not need a valid provider setup.
pub fn main(args: &[String], surfaces: DaemonSurfaces) -> i32 {
    let logger = Arc::new(Logger::default_logger());
    if args.len() < 2 {
        usage();
        return 2;
    }
    let command = args[1].as_str();
    let rest = &args[2..];

    if command == "version" {
        println!("{} {}", version::string(), version::platform());
        return 0;
    }
    // `providers add` edits the settings file and nothing else, so it runs
    // before the configuration load: an operator whose settings do not load yet
    // must still be able to add the family that fixes them, exactly like Go's
    // `install`/`config`, which are dispatched ahead of the switch for the same
    // reason. `omega-cmd-auto-services` mirrors the dispatch so the daemon's own
    // entry point cannot refuse the command; `cli::main` handles it here so the
    // command surface is complete from this entry point too.
    if command == "providers" {
        return crate::configcmd::run_providers_command(rest, &logger);
    }
    // `register` stores provider keys in the managed keys file and rewrites
    // every client config from the accounts they define. It runs before the
    // configuration load, like Go's dispatch order: an operator whose settings
    // do not load yet must still be able to register the key that fixes them.
    if command == "register" {
        return crate::register::run_register_command(rest, &logger);
    }
    // `recover` reverts every managed client config to its backup and turns the
    // MCP off, which is what the installer's recovery units exec after a
    // force-killed daemon. It runs before the configuration load for the same
    // reason `register` does: a settings file the daemon cannot parse is
    // exactly the state this command exists to repair.
    if command == "recover" {
        // The settings are read directly rather than through the daemon Config,
        // because a config that does not parse is exactly the state this
        // command exists to repair: the target list and the MCP toggle are both
        // read from the settings document, and a file that cannot be read at all
        // still recovers, with no targets resolved from it.
        let settings_path = omega_settings::settings_path(&crate::env::default_lookup());
        let mut settings =
            match omega_settings::load(&settings_path, &*crate::env::default_lookup()) {
                Ok(settings) => settings,
                Err(error) => {
                    logger.error("configuration error", &[Attr::string("error", error)]);
                    return 2;
                }
            };
        return crate::recover::run_recover_command(rest, &mut settings, &settings_path, &logger);
    }
    // The permanent roster of named agents. Go's runAgentsCommand needs the
    // daemon configuration too, so it sits beside recover among the commands
    // that load what they need themselves rather than in the pre-load group.
    if command == "agents" {
        return crate::agents::run_agents_command(rest, &logger);
    }
    // The recovery registry: detect every documented failure class in a
    // client's config, repair the ones that client's own behaviour licenses, and
    // report the rest with the operator's action. Dispatched beside recover,
    // because a settings file the daemon cannot parse is exactly a state this
    // command exists to report on.
    if command == "repair" {
        return crate::recovery::runner::run_repair_command(rest, &logger);
    }
    // `env refresh` re-exports every managed credential for the current user.
    // It needs the configuration but no valid provider setup, so it is handled
    // with the commands that run before the switch, like Go does.
    if command == "env" && rest.first().map(String::as_str) == Some("refresh") {
        let cfg = match Config::load() {
            Ok(cfg) => cfg,
            Err(error) => {
                logger.error("configuration error", &[Attr::string("error", error)]);
                return 2;
            }
        };
        let lookup = crate::env::default_lookup();
        return crate::envrefresh::run_env_refresh_command(&cfg, &logger, &*lookup);
    }
    // The token command writes the credential to stdout only, so a client can
    // capture it directly.
    if command == crate::token::TOKEN_COMMAND_NAME {
        let cfg = match Config::load() {
            Ok(cfg) => cfg,
            Err(error) => {
                eprintln!("configuration error: {error}");
                return 2;
            }
        };
        if let Err(error) = cfg.clone().validate() {
            eprintln!("configuration validation failed: {error}");
            return 2;
        }
        return crate::token::run_token_command(rest, &cfg);
    }

    match command {
        "run" | "once" | "status" | "feed" | "write-rc" | "write-crushrc" | "write-zed"
        | "write-codex" | "write-hermes" | "write-antigravity" | "write-goose" | "write-deepai"
        | "write-claude" | "project" | "media-fix" | "update" | "bridge" => {}
        "help" | "-h" | "--help" => {
            usage();
            return 0;
        }
        _ => {
            usage();
            return 2;
        }
    }

    let mut cfg = match Config::load() {
        Ok(cfg) => cfg,
        Err(error) => {
            logger.error("configuration error", &[Attr::string("error", error)]);
            return 2;
        }
    };
    if let Err(error) = cfg.validate() {
        logger.error(
            "configuration validation failed",
            &[Attr::string("error", error)],
        );
        return 2;
    }
    let (logger, _log_closer) = build_logger(&cfg, &logger);
    let logger = logger;
    for warning in &cfg.warnings {
        logger.warn(
            "provider discovery",
            &[Attr::string("warning", warning.clone())],
        );
    }

    if command == "status" {
        // Go: `printStatus(cfg.StatusFile, os.Stdout)`, whose failure is
        // reported on stderr and exits 1.
        let stdout = std::io::stdout();
        let mut handle = stdout.lock();
        if let Err(error) = crate::status::print_status(&cfg.status_file, &mut handle) {
            eprintln!("{error}");
            return 1;
        }
        return 0;
    }
    if command == "feed" {
        if cfg.model_feed.auth_token.trim().is_empty() {
            logger.error(
                "model feed auth token is not set; configure feed.auth_token in the settings file (or OMEGA_MODEL_FEED_AUTH_TOKEN) before starting the feed server",
                &[],
            );
            return 1;
        }
        // Go: `ctx, stop := signal.NotifyContext(...)` around the feed's
        // `ListenAndServe`. The feed serves until the process is signalled,
        // so the same handlers the daemon's idle loop polls are installed
        // here: SIGINT/SIGTERM set the flag `feedcmd`'s accept loop checks.
        install_signal_handlers();
        return crate::feedcmd::run_feed_command(&cfg, &logger, &SHUTDOWN_REQUESTED);
    }
    if command == "project" {
        // Go: `runProjectCommand(args[2:], cfg, logger)`. The lookup is the
        // process environment (plus the keys file and the shell rc for
        // credential variables), exactly like `env refresh` above; the stream
        // is the writer the tests replace.
        let lookup = crate::env::default_lookup();
        let mut stdout = std::io::stdout();
        return crate::projectcmd::run_project_command(rest, &cfg, &logger, &mut stdout, &*lookup);
    }
    if command == "bridge" {
        // `bridge mcp` is the one MCP instance every client joins, so it is
        // dispatched before the HTTP bridge's own setup: it binds its own port
        // and needs no catalog, and starting it through the bridge's path
        // would build a catalog for nothing.
        if rest.first().map(String::as_str) == Some("mcp") {
            let mut stderr = std::io::stderr();
            return crate::bridgemcp::run_bridge_mcp_command(
                rest,
                &cfg,
                &logger,
                &mut stderr,
                &SHUTDOWN_REQUESTED,
            );
        }
        // The standalone bridge command: bind the listener and serve until the
        // process is signalled. The daemon's `run` path starts the same bridge
        // in-process beside the cycle work; this is the surface for an operator
        // who wants the bridge alone, or to debug it without the daemon.
        //
        // The catalog refresh is deliberately off the bind path: the bind
        // happens in `serve`, local state is served while the fetch lands, and
        // nothing waits on a provider to make the port available.
        if !cfg.bridge_enabled {
            logger.warn("bridge is disabled in settings; nothing to serve", &[]);
            return 1;
        }
        if cfg.bridge_token.trim().is_empty() && !cfg.bridge_allow_anonymous {
            logger.error(
                "bridge refusing to start: no auth token configured (set bridge.auth_token, or bridge.allow_anonymous on a trusted host)",
                &[],
            );
            return 1;
        }
        let Some(runtime) = surfaces.bridge else {
            logger.error(
                "bridge is enabled but no bridge runtime is installed; this binary cannot serve it",
                &[],
            );
            return 1;
        };
        install_signal_handlers();
        // SIGTERM/SIGINT set the flag; this watcher is what actually stops the
        // accept loop, exactly the role `run` gives its bridge guard. Without
        // it the standalone bridge would sit in `serve` forever.
        {
            let stop_runtime = Arc::clone(&runtime);
            let _ = std::thread::Builder::new()
                .name("omega-bridge-stop".to_string())
                .spawn(move || {
                    while !SHUTDOWN_REQUESTED.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(25));
                    }
                    stop_runtime.stop();
                });
        }
        let bind = format!("{}:{}", cfg.bridge_bind, cfg.bridge_port);
        {
            let refresh_runtime = Arc::clone(&runtime);
            let refresh_logger = Arc::clone(&logger);
            let _ = std::thread::Builder::new()
                .name("omega-bridge-catalog".to_string())
                .spawn(move || {
                    // A catalog refresh that could not reach the provider leaves the
                    // persisted roster served: the bridge answers with the models it
                    // already knows rather than refusing to serve.
                    match refresh_runtime.refresh_catalog() {
                        Ok(()) => refresh_logger
                            .info("bridge catalog refreshed", &[Attr::string("bind", bind)]),
                        Err(error) => refresh_logger.warn(
                            "bridge catalog refresh failed; serving the persisted roster",
                            &[Attr::string("error", error)],
                        ),
                    }
                });
        }
        logger.info(
            "bridge started",
            &[
                Attr::string("bind", cfg.bridge_bind.clone()),
                num("port", cfg.bridge_port),
            ],
        );
        // The bridge serves on this thread: a second one would only add a
        // handoff, and the accept loop returns as soon as it is stopped.
        if let Err(error) = runtime.serve() {
            logger.error("bridge stopped", &[Attr::string("error", error)]);
            return 1;
        }
        logger.info("bridge stopped", &[]);
        return 0;
    }
    if command == "update" {
        return crate::updatecmd::run_update_command(rest, &cfg, &logger);
    }
    if command == "media-fix" {
        // Go: `withLock(cfg, func() error { ... RunMediaFix ... })`, whose
        // failure is logged at Error level and exits 1.
        let result = files::with_lock(&cfg, &mut || {
            let service: &dyn DaemonService = surfaces.service.as_ref();
            service.run_media_fix(&cfg.media_fix).map(|_| ())
        });
        if let Err(error) = result {
            logger.error("media-fix failed", &[Attr::string("error", error)]);
            return 1;
        }
        logger.info("media-fix complete", &[]);
        return 0;
    }
    if command == "write-rc" || command.starts_with("write-") {
        let writers = surfaces.writers;
        let name = command.to_string();
        let result = files::with_lock(&cfg, &mut || writers.write_all(&cfg, &logger));
        if let Err(error) = result {
            logger.error(&format!("{} failed", name), &[Attr::string("error", error)]);
            return 1;
        }
        return 0;
    }

    run_command(command, cfg, logger, surfaces)
}

/// Runs one pass (`once`) or the daemon (`run`).
///
/// Go: `func runCommand(mode string, cfg Config, logger *slog.Logger) error`.
///
/// The lock semantics differ per mode on purpose: a second daemon must fail
/// fast (systemd restarts it anyway), while the `once` pass is the periodic
/// sync and must wait for an in-flight daemon sweep or model-list refresh
/// instead of failing the unit, because probing is its whole job.
///
/// Go also starts the bridge **before** the client-config writes, so the port
/// is already accepting while the eight configs are rewritten.
fn run_command(mode: &str, cfg: Config, logger: Arc<Logger>, surfaces: DaemonSurfaces) -> i32 {
    // Go: `ctx, stop := signal.NotifyContext(...)`. The static flag is what
    // the idle loop polls in place of Go's `ctx.Done()` case.
    install_signal_handlers();
    let shutdown: &'static AtomicBool = &SHUTDOWN_REQUESTED;

    // AGENTS.md rule 36: the bridge binds before the cycle lock, so a restart
    // that lands while the periodic sync holds the lock is already serving
    // through the wait instead of being turned away and left for systemd to
    // retry every five seconds with the bridge down in each window. This is
    // the ordering Go's `runCommand` uses (omega/internal/autosvc/cli.go:407):
    // `startBridge` first, then `acquireLockWait(..., 5*time.Minute)`.
    let mut bridge = None;
    let mut mcp = None;
    if mode == "run" {
        // The catalog is built from local state and the listener binds after
        // it, so the client-config writes below happen while the port is
        // already accepting.
        bridge = Some(start_bridge(&cfg, &logger, surfaces.bridge.clone()));
        // X-001 ruling: the daemon hosts the MCP surface, so every client's
        // `bridge mcp` joins this long-lived instance instead of starting one
        // that dies with its launcher. Bound beside the bridge, stopped with it.
        mcp = Some(crate::bridgemcp::start_mcp_surface(&cfg, &logger));
    }

    // Both paths wait, as Go does: a probe cycle holds the lock for as long as
    // probing takes (media probes are slow by design), so both the periodic
    // sync and a restarting daemon queue behind it rather than being turned
    // away. Only a genuinely stuck holder outlives the wait, and ONCE_LOCK_WAIT
    // is the same five minutes Go's context allows.
    let acquired =
        files::acquire_lock_wait_cancellable(&cfg.lock_file, files::ONCE_LOCK_WAIT, shutdown);
    let mut lock = match acquired {
        Ok(taken) => Some(taken),
        Err(files::LockError::Cancelled) => {
            logger.info("shutdown requested while waiting for the daemon lock", &[]);
            if let Some(mut bridge) = bridge.take() {
                bridge.stop();
            }
            if let Some(mut mcp) = mcp.take() {
                mcp.stop();
            }
            return 0;
        }
        Err(error) => {
            logger.error(
                "acquire lock",
                &[
                    Attr::string("mode", mode.to_string()),
                    Attr::string("error", error.to_string()),
                ],
            );
            // The bridge and MCP surface were started before the wait; an
            // early return here used to leave both running behind a process
            // that was about to exit.
            if let Some(mut bridge) = bridge.take() {
                bridge.stop();
            }
            if let Some(mut mcp) = mcp.take() {
                mcp.stop();
            }
            return 1;
        }
    };
    if shutdown.load(Ordering::SeqCst) {
        if let Some(lock) = lock.as_mut() {
            let _ = lock.unlock();
        }
        drop(lock);
        if let Some(mut bridge) = bridge.take() {
            bridge.stop();
        }
        if let Some(mut mcp) = mcp.take() {
            mcp.stop();
        }
        return 0;
    }

    let writers = &surfaces.writers;
    if let Err(error) = writers.write_all(&cfg, &logger) {
        if mode == "once" {
            logger.error(
                "client config write failed",
                &[Attr::string("error", error)],
            );
            return 1;
        }
        logger.error(
            "client config write failed",
            &[Attr::string("error", error)],
        );
    }
    sync_project_configs(&cfg, &logger);

    if mode == "once" {
        if !cfg.probing_enabled {
            logger.info("probing disabled; nothing to do", &[]);
            return 0;
        }
        let mut watcher = ShutdownWatcher::spawn(surfaces.service.clone(), shutdown);
        let report = surfaces.service.run_cycle();
        watcher.finish();
        if shutdown.load(Ordering::SeqCst) {
            logger.error("interrupted before completing the cycle", &[]);
            return 1;
        }
        log_report(&report, &logger);
        let failures = provider_failures(&report);
        if failures > 0 {
            if !any_applied(&report) {
                logger.error("no provider was updated", &[num("failed", failures)]);
                return 1;
            }
            logger.error("provider failure", &[num("failed", failures)]);
            return 1;
        }
        if !any_applied(&report) {
            logger.info("no provider needed an update", &[]);
        }
        return 0;
    }

    // Run mode yields the daemon lock while idle: the periodic sync pass is
    // the only prober (this daemon runs with probing off) and it takes the
    // same lock, so a daemon that holds the lock for its whole lifetime locks
    // the sync out for good and every client's model list goes stale.
    if let Some(lock) = lock.as_mut()
        && let Err(error) = lock.unlock()
    {
        logger.warn(
            "could not release the daemon lock",
            &[Attr::string("error", error.to_string())],
        );
    }
    drop(lock);

    log_startup(&cfg, &logger);
    let exit = run_daemon(&cfg, &logger, shutdown, surfaces, bridge.take());
    if let Some(mut mcp) = mcp {
        mcp.stop();
    }
    exit
}

/// The daemon's idle loop.
///
/// Go: the `for { select { ... } }` block at the end of `runCommand`. The six
/// inputs are, in Go's order: shutdown, settings reload, limit recheck,
/// self-update check, model-list refresh, media fix and the full cycle.
///
/// # How the `select` is approximated
///
/// * Go's tickers are interval sleeps here: the loop computes the nearest
///   deadline across the six intervals, blocks in `recv_timeout` for at most
///   that long, and resets each interval to "now + interval" after it fires
///   (Go's `Reset` semantics, including the cycle timer's
///   `if !next.After(now) { next = now.Add(interval) }` floor).
/// * Go's nil-able `refreshC`/`cycleC` channels are `Option<Instant>` values
///   that are `None` while probing is disabled, so those cases are simply
///   never taken — the same trick Go uses.
/// * The media fix runs on its own thread, exactly like Go's `go
///   runMediaFix(...)`, so a long sweep never blocks the loop.
/// * Shutdown is a flag polled every [`SHUTDOWN_POLL_INTERVAL`] instead of a
///   `ctx.Done()` case; the observable difference is a bounded delay in
///   noticing the signal, and the loop's own work is unchanged.
fn run_daemon(
    cfg: &Config,
    logger: &Arc<Logger>,
    shutdown: &'static AtomicBool,
    surfaces: DaemonSurfaces,
    bridge: Option<StartedBridge>,
) -> i32 {
    let mut current = cfg.clone();
    let mut service: Arc<dyn DaemonService> = surfaces.service.clone();
    let writers = &surfaces.writers;
    let mut last_providers = current.provider_signature();

    // Go: the five tickers. Each is the next time it should fire.
    //
    // The catalog refresh and the model cycle start **due**, not a full
    // interval out. Waiting `interval` before the first pass meant a restart
    // served a stale allowlist for the whole interval: a model whose context
    // window had just been learned, a provider whose list had changed, or a
    // config the operator had just edited all waited up to ten minutes to
    // reach a client. Rule 36 makes startup instant and this makes the first
    // pass instant with it — the bridge still binds before any of this runs,
    // so nothing here delays a request. The intervals below still govern how
    // often the work repeats; only the first firing moves.
    let mut refresh_at = Instant::now();
    let mut cycle_at = Instant::now();
    let mut media_at = Instant::now() + current.media_fix.interval;
    let mut limit_at = Instant::now() + current.limit_interval_or();
    let mut update_at = Instant::now() + current.update_interval_or(Duration::from_secs(6 * 3600));

    // Go: `gated(currentCfg)` — with probing disabled the daemon only
    // maintains the session media fix and must not touch anything Crush uses
    // to connect.
    let mut refresh_due = current.probing_enabled.then_some(refresh_at);
    let mut cycle_due = current.probing_enabled.then_some(cycle_at);
    let mut limit_due = current.limits_enabled().then_some(limit_at);
    let mut update_due = current.updates_enabled().then_some(update_at);
    if !current.probing_enabled {
        logger.info("probing disabled; only the session media fix runs", &[]);
    }

    // Go: the watcher goroutine feeding a buffered channel. The Rust port
    // polls the settings file itself; the reload path below is identical.
    let (reload_tx, reload_rx) = channel::<Config>();
    let reload_watcher =
        current.reload_interval > Duration::ZERO && !current.settings_path.is_empty();
    // The reload stamp lives with the watcher, not in a shared static: each
    // watcher sees its own first change, and no shared lock can be poisoned
    // underneath the loop.
    //
    // Primed from the settings file the daemon loaded at startup. An unprimed
    // stamp makes the first poll after the startup cycle look like a change:
    // the startup cycle can take minutes, and when it finished the loop saw
    // the same file as new, rebuilt the service and restarted the bridge in
    // place. Only a real (mtime, size) change after launch triggers a reload.
    let mut settings_stamp: Option<String> = if reload_watcher {
        settings_file_stamp(&current.settings_path)
    } else {
        None
    };

    // Everything the loop owns that can outlive a single pass lives in one
    // guard, so the return paths and a drop on unwind all stop the bridge,
    // the detached media sweep and the abort watcher the same way.
    let mut resources = DaemonResources {
        bridge,
        media_thread: None,
        watcher: ShutdownWatcher::spawn(service.clone(), shutdown),
        shutdown,
    };
    let sweep_slot = Arc::new(Mutex::new(true));
    if current.media_fix.enabled && !shutdown.load(Ordering::SeqCst) {
        // Go: `go runMediaFix(cfg, service)` once on startup, to catch any
        // existing problematic sessions.
        let spawning = Arc::clone(&service);
        let cfg = current.clone();
        let slot = Arc::clone(&sweep_slot);
        resources.media_thread = spawn_media_fix(cfg, spawning, slot, logger, shutdown);
    }

    loop {
        if shutdown.load(Ordering::SeqCst) {
            logger.info("shutdown requested; allowlists left unchanged", &[]);
            return 0;
        }
        let now = Instant::now();
        // The nearest deadline, floored so an overdue due does not spin.
        //
        // The floor used to be applied to the whole wait rather than to the dues
        // that had passed, which made the nearest-deadline computation dead code:
        // the minimum over six intervals is always at most one poll, so
        // `.max(SHUTDOWN_POLL_INTERVAL)` returned exactly one poll, always. The
        // loop therefore woke four times a second for the life of the process,
        // plus a `stat` on the settings file per wakeup while reloading is on,
        // even when the next cycle was ten minutes away.
        //
        // Flooring only the OVERDUE dues keeps the intent — a due that has passed
        // computes a zero wait, and a zero wait returns at once, so a sweep still
        // running would spin at 100% CPU — while letting a genuinely distant
        // deadline be slept through.
        let mut nearest: Option<Duration> = None;
        for due in [
            refresh_due,
            cycle_due,
            limit_due,
            update_due,
            current.media_fix.enabled.then_some(media_at),
        ]
        .into_iter()
        .flatten()
        {
            let left = due.saturating_duration_since(now);
            // A due already past waits one poll rather than nothing, so the loop
            // acts on it without spinning.
            let left = left.max(SHUTDOWN_POLL_INTERVAL);
            nearest = Some(nearest.map_or(left, |current: Duration| current.min(left)));
        }
        let deadline = nearest.unwrap_or(SHUTDOWN_POLL_INTERVAL);

        match reload_rx.recv_timeout(deadline) {
            Ok(next) => {
                // Go rebuilds the config inside the pass and swaps it in on
                // success; the clone keeps the running configuration intact
                // while the new one is validated.
                if shutdown.load(Ordering::SeqCst) {
                    // A reload that lands while the daemon is stopping is not
                    // applied: the daemon is on its way out and a half-applied
                    // configuration is worse than either the old one or none.
                    continue;
                }
                let mut updated = current.clone();
                let mut replacement: Option<Arc<dyn DaemonService>> = None;
                let mut accepted = false;
                daemon_pass(
                    &current,
                    logger.as_ref(),
                    "settings reload",
                    shutdown,
                    &mut || {
                        accepted = apply_reloaded_settings(
                            &mut updated,
                            &next,
                            logger,
                            &mut refresh_at,
                            &mut cycle_at,
                            &mut media_at,
                            &mut limit_at,
                            &mut update_at,
                            &mut refresh_due,
                            &mut cycle_due,
                            &mut limit_due,
                            &mut update_due,
                            writers,
                            service.as_ref(),
                            shutdown,
                            &mut replacement,
                        );
                    },
                );
                if accepted && !shutdown.load(Ordering::SeqCst) {
                    current = updated;
                    if let Some(new_service) = replacement.take() {
                        // Go swaps `currentService` wholesale; the probes the
                        // old service had in flight finish against the old one,
                        // which is the same overlap Go permits.
                        service = new_service;
                        resources.set_service(service.clone());
                    }
                    // Go: `stopBridge(); stopBridge = startBridge(ctx,
                    // currentCfg, logger)` — the bridge restarts with the new
                    // policy. The replacement runtime is rebuilt from the
                    // reloaded config, not reused: reusing it would hand the
                    // restart a server that already served (and was stopped by)
                    // the previous configuration.
                    if let Some(mut old) = resources.bridge.take() {
                        old.stop();
                    }
                    let runtime = surfaces
                        .bridge
                        .as_ref()
                        .and_then(|runtime| runtime.rebuild(&current))
                        .or_else(|| surfaces.bridge.clone());
                    resources.bridge = Some(start_bridge(&current, logger, runtime));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return 0,
        }

        let now = Instant::now();
        if let Some(due) = limit_due
            && now >= due
        {
            limit_at = now + current.limit_interval_or();
            limit_due = current.limits_enabled().then_some(limit_at);
            daemon_pass(
                &current,
                logger.as_ref(),
                "limit recheck",
                shutdown,
                &mut || {
                    // Go: re-test limited models and lift what recovered,
                    // then rewrite the client configs from the new state.
                    service.run_limit_recheck();
                    if !shutdown.load(Ordering::SeqCst) {
                        let _ = writers.write_all(&current, logger);
                    }
                },
            );
        }
        let now = Instant::now();
        if let Some(due) = update_due
            && now >= due
        {
            update_at = now + current.update_interval_or(Duration::from_secs(6 * 3600));
            update_due = current.updates_enabled().then_some(update_at);
            daemon_pass(
                &current,
                logger.as_ref(),
                "self-update check",
                shutdown,
                &mut || {
                    if shutdown.load(Ordering::SeqCst) {
                        return;
                    }
                    crate::updatecmd::auto_update(&current, logger);
                },
            );
        }
        let now = Instant::now();
        if let Some(due) = refresh_due
            && now >= due
        {
            refresh_at = now + current.model_list_refresh_interval;
            refresh_due = current.probing_enabled.then_some(refresh_at);
            daemon_pass(
                &current,
                logger.as_ref(),
                "model list refresh",
                shutdown,
                &mut || {
                    service.run_model_list_refresh();
                },
            );
        }
        let now = Instant::now();
        if now >= media_at {
            media_at = now + current.media_fix.interval;
            if current.media_fix.enabled && !shutdown.load(Ordering::SeqCst) {
                // Go: `go runMediaFix(currentCfg, currentService)`. A sweep
                // that is still running is skipped: the sweep slot is claimed
                // inside the thread.
                if let Some(handle) = resources.media_thread.take() {
                    if handle.is_finished() {
                        let _ = handle.join();
                    } else {
                        resources.media_thread = Some(handle);
                    }
                }
                if resources.media_thread.is_none() {
                    let spawning = Arc::clone(&service);
                    let cfg = current.clone();
                    let slot = Arc::clone(&sweep_slot);
                    resources.media_thread = spawn_media_fix(cfg, spawning, slot, logger, shutdown);
                }
            }
        }
        let now = Instant::now();
        if let Some(due) = cycle_due
            && now >= due
        {
            let cycle_start = service.now();
            daemon_pass(&current, logger.as_ref(), "cycle", shutdown, &mut || {
                let report = service.run_cycle();
                if shutdown.load(Ordering::SeqCst) {
                    logger.info(
                        "shutdown requested during cycle; allowlists left unchanged",
                        &[],
                    );
                    return;
                }
                let signature = current.provider_signature();
                if signature != last_providers {
                    // An account that appeared after startup must reach
                    // every client config, not only the ones a cycle
                    // happens to touch.
                    last_providers = signature;
                    logger.info(
                        "provider set changed; rewriting every client config",
                        &[num("providers", current.providers.len() as i64)],
                    );
                    let _ = writers.write_all(&current, logger);
                } else if any_applied(&report) {
                    // An allowlist that changed mid-cycle (a recovered
                    // limit, a new catalog entry) must reach every client
                    // config now, not at the next restart: the writers are
                    // idempotent, so this is cheap.
                    let _ = writers.write_all(&current, logger);
                }
                let now = service.now();
                let mut next = cycle_start + current.interval;
                if next <= now {
                    next = now + current.interval;
                }
                cycle_at = next;
                cycle_due = current.probing_enabled.then_some(cycle_at);
            });
        }

        let _ = reload_tx;
        if reload_watcher && current.reload_interval > Duration::ZERO {
            poll_settings_reload(&current, &reload_tx, logger, &mut settings_stamp);
        }
    }
}

/// Applies a settings reload, or keeps the running configuration when the new
/// one is refused.
///
/// Go: the body of the `case next := <-reloadC:` arm. The watcher parses the
/// settings file and hands a validated `Settings` value to the loop; invalid
/// edits never reach it, so what the loop can still reject is a configuration
/// that fails `Validate` or cannot build a service.
///
/// Go's version also resets every ticker, re-gates the nil-able channels,
/// restarts the bridge with the new policy and rewrites every client config.
/// Those are the same steps here, in the same order.
///
/// The service the reload hands in is asked to build its replacement
/// ([`DaemonService::rebuild`]) before anything is written: a reloaded file
/// that the daemon cannot act on (a provider the new code rejects, a state
/// directory it can no longer open) keeps the running service and is not
/// half-applied.
#[allow(clippy::too_many_arguments)]
fn apply_reloaded_settings(
    updated: &mut Config,
    next: &Config,
    logger: &Logger,
    refresh_at: &mut Instant,
    cycle_at: &mut Instant,
    media_at: &mut Instant,
    limit_at: &mut Instant,
    update_at: &mut Instant,
    refresh_due: &mut Option<Instant>,
    cycle_due: &mut Option<Instant>,
    limit_due: &mut Option<Instant>,
    update_due: &mut Option<Instant>,
    writers: &ClientWriters,
    service: &dyn DaemonService,
    shutdown: &AtomicBool,
    replacement: &mut Option<Arc<dyn DaemonService>>,
) -> bool {
    let mut candidate = next.clone();
    if let Err(error) = candidate.validate() {
        logger.error(
            "reloaded settings rejected; keeping the running configuration",
            &[Attr::string("error", error)],
        );
        return false;
    }
    if shutdown.load(Ordering::SeqCst) {
        // The daemon is stopping; a reload that lands now writes nothing.
        return false;
    }
    match service.rebuild(&candidate, logger) {
        Ok(replacement_service) => *replacement = replacement_service,
        Err(error) => {
            logger.error(
                "reloaded settings rejected; the new service could not be built",
                &[Attr::string("error", error)],
            );
            return false;
        }
    }
    if shutdown.load(Ordering::SeqCst) {
        // The service built fine, but shutdown landed during the build; keep
        // it out of the running daemon and log nothing as applied.
        *replacement = None;
        return false;
    }
    *updated = candidate;
    *refresh_at = Instant::now() + updated.model_list_refresh_interval;
    *cycle_at = Instant::now() + updated.interval;
    *media_at = Instant::now() + updated.media_fix.interval;
    *limit_at = Instant::now() + updated.limit_interval_or();
    *update_at = Instant::now() + updated.update_interval_or(Duration::from_secs(6 * 3600));
    *refresh_due = updated.probing_enabled.then_some(*refresh_at);
    *cycle_due = updated.probing_enabled.then_some(*cycle_at);
    *limit_due = updated.limits_enabled().then_some(*limit_at);
    *update_due = updated.updates_enabled().then_some(*update_at);
    if shutdown.load(Ordering::SeqCst) {
        // Shutdown landed between validation and the client-config writes;
        // the runtime settings are applied in memory, but no file is touched.
        return true;
    }
    let _ = writers.write_all(updated, logger);
    logger.info(
        "runtime settings applied",
        &[
            Attr::string("interval", updated.interval.as_secs().to_string()),
            Attr::string(
                "model_list_refresh",
                updated.model_list_refresh_interval.as_secs().to_string(),
            ),
            num("concurrency", updated.concurrency),
            num("max_probe_concurrency", updated.max_probe_concurrency),
            flag("probing", updated.probing_enabled),
            flag("media_fix", updated.media_fix.enabled),
            num("providers", updated.providers.len() as i64),
        ],
    );
    true
}

/// The (mtime, size) pair the settings watcher compares between polls.
///
/// The same stamp primes the watcher at startup and detects real edits in
/// [`poll_settings_reload`], so a file that has not changed since launch never
/// triggers a reload.
fn settings_file_stamp(path: &str) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    let modified = metadata.modified().ok()?;
    Some(format!("{:?}|{}", modified, metadata.len()))
}

/// Watches the settings file for a change and hands the daemon a fresh config
/// when the file parses and validates.
///
/// Go: `settings.NewWatcher(path, interval, defaultLookup(), logger)` plus the
/// goroutine that forwards into the reload channel. The Rust port polls the
/// same (mtime, size) pair the Go watcher polls (`settings/watch.go`) and
/// reuses `config_from_settings`, so an invalid edit is rejected by the loader
/// and the running configuration stays untouched.
///
/// The last-seen stamp is passed in by the caller rather than kept in a
/// `static`: the watcher is the only owner of its stamp, so two watchers in
/// the same process (a reloaded config does not recreate the watcher, but a
/// test does) each see their own first change, and there is no shared mutex
/// whose poisoning would panic the daemon.
fn poll_settings_reload(
    current: &Config,
    tx: &Sender<Config>,
    logger: &Logger,
    stamp: &mut Option<String>,
) {
    let Some(next_stamp) = settings_file_stamp(&current.settings_path) else {
        return;
    };
    if stamp.as_deref() == Some(next_stamp.as_str()) {
        return;
    }
    // The stamp is committed only after the file has loaded.
    //
    // Recording it first meant a torn read lost the change permanently. Editors
    // routinely write in two steps, so the stat can land mid-write and the parse
    // can fail; the stamp was already advanced, the file settles at the same
    // (modified, size) it was compared against, and it is never re-polled. The
    // daemon then runs on the stale configuration until the operator edits again —
    // with a single warning line and no indication the change was dropped.
    let lookup = crate::env::default_lookup();
    let Ok(settings) = omega_settings::load(&current.settings_path, &*lookup) else {
        // Go: the watcher logs and keeps the running settings.
        logger.warn(
            "settings file changed but could not be loaded; keeping the running configuration",
            &[],
        );
        return;
    };
    *stamp = Some(next_stamp);
    let next = crate::config::config_from_settings(settings, &*lookup, &current.settings_path);
    let _ = tx.send(next);
}

/// Spawns one media-fix sweep on its own thread, or reports why it could not.
///
/// Go: `go runMediaFix(cfg, service)`. A thread the OS cannot hand out
/// (memory or descriptor exhaustion) must not kill the daemon: `None` lets
/// the run loop retry the sweep on the next media-fix interval while the
/// allowlist work continues without it.
fn spawn_media_fix(
    cfg: Config,
    service: Arc<dyn DaemonService>,
    slot: Arc<Mutex<bool>>,
    logger: &Logger,
    shutdown: &'static AtomicBool,
) -> Option<JoinHandle<()>> {
    match std::thread::Builder::new()
        .name("omega-media-fix".to_string())
        .spawn(move || {
            let logger = Logger::new(Level::Info, std::io::stderr());
            let service: &dyn DaemonService = service.as_ref();
            run_media_fix_pass(&cfg, &logger, service, &slot, shutdown);
        }) {
        Ok(handle) => Some(handle),
        Err(error) => {
            logger.error(
                "could not start the media-fix thread; it retries on the next interval",
                &[Attr::string("error", error.to_string())],
            );
            None
        }
    }
}

// libc's `signal`, declared by hand because this crate takes no crates.io
// dependencies. `std` links libc on unix already.
#[cfg(unix)]
unsafe extern "C" {
    #[link_name = "signal"]
    fn signal(signum: i32, handler: Option<extern "C" fn(i32)>) -> Option<extern "C" fn(i32)>;
}

/// The two signals Go's `NotifyContext` listens for.
#[cfg(unix)]
const SIGINT: i32 = 2;
#[cfg(unix)]
const SIGTERM: i32 = 15;

/// The flag the signal handlers set and the idle loop polls.
///
/// Go relies on `context.Context` cancellation; a std-only port has no
/// equivalent, so the flag is the channel between the two.
pub static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

/// The flag the signal handler stores to, for a caller that needs to pass it on.
///
/// `run_cycle` hands this to `probe_all_full` as its cancellation flag, so a
/// SIGTERM stops the probes in flight instead of waiting for them out. That
/// wiring is what a restart depends on: a cycle probes 32 providers under a
/// 900-second probe timeout, and the one caller of `probe_all_full` passed a
/// literal `false`, so nothing ever read this flag while work was running.
///
/// The consequence was measured, not reasoned: systemd sent SIGTERM, waited the
/// full eight-second stop timeout, and had to SIGKILL — and for those eight
/// seconds the bridge had stopped accepting while the unit still read "active",
/// so every client saw `connection refused`. An unstoppable cycle turns a
/// restart into an outage.
pub(crate) fn shutdown_flag() -> &'static AtomicBool {
    &SHUTDOWN_REQUESTED
}

/// The C entry point the signal table points at.
///
/// Storing to an `AtomicBool` is async-signal-safe (one atomic store), which
/// is the whole reason the flag exists rather than a `Sender`.
#[cfg(unix)]
extern "C" fn request_shutdown(_signal: i32) {
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
}

/// Installs the SIGINT/SIGTERM handlers that set [`SHUTDOWN_REQUESTED`].
///
/// Go: `signal.NotifyContext(context.Background(), os.Interrupt,
/// syscall.SIGTERM)`. Go's context is cancelled the moment the signal
/// arrives; this port sets a flag the loop polls every
/// [`SHUTDOWN_POLL_INTERVAL`], so the delay is bounded and the loop's own work
/// is unchanged.
#[cfg(unix)]
pub fn install_signal_handlers() {
    // SAFETY: `signal` is libc's, which `std` already links on unix; the
    // handler is a plain function that performs one atomic store.
    unsafe {
        signal(SIGINT, Some(request_shutdown));
        signal(SIGTERM, Some(request_shutdown));
    }
}

/// Installs nothing on a platform whose signal wiring is not implemented yet.
#[cfg(not(unix))]
pub fn install_signal_handlers() {}

/// Synchronizes the per-project `.omega/project.json` files.
///
/// Go: `syncProjectConfigs(cfg, logger)` (in `projectconfig.go`, a later
/// milestone). The call stays here so the loop's shape is complete.
fn sync_project_configs(_cfg: &Config, _logger: &Logger) {}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::mpsc;

    /// Builds a `Config` whose settings path is `path`, by round-tripping a
    /// minimal settings file: `{"autoservices":{"reload_interval":"2s"}}`.
    /// An empty `{}` is refused by the loader, so the reload interval is set
    /// explicitly.
    fn config_for(path: &std::path::Path) -> Config {
        std::fs::write(path, r#"{"autoservices":{"reload_interval":"2s"}}"#)
            .expect("write the settings file");
        let path_str = path.to_string_lossy().into_owned();
        let lookup = |_: &str| -> String { String::new() };
        let settings =
            omega_settings::load(&path_str, &lookup).expect("the minimal settings file loads");
        crate::config::config_from_settings(settings, &lookup, &path_str)
    }

    #[test]
    fn two_watchers_each_see_their_own_first_change() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path_a = dir.path().join("a.json");
        let path_b = dir.path().join("b.json");
        let cfg_a = config_for(&path_a);
        let cfg_b = config_for(&path_b);

        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&lines);
        let logger = Logger::new(Level::Info, move |line: &str| {
            sink.lock().unwrap().push(line.to_string())
        });

        // Two watchers in one process, each holding its own stamp. Under the
        // old shared `LAST_STAMP` static, the second watcher to poll would
        // see the first watcher's stamp and never see its own file's first
        // change.
        let (tx_a, rx_a) = mpsc::channel();
        let (tx_b, rx_b) = mpsc::channel();
        let mut stamp_a: Option<String> = None;
        let mut stamp_b: Option<String> = None;
        poll_settings_reload(&cfg_a, &tx_a, &logger, &mut stamp_a);
        poll_settings_reload(&cfg_b, &tx_b, &logger, &mut stamp_b);

        assert!(
            rx_a.try_recv().is_ok(),
            "the first watcher must see its first change"
        );
        assert!(
            rx_b.try_recv().is_ok(),
            "the second watcher must see its own first change too"
        );
    }

    #[test]
    fn an_unchanged_file_never_reloads() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        let cfg = config_for(&path);
        let logger = Logger::default_logger();

        let (tx, rx) = mpsc::channel();
        let mut stamp: Option<String> = None;
        poll_settings_reload(&cfg, &tx, &logger, &mut stamp);
        assert!(
            rx.try_recv().is_ok(),
            "the first poll of a fresh watcher is always a change"
        );
        poll_settings_reload(&cfg, &tx, &logger, &mut stamp);
        poll_settings_reload(&cfg, &tx, &logger, &mut stamp);
        assert!(
            matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)),
            "an unchanged file must not trigger a reload"
        );
    }

    #[test]
    fn priming_the_stamp_means_the_first_poll_only_reloads_on_a_real_change() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        let cfg = config_for(&path);
        let logger = Logger::default_logger();

        let mut stamp = settings_file_stamp(&cfg.settings_path);
        assert!(stamp.is_some(), "the settings file exists at startup");
        let (tx, rx) = mpsc::channel();
        poll_settings_reload(&cfg, &tx, &logger, &mut stamp);
        assert!(
            matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)),
            "priming must stop the first poll treating the running file as a reload"
        );

        // A real edit changes the size in the stamp and must still reload.
        let original = std::fs::read_to_string(&path).expect("read");
        std::fs::write(&path, format!("{original}\n")).expect("write changed settings");
        poll_settings_reload(&cfg, &tx, &logger, &mut stamp);
        assert!(rx.try_recv().is_ok(), "a real edit must still reload");
    }

    /// A service fake for the shutdown watcher and the reload tests.
    struct FakeService {
        aborted: Arc<AtomicBool>,
        rebuild: Result<Option<Arc<dyn DaemonService>>, String>,
    }

    impl DaemonService for FakeService {
        fn run_cycle(&self) -> CycleReport {
            CycleReport {
                providers: Vec::new(),
                timed_out: false,
            }
        }
        fn run_model_list_refresh(&self) {}
        fn run_limit_recheck(&self) {}
        fn run_media_fix(&self, _cfg: &MediaFixConfig) -> Result<i64, String> {
            Ok(0)
        }
        fn run_media_fix_before(
            &self,
            _cfg: &MediaFixConfig,
            _deadline: Instant,
        ) -> Result<i64, String> {
            Ok(0)
        }
        fn now(&self) -> Instant {
            Instant::now()
        }
        fn abort(&self) {
            self.aborted.store(true, Ordering::SeqCst);
        }
        fn rebuild(
            &self,
            _cfg: &Config,
            _logger: &Logger,
        ) -> Result<Option<Arc<dyn DaemonService>>, String> {
            match &self.rebuild {
                Ok(Some(_)) => Ok(Some(Arc::new(FakeService::quiet()))),
                Ok(None) => Ok(None),
                Err(error) => Err(error.clone()),
            }
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    impl FakeService {
        fn quiet() -> Self {
            FakeService {
                aborted: Arc::new(AtomicBool::new(false)),
                rebuild: Ok(None),
            }
        }

        fn failing() -> Self {
            FakeService {
                aborted: Arc::new(AtomicBool::new(false)),
                rebuild: Err("the new provider did not validate".to_string()),
            }
        }

        fn replacing() -> Self {
            FakeService {
                aborted: Arc::new(AtomicBool::new(false)),
                rebuild: Ok(Some(Arc::new(FakeService::quiet()))),
            }
        }
    }

    /// The watcher exists for exactly one reason: a SIGTERM lands while the
    /// daemon is inside a provider call, and the service must hear about it
    /// without waiting for the call to return.
    #[test]
    fn the_shutdown_watcher_aborts_the_service() {
        let aborted = Arc::new(AtomicBool::new(false));
        let service: Arc<dyn DaemonService> = Arc::new(FakeService {
            aborted: Arc::clone(&aborted),
            rebuild: Ok(None),
        });
        let shutdown: &'static AtomicBool = Box::leak(Box::new(AtomicBool::new(false)));
        let mut watcher = ShutdownWatcher::spawn(service, shutdown);
        shutdown.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + Duration::from_secs(2);
        while !aborted.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < deadline,
                "the watcher did not abort the service"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        watcher.finish();
    }

    /// A pass entered after shutdown has been requested does nothing: no body,
    /// no lock held, no config touched.
    #[test]
    fn a_pass_is_skipped_when_shutdown_was_requested() {
        let dir = tempfile::tempdir().expect("temp dir");
        let cfg = Config {
            lock_file: dir.path().join("lock").to_string_lossy().into_owned(),
            ..Config::default()
        };
        let logger = Logger::default_logger();
        let ran = Arc::new(AtomicBool::new(false));
        let ran_in_pass = Arc::clone(&ran);
        let shutdown = AtomicBool::new(true);
        daemon_pass(&cfg, &logger, "test pass", &shutdown, &mut || {
            ran_in_pass.store(true, Ordering::SeqCst);
        });
        assert!(!ran.load(Ordering::SeqCst), "the body must not run");
        assert!(
            files::acquire_lock(&cfg.lock_file).is_ok(),
            "the pass must not hold the daemon lock once shutdown was seen"
        );
    }

    /// A pass whose service cannot be rebuilt keeps the running configuration
    /// and refuses the reload instead of half-applying it.
    #[test]
    fn a_reload_whose_service_cannot_be_built_is_rejected() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        let mut cfg = config_for(&path);
        cfg.probing_enabled = false;
        let logger = Logger::default_logger();
        let shutdown = AtomicBool::new(false);
        let service = FakeService::failing();
        let mut updated = cfg.clone();
        let mut refresh_at = Instant::now();
        let mut cycle_at = Instant::now();
        let mut media_at = Instant::now();
        let mut limit_at = Instant::now();
        let mut update_at = Instant::now();
        let mut refresh_due = None;
        let mut cycle_due = None;
        let mut limit_due = None;
        let mut update_due = None;
        let mut replacement = None;
        let accepted = apply_reloaded_settings(
            &mut updated,
            &cfg,
            &logger,
            &mut refresh_at,
            &mut cycle_at,
            &mut media_at,
            &mut limit_at,
            &mut update_at,
            &mut refresh_due,
            &mut cycle_due,
            &mut limit_due,
            &mut update_due,
            &ClientWriters::empty(),
            &service,
            &shutdown,
            &mut replacement,
        );
        assert!(
            !accepted,
            "a reload that cannot build its service is refused"
        );
        assert!(replacement.is_none());
    }

    /// A reload that builds its replacement hands it to the caller so the
    /// daemon can swap every holder of the old service at once.
    #[test]
    fn a_reload_whose_service_builds_hands_it_back() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        let mut cfg = config_for(&path);
        cfg.probing_enabled = false;
        let logger = Logger::default_logger();
        let shutdown = AtomicBool::new(false);
        let service = FakeService::replacing();
        let mut updated = cfg.clone();
        let mut refresh_at = Instant::now();
        let mut cycle_at = Instant::now();
        let mut media_at = Instant::now();
        let mut limit_at = Instant::now();
        let mut update_at = Instant::now();
        let mut refresh_due = None;
        let mut cycle_due = None;
        let mut limit_due = None;
        let mut update_due = None;
        let mut replacement = None;
        let accepted = apply_reloaded_settings(
            &mut updated,
            &cfg,
            &logger,
            &mut refresh_at,
            &mut cycle_at,
            &mut media_at,
            &mut limit_at,
            &mut update_at,
            &mut refresh_due,
            &mut cycle_due,
            &mut limit_due,
            &mut update_due,
            &ClientWriters::empty(),
            &service,
            &shutdown,
            &mut replacement,
        );
        assert!(accepted);
        assert!(replacement.is_some());
    }

    /// A reload that lands while shutdown is requested writes nothing and
    /// swaps nothing: the daemon is on its way out.
    #[test]
    fn a_reload_during_shutdown_is_rejected() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        let mut cfg = config_for(&path);
        cfg.probing_enabled = false;
        let logger = Logger::default_logger();
        let shutdown = AtomicBool::new(true);
        let service = FakeService::replacing();
        let mut updated = cfg.clone();
        let mut refresh_at = Instant::now();
        let mut cycle_at = Instant::now();
        let mut media_at = Instant::now();
        let mut limit_at = Instant::now();
        let mut update_at = Instant::now();
        let mut refresh_due = None;
        let mut cycle_due = None;
        let mut limit_due = None;
        let mut update_due = None;
        let mut replacement = None;
        let accepted = apply_reloaded_settings(
            &mut updated,
            &cfg,
            &logger,
            &mut refresh_at,
            &mut cycle_at,
            &mut media_at,
            &mut limit_at,
            &mut update_at,
            &mut refresh_due,
            &mut cycle_due,
            &mut limit_due,
            &mut update_due,
            &ClientWriters::empty(),
            &service,
            &shutdown,
            &mut replacement,
        );
        assert!(!accepted);
        assert!(replacement.is_none());
    }

    #[test]
    fn join_with_budget_joins_a_finished_thread() {
        let handle = std::thread::spawn(|| {});
        assert!(join_with_budget(handle, Duration::from_secs(5)));
    }

    #[test]
    fn join_with_budget_detaches_a_thread_that_outlives_the_budget() {
        let (tx, rx) = mpsc::channel::<()>();
        let handle = std::thread::spawn(move || {
            let _ = rx.recv();
        });
        let _ = tx; // never signalled: the thread waits forever
        assert!(!join_with_budget(handle, Duration::from_millis(50)));
    }

    /// A `BridgeRuntime` that records that `serve` was reached and keeps
    /// "serving" until the test tells it to stop: the bridge's half of the
    /// restart scenario without a listener.
    struct ServingFake {
        served: Arc<AtomicBool>,
        done: Arc<AtomicBool>,
    }

    impl BridgeRuntime for ServingFake {
        fn refresh_catalog(&self) -> Result<(), String> {
            Ok(())
        }
        fn seed_catalog_from_state(&self) {}
        fn serve(&self) -> Result<(), String> {
            self.served.store(true, Ordering::SeqCst);
            while !self.done.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        }
        fn restart(&self) {}

        fn stop(&self) {
            self.done.store(true, Ordering::SeqCst);
        }
    }

    /// The AGENTS.md rule 3/36 restart scenario: the periodic sync holds the
    /// cycle lock for the length of a probe cycle, and the daemon restart
    /// (systemd, after a binary swap) lands inside that window. The restarted
    /// daemon must be serving on the bridge port THROUGH the wait, instead of
    /// the unit crash-looping every five seconds with the bridge down in each
    /// window: `run_command` starts the bridge before it waits on the lock.
    ///
    /// This pins the half of that ordering a test can hold without driving
    /// the whole daemon — the bridge serves while the lock is still held —
    /// and `files.rs`'s `once_mode_waits_for_the_daemon_lock` pins the other
    /// half: the wait proceeds when the holder lets go instead of failing
    /// fast. A daemon that took the lock first would fail this test: the
    /// bridge would never be asked to serve while the lock is held.
    #[test]
    fn a_restarting_daemon_serves_through_the_cycle_lock_wait() {
        let dir = tempfile::tempdir().expect("temp dir");
        let lock_path = dir.path().join("daemon.lock");
        let lock_path = lock_path.to_string_lossy().into_owned();
        // The periodic sync holds the cycle lock, as it does for the length
        // of a probe cycle.
        let mut held = files::acquire_lock(&lock_path).expect("the sync takes the lock");

        let served = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let runtime: Arc<dyn BridgeRuntime> = Arc::new(ServingFake {
            served: Arc::clone(&served),
            done: Arc::clone(&done),
        });
        let cfg = Config {
            bridge_enabled: true,
            ..Config::default()
        };
        let logger = Arc::new(Logger::default_logger());
        // The restarted daemon: the bridge starts first...
        let mut bridge = start_bridge(&cfg, &logger, Some(runtime));

        // ...and is already serving while the sync still holds the lock.
        let deadline = Instant::now() + Duration::from_secs(5);
        while !served.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < deadline,
                "the bridge must serve through the lock wait, not after it"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        // The lock is genuinely still held: the bridge served around it.
        assert!(
            matches!(files::acquire_lock(&lock_path), Err(files::LockError::Busy)),
            "the sync still holds the lock while the bridge serves"
        );

        // The sync lets go, and the daemon's lock wait then proceeds instead
        // of failing: a second daemon still fails fast on the lock, but the
        // restarting one waited it out and never stopped serving.
        done.store(true, Ordering::SeqCst);
        held.unlock().expect("release");
        drop(held);
        let taken = files::acquire_lock_wait(&lock_path, Duration::from_secs(5));
        assert!(taken.is_ok(), "the wait proceeds once the sync lets go");
        drop(taken);
        bridge.stop();
    }

    /// Stopping a bridge that is genuinely serving must end it through the
    /// runtime's own stop, not through a flag the serve loop never reads.
    ///
    /// The test above sets the fake's `done` by hand before stopping, so it
    /// cannot see this. A guard that only sets its own `running` flag and
    /// joins hangs here forever: the serve loop reads no flag but the
    /// runtime's. That is the reload deadlock a running daemon hit — the
    /// first settings reload called `old.stop()` inside the reload arm, the
    /// join never returned, and everything behind it (cycles, refreshes,
    /// reloads, provider discovery) stopped while the stale bridge went on
    /// serving. The stop runs on its own thread, so a regression fails this
    /// test instead of hanging the suite.
    #[test]
    fn stopping_a_serving_bridge_returns_rather_than_hanging() {
        let served = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let runtime: Arc<dyn BridgeRuntime> = Arc::new(ServingFake {
            served: Arc::clone(&served),
            done: Arc::clone(&done),
        });
        let cfg = Config {
            bridge_enabled: true,
            ..Config::default()
        };
        let logger = Arc::new(Logger::default_logger());
        let mut bridge = start_bridge(&cfg, &logger, Some(runtime));

        let deadline = Instant::now() + Duration::from_secs(5);
        while !served.load(Ordering::SeqCst) {
            assert!(
                Instant::now() < deadline,
                "the fake bridge must reach serve before the stop is tested"
            );
            std::thread::sleep(Duration::from_millis(5));
        }

        // Nothing outside the stop sets `done`: reaching the serve loop is
        // entirely the guard's job.
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            bridge.stop();
            let _ = tx.send(());
        });
        assert!(
            rx.recv_timeout(Duration::from_secs(5)).is_ok(),
            "stop() did not return: the guard set its own flag and joined a \
             serve loop that reads no flag, which is the reload deadlock"
        );
    }
}
