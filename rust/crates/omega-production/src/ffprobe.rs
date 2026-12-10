//! Rust port of Go package `omega/internal/production/ffprobe.go`.
//!
//! This module provides:
//! - the deadlines every external media tool runs under,
//! - process management with a hard deadline and a kill (Go's
//!   `exec.CommandContext` + `WaitDelay`),
//! - frame-rate and duration helpers for filter arguments,
//! - the default `ClipProber`, which reads a clip's rate and audio presence
//!   from ffprobe's JSON.

use std::fmt;
use std::io::Read;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use omega_settings::json::{self, Json};

// ---------------------------------------------------------------------------
// Deadlines
// ---------------------------------------------------------------------------

/// Timeouts for the external media tools. Encoding a long timeline legitimately
/// takes minutes, but nothing may run forever: every process is started with a
/// deadline and killed when it passes.
pub const FFMPEG_TIMEOUT: Duration = Duration::from_secs(30 * 60); // a full encode
pub const AUDIO_TIMEOUT: Duration = Duration::from_secs(15 * 60); // an audio pass
pub const FRAMES_TIMEOUT: Duration = Duration::from_secs(15 * 60); // still extraction
pub const FFPROBE_TIMEOUT: Duration = Duration::from_secs(60); // a metadata probe

/// `waitDelay` bounds how long a killed process may hold its pipes open.
pub const WAIT_DELAY: Duration = Duration::from_secs(10);

/// The default frame rate used when a clip's rate cannot be read from the file.
pub const DEFAULT_FRAME_RATE: f64 = 30.0;

/// How often the wait loop looks at a running child.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

// ---------------------------------------------------------------------------
// Context
// ---------------------------------------------------------------------------

/// A cancellation context, the std-only stand-in for Go's `context.Context`.
///
/// The production crate is std-only, so the deadline and the cancellation flag
/// are carried explicitly instead of through a channel: `done` answers whether
/// the caller may still wait, and the process runner turns the deadline into a
/// kill.
#[derive(Clone)]
pub struct Context {
    deadline: Option<Instant>,
    cancelled: Arc<AtomicBool>,
}

impl Context {
    /// A context with no deadline: the caller decides when to stop waiting.
    pub fn background() -> Self {
        Self {
            deadline: None,
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    /// A context that is done after `timeout`, plus the guard that cancels it
    /// when the guard is dropped.
    pub fn with_timeout(timeout: Duration) -> (Self, TimeoutGuard) {
        Self::with_deadline(Instant::now() + timeout)
    }

    /// A context that is done at a fixed instant, plus its guard.
    pub fn with_deadline(deadline: Instant) -> (Self, TimeoutGuard) {
        let cancelled = Arc::new(AtomicBool::new(false));
        let ctx = Self {
            deadline: Some(deadline),
            cancelled: cancelled.clone(),
        };
        (ctx, TimeoutGuard { cancelled })
    }

    /// True when the context is cancelled or its deadline has passed.
    pub fn done(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst) || self.deadline.is_some_and(|d| Instant::now() >= d)
    }

    /// The remaining time before the deadline, or `None` without one.
    pub fn remaining(&self) -> Option<Duration> {
        self.deadline
            .map(|d| d.saturating_duration_since(Instant::now()))
    }

    /// The deadline, when the context carries one.
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Cancels the context, as Go's `cancel()` does.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
}

impl Default for Context {
    fn default() -> Self {
        Self::background()
    }
}

impl fmt::Debug for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Context")
            .field("done", &self.done())
            .finish_non_exhaustive()
    }
}

/// The guard returned by [`Context::with_timeout`]: dropping it cancels the
/// context, mirroring the `defer cancel()` of Go's `context.WithTimeout`.
pub struct TimeoutGuard {
    cancelled: Arc<AtomicBool>,
}

impl Default for TimeoutGuard {
    fn default() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Drop for TimeoutGuard {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// The error type of the production crate.
#[derive(Debug)]
pub struct Error {
    message: String,
    cause: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            cause: None,
        }
    }

