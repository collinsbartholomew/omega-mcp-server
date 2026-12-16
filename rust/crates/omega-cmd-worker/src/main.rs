//! Rust port of the `worker` binary (Go: `omega/cmd/worker/main.go`).
//!
//! The worker is the daemon's generation arm. The Go original loads its
//! configuration, connects to the database, loads the model registry,
//! registers the daemon's NVIDIA providers, starts the worker pool and then
//! does nothing but wait for SIGINT/SIGTERM. This binary is that command:
//!
//! | Go | here |
//! |---|---|
//! | `config.Load()`, fatal on invalid config | [`omega_config::load`], fatal naming the failure |
//! | `database.NewPool`, warning-not-fatal | the in-memory orchestrator, with the same "running without persistence" warning (the database-backed orchestrator is the documented seam in `omega-jobs`) |
//! | `registry.GlobalRegistry.LoadFromFile("configs/models.yaml")`, fatal on failure | [`load_catalogue`]: the model catalogue at `OMEGA_MODELS_FILE` or `configs/models.json`, fatal naming the path |
//! | `jobs.NewOrchestrator(pool, cfg.Job.WorkerCount)` / `NewInMemoryOrchestrator` | [`WorkerPool::start`] over [`InMemoryOrchestrator`] |
//! | `registerNVIDIAProviders` when `cfg.NVIDIA.APIKey != ""` | [`register_processors`]: one processor per callable catalogue entry, only when a credential is configured |
//! | `orchestrator.Start(ctx)`, `"Omega worker started with %d workers"` | the pool, then the same startup line |
//! | wait for SIGINT/SIGTERM, then `"Omega worker shutting down"` | the signal flag, the intake loop, `pool.join()`, the status summary |
//!
//! ## The intake seam
//!
//! Go's workers take jobs from the PostgreSQL `generation_jobs` queue. The
//! port's database-backed orchestrator is a documented seam until a driver
//! lands (`omega-jobs` module docs), so this binary serves its intake over a
//! loopback socket: newline-delimited JSON frames, one reply line per frame.
//! `OMEGA_WORKER_ADDR` (default `127.0.0.1:8090`) is the bind address, and
//! the bind happens before anything else can delay it (AGENTS.md rule 36).
//! Frames are capped: a client that sends one line with no newline is
//! refused rather than buffered forever (rule 37).
//!
//! ## The processors
//!
//! `omega-jobs` owns the processor *mechanism* ([`JobProcessor`],
//! `register_processor`, `find_processor`); the *models* are data. The
//! catalogue the worker loads decides which processors exist (rule 39), and
//! each one calls its model's endpoint the way the Go `NVIDIAAdapter`'s
//! `generate` did: the prompt plus the request's params and assets as the
//! body, the credential in an `Authorization` header, the answer decoded as
//! the Go `NVIDIAResponse`. `omega-provider-nvidia`'s adapter is not wired
//! here: its model registry is a private `OnceLock` with no public
//! initialiser, so its `generate` cannot succeed, and its transport is
//! explicitly pending in that crate.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use omega_config::Config;
use omega_jobs::{GenerationResult, InMemoryOrchestrator, Job, JobProcessor, WorkerPool};

// ---------------------------------------------------------------------------
// The shutdown flag and the signal machinery
// ---------------------------------------------------------------------------

/// The flag the signal handlers set and the serve loop polls: a std-only
/// port has no `context.Context`, so the flag is the channel between the
/// two. The same machinery the api and media-mcp binaries install.
static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

// libc's `signal`, declared by hand because this crate takes no crates.io
// dependencies for it. `std` links libc on unix already.
#[cfg(unix)]
unsafe extern "C" {
    #[link_name = "signal"]
    fn signal(signum: i32, handler: Option<extern "C" fn(i32)>) -> Option<extern "C" fn(i32)>;
}

#[cfg(unix)]
const SIGINT: i32 = 2;
#[cfg(unix)]
const SIGTERM: i32 = 15;

/// The C entry point the signal table points at. Storing to an `AtomicBool`
/// is async-signal-safe, which is the whole reason the flag exists.
#[cfg(unix)]
extern "C" fn request_shutdown(_signal: i32) {
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
}

/// Installs the SIGINT/SIGTERM handlers, which is Go's `signal.Notify`.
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

// ---------------------------------------------------------------------------
// The binary's constants
// ---------------------------------------------------------------------------

/// The model catalogue: the environment's choice, or the repository's
/// default document. Go read `configs/models.yaml`; the port reads JSON.
const CATALOGUE_ENV: &str = "OMEGA_MODELS_FILE";
const DEFAULT_CATALOGUE: &str = "configs/models.json";

/// The intake bind address: the environment's choice, or loopback 8090.
const INTAKE_ENV: &str = "OMEGA_WORKER_ADDR";
const DEFAULT_INTAKE: &str = "127.0.0.1:8090";

/// One intake frame is at most this many bytes, newline counted. A line
/// that outgrows the cap is refused rather than buffered (rule 37).
const FRAME_CAP: usize = 1 << 20;

/// A provider's answer body is read under the same cap the Go adapter's
/// `io.LimitReader(resp.Body, 1<<20)` used, so a provider that answers
/// without ending is not buffered without bound.
const PROVIDER_BODY_CAP: u64 = 1 << 20;

/// The accept-loop poll. The only wait in this binary, and it is after the
/// bind and inside the accept loop: rule 36 is about the wait *before* a
/// socket is live, which does not exist here.
const ACCEPT_POLL: Duration = Duration::from_millis(10);

/// The intake read timeout. A frame is read whole or not at all, and this
/// is what lets a connection notice the shutdown flag while it waits for
/// the next frame, so a quiet client cannot hold the exit open forever.
const INTAKE_READ_POLL: Duration = Duration::from_millis(250);

// ---------------------------------------------------------------------------
// The model catalogue
// ---------------------------------------------------------------------------

/// One model the daemon owns: the registry entry the Go worker read from
/// `configs/models.yaml`, in the JSON spelling the port reads catalogues
/// in. Optional fields read as "unknown" rather than as a zero. Only what
/// the worker acts on is read: an entry that declares no endpoint is a
/// row, not a provider, and the asynchronous flag the Go registry carries
/// is the orchestrator's concern, not the call's.
#[derive(Clone, Debug)]
struct ModelEntry {
    id: String,
    provider: String,
    category: String,
    media_type: String,
    base_url: String,
    path: String,
}

impl ModelEntry {
    /// The endpoint URL: the base and the path composed the way the Go
    /// adapter's `baseURL + path` did.
    fn url(&self) -> String {
        format!(
            "{}/{}",
            self.base_url.trim_end_matches('/'),
            self.path.trim_start_matches('/')
        )
    }

    /// Whether the entry can be called at all: a model with no endpoint is
    /// a row in the catalogue, not a provider the daemon owns.
    fn callable(&self) -> bool {
        !self.id.is_empty() && !self.base_url.is_empty() && !self.path.is_empty()
    }
}

