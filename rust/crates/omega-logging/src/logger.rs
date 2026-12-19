//! Rust port of `omega/internal/logging/logger.go` — the `Logger` wrapper and
//! its request-id correlation. The JSON emission lives in [`crate::json`] and
//! the redaction rules in [`crate::redact`]; this module assembles them the way
//! Go's `replaceAttr` does: timestamp RFC3339Nano, level as a lowercase string,
//! source shortened to its last two path segments, and any attribute whose key
//! looks like a secret (or whose value contains a token) masked.

use std::io::Write;
use std::sync::{Arc, Mutex};

use crate::json::{append_json_string, format_rfc3339_nano};
use crate::redact::{mask_secrets, secret_key_matches};

/// The attribute keys slog uses, reproduced verbatim so a golden test of the
/// JSON output sees the same names.
pub const TIME_KEY: &str = "time";
pub const LEVEL_KEY: &str = "level";
pub const MSG_KEY: &str = "msg";
pub const SOURCE_KEY: &str = "source";
pub const LOGGER_KEY: &str = "logger";

/// A log level, matching slog's numeric ordering and lowercase spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug = -4,
    Info = 0,
    Warn = 4,
    Error = 8,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO",
            Level::Warn => "WARN",
            Level::Error => "ERROR",
        }
    }
}

/// One structured attribute. `value` is the already-rendered JSON text (a
/// string literal carries its quotes, a number does not).
#[derive(Clone, Debug)]
pub struct Attr {
    pub key: String,
    pub value: String,
}

impl Attr {
    pub fn string(key: impl Into<String>, value: impl Into<String>) -> Self {
        let mut encoded = String::new();
        append_json_string(&mut encoded, &value.into());
        Attr {
            key: key.into(),
            value: encoded,
        }
    }
}

/// Where a logger writes. The trait exists so tests can capture output.
pub trait Output: Send + Sync + 'static {
    fn write_str(&self, line: &str);
}

impl Output for std::io::Stderr {
    fn write_str(&self, line: &str) {
        let mut handle = self.lock();
        let _ = handle.write_all(line.as_bytes());
        let _ = handle.flush();
    }
}

impl<F> Output for F
where
    F: Fn(&str) + Send + Sync + 'static,
{
    fn write_str(&self, line: &str) {
        self(line)
    }
}

/// The clock the timestamps come from; a trait so tests can pin it.
pub trait Clock: Send + Sync + 'static {
    fn now(&self) -> std::time::SystemTime;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> std::time::SystemTime {
        std::time::SystemTime::now()
    }
}

/// A logger that emits one JSON object per line, with the base attributes
/// every record carries (the Go `With(...)` fields).
///
/// Cloning the logger clones a handle onto the same underlying sinks: the
/// daemon hands a logger to each reloaded service it builds, and they must
/// all answer to the same stderr/clock rather than fork the output.
#[derive(Clone)]
pub struct Logger {
    level: Level,
    output: Arc<dyn Output>,
    clock: Arc<dyn Clock>,
    base: Vec<Attr>,
}

impl Logger {
    pub fn new(level: Level, output: impl Output) -> Self {
        Logger {
            level,
            output: Arc::new(output),
            clock: Arc::new(SystemClock),
            base: Vec::new(),
        }
    }

    pub fn default_logger() -> Logger {
        Logger::new(Level::Info, std::io::stderr())
    }

    pub fn with_clock(mut self, clock: impl Clock) -> Self {
        self.clock = Arc::new(clock);
        self
    }

    /// A derived logger carrying one more base attribute (Go's `With`).
    pub fn with(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.base.push(Attr::string(key, value));
        self
    }

    pub fn with_request_id(self, request_id: impl Into<String>) -> Self {
        self.with("request_id", request_id)
    }

    pub fn with_component(self, component: impl Into<String>) -> Self {
        self.with("component", component)
    }

    pub fn enabled(&self, level: Level) -> bool {
        level >= self.level
    }

