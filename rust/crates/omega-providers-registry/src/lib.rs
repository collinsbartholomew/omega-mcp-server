//! Rust port of Go package `omega/internal/providers/registry`.
//!
//! The crate holds the served model catalogue as **data**: [`types`] is the
//! record shape, [`loader`] reads the data file into it, and [`served`] is the
//! one implementation of served-id resolution the bridge and every config
//! writer share.
//!
//! AGENTS.md rules 8, 38 and 39 are the contract here: a provider family is a
//! settings entry rather than a branch, a capability is probed rather than
//! hardcoded, and nothing in this crate may carry a literal model, provider or
//! endpoint value.
//!
//! ## Go files
//! - `internal/providers/registry/types.go` (ported)
//! - `internal/providers/registry/loader.go` (ported)

mod types;

/// The data file the registry is built from, and the notes a load produces.
pub mod loader;

/// Served-id resolution: one family prefix, the upstream id in full and nested
/// when the upstream hosts another provider's models.
pub mod served;

/// Re-exported type aliases and the Registry struct.
pub use types::{
    AccessInfo, AccessType, Capability, EndpointInfo, GLOBAL_REGISTRY, HealthInfo, ModelCategory,
    ModelEntry, ModelLimits, OutputInfo, ProductionInfo, Registry,
};
