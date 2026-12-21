//! Master tracking against the Instabox API.
//!
//! Three nodes run this service: the operator's `local` box and the two
//! Instabox machines (`M1`, `M5`), of which exactly one is the running master
//! at a time. This module answers five questions about them: which machines
//! exist, what state each is in, how much run time is left on each, which one
//! is master, and how to wake or stop one.
//!
//! The behaviour is the master-tracking half of the Node service this crate
//! replaces — `instaboxApi`, `queryAccount`, `getMachineRows`,
//! `queryAccountRawAll`, `probeWorkspaceSsh`, `localWorkspaceActive`,
//! `annotateWorkspaces`, `getMasterState`, `instaboxAction`, `wakeMachine`,
//! `stopMachineViaApi`, `loggerMasterChange` — ported with the decision logic
//! separated from the process calls. Every function that *decides* something
//! takes data and returns data, so the whole of the master election is unit
//! tested without an `instabox` binary, a gateway or a network (AGENTS.md rule
//! 26); only the thin edges below (`query_account`, `get_master_state`,
//! `wake_machine`, `stop_machine`) touch a process.
//!
//! Two rules drive the shape of this module:
//!
//! - **A box is never hidden.** An account whose API answer is unusable still
//!   produces a row, `state: "unknown"`, and if no expected machine is running
//!   the accounts are re-read for any *differently-named* machine that is
//!   running (`source: "api-fallback"`).
//! - **A transient SSH failure never flips master.** The workspace reading for
//!   the other machine is cached per `runStartedAt`, so a probe that could not
//!   reach the box falls back to what was last seen for the same run.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::clock;
use crate::config::{self, Paths, SSH_PORT, SESSION};
use crate::log::Logger;
use crate::shell::{self, Cmd, RunOpts};
use crate::Role;

/// A machine the API reports as up; the only state a master can be in.
pub const STATE_RUNNING: &str = "running";
/// A machine the API said nothing usable about.
pub const STATE_UNKNOWN: &str = "unknown";

/// The two accounts master tracking queries, in the order the Node service did.
pub const MACHINE_ACCOUNTS: [Role; 2] = [Role::M1, Role::M5];

/// The workspace cache: what each machine's workspace was seen as, keyed by the
/// machine name and valid only for the run that was current then.
pub const WORKSPACE_CACHE_FILE: &str = "workspace-cache.json";

/// Timeouts for the two workspace probes of one machine: a first attempt, and
/// one more when the first could not reach the gateway at all.
pub const PROBE_TIMEOUTS: [Duration; 2] = [Duration::from_secs(10), Duration::from_secs(15)];
/// How long the local `zellij list-sessions` reading is allowed to take.
pub const LOCAL_PROBE_TIMEOUT: Duration = Duration::from_secs(8);
/// Whether ssh answers at all, when a wake is waiting for the box.
pub const REACHABLE_TIMEOUT: Duration = Duration::from_secs(9);

/// The CLI actions tried to bring a machine up, in order, each with its
/// timeout in seconds. A cold boot can take longer than a resume, hence the
/// longer bound on `start`.
pub const WAKE_ACTIONS: [(&str, u64); 3] = [("wake", 90), ("resume", 90), ("start", 150)];
/// How many times a wake re-checks "running and reachable" before giving up.
pub const WAKE_ATTEMPTS: usize = 45;
/// The interval between those re-checks.
pub const WAKE_POLL_INTERVAL: Duration = Duration::from_secs(3);
/// The pause between a wake action and the reading that judges it: the API
/// reports the new state a moment after the command returns.
pub const WAKE_SETTLE: Duration = Duration::from_secs(1);
/// The bound on `instabox stop`.
pub const STOP_TIMEOUT: Duration = Duration::from_secs(60);
/// The bound on `instabox ls --json`.
pub const LS_TIMEOUT: Duration = Duration::from_secs(30);

/// One machine as the API reported it, resolved to the fields the rest of the
/// service acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineRow {
    /// Which account the row came from, and therefore whose machine it is.
    pub label: Role,
    /// The machine name the API uses (`instabox-machine-one`).
    pub name: String,
    /// `running`, `unknown`, or whatever else the API says.
    pub state: String,
    /// The free-tier run cap, in minutes; `None` when the API said `-`/null.
    pub max_run_minutes: Option<i64>,
    /// When this run started, as the API wrote it; `None` when never started.
    pub run_started_at: Option<String>,
    /// Seconds since [`Self::run_started_at`], never negative.
    pub elapsed_seconds: Option<i64>,
    /// `max_run_minutes * 60 - elapsed_seconds`; negative once the cap is
    /// blown, and `None` when either side is missing. This is the number a
    /// handover is due against.
    pub remaining_seconds: Option<i64>,
    /// When the platform would suspend an idle box on its own.
    pub auto_suspend_after_seconds: Option<i64>,
    /// The gateway host for this machine, empty for the local box.
    pub ssh_host: String,
    /// The host as an ssh argument fragment: `-p 2222 <host>`.
    pub ssh_spec: String,
    /// Whether the zellij workspace is live on this machine right now.
    pub has_workspace: bool,
    /// Where the row came from: `api`, `api-error` (nothing usable, so the
    /// box is reported unknown rather than dropped) or `api-fallback` (a
    /// running machine found under an unexpected name).
    pub source: String,
}

impl MachineRow {
    pub fn is_running(&self) -> bool {
        self.state == STATE_RUNNING
    }

    /// The machine name this row is expected to carry for its account.
    pub fn expected_name(role: Role) -> Option<&'static str> {
        config::name_for_role(role)
    }
}

/// Every machine seen, plus the one that is master.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MasterState {
    pub rows: Vec<MachineRow>,
    pub master: Option<MachineRow>,
}

impl MasterState {
    /// The row for one account, if that account produced one.
    pub fn row_for(&self, role: Role) -> Option<&MachineRow> {
        self.rows.iter().find(|r| r.label == role)
    }

    /// The master as the one-line status the operator reads.
    pub fn summary(&self) -> String {
        master_summary_line(self.master.as_ref())
    }
}

/// Where the run time of a machine came from: parsed out of a live answer, or
/// read from the cache of the last one that could be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeOutcome {
    /// ssh answered: `true` when the workspace is live, `false` when it is not.
    Probed(bool),
    /// The machine could not be reached (ssh failed, or the probe timed out).
    Failed,
}

impl ProbeOutcome {
    /// The mapping the remote probe makes: `zellij … | grep` exits 0 when the
    /// session exists, 1 when it does not, and anything else is a probe that
    /// could not be trusted.
    pub fn from_exit_status(status: i32) -> Self {
        match status {
            0 => ProbeOutcome::Probed(true),
            1 => ProbeOutcome::Probed(false),
            _ => ProbeOutcome::Failed,
        }
    }

    /// The workspace reading this outcome licenses on its own, or `None` when
    /// it licenses nothing and the caller must fall back.
    pub fn answer(&self) -> Option<bool> {
        match self {
            ProbeOutcome::Probed(v) => Some(*v),
            ProbeOutcome::Failed => None,
        }
    }
}

/// One workspace reading, valid only for the run it was taken during.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceCacheEntry {
    pub run_started_at: Option<String>,
    pub has_workspace: bool,
}

/// The workspace readings from previous cycles, keyed by machine name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceCache {
    #[serde(default)]
    entries: BTreeMap<String, WorkspaceCacheEntry>,
}