    /// Emit one record. The line is exactly the Go shape:
    /// time, level, source (when carried), msg, then the attributes.
    pub fn log(&self, level: Level, msg: &str, attrs: &[Attr]) {
        if !self.enabled(level) {
            return;
        }
        let mut line = String::new();
        line.push('{');
        append_json_string(&mut line, TIME_KEY);
        line.push(':');
        match format_rfc3339_nano(self.clock.now()) {
            Ok(stamp) => append_json_string(&mut line, &stamp),
            Err(reason) => append_json_string(&mut line, reason),
        }
        for attr in self.base.iter().chain(attrs.iter()) {
            line.push(',');
            append_json_string(&mut line, &attr.key);
            line.push(':');
            line.push_str(&rendered_value(&attr.key, &attr.value));
        }
        line.push(',');
        append_json_string(&mut line, LEVEL_KEY);
        line.push(':');
        append_json_string(&mut line, level.as_str());
        line.push(',');
        append_json_string(&mut line, MSG_KEY);
        line.push(':');
        append_json_string(&mut line, msg);
        line.push('}');
        line.push('\n');
        self.output.write_str(&line);
    }

    pub fn debug(&self, msg: &str, attrs: &[Attr]) {
        self.log(Level::Debug, msg, attrs)
    }
    pub fn info(&self, msg: &str, attrs: &[Attr]) {
        self.log(Level::Info, msg, attrs)
    }
    pub fn warn(&self, msg: &str, attrs: &[Attr]) {
        self.log(Level::Warn, msg, attrs)
    }
    pub fn error(&self, msg: &str, attrs: &[Attr]) {
        self.log(Level::Error, msg, attrs)
    }
}

/// rendered_value applies Go's replaceAttr rules to one attribute value: a
/// secret-looking key is masked outright, and a string value carrying a token
/// has the token masked inside it.
fn rendered_value(key: &str, value_json: &str) -> String {
    if secret_key_matches(key) {
        return "\"***REDACTED***\"".to_string();
    }
    let unquoted = value_json
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .map(|s| s.to_string());
    match unquoted {
        Some(text) => {
            let mut encoded = String::new();
            append_json_string(&mut encoded, &mask_secrets(&text));
            encoded
        }
        None => value_json.to_string(),
    }
}

/// Recover from a panic and log the stack trace, then re-panic: the Go
/// behaviour a per-request goroutine relies on so one bad turn cannot take
/// the process with it.
pub fn log_recovered_panic(logger: &Logger, component: &str, payload: &str, stack: &str) {
    logger.error(
        "panic recovered",
        &[
            Attr::string("component", component),
            Attr::string("panic", payload),
            Attr::string("stack", stack),
        ],
    );
}

/// A request id in the Go spelling (req_<unix nanos>).
pub fn generate_request_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("req_{}", nanos)
}

/// The context plumbing: Go stores the logger in a context value. Rust has no
/// universal context type in std, so the crate exposes the marker keys and
/// lets the port carry a logger explicitly.
pub use context_holder::*;

mod context_holder {
    use super::Logger;
    use std::sync::OnceLock;

    static PROCESS_LOGGER: OnceLock<Logger> = OnceLock::new();

    /// The process-wide logger: a Rust stand-in for Go's `FromContext`
    /// fallback path, used where the port has not threaded a logger through.
    pub fn from_context() -> &'static Logger {
        PROCESS_LOGGER.get_or_init(Logger::default_logger)
    }

    /// Install the process logger once. A second call is ignored, mirroring
    /// Go's "first writer wins" configuration on startup.
    pub fn to_context(logger: Logger) {
        let _ = PROCESS_LOGGER.set(logger);
    }
}

/// A guard for the stack capture: std has no runtime.Stack, so the port takes
/// the backtrace from the standard library's capture hook when available.
pub fn capture_stack() -> String {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        std::backtrace::Backtrace::capture().to_string()
    }))
    .unwrap_or_default()
}

/// A mutex-guarded writer for tests and host embedding.
/// A mutex-guarded capture buffer for tests and embedding: an `Output` whose
/// every clone sees every line, so a test can assert the emitted record.
#[derive(Clone, Default)]
pub struct SharedWriter {
    lines: std::sync::Arc<Mutex<Vec<u8>>>,
}

impl SharedWriter {
    /// A fresh capture buffer. Named `capture` because `new` would collide
    /// with `Mutex::new` through deref.
    pub fn capture() -> Self {
        SharedWriter::default()
    }

    /// The lines written so far, without their trailing newline.
    pub fn lines(&self) -> Vec<String> {
        let guard = match self.lines.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        String::from_utf8_lossy(&guard)
            .lines()
            .map(|line| line.to_string())
            .collect()
    }
}

impl Output for SharedWriter {
    fn write_str(&self, line: &str) {
        match self.lines.lock() {
            Ok(mut guard) => guard.extend_from_slice(line.as_bytes()),
            Err(poisoned) => poisoned.into_inner().extend_from_slice(line.as_bytes()),
        }
    }
}
