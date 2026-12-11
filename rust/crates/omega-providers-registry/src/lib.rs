//! Rust port of Go package `omega/internal/providers/registry`.
//!
//! Skeleton stub only: no behaviour is implemented yet. The Go files
//! this crate must absorb are listed below; the porting notes live in
//! RUST-PORT-PLAN.md at the repository root.
//!
//! ## Go files to port
//! - `internal/providers/registry/types.go`
//! - `internal/providers/registry/loader.go`

mod types;

/// Placeholder until the port of this crate lands.
#[allow(dead_code)]
pub fn placeholder() {}

/// Re-exported type aliases and the Registry struct.
pub use types::{
    AccessInfo, AccessType, Capability, EndpointInfo, GLOBAL_REGISTRY, HealthInfo, ModelCategory,
    ModelEntry, ModelLimits, OutputInfo, ProductionInfo, Registry,
};
