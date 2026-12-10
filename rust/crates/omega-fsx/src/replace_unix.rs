//! Port of Go file `internal/fsx/replace_unix.go` (`//go:build !windows`).

use std::io;
use std::path::Path;

/// Renames `src` over `dst`, making the replacement durable.
///
/// Go: `func replace(src, dst string) error` in `internal/fsx/replace_unix.go`.
///
/// On Unix a rename over an existing file always succeeds, even while the
/// destination is open, so no retry loop is needed.
///
/// The rename is bracketed by the two `fsync`s the daemon's own `atomicWrite`
/// performs (`internal/autosvc/files.go`): the source image is flushed to
/// stable storage first, so a rename never publishes a file whose bytes are
/// still only in the page cache, and the destination's parent directory is
/// flushed afterwards, so the rename itself survives a crash. Without the
/// directory flush a power loss can leave the directory entry pointing back at
/// the old inode.
///
/// The error is rendered the way Go's `*os.LinkError` formats itself
/// (`rename <src> <dst>: <err>`) so callers that stringify it keep the same text.
pub(crate) fn replace_impl(src: &Path, dst: &Path) -> io::Result<()> {
    // The source flush is announced with the same `rename` prefix the rename
    // itself uses: a source that cannot even be opened (a missing file, say)
    // fails here rather than at the rename, and the caller must keep seeing the
    // one error shape this entry point has always produced.
    fsync_file(src).map_err(|err| link_error(src, dst, err))?;
    std::fs::rename(src, dst).map_err(|err| link_error(src, dst, err))?;
    fsync_parent_dir(dst);
    Ok(())
}

/// Flushes `path`'s contents to stable storage, leaving the file closed.
fn fsync_file(path: &Path) -> io::Result<()> {
    // A read-only descriptor is enough: `fsync(2)` flushes the file's data no
    // matter how it was opened, and the source is by definition complete by
    // the time it is being installed.
    let file = std::fs::File::open(path)?;
    file.sync_all()
}

/// Flushes the directory entry the rename just created.
///
/// Go's `atomicWrite` does the same and, like it, treats a directory that
/// cannot be opened as a success: some filesystems refuse `fsync` on a
/// directory handle, and refusing to replace a file over that would be worse
/// than the (already atomic) rename the Go port performs.
fn fsync_parent_dir(dst: &Path) {
    if let Some(parent) = dst.parent()
        && let Ok(handle) = std::fs::File::open(parent)
    {
        let _ = handle.sync_all();
    }
}

/// Builds Go's `*os.LinkError{Op: "rename", Old: src, New: dst, Err: err}`.
///
/// Go: `os.(*LinkError).Error()` → `"rename " + Old + " " + New + ": " + Err`.
pub(crate) fn link_error(src: &Path, dst: &Path, err: io::Error) -> io::Error {
    io::Error::new(
        err.kind(),
        format!("rename {} {}: {}", src.display(), dst.display(), err),
    )
}
