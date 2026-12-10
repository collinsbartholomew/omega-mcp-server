//! Port of Go file `internal/fslock/lock.go` — the platform-neutral surface.

use std::fmt;
use std::io;
use std::path::Path;

/// Reports that another process currently holds the lock.
///
/// Go: `var ErrBusy = errors.New("lock is held by another process")`. Rust has no
/// sentinel `error` values, so the equivalent is this unit struct; its `Display`
/// text is Go's message verbatim, which keeps log lines and operators' error
/// strings unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ErrBusy;

impl fmt::Display for ErrBusy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Go: the message passed to errors.New above.
        f.write_str("lock is held by another process")
    }
}

impl std::error::Error for ErrBusy {}

/// Why an [`acquire`] call failed.
///
/// Go: `Acquire` returns either `ErrBusy` or the raw `*os.PathError`; callers
/// distinguish the two with `errors.Is(err, ErrBusy)`, which this enum makes
/// explicit.
#[derive(Debug)]
pub enum AcquireError {
    /// Go: `ErrBusy` — another process (or another descriptor in this process)
    /// holds the lock.
    Busy,
    /// Go: the raw `os.OpenFile`/lock syscall error, rendered unchanged.
    Io(io::Error),
}

impl fmt::Display for AcquireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Busy => write!(f, "{ErrBusy}"),
            Self::Io(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for AcquireError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Busy => None,
            Self::Io(err) => Some(err),
        }
    }
}

impl From<AcquireError> for io::Error {
    fn from(err: AcquireError) -> Self {
        match err {
            AcquireError::Busy => Self::new(io::ErrorKind::WouldBlock, ErrBusy),
            AcquireError::Io(err) => err,
        }
    }
}

/// Reports whether `err` is the "lock is held by another process" error.
///
/// Go: `errors.Is(err, fslock.ErrBusy)`. Useful for callers that keep the lock
/// error inside an `io::Error` (for example through [`AcquireError`]'s `From`
/// conversion).
#[must_use]
pub fn is_busy(err: &io::Error) -> bool {
    err.get_ref().is_some_and(|inner| inner.is::<ErrBusy>())
}

/// Takes an exclusive advisory lock on `path`, creating it when missing.
///
/// Go: `func Acquire(path string) (*Lock, error)`, defined per platform in
/// `internal/fslock/lock_unix.go` and `internal/fslock/lock_windows.go`.
///
/// The lock is released automatically when the process exits: Unix relies on the
/// kernel dropping an `flock` when the last descriptor closes, Windows relies on
/// the same behaviour of `LockFileEx`.
///
/// # Errors
///
/// [`AcquireError::Busy`] when the lock is held by someone else, otherwise the
/// error of opening the file or of the locking call.
pub fn acquire(path: &Path) -> Result<Lock, AcquireError> {
    #[cfg(unix)]
    {
        crate::lock_unix::acquire(path)
    }
    #[cfg(windows)]
    {
        crate::lock_windows::acquire(path)
    }
}

/// An acquired exclusive advisory lock.
///
/// Go: `type Lock struct { file *osFile }`, where `osFile` is an alias of
/// `os.File` on Unix and wraps the handle plus OVERLAPPED state on Windows. The
/// Rust equivalent keeps the platform file handle in an `Option` so
/// [`Lock::unlock`] can consume it exactly like Go's `l.file = nil`.
#[derive(Debug)]
pub struct Lock {
    #[cfg(unix)]
    pub(crate) file: Option<std::fs::File>,
    #[cfg(windows)]
    pub(crate) file: Option<crate::lock_windows::OsFile>,
}

impl Lock {
    /// Releases the lock and closes its descriptor.
    ///
    /// Go: `func (l *Lock) Unlock() error`, which is a no-op for a nil `Lock` or
    /// an already-unlocked one. The unlock error is preferred over the close
    /// error, exactly like Go, and dropping the [`Lock`] also releases it (the OS
    /// drops an `flock`/`LockFileEx` when the last descriptor closes).
    ///
    /// # Errors
    ///
    /// Returns the unlock syscall error, or the close error when the unlock
    /// succeeded.
    pub fn unlock(&mut self) -> io::Result<()> {
        let Some(file) = self.file.take() else {
            // Go: `if l == nil || l.file == nil { return nil }`.
            return Ok(());
        };

        #[cfg(unix)]
        {
            crate::lock_unix::unlock(file)
        }
        #[cfg(windows)]
        {
            crate::lock_windows::unlock(file)
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // Closing the descriptor releases the lock; the error is deliberately
        // dropped so a failing unlock cannot panic during unwinding.
        let _ = self.unlock();
    }
}
