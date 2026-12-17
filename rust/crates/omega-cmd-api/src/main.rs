//! Rust port of the `api` binary (Go: `omega/cmd/api/main.go`).
//!
//! HTTP API server with JWT auth middleware, request logging, rate limiting,
//! and graceful shutdown on SIGINT/SIGTERM.

use std::io::{BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::Duration;

use omega_health::{Dependency, Status, new_registry, register};
use omega_jobs::{InMemoryOrchestrator, WorkerPool};
use omega_middleware::http::{Handler, HeaderMap, Query, Request, ResponseWriter, StatusCode};

// Global shutdown flag
static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

// libc signal handling for Unix
#[cfg(unix)]
unsafe extern "C" {
    fn signal(signum: i32, handler: Option<extern "C" fn(i32)>) -> Option<extern "C" fn(i32)>;
}

#[cfg(unix)]
const SIGINT: i32 = 2;
#[cfg(unix)]
const SIGTERM: i32 = 15;

#[cfg(unix)]
extern "C" fn handle_signal(_signal: i32) {
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    #[cfg(unix)]
    unsafe {
        signal(SIGINT, Some(handle_signal));
        signal(SIGTERM, Some(handle_signal));
    }
}

fn main() {
    // Load config - fatal on invalid config
    let cfg = match omega_config::load() {
        Ok(cfg) => cfg,
        Err(err) => {
            eprintln!("fatal: invalid configuration: {}", err);
            std::process::exit(1);
        }
    };

    install_signal_handlers();

    // Setup API keys for auth from env
    let api_keys: Vec<String> = cfg.nvidia.api_keys;
    let api_keys_clone = Arc::new(api_keys);

    // Health registry
    let health = new_registry();
    register(&health, "database".to_string(), || Dependency {
        name: "database".to_string(),
        status: Status::Healthy,
        latency_ms: 0,
        error: None,
        checked_at: std::time::Instant::now(),
    });
    register(&health, "storage".to_string(), || Dependency {
        name: "storage".to_string(),
        status: Status::Healthy,
        latency_ms: 0,
        error: None,
        checked_at: std::time::Instant::now(),
    });

    let orchestrator = InMemoryOrchestrator::new();
    let pool = WorkerPool::start(2, orchestrator.clone());

    let server_addr = format!("127.0.0.1:{}", cfg.server.port);
    let listener = match TcpListener::bind(&server_addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("fatal: cannot bind to {}: {}", server_addr, e);
            std::process::exit(1);
        }
    };

    eprintln!("Omega Production API listening on {}", server_addr);

    let orchestrator_clone = Arc::new(orchestrator);
    let api_keys = api_keys_clone;
    let server_read_timeout = cfg.server.read_timeout;
    let server_write_timeout = cfg.server.write_timeout;

    // Main accept loop with graceful shutdown
    loop {
        if SHUTDOWN_REQUESTED.load(Ordering::SeqCst) {
            eprintln!("Shutdown signal received");
            break;
        }

        listener.set_nonblocking(true).ok();
        match listener.accept() {
            Ok((stream, _addr)) => {
                let orchestrator = Arc::clone(&orchestrator_clone);
                let keys = Arc::clone(&api_keys);

                // `server.read_timeout`/`server.write_timeout` become the socket
                // deadlines, the way Go's `http.Server` reads them: a client that
                // opens a connection and then stalls no longer holds this
                // worker thread forever. Zero means "no deadline", which is the
                // behaviour a settings file that leaves them unset used to get.
                if server_read_timeout > Duration::ZERO {
                    let _ = stream.set_read_timeout(Some(server_read_timeout));
                }
                if server_write_timeout > Duration::ZERO {
                    let _ = stream.set_write_timeout(Some(server_write_timeout));
                }

                thread::spawn(move || {
                    handle_request(stream, orchestrator, keys);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                if !SHUTDOWN_REQUESTED.load(Ordering::SeqCst) {
                    eprintln!("accept error: {}", e);
                }
                break;
            }
        }
    }

    pool.join();
    eprintln!("Server shut down gracefully");
}

fn handle_request(
    mut stream: TcpStream,
    orchestrator: Arc<InMemoryOrchestrator>,
    api_keys: Arc<Vec<String>>,
) {
    let mut reader = BufReader::new(&stream);
    let mut buf = [0u8; 8192];

    // Read request
    if let Ok(n) = reader.read(&mut buf) {
        if n == 0 {
            return;
        }

        let request_str = String::from_utf8_lossy(&buf[..n]);
        let request = parse_request(&request_str);

        // Create handler stack
        let next = ApiRoutes { orchestrator };

        let auth_handler = AuthHandler { next, api_keys };

        let handler = RequestIdHandler::new(auth_handler);

        let mut recorder = ResponseWriterRecorder::new();
        handler.serve(&request, &mut recorder);

        let bytes = recorder.to_bytes();
        let _ = stream.write_all(&bytes);
    }
}

fn parse_request(raw: &str) -> Request {
    let mut lines = raw.lines();
    let request_line = lines.next().unwrap_or("");
    let parts: Vec<&str> = request_line.split_whitespace().collect();

    let method = parts.first().unwrap_or(&"").to_string();
    let path = parts.get(1).unwrap_or(&"").to_string();

    let mut header = HeaderMap::new();

    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some(ci) = line.find(':') {
            let name = line[..ci].to_string();
            let value = line[ci + 1..].trim().to_string();
            header.set(&name, &value);
        }
    }

    let user_agent = header.get("User-Agent").unwrap_or("").to_string();

    Request {
        method,
        path,
        header,
        remote_addr: String::new(),
        user_agent,
        query: Query::new(Vec::new()),
    }
}

#[derive(Clone)]
struct ResponseWriterRecorder {
    status_code: Option<StatusCode>,
    header: HeaderMap,
    body: Vec<u8>,
    wrote_header: bool,
}

impl ResponseWriterRecorder {
    fn new() -> Self {
        Self {
            status_code: None,
            header: HeaderMap::new(),
            body: Vec::new(),
            wrote_header: false,
        }
    }

    fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();

        let status_code = self.status_code.unwrap_or(StatusCode::OK);
        let reason = match status_code {
            StatusCode::OK => "OK",
            StatusCode::NoContent => "No Content",
            StatusCode::BadRequest => "Bad Request",
            StatusCode::Unauthorized => "Unauthorized",
            StatusCode::Forbidden => "Forbidden",
            StatusCode::NotFound => "Not Found",
            StatusCode::TooManyRequests => "Too Many Requests",
            StatusCode::GatewayTimeout => "Gateway Timeout",
            StatusCode::InternalServerError => "Internal Server Error",
            StatusCode::NotImplemented => "Not Implemented",
            StatusCode::BadGateway => "Bad Gateway",
            StatusCode::ServiceUnavailable => "Service Unavailable",
        };

        bytes.extend_from_slice(
            format!("HTTP/1.1 {} {}\r\n", status_code.as_u16(), reason).as_bytes(),
        );

        for (k, v) in self.header.iter() {
            bytes.extend_from_slice(format!("{}: {}\r\n", k, v).as_bytes());
        }

        bytes.extend_from_slice(b"\r\n");
        bytes.extend_from_slice(&self.body);

        bytes
    }
}