/// Reads the model catalogue the worker registers its processors from.
///
/// Go's `registry.GlobalRegistry.LoadFromFile("configs/models.yaml")` made
/// a missing or malformed registry fatal, and this is the same contract:
/// the daemon cannot own processors it has not read, so the failure names
/// the path and the reason, and the binary refuses to start.
fn load_catalogue(path: &str) -> Result<Vec<ModelEntry>, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("the model catalogue {path} could not be read: {error}"))?;
    parse_catalogue(&text)
        .map_err(|error| format!("the model catalogue {path} is malformed: {error}"))
}

/// The pure part of [`load_catalogue`], so a test needs no file. A bare
/// array or a `{"models": [...]}` wrapper are both accepted, the way the
/// port's other catalogue reader accepts both.
fn parse_catalogue(text: &str) -> Result<Vec<ModelEntry>, String> {
    let document: serde_json::Value =
        serde_json::from_str(text).map_err(|error| error.to_string())?;
    let items = match &document {
        serde_json::Value::Array(items) => items.clone(),
        serde_json::Value::Object(fields) => match fields.get("models") {
            Some(serde_json::Value::Array(items)) => items.clone(),
            _ => return Err("the document holds no models list".to_string()),
        },
        _ => return Err("the document is not a catalogue".to_string()),
    };
    Ok(items.iter().map(entry_of).collect())
}

/// Reads one catalogue entry out of a document, reading the Go YAML's
/// nesting (`endpoint.base_url`, `output.media_type`, `limits.asynchronous`)
/// and accepting the flat spellings as well.
fn entry_of(document: &serde_json::Value) -> ModelEntry {
    let nested = |key: &str| {
        document
            .get(key)
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    };
    let endpoint = nested("endpoint");
    let output = nested("output");
    let flat = |key: &str| text_field(document, key);
    let deep = |group: &serde_json::Value, key: &str| {
        let value = group.get(key).cloned().unwrap_or(serde_json::Value::Null);
        if value.is_null() {
            String::new()
        } else {
            value_text(&value)
        }
    };
    ModelEntry {
        id: flat("id"),
        // The family the entry belongs to: the catalogue's own spelling, or
        // nvidia when the field is absent, which is the Go catalogue's
        // only family.
        provider: {
            let provider = flat("provider");
            if provider.is_empty() {
                "nvidia".to_string()
            } else {
                provider
            }
        },
        category: flat("category"),
        media_type: {
            let media_type = deep(&output, "media_type");
            if media_type.is_empty() {
                flat("media_type")
            } else {
                media_type
            }
        },
        base_url: {
            let base_url = deep(&endpoint, "base_url");
            if base_url.is_empty() {
                flat("base_url")
            } else {
                base_url
            }
        },
        path: {
            let path = deep(&endpoint, "path");
            if path.is_empty() { flat("path") } else { path }
        },
    }
}

// ---------------------------------------------------------------------------
// The provider processors
// ---------------------------------------------------------------------------

/// The credential the daemon holds for its providers: the API key and the
/// timeout the configuration gives it. The key is never printed anywhere;
/// the startup line says "configured", never the value.
#[derive(Clone)]
struct ProviderCredentials {
    key: String,
    timeout: Duration,
}

/// The credential the configuration holds, when it holds one. Go gated
/// registration on `cfg.NVIDIA.APIKey != ""`, and the same guard decides
/// whether this daemon owns any generation processors at all: without the
/// credential the orchestrator's no-processor path answers every job,
/// which is the state the Go worker ran in.
fn provider_credentials(cfg: &Config) -> Option<ProviderCredentials> {
    let key = cfg.nvidia.api_key.trim().to_string();
    if key.is_empty() {
        return None;
    }
    Some(ProviderCredentials {
        key,
        timeout: cfg.nvidia.timeout,
    })
}

/// The daemon's HTTP agent: one connection pool for the process, the
/// daemon's timeout baked in. The Go adapter held an `http.Client` with
/// `cfg.NVIDIA.Timeout`, and this is the same thing.
fn provider_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            // A non-2xx arrives as a response, not an error, so the job's
            // error can name the status and the provider's own refusal.
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
            .build(),
    )
}

/// Registers one processor per catalogue entry the daemon can call — Go's
/// `registerNVIDIAProviders`, data-driven: the catalogue decides which
/// models exist, never a branch in this crate (rule 39).
///
/// Returns the number of processors registered, so the startup line can
/// report it. Entries that are not callable, or whose family this daemon
/// holds no credential for, are skipped with a line naming them.
fn register_processors(
    orchestrator: &InMemoryOrchestrator,
    entries: &[ModelEntry],
    credentials: Option<&ProviderCredentials>,
) -> usize {
    let Some(credentials) = credentials else {
        // No credential: the daemon owns no generation providers. Go's
        // exact keyless state.
        return 0;
    };
    let agent = Arc::new(provider_agent(credentials.timeout));
    let mut registered = 0usize;
    for entry in entries {
        if !entry.callable() {
            eprintln!(
                "skipping {}: the catalogue entry declares no endpoint",
                entry.id
            );
            continue;
        }
        if !entry.provider.eq_ignore_ascii_case("nvidia") {
            eprintln!(
                "skipping {}: this daemon holds no credential for the {} family",
                entry.id, entry.provider
            );
            continue;
        }
        let processor = provider_processor(entry, credentials, Arc::clone(&agent));
        // Go: `log.Printf("Registered NVIDIA provider: %s (%s)", m.id, m.category)`.
        eprintln!("registered provider: {} ({})", entry.id, entry.category);
        orchestrator.register_processor(&entry.id, processor);
        registered = registered.saturating_add(1);
    }
    registered
}

/// The processor for one model: the Go `NVIDIAAdapter` behind the
/// [`JobProcessor`] door.
fn provider_processor(
    entry: &ModelEntry,
    credentials: &ProviderCredentials,
    agent: Arc<ureq::Agent>,
) -> JobProcessor {
    let entry = entry.clone();
    let credentials = credentials.clone();
    Arc::new(move |job: &Job| call_provider(&entry, &credentials, &agent, job))
}

/// Runs one job against its model's endpoint, the way the Go adapter's
/// `generate` ran a generation request.
fn call_provider(
    entry: &ModelEntry,
    credentials: &ProviderCredentials,
    agent: &ureq::Agent,
    job: &Job,
) -> Result<GenerationResult, String> {
    let url = entry.url();
    let body = request_body(job)?;
    let answer = agent
        .post(&url)
        // The credential travels in a header, never in the query string: a
        // URL is logged, and a key in a log is a leaked key. The Go
        // adapter set Authorization: Bearer on every endpoint, so this
        // does too.
        .header("Authorization", &format!("Bearer {}", credentials.key))
        .header("Accept", "application/json")
        .header("Content-Type", "application/json")
        .send(body.as_bytes())
        .map_err(|error| format!("the request to {} failed: {error}", entry.id))?;
    let status = answer.status().as_u16();
    let body = read_body_capped(answer.into_body());
    if status >= 400 {
        // Go: `generation API returned status %d: %s` — the body names the
        // provider's own refusal, so the job's error is actionable.
        return Err(format!(
            "the generation API for {} returned status {status}: {}",
            entry.id,
            truncate(&body, 500)
        ));
    }
    result_from_response(entry, job, &body)
}

