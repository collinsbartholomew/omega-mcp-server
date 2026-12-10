//! Unit tests for the port of `internal/fslock`.
//!
//! The Go package has no `lock_test.go`; these tests cover the behaviours the
//! callers depend on — creation with mode 0600, the `ErrBusy` semantics of
//! `LOCK_EX|LOCK_NB` (a second acquire in the same process must fail), the
//! idempotent unlock, and the raw error path. The "released on process kill"
//! acceptance criterion lives in `tests/release_on_kill.rs`, which spawns a
//! child process that holds the lock and is then `SIGKILL`ed.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::id as process_id;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{AcquireError, ErrBusy, Lock, acquire, is_busy};

/// Stand-in for Go's `t.TempDir()`: a unique directory under the system temp
/// directory that removes itself when the test ends.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> io::Result<Self> {
        let unique = format!(
            "omega-fslock-{}-{}-{}",
            tag,
            process_id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let path = std::env::temp_dir().join(unique);
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn lock_path(dir: &TempDir, name: &str) -> PathBuf {
    dir.join(name)
}

/// Go: `ErrBusy` renders the message every operator-facing log line prints.
#[test]
fn err_busy_message() {
    assert_eq!(ErrBusy.to_string(), "lock is held by another process");
    assert_eq!(
        AcquireError::Busy.to_string(),
        "lock is held by another process"
    );
}

/// Go: `os.OpenFile(path, os.O_CREATE|os.O_RDWR, 0o600)` — the lock file is
/// created with mode 0600 when it does not exist yet.
#[cfg(unix)]
#[test]
fn acquire_creates_file_with_mode_0600() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("create")?;
    let path = lock_path(&dir, "index.json.lock");
    assert!(!path.exists(), "the lock file must not exist up front");

    let lock = acquire(&path).expect("acquire");
    assert!(path.exists(), "acquire must create the lock file");
    let mode = fs::metadata(&path)?.permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "mode = {mode:04o}, want 0600");

    drop(lock);
    // The file outlives the lock: only the advisory lock is released.
    assert!(path.exists(), "the lock file stays behind after unlock");
    Ok(())
}

/// Go: `LOCK_EX|LOCK_NB` fails with `EWOULDBLOCK`, which becomes `ErrBusy`.
///
/// A second `Acquire` on a *different* descriptor of the same path inside the
/// same process must therefore report [`AcquireError::Busy`], which is the
/// in-process half of the mutual exclusion the callers rely on.
#[cfg(unix)]
#[test]
fn second_acquire_in_same_process_is_busy() -> io::Result<()> {
    let dir = TempDir::new("busy")?;
    let path = lock_path(&dir, "index.json.lock");

    let lock = acquire(&path).expect("first acquire");
    let second = acquire(&path);

    match second {
        Err(AcquireError::Busy) => {}
        other => panic!("expected Busy, got {other:?}"),
    }
    assert!(is_busy(&io::Error::from(AcquireError::Busy)));

    drop(lock);
    Ok(())
}

/// Go: `Unlock` sets `l.file = nil`, so a second call is a no-op and returns nil.
#[test]
fn unlock_is_idempotent() -> io::Result<()> {
    let dir = TempDir::new("idempotent")?;
    let path = lock_path(&dir, "index.json.lock");

    let mut lock: Lock = acquire(&path).expect("acquire");
    lock.unlock()?;
    lock.unlock()?;
    lock.unlock()?;
    Ok(())
}

/// Go: after `Unlock` the next `Acquire` succeeds (the descriptor was closed and
/// the `flock` released).
#[cfg(unix)]
#[test]
fn unlock_allows_reacquire() -> io::Result<()> {
    let dir = TempDir::new("reacquire")?;
    let path = lock_path(&dir, "index.json.lock");

    let mut lock = acquire(&path).expect("first acquire");
    lock.unlock()?;
    let second = acquire(&path).expect("re-acquire after unlock");
    drop(second);
    Ok(())
}

/// Go: dropping the `Lock` closes the descriptor, which releases the flock
/// (this is what makes a crash — not just an explicit unlock — release the lock).
#[cfg(unix)]
#[test]
fn drop_releases_lock() -> io::Result<()> {
    let dir = TempDir::new("drop")?;
    let path = lock_path(&dir, "index.json.lock");

    let lock = acquire(&path).expect("acquire");
    assert!(
        matches!(acquire(&path), Err(AcquireError::Busy)),
        "the lock must be held while the Lock is alive"
    );
    drop(lock);
    let reacquired = acquire(&path).expect("acquire after drop");
    drop(reacquired);
    Ok(())
}

/// Go: `Acquire` propagates the `os.OpenFile` error unchanged when the path is
/// not a lockable file.
#[test]
fn acquire_reports_open_error() {
    let dir = match TempDir::new("open-error") {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir: {err}"),
    };
    let path = lock_path(&dir, "not-a-file");
    fs::create_dir(&path).expect("create dir");

    match acquire(&path) {
        Err(AcquireError::Io(err)) => assert_eq!(err.kind(), io::ErrorKind::IsADirectory),
        other => panic!("expected an io error, got {other:?}"),
    }
}

/// Go: `Acquire` on a path whose parent directory is missing reports the raw
/// `ENOENT`, not `ErrBusy`.
#[test]
fn acquire_reports_missing_parent() {
    let dir = match TempDir::new("missing-parent") {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir: {err}"),
    };
    let path: PathBuf = dir.join("absent-dir").join("index.json.lock");

    match acquire(&path) {
        Err(AcquireError::Io(err)) => assert_eq!(err.kind(), io::ErrorKind::NotFound),
        other => panic!("expected an io error, got {other:?}"),
    }
}
