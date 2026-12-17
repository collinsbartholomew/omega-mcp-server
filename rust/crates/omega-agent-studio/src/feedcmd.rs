//! The `feed` command: the model-feed HTTP server, ported from `runFeed` in
//! `internal/autosvc/cli.go` over the complete `internal/feed` port
//! ([`omega_feed`]).
//!
//! The feed is the local endpoint the Omega production tools discover models
//! and provider keys from: agents register, take a key from the pool, and the
//! reverse proxy rotates that key when the upstream limits it. Go fronts the
//! endpoints with `net/http`, a health registry, a metrics endpoint and a
//! middleware chain; this port serves the same routes through the std-only
//! reader/writer the feed crate already answers over ([`omega_feed::server`]'s
//! `route`, the bearer auth included), behind the same rate-limit and CORS
//! policy, one thread per connection.
//!
//! ## Where Go's `http.Server` is approximated
//!
//! * **Shutdown** is the SIGTERM/SIGINT flag [`crate::cli::SHUTDOWN_REQUESTED`]
//!   the existing handlers set, polled between accepts — Go's
//!   `signal.NotifyContext` cancellation. The listener is non-blocking so an
//!   idle accept cannot outlive the daemon's stop, exactly like the bridge's
//!   accept loop.
//! * **One thread per connection** replaces Go's per-request goroutines: a
//!   request waiting on a stalled upstream must not hold the accept loop.
//! * **The write deadlines** Go's `http.Server` enforces are the reader's own
//!   ([`omega_bridge::http::HEADER_BUDGET`]); the feed crate owns them, so this
//!   module sets none of its own.

use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use omega_bridge::http::{self, Request, Response};
use omega_feed::middleware::{CorsMiddleware, Handler, RateLimiter};
use omega_feed::{KeyConfig, KeyPool, ModelFeedServer, ReverseProxy};
use omega_logging::{Attr, Logger};

use crate::config::Config;

/// How long an idle accept waits before re-checking the shutdown flag.
///
/// Go: the accept blocks in `ListenAndServe` until `Shutdown` closes the
/// listener. A std-only loop polls a flag instead, so the wake-up is quantised
/// to this slice; the feed's shutdown path only releases agents and returns,
/// so the granularity is behaviourally identical.
const FEED_ACCEPT_POLL: Duration = Duration::from_millis(250);

/// The CORS policy Go's `runFeed` builds when the settings carry no origins.
const DEFAULT_CORS_ORIGINS: &[&str] = &["http://localhost:3000", "http://localhost:8080"];

/// The methods and headers Go's CORS policy allows.
const CORS_METHODS: &[&str] = &["GET", "POST", "OPTIONS"];
const CORS_HEADERS: &[&str] = &["Authorization", "Content-Type", "X-Request-ID"];

/// Starts the feed server and serves until the process is signalled.
///
/// Go: `func runFeed(cfg Config, logger *slog.Logger) error`. The auth-token
/// refusal is the CLI's (it needs the configured settings, not a loaded
/// server); everything after it is here. Returns the process exit code.
pub fn run_feed_command(cfg: &Config, logger: &Logger, shutdown: &AtomicBool) -> i32 {
    // Go: `if !cfg.ModelFeed.Enabled { logger.Warn("feed.enabled is false;
    // starting anyway because the feed subcommand was requested") }`.
    if !cfg.model_feed.enabled {
        logger.warn(
            "feed.enabled is false; starting anyway because the feed subcommand was requested",
            &[],
        );
    }
    let Ok(port) = u16::try_from(cfg.model_feed.port) else {
        logger.error(
            "model feed port is not a TCP port",
            &[num("port", cfg.model_feed.port)],
        );
        return 1;
    };
    // The pool from the configured providers. Key-file providers (Token
    // Harbor accounts, nvidia5) carry no inline key, so they are resolved the
    // same way a probe resolves them instead of handing the pool an empty
    // string, and a provider that resolves to nothing is left out rather than
    // served as a dead key.
    let mut key_configs: Vec<KeyConfig> = Vec::with_capacity(cfg.providers.len());
    for provider in &cfg.providers {
        match provider.load_key(logger) {
            Ok(key) => key_configs.push(KeyConfig::new(
                provider.id.clone(),
                key,
                provider.base_url.clone(),
            )),
            Err(error) => logger.warn(
                "provider has no usable key; leaving it out of the feed key pool",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("error", error),
                ],
            ),
        }
    }
    let pool = Arc::new(KeyPool::new(&key_configs));
    pool.set_cooldown_duration(cfg.key_pool.cooldown_duration);
    pool.set_max_failures(cfg.key_pool.max_failures as i32);
    let proxy = Arc::new(ReverseProxy::new(Arc::clone(&pool), cfg.base_url.clone()));
    let server = Arc::new(ModelFeedServer::new(
        Arc::clone(&pool),
        proxy,
        cfg.model_feed.base_url.clone(),
        port,
        cfg.model_feed.auth_token.clone(),
    ));
    let handler = feed_handler(&server, cfg);
    // Rule 36: the key pool and the middleware are local work, so this bind is
    // the first thing that touches the network and nothing walks in front of
    // it. The daemon's own start order (the bridge binds before the config
    // writes, the feed binds before its first accept) is the same rule.
    let listener = match TcpListener::bind(("0.0.0.0", port)) {
        Ok(listener) => listener,
        Err(error) => {
            logger.error(
                "model feed server could not bind",
                &[
                    Attr::string("error", error.to_string()),
                    num("port", cfg.model_feed.port),
                ],
            );
            return 1;
        }
    };
    logger.info(
        "model feed server starting",
        &[num("port", cfg.model_feed.port)],
    );
    serve_feed(listener, handler, shutdown);
    // Go: every registered agent is released before the server returns, so a
    // restart does not inherit last run's assignments.
    for agent_id in server.get_agent_ids() {
        server.release_agent(&agent_id);
    }
    logger.info("model feed server stopped", &[]);
    0
}