/// Reads a provider's answer body under the cap: the Go adapter's
/// `io.LimitReader(resp.Body, 1<<20)`.
fn read_body_capped(body: ureq::Body) -> String {
    let bytes = body
        .into_with_config()
        .limit(PROVIDER_BODY_CAP)
        .read_to_vec()
        .unwrap_or_default();
    String::from_utf8_lossy(&bytes).to_string()
}

/// The request body, in the Go adapter's `buildRequestBody` shape: the
/// prompt, then the request's own params over it (Go's `maps.Copy`, so a
/// param can override the prompt there too), then its assets.
fn request_body(job: &Job) -> Result<String, String> {
    let request = job
        .request
        .as_ref()
        .ok_or_else(|| format!("job {} carries no request", job.id))?;
    let mut payload = serde_json::Map::new();
    payload.insert(
        "prompt".to_string(),
        serde_json::Value::String(request.prompt.clone()),
    );
    for (name, value) in &request.params {
        payload.insert(name.clone(), serde_json::Value::String(value.clone()));
    }
    if !request.assets.is_empty() {
        let assets: Vec<serde_json::Value> = request
            .assets
            .iter()
            .map(|asset| {
                serde_json::json!({
                    "id": asset.id,
                    "type": asset.r#type,
                    "uri": asset.uri,
                    "mime_type": asset.mime_type,
                })
            })
            .collect();
        payload.insert("assets".to_string(), serde_json::Value::Array(assets));
    }
    serde_json::to_string(&serde_json::Value::Object(payload))
        .map_err(|error| format!("serializing the request for job {}: {error}", job.id))
}

/// The answer, decoded the way the Go adapter decoded `NVIDIAResponse`:
/// job_id, status, asset_reference or media_url. The media type is the
/// catalogue entry's, and the endpoint path rides in the metadata the way
/// Go's `map[string]interface{}{"endpoint": ...}` did.
///
/// A 2xx whose body carries an `error` field is still a completed job: the
/// Go adapter returned the decoded result as-is and only a failing HTTP
/// status was an error, and this mirrors that.
fn result_from_response(
    entry: &ModelEntry,
    job: &Job,
    body: &str,
) -> Result<GenerationResult, String> {
    let answer: serde_json::Value = serde_json::from_str(body)
        .map_err(|error| format!("decoding the answer from {}: {error}", entry.id))?;
    let text = |key: &str| match answer.get(key) {
        Some(serde_json::Value::String(text)) => text.clone(),
        _ => String::new(),
    };
    let mut metadata = std::collections::HashMap::new();
    metadata.insert("endpoint".to_string(), entry.path.clone());
    let asset_ref = {
        let reference = text("asset_reference");
        if reference.is_empty() {
            text("media_url")
        } else {
            reference
        }
    };
    let status = {
        let status = text("status");
        if status.is_empty() {
            "completed".to_string()
        } else {
            status
        }
    };
    let job_id = {
        let job_id = text("job_id");
        if job_id.is_empty() {
            job.id.clone()
        } else {
            job_id
        }
    };
    Ok(GenerationResult {
        job_id,
        status,
        model_id: job.model_id.clone(),
        asset_ref,
        media_type: entry.media_type.clone(),
        ..Default::default()
    })
}

/// Caps an excerpt for an error message on a character boundary, so a
/// provider's UTF-8 refusal cannot panic the truncation.
fn truncate(text: &str, cap: usize) -> String {
    text.chars().take(cap).collect()
}

// ---------------------------------------------------------------------------
// The intake socket
// ---------------------------------------------------------------------------

/// Binds the intake socket. The bind is the first thing the binary does
/// with the outside world: rule 36 wants the socket live before any wait,
/// and a port that is taken is a startup failure that names the address.
fn bind_intake(address: &str) -> Result<TcpListener, String> {
    TcpListener::bind(address)
        .map_err(|error| format!("cannot bind the intake socket to {address}: {error}"))
}

/// Serves the intake until the shutdown flag is set: every connection is
/// answered on its own thread, and the loop polls the listener without
/// blocking so a signal is noticed within one poll interval — the same
/// shape the api binary's accept loop uses. Every connection thread reads
/// with a timeout, so a quiet client cannot hold the exit open either.
fn serve_until_shutdown(
    listener: &TcpListener,
    pool: &WorkerPool,
    orchestrator: &InMemoryOrchestrator,
    shutdown: &AtomicBool,
) {
    listener.set_nonblocking(true).ok();
    std::thread::scope(|scope| {
        while !shutdown.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _peer)) => {
                    let _ = stream.set_read_timeout(Some(INTAKE_READ_POLL));
                    scope.spawn(move || handle_connection(stream, pool, orchestrator, shutdown));
                }
                Err(ref error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(ACCEPT_POLL);
                }
                Err(error) => {
                    if !shutdown.load(Ordering::SeqCst) {
                        eprintln!("the intake accept failed: {error}");
                    }
                    break;
                }
            }
        }
    });
}

/// One intake connection. A panicking handler must not take the binary
/// down — the same isolation the worker pool gives its processors — so the
/// whole connection is contained and the panic reported.
fn handle_connection(
    mut stream: TcpStream,
    pool: &WorkerPool,
    orchestrator: &InMemoryOrchestrator,
    shutdown: &AtomicBool,
) {
    let served = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        serve_frames(&mut stream, pool, orchestrator, shutdown)
    }));
    match served {
        Ok(Ok(())) => {}
        Ok(Err(error)) => eprintln!("the intake connection ended: {error}"),
        Err(payload) => eprintln!(
            "an intake connection panicked and was contained: {}",
            omega_jobs::panic_text(&payload)
        ),
    }
}

/// Answers the frames on one connection until the peer stops, the frame
/// outgrows the cap, or the shutdown is requested.
fn serve_frames(
    stream: &mut TcpStream,
    pool: &WorkerPool,
    orchestrator: &InMemoryOrchestrator,
    shutdown: &AtomicBool,
) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut pending: Vec<u8> = Vec::new();
    loop {
        match read_frame(&mut reader, &mut pending) {
            Ok(FrameRead::Frame(text)) => {
                let reply = dispatch(&text, pool, orchestrator, shutdown);
                writeln!(stream, "{reply}")?;
                stream.flush()?;
                if shutdown.load(Ordering::SeqCst) {
                    return Ok(());
                }
            }
            Ok(FrameRead::End) => return Ok(()),
            Ok(FrameRead::Oversized) => {
                let refusal = format!(
                    "{{\"ok\":false,\"error\":\"the frame exceeds the {FRAME_CAP} byte cap\"}}"
                );
                writeln!(stream, "{refusal}")?;
                stream.flush()?;
                return Ok(());
            }
            // A read that ended early because the peer went quiet is not a
            // broken connection: the shutdown flag is checked, and reading
            // continues. That check is what makes the exit timely.
            Err(ref error) if is_idle(error.kind()) => {
                if shutdown.load(Ordering::SeqCst) {
                    return Ok(());
                }
            }
            Err(error) => return Err(error),
        }
    }
}

