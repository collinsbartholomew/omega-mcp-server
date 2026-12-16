//! Rust port of Go files `internal/updater/reexec_unix.go` and
//! `internal/updater/reexec_windows.go`.
//!
//! Unix replaces the process image (same PID, so a service manager sees no
//! stop/start); Windows cannot, so it starts the new binary and exits after a
//! short grace, which the service manager still sees as one restart.

use std::io;

/// Reexec replaces the current process image with binary_path, keeping the same
/// PID (so a service manager sees no stop/start) and the same arguments.
///
/// Go Unix: `func Reexec(binaryPath string) error { return syscall.Exec(binaryPath, os.Args, os.Environ()) }`
#[cfg(unix)]
pub fn reexec(binary_path: &str) -> io::Result<()> {
    use std::ffi::{CString, c_char};
    use std::os::unix::ffi::OsStrExt;

    // execve lives in the C library std already links against; declaring it
    // keeps this crate dependency-free, which the whole port is.
    unsafe extern "C" {
        fn execve(
            path: *const c_char,
            argv: *const *const c_char,
            envp: *const *const c_char,
        ) -> i32;
    }

    let path = CString::new(binary_path)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "binary path contains a NUL"))?;

    // The same argv the process was started with, program name first: exactly
    // what Go's os.Args carries.
    let args: Vec<CString> = std::env::args_os()
        .map(|arg| {
            CString::new(arg.as_os_str().as_bytes())
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "argument contains a NUL"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let mut argv: Vec<*const c_char> = args.iter().map(|arg| arg.as_ptr()).collect();
    argv.push(std::ptr::null());

    // The same environment the process was started with: Go's os.Environ().
    let env: Vec<CString> = std::env::vars_os()
        .filter_map(|(key, value)| {
            CString::new(format!(
                "{}={}",
                key.to_string_lossy(),
                value.to_string_lossy()
            ))
            .ok()
        })
        .collect();
    let mut envp: Vec<*const c_char> = env.iter().map(|entry| entry.as_ptr()).collect();
    envp.push(std::ptr::null());

    // On success this never returns: the image is replaced in place. A failure
    // is the errno, exactly as Go's syscall.Exec reports it.
    let status = unsafe { execve(path.as_ptr(), argv.as_ptr(), envp.as_ptr()) };
    if status == 0 {
        return Ok(());
    }
    Err(io::Error::last_os_error())
}

/// Reexec starts the new binary and exits the current process.
/// Windows cannot exec in place; the service manager sees a single restart.
///
/// Go Windows: `func Reexec(binaryPath string) error { exec.Command(...); time.Sleep(250ms); os.Exit(0) }`
#[cfg(windows)]
pub fn reexec(binary_path: &str) -> io::Result<()> {
    use std::process::Command;
    use std::thread;
    use std::time::Duration;

    let mut cmd = Command::new(binary_path);
    cmd.stdin(std::io::Stdin::inherit());
    cmd.stdout(std::io::Stdout::inherit());
    cmd.stderr(std::io::Stderr::inherit());

    // Pass all command-line arguments except the program name.
    let args: Vec<String> = std::env::args().skip(1).collect();
    cmd.args(&args);

    // The child is spawned and detached: the exit below hands it to the
    // service manager, so no handle is kept and nothing waits on it.
    let _child = cmd
        .spawn()
        .map_err(|e| io::Error::new(e.kind(), format!("spawn {binary_path}: {e}")))?;

    // Wait a bit for the child to start.
    thread::sleep(Duration::from_millis(250));

    // Exit the current process.
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    /// execve of a binary that does not exist fails with ENOENT and leaves the
    /// process image alone, exactly as Go's syscall.Exec reports it. A real
    /// replacement would fork first, which the Go test also never does.
    #[cfg(unix)]
    #[test]
    fn reexec_of_a_missing_binary_reports_the_os_error() {
        let err = super::reexec("/definitely/not/a/binary").expect_err("execve succeeded");
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    }
}
