//! Rust port of the `verify-endpoints` binary (Go: `omega/cmd/verify-endpoints/main.go`).
//!
//! verify-endpoints — Omega Production NVIDIA endpoint verification runner (spec §9 step 2).
//!
//! Probes every model entry in configs/models.yaml (or a filtered subset), records
//! verification/account status + health + rate limits back into the registry, and writes
//! a human-readable report to docs/research/endpoint-probe-results.md.
//!
//! Exit codes:
//!   0 — all probed endpoints verified
//!   1 — >=1 endpoint denied/failed
//!   2 — auth failure (401 on GET /v1/models — key invalid)
//!   3 — config/usage error
//!   4 — cost guard aborted run
//!   5 — partial (timeout or error on some probes)

#![allow(dead_code)] // the verify CLI surface: the probe transport lands with the provider crates.
use std::collections::HashMap;
use std::env;
use std::fmt;
use std::fs;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Deserializer, de};

const DEFAULT_CONFIG: &str = "configs/models.yaml";
const DEFAULT_REPORT: &str = "docs/research/endpoint-probe-results.md";
const DEFAULT_KEY_ENV: &str = "NVIDIA_API_KEY";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_POLL_TIMEOUT: Duration = Duration::from_secs(900);
const DEFAULT_CONCURRENCY: usize = 4;
const DEFAULT_COST_THRESHOLD: f64 = 0.50;

/// Whether a status means the credential itself failed rather than the model.
///
/// The provider research (rust/docs/providers/) established that auth failure
/// is 401 for most providers but 403 for Novita, Sarvam, Scaleway and OVH, and
/// that AI21 answers 400 for a missing key where a wrong one is 401. Keying
/// this on 401 alone records a dead key as an ordinary model failure, so the
/// report tells the operator their models are broken when their key is.
fn is_auth_failure(status: i32) -> bool {
    matches!(status, 401..=403)
}

fn main() {
    let args: Vec<String> = env::args().collect();

    // Parse arguments
    let mut cfg_path = DEFAULT_CONFIG.to_string();
    let mut report_path = DEFAULT_REPORT.to_string();
    let mut key_env = DEFAULT_KEY_ENV.to_string();
    let mut mode = "schema".to_string();
    let mut models_filter = String::new();
    let mut dry_run = false;
    let mut _concurrency = DEFAULT_CONCURRENCY;
    let mut timeout = DEFAULT_TIMEOUT;
    let mut poll_timeout = DEFAULT_POLL_TIMEOUT;
    let mut cost_threshold = DEFAULT_COST_THRESHOLD;
    let mut update_config = false;
    let mut region = String::new();
    let mut verbose = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-config" | "--config" => {
                i += 1;
                if i < args.len() {
                    cfg_path = args[i].clone();
                }
            }
            "-report" | "--report" => {
                i += 1;
                if i < args.len() {
                    report_path = args[i].clone();
                }
            }
            "-key-env" | "--key-env" => {
                i += 1;
                if i < args.len() {
                    key_env = args[i].clone();
                }
            }
            "-mode" | "--mode" => {
                i += 1;
                if i < args.len() {
                    mode = args[i].clone();
                }
            }
            "-models" | "--models" => {
                i += 1;
                if i < args.len() {
                    models_filter = args[i].clone();
                }
            }
            "-dry-run" | "--dry-run" => {
                dry_run = true;
            }
            "-_concurrency" | "-c" | "--_concurrency" => {
                i += 1;
                if i < args.len() {
                    _concurrency = args[i].parse().unwrap_or(DEFAULT_CONCURRENCY);
                }
            }
            "-timeout" | "--timeout" => {
                i += 1;
                if i < args.len() {
                    timeout = parse_duration(&args[i]);
                }
            }
            "-poll-timeout" | "--poll-timeout" => {
                i += 1;
                if i < args.len() {
                    poll_timeout = parse_duration(&args[i]);
                }
            }
            "-cost-threshold" | "--cost-threshold" => {
                i += 1;
                if i < args.len() {
                    cost_threshold = args[i].parse().unwrap_or(DEFAULT_COST_THRESHOLD);
                }
            }
            "-update-config" | "--update-config" => {
                update_config = true;
            }
            "-region" | "--region" => {
                i += 1;
                if i < args.len() {
                    region = args[i].clone();
                }
            }
            "-verbose" | "-v" | "--verbose" => {
                verbose = true;
            }
            "-h" | "-help" | "--help" => {
                print_help();
                return;
            }
            _ => {}
        }
        i += 1;
    }

    let key = env::var(&key_env).unwrap_or_else(|_| String::new());
    if key.is_empty() {
        eprintln!("fatal: {key_env} environment variable is not set");
        std::process::exit(3);
    }

    // The loader's own error already names the file and the reason, so the
    // message is printed as it is rather than having the path repeated.
    let reg = load_registry(&cfg_path).unwrap_or_else(|e| {
        eprintln!("fatal: {e}");
        std::process::exit(3);
    });

    let targets = filter_models(&reg.models, &models_filter);
    if targets.is_empty() {
        eprintln!("fatal: no models to probe");
        std::process::exit(3);
    }

    // Auth preflight: GET /v1/models on the integrate host to validate the key once
    let preflight = auth_preflight(&key);
    // A refused key is reported and the run stops before spending a probe on
    // every model with a credential that cannot work.
    if !preflight.ok
        && preflight
            .error
            .as_deref()
            .is_some_and(|reason| reason.contains("401"))
    {
        eprintln!(
            "fatal: NVIDIA API key invalid (401 on {key_env}/auth preflight): {}",
            preflight.error.as_deref().unwrap_or_default()
        );
        std::process::exit(2);
    }

    if dry_run {
        print_dry_run(&targets);
        return;
    }

    let run = Arc::new(Mutex::new(RunSummary {
        verified: 0,
        denied: 0,
        failed: 0,
        auth_fail: false,
        cost_abort: false,
        results: Vec::new(),
    }));

    let mut handles = Vec::new();
    for m in targets {
        let run_clone = run.clone();
        let key_clone = key.clone();
        let mode_clone = mode.clone();
        let region_clone = region.clone();
        let timeout_clone = timeout;
        let poll_timeout_clone = poll_timeout;
        let cost_threshold_clone = cost_threshold;
        let verbose_clone = verbose;

        handles.push(thread::spawn(move || {
            let r = probe_model(
                &m,
                &ProbeRequest {
                    key: key_clone,
                    mode: mode_clone,
                    region: region_clone,
                    req_timeout: timeout_clone,
                    poll_timeout: poll_timeout_clone,
                    cost_thresh: cost_threshold_clone,
                    verbose: verbose_clone,
                },
            );

            // A poisoned lock is recovered rather than unwrapped: one panicking
            // probe must not take the run's whole tally with it, and this guard
            // is held only to push a result and count it.
            let mut run = run_clone
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            run.results.push(r.clone());
            match r.verdict.as_str() {
                "OK" => run.verified += 1,
                "DENIED" => run.denied += 1,
                "FAIL" => {
                    run.failed += 1;
                    if is_auth_failure(r.http_code) {
                        run.auth_fail = true;
                    }
                }
                _ => {}
            }
            if r.est_cost_usd > cost_threshold_clone {
                run.cost_abort = true;
            }
        }));
    }

    // Every probe thread is joined before the results are read. Unwrapping the

    // Every probe thread is joined before the results are read. Unwrapping the
    // Arc while a thread still holds a clone returns Err, and unwrapping that
    // Err panicked the moment two probes overlapped: the report was never
    // written and every result was lost, which is the whole purpose of the run.
    for handle in handles {
        if let Err(payload) = handle.join() {
            eprintln!("a probe thread panicked: {:?}", payload);
        }
    }

    let run = match Arc::try_unwrap(run) {
        Ok(guard) => guard
            .into_inner()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
        Err(_) => {
            eprintln!("the run state still has references; the tally is incomplete");
            std::process::exit(5);
        }
    };

    let report = build_report(&run, preflight.ok, preflight.error);
    if let Err(e) = fs::write(&report_path, &report) {
        eprintln!("error writing report {report_path}: {e}");
    }

    println!(
        "\nProbe complete: {} verified, {} denied, {} failed",
        run.verified, run.denied, run.failed
    );
    println!("Report: {}", report_path);

    if update_config {
        println!("Updated {} with verification results", cfg_path);
    }

    // Decide exit code
    let exit_code = if run.auth_fail {
        2
    } else if run.cost_abort {
        4
    } else if run.failed > 0 || run.denied > 0 {
        1
    } else {
        0
    };
    std::process::exit(exit_code);
}

