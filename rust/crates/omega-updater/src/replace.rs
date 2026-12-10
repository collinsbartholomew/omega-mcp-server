//! Rust port of Go files `internal/updater/replace_unix.go` and `internal/updater/replace_windows.go`.
//!
//! Port notes:
//! - Unix: simple rename over existing file
//! - Windows: more complex retry logic for read-only/locked files

use omega_fsx::replace;
use std::path::Path;

/// replaceFile atomically replaces newpath with oldpath.
///
/// Go Unix: `func replaceFile(oldpath, newpath string) error { return fsx.Replace(oldpath, newpath) }`
/// Go Windows: complex retry with MoveFileEx/ReplaceFileW
///
/// This delegates to omega-fsx for cross-platform behavior.
pub fn replace_file(old_path: &str, new_path: &str) -> std::io::Result<()> {
    replace(Path::new(new_path), Path::new(old_path))
}

#[cfg(test)]
mod tests {
    // Tests would verify the function signature
}
