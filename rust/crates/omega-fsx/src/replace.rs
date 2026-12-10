//! Port of Go file `internal/fsx/fsx.go`: the public, platform-neutral entry point.

use std::io;
use std::path::Path;

/// Atomically replaces `dst` with `src`.
///
/// Go: `func Replace(src, dst string) error` in `internal/fsx/fsx.go`.
///
/// On Unix this is a rename over the destination: the file is swapped in one
/// step, the destination's inode is unlinked and any process that still holds it
/// open keeps reading the old image.
///
/// On Windows the destination may be read-only or locked by an editor, an indexer
/// or antivirus software, so the replacement is retried briefly after the
/// read-only attribute is cleared, and finally falls back to moving the
/// destination aside so a failure never leaves the user without either file.
///
/// The mode of `src` is preserved: Replace never changes file permissions.
///
/// # Errors
///
/// Returns the underlying OS error. On Unix the message renders like Go's
/// `*os.LinkError` (`rename <src> <dst>: <err>`); on Windows it is the Win32
/// error of the last attempt (or the "moved aside" fallback).
pub fn replace(src: &Path, dst: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        crate::replace_unix::replace_impl(src, dst)
    }
    #[cfg(windows)]
    {
        crate::replace_windows::replace_impl(src, dst)
    }
    #[cfg(not(any(unix, windows)))]
    {
        // No Unix rename and no Win32 MoveFileEx is available; the closest
        // cross-platform primitive is std's rename.
        std::fs::rename(src, dst)
    }
}
