//! Rust port of Go package `omega/internal/fslock`.
//!
//! ## Go files ported here
//! - `internal/fslock/lock.go` — the `ErrBusy` sentinel, the `Lock` type and the
//!   public API
//! - `internal/fslock/lock_unix.go` — `flock(2)` with `LOCK_EX|LOCK_NB`
//! - `internal/fslock/lock_windows.go` — `LockFileEx` on byte 0
//!
//! The package provides short-lived cross-process advisory locks for files that
//! are read-modify-written by more than one Omega process (for example the memory
//! session index shared by several MCP clients). The lock is released on process
//! death because the OS drops it when the last descriptor closes, which is the
//! crash-safety property the daemon relies on.
//!
//! The port stays dependency-free (std only): the Win32 calls are `extern
//! "system"` declarations against `kernel32`, which `std` already links.

mod lock;
#[cfg(unix)]
mod lock_unix;
#[cfg(windows)]
mod lock_windows;

pub use lock::{AcquireError, ErrBusy, Lock, acquire, is_busy};

#[cfg(test)]
mod tests;
