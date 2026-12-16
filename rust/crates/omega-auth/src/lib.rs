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
//! `omega-settings` family definitions. The key-auth handlers themselves are
//! in [`middleware`]: Go's `RequireAPIKey` / `RequireScope` over the memory
//! key store, running on `omega-middleware`'s hand-rolled handler plumbing.

pub mod compare;
pub mod credentials;
pub mod digest;
pub mod env;
pub mod middleware;
pub mod store;

// Go-spelling aliases for the auth layer (the Go package exports
// NewMemoryStore, NewMiddleware, APIKeyFromContext and RequireScope).
use crate::middleware::{api_key_from_context, new_memory_store, require_scope};
use crate::store::{APIKey, MemoryStore};
use omega_middleware::http::{Handler, Request};

#[allow(non_snake_case)]
pub fn NewMemoryStore() -> MemoryStore {
    new_memory_store()
}

#[allow(non_snake_case)]
pub fn NewMiddleware<H: Handler>(next: H, store: MemoryStore) -> middleware::AuthMiddleware<H> {
    middleware::AuthMiddleware::new(next, store)
}

#[allow(non_snake_case)]
pub fn APIKeyFromContext(req: &Request) -> Option<String> {
    api_key_from_context(req)
}

#[allow(non_snake_case)]
pub fn RequireScope(key: &APIKey, scope: &str) -> bool {
    require_scope(key, scope)
}