/// The handler the feed serves: the routes behind the CORS policy behind the
/// rate limiter, in Go's order (the limiter is the outermost wrapper).
fn feed_handler(server: &Arc<ModelFeedServer>, cfg: &Config) -> Handler {
    let server = Arc::clone(server);
    let routes: Handler = Box::new(move |request: &Request| server.route(request));
    let cors = Arc::new(CorsMiddleware::new(
        cors_origins(cfg),
        false,
        owned(CORS_METHODS),
        owned(CORS_HEADERS),
        vec!["X-Request-ID".to_string()],
        false,
        60,
    ));
    let handler = cors.handler(routes);
    let limiter = Arc::new(RateLimiter::with_client_cap(
        rate_limit_rps(cfg),
        rate_limit_burst(cfg),
        rate_limit_max_ips(cfg),
    ));
    limiter.middleware(handler)
}

/// The configured CORS origins, or Go's two local hosts when the settings
/// carry none: an explicit origin list, never a wildcard with credentials.
fn cors_origins(cfg: &Config) -> Vec<String> {
    if cfg.model_feed.cors_origins.is_empty() {
        DEFAULT_CORS_ORIGINS
            .iter()
            .map(|origin| origin.to_string())
            .collect()
    } else {
        cfg.model_feed.cors_origins.clone()
    }
}

/// The configured rate, or Go's default of 100 requests a second when the
/// settings leave it unset (or under one).
fn rate_limit_rps(cfg: &Config) -> i32 {
    if cfg.model_feed.rate_limit_rps < 1 {
        100
    } else {
        cfg.model_feed.rate_limit_rps as i32
    }
}

/// The configured burst, or Go's default of 200.
fn rate_limit_burst(cfg: &Config) -> i32 {
    if cfg.model_feed.rate_limit_burst < 1 {
        200
    } else {
        cfg.model_feed.rate_limit_burst as i32
    }
}

/// The configured client-address cap, or the default of 10000 when the settings
/// leave it unset (or under one).
///
/// `settings.feed.max_ips` bounds how many distinct client addresses the feed's
/// limiter tracks before it sheds a new one with `503`. The limiter used to
/// carry the same 10000 as a private constant, so the setting parsed, validated
/// and rendered in `config show` while the feed ignored it; this is the reader
/// that makes the knob real. The default is the constant's own number, which is
/// also the settings default, so an install that never sets the key is served
/// by exactly the limiter it was served by before.
fn rate_limit_max_ips(cfg: &Config) -> i64 {
    const DEFAULT_MAX_IPS: i64 = 10_000;
    if cfg.model_feed.rate_limit_max_ips < 1 {
        DEFAULT_MAX_IPS
    } else {
        cfg.model_feed.rate_limit_max_ips
    }
}

