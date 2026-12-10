//! Port of Go file `internal/fsx/replace_unix.go` (`//go:build !windows`).

use std::io;
use std::path::Path;

/// Renames `src` over `dst`.
///
/// Go: `func replace(src, dst string) error` in `internal/fsx/replace_unix.go`.
///
/// On Unix a rename over an existing file always succeeds, even while the
/// destination is open, so no retry loop is needed.
///
/// The error is rendered the way Go's `*os.LinkError` formats itself
/// (`rename <src> <dst>: <err>`) so callers that stringify it keep the same text.
pub(crate) fn replace_impl(src: &Path, dst: &Path) -> io::Result<()> {
    std::fs::rename(src, dst).map_err(|err| link_error(src, dst, err))
}

/// Builds Go's `*os.LinkError{Op: "rename", Old: src, New: dst, Err: err}`.
///
/// Go: `os.(*LinkError).Error()` → `"rename " + Old + " " + New + ": " + Err`.
pub(crate) fn link_error(src: &Path, dst: &Path, err: io::Error) -> io::Error {
    io::Error::new(
        err.kind(),
        format!(
            "rename {} {}: {}",
            src.display(),
            dst.display(),
            err
        ),
    )
}