//! Rust port of Go package `omega/internal/middleware`.
//!
//! ## Go files ported here
//! - `internal/middleware/middleware.go`
//!
//! The crate is dependency-free: it provides the HTTP handler stand-in
//! ([`http`]) plus the request-middleware chain (request ID, logger, client
//! IP / trusted proxies, rate limiter with its client cap, token bucket,
//! timeout, CORS).

pub mod cors;
pub mod http;
pub mod logger;
pub mod rate;
pub mod requestid;
pub mod timeout;

/// Placeholder kept so the crate has a public surface even before every
/// middleware is ported.
#[allow(dead_code)]
pub fn placeholder() {}
