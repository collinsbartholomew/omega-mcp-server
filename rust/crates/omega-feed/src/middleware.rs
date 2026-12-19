//! The HTTP middleware the feed's endpoints sit behind, ported from
//! `omega/internal/middleware/middleware.go`.
//!
//! `omega-middleware` is still a skeleton in this workspace, so the two pieces
//! the feed needs — the per-client token bucket and the CORS headers — are
//! ported here rather than stubbed around. They are the same arithmetic the Go
//! middleware performs.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use omega_bridge::http::{Request, Response};
use omega_settings::json::{self, Json};

/// The handler a middleware wraps: it reads one request and answers it. The
/// lifetime is spelled out so a middleware's own state can be shared into it.
pub type Handler = Box<dyn for<'a> Fn(&'a Request) -> Response + Send + Sync>;

/// How many clients a limiter tracks before it sheds load.
const MAX_CLIENTS: usize = 10_000;

/// How long a client's bucket is kept after it was last used.
const STALE_AFTER: Duration = Duration::from_secs(10 * 60);

/// A token bucket per client IP: the limiter's per-client state.
struct TokenBucket {
    tokens: f64,
    last_access: Instant,
    rate: f64,
    burst: f64,
}

impl TokenBucket {
    fn new(rate: f64, burst: f64) -> Self {
        Self {
            tokens: burst,
            last_access: Instant::now(),
            rate,
            burst,
        }
    }

    /// Takes a token if one has accrued, refilling at `rate` per second.
    fn allow(&mut self) -> bool {
        let now = Instant::now();
        let elapsed = now
            .saturating_duration_since(self.last_access)
            .as_secs_f64();
        self.last_access = now;

        self.tokens = (self.tokens + elapsed * self.rate).min(self.burst);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            return true;
        }
        false
    }

    fn is_stale(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_access) > STALE_AFTER
    }
}

/// A per-client-IP token bucket rate limiter.
pub struct RateLimiter {
    clients: Mutex<HashMap<String, TokenBucket>>,
    rate: f64,
    burst: f64,
    /// How many distinct client addresses are tracked before a new one is shed.
    max_clients: i64,
}

impl RateLimiter {
    /// A limiter that refills `rate` tokens a second and holds `burst` at once,
    /// tracking at most [`MAX_CLIENTS`] distinct client addresses.
    pub fn new(rate: i32, burst: i32) -> Self {
        Self::with_client_cap(rate, burst, MAX_CLIENTS as i64)
    }

    /// A limiter with the client-address cap the operator configured
    /// (`settings.feed.max_ips`).
    ///
    /// [`new`] hardcodes [`MAX_CLIENTS`], which is the same number the settings
    /// default carries — so an install that never sets the key behaves exactly
    /// as before — but an operator who set `feed.max_ips` to a smaller number
    /// had no way to make the feed honour it. A cap of zero or less means
    /// "the default", which keeps a hand-edited file from disabling the shed
    /// entirely and letting the map grow without bound.
    pub fn with_client_cap(rate: i32, burst: i32, max_clients: i64) -> Self {
        Self {
            clients: Mutex::new(HashMap::new()),
            rate: f64::from(rate),
            burst: f64::from(burst),
            max_clients: if max_clients < 1 {
                MAX_CLIENTS as i64
            } else {
                max_clients
            },
        }
    }

    /// The client-address cap this limiter sheds at.
    pub fn client_cap(&self) -> i64 {
        self.max_clients
    }

    /// Answers `429` with a retry hint when the client has no token left.
    ///
    /// The limiter is shared by reference: the wrapped handler owns it, so the
    /// middleware's own state outlives any single call.
    pub fn middleware(self: Arc<Self>, next: Handler) -> Handler {
        let limiter = Arc::clone(&self);
        Box::new(move |request: &Request| {
            let client = client_ip(request);

            let allowed = {
                let mut clients = limiter
                    .clients
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if clients.len() >= limiter.max_clients as usize && !clients.contains_key(&client) {
                    // The map is capped: shedding load beats growing forever.
                    None
                } else {
                    let bucket = clients
                        .entry(client.clone())
                        .or_insert_with(|| TokenBucket::new(limiter.rate, limiter.burst));
                    Some(bucket.allow())
                }
            };

            match allowed {
                None => Response::json(
                    503,
                    &json::marshal_compact(&json::object(vec![(
                        "error".to_string(),
                        Json::String("too many clients".to_string()),
                    )])),
                ),
                Some(true) => next(request),
                Some(false) => {
                    let mut response = Response::json(
                        429,
                        &json::marshal_compact(&json::object(vec![
                            (
                                "error".to_string(),
                                Json::String("rate limit exceeded".to_string()),
                            ),
                            ("retry_after".to_string(), Json::Number("1".to_string())),
                        ])),
                    );
                    with_header(&mut response, "Retry-After", "1");
                    response
                }
            }
        })
    }

    /// Drops the buckets that have not been used for a while.
    pub fn cleanup(&self) {
        let now = Instant::now();
        let mut clients = self
            .clients
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        clients.retain(|_, bucket| !bucket.is_stale(now));
    }
}

/// The CORS headers a browser needs, with the preflight answered ahead of the
/// wrapped handler.
pub struct CorsMiddleware {
    allowed_origins: Vec<String>,
    allow_all: bool,
    allowed_methods: Vec<String>,
    allowed_headers: Vec<String>,
    expose_headers: Vec<String>,
    allow_credentials: bool,
    max_age: i32,
}

