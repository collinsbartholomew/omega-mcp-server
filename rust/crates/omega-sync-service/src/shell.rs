//! Running external commands: the process runner every other module goes
//! through, plus the SSH plumbing to the Instabox gateway.
//!
//! Every call is bounded by a timeout. A daemon that can hang on one `ssh` or
//! `rsync` is a daemon that stops syncing, so no call here is allowed to wait
//! forever (AGENTS.md rule 36: startup is instant, and nothing may block).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::config::SSH_PORT;

#[cfg(unix)]
pub const PATH_SEP: &str = ":";
#[cfg(windows)]
pub const PATH_SEP: &str = ";";

/// The outcome of one external command.
#[derive(Debug, Clone)]
pub struct Cmd {
    /// Exit status, or `-1` when the command could not run or was killed.
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// Set when the command could not be spawned, or when it was killed for
    /// exceeding its timeout (the value is `"timeout"`).
    pub error: Option<String>,
}

impl Cmd {
    pub fn ok(&self) -> bool {
        self.status == 0
    }

    pub fn stdout_str(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_str(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }

    pub fn timed_out(&self) -> bool {
        self.error.as_deref() == Some("timeout")
    }

    /// stdout trimmed, for commands that answer with one JSON object or line.
    pub fn stdout_trimmed(&self) -> String {
        self.stdout_str().trim().to_string()
    }

    /// stderr trimmed, for the cause a failed command names.
    pub fn stderr_trimmed(&self) -> String {
        self.stderr_str().trim().to_string()
    }
}

/// How to run one command.
#[derive(Clone)]
pub struct RunOpts {
    pub timeout: Duration,
    pub input: Option<Vec<u8>>,
    /// Per-stream ceiling; output past it is dropped rather than growing the
    /// daemon's memory without bound (AGENTS.md rules 37 and 53).
    pub max_output: usize,
    pub cwd: Option<PathBuf>,
    /// Environment variables set on top of the inherited environment.
    pub env: Vec<(String, String)>,
}

impl Default for RunOpts {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            input: None,
            max_output: 64 * 1024 * 1024,
            cwd: None,
            env: Vec::new(),
        }
    }
}

impl RunOpts {
    pub fn timeout(mut self, d: Duration) -> Self {
        self.timeout = d;
        self
    }

    pub fn ms(mut self, ms: u64) -> Self {
        self.timeout = Duration::from_millis(ms);
        self
    }

    pub fn secs(mut self, s: u64) -> Self {
        self.timeout = Duration::from_secs(s);
        self
    }

    pub fn input(mut self, v: impl Into<Vec<u8>>) -> Self {
        self.input = Some(v.into());
        self
    }

    pub fn cwd(mut self, p: impl Into<PathBuf>) -> Self {
        self.cwd = Some(p.into());
        self
    }

    pub fn env(mut self, k: impl Into<String>, v: impl Into<String>) -> Self {
        self.env.push((k.into(), v.into()));
        self
    }

    pub fn max_output(mut self, n: usize) -> Self {
        self.max_output = n;
        self
    }
}

/// Run `program` to completion, bounded by `opts.timeout`.
pub fn run(program: &str, args: &[&str], opts: &RunOpts) -> Cmd {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if let Some(cwd) = &opts.cwd {
        cmd.current_dir(cwd);
    }
    for (k, v) in &opts.env {
        cmd.env(k, v);
    }
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if opts.input.is_some() { Stdio::piped() } else { Stdio::null() });

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return Cmd { status: -1, stdout: Vec::new(), stderr: Vec::new(), error: Some(e.to_string()) };
        }
    };

    match opts.input.clone() {
        Some(input) => {
            let sin = child.stdin.take();
            std::thread::spawn(move || {
                if let Some(mut s) = sin {
                    let _ = s.write_all(&input);
                    let _ = s.flush();
                }
            });
        }
        None => drop(child.stdin.take()),
    }

    let max = opts.max_output;
    let out_reader = child.stdout.take().expect("stdout was piped");
    let err_reader = child.stderr.take().expect("stderr was piped");
    let h_out = std::thread::spawn(move || read_capped(out_reader, max));
    let h_err = std::thread::spawn(move || read_capped(err_reader, max));

    let deadline = Instant::now() + opts.timeout;
    let mut timed_out = false;
    let mut spawn_error: Option<String> = None;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.code().unwrap_or(-1),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break -1;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                spawn_error = Some(e.to_string());
                break -1;
            }
        }
    };

    let stdout = h_out.join().unwrap_or_default();
    let stderr = h_err.join().unwrap_or_default();
    Cmd {
        status,
        stdout,
        stderr,
        error: if timed_out {
            Some("timeout".to_string())
        } else {
            spawn_error
        },
    }
}

/// Read a stream to EOF, stopping at `max` bytes so one chatty command cannot
/// exhaust the host.
fn read_capped<R: Read>(mut r: R, max: usize) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    while let Ok(n) = r.read(&mut chunk) {
        if n == 0 {
            break;
        }
        if buf.len() < max {
            let take = std::cmp::min(n, max - buf.len());
            buf.extend_from_slice(&chunk[..take]);
        }
    }
    buf
}