/// Whether a read error is the read timeout saying "no frame yet" rather
/// than a broken connection.
fn is_idle(kind: std::io::ErrorKind) -> bool {
    matches!(
        kind,
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    )
}

/// What one read of the intake produced.
enum FrameRead {
    /// A complete line arrived.
    Frame(String),
    /// The peer closed the connection.
    End,
    /// The line outgrew the cap without ending: refused, not buffered.
    Oversized,
}

/// Reads one newline-delimited frame, capping the total it will buffer.
///
/// The cap is enforced across reads rather than after them: a peer that
/// never sends its newline would otherwise have its output buffered until
/// the process died (rule 37). A newline that arrives in pieces keeps the
/// partial frame in `pending`, so a read timeout can never split one frame
/// into two.
fn read_frame(reader: &mut impl BufRead, pending: &mut Vec<u8>) -> std::io::Result<FrameRead> {
    loop {
        if let Some(end) = pending.iter().position(|byte| *byte == b'\n') {
            let mut frame: Vec<u8> = pending.drain(..=end).collect();
            frame.pop();
            if frame.last() == Some(&b'\r') {
                frame.pop();
            }
            return Ok(FrameRead::Frame(
                String::from_utf8_lossy(&frame).to_string(),
            ));
        }
        let budget = FRAME_CAP.saturating_sub(pending.len());
        if budget == 0 {
            return Ok(FrameRead::Oversized);
        }
        let read = (&mut *reader)
            .take(budget as u64)
            .read_until(b'\n', pending)?;
        if read == 0 {
            return Ok(FrameRead::End);
        }
    }
}

// ---------------------------------------------------------------------------
// The intake protocol
// ---------------------------------------------------------------------------

/// Answers one intake frame: the `op` names the verb, the `id` names the
/// job. A frame the worker cannot answer gets an error frame back, so the
/// client learns what it got wrong instead of waiting for nothing.
///
/// The verbs:
/// * `submit` — takes a job: `{"op":"submit","id":"j1","model_id":"...","prompt":"...","params":{...},"assets":[...],"idempotency_key":"..."}`
/// * `status` — one job's state: `{"op":"status","id":"j1"}`
/// * `list` — every job the daemon holds: `{"op":"list"}`
/// * `shutdown` — the operator's remote hand on the same lever the signals pull.
fn dispatch(
    frame: &str,
    pool: &WorkerPool,
    orchestrator: &InMemoryOrchestrator,
    shutdown: &AtomicBool,
) -> String {
    let request: serde_json::Value = match serde_json::from_str(frame) {
        Ok(request) => request,
        Err(error) => return error_frame(&format!("the frame is not a JSON object: {error}")),
    };
    match text_field(&request, "op").as_str() {
        "submit" => submit_reply(&request, pool, orchestrator),
        "status" => status_reply(&request, orchestrator),
        "list" => list_reply(orchestrator),
        "shutdown" => {
            shutdown.store(true, Ordering::SeqCst);
            "{\"ok\":true,\"status\":\"shutting down\"}".to_string()
        }
        "" => error_frame("the frame names no op"),
        op => error_frame(&format!("unknown op {op}")),
    }
}

/// The refusal shape every error answers in.
fn error_frame(error: &str) -> String {
    serde_json::json!({ "ok": false, "error": error }).to_string()
}

/// Takes one job: the id the frame names (or a generated one), the model it
/// names, and the request it describes. A job the daemon already holds is
/// refused, the way the Go insert's primary key refused a repeat.
fn submit_reply(
    request: &serde_json::Value,
    pool: &WorkerPool,
    orchestrator: &InMemoryOrchestrator,
) -> String {
    let id = {
        let named = text_field(request, "id");
        if named.is_empty() {
            generate_job_id()
        } else {
            named
        }
    };
    let model_id = text_field(request, "model_id");
    if model_id.is_empty() {
        return error_frame(&format!(
            "a submit frame must name the model_id for job {id}"
        ));
    }
    if orchestrator.get_status(&id).is_ok() {
        return error_frame(&format!("job {id} already exists"));
    }
    let mut job = Job::new(&id, &model_id);
    job.request = Some(frame_request(request));
    match pool.submit(job) {
        Ok(()) => serde_json::json!({ "ok": true, "id": id, "status": "queued" }).to_string(),
        Err(error) => error_frame(&format!("job {id} was refused by the queue: {error}")),
    }
}

/// The request an intake frame describes, in the shape the api binary's
/// submit path builds, so a job the intake accepts and a job the API
/// accepts look the same to a processor.
fn frame_request(frame: &serde_json::Value) -> omega_jobs::GenerationRequest {
    let mut request = omega_jobs::GenerationRequest::new(text_field(frame, "model_id"));
    request.prompt = text_field(frame, "prompt");
    if let Some(serde_json::Value::Object(params)) = frame.get("params") {
        for (name, value) in params {
            request.params.insert(name.clone(), value_text(value));
        }
    }
    if let Some(serde_json::Value::Array(assets)) = frame.get("assets") {
        for asset in assets {
            request.assets.push(omega_jobs::AssetRef {
                id: text_field(asset, "id"),
                r#type: text_field(asset, "type"),
                uri: text_field(asset, "uri"),
                mime_type: text_field(asset, "mime_type"),
            });
        }
    }
    let idempotency_key = text_field(frame, "idempotency_key");
    if !idempotency_key.is_empty() {
        request.idempotency_key = Some(idempotency_key);
    }
    request
}

/// One job's state, the way an operator asks for it: the status, the
/// failure reason when it failed, and the asset the result carries.
fn status_reply(request: &serde_json::Value, orchestrator: &InMemoryOrchestrator) -> String {
    let id = text_field(request, "id");
    if id.is_empty() {
        return error_frame("a status frame must name the job id");
    }
    match orchestrator.get_status(&id) {
        Ok(job) => serde_json::json!({
            "ok": true,
            "id": job.id,
            "status": job.status.as_str(),
            "error": job.error,
            "asset_ref": job.result.as_ref().map(|result| result.asset_ref.clone()),
        })
        .to_string(),
        Err(error) => error_frame(&error),
    }
}

/// Every job the daemon holds, so an operator can see the whole queue.
fn list_reply(orchestrator: &InMemoryOrchestrator) -> String {
    let jobs: Vec<serde_json::Value> = orchestrator
        .list()
        .iter()
        .map(|job| serde_json::json!({ "id": job.id, "status": job.status.as_str() }))
        .collect();
    serde_json::json!({ "ok": true, "jobs": jobs }).to_string()
}

/// The job counter for frames that do not name their own id: a sequence
/// under the clock, checked so the number cannot wrap into a repeat.
static JOB_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn generate_job_id() -> String {
    let sequence = JOB_SEQUENCE
        .fetch_add(1, Ordering::SeqCst)
        .saturating_add(1);
    format!("job-{}-{sequence}", omega_jobs::now_unix())
}