    pub fn with_cause(
        message: impl Into<String>,
        cause: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self {
            message: message.into(),
            cause: Some(Box::new(cause)),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.cause {
            Some(cause) => write!(f, "{}: {}", self.message, cause),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause.as_ref().map(|c| c.as_ref() as _)
    }
}

impl From<json::ParseError> for Error {
    fn from(value: json::ParseError) -> Self {
        Error::new(value.0)
    }
}

// ---------------------------------------------------------------------------
// Process management
// ---------------------------------------------------------------------------

/// What a media tool wrote. `stderr` is only carried when the caller asked to
/// capture it, matching Go's `exec.Cmd.Stderr` being left nil otherwise.
#[derive(Clone, Debug, Default)]
pub struct Capture {
    pub stdout: String,
    pub stderr: String,
}

/// Runs ffmpeg with a hard deadline. The process is killed when the deadline
/// passes (or the caller's context is cancelled) and its stderr is folded into
/// the error, so a failed encode says why.
pub fn run_ffmpeg(
    ctx: &Context,
    bin: &str,
    timeout: Duration,
    args: &[String],
) -> Result<(), Error> {
    run_capture(ctx, bin, timeout, args, false).map(|_| ())
}

/// Runs a media tool and captures its output. Stderr is only returned when
/// `capture_stderr` is set, which is what the ffprobe wrapper and the loudnorm
/// measurement pass need (both report on stderr).
///
/// The child is spawned with piped stdio, its pipes are drained on reader
/// threads so it can never block on a full pipe, and a watchdog kills and reaps
/// it when the deadline passes.
pub fn run_capture(
    ctx: &Context,
    bin: &str,
    timeout: Duration,
    args: &[String],
    capture_stderr: bool,
) -> Result<Capture, Error> {
    resolve_binary(bin)?;

    // Go's context.WithTimeout: the tighter of the caller's context and this
    // call's own budget is the deadline the child runs under.
    let own_deadline = Instant::now() + timeout;
    let deadline = match ctx.deadline() {
        Some(ctx_deadline) if ctx_deadline < own_deadline => ctx_deadline,
        _ => own_deadline,
    };

    let mut command = Command::new(bin);
    command.args(args);
    command.stdin(Stdio::null());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());

    let mut child = command
        .spawn()
        .map_err(|err| Error::new(format!("{} failed: {}", bin, err)))?;

    // The reader threads own the pipes: as long as something drains them the
    // child cannot deadlock against a full buffer, whichever way it ends.
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();
    let (stdout_tx, stdout_rx) = mpsc::channel::<String>();
    let (stderr_tx, stderr_rx) = mpsc::channel::<String>();
    spawn_reader(stdout_pipe, stdout_tx);
    spawn_reader(stderr_pipe, stderr_tx);

    let mut killed = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_rx.recv_timeout(WAIT_DELAY);
                let _ = stderr_rx.recv_timeout(WAIT_DELAY);
                return Err(Error::new(format!("{} failed: {}", bin, err)));
            }
        }
        if ctx.done() || Instant::now() >= deadline {
            killed = true;
            let _ = child.kill();
            break child.wait().ok();
        }
        thread::sleep(POLL_INTERVAL);
    };

    // Once the child is reaped the pipes hit EOF; the bounded wait is the
    // std-only form of Go's WaitDelay.
    let stdout = recv_drained(stdout_rx);
    let stderr = recv_drained(stderr_rx);

    if killed {
        let reason = if ctx.done() {
            format!("{} cancelled: the context is done", bin)
        } else {
            format!(
                "{} timed out after {} and was killed: {}",
                bin,
                format_duration(timeout),
                status.map_or_else(|| "signal: killed".to_string(), status_detail)
            )
        };
        return Err(Error::new(reason));
    }

    let status = match status {
        Some(status) => status,
        None => {
            return Err(Error::new(format!(
                "{} failed: the process was not reaped",
                bin
            )));
        }
    };
    if !status.success() {
        let mut message = format!("{} failed: {}", bin, status_detail(status));
        if capture_stderr && let Some(line) = last_line(&stderr) {
            message.push_str(": ");
            message.push_str(&line);
        }
        return Err(Error::new(message));
    }

    Ok(Capture {
        stdout,
        stderr: if capture_stderr {
            stderr
        } else {
            String::new()
        },
    })
}

/// Hands a pipe to a thread that drains it to a string. A closed or absent pipe
/// reports an empty string immediately. Bytes that are not valid UTF-8 are read
/// lossily rather than dropped: losing them would lose the reason a run failed.
fn spawn_reader<R: Read + Send + 'static>(pipe: Option<R>, tx: mpsc::Sender<String>) {
    match pipe {
        Some(mut pipe) => {
            thread::spawn(move || {
                let mut bytes = Vec::new();
                let _ = pipe.read_to_end(&mut bytes);
                let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
            });
        }
        None => {
            let _ = tx.send(String::new());
        }
    }
}

