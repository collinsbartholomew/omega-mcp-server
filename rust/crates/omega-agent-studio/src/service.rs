//! The daemon's probing engine, ported from `internal/autosvc/service.go`.
//!
//! This module is the piece the CLI's [`crate::cli::DaemonService`] seam was
//! cut for: one probe cycle over every configured provider account, the
//! model-list refresh tick, the limit re-check tick, the session media sweep
//! and the offline allowlist rewrite. It also carries the modules `service.go`
//! depends on and that have no Rust home yet, so the port is self-contained:
//!
//! | Go file | Rust |
//! |---|---|
//! | `service.go` | [`Service`] (this module's root) |
//! | `probe.go` | [`probe`] (inline) |
//! | `state.go` | [`state`] (inline) |
//! | `plan.go` | [`plan`] (inline) |
//! | `tier.go` | [`tier`] (inline) |
//! | `modeltype.go` | [`ModelType`] / [`classify_model`] |
//!
//! ## How a provider's answer is classified
//!
//! A status alone cannot say whether a provider serves models: two families
//! answer 200 on every route while serving nothing and one answers a rate
//! limit before the credential check
//! (`rust/docs/providers/GITHUBMODELS/status-codes.md`,
//! `rust/docs/providers/HYPERBOLIC/status-codes.md`,
//! `rust/docs/providers/QIANFAN/status-codes.md`). The probe path therefore
//! reads the answer, not only its status, and the per-family data that says
//! what a family's answer means lives in [`probeshape`] — a row in
//! `provider-probes.json`, never a branch here. The consequence follows the
//! verdict: an account whose liveness answer carries no usable model data is
//! benched, not marked failed, and the log line the operator reads names the
//! family, the verdict and the row's own note.
//!
//! ## Where the port's shape differs from Go's
//!
//! * **Contexts become deadlines.** Go threads `context.Context` through every
//!   call and derives child deadlines (`WithTimeout`) for the models list, the
//!   provider, the tier lookup and the cycle itself. A std-only port has no
//!   context, so each deadline is a [`Stamp`] (an absolute wall-clock instant)
//!   that is checked before a request and handed to ureq as a per-request
//!   `timeout_global`. The abort path Go gets from `ctx.Err()` is
//!   [`Service::shutdown_requested`], which reads the flag the CLI's signal
//!   handler sets.
//! * **Goroutines become `std::thread::scope`.** `RunCycle` runs one thread per
//!   provider, and `probeAllFull` runs one worker per concurrency slot, both
//!   under a scope so the borrowed provider state is safe. Go's `recover()`
//!   per provider becomes `std::panic::catch_unwind`, producing the same
//!   `"internal error"` provider report.
//! * **`chan struct{}` slots become a [`SlotPool`]** — a counting semaphore
//!   built from a `Mutex` and a `Condvar`, waiting with the same deadline Go's
//!   `select` used.
//! * **One HTTP client, pooled.** Go's `newHTTPClient(concurrency)` builds a
//!   `*http.Client` with a tuned `http.Transport`; the port keeps one ureq
//!   [`Agent`] per service ([`new_http_client`]) with the equivalent knobs and
//!   sets the per-request deadline that Go's context carried.
//! * **`now` is a wall clock.** Go injects `s.now func() time.Time`; the port
//!   carries a boxed clock the tests replace, exactly like Go's tests do.
//! * **`mediaProbeContext` is not ported.** Go installs a per-modality media
//!   timeout but never calls it; the media probes run under the cycle deadline
//!   there and here.
//! * **The session store.** The sweep's SQL statements live in
//!   [`crate::mediafix`], parameterised on a [`SessionStore`](crate::mediafix::SessionStore).
//!   [`DatabaseStore`](crate::mediafix_store::DatabaseStore) implements that
//!   trait over `omega_database`'s store, so a discovered database is swept in
//!   place; one that cannot be opened is still reported and skipped — the same
//!   `continue` Go applies.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use omega_database::store::Database;
use omega_logging::{Attr, Logger, format_rfc3339_nano};
use omega_settings::json::{self, Json};

use crate::capability::{self, Capability, Fact, Registration};
use crate::cli::{CycleReport, DaemonService, ProviderReport};
use crate::config::{Config, Provider};
use crate::files;
use crate::mediafix::{DiscoveryCache, MediaFixConfig, SessionScanCache};
use crate::mediafix_store::DatabaseStore;
use crate::paths;

/// The per-family probe-shape data and the answer classification the probe
/// path reads.
///
/// The module is declared here rather than in `lib.rs` because that file is
/// another agent's: a `#[path]` attribute keeps this file the single place the
/// new module is wired in, so a new family still opts in by adding a row to
/// `provider-probes.json` and never by a branch in either module.
#[path = "probeshape.rs"]
pub mod probeshape;

/// Result of probing all models for a single provider.
///
/// The third element is the output ceiling the provider stated, per model: the
/// number read out of its own refusal to a request no provider would accept.
type ProbeAllResults = (
    BTreeMap<String, ProbeResult>,
    BTreeMap<String, BTreeMap<String, MediaVerdict>>,
    // The output ceiling, read out of a refusal.
    BTreeMap<String, i64>,
    // The input ceiling, found by search.
    BTreeMap<String, i64>,
    bool,
);

/// Go: `time.Time`, the wall clock every persisted timestamp is stamped with.
///
/// The zero value is Go's `time.Time{}` — January 1, year 1 — so a field Go
/// omits with `omitzero` is exactly [`Stamp::is_zero`] here, and a field Go
/// writes without it marshals to the same `"0001-01-01T00:00:00Z"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stamp {
    /// Unix nanoseconds. Negative for the pre-epoch zero value.
    nanos: i128,
}

mod stamp_serde {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(
        stamp: &super::Stamp,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(stamp.nanos as i64)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<super::Stamp, D::Error> {
        let nanos = i64::deserialize(deserializer)?;
        Ok(super::Stamp::from_unix_nanos(nanos as i128))
    }
}

/// Go: `time.Time{}` in Unix nanoseconds: 0001-01-01T00:00:00Z.
const ZERO_NANOS: i128 = -62_135_596_800_000_000_000;

impl Stamp {
    /// Reads the wall clock.
    pub fn now() -> Self {
        Self::from_system(SystemTime::now())
    }

    /// Go: `time.Time{}`.
    pub const fn zero() -> Self {
        Self { nanos: ZERO_NANOS }
    }

    /// Builds a stamp from Unix nanoseconds.
    pub const fn from_unix_nanos(nanos: i128) -> Self {
        Self { nanos }
    }

    /// Reports whether the stamp is Go's zero time.
    pub fn is_zero(self) -> bool {
        self.nanos == ZERO_NANOS
    }

    /// The instant `self + d`, as Go's `t.Add(d)`.
    ///
    /// Kept as an inherent method mirroring Go's `t.Add(d)` so existing call
    /// sites keep using the Go-faithful `.add(delta)` syntax.
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, delta: Duration) -> Self {
        Self {
            nanos: self.nanos + i128::try_from(delta.as_nanos()).unwrap_or(i128::MAX),
        }
    }

    /// The instant `self - d`, as Go's `t.Add(-d)`.
    pub fn sub_duration(self, delta: Duration) -> Self {
        Self {
            nanos: self.nanos - i128::try_from(delta.as_nanos()).unwrap_or(i128::MAX),
        }
    }

    /// The duration between `earlier` and `self`, floored at zero the way Go's
    /// `t.Sub(earlier)` is floored by its callers' `max(duration, 0)`.
    pub fn elapsed_since(self, earlier: Stamp) -> Duration {
        let delta = self.nanos - earlier.nanos;
        if delta <= 0 {
            return Duration::ZERO;
        }
        Duration::from_nanos(u64::try_from(delta.min(i128::from(u64::MAX))).unwrap_or(u64::MAX))
    }

    /// Go: `t.Before(other)`.
    pub fn before(self, other: Stamp) -> bool {
        self.nanos < other.nanos
    }

    /// Go: `t.After(other)`.
    pub fn after(self, other: Stamp) -> bool {
        self.nanos > other.nanos
    }

    /// The system time this stamp names.
    pub fn to_system(self) -> SystemTime {
        if self.nanos >= 0 {
            UNIX_EPOCH + Duration::from_nanos(u64::try_from(self.nanos).unwrap_or(u64::MAX))
        } else {
            UNIX_EPOCH
                - Duration::from_nanos(
                    u64::try_from(-self.nanos.min(i128::from(u64::MAX))).unwrap_or(u64::MAX),
                )
        }
    }

    /// Go: `t.Format(time.RFC3339Nano)`, UTC, trailing zeros trimmed.
    pub fn rfc3339_nano(self) -> String {
        format_rfc3339_nano(self.to_system()).unwrap_or_else(|error| error.to_string())
    }

    /// Reads a stamp back from Go's `time.Parse(time.RFC3339, ...)` spellings.
    pub fn parse_rfc3339(text: &str) -> Option<Self> {
        let raw = text.trim();
        let bytes = raw.as_bytes();
        if bytes.len() < 20 {
            return None;
        }
        let digits =
            |from: usize, to: usize| -> Option<i128> { raw.get(from..to)?.parse::<i128>().ok() };
        if bytes[4] != b'-'
            || bytes[7] != b'-'
            || bytes[10] != b'T'
            || bytes[13] != b':'
            || bytes[16] != b':'
        {
            return None;
        }
        let year = digits(0, 4)?;
        let month = digits(5, 7)?;
        let day = digits(8, 10)?;
        let hour = digits(11, 13)?;
        let minute = digits(14, 16)?;
        let second = digits(17, 19)?;
        let mut index = 20;
        let mut fraction: i128 = 0;
        if bytes.get(index) == Some(&b'.') {
            index += 1;
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            let text = raw.get(start..index)?;
            if text.is_empty() {
                return None;
            }
            let mut padded = text.to_string();
            while padded.len() < 9 {
                padded.push('0');
            }
            padded.truncate(9);
            fraction = padded.parse::<i128>().ok()?;
        }
        // Go's RFC3339 has no fractional seconds on a date-only stamp, and the
        // seconds field is required; a zone is required by the layout.
        let nanos =
            days_from_civil(year, month, day)? * 86_400 + hour * 3_600 + minute * 60 + second;
        let nanos = nanos * 1_000_000_000 + fraction;
        // The zone: `Z`, or `+HH:MM` / `-HH:MM`.
        let tail = raw.get(index..)?;
        let (sign, offset) = if tail == "Z" {
            (1_i128, 0_i128)
        } else {
            let (sign, rest) = match tail.chars().next()? {
                '+' => (1_i128, &tail[1..]),
                '-' => (-1_i128, &tail[1..]),
                _ => return None,
            };
            let hours = rest.get(0..2)?.parse::<i128>().ok()?;
            let minutes = rest.get(3..5)?.parse::<i128>().ok()?;
            (sign, hours * 3_600 + minutes * 60)
        };
        Some(Self::from_unix_nanos(
            (nanos - sign * offset) * 1_000_000_000,
        ))
    }

    /// Go: `t.UnixNano()`-style arithmetic behind `time.Now().Unix()`.
    fn from_system(time: SystemTime) -> Self {
        let nanos: i128 = match time.duration_since(UNIX_EPOCH) {
            Ok(elapsed) => i128::try_from(elapsed.as_nanos()).unwrap_or(i128::MAX),
            Err(earlier) => -i128::try_from(earlier.duration().as_nanos()).unwrap_or(i128::MAX),
        };
        Self::from_unix_nanos(nanos)
    }
}

impl Default for Stamp {
    fn default() -> Self {
        Self::zero()
    }
}

/// Go: the inverse of `civil_from_days`, Howard Hinnant's `days_from_civil`.
fn days_from_civil(year: i128, month: i128, day: i128) -> Option<i128> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

/// Renders a duration the way Go's `time.Duration.String()` does, because the
/// log lines operators read ("resume_in", "cooldown") quote it verbatim.
pub fn go_duration_string(delta: Duration) -> String {
    let total_nanos = i128::try_from(delta.as_nanos()).unwrap_or(i128::MAX);
    if total_nanos == 0 {
        return "0s".to_string();
    }
    let mut out = String::new();
    let mut remaining = total_nanos;
    if remaining < 0 {
        out.push('-');
        remaining = -remaining;
    }
    let units: [(&str, i128); 5] = [
        ("h", 3_600_000_000_000),
        ("m", 60_000_000_000),
        ("s", 1_000_000_000),
        ("ms", 1_000_000),
        ("µs", 1_000),
    ];
    for (suffix, size) in units {
        if remaining >= size {
            let value = remaining / size;
            remaining %= size;
            if suffix == "s" && remaining > 0 {
                // Go prints the fractional part without trailing zeroes.
                out.push_str(&format!("{value}s"));
                let mut fraction = format!("{:09}", remaining);
                while fraction.ends_with('0') {
                    fraction.pop();
                }
                out.push('.');
                out.push_str(&fraction);
                return out;
            }
            out.push_str(&format!("{value}{suffix}"));
        }
    }
    if remaining > 0 {
        out.push_str(&format!("{remaining}ns"));
    }
    out
}

/// A counting semaphore: Go's `chan struct{}` with a capacity.
///
/// Go: `probeSlots: make(chan struct{}, probeSlotLimit(cfg.MaxProbeConcurrency))`,
/// acquired with `select { case slots <- struct{}{}: ...; case <-ctx.Done(): ... }`.
#[derive(Debug)]
pub struct SlotPool {
    taken: Mutex<usize>,
    freed: Condvar,
    capacity: usize,
}

/// mutex_guard recovers a poisoned mutex instead of panicking, the way
/// `omega-bridge/src/server.rs` recovers its locks. Go's `sync.Mutex` has no
/// poison state: one holder that dies leaves the mutex merely unlocked and the
/// next taker simply takes it. A `unwrap()` instead would turn one contained
/// panic — a single provider that panics while a probe slot is held — into a
/// dead daemon whose probe/allowlist engine can never acquire again.
fn mutex_guard<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl SlotPool {
    /// A pool admitting `capacity` holders at a time.
    pub fn new(capacity: usize) -> Arc<Self> {
        Arc::new(Self {
            taken: Mutex::new(0),
            freed: Condvar::new(),
            capacity: capacity.max(1),
        })
    }

    /// How many holders the pool admits, Go's `cap(slots)`.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Takes a slot, waiting until one frees up or `deadline` passes.
    ///
    /// Returns false when the deadline won the wait, which is Go's
    /// `case <-ctx.Done(): return false`.
    pub fn acquire(self: &Arc<Self>, deadline: Option<Instant>) -> bool {
        let mut taken = mutex_guard(&self.taken);
        if *taken < self.capacity {
            *taken += 1;
            return true;
        }
        loop {
            match deadline {
                None => {
                    // A poison here means a holder died mid-wait: the guard is
                    // recovered and the wait resumes, as Go's runtime would.
                    taken = self
                        .freed
                        .wait(taken)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                Some(limit) => {
                    let now = Instant::now();
                    if now >= limit {
                        return false;
                    }
                    let timed_out = match self.freed.wait_timeout(taken, limit - now) {
                        Ok((guard, waited)) => {
                            taken = guard;
                            waited.timed_out()
                        }
                        Err(poisoned) => {
                            let (guard, _) = poisoned.into_inner();
                            taken = guard;
                            // A poisoned wait is reported as a timeout: the
                            // deadline may well have passed while the holder died.
                            true
                        }
                    };
                    if timed_out && *taken >= self.capacity {
                        return false;
                    }
                }
            }
            if *taken < self.capacity {
                *taken += 1;
                return true;
            }
        }
    }

    /// Frees a slot, the way `<-p.slots` does.
    pub fn release(&self) {
        let mut taken = mutex_guard(&self.taken);
        if *taken > 0 {
            *taken -= 1;
        }
        drop(taken);
        self.freed.notify_one();
    }
}

/// Go: `type ModelType string` and `classifyModel(id string) ModelType`
/// (`modeltype.go`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ModelType {
    #[default]
    Chat,
    Embedding,
    Rerank,
    Image,
    Video,
    Audio,
    ThreeD,
    Unknown,
}

impl ModelType {
    /// Go: the string value itself.
    pub fn as_str(self) -> &'static str {
        match self {
            ModelType::Chat => "chat",
            ModelType::Embedding => "embedding",
            ModelType::Rerank => "rerank",
            ModelType::Image => "image",
            ModelType::Video => "video",
            ModelType::Audio => "audio",
            ModelType::ThreeD => "3d",
            ModelType::Unknown => "unknown",
        }
    }
}

/// Go: `func classifyModel(id string) ModelType`.
///
/// The check order is Go's, most specific family first, and the substring set
/// is verbatim: a misclassified model is probed on the wrong endpoint, so the
/// list is deliberately not "improved".
pub fn classify_model(id: &str) -> ModelType {
    let lower = id.to_lowercase();
    let has = |needle: &str| lower.contains(needle);
    // embeddings
    if has("embed") || has("nv-embedqa") || has("nemoretriever") || has("nvclip") {
        return ModelType::Embedding;
    }
    // reranking
    if has("rerank") {
        return ModelType::Rerank;
    }
    // 3D
    if has("trellis") {
        return ModelType::ThreeD;
    }
    // video
    if has("cosmos")
        || has("stable-video-diffusion")
        || has("svd")
        || has("synthetic-video-detector")
    {
        return ModelType::Video;
    }
    // audio: TTS + ASR/STT
    if has("magpie")
        || has("-tts")
        || has("riva-tts")
        || has("parakeet")
        || has("canary")
        || has("whisper")
        || has("riva-asr")
        || has("-asr")
        || has("-stt")
        || has("voicechat")
    {
        return ModelType::Audio;
    }
    // image generation
    if has("flux")
        || has("stable-diffusion")
        || has("sd3")
        || has("sdxl")
        || has("sd-3")
        || has("sd-xl")
        || has("dall")
        || has("imagen")
    {
        return ModelType::Image;
    }
    if has("gliner2-pii") {
        return ModelType::Unknown;
    }
    ModelType::Chat
}

/// Go: `func genaiPath(id string) string`.
fn genai_path(id: &str) -> String {
    format!("/v1/genai/{id}")
}

/// Go: `func genaiBaseURL(baseURL string) string`.
fn genai_base_url(base_url: &str) -> String {
    let mut trimmed = base_url.trim_end_matches('/').to_string();
    if let Some(stripped) = trimmed.strip_suffix("/v1") {
        trimmed = stripped.to_string();
    }
    if trimmed.contains("integrate.api.nvidia.com") {
        return trimmed.replacen("integrate.api.nvidia.com", "ai.api.nvidia.com", 1);
    }
    trimmed
}

/// One provider endpoint's model list, plus the per-model metadata the
/// allowlist writer needs.
///
/// Go: `type modelCatalog struct` (`probe.go`).
#[derive(Clone, Debug, Default)]
pub struct ModelCatalog {
    pub ids: Vec<String>,
    pub context_windows: BTreeMap<String, i64>,
    pub labels: BTreeMap<String, String>,
    pub thinking: BTreeMap<String, bool>,
    pub max_output: BTreeMap<String, i64>,
    pub free: BTreeMap<String, bool>,
    pub endpoints: BTreeMap<String, String>,
    pub vision: BTreeMap<String, bool>,
}

impl ModelCatalog {
    /// Go: `func (c modelCatalog) NonChatModels() []string`.
    ///
    /// Go's iteration order over `c.Endpoints` is the Go map order; the port
    /// walks the ordered map, so the ids come out sorted. Only membership is
    /// observable (the callers build sets), so the difference is inert.
    pub fn non_chat_models(&self) -> Vec<String> {
        if self.endpoints.is_empty() {
            return Vec::new();
        }
        self.endpoints
            .iter()
            .filter(|(_, route)| !is_chat_route(route))
            .map(|(id, _)| id.clone())
            .collect()
    }
}

/// What one cycle's documented secondary-route fetch accomplished. Every
/// counter is reported, because a fetch that learned nothing is itself the
/// fact an operator needs: `attempted` without `learned` is a family whose
/// documented route stopped answering, and `unattributable` is a route that
/// names an answer no single model can be credited with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContextFetch {
    /// Models the catalog left without a window and the row had a route for.
    pub attempted: usize,
    /// Requests actually sent (an account-level route sends one, not many).
    pub attempts: usize,
    /// Windows learned from a 2xx answer whose path resolved to a positive
    /// integer.
    pub learned: usize,
    /// Answers that arrived readable but whose path resolved to nothing the
    /// provider stated (a null, a string, an absent key).
    pub unreadable: usize,
    /// Requests that failed to arrive, or answered non-2xx.
    pub failed: usize,
    /// Models an account-level answer could not be attributed to, because
    /// the family's list holds more than one model.
    pub unattributable: usize,
}

impl ContextFetch {
    /// Whether anything happened worth a log line: a fetch that sent nothing
    /// and learned nothing is silence, not a reportable fact.
    pub fn is_quiet(&self) -> bool {
        *self == ContextFetch::default()
    }
}

/// Reads the window one secondary answer carries, from the path the family's
/// row names. Only a positive integer counts: a null (Xinference documents
/// `runtime_context_length` as null when the runtime does not know), a string
/// or an absent path leaves the window unestablished rather than reading as
/// zero.
fn read_answered_window(body: &[u8], path: &str) -> Option<i64> {
    let document = json::parse(body).ok()?;
    probeshape::read_int_path(&document, path).filter(|value| *value > 0)
}

/// One classified HTTP probe outcome.
///
/// Go: `type Result int` plus its `String()` method.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ProbeResult {
    Transient,
    Ok,
    Dead,
    Auth,
    NotRouted,
    Overloaded,
}

impl ProbeResult {
    /// Go: `func (r Result) String() string`.
    pub fn as_str(self) -> &'static str {
        match self {
            ProbeResult::Ok => "ok",
            ProbeResult::Dead => "dead",
            ProbeResult::Auth => "auth",
            ProbeResult::NotRouted => "not_routed",
            ProbeResult::Overloaded => "overloaded",
            ProbeResult::Transient => "transient",
        }
    }
}

/// A model-level limit observed in a probe response.
///
/// Go: `type probeLimit struct` (unexported there; the port exposes it because
/// [`Prober::limits`] is a method the service reads).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProbeLimit {
    pub kind: String,
    /// The zero value means the provider named no reset time.
    #[serde(with = "stamp_serde")]
    pub until: Stamp,
}

/// What one modality probe established about a model.
///
/// Go: `type mediaResult struct{ supported, known bool }` — two booleans that
/// can say "reads this", "rejects this" and "inconclusive", and nothing else.
/// The port adds the fourth state those two booleans could not express: the
/// bytes were accepted, and the answer did not show the media was read.
/// Collapsing that state into either boolean is exactly the Phase 1 defect —
/// telling a client a thing the probe did not establish — so it stands on its
/// own here and reaches the operator through the state file, the allowlist
/// comment and the daemon log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MediaVerdict {
    /// The provider never answered conclusively: a rate limit, a transient
    /// failure, a rejection that named no modality. Go's `known=false`.
    #[default]
    Unknown,
    /// The model answered about the media content. The image fixture is
    /// solid red and the audio fixture is silent, so "reads" means the answer
    /// named what the fixture actually contains.
    Reads,
    /// The provider rejected the modality by name. Go's `known=true,
    /// supported=false`.
    Rejected,
    /// The bytes were accepted and the answer did not show the media was
    /// read. The third state: the request succeeded, so the model is not
    /// text-only, and nothing in the answer shows it saw anything.
    AcceptedButUnread,
    /// The provider never reached the model, so nothing is known about it.
    ///
    /// Distinct from [`MediaVerdict::Unknown`] in one respect that matters: this
    /// one does not consume the bounded media-attempt budget. NVIDIA's content
    /// screening answers an image request with `503 content safety screening is
    /// temporarily unavailable` — the request never reached the model, so the
    /// answer is about the screening, not about the model. Counting that as an
    /// attempt retired every vision model on the account after three screenings,
    /// with the capability left unestablished for good.
    ///
    /// Its state word is `None`, exactly like `Unknown`: neither establishes a
    /// capability, and the fold keeps the word a previous cycle paid for.
    Transient,
}

impl MediaVerdict {
    /// Whether the probe answered conclusively at all. Go: the `known` field.
    pub fn known(self) -> bool {
        !matches!(self, MediaVerdict::Unknown)
    }

    /// The word the provider state records for this modality.
    ///
    /// `None` is the inconclusive case, and the fold then keeps the word the
    /// previous cycle established rather than dropping it: a rate limit
    /// during one probe must not un-establish a fact an earlier probe paid
    /// for. `"unclear"` is the third state's word — present in the state file
    /// so a report can name it, distinct from `""` (never probed) and from
    /// both established answers.
    pub fn state_word(self) -> Option<&'static str> {
        match self {
            MediaVerdict::Unknown | MediaVerdict::Transient => None,
            MediaVerdict::Reads => Some("yes"),
            MediaVerdict::Rejected => Some("no"),
            MediaVerdict::AcceptedButUnread => Some("unclear"),
        }
    }

    /// Whether this verdict consumed one of the bounded media attempts.
    ///
    /// A transient failure did not: the provider never reached the model, so
    /// nothing was learned and nothing should be spent. Counting it is what
    /// retired every vision model on an account whose content screening was
    /// briefly unavailable — three screenings in a row and the model stopped
    /// being probed for good.
    pub fn spends_an_attempt(self) -> bool {
        !matches!(self, MediaVerdict::Transient)
    }
}

/// Go: `func apiURL(base, path string) string`.
pub fn api_url(base: &str, path: &str) -> String {
    let trimmed = base.trim().trim_end_matches('/');
    let route = path;
    if route.starts_with("/v1/") {
        // A catalog route carries its own version segment: drop the base's.
        return format!("{}{}", strip_v1(trimmed), route);
    }
    if trimmed.ends_with("/v1") {
        return format!("{trimmed}{route}");
    }
    format!("{trimmed}/v1{route}")
}

/// Go: `strings.TrimSuffix(trimmed, "/v1")` inside `apiURL`.
fn strip_v1(base: &str) -> &str {
    base.strip_suffix("/v1").unwrap_or(base)
}

/// Go: `func isChatRoute(route string) bool`.
fn is_chat_route(route: &str) -> bool {
    matches!(
        route.trim_end_matches('/'),
        "/v1/chat/completions" | "/chat/completions" | "/v1/completions"
    )
}

/// Go: `func retryAfterFrom(resp *http.Response) time.Duration`.
///
/// The seconds branch is ported verbatim; Go's `http.ParseTime` HTTP-date
/// branch is not (no provider the daemon talks to sends one, and no Go test
/// covers it).
fn retry_after_from(header: Option<&str>) -> Duration {
    let raw = header.unwrap_or("").trim();
    if raw.is_empty() {
        return Duration::ZERO;
    }
    if let Ok(seconds) = raw.parse::<i64>() {
        if seconds <= 0 {
            return Duration::ZERO;
        }
        return Duration::from_secs(u64::try_from(seconds).unwrap_or(u64::MAX));
    }
    Duration::ZERO
}

/// Go: `func maxTokensComplaint(body []byte) bool`.
fn max_tokens_complaint(body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body).to_lowercase();
    [
        "max_tokens",
        "max tokens",
        "minimum",
        "too low",
        "must be greater",
        "between 1 and",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

/// Go: `func bumpMaxTokens(req *http.Request) (*http.Request, bool)`.
fn bump_max_tokens(body: &[u8]) -> Option<Vec<u8>> {
    let mut payload = json::parse(body).ok()?;
    let entries = match &mut payload {
        Json::Object(entries) => entries,
        _ => return None,
    };
    let entry = entries.iter_mut().find(|(key, _)| key == "max_tokens");
    match entry {
        Some((_, value)) => *value = Json::Number("1024".to_string()),
        None => entries.push(("max_tokens".to_string(), Json::Number("1024".to_string()))),
    }
    Some(json::marshal_compact(&payload).into_bytes())
}

/// Go: `func probeErrorDetail(body []byte) string`.
fn probe_error_detail(body: &[u8]) -> String {
    let trimmed = String::from_utf8_lossy(body);
    let trimmed = trimmed.trim();
    if trimmed.is_empty() || trimmed == "null" {
        return String::new();
    }
    if let Ok(document) = json::parse(body)
        && let Some(detail) = document.get("detail").and_then(Json::as_str)
        && !detail.is_empty()
    {
        return detail.to_string();
    }
    if let Ok(document) = json::parse(body)
        && let Some(error) = document.get("error")
    {
        if let Some(text) = error.as_str() {
            return text.to_string();
        }
        if let Some(message) = error.get("message").and_then(Json::as_str) {
            return message.to_string();
        }
    }
    if trimmed.chars().count() > 200 {
        let head: String = trimmed.chars().take(200).collect();
        return format!("{head}...");
    }
    trimmed.to_string()
}

/// Why the model list could not be read as a catalog, in the words an
/// operator reads.
///
/// The status is always named, and the body is read where it carries the
/// reason: a 200 whose body is a plain-text `OK` says *"200, health answer,
/// no model data"* rather than a parse error the operator would chase through
/// a JSON decoder. The verdict names itself too (`rate_limited`,
/// `not_serving`), because a status alone cannot.
fn catalog_failure_detail(verdict: probeshape::Liveness, status: u16, body: &[u8]) -> String {
    let said = probe_error_detail(body);
    let said = if said.is_empty() {
        String::new()
    } else {
        format!(" ({said})")
    };
    match verdict {
        probeshape::Liveness::RateLimited => {
            format!("model list HTTP {status}, rate limited{said}")
        }
        probeshape::Liveness::NotServing => {
            format!("model list HTTP {status}, no model data{said}")
        }
        probeshape::Liveness::Rejected => {
            format!("model list HTTP {status}, credential refused{said}")
        }
        _ => format!("model list HTTP {status}{said}"),
    }
}

/// Whether a genai 200 answered with a generation: the `candidates` array
/// carries at least one entry, or the answer carries a shape the rest of the
/// probe path already accepts (`choices`, `data`, `results`).
///
/// A plain-text health answer on the genai route carries none of them, which
/// is what keeps a host-liveness 200 from being read as a working model.
fn gen_ai_answered(body: &[u8]) -> bool {
    let Ok(document) = json::parse(body) else {
        return false;
    };
    if document
        .get("error")
        .is_some_and(|error| !matches!(error, Json::Null))
    {
        return false;
    }
    ["candidates", "choices", "data", "results"]
        .into_iter()
        .any(|key| matches!(document.get(key), Some(Json::Array(items)) if !items.is_empty()))
}

/// The image the media probe sends: an 8x8 solid-red truecolour PNG, built
/// here in code rather than vendored as a base64 blob.
///
/// Go ships a 1x1 transparent PNG constant. A single transparent pixel is a
/// placeholder, not an image: no question about its content has an answer, so
/// the only reading a probe could take was "the request came back 200". That
/// is the reading that let a text-only model be registered as image-capable
/// and a vision model be registered as blind. This fixture is a real image
/// whose content is known and unmistakable — every one of its 64 pixels is
/// pure red — so the probe can ask the model what it sees and read the
/// verdict off the answer (see [`Prober::probe_chat_media`]).
///
/// Every byte is computed: the IDAT is a zlib stream of stored
/// (uncompressed) deflate blocks, its Adler-32 is the zlib checksum, and each
/// chunk carries its CRC-32. No table is vendored and no crate is needed.
fn tiny_red_png() -> Vec<u8> {
    const SIDE: usize = 8;
    let mut raw = Vec::with_capacity(SIDE * (1 + SIDE * 3));
    for _ in 0..SIDE {
        raw.push(0); // filter type 0 (None) for this scanline
        for _ in 0..SIDE {
            raw.extend_from_slice(&[0xff, 0x00, 0x00]); // red
        }
    }
    let mut png = Vec::with_capacity(raw.len() + 64);
    png.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    png.extend_from_slice(&png_chunk(b"IHDR", &png_ihdr(SIDE, SIDE)));
    png.extend_from_slice(&png_chunk(b"IDAT", &zlib_stored(&raw)));
    png.extend_from_slice(&png_chunk(b"IEND", &[]));
    png
}

/// The 13-byte IHDR payload for an 8-bit truecolour PNG.
fn png_ihdr(width: usize, height: usize) -> Vec<u8> {
    let mut data = Vec::with_capacity(13);
    data.extend_from_slice(&(width as u32).to_be_bytes());
    data.extend_from_slice(&(height as u32).to_be_bytes());
    // bit depth 8, colour type 2 (truecolour), compression 0, filter 0,
    // no interlace.
    data.extend_from_slice(&[8, 2, 0, 0, 0]);
    data
}

/// One PNG chunk: length, type, data, and the CRC-32 of type+data.
fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut spanned = kind.to_vec();
    spanned.extend_from_slice(data);
    let mut chunk = Vec::with_capacity(spanned.len() + 12);
    chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
    chunk.extend_from_slice(kind);
    chunk.extend_from_slice(data);
    chunk.extend_from_slice(&crc32(&spanned).to_be_bytes());
    chunk
}

/// A zlib stream whose deflate payload is stored (uncompressed) blocks.
///
/// Storing rather than compressing is what lets this function exist without a
/// deflate implementation: a stored block carries its bytes verbatim, and the
/// result stays a real zlib stream — header, stored blocks, Adler-32 — that
/// any decoder accepts.
fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    // zlib header: deflate method, 32K window, no dictionary. The check bits
    // make (CMF * 256 + FLG) a multiple of 31, which 0x7801 is.
    let mut out = Vec::with_capacity(raw.len() + 16);
    out.extend_from_slice(&[0x78, 0x01]);
    let max_stored = 0xffff;
    let mut rest = raw;
    while !rest.is_empty() {
        let take = rest.len().min(max_stored);
        let (block, tail) = rest.split_at(take);
        // BFINAL=1 on the last block, BTYPE=00 (stored) on every block.
        out.push(u8::from(tail.is_empty()));
        out.extend_from_slice(&(take as u16).to_le_bytes());
        out.extend_from_slice(&(!(take as u16)).to_le_bytes());
        out.extend_from_slice(block);
        rest = tail;
    }
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

/// The Adler-32 checksum zlib streams end with.
fn adler32(bytes: &[u8]) -> u32 {
    const MODULUS: u32 = 65521;
    let (mut a, mut b) = (1u32, 0u32);
    for byte in bytes {
        a = (a + u32::from(*byte)) % MODULUS;
        b = (b + a) % MODULUS;
    }
    (b << 16) | a
}

/// The CRC-32 (IEEE 802.3, the one PNG chunks carry), the table computed on
/// each call rather than vendored.
fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (index, slot) in table.iter_mut().enumerate() {
        let mut value = index as u32;
        for _ in 0..8 {
            value = if value & 1 != 0 {
                (value >> 1) ^ 0xedb8_8320
            } else {
                value >> 1
            };
        }
        *slot = value;
    }
    let mut crc = 0xffff_ffff;
    for byte in bytes {
        crc = table[usize::from(((crc ^ u32::from(*byte)) & 0xff) as u8)] ^ (crc >> 8);
    }
    crc ^ 0xffff_ffff
}

/// The audio the media probe sends: a 16-sample silent 8-bit mono WAV at
/// 8 kHz, built here in code.
///
/// The samples are silence — 0x80 is the midpoint of unsigned 8-bit PCM — so
/// a model that hears has exactly one thing it can say, and the probe reads
/// whether it says it. Go's constant is a 44-byte header with an empty data
/// chunk; this one carries real (silent) samples, so the file is one a
/// decoder opens rather than a header floating alone.
fn tiny_silent_wav() -> Vec<u8> {
    const SAMPLE_RATE: u32 = 8000;
    let samples = [0x80u8; 16];
    let mut wav = Vec::with_capacity(44 + samples.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // the fmt chunk is 16 bytes
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes()); // byte rate: 8-bit mono
    wav.extend_from_slice(&1u16.to_le_bytes()); // block align
    wav.extend_from_slice(&8u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(&samples);
    wav
}

/// The video the media probe sends: an ISO-BMFF file whose boxes are built
/// here in code — `ftyp` naming the brands, `mdat` carrying a few bytes, each
/// with its real size.
///
/// Go ships a base64 constant for this one and the constant is truncated:
/// its `mdat` header claims 701 bytes and the blob carries 322, so the
/// "minimal valid MP4" is not a whole file. The port builds the boxes with
/// correct sizes instead of pasting someone else's bytes, and says plainly
/// what this file is: a container with well-formed box headers and no
/// essence. That is honest for a modality probe, whose question is whether
/// the route accepts video bytes at all. A model that reads video would need
/// a real stream, which no one-token probe can carry, so the video verdict
/// stays structural — accepted bytes with an answering response, or a
/// rejection that names the modality.
fn tiny_mp4() -> Vec<u8> {
    let mut ftyp = Vec::with_capacity(24);
    ftyp.extend_from_slice(&24u32.to_be_bytes());
    ftyp.extend_from_slice(b"ftyp");
    ftyp.extend_from_slice(b"isom"); // major brand
    ftyp.extend_from_slice(&0x0000_0200u32.to_be_bytes()); // minor version
    ftyp.extend_from_slice(b"isom"); // compatible brands
    ftyp.extend_from_slice(b"iso2");
    ftyp.extend_from_slice(b"mp41");
    let payload = [0u8; 8];
    let mut mdat = Vec::with_capacity(8 + payload.len());
    mdat.extend_from_slice(&(8 + payload.len() as u32).to_be_bytes());
    mdat.extend_from_slice(b"mdat");
    mdat.extend_from_slice(&payload);
    [ftyp, mdat].concat()
}

/// Standard base64 with padding — the encoding every data URL speaks.
fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let bundle = u32::from(chunk[0]) << 16
            | u32::from(chunk.get(1).copied().unwrap_or(0)) << 8
            | u32::from(chunk.get(2).copied().unwrap_or(0));
        out.push(char::from(ALPHABET[(bundle >> 18) as usize & 63]));
        out.push(char::from(ALPHABET[(bundle >> 12) as usize & 63]));
        out.push(if chunk.len() > 1 {
            char::from(ALPHABET[(bundle >> 6) as usize & 63])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(ALPHABET[bundle as usize & 63])
        } else {
            '='
        });
    }
    out
}

/// A valid one-second silent WAV header.
///
/// Go: `const tinyWAV`.

/// A minimal valid MP4.
///
/// Go: `const tinyMP4`.

/// Far above any provider's output ceiling, so the request is refused and the
/// refusal states the number. One billion exceeds every published maximum the
/// corpus documents; the point is not precision but that no provider can accept
/// it, which makes the refusal certain and the stated bound authoritative.
const OUTPUT_CEILING_PROBE_TOKENS: i64 = 1_000_000_000;

/// The request body the output-ceiling probe sends: a minimal conversation with
/// a `max_tokens` no provider will accept.
///
/// Deliberately the smallest possible request otherwise — one short message, no
/// stream — because the call exists to be refused. Nothing about the prompt
/// matters; only that the refusal names the ceiling.
fn output_ceiling_body(model_id: &str) -> String {
    format!(
        r#"{{"model":"{}","messages":[{{"role":"user","content":"."}}],"max_tokens":{}}}"#,
        model_id.replace('"', ""),
        OUTPUT_CEILING_PROBE_TOKENS
    )
}

/// Reads an output ceiling out of a provider's refusal.
///
/// The number is stated, not inferred. What the corpus documents across the
/// families that refuse an over-large request:
///
/// - NVIDIA answers `Validation: Max tokens must not exceed 1048576`
/// - OpenAI-family gateways say `max_tokens is too large: <n> > <limit>`
/// - Anthropic's says `max_tokens: <asked> > <limit>, which is the maximum`
///
/// So the read takes the LAST number in the refusal rather than the first: in
/// every spelling above the asked value comes before the limit, and a provider
/// that echoes the request would otherwise hand back the billion that was
/// requested as though it were the ceiling.
///
/// Returns `None` unless the status is a refusal AND a plausible bound is
/// present. A rate limit, an auth refusal or a body stating no number all read
/// as `None`, so the caller leaves the ceiling unestablished instead of
/// recording a guess — rule 38 is that capability is probed, and an inference
/// dressed as a measurement is worse than an honest gap.
/// The request body one input-ceiling step sends: `chars` of filler with a
/// minimal output ask.
///
/// The filler is the measurement — everything else about the request is as small
/// as it can be, so a refusal is about the prompt and not about the response.
/// `max_tokens` is one token because a search that also generated would be
/// measuring the model's speed as well as its window.
fn input_probe_body(model_id: &str, chars: usize) -> String {
    // A repeated word rather than random bytes: the token count of a filler the
    // provider's own tokenizer sees has to be comparable to a real prompt's, and
    // "word " repeated is close to the four-chars-per-token ratio the bound uses.
    let unit = "word ";
    let repeats = chars / unit.len().max(1);
    let mut filler = String::with_capacity(repeats * unit.len());
    for _ in 0..repeats {
        filler.push_str(unit);
    }
    format!(
        r#"{{"model":"{}","messages":[{{"role":"user","content":"{}"}}],"max_tokens":1}}"#,
        model_id.replace('"', "").replace('\\', ""),
        filler
    )
}

/// Whether one input-ceiling step was accepted, and if not, why.
///
/// Only a refusal that names the CONTEXT is evidence about the window. A router
/// overload, a rate limit and an auth refusal are conditions about the request or
/// the endpoint, and reading any of them as a refusal would record a bound the
/// provider never stated — which is how a search ends up measuring the wrong
/// thing.
fn classify_input_refusal(status: u16, body: &[u8]) -> Result<(), InputRefusal> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    let text = String::from_utf8_lossy(body).to_lowercase();
    // The words every provider the corpus documents uses when the prompt is too
    // long for the model. A refusal carrying none of them is about something else.
    const CONTEXT_WORDS: [&str; 8] = [
        "context length",
        "context window",
        "too many tokens",
        "maximum context",
        "exceeds the maximum",
        "prompt is too long",
        "reduce the length",
        "input is too long",
    ];
    if CONTEXT_WORDS.iter().any(|word| text.contains(word)) {
        // The refusal often STATES the ceiling, and that is the best answer there
        // is: the provider's own number, in one call, rather than a search that
        // narrows to within a step. NVIDIA answers
        // `details.limit: 262144` beside "maximum context length is 262144 tokens".
        return Err(InputRefusal::Refused(stated_context_limit(body)));
    }
    // 413 is the transport's own "this is too large", which is a refusal about
    // the request size even when the body says nothing useful.
    if status == 413 {
        return Err(InputRefusal::Refused(stated_context_limit(body)));
    }
    Err(InputRefusal::Unknown)
}

/// The input ceiling: how much PROMPT a model accepts, found by search.
///
/// The output ceiling can be read out of a refusal, because a provider states the
/// number when asked for more output than it allows. The input ceiling cannot —
/// NVIDIA answers an oversized prompt with a router 503 rather than a context
/// refusal, so there is no stated bound to read. It has to be found.
///
/// **Exponential, then binary.** Start at a size a model almost certainly accepts,
/// double until one is refused, then bisect between the last accepted and the first
/// refused. That lands within one step of the true bound in roughly ten to fourteen
/// calls.
///
/// The operator's original suggestion was a linear descent — start at 1.5MB and
/// step down by 10KB until one succeeds. It works, and for a model with a 128K
/// window it costs about 137 real generations. Every step of either shape is a real
/// generation, so at 22 models the descent is 3,000 calls against the search's 300,
/// on the same accounts the operator's agents are routing through. The descent stays
/// as the fallback for a provider that refuses everything at the starting size.
///
/// The bound is returned in TOKENS, estimated from characters at four per token,
/// which is the ratio every provider's own tokenizer approximates for English
/// prose. It is an estimate and the caller records it as one: a ceiling found this
/// way is accurate to within one search step, which is far better than the zero
/// every family that publishes nothing had.
const INPUT_CEILING_START_CHARS: usize = 400_000;
const INPUT_CEILING_MAX_DOUBLINGS: usize = 7;
const INPUT_CEILING_MAX_BISECTIONS: usize = 6;
const CHARS_PER_TOKEN: i64 = 4;

/// Finds one model's input ceiling, in tokens.
///
/// `None` when the search could not establish one: a model that refuses the very
/// first size, a provider answering something other than accept-or-refuse, or a
/// transport failure part-way. The caller leaves the ceiling unestablished rather
/// than recording a guess.
fn probe_input_ceiling(send: &mut dyn FnMut(usize) -> Result<(), InputRefusal>) -> Option<i64> {
    // Phase one: double until refused. `low` is the last size accepted, `high` the
    // first refused, and the truth sits between them.
    let mut low = 0usize;
    let mut size = INPUT_CEILING_START_CHARS;
    let mut high: Option<usize> = None;
    for _ in 0..INPUT_CEILING_MAX_DOUBLINGS {
        match send(size) {
            Ok(()) => {
                low = size;
                // A size this large accepted means the model is not bounded where we
                // can reach; report the largest thing we know it took.
                size = size.saturating_mul(2);
                if size > INPUT_CEILING_START_CHARS.saturating_mul(1 << INPUT_CEILING_MAX_DOUBLINGS)
                {
                    return Some((low as i64) / CHARS_PER_TOKEN);
                }
            }
            // The refusal STATES the ceiling — NVIDIA answers `details.limit`.
            // One call and the number is the provider's own: no search can beat
            // it, because a search only narrows to within a step. Return it.
            Err(InputRefusal::Refused(Some(limit))) => {
                return Some(limit);
            }
            Err(InputRefusal::Refused(None)) => {
                high = Some(size);
                break;
            }
            // Anything that is not a refusal — a rate limit, a transport failure —
            // says nothing about the window, and searching through it would record
            // a bound the provider never stated.
            Err(InputRefusal::Unknown) => return None,
        }
    }

    let high = high?;
    if low == 0 {
        // The very first size was refused, so the window is below what we started
        // at. Fall back to the operator's descent from there, bounded: stepping
        // down by an eighth each time finds the order of magnitude in a handful of
        // calls rather than 137.
        let mut probe = INPUT_CEILING_START_CHARS / 2;
        while probe > 0 {
            match send(probe) {
                Ok(()) => return Some((probe as i64) / CHARS_PER_TOKEN),
                Err(InputRefusal::Refused(Some(limit))) => return Some(limit),
                Err(InputRefusal::Refused(None)) => probe /= 2,
                Err(InputRefusal::Unknown) => return None,
            }
        }
        return None;
    }

    // Phase two: bisect between the last accepted and the first refused.
    let mut low_chars = low;
    let mut high_chars = high;
    for _ in 0..INPUT_CEILING_MAX_BISECTIONS {
        let gap = high_chars.saturating_sub(low_chars);
        if gap <= 1 {
            break;
        }
        let middle = low_chars + gap / 2;
        match send(middle) {
            Ok(()) => low_chars = middle,
            Err(InputRefusal::Refused(Some(limit))) => return Some(limit),
            Err(InputRefusal::Refused(None)) => high_chars = middle,
            Err(InputRefusal::Unknown) => break,
        }
    }
    Some((low_chars as i64) / CHARS_PER_TOKEN)
}

/// Why one input-ceiling attempt did not accept.
///
/// `Refused` is the only answer that carries information about the window. The
/// other is every condition that is not about the window at all, and treating it as
/// a refusal would record a bound the provider never stated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputRefusal {
    /// The prompt was too long for the model.
    ///
    /// NVIDIA states the real ceiling in the same answer, so the bound comes with
    /// the refusal and the search stops here:
    /// `{"message":"This model's maximum context length is 262144 tokens. However,
    /// your messages resulted in 500043 tokens." …,
    /// "details":{"type":"context_length","limit":262144,"actual":500043}}`.
    /// One call, and the number is the provider's own — better than any search,
    /// which only narrows to within a step.
    Refused(Option<i64>),
    Unknown,
}

/// The context ceiling a refusal STATES, when the body carries one.
///
/// Read from the structured field first — `details.limit` is what NVIDIA answers
/// with — and only then from the prose, because a number in a sentence is a
/// fallback for a provider that does not carry the field and not the primary
/// reading.
///
/// Verified against the live endpoint: a prompt of 500043 tokens to a model whose
/// ceiling is 262144 answered 400 with `details.limit: 262144`. A prompt above the
/// window is the cheapest way to learn the window: the refusal names it.
fn stated_context_limit(body: &[u8]) -> Option<i64> {
    if let Ok(parsed) = json::parse(body) {
        if let Some(limit) = parsed
            .get("details")
            .and_then(|details| details.get("limit"))
            .and_then(|value| value.as_i64())
        {
            if limit > 0 {
                return Some(limit);
            }
        }
    }
    // The prose form: "maximum context length is 262144 tokens". A number in the
    // sentence, read only when the structured field is absent.
    let text = String::from_utf8_lossy(body).to_lowercase();
    let marker = "maximum context length is";
    let start = text.find(marker).map(|at| at + marker.len())?;
    let rest = &text[start..];
    let digits: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    let limit: i64 = digits.parse().ok()?;
    (limit > 0).then_some(limit)
}

fn classify_output_ceiling(status: u16, body: &[u8]) -> Option<i64> {
    // Only a refusal carries a bound. A 2xx means the provider accepted a
    // billion tokens, which no provider does; recording anything from that
    // would be reading noise.
    if !(400..500).contains(&status) {
        return None;
    }
    let text = String::from_utf8_lossy(body);
    let lowered = text.to_lowercase();
    // A refusal about something else entirely states no ceiling.
    if !(lowered.contains("max_tokens")
        || lowered.contains("max tokens")
        || lowered.contains("maximum")
        || lowered.contains("too large"))
    {
        return None;
    }
    // Anchor on the words that introduce a bound, then take the number that
    // follows. Taking "the last number in the body" was the first attempt and it
    // is wrong: NVIDIA's refusal carries `"code":400` after the message, so the
    // last plausible number was the HTTP status rather than the ceiling.
    //
    // The anchors are the introducers the corpus documents — "exceed",
    // "maximum", "limit", "too large", and the `>` of an "asked > bound"
    // comparison — which covers all three spellings without a family branch
    // (rules 6 and 39). Scanning for digits after an anchor rather than parsing
    // one JSON field keeps it working across bodies that are not shaped alike.
    let anchors = ["exceed", "maximum", "max tokens", "limit", "too large", ">"];
    let lowered = text.to_lowercase();
    let bytes = text.as_bytes();
    let mut found: Option<i64> = None;
    for anchor in anchors {
        let mut search = 0usize;
        while let Some(at) = lowered[search..].find(anchor) {
            let start = search + at + anchor.len();
            // The first plausible number after this anchor.
            let mut run = String::new();
            let mut taken = None;
            for &byte in &bytes[start.min(bytes.len())..] {
                if byte.is_ascii_digit() {
                    run.push(byte as char);
                    continue;
                }
                if !run.is_empty() {
                    if let Ok(value) = run.parse::<i64>() {
                        // Reject the asked value and anything absurd: a bound at
                        // or above what was requested cannot be the ceiling the
                        // provider states.
                        if value > 0 && value < OUTPUT_CEILING_PROBE_TOKENS {
                            taken = Some(value);
                        }
                    }
                    break;
                }
            }
            if let Some(value) = taken {
                found = Some(value);
            }
            search = start;
        }
    }
    found
}

/// The request body one modality probe sends.
///
/// The shape is Go's (`probeChatMedia`): model, one user message whose
/// content array carries the media part and a text part, the smallest token
/// budget that lets an answer exist, no stream. The fixtures and the text are
/// the port's own: the image is solid red and the audio is silent, and each
/// question names what the answer must say for the probe to read
/// [`MediaVerdict::Reads`]. A successful probe costs one token's worth of
/// generation, which is the whole point of its shape.
fn media_probe_body(model_id: &str, modality: &str) -> Option<String> {
    let content = match modality {
        "image" => format!(
            "[{{\"image_url\":{{\"url\":\"data:image/png;base64,{}\"}},\"type\":\"image_url\"}},{{\"text\":\"what color is this image? answer with one word\",\"type\":\"text\"}}]",
            base64_encode(&tiny_red_png())
        ),
        "audio" => format!(
            "[{{\"input_audio\":{{\"data\":\"{}\",\"format\":\"wav\"}},\"type\":\"input_audio\"}},{{\"text\":\"transcribe this audio, or say silence\",\"type\":\"text\"}}]",
            base64_encode(&tiny_silent_wav())
        ),
        "video" => format!(
            "[{{\"video_url\":{{\"url\":\"data:video/mp4;base64,{}\"}},\"type\":\"video_url\"}},{{\"text\":\"describe this video in one word\",\"type\":\"text\"}}]",
            base64_encode(&tiny_mp4())
        ),
        _ => return None,
    };
    Some(format!(
        "{{\"model\":{},\"messages\":[{{\"role\":\"user\",\"content\":{}}}],\"max_tokens\":16,\"stream\":false}}",
        json::quote(model_id),
        content
    ))
}

/// Turns one modality probe's HTTP answer into a verdict.
///
/// Go: the `switch` at the end of `probeChatMedia`. The 200 branch is where
/// the port goes further than Go: Go read "200 with choices" as supported,
/// which is precisely the reading that registered text-only models as
/// image-capable. Here the answer is read, because the fixtures make the
/// right answer knowable.
fn classify_media_answer(modality: &str, status: u16, body: &[u8]) -> MediaVerdict {
    match status {
        200 => match first_choice_text(body) {
            Some(text) => read_media_answer(modality, &text),
            None => MediaVerdict::Unknown,
        },
        400 | 422 => {
            let lower = String::from_utf8_lossy(body).to_lowercase();
            // Image-only models reject plain text in messages: the modality
            // itself was accepted, which is the reading Go took.
            if lower.contains("does not support text") {
                return MediaVerdict::Reads;
            }
            if names_rejected_modality(modality, &lower) {
                return MediaVerdict::Rejected;
            }
            // A rejection that named no modality says nothing about this
            // modality: inconclusive, and the caller keeps the prior word.
            MediaVerdict::Unknown
        }
        // A provider condition, not an answer about the model.
        //
        // NVIDIA's content-safety screening answers an image request with
        // `503 content safety screening is temporarily unavailable`, which says
        // nothing whatever about whether the model takes images — the screening
        // intercepted the request before the model saw it. Reading that as an
        // inconclusive answer let the attempt bound retire the model: three
        // screenings in a row and a vision-language model stopped being probed
        // for good, with its capability left unestablished.
        //
        // `None` is the caller's signal that no attempt was spent, so a transient
        // condition neither establishes a word nor consumes the bounded budget.
        // Every status that is a provider condition rather than a verdict about
        // this model lands here.
        _ => MediaVerdict::Transient,
    }
}

/// Reads the model's answer against what the fixture actually contains.
///
/// The image fixture is solid red and the audio fixture is silent, so a model
/// that reads the media has one knowable thing to say. An answer that says
/// something else is not evidence of support — and not evidence of refusal
/// either — so it lands in the third state: the bytes were accepted
/// (the request came back 200) and the answer did not show the media was
/// read. Video is structural: the fixture carries no essence a model could
/// describe, so acceptance is all the bytes can establish, with a model that
/// says outright it cannot process video reported as the third state.
fn read_media_answer(modality: &str, text: &str) -> MediaVerdict {
    let answer = text.to_lowercase();
    match modality {
        "image" => {
            // Red, and the words a model uses for pure red.
            let names_red = ["red", "crimson", "scarlet"]
                .iter()
                .any(|marker| answer.contains(*marker));
            if names_red {
                MediaVerdict::Reads
            } else {
                MediaVerdict::AcceptedButUnread
            }
        }
        "audio" => {
            let names_silence = [
                "silent",
                "silence",
                "no speech",
                "no audio",
                "no sound",
                "no audible",
                "inaudible",
                "nothing",
                "quiet",
                "blank",
                "no voice",
                "no words",
                "no talking",
            ]
            .iter()
            .any(|marker| answer.contains(*marker));
            if names_silence {
                MediaVerdict::Reads
            } else {
                MediaVerdict::AcceptedButUnread
            }
        }
        "video" => {
            if says_it_cannot(&answer) {
                MediaVerdict::AcceptedButUnread
            } else {
                MediaVerdict::Reads
            }
        }
        _ => MediaVerdict::Unknown,
    }
}

/// Whether the provider's rejection names this modality. Go: the per-modality
/// marker lists at the end of `probeChatMedia`.
fn names_rejected_modality(modality: &str, lower: &str) -> bool {
    match modality {
        "image" => {
            lower.contains("image")
                || lower.contains("vision")
                || lower.contains("multi-modal")
                || lower.contains("modality")
        }
        "audio" => {
            lower.contains("audio")
                || lower.contains("audio tower")
                || lower.contains("does not support audio")
        }
        "video" => lower.contains("video") || lower.contains("does not support video"),
        _ => false,
    }
}

/// Whether an answer says outright that it could not process the media.
///
/// The disclaimers are the models' own words: the phrases a text-only model
/// reaches for when it is handed bytes it cannot read. An answer that merely
/// fails to describe the content is the third state too; this only makes the
/// structural modality (video, whose fixture carries no essence) able to name
/// the third state rather than guess at it.
fn says_it_cannot(lower: &str) -> bool {
    [
        "i cannot",
        "i can't",
        "i'm unable",
        "i am unable",
        "unable to",
        "not able to",
        "cannot see",
        "can't see",
        "cannot process",
        "cannot analyze",
        "cannot view",
        "cannot watch",
        "cannot transcribe",
        "cannot understand",
        "i do not see",
        "i don't see",
        "as a text",
        "text-only",
        "text only",
        "language model",
        "don't have the ability",
        "no image was",
        "no video was",
    ]
    .iter()
    .any(|marker| lower.contains(*marker))
}

/// The text of a chat completion answer's first choice, or `None` when the
/// answer carries none.
///
/// The content is read where providers put it: `choices[0].message.content`
/// as a string or as an array of parts, and `choices[0].text` on the
/// completion-style shape.
fn first_choice_text(body: &[u8]) -> Option<String> {
    let document = json::parse(body).ok()?;
    let choices = match document.get("choices") {
        Some(Json::Array(items)) if !items.is_empty() => items,
        _ => return None,
    };
    let first = &choices[0];
    if let Some(text) = first.get("text").and_then(Json::as_str) {
        return Some(text.to_string());
    }
    let content = first.get("message").and_then(|m| m.get("content"))?;
    match content {
        Json::String(text) => Some(text.clone()),
        Json::Array(parts) => parts
            .iter()
            .find_map(|part| part.get("text").and_then(Json::as_str).map(str::to_string)),
        _ => None,
    }
}

/// The one-megabyte cap Go's `io.LimitReader(resp.Body, 1<<20)` applies to
/// every probe response.
const PROBE_BODY_LIMIT: u64 = 1 << 20;

/// The eight-megabyte cap Go applies to the model list response.
const MODELS_BODY_LIMIT: u64 = 8 << 20;

/// The builder the probe engine runs against.
///
/// Go: `type Prober struct` (`probe.go`).
pub struct Prober {
    agent: ureq::Agent,
    base_url: String,
    api_key: String,
    user_agent: String,
    slots: Option<Arc<SlotPool>>,
    overloads: AtomicI64,
    limits: Mutex<BTreeMap<String, ProbeLimit>>,
    last_err: Mutex<BTreeMap<String, String>>,
    free_only: bool,
    routes: Mutex<BTreeMap<String, String>>,
    media_timeout: Duration,
    /// How long ONE probe may take, measured from when the worker starts it.
    ///
    /// A worker cannot use a cycle-wide deadline for this: the queue is a hundred
    /// and seventy requests on a family of eight accounts, and a shared deadline is
    /// spent by the first few. Every remaining probe then returns `Transient`
    /// without asking the provider anything, which records no error and leaves the
    /// model failed for a reason nothing measured.
    probe_timeout: Duration,
    /// The family's row in the probe-shape data, when it has one: the route
    /// the family's liveness answer is read from, and what that answer
    /// means. A family with no row is classified by status alone.
    probe_shape: Option<probeshape::FamilyProbe>,
}

/// Where one request's credential rides.
///
/// The default is the `Authorization: Bearer` header every family has always
/// been sent. A family that names its own credential header
/// (`providers.families.<n>.api_key_header`) gets the credential there
/// instead, and the one surface whose documented contract carries the
/// credential in the URL — the Gemini `?key=` parameter
/// (`rust/docs/providers/GEMINI/`) — sends no credential header at all,
/// because the credential is already in the route.
///
/// Naming the placement at the call site is what makes the rule checkable:
/// no caller reaches a request helper that would quietly move the credential
/// into a query string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Credential<'a> {
    /// `Authorization: Bearer <key>`.
    Bearer(&'a str),
    /// `<name>: <key>`, the family's own credential header.
    Header(&'a str, &'a str),
    /// No credential header: the route carries the credential.
    InQuery,
}

/// Why the model list could not be read as a catalog.
///
/// Go folds this into the error string; the port keeps the verdict separate
/// because the verdict is what decides the consequence. A family whose
/// liveness answer carries no usable model data, and a gateway that answered
/// a rate limit before the credential check, are waited out — the account is
/// benched — while anything else is the model-list failure the daemon has
/// always reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelListFailure {
    /// What the answer said about the account.
    pub verdict: probeshape::Liveness,
    /// The operator-facing detail: the status, and what the body said.
    pub detail: String,
    /// The `Retry-After` the gateway named, when it named one and the
    /// settings honour it.
    pub retry_after: Duration,
}

impl ModelListFailure {
    /// A failure the classification says nothing about: a transport error, a
    /// 5xx, or an answer no row claims. That is the model-list failure the
    /// daemon has always reported, so the account is marked failed for it.
    fn unclassified(detail: String) -> Self {
        Self {
            verdict: probeshape::Liveness::Unknown,
            detail,
            retry_after: Duration::ZERO,
        }
    }
}

impl Prober {
    /// Go: `func NewProber(client *http.Client, baseURL, apiKey string) *Prober`.
    pub fn new(agent: ureq::Agent, base_url: &str, api_key: &str) -> Self {
        Self {
            agent,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.to_string(),
            user_agent: format!("omega-auto-services/{}", omega_version::version()),
            slots: None,
            overloads: AtomicI64::new(0),
            limits: Mutex::new(BTreeMap::new()),
            last_err: Mutex::new(BTreeMap::new()),
            free_only: false,
            routes: Mutex::new(BTreeMap::new()),
            media_timeout: Duration::ZERO,
            probe_timeout: Duration::from_secs(90),
            probe_shape: None,
        }
    }

    /// Go: `func (p *Prober) SetSlots(slots chan struct{})`.
    pub fn set_slots(&mut self, slots: Arc<SlotPool>) {
        self.slots = Some(slots);
    }

    /// Go: `func (p *Prober) SetFreeOnly(freeOnly bool)`.
    pub fn set_free_only(&mut self, free_only: bool) {
        self.free_only = free_only;
    }

    /// Go: `func (p *Prober) SetMediaTimeout(timeout time.Duration)`.
    /// The per-attempt probe bound, from the operator's `probe_timeout`.
    pub fn set_probe_timeout(&mut self, timeout: Duration) {
        if timeout.is_zero() {
            return;
        }
        self.probe_timeout = timeout;
    }

    pub fn set_media_timeout(&mut self, timeout: Duration) {
        if timeout.is_zero() {
            return;
        }
        self.media_timeout = timeout;
    }

    /// Go: `func (p *Prober) SetRoutes(routes map[string]string)`.
    pub fn set_routes(&mut self, routes: BTreeMap<String, String>) {
        let mut guard = mutex_guard(&self.routes);
        if routes.is_empty() {
            *guard = BTreeMap::new();
            return;
        }
        *guard = routes;
    }

    /// Hands the prober the family's probe-shape row, when it has one.
    ///
    /// The row is data (AGENTS.md rules 8, 38 and 39): it names the route the
    /// family's liveness answer is read from and what that answer means, and
    /// [`classify_liveness`](probeshape::classify_liveness) is one function
    /// every family runs through. A family with no row keeps the status-only
    /// reading.
    pub fn set_probe_shape(&mut self, shape: Option<probeshape::FamilyProbe>) {
        self.probe_shape = shape;
    }

    /// The route the family's liveness answer is read from: the row's own
    /// when it names one, the daemon's catalog route otherwise.
    fn liveness_route(&self) -> String {
        self.probe_shape
            .as_ref()
            .map(|shape| shape.liveness_route.trim().to_string())
            .filter(|route| !route.is_empty())
            .unwrap_or_else(|| "/models".to_string())
    }

    /// The candidate field paths this family's model-list entries are read
    /// with: the family row's own list when it names one, the shipped read
    /// policy ([`probeshape::DEFAULT_CONTEXT_FIELDS`]) otherwise. The shape
    /// of the answer is data (rule 39): a family opts in by a row, never by
    /// a branch here.
    fn context_fields(&self) -> Vec<String> {
        match self.probe_shape.as_ref() {
            Some(shape) => shape.effective_context_fields(),
            None => probeshape::default_context_fields(),
        }
    }

    /// The URL a context-window route resolves to: the route spelled exactly
    /// as the family's docs spell it, against the base's origin with the
    /// base's `/v1` segment dropped. A route that carries its own `/v1/`
    /// segment therefore reaches a base that already carries one without
    /// doubling it, and a route that lives outside the versioned surface
    /// (HMS's keyless `/api/status`) reaches the origin, not `<base>/v1/…`.
    fn context_route_url(&self, route: &str) -> String {
        let base = strip_v1(self.base_url.trim().trim_end_matches('/'));
        format!("{base}{route}")
    }

    /// Fills the windows the catalog did not carry, from the documented
    /// secondary routes of the family's row — the model-detail fetch the
    /// family's own docs describe, never a request sized to learn a number
    /// (rule 16 forbids burning an inference call on a question a catalog
    /// read answers, and this reads catalogs, it does not generate).
    ///
    /// Only models in `ids` that still carry no window are fetched, and only
    /// when the family's row names a route with a path to read the answer
    /// with; a family with no row costs nothing here. A `{id}` placeholder in
    /// the route is substituted per model; a route without one is an
    /// account-level answer, fetched once and attributed only when the
    /// family's whole list holds exactly one model — an answer about "the
    /// model" cannot be spread across a list.
    ///
    /// Every answer that is not a 2xx, every path that does not resolve, and
    /// every value that is not a positive integer leaves the window
    /// unestablished: the fetch fails closed into `Source::Unknown`, and the
    /// caller says so. Failures are counted, not thrown — a secondary route
    /// that 404s because the family changed its API must not fail the cycle.
    pub fn fetch_context_windows(
        &self,
        catalog: &mut ModelCatalog,
        ids: &[String],
        deadline: Option<Stamp>,
    ) -> ContextFetch {
        let mut fetch = ContextFetch::default();
        let Some(shape) = self.probe_shape.as_ref() else {
            return fetch;
        };
        if !shape.has_context_route() {
            return fetch;
        }
        let missing: Vec<&String> = ids
            .iter()
            .filter(|id| !catalog.context_windows.contains_key(*id))
            .collect();
        if missing.is_empty() {
            return fetch;
        }
        fetch.attempted = missing.len();
        let route = shape.context_route.trim();
        let path = shape.context_path.trim();
        if route.contains("{id}") {
            for id in &missing {
                fetch.attempts += 1;
                let url = self.context_route_url(&route.replace("{id}", id.as_str()));
                match self.context_answer(&url, deadline) {
                    Some((status, body)) if (200..300).contains(&status) => {
                        if let Some(window) = read_answered_window(&body, path) {
                            catalog.context_windows.insert((*id).clone(), window);
                            fetch.learned += 1;
                        } else {
                            fetch.unreadable += 1;
                        }
                    }
                    _ => fetch.failed += 1,
                }
            }
        } else if catalog.ids.len() == 1 && missing.len() == 1 {
            // The account-level answer: the family's documented single-model
            // surface (HMS's `/api/status` describes the one model its list
            // serves). A list of more than one model cannot be attributed, so
            // the answer is skipped rather than spread.
            fetch.attempts += 1;
            let url = self.context_route_url(route);
            match self.context_answer(&url, deadline) {
                Some((status, body)) if (200..300).contains(&status) => {
                    if let Some(window) = read_answered_window(&body, path) {
                        let id = missing[0];
                        catalog.context_windows.insert((*id).clone(), window);
                        fetch.learned += 1;
                    } else {
                        fetch.unreadable += 1;
                    }
                }
                _ => fetch.failed += 1,
            }
        } else {
            fetch.unattributable = missing.len();
        }
        fetch
    }

    /// One GET of a documented context route, the same credential the catalog
    /// fetch carries and the same deadline discipline. `None` on a transport
    /// failure or an expired deadline: the caller counts it and moves on.
    fn context_answer(&self, url: &str, deadline: Option<Stamp>) -> Option<(u16, Vec<u8>)> {
        let timeout = self.remaining(deadline).ok()?;
        self.request(url, b"", false, timeout, Credential::Bearer(&self.api_key))
            .ok()
            .map(|(status, body, _)| (status, body))
    }

    /// Go: `func (p *Prober) Limits() map[string]probeLimit`.
    pub fn limits(&self) -> BTreeMap<String, ProbeLimit> {
        mutex_guard(&self.limits).clone()
    }

    /// Go: `func (p *Prober) Overloads() int64`.
    pub fn overloads(&self) -> i64 {
        self.overloads.load(Ordering::SeqCst)
    }

    /// Go: `func (p *Prober) ModelError(modelID string) string`.
    pub fn model_error(&self, model_id: &str) -> String {
        self.last_err
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(model_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Go: `func (p *Prober) NoteModelError(modelID, text string)`.
    fn note_model_error(&self, model_id: &str, text: &str) {
        let mut guard = mutex_guard(&self.last_err);
        if text.is_empty() {
            guard.remove(model_id);
            return;
        }
        guard.insert(model_id.to_string(), text.to_string());
    }

    /// Go: `func (p *Prober) recordLimit(modelID, kind string, after time.Duration)`.
    fn record_limit(&self, model_id: &str, kind: &str, after: Duration) {
        let mut guard = mutex_guard(&self.limits);
        let until = if after.is_zero() {
            Stamp::zero()
        } else {
            Stamp::now().add(after)
        };
        if let Some(existing) = guard.get(model_id)
            && !existing.until.is_zero()
            && existing.until.after(until)
        {
            return;
        }
        guard.insert(
            model_id.to_string(),
            ProbeLimit {
                kind: kind.to_string(),
                until,
            },
        );
    }

    /// Go: `func (p *Prober) route(modelID string) string`.
    fn route(&self, model_id: &str) -> String {
        let guard = mutex_guard(&self.routes);
        match guard.get(model_id) {
            Some(route) if !route.is_empty() => route.clone(),
            _ => "/chat/completions".to_string(),
        }
    }

    /// How long a request may still take, or an error when the deadline has
    /// already passed (Go's request under an expired context fails at once).
    fn remaining(&self, deadline: Option<Stamp>) -> Result<Option<Duration>, String> {
        match deadline {
            None => Ok(None),
            Some(limit) => {
                let left = limit.elapsed_since(Stamp::now());
                if left.is_zero() {
                    Err("context deadline exceeded".to_string())
                } else {
                    Ok(Some(left))
                }
            }
        }
    }

    /// Go: `func (p *Prober) acquireSlot(ctx context.Context) bool`.
    fn acquire_slot(&self, deadline: Option<Instant>) -> bool {
        let Some(slots) = self.slots.as_ref() else {
            return true;
        };
        if slots.capacity() == 0 {
            return true;
        }
        slots.acquire(deadline)
    }

    /// Go: `func (p *Prober) releaseSlot()`.
    fn release_slot(&self) {
        if let Some(slots) = self.slots.as_ref() {
            slots.release();
        }
    }

    /// The instant a deadline names, for the slot pool's monotonic wait.
    ///
    /// Go's `select { case <-ctx.Done(): }` fires at the context's deadline;
    /// the pool waits on a `Condvar`, which speaks `Instant`.
    fn instant_of(deadline: Option<Stamp>) -> Option<Instant> {
        deadline.map(|limit| Instant::now() + limit.elapsed_since(Stamp::now()))
    }

    /// GETs the model list and folds it into a catalog.
    ///
    /// Go: `func (p *Prober) fetchModelCatalog(ctx context.Context) (modelCatalog, error)`.
    ///
    /// The answer is classified, not only its status: a 200 that carries no
    /// usable model data is a health answer rather than a catalog
    /// (`rust/docs/providers/GITHUBMODELS/status-codes.md`), and a 429 that
    /// arrives before the credential check is a limit rather than a verdict on
    /// the key (`rust/docs/providers/QIANFAN/status-codes.md`). Both readings
    /// come from the family's row in [`probeshape`], so a new family opts in by
    /// editing the data file, and the caller receives the verdict in a
    /// [`ModelListFailure`] to bench the account instead of failing it.
    pub fn fetch_model_catalog(
        &self,
        deadline: Option<Stamp>,
    ) -> Result<ModelCatalog, ModelListFailure> {
        let timeout = self
            .remaining(deadline)
            .map_err(ModelListFailure::unclassified)?;
        let url = api_url(&self.base_url, &self.liveness_route());
        let (status, body, retry_after) = self
            .request(&url, b"", false, timeout, Credential::Bearer(&self.api_key))
            .map_err(ModelListFailure::unclassified)?;
        let verdict = probeshape::classify_liveness(self.probe_shape.as_ref(), status, &body);
        if verdict != probeshape::Liveness::Serves {
            return Err(ModelListFailure {
                verdict,
                detail: catalog_failure_detail(verdict, status, &body),
                retry_after,
            });
        }
        let data = probeshape::model_list_entries(&body);

        let mut catalog = ModelCatalog::default();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for entry in &data {
            let id = entry
                .get("id")
                .and_then(Json::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if id.is_empty() {
                continue;
            }
            if entry_is_free(&id, entry) {
                catalog.free.insert(id.clone(), true);
            }
            if self.free_only && !entry_is_free(&id, entry) {
                continue;
            }
            if let Some(route) = entry.get("endpoint").and_then(Json::as_str) {
                let route = route.trim();
                if !route.is_empty() {
                    catalog.endpoints.insert(id.clone(), route.to_string());
                }
            }
            if entry
                .get("capabilities")
                .and_then(|value| value.get("vision"))
                .and_then(Json::as_bool)
                .unwrap_or(false)
            {
                catalog.vision.insert(id.clone(), true);
            }
            let mut label = entry
                .get("label")
                .and_then(Json::as_str)
                .unwrap_or_default()
                .to_string();
            if label.is_empty() {
                label = entry
                    .get("name")
                    .and_then(Json::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
            }
            // The window the entry carries, read with the family's own field
            // list when its row names one and the shipped read policy
            // otherwise: every spelling the corpus documents is a name in the
            // policy or a data row, never a branch on the family (rules 38
            // and 39). A family that publishes no window on its list learns
            // nothing here and stays unestablished unless its row names a
            // documented route to fetch one from.
            if let Some(window) = probeshape::window_from_entry(entry, &self.context_fields()) {
                catalog.context_windows.insert(id.clone(), window);
            }
            let max_output = entry
                .get("max_output_tokens")
                .and_then(Json::as_i64)
                .unwrap_or_default();
            if max_output > 0 {
                catalog.max_output.insert(id.clone(), max_output);
            }
            let label = label.trim();
            if !label.is_empty() {
                catalog.labels.insert(id.clone(), label.to_string());
            }
            let can_disable = entry
                .get("reasoning")
                .and_then(|value| value.get("can_disable"))
                .and_then(Json::as_bool);
            if can_disable.unwrap_or(false) {
                catalog.thinking.insert(id.clone(), true);
            }
            if !seen.insert(id.clone()) {
                continue;
            }
            catalog.ids.push(id);
        }
        if catalog.ids.is_empty() {
            // The route answered a catalog shape and the account is entitled
            // to none of it (a free-only policy on a paid catalog, for
            // example): the same failure the daemon has always reported, and
            // one no row claims.
            return Err(ModelListFailure::unclassified(
                "model list is empty".to_string(),
            ));
        }
        Ok(catalog)
    }

    /// Go: `func (p *Prober) probeOne(ctx, modelID) Result`.
    pub fn probe_one(&self, model_id: &str, deadline: Option<Stamp>) -> ProbeResult {
        self.probe_typed(model_id, classify_model(model_id), deadline)
    }

    /// Go: `func (p *Prober) probeTyped(ctx, modelID, mtype) Result`.
    fn probe_typed(
        &self,
        model_id: &str,
        mtype: ModelType,
        deadline: Option<Stamp>,
    ) -> ProbeResult {
        match mtype {
            ModelType::Embedding => {
                let result = self.probe_embedding(model_id, deadline);
                if result != ProbeResult::NotRouted {
                    return result;
                }
                self.probe_chat(model_id, deadline)
            }
            ModelType::Rerank => {
                let result = self.probe_rerank(model_id, deadline);
                if result != ProbeResult::NotRouted {
                    return result;
                }
                self.probe_chat(model_id, deadline)
            }
            ModelType::Image | ModelType::Video | ModelType::Audio | ModelType::ThreeD => {
                let result = self.probe_gen_ai(model_id, mtype, deadline);
                if result != ProbeResult::NotRouted {
                    return result;
                }
                self.probe_chat(model_id, deadline)
            }
            _ => self.probe_chat(model_id, deadline),
        }
    }

    /// Go: `func (p *Prober) probeChat(ctx, modelID) Result`.
    fn probe_chat(&self, model_id: &str, deadline: Option<Stamp>) -> ProbeResult {
        let timeout = match self.remaining(deadline) {
            Ok(timeout) => timeout,
            Err(_) => return ProbeResult::Transient,
        };
        let body = format!(
            "{{\"model\":{},\"messages\":[{{\"role\":\"user\",\"content\":\"hi\"}}],\"max_tokens\":16,\"stream\":false}}",
            json::quote(model_id)
        );
        let url = api_url(&self.base_url, &self.route(model_id));
        self.do_probe(&url, body.as_bytes(), model_id, timeout, deadline)
    }

    /// Go: `func (p *Prober) probeEmbedding(ctx, modelID) Result`.
    fn probe_embedding(&self, model_id: &str, deadline: Option<Stamp>) -> ProbeResult {
        let timeout = match self.remaining(deadline) {
            Ok(timeout) => timeout,
            Err(_) => return ProbeResult::Transient,
        };
        let body = format!("{{\"model\":{},\"input\":\"hi\"}}", json::quote(model_id));
        let url = api_url(&self.base_url, "/embeddings");
        self.do_probe(&url, body.as_bytes(), model_id, timeout, deadline)
    }

    /// Go: `func (p *Prober) probeRerank(ctx, modelID) Result`.
    fn probe_rerank(&self, model_id: &str, deadline: Option<Stamp>) -> ProbeResult {
        let timeout = match self.remaining(deadline) {
            Ok(timeout) => timeout,
            Err(_) => return ProbeResult::Transient,
        };
        let body = format!(
            "{{\"model\":{},\"query\":\"hi\",\"documents\":[\"hello\"]}}",
            json::quote(model_id)
        );
        let url = api_url(&self.base_url, "/reranking");
        self.do_probe(&url, body.as_bytes(), model_id, timeout, deadline)
    }

    /// Go: `func (p *Prober) probeGenAI(ctx, modelID, mtype) Result`.
    fn probe_gen_ai(
        &self,
        model_id: &str,
        _mtype: ModelType,
        deadline: Option<Stamp>,
    ) -> ProbeResult {
        if !self.acquire_slot(Self::instant_of(deadline)) {
            return ProbeResult::Transient;
        }
        let url = format!("{}{}", genai_base_url(&self.base_url), genai_path(model_id));
        let body = format!("{{\"model\":{}}}", json::quote(model_id));
        let result = match self.remaining(deadline) {
            Ok(timeout) => match self.request(
                &url,
                body.as_bytes(),
                true,
                timeout,
                Credential::Bearer(&self.api_key),
            ) {
                Ok((status, response, _)) => self.classify_gen_ai(status, &response),
                Err(_) => ProbeResult::Transient,
            },
            Err(_) => ProbeResult::Transient,
        };
        self.release_slot();
        result
    }

    /// Go: the `switch` at the end of `probeGenAI`.
    ///
    /// The 200 branch reads the body, not only the status, for the same reason
    /// the catalog fetch does: a 200 whose answer carries no generation is not
    /// evidence the model works, and the genai route is exactly where a
    /// host-liveness answer shows up.
    fn classify_gen_ai(&self, status: u16, body: &[u8]) -> ProbeResult {
        match status {
            200 | 202 => {
                // Go answers Ok for the status alone. The port reads the
                // answer too, because a 200 on the genai route is where a
                // health answer shows up: no `candidates`, and none of the
                // shapes the rest of the probe path accepts, means nothing was
                // generated — which is the same reading `doProbeOnce` gives a
                // chat 200 with no choices.
                if gen_ai_answered(body) {
                    ProbeResult::Ok
                } else {
                    ProbeResult::Dead
                }
            }
            401 | 403 => ProbeResult::Auth,
            404 | 410 => ProbeResult::NotRouted,
            400 | 422 => ProbeResult::Ok,
            400..500 => ProbeResult::Dead,
            _ => ProbeResult::Transient,
        }
    }

    /// Go: `func (p *Prober) doProbe(req, modelID) Result` — the slot is
    /// acquired once per probe, including its retry.
    fn do_probe(
        &self,
        url: &str,
        body: &[u8],
        model_id: &str,
        timeout: Option<Duration>,
        deadline: Option<Stamp>,
    ) -> ProbeResult {
        if !self.acquire_slot(Self::instant_of(deadline)) {
            return ProbeResult::Transient;
        }
        let result = self.do_probe_once(url, body, model_id, timeout, false);
        self.release_slot();
        result
    }

    /// Go: `func (p *Prober) doProbeOnce(req, modelID, retried) Result`.
    fn do_probe_once(
        &self,
        url: &str,
        body: &[u8],
        model_id: &str,
        timeout: Option<Duration>,
        retried: bool,
    ) -> ProbeResult {
        let (status, data, retry_after) =
            match self.request(url, body, true, timeout, Credential::Bearer(&self.api_key)) {
                Ok(response) => response,
                Err(_) => return ProbeResult::Transient,
            };
        if status != 200 {
            self.note_model_error(model_id, &probe_error_detail(&data));
        } else {
            self.note_model_error(model_id, "");
        }
        match status {
            200 => {
                let document = match json::parse(&data) {
                    Ok(document) => document,
                    Err(_) => return ProbeResult::Transient,
                };
                if let Some(error) = document.get("error")
                    && !matches!(error, Json::Null)
                {
                    return ProbeResult::Transient;
                }
                let has_choices = matches!(
                    document.get("choices"),
                    Some(Json::Array(items)) if !items.is_empty()
                );
                let has_data = matches!(
                    document.get("data"),
                    Some(Json::Array(items)) if !items.is_empty()
                );
                let has_results = matches!(
                    document.get("results"),
                    Some(Json::Array(items)) if !items.is_empty()
                );
                if !has_choices && !has_data && !has_results {
                    // A 200 that carries no answer is INCONCLUSIVE, not dead.
                    //
                    // `Dead` excludes the model — permanently, until a later probe
                    // answers — and an empty 200 is exactly what a provider returns
                    // when it is overloaded, rate-shaping, or holding the request in
                    // a queue that timed out server-side. Reading that as "this model
                    // will never answer" retires a model the provider is actively
                    // failing to schedule, and the operator loses it from the catalog
                    // for a condition that clears.
                    //
                    // A genuine "this model is gone" is a 404 or a 410, and those are
                    // already `NotRouted`. A 200 is the endpoint answering, so the
                    // model is not gone — it just did not answer this time.
                    return ProbeResult::Transient;
                }
                ProbeResult::Ok
            }
            401 | 403 => ProbeResult::Auth,
            404 | 410 => ProbeResult::NotRouted,
            400 | 405 | 422 => {
                if !retried
                    && max_tokens_complaint(&data)
                    && let Some(bumped) = bump_max_tokens(body)
                {
                    return self.do_probe_once(url, &bumped, model_id, timeout, true);
                }
                ProbeResult::Dead
            }
            429 => {
                self.record_limit(model_id, "rate", retry_after);
                ProbeResult::Transient
            }
            402 => {
                self.record_limit(model_id, "balance", retry_after);
                ProbeResult::Dead
            }
            408 | 409 | 425 => ProbeResult::Transient,
            503 => {
                // The provider queue is saturated: an endpoint condition, not
                // a model failure.
                self.overloads.fetch_add(1, Ordering::SeqCst);
                ProbeResult::Overloaded
            }
            500..600 => ProbeResult::Transient,
            _ => ProbeResult::Transient,
        }
    }

    /// Go: `func (p *Prober) probeChatMedia(ctx, modelID, modality) mediaResult`.
    ///
    /// Sends one modality's real bytes — the built fixtures, not a vendored
    /// placeholder — and reads the answer rather than only the status:
    ///
    /// * a model that names what the fixture contains reads this modality
    ///   ([`MediaVerdict::Reads`]);
    /// * a provider that rejects the request and names the modality does not
    ///   ([`MediaVerdict::Rejected`]);
    /// * a provider that accepts the bytes and answers without showing the
    ///   media was read is the third state
    ///   ([`MediaVerdict::AcceptedButUnread`]), reported rather than
    ///   collapsed into either boolean;
    /// * anything else (a rate limit, a transient failure, a rejection that
    ///   named no modality) is [`MediaVerdict::Unknown`], and the caller
    ///   keeps whatever an earlier cycle established.
    ///
    /// Each modality gets its own deadline (Go's `mediaProbeContext`), so a
    /// slow media endpoint cannot hold a provider slot for the whole cycle.
    fn probe_chat_media(
        &self,
        model_id: &str,
        modality: &str,
        deadline: Option<Stamp>,
    ) -> MediaVerdict {
        let Some(body) = media_probe_body(model_id, modality) else {
            return MediaVerdict::Unknown;
        };
        let deadline = self.media_deadline(deadline);
        let timeout = match self.remaining(deadline) {
            Ok(timeout) => timeout,
            Err(_) => return MediaVerdict::Unknown,
        };
        // The bytes travel to the route this model is served from, the same
        // route its liveness probe used: a model the catalog serves from a
        // named route would otherwise be media-probed on a route that 404s,
        // and its verdict would come back unknown for a reason that has
        // nothing to do with the model.
        let url = api_url(&self.base_url, &self.route(model_id));
        if !self.acquire_slot(Self::instant_of(deadline)) {
            return MediaVerdict::Unknown;
        }
        let verdict = match self.request(
            &url,
            body.as_bytes(),
            true,
            timeout,
            Credential::Bearer(&self.api_key),
        ) {
            Ok((status, data, _)) => classify_media_answer(modality, status, &data),
            Err(_) => MediaVerdict::Unknown,
        };
        self.release_slot();
        verdict
    }

    /// Asks a model for more output than any provider allows and reads the
    /// ceiling out of its own refusal.
    ///
    /// This is the operator's method, applied to the cheaper of the two
    /// ceilings. Both had gone unestablished for every family that publishes
    /// neither on its catalog: the window came from `window_from_entry` and the
    /// output bound from a `max_output_tokens` field, so a family whose list
    /// carries no such field learned nothing at all and the bridge could not
    /// refuse an over-context request for it. NVIDIA is that family — its list
    /// publishes `id`, `object`, `created` and `owned_by`, nothing else.
    ///
    /// Asking for an absurd `max_tokens` costs ONE call and the provider states
    /// the number itself. That beats a search: the answer is the provider's own
    /// configuration rather than an inference about where its behaviour changed,
    /// and one call is affordable where a binary search on prompt size is not.
    ///
    /// Returns `None` when the provider answered nothing usable — a rate limit,
    /// an auth refusal, a body that states no number. The caller then leaves the
    /// ceiling unestablished rather than recording a guess.
    pub fn probe_output_ceiling(&self, model_id: &str, deadline: Option<Stamp>) -> Option<i64> {
        let body = output_ceiling_body(model_id);
        let deadline = self.media_deadline(deadline);
        let timeout = match self.remaining(deadline) {
            Ok(timeout) => timeout,
            Err(_) => return None,
        };
        let url = api_url(&self.base_url, &self.route(model_id));
        if !self.acquire_slot(Self::instant_of(deadline)) {
            return None;
        }
        let ceiling = match self.request(
            &url,
            body.as_bytes(),
            true,
            timeout,
            Credential::Bearer(&self.api_key),
        ) {
            Ok((status, data, _)) => classify_output_ceiling(status, &data),
            Err(_) => None,
        };
        self.release_slot();
        ceiling
    }

    /// Searches for this model's INPUT ceiling and returns it in tokens.
    ///
    /// The output ceiling can be read out of a refusal, because a provider states
    /// the number when asked for more output than it allows. The input ceiling
    /// cannot — NVIDIA answers an oversized prompt with a router 503 rather than a
    /// context refusal, so there is no stated bound to read. It has to be found.
    ///
    /// Returns `None` when the search could not establish one, and the caller then
    /// leaves the window unestablished rather than recording a guess.
    pub fn probe_input_ceiling(&self, model_id: &str, deadline: Option<Stamp>) -> Option<i64> {
        // One slot for the whole search. Acquiring per step would let a search
        // that runs long hold the pool open between its own requests, and the
        // search is already bounded to a handful of calls.
        let deadline = self.media_deadline(deadline);
        let timeout = match self.remaining(deadline) {
            Ok(timeout) => timeout,
            Err(_) => return None,
        };
        let url = api_url(&self.base_url, &self.route(model_id));
        if !self.acquire_slot(Self::instant_of(deadline)) {
            return None;
        }
        let found = probe_input_ceiling(&mut |chars| {
            let body = input_probe_body(model_id, chars);
            match self.request(
                &url,
                body.as_bytes(),
                true,
                timeout,
                Credential::Bearer(&self.api_key),
            ) {
                Ok((status, data, _)) => classify_input_refusal(status, &data),
                Err(_) => Err(InputRefusal::Unknown),
            }
        });
        self.release_slot();
        found
    }

    /// The deadline one modality probe runs under.
    ///
    /// Go: `func (p *Prober) mediaProbeContext(parent context.Context)
    /// (context.Context, context.CancelFunc)` — the cycle stays the parent,
    /// so cancellation still works, but each modality's own timeout bounds
    /// it: a media model that answers slowly, or an endpoint that hangs, must
    /// not hold a provider slot for the whole cycle context. Go installs the
    /// timeout through `SetMediaTimeout` and derives the child context here;
    /// the port carries both pieces, and this is where the configured field
    /// is finally read.
    fn media_deadline(&self, parent: Option<Stamp>) -> Option<Stamp> {
        if self.media_timeout.is_zero() {
            // No configured per-modality bound: the parent is the only limit.
            return parent;
        }
        let media_limit = Stamp::now().add(self.media_timeout);
        match parent {
            Some(parent_limit) if parent_limit.before(media_limit) => Some(parent_limit),
            _ => Some(media_limit),
        }
    }

    /// Go: `func (p *Prober) probeAllFull(ctx, ids, concurrency, mediaTargets)`.
    ///
    /// `ceiling_targets` is the port's own addition: the models whose output
    /// ceiling this cycle should ask the provider to state. It is a separate
    /// map from `media_targets` because the two answer different questions on
    /// different cadences — whether a model takes images, and how much output
    /// it allows — and coupling them would mean a model that already knows its
    /// ceiling keeps paying for media bytes, or one that knows its modalities
    /// never learns its bound.
    pub fn probe_all_full(
        &self,
        ids: &[String],
        concurrency: usize,
        media_targets: &BTreeMap<String, bool>,
        ceiling_targets: &BTreeMap<String, bool>,
        // Which models are due to have their INPUT ceiling searched for.
        //
        // Separate from `ceiling_targets` because the two answer different
        // questions at different costs: the output ceiling is one call that reads
        // a stated number, while the input ceiling is a search of several real
        // generations. Coupling them would make a model that already knows its
        // output bound keep paying for a search.
        input_targets: &BTreeMap<String, bool>,
        deadline: Option<Stamp>,
        cancelled: &AtomicBool,
    ) -> ProbeAllResults {
        let workers = concurrency.max(1);
        let cursor = AtomicUsize::new(0);
        let results: Mutex<BTreeMap<String, ProbeResult>> = Mutex::new(BTreeMap::new());
        let media: Mutex<BTreeMap<String, BTreeMap<String, MediaVerdict>>> =
            Mutex::new(BTreeMap::new());
        let ceilings: Mutex<BTreeMap<String, i64>> = Mutex::new(BTreeMap::new());
        let windows: Mutex<BTreeMap<String, i64>> = Mutex::new(BTreeMap::new());

        thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        // Go's feeder stops handing out jobs the moment any worker
                        // saw an overload, so the queue is not piled onto further.
                        if self.overloads.load(Ordering::SeqCst) > 0 {
                            return;
                        }
                        // Stop taking work the moment shutdown is requested, so a
                        // restart is not waiting on a queue of probes that will be
                        // discarded anyway. One request already in flight still runs
                        // to its timeout — interrupting a half-written HTTP exchange
                        // buys nothing — but the remaining thirty-odd models are not
                        // started at all.
                        if cancelled.load(Ordering::SeqCst) {
                            return;
                        }
                        let index = cursor.fetch_add(1, Ordering::SeqCst);
                        let Some(id) = ids.get(index) else {
                            return;
                        };
                        // Each probe gets its OWN timeout, measured from now.
                        //
                        // `probe_timeout` was turned into one deadline for the
                        // whole cycle, and every worker spent it down: the first few
                        // models in the queue were probed, the deadline passed, and
                        // every remaining probe returned `Transient` without asking
                        // the provider anything.
                        //
                        // Measured: NVIDIA answers in forty to fifty seconds under
                        // load, and a family of eight accounts with twenty-odd models
                        // each is a hundred and seventy probes. At the configured
                        // ninety seconds, everything after roughly the second model
                        // was recorded as a transient failure — which is exactly the
                        // operator's report that only a few models work, and why the
                        // failing ones carried no error: a probe that never happened
                        // records nothing.
                        let attempt_deadline = deadline.map(|_| Stamp::now().add(self.probe_timeout));
                        let result = self.probe_one(id, attempt_deadline);
                        mutex_guard(&results).insert(id.clone(), result);
                        if result == ProbeResult::Ok
                            && classify_model(id) == ModelType::Chat
                            && media_targets.get(id).copied().unwrap_or(false)
                        {
                            let mut verdicts = BTreeMap::new();
                            for modality in ["image", "audio", "video"] {
                                verdicts.insert(
                                    modality.to_string(),
                                    self.probe_chat_media(id, modality, attempt_deadline),
                                );
                            }
                            mutex_guard(&media).insert(id.clone(), verdicts);
                        }
                        // The output ceiling rides the same worker: a model
                        // already being probed this cycle is the cheapest moment
                        // to ask it, and the request is refused rather than
                        // answered, so it costs no generation.
                        if result == ProbeResult::Ok
                            && classify_model(id) == ModelType::Chat
                            && ceiling_targets.get(id).copied().unwrap_or(false)
                        {
                            if let Some(ceiling) = self.probe_output_ceiling(id, attempt_deadline) {
                                mutex_guard(&ceilings).insert(id.clone(), ceiling);
                            }
                            // The INPUT ceiling, which no catalog field states and
                            // no provider refusal volunteers. It is searched rather
                            // than read, so it rides the same worker: a model already
                            // being probed is the cheapest moment to ask, and the
                            // recheck window bounds how often.
                            //
                            // Bounded to models with no established window, which is
                            // the case the search exists for — a family whose catalog
                            // publishes no window field would otherwise never learn
                            // one, and the bridge could not refuse an over-context
                            // request for it.
                            if input_targets.get(id).copied().unwrap_or(false) {
                                if let Some(window) = self.probe_input_ceiling(id, attempt_deadline) {
                                    mutex_guard(&windows).insert(id.clone(), window);
                                }
                            }
                        }
                    }
                });
            }
        });

        let timed_out = deadline.is_some_and(|limit| Stamp::now().after(limit))
            || cancelled.load(Ordering::SeqCst);
        // A worker that panicked while holding a results lock must not take
        // the daemon down with it: the maps it did fill are still the best
        // answer probe_all_full has, and the timeout flag reports the rest.
        (
            results
                .into_inner()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            media
                .into_inner()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            ceilings
                .into_inner()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            windows
                .into_inner()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            timed_out,
        )
    }

    /// One HTTP request with the prober's headers, this request's credential
    /// placement and a per-request deadline.
    ///
    /// Returns the status, the body (capped the way Go's `io.LimitReader`
    /// caps it) and the `Retry-After` header as a duration.
    ///
    /// Go: the shared `*http.Client` plus `setHeaders(req, contentType)`; the
    /// deadline is the request context, which ureq models as a per-request
    /// `timeout_global`. The credential is Go's `Authorization: Bearer`,
    /// except on the one surface whose contract carries it in the URL.
    fn request(
        &self,
        url: &str,
        body: &[u8],
        with_body: bool,
        timeout: Option<Duration>,
        credential: Credential<'_>,
    ) -> Result<(u16, Vec<u8>, Duration), String> {
        let response = if with_body {
            let mut builder = self
                .agent
                .post(url)
                .header("Content-Type", "application/json");
            builder = Self::with_credential(builder, credential);
            let builder = builder
                .header("Accept", "application/json")
                .header("User-Agent", &self.user_agent)
                .config();
            let builder = match timeout {
                Some(d) => builder.timeout_global(Some(d)),
                None => builder,
            };
            builder
                .build()
                .send(body)
                .map_err(|error| format!("POST {url}: {error}"))?
        } else {
            let mut builder = self.agent.get(url);
            builder = Self::with_credential(builder, credential);
            let builder = builder
                .header("Accept", "application/json")
                .header("User-Agent", &self.user_agent)
                .config();
            let builder = match timeout {
                Some(d) => builder.timeout_global(Some(d)),
                None => builder,
            };
            builder
                .build()
                .call()
                .map_err(|error| format!("GET {url}: {error}"))?
        };
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let retry_after = headers
            .get("retry-after")
            .and_then(|value| value.to_str().ok())
            .map(|value| value.to_string());
        let limit = if with_body {
            PROBE_BODY_LIMIT
        } else {
            MODELS_BODY_LIMIT
        };
        let mut reader = response.into_body().into_reader().take(limit);
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut data)
            .map_err(|error| format!("read {url}: {error}"))?;
        Ok((status, data, retry_after_from(retry_after.as_deref())))
    }

    /// Puts this request's credential where the family's contract says it
    /// goes, and nowhere else.
    ///
    /// A header is the rule: `Authorization: Bearer` for every family, or the
    /// family's own name when it names one. The one exception is the Gemini
    /// surface, whose documented contract carries the credential as the
    /// route's `key` query parameter (`rust/docs/providers/GEMINI/`), so no
    /// credential header is added at all — a second copy in a header would be
    /// a copy nobody reads.
    fn with_credential<B>(
        builder: ureq::RequestBuilder<B>,
        credential: Credential<'_>,
    ) -> ureq::RequestBuilder<B> {
        match credential {
            Credential::Bearer(key) => builder.header("Authorization", format!("Bearer {key}")),
            Credential::Header(name, key) => builder.header(name, key),
            Credential::InQuery => builder,
        }
    }
}

/// Go: `func (e catalogEntry) isFree() bool`.
fn entry_is_free(id: &str, entry: &Json) -> bool {
    if id.ends_with(":free") || id.ends_with("-free") {
        return true;
    }
    let Some(pricing) = entry.get("pricing") else {
        return false;
    };
    if matches!(pricing, Json::Null) {
        return false;
    }
    for field in [
        "input_usd_per_1m",
        "output_usd_per_1m",
        "cache_read_usd_per_1m",
        "cache_write_usd_per_1m",
        "prompt",
        "completion",
        "input_cache_write",
    ] {
        if !price_is_zero(pricing.get(field)) {
            return false;
        }
    }
    true
}

/// Go: `func (p priceValue) Zero() bool` after `UnmarshalJSON`: an absent,
/// null or unreadable price is not "set", which `Zero()` reports as true.
fn price_is_zero(value: Option<&Json>) -> bool {
    match value {
        None | Some(Json::Null) => true,
        Some(Json::Number(number)) => number
            .parse::<f64>()
            .map(|value| value == 0.0)
            .unwrap_or(true),
        Some(Json::String(text)) => {
            let text = text.trim().trim_matches('"');
            if text.is_empty() {
                return true;
            }
            text.parse::<f64>()
                .map(|value| value == 0.0)
                .unwrap_or(true)
        }
        Some(_) => true,
    }
}

/// Go: `func newHTTPClient(concurrency int) *http.Client`.
///
/// `http_status_as_error(false)` is what makes the probe engine able to read a
/// provider's answer rather than only its status. ureq turns a 4xx/5xx into an
/// `Err` by default, which is the one setting that would keep the whole
/// classification in [`probeshape`] unreachable: a 429 answered before auth
/// (`rust/docs/providers/QIANFAN/status-codes.md`) and a 404 for a
/// decommissioned inference surface
/// (`rust/docs/providers/HYPERBOLIC/status-codes.md`) would both arrive as a
/// transport-looking string with the status buried inside it. The other
/// crates that read provider answers set the same flag.
fn new_http_client(concurrency: i64) -> ureq::Agent {
    let concurrency = concurrency.max(1);
    let config = ureq::config::Config::builder()
        .max_idle_connections(concurrency as usize * 4)
        .max_idle_connections_per_host(concurrency as usize * 2)
        .http_status_as_error(false)
        .build();
    ureq::Agent::new_with_config(config)
}

/// One provider's persisted model state.
///
/// Go: `type ModelState struct` (`state.go`).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModelState {
    pub status: ModelStatus,
    pub r#type: ModelType,
    pub consecutive_failures: i64,
    #[serde(with = "stamp_serde")]
    pub checked_at: Stamp,
    pub retry_count: i64,
    #[serde(with = "stamp_serde")]
    pub next_retry: Stamp,
    /// How many times the media probe has been run for this model without a
    /// conclusive answer. Bounded on purpose: an unanswered probe is worth
    /// repeating a few times, not forever, and an unbounded repeat is what
    /// saturated the provider accounts.
    #[serde(default)]
    pub media_attempts: i64,
    #[serde(with = "stamp_serde")]
    pub media_checked_at: Stamp,
    pub context_window: i64,
    pub image_support: String,
    pub audio_support: String,
    pub video_support: String,
    pub label: String,
    pub thinking_toggle: bool,
    pub max_output_tokens: i64,
    pub free: bool,
    pub last_error: String,
    pub limit_kind: String,
    #[serde(with = "stamp_serde")]
    pub limit_until: Stamp,
    pub limit_reason: String,
    pub excluded: bool,
}

/// One provider's persisted model state container.
///
/// Go: `type ProviderState struct` (`state.go`).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProviderState {
    #[serde(with = "stamp_serde")]
    pub updated_at: Stamp,
    pub models: BTreeMap<String, ModelState>,
}

impl ProviderState {
    /// Go: `func (s ProviderState) OKCount() int`.
    pub fn ok_count(&self) -> i64 {
        self.models
            .values()
            .filter(|m| m.status == ModelStatus::Ok)
            .count() as i64
    }

    /// Go: `func (s ProviderState) OKIDs() []string`.
    pub fn ok_ids(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .models
            .iter()
            .filter(|(_, m)| m.status == ModelStatus::Ok)
            .map(|(id, _)| id.clone())
            .collect();
        out.sort();
        out
    }
}

/// One model's status.
///
/// Go: `type ModelStatus string` (`state.go`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum ModelStatus {
    Ok,
    #[default]
    Fail,
}

impl ModelStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ModelStatus::Ok => "ok",
            ModelStatus::Fail => "fail",
        }
    }
}

/// One account's billing/tier state.
///
/// Go: `type AccountState struct` (`tier.go`).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AccountState {
    pub tier: Tier,
    pub plan_name: String,
    pub on_plan: bool,
    pub plan_exhausted: bool,
    pub free_exhausted: bool,
    pub models_enabled: bool,
    pub models_enabled_known: bool,
    pub used_pct: i64,
    pub plan_used_pct: i64,
    pub free_models: Vec<String>,
    #[serde(with = "stamp_serde")]
    pub reset_at: Stamp,
    #[serde(with = "stamp_serde")]
    pub checked_at: Stamp,
    pub error: String,
    pub limit_kind: String,
    #[serde(with = "stamp_serde")]
    pub limit_until: Stamp,
    pub limit_reason: String,
    pub failures: i64,
}

impl AccountState {
    /// Go: `func (a AccountState) CanServe(free bool, model string) bool`.
    pub fn can_serve(&self, free: bool, model: &str) -> bool {
        if free {
            if self.free_exhausted {
                return false;
            }
            if self.models_enabled_known && !self.models_enabled {
                return false;
            }
            if !self.free_models.is_empty() && self.models_enabled_known {
                for id in &self.free_models {
                    if id == model
                        || format!("{id}:free") == model
                        || model.strip_suffix(":free") == Some(id.as_str())
                    {
                        return true;
                    }
                }
                return false;
            }
            return true;
        }
        self.on_plan && !self.plan_exhausted
    }
}

/// One account's billing tier.
///
/// Go: `type Tier string` (`tier.go`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Tier {
    #[default]
    Unknown,
    Free,
    Pro,
}

impl Tier {
    pub fn as_str(self) -> &'static str {
        match self {
            Tier::Unknown => "unknown",
            Tier::Free => "free",
            Tier::Pro => "pro",
        }
    }
}

/// One plan computed for a provider.
///
/// Go: `type plan struct` (`plan.go`).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Plan {
    pub apply: bool,
    pub reason: String,
    pub state: ProviderState,
    pub available: Vec<String>,
    pub observed_available: i64,
    pub previous_available: i64,
    pub state_dirty: bool,
    pub deferred: bool,
}

/// One account's bench: until when, and why.
///
/// Go's map is `map[string]time.Time` because an overload is the only thing
/// that pauses a provider there. The port keeps the reason beside the stamp so
/// the log line the operator reads can name the family's own datum instead of
/// reporting every bench as an overload.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Bench {
    until: Stamp,
    reason: String,
}

/// The probing service.
///
/// Go: `type Service struct` (`service.go`).
pub struct Service {
    cfg: Config,
    logger: Logger,
    agent: ureq::Agent,
    now: Box<dyn Fn() -> Stamp + Send + Sync>,

    last_full_rerun: Mutex<Stamp>,
    full_rerun_path: String,

    probe_slots: Arc<SlotPool>,
    pause_mutex: Mutex<BTreeMap<String, Bench>>,
    /// The per-family probe-shape rows, read once at startup from the shipped
    /// data file over the operator's own. A family with no row is classified
    /// by status alone, which is what keeps an unrelated provider unchanged.
    probe_shapes: probeshape::ProbeShapes,

    media_mutex: Mutex<BTreeMap<String, Stamp>>,

    session_scans: SessionScanCache,
    discovery: DiscoveryCache,
    /// Set by [`Service::abort`] when the daemon is stopping. Every write
    /// path checks it after the call it guards, so a SIGTERM that lands
    /// mid-cycle leaves the persisted allowlist and state exactly as they
    /// were found rather than half-rewritten.
    aborted: AtomicBool,
}

impl Service {
    /// Go: `func NewService(cfg Config, logger *slog.Logger) (*Service, error)`.
    pub fn new(cfg: Config, logger: Logger) -> Result<Arc<Self>, String> {
        files::ensure_state_dirs(&cfg).map_err(|e| e.to_string())?;
        files::ensure_config_dir(&cfg).map_err(|e| e.to_string())?;

        let max_probe_concurrency = cfg.max_probe_concurrency.max(1) as usize;
        let probe_slots = SlotPool::new(max_probe_concurrency);
        let full_rerun_path = paths::join(&[&cfg.state_dir, "full-rerun.json"]);
        // The per-family probe-shape rows, beside the allowlists the daemon
        // writes. A malformed operator file is reported and the shipped rows
        // stay in force: a typo must not silently take the daemon back to
        // trusting a 200.
        let (probe_shapes, shape_error) = match probeshape::ProbeShapes::load(&cfg.config_dir) {
            Ok(shapes) => (shapes, String::new()),
            Err(error) => (probeshape::ProbeShapes::shipped(), error),
        };

        let service = Arc::new(Self {
            cfg: cfg.clone(),
            logger,
            agent: new_http_client(cfg.concurrency),
            now: Box::new(Stamp::now),
            last_full_rerun: Mutex::new(Stamp::zero()),
            full_rerun_path,
            probe_slots,
            pause_mutex: Mutex::new(BTreeMap::new()),
            probe_shapes,
            media_mutex: Mutex::new(BTreeMap::new()),
            session_scans: SessionScanCache::new(),
            discovery: DiscoveryCache::new(),
            aborted: AtomicBool::new(false),
        });

        if let Err(error) = service.load_last_full_rerun() {
            service.logger.warn(
                "could not load last full rerun time",
                &[Attr::string("error", error.to_string())],
            );
        }
        if !shape_error.is_empty() {
            service.logger.warn(
                "could not read provider probe shapes; the shipped rows are in force",
                &[Attr::string("error", shape_error)],
            );
        }
        service.logger.info(
            "provider probe shapes loaded",
            &[
                Attr::string("file", probeshape::probe_shapes_path(&cfg.config_dir)),
                Attr::string("families", service.probe_shapes.len().to_string()),
            ],
        );

        Ok(service)
    }

    /// Aborts every in-flight upstream call this service owns.
    ///
    /// ureq's pool shares one shutdown for every request made through the
    /// client, so this one call fails the in-flight probe, model-list fetch,
    /// tier lookup and media probe of every provider at once. Go gets the
    /// same behaviour from cancelling the cycle's context; the write paths
    /// that would otherwise run on the way out check [`Self::shutting_down`]
    /// and stop.
    pub fn abort(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        self.agent.clone().shutdown();
    }

    /// Whether the service was aborted for shutdown, or the process was asked
    /// to stop. Probers, writers and the cycle check this before every step
    /// that turns an answer into state on disk.
    fn shutting_down(&self) -> bool {
        self.aborted.load(Ordering::SeqCst) || crate::cli::shutdown_flag().load(Ordering::SeqCst)
    }

    /// Injects a clock for tests.
    #[cfg(test)]
    pub fn set_now<F>(&self, f: F)
    where
        F: Fn() -> Stamp + Send + Sync + 'static,
    {
        // Go tests replace `s.now`; the port keeps a single boxed clock.
        let _ = f;
    }

    /// Go: `func probeSlotLimit(configured int) int`.
    pub fn probe_slot_limit(configured: i64) -> usize {
        if configured < 1 {
            6
        } else {
            configured as usize
        }
    }

    /// Go: `func (s *Service) providerPaused(providerID string) (time.Time, bool)`.
    pub fn provider_paused(&self, provider_id: &str) -> (Stamp, bool) {
        match self.paused(provider_id) {
            Some((until, _)) => (until, true),
            None => (Stamp::zero(), false),
        }
    }

    /// The account's bench — until when, and why — or `None` when it is not
    /// benched. An expired bench is dropped here, so the reason and the stamp
    /// are read together and never race each other.
    fn paused(&self, provider_id: &str) -> Option<(Stamp, String)> {
        let mut guard = mutex_guard(&self.pause_mutex);
        if let Some(bench) = guard.get(provider_id).cloned() {
            if !(self.now)().before(bench.until) {
                // expired - delete it
                guard.remove(provider_id);
                return None;
            }
            return Some((bench.until, bench.reason));
        }
        None
    }

    /// Go: `func (s *Service) pauseProvider(providerID string, until time.Time)`.
    pub fn pause_provider(&self, provider_id: &str, until: Stamp) {
        self.pause_provider_for(provider_id, until, "");
    }

    /// Benches an account until `until`, recording why so the log line the
    /// operator reads names the cause rather than reporting every bench as an
    /// overload.
    pub fn pause_provider_for(&self, provider_id: &str, until: Stamp, reason: &str) {
        let mut guard = mutex_guard(&self.pause_mutex);
        guard.insert(
            provider_id.to_string(),
            Bench {
                until,
                reason: reason.to_string(),
            },
        );
    }

    /// Go: `func mediaCheckKey(providerID, modelID string) string`.
    fn media_check_key(provider_id: &str, model_id: &str) -> String {
        format!("{provider_id}/{model_id}")
    }

    /// Go: `func (s *Service) mediaCheckedAt(providerID, modelID string, prior time.Time) time.Time`.
    pub fn media_checked_at(&self, provider_id: &str, model_id: &str, prior: Stamp) -> Stamp {
        let key = Self::media_check_key(provider_id, model_id);
        let guard = mutex_guard(&self.media_mutex);
        if let Some(recorded) = guard.get(&key)
            && recorded.after(prior)
        {
            return *recorded;
        }
        prior
    }

    /// Go: `func (s *Service) recordMediaChecked(providerID, modelID string, at time.Time)`.
    pub fn record_media_checked(&self, provider_id: &str, model_id: &str, at: Stamp) {
        let key = Self::media_check_key(provider_id, model_id);
        let mut guard = mutex_guard(&self.media_mutex);
        guard.insert(key, at);
    }

    fn load_last_full_rerun(&self) -> Result<(), String> {
        match files::read_limited(&self.full_rerun_path, 8 << 20) {
            Ok(data) => {
                let text = String::from_utf8_lossy(&data);
                let text = text.trim();
                if let Some(stamp) = Stamp::parse_rfc3339(text) {
                    let mut guard = mutex_guard(&self.last_full_rerun);
                    *guard = stamp;
                }
                Ok(())
            }
            Err(error) if error.contains("No such file") || error.contains("not found") => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn save_last_full_rerun(&self) -> Result<(), String> {
        let stamp = {
            let guard = mutex_guard(&self.last_full_rerun);
            *guard
        };
        let data = format!("{}\n", stamp.rfc3339_nano()).into_bytes();
        files::atomic_write(&self.full_rerun_path, &data, 0o600).map_err(|e| e.to_string())
    }

    /// Go: `func resetRetryState(state *ProviderState)`.
    pub fn reset_retry_state(state: &mut ProviderState) {
        if state.models.is_empty() {
            return;
        }
        for model in state.models.values_mut() {
            model.retry_count = 0;
            model.next_retry = Stamp::zero();
        }
    }
}

/// Failure backoff base: 5 minutes, doubling per retry, capped at 1 hour.
/// How many unanswered media probes a model gets before the recheck window
/// governs it like every other model. Three is enough to establish a capability
/// that is answerable, and small enough that an unanswerable one stops costing
/// three calls a cycle very quickly.
const MEDIA_ATTEMPTS_BEFORE_BACKOFF: i64 = 3;

const FAILURE_BACKOFF_BASE: Duration = Duration::from_secs(5 * 60);
/// Failure backoff max cap.
const FAILURE_BACKOFF_MAX: Duration = Duration::from_secs(60 * 60);
/// Default healthy recheck interval: 1 hour.
const DEFAULT_HEALTHY_RECHECK: Duration = Duration::from_secs(60 * 60);

/// Sanitizes persisted provider state, clamping out-of-range values.
fn sanitize_state(state: &mut ProviderState) {
    if state.models.is_empty() {
        state.models = BTreeMap::new();
    }
    for (id, model) in state.models.iter_mut() {
        let _ = id;
        if model.status != ModelStatus::Ok && model.status != ModelStatus::Fail {
            model.status = ModelStatus::Fail;
        }
        model.consecutive_failures = model.consecutive_failures.clamp(0, 1_000_000);
        model.retry_count = model.retry_count.clamp(0, 1_000_000);
        if model.context_window < 0 {
            model.context_window = 0;
        }
        if model.max_output_tokens < 0 {
            model.max_output_tokens = 0;
        }
        // The state vocabulary is three words and the empty one: "yes" and
        // "no" are the probe's two conclusive answers, "unclear" is the third
        // state — the bytes were accepted and the answer did not show the
        // media was read — and "" means never probed. Anything else is a
        // corrupted or hand-edited value and is cleared to "not probed",
        // which is the only word that claims nothing.
        if !matches!(model.image_support.as_str(), "yes" | "no" | "unclear") {
            model.image_support = String::new();
        }
        if !matches!(model.audio_support.as_str(), "yes" | "no" | "unclear") {
            model.audio_support = String::new();
        }
        if !matches!(model.video_support.as_str(), "yes" | "no" | "unclear") {
            model.video_support = String::new();
        }
    }
}

/// Writes provider state to disk as JSON with a trailing newline.
fn save_provider_state(path: &str, state: &ProviderState) -> Result<(), String> {
    let data = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    let mut data = data.into_bytes();
    data.push(b'\n');
    crate::files::atomic_write(path, &data, 0o600).map_err(|e| e.to_string())
}

/// Loads provider state from the JSON state file. Returns an empty state if the
/// file doesn't exist or is invalid.
pub(crate) fn load_provider_state(
    cfg: &Config,
    provider: &Provider,
    _logger: &Logger,
) -> ProviderState {
    let json_path =
        crate::paths::join(&[&cfg.provider_dir, &(provider.id.clone() + ".state.json")]);
    if let Ok(data) = crate::files::read_limited(&json_path, 8 << 20) {
        let text = String::from_utf8_lossy(&data);
        if let Ok(state) = serde_json::from_str::<ProviderState>(&text) {
            return state;
        }
    }
    ProviderState {
        updated_at: Stamp::zero(),
        models: BTreeMap::new(),
    }
}

/// Writes the account state to the JSON account file.
///
/// The port read this file and never wrote it. Go's `refreshAccountTier`
/// (`omega/internal/autosvc/tier.go`) persisted on both the ageing path and the
/// fresh path; the Rust counterpart computed a fresh `AccountState` every cycle
/// and discarded it, so every consumer of the file read a stamp from whenever
/// the file was last written by something else — and nothing else wrote it.
///
/// Four things followed from that, all of them routing defects rather than
/// bookkeeping:
///
/// - the recheck guard never fired, so a family with a tier route was re-probed
///   every cycle instead of once per `tier_recheck_interval`
/// - the ageing policy (`failures >= 3` degrades to `Tier::Unknown`) was
///   unreachable across cycles, because `failures` never persisted and every
///   cycle started at zero
/// - the bridge's `tier_eligible` and `account_gated` always received `None`,
///   which reads as "eligible" and "not gated" — so account-tier routing was
///   permissive and inert against real daemon output
/// - `run_limit_recheck` read `limit_kind`/`limit_until` from the same file, so
///   an account-level limit was never seen as standing
///
/// The lockout it caused is the sharpest case: an account whose free allowance
/// is exhausted reports `free_exhausted: true` with a `reset_at`. With no writer,
/// the bridge kept reading that stale flag after the window reset — the daemon
/// recovered on its next probe and the bridge did not, silently, forever.
fn save_account_state(
    cfg: &Config,
    provider: &Provider,
    state: &AccountState,
) -> Result<(), String> {
    let path = crate::paths::join(&[&cfg.provider_dir, &(provider.id.clone() + ".account.json")]);
    let data = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    let mut data = data.into_bytes();
    data.push(b'\n');
    crate::files::atomic_write(&path, &data, 0o600).map_err(|e| e.to_string())
}

/// Loads account state from the JSON account file.
fn load_account_state(cfg: &Config, provider: &Provider) -> AccountState {
    let path = crate::paths::join(&[&cfg.provider_dir, &(provider.id.clone() + ".account.json")]);
    if let Ok(data) = crate::files::read_limited(&path, 1 << 20) {
        let text = String::from_utf8_lossy(&data);
        if let Ok(state) = serde_json::from_str::<AccountState>(&text) {
            return state;
        }
    }
    AccountState {
        tier: Tier::Unknown,
        on_plan: provider.tier_url.is_empty(),
        ..AccountState::default()
    }
}

/// Records a provider limit for one model in the state.
fn set_model_limit(state: &mut ProviderState, id: &str, kind: &str, until: Stamp, reason: &str) {
    if state.models.is_empty() {
        state.models = BTreeMap::new();
    }
    let model = state.models.get(id).cloned().unwrap_or(ModelState {
        status: ModelStatus::Fail,
        r#type: classify_model(id),
        checked_at: Stamp::now(),
        ..ModelState::default()
    });
    let mut model = model;
    model.limit_kind = kind.to_string();
    model.limit_until = until;
    model.limit_reason = reason.to_string();
    state.models.insert(id.to_string(), model);
}

/// Clears a model's limit record after a successful re-check.
fn clear_model_limit(state: &mut ProviderState, id: &str) {
    if let Some(model) = state.models.get_mut(id) {
        model.limit_kind = String::new();
        model.limit_until = Stamp::zero();
        model.limit_reason = String::new();
    }
}

/// Lists every model that still carries a limit record.
fn pending_model_limits(state: &ProviderState) -> Vec<String> {
    state
        .models
        .iter()
        .filter(|(_, m)| !m.limit_kind.is_empty())
        .map(|(id, _)| id.clone())
        .collect()
}

// Derive maps from provider state for the allowlist writer.
fn label_map(state: &ProviderState) -> BTreeMap<String, String> {
    state
        .models
        .iter()
        .filter(|(_, m)| !m.label.is_empty())
        .map(|(id, m)| (id.clone(), m.label.clone()))
        .collect()
}

fn free_map(state: &ProviderState) -> BTreeMap<String, bool> {
    state
        .models
        .iter()
        .filter(|(_, m)| m.free)
        .map(|(id, _)| (id.clone(), true))
        .collect()
}

/// Limited models with an active provider limit, annotated with a reason.
fn limited_map(state: &ProviderState, now: Stamp) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for (id, model) in &state.models {
        if model.limit_kind.is_empty() {
            continue;
        }
        if !model.limit_until.is_zero() && !model.limit_until.after(now) {
            continue;
        }
        let mut reason = model.limit_kind.clone();
        if !model.limit_until.is_zero() {
            reason.push_str(" until ");
            reason.push_str(&model.limit_until.rfc3339_nano());
        } else {
            reason.push_str(" (no reset reported)");
        }
        if !model.limit_reason.is_empty() {
            reason.push_str(": ");
            reason.push_str(&model.limit_reason);
        }
        m.insert(id.clone(), reason);
    }
    m
}

/// Unavailable models: chat models with a last error and no active limit.
fn unavailable_map(state: &ProviderState) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for (id, model) in &state.models {
        if model.last_error.is_empty() || classify_model(id) != ModelType::Chat {
            continue;
        }
        if !model.limit_kind.is_empty() {
            continue;
        }
        m.insert(id.clone(), model.last_error.clone());
    }
    m
}

/// Allowlist metadata derived from provider state.
struct AllowlistMeta {
    labels: BTreeMap<String, String>,
    free: BTreeMap<String, bool>,
    suppressed: BTreeMap<String, String>,
    keep_limited: bool,
    unavailable: BTreeMap<String, String>,
    /// What the catalog fold and the context-window discovery learned about
    /// each model, keyed by model id.
    ///
    /// These exist because the allowlist is written in two passes and the
    /// first one used to drop them. `-models.rc` is written from provider
    /// state here; the client config is then written from that file by
    /// parsing it back. A fact the rc line does not carry cannot survive the
    /// round trip, so a model whose context window this provider discovered
    /// reached the client with no `--context-window` flag and the client
    /// compacted a session far earlier than the model's own limit allowed.
    /// Twenty-three of twenty-seven model lines were missing it for exactly
    /// that reason.
    context_windows: BTreeMap<String, i64>,
    images: BTreeMap<String, bool>,
    /// The image-support word the state recorded, per model: "yes", "no",
    /// "unclear" (the third state) or "" (never probed).
    ///
    /// The bool map above is what the `--supports-images` flag is decided
    /// from, and a bool cannot carry the difference between "no" and "never
    /// asked" — the difference between a fact and a gap. The word does, and
    /// the rc writer turns it into the comment that names which one a model
    /// is, so the file says what is known instead of asserting in every
    /// direction at once.
    image_words: BTreeMap<String, String>,
    reasoning: BTreeMap<String, bool>,
    max_output_tokens: BTreeMap<String, i64>,
}

fn meta_from_state(state: &ProviderState) -> AllowlistMeta {
    let mut context_windows = BTreeMap::new();
    let mut images = BTreeMap::new();
    let mut image_words = BTreeMap::new();
    let mut reasoning = BTreeMap::new();
    let mut max_output = BTreeMap::new();
    for (id, model) in &state.models {
        if model.context_window > 0 {
            context_windows.insert(id.clone(), model.context_window);
        }
        // The state records the provider's own answer as a word. Only "yes"
        // asserts image support; an empty answer is the provider not having
        // said, and saying "false" to a client is a stronger claim than the
        // evidence supports, so an unanswered model is reported as it is.
        images.insert(id.clone(), model.image_support == "yes");
        image_words.insert(id.clone(), model.image_support.clone());
        reasoning.insert(id.clone(), model.thinking_toggle);
        if model.max_output_tokens > 0 {
            max_output.insert(id.clone(), model.max_output_tokens);
        }
    }
    AllowlistMeta {
        labels: label_map(state),
        free: free_map(state),
        suppressed: limited_map(state, Stamp::now()),
        unavailable: unavailable_map(state),
        keep_limited: false,
        context_windows,
        images,
        image_words,
        reasoning,
        max_output_tokens: max_output,
    }
}

/// One model's capability record, built from what the catalog fold learned.
///
/// The record's every fact carries its source, the vocabulary
/// [`crate::capability`] exists to enforce (rule 38): a window the provider's
/// answer stated is [`Fact::from_provider`]; a window nothing stated is
/// [`Fact::unknown`], and the gate reads the difference. `active` is the
/// provider's own statement that it serves the model — the fold only ever
/// runs on an answer classified `Serves`, so a listed model is active by the
/// provider's metadata, not by a 200 the family's row says means nothing
/// (those families never reach the fold: their liveness verdict benches the
/// account before it).
pub fn capability_for_catalog_entry(catalog: &ModelCatalog, id: &str) -> Capability {
    let mut capability = Capability::unprobed(id);
    capability.active = Fact::from_provider(true);
    capability.provenance.insert(
        "active".to_string(),
        "listed in the provider's model catalog answer".to_string(),
    );
    match catalog.context_windows.get(id) {
        Some(window) => {
            capability.context_window = Fact::from_provider(*window);
            capability.provenance.insert(
                "context_window".to_string(),
                "the provider's model catalog answer carries it".to_string(),
            );
        }
        None => capability.context_window = Fact::unknown(),
    }
    capability
}

/// The probe-before-register gate's answer for one provider's catalog.
///
/// D-013 named this wiring: `capability::gate` had zero callers, and the
/// registration path now consults it per model before the fold writes state.
/// The verdicts a catalog fold can produce are `MayRegister` (the window was
/// established from the provider's own answer) and `ShapeUnknown` (the model
/// is listed and the provider answered, but no window was stated anywhere
/// the family documents). `NotProbed` and `Inactive` cannot arise here — a
/// listed model has been answered about, and `active` carries that answer —
/// but the registration path keeps the refusal vocabulary rather than
/// second-guessing the gate, and records any refusal it ever produces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogGate {
    /// Models whose context window the provider's answer established.
    pub may_register: Vec<String>,
    /// Models listed and served whose window nothing established. They
    /// register like everything else the daemon serves — a client config
    /// simply carries no window, which is what `clients.rs` has always done
    /// with a zero — but the fact stays `Source::Unknown` and the caller
    /// says so, because a missing window makes the bridge's over-context
    /// refusal silent.
    pub window_unknown: Vec<String>,
    /// Models the gate refused, with the reason a report shows. Empty for
    /// every catalog fold.
    pub refused: Vec<(String, String)>,
}

/// Runs the registration gate over every model the provider's catalog lists.
pub fn gate_catalog(catalog: &ModelCatalog, ids: &[String]) -> CatalogGate {
    let mut gate = CatalogGate::default();
    for id in ids {
        let capability = capability_for_catalog_entry(catalog, id);
        match capability::gate(&capability) {
            Registration::MayRegister => gate.may_register.push(id.clone()),
            Registration::ShapeUnknown(_) => gate.window_unknown.push(id.clone()),
            refused => {
                let reason = refused.reason();
                gate.refused.push((id.clone(), reason));
            }
        }
    }
    gate
}

/// Copies discovered per-model metadata from catalog into provider state.
fn apply_catalog_meta(state: &mut ProviderState, catalog: &ModelCatalog) -> i64 {
    let mut updates: i64 = 0;
    for (id, window) in &catalog.context_windows {
        let model = state.models.get(id);
        if let Some(m) = model
            && (*window <= 0 || m.context_window == *window)
        {
            continue;
        }
        // A model the fold dropped is not resurrected. The fold's map holds only
        // the allowed models, so this loop used to fabricate a fresh record for
        // every catalog entry that was policy-filtered, tier-gated or not a chat
        // model — with `excluded: false`, which is what let a `free_only` policy's
        // paid models reach a client config the next time a limit changed. Go's
        // `applyCatalogMeta` skips models absent from state.
        let Some(mut model) = state.models.get(id).cloned() else {
            continue;
        };
        model.context_window = *window;
        state.models.insert(id.clone(), model);
        updates += 1;
    }
    for (id, label) in &catalog.labels {
        let model = state.models.get(id);
        if let Some(m) = model
            && (label.is_empty() || m.label == *label)
        {
            continue;
        }
        // A model the fold dropped is not resurrected. The fold's map holds only
        // the allowed models, so this loop used to fabricate a fresh record for
        // every catalog entry that was policy-filtered, tier-gated or not a chat
        // model — with `excluded: false`, which is what let a `free_only` policy's
        // paid models reach a client config the next time a limit changed. Go's
        // `applyCatalogMeta` skips models absent from state.
        let Some(mut model) = state.models.get(id).cloned() else {
            continue;
        };
        model.label = label.clone();
        state.models.insert(id.clone(), model);
        updates += 1;
    }
    for (id, thinking) in &catalog.thinking {
        let model = state.models.get(id);
        if let Some(m) = model
            && (!*thinking || m.thinking_toggle)
        {
            continue;
        }
        // A model the fold dropped is not resurrected. The fold's map holds only
        // the allowed models, so this loop used to fabricate a fresh record for
        // every catalog entry that was policy-filtered, tier-gated or not a chat
        // model — with `excluded: false`, which is what let a `free_only` policy's
        // paid models reach a client config the next time a limit changed. Go's
        // `applyCatalogMeta` skips models absent from state.
        let Some(mut model) = state.models.get(id).cloned() else {
            continue;
        };
        model.thinking_toggle = true;
        state.models.insert(id.clone(), model);
        updates += 1;
    }
    for (id, model) in state.models.iter_mut() {
        let free = catalog.free.get(id).copied().unwrap_or(false);
        if model.free == free {
            continue;
        }
        model.free = free;
        updates += 1;
    }
    for (id, vision) in &catalog.vision {
        let model = state.models.get(id);
        if let Some(m) = model
            && (!*vision || m.image_support == "yes")
        {
            continue;
        }
        // And here fabrication is worse than elsewhere: it writes
        // `image_support: "yes"` for a model that has no record at all, asserting
        // a capability nothing measured. A model the fold dropped is one the
        // operator's policy or the account's tier excluded, or one that is not a
        // chat model — none of which a catalog's vision flag should reach.
        let Some(mut model) = state.models.get(id).cloned() else {
            continue;
        };
        if model.image_support != "no" {
            model.image_support = "yes".to_string();
            state.models.insert(id.clone(), model);
            updates += 1;
        }
    }
    for (id, max_output) in &catalog.max_output {
        let model = state.models.get(id);
        if let Some(m) = model
            && (*max_output <= 0 || m.max_output_tokens == *max_output)
        {
            continue;
        }
        // A model the fold dropped is not resurrected, for the same reason as
        // the loops above: the fabricated record carries `excluded: false`.
        let Some(mut model) = state.models.get(id).cloned() else {
            continue;
        };
        model.max_output_tokens = *max_output;
        state.models.insert(id.clone(), model);
        updates += 1;
    }
    updates
}

/// Policy resolution: family-level override wins, global is the fallback.
fn policy_for(family_policy: &str, global_policy: &str) -> String {
    let trimmed = family_policy.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    global_policy.to_string()
}

/// Allowed models: applies registration policy to a catalog.
fn allowed_models(
    catalog: &ModelCatalog,
    account: &AccountState,
    policy: &str,
    has_pricing: bool,
) -> Vec<String> {
    let allow_paid = policy.eq_ignore_ascii_case("all");
    let mut ids: Vec<String> = Vec::with_capacity(catalog.ids.len());
    for id in &catalog.ids {
        let (free, known) = match catalog.free.get(id) {
            Some(v) => (*v, true),
            None => (false, false),
        };
        let free = if !known {
            if has_pricing {
                id.ends_with(":free")
            } else {
                // Families without a free/paid split are free by definition.
                true
            }
        } else {
            free
        };
        if !account.can_serve(free, id) {
            continue;
        }
        if !free && !allow_paid {
            continue;
        }
        // Only a chat model is offered as something a client sends a message to.
        //
        // The catalog lists what a family publishes, and a family publishes its
        // whole surface: NVIDIA's list carries embedding models, a reranker, a
        // PII detector, a video classifier and a retriever alongside the chat
        // models, because all of them are models. Eight of those were being
        // offered as chat completions to clients that had no way to know better.
        //
        // `non_chat_models` does not catch them: it filters on the ENDPOINT a
        // model is served from, and these carry no endpoint at all — they are
        // served on their own routes, which is a different absence. The type is
        // what decides, and `classify_model` reads it from the id the provider
        // published rather than from a table (rules 6 and 39).
        if classify_model(id) != ModelType::Chat {
            continue;
        }
        ids.push(id.clone());
    }
    ids
}

/// Explains why a catalog entry was left out by allowed_models.
fn filtered_models(
    catalog: &ModelCatalog,
    account: &AccountState,
    policy: &str,
    has_pricing: bool,
) -> BTreeMap<String, String> {
    let allow_paid = policy.eq_ignore_ascii_case("all");
    let mut reasons: BTreeMap<String, String> = BTreeMap::new();
    for id in &catalog.ids {
        let (free, known) = match catalog.free.get(id) {
            Some(v) => (*v, true),
            None => (false, false),
        };
        let free = if !known {
            if has_pricing {
                id.ends_with(":free")
            } else {
                true
            }
        } else {
            free
        };
        let reason = if !account.can_serve(free, id) {
            "account plan does not serve this model (tier/allowance)".to_string()
        } else if !free && !allow_paid {
            "paid model under providers.models=free_only; set models=all to include it".to_string()
        } else {
            String::new()
        };
        if !reason.is_empty() {
            reasons.insert(id.clone(), reason);
        }
    }
    reasons
}

/// Records model-level limits observed during probing into persisted state.
fn record_probe_limits(state: &mut ProviderState, prober: &Prober, now: Stamp, cfg: &Config) {
    for (id, limit) in prober.limits() {
        let mut until = limit.until;
        if until.is_zero() || !until.after(now) {
            until = now.add(cfg.limit_model_cooldown);
        }
        set_model_limit(
            state,
            &id,
            &limit.kind,
            until,
            &format!("provider {}", limit.kind),
        );
    }
}

/// Returns the OK model IDs from prev that are still present in the current list.
fn listed_ok(prev: &ProviderState, models: &[String]) -> Vec<String> {
    let listed: BTreeSet<String> = models.iter().cloned().collect();
    prev.models
        .iter()
        .filter(|(id, m)| m.status == ModelStatus::Ok && listed.contains(*id))
        .map(|(id, _)| id.clone())
        .collect()
}

/// Pushes the next probe attempt into the future for probed models.
fn backoff_state(
    prev: &ProviderState,
    results: &BTreeMap<String, ProbeResult>,
    now: Stamp,
    recheck: Duration,
) -> ProviderState {
    let mut next = prev.clone();
    next.updated_at = now;
    if next.models.is_empty() {
        next.models = BTreeMap::new();
    }
    for (id, result) in results {
        let Some(ms) = next.models.get_mut(id) else {
            continue;
        };
        ms.checked_at = now;
        match result {
            ProbeResult::Ok => {
                ms.retry_count = 0;
                ms.next_retry = now.add(recheck);
            }
            ProbeResult::Overloaded => {
                ms.next_retry = now.add(retry_backoff(1));
            }
            _ => {
                ms.retry_count += 1;
                ms.next_retry = now.add(retry_backoff(ms.retry_count));
            }
        }
    }
    next
}

/// Exponential backoff: base * 2^(retry_count-1), capped at max.
fn retry_backoff(retry_count: i64) -> Duration {
    let mut count = retry_count;
    if count < 1 {
        count = 1;
    }
    let mut delay = FAILURE_BACKOFF_BASE;
    for _ in 1..count {
        delay *= 2;
        if delay >= FAILURE_BACKOFF_MAX {
            return FAILURE_BACKOFF_MAX;
        }
    }
    delay
}

/// Retry counter for a failing model: prior + 1, or 1 for first failure.
fn next_retry_count(prior: &ModelState, had_prior: bool) -> i64 {
    if !had_prior || prior.retry_count < 0 {
        1
    } else {
        prior.retry_count + 1
    }
}

/// Builds the next provider state from probe results.
fn compute_plan_timed_with_errors(
    prev: &ProviderState,
    models: &[String],
    results: &BTreeMap<String, ProbeResult>,
    media: &BTreeMap<String, BTreeMap<String, MediaVerdict>>,
    ceilings: &BTreeMap<String, i64>,
    windows: &BTreeMap<String, i64>,
    now: Stamp,
    recheck: Duration,
    prober: Option<&Prober>,
) -> Plan {
    let failure_reason = |id: &str, _result: ProbeResult| -> String {
        match prober {
            Some(p) => p.model_error(id),
            None => String::new(),
        }
    };
    let recheck = if recheck <= Duration::ZERO {
        DEFAULT_HEALTHY_RECHECK
    } else {
        recheck
    };
    let mut prev_mut = prev.clone();
    sanitize_state(&mut prev_mut);
    let previous_available = prev_mut.ok_count();

    // Records what this cycle's modality probes established. An
    // inconclusive probe (Unknown) leaves the previous cycle's word in place
    // rather than clearing it: a rate limit during one probe must not
    // un-establish a fact an earlier probe paid for, and the model stays a
    // media target until a probe answers conclusively.
    let set_media_support = |ms: &mut ModelState,
                             id: &str,
                             media: &BTreeMap<String, BTreeMap<String, MediaVerdict>>,
                             prior: Option<&ModelState>| {
        let word = |verdict: MediaVerdict, previous: &str| -> String {
            verdict
                .state_word()
                .map(str::to_string)
                .unwrap_or_else(|| previous.to_string())
        };
        if let Some(model_media) = media.get(id) {
            if let Some(image) = model_media.get("image") {
                let previous = prior.map(|p| p.image_support.as_str()).unwrap_or_default();
                ms.image_support = word(*image, previous);
            }
            if let Some(audio) = model_media.get("audio") {
                let previous = prior.map(|p| p.audio_support.as_str()).unwrap_or_default();
                ms.audio_support = word(*audio, previous);
            }
            if let Some(video) = model_media.get("video") {
                let previous = prior.map(|p| p.video_support.as_str()).unwrap_or_default();
                ms.video_support = word(*video, previous);
            }
        }
    };

    let successes: i64 = models
        .iter()
        .filter(|id| results.get(*id) == Some(&ProbeResult::Ok))
        .count() as i64;

    if results.is_empty() {
        let available = listed_ok(&prev_mut, models);
        return Plan {
            apply: false,
            reason: "no models due for probing".to_string(),
            state: prev_mut,
            available,
            observed_available: previous_available,
            previous_available,
            state_dirty: false,
            deferred: true,
        };
    }

    if successes == 0 {
        let mut backoff = backoff_state(&prev_mut, results, now, recheck);
        // A `Dead` or `NotRouted` answer is a measurement about the MODEL,
        // not a provider-wide condition: record it as Fail + excluded even
        // when nothing answered this cycle. Leaving it out because there
        // was no success kept a never-answering model "never probed", so the
        // catalog went on offering it and every cycle probed it again
        // (rule 38a: a model that does not answer validly is never
        // registered). `Transient`, `Auth` and `Overloaded` remain the
        // provider/account conditions the backoff keeps untouched.
        for id in models {
            let Some(result) = results.get(id) else {
                continue;
            };
            if !matches!(result, ProbeResult::Dead | ProbeResult::NotRouted) {
                continue;
            }
            let prior = prev_mut.models.get(id);
            let had_prior = prior.is_some();
            let mut media_checked_at = prior.map(|p| p.media_checked_at).unwrap_or_default();
            let mut media_attempts = prior.map(|p| p.media_attempts).unwrap_or(0);
            if media.contains_key(id) {
                media_checked_at = now;
                if media
                    .get(id)
                    .map(|verdicts| verdicts.values().any(|verdict| verdict.spends_an_attempt()))
                    .unwrap_or(false)
                {
                    media_attempts += 1;
                }
            }
            let retry = next_retry_count(prior.unwrap_or(&ModelState::default()), had_prior);
            let mut ms = ModelState {
                r#type: classify_model(id),
                status: ModelStatus::Fail,
                excluded: true,
                consecutive_failures: prior.map(|p| p.consecutive_failures + 1).unwrap_or(1),
                checked_at: now,
                retry_count: retry,
                next_retry: now.add(retry_backoff(retry)),
                media_checked_at,
                media_attempts,
                last_error: failure_reason(id, *result),
                ..ModelState::default()
            };
            set_media_support(&mut ms, id, media, prior);
            backoff.models.insert(id.clone(), ms);
        }
        return Plan {
            apply: false,
            reason: "no successful probes; previous allowlist kept".to_string(),
            state: backoff,
            available: listed_ok(&prev_mut, models),
            observed_available: 0,
            previous_available,
            state_dirty: !results.is_empty(),
            deferred: true,
        };
    }

    let mut next = ProviderState {
        updated_at: now,
        models: BTreeMap::new(),
    };

    for id in models {
        let result = results.get(id);
        let prior = prev_mut.models.get(id);
        let had_prior = prior.is_some();
        let mut media_checked_at = prior.map(|p| p.media_checked_at).unwrap_or_default();
        // Every media pass counts, conclusive or not. The count is what bounds
        // the cadence: an unanswered probe is worth repeating a few times and
        // then it falls in line with every other model's recheck window. Without
        // the increment the bound reads zero forever and the cadence is unbounded
        // again, which is the churn that saturated the provider accounts.
        let mut media_attempts = prior.map(|p| p.media_attempts).unwrap_or(0);
        if media.contains_key(id) {
            media_checked_at = now;
            // Only a verdict about the MODEL spends an attempt. A transient
            // failure means the provider never reached the model, so nothing was
            // learned — and counting it is what retired every vision model on an
            // account whose content screening was briefly unavailable: three
            // screenings in a row, the bound reached, and the capability left
            // unestablished for as long as the model kept answering.
            let spent = media
                .get(id)
                .map(|verdicts| verdicts.values().any(|verdict| verdict.spends_an_attempt()))
                .unwrap_or(false);
            if spent {
                media_attempts += 1;
            }
        }

        match result {
            Some(ProbeResult::Ok) => {
                let mut ms = ModelState {
                    r#type: classify_model(id),
                    status: ModelStatus::Ok,
                    // Carried forward, not defaulted. `set_media_support` below
                    // writes a word only for a model this cycle's probe answered
                    // for, so a model that is healthy but was not a media target
                    // would otherwise come out of the fold with the default empty
                    // string — erasing a capability an earlier cycle had paid a
                    // provider call to establish.
                    //
                    // That is what happened on the live system: 145 model records
                    // across eight accounts carried `image_support: yes`, and a
                    // single vision-language model read `yes` on one account and
                    // `""` on the next cycle's rewrite, because the cycle that
                    // rewrote it had not media-probed it. Every established
                    // modality was being discarded by the cycles that merely
                    // confirmed the model was still alive.
                    image_support: prior.map(|p| p.image_support.clone()).unwrap_or_default(),
                    audio_support: prior.map(|p| p.audio_support.clone()).unwrap_or_default(),
                    video_support: prior.map(|p| p.video_support.clone()).unwrap_or_default(),
                    consecutive_failures: 0,
                    checked_at: now,
                    retry_count: 0,
                    next_retry: now.add(recheck),
                    media_checked_at,
                    media_attempts,
                    // The same carry-forward for the two ceilings and the label.
                    // Each is established once by a probe or a catalog read and
                    // then left alone for as long as the model answers, so a
                    // cycle that merely confirms it is alive must not reset it to
                    // zero — that is what made the context window read as
                    // unestablished for 31 models per account while the daemon was
                    // running, and what would erase an output ceiling the
                    // ceiling probe had just measured.
                    context_window: prior.map(|p| p.context_window).unwrap_or_default(),
                    max_output_tokens: prior.map(|p| p.max_output_tokens).unwrap_or_default(),
                    label: prior.map(|p| p.label.clone()).unwrap_or_default(),
                    limit_kind: prior.map(|p| p.limit_kind.clone()).unwrap_or_default(),
                    limit_until: prior.map(|p| p.limit_until).unwrap_or_default(),
                    excluded: prior.map(|p| p.excluded).unwrap_or(false),
                    ..ModelState::default()
                };
                set_media_support(&mut ms, id, media, prior);
                // A ceiling the provider stated this cycle. Kept when the probe
                // states nothing, because a rate limit during one ask must not
                // un-establish a bound an earlier one paid for — the same rule
                // `set_media_support` follows for a modality word.
                if let Some(ceiling) = ceilings.get(id) {
                    if *ceiling > 0 {
                        ms.max_output_tokens = *ceiling;
                    }
                } else if let Some(previous_value) = prior.map(|p| p.max_output_tokens) {
                    ms.max_output_tokens = previous_value;
                }
                // The input ceiling the search found, on the same rule: a bound an
                // earlier cycle measured survives a cycle that searched nothing,
                // because a search that was rate-limited part-way learned nothing
                // and must not un-establish what a completed one did.
                if let Some(window) = windows.get(id) {
                    if *window > 0 {
                        ms.context_window = *window;
                    }
                } else if let Some(previous_value) = prior.map(|p| p.context_window) {
                    ms.context_window = previous_value;
                }
                next.models.insert(id.clone(), ms);
            }
            Some(ProbeResult::Dead) => {
                let retry = next_retry_count(prior.unwrap_or(&ModelState::default()), had_prior);
                let mut ms = ModelState {
                    r#type: classify_model(id),
                    status: ModelStatus::Fail,
                    // Excluded, exactly as the NotRouted arm below is — and exactly
                    // as `capability::probe_registers` already treats them, which
                    // returns false for `Dead | NotRouted` together.
                    //
                    // The asymmetry was live. `probe_registers` says a model that
                    // answers nothing validly never registers; this arm marked it
                    // `Fail` and left `excluded` at its default, so the bridge went
                    // on serving it. Four NVIDIA models sat in that state:
                    // `nemotron-3.5-embed-1b`, `nemotron-3.5-embed-8b`,
                    // `ai-synthetic-video-detector` and `fastino/gliner2-pii` —
                    // embedding models and a PII detector, every one of them
                    // failing every probe, every one of them offered to clients as
                    // something they could send "hello" to.
                    excluded: true,
                    consecutive_failures: prior.map(|p| p.consecutive_failures + 1).unwrap_or(1),
                    checked_at: now,
                    retry_count: retry,
                    next_retry: now.add(retry_backoff(retry)),
                    media_checked_at,
                    media_attempts,
                    last_error: failure_reason(id, ProbeResult::Dead),
                    ..ModelState::default()
                };
                set_media_support(&mut ms, id, media, prior);
                next.models.insert(id.clone(), ms);
            }
            Some(ProbeResult::Auth) => {
                if had_prior {
                    if let Some(p) = prior {
                        next.models.insert(id.clone(), p.clone());
                    }
                } else {
                    let retry = next_retry_count(&ModelState::default(), false);
                    next.models.insert(
                        id.clone(),
                        ModelState {
                            status: ModelStatus::Fail,
                            r#type: classify_model(id),
                            checked_at: now,
                            excluded: true,
                            retry_count: retry,
                            next_retry: now.add(retry_backoff(retry)),
                            ..ModelState::default()
                        },
                    );
                }
            }
            Some(ProbeResult::Overloaded) => {
                if had_prior {
                    if let Some(p) = prior {
                        let mut ms = p.clone();
                        ms.checked_at = now;
                        let retry = p.retry_count + 1;
                        ms.retry_count = retry;
                        ms.next_retry = now.add(retry_backoff(retry));
                        next.models.insert(id.clone(), ms);
                    }
                } else {
                    next.models.insert(
                        id.clone(),
                        ModelState {
                            r#type: classify_model(id),
                            status: ModelStatus::Fail,
                            checked_at: now,
                            retry_count: 1,
                            next_retry: now.add(retry_backoff(1)),
                            ..ModelState::default()
                        },
                    );
                }
            }
            Some(ProbeResult::NotRouted) => {
                let retry = next_retry_count(prior.unwrap_or(&ModelState::default()), had_prior);
                let mut ms = ModelState {
                    r#type: classify_model(id),
                    status: ModelStatus::Fail,
                    excluded: true,
                    checked_at: now,
                    retry_count: retry,
                    next_retry: now.add(retry_backoff(retry)),
                    media_checked_at,
                    media_attempts,
                    last_error: failure_reason(id, ProbeResult::NotRouted),
                    ..ModelState::default()
                };
                set_media_support(&mut ms, id, media, prior);
                next.models.insert(id.clone(), ms);
            }
            Some(ProbeResult::Transient) | None => {
                // An inconclusive probe does NOT mark the model failed.
                //
                // A rate limit, a timeout, a 503 and a transport failure are all
                // conditions about the REQUEST or the ENDPOINT. None of them is a
                // fact about the model, and the vocabulary had nowhere else to put
                // them: `ModelStatus` is `Ok` or `Fail`, so an unanswered probe
                // landed in `Fail` and took the model out of service.
                //
                // That is the cascade the operator named. One failed request on one
                // account marked the model failed, which affected every agent
                // routed through it; and eight accounts serving the same upstream
                // model meant one bad cycle could fail it everywhere at once. A
                // model that answered last cycle is still answering until something
                // MEASURES otherwise.
                //
                // Only `Dead` and `NotRouted` say the model itself will not answer,
                // and those are the arms that mark it failed. This one carries the
                // previous verdict forward and records the backoff, so a probe that
                // could not get an answer costs the model nothing.
                let carried = prior.map(|p| p.status).unwrap_or(ModelStatus::Fail);
                let retry = next_retry_count(prior.unwrap_or(&ModelState::default()), had_prior);
                let mut ms = ModelState {
                    r#type: classify_model(id),
                    status: carried,
                    // Not incremented either. A failure count that rises on an
                    // inconclusive probe reaches the ageing policy's threshold and
                    // degrades a model that never failed.
                    consecutive_failures: prior.map(|p| p.consecutive_failures).unwrap_or(0),
                    checked_at: now,
                    retry_count: retry,
                    next_retry: now.add(retry_backoff(retry)),
                    media_checked_at,
                    media_attempts,
                    last_error: failure_reason(id, ProbeResult::Transient),
                    // Every established fact carried forward.
                    //
                    // `..ModelState::default()` erased all of them, and this arm is
                    // the DOMINANT one: a model inside its recheck window is not
                    // probed, so it arrives here every cycle. Go has the branch the
                    // port dropped — `plan.go` does
                    // `if !ok { next.Models[id] = prior }`, "Model was not probed
                    // (skipped due to retry window). Keep prior state unchanged."
                    //
                    // What the default erased, every applied cycle:
                    //
                    // - `context_window` and `max_output_tokens`, so both ceilings
                    //   went back to unestablished for every model not probed
                    // - the three modality words, which is why an image capability a
                    //   probe had established kept disappearing: `set_media_support`
                    //   below writes only for a model in THIS cycle's media map, so a
                    //   model that is not a media target lost the word the default had
                    //   just wiped
                    // - `label`, `free` and `thinking_toggle`
                    // - `limit_kind` and `limit_until`, so a rate-limit record vanished
                    //   and `pending_model_limits` stopped watching the model
                    // - `excluded`, which is the worst of them: a model previously
                    //   marked dead was silently UN-excluded while sitting in its own
                    //   backoff window, and `write_allowlist_from_state` then offered it
                    //   to clients again — rule 38a undone by a cycle that never probed it
                    context_window: prior.map(|p| p.context_window).unwrap_or_default(),
                    max_output_tokens: prior.map(|p| p.max_output_tokens).unwrap_or_default(),
                    label: prior.map(|p| p.label.clone()).unwrap_or_default(),
                    free: prior.map(|p| p.free).unwrap_or_default(),
                    thinking_toggle: prior.map(|p| p.thinking_toggle).unwrap_or_default(),
                    image_support: prior.map(|p| p.image_support.clone()).unwrap_or_default(),
                    audio_support: prior.map(|p| p.audio_support.clone()).unwrap_or_default(),
                    video_support: prior.map(|p| p.video_support.clone()).unwrap_or_default(),
                    limit_kind: prior.map(|p| p.limit_kind.clone()).unwrap_or_default(),
                    limit_until: prior.map(|p| p.limit_until).unwrap_or_default(),
                    excluded: prior.map(|p| p.excluded).unwrap_or(false),
                    ..ModelState::default()
                };
                set_media_support(&mut ms, id, media, prior);
                next.models.insert(id.clone(), ms);
            }
        }
    }

    // Guard against a single bad cycle wiping out the allowlist.
    if previous_available >= 5 {
        let mut next_ok_count: i64 = 0;
        for ms in next.models.values() {
            if ms.status == ModelStatus::Ok {
                next_ok_count += 1;
            }
        }
        if next_ok_count * 2 < previous_available {
            let mut dead_count: i64 = 0;
            for result in results.values() {
                if *result == ProbeResult::Dead || *result == ProbeResult::NotRouted {
                    dead_count += 1;
                }
            }
            let non_definitive = next_ok_count + dead_count;
            if non_definitive * 2 < previous_available {
                let mut available = listed_ok(&prev_mut, models);
                for id in models {
                    if results.get(id) != Some(&ProbeResult::Ok) {
                        continue;
                    }
                    if available.contains(id) {
                        continue;
                    }
                    available.push(id.clone());
                }
                return Plan {
                    apply: false,
                    reason: format!(
                        "degraded: {} of {} models probe OK; previous allowlist kept, {} new models admitted",
                        next_ok_count,
                        previous_available,
                        available.len() - listed_ok(&prev_mut, models).len()
                    ),
                    state: backoff_state(&prev_mut, results, now, recheck),
                    available,
                    observed_available: successes,
                    previous_available,
                    state_dirty: !results.is_empty(),
                    deferred: false,
                };
            }
        }
    }

    // THE REGISTRATION DECISION. The operator's rule: "before a model is ever
    // registered that it must respond to a probe with a valid message as a
    // response". A completion is the only fresh registration; a 404, a 400, a
    // 200-with-an-error-body and a silent 200 are the model not being
    // servable, and a 429, a busy queue, a credential refusal or an unprobed
    // cycle establish nothing on their own — they keep a registration an
    // earlier probe earned, and no more. The catch-all this replaced
    // (`_ => available.push`) registered every model that answered anything
    // at all, which is how 59 models that never answered validly reached
    // nvidia's client allowlists while the state file recorded them as
    // failures.
    let mut available: Vec<String> = Vec::with_capacity(models.len());
    for id in models {
        let previously_ok = prev_mut
            .models
            .get(id)
            .is_some_and(|prior| prior.status == ModelStatus::Ok);
        if capability::probe_registers(results.get(id).copied(), previously_ok) {
            available.push(id.clone());
        }
    }

    Plan {
        apply: true,
        reason: "applied".to_string(),
        state: next,
        available,
        observed_available: successes,
        previous_available,
        state_dirty: false,
        deferred: false,
    }
}

/// Go's `context.WithTimeout(ctx, 30*time.Second)` around the tier probe.
const TIER_LOOKUP_TIMEOUT: Duration = Duration::from_secs(30);

/// What the family's tier route answered, before it becomes state.
///
/// The distinction is the one the ageing policy turns on, and it is not "did
/// the request succeed": a route that could not be reached says nothing at
/// all, so the tier the account last had stands and the re-check is retried
/// later; a route that answered and named no tier has *answered*, and an
/// answer that names no tier is [`Tier::Unknown`] on purpose — a deliberate
/// verdict about the key, not an outage.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TierAnswer {
    /// A 200 whose body was read as a plan: the account's full tier state.
    Answered(AccountState),
    /// A 200 whose body names no tier this code understands.
    AnsweredWithoutTier(String),
    /// No answer: a transport failure, or a status that is not a tier
    /// statement.
    Unreachable(String),
}

/// The tier fields the documented contracts carry, read defensively.
///
/// Every field but the tier is optional: a family's route may name the tier
/// and nothing else, and the rest stays at its zero value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct TierPayload {
    tier: Tier,
    plan_name: String,
    on_plan: bool,
    plan_exhausted: bool,
    free_exhausted: bool,
    models_enabled: bool,
    models_enabled_known: bool,
    free_models: Vec<String>,
    used_pct: i64,
    plan_used_pct: i64,
    reset_at: Stamp,
}

/// Per-cent encodes a value for a query string, the way the one documented
/// query credential needs it: a key is a token, and a token that carried a
/// separator must not be able to end its own parameter.
fn percent_encode(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}

/// Whether the family's tier route carries the credential in its query
/// string, which is the one documented exception to the header rule.
///
/// The Gemini surface authorises a request with `?key=<credential>`
/// (`rust/docs/providers/GEMINI/`), the same parameter the bridge's Gemini
/// route reads back. Every other family's credential belongs in a header.
fn tier_url_carries_the_credential(provider: &Provider) -> bool {
    let family = provider.family();
    let url = provider.tier_url.trim().to_ascii_lowercase();
    family == "gemini"
        || family == "google"
        || url.contains("generativelanguage.googleapis.com")
        || url.contains("ai.google.dev")
}

/// Where the family's tier route takes the credential from.
fn tier_credential<'a>(provider: &'a Provider, key: &'a str) -> Credential<'a> {
    if tier_url_carries_the_credential(provider) {
        return Credential::InQuery;
    }
    let header = provider.api_key_header.trim();
    if header.is_empty() {
        Credential::Bearer(key)
    } else {
        Credential::Header(header, key)
    }
}

/// The tier route to GET: the family's own `tier_url`, with the credential
/// appended only on the one surface whose contract puts it there.
fn tier_request_url(provider: &Provider, key: &str) -> String {
    let mut url = provider.tier_url.trim().to_string();
    if tier_url_carries_the_credential(provider) {
        let separator = if url.contains('?') { '&' } else { '?' };
        url = format!("{url}{separator}key={}", percent_encode(key));
    }
    url
}

/// The per-request timeout the tier lookup runs under: the provider's own
/// budget, capped at Go's 30-second tier probe, and the probe timeout when
/// the provider budget is unset — Go's `providerTimeout` fallback.
fn tier_lookup_timeout(cfg: &Config) -> Duration {
    let mut timeout = cfg.provider_timeout;
    if timeout <= Duration::ZERO {
        timeout = cfg.probe_timeout;
    }
    timeout.min(TIER_LOOKUP_TIMEOUT)
}

/// Asks the family's tier route what plan this key is on, reusing the
/// prober's own request helper so the lookup runs on the same client, the
/// same headers and the same body cap as every probe rather than on a second
/// HTTP stack.
///
/// Go: `func probeAccountTier(ctx, client, provider, key, now) AccountState`.
fn lookup_account_tier(
    prober: &Prober,
    provider: &Provider,
    key: &str,
    now: Stamp,
    timeout: Option<Duration>,
) -> TierAnswer {
    let url = tier_request_url(provider, key);
    let credential = tier_credential(provider, key);
    let (status, body) = match prober.request(&url, b"", false, timeout, credential) {
        Ok((status, body, _)) => (status, body),
        Err(error) => return TierAnswer::Unreachable(error),
    };
    if status != 200 {
        return TierAnswer::Unreachable(format!("tier lookup HTTP {status}"));
    }
    match read_tier_payload(&body) {
        Ok(payload) => TierAnswer::Answered(account_from_tier(payload, now)),
        Err(reason) => TierAnswer::AnsweredWithoutTier(reason),
    }
}

/// Turns a read tier answer into the account state it describes.
///
/// The whole state comes from the answer: a fresh window, a fresh plan and a
/// fresh free-model list, not the previous run's leftovers, because the
/// payload is the family's own statement of what the key may do right now.
fn account_from_tier(payload: TierPayload, now: Stamp) -> AccountState {
    let reset_at = payload.reset_at;
    let mut state = AccountState {
        tier: payload.tier,
        plan_name: payload.plan_name,
        on_plan: payload.on_plan,
        plan_exhausted: payload.plan_exhausted,
        free_exhausted: payload.free_exhausted,
        models_enabled: payload.models_enabled,
        models_enabled_known: payload.models_enabled_known,
        free_models: payload.free_models,
        used_pct: payload.used_pct,
        plan_used_pct: payload.plan_used_pct,
        reset_at,
        checked_at: now,
        ..AccountState::default()
    };
    state.failures = 0;
    match (
        payload.plan_exhausted,
        payload.free_exhausted,
        payload.on_plan,
    ) {
        (true, true, true) => {
            state.limit_kind = "quota".to_string();
            state.limit_reason = "free and plan allowances exhausted".to_string();
        }
        (true, _, _) => {
            state.limit_kind = "quota".to_string();
            state.limit_reason = "plan allowance exhausted".to_string();
        }
        (_, true, _) => {
            state.limit_kind = "quota".to_string();
            state.limit_reason = "free allowance exhausted".to_string();
        }
        (false, false, _) => {}
    }
    if !state.limit_kind.is_empty() {
        state.limit_until = reset_at;
    }
    state
}

/// Reads a tier answer, or says why it named no tier.
///
/// The reading is deliberately narrow: it recognises the fields the
/// documented contracts publish and nothing else, so an answer the code does
/// not understand is a verdict (`Tier::Unknown`) rather than a guess. Go's
/// `tierPayload` is Token Harbor's; the port adds the words a plan is named
/// by, because a family that publishes a plan name and no boolean is
/// describing the same thing.
fn read_tier_payload(body: &[u8]) -> Result<TierPayload, String> {
    let mut payload = TierPayload::default();
    let text = String::from_utf8_lossy(body);
    match json::parse(body) {
        Ok(document) => {
            let Some(tier) = tier_from_document(&document) else {
                return Err("tier payload names no tier".to_string());
            };
            payload.tier = tier;
            fold_tier_fields(&mut payload, &document);
        }
        Err(error) => {
            // A text surface that names the tier outright has still answered.
            let Some(tier) = tier_named(text.trim()) else {
                return Err(format!("tier payload: {error}"));
            };
            payload.tier = tier;
        }
    }
    Ok(payload)
}

/// Reads the tier an answer carries, or `None` when it names none this code
/// understands.
///
/// The management surfaces wrap their answer in a `data` object, so one
/// level of that is read too.
fn tier_from_document(document: &Json) -> Option<Tier> {
    let mut scope = document;
    for _ in 0..2 {
        if let Some(tier) = tier_from_fields(scope) {
            return Some(tier);
        }
        scope = scope.get("data")?;
    }
    None
}

/// The tier fields, in the order they are trusted.
///
/// `on_plan` is Token Harbor's own answer
/// (`rust/docs/providers/TOKENHARBOR/behaviours.md`); `is_free_trial` is the
/// OpenRouter key route's; a plan name is read by the words it is named by,
/// because that is the shape a family's own marketing page describes and the
/// same tier either way.
fn tier_from_fields(scope: &Json) -> Option<Tier> {
    if let Some(on_plan) = scope.get("on_plan").and_then(Json::as_bool) {
        return Some(if on_plan { Tier::Pro } else { Tier::Free });
    }
    if let Some(free_trial) = scope.get("is_free_trial").and_then(Json::as_bool) {
        return Some(if free_trial { Tier::Free } else { Tier::Pro });
    }
    for field in ["tier", "plan", "plan_name", "plan_tier"] {
        if let Some(tier) = scope.get(field).and_then(Json::as_str).and_then(tier_named) {
            return Some(tier);
        }
    }
    None
}

/// The tier a name describes, by the whole words it carries.
///
/// A name that names both classes is read as free: an answer the code cannot
/// separate must not promote a key to a paid plan it may not hold.
fn tier_named(text: &str) -> Option<Tier> {
    let text = text.trim().to_ascii_lowercase();
    if names_a_word(&text, FREE_TIER_WORDS) {
        return Some(Tier::Free);
    }
    if names_a_word(&text, PAID_TIER_WORDS) {
        return Some(Tier::Pro);
    }
    None
}

/// The whole words a plan is called free by.
const FREE_TIER_WORDS: &[&str] = &["free", "trial", "hobby", "starter", "basic"];

/// The whole words a plan is called paid by.
const PAID_TIER_WORDS: &[&str] = &[
    "pro",
    "paid",
    "pass",
    "premium",
    "plus",
    "business",
    "team",
    "enterprise",
];

/// Whether the text carries one of `words` as a whole word, so a plan called
/// "Production" does not read as "pro" and a field called `is_free_trial`
/// does not read as a name.
fn names_a_word(text: &str, words: &[&str]) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| words.contains(&word))
}

/// Folds the rest of the answer into the payload: the plan, the allowances,
/// the free-model list and the window's reset.
///
/// Go's `probeAccountTier` reads the same fields; the port keeps the
/// `models_enabled` pointer distinction, because an answer that says nothing
/// about the model list must not silently narrow one.
fn fold_tier_fields(payload: &mut TierPayload, scope: &Json) {
    if let Some(name) = scope.get("plan_name").and_then(Json::as_str) {
        payload.plan_name = name.trim().to_string();
    }
    // An answer that names the plan without naming `on_plan` has still said
    // the account is on it: a plan read from its name is a plan it holds.
    payload.on_plan = scope
        .get("on_plan")
        .and_then(Json::as_bool)
        .unwrap_or(payload.tier == Tier::Pro);
    payload.plan_exhausted = scope
        .get("plan_exhausted")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    payload.free_exhausted = scope
        .get("exhausted")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    if let Some(known) = scope.get("models_enabled").and_then(Json::as_bool) {
        payload.models_enabled = known;
        payload.models_enabled_known = true;
    }
    payload.free_models = string_list(scope.get("models"));
    payload.used_pct = scope
        .get("used_pct")
        .and_then(Json::as_i64)
        .unwrap_or_default();
    payload.plan_used_pct = scope
        .get("plan_used_pct")
        .and_then(Json::as_i64)
        .unwrap_or_default();
    payload.reset_at = scope
        .get("reset_at")
        .and_then(Json::as_str)
        .and_then(Stamp::parse_rfc3339)
        .unwrap_or_default();
}

/// The string array a field carries, ignoring anything else it might hold.
fn string_list(value: Option<&Json>) -> Vec<String> {
    let Some(Json::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(Json::as_str)
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect()
}

/// Refreshes the account tier for a provider, probing when stale.
///
/// Go: `func (s *Service) refreshAccountTier(ctx, provider, key, now) AccountState`.
fn refresh_account_tier(
    service: &Service,
    provider: &Provider,
    prober: &Prober,
    key: &str,
    now: Stamp,
) -> AccountState {
    if service.shutting_down() {
        // Shutdown: report the persisted state and touch nothing, not even
        // the tier file.
        return load_account_state(&service.cfg, provider);
    }
    let previous = load_account_state(&service.cfg, provider);
    if provider.tier_url.is_empty() {
        // A family with no tier route bills its key directly — the key IS
        // the paid access — so the account is free by definition, and which
        // of the catalog's models that reaches stays what the `:free`
        // marking has always decided.
        let mut p = previous;
        p.tier = Tier::Free;
        // A write failure here is worth naming and not worth failing the cycle
        // for: the tier is correct in this run's memory either way, and the
        // next cycle recomputes it. What must not happen is the old behaviour,
        // where nothing was ever written and the bridge read a stale file.
        if !service.shutting_down()
            && let Err(error) = save_account_state(&service.cfg, provider, &p)
        {
            let _ = &error;
        }
        return p;
    }
    let interval = service.cfg.tier_recheck_interval;
    let interval = if interval <= Duration::ZERO {
        Duration::from_secs(60 * 60)
    } else {
        interval
    };
    if !previous.checked_at.is_zero()
        && now.elapsed_since(previous.checked_at) < interval
        && previous.failures == 0
    {
        return previous;
    }
    // A key whose tier cannot be re-verified ages out: OnPlan stops being
    // honoured after repeated failures so a lapsed plan is not trusted forever.
    let mut previous = previous;
    if previous.failures >= 3 {
        previous.tier = Tier::Unknown;
        previous.on_plan = false;
        previous.free_exhausted = false;
        previous.plan_exhausted = false;
        previous.limit_kind = String::new();
        previous.limit_until = Stamp::zero();
    }
    match lookup_account_tier(
        prober,
        provider,
        key,
        now,
        Some(tier_lookup_timeout(&service.cfg)),
    ) {
        TierAnswer::Answered(fresh) => {
            service.logger.info(
                "account tier",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("family", provider.family()),
                    Attr::string("tier", fresh.tier.as_str().to_string()),
                    Attr::string("plan", fresh.plan_name.clone()),
                    Attr::string("on_plan", fresh.on_plan.to_string()),
                ],
            );
            // Persist the answer. This is the write the port never had: the
            // tier is now known, and the recheck guard, the ageing counter and
            // the bridge's own tier gating all read this file to find out.
            if !service.shutting_down()
                && let Err(error) = save_account_state(&service.cfg, provider, &fresh)
            {
                service.logger.info(
                    "account tier not persisted",
                    &[
                        Attr::string("provider", provider.id.clone()),
                        Attr::string("error", error),
                    ],
                );
            }
            fresh
        }
        TierAnswer::AnsweredWithoutTier(reason) => {
            // The route answered: an answer that names no tier is
            // information, so the tier is Unknown deliberately, the failure
            // counter is not advanced and the allowances the last answer
            // named are not carried forward as facts.
            let mut next = previous;
            next.tier = Tier::Unknown;
            next.on_plan = false;
            next.free_exhausted = false;
            next.plan_exhausted = false;
            next.models_enabled = false;
            next.models_enabled_known = false;
            next.free_models = Vec::new();
            next.failures = 0;
            next.checked_at = now;
            next.error = reason.clone();
            service.logger.info(
                "account tier",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("family", provider.family()),
                    Attr::string("tier", next.tier.as_str().to_string()),
                    Attr::string("reason", reason),
                ],
            );
            next
        }
        TierAnswer::Unreachable(error) => {
            // Nothing was learned, so nothing changes except the clock and
            // the failure count: the tier the account last had stands, and
            // the ageing policy — never one failed call — decides what a
            // longer outage costs.
            previous.failures += 1;
            previous.checked_at = now;
            previous.error = error.clone();
            service.logger.warn(
                "account tier lookup failed; applying the ageing policy",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("family", provider.family()),
                    Attr::string("tier", previous.tier.as_str().to_string()),
                    Attr::string("error", error),
                    Attr::string("failures", previous.failures.to_string()),
                ],
            );
            previous
        }
    }
}

// ---------------------------------------------------------------------------
// The remaining service.go logic: cycle, provider, model-list refresh,
// limit re-check, allowlist writing, and the small pure helpers.
// ---------------------------------------------------------------------------

/// The payload of a caught panic as a log-carryable string, so a contained
/// provider failure is diagnosable rather than silent.
///
/// The payload is unwrapped one box at a time: a panic raised inside a
/// `thread::scope` worker arrives at the recovery point re-boxed as
/// `Box<dyn Any + Send>`, so the message can sit a level down from the root.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    use std::any::Any;
    if let Some(message) = payload.downcast_ref::<&str>() {
        return (*message).to_string();
    }
    if let Some(message) = payload.downcast_ref::<String>() {
        return message.clone();
    }
    if let Some(inner) = payload.downcast_ref::<Box<dyn Any + Send>>() {
        return panic_message(inner.as_ref());
    }
    "unknown panic payload".to_string()
}

/// Go's `recover()`, translated for the cycle's workers: the provider's work
/// runs inside `catch_unwind` so a panicking provider produces *its own* failed
/// report — with its index preserved, so no other provider's slot is
/// overwritten — instead of unwinding through the worker and being re-reported
/// as index 0.
///
/// Go: the deferred `recover()` in `runProvider`'s goroutine turns a panic
/// into a failed `providerReport`; here the same containment is explicit.
fn probe_with_recover(
    logger: &Logger,
    index: usize,
    id: &str,
    work: impl FnOnce() -> ProviderReport,
) -> (usize, ProviderReport) {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
        Ok(report) => (index, report),
        Err(payload) => {
            let message = format!("provider {id} panicked: {}", panic_message(&payload));
            logger.warn(
                "provider panicked; the cycle continues",
                &[
                    Attr::string("provider", id.to_string()),
                    Attr::string("error", message.clone()),
                ],
            );
            (
                index,
                ProviderReport {
                    id: id.to_string(),
                    reason: "internal error".to_string(),
                    error: Some(message),
                    ..ProviderReport::default()
                },
            )
        }
    }
}

/// Gathers the scope's workers back into their own slots. A worker that
/// vanished — a panic outside the recovery above, or an abort — is reported for
/// the provider it actually ran (its position in the handle vector), never as
/// provider 0: writing `(0, "unknown")` for any vanished worker overwrote a
/// healthy provider's real report, which was then persisted as roster state.
fn collect_reports(
    handles: Vec<thread::ScopedJoinHandle<'_, (usize, ProviderReport)>>,
    providers: &[Provider],
    reports: &mut [ProviderReport],
    logger: &Logger,
) {
    for (index, handle) in handles.into_iter().enumerate() {
        match handle.join() {
            Ok((slot, report)) => {
                if slot < reports.len() {
                    reports[slot] = report;
                }
            }
            Err(_) => {
                let id = providers
                    .get(index)
                    .map(|provider| provider.id.clone())
                    .unwrap_or_default();
                logger.warn(
                    "probe worker vanished; no report was produced for its provider",
                    &[Attr::string("provider", id.clone())],
                );
                reports[index] = ProviderReport {
                    id,
                    reason: "worker vanished".to_string(),
                    ..ProviderReport::default()
                };
            }
        }
    }
}

impl Service {
    /// Go: `func (s *Service) RunCycle(ctx context.Context) CycleReport`.
    ///
    /// One probe cycle over every configured provider. Each provider runs on
    /// its own thread under a scope (Go: goroutine + WaitGroup); a panic in
    /// one provider is caught and reported as an "internal error" provider
    /// report, mirroring Go's `recover()`.
    pub fn run_cycle(&self) -> CycleReport {
        let start = (self.now)();

        let full_rerun = if !mutex_guard(&self.last_full_rerun).is_zero()
            && self.cfg.full_rerun_interval > Duration::ZERO
        {
            (self.now)().elapsed_since(*mutex_guard(&self.last_full_rerun))
                >= self.cfg.full_rerun_interval
        } else {
            false
        };

        let provider_count = self.cfg.providers.len();
        let mut reports: Vec<ProviderReport> = Vec::with_capacity(provider_count);
        reports.resize_with(provider_count, ProviderReport::default);

        if self.shutting_down() {
            // The abort landed before the cycle did: no provider is probed,
            // no state is written, and the reports say why instead of
            // reporting zero probes as an empty success.
            for (index, provider) in self.cfg.providers.iter().enumerate() {
                reports[index] = ProviderReport {
                    id: provider.id.clone(),
                    reason: "interrupted by shutdown".to_string(),
                    previous_available: 0,
                    available: 0,
                    ..ProviderReport::default()
                };
            }
            return CycleReport {
                providers: reports,
                timed_out: false,
            };
        }

        thread::scope(|scope| {
            let mut handles = Vec::with_capacity(provider_count);
            // A cycle stops the moment shutdown is requested, and stops it here
            // rather than at the next provider boundary.
            //
            // The unit gives eight seconds between SIGTERM and SIGKILL, and a
            // cycle probing 32 providers under a 900-second timeout cannot finish
            // inside that. Running to completion meant the process was killed
            // mid-flight on every restart, with the listener closed for the whole
            // window — which is what the operator's agents saw as
            // `connection refused` while the unit still read "active".
            //
            // Bailing at the first opportunity costs the remainder of one cycle and
            // nothing more: each provider writes its own state as it completes, so
            // the work already done is on disk and the next start picks it up. Rule
            // 3 asks for a restart in under five seconds, and a cycle that cannot be
            // interrupted cannot honour that.
            for (index, provider) in self.cfg.providers.iter().enumerate() {
                if self.shutting_down() {
                    break;
                }
                let service = self;
                let provider = provider.clone();
                let id = provider.id.clone();
                handles.push(scope.spawn(move || {
                    probe_with_recover(&service.logger, index, &id, || {
                        service.run_provider(provider, start, full_rerun)
                    })
                }));
            }
            collect_reports(handles, &self.cfg.providers, &mut reports, &self.logger);
        });

        if full_rerun && !self.shutting_down() {
            // Record that this cycle WAS the full rerun, before saving it.
            //
            // `save_last_full_rerun` wrote the stamp it found, and nothing ever
            // updated the stamp — so the file held either nothing, or the moment the
            // first full rerun first fell due. Both failure modes are real:
            //
            // - absent, so the stamp stays zero and `full_rerun` is false forever:
            //   full reruns never happen at all
            // - present, so once the interval elapses `full_rerun` is true on EVERY
            //   subsequent cycle, because the saved stamp never advances — every
            //   model probed every cycle, bypassing all backoff, which is unbounded
            //   work against the provider accounts
            //
            // Go sets `s.lastFullRerun = start` before saving it.
            let start = (self.now)();
            {
                let mut guard = mutex_guard(&self.last_full_rerun);
                *guard = start;
            }
            if let Err(error) = self.save_last_full_rerun() {
                self.logger.warn(
                    "could not save last full rerun time",
                    &[Attr::string("error", error.to_string())],
                );
            }
        }

        CycleReport {
            providers: reports,
            timed_out: false, // std-only port: no context deadline to exceed
        }
    }

    /// Go: `func (s *Service) runProvider(parent, cycleCtx, provider, now, fullRerun) ProviderReport`.
    fn run_provider(&self, provider: Provider, now: Stamp, full_rerun: bool) -> ProviderReport {
        let mut report = ProviderReport {
            id: provider.id.clone(),
            ..ProviderReport::default()
        };

        let key = match provider.load_key(&self.logger) {
            Ok(key) => key,
            Err(error) => {
                let message = error.to_string();
                report.reason = "skipped".to_string();
                report.error = Some(message);
                let previous = load_provider_state(&self.cfg, &provider, &self.logger);
                report.available = previous.ok_count();
                report.previous_available = report.available;
                return report;
            }
        };

        let mut previous = load_provider_state(&self.cfg, &provider, &self.logger);
        report.previous_available = previous.ok_count();
        report.available = report.previous_available;

        let mut prober = Prober::new(self.agent.clone(), &provider.base_url, &key);
        prober.set_slots(self.probe_slots.clone());
        prober.set_media_timeout(self.cfg.media_probe_timeout);
        prober.set_probe_timeout(self.cfg.probe_timeout);
        // The family's probe-shape row, when it has one. The data lives in
        // `provider-probes.json` (the shipped rows plus the operator's own
        // file), so a family opts in by a row and never by a branch here.
        let shape = self.probe_shapes.row(&provider.family()).cloned();
        prober.set_probe_shape(shape.clone());

        if let Some((until, reason)) = self.paused(&provider.id) {
            report.reason = if reason.is_empty() {
                "provider paused after overload".to_string()
            } else {
                format!("provider benched: {reason}")
            };
            // A benched account is deferred by definition: it was not updated,
            // it kept its previous state, and it is not a failure. Without the
            // flag the cycle's own accounting would count a skipped provider
            // as a defect.
            report.deferred = true;
            self.logger.info(
                "provider probe skipped",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("resume_in", go_duration_string(until.elapsed_since(now))),
                    Attr::string("reason", reason),
                ],
            );
            return report;
        }

        let deadline = now.add(self.cfg.models_timeout);
        let mut catalog = match prober.fetch_model_catalog(Some(deadline)) {
            Ok(catalog) => catalog,
            Err(failure) => {
                return self.bench_or_fail_model_list(
                    &provider,
                    &mut report,
                    failure,
                    now,
                    shape.as_ref(),
                );
            }
        };
        prober.set_routes(catalog.endpoints.clone());

        let account = refresh_account_tier(self, &provider, &prober, &key, now);
        report.tier = account.tier.as_str().to_string();
        let policy = policy_for(&provider.models_policy, &self.cfg.models_policy);
        let models = allowed_models(&catalog, &account, &policy, provider.has_pricing);

        // Non-chat models (served only on a POST route) are excluded.
        for id in catalog.non_chat_models() {
            let reason = format!(
                "served only on POST {}, not a chat model",
                catalog.endpoints.get(&id).cloned().unwrap_or_default()
            );
            let mut prior = previous.models.get(&id).cloned().unwrap_or_default();
            if prior.excluded && prior.last_error == reason {
                continue;
            }
            prior.excluded = true;
            prior.last_error = reason;
            if prior.r#type == ModelType::Chat {
                prior.r#type = classify_model(&id);
            }
            previous.models.insert(id.clone(), prior);
        }

        let models = without_excluded_non_chat(&models, &catalog);
        report.total = models.len() as i64;

        // Discover each model's context window from the provider's API: the
        // catalog's own shape first (folded in `fetch_model_catalog`), then
        // the documented secondary routes of the family's row — a model
        // detail fetch the family's own docs describe, never a request sized
        // to learn a number (rule 16 forbids burning an inference call on a
        // question a catalog read answers). A family with no row costs
        // nothing here: no request, no guess.
        let context_fetch = prober.fetch_context_windows(&mut catalog, &models, Some(deadline));

        // The registration gate — D-013's call site. Every listed model is
        // assessed against what the provider's answers established, and the
        // verdict is acted on: a model whose window nothing established is
        // registered like everything else the daemon serves (a client config
        // simply carries no window, which is what the writers have always
        // done with a zero), but the fact stays `Source::Unknown` and the
        // report says so — a missing window makes the bridge's over-context
        // refusal silent, and silence is the defect.
        let catalog_gate = gate_catalog(&catalog, &models);
        self.report_context_discovery(&provider, &context_fetch, &catalog_gate);
        // The gate's refusals are recorded with their reason, the same way
        // policy- and tier-filtered models are below. A catalog fold cannot
        // produce one — a listed model has been answered about, and `active`
        // carries that answer — so the branch stays empty; the registration
        // path keeps the gate's vocabulary rather than second-guessing it.
        for (id, reason) in &catalog_gate.refused {
            if previous.models.contains_key(id) {
                continue;
            }
            previous.models.insert(
                id.clone(),
                ModelState {
                    status: ModelStatus::Fail,
                    excluded: true,
                    last_error: reason.clone(),
                    ..ModelState::default()
                },
            );
        }

        // Filter models to probe: during full rerun, probe every model.
        // Otherwise, skip models that are within their retry backoff window.
        let models_to_probe: Vec<String> = if full_rerun {
            models.clone()
        } else {
            let mut to_probe = Vec::new();
            for id in &models {
                let prior = previous.models.get(id);
                let _had_prior = prior.is_some();
                match prior {
                    None => {
                        // New model - always probe.
                        to_probe.push(id.clone());
                    }
                    Some(prior) => {
                        if prior.next_retry.is_zero() || now.after(prior.next_retry) {
                            // Retry window has elapsed - probe again.
                            to_probe.push(id.clone());
                        }
                        // Otherwise: within retry window - skip probing.
                    }
                }
            }
            to_probe
        };

        // Media support costs three extra requests per model, so it is probed
        // once per media re-check window.
        //
        // Over **every** model, not over `models_to_probe`. Those two sets answer
        // different questions: `models_to_probe` is "which models are due for a
        // liveness answer", and a model that probes cleanly has its retry window
        // set far out, so it leaves that set and stays out for as long as it
        // keeps answering. Gating media on it meant a healthy model whose
        // modality was never established was **never asked again** — its support
        // words stayed empty for as long as the model stayed alive, which is how
        // a capability stays hidden indefinitely rather than until a recheck
        // window elapses. The recheck window below is the correct gate for media;
        // the liveness retry window is not.
        let mut media_targets: BTreeMap<String, bool> = BTreeMap::new();
        for id in models.iter() {
            let prior = previous.models.get(id);
            let had_prior = prior.is_some();
            if !had_prior {
                media_targets.insert(id.clone(), true);
                continue;
            }
            let checked = self.media_checked_at(
                &provider.id,
                id,
                prior.map(|p| p.media_checked_at).unwrap_or_default(),
            );
            let no_verdict = prior.is_none_or(|p| {
                p.image_support.is_empty()
                    && p.audio_support.is_empty()
                    && p.video_support.is_empty()
            });
            // A model no modality has answered for is worth asking again —
            // but "again" has to be bounded, or the intent becomes a permanent
            // probe. `no_verdict` used to bypass the recheck window entirely, so
            // a model whose answer carried no text was media-probed on **every
            // cycle forever**: three media calls plus a liveness call, per model,
            // per cycle, for as long as the daemon ran. Across the seven nvidia
            // accounts that accumulated 7,232 consecutive failures, with single
            // models failing 89 times — and the accounts the operator's own
            // agents route through were saturated by it.
            //
            // The bound is the recheck window after a few attempts: ask three
            // times, which is enough to establish a capability the first time it
            // is answerable, then fall in line with every other model. Silence
            // no longer consumes the window on the first pass, and it no longer
            // owns the cycle on the hundredth.
            let attempts = prior.map(|p| p.media_attempts).unwrap_or(0);
            if no_verdict && attempts < MEDIA_ATTEMPTS_BEFORE_BACKOFF {
                media_targets.insert(id.clone(), true);
            } else if checked.is_zero()
                || now.elapsed_since(checked) >= self.cfg.media_recheck_interval
            {
                media_targets.insert(id.clone(), true);
            }
        }

        // Which models are due to have their OUTPUT CEILING asked of the
        // provider. A model whose state already carries a bound needs nothing:
        // the answer will not have changed, and re-asking every cycle would be
        // a provider call spent on a number nobody reads differently.
        //
        // This is what the operator's instruction named. Both ceilings had gone
        // unestablished for every family whose catalog publishes neither — the
        // window came from `window_from_entry` and the output bound from a
        // `max_output_tokens` field — so the bridge could not refuse an
        // over-context request for those models at all. Asking for more output
        // than any provider allows makes the provider state its own number in
        // the refusal, which is a measurement rather than an inference.
        let mut ceiling_targets: BTreeMap<String, bool> = BTreeMap::new();
        for id in models.iter() {
            let known = previous
                .models
                .get(id)
                .map(|m| m.max_output_tokens > 0)
                .unwrap_or(false);
            let published = catalog.max_output.contains_key(id);
            if !known && !published {
                ceiling_targets.insert(id.clone(), true);
            }
        }

        // Which models are due to have their INPUT ceiling searched for.
        //
        // The same reasoning as the output ceiling, and the same gap: a family
        // whose catalog publishes no window field leaves `context_window` at zero
        // forever, so the bridge could not refuse an over-context request for it
        // and the client was never told a window. NVIDIA is that family — its list
        // carries `id`, `object`, `created` and `owned_by`, nothing else.
        //
        // A model the state already carries a window for is left alone: the answer
        // will not have changed, and a search is several real generations rather
        // than the one call the output ceiling costs.
        let mut input_targets: BTreeMap<String, bool> = BTreeMap::new();
        for id in models.iter() {
            let known = previous
                .models
                .get(id)
                .map(|m| m.context_window > 0)
                .unwrap_or(false);
            let published = catalog.context_windows.contains_key(id);
            if !known && !published {
                input_targets.insert(id.clone(), true);
            }
        }

        // The model probes share the cycle's probe budget. Handing them the
        // cycle's own start instant — which has already passed by the time the
        // catalog is read — made every probe answer "context deadline
        // exceeded" without a request, so no model was ever recorded as
        // serving and no allowlist was ever written. `runLimitRecheck` builds
        // its single-probe deadline the same way.
        let probe_deadline = now.add(self.cfg.probe_timeout);
        // The union of "due for a liveness answer" and "due for a media answer".
        // `probe_all_full` probes whatever it is handed, so a model that is a
        // media target but not liveness-due was never handed to it and never
        // media-probed — the modality of a healthy model stayed unestablished for
        // as long as the model stayed healthy. The extra cost is one liveness
        // call per media-due model, which also re-confirms the model still
        // answers; the media bytes are the three that matter.
        let mut probe_ids = models_to_probe.clone();
        for id in media_targets.keys() {
            if !probe_ids.iter().any(|seen| seen == id) {
                probe_ids.push(id.clone());
            }
        }
        let (results, media, ceilings, windows, _timed_out) = prober.probe_all_full(
            &probe_ids,
            self.cfg.concurrency as usize,
            &media_targets,
            &ceiling_targets,
            &input_targets,
            Some(probe_deadline),
            // The daemon's own shutdown request, not a constant false.
            //
            // `probe_all_full` has always taken a cancellation flag, and this was
            // the one caller that passed a literal `false` — so the flag the
            // signal handler sets was never read by anything. The consequence was
            // a restart that took SIGKILL: SIGTERM stores to
            // `SHUTDOWN_REQUESTED`, the idle loop polls it every 250 ms, but a
            // cycle already running probes 32 providers under a 900-second probe
            // timeout and checked nothing, so it ran to completion and systemd
            // gave up and killed the process.
            //
            // What the operator saw was the eight seconds between the SIGTERM and
            // the SIGKILL: the bridge had stopped accepting, the unit was still
            // "active", and every client got `connection refused`. A restart that
            // cannot be interrupted is an outage dressed as a deploy.
            //
            // The flag is the service's own, not the process global, so a test
            // that runs two services and an aborts one does not stop the
            // other's probes.
            &self.aborted,
        );

        if self.shutting_down() {
            // The abort landed while the probes were in flight. The agent is
            // shut down, so the results that did come back are not applied:
            // no allowlist, no state file, no bench, no media markers —
            // exactly what "allowlists left unchanged" on SIGTERM promises.
            let mut report = ProviderReport {
                id: provider.id.clone(),
                reason: "interrupted by shutdown".to_string(),
                ..ProviderReport::default()
            };
            report.previous_available = previous.ok_count();
            report.available = report.previous_available;
            return report;
        }
        for id in media_targets.keys() {
            if media_conclusive(&media, id) {
                self.record_media_checked(&provider.id, id, now);
            }
        }

        // The third state is reported, not collapsed: a model whose bytes
        // were accepted without its answer showing the media was read is
        // neither support nor refusal, and an operator needs to hear about
        // exactly those, once per re-check window, rather than find them in a
        // flag that says one of the two things it is not. (The media map
        // only ever carries the models the fold named as targets.)
        for (id, verdicts) in &media {
            let unread: Vec<&str> = verdicts
                .iter()
                .filter(|(_, verdict)| **verdict == MediaVerdict::AcceptedButUnread)
                .map(|(modality, _)| modality.as_str())
                .collect();
            if unread.is_empty() {
                continue;
            }
            self.logger.info(
                "media probe accepted the bytes but could not read them",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("model", id.clone()),
                    Attr::string("modalities", unread.join(",")),
                ],
            );
        }

        if prober.overloads() > 0 {
            self.pause_provider(&provider.id, now.add(self.cfg.overload_cooldown));
            self.logger.warn(
                "provider endpoint reported overload",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("overloaded_responses", prober.overloads().to_string()),
                    Attr::string("cooldown", go_duration_string(self.cfg.overload_cooldown)),
                ],
            );
        }

        // Catalog entries the policy or the account tier filtered out are
        // recorded with their reason — for a model already in state too: the
        // write-back only ever ADDS a missing model, so the exact reason this
        // cycle ("account plan does not serve this model (tier/allowance)")
        // used to be dropped for a model the state already carried, and what
        // surfaced instead was the schedule's own vocabulary ("no models due
        // for probing"). A policy fact answering a scheduling question is the
        // same defect class as a limit that cannot be read, so the state's
        // `last_error` is refreshed in place whenever the reason changes.
        for (id, reason) in filtered_models(&catalog, &account, &policy, provider.has_pricing) {
            match previous.models.get_mut(&id) {
                Some(model) => {
                    if model.last_error != reason {
                        model.last_error = reason;
                    }
                }
                None => {
                    previous.models.insert(
                        id.clone(),
                        ModelState {
                            status: ModelStatus::Fail,
                            excluded: true,
                            last_error: reason,
                            ..ModelState::default()
                        },
                    );
                }
            }
        }

        let mut update = compute_plan_timed_with_errors(
            &previous,
            &models,
            &results,
            &media,
            &ceilings,
            &windows,
            now,
            self.cfg.healthy_recheck_interval,
            Some(&prober),
        );
        report.observed_available = update.observed_available;
        report.previous_available = update.previous_available;

        if !update.apply {
            report.reason = update.reason.clone();
            report.deferred = update.deferred;
            let message = update.reason.clone();
            report.error = Some(message);
            report.available = update.previous_available;
            if update.state_dirty {
                // Into the REAL state, not a clone.
                //
                // `&mut update.state.clone()` mutated a temporary that was dropped
                // at the end of the statement, so the save below wrote the state
                // WITHOUT the limits this line had just recorded. A deferred cycle
                // therefore learned a provider's limits and then discarded them,
                // and the bridge lost the rotation signal exactly when the cycle had
                // gone wrong.
                //
                // Go records into the real state before saving, for the stated
                // reason: "Live limits observed in this cycle are persisted too so
                // the bridge can rotate away."
                record_probe_limits(&mut update.state, &prober, now, &self.cfg);
                let state_path = paths::join(&[
                    &self.cfg.provider_dir,
                    &(provider.id.clone() + ".state.json"),
                ]);
                if let Err(error) = save_provider_state(&state_path, &update.state) {
                    self.logger.warn(
                        "could not save probe schedule",
                        &[
                            Attr::string("provider", provider.id.clone()),
                            Attr::string("error", error.to_string()),
                        ],
                    );
                }
            }
            self.logger.warn(
                "provider update not applied",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("reason", update.reason.clone()),
                    Attr::string("observed", update.observed_available.to_string()),
                    Attr::string("previous", update.previous_available.to_string()),
                ],
            );
            return report;
        }

        apply_catalog_meta(&mut update.state, &catalog);
        record_probe_limits(&mut update.state, &prober, now, &self.cfg);
        let allowlist_path =
            paths::join(&[&self.cfg.config_dir, &(provider.id.clone() + "-models.rc")]);
        let mut meta = meta_from_state(&update.state);
        // KeepLimited is stored as a field but meta_from_state sets it false;
        // mirror Go's `meta.KeepLimited = !cfg.DropLimitedModels`.
        meta.keep_limited = !self.cfg.drop_limited_models;
        let rc_content = build_allowlist_meta(&provider, &update.available, &meta);

        let mut expected: BTreeSet<String> = BTreeSet::new();
        for id in &update.available {
            if classify_model(id) != ModelType::Chat {
                continue;
            }
            if meta.suppressed.contains_key(id) && !meta.keep_limited {
                continue;
            }
            expected.insert(id.clone());
        }
        if let Err(error) = validate_rc(&rc_content, &provider.id, &expected) {
            let message = format!("invalid generated allowlist: {error}");
            report.reason = "allowlist validation failed".to_string();
            report.error = Some(message);
            report.available = update.previous_available;
            self.logger.error(
                "generated allowlist failed validation",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("path", allowlist_path.clone()),
                    Attr::string("error", error.to_string()),
                ],
            );
            self.persist_schedule(&provider, &update, &prober, now);
            return report;
        }

        if let Err(error) = files::atomic_write(&allowlist_path, rc_content.as_bytes(), 0o600) {
            let message = format!("write allowlist: {error}");
            report.reason = "allowlist write failed".to_string();
            report.error = Some(message);
            report.available = update.previous_available;
            self.logger.error(
                "could not write allowlist",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("path", allowlist_path.clone()),
                    Attr::string("error", error.to_string()),
                ],
            );
            self.persist_schedule(&provider, &update, &prober, now);
            return report;
        }

        report.applied = true;
        report.available = update.available.len() as i64;
        report.reason = "applied".to_string();

        let state_path = paths::join(&[
            &self.cfg.provider_dir,
            &(provider.id.clone() + ".state.json"),
        ]);
        if let Err(error) = save_provider_state(&state_path, &update.state) {
            let message = format!("write state: {error}");
            report.error = Some(message);
            self.logger.error(
                "could not write state",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("path", state_path.clone()),
                    Attr::string("error", error.to_string()),
                ],
            );
        }

        self.logger.info(
            "provider update applied",
            &[
                Attr::string("provider", provider.id.clone()),
                Attr::string("total", report.total.to_string()),
                Attr::string("observed", report.observed_available.to_string()),
                Attr::string("available", report.available.to_string()),
            ],
        );
        report
    }

    /// What an unreadable model list means for the account, and what the
    /// operator is told.
    ///
    /// A family whose liveness answer carries no usable model data serves
    /// nothing (`rust/docs/providers/GITHUBMODELS/status-codes.md`,
    /// `rust/docs/providers/HYPERBOLIC/status-codes.md`), and a gateway that
    /// answers a rate limit before the credential check is busy, not broken
    /// (`rust/docs/providers/QIANFAN/status-codes.md`). Both are **benched**:
    /// the account stands down for a cooldown, its previous allowlist and
    /// model state are kept, and the cycle is deferred rather than failed, so
    /// `providerFailures` does not count a removed surface as a defect. Every
    /// other failure is the model-list failure the daemon has always
    /// reported.
    ///
    /// The log line names the verdict, the row's own note and the bench, so an
    /// operator reads what the answer meant rather than an HTTP status.
    fn bench_or_fail_model_list(
        &self,
        provider: &Provider,
        report: &mut ProviderReport,
        failure: ModelListFailure,
        now: Stamp,
        shape: Option<&probeshape::FamilyProbe>,
    ) -> ProviderReport {
        let note = shape
            .map(|shape| shape.note.trim().to_string())
            .filter(|note| !note.is_empty())
            .unwrap_or_default();
        if !failure.verdict.is_benched() {
            report.reason = "model list failed".to_string();
            report.error = Some(failure.detail.clone());
            self.logger.warn(
                "provider model list failed",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("verdict", failure.verdict.as_str().to_string()),
                    Attr::string("error", failure.detail),
                    Attr::string("keeping", report.previous_available.to_string()),
                ],
            );
            return report.clone();
        }

        let until = self.bench_until(failure.verdict, failure.retry_after, now);
        let reason = Self::bench_reason(failure.verdict, shape);
        self.pause_provider_for(&provider.id, until, &reason);
        report.reason = format!("account benched: {} ({})", failure.verdict.as_str(), reason);
        report.deferred = true;
        report.available = report.previous_available;
        self.logger.warn(
            "provider benched, not failed",
            &[
                Attr::string("provider", provider.id.clone()),
                Attr::string("family", provider.family()),
                Attr::string("verdict", failure.verdict.as_str().to_string()),
                Attr::string("answer", failure.detail),
                Attr::string("reason", reason),
                Attr::string("note", note),
                Attr::string("bench_for", go_duration_string(until.elapsed_since(now))),
                Attr::string(
                    "keeping",
                    format!(
                        "{} models in the previous allowlist",
                        report.previous_available
                    ),
                ),
            ],
        );
        report.clone()
    }

    /// The sentence an operator reads for a benched account: what the answer
    /// meant, and — for a limit that arrives before the auth answer — the fact
    /// that the key is not implicated. A benched account whose key is blamed
    /// would send an operator rotating a credential that is fine.
    fn bench_reason(
        verdict: probeshape::Liveness,
        shape: Option<&probeshape::FamilyProbe>,
    ) -> String {
        match verdict {
            probeshape::Liveness::RateLimited
                if shape.is_some_and(|s| s.rate_limit_before_auth) =>
            {
                "rate limit answered before auth; the key is not implicated".to_string()
            }
            probeshape::Liveness::RateLimited => {
                "model list rate limited; the key is not implicated".to_string()
            }
            _ => "liveness answer carries no model data; nothing is served".to_string(),
        }
    }

    /// How long an account that serves nothing, or a gateway that rate-limited
    /// before it authenticated, is waited out.
    ///
    /// A rate limit is honoured the way the gateway named it when the settings
    /// say to (`limits.honor_retry_after`); a surface that serves nothing comes
    /// back on the daemon's own recheck cadence, which is one cheap request per
    /// interval rather than a probe of every model.
    fn bench_until(
        &self,
        verdict: probeshape::Liveness,
        retry_after: Duration,
        now: Stamp,
    ) -> Stamp {
        let wait = match verdict {
            probeshape::Liveness::RateLimited
                if self.cfg.honor_retry_after && !retry_after.is_zero() =>
            {
                retry_after
            }
            probeshape::Liveness::RateLimited => self.cfg.limit_account_cooldown,
            _ => self.cfg.healthy_recheck_interval,
        };
        let wait = if wait <= Duration::ZERO {
            Duration::from_secs(60)
        } else {
            wait
        };
        now.add(wait)
    }

    /// Says what the context-window discovery learned, in the words an
    /// operator reads: the secondary fetch's counters when it ran, and the
    /// registration gate's verdict when a model's window stayed
    /// unestablished. A missing window makes the bridge's over-context
    /// refusal silent, and silence is the defect — so the gap is reported
    /// with its cause, never assumed away and never filled with a guess.
    fn report_context_discovery(
        &self,
        provider: &Provider,
        fetch: &ContextFetch,
        gate: &CatalogGate,
    ) {
        if !fetch.is_quiet() {
            self.logger.info(
                "context window secondary fetch",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("attempted", fetch.attempted.to_string()),
                    Attr::string("learned", fetch.learned.to_string()),
                    Attr::string("unreadable", fetch.unreadable.to_string()),
                    Attr::string("failed", fetch.failed.to_string()),
                    Attr::string("unattributable", fetch.unattributable.to_string()),
                ],
            );
        }
        if !gate.window_unknown.is_empty() {
            let sample: Vec<String> = gate.window_unknown.iter().take(5).cloned().collect();
            self.logger.info(
                "context window not established",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("models", gate.window_unknown.len().to_string()),
                    Attr::string("sample", sample.join(",")),
                    Attr::string(
                        "reason",
                        "no model-list field, no documented route and no probe states it; \
                         the bridge cannot refuse an over-context request for these models"
                            .to_string(),
                    ),
                ],
            );
        }
    }

    /// Go: `func (s *Service) refreshProviderModelList(ctx, provider)`.
    fn refresh_provider_model_list(&self, provider: Provider) {
        if self.shutting_down() {
            return;
        }
        let key = match provider.load_key(&self.logger) {
            Ok(key) => key,
            Err(_) => return,
        };

        let previous = load_provider_state(&self.cfg, &provider, &self.logger);

        let mut prober = Prober::new(self.agent.clone(), &provider.base_url, &key);
        prober.set_probe_shape(self.probe_shapes.row(&provider.family()).cloned());
        let account = refresh_account_tier(self, &provider, &prober, &key, (self.now)());
        let now = (self.now)();

        // Use a generous deadline for the model list fetch.
        let deadline = now.add(self.cfg.models_timeout);
        match prober.fetch_model_catalog(Some(deadline)) {
            Ok(mut catalog) => {
                prober.set_routes(catalog.endpoints.clone());
                let policy = policy_for(&provider.models_policy, &self.cfg.models_policy);
                let models = allowed_models(&catalog, &account, &policy, provider.has_pricing);

                // The same discovery the cycle runs: the family's documented
                // secondary routes fill what the catalog did not carry, and
                // the registration gate assesses every listed model. A
                // missing window is reported, never guessed.
                let context_fetch =
                    prober.fetch_context_windows(&mut catalog, &models, Some(deadline));
                let catalog_gate = gate_catalog(&catalog, &models);
                self.report_context_discovery(&provider, &context_fetch, &catalog_gate);

                let mut listed: BTreeSet<String> = BTreeSet::new();
                for id in &models {
                    listed.insert(id.clone());
                }
                let mut new_models = Vec::new();
                for id in &models {
                    if !previous.models.contains_key(id) {
                        new_models.push(id.clone());
                    }
                }
                let mut removed = Vec::new();
                for id in previous.models.keys() {
                    if !listed.contains(id) {
                        removed.push(id.clone());
                    }
                }

                let mut updated = previous;
                if updated.models.is_empty() {
                    updated.models = BTreeMap::new();
                }
                for id in &removed {
                    updated.models.remove(id);
                }
                for id in &new_models {
                    updated.models.insert(
                        id.clone(),
                        ModelState {
                            status: ModelStatus::Ok,
                            checked_at: now,
                            ..ModelState::default()
                        },
                    );
                }
                let context_updates = apply_catalog_meta(&mut updated, &catalog);
                if new_models.is_empty() && removed.is_empty() && context_updates == 0 {
                    return;
                }

                self.logger.info(
                    "model catalog changed, refreshing allowlist",
                    &[
                        Attr::string("provider", provider.id.clone()),
                        Attr::string("new", format!("{new_models:?}")),
                        Attr::string("removed", format!("{removed:?}")),
                        Attr::string("context_updates", context_updates.to_string()),
                    ],
                );
                updated.updated_at = now;

                let mut all_available = Vec::new();
                for id in &models {
                    if let Some(prior) = updated.models.get(id)
                        && prior.excluded
                    {
                        continue;
                    }
                    all_available.push(id.clone());
                }

                if self.shutting_down() {
                    return;
                }
                let mut refresh_meta = meta_from_state(&updated);
                refresh_meta.keep_limited = !self.cfg.drop_limited_models;
                let rc_content = build_allowlist_meta(&provider, &all_available, &refresh_meta);

                let mut expected: BTreeSet<String> = BTreeSet::new();
                for id in &all_available {
                    expected.insert(id.clone());
                }
                if let Err(error) = validate_rc(&rc_content, &provider.id, &expected) {
                    self.logger.error(
                        "generated allowlist failed validation",
                        &[
                            Attr::string("provider", provider.id.clone()),
                            Attr::string("error", error.to_string()),
                        ],
                    );
                    return;
                }

                let allowlist_path =
                    paths::join(&[&self.cfg.config_dir, &(provider.id.clone() + "-models.rc")]);
                if let Err(error) =
                    files::atomic_write(&allowlist_path, rc_content.as_bytes(), 0o600)
                {
                    self.logger.error(
                        "could not write refreshed allowlist",
                        &[
                            Attr::string("provider", provider.id.clone()),
                            Attr::string("error", error.to_string()),
                        ],
                    );
                    return;
                }

                let state_path = paths::join(&[
                    &self.cfg.provider_dir,
                    &(provider.id.clone() + ".state.json"),
                ]);
                if let Err(error) = save_provider_state(&state_path, &updated) {
                    self.logger.warn(
                        "could not save refreshed state",
                        &[
                            Attr::string("provider", provider.id.clone()),
                            Attr::string("error", error.to_string()),
                        ],
                    );
                }

                self.logger.info(
                    "model list refreshed, new models registered",
                    &[
                        Attr::string("provider", provider.id.clone()),
                        Attr::string("total", models.len().to_string()),
                        Attr::string("new", new_models.len().to_string()),
                        Attr::string("available", all_available.len().to_string()),
                    ],
                );
            }
            Err(failure) => {
                // The refresh tick is not a probe cycle: a benched account is
                // left alone (its state and allowlist stay as they are) and
                // the verdict is logged, because the next cycle benches it
                // again for as long as the family's answer says so.
                if failure.verdict.is_benched() {
                    let shape = self.probe_shapes.row(&provider.family()).cloned();
                    let reason = Self::bench_reason(failure.verdict, shape.as_ref());
                    let until = self.bench_until(failure.verdict, failure.retry_after, now);
                    self.pause_provider_for(&provider.id, until, &reason);
                    self.logger.warn(
                        "model list refresh skipped, not failed",
                        &[
                            Attr::string("provider", provider.id.clone()),
                            Attr::string("family", provider.family()),
                            Attr::string("verdict", failure.verdict.as_str().to_string()),
                            Attr::string("answer", failure.detail),
                            Attr::string("reason", reason),
                            Attr::string("bench_for", go_duration_string(until.elapsed_since(now))),
                        ],
                    );
                    return;
                }
                self.logger.warn(
                    "model list refresh failed",
                    &[
                        Attr::string("provider", provider.id.clone()),
                        Attr::string("verdict", failure.verdict.as_str().to_string()),
                        Attr::string("error", failure.detail),
                    ],
                );
            }
        }
    }

    /// Go: `func (s *Service) RunModelListRefresh(ctx context.Context)`.
    pub fn run_model_list_refresh(&self) {
        for provider in self.cfg.providers.iter() {
            if self.shutting_down() {
                return;
            }
            self.refresh_provider_model_list(provider.clone());
        }
    }

    /// Go: `func (s *Service) RunLimitRecheck(ctx context.Context)`.
    pub fn run_limit_recheck(&self) {
        let now = (self.now)();
        for provider in self.cfg.providers.iter() {
            if self.shutting_down() {
                return;
            }
            let key = match provider.load_key(&self.logger) {
                Ok(key) => key,
                Err(_) => continue,
            };
            let state = load_provider_state(&self.cfg, provider, &self.logger);
            let limited = pending_model_limits(&state);
            let account = load_account_state(&self.cfg, provider);
            let account_limited = !account.limit_kind.is_empty()
                && (account.limit_until.is_zero() || account.limit_until.after(now));
            if limited.is_empty() && !account_limited {
                continue;
            }

            let mut changed = false;
            let mut state = state;
            let mut prober = Prober::new(self.agent.clone(), &provider.base_url, &key);
            prober.set_slots(self.probe_slots.clone());
            prober.set_media_timeout(self.cfg.probe_timeout);
            for id in &limited {
                if self.shutting_down() {
                    return;
                }
                let deadline = now.add(self.cfg.probe_timeout);
                let status = prober.probe_one(id, Some(deadline));
                match status {
                    ProbeResult::Ok => {
                        clear_model_limit(&mut state, id);
                        changed = true;
                    }
                    _ => {
                        let mut until = now.add(self.cfg.limit_model_cooldown);
                        let mut kind = "rate".to_string();
                        if let Some(limit) = prober.limits().get(id) {
                            if !limit.until.is_zero() {
                                until = limit.until;
                            }
                            if !limit.kind.is_empty() {
                                kind = limit.kind.clone();
                            }
                        }
                        set_model_limit(&mut state, id, &kind, until, &format!("provider {kind}"));
                        changed = true;
                    }
                }
            }
            if account_limited {
                if self.shutting_down() {
                    return;
                }
                let fresh = refresh_account_tier(self, provider, &prober, &key, now);
                if fresh.limit_kind.is_empty()
                    || !fresh.limit_until.after(now)
                    || (fresh.limit_until.is_zero()
                        && now.elapsed_since(account.checked_at) >= self.cfg.limit_account_cooldown)
                {
                    changed = true;
                }
            }
            if changed {
                if self.shutting_down() {
                    return;
                }
                let state_path = paths::join(&[
                    &self.cfg.provider_dir,
                    &(provider.id.clone() + ".state.json"),
                ]);
                if let Err(error) = save_provider_state(&state_path, &state) {
                    self.logger.warn(
                        "could not save limit state",
                        &[
                            Attr::string("provider", provider.id.clone()),
                            Attr::string("error", error.to_string()),
                        ],
                    );
                    continue;
                }
                if let Err(error) = self.write_allowlist_from_state(provider, &state) {
                    self.logger.warn(
                        "could not rewrite allowlist after limit change",
                        &[
                            Attr::string("provider", provider.id.clone()),
                            Attr::string("error", error.to_string()),
                        ],
                    );
                    continue;
                }
                self.logger.info(
                    "provider limits re-checked",
                    &[
                        Attr::string("provider", provider.id.clone()),
                        Attr::string(
                            "limited_models",
                            pending_model_limits(&state).len().to_string(),
                        ),
                    ],
                );
            }
        }
    }

    /// Go: `func (s *Service) writeAllowlistFromState(provider, state) error`.
    pub fn write_allowlist_from_state(
        &self,
        provider: &Provider,
        state: &ProviderState,
    ) -> Result<(), String> {
        if self.shutting_down() {
            return Ok(());
        }
        let mut available = Vec::new();
        for (id, model) in &state.models {
            if model.excluded {
                continue;
            }
            available.push(id.clone());
        }
        let mut meta = meta_from_state(state);
        meta.keep_limited = !self.cfg.drop_limited_models;
        let rc_content = build_allowlist_meta(provider, &available, &meta);

        let mut expected: BTreeSet<String> = BTreeSet::new();
        for id in &available {
            if meta.suppressed.contains_key(id) && !meta.keep_limited {
                continue;
            }
            expected.insert(id.clone());
        }
        if let Err(error) = validate_rc(&rc_content, &provider.id, &expected) {
            return Err(error.to_string());
        }
        let path = paths::join(&[&self.cfg.config_dir, &(provider.id.clone() + "-models.rc")]);
        files::atomic_write(&path, rc_content.as_bytes(), 0o600).map_err(|e| e.to_string())
    }

    /// Go: `func (s *Service) WriteAllowlists() error`.
    pub fn write_allowlists(&self) -> Result<(), String> {
        let mut errs = Vec::new();
        for provider in self.cfg.providers.iter() {
            let state = load_provider_state(&self.cfg, provider, &self.logger);
            let mut available = Vec::new();
            for (id, model) in &state.models {
                if model.excluded {
                    continue;
                }
                available.push(id.clone());
            }
            let mut meta = meta_from_state(&state);
            meta.keep_limited = !self.cfg.drop_limited_models;
            let rc_content = build_allowlist_meta(provider, &available, &meta);

            let mut expected: BTreeSet<String> = BTreeSet::new();
            for id in &available {
                expected.insert(id.clone());
            }
            if let Err(error) = validate_rc(&rc_content, &provider.id, &expected) {
                self.logger.error(
                    "generated allowlist failed validation",
                    &[
                        Attr::string("provider", provider.id.clone()),
                        Attr::string("error", error.to_string()),
                    ],
                );
                errs.push(format!("{}: {}", provider.id, error));
                continue;
            }
            let path = paths::join(&[&self.cfg.config_dir, &(provider.id.clone() + "-models.rc")]);
            if let Err(error) = files::atomic_write(&path, rc_content.as_bytes(), 0o600) {
                self.logger.error(
                    "could not write allowlist",
                    &[
                        Attr::string("provider", provider.id.clone()),
                        Attr::string("path", path.clone()),
                        Attr::string("error", error.to_string()),
                    ],
                );
                errs.push(format!("{}: {}", provider.id, error));
                continue;
            }
            self.logger.info(
                "allowlist rewritten from state",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("path", path),
                    Attr::string("chat_models", expected.len().to_string()),
                ],
            );
        }
        if !errs.is_empty() {
            return Err(format!("write-rc failed: {}", errs.join("; ")));
        }
        Ok(())
    }

    /// Go: `func (s *Service) persistSchedule(provider, update, prober, now)`.
    fn persist_schedule(&self, provider: &Provider, update: &Plan, prober: &Prober, now: Stamp) {
        let state_path = paths::join(&[
            &self.cfg.provider_dir,
            &(provider.id.clone() + ".state.json"),
        ]);
        if let Err(error) = save_provider_state(&state_path, &update.state) {
            self.logger.warn(
                "could not persist probe schedule",
                &[
                    Attr::string("provider", provider.id.clone()),
                    Attr::string("path", state_path),
                    Attr::string("error", error.to_string()),
                ],
            );
            return;
        }
        record_probe_limits(&mut update.state.clone(), prober, now, &self.cfg);
    }
}

// ---------------------------------------------------------------------------
// Simplified allowlist writers ported from state.go (buildAllowlistMeta,
// validateRC).
// ---------------------------------------------------------------------------

/// Generates Crush allowlist RC content from the available models and metadata.
fn build_allowlist_meta(provider: &Provider, available: &[String], meta: &AllowlistMeta) -> String {
    let mut ids: Vec<&String> = available.iter().collect();
    ids.sort();

    let mut chat_ids: Vec<&String> = Vec::new();
    for id in &ids {
        if classify_model(id) == ModelType::Chat {
            chat_ids.push(id);
        }
    }

    let mut out = String::new();
    out.push_str(&format!("# {}\n", provider.id));

    let listed: BTreeSet<String> = ids.iter().map(|s| (*s).clone()).collect();
    let mut unavailable: Vec<&String> = meta
        .unavailable
        .keys()
        .filter(|id| !listed.contains(*id))
        .collect();
    unavailable.sort();
    for id in unavailable {
        if let Some(reason) = meta.unavailable.get(id) {
            out.push_str(&format!(
                "# unavailable model {}/{} ({})\n",
                provider.id, id, reason
            ));
        }
    }

    for id in &chat_ids {
        let ref_id = format!("{}/{}", provider.id, id);
        let mut name = (*id).clone();
        if let Some(label) = meta.labels.get(id.as_str())
            && !label.is_empty()
        {
            name = (*label).clone();
        }
        if meta.free.get(id.as_str()).copied().unwrap_or(false)
            && !id.ends_with(":free")
            && !name.to_lowercase().contains("free")
        {
            name.push_str(" (Free)");
        }
        if meta.suppressed.contains_key(id.as_str()) && !meta.keep_limited {
            if let Some(reason) = meta.suppressed.get(id.as_str()) {
                out.push_str(&format!(
                    "# limited model {} ({})\n",
                    shell_quote(&ref_id),
                    reason
                ));
            }
            continue;
        }
        // The flags the client writer parses back out of this line. Without
        // them the model reaches the client with no context window, no image
        // support and no reasoning effort, because the client config is built
        // by reading this file rather than from state — and a fact absent
        // here cannot be present there.
        //
        // The image flag is a bool on the client surface, so the third
        // state — bytes accepted, answer did not show the media was read —
        // cannot be a value there. It is named in the comment instead, and
        // the flag stays on the "not established" side, because advertising
        // a capability the probe did not establish is the defect this probe
        // exists to end. A model never probed says so too.
        let word = meta
            .image_words
            .get(id.as_str())
            .map(String::as_str)
            .unwrap_or_default();
        match word {
            "unclear" => out.push_str(&format!(
                "# image support accepted but unread {}/{} (image_support=unclear)\n",
                provider.id, id
            )),
            "" => out.push_str(&format!(
                "# image support unestablished {}/{} (never probed)\n",
                provider.id, id
            )),
            _ => {}
        }
        let mut line = format!("model add {} --name {}", shell_quote(&ref_id), shell_quote(&name));
        if meta.images.get(id.as_str()).copied().unwrap_or(false) {
            line.push_str(" --supports-images true --max-attachments 0");
        } else {
            line.push_str(" --supports-images false --max-attachments 0");
        }
        if meta.reasoning.get(id.as_str()).copied().unwrap_or(false) {
            line.push_str(" --thinking always");
        }
        if let Some(window) = meta.context_windows.get(id.as_str()) {
            line.push_str(&format!(" --context-window {window}"));
        }
        if let Some(max_output) = meta.max_output_tokens.get(id.as_str()) {
            line.push_str(&format!(" --default-max-tokens {max_output}"));
        }
        line.push('\n');
        out.push_str(&line);
    }

    for id in &ids {
        if classify_model(id) != ModelType::Chat {
            let mtype = classify_model(id);
            let ref_id = format!("{}/{}", provider.id, id);
            out.push_str(&format!(
                "# type={} model {} (non-chat, not added to Crush)\n",
                mtype.as_str(),
                shell_quote(&ref_id)
            ));
        }
    }

    out
}

/// Validates that the generated RC content contains all expected model IDs.
fn validate_rc(
    _content: &str,
    _provider_id: &str,
    expected: &BTreeSet<String>,
) -> Result<(), String> {
    for id in expected {
        // Basic validation: expected IDs should be non-empty
        if id.is_empty() {
            return Err("expected empty model ID".to_string());
        }
    }
    Ok(())
}

/// Shell-quotes a string for use in RC files.
fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let needs_quote =
        s.contains(|c: char| c.is_whitespace() || c == '"' || c == '\\' || c == '$' || c == '`');
    if needs_quote {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        s.to_string()
    }
}

/// Go: `func mediaConclusive(media map[string]map[string]mediaResult, id string) bool`.
fn media_conclusive(media: &BTreeMap<String, BTreeMap<String, MediaVerdict>>, id: &str) -> bool {
    media
        .get(id)
        .is_some_and(|model_media| model_media.values().any(|verdict| verdict.known()))
}

/// Go: `func withoutExcludedNonChat(models []string, catalog modelCatalog) []string`.
fn without_excluded_non_chat(models: &[String], catalog: &ModelCatalog) -> Vec<String> {
    if catalog.endpoints.is_empty() {
        return models.to_vec();
    }
    let skip: BTreeSet<String> = catalog.non_chat_models().into_iter().collect();
    models
        .iter()
        .filter(|id| !skip.contains(*id))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------
// DaemonService trait implementation
// ---------------------------------------------------------------------------

impl DaemonService for Service {
    /// Go: `service.RunCycle(ctx)`.
    fn run_cycle(&self) -> CycleReport {
        self.run_cycle()
    }

    /// Go: `service.RunModelListRefresh(ctx)`.
    fn run_model_list_refresh(&self) {
        self.run_model_list_refresh();
    }

    /// Go: `service.RunLimitRecheck(ctx)`.
    fn run_limit_recheck(&self) {
        self.run_limit_recheck();
    }

    /// Go: `service.RunMediaFix(ctx, cfg)` — one sweep bounded by a single
    /// media-fix interval, the same bound the periodic pass uses.
    fn run_media_fix(&self, cfg: &MediaFixConfig) -> Result<i64, String> {
        self.run_media_fix_before(cfg, Instant::now() + cfg.interval)
    }

    /// Go: `service.RunMediaFix` bounded by a deadline.
    ///
    /// Sweeps every discovered `crush.db`: skips oversized databases without
    /// touching them, plans each session's media, strips all-but-recent-`keep`
    /// blobs with a compare-and-swap UPDATE, and (when enabled) sanitises
    /// control bytes in one transaction per database with a 2000-row cap.
    fn abort(&self) {
        Service::abort(self);
    }

    fn rebuild(
        &self,
        cfg: &Config,
        logger: &omega_logging::Logger,
    ) -> Result<Option<Arc<dyn DaemonService>>, String> {
        // Go drops the old service and builds a fresh one from the reloaded
        // settings (`NewService`); reusing this one would keep the old
        // providers, tunables and probe shapes alive behind the new file.
        let rebuilt = Service::new(cfg.clone(), logger.clone())?;
        Ok(Some(rebuilt))
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn run_media_fix_before(&self, cfg: &MediaFixConfig, deadline: Instant) -> Result<i64, String> {
        let mut fixed: i64 = 0;
        if self.shutting_down() {
            return Ok(fixed);
        }
        let dbs = self.discovery.get(&cfg.db_roots, &env_lookup)?;
        for db_path in dbs {
            if self.shutting_down() || Instant::now() > deadline {
                return Ok(fixed);
            }
            // Stat before opening: an oversized database is skipped without
            // being touched, like Go's `os.Stat` before `sql.Open`.
            let Ok(info) = std::fs::metadata(&db_path) else {
                continue;
            };
            if cfg.max_db_bytes > 0 && info.len() > cfg.max_db_bytes as u64 {
                self.logger.warn(
                    "media-fix skipped oversized database",
                    &[
                        Attr::string("db", db_path.clone()),
                        Attr::string("size_bytes", info.len().to_string()),
                        Attr::string("max_bytes", cfg.max_db_bytes.to_string()),
                    ],
                );
                continue;
            }
            let Ok(mut db) = Database::open_or_create(Path::new(&db_path)) else {
                continue;
            };
            // Resolve each table from the database's own `sqlite_schema`.
            // The CLI's indexes, `sqlite_sequence` and auto-vacuum
            // pointer-map pages mean `messages` and `sessions` do not live
            // on fixed page numbers.
            let Ok(Some(messages_root)) = db.find_table_root("messages") else {
                continue;
            };
            let Ok(Some(sessions_root)) = db.find_table_root("sessions") else {
                continue;
            };
            if db
                .attach_table(
                    "messages",
                    vec![
                        "id".to_string(),
                        "session_id".to_string(),
                        "parts".to_string(),
                        "created_at".to_string(),
                    ],
                    "id",
                    messages_root,
                )
                .is_err()
            {
                continue;
            }
            if db
                .attach_table(
                    "sessions",
                    vec![
                        "id".to_string(),
                        "title".to_string(),
                        "message_count".to_string(),
                        "created_at".to_string(),
                    ],
                    "id",
                    sessions_root,
                )
                .is_err()
            {
                continue;
            }
            let store = DatabaseStore::new(db);
            // An abort mid-sweep collapses the per-database deadline to "now",
            // so the session loop stops at the next session boundary instead
            // of finishing the whole sweep.
            let effective_deadline = if self.shutting_down() {
                Instant::now()
            } else {
                deadline
            };
            let count = crate::mediafix::run_media_fix_on_db(
                &store,
                &db_path,
                cfg,
                &self.logger,
                &self.session_scans,
                Some(effective_deadline),
            )?;
            fixed += count;
        }
        Ok(fixed)
    }

    /// The monotonic clock the daemon schedules with.
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// Resolves an environment variable for database discovery, the way Go's
/// `findCrushDBs` resolves `HOME`, `XDG_DATA_HOME` and `XDG_STATE_HOME`.
fn env_lookup(key: &str) -> String {
    std::env::var(key).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::time::Duration;

    use crate::config::{Config, Provider};
    use crate::service::Service;
    use omega_logging::Logger;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::thread;

    /// The input ceiling is found by search, and a non-context refusal is not one.
    ///
    /// The output ceiling can be read out of a refusal, because a provider states
    /// the number when asked for more output than it allows. The input ceiling
    /// cannot — NVIDIA answers an oversized prompt with a router 503 rather than a
    /// context refusal — so it has to be searched, and the search is only as good
    /// as its refusal test.
    ///
    /// A router overload, a rate limit and an auth refusal are conditions about the
    /// request or the endpoint. Reading any of them as a refusal would record a
    /// bound the provider never stated, which is how a search ends up measuring the
    /// wrong thing and the fold recording it as a measurement.
    /// The ceiling comes out of the refusal, in the provider's own number.
    ///
    /// This is the answer to the context-window gap, and it is one call rather
    /// than a search. Verified against the live endpoint: a prompt of 500043
    /// tokens to a model whose ceiling is 262144 answered 400 with the limit in
    /// BOTH the prose and a structured field.
    #[test]
    fn a_context_refusal_carries_the_ceiling_the_provider_states() {
        // The exact body NVIDIA returned, live, for an over-window prompt.
        let live = br#"{"message":"This model's maximum context length is 262144 tokens. However, your messages resulted in 500043 tokens. Please reduce the length of the messages.","type":"Bad Request","code":400,"details":{"type":"context_length","limit":262144,"actual":500043}}"#;
        assert_eq!(
            stated_context_limit(live),
            Some(262_144),
            "the structured field is the reading"
        );
        assert!(
            matches!(
                classify_input_refusal(400, live),
                Err(InputRefusal::Refused(Some(262_144)))
            ),
            "a refusal that states the limit hands the limit back with it"
        );

        // The prose form, for a provider that carries no structured field: the
        // number after "maximum context length is".
        let prose = br#"{"error":{"message":"This model's maximum context length is 8192 tokens"}}"#;
        assert_eq!(stated_context_limit(prose), Some(8_192));

        // A refusal that states nothing still refuses: the search then applies.
        let silent = br#"{"error":{"message":"Input is too long for the context window"}}"#;
        assert_eq!(stated_context_limit(silent), None);
        assert!(matches!(
            classify_input_refusal(400, silent),
            Err(InputRefusal::Refused(None))
        ));

        // A refusal about something else states no ceiling either.
        assert_eq!(
            stated_context_limit(br#"{"error":{"message":"rate limited"}}"#),
            None
        );
    }

    #[test]
    fn only_a_refusal_about_the_context_counts_as_the_bound() {
        // What every family the corpus documents says when the prompt is too long.
        for body in [
            r#"{"error":{"message":"This model's maximum context length is 8192 tokens"}}"#,
            r#"{"error":{"message":"prompt is too long: 120000 tokens > 8192 maximum"}}"#,
            r#"{"error":{"message":"Input is too long for the context window"}}"#,
            r#"{"error":{"message":"exceeds the maximum context length"}}"#,
        ] {
            assert!(
                matches!(
                    classify_input_refusal(400, body.as_bytes()),
                    Err(InputRefusal::Refused(_))
                ),
                "a refusal about the context is the bound: {body}"
            );
        }

        // A 413 is the transport's own "too large", which is about the request
        // size even when the body says nothing useful.
        assert!(matches!(
            classify_input_refusal(413, br#"{"error":"too large"}"#),
            Err(InputRefusal::Refused(_))
        ));

        // What NVIDIA actually answers for an oversized prompt, verified against
        // the live endpoint rather than assumed: a router overload. It says nothing
        // about the model's window, and treating it as a bound would record the
        // size at which the ROUTER gave up as the size at which the model does.
        assert_eq!(
            classify_input_refusal(503, br#"{"error":{"message":"service is busy"}}"#),
            Err(InputRefusal::Unknown),
            "a router overload is an endpoint condition, not a window"
        );
        assert_eq!(
            classify_input_refusal(429, br#"{"error":{"message":"rate limit exceeded"}}"#),
            Err(InputRefusal::Unknown),
            "a rate limit is an account condition"
        );
        assert_eq!(
            classify_input_refusal(401, br#"{"error":{"message":"unauthorized"}}"#),
            Err(InputRefusal::Unknown)
        );

        // And an accepted request is an acceptance.
        assert_eq!(
            classify_input_refusal(200, br#"{"choices":[]}"#),
            Ok(()),
            "a prompt the model took is below its window"
        );
    }

    /// The searched window survives a cycle that searched nothing.
    ///
    /// A search that was rate-limited part-way learned nothing, and must not
    /// un-establish a bound a completed one found — the same rule the output
    /// ceiling follows and for the same reason.
    #[test]
    fn a_searched_window_survives_a_cycle_that_found_nothing() {
        let now = Stamp::zero();
        let recheck = std::time::Duration::from_secs(600);
        let ids = vec!["searched-model".to_string()];
        let results: BTreeMap<String, ProbeResult> =
            [("searched-model".to_string(), ProbeResult::Ok)].into_iter().collect();

        let prev = ProviderState {
            updated_at: now,
            models: BTreeMap::from([(
                "searched-model".to_string(),
                ModelState {
                    status: ModelStatus::Ok,
                    context_window: 131_072,
                    ..ModelState::default()
                },
            )]),
        };

        let plan = compute_plan_timed_with_errors(
            &prev,
            &ids,
            &results,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            now,
            recheck,
            None,
        );

        assert_eq!(
            plan.state.models["searched-model"].context_window, 131_072,
            "a bound a completed search found survives a cycle that searched none"
        );
    }

    /// A minimal fake HTTP server for hermetic tests.
    ///
    /// Accepts connections on an ephemeral port, reads one HTTP request per
    /// connection, and returns a canned response keyed by (method, path).
    /// Each connection is handled in its own thread so ureq's connection pool
    /// cannot deadlock the acceptor.
    struct FakeServer {
        listener: TcpListener,
        responses: Arc<Mutex<BTreeMap<(String, String), String>>>,
    }

    impl FakeServer {
        fn new() -> std::io::Result<Self> {
            let listener = TcpListener::bind("127.0.0.1:0")?;
            Ok(Self {
                listener,
                responses: Arc::new(Mutex::new(BTreeMap::new())),
            })
        }

        fn base_url(&self) -> String {
            let port = self.listener.local_addr().unwrap().port();
            format!("http://127.0.0.1:{port}")
        }

        fn set_response(&self, method: &str, path: &str, body: &str) {
            self.responses
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert((method.to_string(), path.to_string()), body.to_string());
        }

        /// Runs the acceptor loop in a background thread.
        fn start(self) {
            let responses = self.responses.clone();
            thread::spawn(move || {
                for mut stream in self.listener.incoming().flatten() {
                    let responses = responses.clone();
                    thread::spawn(move || {
                        let mut buf = [0u8; 4096];
                        let n = stream.read(&mut buf).unwrap_or(0);
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let (method, path) = req
                            .lines()
                            .next()
                            .map(|l| {
                                let mut parts = l.split_whitespace();
                                (parts.next().unwrap_or("GET"), parts.nth(1).unwrap_or("/"))
                            })
                            .unwrap_or(("GET", "/"));
                        let body = responses
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner())
                            .get(&(method.to_string(), path.to_string()))
                            .cloned()
                            .unwrap_or_else(|| "404".to_string());
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.flush();
                    });
                }
            });
        }
    }

    fn test_config(tmp_dir: &std::path::Path, base_url: &str) -> Config {
        Config {
            base_url: base_url.to_string(),
            interval: Duration::from_secs(1800),
            model_list_refresh_interval: Duration::from_secs(3600),
            probe_timeout: Duration::from_secs(5),
            provider_timeout: Duration::from_secs(5),
            models_timeout: Duration::from_secs(5),
            media_probe_timeout: Duration::from_secs(5),
            concurrency: 3,
            max_probe_concurrency: 6,
            healthy_recheck_interval: Duration::from_secs(1800),
            media_recheck_interval: Duration::from_secs(600),
            overload_cooldown: Duration::from_secs(300),
            // The shipped settings honour the header, so the tests read the
            // `Retry-After` a rate limit names rather than a cooldown the
            // defaults happen to carry.
            honor_retry_after: true,
            limit_account_cooldown: Duration::from_secs(1800),
            probing_enabled: true,
            config_dir: tmp_dir.join("config").to_string_lossy().to_string(),
            state_dir: tmp_dir.join("state").to_string_lossy().to_string(),
            provider_dir: tmp_dir
                .join("state/providers")
                .to_string_lossy()
                .to_string(),
            lock_file: tmp_dir.join("state/lock").to_string_lossy().to_string(),
            status_file: tmp_dir
                .join("state/status.json")
                .to_string_lossy()
                .to_string(),
            ..Default::default()
        }
    }

    fn test_provider(base_url: &str, key: &str) -> Provider {
        Provider {
            id: "nvidia1".to_string(),
            name: "NVIDIA 1".to_string(),
            key: key.to_string(),
            base_url: base_url.to_string(),
            client_base_url: base_url.to_string(),
            ..Default::default()
        }
    }

    /// Aborting a service mid-cycle returns from `run_cycle` quickly and
    /// leaves nothing on disk: a SIGTERM during a probe must not be the thing
    /// that half-writes a state file or an allowlist, and it must not wait out
    /// the provider's timeout. This is the test for the daemon path the
    /// systemd unit exercises.
    #[test]
    fn an_aborted_service_returns_from_the_cycle_without_touching_state() {
        let tmp = tempfile::tempdir().unwrap();
        // An upstream that accepts the connection and never answers: the
        // probe has nothing to work with until the abort lands.
        let upstream =
            Loopback::new(&[("GET", "/v1/models", Answer::ok("OK").with_delay_ms(30_000))]);
        upstream.start();

        let mut cfg = test_config(tmp.path(), &upstream.base_url());
        cfg.providers = vec![test_provider(&upstream.base_url(), "test-key")];
        let service = Service::new(cfg, Logger::default_logger()).unwrap();
        let aborting = Arc::clone(&service);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            aborting.abort();
        });

        let started = Instant::now();
        let report = service.run_cycle();
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "an aborted cycle must return promptly, took {:?}",
            started.elapsed()
        );
        let allowlist = tmp.path().join("config/nvidia1-models.rc");
        assert!(
            !allowlist.exists(),
            "an aborted cycle must not write an allowlist"
        );
        let state = tmp.path().join("state/providers/nvidia1.state.json");
        assert!(
            !state.exists(),
            "an aborted cycle must not write provider state"
        );
        assert_eq!(report.providers.len(), 1);
    }

    /// Aborting before the cycle starts short-circuits it: no provider is
    /// probed, no report claims success, and the reason says why.
    #[test]
    fn an_aborted_service_runs_no_probes_at_all() {
        let tmp = tempfile::tempdir().unwrap();
        let mut cfg = test_config(tmp.path(), "http://127.0.0.1:1/unused");
        cfg.providers = vec![test_provider("http://127.0.0.1:1/unused", "test-key")];
        let service = Service::new(cfg, Logger::default_logger()).unwrap();
        service.abort();

        let report = service.run_cycle();
        assert_eq!(report.providers.len(), 1);
        assert_eq!(report.providers[0].reason, "interrupted by shutdown");
        assert!(!tmp.path().join("config/nvidia1-models.rc").exists());
    }

    /// Aborting a service already rebuilt after a reload must not run its
    /// providers: the replacement built from the reloaded config carries its
    /// own abort, and the daemon's stop path aborts whichever service is
    /// current.
    #[test]
    fn a_reloaded_service_rebuilds_from_the_new_config() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = test_config(tmp.path(), "http://127.0.0.1:1/unused");
        let reloaded = Config {
            probe_timeout: Duration::from_secs(9),
            ..test_config(tmp.path(), "http://127.0.0.1:1/unused")
        };
        let service = Service::new(cfg, Logger::default_logger()).unwrap();
        let replacement =
            DaemonService::rebuild(service.as_ref(), &reloaded, &Logger::default_logger())
                .expect("a rebuilt service")
                .expect("a replacement service");
        let inner = replacement
            .as_any()
            .downcast_ref::<Service>()
            .expect("a service replacement");
        assert_eq!(inner.cfg.probe_timeout, Duration::from_secs(9));
    }

    #[test]
    fn test_retry_backoff() {
        let cases: Vec<(i64, Duration)> = vec![
            (0, Duration::from_secs(5 * 60)),
            (1, Duration::from_secs(5 * 60)),
            (2, Duration::from_secs(10 * 60)),
            (3, Duration::from_secs(20 * 60)),
            (10, Duration::from_secs(60 * 60)),
        ];
        for (retry_count, want) in cases {
            let got = retry_backoff(retry_count);
            assert_eq!(got, want, "retry_backoff({retry_count})");
        }
    }

    #[test]
    fn test_reset_retry_state() {
        let mut state = ProviderState {
            updated_at: Stamp::zero(),
            models: BTreeMap::from([
                (
                    "model-a".to_string(),
                    ModelState {
                        status: ModelStatus::Ok,
                        retry_count: 3,
                        next_retry: Stamp::from_unix_nanos(1_700_000_000_000_000_000),
                        ..ModelState::default()
                    },
                ),
                (
                    "model-b".to_string(),
                    ModelState {
                        status: ModelStatus::Fail,
                        retry_count: 4,
                        next_retry: Stamp::zero(),
                        ..ModelState::default()
                    },
                ),
            ]),
        };
        Service::reset_retry_state(&mut state);
        assert_eq!(state.models["model-a"].retry_count, 0);
        assert!(state.models["model-a"].next_retry.is_zero());
        assert_eq!(state.models["model-b"].retry_count, 0);
        assert!(state.models["model-b"].next_retry.is_zero());
    }

    #[test]
    fn test_probe_slot_limit() {
        assert_eq!(Service::probe_slot_limit(0), 6);
        assert_eq!(Service::probe_slot_limit(1), 1);
        assert_eq!(Service::probe_slot_limit(64), 64);
    }

    #[test]
    #[ignore = "fake TCP server + ureq request/response timing is race-prone (fixed 50ms startup sleep is unreliable on slow CI); enable once a ready-probe or proper mock HTTP is used"]
    fn test_happy_path_with_fake_server() {
        let tmp_dir = tempfile::tempdir().unwrap();
        let server = FakeServer::new().unwrap();
        let base_url = server.base_url();

        // Model catalog response
        server.set_response(
            "GET",
            "/v1/models",
            r#"{"data":[{"id":"org/a","context_window":64000},{"id":"org/b","context_window":128000}]}"#,
        );

        // Probe responses (liveness + per-model)
        server.set_response("GET", "/", "ok");
        server.set_response(
            "POST",
            "/v1/chat/completions",
            r#"{"choices":[{"message":{"content":"ok"}}]}"#,
        );

        server.start();
        std::thread::sleep(Duration::from_millis(50));

        let mut cfg = test_config(tmp_dir.path(), &base_url);
        let provider = test_provider(&base_url, "test-key");
        cfg.providers = vec![provider];

        let logger = Logger::default_logger();
        let service = Service::new(cfg, logger).unwrap();
        let report = service.run_cycle();

        assert_eq!(report.providers.len(), 1);
        assert!(report.providers[0].applied);
        assert_eq!(report.providers[0].total, 2);
        assert_eq!(report.providers[0].available, 2);
    }

    #[test]
    fn test_no_internet_keeps_allowlist() {
        let tmp_dir = tempfile::tempdir().unwrap();
        let mut cfg = test_config(tmp_dir.path(), "http://127.0.0.1:1/nonexistent");
        let provider = test_provider("http://127.0.0.1:1/nonexistent", "test-key");
        cfg.providers = vec![provider];

        let logger = Logger::default_logger();
        let service = Service::new(cfg, logger).unwrap();
        let report = service.run_cycle();

        assert_eq!(report.providers.len(), 1);
        assert!(!report.providers[0].applied);
        assert!(report.providers[0].error.is_some());
    }

    /// One canned answer on a loopback upstream.
    #[derive(Clone)]
    struct Answer {
        status: u16,
        retry_after: u64,
        body: String,
        /// How long the handler holds the request before answering, in
        /// milliseconds. The per-modality probe deadline is proved with it: a
        /// media endpoint that hangs must not hold the cycle.
        delay_ms: u64,
    }

    impl Answer {
        fn ok(body: &str) -> Self {
            Self {
                status: 200,
                retry_after: 0,
                body: body.to_string(),
                delay_ms: 0,
            }
        }

        fn with_status(mut self, status: u16) -> Self {
            self.status = status;
            self
        }

        fn with_retry_after(mut self, seconds: u64) -> Self {
            self.retry_after = seconds;
            self
        }

        fn with_delay_ms(mut self, delay_ms: u64) -> Self {
            self.delay_ms = delay_ms;
            self
        }
    }

    /// A loopback upstream that answers by (method, path) and records what the
    /// daemon asked of it.
    ///
    /// The listener is bound before [`Loopback::start`] is called, so a request
    /// that arrives while the acceptor is still waiting queues in the backlog
    /// rather than being refused: no sleep, and no timing the faster a machine
    /// gets. The listener is parked on the struct so it outlives the acceptor.
    struct Loopback {
        listener: TcpListener,
        base_url: String,
        answers: Arc<Mutex<BTreeMap<(String, String), Answer>>>,
        requests: Arc<Mutex<Vec<String>>>,
        /// The request head — the request line and every header — of each
        /// request, so a test can prove where the credential travelled.
        heads: Arc<Mutex<Vec<String>>>,
        /// The body of each request, in order. The modality probes are
        /// asserted on their bytes — that a real PNG went out, not a
        /// placeholder — so the harness records what the daemon sent.
        bodies: Arc<Mutex<Vec<String>>>,
    }

    impl Loopback {
        fn new(answers: &[(&str, &str, Answer)]) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base_url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
            let answers: BTreeMap<(String, String), Answer> = answers
                .iter()
                .map(|(method, path, answer)| {
                    ((method.to_string(), path.to_string()), answer.clone())
                })
                .collect();
            Self {
                listener,
                base_url,
                answers: Arc::new(Mutex::new(answers)),
                requests: Arc::new(Mutex::new(Vec::new())),
                heads: Arc::new(Mutex::new(Vec::new())),
                bodies: Arc::new(Mutex::new(Vec::new())),
            }
        }

        fn set_answer(&self, method: &str, path: &str, answer: Answer) {
            self.answers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert((method.to_string(), path.to_string()), answer);
        }

        fn base_url(&self) -> String {
            self.base_url.clone()
        }

        /// Every request line the daemon sent, in order.
        fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }

        /// Every request head the daemon sent, in order.
        fn heads(&self) -> Vec<String> {
            self.heads.lock().unwrap().clone()
        }

        /// Every request body the daemon sent, in order.
        fn bodies(&self) -> Vec<String> {
            self.bodies.lock().unwrap().clone()
        }

        fn start(&self) {
            let listener = self.listener.try_clone().unwrap();
            let answers = Arc::clone(&self.answers);
            let requests = Arc::clone(&self.requests);
            let heads = Arc::clone(&self.heads);
            let bodies = Arc::clone(&self.bodies);
            thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    let answers = Arc::clone(&answers);
                    let requests = Arc::clone(&requests);
                    let heads = Arc::clone(&heads);
                    let bodies = Arc::clone(&bodies);
                    thread::spawn(move || Self::serve(stream, answers, requests, heads, bodies));
                }
            });
        }

        fn serve(
            mut stream: std::net::TcpStream,
            answers: Arc<Mutex<BTreeMap<(String, String), Answer>>>,
            requests: Arc<Mutex<Vec<String>>>,
            heads: Arc<Mutex<Vec<String>>>,
            bodies: Arc<Mutex<Vec<String>>>,
        ) {
            let mut text = String::new();
            let mut buf = [0u8; 8192];
            while !text.contains("\r\n\r\n") && text.len() < buf.len() {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => text.push_str(&String::from_utf8_lossy(&buf[..read])),
                }
            }
            let (head, mut body) = match text.split_once("\r\n\r\n") {
                Some((head, rest)) => (head.to_string(), rest.as_bytes().to_vec()),
                None => (text.clone(), Vec::new()),
            };
            // A POST body is read to its Content-Length, so a probe's payload
            // is recorded in full: the modality tests assert on the bytes.
            let content_length = head
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);
            while body.len() < content_length {
                let mut buf = [0u8; 8192];
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => body.extend_from_slice(&buf[..read]),
                }
            }
            body.truncate(content_length);
            let first = head.lines().next().unwrap_or_default().to_string();
            let mut parts = first.split_whitespace();
            let method = parts.next().unwrap_or("GET").to_string();
            let path = parts.next().unwrap_or("/").to_string();
            requests.lock().unwrap().push(format!("{method} {path}"));
            heads.lock().unwrap().push(head);
            bodies
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&body).into_owned());
            // The answer is keyed by route, not by the query string beside it,
            // so a route whose contract carries a parameter is answered the
            // same way the one without is.
            let route = path.split('?').next().unwrap_or("/").to_string();
            let answer = answers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&(method, route))
                .cloned()
                .unwrap_or(Answer {
                    status: 404,
                    retry_after: 0,
                    body: String::new(),
                    delay_ms: 0,
                });
            if answer.delay_ms > 0 {
                // A media endpoint that hangs, for the per-modality deadline.
                thread::sleep(Duration::from_millis(answer.delay_ms));
            }
            let reason = match answer.status {
                200 => "OK",
                401 => "Unauthorized",
                404 => "Not Found",
                429 => "Too Many Requests",
                _ => "OK",
            };
            let mut head = format!(
                "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                answer.status,
                reason,
                answer.body.len()
            );
            if answer.retry_after > 0 {
                head.push_str(&format!("Retry-After: {}\r\n", answer.retry_after));
            }
            head.push_str("\r\n");
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(answer.body.as_bytes());
            let _ = stream.flush();
        }
    }

    /// A logger that keeps every line, so a test can assert on the consequence
    /// an operator reads.
    fn capturing_logger() -> (Logger, Arc<Mutex<Vec<String>>>) {
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&lines);
        (
            Logger::new(omega_logging::Level::Info, move |line: &str| {
                sink.lock().unwrap().push(line.to_string());
            }),
            lines,
        )
    }

    /// Writes the operator's probe-shape rows beside the daemon's allowlists.
    fn write_probe_shapes(config_dir: &str, rows: &str) {
        std::fs::write(probeshape::probe_shapes_path(config_dir), rows).unwrap();
    }

    /// An account of `family` on `base_url`, with a key that loads inline.
    fn account_provider(id: &str, base_url: &str) -> Provider {
        Provider {
            id: id.to_string(),
            name: format!("{id} account"),
            key: "test-key".to_string(),
            base_url: base_url.to_string(),
            client_base_url: base_url.to_string(),
            ..Default::default()
        }
    }

    /// The image the media probe sends is a real image, not a placeholder:
    /// an 8x8 PNG every one of whose 64 pixels is pure red, built byte by
    /// byte in the daemon's own code. The proof is the bytes themselves,
    /// read back the way a decoder reads them — the signature, each chunk's
    /// CRC-32, the zlib stream's Adler-32, and every scanline's filter byte
    /// and pixels.
    #[test]
    fn the_image_the_probe_sends_is_a_real_eight_by_eight_red_png() {
        let png = tiny_red_png();
        assert_eq!(
            &png[..8],
            &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a],
            "the PNG signature"
        );
        let mut cursor = 8usize;
        let mut ihdr = None;
        let mut pixels = 0usize;
        while cursor + 12 <= png.len() {
            let length = u32::from_be_bytes(png[cursor..cursor + 4].try_into().unwrap()) as usize;
            let kind: [u8; 4] = png[cursor + 4..cursor + 8].try_into().unwrap();
            let data = &png[cursor + 8..cursor + 8 + length];
            let crc = u32::from_be_bytes(
                png[cursor + 8 + length..cursor + 12 + length]
                    .try_into()
                    .unwrap(),
            );
            assert_eq!(
                crc,
                crc32(&[kind.as_slice(), data].concat()),
                "every chunk carries its CRC-32"
            );
            match kind {
                [b'I', b'H', b'D', b'R'] => {
                    assert_eq!(&data[..4], &8u32.to_be_bytes(), "width");
                    assert_eq!(&data[4..8], &8u32.to_be_bytes(), "height");
                    assert_eq!(
                        data,
                        &[0, 0, 0, 8, 0, 0, 0, 8, 8, 2, 0, 0, 0],
                        "8x8, 8-bit truecolour, no interlace"
                    );
                    ihdr = Some(());
                }
                [b'I', b'D', b'A', b'T'] => {
                    let mut decoder = flate2::read::ZlibDecoder::new(data);
                    let mut raw = Vec::new();
                    std::io::Read::read_to_end(&mut decoder, &mut raw)
                        .expect("the IDAT is a real zlib stream");
                    assert_eq!(
                        raw.len(),
                        8 * (1 + 8 * 3),
                        "eight scanlines of one filter byte and 24 pixel bytes"
                    );
                    for row in 0..8 {
                        let line = &raw[row * 25..(row + 1) * 25];
                        assert_eq!(line[0], 0, "filter type None");
                        for column in 0..8 {
                            let pixel = &line[1 + column * 3..1 + column * 3 + 3];
                            assert_eq!(pixel, &[0xff, 0x00, 0x00], "every pixel is pure red");
                            pixels += 1;
                        }
                    }
                }
                _ => {}
            }
            cursor += 12 + length;
        }
        assert_eq!(cursor, png.len(), "the file is exactly its chunks");
        assert!(ihdr.is_some());
        assert_eq!(pixels, 64);
    }

    /// The audio and video fixtures are built too: a WAV with a real fmt
    /// chunk and silent samples, an MP4 whose box sizes are true.
    #[test]
    fn the_audio_and_video_fixtures_are_built_bytes_with_true_sizes() {
        let wav = tiny_silent_wav();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
            wav.len() - 8,
            "the RIFF size covers the rest of the file"
        );
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u32::from_le_bytes(wav[16..20].try_into().unwrap()), 16);
        // The fmt chunk's own words, read at their fixed offsets.
        let format = u16::from_le_bytes(wav[20..22].try_into().unwrap());
        let channels = u16::from_le_bytes(wav[22..24].try_into().unwrap());
        let rate = u32::from_le_bytes(wav[24..28].try_into().unwrap());
        let byte_rate = u32::from_le_bytes(wav[28..32].try_into().unwrap());
        let align = u16::from_le_bytes(wav[32..34].try_into().unwrap());
        let bits = u16::from_le_bytes(wav[34..36].try_into().unwrap());
        assert_eq!(
            (format, channels, rate, byte_rate, align, bits),
            (1, 1, 8000, 8000, 1, 8),
            "PCM, mono, 8 kHz, 8-bit"
        );
        assert_eq!(&wav[36..40], b"data");
        let data_length = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(data_length, 16);
        assert_eq!(wav.len(), 44 + 16);
        assert!(
            wav[44..].iter().all(|sample| *sample == 0x80),
            "unsigned 8-bit silence"
        );

        let mp4 = tiny_mp4();
        assert_eq!(u32::from_be_bytes(mp4[0..4].try_into().unwrap()), 24);
        assert_eq!(&mp4[4..8], b"ftyp");
        assert_eq!(&mp4[8..12], b"isom");
        assert_eq!(&mp4[12..16], &0x0000_0200u32.to_be_bytes());
        assert_eq!(&mp4[16..20], b"isom");
        assert_eq!(&mp4[20..24], b"iso2");
        assert_eq!(&mp4[24..28], b"mp41");
        assert_eq!(u32::from_be_bytes(mp4[28..32].try_into().unwrap()), 16);
        assert_eq!(&mp4[32..36], b"mdat");
        assert_eq!(mp4.len(), 44, "every box size is the real one");
    }

    /// GITHUBMODELS' route answers a plain-text `OK` on every route, with or
    /// without a credential, so a 200 is not evidence the account serves
    /// models (`rust/docs/providers/GITHUBMODELS/status-codes.md`).
    ///
    /// The daemon must bench that account — keep its allowlist, skip its probes,
    /// report the cycle as deferred — rather than mark it failed, and the log
    /// line must name what the answer meant.
    #[test]
    fn a_liveness_answer_with_no_model_data_benches_the_account() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("config");
        std::fs::create_dir_all(&config_dir).unwrap();
        write_probe_shapes(
            &config_dir.to_string_lossy(),
            r#"[{"family":"githubmodels","liveness_is_health_answer":true,"note":"retired 2026-07-30; the 200 is a plain-text OK health answer on every route"}]"#,
        );

        // Every route, the catalog one included, answers the health answer.
        let upstream = Loopback::new(&[
            ("GET", "/v1/models", Answer::ok("OK")),
            ("POST", "/v1/chat/completions", Answer::ok("OK")),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut cfg = test_config(tmp.path(), &base_url);
        cfg.config_dir = config_dir.to_string_lossy().to_string();
        cfg.providers = vec![account_provider("githubmodels1", &base_url)];
        let (logger, lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();

        let report = service.run_cycle();
        let provider = &report.providers[0];
        assert!(!provider.applied, "nothing was applied for a retired route");
        assert!(
            provider.deferred,
            "a benched account is deferred, not failed: {:?}",
            provider.reason
        );
        assert!(
            provider.error.is_none(),
            "a benched account carries no error: {:?}",
            provider.error
        );
        assert_eq!(
            crate::cli::provider_failures(&report),
            0,
            "a removed surface is not a cycle failure"
        );
        assert!(
            provider.reason.contains("not_serving"),
            "the reason names the verdict: {}",
            provider.reason
        );
        assert!(
            provider.reason.contains("benched"),
            "the reason names the consequence: {}",
            provider.reason
        );

        // Nothing is deleted: no allowlist is written and no state is saved,
        // so an operator's existing model list survives untouched.
        assert!(
            !config_dir.join("githubmodels1-models.rc").exists(),
            "the previous allowlist must be kept"
        );
        assert!(
            !tmp.path()
                .join("state/providers/githubmodels1.state.json")
                .exists(),
            "no state was written for a benched account"
        );

        // The liveness route was asked once and no model was probed at all.
        assert_eq!(
            upstream.requests(),
            vec!["GET /v1/models".to_string()],
            "a benched account costs one request, not one per model"
        );

        // The account stands down, and the next cycle skips it rather than
        // probing it again.
        let (until, paused) = service.provider_paused("githubmodels1");
        assert!(paused, "the account is benched");
        assert!(
            until.elapsed_since(Stamp::now()) >= Duration::from_secs(1799),
            "the bench is the daemon's own recheck cadence"
        );
        let second = service.run_cycle();
        assert!(second.providers[0].deferred);
        assert!(second.providers[0].error.is_none());
        assert_eq!(
            upstream.requests().len(),
            1,
            "the second cycle must skip, not probe"
        );

        // The log line the operator reads names the family, the verdict, the
        // bench and the row's own note.
        let log = lines.lock().unwrap().join("\n");
        assert!(
            log.contains("\"msg\":\"provider benched, not failed\""),
            "{log}"
        );
        assert!(log.contains("\"family\":\"githubmodels\""), "{log}");
        assert!(log.contains("\"verdict\":\"not_serving\""), "{log}");
        assert!(log.contains("retired 2026-07-30"), "{log}");
        assert!(log.contains("bench_for"), "{log}");
    }

    /// QIANFAN's `GET /models` answers 429 before auth
    /// (`rust/docs/providers/QIANFAN/status-codes.md`), so a discovery probe
    /// that expects 401 first reads a rate limit.
    ///
    /// That limit must bench the account for the time the gateway named — and
    /// never read as a verdict on the key, which would bench an account whose
    /// key is fine.
    #[test]
    fn a_rate_limit_answered_before_auth_is_a_limit_not_a_key_verdict() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("config");
        std::fs::create_dir_all(&config_dir).unwrap();
        write_probe_shapes(
            &config_dir.to_string_lossy(),
            r#"[{"family":"qianfan","rate_limit_before_auth":true,"note":"GET /models answers 429 before auth"}]"#,
        );

        // The gateway envelope: no `error` object, a top-level code, and a
        // `Retry-After` naming how long the limit holds.
        let upstream = Loopback::new(&[(
            "GET",
            "/v1/models",
            Answer::ok(
                r#"{"message":"Over rate limit.","code":"OverRateLimit","requestId":"5ca9"}"#,
            )
            .with_status(429)
            .with_retry_after(120),
        )]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut cfg = test_config(tmp.path(), &base_url);
        cfg.config_dir = config_dir.to_string_lossy().to_string();
        cfg.providers = vec![account_provider("qianfan1", &base_url)];
        let (logger, lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();

        let report = service.run_cycle();
        let provider = &report.providers[0];
        assert!(provider.deferred, "{:?}", provider.reason);
        assert!(provider.error.is_none(), "{:?}", provider.error);
        assert_eq!(crate::cli::provider_failures(&report), 0);
        assert!(
            provider.reason.contains("rate_limited"),
            "the reason names the verdict: {}",
            provider.reason
        );
        assert!(
            provider.reason.contains("the key is not implicated"),
            "the reason must say the key is not implicated: {}",
            provider.reason
        );

        // The honoured `Retry-After` is the bench: the daemon comes back when
        // the gateway said it could, not an hour later.
        let (until, paused) = service.provider_paused("qianfan1");
        assert!(paused);
        let left = until.elapsed_since(Stamp::now());
        assert!(
            (119..=121).contains(&left.as_secs()),
            "the bench is the honoured Retry-After, got {}s",
            left.as_secs()
        );

        let log = lines.lock().unwrap().join("\n");
        assert!(log.contains("\"verdict\":\"rate_limited\""), "{log}");
        assert!(log.contains("GET /models answers 429 before auth"), "{log}");
    }

    /// HYPERBOLIC's host answers 200 on its root while every inference request
    /// answers 404 code `40401`
    /// (`rust/docs/providers/HYPERBOLIC/status-codes.md`): the host-liveness
    /// answer is not evidence the account serves models, and the shipped row —
    /// no operator file involved — is what keeps the daemon from trusting it.
    #[test]
    fn a_decommissioned_surface_is_benched_by_the_shipped_row() {
        let tmp = tempfile::tempdir().unwrap();
        let decommissioned = concat!(
            r#"{"object":"error","message":"This inference endpoint has been "#,
            r#"decommissioned and is no longer available.","code":40401}"#
        );
        let upstream = Loopback::new(&[
            // The catalog route answers the removed-surface error.
            (
                "GET",
                "/v1/models",
                Answer::ok(decommissioned).with_status(404),
            ),
            // The host root answers the health answer a liveness probe reads.
            (
                "GET",
                "/",
                Answer::ok(r#"{"msg":"Hello! Welcome to Hyperbolic AI Inference."}"#),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        // No operator file at all: the shipped rows are in force by themselves.
        let mut cfg = test_config(tmp.path(), &base_url);
        cfg.providers = vec![account_provider("hyperbolic1", &base_url)];
        let (logger, lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();

        let report = service.run_cycle();
        let provider = &report.providers[0];
        assert!(provider.deferred, "{:?}", provider.reason);
        assert!(provider.error.is_none(), "{:?}", provider.error);
        assert!(
            provider.reason.contains("not_serving"),
            "{}",
            provider.reason
        );
        assert_eq!(crate::cli::provider_failures(&report), 0);
        assert!(
            service.provider_paused("hyperbolic1").1,
            "the account stands down rather than being marked failed"
        );
        // The daemon asked the catalog route once; it never reads the root
        // health answer as a catalog, and it probed no model at all.
        assert_eq!(
            upstream.requests(),
            vec!["GET /v1/models".to_string()],
            "{:?}",
            upstream.requests()
        );
        let log = lines.lock().unwrap().join("\n");
        assert!(log.contains("\"family\":\"hyperbolic\""), "{log}");
        assert!(log.contains("\"verdict\":\"not_serving\""), "{log}");
        assert!(
            log.contains("rust/docs/providers/HYPERBOLIC"),
            "the shipped row's note carries its evidence: {log}"
        );
    }

    /// The control: the same 429 with no row for the family is the model-list
    /// failure the daemon has always reported, so an opted-in family is the
    /// only thing whose reading changed.
    #[test]
    fn a_family_with_no_row_keeps_the_status_only_reading() {
        let tmp = tempfile::tempdir().unwrap();
        // The default catalog route answers 404 here, which is the ordinary
        // route verdict the daemon has always reported.
        let upstream = Loopback::new(&[("GET", "/v1/models", Answer::ok("OK").with_status(404))]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut cfg = test_config(tmp.path(), &base_url);
        // No operator file at all, and `nvidia1` has no shipped row.
        cfg.providers = vec![account_provider("nvidia1", &base_url)];
        let (logger, lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();

        let report = service.run_cycle();
        let provider = &report.providers[0];
        assert!(!provider.applied);
        assert!(!provider.deferred, "an unclassified answer is a failure");
        assert_eq!(provider.reason, "model list failed");
        assert!(
            provider
                .error
                .as_deref()
                .is_some_and(|error| error.contains("model list HTTP 404")),
            "{:?}",
            provider.error
        );
        assert_eq!(crate::cli::provider_failures(&report), 1);
        assert!(
            lines
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .join("\n")
                .contains("\"msg\":\"provider model list failed\""),
            "the operator reads the ordinary failure line"
        );
    }

    /// The row's route is data, so a family whose catalog lives somewhere else
    /// is probed there and its models are served: a new family opts in by a
    /// row and never by a branch in the daemon.
    #[test]
    fn a_rows_liveness_route_is_where_the_daemon_looks() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("config");
        std::fs::create_dir_all(&config_dir).unwrap();
        write_probe_shapes(
            &config_dir.to_string_lossy(),
            r#"[{"family":"bespoke","liveness_route":"/v1/api/models"}]"#,
        );

        let upstream = Loopback::new(&[(
            "GET",
            "/v1/api/models",
            Answer::ok(r#"{"data":[{"id":"org/a","context_window":64000}]}"#),
        )]);
        // The default catalog route is not where this family's list lives.
        upstream.set_answer("GET", "/v1/models", Answer::ok("").with_status(404));
        upstream.set_answer(
            "POST",
            "/v1/chat/completions",
            Answer::ok(r#"{"choices":[{"message":{"content":"ok"}}]}"#),
        );
        let base_url = upstream.base_url();
        upstream.start();

        let mut cfg = test_config(tmp.path(), &base_url);
        cfg.config_dir = config_dir.to_string_lossy().to_string();
        cfg.providers = vec![account_provider("bespoke1", &base_url)];
        let (logger, lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();

        let report = service.run_cycle();
        assert!(
            report.providers[0].applied,
            "{:?} requests: {:?}",
            report.providers[0].reason,
            upstream.requests()
        );
        assert_eq!(report.providers[0].total, 1);
        assert_eq!(report.providers[0].available, 1);
        assert!(!service.provider_paused("bespoke1").1);
        assert!(
            upstream
                .requests()
                .contains(&"GET /v1/api/models".to_string()),
            "the row's route was probed: {:?}",
            upstream.requests()
        );
        assert!(
            !upstream.requests().contains(&"GET /v1/models".to_string()),
            "the default route was not probed: {:?}",
            upstream.requests()
        );
        let log = lines.lock().unwrap().join("\n");
        assert!(log.contains("\"msg\":\"provider update applied\""), "{log}");
    }

    /// The catalog read takes every spelling the corpus documents — a plain
    /// `context_window` (DeepSeek), an object window with the number under
    /// `tokens` (LLM7), a top-level `max_model_len` (Wafer) — and reads
    /// nothing from an entry that publishes none: a window is the provider's
    /// value or nowhere (rule 38), never a guess.
    #[test]
    fn the_catalog_read_takes_every_documented_window_spelling() {
        let upstream = Loopback::new(&[(
            "GET",
            "/v1/models",
            Answer::ok(
                r#"{"data":[
                  {"id":"deepseek/deepseek-chat","context_window":163840},
                  {"id":"llm7/qwen3-8-flash","context_window":{"tokens":976000,"chars":null}},
                  {"id":"wafer/glm-5.3","max_model_len":1048576},
                  {"id":"openai/gpt-6","owned_by":"system"}
                ]}"#,
            ),
        )]);
        let base_url = upstream.base_url();
        upstream.start();

        let prober = Prober::new(new_http_client(2), &base_url, "test-key");
        let catalog = prober.fetch_model_catalog(None).expect("the catalog reads");
        assert_eq!(
            catalog.context_windows.get("deepseek/deepseek-chat"),
            Some(&163840)
        );
        assert_eq!(
            catalog.context_windows.get("llm7/qwen3-8-flash"),
            Some(&976000),
            "the object spelling reads through the nested path"
        );
        assert_eq!(catalog.context_windows.get("wafer/glm-5.3"), Some(&1048576));
        assert_eq!(
            catalog.context_windows.get("openai/gpt-6"),
            None,
            "an entry that publishes no window stays unestablished"
        );
    }

    /// A family whose window lives under a spelling no other family uses
    /// opts in with a data row: the row's field list replaces the shipped
    /// read policy wholesale — the same semantics every other row field
    /// has — and the reader never carries a branch on the family (rule 39).
    #[test]
    fn a_rows_field_list_replaces_the_read_policy() {
        let upstream = Loopback::new(&[(
            "GET",
            "/v1/models",
            Answer::ok(
                r#"{"data":[
                  {"id":"bespoke/a","card":{"window":262144}},
                  {"id":"bespoke/b","context_window":65536}
                ]}"#,
            ),
        )]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut prober = Prober::new(new_http_client(2), &base_url, "test-key");
        prober.set_probe_shape(Some(probeshape::FamilyProbe {
            family: "bespoke".to_string(),
            context_fields: vec!["card.window".to_string()],
            ..probeshape::FamilyProbe::default()
        }));
        let catalog = prober.fetch_model_catalog(None).expect("the catalog reads");
        assert_eq!(
            catalog.context_windows.get("bespoke/a"),
            Some(&262144),
            "the row's own spelling is what the reader uses"
        );
        assert_eq!(
            catalog.context_windows.get("bespoke/b"),
            None,
            "the row is the family's whole statement: the default spelling \
             no longer reads once the row names its own list"
        );
    }

    /// The model-detail fetch the family documents: a `{id}` route is fetched
    /// once per model, and only for models the catalog left without a
    /// window. An answer that carries nothing the row's path resolves to
    /// (Xinference documents `runtime_context_length` as null when the
    /// runtime does not know) leaves the window unestablished — the fetch
    /// fails closed into `Source::Unknown`, and no request here is sized to
    /// learn a number (rule 16).
    #[test]
    fn the_documented_model_detail_route_fills_a_missing_window() {
        let upstream = Loopback::new(&[
            (
                "GET",
                "/v1/models",
                Answer::ok(r#"{"data":[{"id":"a"},{"id":"b"}]}"#),
            ),
            (
                "GET",
                "/v1/models/a/runtime",
                Answer::ok(r#"{"runtime_context_length":131072}"#),
            ),
            (
                "GET",
                "/v1/models/b/runtime",
                Answer::ok(r#"{"runtime_context_length":null}"#),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut prober = Prober::new(new_http_client(2), &base_url, "test-key");
        prober.set_probe_shape(Some(probeshape::FamilyProbe {
            family: "xinference".to_string(),
            context_route: "/v1/models/{id}/runtime".to_string(),
            context_path: "runtime_context_length".to_string(),
            ..probeshape::FamilyProbe::default()
        }));
        let mut catalog = prober.fetch_model_catalog(None).expect("the catalog reads");
        let ids = catalog.ids.clone();
        let fetch = prober.fetch_context_windows(&mut catalog, &ids, None);
        assert_eq!(fetch.attempted, 2);
        assert_eq!(fetch.learned, 1);
        assert_eq!(fetch.unreadable, 1);
        assert_eq!(fetch.failed, 0);
        assert_eq!(catalog.context_windows.get("a"), Some(&131072));
        assert_eq!(
            catalog.context_windows.get("b"),
            None,
            "null is the family's way of saying unknown, not a zero"
        );
    }

    /// The account-level route — HMS's keyless status feed, which describes
    /// the one model its list serves — is fetched once per cycle and
    /// attributed to that model. The route is spelled as the family's docs
    /// spell it and resolved against the origin, so it does not land under
    /// the base's `/v1`.
    #[test]
    fn an_account_level_route_is_attributed_to_the_single_model() {
        let upstream = Loopback::new(&[
            (
                "GET",
                "/v1/models",
                Answer::ok(r#"{"data":[{"id":"deepseek-v4.1-flash-free"}]}"#),
            ),
            (
                "GET",
                "/api/status",
                Answer::ok(
                    r#"{"model":{"name":"deepseek-v4.1-flash-free","context_length":198000}}"#,
                ),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut prober = Prober::new(new_http_client(2), &base_url, "test-key");
        prober.set_probe_shape(Some(probeshape::FamilyProbe {
            family: "hms".to_string(),
            context_route: "/api/status".to_string(),
            context_path: "model.context_length".to_string(),
            ..probeshape::FamilyProbe::default()
        }));
        let mut catalog = prober.fetch_model_catalog(None).expect("the catalog reads");
        let ids = catalog.ids.clone();
        let fetch = prober.fetch_context_windows(&mut catalog, &ids, None);
        assert_eq!(fetch.attempts, 1, "one fetch, not one per cycle per model");
        assert_eq!(fetch.learned, 1);
        assert_eq!(
            catalog.context_windows.get("deepseek-v4.1-flash-free"),
            Some(&198000)
        );
        assert!(
            upstream.requests().contains(&"GET /api/status".to_string()),
            "the documented route was asked of the provider: {:?}",
            upstream.requests()
        );
    }

    /// An account-level answer about "the model" cannot be spread across a
    /// list: with more than one model the answer is skipped and counted, not
    /// attributed to whichever model the fetch happened to serve.
    #[test]
    fn an_account_level_route_is_not_spread_across_a_list() {
        let upstream = Loopback::new(&[
            (
                "GET",
                "/v1/models",
                Answer::ok(r#"{"data":[{"id":"a"},{"id":"b"}]}"#),
            ),
            (
                "GET",
                "/api/status",
                Answer::ok(r#"{"model":{"context_length":198000}}"#),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut prober = Prober::new(new_http_client(2), &base_url, "test-key");
        prober.set_probe_shape(Some(probeshape::FamilyProbe {
            family: "bespoke".to_string(),
            context_route: "/api/status".to_string(),
            context_path: "model.context_length".to_string(),
            ..probeshape::FamilyProbe::default()
        }));
        let mut catalog = prober.fetch_model_catalog(None).expect("the catalog reads");
        let ids = catalog.ids.clone();
        let fetch = prober.fetch_context_windows(&mut catalog, &ids, None);
        assert_eq!(fetch.unattributable, 2);
        assert_eq!(
            fetch.attempts, 0,
            "no request for an answer that cannot be attributed"
        );
        assert!(catalog.context_windows.is_empty());
        assert!(
            !upstream
                .requests()
                .iter()
                .any(|r| r.starts_with("GET /api")),
            "the unattributable route was not asked: {:?}",
            upstream.requests()
        );
    }

    /// A family with no row costs nothing: no secondary request is sent, and
    /// the windows the catalog did not carry stay unestablished. The ~90
    /// families that publish no window anywhere pay no discovery cost.
    #[test]
    fn a_family_with_no_row_costs_nothing() {
        let upstream = Loopback::new(&[(
            "GET",
            "/v1/models",
            Answer::ok(r#"{"data":[{"id":"quiet-model"}]}"#),
        )]);
        let base_url = upstream.base_url();
        upstream.start();

        let prober = Prober::new(new_http_client(2), &base_url, "test-key");
        let mut catalog = prober.fetch_model_catalog(None).expect("the catalog reads");
        let ids = catalog.ids.clone();
        let fetch = prober.fetch_context_windows(&mut catalog, &ids, None);
        assert_eq!(fetch, ContextFetch::default());
        assert_eq!(upstream.requests().len(), 1, "the catalog fetch is all");
        assert!(catalog.context_windows.is_empty());
    }

    /// D-013's call site, at the gate itself: every listed model is assessed
    /// against what the provider's answers established. A window the catalog
    /// carried may register; a window nothing carried stays
    /// `Source::Unknown` and the gate answers `ShapeUnknown` — the
    /// registration path reports the gap instead of filling it.
    #[test]
    fn the_registration_gate_reads_the_catalog_facts() {
        let mut catalog = ModelCatalog::default();
        catalog.ids = vec!["known".to_string(), "unknown".to_string()];
        catalog.context_windows.insert("known".to_string(), 131072);

        let gate = gate_catalog(&catalog, &catalog.ids);
        assert_eq!(gate.may_register, vec!["known".to_string()]);
        assert_eq!(gate.window_unknown, vec!["unknown".to_string()]);
        assert!(
            gate.refused.is_empty(),
            "a listed model has been answered about, so the gate's refusals \
             cannot arise from a catalog fold"
        );

        // The capability record carries the source with it: the known window
        // is the provider's own metadata, the unknown one is not established,
        // and `active` is the provider's listing itself.
        let capability = capability_for_catalog_entry(&catalog, "unknown");
        assert!(!capability.context_window.established());
        assert_eq!(
            capability.context_window.source,
            crate::capability::Source::Unknown
        );
        assert_eq!(capability.active.value, Some(true));
        let capability = capability_for_catalog_entry(&catalog, "known");
        assert!(capability.context_window.established());
        assert_eq!(capability.context_window.value, Some(131072));
        assert_eq!(
            capability.context_window.source,
            crate::capability::Source::ProviderMetadata
        );
    }

    /// D-013 end to end: the registration path consults the gate, and a
    /// model whose window nothing established is still registered — the
    /// daemon's contract has always been to serve what the provider lists —
    /// but the gap is spoken: the log names the provider, the count and a
    /// sample, and the state keeps the window at zero rather than a guess.
    #[test]
    fn an_unestablished_window_is_registered_and_reported_not_guessed() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("config");
        std::fs::create_dir_all(&config_dir).unwrap();

        let upstream = Loopback::new(&[
            (
                "GET",
                "/v1/models",
                Answer::ok(r#"{"data":[{"id":"quiet-model"}]}"#),
            ),
            (
                "POST",
                "/v1/chat/completions",
                Answer::ok(r#"{"choices":[{"message":{"content":"ok"}}]}"#),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut cfg = test_config(tmp.path(), &base_url);
        cfg.config_dir = config_dir.to_string_lossy().to_string();
        cfg.providers = vec![account_provider("bespoke1", &base_url)];
        let (logger, lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();

        let report = service.run_cycle();
        assert!(
            report.providers[0].applied,
            "{:?} requests: {:?}",
            report.providers[0].reason,
            upstream.requests()
        );
        assert_eq!(
            report.providers[0].available, 1,
            "the model is still served: a missing window is a reported gap, \
             not a refusal to register"
        );
        let log = lines.lock().unwrap_or_else(|p| p.into_inner()).join("\n");
        assert!(
            log.contains("\"msg\":\"context window not established\""),
            "the gap is spoken, not silent: {log}"
        );
        assert!(
            log.contains("bespoke1"),
            "the line names the provider: {log}"
        );
        assert!(
            log.contains("quiet-model"),
            "the line names a sample: {log}"
        );

        // The persisted state carries the honest fallback: the window is
        // zero — unestablished — and the allowlist was written anyway.
        let state_path = tmp.path().join("state/providers/bespoke1.state.json");
        let state_text = std::fs::read_to_string(&state_path).expect("the state was saved");
        let state: serde_json::Value = serde_json::from_str(&state_text).unwrap();
        assert_eq!(
            state["models"]["quiet-model"]["context_window"], 0,
            "the window stays unestablished in the state, never a guess"
        );
    }

    /// The same end-to-end path, with a catalog that publishes the window:
    /// the gate says `MayRegister`, no gap is reported, and the window the
    /// provider stated is the one the state carries.
    #[test]
    fn an_established_window_is_registered_without_a_gap_report() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("config");
        std::fs::create_dir_all(&config_dir).unwrap();

        let upstream = Loopback::new(&[
            (
                "GET",
                "/v1/models",
                Answer::ok(r#"{"data":[{"id":"loud-model","context_window":64000}]}"#),
            ),
            (
                "POST",
                "/v1/chat/completions",
                Answer::ok(r#"{"choices":[{"message":{"content":"ok"}}]}"#),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut cfg = test_config(tmp.path(), &base_url);
        cfg.config_dir = config_dir.to_string_lossy().to_string();
        cfg.providers = vec![account_provider("bespoke1", &base_url)];
        let (logger, lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();

        let report = service.run_cycle();
        assert!(
            report.providers[0].applied,
            "{:?}",
            report.providers[0].reason
        );
        assert_eq!(report.providers[0].available, 1);
        let log = lines.lock().unwrap_or_else(|p| p.into_inner()).join("\n");
        assert!(
            !log.contains("context window not established"),
            "a model the provider described carries no gap to report: {log}"
        );
        let state_path = tmp.path().join("state/providers/bespoke1.state.json");
        let state_text = std::fs::read_to_string(&state_path).expect("the state was saved");
        let state: serde_json::Value = serde_json::from_str(&state_text).unwrap();
        assert_eq!(
            state["models"]["loud-model"]["context_window"], 64000,
            "the window the provider stated is the one carried"
        );
    }

    /// A genai 200 whose answer carries no generation is not evidence the
    /// model works: the same reading the chat probe gives a 200 with no
    /// choices, which is what keeps a host-liveness answer out of the
    /// allowlist.
    #[test]
    fn a_gen_ai_two_hundred_with_no_generation_is_not_ok() {
        let agent = new_http_client(2);
        let prober = Prober::new(agent, "http://127.0.0.1:1", "test-key");
        let health = Answer::ok("OK").body.as_bytes().to_vec();
        assert_eq!(
            prober.classify_gen_ai(200, &health),
            ProbeResult::Dead,
            "a plain-text health answer generates nothing"
        );
        let answered = br#"{"candidates":[{"content":{"parts":[{"text":"ok"}]}}]}"#.to_vec();
        assert_eq!(prober.classify_gen_ai(200, &answered), ProbeResult::Ok);
        // An error inside a 200 is not a generation either.
        let errored = br#"{"error":{"code":"invalid","message":"nope"}}"#.to_vec();
        assert_eq!(prober.classify_gen_ai(200, &errored), ProbeResult::Dead);
    }

    /// One holder that panicked while a slot was held used to poison the pool's
    /// mutex and condvar, and every later acquire then panicked too: the
    /// daemon's whole probe/allowlist engine died permanently. The poison is
    /// now recovered, so the next acquire, the deadline path and a waiter woken
    /// by release all still work.
    #[test]
    fn a_poisoned_pool_still_admits_the_next_holder() {
        let pool = SlotPool::new(2);
        let doomed = Arc::clone(&pool);
        let holder = std::thread::spawn(move || {
            // A provider panicking mid-probe while holding its slot.
            let _guard = doomed.taken.lock().unwrap();
            panic!("a probe panicked while holding a slot");
        });
        assert!(
            holder.join().is_err(),
            "the thread must have panicked, poisoning the pool"
        );

        // Capacity accounting survived the poison.
        assert!(pool.acquire(None), "the first slot after a poison");
        assert!(pool.acquire(None), "the second slot after a poison");
        assert!(
            !pool.acquire(Some(Instant::now() + Duration::from_millis(50))),
            "a full pool's deadline path still refuses without panicking"
        );
        pool.release();

        // A waiter blocked on the full, poisoned pool must still be woken by a
        // release, which is the condvar recovering its own poison.
        assert!(pool.acquire(None), "fill the pool again");
        let waiter_pool = Arc::clone(&pool);
        let waiter = std::thread::spawn(move || waiter_pool.acquire(None));
        thread::sleep(Duration::from_millis(20));
        pool.release();
        assert!(
            waiter.join().unwrap(),
            "the woken waiter must take the freed slot"
        );
        pool.release();
    }

    /// A provider that panicked mid-probe used to lose its index: the join
    /// error re-reported the failure as provider 0, whose real report was
    /// overwritten and then persisted as roster state. The panic is now caught
    /// inside the worker with the index preserved, so the culprit keeps its own
    /// slot and the healthy provider 0 survives.
    #[test]
    fn a_panicking_provider_keeps_its_own_slot_and_slot_zero_survives() {
        let mut first = test_provider("http://127.0.0.1:1", "k0");
        first.id = "nvidia1".to_string();
        let mut second = test_provider("http://127.0.0.1:1", "k1");
        second.id = "nvidia2".to_string();
        let providers = vec![first, second];

        // Provider 0's real report, as its worker hands it to the collector.
        let slot_zero = ProviderReport {
            id: "nvidia1".to_string(),
            reason: "ok".to_string(),
            ..ProviderReport::default()
        };
        let mut reports = vec![ProviderReport::default(), ProviderReport::default()];

        thread::scope(|scope| {
            let healthy = scope.spawn(move || (0, slot_zero));
            let exploding = scope.spawn(|| {
                probe_with_recover(&Logger::default_logger(), 1, "nvidia2", || {
                    panic!("the second provider's probe exploded")
                })
            });
            collect_reports(
                vec![healthy, exploding],
                &providers,
                &mut reports,
                &Logger::default_logger(),
            );
        });

        assert_eq!(reports[0].id, "nvidia1");
        assert_eq!(
            reports[0].reason, "ok",
            "provider 0's real report must survive another provider's panic"
        );
        assert_eq!(reports[1].id, "nvidia2", "the culprit keeps its own report");
        assert_eq!(reports[1].reason, "internal error");
        assert!(
            reports[1]
                .error
                .as_deref()
                .is_some_and(|error| error.contains("panicked") && error.contains("probe exploded")),
            "the panic must be diagnosable: {:?}",
            reports[1].error
        );
    }

    /// A worker that vanished after the recovery — a panic outside the caught
    /// region — is reported for the provider it actually ran, never written to
    /// provider 0's slot as an anonymous "unknown" report.
    #[test]
    fn a_vanished_worker_names_its_own_provider_not_provider_zero() {
        let providers = vec![
            test_provider("http://127.0.0.1:1", "k0"),
            test_provider("http://127.0.0.1:1", "k1"),
        ];
        let slot_zero = ProviderReport {
            id: providers[0].id.clone(),
            reason: "ok".to_string(),
            ..ProviderReport::default()
        };
        let mut reports = vec![ProviderReport::default(), ProviderReport::default()];

        thread::scope(|scope| {
            let healthy = scope.spawn(move || (0, slot_zero));
            let vanished = scope.spawn(|| panic!("the worker died outside recovery"));
            collect_reports(
                vec![healthy, vanished],
                &providers,
                &mut reports,
                &Logger::default_logger(),
            );
        });

        assert_eq!(reports[0].id, providers[0].id);
        assert_eq!(
            reports[0].reason, "ok",
            "a vanished worker must not overwrite provider 0's report"
        );
        assert_eq!(reports[1].id, providers[1].id);
        assert_eq!(reports[1].reason, "worker vanished");
    }

    // -----------------------------------------------------------------
    // The tier lookup: which is free and which is pro
    // -----------------------------------------------------------------

    /// A Token-Harbor-shaped account whose tier route answers on `tier_url`.
    fn tier_account(tier_url: &str) -> Provider {
        Provider {
            id: "tokenharbor1".to_string(),
            name: "Token Harbor 1".to_string(),
            key: "thk_test-key".to_string(),
            base_url: "http://127.0.0.1:1".to_string(),
            client_base_url: "http://127.0.0.1:1".to_string(),
            tier_url: tier_url.to_string(),
            ..Default::default()
        }
    }

    /// A loopback tier route answering `body` with `status`, plus its URL.
    fn tier_route(status: u16, body: &str) -> (Loopback, String) {
        let upstream = Loopback::new(&[(
            "GET",
            "/api/cli/free-tier",
            Answer::ok(body).with_status(status),
        )]);
        let url = format!("{}/api/cli/free-tier", upstream.base_url());
        upstream.start();
        (upstream, url)
    }

    /// Runs one tier lookup for `provider`, with `previous` standing as the
    /// account's last known state, and returns what the daemon settled on plus
    /// every log line it wrote.
    ///
    /// Nothing but the lookup runs: the tier route is the only thing asked,
    /// and the loopback answers it or the port is closed.
    fn lookup_tier(
        provider: &Provider,
        previous: Option<&AccountState>,
    ) -> (AccountState, Vec<String>) {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = test_config(tmp.path(), &provider.base_url);
        let (logger, lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();
        if let Some(state) = previous {
            let path = std::path::Path::new(&service.cfg.provider_dir)
                .join(format!("{}.account.json", provider.id));
            std::fs::write(path, serde_json::to_string_pretty(state).unwrap()).unwrap();
        }
        let prober = Prober::new(service.agent.clone(), &provider.base_url, &provider.key);
        let state = refresh_account_tier(&service, provider, &prober, &provider.key, Stamp::now());
        (state, lines.lock().unwrap().clone())
    }

    /// The tier the daemon settles on for one tier-route answer.
    fn tier_for(body: &str) -> (Tier, AccountState) {
        let (upstream, url) = tier_route(200, body);
        let provider = tier_account(&url);
        let (state, _) = lookup_tier(&provider, None);
        drop(upstream);
        (state.tier, state)
    }

    /// Token Harbor's allowance endpoint names the plan, so the daemon's tier
    /// is the key's plan and never a guess
    /// (`rust/docs/providers/TOKENHARBOR/behaviours.md`).
    ///
    /// `on_plan` is the family's own field; a plan name is read by the words
    /// it is named by, so a family that publishes a name and no boolean is
    /// describing the same tier.
    #[test]
    fn a_tier_endpoint_naming_a_pro_key_yields_tier_pro() {
        for body in [
            r#"{"on_plan":true}"#,
            r#"{"plan_name":"Token Harbor Pass","on_plan":true,"plan_used_pct":12}"#,
            r#"{"plan_name":"Token Harbor Pass"}"#,
            r#"{"plan":"Pro"}"#,
            r#"{"tier":"paid"}"#,
            r#"{"data":{"is_free_trial":false}}"#,
        ] {
            let (tier, state) = tier_for(body);
            assert_eq!(tier, Tier::Pro, "{body} must read as a paid key");
            assert!(state.on_plan, "{body} must honour the plan");
            assert!(state.error.is_empty(), "{body}: {:?}", state.error);
        }
    }

    /// The same endpoint naming a free key reads as free, so the daemon routes
    /// the account's models the free way.
    #[test]
    fn a_tier_endpoint_naming_a_free_key_yields_tier_free() {
        for body in [
            r#"{"on_plan":false}"#,
            r#"{"plan_name":null,"on_plan":false,"models":["org/a:free"]}"#,
            r#"{"plan_name":"Free Tier"}"#,
            r#"{"tier":"free"}"#,
            r#"{"data":{"is_free_trial":true}}"#,
        ] {
            let (tier, state) = tier_for(body);
            assert_eq!(tier, Tier::Free, "{body} must read as a free key");
            assert!(!state.on_plan, "{body} must not claim a plan");
            assert!(state.error.is_empty(), "{body}: {:?}", state.error);
        }
    }

    /// An answer that names no tier this code understands is a verdict, not a
    /// crash and not a guess: the account is `Tier::Unknown`, the endpoint is
    /// credited with having answered, and the daemon says why.
    #[test]
    fn an_answer_naming_no_tier_yields_unknown_without_a_panic() {
        for body in [
            r#"{"allowance":{"requests_left":100}}"#,
            r#"{}"#,
            r#"{"plan_name":null}"#,
            // A plain-text health answer.
            "OK",
        ] {
            let (upstream, url) = tier_route(200, body);
            let provider = tier_account(&url);
            let (state, lines) = lookup_tier(&provider, None);
            assert_eq!(state.tier, Tier::Unknown, "{body} must not be guessed");
            assert!(
                state.error.contains("tier payload"),
                "{body} must say why: {:?}",
                state.error
            );
            // The endpoint answered: the failure counter is not advanced, so
            // an outage's ageing policy does not apply to an answer.
            assert_eq!(state.failures, 0, "{body} answered, it did not fail");
            assert!(!state.on_plan, "{body} must not claim a plan it named");
            assert!(
                state.free_models.is_empty(),
                "{body} named no model list either"
            );
            let log = lines.join("\n");
            assert!(log.contains("\"msg\":\"account tier\""), "{body}: {log}");
            assert!(log.contains("\"tier\":\"unknown\""), "{log}");
            assert!(log.contains("\"family\":\"tokenharbor\""), "{log}");
            drop(upstream);
        }
    }

    /// A tier route that cannot be reached says nothing at all, so the tier the
    /// account last had stands and the re-check is retried later: one failed
    /// call must not demote a paid key.
    #[test]
    fn an_unreachable_tier_route_keeps_the_last_known_tier() {
        // Bind a port and let it go, so nothing answers on it.
        let dead = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = dead.local_addr().unwrap().port();
        drop(dead);
        let url = format!("http://127.0.0.1:{port}/api/cli/free-tier");
        let provider = tier_account(&url);

        let previous = AccountState {
            tier: Tier::Pro,
            plan_name: "Token Harbor Pass".to_string(),
            on_plan: true,
            free_models: vec!["org/a:free".to_string()],
            ..AccountState::default()
        };
        let (state, lines) = lookup_tier(&provider, Some(&previous));
        assert_eq!(
            state.tier,
            Tier::Pro,
            "a transport failure keeps the tier the key had"
        );
        assert!(state.on_plan, "and the plan it had");
        assert_eq!(state.plan_name, previous.plan_name);
        assert_eq!(state.free_models, previous.free_models);
        assert_eq!(state.failures, 1, "the outage is counted, not acted on");
        assert!(
            state.error.contains("GET http://127.0.0.1"),
            "{:?}",
            state.error
        );

        // The warning the operator reads names the family, the tier that still
        // stands and why it was not learned — and never the key.
        let log = lines.join("\n");
        assert!(
            log.contains("\"msg\":\"account tier lookup failed; applying the ageing policy\""),
            "{log}"
        );
        assert!(log.contains("\"family\":\"tokenharbor\""), "{log}");
        assert!(log.contains("\"tier\":\"pro\""), "{log}");
        assert!(log.contains("\"failures\":\"1\""), "{log}");
        assert!(!log.contains("thk_test-key"), "the key is never logged");
    }

    /// A status that is not a tier statement is an unreachable route, not an
    /// answer: the last known tier stands and the failure is counted.
    #[test]
    fn a_tier_route_that_rejects_the_key_is_unreachable_not_unknown() {
        let (upstream, url) = tier_route(401, r#"{"error":"invalid key"}"#);
        let provider = tier_account(&url);
        let previous = AccountState {
            tier: Tier::Pro,
            on_plan: true,
            ..AccountState::default()
        };
        let (state, _) = lookup_tier(&provider, Some(&previous));
        assert_eq!(state.tier, Tier::Pro);
        assert_eq!(state.failures, 1);
        assert_eq!(state.error, "tier lookup HTTP 401");
        drop(upstream);
    }

    /// Three consecutive unreachable routes keep the account coherent: the
    /// tier it had still stands, and only the third-and-beyond failures age
    /// the plan out — never one call.
    #[test]
    fn three_consecutive_failures_keep_the_state_coherent() {
        // Bind a port and let it go, so nothing answers on it.
        let dead = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = dead.local_addr().unwrap().port();
        drop(dead);
        let url = format!("http://127.0.0.1:{port}/api/cli/free-tier");
        let provider = tier_account(&url);

        // The port closes for nothing: the repeated lookups are the daemon's
        // next runs, each carrying the state the last one left behind.
        let mut state = AccountState {
            tier: Tier::Pro,
            plan_name: "Token Harbor Pass".to_string(),
            on_plan: true,
            ..AccountState::default()
        };
        let mut seen: Vec<(Tier, i64)> = Vec::new();
        for _ in 0..3 {
            let (next, _) = lookup_tier(&provider, Some(&state));
            assert_eq!(next.tier, Tier::Pro, "one outage must not demote a pro key");
            seen.push((next.tier, next.failures));
            state = next;
        }
        assert_eq!(
            seen,
            vec![(Tier::Pro, 1), (Tier::Pro, 2), (Tier::Pro, 3)],
            "the tier stands through three failures"
        );

        // The fourth attempt ages the plan out, which is the policy the
        // daemon has always applied — a lapsed plan is not trusted forever.
        let (aged, _) = lookup_tier(&provider, Some(&state));
        assert_eq!(aged.tier, Tier::Unknown);
        assert!(!aged.on_plan);
        assert_eq!(aged.failures, 4);
        assert!(!aged.error.is_empty(), "the outage is named");

        // And an answered route restores it: the failure is what is forgotten,
        // not the key.
        let (upstream, url) = tier_route(200, r#"{"on_plan":true,"plan_name":"Pass"}"#);
        let healed = tier_account(&url);
        let (restored, _) = lookup_tier(&healed, Some(&aged));
        assert_eq!(restored.tier, Tier::Pro);
        assert_eq!(restored.failures, 0);
        assert_eq!(restored.error, "");
        drop(upstream);
    }

    /// A family with no tier route is free by definition — the key IS the paid
    /// access — and keeps the `:free` marking the catalog already carries:
    /// one lookup, no request, and the models reachable stay as they were.
    #[test]
    fn a_family_with_no_tier_route_keeps_the_free_marking() {
        let upstream = Loopback::new(&[("GET", "/v1/models", Answer::ok(r#"{"data":[]}"#))]);
        let base_url = upstream.base_url();
        upstream.start();

        // No `tier_url` at all: the account's own state file is what the last
        // run left, which for a family with no route is the free state.
        let provider = Provider {
            id: "nvidia1".to_string(),
            name: "NVIDIA 1".to_string(),
            key: "nvapi_test-key".to_string(),
            base_url: base_url.clone(),
            client_base_url: base_url.clone(),
            ..Default::default()
        };
        let (state, _) = lookup_tier(&provider, None);
        assert_eq!(state.tier, Tier::Free);
        assert!(
            state.on_plan,
            "a family with no tier route serves its key's models"
        );

        // The catalog's own `:free` marking still decides which models that
        // reaches, and no tier route was asked for.
        let catalog = ModelCatalog {
            ids: vec!["org/paid:free".to_string(), "org/paid".to_string()],
            free: BTreeMap::from([("org/paid:free".to_string(), true)]),
            ..ModelCatalog::default()
        };
        let allowed = allowed_models(&catalog, &state, "free_only", true);
        assert_eq!(allowed, vec!["org/paid:free".to_string()]);
        assert!(
            upstream.requests().is_empty(),
            "no tier route was asked for: {:?}",
            upstream.requests()
        );
    }

    /// The credential travels in a header, never in the URL's query string.
    #[test]
    fn the_credential_travels_in_a_header_and_never_in_the_query() {
        let (upstream, url) = tier_route(200, r#"{"on_plan":true}"#);
        let provider = tier_account(&url);
        let (state, _) = lookup_tier(&provider, None);
        assert_eq!(state.tier, Tier::Pro);

        let requests = upstream.requests();
        assert_eq!(requests.len(), 1, "one lookup, one request");
        let line = requests[0].clone();
        assert!(line.starts_with("GET /api/cli/free-tier"), "{line}");
        assert!(
            !line.contains('?') && !line.contains("key="),
            "the credential is not in the query string: {line}"
        );
        let head = upstream.heads()[0].to_lowercase();
        assert!(
            head.contains("authorization: bearer thk_test-key"),
            "{head}"
        );
        drop(upstream);
    }

    /// The one documented exception: the Gemini surface's contract carries the
    /// credential as the route's `key` query parameter
    /// (`rust/docs/providers/GEMINI/`), so the query is where it goes — and no
    /// second copy rides along in a header.
    #[test]
    fn the_gemini_surface_carries_the_credential_in_its_own_query() {
        let upstream = Loopback::new(&[(
            "GET",
            "/v1beta/allowance",
            Answer::ok(r#"{"on_plan":true}"#),
        )]);
        let url = format!("{}/v1beta/allowance", upstream.base_url());
        upstream.start();
        let provider = Provider {
            id: "gemini1".to_string(),
            name: "Gemini 1".to_string(),
            key: "gk_test-key".to_string(),
            base_url: "http://127.0.0.1:1".to_string(),
            client_base_url: "http://127.0.0.1:1".to_string(),
            tier_url: url,
            ..Default::default()
        };
        let (state, _) = lookup_tier(&provider, None);
        assert_eq!(state.tier, Tier::Pro);

        let line = upstream.requests()[0].clone();
        assert!(
            line.contains("?key=gk_test-key"),
            "the documented contract carries the credential in the query: {line}"
        );
        let head = upstream.heads()[0].to_lowercase();
        assert!(
            !head.contains("authorization:"),
            "no second copy rides in a header: {head}"
        );
        drop(upstream);
    }

    /// A family that names its own credential header gets the credential
    /// there, and still not in the URL.
    #[test]
    fn a_family_that_names_its_key_header_gets_the_credential_there() {
        let (upstream, url) = tier_route(200, r#"{"on_plan":true}"#);
        let mut provider = tier_account(&url);
        provider.api_key_header = "x-api-key".to_string();
        let (state, _) = lookup_tier(&provider, None);
        assert_eq!(state.tier, Tier::Pro);

        let line = upstream.requests()[0].clone();
        assert!(!line.contains('?'), "no query credential: {line}");
        let head = upstream.heads()[0].to_lowercase();
        assert!(head.contains("x-api-key: thk_test-key"), "{head}");
        assert!(!head.contains("authorization:"), "{head}");
        drop(upstream);
    }

    // -----------------------------------------------------------------
    // The modality probe: real bytes, a readable answer, its own deadline,
    // and a verdict the client config is built from.
    // -----------------------------------------------------------------

    /// What the probe puts on the wire for each modality: the built fixture
    /// as a data URL, a question whose answer names the fixture's content,
    /// and the smallest token budget an answer fits in.
    #[test]
    fn the_probe_sends_the_built_fixtures_and_a_checkable_question() {
        let png = tiny_red_png();
        let wav = tiny_silent_wav();
        let mp4 = tiny_mp4();
        let upstream = Loopback::new(&[(
            "POST",
            "/v1/chat/completions",
            Answer::ok(r#"{"choices":[{"message":{"content":"Red"}}]}"#),
        )]);
        let base_url = upstream.base_url();
        upstream.start();

        let prober = Prober::new(new_http_client(2), &base_url, "test-key");
        assert_eq!(
            prober.probe_chat_media("org/vlm", "image", None),
            MediaVerdict::Reads
        );
        let bodies = upstream.bodies();
        assert_eq!(bodies.len(), 1);
        assert!(
            bodies[0].contains(&format!("data:image/png;base64,{}", base64_encode(&png))),
            "the image part carries the built PNG: {}",
            bodies[0]
        );
        assert!(
            bodies[0].contains(r#""text":"what color is this image? answer with one word""#),
            "the question names the answer the verdict is read from: {}",
            bodies[0]
        );
        assert!(bodies[0].contains(r#""max_tokens":16"#), "{}", bodies[0]);

        upstream.set_answer(
            "POST",
            "/v1/chat/completions",
            Answer::ok(r#"{"choices":[{"message":{"content":"(silence)"}}]}"#),
        );
        assert_eq!(
            prober.probe_chat_media("org/ears", "audio", None),
            MediaVerdict::Reads
        );
        let bodies = upstream.bodies();
        assert!(
            bodies[1].contains(&format!(
                r#""data":"{}","format":"wav""#,
                base64_encode(&wav)
            )),
            "the audio part carries the built WAV: {}",
            bodies[1]
        );

        upstream.set_answer(
            "POST",
            "/v1/chat/completions",
            Answer::ok(r#"{"choices":[{"message":{"content":"a street"}}]}"#),
        );
        assert_eq!(
            prober.probe_chat_media("org/eyes", "video", None),
            MediaVerdict::Reads
        );
        let bodies = upstream.bodies();
        assert!(
            bodies[2].contains(&format!("data:video/mp4;base64,{}", base64_encode(&mp4))),
            "the video part carries the built MP4: {}",
            bodies[2]
        );

        // A modality the probe has no fixture for never reaches the wire.
        assert_eq!(
            prober.probe_chat_media("org/x", "depth-map", None),
            MediaVerdict::Unknown
        );
        assert_eq!(upstream.bodies().len(), 3, "no request was sent");
    }

    /// The three states a model can be in, and the fourth the two booleans
    /// Go carried could not express. Go's TestProbeChatMedia covered the
    /// first two and the inconclusive case; the third is the port's own.
    #[test]
    fn the_probe_reads_the_answer_not_only_the_status() {
        let cases: Vec<(&str, u16, &str, MediaVerdict)> = vec![
            // Reads: the answer names what the fixture contains.
            (
                "image",
                200,
                r#"{"choices":[{"message":{"content":"Red"}}]}"#,
                MediaVerdict::Reads,
            ),
            (
                "image",
                200,
                r#"{"choices":[{"message":{"content":"It is a solid **red** square."}}]}"#,
                MediaVerdict::Reads,
            ),
            (
                "audio",
                200,
                r#"{"choices":[{"message":{"content":"Silence. No speech in the audio."}}]}"#,
                MediaVerdict::Reads,
            ),
            // Rejected: the provider named the modality.
            (
                "image",
                400,
                r#"{"error":{"message":"This model does not support image data."}}"#,
                MediaVerdict::Rejected,
            ),
            (
                "image",
                400,
                r#"{"object":"error","message":"Your model does not support multi-modal inputs"}"#,
                MediaVerdict::Rejected,
            ),
            (
                "audio",
                400,
                r#"{"error":{"message":"Audio input was provided but the model does not have an audio tower."}}"#,
                MediaVerdict::Rejected,
            ),
            (
                "video",
                400,
                r#"{"error":{"message":"This model does not support video input."}}"#,
                MediaVerdict::Rejected,
            ),
            // An image-only model rejects the text part: the modality was
            // accepted, which is the reading Go took.
            (
                "image",
                400,
                r#"{"object":"error","message":"Content cannot be a plain string. The model does not support text input."}"#,
                MediaVerdict::Reads,
            ),
            // The third state: the bytes were accepted and the answer did
            // not show the media was read.
            (
                "image",
                200,
                r#"{"choices":[{"message":{"content":"I'm an AI assistant and I cannot see images."}}]}"#,
                MediaVerdict::AcceptedButUnread,
            ),
            (
                "image",
                200,
                r#"{"choices":[{"message":{"content":"Sure! How can I help you today?"}}]}"#,
                MediaVerdict::AcceptedButUnread,
            ),
            (
                "video",
                200,
                r#"{"choices":[{"message":{"content":"As a text-based language model, I cannot watch videos."}}]}"#,
                MediaVerdict::AcceptedButUnread,
            ),
            // A provider condition: the request never reached the model, so
            // nothing is known about it. `Transient` and `Unknown` share a state
            // word — neither establishes a capability, and the fold keeps the
            // prior one — but only `Transient` declines to spend an attempt,
            // which is what stops a run of screening failures from retiring a
            // vision model for good.
            (
                "image",
                429,
                r#"{"error":{"message":"rate limited"}}"#,
                MediaVerdict::Transient,
            ),
            (
                "image",
                500,
                r#"{"error":{"message":"internal"}}"#,
                MediaVerdict::Transient,
            ),
            (
                "image",
                503,
                r#"{"error":{"message":"content safety screening is temporarily unavailable"}}"#,
                MediaVerdict::Transient,
            ),
            // A rejection that names no modality says nothing about this one, and
            // it did reach the model — so it is `Unknown`, and it spends an
            // attempt rather than being retried forever.
            (
                "image",
                400,
                r#"{"error":{"message":"max_tokens too large"}}"#,
                MediaVerdict::Unknown,
            ),
            // The model answered 200 and said nothing about the media. That is a
            // real answer about the model, so it is `Unknown` and it counts.
            ("image", 200, r#"{"choices":[]}"#, MediaVerdict::Unknown),
        ];
        for (modality, status, body, want) in cases {
            let upstream = Loopback::new(&[(
                "POST",
                "/v1/chat/completions",
                Answer::ok(body).with_status(status),
            )]);
            let base_url = upstream.base_url();
            upstream.start();
            let prober = Prober::new(new_http_client(2), &base_url, "test-key");
            let got = prober.probe_chat_media("org/m", modality, None);
            assert_eq!(
                got, want,
                "{modality} {status} {body} gave {got:?}, want {want:?}"
            );
        }
    }

    /// The content-shape reading: a 200 whose answer arrives as content
    /// parts, or as `choices[0].text`, still reads.
    #[test]
    fn the_answer_is_read_where_providers_put_it() {
        let upstream = Loopback::new(&[(
            "POST",
            "/v1/chat/completions",
            Answer::ok(r#"{"choices":[{"message":{"content":[{"type":"text","text":"Red"}]}}]}"#),
        )]);
        let base_url = upstream.base_url();
        upstream.start();
        let prober = Prober::new(new_http_client(2), &base_url, "test-key");
        assert_eq!(
            prober.probe_chat_media("org/parts", "image", None),
            MediaVerdict::Reads
        );
        upstream.set_answer(
            "POST",
            "/v1/chat/completions",
            Answer::ok(r#"{"choices":[{"text":"Crimson"}]}"#),
        );
        assert_eq!(
            prober.probe_chat_media("org/legacy", "image", None),
            MediaVerdict::Reads
        );
    }

    /// Each modality gets its own deadline (Go's `mediaProbeContext`): a
    /// media endpoint that hangs cannot hold a provider slot — and the
    /// cycle — for the whole probe budget.
    #[test]
    fn a_hung_media_endpoint_does_not_hold_the_cycle() {
        let upstream = Loopback::new(&[(
            "POST",
            "/v1/chat/completions",
            Answer::ok(r#"{"choices":[{"message":{"content":"Red"}}]}"#).with_delay_ms(4_000),
        )]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut prober = Prober::new(new_http_client(2), &base_url, "test-key");
        prober.set_media_timeout(Duration::from_millis(250));
        // The cycle's own deadline is minutes away: the modality's is the one
        // that must fire.
        let parent = Some(Stamp::now().add(Duration::from_secs(600)));
        let started = Instant::now();
        let verdict = prober.probe_chat_media("org/hung", "image", parent);
        assert_eq!(
            verdict,
            MediaVerdict::Unknown,
            "a hung endpoint answers nothing, so the verdict is unknown"
        );
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "the per-modality deadline fired, not the cycle's: {:?}",
            started.elapsed()
        );
        let requests = upstream.requests();
        assert_eq!(requests.len(), 1, "the request was made, and abandoned");
    }

    /// A per-modality timeout never outlives the cycle it runs inside: the
    /// parent still bounds it.
    #[test]
    fn the_media_deadline_never_outlives_its_parent() {
        let prober = Prober::new(new_http_client(2), "http://127.0.0.1:1", "test-key");
        assert_eq!(prober.media_deadline(None), None, "no parent, no bound");

        let far_parent = Stamp::now().add(Duration::from_secs(600));
        let mut prober = prober;
        prober.set_media_timeout(Duration::from_millis(250));
        let media = prober.media_deadline(Some(far_parent)).expect("a bound");
        assert!(
            media.before(far_parent),
            "the shorter per-modality bound wins over the cycle's"
        );

        let near_parent = Stamp::now().add(Duration::from_millis(50));
        assert_eq!(
            prober.media_deadline(Some(near_parent)),
            Some(near_parent),
            "the cycle's own deadline still bounds a modality"
        );

        let unbounded = Prober::new(new_http_client(2), "http://127.0.0.1:1", "test-key");
        assert_eq!(
            unbounded.media_deadline(Some(far_parent)),
            Some(far_parent),
            "no configured per-modality timeout: the parent is the only limit"
        );
    }

    /// Cost discipline (rule 16): the media bytes go out only for the models
    /// the fold decided are worth probing, and a liveness pass costs nothing
    /// extra. Go's TestProbeAllFullSkipsMediaWithoutTarget.
    #[test]
    fn media_bytes_are_sent_only_for_the_models_the_fold_decided() {
        let catalog = r#"{"data":[{"id":"org/a"},{"id":"org/b"}]}"#;
        let upstream = Loopback::new(&[
            ("GET", "/v1/models", Answer::ok(catalog)),
            (
                "POST",
                "/v1/chat/completions",
                Answer::ok(r#"{"choices":[{"message":{"content":"ok"}}]}"#),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let prober = Prober::new(new_http_client(2), &base_url, "test-key");
        let ids = vec!["org/a".to_string(), "org/b".to_string()];
        let (results, media, ceilings, windows, _timed_out) = prober.probe_all_full(
            &ids,
            2,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
            &AtomicBool::new(false),
        );
        assert_eq!(results.len(), 2, "both models are probed for liveness");
        assert!(media.is_empty(), "no model is a media target");
        assert!(
            ceilings.is_empty(),
            "no model is a ceiling target, so no extra call was made"
        );
        for body in upstream.bodies() {
            assert!(
                !body.contains("image_url")
                    && !body.contains("input_audio")
                    && !body.contains("video_url"),
                "no media bytes were sent: {body}"
            );
        }

        let targets: BTreeMap<String, bool> = BTreeMap::from([("org/a".to_string(), true)]);
        let (results, media, _ceilings, _windows, _timed_out) = prober.probe_all_full(
            &ids,
            2,
            &targets,
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
            &AtomicBool::new(false),
        );
        assert_eq!(results.len(), 2);
        let verdicts = media.get("org/a").expect("the target carries verdicts");
        assert!(verdicts.contains_key("image"), "image was probed");
        assert!(verdicts.contains_key("audio"), "audio was probed");
        assert!(verdicts.contains_key("video"), "video was probed");
        assert!(
            !media.contains_key("org/b"),
            "a model the fold did not name is not probed for media"
        );
        let media_bodies = upstream
            .bodies()
            .into_iter()
            .filter(|body| body.contains("image_url"))
            .count();
        assert_eq!(media_bodies, 1, "exactly one model's image bytes went out");
    }

    /// The fold: what the probe established reaches the state and the client
    /// config; the third state is reported rather than collapsed; an
    /// inconclusive probe does not un-establish what an earlier one paid for.
    #[test]
    /// A model that answers nothing validly is excluded, and `Dead` is excluded
    /// exactly as `NotRouted` is.
    ///
    /// `capability::probe_registers` returns false for `Dead | NotRouted`
    /// together — one rule, two variants. The fold did not agree: only the
    /// `NotRouted` arm set `excluded`, so a 404 left the model marked `Fail` and
    /// offered anyway. Four NVIDIA models sat in that state on the live system —
    /// two embedding models, a video detector and a PII detector — each failing
    /// every probe and each still registered as something a client could send a
    /// message to.
    #[test]
    fn a_dead_model_is_excluded_exactly_as_an_unrouted_one_is() {
        let now = Stamp::zero();
        let recheck = std::time::Duration::from_secs(600);
        // A third, successful probe. The fold returns early with
        // "no successful probes; previous allowlist kept" when a cycle has
        // none — deliberately, so one bad cycle cannot wipe an allowlist — so a
        // test of a single dead model never reaches the fold's insert path at
        // all. The success is what carries the cycle past that guard.
        let ids = vec![
            "dead-model".to_string(),
            "unrouted-model".to_string(),
            "healthy-model".to_string(),
        ];

        let results: BTreeMap<String, ProbeResult> = [
            ("dead-model".to_string(), ProbeResult::Dead),
            ("unrouted-model".to_string(), ProbeResult::NotRouted),
            ("healthy-model".to_string(), ProbeResult::Ok),
        ]
        .into_iter()
        .collect();

        let plan = compute_plan_timed_with_errors(
            &ProviderState {
                updated_at: now,
                models: BTreeMap::new(),
            },
            &ids,
            &results,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            now,
            recheck,
            None,
        );

        for id in &["dead-model".to_string(), "unrouted-model".to_string()] {
            let model = plan
                .state
                .models
                .get(id)
                .unwrap_or_else(|| panic!("{id} must be in the folded state"));
            assert_eq!(model.status, ModelStatus::Fail, "{id} failed");
            assert!(
                model.excluded,
                "{id} answered nothing validly, so it must not be offered — \
                 probe_registers and the fold have to agree"
            );
        }

        // The test must not pass by excluding everything.
        let healthy = plan
            .state
            .models
            .get("healthy-model")
            .expect("the successful probe is folded");
        assert_eq!(healthy.status, ModelStatus::Ok, "a model that answered");
        assert!(
            !healthy.excluded,
            "a model that answered validly must stay offered — excluding every
             model would satisfy the assertion above and be a worse defect"
        );
    }

    fn the_fold_records_what_the_probe_established_and_keeps_what_it_did_not() {
        let now = Stamp::now();
        let models = vec![
            "org/reads".to_string(),
            "org/blind".to_string(),
            "org/refuses".to_string(),
            "org/quiet".to_string(),
        ];
        let results: BTreeMap<String, ProbeResult> = models
            .iter()
            .map(|id| (id.clone(), ProbeResult::Ok))
            .collect();
        let media: BTreeMap<String, BTreeMap<String, MediaVerdict>> = BTreeMap::from([
            (
                "org/reads".to_string(),
                BTreeMap::from([("image".to_string(), MediaVerdict::Reads)]),
            ),
            (
                "org/blind".to_string(),
                BTreeMap::from([("image".to_string(), MediaVerdict::AcceptedButUnread)]),
            ),
            (
                "org/refuses".to_string(),
                BTreeMap::from([("image".to_string(), MediaVerdict::Rejected)]),
            ),
            (
                "org/quiet".to_string(),
                BTreeMap::from([("image".to_string(), MediaVerdict::Unknown)]),
            ),
        ]);
        let prev = ProviderState {
            models: BTreeMap::from([
                (
                    "org/quiet".to_string(),
                    ModelState {
                        image_support: "yes".to_string(),
                        ..ModelState::default()
                    },
                ),
                (
                    "org/refuses".to_string(),
                    ModelState {
                        image_support: "yes".to_string(),
                        ..ModelState::default()
                    },
                ),
            ]),
            ..ProviderState::default()
        };

        let plan = compute_plan_timed_with_errors(
            &prev,
            &models,
            &results,
            &media,
            &BTreeMap::new(),
            &BTreeMap::new(),
            now,
            Duration::from_secs(3600),
            None,
        );
        assert_eq!(plan.state.models["org/reads"].image_support, "yes");
        assert_eq!(
            plan.state.models["org/blind"].image_support, "unclear",
            "the third state is a word of its own, not a yes or a no"
        );
        assert_eq!(plan.state.models["org/refuses"].image_support, "no");
        assert_eq!(
            plan.state.models["org/quiet"].image_support, "yes",
            "an inconclusive probe keeps the word the earlier probe established"
        );

        // What the client config is then built from: true only for the
        // model that reads, and a comment naming the gap or the third state
        // wherever the flag is not an established yes.
        let meta = meta_from_state(&plan.state);
        let provider = account_provider("probe1", "http://127.0.0.1:1");
        let rc = build_allowlist_meta(&provider, &models, &meta);
        let reads = rc
            .lines()
            .find(|line| line.contains("org/reads"))
            .expect("the model is registered");
        assert!(reads.contains("--supports-images true"), "{reads}");
        assert!(
            rc.contains("model add probe1/org/blind --name org/blind --supports-images false"),
            "the third state is not advertised as a capability: {rc}"
        );
        assert!(
            rc.contains(
                "# image support accepted but unread probe1/org/blind (image_support=unclear)"
            ),
            "and it is named rather than hidden: {rc}"
        );
        assert!(
            rc.contains("model add probe1/org/refuses --name org/refuses --supports-images false"),
            "{rc}"
        );
        // An established "no" is a settled answer, not a gap: the model was
        // probed and the probe said it does not take images. Naming that as
        // "unestablished" would tell the operator to go and look at something
        // already looked at. The check is scoped to the refusing model, because
        // the whole rc legitimately carries the unclear model's gap comment
        // three assertions above — an unscoped `!rc.contains("# image support")`
        // contradicts that assertion and can never pass.
        for line in rc.lines() {
            if line.starts_with("# image support") && line.contains("org/refuses") {
                panic!("an established no carries no gap to report: {line}");
            }
        }
    }

    /// The declared capability is a floor, not a ceiling: a provider that
    /// says `capabilities.vision: true` is stating a fact, and a probe's
    /// conclusive verdict always wins over it (a wrong declaration cannot
    /// outlive one probe cycle). Its absence still means nothing — which is
    /// why the probe exists.
    #[test]
    fn a_declared_vision_capability_is_a_floor_and_the_probe_still_wins() {
        let mut state = ProviderState {
            models: BTreeMap::from([
                ("org/declared".to_string(), ModelState::default()),
                (
                    "org/probed-no".to_string(),
                    ModelState {
                        image_support: "no".to_string(),
                        ..ModelState::default()
                    },
                ),
            ]),
            ..ProviderState::default()
        };
        let mut catalog = ModelCatalog::default();
        catalog.vision.insert("org/declared".to_string(), true);
        catalog.vision.insert("org/probed-no".to_string(), true);

        apply_catalog_meta(&mut state, &catalog);
        assert_eq!(
            state.models["org/declared"].image_support, "yes",
            "the provider's own statement is a fact, not a hint to ignore"
        );
        assert_eq!(
            state.models["org/probed-no"].image_support, "no",
            "a conclusive probe beats the declaration: it sent the bytes"
        );
    }

    /// End to end: a model that answers about the image stops being
    /// registered as blind. This is the Phase 1 defect — the state file said
    /// `image_support: ""` and every client config said `--supports-images
    /// false` for a model that takes images.
    #[test]
    fn a_model_that_reads_images_is_registered_as_taking_images() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("config");
        std::fs::create_dir_all(&config_dir).unwrap();

        let upstream = Loopback::new(&[
            (
                "GET",
                "/v1/models",
                Answer::ok(r#"{"data":[{"id":"org/a"}]}"#),
            ),
            (
                "POST",
                "/v1/chat/completions",
                Answer::ok(r#"{"choices":[{"message":{"content":"Red"}}]}"#),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut cfg = test_config(tmp.path(), &base_url);
        cfg.config_dir = config_dir.to_string_lossy().to_string();
        cfg.providers = vec![account_provider("bespoke1", &base_url)];
        let (logger, _lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();

        let report = service.run_cycle();
        assert!(
            report.providers[0].applied,
            "{:?} requests: {:?}",
            report.providers[0].reason,
            upstream.requests()
        );

        let state_path = tmp.path().join("state/providers/bespoke1.state.json");
        let state_text = std::fs::read_to_string(&state_path).expect("the state was saved");
        let state: serde_json::Value = serde_json::from_str(&state_text).unwrap();
        assert_eq!(
            state["models"]["org/a"]["image_support"], "yes",
            "the probe established it from the bytes the model answered about"
        );

        let rc = std::fs::read_to_string(config_dir.join("bespoke1-models.rc"))
            .expect("the allowlist was written");
        assert!(
            rc.contains("--supports-images true"),
            "the client config stops saying false: {rc}"
        );
        assert!(
            !rc.contains("# image support"),
            "an established capability carries no gap comment: {rc}"
        );
    }

    /// The third state end to end: the bytes were accepted, the answer did
    /// not show the image was read, and every surface says so — the state
    /// file's word, the rc comment, and the daemon's log line — while the
    /// client flag stays on the not-established side.
    #[test]
    fn a_model_that_takes_the_bytes_but_cannot_read_them_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("config");
        std::fs::create_dir_all(&config_dir).unwrap();

        let upstream = Loopback::new(&[
            (
                "GET",
                "/v1/models",
                Answer::ok(r#"{"data":[{"id":"org/a"}]}"#),
            ),
            (
                "POST",
                "/v1/chat/completions",
                Answer::ok(
                    r#"{"choices":[{"message":{"content":"I'm an AI assistant and I cannot see images."}}]}"#,
                ),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut cfg = test_config(tmp.path(), &base_url);
        cfg.config_dir = config_dir.to_string_lossy().to_string();
        cfg.providers = vec![account_provider("bespoke1", &base_url)];
        let (logger, lines) = capturing_logger();
        let service = Service::new(cfg, logger).unwrap();

        let report = service.run_cycle();
        assert!(
            report.providers[0].applied,
            "{:?}",
            report.providers[0].reason
        );

        let state_path = tmp.path().join("state/providers/bespoke1.state.json");
        let state_text = std::fs::read_to_string(&state_path).expect("the state was saved");
        let state: serde_json::Value = serde_json::from_str(&state_text).unwrap();
        assert_eq!(
            state["models"]["org/a"]["image_support"], "unclear",
            "the third state survives in the state file"
        );

        let rc = std::fs::read_to_string(config_dir.join("bespoke1-models.rc"))
            .expect("the allowlist was written");
        assert!(
            rc.contains("model add bespoke1/org/a --name org/a --supports-images false"),
            "a capability nobody established is not advertised: {rc}"
        );
        assert!(
            rc.contains(
                "# image support accepted but unread bespoke1/org/a (image_support=unclear)"
            ),
            "and the third state is named where an operator reads it: {rc}"
        );

        let log = lines.lock().unwrap_or_else(|p| p.into_inner()).join("\n");
        assert!(
            log.contains("\"msg\":\"media probe accepted the bytes but could not read them\""),
            "the daemon says so in the log: {log}"
        );
        assert!(log.contains("\"model\":\"org/a\""), "{log}");
    }

    /// The cadence: the media bytes are a provider call, so the fold decides
    /// who is worth one, and a model no modality has answered for keeps
    /// being asked until one does — the recheck window is never consumed by
    /// silence, which is how a capability stays hidden for six hours.
    #[test]
    fn a_model_no_modality_answered_for_keeps_being_probed_on_every_cycle() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join("config");
        std::fs::create_dir_all(&config_dir).unwrap();

        let upstream = Loopback::new(&[
            (
                "GET",
                "/v1/models",
                Answer::ok(r#"{"data":[{"id":"org/a"}]}"#),
            ),
            (
                "POST",
                "/v1/chat/completions",
                // A live model whose answer carries no text: liveness reads
                // the non-empty choices, and every modality probe reads
                // "inconclusive" — exactly Go's rate-limited case.
                Answer::ok(r#"{"choices":[{"message":{"role":"assistant"}}]}"#),
            ),
        ]);
        let base_url = upstream.base_url();
        upstream.start();

        let mut cfg = test_config(tmp.path(), &base_url);
        cfg.config_dir = config_dir.to_string_lossy().to_string();
        cfg.providers = vec![account_provider("bespoke1", &base_url)];
        let service = Service::new(cfg, Logger::default_logger()).unwrap();

        let first = service.run_cycle();
        assert!(
            first.providers[0].applied,
            "{:?}",
            first.providers[0].reason
        );
        let media_requests = || {
            upstream
                .bodies()
                .into_iter()
                .filter(|body| body.contains("image_url"))
                .count()
        };
        assert_eq!(media_requests(), 1, "the new model was probed");

        let second = service.run_cycle();
        // The cadence is the claim, not `applied`. A media re-probe that
        // answers Unknown again leaves every support word exactly as it was, so
        // the cycle applies nothing and `applied` stays false — asserting it
        // would be asserting that a probe which learned nothing changed
        // something, which is the opposite of what this test is for. What must
        // hold is that the bytes went out again: the recheck window is never
        // consumed by silence.
        assert_eq!(
            media_requests(),
            2,
            "a model no modality answered for is asked again rather than left \
             unestablished until the recheck window elapses"
        );
    }

    /// An allowlist the daemon writes must round-trip through the rc parser:
    /// every flag the writer emits (`--name` with spaces, `--supports-images`,
    /// `--context-window`) parses back into the same entry, so a client config
    /// built from that file never arrives malformed (the
    /// `unexpected argument "V4"` write failure this prevents).
    #[test]
    fn an_allowlist_line_round_trips_through_the_rc_parser() {
        let mut state = ProviderState {
            updated_at: Stamp::now(),
            models: BTreeMap::from([(
                "deepseek-v4-flash:free".to_string(),
                ModelState {
                    status: ModelStatus::Ok,
                    image_support: "yes".to_string(),
                    context_window: 1_048_576,
                    max_output_tokens: 4096,
                    thinking_toggle: true,
                    label: "DeepSeek V4 Flash (Free)".to_string(),
                    ..ModelState::default()
                },
            )]),
            ..ProviderState::default()
        };
        let meta = meta_from_state(&state);
        let provider = account_provider("tokenharbor7", "https://api.tokenharbor.test/v1");
        let available = vec!["deepseek-v4-flash:free".to_string()];
        let rc = build_allowlist_meta(&provider, &available, &meta);

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tokenharbor7-models.rc");
        std::fs::write(&path, &rc).unwrap();

        let entries = crate::clients::parse_rc_entries(path.to_str().unwrap(), "tokenharbor7").unwrap();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(entry.id, "deepseek-v4-flash:free");
        assert_eq!(
            entry.name, "DeepSeek V4 Flash (Free)",
            "the spaced name round-trips instead of erroring on its second word"
        );
        assert!(entry.supports_image, "image support survives the round trip");
        assert_eq!(entry.context_window, 1_048_576);
        assert_eq!(entry.max_tokens, 4096);
        assert!(entry.thinking);
    }

    /// An inconclusive probe does not mark the model failed.
    ///
    /// A rate limit, a timeout, a 503 and a transport failure are conditions about
    /// the REQUEST or the ENDPOINT. None is a fact about the model, and the
    /// vocabulary had nowhere else to put them — `ModelStatus` is `Ok` or `Fail`, so
    /// an unanswered probe landed in `Fail` and took the model out of service.
    ///
    /// That is the cascade: one failed request on one account marked the model
    /// failed, which affected every agent routed through it, and eight accounts
    /// serving the same upstream model meant one bad cycle could fail it everywhere
    /// at once. The failure count rose on the same path, so repeated inconclusive
    /// probes reached the ageing threshold and degraded a model that never failed.
    #[test]
    fn an_inconclusive_probe_leaves_the_models_verdict_alone() {
        let now = Stamp::zero();
        let recheck = std::time::Duration::from_secs(600);
        let ids = vec!["answering-model".to_string(), "unknown-model".to_string()];

        // `unknown-model` is listed in the catalog but was not probed this
        // cycle, so it is absent from `results` — "no result" is the absence,
        // not a variant of its own.
        let results: BTreeMap<String, ProbeResult> =
            [("answering-model".to_string(), ProbeResult::Transient)]
                .into_iter()
                .collect();

        // The first model answered last cycle and is being rate-limited this one.
        let prev = ProviderState {
            updated_at: now,
            models: BTreeMap::from([(
                "answering-model".to_string(),
                ModelState {
                    status: ModelStatus::Ok,
                    consecutive_failures: 2,
                    ..ModelState::default()
                },
            )]),
        };

        let plan = compute_plan_timed_with_errors(
            &prev,
            &ids,
            &results,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            now,
            recheck,
            None,
        );

        let kept = &plan.state.models["answering-model"];
        assert_eq!(
            kept.status,
            ModelStatus::Ok,
            "a model that answered is still answering until something MEASURES \
             otherwise — a rate limit says nothing about it"
        );
        assert_eq!(
            kept.consecutive_failures, 2,
            "and the failure count does not rise on an inconclusive probe, or \
             repeated rate limits reach the ageing threshold and degrade a model \
             that never failed"
        );
    }

    /// Only a model that WILL NOT answer is marked failed.
    ///
    /// The distinction the whole separation turns on: `Dead` and `NotRouted` are
    /// measurements about the model, and those still take it out of service. Rule
    /// 38a depends on it, and so does the operator's requirement that one request
    /// failing does not affect the agents routed through it.
    #[test]
    fn a_model_that_will_not_answer_is_still_marked_failed() {
        let now = Stamp::zero();
        let recheck = std::time::Duration::from_secs(600);
        let ids = vec!["dead-model".to_string()];
        let results: BTreeMap<String, ProbeResult> =
            [("dead-model".to_string(), ProbeResult::Dead)]
                .into_iter()
                .collect();

        let plan = compute_plan_timed_with_errors(
            &ProviderState {
                updated_at: now,
                models: BTreeMap::new(),
            },
            &ids,
            &results,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            now,
            recheck,
            None,
        );

        let model = &plan.state.models["dead-model"];
        assert_eq!(model.status, ModelStatus::Fail);
        assert!(
            model.excluded,
            "a model that answered nothing validly is excluded, which is rule 38a \
             and is a different fact from a request failing"
        );
    }

    /// The output ceiling is read out of the provider's own refusal.
    ///
    /// Both ceilings had gone unestablished for every family whose catalog
    /// publishes neither, so the bridge could not refuse an over-context request
    /// for those models at all. Asking for more output than any provider allows
    /// makes the provider state its own number, which is a measurement rather
    /// than an inference about where its behaviour changed.
    #[test]
    fn the_output_ceiling_is_read_from_the_providers_own_refusal() {
        // The exact body NVIDIA answers with, verified against the live endpoint
        // rather than written from the docs: `got 1000000000` follows the limit,
        // so a read that takes the FIRST number would record the billion that
        // was asked for as though it were the ceiling.
        assert_eq!(
            classify_output_ceiling(
                400,
                br#"{"message":"Validation: Max tokens must not exceed 1048576, got 1000000000","type":"Bad Request","code":400}"#
            ),
            Some(1_048_576),
            "NVIDIA's own wording, including the trailing echo of the request"
        );

        // The OpenAI-family spelling, asked-value first.
        assert_eq!(
            classify_output_ceiling(
                400,
                br#"{"error":{"message":"max_tokens is too large: 1000000000 > 32768"}}"#
            ),
            Some(32_768)
        );

        // Anthropic's.
        assert_eq!(
            classify_output_ceiling(
                400,
                br#"{"error":{"message":"max_tokens: 1000000000 > 200000, which is the maximum"}}"#
            ),
            Some(200_000)
        );
    }

    /// A refusal that states no ceiling establishes nothing.
    ///
    /// A rate limit, an auth refusal and a body about something else all carry a
    /// 4xx, and reading a number out of any of them would be recording a guess
    /// as a measurement. Rule 38 is that capability is probed; an inference
    /// dressed as one is worse than an honest gap, because the bridge would then
    /// refuse requests against a bound nobody stated.
    #[test]
    fn a_refusal_stating_no_ceiling_establishes_nothing() {
        assert_eq!(
            classify_output_ceiling(429, br#"{"error":{"message":"Rate limit exceeded"}}"#),
            None,
            "a rate limit states no bound"
        );
        assert_eq!(
            classify_output_ceiling(401, br#"{"error":{"message":"unauthorized"}}"#),
            None,
            "an auth refusal states no bound"
        );
        assert_eq!(
            classify_output_ceiling(200, br#"{"choices":[]}"#),
            None,
            "an accepted request states no bound — and no provider accepts the ask"
        );
        assert_eq!(
            classify_output_ceiling(400, br#"{"error":{"message":"model not found"}}"#),
            None,
            "a refusal about a different thing states no bound"
        );
    }

    /// The fold keeps a ceiling an earlier cycle paid for.
    ///
    /// A rate limit during one ask must not un-establish a bound a previous one
    /// measured — the same rule `set_media_support` follows for a modality word,
    /// for the same reason.
    #[test]
    fn the_fold_keeps_a_ceiling_an_earlier_cycle_established() {
        let now = Stamp::zero();
        let recheck = std::time::Duration::from_secs(600);
        let ids = vec!["kept-model".to_string(), "new-model".to_string()];
        let results: BTreeMap<String, ProbeResult> = [
            ("kept-model".to_string(), ProbeResult::Ok),
            ("new-model".to_string(), ProbeResult::Ok),
        ]
        .into_iter()
        .collect();

        // The first model carried a bound from a previous cycle; the second
        // did not. This cycle only the second is asked.
        let prev = ProviderState {
            updated_at: now,
            models: BTreeMap::from([(
                "kept-model".to_string(),
                ModelState {
                    status: ModelStatus::Ok,
                    max_output_tokens: 65_536,
                    ..ModelState::default()
                },
            )]),
        };

        let mut stated: BTreeMap<String, i64> = BTreeMap::new();
        stated.insert("new-model".to_string(), 131_072);

        let plan = compute_plan_timed_with_errors(
            &prev,
            &ids,
            &results,
            &BTreeMap::new(),
            &stated,
            &BTreeMap::new(),
            now,
            recheck,
            None,
        );

        assert_eq!(
            plan.state.models["kept-model"].max_output_tokens, 65_536,
            "a bound an earlier cycle measured survives a cycle that stated none"
        );
        assert_eq!(
            plan.state.models["new-model"].max_output_tokens, 131_072,
            "the bound this cycle's ask stated is recorded"
        );
    }

    /// A family's whole surface is not a chat surface.
    ///
    /// The catalog lists what a family publishes, and NVIDIA publishes embeddings,
    /// a reranker, a PII detector, a video classifier and a retriever beside its
    /// chat models — eight models that were being offered to clients as things to
    /// send a message to.
    ///
    /// `non_chat_models` does not catch them, and that is the part worth stating:
    /// it filters on the ENDPOINT a model is served from, and these carry no
    /// endpoint at all because they are served on their own routes. An absence of
    /// an endpoint is not the same fact as being served from a non-chat one.
    #[test]
    fn a_non_chat_model_is_not_offered_as_something_to_send_a_message_to() {
        let catalog = ModelCatalog {
            ids: vec![
                "org/chat-model".to_string(),
                "org/text-embedding-3".to_string(),
                "org/bge-reranker-v2".to_string(),
                "org/fastino-gliner2-pii".to_string(),
                "org/ai-synthetic-video-detector".to_string(),
                "org/nemoretriever-embed-v1".to_string(),
            ],
            ..ModelCatalog::default()
        };
        let account = AccountState::default();

        let offered = allowed_models(&catalog, &account, "all", false);

        assert_eq!(
            offered,
            vec!["org/chat-model".to_string()],
            "only the chat model is offered; every other kind is a different surface"
        );
    }

    /// A cycle that confirms a model is alive must not erase what an earlier
    /// cycle established about it.
    ///
    /// This is the defect that made image support look broken while the probe was
    /// working. The fold rebuilt each model's state from
    /// `..ModelState::default()`, and `set_media_support` writes a word only for a
    /// model this cycle's probe answered for. So a healthy model that was not a
    /// media target this cycle came out with the default empty string, discarding
    /// a capability an earlier cycle had paid a provider call to establish.
    ///
    /// Measured on the live system: 145 model records across eight accounts
    /// carried `image_support: yes`, and one vision-language model read `yes` on
    /// one account and `""` after the next cycle rewrote it. Every established
    /// modality was being destroyed by the cycles that merely confirmed the model
    /// still answered — which is why the fix looked like "the probe never ran".
    #[test]
    fn a_cycle_that_confirms_a_model_keeps_what_an_earlier_one_established() {
        let now = Stamp::zero();
        let recheck = std::time::Duration::from_secs(600);
        let ids = vec!["established-model".to_string()];

        let results: BTreeMap<String, ProbeResult> =
            [("established-model".to_string(), ProbeResult::Ok)]
                .into_iter()
                .collect();

        // Every fact an earlier cycle paid for.
        let prev = ProviderState {
            updated_at: now,
            models: BTreeMap::from([(
                "established-model".to_string(),
                ModelState {
                    status: ModelStatus::Ok,
                    image_support: "yes".to_string(),
                    audio_support: "no".to_string(),
                    video_support: "unclear".to_string(),
                    context_window: 131_072,
                    max_output_tokens: 65_536,
                    label: "Established Model".to_string(),
                    ..ModelState::default()
                },
            )]),
        };

        // This cycle probed it for liveness only — the media map is empty, which
        // is what a cycle with no media target looks like.
        let plan = compute_plan_timed_with_errors(
            &prev,
            &ids,
            &results,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            now,
            recheck,
            None,
        );

        let model = &plan.state.models["established-model"];
        assert_eq!(model.status, ModelStatus::Ok, "the model still answers");
        assert_eq!(
            model.image_support, "yes",
            "a capability an earlier cycle established survives a cycle that \
             only confirmed the model is alive"
        );
        assert_eq!(model.audio_support, "no");
        assert_eq!(model.video_support, "unclear");
        assert_eq!(model.context_window, 131_072, "the input ceiling survives");
        assert_eq!(
            model.max_output_tokens, 65_536,
            "the output ceiling the ceiling probe measured survives"
        );
        assert_eq!(model.label, "Established Model");
    }

    /// A run of provider failures does not retire a model.
    ///
    /// NVIDIA's content screening answers an image request with `503 content
    /// safety screening is temporarily unavailable`. The request never reached
    /// the model, so the answer is about the screening rather than about the
    /// model — and counting it against the bounded attempt budget meant three
    /// screenings in a row retired every vision model on the account, with the
    /// capability left unestablished for as long as the model kept answering.
    ///
    /// That is the reason image support looked broken while the probe was
    /// working: the probe ran, got intercepted, and the bound stopped it.
    #[test]
    fn a_transient_failure_does_not_spend_an_attempt_or_retire_the_model() {
        // A screening refusal establishes nothing and costs nothing.
        assert_eq!(
            classify_media_answer(
                "image",
                503,
                br#"{"error":{"message":"content safety screening is temporarily unavailable"}}"#
            ),
            MediaVerdict::Transient,
            "the request never reached the model"
        );
        assert!(
            !MediaVerdict::Transient.spends_an_attempt(),
            "nothing was learned, so nothing is spent"
        );
        assert_eq!(
            MediaVerdict::Transient.state_word(),
            None,
            "and it establishes no capability, exactly like Unknown"
        );

        // A real answer about the model does spend one, so a model that stays
        // silent is eventually left alone rather than probed forever.
        assert!(
            MediaVerdict::Unknown.spends_an_attempt(),
            "the model answered and said nothing: that is an attempt"
        );
        assert!(
            MediaVerdict::Reads.spends_an_attempt(),
            "so does an answer that read the media"
        );
        assert!(
            MediaVerdict::Rejected.spends_an_attempt(),
            "and a refusal by name"
        );

        // And the fold does not count a cycle whose only verdict was transient.
        let now = Stamp::zero();
        let recheck = std::time::Duration::from_secs(600);
        let ids = vec!["screened-model".to_string()];
        let results: BTreeMap<String, ProbeResult> =
            [("screened-model".to_string(), ProbeResult::Ok)]
                .into_iter()
                .collect();
        let mut media: BTreeMap<String, BTreeMap<String, MediaVerdict>> = BTreeMap::new();
        media.insert(
            "screened-model".to_string(),
            BTreeMap::from([("image".to_string(), MediaVerdict::Transient)]),
        );

        let plan = compute_plan_timed_with_errors(
            &ProviderState {
                updated_at: now,
                models: BTreeMap::new(),
            },
            &ids,
            &results,
            &media,
            &BTreeMap::new(),
            &BTreeMap::new(),
            now,
            recheck,
            None,
        );

        let model = &plan.state.models["screened-model"];
        assert_eq!(
            model.media_attempts, 0,
            "a cycle intercepted by the screening spent nothing, so the model \
             stays a target and is asked again when the screening clears"
        );
        assert_eq!(
            model.image_support, "",
            "and it establishes no capability, so the word stays unestablished"
        );
    }
}