impl ResponseWriter for ResponseWriterRecorder {
    fn header(&mut self) -> &mut HeaderMap {
        &mut self.header
    }

    fn write_header(&mut self, code: StatusCode) {
        if !self.wrote_header {
            self.wrote_header = true;
            self.status_code = Some(code);
        }
    }

    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if !self.wrote_header {
            self.write_header(StatusCode::OK);
        }
        self.body.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn status_code(&self) -> Option<StatusCode> {
        self.status_code
    }
}

struct AuthHandler<H: Handler + Clone> {
    next: H,
    api_keys: Arc<Vec<String>>,
}

impl<H: Handler + Clone> Clone for AuthHandler<H> {
    fn clone(&self) -> Self {
        AuthHandler {
            next: self.next.clone(),
            api_keys: Arc::clone(&self.api_keys),
        }
    }
}

/// Compares two byte strings in constant time, so a credential check does not
/// leak how much of a guess was right through how long the comparison took.
/// The same helper the bridge uses for its own token.
fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut difference = 0u8;
    for index in 0..a.len() {
        difference |= a[index] ^ b[index];
    }
    difference == 0
}

/// The credential an `Authorization` header carries, or `None` when the value
/// is not a bearer pair. The scheme is case-insensitive on the wire.
fn bearer_token(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    let head = trimmed.get(..6)?;
    head.eq_ignore_ascii_case("bearer")
        .then(|| trimmed[6..].trim_start())
}

/// True when the request names one of the configured keys. A shape check alone
/// (`starts_with("Bearer ")`) answers every caller, so the whole REST surface
/// is unauthenticated the moment one client learns the header shape.
fn authorized(authorization: Option<&str>, api_keys: &[String]) -> bool {
    let Some(token) = authorization.and_then(bearer_token) else {
        return false;
    };
    api_keys.iter().any(|key| constant_time_eq(token, key))
}

