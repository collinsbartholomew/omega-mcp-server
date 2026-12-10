//! Port of Go file `internal/fsx/replace_windows.go` (`//go:build windows`).
//!
//! The Go file reaches the Win32 API through `golang.org/x/sys/windows`; this port
//! declares the same two entry points (`MoveFileExW`, `ReplaceFileW`) with an
//! `extern "system"` block so the crate stays dependency-free. `kernel32` is
//! already linked by `std` on both Windows targets.

use std::ffi::c_void;
use std::io;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

/// Go: `replaceFileWriteThrough = 0x00000001` — asks ReplaceFileW to flush the
/// metadata to disk before returning.
const REPLACE_FILE_WRITE_THROUGH: u32 = 0x0000_0001;
/// Go: `windows.MOVEFILE_REPLACE_EXISTING`.
const MOVEFILE_REPLACE_EXISTING: u32 = 0x0000_0001;
/// Go: `windows.MOVEFILE_WRITE_THROUGH`.
const MOVEFILE_WRITE_THROUGH: u32 = 0x0000_0002;
/// Go: `windows.ERROR_ACCESS_DENIED` — a read-only destination blocks the move.
const ERROR_ACCESS_DENIED: i32 = 5;
/// Go: `windows.ERROR_SHARING_VIOLATION` — another process holds the file open
/// without FILE_SHARE_DELETE (editors, indexers, antivirus).
const ERROR_SHARING_VIOLATION: i32 = 32;
/// Go: `replaceAttempts = 10` — retries before the "move aside" fallback.
const REPLACE_ATTEMPTS: usize = 10;

// Go: `kernel32 = syscall.NewLazyDLL("kernel32.dll")` with the lazily resolved
// `procReplaceFileW`; `windows.MoveFileExW` is the other entry point used.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn MoveFileExW(lpExistingFileName: *const u16, lpNewFileName: *const u16, dwFlags: u32) -> i32;
    fn ReplaceFileW(
        lpReplacedFileName: *const u16,
        lpReplacementFileName: *const u16,
        lpBackupFileName: *const u16,
        dwReplaceFlags: u32,
        lpExclude: *const c_void,
        lpReserved: *const c_void,
    ) -> i32;
}

/// Moves `src` onto `dst` with `MoveFileEx(MOVEFILE_REPLACE_EXISTING)`.
///
/// Go: `func replace(src, dst string) error` in `internal/fsx/replace_windows.go`.
///
/// Windows refuses the replacement in two cases Unix allows: the destination is
/// read-only (ERROR_ACCESS_DENIED) or another process holds it open
/// (ERROR_SHARING_VIOLATION). The replacement is therefore retried briefly after
/// the read-only attribute is cleared, ReplaceFileW is tried as a fallback (it
/// keeps the destination's ACLs), and the last resort moves the destination aside
/// instead of deleting it.
pub(crate) fn replace_impl(src: &Path, dst: &Path) -> io::Result<()> {
    // Go: windows.UTF16PtrFromString(src) / windows.UTF16PtrFromString(dst).
    let src_wide = to_wide(src)?;
    let dst_wide = to_wide(dst)?;

    // The first attempt also seeds the lastErr the fallbacks below report.
    let mut last_err = match unsafe { move_file_ex(&src_wide, &dst_wide) } {
        Ok(()) => return Ok(()),
        Err(err) => err,
    };

    for _ in 1..REPLACE_ATTEMPTS {
        let err = match unsafe { move_file_ex(&src_wide, &dst_wide) } {
            Ok(()) => return Ok(()),
            Err(err) => err,
        };
        match err.raw_os_error() {
            Some(ERROR_ACCESS_DENIED) => {
                // A read-only destination blocks the replacement; clear the
                // attribute so the next attempt can succeed.
                //
                // Go: `if info, statErr := os.Stat(dst); statErr == nil &&
                // info.Mode().Perm()&0o200 == 0 { _ = os.Chmod(dst,
                // info.Mode().Perm()|0o200) }` — on Windows Go synthesises the
                // mode from the read-only attribute.
                if let Ok(info) = std::fs::metadata(dst) {
                    if info.permissions().readonly() {
                        let mut perms = info.permissions();
                        perms.set_readonly(false);
                        let _ = std::fs::set_permissions(dst, perms);
                    }
                }
            }
            Some(ERROR_SHARING_VIOLATION) => {
                // Go: `time.Sleep(20 * time.Millisecond)`.
                sleep(Duration::from_millis(20));
            }
            _ => {
                // Go: try ReplaceFileW once, then surface the MoveFileEx error.
                if unsafe { replace_file_w(&dst_wide, &src_wide) }.is_ok() {
                    return Ok(());
                }
                return Err(err);
            }
        }
        last_err = err;
    }

    // ReplaceFileW keeps the destination's security descriptor and streams.
    if unsafe { replace_file_w(&dst_wide, &src_wide) }.is_ok() {
        return Ok(());
    }

    // Last resort: move the destination aside instead of deleting it, so a
    // failure cannot leave the user without either file.
    //
    // Go: `backup := dst + ".omega-replaced"`.
    let mut backup = dst.as_os_str().to_os_string();
    backup.push(".omega-replaced");
    let backup = Path::new(&backup);
    let _ = std::fs::remove_file(backup);
    if unsafe { rename_ex(dst, backup) }.is_err() {
        return Err(last_err);
    }
    if unsafe { rename_ex(src, dst) }.is_err() {
        let _ = unsafe { rename_ex(backup, dst) }; // restore the original
        return Err(last_err);
    }
    let _ = std::fs::remove_file(backup);
    Ok(())
}