impl WorkspaceCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The reading stored for a machine, or `None` when there is none.
    pub fn get(&self, name: &str) -> Option<&WorkspaceCacheEntry> {
        self.entries.get(name)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Store one reading.
    pub fn insert(&mut self, name: &str, entry: WorkspaceCacheEntry) {
        self.entries.insert(name.to_string(), entry);
    }

    /// The reading for a machine **that is still on the same run**: a cached
    /// answer from a previous run says nothing about this one, so it is not
    /// used (a stale "workspace=yes" would keep a dead box master forever).
    pub fn for_run(&self, name: &str, run_started_at: Option<&str>) -> Option<bool> {
        self.entries
            .get(name)
            .filter(|e| e.run_started_at.as_deref() == run_started_at)
            .map(|e| e.has_workspace)
    }

    /// Keep only the entries for machines that are running now, so the cache
    /// cannot grow without bound across a long daemon life (rule 53).
    pub fn keep_only(&mut self, names: &[&str]) {
        self.entries.retain(|k, _| names.contains(&k.as_str()));
    }
}

/// What one machine account produced: the parsed `instabox ls --json` array,
/// or `None` when the answer was unusable (no key, a non-zero exit, output
/// that is not a JSON array).
pub type AccountAnswer = Option<Vec<Value>>;

/// One account's question and answer, with everything the pure builders need
/// resolved already, so they touch no process and no filesystem.
#[derive(Debug, Clone)]
pub struct AccountQuery {
    pub role: Role,
    pub ssh_host: String,
    /// The per-machine key. Empty means the account cannot be asked at all.
    pub api_key: String,
    pub answer: AccountAnswer,
}

impl AccountQuery {
    /// A query that has not been asked yet (and may not be askable: no key).
    pub fn new(role: Role, ssh_host: impl Into<String>, api_key: impl Into<String>) -> Self {
        Self { role, ssh_host: ssh_host.into(), api_key: api_key.into(), answer: None }
    }

    pub fn ssh_spec(&self) -> String {
        ssh_spec_for(&self.ssh_host)
    }

    pub fn has_key(&self) -> bool {
        !self.api_key.trim().is_empty()
    }
}

/// How a row reached the status output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowOrigin {
    Api,
    ApiError,
    ApiFallback,
}

impl RowOrigin {
    fn as_str(self) -> &'static str {
        match self {
            RowOrigin::Api => "api",
            RowOrigin::ApiError => "api-error",
            RowOrigin::ApiFallback => "api-fallback",
        }
    }
}

/// `-p <port> <host>`, the fragment every ssh call site prints.
fn ssh_spec_for(host: &str) -> String {
    format!("-p {SSH_PORT} {host}")
}

// ---------------------------------------------------------------------------
// Pure decision logic: data in, data out.
// ---------------------------------------------------------------------------

/// Seconds this run has been up, floored at zero. A clock that moved backwards
/// reads as zero rather than as a negative elapsed time, because a negative
/// elapsed time inflates the remaining run time and delays a handover that is
/// due.
pub fn elapsed_seconds(run_started_at: Option<&str>, now_micros: i64) -> Option<i64> {
    let started = run_started_at.and_then(clock::parse_rfc3339_micros)?;
    let diff = now_micros - started;
    Some(if diff <= 0 { 0 } else { diff / 1_000_000 })
}

/// The run cap in minutes, read from a JSON field that may be a number, a
/// numeric string, `null` or the API's `-`.
pub fn minutes_field(v: &Value, key: &str) -> Option<i64> {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => int_of(s),
        _ => None,
    }
}

/// An integer field that tolerates the API's `-` for "not set" and a string
/// that carries a number.
fn int_of(s: &str) -> Option<i64> {
    let t = s.trim();
    if t.is_empty() || t == "-" {
        return None;
    }
    t.parse::<i64>().ok()
}

/// A text field, with `-` and the empty string read as "not set".
fn text_of(v: &Value, key: &str) -> Option<String> {
    match v.get(key) {
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() || t == "-" {
                None
            } else {
                Some(t.to_string())
            }
        }
        _ => None,
    }
}

/// One machine object from `instabox ls --json`, resolved into a row.
fn build_row(v: &Value, role: Role, ssh_host: &str, origin: RowOrigin, now_micros: i64) -> MachineRow {
    let expected = MachineRow::expected_name(role).unwrap_or_default();
    let name = text_of(v, "name").unwrap_or_else(|| expected.to_string());
    let state = text_of(v, "state").unwrap_or_else(|| STATE_UNKNOWN.to_string());
    let max_run_minutes = minutes_field(v, "maxRunMinutes");
    let run_started_at = text_of(v, "runStartedAt");
    let elapsed = elapsed_seconds(run_started_at.as_deref(), now_micros);
    let remaining = match (max_run_minutes, elapsed) {
        (Some(cap), Some(elapsed)) => Some(cap.saturating_mul(60).saturating_sub(elapsed)),
        _ => None,
    };
    MachineRow {
        label: role,
        name,
        state,
        max_run_minutes,
        run_started_at,
        elapsed_seconds: elapsed,
        remaining_seconds: remaining,
        auto_suspend_after_seconds: minutes_field(v, "autoSuspendAfterSeconds"),
        ssh_host: ssh_host.to_string(),
        ssh_spec: ssh_spec_for(ssh_host),
        has_workspace: false,
        source: origin.as_str().to_string(),
    }
}

/// The unknown row an account that could not be asked still gets, so the box
/// never disappears from the status output.
fn unknown_row(role: Role, ssh_host: &str) -> MachineRow {
    MachineRow {
        label: role,
        name: MachineRow::expected_name(role).unwrap_or_default().to_string(),
        state: STATE_UNKNOWN.to_string(),
        max_run_minutes: None,
        run_started_at: None,
        elapsed_seconds: None,
        remaining_seconds: None,
        auto_suspend_after_seconds: None,
        ssh_host: ssh_host.to_string(),
        ssh_spec: ssh_spec_for(ssh_host),
        has_workspace: false,
        source: RowOrigin::ApiError.as_str().to_string(),
    }
}

/// The rows one account's answer produces: only the machine that account is
/// expected to own.
///
/// `None` means "nothing usable", which the caller reports as an unknown row.
/// The reference dropped such an account silently when its listing held
/// machines but none under the expected name; this reports it as unknown
/// instead, because a box vanishing from the status output is the exact failure
/// this module exists to prevent (the running-box fallback below still covers
/// the case where the differently-named box is up).
pub fn rows_for_account(query: &AccountQuery, now_micros: i64) -> Option<Vec<MachineRow>> {
    let expected = MachineRow::expected_name(query.role)?;
    let list = query.answer.as_ref()?;

    let named: Vec<&Value> = list.iter().filter(|v| text_of(v, "name").is_some()).collect();
    let matching: Vec<&Value> =
        named.iter().copied().filter(|v| text_of(v, "name").as_deref() == Some(expected)).collect();
    // The expected machine when it is there, otherwise every named machine so
    // the name filter below has something to reject and the account is still
    // read as answered rather than as broken.
    let candidates = if matching.is_empty() { named } else { matching };

    let mut rows = Vec::new();
    for v in candidates {
        let name = match text_of(v, "name") {
            Some(n) => n,
            None => continue,
        };
        if name != expected {
            continue;
        }
        rows.push(build_row(v, query.role, &query.ssh_host, RowOrigin::Api, now_micros));
    }
    if rows.is_empty() {
        None
    } else {
        Some(rows)
    }
}

