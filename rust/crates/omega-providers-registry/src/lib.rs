//! Rust port of Go package `omega/internal/providers/registry`.
//!
//! The port is partial: [`types`] (the registry data model) is in place; the
//! loader (`loader.go`) is not ported yet. Porting notes live in
//! RUST-PORT-PLAN.md at the repository root.
//!
//! ## Go files
//! - `internal/providers/registry/types.go` (ported)
//! - `internal/providers/registry/loader.go` (not ported)

mod types;

/// Re-exported type aliases and the Registry struct.
pub use types::{
    AccessInfo, AccessType, Capability, EndpointInfo, GLOBAL_REGISTRY, HealthInfo, ModelCategory,
    ModelEntry, ModelLimits, OutputInfo, ProductionInfo, Registry,
};
