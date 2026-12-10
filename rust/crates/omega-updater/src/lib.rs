//! Rust port of Go package `omega/internal/updater`.
//!
//! ## Go files ported here
//! - `internal/updater/sign.go` → `sign.rs`
//! - `internal/updater/verify.go` → `verify.rs`
//! - `internal/updater/apply.go` → `apply.rs`
//! - `internal/updater/manifest.go` → `manifest.rs`
//! - `internal/updater/platform.go` → `platform.rs`
//! - `internal/updater/reexec_unix.go` → `reexec.rs` (`#[cfg(unix)]`)
//! - `internal/updater/reexec_windows.go` → `reexec.rs` (`#[cfg(windows)]`)
//! - `internal/updater/replace_unix.go` → `replace.rs` (`#[cfg(unix)]`)
//! - `internal/updater/replace_windows.go` → `replace.rs` (`#[cfg(windows)]`)

mod apply;
pub mod manifest;
mod platform;
mod reexec;
mod replace;
mod sign;
mod verify;

// Re-export public API with Rust-idiomatic names
pub use apply::apply;
pub use manifest::require_https;
pub use manifest::{Artifact, Manifest, Update, compare_versions, fetch_manifest};
pub use platform::platform_name;
pub use reexec::reexec;
pub use sign::{
    generate_signing_key, key_id, load_public_key, load_signing_key, normalize_public_key, sign,
    sign_file, verify_file, verify_signature,
};
pub use verify::{
    artifact_signature_name, check_sha256, fetch_bytes, resolve_artifact_url, verify_artifact,
};
pub type ManifestArtifact = manifest::Artifact;
