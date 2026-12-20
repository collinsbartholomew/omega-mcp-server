//! Rust port of Go package `omega/internal/bridge`.
//!
//! The bridge is the local endpoint every AI client points at: it holds the
//! provider keys on its own side, rotates them when one hits a limit, and
//! speaks four wire protocols. The HTTP/1.1 reader, the routing, the state
//! cache and the JSON handling are written against std; the upstream client
//! is ureq (rustls) against the provider, the only non-std dependency.

pub mod anthropic_surface;
pub mod catalog;
pub mod gemini;
pub mod http;
pub mod responses_surface;
pub mod sanitize;
pub mod server;
pub mod upstream;
pub mod verdict;

/// Production-scenario tests and known-defect gap assertions
/// (`rust/verify/research/PRODUCTION-SCENARIOS.md`). A `#[cfg(test)]` module so
/// it can reach the crate's `pub(crate)` classification functions and the
/// `Loopback` harness; it is compiled only by `cargo test`, never by a build.
#[cfg(test)]
mod scenario_tests;

pub use catalog::{
    CatalogEntry, PersistedAccount, PersistedModel, PersistedProvider, PriceValue, StateFileCache,
    UpstreamEntry, UpstreamPricing, is_chat_route, served_id,
};
pub use server::{Account, BridgeTunables, Config, Server};