/// Every row for every account, one after the other.
///
/// When `allow_fallback` is set and no expected machine is running, the same
/// answers are re-read for any *differently-named* machine that is running, so
/// a renamed box is never hidden. The reference re-queried the API for this;
/// keeping the raw answer means the same data with half the API calls, and no
/// second answer to disagree with the first.
pub fn machine_rows(queries: &[AccountQuery], now_micros: i64, allow_fallback: bool) -> Vec<MachineRow> {
    let mut rows: Vec<MachineRow> = Vec::new();
    for q in queries {
        // A role with no machine name (the local box) is not a machine to
        // report, so it is skipped rather than answered with an empty row.
        if MachineRow::expected_name(q.role).is_none() {
            continue;
        }
        match rows_for_account(q, now_micros) {
            Some(mut r) => rows.append(&mut r),
            None => rows.push(unknown_row(q.role, &q.ssh_host)),
        }
    }

    if allow_fallback && !rows.iter().any(|r| r.is_running()) {
        for q in queries {
            if MachineRow::expected_name(q.role).is_none() {
                continue;
            }
            let Some(list) = q.answer.as_ref() else { continue };
            for v in list {
                let Some(name) = text_of(v, "name") else { continue };
                if text_of(v, "state").as_deref() != Some(STATE_RUNNING) {
                    continue;
                }
                if rows.iter().any(|r| r.name == name) {
                    continue;
                }
                rows.push(build_row(v, q.role, &q.ssh_host, RowOrigin::ApiFallback, now_micros));
            }
        }
    }
    rows
}

/// The master: among the running machines, the one whose workspace is live,
/// and otherwise the one whose run started most recently.
///
/// A machine with no readable `runStartedAt` sorts as the oldest run, so a box
/// whose timestamp the API omitted cannot beat one that reported when it came
/// up; equal keys keep account order (`M1` before `M5`), which is what the
/// reference's stable sort did.
pub fn choose_master(rows: &[MachineRow]) -> Option<&MachineRow> {
    let mut running: Vec<&MachineRow> = rows.iter().filter(|r| r.is_running()).collect();
    if running.is_empty() {
        return None;
    }
    running.sort_by(|a, b| {
        b.has_workspace
            .cmp(&a.has_workspace)
            .then_with(|| run_micros(b).cmp(&run_micros(a)))
    });
    Some(running[0])
}

/// A run start in microseconds, `0` when the row does not carry one.
fn run_micros(row: &MachineRow) -> i64 {
    row.run_started_at.as_deref().and_then(clock::parse_rfc3339_micros).unwrap_or(0)
}

/// What one workspace-annotation pass decided.
#[derive(Debug, Clone)]
pub struct Annotated {
    pub rows: Vec<MachineRow>,
    /// The cache to persist when [`Self::changed`] is true.
    pub cache: WorkspaceCache,
    pub changed: bool,
}

/// Settle the `has_workspace` flag of every row, given the readings taken for
/// them and the cache from previous cycles.
///
/// - A machine that is not running has no workspace, and its cache entry is
///   left alone (a stopped box says nothing about the next run).
/// - The machine this process runs on is read **locally**: its workspace state
///   is known here, and a gateway roundtrip that can time out under load is not
///   worth making for a fact already in hand.
/// - Every other running machine is probed over ssh; a probe that failed falls
///   back to the cached reading **for the same `runStartedAt`**, and to "no
///   workspace" when there is none, so one unreachable box cannot keep master.
///
/// With one or zero running machines there is nothing to choose between, so no
/// machine is probed at all and the rows come back untouched.
pub fn annotate_workspaces(
    rows: &[MachineRow],
    self_role: Option<Role>,
    local_active: bool,
    probes: &BTreeMap<String, ProbeOutcome>,
    cache: &WorkspaceCache,
) -> Annotated {
    let running_count = rows.iter().filter(|r| r.is_running()).count();
    if running_count <= 1 {
        return Annotated { rows: rows.to_vec(), cache: cache.clone(), changed: false };
    }

    let mut out: Vec<MachineRow> = Vec::with_capacity(rows.len());
    let mut next = cache.clone();
    let mut changed = false;

    for row in rows {
        let mut row = row.clone();
        if !row.is_running() {
            row.has_workspace = false;
            out.push(row);
            continue;
        }
        let reading = if self_role == Some(row.label) {
            // This box's own workspace, read here.
            local_active
        } else {
            match probes.get(&row.name).and_then(ProbeOutcome::answer) {
                Some(v) => v,
                None => cache.for_run(&row.name, row.run_started_at.as_deref()).unwrap_or(false),
            }
        };
        let entry =
            WorkspaceCacheEntry { run_started_at: row.run_started_at.clone(), has_workspace: reading };
        match next.get(&row.name) {
            Some(prev) if prev == &entry => {}
            _ => {
                next.insert(&row.name, entry);
                changed = true;
            }
        }
        row.has_workspace = reading;
        out.push(row);
    }

    if changed {
        let keep: Vec<&str> = out.iter().filter(|r| r.is_running()).map(|r| r.name.as_str()).collect();
        next.keep_only(&keep);
    }
    Annotated { rows: out, cache: next, changed }
}

/// Whether `zellij list-sessions -n` output shows the workspace session live.
///
/// Exited sessions are listed too, so a line mentioning `EXITED` is not a live
/// workspace; and the name must stand alone as a word, so a longer session
/// name that contains it is not mistaken for it.
pub fn session_active_in_output(stdout: &str) -> bool {
    stdout.lines().any(|line| {
        if line.contains("EXITED") {
            return false;
        }
        line.split_whitespace().any(|w| w == SESSION)
    })
}

/// The master line the operator reads, and the one the daemon logs when the
/// master changes.
pub fn master_summary_line(master: Option<&MachineRow>) -> String {
    let Some(m) = master else { return "no Instabox master running".to_string() };
    let remaining = match m.remaining_seconds {
        None => "?".to_string(),
        Some(r) => format_remaining(r),
    };
    let max_run = match m.max_run_minutes {
        None => "none".to_string(),
        Some(n) => format!("{n}m"),
    };
    let started = m.run_started_at.clone().unwrap_or_else(|| "never".to_string());
    let workspace = if m.has_workspace { " | workspace=yes" } else { "" };
    format!(
        "{} | state={}{} | remaining={} | maxRun={} | runStartedAt={} | host={}",
        m.name, m.state, workspace, remaining, max_run, started, m.ssh_host
    )
}

/// Seconds as `-1m31s OVERDUE` past the cap, `2m05s` before it.
///
/// The reference printed the floor of a negative division together with the
/// truncated remainder, which read `-2m31s` for 91 seconds overdue — more
/// overdue than it was. The sign is put outside the magnitude here instead, so
/// the line says what the operator can act on.
fn format_remaining(remaining: i64) -> String {
    let overdue = remaining < 0;
    let magnitude = remaining.abs();
    format!(
        "{}{}m{:02}s{}",
        if overdue { "-" } else { "" },
        magnitude / 60,
        magnitude % 60,
        if overdue { " OVERDUE" } else { "" }
    )
}

/// The identity a master change is judged on: the machine, and whether its
/// workspace came with it. A workspace appearing or disappearing on the same
/// machine is a change worth one line.
fn master_change_key(master: Option<&MachineRow>) -> String {
    match master {
        None => "none".to_string(),
        Some(m) => format!("{}{}", m.name, if m.has_workspace { "+workspace" } else { "" }),
    }
}

/// Remembers the last master that was logged, so a 30-second tick logs one line
/// per change instead of one line per tick.
#[derive(Debug, Clone, Default)]
pub struct MasterChangeTracker {
    last: Option<String>,
}