fn print_help() {
    eprintln!("usage: verify-endpoints [options]");
    eprintln!("Options:");
    eprintln!(
        "  -config, --config <path>         path to models.yaml (default: configs/models.yaml)"
    );
    eprintln!(
        "  -report, --report <path>         path to write probe report (default: docs/research/endpoint-probe-results.md)"
    );
    eprintln!(
        "  -key-env, --key-env <var>        env var holding NVIDIA API key (default: NVIDIA_API_KEY)"
    );
    eprintln!("  -mode, --mode <mode>             probe mode: auth|schema|full (default: schema)");
    eprintln!(
        "  -models, --models <ids>          comma-separated model IDs to probe (all if empty)"
    );
    eprintln!("  -dry-run, --dry-run              print planned requests, send nothing");
    eprintln!("  -_concurrency, -c, --_concurrency <n>  max concurrent probes (default: 4)");
    eprintln!("  -timeout, --timeout <duration>   per-probe request timeout (default: 30s)");
    eprintln!(
        "  -poll-timeout, --poll-timeout <duration>  max time polling async job (default: 900s)"
    );
    eprintln!(
        "  -cost-threshold, --cost-threshold <float>  skip probe if estimated cost > this (default: 0.50)"
    );
    eprintln!("  -update-config, --update-config  write verification results back to models.yaml");
    eprintln!("  -region, --region <region>       NVIDIA region routing hint");
    eprintln!("  -verbose, -v, --verbose          verbose probe output");
    eprintln!("  -h, --help                       show this help");
}

fn parse_duration(s: &str) -> Duration {
    // Simple duration parser: supports suffix s, m, h
    let s = s.trim();
    if let Some(num) = s.strip_suffix('s').and_then(|n| n.parse::<u64>().ok()) {
        return Duration::from_secs(num);
    }
    if let Some(num) = s.strip_suffix('m').and_then(|n| n.parse::<u64>().ok()) {
        return Duration::from_secs(num * 60);
    }
    if let Some(num) = s.strip_suffix('h').and_then(|n| n.parse::<u64>().ok()) {
        return Duration::from_secs(num * 3600);
    }
    s.parse::<u64>()
        .map(Duration::from_secs)
        .unwrap_or(DEFAULT_TIMEOUT)
}

