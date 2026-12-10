//! Rust port of Go files `internal/updater/reexec_unix.go` and `internal/updater/reexec_windows.go`.
//!
//! Port notes:
//! - Unix: use execve in place, keeping same PID/argv/env
//! - Windows: spawn child and exit(0) after 250ms grace

use std::io;

/// Reexec replaces the current process image with binaryPath, keeping the same
/// PID (so a service manager sees no stop/start) and the same arguments.
///
/// Go Unix: `func Reexec(binaryPath string) error { return syscall.Exec(binaryPath, os.Args, os.Environ()) }`
#[cfg(unix)]
pub fn reexec(_binary_path: &str) -> io::Result<()> {
    // TODO: Implement using libc or nix crate
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "execve not available without libc crate",
    ))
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
    cmd.stdout(std::io::Stderr::inherit());
    cmd.stderr(std::io::Stderr::inherit());

    // Pass all command-line arguments except the program name
    let args: Vec<String> = std::env::args().skip(1).collect();
    cmd.args(&args);

    let mut child = cmd
        .spawn()
        .map_err(|e| io::Error::new(e.kind(), format!("spawn {binary_path}: {e}")))?;

    // Wait a bit for the child to start
    thread::sleep(Duration::from_millis(250));

    // Exit the current process
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    // Tests would need to verify the function signature and error handling
    // Actual exec testing would require forking and is complex
}