/// Waits for a drained pipe, bounded by [`WAIT_DELAY`].
fn recv_drained(rx: mpsc::Receiver<String>) -> String {
    match rx.recv_timeout(WAIT_DELAY) {
        Ok(text) => text,
        Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => String::new(),
    }
}

/// Resolves a binary the way Go's `exec.LookPath` does: an explicit path must be
/// a file, a bare name must be an executable on `PATH`.
fn resolve_binary(bin: &str) -> Result<(), Error> {
    let missing = || {
        Error::new(format!(
            "{} not found: executable file not found in $PATH",
            bin
        ))
    };
    let has_separator = bin.contains('/') || bin.contains('\\');

    if has_separator {
        return if Path::new(bin).is_file() {
            Ok(())
        } else {
            Err(Error::new(format!(
                "{} not found: {} is not a file",
                bin, bin
            )))
        };
    }

    let paths = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&paths) {
        // An empty PATH entry means the current directory, as in Go.
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".").to_path_buf()
        } else {
            dir
        };
        let candidate = dir.join(bin);
        if candidate.is_file() && is_executable(&candidate) {
            return Ok(());
        }
    }
    Err(missing())
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o555 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        true
    }
}

/// Renders an exit status the way Go's `exec.ExitError` does.
fn status_detail(status: ExitStatus) -> String {
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return format!("signal: {}", signal);
    }
    match status.code() {
        Some(code) => format!("exit status {}", code),
        None => "the process ended without a status".to_string(),
    }
}

/// Reduces multi-line tool output to the line that carries the reason.
fn last_line(message: &str) -> Option<String> {
    message
        .lines()
        .map(str::trim)
        .rev()
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

/// Renders a duration the way Go's `time.Duration.String` does, so the timeout
/// in an error message reads the same on both sides of the port: "250ms",
/// "10s", "1m0s", "30m0s".
fn format_duration(value: Duration) -> String {
    let nanos = value.as_nanos();
    if nanos == 0 {
        return "0s".to_string();
    }

    let mut out = String::new();
    if nanos < 1_000_000_000 {
        // Smaller than a second: nanoseconds, microseconds or milliseconds.
        let (unit, prec) = if nanos < 1_000 {
            ('n', 0u32)
        } else if nanos < 1_000_000 {
            ('µ', 3)
        } else {
            ('m', 6)
        };
        let scale = 10u128.pow(prec);
        out.push_str(&(nanos / scale).to_string());
        out.push_str(&fmt_frac(nanos, prec));
        match unit {
            'n' => out.push_str("ns"),
            'µ' => out.push_str("µs"),
            _ => out.push_str("ms"),
        }
        return out;
    }

    // A second or more: [Hh][Mm]S.ffffffs, assembled from the seconds up.
    let whole_secs = (nanos / 1_000_000_000) as u64;
    out.push_str(&fmt_frac(nanos, 9));
    out.push_str(&(whole_secs % 60).to_string());
    out.push('s');
    let minutes = whole_secs / 60;
    if minutes > 0 {
        let mut prefix = format!("{}m", minutes % 60);
        let hours = minutes / 60;
        if hours > 0 {
            prefix = format!("{}h{}", hours, prefix);
        }
        out = format!("{}{}", prefix, out);
    }
    out
}

/// Renders the fractional digits of a nanosecond count, the way Go's
/// `fmtFrac` does: trailing zeros are dropped and an all-zero fraction leaves
/// no decimal point at all.
fn fmt_frac(nanos: u128, prec: u32) -> String {
    if prec == 0 {
        return String::new();
    }
    let scale = 10u128.pow(prec);
    let digits = nanos % scale;
    if digits == 0 {
        return String::new();
    }
    let mut text = format!("{:0width$}", digits, width = prec as usize);
    while text.ends_with('0') {
        text.pop();
    }
    format!(".{}", text)
}

// ---------------------------------------------------------------------------
// Probing
// ---------------------------------------------------------------------------

/// `ClipProber` reports the properties the assembler needs from a source clip.
/// It is a field of the assembler so callers (and tests) can supply known
/// values without a media file on disk.
pub type ClipProberFn = fn(&Context, &str) -> Result<ClipInfo, Error>;

/// What the assembler needs to know about a source clip before it can build a
/// filter graph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClipInfo {
    /// The frame rate reported by the container.
    pub fps: f64,
    /// True when the clip carries at least one audio stream.
    pub has_audio: bool,
}

