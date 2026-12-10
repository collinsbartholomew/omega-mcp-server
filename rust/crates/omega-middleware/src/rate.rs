//! Rate limiting middleware with a per-client-IP token bucket and a client
//! cap.
//!
//! Mirrors Go `RateLimiter`/`tokenBucket` in `omega/internal/middleware/middleware.go`.
//! Defaults: the feed uses 100 rps with a 200 burst and caps at 10 000
//! clients (see `omega/internal/settings` `Feed`).

use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::http::{Handler, Request, ResponseWriter, StatusCode, client_ip};

/// A client bucket idle for longer than this is reaped by the cleanup loop.
const STALE_AFTER: Duration = Duration::from_secs(600); // 10 minutes

/// A token bucket for a single client.
struct TokenBucket {
    tokens: f64,
    last_access: Instant,
    rate: f64,
    burst: f64,
}

impl TokenBucket {
    fn new(rate: i32, burst: i32) -> Self {
        Self {
            tokens: burst as f64,
            last_access: Instant::now(),
            rate: rate as f64,
            burst: burst as f64,
        }
    }

    /// Returns `true` if the request may proceed.
    fn allow(&mut self) -> bool {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_access).as_secs_f64();
        self.last_access = now;

        self.tokens += elapsed * self.rate;
        if self.tokens > self.burst {
            self.tokens = self.burst;
        }

        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    fn is_stale(&self, now: Instant) -> bool {
        now.duration_since(self.last_access) > STALE_AFTER
    }
}

struct RateLimiterState {
    clients: HashMap<String, TokenBucket>,
    rate: i32,
    burst: i32,
    cleanup_interval: Duration,
}

/// A token-bucket rate limiter keyed by client IP.
pub struct RateLimiter<H> {
    next: H,
    state: Arc<Mutex<RateLimiterState>>,
    max_clients: usize,
    stop_tx: Option<mpsc::Sender<()>>,
    _thread: Option<thread::JoinHandle<()>>,
}

impl<H: Handler> RateLimiter<H> {
    pub fn new(
        next: H,
        rate: i32,
        burst: i32,
        cleanup_interval: Duration,
        max_clients: usize,
    ) -> Self {
        let state = Arc::new(Mutex::new(RateLimiterState {
            clients: HashMap::new(),
            rate,
            burst,
            cleanup_interval,
        }));
        let (stop_tx, stop_rx) = mpsc::channel();
        let state_clone = Arc::clone(&state);
        let thread = thread::spawn(move || {
            loop {
                match stop_rx.recv_timeout(state_clone.lock().unwrap().cleanup_interval) {
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let interval = {
                            let guard = state_clone.lock().unwrap();
                            guard.cleanup_interval
                        };
                        let mut guard = state_clone.lock().unwrap();
                        let now = Instant::now();
                        guard.clients.retain(|_, tb| !tb.is_stale(now));
                        drop(guard);
                        // Re-check interval in case it changed (it does not here, but
                        // keeps the loop aligned with the configured value).
                        let _ = interval;
                    }
                }
            }
        });
        Self {
            next,
            state,
            max_clients,
            stop_tx: Some(stop_tx),
            _thread: Some(thread),
        }
    }

    /// Stop the background cleanup loop.
    pub fn stop(mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(thread) = self._thread.take() {
            let _ = thread.join();
        }
    }
}

impl<H: Handler> Handler for RateLimiter<H> {
    fn serve(&self, req: &Request, res: &mut dyn ResponseWriter) {
        let ip = client_ip(req);

        let mut guard = self.state.lock().unwrap();
        let tb = if let Some(tb) = guard.clients.get_mut(&ip) {
            tb
        } else {
            if guard.clients.len() >= self.max_clients {
                drop(guard);
                res.header().set("Content-Type", "application/json");
                res.write_header(StatusCode::ServiceUnavailable);
                let _ = res.write(r#"{"error":"too many clients"}"#.as_bytes());
                return;
            }
            let rate = guard.rate;
            let burst = guard.burst;
            guard
                .clients
                .insert(ip.clone(), TokenBucket::new(rate, burst));
            guard.clients.get_mut(&ip).unwrap()
        };
        let allowed = tb.allow();
        drop(guard);

        if !allowed {
            res.header().set("Content-Type", "application/json");
            res.header().set("Retry-After", "1");
            res.write_header(StatusCode::TooManyRequests);
            let _ = res.write(r#"{"error":"rate limit exceeded","retry_after":1}"#.as_bytes());
            return;
        }

        self.next.serve(req, res);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Recorder;

    fn empty_handler() -> impl Handler {
        |_req: &Request, res: &mut dyn ResponseWriter| {
            res.write_header(StatusCode::OK);
            let _ = res.write(b"ok");
        }
    }

    #[test]
    fn allows_requests_within_burst() {
        let mw = RateLimiter::new(empty_handler(), 10, 5, Duration::from_secs(60), 1000);
        let req = Request {
            remote_addr: "10.0.0.1:54321".to_string(),
            ..Request::default()
        };
        for _ in 0..5 {
            let mut r = Recorder::new();
            mw.serve(&req, &mut r);
            assert_eq!(r.code(), 200);
        }
        mw.stop();
    }

    #[test]
    fn rejects_beyond_burst() {
        let mw = RateLimiter::new(empty_handler(), 1, 1, Duration::from_secs(60), 1000);
        let req = Request {
            remote_addr: "10.0.0.2:54321".to_string(),
            ..Request::default()
        };
        let mut r1 = Recorder::new();
        mw.serve(&req, &mut r1);
        assert_eq!(r1.code(), 200);
        let mut r2 = Recorder::new();
        mw.serve(&req, &mut r2);
        assert_eq!(r2.code(), 429);
        assert_eq!(r2.header.get("Retry-After"), Some("1"));
        mw.stop();
    }

    #[test]
    fn cap_rejects_when_too_many_clients() {
        let mw = RateLimiter::new(empty_handler(), 100, 200, Duration::from_secs(60), 3);
        for i in 0..3 {
            let mut r = Recorder::new();
            let req = Request {
                remote_addr: format!("10.0.0.{}:54321", i + 1),
                ..Request::default()
            };
            mw.serve(&req, &mut r);
            assert_eq!(r.code(), 200, "client {i}");
        }
        // The 4th distinct client hits the cap.
        let req = Request {
            remote_addr: "10.0.0.4:54321".to_string(),
            ..Request::default()
        };
        let mut r = Recorder::new();
        mw.serve(&req, &mut r);
        assert_eq!(r.code(), 503);
        mw.stop();
    }
}