/// Copies a string list into owned `String`s.
fn owned(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

/// Serves the feed on an already-bound listener until `shutdown` is set.
///
/// The listener is made non-blocking and the accept loop polls the flag, so a
/// stop request from the signal handlers is noticed within
/// [`FEED_ACCEPT_POLL`] instead of waiting for the next client; every
/// connection runs on its own thread and the scope joins them on the way out,
/// so no request outlives the server.
fn serve_feed(listener: TcpListener, handler: Handler, shutdown: &AtomicBool) {
    if let Err(error) = listener.set_nonblocking(true) {
        eprintln!("omega-auto-services feed: could not set the listener non-blocking: {error}");
        return;
    }
    let handler = &handler;
    thread::scope(|scope| {
        while !shutdown.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, peer)) => {
                    let _ = stream.set_nodelay(true);
                    let spawned = thread::Builder::new()
                        .name(format!("omega-feed-conn-{peer}"))
                        .spawn_scoped(scope, move || {
                            // One panicking request must not take the listener
                            // down: Go's net/http recovers per goroutine, and
                            // this is the same boundary on a scoped thread.
                            if let Err(payload) = std::panic::catch_unwind(
                                std::panic::AssertUnwindSafe(|| serve_connection(&mut stream, handler)),
                            ) {
                                eprintln!(
                                    "omega-auto-services feed: a connection handler panicked and was contained: peer={peer} {}",
                                    panic_message(&*payload)
                                );
                            }
                        });
                    if let Err(error) = spawned {
                        // Report, keep serving, do not die: an exhausted
                        // descriptor table degrades the feed instead of
                        // silencing it.
                        eprintln!(
                            "omega-auto-services feed: could not start a connection thread: {error}"
                        );
                    }
                }
                // The poll that re-checks the shutdown flag: an idle accept
                // would block forever, so it returns WouldBlock and the loop
                // looks at the flag again.
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(FEED_ACCEPT_POLL);
                }
                // Any other accept error is survived, not fatal, and a
                // persistent one (a full descriptor table) must not become a
                // hot spin.
                Err(error) => {
                    eprintln!("omega-auto-services feed: accept failed: {error}");
                    thread::sleep(FEED_ACCEPT_POLL);
                }
            }
        }
    });
}

/// Answers one connection: read the request, route it, write the response.
///
/// The stream is closed by the caller's drop after the response, which is why
/// every response carries `Connection: close` (Go's server keeps the socket
/// alive; the feed's own reader/writer does not).
fn serve_connection(stream: &mut TcpStream, handler: &Handler) {
    let request = match http::read_request(stream) {
        Ok(request) => request,
        Err(_) => {
            let _ = Response::json(400, r#"{"error":"invalid request"}"#).write_to(stream);
            return;
        }
    };
    let mut response = handler(&request);
    let _ = response.write_to(stream);
}

/// The text a caught panic carries, for the containment message.
fn panic_message(payload: &dyn std::any::Any) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "panic".to_string()
    }
}

