//! Port of Go file `internal/fslock/lock_windows.go` (`//go:build windows`).

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use super::{AcquireError, Lock};

/// Go: `windows.LOCKFILE_EXCLUSIVE_LOCK | windows.LOCKFILE_FAIL_IMMEDIATELY`.
const LOCKFILE_EXCLUSIVE_LOCK: u32 = 0x0000_0002;
/// Go: `windows.LOCKFILE_FAIL_IMMEDIATELY` — do not wait for the byte range.
const LOCKFILE_FAIL_IMMEDIATELY: u32 = 0x0000_0001;
/// Go: `windows.ERROR_LOCK_VIOLATION` — someone else holds the range.
const ERROR_LOCK_VIOLATION: i32 = 33;
/// Go: the number of bytes locked: `windows.LockFileEx(..., 0, 1, 0, ...)`.
const LOCKED_BYTES: u32 = 1;

/// `osFile` wraps the handle with the OVERLAPPED structure Windows needs for an
/// offset-based byte-range lock; UnlockFileEx must receive the same value that
/// LockFileEx used, so it lives on the lock and not on the stack.
///
/// Go: `type osFile struct { file *os.File; overlapped windows.Overlapped }`.
#[derive(Debug)]
pub(crate) struct OsFile {
    pub(crate) file: std::fs::File,
    pub(crate) overlapped: Overlapped,
}

/// Go: `windows.Overlapped`, zero-valued for a lock at offset 0.
#[derive(Debug)]
#[repr(C)]
pub(crate) struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: u32,
    offset_high: u32,
    h_event: usize,
}

// Go: `golang.org/x/sys/windows` resolving kernel32!LockFileEx /
// kernel32!UnlockFileEx; kernel32 is already linked by std.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LockFileEx(
        hFile: *mut c_void,
        dwFlags: u32,
        dwReserved: u32,
        nNumberOfBytesToLock: u32,
        nNumberOfBytesToHigh: u32,
        lpOverlapped: *mut Overlapped,
    ) -> i32;
    fn UnlockFileEx(
        hFile: *mut c_void,
        dwReserved: u32,
        nNumberOfBytesToUnlock: u32,
        nNumberOfBytesToHigh: u32,
        lpOverlapped: *mut Overlapped,
    ) -> i32;
}

/// Takes an exclusive `LockFileEx` lock on the first byte of `path`.
///
/// Go: `func Acquire(path string) (*Lock, error)` in
/// `internal/fslock/lock_windows.go`. The lock is released when the handle
/// closes, including on process crash.
///
/// # Errors
///
/// [`AcquireError::Busy`] for `ERROR_LOCK_VIOLATION`, otherwise the error of the
/// open or of the `LockFileEx` call.
pub(super) fn acquire(path: &Path) -> Result<Lock, AcquireError> {
    // Go: `os.OpenFile(path, os.O_CREATE|os.O_RDWR, 0o600)`. Windows ignores the
    // mode, exactly like Go, so it is not passed here either.
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(path)
        .map_err(AcquireError::Io)?;
    let handle = file.as_raw_handle();

    let overlapped = Overlapped {
        internal: 0,
        internal_high: 0,
        offset: 0,
        offset_high: 0,
        h_event: 0,
    };

    let mut os_file = OsFile { file, overlapped };
    let result = unsafe {
        LockFileEx(
            handle as *mut c_void,
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            LOCKED_BYTES,
            0,
            &mut os_file.overlapped,
        )
    };
    if result == 0 {
        // Go: `file.Close()` before reporting the failure.
        drop(os_file);
        let err = io::Error::last_os_error();
        return Err(if err.raw_os_error() == Some(ERROR_LOCK_VIOLATION) {
            AcquireError::Busy
        } else {
            AcquireError::Io(err)
        });
    }

    Ok(Lock {
        file: Some(os_file),
    })
}

/// Releases the lock and closes its handle.
///
/// Go: `func (l *Lock) Unlock() error` in `internal/fslock/lock_windows.go`,
/// which prefers the unlock error over the close error.
pub(super) fn unlock(os_file: OsFile) -> io::Result<()> {
    // Go: `unlockErr := windows.UnlockFileEx(..., 0, 1, 0, &l.file.overlapped)`.
    let unlock_result = unsafe {
        UnlockFileEx(
            os_file.file.as_raw_handle() as *mut c_void,
            0,
            LOCKED_BYTES,
            0,
            &os_file.overlapped as *const Overlapped as *mut Overlapped,
        )
    };
    let unlock_err = if unlock_result == 0 {
        Some(io::Error::last_os_error())
    } else {
        None
    };

    // Go: `closeErr := l.file.file.Close()`, which std performs on drop; a close
    // failure is not observable through std, so only the unlock error is
    // reported.
    drop(os_file);

    match unlock_err {
        Some(err) => Err(err),
        None => Ok(()),
    }
}
