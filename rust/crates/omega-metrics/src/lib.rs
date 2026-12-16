//! Rust port of Go package `omega/internal/metrics`.
//!
//! Prometheus text exposition, hand-written (no external crate).
//!
//! ## Go files to port
//! - `internal/metrics/metrics.go`

use std::collections::BTreeMap;
use std::sync::RwLock;

/// Internal state protected by a single RwLock.
#[derive(Default)]
struct Inner {
    requests_total: BTreeMap<String, i64>,
    request_duration: BTreeMap<String, Vec<f64>>,
    key_successes: BTreeMap<String, i64>,
    key_failures: BTreeMap<String, i64>,
    key_rate_limited: BTreeMap<String, i64>,
    jobs_total: i64,
    jobs_failed: i64,
    jobs_completed: i64,
}

/// Collects application metrics for Prometheus exposition.
pub struct Metrics {
    inner: RwLock<Inner>,
}

impl Default for Metrics {
    fn default() -> Self {
        Metrics {
            inner: RwLock::new(Inner::default()),
        }
    }
}

/// The Go-spelling constructor of [`Metrics`]: a fresh collector holding its
/// defaults (empty counters, no recordings).
#[allow(non_snake_case)]
pub fn NewMetrics() -> Metrics {
    Metrics::new()
}

impl Metrics {
    /// Creates a new metrics collector.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record an HTTP request metric.
    pub fn record_request(
        &self,
        method: &str,
        path: &str,
        status_code: i32,
        duration: std::time::Duration,
    ) {
        let mut g = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = format!("{}|{}|{}", method, path, status_text(status_code));
        *g.requests_total.entry(key).or_insert(0) += 1;

        let dur_key = format!("{}|{}", method, path);
        let durs = g.request_duration.entry(dur_key).or_default();
        durs.push(duration.as_secs_f64());
        if durs.len() > 1000 {
            durs.drain(..durs.len() - 1000);
        }
    }

    /// Record a successful key usage.
    pub fn record_key_success(&self, key_id: &str) {
        let mut g = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *g.key_successes.entry(key_id.to_string()).or_insert(0) += 1;
    }

    /// Record a key failure.
    pub fn record_key_failure(&self, key_id: &str) {
        let mut g = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *g.key_failures.entry(key_id.to_string()).or_insert(0) += 1;
    }

    /// Record a key rate limit event.
    pub fn record_key_rate_limited(&self, key_id: &str) {
        let mut g = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *g.key_rate_limited.entry(key_id.to_string()).or_insert(0) += 1;
    }

    /// Record a job completion.
    pub fn record_job(&self, success: bool) {
        let mut g = self
            .inner
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        g.jobs_total += 1;
        if success {
            g.jobs_completed += 1;
        } else {
            g.jobs_failed += 1;
        }
    }

    /// Prometheus text exposition format.
    ///
    /// Returns the full exposition as a string in the format:
    /// `text/plain; version=0.0.4; charset=utf-8` header is the caller's responsibility.
    pub fn prometheus_exposition(&self) -> String {
        let g = self
            .inner
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut out = Vec::new();

        // --- Request counters (sorted by key) ---
        let mut keys: Vec<&str> = g.requests_total.keys().map(|s| s.as_str()).collect();
        keys.sort();
        for key in &keys {
            let parts: Vec<&str> = key.split('|').collect();
            let method = parts.first().copied().unwrap_or("").to_string();
            let path = parts.get(1).copied().unwrap_or("").to_string();
            let status = parts.get(2).copied().unwrap_or("").to_string();
            let value = *g.requests_total.get(*key).unwrap_or(&0) as f64;
            out.push(format!(
                "omega_requests_total{{method=\"{}\",path=\"{}\",status=\"{}\"}} {}",
                method,
                path,
                status,
                format_float(value)
            ));
        }

        // --- Request duration averages and counts ---
        let mut dur_keys: Vec<&str> = g.request_duration.keys().map(|s| s.as_str()).collect();
        dur_keys.sort();
        for key in &dur_keys {
            let durs = match g.request_duration.get(*key) {
                Some(v) => v.clone(),
                None => vec![],
            };
            if durs.is_empty() {
                continue;
            }
            let sum: f64 = durs.iter().sum();
            let avg = sum / durs.len() as f64;
            let parts: Vec<&str> = key.split('|').collect();
            let method = parts.first().copied().unwrap_or("").to_string();
            let path = parts.get(1).copied().unwrap_or("").to_string();

            out.push(format!(
                "omega_request_duration_seconds_avg{{method=\"{}\",path=\"{}\"}} {}",
                method,
                path,
                format_float(avg)
            ));
            out.push(format!(
                "omega_request_duration_seconds_count{{method=\"{}\",path=\"{}\"}} {}",
                method,
                path,
                format_float(durs.len() as f64)
            ));
        }

        // --- Key success/fail/rate-limited (sorted by key) ---
        write_labeled_key_section(&mut out, "omega_key_successes_total", &g.key_successes);
        write_labeled_key_section(&mut out, "omega_key_failures_total", &g.key_failures);
        write_labeled_key_section(
            &mut out,
            "omega_key_rate_limited_total",
            &g.key_rate_limited,
        );

        // --- Job metrics ---
        write_unlabeled_metric(&mut out, "omega_jobs_total", g.jobs_total as f64);
        write_unlabeled_metric(
            &mut out,
            "omega_jobs_completed_total",
            g.jobs_completed as f64,
        );
        write_unlabeled_metric(&mut out, "omega_jobs_failed_total", g.jobs_failed as f64);

        out.join("\n")
    }
}

/// Status text for HTTP status codes (equivalent to http.StatusText).
fn status_text(code: i32) -> &'static str {
    match code {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        500 => "Internal Server Error",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Unknown",
    }
}