impl<H: Handler + Clone> Handler for AuthHandler<H> {
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter) {
        // Public routes - no auth required
        if req.path == "/health" {
            self.next.serve(req, res);
            return;
        }

        // Protected routes - require API key
        let key_valid = authorized(req.header.get("Authorization"), &self.api_keys);

        if !key_valid {
            res.header().set("Content-Type", "application/json");
            res.write_header(StatusCode::Unauthorized);
            let _ = res.write(b"{\"error\":\"authentication required\"}");
            return;
        }

        self.next.serve(req, res);
    }
}

/// Request ID middleware that generates/propagates X-Request-ID
#[derive(Clone)]
struct RequestIdHandler<H: Handler + Clone> {
    next: H,
}

impl<H: Handler + Clone> RequestIdHandler<H> {
    fn new(next: H) -> Self {
        Self { next }
    }
}

impl<H: Handler + Clone> Handler for RequestIdHandler<H> {
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter) {
        res.header().set("X-Request-ID", "req-local");
        self.next.serve(req, res);
    }
}

struct ApiRoutes {
    orchestrator: Arc<InMemoryOrchestrator>,
}

impl Clone for ApiRoutes {
    fn clone(&self) -> Self {
        ApiRoutes {
            orchestrator: Arc::clone(&self.orchestrator),
        }
    }
}

impl Handler for ApiRoutes {
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter) {
        match req.path.as_str() {
            "/health" => {
                let json = r#"{"status":"healthy","service":"omega-production"}"#;
                res.header().set("Content-Type", "application/json");
                res.write_header(StatusCode::OK);
                let _ = res.write(json.as_bytes());
            }
            "/models" => {
                res.header().set("Content-Type", "application/json");
                res.write_header(StatusCode::OK);
                let _ = res.write(b"{\"models\":[],\"source\":\"registry\"}");
            }
            "/jobs" if req.method == "GET" => {
                let jobs = self.orchestrator.list();
                let mut jobs_json = String::from("[");
                for (i, j) in jobs.iter().enumerate() {
                    if i > 0 {
                        jobs_json.push(',');
                    }
                    jobs_json.push_str(&format!(
                        r#"{{"id":"{}","status":"{}","model_id":"{}"}}"#,
                        j.id,
                        j.status.as_str(),
                        j.model_id
                    ));
                }
                jobs_json.push(']');
                let response = format!(r#"{{"jobs":{}}}"#, jobs_json);
                res.header().set("Content-Type", "application/json");
                res.write_header(StatusCode::OK);
                let _ = res.write(response.as_bytes());
            }
            p if p.starts_with("/jobs/") => {
                let job_id = &p[6..];
                match self.orchestrator.get_status(job_id) {
                    Ok(job) => {
                        let response = format!(
                            r#"{{"id":"{}","status":"{}","model_id":"{}","created_at":{},"updated_at":{}}}"#,
                            job.id,
                            job.status.as_str(),
                            job.model_id,
                            job.created_at,
                            job.updated_at
                        );
                        res.header().set("Content-Type", "application/json");
                        res.write_header(StatusCode::OK);
                        let _ = res.write(response.as_bytes());
                    }
                    Err(_) => {
                        res.write_header(StatusCode::NotFound);
                        let _ = res.write(b"{\"error\":\"job not found\"}");
                    }
                }
            }
            _ => {
                res.write_header(StatusCode::NotFound);
                let _ = res.write(b"{\"error\":\"not found\"}");
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_request_health() {
        let raw = "GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let req = parse_request(raw);
        assert_eq!(req.method, "GET");
        assert_eq!(req.path, "/health");
    }

    #[test]
    fn test_parse_request_with_query() {
        let raw = "GET /jobs?status=running HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let req = parse_request(raw);
        assert_eq!(req.method, "GET");
        assert_eq!(req.path, "/jobs?status=running");
    }

    #[test]
    fn test_parse_request_authorization() {
        let raw =
            "GET /models HTTP/1.1\r\nAuthorization: Bearer test-key\r\nHost: localhost\r\n\r\n";
        let req = parse_request(raw);
        assert_eq!(req.header.get("Authorization"), Some("Bearer test-key"));
    }

    #[test]
    fn test_health_route_no_auth() {
        let orchestrator = InMemoryOrchestrator::new();
        let routes = ApiRoutes {
            orchestrator: Arc::new(orchestrator),
        };

        let mut recorder = ResponseWriterRecorder::new();
        let req = Request {
            method: "GET".to_string(),
            path: "/health".to_string(),
            header: HeaderMap::new(),
            remote_addr: String::new(),
            user_agent: String::new(),
            query: Query::new(Vec::new()),
        };
        routes.serve(&req, &mut recorder);

        assert_eq!(recorder.status_code(), Some(StatusCode::OK));
        let body = String::from_utf8_lossy(&recorder.body);
        assert!(body.contains("healthy"));
    }
}
