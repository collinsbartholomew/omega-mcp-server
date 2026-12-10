//! The last-cycle status file, ported from `internal/autosvc/status.go`.
//!
//! The daemon writes one JSON document after every cycle so `status` (and an
//! operator who never reads the logs) can see what the last probe found: each
//! provider's totals, what was applied, why anything was deferred, and the
//! provider-discovery warnings that would otherwise be buried in the daemon's
//! log. The file is written atomically and 0600, because it names accounts and
//! their limits.

use std::io::Write;

use omega_logging::Attr;

use crate::cli::CycleReport;
use crate::config::Config;
use crate::files;

/// One provider's outcome in the status file.
///
/// Go: `type ProviderStatus struct`. The JSON names are Go's, because
/// operators and the docs quote them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProviderStatus {
    pub name: String,
    pub total: i64,
    pub available: i64,
    pub observed_available: i64,
    pub applied: bool,
    /// Set only when the provider was deferred, like Go's `omitempty`.
    pub deferred: bool,
    pub reason: String,
    pub error: Option<String>,
    pub tier: String,
}

/// The status document.
///
/// Go: `type Status struct`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// Seconds since the Unix epoch, the way Go marshals a `time.Time`.
    pub updated_at: i64,
    pub providers: Vec<(String, ProviderStatus)>,
    pub interval_seconds: i64,
    pub next_probe_at: Option<i64>,
    pub cycle_timed_out: bool,
    pub duration_seconds: f64,
    pub warnings: Vec<String>,
}

impl Status {
    /// Renders the document the way Go's `json.MarshalIndent(status, "", "  ")`
    /// does: the struct's field order, the `omitempty` fields dropped when
    /// empty, and Go's HTML-safe string escaping (all three come from
    /// [`omega_settings::json`], the crate's port of `encoding/json`).
    pub fn to_json(&self) -> String {
        use omega_settings::json::{self, Json};
        let mut fields: Vec<(String, Json)> = Vec::new();
        fields.push((
            "updated_at".to_string(),
            Json::Number(self.updated_at.to_string()),
        ));
        let providers: Vec<Json> = self
            .providers
            .iter()
            .map(|(id, status)| {
                let mut entry: Vec<(String, Json)> = vec![
                    ("name".to_string(), Json::String(status.name.clone())),
                    ("total".to_string(), Json::Number(status.total.to_string())),
                    (
                        "available".to_string(),
                        Json::Number(status.available.to_string()),
                    ),
                    (
                        "observed_available".to_string(),
                        Json::Number(status.observed_available.to_string()),
                    ),
                    ("applied".to_string(), Json::Bool(status.applied)),
                ];
                // Go's `omitempty`.
                if status.deferred {
                    entry.push(("deferred".to_string(), Json::Bool(true)));
                }
                entry.push(("reason".to_string(), Json::String(status.reason.clone())));
                entry.push((
                    "error".to_string(),
                    match &status.error {
                        Some(error) => Json::String(error.clone()),
                        None => Json::Null,
                    },
                ));
                if !status.tier.is_empty() {
                    entry.push(("tier".to_string(), Json::String(status.tier.clone())));
                }
                json::object(vec![(id.clone(), Json::Object(entry))])
            })
            .collect();
        fields.push(("providers".to_string(), Json::Array(providers)));
        fields.push((
            "interval_seconds".to_string(),
            Json::Number(self.interval_seconds.to_string()),
        ));
        fields.push((
            "next_probe_at".to_string(),
            match self.next_probe_at {
                Some(at) => Json::Number(at.to_string()),
                None => Json::Null,
            },
        ));
        fields.push((
            "cycle_timed_out".to_string(),
            Json::Bool(self.cycle_timed_out),
        ));
        fields.push((
            "duration_seconds".to_string(),
            Json::Number(format_go_float(self.duration_seconds)),
        ));
        if self.warnings.is_empty() {
            fields.push(("warnings".to_string(), Json::Array(Vec::new())));
        } else {
            let warnings: Vec<Json> = self
                .warnings
                .iter()
                .map(|warning| Json::String(warning.clone()))
                .collect();
            fields.push(("warnings".to_string(), Json::Array(warnings)));
        }
        let mut out = json::marshal_indent(&Json::Object(fields));
        out.push('\n');
        out
    }
}

/// Formats a float the way Go's `encoding/json` does for a duration's
/// `Seconds()`: the shortest spelling that round-trips, with a `.0` suffix for
/// a whole number.
fn format_go_float(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    if value == value.trunc() && value.abs() < 1e15 {
        return format!("{:.1}", value);
    }
    format!("{value}")
}

/// Builds the status document of one cycle.
///
/// Go: `func writeStatus(cfg Config, report CycleReport, next *time.Time, now
/// time.Time) error`, whose body builds the `Status` value this mirrors. The
/// durations are Go's: whole seconds for the interval, a float for the cycle's
/// duration, clamped at zero.
pub fn status_from_report(
    cfg: &Config,
    report: &CycleReport,
    next_probe_at: Option<i64>,
    updated_at: i64,
    duration_seconds: f64,
) -> Status {
    Status {
        updated_at,
        providers: report
            .providers
            .iter()
            .map(|provider| {
                (
                    provider.id.clone(),
                    ProviderStatus {
                        name: provider.id.clone(),
                        total: provider.total,
                        available: provider.available,
                        observed_available: provider.observed_available,
                        applied: provider.applied,
                        deferred: provider.deferred,
                        reason: provider.reason.clone(),
                        error: provider.error.clone(),
                        tier: provider.tier.clone(),
                    },
                )
            })
            .collect(),
        interval_seconds: cfg.interval.as_secs() as i64,
        next_probe_at,
        cycle_timed_out: report.timed_out,
        duration_seconds: duration_seconds.max(0.0),
        warnings: cfg.warnings.clone(),
    }
}