impl MasterChangeTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Log the master line when the master identity changed since the last
    /// call, returning the line logged. `None` means nothing changed.
    pub fn observe(&mut self, log: &Logger, master: Option<&MachineRow>) -> Option<String> {
        let key = master_change_key(master);
        if self.last.as_deref() == Some(key.as_str()) {
            return None;
        }
        self.last = Some(key);
        let line = master_summary_line(master);
        log.log(&format!("master: {line}"));
        Some(line)
    }
}

// ---------------------------------------------------------------------------
// The edges: processes, ssh, and the state directory.
// ---------------------------------------------------------------------------

/// The state directory's workspace cache. Missing or unreadable means an empty
/// cache: a first cycle, or a state directory the operator cleared.
pub fn load_workspace_cache(paths: &Paths) -> WorkspaceCache {
    let file = paths.state_dir.join(WORKSPACE_CACHE_FILE);
    std::fs::read_to_string(file)
        .ok()
        .and_then(|text| serde_json::from_str::<WorkspaceCache>(&text).ok())
        .unwrap_or_default()
}

/// Write the cache atomically: a half-written cache read back as empty would
/// make every probe failure fall through to "no workspace".
pub fn save_workspace_cache(paths: &Paths, cache: &WorkspaceCache) -> bool {
    let file = paths.state_dir.join(WORKSPACE_CACHE_FILE);
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = file.with_extension("json.tmp");
    let Ok(text) = serde_json::to_string_pretty(cache) else { return false };
    if std::fs::write(&tmp, format!("{text}\n")).is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    if std::fs::rename(&tmp, &file).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return false;
    }
    true
}

/// Ask one account what its machine is doing.
///
/// A missing key, a non-zero exit or an unparseable answer is `None`, and the
/// cause is named in the log rather than swallowed (AGENTS.md rule 43): the
/// caller still reports the box, as unknown.
pub fn query_account(paths: &Paths, role: Role, log: &Logger) -> AccountQuery {
    let ssh_host = config::ssh_host_for(role, &paths.home);
    let api_key = config::api_key_for(role, &paths.home);
    let mut query = AccountQuery::new(role, ssh_host, api_key);
    let name = MachineRow::expected_name(role).unwrap_or(role.as_str());

    if !query.has_key() {
        log.log_error(
            "instabox ls",
            &format!("no API key for {name} (set INSTABOX_API_KEY_{label} in ~/.zshrc)", label = role.as_str()),
        );
        return query;
    }

    let env = shell::base_env(&paths.home);
    let opts = RunOpts::default()
        .timeout(LS_TIMEOUT)
        .env_vec(&env)
        .env("INSTABOX_API_KEY", query.api_key.clone());
    let bin = config::instabox_bin(&paths.home);
    let out = shell::run(&bin.to_string_lossy(), &["ls", "--json"], &opts);

    if !out.ok() {
        let cause = if out.stderr_trimmed().is_empty() {
            format!("exit {}", out.status)
        } else {
            out.stderr_trimmed()
        };
        log.log_error("instabox ls", &format!("{name}: {cause}"));
        return query;
    }
    match parse_listing(&out.stdout_str()) {
        Some(list) => query.answer = Some(list),
        None => log.log_error("instabox ls", &format!("{name}: output was not a JSON array of machines")),
    }
    query
}

/// Parse `instabox ls --json`: a JSON array of machine objects, or nothing.
pub fn parse_listing(text: &str) -> AccountAnswer {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(trimmed).ok().and_then(|v| v.as_array().cloned())
}

/// Which machines exist, what state they are in, and which one is master.
pub fn get_master_state(paths: &Paths, role: Role, log: &Logger) -> MasterState {
    let now = clock::now_micros();
    let queries: Vec<AccountQuery> =
        MACHINE_ACCOUNTS.iter().map(|&r| query_account(paths, r, log)).collect();
    let rows = machine_rows(&queries, now, true);
    let rows = annotate_workspaces_live(paths, role, log, rows);
    let master = choose_master(&rows).cloned();
    MasterState { rows, master }
}

/// The workspace half of [`get_master_state`], with the readings taken here.
fn annotate_workspaces_live(
    paths: &Paths,
    role: Role,
    log: &Logger,
    rows: Vec<MachineRow>,
) -> Vec<MachineRow> {
    if rows.iter().filter(|r| r.is_running()).count() <= 1 {
        // Nothing to choose between: no probe is worth a gateway roundtrip.
        return rows;
    }
    let cache = load_workspace_cache(paths);
    let mut probes: BTreeMap<String, ProbeOutcome> = BTreeMap::new();
    for row in &rows {
        if !row.is_running() || (role.is_machine() && row.label == role) {
            continue; // this box's own workspace is read locally, below
        }
        let outcome = probe_workspace_with_retry(&paths.home, &row.ssh_host);
        if outcome == ProbeOutcome::Failed {
            log.log(&format!(
                "workspace probe {}: unreachable, keeping the last reading for run {}",
                row.name,
                row.run_started_at.clone().unwrap_or_else(|| "-".to_string())
            ));
        }
        probes.insert(row.name.clone(), outcome);
    }
    let self_row = role.is_machine()
        && rows.iter().any(|r| r.label == role && r.is_running());
    let local_reading =
        if self_row { local_workspace_active(&paths.home) } else { false };
    let self_role = if role.is_machine() { Some(role) } else { None };

    let annotated = annotate_workspaces(&rows, self_role, local_reading, &probes, &cache);
    if annotated.changed {
        save_workspace_cache(paths, &annotated.cache);
    }
    annotated.rows
}

/// The command the remote probe runs: the workspace session, if it is listed
/// and has not exited.
pub fn remote_probe_command() -> String {
    format!(
        "export PATH=\"$HOME/.local/bin:/usr/local/bin:/usr/bin:/bin:$PATH\"; \
zellij list-sessions -n 2>/dev/null | grep -v EXITED | grep -qw {}",
        shell::sh_quote(SESSION)
    )
}

/// Whether the workspace is live on one machine, over ssh.
pub fn probe_workspace_ssh(home: &Path, ssh_host: &str, timeout: Duration) -> ProbeOutcome {
    if ssh_host.trim().is_empty() {
        return ProbeOutcome::Failed;
    }
    let env = shell::base_env(home);
    let opts = RunOpts::default().timeout(timeout).env_vec(&env);
    let out = shell::ssh_exec(ssh_host, &remote_probe_command(), &opts);
    ProbeOutcome::from_exit_status(out.status)
}

/// One probe, and one more when the first could not reach the machine at all:
/// the gateway times out under load, and a timeout is not an answer.
fn probe_workspace_with_retry(home: &Path, ssh_host: &str) -> ProbeOutcome {
    let mut outcome = ProbeOutcome::Failed;
    for timeout in PROBE_TIMEOUTS {
        outcome = probe_workspace_ssh(home, ssh_host, timeout);
        if outcome != ProbeOutcome::Failed {
            break;
        }
    }
    outcome
}

/// Whether the workspace is live on this box, read here rather than over the
/// gateway this box is already on.
pub fn local_workspace_active(home: &Path) -> bool {
    let env = shell::base_env(home);
    let opts = RunOpts::default().timeout(LOCAL_PROBE_TIMEOUT).env_vec(&env);
    let out = shell::run("zellij", &["list-sessions", "-n"], &opts);
    if !out.ok() {
        return false;
    }
    session_active_in_output(&out.stdout_str())
}

