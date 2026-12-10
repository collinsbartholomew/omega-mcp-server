//! Rust port of Go package `omega/internal/bridge`.
//!
//! The bridge is the local endpoint every AI client points at: it holds the
//! provider keys on its own side, rotates them when one hits a limit, and
//! speaks three wire protocols. The crate is deliberately dependency-free -
//! the HTTP/1.1 reader, the upstream client and the JSON handling are written
//! here against std, and the settings/logging come from the already-ported
//! std-only sibling crates.

pub mod catalog;
pub mod http;
pub mod sanitize;
pub mod server;

pub use catalog::{
    CatalogEntry, PersistedAccount, PersistedModel, PersistedProvider, StateFileCache,
};
pub use server::{Config, Server};