//! Integration test for the M1 acceptance criterion "the lock is released on
//! process kill".
//!
//! The portable part of the Go behaviour is that the OS drops the lock when the
//! last descriptor closes, so a killed holder cannot leave a stale lock behind.
//! This test re-executes the test binary itself as a child that holds the lock
//! and then kills it.
//!
//! The child mode is the [`hold_lock_child`] test: the parent runs it with
//! `--exact hold_lock_child` plus `OMEGA_FSLOCK_HOLD_LOCK=<path>`, so only that
//! test runs in the child, where it acquires the lock and blocks forever. The
//! parent asserts the lock is busy while the child lives and re-acquirable after
//! `SIGKILL`.

#![cfg(unix)]

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, id as process_id};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use omega_fslock::{AcquireError, acquire};

/// Signal number of `SIGKILL` on POSIX platforms.
const SIGKILL: i32 = 9;

/// Name of the test that runs in the child process.
const CHILD_TEST_NAME: &str = "hold_lock_child";
/// Environment variable telling the child test which path to lock.
const HOLD_ENV: &str = "OMEGA_FSLOCK_HOLD_LOCK";
/// How long the parent waits for the child to be ready before giving up.
const READY_TIMEOUT: Duration = Duration::from_secs(20);

/// Child mode: take the lock on the given path and never give it back — only the
/// parent's `SIGKILL` releases it.
///
/// In the parent's own run the environment variable is unset, so this returns
/// immediately and never interferes.
#[test]
fn hold_lock_child() {
    let Some(path) = std::env::var_os(HOLD_ENV) else {
        return;
    };
    let path = PathBuf::from(path);
    let lock = acquire(&path).unwrap_or_else(|err| panic!("child acquire: {err}"));

    // Readiness goes to stderr so it does not mix with the harness' stdout.
    eprintln!("READY");
    let _ = io::stdout().flush();

    loop {
        sleep(Duration::from_secs(60));
        let _ = &lock;
    }
}

fn unique_dir(tag: &str) -> io::Result<PathBuf> {
    let path = std::env::temp_dir().join(format!(
        "omega-fslock-it-{}-{}-{}",
        tag,
        process_id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&path)?;
    Ok(path)
}

/// Spawn the child that holds the lock and wait until it reports readiness.
fn spawn_locker(path: &Path) -> io::Result<std::process::Child> {
    let mut child = Command::new(std::env::current_exe().expect("current exe"))
        .arg("--exact")
        .arg(CHILD_TEST_NAME)
        // Without this the harness captures the child's own output and the
        // readiness line never reaches the parent.
        .arg("--nocapture")
        .env(HOLD_ENV, path)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;

    let stderr = child.stderr.take().expect("child stderr");
    let mut reader = io::BufReader::new(stderr);
    let mut seen = String::new();
    let start = SystemTime::now();
    loop {
        let mut buf = [0u8; 64];
        match reader.read(&mut buf) {
            Ok(0) => {
                let status = child.wait().expect("wait for child");
                panic!("child exited before acquiring the lock: {status:?}");
            }
            Ok(n) => {
                seen.push_str(&String::from_utf8_lossy(&buf[..n]));
                if seen.contains("READY") {
                    return Ok(child);
                }
            }
            Err(ref err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
        if start.elapsed().unwrap_or_default() > READY_TIMEOUT {
            let _ = child.kill();
            panic!("child never became ready");
        }
    }
}

/// Killing the holder releases the lock: the same path can be locked again, which
/// is the crash-safety property the memory session index relies on.
#[test]
fn lock_is_released_when_the_holder_is_killed() {
    let dir = unique_dir("kill").expect("temp dir");
    let path = dir.join("index.json.lock");
    drop(acquire(&path).expect("bootstrap acquire"));

    let mut child = spawn_locker(&path).expect("spawn the lock holder");

    // While the child lives, the lock is held by another process.
    match acquire(&path) {
        Err(AcquireError::Busy) => {}
        other => panic!("expected Busy while the child holds the lock, got {other:?}"),
    }

    // Kill the holder: the kernel drops the flock when the last descriptor closes.
    child.kill().expect("kill the lock holder");
    let status = child.wait().expect("reap the lock holder");
    {
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(SIGKILL), "expected SIGKILL");
    }

    let reacquired = acquire(&path).expect("acquire after the kill");
    drop(reacquired);

    // And the next acquire still fails, proving the lock is real, not stale.
    let held = acquire(&path).expect("acquire again");
    assert!(
        matches!(acquire(&path), Err(AcquireError::Busy)),
        "the lock must work after a re-acquire too"
    );
    drop(held);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A normal drop also releases the lock, so an exiting process leaves no stale
/// lock behind either.
#[test]
fn lock_is_released_when_the_lock_is_dropped() {
    let dir = unique_dir("drop").expect("temp dir");
    let path = dir.join("index.json.lock");

    let lock = acquire(&path).expect("acquire");
    assert!(matches!(acquire(&path), Err(AcquireError::Busy)));
    drop(lock);
    let again = acquire(&path).expect("acquire after drop");
    drop(again);

    let _ = std::fs::remove_dir_all(&dir);
}