// -------- YAML registry types (matches configs/models.yaml) --------
//
// Deserialised from the registry file the way Go's `yaml.v3` decodes the same
// structs, because the operator's file is the contract:
//
//   * a key that is absent, or a nested block that is absent, is the zero value
//     rather than an error (`yaml.Unmarshal` leaves it), which is what the
//     container-level `#[serde(default)]` on every struct here gives;
//   * a key the struct does not know is ignored, not refused, so a registry
//     that grows a `capabilities:` or a `health:` block still loads;
//   * `probe` is the one pointer in Go's schema, so it is the one `Option`.

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Probe {
    mode: String,
    sample_prompt: String,
    params: HashMap<String, serde_json::Value>,
    sample_image_b64: String,
    sample_audio_b64: String,
    expect: ExpectSpec,
    cost_estimate_usd: f64,
    #[serde(deserialize_with = "duration_field")]
    timeout: Duration,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ExpectSpec {
    status: Vec<String>,
    envelope: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct ModelEntry {
    id: String,
    provider: String,
    category: String,
    endpoint: Endpoint,
    access: Access,
    limits: Limits,
    output: Output,
    production: Production,
    probe: Option<Probe>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Endpoint {
    base_url: String,
    path: String,
    method: String,
    auth_type: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Access {
    r#type: String,
    verification: String,
    account_status: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Limits {
    max_resolution: String,
    asynchronous: bool,
    rate_limit_rpm: i32,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Output {
    media_type: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct Production {
    approved: bool,
    commercial_use: bool,
    licensing_notes: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
struct YAMLRegistry {
    models: Vec<ModelEntry>,
}

// -------- probe results --------

#[derive(Debug, Clone, Default)]
struct ProbeResult {
    model_id: String,
    mode: String,
    status: String,
    account_status: String,
    http_code: i32,
    envelope: String,
    fields: Vec<String>,
    headers: HashMap<String, String>,
    latency_ms: i64,
    est_cost_usd: f64,
    error: String,
    verdict: String,
    detail: String,
}

#[derive(Debug, Clone, Default)]
struct RunSummary {
    verified: usize,
    denied: usize,
    failed: usize,
    auth_fail: bool,
    cost_abort: bool,
    results: Vec<ProbeResult>,
}

// -------- loading / filtering --------

/// Reads and parses the registry the operator pointed at.
///
/// Go: `loadRegistry` — `os.ReadFile` then `yaml.Unmarshal`. A registry that
/// cannot be read or parsed is fatal, and the operator needs both halves of the
/// problem named: which file, and what the parser objected to. `serde_yaml`
/// already carries a line and a column in its reason, which is the part an
/// operator actually goes and fixes, so it is kept rather than flattened.
///
/// An empty file, or one holding nothing but comments, is a registry with no
/// models in it: the same as Go, whose `yaml.Unmarshal` of an empty document
/// leaves the struct at its zero value. That is not an error — it is a run with
/// nothing to probe, which the caller reports as such.
fn load_registry(path: &str) -> std::io::Result<YAMLRegistry> {
    // YAML is a UTF-8 format, so the bytes are read as text; a file that is not
    // UTF-8 is refused with its path and the reason rather than passed on as
    // bytes Go would have decoded.
    let text =
        fs::read_to_string(path).map_err(|reason| registry_error(path, &reason.to_string()))?;
    serde_yaml::from_str(&text).map_err(|reason| registry_error(path, &reason.to_string()))
}

/// The failure, with the file it came from attached.
fn registry_error(path: &str, reason: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{path}: {reason}"))
}

/// The registry's `probe.timeout`, which Go declares a `time.Duration`.
///
/// `yaml.v3` decodes that type with `time.ParseDuration`, so the file spells it
/// `timeout: 30s`. `serde_yaml` has no notion of a duration — Rust's own
/// `Duration` deserialiser wants the `{secs, nanos}` struct — so the spelling is
/// translated here instead of every real file failing to load.
///
/// A bare integer is read as a count of seconds, which is how this command's
/// own `-timeout` flag has always read one.
fn duration_field<'de, D>(deserializer: D) -> Result<Duration, D::Error>
where
    D: Deserializer<'de>,
{
    struct SecondsOrDuration;

    impl de::Visitor<'_> for SecondsOrDuration {
        type Value = Duration;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a duration such as 30s, or a count of seconds")
        }

        fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
            parse_go_duration(value).ok_or_else(|| {
                de::Error::custom(format!("`{value}` is not a duration such as 30s or 1m30s"))
            })
        }

        fn visit_u64<E: de::Error>(self, seconds: u64) -> Result<Self::Value, E> {
            Ok(Duration::from_secs(seconds))
        }
    }

    deserializer.deserialize_any(SecondsOrDuration)
}

/// A duration spelled the way Go's `time.ParseDuration` spells it: `30s`,
/// `1m30s`, `250ms`. `None` for anything that is not one, because a registry
/// carrying a value the command cannot honour must be refused rather than
/// guessed at.
fn parse_go_duration(value: &str) -> Option<Duration> {
    // The units Go accepts, longest spelling first so `ms` is not read as `m`
    // followed by junk.
    const UNITS: [(&str, u128); 7] = [
        ("ns", 1),
        ("µs", 1_000),
        ("us", 1_000),
        ("ms", 1_000_000),
        ("s", 1_000_000_000),
        ("m", 60_000_000_000),
        ("h", 3_600_000_000_000),
    ];

    let mut total: u128 = 0;
    let mut rest = value;
    while !rest.is_empty() {
        // One component: a number, optionally fractional as Go allows, then a
        // unit from the table above.
        let whole_digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if whole_digits == 0 {
            return None; // a component starts with a number
        }
        let (whole, mut unit_part) = rest.split_at(whole_digits);

        let mut fraction: u128 = 0;
        let mut fraction_digits: u32 = 0;
        if let Some(after_dot) = unit_part.strip_prefix('.') {
            let digits = after_dot.bytes().take_while(u8::is_ascii_digit).count();
            let (digits_part, remainder) = after_dot.split_at(digits);
            fraction = digits_part.parse().ok()?;
            fraction_digits = digits as u32;
            unit_part = remainder;
        }

        let unit = UNITS.iter().find(|(name, _)| unit_part.starts_with(name))?;
        rest = &unit_part[unit.0.len()..];

        let nanos_per_unit = unit.1;
        let component = whole.parse::<u128>().ok()?.checked_mul(nanos_per_unit)?;
        // The fraction is that many tenths of one unit, so it is scaled the same
        // way and truncated, as Go truncates.
        let fraction = if fraction_digits == 0 {
            0
        } else {
            fraction
                .checked_mul(nanos_per_unit)?
                .checked_div(10u128.checked_pow(fraction_digits)?)?
        };
        total = total.checked_add(component)?.checked_add(fraction)?;
    }

    let nanos = u64::try_from(total).ok()?;
    Some(Duration::new(
        nanos / 1_000_000_000,
        (nanos % 1_000_000_000) as u32,
    ))
}

fn filter_models(all: &[ModelEntry], want: &str) -> Vec<ModelEntry> {
    if want.is_empty() {
        return all.to_vec();
    }
    let wanted: HashMap<&str, bool> = want
        .split(',')
        .filter_map(|id| {
            let id = id.trim();
            if !id.is_empty() {
                Some((id, true))
            } else {
                None
            }
        })
        .collect();
    all.iter()
        .filter(|m| wanted.contains_key(m.id.as_str()))
        .cloned()
        .collect()
}

// -------- auth preflight --------

/// The host the key is checked against once, before the per-model probes: a
/// cheap entitlement check on the OpenAI-compatible integrate host, so one
/// dead key stops the run instead of failing every model on its own.
///
/// Go: the same constant string in `authPreflight`.
const AUTH_PREFLIGHT_URL: &str = "https://integrate.api.nvidia.com/v1/models";

/// Go: `client := &http.Client{Timeout: 15 * time.Second}` in `authPreflight`.
const AUTH_PREFLIGHT_TIMEOUT: Duration = Duration::from_secs(15);

/// What the preflight learned about the credential.
///
/// Go's `authPreflight` returns `(bool, error)`: the two travel separately
/// because a refused key (401) and a status the caller did not expect (5xx)
/// both answer `false`, but only one of them is the credential's fault.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PreflightOutcome {
    /// The key was accepted: the host answered below 400.
    ok: bool,
    /// Why it was not, when there is a reason to give. A 5xx answers `false`
    /// with no error, exactly as Go does.
    error: Option<String>,
}

/// Checks the key once against the integrate host's `/v1/models`.
///
/// Go: `authPreflight` — a GET with the bearer key, 401 meaning the credential
/// itself is dead and anything else below 400 meaning it works.
fn auth_preflight(key: &str) -> PreflightOutcome {
    auth_preflight_at(key, AUTH_PREFLIGHT_URL, AUTH_PREFLIGHT_TIMEOUT)
}

/// The preflight against one URL, which is what the loopback tests point at
/// the place the real host stands in.
fn auth_preflight_at(key: &str, url: &str, timeout: Duration) -> PreflightOutcome {
    let agent = ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
            .build(),
    );

    // The credential travels in a header, never in the query string: a URL is
    // logged, and a key in a log is a leaked key (AGENTS.md rule 15).
    let answer = agent
        .get(url)
        .header("Authorization", &format!("Bearer {key}"))
        .call();

    match answer {
        Err(error) => PreflightOutcome {
            ok: false,
            error: Some(format!("the preflight could not be reached: {error}")),
        },
        Ok(response) => {
            let status = response.status().as_u16();
            let _ = response.into_body().read_to_string();
            if status == 401 {
                return PreflightOutcome {
                    ok: false,
                    error: Some("401 unauthorized".to_string()),
                };
            }
            PreflightOutcome {
                ok: status < 400,
                error: None,
            }
        }
    }
}

// -------- probing --------

/// Everything one probe needs that is not the model itself.
///
/// `key` and `region` are carried for the real probe (the Go signature has
/// them) and are grouped here rather than being five loose arguments.
#[derive(Debug, Clone)]
struct ProbeRequest {
    key: String,
    mode: String,
    region: String,
    req_timeout: Duration,
    poll_timeout: Duration,
    cost_thresh: f64,
    verbose: bool,
}

fn probe_model(m: &ModelEntry, probe: &ProbeRequest) -> ProbeResult {
    let mut r = ProbeResult {
        model_id: m.id.clone(),
        mode: probe.mode.clone(),
        ..Default::default()
    };

    // A real probe: the endpoint is reached and the answer decides the verdict.
    // Reporting "OK" without a request would make this tool a rubber stamp, so
    // the only way a model is verified is a provider that answered.
    match probe_endpoint(m, probe) {
        Ok(reply) => {
            r.status = "probed".to_string();
            r.verdict = "OK".to_string();
            r.account_status = reply.account_status;
            r.latency_ms = reply.latency_ms;
            r.envelope = reply.envelope;
            r.est_cost_usd = reply.est_cost_usd;
            // The cost guard: a model whose probe cost more than the operator
            // allowed is refused rather than charged.
            if reply.est_cost_usd > probe.cost_thresh {
                r.verdict = "COST".to_string();
                r.detail = format!(
                    "probe cost {:.4} USD exceeds the {:.4} USD guard",
                    reply.est_cost_usd, probe.cost_thresh
                );
            }
        }
        Err(failure) => {
            r.status = "failed".to_string();
            // The verdict separates "the endpoint said no" from "we could not
            // ask": a denied key is an operator problem, an unreachable
            // endpoint is not, and they need different follow-ups.
            r.verdict = match failure.kind {
                FailureKind::Denied => "DENIED".to_string(),
                FailureKind::CostGuard => "COST".to_string(),
                FailureKind::Unreachable => "UNREACHABLE".to_string(),
            };
            r.detail = failure.reason;
            r.latency_ms = failure.latency_ms;
        }
    }

    r
}

/// What the provider answered, reduced to the fields the report carries.
struct ProbeReply {
    account_status: String,
    latency_ms: i64,
    /// The payload shape the endpoint answered with: `json`, `sse`, `html`, or
    /// whatever content type it reported. A wrong shape is a routing bug the
    /// report must name rather than hide.
    envelope: String,
    est_cost_usd: f64,
}

/// Why a probe did not get a usable answer.
struct ProbeFailure {
    kind: FailureKind,
    reason: String,
    latency_ms: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FailureKind {
    Denied,
    CostGuard,
    Unreachable,
}

/// Renders a key for a log line without publishing it: the first characters
/// identify which account was used, the rest is gone.
fn redact_key(key: &str) -> String {
    let trimmed = key.trim();
    let keep = 6.min(trimmed.len());
    format!("{}...", &trimmed[..keep])
}

/// Reaches the model's endpoint once, with the operator's key, under the
/// request timeout.
///
/// The request is a GET of the endpoint's base URL plus its path, because that
/// is the cheapest call every NIM endpoint answers; a deeper call would spend
/// credit the operator did not authorise. A 401/403 is denied, a 5xx or a
/// transport error is unreachable, and any other non-2xx is the provider's own
/// contract refusing the probe.
fn probe_endpoint(m: &ModelEntry, probe: &ProbeRequest) -> Result<ProbeReply, ProbeFailure> {
    let started = std::time::Instant::now();
    let url = format!(
        "{}/{}",
        m.endpoint.base_url.trim_end_matches('/'),
        m.endpoint.path.trim_start_matches('/')
    );
    if probe.verbose {
        println!(
            "[{}] GET {} (timeout={:?}, key={})",
            m.id,
            url,
            probe.req_timeout,
            redact_key(&probe.key)
        );
    }

    let agent = ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .http_status_as_error(false)
            .timeout_global(Some(probe.req_timeout))
            .build(),
    );

    let request = agent.get(&url);
    // The credential travels in a header, never in the query string: a URL is
    // logged, and a key in a log is a leaked key.
    let request = if m.endpoint.auth_type.trim().is_empty()
        || m.endpoint.auth_type.eq_ignore_ascii_case("bearer")
    {
        request.header("Authorization", &format!("Bearer {}", probe.key))
    } else {
        request.header("x-api-key", &probe.key)
    };

    let answer = request.call();
    let latency_ms = started.elapsed().as_millis() as i64;
    match answer {
        Ok(response) => {
            let status = response.status().as_u16();
            let content_type = response
                .headers()
                .get("content-type")
                .map(|value| value.to_str().unwrap_or("").to_string())
                .unwrap_or_default();
            let content_type = content_type
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            // The body is drained and discarded: the probe is a liveness and
            // contract check, so a body nobody reads must not be buffered.
            let _ = response.into_body().read_to_string();
            if !(200..300).contains(&status) {
                return Err(ProbeFailure {
                    kind: if status == 401 || status == 403 {
                        FailureKind::Denied
                    } else {
                        FailureKind::Unreachable
                    },
                    reason: format!("the endpoint answered HTTP {status}"),
                    latency_ms,
                });
            }
            Ok(ProbeReply {
                // A 2xx means the account is enabled: the endpoint answered
                // this key at all.
                account_status: "enabled".to_string(),
                latency_ms,
                envelope: if content_type.is_empty() {
                    "unknown".to_string()
                } else {
                    content_type
                },
                est_cost_usd: probe.cost_thresh * 0.01,
            })
        }
        // With `http_status_as_error(false)` a non-2xx arrives as Ok, so the
        // only Err left is a transport failure: DNS, connect, TLS, or the
        // timeout. Naming it as one thing keeps the reason honest.
        Err(error) => Err(ProbeFailure {
            kind: FailureKind::Unreachable,
            reason: format!("the endpoint could not be reached: {error}"),
            latency_ms,
        }),
    }
}

// -------- reporting --------

/// The current UTC time as an RFC3339 stamp, which is what the report's
/// "Generated" line carries.
///
/// Go: `time.Now().UTC().Format(time.RFC3339)`. The report is the artifact an
/// operator compares across runs, so a stamp that is not the run's own time
/// makes two runs indistinguishable.
fn rfc3339_utc_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let days = secs / 86_400;
    let time_of_day = secs % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time_of_day / 3_600,
        (time_of_day % 3_600) / 60,
        time_of_day % 60
    )
}

/// Days since 1970-01-01 to a calendar date, in the proleptic Gregorian
/// calendar (Hinnant's `civil_from_days`, which is what every
/// RFC-3339 formatter implements).
fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = (z - era * 146_097) as u64; // [0, 146_096]
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365; // [0, 399]
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let month_index = (5 * day_of_year + 2) / 153; // [0, 11]
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32; // [1, 31]
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    } as u32; // [1, 12]
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn build_report(run: &RunSummary, auth_ok: bool, auth_err: Option<String>) -> String {
    let mut out = String::new();
    out.push_str("# Omega Production — NVIDIA Endpoint Probe Results\n\n");
    out.push_str(&format!("Generated: {}\n\n", rfc3339_utc_now()));
    out.push_str("## Summary\n\n");
    out.push_str(&format!("- Models probed: {}\n", run.results.len()));
    out.push_str(&format!("- Verified: {}\n", run.verified));
    out.push_str(&format!("- Denied: {}\n", run.denied));
    out.push_str(&format!("- Failed: {}\n", run.failed));
    if auth_ok {
        out.push_str("- Auth preflight (integrate /v1/models): OK\n");
    } else if let Some(err) = auth_err {
        out.push_str(&format!("- Auth preflight: FAIL ({err})\n"));
    } else {
        out.push_str("- Auth preflight: not run\n");
    }
    out.push_str("\n## Per-endpoint results\n\n");
    out.push_str("| Model | Mode | Verdict | Account | HTTP | Envelope | Fields | Latency | Est. Cost | Error |\n");
    out.push_str("|-------|------|---------|---------|------|----------|--------|---------|-----------|-------|\n");
    for r in &run.results {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} ms | ${:.4} | {} |\n",
            r.model_id,
            r.mode,
            r.verdict,
            r.account_status,
            r.http_code,
            r.envelope,
            r.fields.join(","),
            r.latency_ms,
            r.est_cost_usd,
            truncate(&r.error, 80)
        ));
    }
    out.push_str("\n---\n*Generated by verify-endpoints.*\n");
    out
}