/// The default [`ClipProberFn`]: reads the rate and audio presence with
/// ffprobe.
pub fn probe_clip_with_ffprobe(ctx: &Context, path: &str) -> Result<ClipInfo, Error> {
    let args = vec![
        "-v".to_string(),
        "quiet".to_string(),
        "-print_format".to_string(),
        "json".to_string(),
        "-show_streams".to_string(),
        path.to_string(),
    ];

    let capture = run_capture(ctx, "ffprobe", FFPROBE_TIMEOUT, &args, false)?;
    probe_document(&capture.stdout, path)
}

/// Reads the frame rate and audio presence out of an ffprobe JSON document.
/// An unreadable rate stays zero: the caller decides the fallback, exactly as
/// Go's `probeClipWithFFprobe` leaves `info.FPS` at zero for `targetFrameRate`
/// to replace.
pub fn probe_document(document: &str, path: &str) -> Result<ClipInfo, Error> {
    let parsed: Json = json::parse(document.as_bytes())
        .map_err(|err| Error::new(format!("cannot read ffprobe output for {}: {}", path, err)))?;
    let mut info = ClipInfo::default();
    let Some(Json::Array(streams)) = parsed.get("streams") else {
        return Ok(info);
    };

    for stream in streams {
        match stream.get("codec_type").and_then(Json::as_str) {
            Some("video") => {
                if info.fps == 0.0 {
                    info.fps = stream
                        .get("r_frame_rate")
                        .and_then(|value| parse_frame_rate(value.as_str().unwrap_or("")).ok())
                        .unwrap_or(0.0);
                }
                if info.fps == 0.0 {
                    info.fps = stream
                        .get("avg_frame_rate")
                        .and_then(|value| parse_frame_rate(value.as_str().unwrap_or("")).ok())
                        .unwrap_or(0.0);
                }
            }
            Some("audio") => info.has_audio = true,
            _ => {}
        }
    }
    Ok(info)
}

/// Reads a rational frame rate ("30/1", "30000/1001") the way ffprobe writes
/// it. "0/0" (a still or an unknown rate) is an error so callers fall back to
/// [`DEFAULT_FRAME_RATE`].
pub fn parse_frame_rate(value: &str) -> Result<f64, Error> {
    let value = value.trim();
    if value.is_empty() {
        return Err(Error::new("empty frame rate"));
    }

    if !value.contains('/') {
        return value
            .parse::<f64>()
            .map_err(|_| Error::new(format!("invalid frame rate {:?}", value)));
    }

    let mut parts = value.splitn(2, '/');
    let num = parts
        .next()
        .and_then(|part| part.trim().parse::<f64>().ok())
        .ok_or_else(|| Error::new(format!("invalid frame rate {:?}", value)))?;
    let den = parts
        .next()
        .and_then(|part| part.trim().parse::<f64>().ok())
        .ok_or_else(|| Error::new(format!("invalid frame rate {:?}", value)))?;
    if den == 0.0 {
        return Err(Error::new(format!(
            "invalid frame rate {:?}: zero denominator",
            value
        )));
    }
    Ok(num / den)
}

/// Renders a frame rate for a filter argument.
pub fn format_rate(fps: f64) -> String {
    format!("{:.6}", fps)
}

/// Renders a trim point for a filter argument.
pub fn format_seconds(sec: f64) -> String {
    format!("{:.6}", sec)
}

