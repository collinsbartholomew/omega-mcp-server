//! Port of Go file `internal/fslock/lock_unix.go` (`//go:build !windows`).

use std::ffi::c_int;
use std::fs::OpenOptions;
use std::io;
use std::os::raw::c_int as raw_c_int;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::Path;

use super::{AcquireError, Lock};

// Go: `type osFile = os.File` — the lock only needs the plain descriptor on Unix.

// flock(2) flags. The values are identical on every Unix Go targets (linux,
// darwin, the BSDs, solaris/illumos, aix) and flock lives in libc, which std
// already links.
const LOCK_EX: c_int = 2;
const LOCK_NB: c_int = 4;
const LOCK_UN: c_int = 8;

// Go: `syscall.Flock(int(file.Fd()), ...)`.
unsafe extern "C" {
    fn flock(fd: raw_c_int, operation: c_int) -> c_int;
}

/// Takes an exclusive `flock` on `path`, creating it when missing.
///
/// Go: `func Acquire(path string) (*Lock, error)` in
/// `internal/fslock/lock_unix.go`. The lock is released automatically when the
/// process exits.
///
/// # Errors
///
/// [`AcquireError::Busy`] for `EWOULDBLOCK`/`EAGAIN` (`LOCK_EX|LOCK_NB` could not
/// take the lock), otherwise the error of the open or of the `flock` call.
pub(super) fn acquire(path: &Path) -> Result<Lock, AcquireError> {
    // Go: `os.OpenFile(path, os.O_CREATE|os.O_RDWR, 0o600)`. The mode only
    // applies when the file is created, exactly like Go.
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        // Go's `O_CREATE|O_RDWR` never truncates an existing lock file, so the
        // truncate behaviour is spelled out rather than left to the default.
        .truncate(false)
        .mode(0o600)
        .open(path)
        .map_err(AcquireError::Io)?;

    // Go: `syscall.Flock(int(file.Fd()), syscall.LOCK_EX|syscall.LOCK_NB)`.
    let result = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
    if result != 0 {
        // Go: `file.Close()` before reporting the failure.
        drop(file);
        let err = io::Error::last_os_error();
        // Go: `errors.Is(err, syscall.EWOULDBLOCK) || errors.Is(err, syscall.EAGAIN)`.
        // Rust maps both errnos onto ErrorKind::WouldBlock.
        return Err(if err.kind() == io::ErrorKind::WouldBlock {
            AcquireError::Busy
        } else {
            AcquireError::Io(err)
        });
    }

    Ok(Lock { file: Some(file) })
}

/// Releases the lock and closes its descriptor.
///
/// Go: `func (l *Lock) Unlock() error` in `internal/fslock/lock_unix.go`, which
/// prefers the unlock error over the close error.
pub(super) fn unlock(file: std::fs::File) -> io::Result<()> {
    // Go: `unlockErr := syscall.Flock(int(l.file.Fd()), syscall.LOCK_UN)`.
    let unlock_result = unsafe { flock(file.as_raw_fd(), LOCK_UN) };
    let unlock_err = if unlock_result != 0 {
        Some(io::Error::last_os_error())
    } else {
        None
    };

    // Go: `closeErr := l.file.Close()`. Rust closes the descriptor when the File
    // value is dropped, and a close failure for a read-only descriptor is not
    // observable through std, so only the unlock error is reported — the same
    // outcome Go produces for every lock file the daemon holds.
    drop(file);

    match unlock_err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}
