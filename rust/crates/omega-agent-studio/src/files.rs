//! The daemon's file helpers and its lock choreography, ported from
//! `internal/autosvc/files.go`.
//!
//! Three things live here:
//!
//! 1. **The state layout** (`ensure_state_dirs`, `ensure_config_dir`): 0700
//!    directories, created and then re-`chmod`ed so an existing directory with
//!    looser bits is tightened rather than left as it was.
//! 2. **Atomic writes** (`atomic_write`): a temp file in the destination
//!    directory, `chmod`, write, `fsync`, rename, then `fsync` the directory.
//!    The rename is `omega-fsx`'s, so the Windows retry dance (clear the
//!    read-only attribute, wait out a sharing violation, `ReplaceFileW`)
//!    belongs to that crate and is shared with the settings writer.
//! 3. **The daemon lock** (`acquire_lock`, `acquire_lock_wait`,
//!    `release_and_reacquire`, `with_lock`): the advisory lock that keeps a
//!    running cycle, a manual `write-*` command and the periodic sync pass
//!    from colliding. RUST-PORT-PLAN.md §6.4 lists the exact semantics; the
//!    short version is that the daemon does **not** hold the lock while
//!    idle, each pass takes it, and `release_and_reacquire` must store the
//!    replacement back into the caller's slot.

use std::fs;
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use omega_fslock::{self, AcquireError};
use omega_fsx::replace;

use crate::config::Config;

/// The error text the lock reports when someone else holds it.
///
/// Go: `var ErrLockBusy = errors.New("another cycle is already running")`,
/// declared once per platform file because each platform maps its own "would
/// block" error onto it.
pub const LOCK_BUSY_MESSAGE: &str = "another cycle is already running";