/// A numeric attribute.
///
/// Go: `slog.Int(key, value)` — the rendered JSON text is the number itself,
/// which is what [`omega_logging::Attr`] carries.
fn num(key: &str, value: i64) -> Attr {
    Attr {
        key: key.to_string(),
        value: value.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::{Read, Write};
    use std::net::TcpStream;

    /// A feed server over an empty pool: no provider key, so nothing in the
    /// pool, and the endpoints answer what an empty pool answers.
    fn test_server(auth_token: &str) -> Arc<ModelFeedServer> {
        let pool = Arc::new(KeyPool::new(&[]));
        let proxy = Arc::new(ReverseProxy::new(Arc::clone(&pool), "http://127.0.0.1:1"));
        Arc::new(ModelFeedServer::new(
            pool,
            proxy,
            "http://127.0.0.1:0",
            0,
            auth_token,
        ))
    }

    /// Spawns [`serve_feed`] over a loopback listener and returns the port,
    /// the shutdown flag and the accept-loop thread. The listener is bound
    /// before the thread starts, so a connection made afterwards queues in
    /// the backlog instead of being refused.
    fn spawned_feed(
        auth_token: &str,
        cfg: Config,
    ) -> (u16, Arc<AtomicBool>, thread::JoinHandle<()>) {
        let handler = feed_handler(&test_server(auth_token), &cfg);
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port is bound");
        let port = listener.local_addr().expect("a local address").port();
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        let serve = thread::spawn(move || serve_feed(listener, handler, &flag));
        (port, shutdown, serve)
    }

    /// Speaks one request to the feed and returns the whole response, which
    /// ends at the EOF the server closes the connection with.
    fn exchange(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect to the feed");
        stream
            .write_all(request.as_bytes())
            .expect("write the request");
        stream.flush().expect("flush the request");
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        response
    }

    /// Stops the loop and waits for it, so a test never leaves a server behind.
    fn stop(shutdown: &AtomicBool, serve: thread::JoinHandle<()>) {
        shutdown.store(true, Ordering::SeqCst);
        serve
            .join()
            .expect("the accept loop returns when the flag is set");
    }

    const HEALTH: &str = "GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";

    #[test]
    fn the_feed_binds_and_answers_health() {
        let (port, shutdown, serve) = spawned_feed("tok", Config::default());
        let response = exchange(port, HEALTH);
        assert!(
            response.starts_with("HTTP/1.1 200"),
            "the feed answers /health: {response}"
        );
        assert!(response.contains("Content-Length"), "{response}");
        stop(&shutdown, serve);
    }

    #[test]
    fn the_endpoints_require_the_bearer_token() {
        let (port, shutdown, serve) = spawned_feed("tok", Config::default());
        // The stats route behind auth: an anonymous caller is refused.
        let anonymous = exchange(
            port,
            "GET /v1/feed/stats HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        );
        assert!(
            anonymous.starts_with("HTTP/1.1 401"),
            "an anonymous stats call is refused: {anonymous}"
        );
        // The same call with the configured token reaches the pool.
        let authed = exchange(
            port,
            "GET /v1/feed/stats HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer tok\r\n\r\n",
        );
        assert!(
            authed.starts_with("HTTP/1.1 200"),
            "the configured token is accepted: {authed}"
        );
        assert!(authed.contains("total_keys"), "{authed}");
        stop(&shutdown, serve);
    }

    #[test]
    fn a_preflight_is_answered_by_the_cors_policy() {
        let (port, shutdown, serve) = spawned_feed("tok", Config::default());
        // The preflight is answered ahead of the routes, and ahead of the auth
        // check, exactly like Go's outermost-but-the-limiter CORS wrapper.
        let preflight = exchange(
            port,
            "OPTIONS /v1/feed/models HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://localhost:3000\r\n\r\n",
        );
        assert!(
            preflight.starts_with("HTTP/1.1 204"),
            "a preflight from an allowed origin is answered: {preflight}"
        );
        assert!(
            preflight.contains("Access-Control-Allow-Origin: http://localhost:3000"),
            "{preflight}"
        );
        // An origin the policy does not list gets no allow-header.
        let foreign = exchange(
            port,
            "OPTIONS /v1/feed/models HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: http://evil.example\r\n\r\n",
        );
        assert!(
            !foreign.contains("Access-Control-Allow-Origin: http://evil.example"),
            "{foreign}"
        );
        stop(&shutdown, serve);
    }

    #[test]
    fn a_client_that_empties_its_bucket_is_rate_limited() {
        let mut cfg = Config::default();
        cfg.model_feed.rate_limit_rps = 1;
        cfg.model_feed.rate_limit_burst = 1;
        let (port, shutdown, serve) = spawned_feed("tok", cfg);
        // The limiter is the outermost wrapper, so the first call passes and
        // the immediately following one — same client, no refill yet — is 429.
        let first = exchange(port, HEALTH);
        assert!(first.starts_with("HTTP/1.1 200"), "{first}");
        let second = exchange(port, HEALTH);
        assert!(
            second.starts_with("HTTP/1.1 429"),
            "the exhausted bucket is rate limited: {second}"
        );
        assert!(second.contains("rate limit exceeded"), "{second}");
        stop(&shutdown, serve);
    }

    #[test]
    fn the_shutdown_flag_releases_the_port() {
        let (port, shutdown, serve) = spawned_feed("tok", Config::default());
        stop(&shutdown, serve);
        // The listener closes with the loop, so the port is free again instead
        // of hanging until the next client or kill -9.
        let again = TcpListener::bind(("127.0.0.1", port)).expect("the port is released");
        drop(again);
    }

    #[test]
    fn an_unset_rate_limit_falls_back_to_the_go_defaults() {
        let cfg = Config::default();
        assert_eq!(rate_limit_rps(&cfg), 100);
        assert_eq!(rate_limit_burst(&cfg), 200);
        let mut cfg = cfg;
        cfg.model_feed.rate_limit_rps = 7;
        cfg.model_feed.rate_limit_burst = 8;
        assert_eq!(rate_limit_rps(&cfg), 7);
        assert_eq!(rate_limit_burst(&cfg), 8);
        cfg.model_feed.rate_limit_rps = 0;
        cfg.model_feed.rate_limit_burst = 0;
        assert_eq!(rate_limit_rps(&cfg), 100);
        assert_eq!(rate_limit_burst(&cfg), 200);
    }

    /// `settings.feed.max_ips` reaches the limiter and changes what the feed
    /// answers: with the cap at one, the second distinct client address is shed
    /// with `503` while the first is served. Reverting the wiring (a bare
    /// `RateLimiter::new`, which carries the hardcoded 10000) makes the second
    /// request reach the routes instead of being shed, so this test fails.
    #[test]
    fn the_configured_max_ips_changes_what_the_feed_answers() {
        let mut cfg = Config::default();
        // Unset, and set below one: both mean the historical cap, so an
        // existing install keeps the limiter it had.
        assert_eq!(rate_limit_max_ips(&cfg), 10_000);
        cfg.model_feed.rate_limit_max_ips = 0;
        assert_eq!(rate_limit_max_ips(&cfg), 10_000);

        // The rate and burst are left at their defaults so the token bucket
        // never runs dry: a `503` can then only mean the client cap.
        cfg.model_feed.rate_limit_max_ips = 1;
        assert_eq!(rate_limit_max_ips(&cfg), 1);

        let server = test_server("tok");
        let handler = feed_handler(&server, &cfg);

        // The assertion is on the shed's own body, not on a status code: the
        // feed's routes answer 503 of their own accord when the key pool is
        // empty, so only "too many clients" says the limiter shed it.
        let first = handler(&from_address("10.0.0.1"));
        let first_body = String::from_utf8_lossy(&first.body).into_owned();
        assert!(
            !first_body.contains("too many clients"),
            "the tracked address must reach the routes: {} {}",
            first.status,
            first_body
        );

        let second = handler(&from_address("10.0.0.2"));
        assert_eq!(second.status, 503, "over the cap: {:?}", second);
        let body = String::from_utf8_lossy(&second.body);
        assert!(body.contains("too many clients"), "{}", body);

        // The address already tracked is still served: the cap bounds the
        // limiter's map, it does not shut the feed down.
        let again = handler(&from_address("10.0.0.1"));
        let again_body = String::from_utf8_lossy(&again.body).into_owned();
        assert!(
            !again_body.contains("too many clients"),
            "a tracked address must not be shed: {} {}",
            again.status,
            again_body
        );
    }

    /// A request carrying the client address the limiter keys on.
    fn from_address(address: &str) -> Request {
        Request {
            method: "GET".to_string(),
            path: "/v1/models".to_string(),
            route: "/v1/models".to_string(),
            query: Vec::new(),
            headers: vec![
                ("Authorization".to_string(), "Bearer tok".to_string()),
                ("X-Forwarded-For".to_string(), address.to_string()),
            ],
            body: Vec::new(),
        }
    }

    #[test]
    fn the_cors_origins_default_to_the_two_local_hosts() {
        let cfg = Config::default();
        assert_eq!(
            cors_origins(&cfg),
            vec![
                "http://localhost:3000".to_string(),
                "http://localhost:8080".to_string()
            ]
        );
        let mut cfg = cfg;
        cfg.model_feed.cors_origins = vec!["http://project.example".to_string()];
        assert_eq!(
            cors_origins(&cfg),
            vec!["http://project.example".to_string()]
        );
    }

    #[test]
    fn an_agent_can_register_and_be_released() {
        let (port, shutdown, serve) = spawned_feed("tok", Config::default());
        let registered = exchange(
            port,
            "POST /v1/feed/register HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer tok\r\nContent-Length: 22\r\n\r\n{\"agent_id\":\"crush-1\"}",
        );
        assert!(
            registered.starts_with("HTTP/1.1 200"),
            "an authenticated registration is accepted: {registered}"
        );
        assert!(registered.contains("crush-1"), "{registered}");
        let released = exchange(
            port,
            "POST /v1/feed/release?agent_id=crush-1 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer tok\r\nContent-Length: 0\r\n\r\n",
        );
        assert!(
            released.starts_with("HTTP/1.1 200"),
            "the release route answers: {released}"
        );
        assert!(released.contains("released"), "{released}");
        stop(&shutdown, serve);
    }
}