/// Writes the status file atomically, 0600.
///
/// Go: the tail of `writeStatus`.
///
/// # Errors
///
/// The error of writing the file.
pub fn write_status(
    cfg: &Config,
    report: &CycleReport,
    next_probe_at: Option<i64>,
    updated_at: i64,
    duration_seconds: f64,
) -> Result<(), String> {
    let status = status_from_report(cfg, report, next_probe_at, updated_at, duration_seconds);
    let mut data = status.to_json().into_bytes();
    data.push(b'\n');
    files::atomic_write(&cfg.status_file, &data, 0o600).map_err(|error| error.to_string())
}

/// Prints the status file, re-indented, or "no status yet" when none exists.
///
/// Go: `func printStatus(path string, w io.Writer) error`.
///
/// # Errors
/// The read error, or `"invalid status file: <why>"` when the document is not
/// JSON.
pub fn print_status(path: &str, out: &mut dyn Write) -> Result<(), String> {
    let data = match files::read_limited(path, 8 << 20) {
        Ok(data) => data,
        Err(error) if error.contains("No such file") || error.contains("not found") => {
            writeln!(out, "no status yet").map_err(|error| error.to_string())?;
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    // The file is written by this program, so a parse failure means a corrupted
    // or hand-truncated file: report it rather than printing raw bytes.
    let document =
        omega_settings::json::parse(&data).map_err(|_| "invalid status file".to_string())?;
    let pretty = omega_settings::json::marshal_indent_sorted(&document);
    writeln!(out, "{pretty}").map_err(|error| error.to_string())?;
    Ok(())
}

/// One log line per status write, so the daemon's log names the same numbers.
pub fn log_status_written(path: &str, logger: &omega_logging::Logger) {
    logger.info("status written", &[Attr::string("path", path.to_string())]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> CycleReport {
        CycleReport {
            providers: vec![crate::cli::ProviderReport {
                id: "nvidia1".to_string(),
                total: 10,
                available: 6,
                observed_available: 6,
                previous_available: 4,
                applied: true,
                deferred: false,
                reason: "fresh".to_string(),
                tier: "free".to_string(),
                error: None,
            }],
            timed_out: false,
        }
    }

    #[test]
    fn the_document_carries_go_field_names() {
        let cfg = Config::default();
        let status = status_from_report(&cfg, &report(), Some(1_800_000_000), 1_700_000_000, 12.5);
        let json = status.to_json();
        assert!(json.contains("\"updated_at\": 1700000000"), "{json}");
        assert!(json.contains("\"interval_seconds\""), "{json}");
        assert!(json.contains("\"providers\""), "{json}");
        assert!(json.contains("\"observed_available\""), "{json}");
        assert!(json.contains("\"applied\": true"), "{json}");
        assert!(json.contains("\"tier\": \"free\""), "{json}");
        // `deferred` and `tier` are Go's `omitempty`.
        assert!(
            !json.contains("\"deferred\""),
            "a non-deferred provider carries the field"
        );
        assert!(json.contains("\"next_probe_at\": 1800000000"), "{json}");
        assert!(json.contains("\"duration_seconds\": 12.5"), "{json}");
    }

    #[test]
    fn a_deferred_provider_carries_its_flag() {
        let mut deferred = report();
        deferred.providers[0].deferred = true;
        let cfg = Config::default();
        let status = status_from_report(&cfg, &deferred, None, 0, 0.0);
        assert!(status.to_json().contains("\"deferred\": true"));
    }

    #[test]
    fn a_negative_duration_is_clamped_at_zero() {
        let cfg = Config::default();
        let status = status_from_report(&cfg, &report(), None, 0, -1.0);
        assert_eq!(status.duration_seconds, 0.0);
        assert!(status.to_json().contains("\"duration_seconds\": 0"));
    }

    /// The status file is written atomically, 0600, and round-trips through
    /// `print_status`.
    #[test]
    fn write_and_print_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("status.json");
        let cfg = Config {
            status_file: path.to_string_lossy().into_owned(),
            ..Config::default()
        };
        let mut cfg = cfg;
        write_status(&cfg, &report(), None, 1_700_000_000, 3.0).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "the status file is world-readable");
        }
        let mut printed = Vec::new();
        print_status(&path.to_string_lossy(), &mut printed).unwrap();
        let printed = String::from_utf8(printed).unwrap();
        assert!(printed.contains("\"nvidia1\""), "{printed}");
        assert!(printed.contains("\"applied\": true"), "{printed}");

        // A missing file is "no status yet", not an error.
        let mut printed = Vec::new();
        print_status(
            &dir.path().join("absent.json").to_string_lossy(),
            &mut printed,
        )
        .unwrap();
        assert_eq!(String::from_utf8(printed).unwrap().trim(), "no status yet");

        // A corrupted file is reported, never printed raw.
        std::fs::write(&path, b"not json").unwrap();
        let mut printed = Vec::new();
        assert!(print_status(&path.to_string_lossy(), &mut printed).is_err());
    }
}
