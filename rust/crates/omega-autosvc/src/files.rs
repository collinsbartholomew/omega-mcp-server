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
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use omega_fsx::replace;
use omega_fslock::{self, AcquireError};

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
    /// The lock could not be opened or taken at all.
    Io(io::Error),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Busy => f.write_str(LOCK_BUSY_MESSAGE),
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
    let mut lock = acquire_lock_wait(&cfg.lock_file, PASS_LOCK_WAIT).map_err(|error| error.to_string())?;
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
    let tmp = temp_path(&dir);
    let result = write_via_temp(&tmp, path, data, perm);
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
    fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(tmp)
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
    let mut file = fs::File::open(path).map_err(|error| format!("open {}: {}", path, error))?;
    let info = file.metadata().map_err(|error| format!("stat {}: {}", path, error))?;
    if info.len() > limit {
        return Err(format!("{} exceeds {} bytes", path, limit));
    }
    let mut data = Vec::with_capacity(info.len() as usize);
    file.take(limit)
        .read_to_end(&mut data)
        .map_err(|error| format!("read {}: {}", path, error))?;
    Ok(data)
}