/// Calls the Win32 `ReplaceFileW`, which swaps the destination for the
/// replacement while keeping the destination's attributes and ACLs.
///
/// Go: `func replaceFileW(dst, src *uint16) error` in
/// `internal/fsx/replace_windows.go`.
///
/// # Safety
///
/// Both slices must be NUL-terminated UTF-16 strings that stay alive for the
/// duration of the call.
unsafe fn replace_file_w(dst: &[u16], src: &[u16]) -> io::Result<()> {
    let result = unsafe {
        ReplaceFileW(
            dst.as_ptr(),
            src.as_ptr(),
            std::ptr::null(),
            REPLACE_FILE_WRITE_THROUGH,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if result == 0 {
        // Go returns the callErr recorded by the lazy procedure lookup; the Win32
        // equivalent is the thread's last error.
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Calls the Win32 `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING |
/// MOVEFILE_WRITE_THROUGH`.
///
/// # Safety
///
/// Both slices must be NUL-terminated UTF-16 strings that stay alive for the
/// duration of the call.
unsafe fn move_file_ex(src: &[u16], dst: &[u16]) -> io::Result<()> {
    let result = unsafe {
        MoveFileExW(
            src.as_ptr(),
            dst.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// `MoveFileEx(src, dst, MOVEFILE_REPLACE_EXISTING)`.
///
/// Used instead of [`std::fs::rename`] because std additionally passes
/// `MOVEFILE_COPY_ALLOWED`, which would silently allow a cross-volume move that
/// Go's `os.Rename` rejects.
///
/// # Safety
///
/// Both paths must be convertible to NUL-terminated UTF-16 (see [`to_wide`]).
unsafe fn rename_ex(src: &Path, dst: &Path) -> io::Result<()> {
    let src_wide = to_wide(src)?;
    let dst_wide = to_wide(dst)?;
    unsafe { move_file_ex(&src_wide, &dst_wide) }
}

/// Converts a path into a NUL-terminated UTF-16 buffer.
///
/// Go: `windows.UTF16PtrFromString`, which fails when the string contains an
/// interior NUL because Win32 paths cannot carry one.
fn to_wide(path: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid argument",
        ));
    }
    wide.push(0);
    Ok(wide)
}