/// Run one `instabox <action> <machine>` against an account.
///
/// With no key for the account the command is not attempted at all, and the
/// returned [`Cmd`] carries the reason instead (the reference answered the same
/// way, with status 1 and the cause on stderr).
pub fn instabox_action(
    paths: &Paths,
    role: Role,
    log: &Logger,
    action: &str,
    machine: &str,
    timeout: Duration,
) -> Cmd {
    let api_key = config::api_key_for(role, &paths.home);
    if api_key.trim().is_empty() {
        let cause = format!("missing API key for {}", role.as_str());
        log.log_error("instabox", &format!("{action} {machine}: {cause}"));
        return Cmd {
            status: 1,
            stdout: Vec::new(),
            stderr: cause.into_bytes(),
            error: None,
        };
    }
    let env = shell::base_env(&paths.home);
    let opts = RunOpts::default().timeout(timeout).env_vec(&env).env("INSTABOX_API_KEY", api_key);
    let bin = config::instabox_bin(&paths.home);
    shell::run(&bin.to_string_lossy(), &[action, machine], &opts)
}

/// The command's stderr, truncated, for a log line: the cause without the wall
/// of text a CLI prints on failure.
fn stderr_note(cmd: &Cmd, max_chars: usize) -> String {
    let text = cmd.stderr_trimmed();
    if text.is_empty() {
        return String::new();
    }
    format!(" {}", text.chars().take(max_chars).collect::<String>().trim())
}

/// Whether the API says a machine is running. `None` means the account could
/// not be asked, which is not the same as "not running".
pub fn machine_running_from_api(paths: &Paths, role: Role, log: &Logger) -> Option<bool> {
    let query = query_account(paths, role, log);
    let expected = MachineRow::expected_name(role)?;
    let rows = rows_for_account(&query, clock::now_micros())?;
    let row = rows.iter().find(|r| r.name == expected).or_else(|| rows.first())?;
    Some(row.is_running())
}

/// Bring a machine up: `wake`, then `resume`, then `start`, until the API says
/// it is running **and** it answers ssh. Both halves matter — a machine the
/// API calls running but whose gateway refuses the connection cannot take a
/// handover, so waiting for the second half is what makes a wake usable.
pub fn wake_machine(paths: &Paths, role: Role, log: &Logger) -> bool {
    let Some(name) = MachineRow::expected_name(role) else {
        log.log_error("wake", &format!("{} is not an Instabox machine", role.as_str()));
        return false;
    };
    let ssh_host = config::ssh_host_for(role, &paths.home);
    let env = shell::base_env(&paths.home);

    if machine_running_from_api(paths, role, log) != Some(true) {
        log.log(&format!("wake {name}: not running, trying wake/resume/start"));
        for (action, secs) in WAKE_ACTIONS {
            let out = instabox_action(paths, role, log, action, name, Duration::from_secs(secs));
            log.log(&format!(
                "wake {name}: instabox {action} rc={}{}",
                out.status,
                stderr_note(&out, 120)
            ));
            std::thread::sleep(WAKE_SETTLE);
            if machine_running_from_api(paths, role, log) == Some(true) {
                break;
            }
        }
    }

    let ready = || {
        machine_running_from_api(paths, role, log) == Some(true)
            && shell::ssh_reachable(&ssh_host, REACHABLE_TIMEOUT, &env)
    };
    let ok = wait_until(WAKE_ATTEMPTS, WAKE_POLL_INTERVAL, ready);
    if !ok {
        log.log(&format!("wake {name}: did not become running+ssh-reachable"));
    }
    ok
}

/// Stop a machine through the API. The account asked is the machine's own, so
/// a master stopping itself after a verified handover answers with its own key.
pub fn stop_machine(paths: &Paths, role: Role, log: &Logger) -> bool {
    let Some(name) = MachineRow::expected_name(role) else {
        log.log_error("stop", &format!("{} is not an Instabox machine", role.as_str()));
        return false;
    };
    let out = instabox_action(paths, role, log, "stop", name, STOP_TIMEOUT);
    log.log(&format!(
        "stop {name}: instabox stop rc={}{}",
        out.status,
        stderr_note(&out, 160)
    ));
    out.ok()
}