/// Quote a value for a POSIX shell.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The environment every child command inherits: the tool's own bin directories
/// first, then the caller's PATH.
pub fn base_env(home: &Path) -> Vec<(String, String)> {
    let mut parts = vec![
        home.join(".volta").join("bin").to_string_lossy().into_owned(),
        home.join(".local").join("bin").to_string_lossy().into_owned(),
        "/usr/local/bin".to_string(),
        "/usr/bin".to_string(),
        "/bin".to_string(),
    ];
    if let Ok(p) = std::env::var("PATH") {
        if !p.is_empty() {
            parts.push(p);
        }
    }
    vec![
        ("HOME".to_string(), home.to_string_lossy().into_owned()),
        ("PATH".to_string(), parts.join(PATH_SEP)),
        (
            "LANG".to_string(),
            std::env::var("LANG").unwrap_or_else(|_| "C.UTF-8".to_string()),
        ),
    ]
}

/// The ssh argument vector for one remote command: batch mode, automatically
/// accepted host keys, and a bounded connect timeout.
pub fn ssh_args(host: &str, remote_cmd: &str) -> Vec<String> {
    vec![
        "-p".to_string(),
        SSH_PORT.to_string(),
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "StrictHostKeyChecking=accept-new".to_string(),
        "-o".to_string(),
        "ConnectTimeout=12".to_string(),
        host.to_string(),
        remote_cmd.to_string(),
    ]
}

/// Run one command on a remote host over ssh.
pub fn ssh_exec(host: &str, remote_cmd: &str, opts: &RunOpts) -> Cmd {
    let args = ssh_args(host, remote_cmd);
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    run("ssh", &refs, opts)
}

/// Whether a host answers ssh at all.
pub fn ssh_reachable(host: &str, timeout: Duration, env: &[(String, String)]) -> bool {
    let opts = RunOpts::default().timeout(timeout).env_vec(env);
    ssh_exec(host, "true", &opts).ok()
}

impl RunOpts {
    /// Attach a whole environment slice instead of one variable at a time.
    pub fn env_vec(mut self, env: &[(String, String)]) -> Self {
        self.env.extend(env.iter().cloned());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_survives_embedded_single_quotes() {
        assert_eq!(sh_quote("plain"), "'plain'");
        assert_eq!(sh_quote("it's"), "'it'\\''s'");
        assert_eq!(sh_quote(""), "''");
    }

    #[test]
    fn ssh_args_carry_the_gateway_options() {
        let a = ssh_args("user@host", "true");
        assert_eq!(a[0], "-p");
        assert_eq!(a[1], "2222");
        assert!(a.contains(&"BatchMode=yes".to_string()));
        assert!(a.contains(&"StrictHostKeyChecking=accept-new".to_string()));
        assert_eq!(a[a.len() - 2], "user@host");
        assert_eq!(a[a.len() - 1], "true");
    }

    #[test]
    fn base_env_puts_the_tool_bins_first() {
        let env = base_env(Path::new("/home/someone"));
        let path = env.iter().find(|(k, _)| k == "PATH").map(|(_, v)| v.clone()).unwrap();
        assert!(path.starts_with("/home/someone/.volta/bin"));
        assert!(path.contains("/home/someone/.local/bin"));
    }

    #[cfg(unix)]
    #[test]
    fn a_command_captures_stdout_and_status() {
        let c = run("/bin/echo", &["hello"], &RunOpts::default().secs(10));
        assert!(c.ok(), "{:?}", c.error);
        assert_eq!(c.stdout_trimmed(), "hello");
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_command_reports_its_status_not_a_crash() {
        let c = run("/bin/sh", &["-c", "echo boom 1>&2; exit 3"], &RunOpts::default().secs(10));
        assert_eq!(c.status, 3);
        assert_eq!(c.stderr_trimmed(), "boom");
    }

    #[cfg(unix)]
    #[test]
    fn stdin_is_relayed_to_the_command() {
        let c = run("/bin/cat", &[], &RunOpts::default().secs(10).input(b"payload".to_vec()));
        assert_eq!(c.stdout_trimmed(), "payload");
    }

    #[cfg(unix)]
    #[test]
    fn a_hanging_command_is_killed_at_its_timeout() {
        let start = Instant::now();
        let c = run("/bin/sleep", &["30"], &RunOpts::default().ms(300));
        assert!(c.timed_out(), "expected a timeout, got {:?}", c);
        assert!(start.elapsed() < Duration::from_secs(5), "kill should not wait for the child");
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_program_is_reported_not_panicked() {
        let c = run("definitely-not-a-real-program-xyz", &[], &RunOpts::default().secs(5));
        assert_eq!(c.status, -1);
        assert!(c.error.is_some());
    }

    #[cfg(unix)]
    #[test]
    fn output_past_the_ceiling_is_dropped_rather_than_growing_without_bound() {
        let c = run(
            "/bin/sh",
            &["-c", "yes x | head -c 100000"],
            &RunOpts::default().secs(10).max_output(1024),
        );
        assert!(c.ok());
        assert_eq!(c.stdout.len(), 1024);
    }
}
