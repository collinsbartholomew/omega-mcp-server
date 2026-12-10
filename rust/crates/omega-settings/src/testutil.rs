//! Shared helpers for the in-crate test suites.
//!
//! The port of `omega/internal/settings` keeps the Go tests' arrangement:
//! each module carries its own `#[cfg(test)]` module with the tests for that
//! concern, and the small helpers the Go suite shares between files
//! (`helpers_test.go`, `lookupFrom`, `t.TempDir()`) live here instead of
//! being duplicated per module.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

/// A lookup that answers from a fixed table and nothing else, the analogue
/// of Go's `lookupFrom` in `settings_test.go`.
pub(crate) fn lookup_from(pairs: &[(&str, &str)]) -> impl Fn(&str) -> String + use<> + 'static {
    let owned: Vec<(String, String)> = pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    move |key: &str| {
        owned
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    }
}

/// A unique temporary directory for one test, the analogue of `t.TempDir()`.
/// The caller removes it when it is done (the tests here do, the same way
/// the watcher tests do).
pub(crate) fn temp_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "omega-settings-{}-{}-{tag}",
        std::process::id(),
        unique
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}
