//! Rust port of Go files `internal/updater/replace_unix.go` and
//! `internal/updater/replace_windows.go`.
//!
//! Unix renames the new image over the old one: a rename over an existing file
//! always succeeds, even while the process whose inode it is keeps running
//! (it keeps its unlinked image). Windows cannot rename over a running
//! executable, so the destination is first moved aside to `.stale` and the new
//! image takes its place; the stale copy is removed afterwards, and a rename
//! locked by a sharing violation or an access denial is retried after
//! clearing the read-only flag, exactly as the Go loop does.

use std::io;
use std::path::Path;

/// replaceFile atomically replaces newpath with oldpath.
///
/// Go Unix: `func replaceFile(oldpath, newpath string) error { return fsx.Replace(oldpath, newpath) }`
#[cfg(unix)]
pub fn replace_file(new_path: &Path, target_path: &Path) -> io::Result<()> {
    omega_fsx::replace(new_path, target_path)
}

/// replaceFile replaces newpath with oldpath. A running Windows executable
/// cannot be overwritten in place, so the destination is first renamed to
/// ".stale" (Windows allows renaming a running image) and the new file takes
/// its place; a scheduled cleanup removes the .stale file on the next update.
///
/// Go Windows: rename to ".stale" (retrying a sharing violation or an access
/// denial after `os.Chmod(newpath, 0o755)` and a 30ms sleep), then
/// `fsx.Replace(oldpath, newpath)`, restoring the stale image when the
/// replacement fails.
#[cfg(windows)]
pub fn replace_file(new_path: &Path, target_path: &Path) -> io::Result<()> {
    // ERROR_SHARING_VIOLATION and ERROR_ACCESS_DENIED, which the Go loop
    // treats as "locked, try again".
    use std::fs;
    use std::thread;
    use std::time::Duration;

    const ERROR_SHARING_VIOLATION: i32 = 32;
    const ERROR_ACCESS_DENIED: i32 = 5;

    let stale = {
        let mut name = target_path.as_os_str().to_os_string();
        name.push(".stale");
        Path::new(&name).to_path_buf()
    };
    let _ = fs::remove_file(&stale);
    for attempt in 0..10 {
        match fs::rename(target_path, &stale) {
            Ok(()) => break,
            Err(err) => {
                let locked = matches!(
                    err.raw_os_error(),
                    Some(code) if code == ERROR_SHARING_VIOLATION || code == ERROR_ACCESS_DENIED
                );
                if locked {
                    // A read-only destination refuses to move; clearing the
                    // flag is what the Go loop does before the retry.
                    let mut permissions =
                        fs::Permissions::from(fs::metadata(target_path)?.permissions());
                    #[allow(clippy::permissions_set_readonly_false)]
                    {
                        permissions.set_readonly(false);
                    }
                    let _ = fs::set_permissions(target_path, permissions);
                    thread::sleep(Duration::from_millis(30));
                    continue;
                }
                if err.kind() == io::ErrorKind::NotFound {
                    break;
                }
                return Err(err);
            }
        }
        let _ = attempt;
    }

    match omega_fsx::replace(new_path, target_path) {
        Ok(()) => {
            let _ = fs::remove_file(&stale);
            Ok(())
        }
        // The replacement failed: put the previous image back.
        Err(err) => {
            let _ = fs::rename(&stale, target_path);
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use super::*;

    use std::fs;

    /// The rename-over-the-running-binary contract Go relies on: a file opened
    /// and held keeps reading its old inode once the name points elsewhere.
    #[cfg(unix)]
    #[test]
    fn replace_file_swaps_the_name_and_the_old_image_survives() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("omega-auto-services");
        fs::write(&target, b"old image").expect("write old");

        let new_image = temp_name(dir.path());
        fs::write(&new_image, b"new image").expect("write new");

        let held = fs::File::open(&target).expect("open old image");
        replace_file(&new_image, &target).expect("replace");

        use std::io::Read;
        let mut held_image = Vec::new();
        held.take(9)
            .read_to_end(&mut held_image)
            .expect("read held");
        assert_eq!(held_image, b"old image");
        assert_eq!(fs::read(&target).expect("read target"), b"new image");
        assert!(!new_image.exists(), "the temp image was not consumed");
    }

    #[cfg(unix)]
    #[test]
    fn replace_file_reports_a_missing_target() {
        let dir = tempfile::tempdir().expect("tempdir");
        let new_image = temp_name(dir.path());
        fs::write(&new_image, b"new image").expect("write new");
        let missing = dir.path().join("not-there");
        assert!(replace_file(&new_image, &missing).is_ok()); // rename creates it
        assert_eq!(fs::read(&missing).expect("read"), b"new image");
    }

    #[cfg(unix)]
    fn temp_name(dir: &std::path::Path) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        dir.join(format!("new-{}-{}", std::process::id(), sequence))
    }
}