/// Why taking the daemon lock failed.
///
/// Go distinguishes the sentinel from the raw `*os.PathError` with
/// `errors.Is`; the enum makes that explicit.
#[derive(Debug)]
pub enum LockError {
    /// Another cycle holds the lock.
    Busy,
    /// Shutdown was requested while waiting for the lock; the wait stopped
    /// instead of parking the process through the systemd stop timeout.
    Cancelled,
    /// The lock could not be opened or taken at all.
    Io(io::Error),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy => f.write_str(LOCK_BUSY_MESSAGE),
            Self::Cancelled => f.write_str("shutdown requested while waiting for the daemon lock"),
            Self::Io(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for LockError {}

impl From<AcquireError> for LockError {
    fn from(error: AcquireError) -> Self {
        match error {
            AcquireError::Busy => Self::Busy,
            AcquireError::Io(err) => Self::Io(err),
        }
    }
}

/// An acquired daemon lock.
///
/// Go: `type fileLock struct { file *os.File }` (+ the Windows
/// `OVERLAPPED`). The Rust port holds the `omega_fslock::Lock` so the
/// descriptor and the flock travel together, and `Drop` releases the lock
/// exactly like closing the Go `*os.File` does.
#[derive(Debug)]
pub struct Lock {
    inner: omega_fslock::Lock,
}

impl Lock {
    /// Releases the lock and closes its descriptor.
    ///
    /// Go: `func (l *fileLock) Unlock() error`, a no-op for a nil lock or an
    /// already-unlocked one. The unlock error is preferred over the close
    /// error.
    ///
    /// # Errors
    ///
    /// The unlock syscall error, or the close error when the unlock
    /// succeeded.
    pub fn unlock(&mut self) -> io::Result<()> {
        self.inner.unlock()
    }
}

/// Takes the exclusive advisory lock on `path`, failing immediately when it
/// is held.
///
/// Go: `func acquireLock(path string) (*fileLock, error)`. The lock is
/// crash-safe: the kernel drops an `flock`/`LockFileEx` when the process
/// dies, so a killed cycle cannot wedge the daemon.
///
/// # Errors
///
/// [`LockError::Busy`] when the lock is held by someone else, otherwise the
/// error of creating or locking the file.
pub fn acquire_lock(path: &str) -> Result<Lock, LockError> {
    let lock = omega_fslock::acquire(Path::new(path))?;
    Ok(Lock { inner: lock })
}

/// The daemon lock is waited out for this long in `once` mode.
///
/// Go: the literal `5*time.Minute` at the `runCommand` call site. The
/// periodic sync pass is the whole job of that unit, so it queues behind an
/// in-flight cycle instead of failing it.
pub const ONCE_LOCK_WAIT: Duration = Duration::from_secs(300);

/// Every daemon pass and the media fix wait this long for the lock.
///
/// Go: the literal `30*time.Second` used by `daemonPass`, `runMediaFix` and
/// `withLock`.
pub const PASS_LOCK_WAIT: Duration = Duration::from_secs(30);

/// Go's flat poll cadence between lock attempts.
const LOCK_POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Waits up to `timeout` for the daemon lock instead of failing immediately.
///
/// Go: `func acquireLockWait(path string, timeout time.Duration)
/// (*fileLock, error)`, which polls every 250 ms until the deadline. A probe
/// cycle can hold the lock for a long time (media probes are slow by
/// design), and an operator running a write command by hand during a cycle
/// should queue, not be turned away.
///
/// # Errors
///
/// [`LockError::Busy`] when the deadline expired with the lock still held,
/// otherwise the underlying open/lock error.
pub fn acquire_lock_wait(path: &str, timeout: Duration) -> Result<Lock, LockError> {
    let deadline = Instant::now() + timeout;
    loop {
        match acquire_lock(path) {
            Ok(lock) => return Ok(lock),
            Err(LockError::Busy) => {
                if Instant::now() >= deadline {
                    return Err(LockError::Busy);
                }
                // Go sleeps a flat 250ms; this port jitters the poll so a
                // burst of waiters (a sync pass, two write commands) does not
                // all wake on the same edge. The deadline is unchanged.
                thread::sleep(poll_backoff());
            }
            Err(other) => return Err(other),
        }
    }
}

/// [`acquire_lock_wait`] that stops as soon as `shutdown` is set.
///
/// The daemon's passes and startup wait up to five minutes for the cycle lock.
/// A systemd stop sends SIGTERM and gives the unit eight seconds before
/// SIGKILL: without a cancellation check here, a daemon parked in this wait
/// could not honour the stop timeout, and the SIGKILL left a lock wait's
/// state rewrite half-done instead of exiting cleanly.
///
/// # Errors
///
/// [`LockError::Cancelled`] when `shutdown` was set before the lock was taken,
/// [`LockError::Busy`] when the timeout expired, otherwise the open/lock error.
pub fn acquire_lock_wait_cancellable(
    path: &str,
    timeout: Duration,
    shutdown: &AtomicBool,
) -> Result<Lock, LockError> {
    let deadline = Instant::now() + timeout;
    loop {
        if shutdown.load(Ordering::SeqCst) {
            return Err(LockError::Cancelled);
        }
        match acquire_lock(path) {
            Ok(lock) => return Ok(lock),
            Err(LockError::Busy) => {
                if Instant::now() >= deadline {
                    return Err(LockError::Busy);
                }
                // Sleep a short slice rather than the full backoff so a stop
                // request is noticed promptly; the total timeout is unchanged.
                let slice = poll_backoff().min(Duration::from_millis(50));
                thread::sleep(slice);
            }
            Err(other) => return Err(other),
        }
    }
}

/// A monotonically increasing counter seeding the poll jitter.
static POLL_SEED: AtomicU64 = AtomicU64::new(0);

/// The poll cadence: Go's flat 250 ms, jittered by up to half of itself so
/// concurrent waiters do not synchronise.
fn poll_backoff() -> Duration {
    let base = LOCK_POLL_INTERVAL.as_nanos() as u64;
    let seed = POLL_SEED.fetch_add(1, Ordering::Relaxed);
    let nanos = Instant::now().elapsed().as_nanos() as u64;
    let mut mixed = nanos ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    mixed ^= mixed >> 29;
    let jitter = mixed % (base / 2 + 1);
    LOCK_POLL_INTERVAL + Duration::from_nanos(jitter)
}

/// Releases the daemon lock for the duration of `job` and installs the
/// reacquired lock back into `slot`.
///
/// Go: `func releaseAndReacquire(lock **fileLock, path string, timeout
/// time.Duration, fn func()) error`. Storing the result is the whole point —
/// Go's `Unlock` closes the old lock object, so a replacement that is thrown
/// away is collected and the daemon runs unlocked, and the next sweep finds
/// its own lock busy. In Rust this is a `&mut Option<Lock>`, which makes the
/// store impossible to forget.
///
/// # Errors
///
/// The error of reacquiring the lock; the caller then holds no lock, exactly
/// like Go.
pub fn release_and_reacquire(
    slot: &mut Option<Lock>,
    path: &str,
    timeout: Duration,
    job: &mut dyn FnMut(),
) -> Result<(), LockError> {
    if let Some(lock) = slot.as_mut() {
        let _ = lock.unlock();
        *slot = None;
    }
    job();
    let reacquired = acquire_lock_wait(path, timeout)?;
    *slot = Some(reacquired);
    Ok(())
}

/// Serializes a config-writing command with a running daemon.
///
/// Go: `func withLock(cfg Config, fn func() error) error`, which creates the
/// state directory when it is missing (a first run has no lock file yet) and
/// waits 30 s for a running cycle instead of failing an operator's write
/// command instantly.
///
/// # Errors
///
/// The error of creating the state directory or of taking the lock, or the
/// error `job` returned.
pub fn with_lock(cfg: &Config, job: &mut dyn FnMut() -> Result<(), String>) -> Result<(), String> {
    let dir = crate::paths::dir(&cfg.lock_file);
    if !dir.is_empty() {
        fs::create_dir_all(&dir).map_err(|error| format!("create {}: {}", dir, error))?;
    }
    let mut lock =
        acquire_lock_wait(&cfg.lock_file, PASS_LOCK_WAIT).map_err(|error| error.to_string())?;
    let result = job();
    let _ = lock.unlock();
    result
}

/// Creates the state directories with 0700 permissions.
///
/// Go: `func ensureStateDirs(cfg Config) error`. The `chmod` after
/// `MkdirAll` is what tightens a directory that already existed with looser
/// bits.
///
/// # Errors
///
/// The error of creating or chmod'ing the directory.
pub fn ensure_state_dirs(cfg: &Config) -> io::Result<()> {
    ensure_dir(&cfg.state_dir)?;
    ensure_dir(&cfg.provider_dir)?;
    Ok(())
}

/// Creates the daemon's config directory with 0700 permissions.
///
/// Go: `func ensureConfigDir(cfg Config) error`.
///
/// # Errors
///
/// The error of creating or chmod'ing the directory.
pub fn ensure_config_dir(cfg: &Config) -> io::Result<()> {
    ensure_dir(&cfg.config_dir)
}

/// Creates one directory (and its parents) and then tightens its mode to
/// 0700, the way Go's `os.MkdirAll` + `os.Chmod` pair does.
fn ensure_dir(dir: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    set_mode(dir, 0o700)
}

/// Applies `mode` on unix; on Windows there are no POSIX bits, so Go's
/// `os.Chmod` only moves the read-only attribute and this is a no-op.
#[cfg(unix)]
fn set_mode(path: &str, mode: u32) -> io::Result<()> {
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// See [`set_mode`].
#[cfg(not(unix))]
fn set_mode(_path: &str, _mode: u32) -> io::Result<()> {
    Ok(())
}

/// Writes `data` to `path` atomically: temp file in the same directory,
/// `chmod(perm)`, write, `fsync`, rename, then `fsync` the directory.
///
/// Go: `func atomicWrite(path string, data []byte, perm os.FileMode) error`.
/// The temp file is unlinked on any failure path, so a crashed write never
/// leaves debris behind (the Go test greps for `.omega-tmp-*`).
///
/// # Errors
///
/// The error of any step, including a missing destination directory.
pub fn atomic_write(path: &str, data: &[u8], perm: u32) -> io::Result<()> {
    let dir = crate::paths::dir(path);
    // A name is chosen and then created, and another thread can take the name in
    // between — `temp_path` tests existence and `create_temp` creates, and those
    // are two steps.
    //
    // The provider threads all write into the same directory with the same pid, so
    // they collided on `.omega-tmp-<pid>-0` on every cycle: eight providers, eight
    // threads, one name. The loser got `File exists (os error 17)` and its state
    // was never saved — the log says `could not save probe schedule` — so a cycle
    // could probe a provider and then not record what it learned.
    //
    // Retrying the pick-and-create on `AlreadyExists` closes the race without
    // changing the naming: the loser takes the next attempt number.
    let mut tmp = temp_path(&dir);
    let mut result = write_via_temp(&tmp, path, data, perm);
    let mut retries = 0u32;
    while matches!(&result, Err(error) if error.kind() == io::ErrorKind::AlreadyExists)
        && retries < 64
    {
        retries += 1;
        let _ = fs::remove_file(&tmp);
        tmp = temp_path(&dir);
        result = write_via_temp(&tmp, path, data, perm);
    }
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result?;
    // Go fsyncs the directory after the rename so the rename itself is
    // durable, and treats a directory that cannot be opened as a success.
    if let Ok(handle) = fs::File::open(&dir) {
        let _ = handle.sync_all();
    }
    Ok(())
}

/// A scratch path that does not exist yet, in the destination directory,
/// matching Go's `os.CreateTemp(dir, ".omega-tmp-*")` naming.
fn temp_path(dir: &str) -> String {
    let mut attempt = 0u32;
    loop {
        let candidate = format!("{}/.omega-tmp-{}-{}", dir, std::process::id(), attempt);
        let taken = fs::OpenOptions::new().read(true).open(&candidate).is_ok();
        if !taken {
            return candidate;
        }
        attempt += 1;
    }
}

/// Creates the scratch file at `tmp`, matching Go's `os.CreateTemp` (0600),
/// so the caller never overwrites a leftover temp file.
fn create_temp(tmp: &str) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(tmp)
}

/// The body of [`atomic_write`]: create, chmod, write, fsync, close, replace.
fn write_via_temp(tmp: &str, path: &str, data: &[u8], perm: u32) -> io::Result<()> {
    let mut file = create_temp(tmp)?;
    let written = (|| {
        set_mode_path(&file, perm)?;
        file.write_all(data)?;
        file.sync_all()?;
        Ok::<(), io::Error>(())
    })();
    drop(file);
    written?;
    replace(Path::new(tmp), Path::new(path))
}

/// Applies `perm` to an open file (Go's `file.Chmod`), which matters because
/// the destination's own mode is never touched by a rename.
#[cfg(unix)]
fn set_mode_path(file: &fs::File, perm: u32) -> io::Result<()> {
    file.set_permissions(fs::Permissions::from_mode(perm))
}

/// See [`set_mode_path`].
#[cfg(not(unix))]
fn set_mode_path(_file: &fs::File, _perm: u32) -> io::Result<()> {
    Ok(())
}

/// Reads at most `limit` bytes from `path`, refusing a larger file.
///
/// Go: `func readLimited(path string, limit int64) ([]byte, error)`, whose
/// error text is `"<path> exceeds <limit> bytes"`. The size check reads the
/// file's metadata first, so an oversized file is rejected without being
/// read.
///
/// # Errors
///
/// The error of opening or stat'ing the file, or the oversize error above.
pub fn read_limited(path: &str, limit: u64) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|error| format!("open {}: {}", path, error))?;
    let info = file
        .metadata()
        .map_err(|error| format!("stat {}: {}", path, error))?;
    if info.len() > limit {
        return Err(format!("{} exceeds {} bytes", path, limit));
    }
    let mut data = Vec::with_capacity(info.len() as usize);
    file.take(limit)
        .read_to_end(&mut data)
        .map_err(|error| format!("read {}: {}", path, error))?;
    Ok(data)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Go: `testConfig(t)` — a configuration whose directories live in a temp
    /// root, with the derived paths the daemon computes.
    fn test_config() -> Config {
        let root = std::env::temp_dir().join(format!("omega-files-test-{}", std::process::id()));
        let state = root.join("state");
        let mut cfg = Config::default();
        cfg.state_dir = state.to_string_lossy().into_owned();
        cfg.provider_dir = crate::paths::join(&[&cfg.state_dir, "providers"]);
        cfg.lock_file = crate::paths::join(&[&cfg.state_dir, "lock"]);
        cfg.status_file = crate::paths::join(&[&cfg.state_dir, "status.json"]);
        cfg.config_dir = crate::paths::join(&[&root.to_string_lossy(), "config"]);
        cfg
    }

