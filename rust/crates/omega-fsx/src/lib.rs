//! Rust port of Go package `omega/internal/fsx`.
//!
//! ## Go files ported here
//! - `internal/fsx/fsx.go` — the public [`replace`] entry point
//! - `internal/fsx/replace_unix.go` — the Unix body (`os.Rename`)
//! - `internal/fsx/replace_windows.go` — the Windows body (MoveFileEx/ReplaceFileW)
//!
//! The package exists so the settings writer, the self-updater and the client
//! writers all share one replacement technique instead of each growing a
//! platform-specific copy, and it stays dependency-free (std only, no crates).

mod replace;
#[cfg(unix)]
mod replace_unix;
#[cfg(windows)]
mod replace_windows;

pub use replace::replace;

#[cfg(test)]
mod tests;
