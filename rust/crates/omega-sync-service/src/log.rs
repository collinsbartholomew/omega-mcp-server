//! The service log: one line per event, appended to `~/.omega-sync-service.log`
//! and mirrored to stderr unless the operator asked for quiet.
//!
//! Every line names the role it came from, so the logs of the three nodes can be
//! read side by side without guessing which box said what.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// An append-only log bound to one file and one role label.
pub struct Logger {
    path: PathBuf,
    role: String,
    quiet: bool,
    /// Serialises appends so two threads in one process cannot interleave lines.
    sink: Mutex<()>,
}

impl Logger {
    pub fn new(path: PathBuf, role: impl Into<String>, quiet: bool) -> Self {
        Self { path, role: role.into(), quiet, sink: Mutex::new(()) }
    }

    /// A logger that writes nowhere, for tests and for `--dry-run` probes.
    pub fn silent() -> Self {
        Self { path: PathBuf::from("/dev/null"), role: String::new(), quiet: true, sink: Mutex::new(()) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// One timestamped line: `<iso8601> [<role>] <message>`.
    pub fn log(&self, message: &str) {
        let line = format!("{} [{}] {}\n", now_iso(), self.role, message);
        self.emit(&line);
    }

    /// A failure, with the cause named rather than swallowed (AGENTS.md rule 43).
    pub fn log_error(&self, what: &str, err: &impl std::fmt::Display) {
        self.log(&format!("ERROR {what}: {err}"));
    }

    fn emit(&self, line: &str) {
        let _guard = self.sink.lock();
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&self.path) {
            let _ = f.write_all(line.as_bytes());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o600));
            }
        }
        if !self.quiet {
            eprint!("{line}");
        }
    }
}

/// Current UTC time as `2026-12-21T08:46:24.143Z`, without pulling in a date
/// crate for one timestamp.
pub fn now_iso() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    let millis = d.subsec_millis();
    let (y, mo, da, h, mi, s) = civil_from_unix(secs);
    format!("{y:04}-{mo:02}-{da:02}T{h:02}:{mi:02}:{s:02}.{millis:03}Z")
}

/// Unix seconds to a civil date, computed directly (no timezone, always UTC).
fn civil_from_unix(secs: u64) -> (u64, u64, u64, u64, u64, u64) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // Howard Hinnant's civil_from_days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    // Each era is 400 years, so the year is the within-era year plus 400 eras.
    let y = (yoe as i64 + era * 400) as u64;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, h, mi, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timestamp_is_utc_and_well_formed() {
        let s = now_iso();
        assert_eq!(s.len(), 24, "got {s}");
        assert!(s.ends_with('Z'));
        assert_eq!(&s[4..5], "-");
        assert_eq!(&s[13..14], ":");
    }

    #[test]
    fn civil_conversion_matches_known_instants() {
        // 2026-12-21T00:00:00Z — the same instant the canonical DB's own
        // microsecond timestamps land on, so the two readings agree.
        assert_eq!(civil_from_unix(1_797_811_200), (2026, 12, 21, 0, 0, 0));
        assert_eq!(civil_from_unix(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(civil_from_unix(1_704_067_200), (2024, 1, 1, 0, 0, 0));
        // A leap day: the era/leap arithmetic is exactly where an off-by-one
        // century hides, so it gets its own assertion.
        assert_eq!(civil_from_unix(1_709_164_800), (2024, 2, 29, 0, 0, 0));
    }

    #[test]
    fn lines_land_in_the_file_with_their_role() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("log");
        let l = Logger::new(path.clone(), "M5", true);
        l.log("hello");
        l.log_error("sync", &"cause: the real reason");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[M5] hello"));
        assert!(text.contains("ERROR sync: cause: the real reason"));
        assert_eq!(text.lines().count(), 2);
    }
}
