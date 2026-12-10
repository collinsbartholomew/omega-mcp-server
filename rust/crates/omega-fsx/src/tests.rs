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
