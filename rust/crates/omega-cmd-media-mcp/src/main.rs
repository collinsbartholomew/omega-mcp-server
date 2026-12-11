//! Rust port of the `media-mcp` binary (Go: `omega/cmd/media-mcp/main.go`).
//!
//! The binary loads its configuration, refuses to start when the MCP surface
//! is disabled, wires the tool set to the production engine and the stores,
//! and serves the MCP protocol over stdio (the default) or streamable HTTP on
//! `127.0.0.1:<port>` behind `/mcp`. Every outgoing tool result goes through
//! the sanitising middleware: control bytes stripped, text capped.

mod backends;
mod deps;
mod http;
mod tools;

use std::io::{BufRead, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use omega_config::{self, Config};
use omega_mcp::{Implementation, McpServer};
use omega_production::Assembler;

use backends::{ContinuityStoreImpl, JobStore, ModelCatalog};
use deps::{
    ContinuityStore, JobManager, MediaEngine, ModelSource, ProductionStore, sanitize_dsn_err,
};
use tools::ToolServer;

/// The flag the signal handlers set and the idle loop polls: a std-only port
/// has no `context.Context`, so the flag is the channel between the two.
static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

/// How long the idle loop waits before it looks at the flag again.
const SHUTDOWN_POLL_INTERVAL: Duration = Duration::from_millis(200);

// libc's `signal`, declared by hand because this crate takes no crates.io
// dependencies. `std` links libc on unix already.
#[cfg(unix)]
unsafe extern "C" {
    #[link_name = "signal"]
    fn signal(signum: i32, handler: Option<extern "C" fn(i32)>) -> Option<extern "C" fn(i32)>;
}

#[cfg(unix)]
const SIGINT: i32 = 2;
#[cfg(unix)]
const SIGTERM: i32 = 15;

/// The C entry point the signal table points at. Storing to an `AtomicBool` is
/// async-signal-safe, which is the whole reason the flag exists.
#[cfg(unix)]
extern "C" fn request_shutdown(_signal: i32) {
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
}

/// Installs the SIGINT/SIGTERM handlers, which is Go's `signal.NotifyContext`.
#[cfg(unix)]
fn install_signal_handlers() {
    // SAFETY: `signal` is libc's, which `std` already links on unix; the
    // handler is a plain function that performs one atomic store.
    unsafe {
        signal(SIGINT, Some(request_shutdown));
        signal(SIGTERM, Some(request_shutdown));
    }
}

#[cfg(not(unix))]
fn install_signal_handlers() {}

fn main() {
    let cfg = match omega_config::load() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("invalid configuration: {}", err);
            std::process::exit(1);
        }
    };
    if !cfg.mcp.enabled {
        // The MCP server is a config choice: when it is off the client must not
        // launch it, and a launched server refuses instead of half-starting.
        eprintln!("omega MCP server is disabled (mcp.enabled=false); nothing to serve");
        return;
    }

    install_signal_handlers();
    eprintln!(
        "Starting Omega Media MCP server ({} {}, {} transport)",
        cfg.mcp.name, cfg.mcp.version, cfg.mcp.transport
    );

    // The production tools answer from the database. Without one they report
    // that the data is unavailable instead of returning placeholders, which is
    // the state this binary serves in: the store is in-memory.
    let store: Arc<dyn ProductionStore> = Arc::new(omega_production::InMemoryStore::new());
    let continuity = match std::env::var("OMEGA_CONTINUITY_STORE").as_deref() {
        // "none" leaves the continuity tools reporting that the data is not
        // configured, which is what the Go nil-handle case did.
        Ok("none") => ContinuityStoreImpl::empty(),
        _ => ContinuityStoreImpl::in_memory(),
    };
    let continuity: Arc<dyn ContinuityStore> = Arc::new(continuity);
    let models: Arc<dyn ModelSource> = ModelCatalog::load(&model_catalogue_path()).shared();
    let jobs: Arc<dyn JobManager> = JobStore::new().shared();
    let engine: Arc<dyn MediaEngine> = Arc::new(Assembler::new());

    let tools = Arc::new(
        ToolServer::new(jobs, models)
            .with_engine(Arc::clone(&engine))
            .with_production(Arc::clone(&store))
            .with_continuity(Arc::clone(&continuity)),
    );

    let mut server = McpServer::new(
        Implementation::new(&cfg.mcp.name, &cfg.mcp.version),
        cfg.mcp.tool_output_cap.max(0) as usize,
    );
    tools::register_tools(&mut server, tools);

    let served = match cfg.mcp.transport.as_str() {
        "http" => http::serve(
            &server,
            "127.0.0.1",
            cfg.server.port,
            &std::env::var("OMEGA_API_KEYS").unwrap_or_default(),
            &std::env::var("OMEGA_CORS_ORIGINS").unwrap_or_default(),
        ),
        _ => {
            eprintln!("Server initialized. Ready to receive messages.");
            serve_stdio(&server)
        }
    };
    if let Err(err) = served {
        if err.kind() == std::io::ErrorKind::Other {
            return;
        }
        eprintln!("transport error: {}", err);
        std::process::exit(1);
    }
    eprintln!("Server shutting down");
}

/// Reads newline-delimited JSON-RPC frames and answers each one, until the
/// reader ends or a signal asks the server to stop.
fn serve_stdio(server: &McpServer) -> std::io::Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut line = String::new();
    loop {
        if SHUTDOWN_REQUESTED.load(Ordering::SeqCst) {
            return Ok(());
        }
        line.clear();
        // A signal interrupts the blocking read: the read is retried after the
        // flag is honoured, so the loop notices the shutdown request.
        let read = match stdin.lock().read_line(&mut line) {
            Ok(read) => read,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        };
        if read == 0 {
            return Ok(());
        }
        if let Some(frame) = server.dispatch(&line) {
            writeln!(stdout, "{}", frame)?;
            stdout.flush()?;
        }
        std::thread::sleep(SHUTDOWN_POLL_INTERVAL / 5);
    }
}

/// The path the model catalogue is read from: the environment's choice, or the
/// repository's default document.
fn model_catalogue_path() -> String {
    std::env::var("OMEGA_MODELS_FILE").unwrap_or_else(|_| "configs/models.json".to_string())
}

/// Writes a log line about a dependency that was not configured, the way the
/// Go binary's "running without persistence" warnings did.
#[allow(dead_code)]
fn warn_unconfigured(_cfg: &Config, dependency: &str) {
    eprintln!(
        "Warning: {} is unavailable, running in-memory only: {}",
        dependency,
        sanitize_dsn_err(&format!("{} not configured", dependency))
    );
}