/// Poll `cond` up to `attempts` times, sleeping `interval` between them and
/// never after the last one: a wake that gives up should give up in the time it
/// said it would.
fn wait_until<F>(attempts: usize, interval: Duration, mut cond: F) -> bool
where
    F: FnMut() -> bool,
{
    for i in 0..attempts {
        if cond() {
            return true;
        }
        if i + 1 < attempts {
            std::thread::sleep(interval);
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::M1_NAME;
    use crate::config::M5_NAME;
    use std::cell::Cell;

    /// `2026-12-21T07:36:48Z` in microseconds — the instant the API timestamps
    /// in the clock tests name, so every expected number below is arithmetic on
    /// one fixed clock and no test depends on when it runs.
    const NOW: i64 = 1_797_838_608_000_000;
    const START_30S_AGO: &str = "2026-12-21T07:36:18Z";
    const START_5M_AGO: &str = "2026-12-21T07:31:48Z";
    const START_1H_AGO: &str = "2026-12-21T06:36:48Z";
    const START_LATER: &str = "2026-12-21T07:36:58Z";

    fn query(role: Role, answer: AccountAnswer) -> AccountQuery {
        let host = if role == Role::M1 { "ibssh_m1@ssh.instabox.sh" } else { "ibssh_m5@ssh.instabox.sh" };
        AccountQuery { role, ssh_host: host.to_string(), api_key: "k".into(), answer }
    }

    fn m1_json() -> String {
        format!(
            r#"[{{"name":"{M1_NAME}","state":"running","runStartedAt":"{START_5M_AGO}","maxRunMinutes":120,"autoSuspendAfterSeconds":1800}}]"#
        )
    }

    /// A row as the API would have produced it: a 120-minute cap, and the
    /// remaining time that cap and `started` leave.
    fn row(name: &str, state: &str, has_workspace: bool, started: Option<&str>) -> MachineRow {
        let elapsed = elapsed_seconds(started, NOW);
        let remaining = elapsed.map(|e| 120 * 60 - e);
        MachineRow {
            label: match name {
                M5_NAME => Role::M5,
                _ => Role::M1,
            },
            name: name.to_string(),
            state: state.to_string(),
            max_run_minutes: Some(120),
            run_started_at: started.map(|s| s.to_string()),
            elapsed_seconds: elapsed,
            remaining_seconds: remaining,
            auto_suspend_after_seconds: None,
            ssh_host: "host".to_string(),
            ssh_spec: ssh_spec_for("host"),
            has_workspace,
            source: "api".to_string(),
        }
    }

    fn probes(pairs: &[(&str, ProbeOutcome)]) -> BTreeMap<String, ProbeOutcome> {
        pairs.iter().map(|&(n, o)| (n.to_string(), o)).collect()
    }

    fn tmp_paths() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        (dir, paths)
    }

    fn silent_logger() -> Logger {
        Logger::silent()
    }

    #[test]
    fn a_realistic_listing_becomes_the_fields_the_service_acts_on() {
        let q = query(Role::M1, parse_listing(&m1_json()));
        let rows = rows_for_account(&q, NOW).unwrap();
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        assert_eq!(r.label, Role::M1);
        assert_eq!(r.name, M1_NAME);
        assert!(r.is_running());
        assert_eq!(r.max_run_minutes, Some(120));
        assert_eq!(r.run_started_at.as_deref(), Some(START_5M_AGO));
        assert_eq!(r.elapsed_seconds, Some(300));
        // 120 minutes of cap, five up: 115 minutes left.
        assert_eq!(r.remaining_seconds, Some(120 * 60 - 300));
        assert_eq!(r.auto_suspend_after_seconds, Some(1800));
        assert_eq!(r.ssh_spec, format!("-p {SSH_PORT} ibssh_m1@ssh.instabox.sh"));
        assert_eq!(r.source, "api");
        assert!(!r.has_workspace, "the workspace is annotated in a later pass");
    }

    #[test]
    fn a_listing_with_several_machines_keeps_only_the_owners() {
        let text = format!(
            r#"[{{"name":"{M5_NAME}","state":"running","runStartedAt":"{START_1H_AGO}"}},
               {{"name":"{M1_NAME}","state":"stopped"}},
               {{"state":"running"}}]"#
        );
        let q = query(Role::M1, parse_listing(&text));
        let rows = rows_for_account(&q, NOW).unwrap();
        assert_eq!(rows.len(), 1, "only this account's own machine is its row");
        assert_eq!(rows[0].name, M1_NAME);
        assert_eq!(rows[0].state, "stopped");
    }

    #[test]
    fn dash_and_null_run_times_are_none_not_zero() {
        let text = format!(
            r#"[{{"name":"{M1_NAME}","state":"stopped","runStartedAt":"-","maxRunMinutes":"-"}}]"#
        );
        let rows = rows_for_account(&query(Role::M1, parse_listing(&text)), NOW).unwrap();
        assert_eq!(rows[0].run_started_at, None);
        assert_eq!(rows[0].max_run_minutes, None);
        assert_eq!(rows[0].elapsed_seconds, None);
        assert_eq!(rows[0].remaining_seconds, None, "no cap and no start: no remaining");
    }

    #[test]
    fn missing_fields_default_to_unknown_and_no_limit() {
        let text = format!(r#"[{{"name":"{M1_NAME}"}}]"#);
        let rows = rows_for_account(&query(Role::M1, parse_listing(&text)), NOW).unwrap();
        assert_eq!(rows[0].state, STATE_UNKNOWN);
        assert_eq!(rows[0].auto_suspend_after_seconds, None);
        assert_eq!(rows[0].remaining_seconds, None);
    }

    #[test]
    fn elapsed_is_floored_and_never_negative() {
        assert_eq!(elapsed_seconds(Some(START_30S_AGO), NOW), Some(30));
        assert_eq!(elapsed_seconds(Some(START_LATER), NOW), Some(0), "a future start reads as zero");
        assert_eq!(elapsed_seconds(Some(START_1H_AGO), NOW), Some(3600));
        assert_eq!(elapsed_seconds(None, NOW), None);
        assert_eq!(elapsed_seconds(Some("-"), NOW), None);
        assert_eq!(elapsed_seconds(Some("garbage"), NOW), None);
    }

    #[test]
    fn remaining_is_the_cap_minus_the_elapsed_and_goes_negative_when_blown() {
        let text = format!(r#"[{{"name":"{M1_NAME}","state":"running","runStartedAt":"{START_30S_AGO}","maxRunMinutes":1}}]"#);
        let rows = rows_for_account(&query(Role::M1, parse_listing(&text)), NOW).unwrap();
        // A one minute cap, thirty seconds up: thirty seconds left …
        assert_eq!(rows[0].remaining_seconds, Some(30));

        let blown = format!(r#"[{{"name":"{M1_NAME}","state":"running","runStartedAt":"{START_5M_AGO}","maxRunMinutes":1}}]"#);
        let rows = rows_for_account(&query(Role::M1, parse_listing(&blown)), NOW).unwrap();
        // … and a five-minute-old run on the same cap is overdue, which is what
        // makes a handover due rather than merely near.
        assert_eq!(rows[0].remaining_seconds, Some(60 - 300));
    }

    #[test]
    fn an_account_that_could_not_be_asked_still_reports_its_box() {
        let rows = machine_rows(
            &[query(Role::M1, None), query(Role::M5, None)],
            NOW,
            true,
        );
        assert_eq!(rows.len(), 2, "neither box is hidden");
        for r in &rows {
            assert_eq!(r.state, STATE_UNKNOWN);
            assert_eq!(r.source, "api-error");
        }
        assert_eq!(rows[0].name, M1_NAME);
        assert_eq!(rows[1].name, M5_NAME);
        assert!(choose_master(&rows).is_none());
    }

    #[test]
    fn a_role_that_is_not_a_machine_produces_no_row() {
        let local = AccountQuery::new(Role::Local, "", "");
        let rows = machine_rows(&[local, query(Role::M1, parse_listing(&m1_json()))], NOW, true);
        assert_eq!(rows.len(), 1, "the local box is not an Instabox machine");
        assert_eq!(rows[0].label, Role::M1);
    }

    #[test]
    fn an_account_answering_without_its_own_name_is_reported_unknown() {
        // The reference dropped this account silently; the box must not vanish.
        let text = r#"[{"name":"renamed-box","state":"stopped"}]"#;
        let rows = machine_rows(&[query(Role::M1, parse_listing(text)), query(Role::M5, None)], NOW, true);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].state, STATE_UNKNOWN);
        assert_eq!(rows[1].state, STATE_UNKNOWN);
    }

    #[test]
    fn a_running_box_under_another_name_is_never_hidden() {
        // M1's account answers with a machine under an unexpected name that is
        // up, and M5 is down: the running box still reaches the output.
        let text = format!(r#"[{{"name":"renamed-box","state":"running","runStartedAt":"{START_30S_AGO}","maxRunMinutes":60}}]"#);
        let down = format!(r#"[{{"name":"{M5_NAME}","state":"stopped"}}]"#);
        let rows = machine_rows(
            &[query(Role::M1, parse_listing(&text)), query(Role::M5, parse_listing(&down))],
            NOW,
            true,
        );
        let found = rows.iter().find(|r| r.name == "renamed-box").expect("the running box is listed");
        assert_eq!(found.source, "api-fallback");
        assert!(found.is_running());
        assert_eq!(found.elapsed_seconds, Some(30));
        assert_eq!(found.remaining_seconds, Some(3600 - 30));
        assert_eq!(rows.len(), 3, "M1's own row (unknown) + M5's row + the running box");
        assert_eq!(rows[0].name, M1_NAME);
        assert_eq!(rows[1].name, M5_NAME);
    }

    #[test]
    fn the_fallback_only_runs_when_no_expected_machine_is_running() {
        let text = r#"[{"name":"renamed-box","state":"running"}]"#;
        let up = format!(r#"[{{"name":"{M1_NAME}","state":"running","runStartedAt":"{START_30S_AGO}"}}]"#);
        let rows = machine_rows(
            &[query(Role::M1, parse_listing(&up)), query(Role::M5, parse_listing(text))],
            NOW,
            false,
        );
        assert_eq!(rows.len(), 2, "both accounts still answer for their own machine");
        assert_eq!(rows[0].name, M1_NAME);
        assert_eq!(rows[1].name, M5_NAME);
        // M5's listing holds no machine under its own name, so it is reported
        // unknown — and with a master up, the running box beside it stays out.
        assert_eq!(rows[0].source, "api");
        assert_eq!(rows[1].source, "api-error");
        assert!(rows.iter().all(|r| r.name != "renamed-box"));

        // With the fallback on and a master already up, the odd machine is
        // still not dragged in: the fallback exists for a *hidden* box.
        let rows = machine_rows(
            &[query(Role::M1, parse_listing(&up)), query(Role::M5, parse_listing(text))],
            NOW,
            true,
        );
        assert!(rows.iter().all(|r| r.name != "renamed-box"), "one running box means no fallback");
    }

    #[test]
    fn a_live_workspace_beats_a_newer_run_start() {
        // M1's workspace is live but its run started an hour ago; M5 came up
        // five minutes ago with no workspace. The live workspace decides.
        let rows = vec![
            row(M1_NAME, STATE_RUNNING, true, Some(START_1H_AGO)),
            row(M5_NAME, STATE_RUNNING, false, Some(START_5M_AGO)),
        ];
        assert_eq!(choose_master(&rows).unwrap().name, M1_NAME);

        // Flip the workspace and the newer run takes over, from either order.
        let rows = vec![
            row(M1_NAME, STATE_RUNNING, false, Some(START_1H_AGO)),
            row(M5_NAME, STATE_RUNNING, true, Some(START_5M_AGO)),
        ];
        assert_eq!(choose_master(&rows).unwrap().name, M5_NAME);

        let other = vec![
            row(M5_NAME, STATE_RUNNING, true, Some(START_5M_AGO)),
            row(M1_NAME, STATE_RUNNING, false, Some(START_1H_AGO)),
        ];
        assert_eq!(choose_master(&other).unwrap().name, M5_NAME);
    }

    #[test]
    fn with_no_workspace_live_the_newest_run_wins() {
        let rows = vec![
            row(M1_NAME, STATE_RUNNING, false, Some(START_1H_AGO)),
            row(M5_NAME, STATE_RUNNING, false, Some(START_5M_AGO)),
        ];
        assert_eq!(choose_master(&rows).unwrap().name, M5_NAME);

        let other = vec![
            row(M5_NAME, STATE_RUNNING, false, Some(START_1H_AGO)),
            row(M1_NAME, STATE_RUNNING, false, Some(START_5M_AGO)),
        ];
        assert_eq!(choose_master(&other).unwrap().name, M1_NAME);
    }

    #[test]
    fn a_row_without_a_start_time_cannot_win_and_nothing_running_means_no_master() {
        let rows = vec![
            row(M1_NAME, STATE_RUNNING, false, None),
            row(M5_NAME, STATE_RUNNING, false, Some(START_1H_AGO)),
        ];
        assert_eq!(choose_master(&rows).unwrap().name, M5_NAME);

        let tied = vec![
            row(M1_NAME, STATE_RUNNING, false, None),
            row(M5_NAME, STATE_RUNNING, false, None),
        ];
        assert_eq!(choose_master(&tied).unwrap().name, M1_NAME, "equal keys keep account order");

        let asleep = vec![row(M1_NAME, "stopped", false, None), row(M5_NAME, "stopped", false, None)];
        assert!(choose_master(&asleep).is_none());
    }

    #[test]
    fn a_failed_probe_falls_back_to_the_reading_for_the_same_run() {
        let rows = vec![
            row(M1_NAME, STATE_RUNNING, false, Some(START_1H_AGO)),
            row(M5_NAME, STATE_RUNNING, false, Some(START_5M_AGO)),
        ];
        let mut cache = WorkspaceCache::new();
        cache.insert(
            M1_NAME,
            WorkspaceCacheEntry { run_started_at: Some(START_1H_AGO.to_string()), has_workspace: true },
        );

        let out = annotate_workspaces(
            &rows,
            None,
            false,
            &probes(&[(M1_NAME, ProbeOutcome::Failed), (M5_NAME, ProbeOutcome::Probed(false))]),
            &cache,
        );
        assert!(out.rows[0].has_workspace, "the cached reading holds master across an ssh blip");
        assert!(!out.rows[1].has_workspace);

        // The same run start, but the cache says "no workspace": nothing to hold.
        let mut stale = WorkspaceCache::new();
        stale.insert(
            M1_NAME,
            WorkspaceCacheEntry { run_started_at: Some(START_5M_AGO.to_string()), has_workspace: true },
        );
        let out = annotate_workspaces(&rows, None, false, &probes(&[(M1_NAME, ProbeOutcome::Failed)]), &stale);
        assert!(!out.rows[0].has_workspace, "a reading from another run is not this run's answer");
    }

    #[test]
    fn a_successful_probe_overrides_the_cache_and_is_persisted_when_it_changed() {
        let rows = vec![
            row(M1_NAME, STATE_RUNNING, false, Some(START_1H_AGO)),
            row(M5_NAME, STATE_RUNNING, false, Some(START_5M_AGO)),
        ];
        let mut cache = WorkspaceCache::new();
        cache.insert(
            M1_NAME,
            WorkspaceCacheEntry { run_started_at: Some(START_1H_AGO.to_string()), has_workspace: true },
        );
        let out = annotate_workspaces(
            &rows,
            None,
            false,
            &probes(&[(M1_NAME, ProbeOutcome::Probed(false)), (M5_NAME, ProbeOutcome::Probed(true))]),
            &cache,
        );
        assert!(!out.rows[0].has_workspace, "a live reading beats a cached one");
        assert!(out.changed);
        assert!(!out.cache.get(M1_NAME).unwrap().has_workspace);
        assert_eq!(out.cache.get(M5_NAME).unwrap().run_started_at.as_deref(), Some(START_5M_AGO));
    }

    #[test]
    fn this_bodys_own_row_is_read_here_and_not_over_ssh() {
        let rows = vec![
            row(M1_NAME, STATE_RUNNING, false, Some(START_1H_AGO)),
            row(M5_NAME, STATE_RUNNING, false, Some(START_5M_AGO)),
        ];
        // On M1: its own workspace is the local reading, whatever the probes say.
        let out = annotate_workspaces(
            &rows,
            Some(Role::M1),
            true,
            &probes(&[(M1_NAME, ProbeOutcome::Failed), (M5_NAME, ProbeOutcome::Probed(false))]),
            &WorkspaceCache::new(),
        );
        assert!(out.rows[0].has_workspace);
        assert!(!out.rows[1].has_workspace);

        // And a local "no" is an answer, not a fallback.
        let out = annotate_workspaces(
            &rows,
            Some(Role::M1),
            false,
            &probes(&[(M1_NAME, ProbeOutcome::Probed(true))]),
            &WorkspaceCache::new(),
        );
        assert!(!out.rows[0].has_workspace);
    }

    #[test]
    fn one_running_machine_is_not_probed_at_all() {
        let rows = vec![row(M1_NAME, STATE_RUNNING, false, Some(START_1H_AGO))];
        let mut cache = WorkspaceCache::new();
        cache.insert(
            M1_NAME,
            WorkspaceCacheEntry { run_started_at: Some(START_1H_AGO.to_string()), has_workspace: true },
        );
        let out = annotate_workspaces(&rows, None, false, &probes(&[(M1_NAME, ProbeOutcome::Failed)]), &cache);
        assert!(!out.rows[0].has_workspace, "nothing to choose between, so nothing probed");
        assert!(!out.changed);
        assert_eq!(out.cache, cache, "the cache is left as it was");
    }

    #[test]
    fn the_cache_keeps_only_what_is_running_and_survives_the_file() {
        let (_dir, paths) = tmp_paths();
        let mut cache = WorkspaceCache::new();
        cache.insert(
            M1_NAME,
            WorkspaceCacheEntry { run_started_at: Some(START_1H_AGO.to_string()), has_workspace: true },
        );
        cache.insert(
            M5_NAME,
            WorkspaceCacheEntry { run_started_at: Some(START_5M_AGO.to_string()), has_workspace: false },
        );
        cache.keep_only(&[M1_NAME]);
        assert_eq!(cache.len(), 1);
        assert!(save_workspace_cache(&paths, &cache));

        let back = load_workspace_cache(&paths);
        assert_eq!(back, cache);
        assert_eq!(back.for_run(M1_NAME, Some(START_1H_AGO)), Some(true));
        assert_eq!(back.for_run(M1_NAME, Some(START_5M_AGO)), None, "a different run is not the same answer");

        // A state directory that was cleared, or a corrupt file, is an empty
        // cache rather than a crash.
        std::fs::write(paths.state_dir.join(WORKSPACE_CACHE_FILE), "not json").unwrap();
        assert!(load_workspace_cache(&paths).is_empty());
    }

    #[test]
    fn the_session_is_a_whole_word_and_exited_sessions_do_not_count() {
        assert!(session_active_in_output(&format!("{SESSION} 0 sessions\n")));
        assert!(session_active_in_output(&format!("other\n{SESSION} 2 sessions (locked)\n")));
        assert!(session_active_in_output(&format!("{SESSION} (EXITED)\n{SESSION} 1 sessions\n")));
        assert!(!session_active_in_output(&format!("{SESSION}-copy 1 sessions\n")));
        assert!(!session_active_in_output(&format!("{SESSION} (EXITED)\n")));
        assert!(!session_active_in_output(""));
    }

    #[test]
    fn the_remote_probe_asks_for_the_session_and_the_exit_status_maps_to_an_answer() {
        let cmd = remote_probe_command();
        assert!(cmd.contains("zellij list-sessions -n"), "{cmd}");
        assert!(cmd.contains("grep -v EXITED"), "{cmd}");
        assert!(cmd.contains(&format!("grep -qw {}", shell::sh_quote(SESSION))), "{cmd}");

        assert_eq!(ProbeOutcome::from_exit_status(0), ProbeOutcome::Probed(true));
        assert_eq!(ProbeOutcome::from_exit_status(1), ProbeOutcome::Probed(false));
        assert_eq!(ProbeOutcome::from_exit_status(255), ProbeOutcome::Failed);
        assert_eq!(ProbeOutcome::from_exit_status(-1), ProbeOutcome::Failed);
        assert_eq!(ProbeOutcome::Failed.answer(), None);
    }

    #[test]
    fn the_summary_line_names_state_remaining_and_the_cap() {
        assert_eq!(master_summary_line(None), "no Instabox master running");
        let m = row(M1_NAME, STATE_RUNNING, true, Some(START_5M_AGO));
        let line = master_summary_line(Some(&m));
        assert!(line.starts_with(M1_NAME), "{line}");
        assert!(line.contains("state=running"), "{line}");
        assert!(line.contains("workspace=yes"), "{line}");
        assert!(line.contains("remaining=115m00s"), "{line}");
        assert!(line.contains("maxRun=120m"), "{line}");

        let mut overdue = m.clone();
        overdue.remaining_seconds = Some(-91);
        assert!(master_summary_line(Some(&overdue)).contains("-1m31s OVERDUE"));
        let mut unknown = m.clone();
        unknown.remaining_seconds = None;
        unknown.max_run_minutes = None;
        unknown.run_started_at = None;
        assert!(master_summary_line(Some(&unknown)).contains("remaining=? | maxRun=none | runStartedAt=never"));
    }

    #[test]
    fn a_master_change_is_logged_once_not_every_tick() {
        let (_dir, paths) = tmp_paths();
        let log = Logger::new(paths.log_file.clone(), "M1", true);
        let mut tracker = MasterChangeTracker::new();

        let m = row(M1_NAME, STATE_RUNNING, false, Some(START_5M_AGO));
        assert!(tracker.observe(&log, Some(&m)).is_some());
        assert!(tracker.observe(&log, Some(&m)).is_none(), "the same master is not logged twice");

        let mut with_workspace = m.clone();
        with_workspace.has_workspace = true;
        assert!(tracker.observe(&log, Some(&with_workspace)).is_some(), "a workspace appearing is a change");
        assert!(tracker.observe(&log, None).is_some(), "losing the master is a change");
        assert!(tracker.observe(&log, None).is_none());

        let text = std::fs::read_to_string(paths.log_file).unwrap();
        assert_eq!(text.lines().count(), 3);
        assert!(text.contains("master: no Instabox master running"));
    }

    #[test]
    fn the_polling_gives_up_after_its_attempts_and_never_sleeps_past_the_last() {
        let calls = Cell::new(0usize);
        let ok = wait_until(3, Duration::ZERO, || {
            calls.set(calls.get() + 1);
            calls.get() >= 2
        });
        assert!(ok);
        assert_eq!(calls.get(), 2);

        let calls = Cell::new(0usize);
        let ok = wait_until(2, Duration::ZERO, || {
            calls.set(calls.get() + 1);
            false
        });
        assert!(!ok);
        assert_eq!(calls.get(), 2, "exactly the stated attempts, no extra");

        assert!(!wait_until(0, Duration::ZERO, || true), "zero attempts ask nothing and give up");
    }

    #[test]
    fn listing_parsing_rejects_everything_that_is_not_an_array_of_machines() {
        assert_eq!(parse_listing("[]"), Some(Vec::new()));
        assert!(parse_listing("").is_none());
        assert!(parse_listing("   ").is_none());
        assert!(parse_listing("not json at all").is_none());
        assert!(parse_listing(r#"{"name":"x"}"#).is_none(), "an object is not a listing");
        assert_eq!(parse_listing(&format!(r#"[{{"name":"{M1_NAME}"}}]"#)).map(|v| v.len()), Some(1));
    }

    #[test]
    fn without_a_key_nothing_is_asked_and_the_box_reads_as_unknown() {
        // Hermetic end to end: a home with no `~/.zshrc` has no API key, so
        // `get_master_state` runs no `instabox` at all, probes no workspace (no
        // machine is running) and still reports both boxes.
        let (_dir, paths) = tmp_paths();
        paths.ensure_dirs();
        let log = silent_logger();
        let state = get_master_state(&paths, Role::M1, &log);
        assert_eq!(state.rows.len(), 2);
        assert_eq!(state.master, None);
        assert!(state.rows.iter().all(|r| r.state == STATE_UNKNOWN && r.source == "api-error"));
        assert_eq!(state.row_for(Role::M5).map(|r| r.name.as_str()), Some(M5_NAME));
        assert_eq!(state.summary(), "no Instabox master running");
        // The state directory holds no cache: nothing was probed, so nothing to
        // remember.
        assert!(!paths.state_dir.join(WORKSPACE_CACHE_FILE).exists());
    }

    #[test]
    fn an_action_without_a_key_is_refused_here_not_sent_to_a_missing_cli() {
        let (_dir, paths) = tmp_paths();
        paths.ensure_dirs();
        let log = silent_logger();
        let cmd = instabox_action(&paths, Role::M1, &log, "wake", M1_NAME, Duration::from_secs(1));
        assert_eq!(cmd.status, 1);
        assert!(cmd.stderr_trimmed().contains("missing API key"), "{}", cmd.stderr_trimmed());

        // Stopping and waking the local box is refused by name, not attempted.
        assert!(!stop_machine(&paths, Role::Local, &log));
        assert!(machine_running_from_api(&paths, Role::Local, &log).is_none());
    }
}