/// True when the media tools are on this machine. The tests that need a real
/// encode guard on this and say so when they skip, rather than pretending to
/// have run.
pub fn ffmpeg_available() -> bool {
    resolve_binary("ffmpeg").is_ok() && resolve_binary("ffprobe").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_frame_rate_reads_integers_and_rationals() {
        assert_eq!(parse_frame_rate("30").unwrap(), 30.0);
        assert_eq!(parse_frame_rate("24").unwrap(), 24.0);
        assert!((parse_frame_rate("30/1").unwrap() - 30.0).abs() < 1e-9);
        assert!((parse_frame_rate("30000/1001").unwrap() - 29.97).abs() < 0.01);
    }

    #[test]
    fn parse_frame_rate_rejects_what_ffprobe_cannot_mean() {
        assert!(parse_frame_rate("").is_err());
        assert!(parse_frame_rate("0/0").is_err());
        assert!(parse_frame_rate("1/0").is_err());
        assert!(parse_frame_rate("nope").is_err());
    }

    #[test]
    fn filter_arguments_render_six_decimals() {
        assert_eq!(format_rate(30.0), "30.000000");
        assert_eq!(format_rate(29.97), "29.970000");
        assert_eq!(format_seconds(5.5), "5.500000");
        assert_eq!(format_seconds(0.0), "0.000000");
    }

    #[test]
    fn durations_render_the_way_go_prints_them() {
        assert_eq!(format_duration(Duration::from_secs(0)), "0s");
        assert_eq!(format_duration(Duration::from_millis(250)), "250ms");
        assert_eq!(format_duration(Duration::from_micros(1500)), "1.5ms");
        assert_eq!(format_duration(Duration::from_nanos(500)), "500ns");
        assert_eq!(format_duration(Duration::from_secs(10)), "10s");
        assert_eq!(format_duration(Duration::from_secs(61)), "1m1s");
        assert_eq!(format_duration(Duration::from_secs(90)), "1m30s");
        assert_eq!(format_duration(Duration::from_secs(60)), "1m0s");
        assert_eq!(format_duration(Duration::from_secs(30 * 60)), "30m0s");
        assert_eq!(format_duration(Duration::from_secs(15 * 60)), "15m0s");
        assert_eq!(format_duration(Duration::from_secs(3661)), "1h1m1s");
    }

    #[test]
    fn probe_document_reads_rate_and_audio() {
        let document = r#"{"streams":[
            {"codec_type":"video","r_frame_rate":"25/1","avg_frame_rate":"25/1"},
            {"codec_type":"audio","channels":2,"sample_rate":48000}
        ]}"#;
        let info = probe_document(document, "clip.mp4").expect("a valid document parses");
        assert_eq!(
            info,
            ClipInfo {
                fps: 25.0,
                has_audio: true
            }
        );
    }

    #[test]
    fn probe_document_leaves_an_unknown_rate_at_zero() {
        // "0/0" is what a still reports: the caller picks the fallback, so the
        // prober must not invent 30 fps here.
        let document =
            r#"{"streams":[{"codec_type":"video","r_frame_rate":"0/0","avg_frame_rate":"0/0"}]}"#;
        let info = probe_document(document, "still.png").expect("a valid document parses");
        assert_eq!(info.fps, 0.0);
        assert!(!info.has_audio);
    }

    #[test]
    fn probe_document_reports_a_video_only_clip() {
        let document = r#"{"streams":[{"codec_type":"video","r_frame_rate":"24/1"}]}"#;
        let info = probe_document(document, "clip.mp4").expect("a valid document parses");
        assert_eq!(info.fps, 24.0);
        assert!(!info.has_audio);
    }

    #[test]
    fn probe_document_rejects_a_document_that_is_not_json() {
        assert!(probe_document("not json at all", "clip.mp4").is_err());
    }

    #[test]
    fn a_missing_binary_is_reported_before_it_is_spawned() {
        let ctx = Context::background();
        let err = run_capture(
            &ctx,
            "omega-no-such-binary",
            Duration::from_secs(1),
            &["--version".to_string()],
            false,
        )
        .expect_err("an unknown binary fails");
        assert!(
            err.to_string().contains("not found"),
            "the error should say the binary is missing: {}",
            err
        );
    }

    /// How long the sleeping child stays alive: far longer than any deadline
    /// these tests use.
    const SLEEP_SECONDS: u64 = 30;

    /// The name of the single test the sleeping child is filtered to: the full
    /// path `--exact` matches against.
    const SLEEP_TEST: &str = "ffprobe::tests::sleeps_until_killed";

    /// The argv that re-executes this test binary on one test that sleeps, so
    /// the deadline assertion needs nothing from the machine beyond the
    /// toolchain: no `/bin/sleep`, no ffmpeg.
    fn sleeping_child_args() -> Vec<String> {
        vec![
            "--exact".to_string(),
            SLEEP_TEST.to_string(),
            "--nocapture".to_string(),
        ]
    }

    /// The path of this test binary, or `None` when it cannot be determined.
    fn sleeping_child_binary() -> Option<std::path::PathBuf> {
        match std::env::current_exe() {
            Ok(path) if path.is_file() => Some(path),
            _ => None,
        }
    }

    /// The single test the sleeping child runs. It sleeps only when it was
    /// re-executed with the marker arguments [`sleeping_child_args`] passes, so
    /// a normal `cargo test` run never waits on it.
    #[test]
    fn sleeps_until_killed() {
        let args: Vec<String> = std::env::args().collect();
        let sleeper = args.iter().any(|arg| arg == "--exact")
            && args.iter().any(|arg| arg == SLEEP_TEST)
            && args.iter().any(|arg| arg == "--nocapture");
        if sleeper {
            thread::sleep(Duration::from_secs(SLEEP_SECONDS));
        }
    }

    #[test]
    fn a_process_that_outlives_the_deadline_is_killed_and_the_error_says_so() {
        let Some(binary) = sleeping_child_binary() else {
            eprintln!("skipping: the test binary path is unknown");
            return;
        };

        let started = Instant::now();
        let ctx = Context::background();
        let deadline = Duration::from_millis(400);
        let result = run_capture(
            &ctx,
            binary.to_string_lossy().as_ref(),
            deadline,
            &sleeping_child_args(),
            true,
        );

        let err = result.expect_err("a child that sleeps 30 seconds cannot finish in 400ms");
        let message = err.to_string();
        assert!(
            message.contains("timed out") && message.contains("killed"),
            "the error should report the kill: {}",
            message
        );
        assert!(
            message.contains("400ms"),
            "the error should name the deadline that passed: {}",
            message
        );
        assert!(
            started.elapsed() < WAIT_DELAY,
            "the child was killed rather than waited out: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_context_that_is_already_done_cancels_the_run() {
        let Some(binary) = sleeping_child_binary() else {
            eprintln!("skipping: the test binary path is unknown");
            return;
        };
        let (ctx, guard) = Context::with_timeout(Duration::from_millis(50));
        drop(guard);
        assert!(ctx.done());

        let started = Instant::now();
        let err = run_capture(
            &ctx,
            binary.to_string_lossy().as_ref(),
            Duration::from_secs(600),
            &sleeping_child_args(),
            false,
        )
        .expect_err("a done context does not wait for the child");
        assert!(
            err.to_string().contains("cancelled"),
            "the error should say the context is done: {}",
            err
        );
        assert!(
            started.elapsed() < WAIT_DELAY,
            "the child was killed rather than waited out: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn the_callers_deadline_beats_the_call_budget() {
        let Some(binary) = sleeping_child_binary() else {
            eprintln!("skipping: the test binary path is unknown");
            return;
        };
        // A caller that brings its own deadline does not wait for the call's
        // own budget: Go's context.WithTimeout keeps the earlier of the two and
        // reports the caller's deadline as a cancellation.
        let (ctx, _guard) = Context::with_timeout(Duration::from_millis(150));

        let started = Instant::now();
        let err = run_capture(
            &ctx,
            binary.to_string_lossy().as_ref(),
            Duration::from_secs(600),
            &sleeping_child_args(),
            false,
        )
        .expect_err("the caller's deadline ends the run");
        assert!(
            err.to_string().contains("cancelled"),
            "the error should report the caller's deadline: {}",
            err
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the run should have ended at the caller's deadline, not the call budget: {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn run_capture_returns_a_captured_stdout() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let ctx = Context::background();
        let capture = run_capture(
            &ctx,
            "ffprobe",
            FFPROBE_TIMEOUT,
            &["-version".to_string()],
            false,
        )
        .expect("ffprobe -version runs");
        assert!(
            capture.stdout.contains("ffprobe"),
            "ffprobe reports its own name: {}",
            capture.stdout.lines().next().unwrap_or("")
        );
    }

    #[test]
    fn run_capture_folds_stderr_into_the_error_when_a_tool_fails() {
        if !ffmpeg_available() {
            eprintln!("skipping: ffmpeg is not installed on this machine");
            return;
        }
        let ctx = Context::background();
        let args = vec![
            "-i".to_string(),
            "/nonexistent-media-file.mp4".to_string(),
            "-f".to_string(),
            "null".to_string(),
            "-".to_string(),
        ];
        let err = run_capture(&ctx, "ffmpeg", FFMPEG_TIMEOUT, &args, true)
            .expect_err("a missing input fails the run");
        let message = err.to_string();
        assert!(message.starts_with("ffmpeg failed:"), "{}", message);
        assert!(
            message.contains("No such file") || message.contains("no such file"),
            "the reason ffmpeg gave should be in the error: {}",
            message
        );
    }
}
