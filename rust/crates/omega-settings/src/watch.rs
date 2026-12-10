//! Watches the settings file for changes and hands the daemon a fresh
//! `Settings` value when it changes.
//!
//! Ported from `omega/internal/settings/watch.go` (`Watcher`, `NewWatcher`,
//! `Watcher.Run`).
//!
//! Invalid edits never take the running configuration down: the error is
//! logged and the previous settings stay in effect until the file is fixed.
//!
//! The Go file uses `log/slog` and `context.Context`; a pure-std Rust port
//! uses a callback that takes a level and a key/value list, and a
//! cancellation handle whose `stop()` the caller uses instead of cancelling
//! a context.

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration as StdDuration;

use crate::load::load;
use crate::settings::Settings;

/// A log record, the way `slog.Logger.Warn` receives one.
pub type LogRecord<'a> = (&'a str, &'a [(&'a str, String)]);

/// A sink for the watcher's log lines.
pub trait WatcherLogger: Send + Sync + 'static {
    /// Logs an informational line.
    fn info(&self, record: LogRecord<'_>);
    /// Logs a warning line.
    fn warn(&self, record: LogRecord<'_>);
}

/// A logger that discards everything, the analogue of Go's
/// `slog.New(slog.NewTextHandler(io.Discard, nil))` test helper.
#[derive(Clone, Copy, Debug, Default)]
pub struct DiscardLogger;

impl WatcherLogger for DiscardLogger {
    fn info(&self, _record: LogRecord<'_>) {}
    fn warn(&self, _record: LogRecord<'_>) {}
}

/// The handle a caller uses to stop a running [`Watcher`].
#[derive(Clone, Debug, Default)]
pub struct StopHandle(Arc<AtomicBool>);

impl StopHandle {
    /// Creates a handle that is not stopped.
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    /// Signals the watcher to stop.
    pub fn stop(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// Reports whether a stop has been requested.
    pub fn is_stopped(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Polls the settings file and hands the daemon a fresh `Settings` value when
/// it changes.
///
/// Ported from `omega/internal/settings/watch.go` (`Watcher`).
pub struct Watcher {
    path: String,
    interval: StdDuration,
    lookup: Box<dyn Fn(&str) -> String + Send + Sync + 'static>,
    logger: Arc<dyn WatcherLogger>,
}

impl Watcher {
    /// Creates a watcher that polls `path` every `interval`.
    ///
    /// Ported from `omega/internal/settings/watch.go` (`NewWatcher`).
    pub fn new(
        path: &str,
        interval: StdDuration,
        lookup: Box<dyn Fn(&str) -> String + Send + Sync + 'static>,
        logger: Arc<dyn WatcherLogger>,
    ) -> Self {
        Self {
            path: path.to_string(),
            interval,
            lookup,
            logger,
        }
    }

    /// Polls until the stop handle is signalled. `on_change` is called once
    /// for every detected change (never for the initial state).
    ///
    /// Ported from `omega/internal/settings/watch.go` (`Watcher.Run`).
    pub fn run(&self, stop: &StopHandle, mut on_change: impl FnMut(Settings)) {
        if self.interval.is_zero() {
            return;
        }
        let mut last_mod: Option<std::time::SystemTime> = None;
        let mut last_size: Option<u64> = None;
        let mut seen = false;
        if let Ok(info) = fs::metadata(&self.path) {
            last_mod = info.modified().ok();
            last_size = Some(info.len());
            seen = true;
        }
        while !stop.is_stopped() {
            thread::sleep(self.interval);
            let info = match fs::metadata(&self.path) {
                Ok(info) => info,
                // File temporarily missing: keep the running settings.
                Err(_) => continue,
            };
            let modified = info.modified().ok();
            let size = info.len();
            if seen && modified == last_mod && size == last_size.unwrap_or(0) {
                continue;
            }
            last_mod = modified;
            last_size = Some(size);
            seen = true;
            match load(&self.path, self.lookup.as_ref()) {
                Ok(loaded) => {
                    let interval = loaded.auto_services.interval.to_string();
                    self.logger.info((
                        "settings reloaded",
                        &[
                            ("path", self.path.clone()),
                            ("interval", interval),
                            ("probing", loaded.auto_services.probing_enabled.to_string()),
                            ("media_fix", loaded.media_fix.enabled.to_string()),
                        ],
                    ));
                    on_change(loaded);
                }
                Err(error) => self.logger.warn((
                    "settings reload rejected; keeping the running configuration",
                    &[("path", self.path.clone()), ("error", error)],
                )),
            }
        }
    }

    /// Spawns the polling loop on its own thread and returns the handle that
    /// stops it.
    pub fn spawn(
        self: Arc<Self>,
        mut on_change: Box<dyn FnMut(Settings) + Send + 'static>,
    ) -> StopHandle {
        let stop = StopHandle::new();
        let handle = stop.clone();
        thread::spawn(move || {
            self.run(&handle, &mut on_change);
        });
        stop
    }
}

/// A logger that records the lines it was given, for tests.
#[derive(Clone, Default)]
pub struct RecordingLogger {
    lines: Arc<std::sync::Mutex<Vec<String>>>,
}

impl RecordingLogger {
    /// Creates an empty recorder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns every line recorded so far, joined with newlines.
    pub fn lines(&self) -> Vec<String> {
        self.lines
            .lock()
            .map(|lines| lines.clone())
            .unwrap_or_default()
    }
}

impl WatcherLogger for RecordingLogger {
    fn info(&self, record: LogRecord<'_>) {
        self.lines
            .lock()
            .unwrap()
            .push(format!("{} {}", record.0, render(record.1)));
    }

    fn warn(&self, record: LogRecord<'_>) {
        self.lines
            .lock()
            .unwrap()
            .push(format!("{} {}", record.0, render(record.1)));
    }
}

fn render(pairs: &[(&str, String)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", key, value))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duration::Duration;
    use std::sync::mpsc;

    // A per-test directory: the pid is the same for every test in one binary
    // run, and two tests watching the same file will see each other's edits -
    // which is exactly the "a valid edit reached the wrong watcher" failure.
    fn temp_dir() -> std::path::PathBuf {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "omega-settings-watch-{}-{}",
            std::process::id(),
            unique
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        dir
    }

    /// A lookup that answers HOME for the temp dir and nothing else.
    fn lookup(home: &str) -> impl Fn(&str) -> String + Send + Sync + 'static {
        let home = home.to_string();
        move |key: &str| {
            if key == "HOME" {
                home.clone()
            } else {
                String::new()
            }
        }
    }

    #[test]
    fn watcher_reloads_on_change() {
        let dir = temp_dir();
        let home = dir.join("home");
        fs::create_dir_all(&home).expect("create home");
        let path = dir.join("settings.json");
        fs::write(&path, br#"{"autoservices":{"interval":"5m"}}"#).expect("write seed");
        let watcher = Arc::new(Watcher::new(
            path.to_str().expect("path"),
            StdDuration::from_millis(20),
            Box::new(lookup(home.to_str().expect("home"))),
            Arc::new(DiscardLogger),
        ));
        let (sender, receiver) = mpsc::channel::<Duration>();
        let stop = watcher.spawn(Box::new(move |settings: Settings| {
            let _ = sender.send(settings.auto_services.interval);
        }));
        // Let the watcher seed its state before the edit.
        thread::sleep(StdDuration::from_millis(60));
        fs::write(&path, br#"{"autoservices":{"interval":"7m"}}"#).expect("write edit");
        let got = receiver
            .recv_timeout(StdDuration::from_secs(2))
            .expect("watcher did not report the change");
        assert_eq!(got, Duration(7 * 60 * 1_000_000_000));
        stop.stop();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_load_probe() {
        let dir = temp_dir();
        let path = dir.join("settings.json");
        fs::write(&path, br#"{"autoservices":{"interval":"nonsense"}}"#).expect("write");
        let result = load(path.to_str().unwrap(), &|_| String::new());
        assert!(
            result.is_err(),
            "an invalid interval must fail the load: {:?}",
            result.as_ref().map(|s| s.auto_services.interval)
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn watcher_keeps_running_settings_on_invalid_edit() {
        let dir = temp_dir();
        let home = dir.join("home");
        fs::create_dir_all(&home).expect("create home");
        let path = dir.join("settings.json");
        fs::write(&path, br#"{"autoservices":{"interval":"5m"}}"#).expect("write seed");
        let logger = Arc::new(RecordingLogger::new());
        let watcher = Arc::new(Watcher::new(
            path.to_str().expect("path"),
            StdDuration::from_millis(20),
            Box::new(lookup(home.to_str().expect("home"))),
            logger.clone(),
        ));
        let (sender, receiver) = mpsc::channel::<()>();
        let stop = watcher.spawn(Box::new(move |_: Settings| {
            let _ = sender.send(());
        }));
        thread::sleep(StdDuration::from_millis(60));
        fs::write(&path, br#"{"autoservices":{"interval":"nonsense"}}"#).expect("write edit");
        // The invalid edit must not reach the caller.
        assert!(
            receiver
                .recv_timeout(StdDuration::from_millis(300))
                .is_err()
        );
        stop.stop();
        let lines = logger.lines().join("\n");
        assert!(lines.contains("settings reload rejected"), "{lines}");
        let _ = fs::remove_dir_all(&dir);
    }
}
