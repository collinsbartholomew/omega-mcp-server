//! Translated from Go files `internal/fsx/replace_test.go` and
//! `internal/fsx/replace_windows_test.go`.
//!
//! The three portable tests keep the Go assertions verbatim; the read-only
//! destination test is `//go:build windows` in Go, so it only runs here on
//! Windows too. `t.TempDir()` becomes the small std-only [`TempDir`] helper.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::id as process_id;
use std::time::{SystemTime, UNIX_EPOCH};

use super::replace;

/// Stand-in for Go's `t.TempDir()`: a unique directory under the system temp
/// directory that removes itself when the test ends.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> io::Result<Self> {
        let unique = format!(
            "omega-fsx-{}-{}-{}",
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

/// Go: `os.WriteFile(path, data, 0o600)`.
fn write_file(path: &Path, data: &str) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .and_then(|mut file| {
                use std::io::Write;
                file.write_all(data.as_bytes())
            })
    }
    #[cfg(not(unix))]
    {
        fs::write(path, data)
    }
}

/// Go's `TestReplaceOverExistingFile` proves the replacement swaps the content
/// and leaves the destination in place (no ".omega-replaced" leftovers).
#[test]
fn test_replace_over_existing_file() -> io::Result<()> {
    let dir = TempDir::new("over-existing")?;
    let dst = dir.join("settings.json");
    let src = dir.join("settings.json.new");

    write_file(&dst, "old")?;
    write_file(&src, "new")?;
    replace(&src, &dst)?;

    let data = fs::read_to_string(&dst)?;
    assert_eq!(data, "new", "content = {data:?}, want \"new\"");

    assert!(
        !src.exists(),
        "source still present after replace: {}",
        src.display()
    );
    assert!(
        !dir.join("settings.json.omega-replaced").exists(),
        "backup file left behind"
    );
    Ok(())
}

/// Go's `TestReplaceKeepsMode` proves the replacement does not change the mode of
/// the file it installs. The Go test skips on Windows ("file modes are
/// synthesized from the read-only attribute on windows"), so this translation
/// only builds on Unix.
#[cfg(unix)]
#[test]
fn test_replace_keeps_mode() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let dir = TempDir::new("keeps-mode")?;
    let dst = dir.join("secret.json");
    let src = dir.join("secret.json.new");
    write_file(&dst, "old")?;
    write_file(&src, "new")?;
    replace(&src, &dst)?;

    let mode = fs::metadata(&dst)?.permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "mode = {mode:04o}, want 0600");
    Ok(())
}

/// Go's `TestReplaceMissingDestination` proves a replacement also works when the
/// destination does not exist yet.
#[test]
fn test_replace_missing_destination() -> io::Result<()> {
    let dir = TempDir::new("missing-dst")?;
    let dst = dir.join("fresh.json");
    let src = dir.join("fresh.json.new");
    write_file(&src, "hello")?;
    replace(&src, &dst)?;

    let data = fs::read_to_string(&dst)?;
    assert_eq!(data, "hello", "content = {data:?}, want \"hello\"");
    Ok(())
}

/// Go's `TestReplaceReadOnlyDestination` covers the Windows specific failure mode:
/// a read-only destination makes MoveFileEx fail with ERROR_ACCESS_DENIED until
/// the read-only attribute is cleared.
#[cfg(windows)]
#[test]
fn test_replace_read_only_destination() -> io::Result<()> {
    let dir = TempDir::new("read-only")?;
    let dst = dir.join("locked.json");
    let src = dir.join("locked.json.new");

    write_file(&dst, "old")?;
    // Make the destination read-only.
    let mut perms = fs::metadata(&dst)?.permissions();
    perms.set_readonly(true);
    fs::set_permissions(&dst, perms)?;
    write_file(&src, "new")?;

    replace(&src, &dst)?;

    let data = fs::read_to_string(&dst)?;
    assert_eq!(data, "new", "content = {data:?}, want \"new\"");
    Ok(())
}

