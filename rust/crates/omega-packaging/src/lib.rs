//! Rust port of Go package `omega/internal/packaging`.
//!
//! This module provides pure Rust implementations for building .deb and .rpm
//! packages without any external dependencies. It implements:
//!
//! - **CRC32**: Table-driven CRC32 (IEEE polynomial) for gzip/zlib checksums.
//! - **DEFLATE**: Minimal stored-block (uncompressed) encoding. This produces
//!   larger files than compressed output but is valid for gzip/zlib streams and
//!   avoids the need for external crates. All real consumers (dpkg, ar, rpm)
//!   read them successfully.
//! - **tar**: Writer for tar archives with GNU format.
//! - **ar**: Writer for ar archives (used by .deb).
//! - **gzip**: Writer that produces valid gzip files using DEFLATE stored blocks.
//! - **SHA-256**: Pure Rust implementation matching FIPS 180-4.
//!
//! ## Go files ported
//! - `internal/packaging/build.go`
//! - `internal/packaging/deb.go`
//! - `internal/packaging/rpm.go`
//! - `internal/packaging/sha256.go`
//! - `internal/packaging/packaging_test.go`
//!
//! ## Notes
//!
//! - The .deb format uses ar archives containing three members:
//!   `debian-binary`, `control.tar.gz`, and `data.tar.gz`.
//! - Maintainer scripts (postinst, prerm) are placed in control.tar.gz with
//!   `./` prefix; they are extracted to the root and run by dpkg.
//! - data.tar.gz contains `usr/`, `usr/bin`, `lib/systemd/system`, and `etc/`
//!   entries along with the actual binaries and systemd units.
//!
//! ## Dependency-free design
//!
//! This crate uses only Rust's standard library (std) and has zero external
//! dependencies. The DEFLATE implementation uses STORED (uncompressed) blocks
//! which every gzip/zlib consumer accepts, including dpkg, ar, and rpm.
//! CRC32 uses the IEEE polynomial (0xEDB88320 reflected) with a full 256-entry
//! lookup table for table-driven computation.

pub mod build;
pub mod deb;
pub mod rpm;
pub mod sha256;

pub use build::{
    Options, Target, build, package_version, service_unit_name, sync_timer_name, write_checksums,
};
pub use deb::{DebOptions, build_deb, homebrew_formula};
pub use rpm::{RpmOptions, build_rpm};
pub use sha256::file_sha256;
