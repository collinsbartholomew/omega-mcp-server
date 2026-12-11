//! Rust port of Go package `omega/internal/feed`.
//!
//! The model feed is the local endpoint the Omega production tools discover
//! models and provider keys from:
//! - the key pool with its health transitions and round-robin selection
//!   (`keypool`),
//! - the reverse proxy that rotates a key when the upstream limits it
//!   (`proxy`),
//! - the HTTP endpoints, the bearer auth and the rate-limit/CORS middleware
//!   (`server`, `middleware`).
//!
//! The HTTP layer is the std-only reader/writer the bridge crate provides, and
//! the upstream client is the same ureq/rustls the bridge already pulls.

pub mod keypool;
pub mod middleware;
pub mod proxy;
pub mod server;

pub use keypool::{KeyConfig, KeyEntry, KeyHealth, KeyPool, KeyStats};
pub use proxy::{ProxyStats, ReverseProxy, UpstreamResponse, feed_retry_after, url_query_params};
pub use server::{
    AgentInfo, KeyInfo, ModelFeedServer, ModelFeedStats, ModelInfo, join_upstream_path,
};