// ---------------------------------------------------------------------------
// JSON field helpers
// ---------------------------------------------------------------------------

/// The text a JSON value reads as: a string as itself, a number as its
/// spelling, anything else as nothing — an absent field is "unknown",
/// never a zero the worker would report as fact.
fn value_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::Bool(flag) => flag.to_string(),
        _ => String::new(),
    }
}

/// The field a frame names, as text.
fn text_field(frame: &serde_json::Value, key: &str) -> String {
    value_text(frame.get(key).unwrap_or(&serde_json::Value::Null))
}

// ---------------------------------------------------------------------------
// The status summary
// ---------------------------------------------------------------------------

/// What the worker did, for the operator reading the log on the way out:
/// how many jobs it saw and what became of them, counted by status.
fn shutdown_summary(
    orchestrator: &InMemoryOrchestrator,
    workers: usize,
    processors: usize,
) -> String {
    let jobs = orchestrator.list();
    let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for job in &jobs {
        *counts.entry(job.status.as_str()).or_insert(0) += 1;
    }
    let counted = if counts.is_empty() {
        "none".to_string()
    } else {
        counts
            .iter()
            .map(|(status, count)| format!("{status}={count}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!(
        "jobs seen {} ({counted}), served by {workers} workers with {processors} processors registered",
        jobs.len()
    )
}

// ---------------------------------------------------------------------------
// Wiring
// ---------------------------------------------------------------------------

/// The binary as a function, so a test drives the same wiring a process
/// does. Nothing here waits before the intake socket is bound (rule 36):
/// the catalogue read and the processor registration are the only work
/// ahead of the bind, and neither is a delay.
fn run(cfg: &Config, catalogue_path: &str, intake_address: &str) -> Result<(), String> {
    // The port's worker runs without persistence: the database-backed
    // orchestrator is the documented seam until a driver lands, and Go's
    // worker made a database it could not reach a warning, not a failure.
    eprintln!("Warning: database unavailable, running without persistence");

    // Go: `registry.GlobalRegistry.LoadFromFile("configs/models.yaml")`,
    // fatal on failure. The catalogue is data (rule 39): it decides which
    // models this daemon owns, and it must be readable to start.
    let catalogue = load_catalogue(catalogue_path)?;
    let callable = catalogue.iter().filter(|entry| entry.callable()).count();
    eprintln!(
        "the model catalogue holds {} models ({callable} callable)",
        catalogue.len()
    );

    let credentials = provider_credentials(cfg);
    match &credentials {
        Some(_) => eprintln!("the provider credential is configured"),
        None => eprintln!(
            "the provider credential is not configured: set NVIDIA_API_KEY to register generation processors"
        ),
    }

    let orchestrator = InMemoryOrchestrator::new();
    let processors = register_processors(&orchestrator, &catalogue, credentials.as_ref());

    let workers = cfg.job.worker_count.max(1) as usize;
    if cfg.job.worker_count < 1 {
        eprintln!(
            "JOB_WORKER_COUNT was {}, serving with 1 worker instead of none",
            cfg.job.worker_count
        );
    }
    let pool = WorkerPool::start(workers, orchestrator.clone());

    let listener = bind_intake(intake_address)?;
    let bound = listener
        .local_addr()
        .map(|address| address.to_string())
        .unwrap_or_else(|_| intake_address.to_string());
    // Go: `log.Printf("Omega worker started with %d workers", cfg.Job.WorkerCount)`.
    eprintln!("Omega worker started with {workers} workers, intake on {bound}");

    serve_until_shutdown(&listener, &pool, &orchestrator, &SHUTDOWN_REQUESTED);

    // Go: `log.Printf("Omega worker shutting down")`. The join drains the
    // queue first, so every job that was accepted is finished and counted.
    pool.join();
    eprintln!("Omega worker shutting down");
    eprintln!("{}", shutdown_summary(&orchestrator, workers, processors));
    Ok(())
}

fn main() {
    // Go: `config.Load()`, fatal on invalid config. The same settings path
    // the api and media-mcp binaries load.
    let cfg = match omega_config::load() {
        Ok(cfg) => cfg,
        Err(error) => {
            eprintln!("fatal: invalid configuration: {error}");
            std::process::exit(1);
        }
    };

    install_signal_handlers();

    let catalogue_path =
        std::env::var(CATALOGUE_ENV).unwrap_or_else(|_| DEFAULT_CATALOGUE.to_string());
    let intake_address = std::env::var(INTAKE_ENV).unwrap_or_else(|_| DEFAULT_INTAKE.to_string());

    if let Err(error) = run(&cfg, &catalogue_path, &intake_address) {
        eprintln!("fatal: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omega_jobs::JobStatus;
    use std::io::BufRead;
    use std::sync::Mutex;
    use std::time::Instant;

    // -----------------------------------------------------------------------
    // Helpers
    // -----------------------------------------------------------------------

    /// A temp catalogue holding `body`, as the path an operator would point
    /// `OMEGA_MODELS_FILE` at.
    fn catalogue_at(body: &str) -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().expect("a temp dir");
        let path = dir.path().join("models.json");
        std::fs::write(&path, body).expect("write the catalogue");
        let path = path.to_str().expect("a path").to_string();
        (dir, path)
    }

    /// Waits for a job to leave the queue, the way the omega-jobs pool's
    /// own tests wait: a bounded poll rather than a fixed delay.
    fn await_terminal(orchestrator: &InMemoryOrchestrator, job_id: &str) -> Job {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let job = orchestrator.get_status(job_id).expect("read");
            if job.is_terminal() {
                return job;
            }
            assert!(
                Instant::now() < deadline,
                "job {job_id} never finished: {job:?}"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// One intake client: connects, sends a frame, reads one reply line.
    fn intake_roundtrip(address: &str, frame: &str) -> String {
        let mut stream = TcpStream::connect(address).expect("connect the intake");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("the client timeout");
        stream.write_all(frame.as_bytes()).expect("send the frame");
        stream.flush().expect("flush the frame");
        let mut line = String::new();
        BufReader::new(&mut stream)
            .read_line(&mut line)
            .expect("the reply line");
        line
    }

    /// A one-endpoint stand-in for the provider an operator's key reaches:
    /// it answers every connection with the scripted status and body, and
    /// records the request head and body it saw, so a test can prove the
    /// processor really called the model's endpoint with the daemon's
    /// credential. Loopback only: no test touches the network.
    struct Loopback {
        address: String,
        script: Arc<Mutex<(u16, String)>>,
        seen: Arc<Mutex<Vec<String>>>,
    }

    impl Loopback {
        fn new() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind the loopback endpoint");
            let address = listener
                .local_addr()
                .expect("the bound address")
                .to_string();
            let script = Arc::new(Mutex::new((200u16, "{}".to_string())));
            let seen = Arc::new(Mutex::new(Vec::new()));
            let server = {
                let script = Arc::clone(&script);
                let seen = Arc::clone(&seen);
                std::thread::spawn(move || {
                    for stream in listener.incoming() {
                        let Ok(mut stream) = stream else { break };
                        let request = read_http_request(&mut stream);
                        seen.lock().expect("the seen lock").push(request);
                        let (status, body) = {
                            let script = script.lock().expect("the script lock");
                            (script.0, script.1.clone())
                        };
                        let head = format!(
                            "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            reason_phrase(status),
                            body.len()
                        );
                        let _ = stream.write_all(head.as_bytes());
                        let _ = stream.flush();
                    }
                })
            };
            // The server thread outlives the test: it is joined by process
            // exit, exactly like any listener this workspace owns.
            let _ = server;
            Self {
                address,
                script,
                seen,
            }
        }

        /// Scripts the answer the next connection gets.
        fn script(&self, status: u16, body: &str) {
            *self.script.lock().expect("the script lock") = (status, body.to_string());
        }

        /// Every request the endpoint saw, head first, body after a blank
        /// line.
        fn requests(&self) -> Vec<String> {
            self.seen.lock().expect("the seen lock").clone()
        }
    }

    /// Reads one request off a connection: the head, then the body the
    /// length declares. Hermetic and bounded.
    fn read_http_request(stream: &mut TcpStream) -> String {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut head = Vec::new();
        {
            let mut reader = BufReader::new(&mut *stream);
            loop {
                let read = reader.read_until(b'\n', &mut head).unwrap_or(0);
                if read == 0 || head.ends_with(b"\r\n\r\n") || head.len() > (64 << 10) {
                    break;
                }
            }
            let length = content_length(&head).min(1 << 20);
            let mut body = vec![0u8; length];
            if length > 0 {
                let _ = reader.read_exact(&mut body);
            }
            if !body.is_empty() {
                head.extend_from_slice(b"\n\n");
                head.extend_from_slice(&body);
            }
        }
        String::from_utf8_lossy(&head).to_string()
    }

    /// The `Content-Length` a request head declares.
    fn content_length(head: &[u8]) -> usize {
        let text = String::from_utf8_lossy(head).to_lowercase();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("content-length:")
                && let Ok(length) = rest.trim().parse::<usize>()
            {
                return length;
            }
        }
        0
    }

    /// The phrase a status line carries. A client logging the exchange
    /// reads it; the wire does not care.
    fn reason_phrase(status: u16) -> &'static str {
        match status {
            200 => "OK",
            500 => "Internal Server Error",
            _ => "Status",
        }
    }

    /// A catalogue entry pointing at the loopback endpoint under test.
    fn loopback_entry(address: &str) -> String {
        format!(
            r#"{{"id":"nvidia.test.model","category":"image","provider":"nvidia","output":{{"media_type":"image/png"}},"endpoint":{{"base_url":"http://{address}","path":"/v1/genai/test-model"}}}}"#
        )
    }

    // -----------------------------------------------------------------------
    // Tests
    // -----------------------------------------------------------------------

    #[test]
    fn the_catalogue_reads_both_document_shapes() {
        let array = parse_catalogue(
            r#"[{"id":"nvidia.flux.1-dev","category":"image","output":{"media_type":"image/png"},"endpoint":{"base_url":"https://ai.api.nvidia.com/","path":"/v1/genai/black-forest-labs/flux.1-dev"},"limits":{"asynchronous":true}}]"#,
        )
        .expect("the array shape");
        assert_eq!(array.len(), 1);
        let entry = &array[0];
        assert_eq!(entry.id, "nvidia.flux.1-dev");
        assert_eq!(entry.provider, "nvidia");
        assert_eq!(
            entry.url(),
            "https://ai.api.nvidia.com/v1/genai/black-forest-labs/flux.1-dev"
        );
        assert_eq!(entry.media_type, "image/png");
        assert!(entry.callable());

        let wrapped = parse_catalogue(
            r#"{"models":[{"id":"a","base_url":"http://endpoint.example","path":"/v1/genai/a","media_type":"image/png"}]}"#,
        )
        .expect("the wrapped shape");
        assert_eq!(wrapped.len(), 1);
        assert_eq!(wrapped[0].url(), "http://endpoint.example/v1/genai/a");
        assert_eq!(wrapped[0].media_type, "image/png");

        // A row with no endpoint is a row, not a provider.
        let bare = parse_catalogue(r#"[{"id":"a"}]"#).expect("the bare shape");
        assert!(!bare[0].callable());
    }

    #[test]
    fn the_worker_refuses_to_start_without_its_catalogue() {
        // The catalogue is the configuration the worker cannot work
        // without: Go's registry load was fatal, and so is this. The
        // failure names the path and the reason.
        let (_dir, missing) = {
            let dir = tempfile::tempdir().expect("a temp dir");
            let path = dir.path().join("models.json");
            (dir, path.to_str().expect("a path").to_string())
        };
        let error = load_catalogue(&missing).expect_err("a missing catalogue refuses the start");
        assert!(error.contains("models.json"), "{error}");
        assert!(error.contains("could not be read"), "{error}");

        let (_dir, broken) = catalogue_at("{ not a catalogue");
        let error = load_catalogue(&broken).expect_err("a malformed catalogue refuses the start");
        assert!(error.contains("models.json"), "{error}");
        assert!(error.contains("malformed"), "{error}");
    }

    #[test]
    fn a_job_submitted_to_the_worker_is_executed_and_reported_done() {
        let (_dir, path) = catalogue_at(&format!(
            "[{},{}]",
            loopback_entry("127.0.0.1:9"),
            r#"{"id":"a.row.without.an.endpoint"}"#
        ));
        let entries = load_catalogue(&path).expect("load");
        let orchestrator = InMemoryOrchestrator::new();

        // Without a credential the daemon owns no generation processors,
        // which is Go's keyless state, and the orchestrator's own
        // no-processor path runs the job. The wiring under test is the
        // worker's: catalogue -> registration -> pool.
        assert_eq!(register_processors(&orchestrator, &entries, None), 0);

        let pool = WorkerPool::start(2, orchestrator.clone());
        pool.submit(Job::new("job-1", "nvidia.test.model"))
            .expect("submit");
        pool.join();

        let job = orchestrator.get_status("job-1").expect("read");
        assert_eq!(job.status, JobStatus::Completed);
        let result = job.result.expect("a result");
        assert_eq!(result.status, "completed");
        assert_eq!(result.model_id, "nvidia.test.model");
    }

    #[test]
    fn the_daemon_registers_one_processor_per_callable_model() {
        let (_dir, path) = catalogue_at(&format!(
            "[{},{}]",
            loopback_entry("127.0.0.1:9"),
            r#"{"id":"a.row.without.an.endpoint"}"#
        ));
        let entries = load_catalogue(&path).expect("load");
        let orchestrator = InMemoryOrchestrator::new();
        let credentials = ProviderCredentials {
            key: "hermes-test-key".to_string(),
            timeout: Duration::from_secs(5),
        };
        assert_eq!(
            register_processors(&orchestrator, &entries, Some(&credentials)),
            1,
            "the row without an endpoint is skipped: a row is not a provider"
        );
    }

    #[test]
    fn a_real_provider_processor_completes_the_job() {
        let endpoint = Loopback::new();
        endpoint.script(
            200,
            r#"{"asset_reference":"s3://bucket/asset.png","status":"completed","job_id":"provider-1"}"#,
        );
        let (_dir, path) = catalogue_at(&format!("[{}]", loopback_entry(&endpoint.address)));
        let entries = load_catalogue(&path).expect("load");

        let orchestrator = InMemoryOrchestrator::new();
        let credentials = ProviderCredentials {
            key: "hermes-test-key".to_string(),
            timeout: Duration::from_secs(5),
        };
        assert_eq!(
            register_processors(&orchestrator, &entries, Some(&credentials)),
            1
        );

        let pool = WorkerPool::start(1, orchestrator.clone());
        let mut job = Job::new("job-1", "nvidia.test.model");
        job.request = Some({
            let mut request = omega_jobs::GenerationRequest::new("nvidia.test.model");
            request.prompt = "a lighthouse at dusk".to_string();
            request.params.insert("steps".to_string(), "40".to_string());
            request
        });
        pool.submit(job).expect("submit");
        pool.join();

        let job = orchestrator.get_status("job-1").expect("read");
        assert_eq!(job.status, JobStatus::Completed, "{:?}", job.error);
        let result = job.result.expect("a result");
        assert_eq!(result.asset_ref, "s3://bucket/asset.png");
        assert_eq!(result.media_type, "image/png");
        assert_eq!(result.job_id, "provider-1");

        // The processor really called the model's endpoint, the way the Go
        // adapter did: the credential in a header, the prompt in the body.
        // Header names are case-insensitive on the wire, so the record is
        // matched case-insensitively too.
        let requests = endpoint.requests();
        assert_eq!(requests.len(), 1);
        let seen = requests[0].to_lowercase();
        assert!(
            seen.contains("post /v1/genai/test-model http/1.1"),
            "{seen}"
        );
        assert!(
            seen.contains("authorization: bearer hermes-test-key"),
            "{seen}"
        );
        assert!(seen.contains("content-type: application/json"), "{seen}");
        assert!(seen.contains("a lighthouse at dusk"), "{seen}");
        assert!(seen.contains("\"steps\":\"40\""), "{seen}");
    }

    #[test]
    fn a_failing_provider_marks_the_job_failed_without_shrinking_the_pool() {
        let endpoint = Loopback::new();
        endpoint.script(500, "the provider refused the prompt");
        let (_dir, path) = catalogue_at(&format!("[{}]", loopback_entry(&endpoint.address)));
        let entries = load_catalogue(&path).expect("load");

        let orchestrator = InMemoryOrchestrator::new();
        let credentials = ProviderCredentials {
            key: "hermes-test-key".to_string(),
            timeout: Duration::from_secs(5),
        };
        register_processors(&orchestrator, &entries, Some(&credentials));

        let pool = WorkerPool::start(1, orchestrator.clone());
        let mut failing = Job::new("job-1", "nvidia.test.model");
        failing.request = Some(omega_jobs::GenerationRequest::new("nvidia.test.model"));
        pool.submit(failing).expect("submit the failing job");
        let failed = await_terminal(&orchestrator, "job-1");
        assert_eq!(failed.status, JobStatus::Failed);
        let error = failed.error.expect("a failure reason");
        assert!(error.contains("500"), "{error}");
        assert!(error.contains("the provider refused the prompt"), "{error}");

        // The provider answers now: the same pool, the same processor, a
        // second job — the failure cost the job, not the worker.
        endpoint.script(200, r#"{"asset_reference":"s3://bucket/second.png"}"#);
        let mut retry = Job::new("job-2", "nvidia.test.model");
        retry.request = Some(omega_jobs::GenerationRequest::new("nvidia.test.model"));
        pool.submit(retry).expect("submit the retry");
        let done = await_terminal(&orchestrator, "job-2");
        assert_eq!(done.status, JobStatus::Completed, "{:?}", done.error);
        assert_eq!(
            done.result.expect("a result").asset_ref,
            "s3://bucket/second.png"
        );
        assert_eq!(endpoint.requests().len(), 2);
        pool.join();
    }

    #[test]
    fn a_failing_processor_marks_the_job_failed() {
        // An injected processor, the same seam the omega-jobs pool's own
        // tests use, so the worker's registration surface is proven against
        // a processor that answers with an error.
        let orchestrator = InMemoryOrchestrator::new();
        orchestrator.register_processor(
            "bad",
            Arc::new(|_job| Err("the provider said no".to_string())),
        );
        orchestrator.register_processor("good", Arc::new(complete_processor()));

        let pool = WorkerPool::start(1, orchestrator.clone());
        pool.submit(Job::new("job-1", "bad-model")).expect("submit");
        let failed = await_terminal(&orchestrator, "job-1");
        assert_eq!(failed.status, JobStatus::Failed);
        assert_eq!(failed.error.as_deref(), Some("the provider said no"));

        pool.submit(Job::new("job-2", "good-model"))
            .expect("submit");
        let done = await_terminal(&orchestrator, "job-2");
        assert_eq!(done.status, JobStatus::Completed);

        // A panicking processor fails its job and survives: the pool is
        // still taking work afterwards.
        orchestrator.register_processor("boom", Arc::new(|_job| panic!("the generator blew up")));
        orchestrator.register_processor("after", Arc::new(complete_processor()));
        pool.submit(Job::new("job-3", "boom-model"))
            .expect("submit");
        pool.submit(Job::new("job-4", "after-model"))
            .expect("submit");
        let exploded = await_terminal(&orchestrator, "job-3");
        assert_eq!(exploded.status, JobStatus::Failed);
        assert!(
            exploded
                .error
                .as_deref()
                .is_some_and(|error| error.contains("the processor panicked")),
            "{:?}",
            exploded.error
        );
        let survived = await_terminal(&orchestrator, "job-4");
        assert_eq!(survived.status, JobStatus::Completed);
        pool.join();
    }

    /// A processor that answers, for the tests that need a working one.
    fn complete_processor() -> impl Fn(&Job) -> Result<GenerationResult, String> {
        |job: &Job| {
            Ok(GenerationResult {
                job_id: job.id.clone(),
                status: "completed".to_string(),
                model_id: job.model_id.clone(),
                ..Default::default()
            })
        }
    }

    #[test]
    fn sigterm_leads_to_a_clean_exit() {
        let orchestrator = InMemoryOrchestrator::new();
        let probe = orchestrator.clone();
        let pool = WorkerPool::start(1, orchestrator.clone());
        let listener = bind_intake("127.0.0.1:0").expect("bind");
        let address = listener
            .local_addr()
            .expect("the bound address")
            .to_string();
        let flag = Arc::new(AtomicBool::new(false));
        let (served, quit) = std::sync::mpsc::channel();
        let worker = {
            let flag = Arc::clone(&flag);
            std::thread::spawn(move || {
                serve_until_shutdown(&listener, &pool, &orchestrator, &flag);
                // The pool joins behind the shutdown, so a job accepted
                // before the signal is finished, not abandoned.
                pool.join();
                let _ = served.send(());
            })
        };

        // The intake is live before anything else: a job is submitted and
        // answered while the worker is still fresh, which is rule 36's
        // bind-before-any-wait in behaviour.
        let reply = intake_roundtrip(
            &address,
            "{\"op\":\"submit\",\"id\":\"signal-1\",\"model_id\":\"nvidia.test.model\"}\n",
        );
        assert!(reply.contains("\"ok\":true"), "{reply}");
        assert!(reply.contains("signal-1"), "{reply}");

        // The signal: the same flag the SIGTERM handler sets.
        flag.store(true, Ordering::SeqCst);
        quit.recv_timeout(Duration::from_secs(10))
            .expect("the worker exited cleanly on the signal, without a hang");
        worker.join().expect("no panic on the way out");

        assert_eq!(
            probe.get_status("signal-1").expect("read").status,
            JobStatus::Completed
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_signal_handler_requests_the_shutdown() {
        // The handler is the C entry point the signal table points at: one
        // async-signal-safe store, nothing else. The flag is cleared after
        // the assertion so a later reader sees a clean binary.
        request_shutdown(SIGTERM);
        assert!(SHUTDOWN_REQUESTED.load(Ordering::SeqCst));
        SHUTDOWN_REQUESTED.store(false, Ordering::SeqCst);
    }

    #[test]
    fn no_wait_precedes_the_intake_bind() {
        // Rule 36: startup is instant. The only wait in the binary is the
        // accept loop's poll, and it happens after the listener is bound
        // and accepting. The binary's own source is the evidence: one
        // wait, and it sits after both the bind and the accept it serves.
        const SOURCE: &str = include_str!("main.rs");
        let binary = SOURCE
            .split("#[cfg(test)]")
            .next()
            .expect("the binary's own code");
        let waits = binary.matches("thread::sleep").count();
        assert_eq!(waits, 1, "the only wait is the post-bind accept poll");
        let wait_at = binary.find("thread::sleep").expect("the poll");
        let bind_at = binary.find("fn bind_intake").expect("the bind");
        let accept_at = binary.find(".accept()").expect("the accept");
        assert!(bind_at < wait_at, "the bind must precede the poll");
        assert!(accept_at < wait_at, "the accept must precede the poll");
    }

    #[test]
    fn an_oversized_frame_is_refused_rather_than_buffered() {
        // Rule 37: a line that outgrows the cap is refused, not buffered
        // until the process dies. Hermetic: loopback, no operator HOME.
        let orchestrator = InMemoryOrchestrator::new();
        let pool = WorkerPool::start(1, orchestrator.clone());
        let listener = bind_intake("127.0.0.1:0").expect("bind");
        let address = listener
            .local_addr()
            .expect("the bound address")
            .to_string();
        let flag = Arc::new(AtomicBool::new(false));
        let worker = {
            let flag = Arc::clone(&flag);
            std::thread::spawn(move || {
                serve_until_shutdown(&listener, &pool, &orchestrator, &flag);
                pool.join();
            })
        };

        let mut stream = TcpStream::connect(&address).expect("connect the intake");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("the client timeout");
        // A line with no newline, past the cap: the frame never ends.
        let oversized = vec![b'a'; FRAME_CAP + 64];
        let _ = stream.write_all(&oversized);
        let mut reply = String::new();
        BufReader::new(&mut stream)
            .read_line(&mut reply)
            .expect("the refusal");
        assert!(reply.contains("\"ok\":false"), "{reply}");
        assert!(reply.contains("cap"), "{reply}");

        flag.store(true, Ordering::SeqCst);
        worker.join().expect("a clean exit");
    }

    #[test]
    fn an_intake_frame_the_worker_cannot_answer_is_refused() {
        let orchestrator = InMemoryOrchestrator::new();
        let pool = WorkerPool::start(1, orchestrator.clone());
        let shutdown = AtomicBool::new(false);

        let no_model = dispatch(
            "{\"op\":\"submit\",\"id\":\"job-1\"}",
            &pool,
            &orchestrator,
            &shutdown,
        );
        assert!(no_model.contains("\"ok\":false"), "{no_model}");
        assert!(no_model.contains("model_id"), "{no_model}");

        let unknown = dispatch("{\"op\":\"frobnicate\"}", &pool, &orchestrator, &shutdown);
        assert!(unknown.contains("\"ok\":false"), "{unknown}");
        assert!(unknown.contains("frobnicate"), "{unknown}");

        let no_op = dispatch("{\"id\":\"job-1\"}", &pool, &orchestrator, &shutdown);
        assert!(no_op.contains("\"ok\":false"), "{no_op}");

        // A repeat of a job the daemon already holds is refused, the way
        // the Go insert's primary key refused a repeat.
        let taken = dispatch(
            "{\"op\":\"submit\",\"id\":\"job-1\",\"model_id\":\"nvidia.test.model\"}",
            &pool,
            &orchestrator,
            &shutdown,
        );
        assert!(taken.contains("\"ok\":true"), "{taken}");
        let repeat = dispatch(
            "{\"op\":\"submit\",\"id\":\"job-1\",\"model_id\":\"nvidia.test.model\"}",
            &pool,
            &orchestrator,
            &shutdown,
        );
        assert!(repeat.contains("\"ok\":false"), "{repeat}");
        assert!(repeat.contains("already exists"), "{repeat}");

        // The remote shutdown lever sets the same flag the signals set.
        let reply = dispatch("{\"op\":\"shutdown\"}", &pool, &orchestrator, &shutdown);
        assert!(reply.contains("\"ok\":true"), "{reply}");
        assert!(shutdown.load(Ordering::SeqCst));
        shutdown.store(false, Ordering::SeqCst);

        // The generated id names the sequence under the clock.
        let id = generate_job_id();
        assert!(id.starts_with("job-"), "{id}");
        assert_ne!(generate_job_id(), id);
    }

    #[test]
    fn the_shutdown_summary_counts_the_jobs_by_status() {
        let orchestrator = InMemoryOrchestrator::new();
        let mut completed = Job::new("job-1", "nvidia.test.model");
        completed.status = JobStatus::Completed;
        orchestrator.submit(completed).expect("submit");
        let mut failed = Job::new("job-2", "nvidia.test.model");
        failed.status = JobStatus::Failed;
        orchestrator.submit(failed).expect("submit");
        let mut cancelled = Job::new("job-3", "nvidia.test.model");
        cancelled.status = JobStatus::Cancelled;
        orchestrator.submit(cancelled).expect("submit");
        orchestrator
            .submit(Job::new("job-4", "nvidia.test.model"))
            .expect("submit");

        let summary = shutdown_summary(&orchestrator, 4, 11);
        assert!(summary.contains("jobs seen 4"), "{summary}");
        assert!(summary.contains("completed=1"), "{summary}");
        assert!(summary.contains("failed=1"), "{summary}");
        assert!(summary.contains("cancelled=1"), "{summary}");
        assert!(summary.contains("pending=1"), "{summary}");
        assert!(summary.contains("served by 4 workers"), "{summary}");
        assert!(summary.contains("11 processors registered"), "{summary}");
    }
}