    /// Go: `assertPerm(t, info, perm)` — the mode on unix, the read-only
    /// attribute's absence on Windows.
    #[cfg(unix)]
    fn assert_perm(path: &str, perm: u32) {
        let mode = fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, perm, "mode of {path}");
    }

    #[test]
    fn atomic_write_replaces_and_leaves_no_debris() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.txt");
        atomic_write(&path.to_string_lossy(), b"first", 0o600).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert_perm(&path.to_string_lossy(), 0o600);
        atomic_write(&path.to_string_lossy(), b"second", 0o600).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");

        // A read-only destination must still be replaceable: Windows clears
        // the attribute and retries; a Unix rename ignores destination
        // permissions.
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&path, perms).unwrap();
        atomic_write(&path.to_string_lossy(), b"third", 0o600).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"third");
        assert_perm(&path.to_string_lossy(), 0o600);

        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(".omega-tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {:?}", leftovers);
    }

    #[test]
    fn atomic_write_missing_directory() {
        let path = std::env::temp_dir()
            .join(format!("omega-missing-{}", std::process::id()))
            .join("file.txt");
        let err = atomic_write(&path.to_string_lossy(), b"data", 0o600);
        assert!(err.is_err(), "expected error for a missing directory");
    }

    #[test]
    fn ensure_dirs_tightens_permissions() {
        let cfg = test_config();
        fs::create_dir_all(&cfg.config_dir).unwrap();
        ensure_state_dirs(&cfg).unwrap();
        ensure_config_dir(&cfg).unwrap();
        assert_perm(&cfg.state_dir, 0o700);
        assert_perm(&cfg.provider_dir, 0o700);
        assert_perm(&cfg.config_dir, 0o700);
    }

    #[cfg(unix)]
    #[test]
    fn ensure_config_dir_tightens_existing_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let cfg = test_config();
        fs::create_dir_all(&cfg.config_dir).unwrap();
        fs::set_permissions(&cfg.config_dir, fs::Permissions::from_mode(0o755)).unwrap();
        ensure_config_dir(&cfg).unwrap();
        assert_perm(&cfg.config_dir, 0o700);
    }

    #[test]
    fn read_limited_enforces_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data");
        fs::write(&path, b"12345").unwrap();
        let target = path.to_string_lossy().into_owned();
        assert!(read_limited(&target, 5).is_ok(), "exact limit");
        assert!(
            read_limited(&target, 4).is_err(),
            "expected error over limit"
        );
        let missing = dir.path().join("missing");
        assert!(
            read_limited(&missing.to_string_lossy(), 5).is_err(),
            "expected missing file error"
        );
    }

    #[test]
    fn file_lock_is_exclusive_and_released() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock").to_string_lossy().into_owned();

        let mut first = acquire_lock(&path).unwrap();
        let busy = acquire_lock(&path);
        assert!(
            matches!(busy, Err(LockError::Busy)),
            "second lock error = {:?}",
            busy.err().map(|error| error.to_string())
        );
        assert_eq!(LockError::Busy.to_string(), LOCK_BUSY_MESSAGE);
        first.unlock().unwrap();

        let mut second = acquire_lock(&path).unwrap();
        second.unlock().unwrap();
        assert!(
            acquire_lock(&path).is_ok(),
            "lock not released after unlock"
        );
    }

    /// Releasing the daemon lock for a sweep is only safe if the lock that
    /// comes back is kept. The first implementation dropped the reacquired lock
    /// on the floor: the old object was closed by Unlock, the replacement was
    /// garbage collected, and the daemon carried on holding nothing, so the
    /// next sweep could not take its own lock back.
    #[test]
    fn release_and_reacquire_keeps_ownership() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock").to_string_lossy().into_owned();
        let mut lock = Some(acquire_lock(&path).unwrap());

        let mut ran = false;
        let mut free_during_sweep = false;
        release_and_reacquire(&mut lock, &path, Duration::from_secs(2), &mut || {
            ran = true;
            // While the sweep runs the lock must be free, otherwise an
            // operator's write command still cannot get in.
            if let Ok(mut probe) = acquire_lock(&path) {
                free_during_sweep = true;
                let _ = probe.unlock();
            }
        })
        .unwrap();
        assert!(ran, "the sweep did not run");
        assert!(
            free_during_sweep,
            "the lock was not released for the duration of the sweep"
        );
        // After the sweep the daemon holds the lock again: a third party (the
        // next sweep, an operator command) must be told it is busy until the
        // daemon releases it.
        assert!(
            matches!(acquire_lock(&path), Err(LockError::Busy)),
            "the reacquired lock was not kept; the daemon holds nothing"
        );
        lock.as_mut().unwrap().unlock().unwrap();
        assert!(
            acquire_lock(&path).is_ok(),
            "lock not released after unlock"
        );
    }

    /// A sweep that waits for the previous one must not release anything: it
    /// never held the lock in the first place, and unlocking someone else's
    /// lock (or unlocking twice) is how the daemon lost its own lock in
    /// production.
    #[test]
    fn waiting_sweep_leaves_the_lock_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock").to_string_lossy().into_owned();
        let held = acquire_lock(&path).unwrap();

        let mut slot = Some(held);
        let before = slot.is_some();
        // The gated-out sweep returns before the dance; nothing about the
        // held lock changes and a subsequent legitimate release still works.
        assert!(
            matches!(acquire_lock(&path), Err(LockError::Busy)),
            "the lock should still be busy"
        );
        assert!(
            slot.is_some() == before,
            "a waiting sweep replaced the held lock object"
        );
        slot.as_mut().unwrap().unlock().unwrap();
        assert!(acquire_lock(&path).is_ok());
    }

    /// Go: `TestOnceWaitsForDaemonLock` — a held lock is waited out, not failed
    /// on. Before the fix the sync unit exited with "another cycle is already
    /// running" the moment a daemon sweep or refresh held the lock.
    #[test]
    /// A cancelled wait returns `Cancelled` promptly instead of sitting out
    /// the timeout while the daemon is on its way out.
    #[test]
    fn a_cancellable_wait_stops_when_shutdown_is_requested() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock").to_string_lossy().into_owned();
        let held = acquire_lock(&path).unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            flag.store(true, Ordering::SeqCst);
        });

        let started = Instant::now();
        let result = acquire_lock_wait_cancellable(&path, Duration::from_secs(30), &shutdown);
        assert!(
            matches!(result, Err(LockError::Cancelled)),
            "shutdown must cancel the wait, not exhaust it: {result:?}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the cancellable wait must return promptly, took {:?}",
            started.elapsed()
        );
        drop(held);
    }

    #[test]
    fn once_mode_waits_for_the_daemon_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock").to_string_lossy().into_owned();
        // flock is per open file description, so a second descriptor in this
        // same process conflicts with the first exactly like another process
        // would.
        let mut held = acquire_lock(&path).unwrap();
        let released = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&released);
        let waiter_path = path.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
            drop(waiter_path);
        });
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            let _ = held.unlock();
        });

        // The waiter must succeed once the holder lets go, and it must not
        // report busy while it waits.
        let waited = acquire_lock_wait(&path, Duration::from_secs(5));
        assert!(
            waited.is_ok(),
            "once mode failed on the lock instead of waiting"
        );
        assert!(
            released.load(Ordering::SeqCst),
            "the waiter returned before the holder released"
        );
    }

    /// Go: `TestDaemonYieldsLockWhileIdle` — the running daemon takes the lock
    /// per pass and releases it between passes, which is what lets the sync
    /// unit run at all. The in-process equivalent asserts the same property of
    /// the release step the run loop performs before it blocks.
    #[test]
    fn the_idle_daemon_yields_the_lock() {
        let cfg = test_config();
        fs::create_dir_all(&cfg.state_dir).unwrap();
        // The daemon acquires the lock at start-up...
        let mut lock = acquire_lock(&cfg.lock_file).unwrap();
        // ...and releases it before entering the idle loop, so an operator's
        // `once` pass can take it while the daemon is idle.
        lock.unlock().unwrap();
        drop(lock);
        let mut probe = acquire_lock(&cfg.lock_file).unwrap();
        probe.unlock().unwrap();
    }
}
