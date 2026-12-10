//! Rust port of Go package `omega/internal/auth`.
//!
//! ## Go files ported here
//! - `internal/auth/auth.go`
//! - `internal/bridge/bridge.go` (SHA-256 digest + constant-time compare +
//!   candidate credentials: bearer, `x-goog-api-key`, `x-api-key`, and the
//!   Gemini-only `?key=` query credential)
//!
//! Dependency-free: SHA-256 is implemented by hand in [`digest`] and
//! constant-time comparison in [`compare`]. The key index is in [`store`],
//! credential extraction in [`credentials`]. The per-family key resolution
//! rules (the nine rules, keys file, shell rc) live in [`env`] — a port of
//! `omega/internal/autosvc/env.go`, not of `internal/auth/auth.go` — and reuse
//! `omega-settings` family definitions. There is no middleware module here:
//! the `RequireAPIKey` / `RequireScope` handlers are not ported yet and will
//! land with the server plumbing milestone (`omega-middleware` is the
//! hand-rolled handler stand-in, not the key-auth middleware).

pub mod compare;
pub mod credentials;
pub mod digest;
pub mod env;
pub mod store;

/// Placeholder kept so the crate has a public surface even before every
/// module is ported.
#[allow(dead_code)]
pub fn placeholder() {}