/// Write labeled key section (sorted by key), producing lines like:
/// `omega_key_successes_total{method="GET",path="/api/models",status="200"} 1.0`
fn write_labeled_key_section(out: &mut Vec<String>, name: &str, map: &BTreeMap<String, i64>) {
    let mut keys: Vec<&str> = map.keys().map(|s| s.as_str()).collect();
    keys.sort();
    for key in &keys {
        let parts: Vec<&str> = key.split('|').collect();
        let method = parts.first().copied().unwrap_or("").to_string();
        let path = parts.get(1).copied().unwrap_or("").to_string();
        let status = parts.get(2).copied().unwrap_or("").to_string();
        let value = *map.get(*key).unwrap_or(&0) as f64;
        out.push(format!(
            "{}{{method=\"{}\",path=\"{}\",status=\"{}\"}} {}",
            name,
            method,
            path,
            status,
            format_float(value)
        ));
    }
}

/// Write an unlabeled metric: `name value\n`
fn write_unlabeled_metric(out: &mut Vec<String>, name: &str, value: f64) {
    // A counter that has never been touched emits no series. Reporting
    // `omega_jobs_total 0` before a single job would pin that series into a
    // dashboard forever, so "empty" has to mean empty.
    if value == 0.0 {
        return;
    }
    out.push(format!("{} {}", name, format_float(value)));
}

/// Format a float value the same way the Go code does:
/// - If v is a whole number, output `int(v).0` (e.g. `1.0`)
/// - Otherwise, output `int(v*1000)e-3` (e.g. `500e-3` for 0.5)
fn format_float(v: f64) -> String {
    // Check if v is a whole number (no fractional part)
    if v.fract() == 0.0 && !v.is_nan() && !v.is_infinite() {
        let i = v.abs() as i64;
        if v > 0.0 {
            format!("{}.0", i)
        } else if v < 0.0 {
            format!("-{}.0", i)
        } else {
            "0.0".to_string()
        }
    } else {
        // Non-whole: multiply by 1000, truncate, append e-3
        let scaled = (v * 1000.0).abs() as i64;
        let signed = if v < 0.0 { "-" } else { "" };
        // Format the scaled integer, ensuring at least one digit
        let scaled_str = if scaled == 0 {
            "0".to_string()
        } else {
            format!("{}", scaled)
        };
        format!(
            "{}{}{}e-3",
            signed,
            scaled_str,
            if scaled == 0 { "0" } else { "" }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Go: `TestMetrics` in `internal/feed/production_test.go` — record the
    /// request/key/job shapes, then assert the exposition carries the metric
    /// names the Go test greps for.
    #[test]
    fn test_metrics_exposition_names() {
        let metrics = Metrics::new();

        metrics.record_request("GET", "/health", 200, Duration::from_millis(10));
        metrics.record_request("GET", "/health", 200, Duration::from_millis(20));
        metrics.record_request("POST", "/models", 500, Duration::from_millis(100));

        metrics.record_key_success("key-1");
        metrics.record_key_failure("key-1");
        metrics.record_key_rate_limited("key-1");

        metrics.record_job(true);
        metrics.record_job(false);

        let body = metrics.prometheus_exposition();
        assert!(body.contains("omega_requests_total"), "{body}");
        assert!(body.contains("omega_key_successes_total"), "{body}");
        assert!(body.contains("omega_key_rate_limited_total"), "{body}");
        assert!(body.contains("omega_jobs_total"), "{body}");

        // The request counter carries the Go spelling of the status and the
        // count it was recorded as.
        assert!(
            body.contains(r#"omega_requests_total{method="GET",path="/health",status="OK"} 2.0"#),
            "{body}"
        );
        // Two jobs recorded, one failure and one completion.
        assert!(body.contains("omega_jobs_total 2.0"), "{body}");
        assert!(body.contains("omega_jobs_completed_total 1.0"), "{body}");
        assert!(body.contains("omega_jobs_failed_total 1.0"), "{body}");
    }

    /// A single whole-number metric formats with an explicit `.0`, the way
    /// Go's `formatFloat` does.
    #[test]
    fn whole_number_metrics_carry_the_dot_zero() {
        assert_eq!(format_float(2.0), "2.0");
        assert_eq!(format_float(0.0), "0.0");
        assert_eq!(format_float(-4.0), "-4.0");
    }

    /// A fractional metric formats as `<scaled>e-3`, the way Go does.
    #[test]
    fn fractional_metrics_carry_the_scaled_e_3_spelling() {
        assert_eq!(format_float(1.5), "1500e-3");
        assert_eq!(format_float(0.5), "500e-3");
        assert_eq!(format_float(-0.5), "-500e-3");
    }

    /// The Go-spelling constructor collects nothing until fed.
    #[test]
    fn new_metrics_starts_empty() {
        let metrics = NewMetrics();
        let body = metrics.prometheus_exposition();
        assert!(!body.contains("omega_requests_total"), "{body}");
        assert!(!body.contains("omega_jobs_total"), "{body}");
    }

    /// The request-duration averages are written beside the counters,
    /// sorted by method and path, counted in seconds.
    #[test]
    fn request_duration_metrics_are_written_sorted() {
        let metrics = Metrics::new();
        metrics.record_request("GET", "/health", 200, Duration::from_millis(10));
        metrics.record_request("POST", "/models", 500, Duration::from_millis(100));

        let body = metrics.prometheus_exposition();
        let avg = body.find("omega_request_duration_seconds_avg");
        let count = body.find("omega_request_duration_seconds_count");
        assert!(avg.is_some() && count.is_some(), "{body}");
        assert!(
            body.contains(
                r#"omega_request_duration_seconds_count{method="GET",path="/health"} 1.0"#
            ),
            "{body}"
        );
    }
}