/// The source flush runs *before* the rename, so a missing source is reported
/// with the very same `*os.LinkError` rendering the rename produces — the
/// caller cannot tell which of the two steps refused, and must not have to.
#[cfg(unix)]
#[test]
fn test_replace_missing_source_fails_at_the_flush() {
    let dir = match TempDir::new("missing-src-flush") {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir: {err}"),
    };
    let dst = dir.join("target.json");
    write_file(&dst, "keep").expect("write dst");
    let src = dir.join("absent.json.new");

    let err = replace(&src, &dst).expect_err("replace must fail without src");
    assert_eq!(err.kind(), io::ErrorKind::NotFound);
    assert_eq!(
        err.to_string(),
        format!(
            "rename {} {}: No such file or directory (os error 2)",
            src.display(),
            dst.display()
        ),
        "the Go LinkError rendering is expected"
    );
    assert_eq!(fs::read_to_string(&dst).expect("read dst"), "keep");
}

/// Extra parity check for the Go error shape: a failing replace reports Go's
/// `*os.LinkError` rendering (`rename <src> <dst>: <err>`) and leaves the
/// destination untouched.
#[cfg(unix)]
#[test]
fn test_replace_missing_source_reports_link_error() {
    let dir = match TempDir::new("missing-src") {
        Ok(dir) => dir,
        Err(err) => panic!("tempdir: {err}"),
    };
    let dst = dir.join("target.json");
    write_file(&dst, "keep").expect("write dst");
    let src = dir.join("absent.json.new");

    let err = replace(&src, &dst).expect_err("replace must fail without src");
    assert_eq!(err.kind(), io::ErrorKind::NotFound);
    assert_eq!(
        err.to_string(),
        format!(
            "rename {} {}: No such file or directory (os error 2)",
            src.display(),
            dst.display()
        ),
        "the Go LinkError rendering is expected"
    );
    assert_eq!(fs::read_to_string(&dst).expect("read dst"), "keep");
}

/// A process that dies between writing its new image and the rename leaves
/// the previously installed binary untouched: the update is lost, never
/// half-applied.
///
/// The test re-execs the test binary with `OMEGA_FSX_CRASH_BEFORE_RENAME`
/// set; the child then performs the first half of an update (write the new
/// image beside the target and flush it, exactly what the updater does
/// before it renames) and exits without renaming, as if SIGKILL had landed
/// between the two steps. The parent then verifies the previous image is
/// still the file at the target path.
#[cfg(unix)]
#[test]
fn test_kill_between_write_and_rename_keeps_previous_binary() -> io::Result<()> {
    use std::io::Write;

    if let Ok(dir) = std::env::var("OMEGA_FSX_CRASH_DIR") {
        // Child: stage the new image exactly as the updater does — write it,
        // flush it — then die before the rename.
        let staged = Path::new(&dir).join("omega-auto-services.new");
        let mut file = fs::File::create(&staged).expect("create the staged image");
        file.write_all(b"#!/bin/sh\necho new\n")
            .expect("write the staged image");
        file.sync_all().expect("sync the staged image");
        std::process::exit(0);
    }

    let dir = TempDir::new("crash-before-rename")?;
    let dst = dir.join("omega-auto-services");
    write_file(&dst, "#!/bin/sh\necho old\n")?;

    let status = std::process::Command::new(std::env::current_exe()?)
        // A substring filter is enough: this is the only test whose name
        // contains it, and the child only needs to enter the child branch.
        .args(["kill_between_write_and_rename", "--test-threads=1"])
        .env("OMEGA_FSX_CRASH_DIR", &dir.path)
        .status()?;
    assert!(status.success(), "the crashing child exited {status}");

    assert_eq!(
        fs::read_to_string(&dst)?,
        "#!/bin/sh\necho old\n",
        "the staged image must not be visible until the rename"
    );
    assert_eq!(
        fs::read_to_string(dir.join("omega-auto-services.new"))?,
        "#!/bin/sh\necho new\n",
        "the staged image survived the crash"
    );

    // And the update can be finished afterwards: rename in the stable staged
    // file and the new image lands atomically.
    replace(&dir.join("omega-auto-services.new"), &dst)?;
    assert_eq!(fs::read_to_string(&dst)?, "#!/bin/sh\necho new\n");
    Ok(())
}
