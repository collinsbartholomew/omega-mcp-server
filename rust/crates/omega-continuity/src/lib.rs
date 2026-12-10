//! Rust port of Go package `omega/internal/continuity`.
//!
//! ## Go files ported here
//! - `internal/continuity/manager.go` — the manager, its row types and the
//!   not-found helper (`manager.rs`)
//! - `internal/continuity/manager_test.go` — the two Go unit tests, translated
//!   1:1 (same names, snake_cased), plus new behavioural tests over the
//!   in-memory store
//!
//! ## Database seam
//!
//! The Go package talks to PostgreSQL through `Querier` (the slice of the
//! pgx API it needs: `QueryRow` + `Exec`). The `omega-database` crate in this
//! workspace is still a placeholder skeleton, so there is no driver to depend
//! on yet (and this crate is std-only — no crates.io dependencies). Instead
//! the SQL statements from the Go source are preserved verbatim in doc
//! comments next to each method, and the persistence layer sits behind the
//! [`StoreBackend`] trait. [`InMemoryStore`] implements that trait as the
//! model described by the port plan; when `omega-database` lands, a
//! pgx-backed implementation of `StoreBackend` drops in without touching
//! [`Manager`]'s logic.
//!
//! ## Go `context.Context`
//!
//! The Go methods take a `context.Context`. std has no equivalent, so the
//! parameter is omitted here; cancellation will ride the async runtime in the
//! async port. Timeouts on the database side are the pool's concern.

mod manager;
mod store;

pub use manager::{ContinuityCheckResult, Manager};
pub use store::{
    CharacterRef, ContinuityCheck, InMemoryStore, SceneSpec, StoreBackend, StoreError,
};

/// Error returned by every fallible operation in this crate.
///
/// The Go package uses bare `error` values whose text is matched by callers,
/// so the message is kept byte-for-byte identical to the Go `fmt.Errorf`
/// output and the type is a thin wrapper instead of a rich enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

#[allow(dead_code)] // the store seam: the driver-backed store lands with the database work.
impl Error {
    pub(crate) fn new(msg: impl Into<String>) -> Self {
        Error(msg.into())
    }

    /// The message, identical to what the Go code formats with `%v`.
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}
