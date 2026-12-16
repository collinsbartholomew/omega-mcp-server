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
//! workspace is a real file-backed store now, but it is not a PostgreSQL
//! driver, and this crate is std-only — no crates.io dependencies — so there
//! is still no driver to depend on. Instead the SQL statements from the Go
//! source are preserved verbatim in doc comments next to each method, and the
//! persistence layer sits behind the [`StoreBackend`] trait.
//! [`InMemoryStore`] implements that trait as the model described by the port
//! plan; a pgx-backed implementation of `StoreBackend` drops in without
//! touching [`Manager`]'s logic.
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