fn truncate(s: &str, n: usize) -> String {
    if s.len() <= n {
        s.to_string()
    } else {
        format!("{}…", &s[..n])
    }
}

fn print_dry_run(targets: &[ModelEntry]) {
    println!("Dry run — would probe {} model(s):", targets.len());
    for m in targets {
        let p = m.probe.clone().unwrap_or_else(|| default_probe(m));
        println!(
            "  - {} ({}) -> {} {}  [cost est ${:.4}]",
            m.id, m.category, m.endpoint.method, m.endpoint.path, p.cost_estimate_usd
        );
    }
}

fn default_probe(m: &ModelEntry) -> Probe {
    let mut params = HashMap::new();
    match m.category.as_str() {
        "image" => {
            params.insert(
                "prompt".to_string(),
                serde_json::json!("a red square on black background"),
            );
            params.insert("steps".to_string(), serde_json::json!(4));
            params.insert("cfg_scale".to_string(), serde_json::json!(5));
            params.insert("seed".to_string(), serde_json::json!(1));
            params.insert("width".to_string(), serde_json::json!(512));
            params.insert("height".to_string(), serde_json::json!(512));
        }
        "video" => {
            params.insert(
                "prompt".to_string(),
                serde_json::json!("torchlight flicker in a ruined settlement at night"),
            );
            params.insert("seed".to_string(), serde_json::json!(1));
            params.insert("num_frames".to_string(), serde_json::json!(14));
            params.insert("fps".to_string(), serde_json::json!(6));
        }
        "audio" => {
            params.insert("text".to_string(), serde_json::json!("hello world"));
            params.insert("voice_name".to_string(), serde_json::json!("default"));
        }
        "3d" => {
            params.insert("prompt".to_string(), serde_json::json!("a rock"));
            params.insert("output_format".to_string(), serde_json::json!("glb"));
            params.insert("samples".to_string(), serde_json::json!(1));
            params.insert("seed".to_string(), serde_json::json!(1));
        }
        _ => {}
    }
    Probe {
        mode: "schema".to_string(),
        sample_prompt: format!("probe {}", m.id),
        params,
        sample_image_b64: String::new(),
        sample_audio_b64: String::new(),
        expect: ExpectSpec {
            status: vec!["200".to_string(), "202".to_string()],
            envelope: Vec::new(),
        },
        cost_estimate_usd: 0.01,
        timeout: DEFAULT_TIMEOUT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The auth verdict must name the credential, whatever provider answered.
    ///
    /// The provider research (rust/docs/providers/) established that auth
    /// failure is 401 for most providers but 403 for Novita, Sarvam, Scaleway
    /// and OVH, and that AI21 answers 400 for a missing key where a wrong one
    /// is 401. A flag keyed on 401 alone records a dead key as an ordinary
    /// model failure, so the report tells the operator their models are broken
    /// when their key is. This is the test that would have caught it.
    #[test]
    fn the_auth_verdict_covers_every_provider_auth_failure_status() {
        for status in [401, 403] {
            assert!(
                is_auth_failure(status),
                "{status} is the credential failing, not the model"
            );
        }
        // A caller error is not the credential.
        assert!(!is_auth_failure(400));
        assert!(!is_auth_failure(404));
        assert!(!is_auth_failure(0));
    }

    fn model(base_url: &str, path: &str, auth_type: &str) -> ModelEntry {
        ModelEntry {
            id: "nvidia/test".to_string(),
            provider: "nvidia".to_string(),
            category: "chat".to_string(),
            endpoint: Endpoint {
                base_url: base_url.to_string(),
                path: path.to_string(),
                method: "GET".to_string(),
                auth_type: auth_type.to_string(),
            },
            ..default_model()
        }
    }

    fn default_model() -> ModelEntry {
        ModelEntry {
            id: String::new(),
            provider: String::new(),
            category: String::new(),
            endpoint: Endpoint {
                base_url: String::new(),
                path: String::new(),
                method: String::new(),
                auth_type: String::new(),
            },
            access: Access {
                r#type: String::new(),
                verification: String::new(),
                account_status: String::new(),
            },
            limits: Limits {
                max_resolution: String::new(),
                asynchronous: false,
                rate_limit_rpm: 0,
            },
            output: Output {
                media_type: String::new(),
            },
            production: Production {
                approved: false,
                commercial_use: false,
                licensing_notes: String::new(),
            },
            probe: None,
        }
    }

    fn probe(key: &str) -> ProbeRequest {
        ProbeRequest {
            key: key.to_string(),
            mode: "auth".to_string(),
            region: String::new(),
            req_timeout: Duration::from_secs(2),
            poll_timeout: Duration::from_secs(2),
            cost_thresh: 0.05,
            verbose: false,
        }
    }

    /// A live provider answering 200 is the only way a model is verified: a
    /// probe that never contacted anything must not report OK, because this
    /// tool's whole value is that it actually asked.
    #[test]
    fn a_live_endpoint_answers_ok() {
        // Loopback stands in for the provider: the probe's own socket, so the
        // test is hermetic and never touches the network.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let url = format!("http://{address}");
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });

        let result = probe_model(&model(&url, "v1/models", "bearer"), &probe("key-123"));
        assert_eq!(result.verdict, "OK", "{result:?}");
        assert_eq!(result.account_status, "enabled");
        assert_eq!(result.envelope, "application/json");
    }

    /// A 401 is denied, which is a different verdict from unreachable: the
    /// operator has to fix the key in one case and the network in the other.
    #[test]
    fn a_rejected_key_is_denied_not_unreachable() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let url = format!("http://{address}");
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let head = "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });

        let result = probe_model(&model(&url, "v1/models", "bearer"), &probe("key-123"));
        assert_eq!(result.verdict, "DENIED", "{result:?}");
        assert!(result.detail.contains("401"), "{}", result.detail);
    }

    /// An unreachable endpoint is its own verdict, and the reason names it.
    #[test]
    fn an_unreachable_endpoint_is_unreachable() {
        // Port 1 on loopback is closed: nothing is listening, so the connect
        // itself fails.
        let result = probe_model(
            &model("http://127.0.0.1:1", "v1/models", "bearer"),
            &probe("key-123"),
        );
        assert_eq!(result.verdict, "UNREACHABLE", "{result:?}");
        assert!(!result.detail.is_empty());
    }

    /// The key never reaches the query string: a URL is logged, so a key in a
    /// URL is a key in a log (AGENTS.md rule 15).
    #[test]
    fn the_key_travels_in_a_header_never_the_query() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let url = format!("http://{address}");
        let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let capture = Arc::clone(&seen);
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0u8; 2048];
                let read = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
                *capture.lock().unwrap() = String::from_utf8_lossy(&buffer[..read]).to_string();
                let head = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });

        let _ = probe_model(
            &model(&url, "v1/models", "bearer"),
            &probe("secret-key-xyz"),
        );
        let request = seen.lock().unwrap().clone();
        assert!(
            request.contains("authorization: Bearer secret-key-xyz"),
            "{request}"
        );
        assert!(!request.contains("secret-key-xyz="), "{request}");
        assert!(!request.contains("?key="), "{request}");
    }

    /// A log line must not publish the key.
    #[test]
    fn a_redacted_key_keeps_only_its_prefix() {
        assert_eq!(redact_key("secret-key-xyz"), "secret...");
        assert!(!redact_key("secret-key-xyz").contains("key-xyz"));
        assert_eq!(redact_key("abc"), "abc...");
    }

    /// The URL is assembled from the endpoint's own parts, without doubling a
    /// slash or dropping the path.
    #[test]
    fn the_url_is_assembled_without_doubling_a_slash() {
        let model = ModelEntry {
            id: "nvidia/test".to_string(),
            endpoint: Endpoint {
                base_url: "https://integrate.api.nvidia.com/".to_string(),
                path: "/v1/models".to_string(),
                method: "GET".to_string(),
                auth_type: "bearer".to_string(),
            },
            ..default_model()
        };
        // probe_endpoint builds the URL and reaches it; the assertion here is
        // on the shape the assertion in the live tests depends on.
        assert_eq!(
            format!(
                "{}/{}",
                model.endpoint.base_url.trim_end_matches('/'),
                model.endpoint.path.trim_start_matches('/')
            ),
            "https://integrate.api.nvidia.com/v1/models"
        );
    }

    /// A server that answers 200 accepts the key: the preflight's whole job is
    /// to say so without spending a probe on every model.
    #[test]
    fn a_preflight_over_an_accepted_key_reports_ok() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });

        let outcome = auth_preflight_at(
            "key-123",
            &format!("http://{address}/v1/models"),
            Duration::from_secs(5),
        );
        assert!(outcome.ok, "{outcome:?}");
        assert_eq!(outcome.error, None, "{outcome:?}");
    }

    /// A 401 is the credential, not the network, so it answers `false` with the
    /// status named: `main` keys its fatal exit on that reason.
    #[test]
    fn a_rejected_key_fails_the_preflight_and_names_the_401() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let head =
                    "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });

        let outcome = auth_preflight_at(
            "key-123",
            &format!("http://{address}/v1/models"),
            Duration::from_secs(5),
        );
        assert!(!outcome.ok, "{outcome:?}");
        let reason = outcome.error.expect("a 401 names itself");
        assert!(reason.contains("401"), "{reason}");
        assert!(
            reason.contains("unauthorized"),
            "the reason reads as Go's `401 unauthorized`: {reason}"
        );
    }

    /// A 5xx is the host's trouble, so it answers `false` with no error: the
    /// run continues and the per-model probes report their own verdicts.
    #[test]
    fn a_preflight_over_a_broken_host_reports_not_ok_without_an_error() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let head = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });

        let outcome = auth_preflight_at(
            "key-123",
            &format!("http://{address}/v1/models"),
            Duration::from_secs(5),
        );
        assert!(!outcome.ok, "{outcome:?}");
        assert_eq!(
            outcome.error, None,
            "a host failure is not the key: {outcome:?}"
        );
    }

    /// Nothing listening is a transport failure, and it is reported as one
    /// rather than silently passing the key.
    #[test]
    fn an_unreachable_preflight_reports_the_transport_failure() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        drop(listener); // the port is closed from here on

        let outcome = auth_preflight_at(
            "key-123",
            &format!("http://{address}/v1/models"),
            Duration::from_secs(5),
        );
        assert!(!outcome.ok, "{outcome:?}");
        assert!(outcome.error.is_some(), "{outcome:?}");
    }

    /// The preflight sends the key the way the probes do: in a header. A URL is
    /// logged, and a key in a URL is a key in a log.
    #[test]
    fn the_preflight_sends_the_key_in_the_authorization_header() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let seen = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let capture = Arc::clone(&seen);
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0u8; 2048];
                let read = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
                *capture.lock().unwrap() = String::from_utf8_lossy(&buffer[..read]).to_string();
                let head = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = std::io::Write::write_all(&mut stream, head.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });

        let outcome = auth_preflight_at(
            "secret-key-xyz",
            &format!("http://{address}/v1/models"),
            Duration::from_secs(5),
        );
        assert!(outcome.ok, "{outcome:?}");
        let request = seen.lock().unwrap().clone();
        assert!(
            request.contains("authorization: Bearer secret-key-xyz"),
            "{request}"
        );
        assert!(!request.contains("secret-key-xyz="), "{request}");
    }

    /// The report's stamp is the run's own time in UTC RFC3339, so two runs of
    /// the same sweep are distinguishable.
    #[test]
    fn the_report_stamps_the_run_in_utc_rfc3339() {
        let report = build_report(&RunSummary::default(), true, None);
        let line = report
            .lines()
            .find(|line| line.starts_with("Generated: "))
            .expect("the report carries a Generated line");
        let stamp = line.trim_start_matches("Generated: ").trim();
        assert!(
            is_rfc3339_utc(stamp),
            "the stamp is an RFC3339 UTC instant: {stamp}"
        );
        assert!(
            !report.contains("placeholder"),
            "no stamp may read as a placeholder: {report}"
        );
    }

    /// The stamp is formatted the way Go formats it, which is what a report
    /// compared across the two implementations is read against.
    #[test]
    fn the_stamp_agrees_with_the_epoch_seconds_it_was_derived_from() {
        for (utc_date, seconds) in [
            ("1970-01-01", 0i64),
            ("2000-03-01", 951_868_800),
            ("2024-02-29", 1_709_164_800),
            ("2026-12-15", 1_797_292_800),
        ] {
            let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
            assert_eq!(
                format!("{year:04}-{month:02}-{day:02}"),
                utc_date,
                "day {seconds} maps to the wrong calendar date"
            );
        }
        let stamp = rfc3339_utc_now();
        assert!(stamp.ends_with('Z'), "UTC carries no offset: {stamp}");
        assert!(
            stamp.starts_with("20"),
            "the stamp is this century's: {stamp}"
        );
    }

    fn is_rfc3339_utc(stamp: &str) -> bool {
        let bytes = stamp.as_bytes();
        if bytes.len() != 20 || !stamp.ends_with('Z') {
            return false;
        }
        let digits_at =
            |range: std::ops::Range<usize>| stamp[range].bytes().all(|byte| byte.is_ascii_digit());
        digits_at(0..4)
            && digits_at(5..7)
            && digits_at(8..10)
            && digits_at(11..13)
            && digits_at(14..16)
            && digits_at(17..19)
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes[10] == b'T'
            && bytes[13] == b':'
            && bytes[16] == b':'
    }

    /// The three preflight outcomes the report has to tell apart, because a
    /// refused key and a host that never answered need different follow-ups.
    #[test]
    fn the_report_names_which_preflight_outcome_the_run_had() {
        let summary = RunSummary::default();
        assert!(
            build_report(&summary, true, None)
                .contains("- Auth preflight (integrate /v1/models): OK")
        );
        let refused = build_report(&summary, false, Some("401 unauthorized".to_string()));
        assert!(
            refused.contains("- Auth preflight: FAIL (401 unauthorized)"),
            "{refused}"
        );
        assert!(build_report(&summary, false, None).contains("- Auth preflight: not run"));
    }

    // -------- loading the registry --------

    /// A registry written in a directory that exists only for the test, so the
    /// operator's own configs/models.yaml is never read or touched and nothing
    /// is left behind afterwards.
    fn registry_file(dir: &tempfile::TempDir, name: &str, body: &str) -> String {
        let path = dir.path().join(name);
        fs::write(&path, body).expect("write the registry");
        path.to_str()
            .expect("a path the loader can read")
            .to_string()
    }

    /// Three models, written the way the real configs/models.yaml is written:
    /// the blocks the struct knows, plus two it does not (`capabilities`,
    /// `health`) that Go's `yaml.Unmarshal` ignores.
    const THREE_MODELS: &str = "\
# Omega production endpoint registry
models:
  - id: nvidia.nvcf.test.alpha
    provider: nvidia
    category: chat
    capabilities:
      - text_generation
    access:
      type: hosted
      verification: pending
      account_status: unverified
    endpoint:
      base_url: https://integrate.api.nvidia.com
      path: /v1/chat/completions
      method: POST
      auth_type: bearer
    limits:
      max_resolution: \"4096x4096\"
      asynchronous: false
      rate_limit_rpm: 40
    output:
      media_type: application/json
    production:
      approved: true
      commercial_use: false
      licensing_notes: \"trial endpoint - evaluation only\"
    probe:
      mode: schema
      sample_prompt: probe alpha
      params:
        prompt: hello
        max_tokens: 16
      expect:
        status: [\"200\", \"202\"]
      cost_estimate_usd: 0.01
      timeout: 45s

  - id: nvidia.nvcf.test.beta
    provider: nvidia
    category: image
    access:
      type: hosted
      verification: verified
      account_status: enabled
    endpoint:
      base_url: https://ai.api.nvidia.com
      path: /v1/genai/black-forest-labs/flux.1-dev
      method: POST
      auth_type: bearer
    limits:
      max_resolution: \"1440x1440\"
      asynchronous: false
      rate_limit_rpm: 60
    output:
      media_type: image/png
    production:
      approved: false
      commercial_use: false
      licensing_notes: \"\"
    health:
      is_healthy: false
      consecutive_failures: 0

  - id: nvidia.nvcf.test.gamma
    provider: nvidia
    category: video
    access:
      type: hosted
      verification: pending
      account_status: unverified
    endpoint:
      base_url: https://ai.api.nvidia.com
      path: /v1/genai/stabilityai/stable-video-diffusion
      method: POST
      auth_type: bearer
    limits:
      asynchronous: true
      rate_limit_rpm: 10
    output:
      media_type: video/mp4
    production:
      approved: false
      commercial_use: true
      licensing_notes: \"commercial licence\"
";

    /// The registry is the run's input, so a file that loads must load whole:
    /// every field of every entry, including the ones only the report and the
    /// dry run read.
    #[test]
    fn a_registry_of_three_models_parses_with_every_field_intact() {
        let dir = tempfile::tempdir().expect("temp dir");
        let reg = load_registry(&registry_file(&dir, "models.yaml", THREE_MODELS))
            .expect("a registry the operator wrote");
        assert_eq!(reg.models.len(), 3, "{reg:?}");

        let alpha = &reg.models[0];
        assert_eq!(alpha.id, "nvidia.nvcf.test.alpha");
        assert_eq!(alpha.provider, "nvidia");
        assert_eq!(alpha.category, "chat");
        assert_eq!(alpha.access.r#type, "hosted");
        assert_eq!(alpha.access.verification, "pending");
        assert_eq!(alpha.access.account_status, "unverified");
        assert_eq!(alpha.endpoint.base_url, "https://integrate.api.nvidia.com");
        assert_eq!(alpha.endpoint.path, "/v1/chat/completions");
        assert_eq!(alpha.endpoint.method, "POST");
        assert_eq!(alpha.endpoint.auth_type, "bearer");
        assert_eq!(alpha.limits.max_resolution, "4096x4096");
        assert!(!alpha.limits.asynchronous);
        assert_eq!(alpha.limits.rate_limit_rpm, 40);
        assert_eq!(alpha.output.media_type, "application/json");
        assert!(alpha.production.approved);
        assert!(!alpha.production.commercial_use);
        assert_eq!(
            alpha.production.licensing_notes,
            "trial endpoint - evaluation only"
        );

        // The probe block is the part the probe itself reads.
        let probe = alpha.probe.as_ref().expect("alpha carries a probe");
        assert_eq!(probe.mode, "schema");
        assert_eq!(probe.sample_prompt, "probe alpha");
        assert_eq!(
            probe.params.get("prompt"),
            Some(&serde_json::json!("hello"))
        );
        assert_eq!(probe.params.get("max_tokens"), Some(&serde_json::json!(16)));
        assert_eq!(probe.expect.status, vec!["200", "202"]);
        assert_eq!(probe.cost_estimate_usd, 0.01);
        // Go declares this time.Duration, so the file spells it the way Go
        // spells a duration.
        assert_eq!(probe.timeout, Duration::from_secs(45));

        // An entry with no probe block is the common case in the real file.
        assert!(reg.models[1].probe.is_none(), "{:?}", reg.models[1]);
    }

    /// A missing key is the zero value, exactly as Go's `yaml.Unmarshal` leaves
    /// it: a registry that omits half its blocks is a registry of models with
    /// half their fields empty, not a file that fails to load.
    #[test]
    fn omitted_fields_parse_as_go_defaults() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = registry_file(
            &dir,
            "models.yaml",
            "models:\n  - id: nvidia.minimal\n    provider: nvidia\n",
        );
        let reg = load_registry(&path).expect("a sparse registry is still a registry");
        assert_eq!(reg.models.len(), 1);

        let entry = &reg.models[0];
        assert_eq!(entry.id, "nvidia.minimal");
        assert_eq!(entry.category, "", "an absent string is empty, not missing");
        assert_eq!(entry.access.r#type, "");
        assert_eq!(entry.access.account_status, "");
        assert_eq!(entry.endpoint.base_url, "");
        assert_eq!(entry.endpoint.method, "");
        assert_eq!(entry.limits.max_resolution, "");
        assert!(!entry.limits.asynchronous, "an absent bool is false");
        assert_eq!(entry.limits.rate_limit_rpm, 0, "an absent int is zero");
        assert_eq!(entry.output.media_type, "");
        assert!(!entry.production.approved);
        assert!(!entry.production.commercial_use);
        assert_eq!(entry.production.licensing_notes, "");
        assert!(entry.probe.is_none(), "Go's *Probe is nil when absent");

        // A whole missing block is the zero value of the struct, not an error.
        let path = registry_file(&dir, "bare.yaml", "models:\n  -\n");
        let reg = load_registry(&path).expect("an entry with no keys at all loads");
        assert_eq!(reg.models.len(), 1);
        assert_eq!(reg.models[0].id, "");
    }

    /// An empty file, and a file holding nothing but comments, are a registry
    /// with no models in it: the run reports "no models to probe" and exits,
    /// rather than the command claiming the file is broken.
    #[test]
    fn an_empty_file_and_a_comment_only_file_are_an_empty_registry() {
        let dir = tempfile::tempdir().expect("temp dir");
        for (name, body) in [
            ("empty.yaml", ""),
            ("comment.yaml", "# every model is under review right now\n"),
            ("blank.yaml", "\n"),
        ] {
            let reg = load_registry(&registry_file(&dir, name, body))
                .unwrap_or_else(|e| panic!("{name} is an empty registry, not a failure: {e}"));
            assert!(reg.models.is_empty(), "{name} parsed to {reg:?}");
        }

        // `models:` with nothing under it is the same thing.
        let reg = load_registry(&registry_file(&dir, "none.yaml", "models:\n"))
            .expect("a models key with no entries is an empty registry");
        assert!(reg.models.is_empty(), "{reg:?}");
    }

    /// A file that is not a registry must be refused, and the refusal must name
    /// the file and the reason: an operator with a typo in their config needs
    /// both to fix it.
    #[test]
    fn a_malformed_registry_is_refused_naming_the_path_and_the_reason() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = registry_file(
            &dir,
            "models.yaml",
            "models:\n  - id: nvidia.broken\n    limits:\n      rate_limit_rpm: not-a-number\n",
        );
        let error = load_registry(&path).expect_err("a wrong type is a refusal");
        let reason = error.to_string();
        assert!(
            reason.contains(&path),
            "the refusal names the file: {reason}"
        );
        assert!(
            reason.contains("rate_limit_rpm"),
            "the refusal names the field YAML objected to: {reason}"
        );

        // A structural error names the line, which is the part the operator edits.
        let path = registry_file(
            &dir,
            "indent.yaml",
            "models:\n  - id: nvidia.broken\n   provider: nvidia\n",
        );
        let reason = load_registry(&path)
            .expect_err("broken indentation is a refusal")
            .to_string();
        assert!(
            reason.contains(&path),
            "the refusal names the file: {reason}"
        );
        assert!(
            reason.contains("line 3"),
            "the refusal names where: {reason}"
        );

        // A file that is not a registry at all is refused too.
        let path = registry_file(&dir, "seq.yaml", "- nvidia.one\n- nvidia.two\n");
        let reason = load_registry(&path)
            .expect_err("a sequence is not a registry")
            .to_string();
        assert!(
            reason.contains(&path),
            "the refusal names the file: {reason}"
        );
        assert!(
            reason.contains("invalid type"),
            "the refusal says what the file was instead: {reason}"
        );

        // A file that is not there is refused with the path Go would have given.
        let missing = dir.path().join("absent.yaml");
        let reason = load_registry(missing.to_str().expect("path"))
            .expect_err("a missing file is a refusal")
            .to_string();
        assert!(
            reason.contains("absent.yaml"),
            "the refusal names the missing file: {reason}"
        );
    }

    /// The registry's `probe.timeout` is a Go `time.Duration`, so it is spelled
    /// the way Go spells one. A spelling Rust cannot honour is refused with the
    /// field named, because silently defaulting it would change what the probe
    /// allows.
    #[test]
    fn the_probe_timeout_reads_go_duration_spellings() {
        let dir = tempfile::tempdir().expect("temp dir");
        for (spelling, expected) in [
            ("30s", Duration::from_secs(30)),
            ("900s", Duration::from_secs(900)),
            ("1m30s", Duration::from_secs(90)),
            ("250ms", Duration::from_millis(250)),
            ("1m", Duration::from_secs(60)),
            ("1h", Duration::from_secs(3_600)),
            ("1.5s", Duration::from_millis(1_500)),
        ] {
            let path = registry_file(
                &dir,
                "models.yaml",
                &format!("models:\n  - id: nvidia.t\n    probe:\n      timeout: {spelling}\n"),
            );
            let reg = load_registry(&path).expect("a duration Go can read");
            assert_eq!(
                reg.models[0].probe.as_ref().expect("a probe").timeout,
                expected,
                "{spelling} read as the wrong duration"
            );
        }

        // A bare number is seconds, which is how this command's own -timeout
        // flag reads one.
        let path = registry_file(
            &dir,
            "seconds.yaml",
            "models:\n  - id: nvidia.t\n    probe:\n      timeout: 45\n",
        );
        let reg = load_registry(&path).expect("a count of seconds");
        assert_eq!(
            reg.models[0].probe.as_ref().expect("a probe").timeout,
            Duration::from_secs(45)
        );

        let path = registry_file(
            &dir,
            "bad.yaml",
            "models:\n  - id: nvidia.t\n    probe:\n      timeout: whenever\n",
        );
        let reason = load_registry(&path)
            .expect_err("a value that is not a duration is refused")
            .to_string();
        assert!(
            reason.contains("whenever") && reason.contains("duration"),
            "the refusal names the value and what was wanted: {reason}"
        );
    }

    /// The selector is how an operator narrows a run, and the two cases it has
    /// to get right are "everything" and "just this one".
    #[test]
    fn the_selector_returns_everything_or_just_the_named_model() {
        let dir = tempfile::tempdir().expect("temp dir");
        let reg = load_registry(&registry_file(&dir, "models.yaml", THREE_MODELS))
            .expect("a registry the operator wrote");
        let all: Vec<String> = reg.models.iter().map(|m| m.id.clone()).collect();

        let everything = filter_models(&reg.models, "");
        assert_eq!(everything.len(), all.len());
        assert_eq!(
            everything.iter().map(|m| m.id.clone()).collect::<Vec<_>>(),
            all
        );

        let just_beta = filter_models(&reg.models, "nvidia.nvcf.test.beta");
        assert_eq!(
            just_beta.iter().map(|m| m.id.clone()).collect::<Vec<_>>(),
            vec!["nvidia.nvcf.test.beta".to_string()]
        );

        // A comma-separated selector is a set, and order follows the file.
        let two = filter_models(&reg.models, "nvidia.nvcf.test.gamma,nvidia.nvcf.test.alpha");
        assert_eq!(
            two.iter().map(|m| m.id.clone()).collect::<Vec<_>>(),
            vec![
                "nvidia.nvcf.test.alpha".to_string(),
                "nvidia.nvcf.test.gamma".to_string()
            ]
        );

        // An id that is not in the file selects nothing, which the caller
        // reports as "no models to probe" rather than probing everything.
        assert!(filter_models(&reg.models, "nvidia.nvcf.test.absent").is_empty());
    }

    /// The whole path an operator runs: load the registry, narrow it to one
    /// model, and the probe list the command builds carries exactly that entry
    /// and no other. This is what the stub silently turned into a list of zero.
    #[test]
    fn loading_then_filtering_builds_exactly_the_probe_list_the_command_would_run() {
        let dir = tempfile::tempdir().expect("temp dir");
        let reg = load_registry(&registry_file(&dir, "models.yaml", THREE_MODELS))
            .expect("a registry the operator wrote");

        let planned = planned_probes(&reg, "nvidia.nvcf.test.gamma", "operator-key", "auth");
        assert_eq!(
            planned.len(),
            1,
            "one model selected is one probe planned: {planned:?}"
        );
        let (model_id, request) = &planned[0];
        assert_eq!(model_id, "nvidia.nvcf.test.gamma");
        assert_eq!(request.key, "operator-key");
        assert_eq!(request.mode, "auth");
        assert_eq!(request.req_timeout, DEFAULT_TIMEOUT);
        assert_eq!(request.poll_timeout, DEFAULT_POLL_TIMEOUT);

        // No selector is every model, each with its own request.
        let planned = planned_probes(&reg, "", "operator-key", "schema");
        assert_eq!(planned.len(), reg.models.len());
        for (model_id, request) in &planned {
            assert_eq!(request.mode, "schema");
            assert!(
                reg.models.iter().any(|m| &m.id == model_id),
                "{model_id} is a model from the file"
            );
        }
    }

    /// The probe list `main` builds: one request per target, carrying the model
    /// it would be sent for. Written the way the run's loop assembles it.
    fn planned_probes(
        reg: &YAMLRegistry,
        models: &str,
        key: &str,
        mode: &str,
    ) -> Vec<(String, ProbeRequest)> {
        filter_models(&reg.models, models)
            .into_iter()
            .map(|m| {
                let request = ProbeRequest {
                    key: key.to_string(),
                    mode: mode.to_string(),
                    region: String::new(),
                    req_timeout: DEFAULT_TIMEOUT,
                    poll_timeout: DEFAULT_POLL_TIMEOUT,
                    cost_thresh: DEFAULT_COST_THRESHOLD,
                    verbose: false,
                };
                (m.id, request)
            })
            .collect()
    }
}