impl CorsMiddleware {
    /// A CORS middleware over the given policy.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        origins: Vec<String>,
        allow_all: bool,
        methods: Vec<String>,
        headers: Vec<String>,
        expose: Vec<String>,
        allow_credentials: bool,
        max_age: i32,
    ) -> Self {
        Self {
            allowed_origins: origins,
            allow_all,
            allowed_methods: methods,
            allowed_headers: headers,
            expose_headers: expose,
            allow_credentials,
            max_age,
        }
    }

    /// Adds the headers, answers a preflight with `204`, and defers everything
    /// else to the wrapped handler.
    pub fn handler(self: Arc<Self>, next: Handler) -> Handler {
        let cors = Arc::clone(&self);
        Box::new(move |request: &Request| {
            let origin = request.header("Origin").unwrap_or_default().to_string();

            let allow_origin = if cors.allow_all {
                "*".to_string()
            } else if !origin.is_empty()
                && cors
                    .allowed_origins
                    .iter()
                    .any(|allowed| allowed == &origin)
            {
                origin.clone()
            } else {
                String::new()
            };

            let mut response = if request.method == "OPTIONS" && !origin.is_empty() {
                Response::json(204, "")
            } else {
                next(request)
            };

            if !allow_origin.is_empty() {
                with_header(&mut response, "Access-Control-Allow-Origin", &allow_origin);
            }
            if self.allow_credentials {
                with_header(&mut response, "Access-Control-Allow-Credentials", "true");
            }
            if !self.allowed_methods.is_empty() {
                with_header(
                    &mut response,
                    "Access-Control-Allow-Methods",
                    &self.allowed_methods.join(", "),
                );
            }
            if !self.allowed_headers.is_empty() {
                with_header(
                    &mut response,
                    "Access-Control-Allow-Headers",
                    &self.allowed_headers.join(", "),
                );
            }
            if !self.expose_headers.is_empty() {
                with_header(
                    &mut response,
                    "Access-Control-Expose-Headers",
                    &self.expose_headers.join(", "),
                );
            }
            if self.max_age > 0 {
                with_header(
                    &mut response,
                    "Access-Control-Max-Age",
                    &self.max_age.to_string(),
                );
            }
            response
        })
    }
}

/// Adds a header to a response, replacing one that is already set.
fn with_header(response: &mut Response, name: &str, value: &str) {
    response.headers.retain(|(existing, _)| existing != name);
    response.headers.push((name.to_string(), value.to_string()));
}

/// The client's address, which is what the limiter keys on.
fn client_ip(request: &Request) -> String {
    request
        .header("X-Forwarded-For")
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request that carries the client address the limiter keys on.
    fn from(address: &str) -> Request {
        Request {
            method: "GET".to_string(),
            path: "/v1/models".to_string(),
            route: "/v1/models".to_string(),
            query: Vec::new(),
            headers: vec![("X-Forwarded-For".to_string(), address.to_string())],
            body: Vec::new(),
        }
    }

    fn answered() -> Handler {
        Box::new(|_request: &Request| Response::text(200, "ok"))
    }

    /// `settings.feed.max_ips` is the client-address cap: a limiter built with
    /// a cap of one sheds the second distinct address with `503`, while both
    /// addresses are served under the default. Reverting the wiring (the
    /// hardcoded `MAX_CLIENTS`) fails this test.
    #[test]
    fn the_configured_client_cap_sheds_the_address_over_it() {
        let capped = Arc::new(RateLimiter::with_client_cap(100, 200, 1));
        let handler = capped.middleware(answered());

        let first = handler(&from("10.0.0.1"));
        assert_eq!(first.status, 200, "{:?}", first);

        let second = handler(&from("10.0.0.2"));
        assert_eq!(second.status, 503, "{:?}", second);
        let body = String::from_utf8_lossy(&second.body);
        assert!(body.contains("too many clients"), "{}", body);

        // The address already tracked is still served: the cap bounds the map,
        // it does not shut the feed down.
        let again = handler(&from("10.0.0.1"));
        assert_eq!(again.status, 200, "{:?}", again);
    }

    /// The default constructor keeps the historical cap, so an install that
    /// never sets `feed.max_ips` behaves exactly as it did.
    #[test]
    fn the_default_client_cap_is_the_historical_number() {
        assert_eq!(RateLimiter::new(100, 200).client_cap(), 10_000);
        let default = Arc::new(RateLimiter::new(100, 200));
        let handler = default.middleware(answered());
        for octet in 1..=50u8 {
            let address = format!("10.0.0.{octet}");
            let response = handler(&from(&address));
            assert_eq!(response.status, 200, "{address}: {:?}", response);
        }
    }

    /// A cap of zero or less means "the default" rather than "shed everyone":
    /// a hand-edited file must not be able to turn the shed off.
    #[test]
    fn a_non_positive_client_cap_falls_back_to_the_default() {
        assert_eq!(RateLimiter::with_client_cap(1, 1, 0).client_cap(), 10_000);
        assert_eq!(RateLimiter::with_client_cap(1, 1, -5).client_cap(), 10_000);
        let limiter = Arc::new(RateLimiter::with_client_cap(100, 200, -1));
        let handler = limiter.middleware(answered());
        for _ in 0..5 {
            let response = handler(&from("10.0.0.9"));
            assert_eq!(response.status, 200, "{:?}", response);
        }
    }
}
