//! classify.rs — the detectors that turn an artifact into a failure class.
//!
//! The classifier is the registry's read side: it takes an adapter, an
//! artifact and the host, and answers *what is wrong*, or `None` when the
//! artifact is whole. It is deliberately **not** a `match` on the class — a
//! match is how a registry becomes a switch statement, and with 14 classes
//! that switch would have 13 empty arms.
//!
//! Instead it is a sequence of detectors, each a pure predicate over
//! on-disk bytes or a recorded class. Each either fires or does not; the first
//! to fire names the class, and the repair side reads the class's verb from
//! `registry::verbs()`. That separation is what lets a new class land as a
//! new detector plus a new verb, without touching any other class.
//!
//! Contract: `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md` §1, and
//! `rust/verify/research/RECOVERY-REMAINING-CLASSES.md` for the 13 remaining.

use std::fs;
use std::path::Path;

use crate::recovery::adapters::{Artifact, Shape};
use crate::recovery::registry::FailureClass;

/// One detector: does this artifact exhibit this class?
///
/// A detector is pure over its inputs — it reads the disk or a recorded class,
/// and it never writes. That is what keeps the classifier safe to run on every
/// pass of the daemon's sweep, and what keeps a future class's detector from
/// accidentally repairing something while looking for it.
type Detector = fn(&Artifact, &str, &Probe) -> Option<FailureClass>;

/// The detectors, in the order the design runs them.
///
/// The order matters where two classes can describe the same bytes. A stale lock
/// is `LOCK-HELD` and not the class whose verb the lock would have refused, so
/// the liveness probe runs first.
///
/// After it, the artifact's **own** bytes are examined before the directory
/// around it. [`detect_partial_write`] and [`detect_stale_backup`] both scan the
/// artifact's siblings, and a `.tmp` belonging to some other write says nothing
/// about this artifact: with the sibling scans first, a genuinely corrupt config
/// sitting beside any unrelated temp was reported `PARTIAL-WRITE` — neither
/// named corrupt nor repaired. The design's §1 rule that a *truncated* file is
/// `PARTIAL-WRITE` rather than `CONFIG-CORRUPT` still holds, because
/// [`detect_config_corrupt`] declines a truncated tail itself and the debris
/// detector names it one place later.
///
/// And the classes with a *verb* are checked before the detect-only ones, because
/// a class that carries a licence is the one whose repair the operator can act on
/// without being asked.
///
/// Every one of the fourteen classes appears here. An adapter that declares none
/// of a detector's evidence answers `None` for it, which is how a client that
/// cannot exhibit a class is never flagged for it.
const DETECTORS: &[Detector] = &[
    detect_lock_held,
    detect_config_corrupt,
    detect_partial_write,
    detect_stale_backup,
    detect_schema_drift,
    detect_state_loss,
    detect_session_db_corrupt,
    detect_credential_invalid,
    detect_plugin_mcp_broken,
    detect_trust_approval_loss,
    detect_provider_endpoint_dead,
    detect_env_config_invalid,
    detect_path_relocated,
    detect_provider_quota_exhausted,
];

/// A recorded provider response, the only evidence `PROVIDER-QUOTA-EXHAUSTED`,
/// `CREDENTIAL-INVALID` and `PROVIDER-ENDPOINT-DEAD` may be decided from.
///
/// The tool never places a call to produce one: a quota test is the operator's
/// named manual case, and a live probe of a dead endpoint would clear the two
/// families that answer 200 while every model call fails.
#[derive(Clone, Debug, Default)]
pub struct Recorded {
    pub status: u16,
    /// The client's own error code, when it names one.
    pub code: String,
    /// The response headers, lowercased by the caller.
    pub headers: Vec<(String, String)>,
    /// The body, which a 429's overage status rides inside.
    pub body: String,
}

impl Recorded {
    /// A recorded response with a status and nothing else.
    pub fn status(status: u16) -> Self {
        Recorded {
            status,
            ..Recorded::default()
        }
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// What a detector reads besides the artifact's own bytes.
///
/// The environment, the PATH a stdio command must resolve on, a recorded
/// provider response and the session store behind a DB are all *inputs*, so a
/// detector stays a pure function of them and a test can supply each without
/// touching the host machine's own state.
#[derive(Clone, Debug, Default)]
pub struct Probe {
    /// The `PATH` a stdio command is resolved against.
    pub path_env: String,
    /// The environment, as `NAME=value` pairs.
    pub env: Vec<(String, String)>,
    /// A recorded provider response, when the sweep has one.
    pub recorded: Option<Recorded>,
    /// The client's own lock file, when the adapter names one.
    pub lock_path: String,
    /// The holder pid a lock names, when it names one. A caller that has none
    /// leaves it `None` — as [`Probe::live`] does, since no sweep reads a
    /// client's lock — and `detect_lock_held` then reads the pid the lock file
    /// writes into itself.
    pub lock_holder: Option<u32>,
    /// The session store behind a `sqlite` artifact, when the caller opened one.
    pub session_store: Option<crate::recovery::runner::SessionHandle>,
}

impl Probe {
    /// A probe carrying the host's own environment.
    pub fn live() -> Self {
        Probe {
            path_env: std::env::var("PATH").unwrap_or_default(),
            env: std::env::vars().collect(),
            ..Probe::default()
        }
    }

    /// An empty probe, so a caller that has nothing to say can say it.
    pub fn bare() -> Self {
        Probe::default()
    }

    /// The value an environment variable is set to, or `None` when it is unset
    /// or set to the empty string (which most clients treat as unset).
    pub fn env_value(&self, name: &str) -> Option<&str> {
        self.env
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .filter(|value| !value.is_empty())
    }

    /// A recorded response, if the sweep has one.
    pub fn recorded(&self) -> Option<&Recorded> {
        self.recorded.as_ref()
    }

    /// Whether a stdio command resolves on the client's documented PATH order.
    ///
    /// A PATH walk, never a spawn: resolving a command is the detector's job,
    /// and running it is not. A bare command with no `/` is resolved against
    /// every `PATH` entry; anything with a separator is a path the tool checks
    /// for existence without searching.
    pub fn command_resolves(&self, command: &str) -> bool {
        let command = command.trim();
        if command.is_empty() {
            return false;
        }
        let as_path = Path::new(command);
        if as_path.components().count() > 1 {
            return as_path.is_file();
        }
        for entry in self.path_env.split(':') {
            if entry.is_empty() {
                continue;
            }
            if Path::new(entry).join(command).is_file() {
                return true;
            }
        }
        false
    }

    /// Whether a remote URL parses: a scheme and a host, which is the whole shape
    /// a `url`/`uri`/`serverUrl` entry carries.
    pub fn url_parses(url: &str) -> bool {
        let Some((scheme, rest)) = url.trim().split_once("://") else {
            return false;
        };
        if scheme.is_empty() {
            return false;
        }
        let authority = rest.split('/').next().unwrap_or("");
        let host = authority.rsplit('@').next().unwrap_or(authority);
        !host.split(':').next().unwrap_or("").is_empty()
    }
}

/// What is wrong with this artifact, or `None` when it is whole.
///
/// The default probe is the host's own environment, so the runner's call site
/// reads as the question it is asking; a test passes its own.
pub fn classify(artifact: &Artifact, home: &str) -> Option<FailureClass> {
    classify_with(artifact, home, &Probe::live())
}

/// The classifier, with the caller's evidence.
pub fn classify_with(artifact: &Artifact, home: &str, probe: &Probe) -> Option<FailureClass> {
    for detector in DETECTORS {
        if let Some(class) = detector(artifact, home, probe) {
            return Some(class);
        }
    }
    None
}

/// `CONFIG-CORRUPT`: the artifact exists and does not parse under the adapter's
/// declared shape, or it parses but its top level is not that shape.
///
/// This is the semantic check a client's own validator lacks. Chatbox's
/// `checkConfigValid` is JSON parseability only, so a config whose top level is
/// an array or a string passes the client and breaks every later read — "it
/// parses" is not "it is whole" (design §1, and claude-code's two-tier
/// settings behaviour is the cited reason).
fn detect_config_corrupt(artifact: &Artifact, _home: &str, _probe: &Probe) -> Option<FailureClass> {
    let whole = match artifact.shape {
        Shape::Json => crate::recovery::json_is_whole,
        Shape::Jsonc => crate::recovery::jsonc_is_whole,
        Shape::Toml => crate::recovery::shape::toml_is_whole,
        // `Shape::Yaml` used to fall into `_ => return None`, so every artifact
        // that declares it — continue's `config.yaml`, goose's, aider's two,
        // warp's model routers — was never examined at all, and a `config.yaml`
        // that will not parse read as whole. The reader already exists:
        // [`crate::recovery::adapters::yaml_is_whole`] is the same "it parses,
        // *and* its top level is the mapping the client reads" check the three
        // arms above make under their own grammar.
        //
        // What this arm condemns is a document no YAML reader takes — an
        // unterminated flow collection, an indentation the grammar rejects, a
        // root that is not a mapping — and those fail under 1.1 exactly as they
        // fail under 1.2. The divergence [`Artifact::yaml_1_2`] warns about is a
        // *reinterpretation* of a scalar that parses either way (`yes` read as
        // the string rather than the boolean), which is `SCHEMA-DRIFT`'s
        // question and never a corruption report from here.
        Shape::Yaml => crate::recovery::adapters::yaml_is_whole,
        _ => return None,
    };
    let bytes = fs::read(&artifact.path).ok()?;
    // An absent or empty artifact is the client's own "nothing configured yet"
    // state, not corruption.
    if bytes.is_empty() || whole(&bytes) {
        return None;
    }
    // A truncated tail is PARTIAL-WRITE's case, and the design's §1 keeps it
    // there even though this detector now runs first: a file that simply stops
    // is declined here so `detect_partial_write`, one place later, names it.
    if artifact_is_truncated(artifact, &bytes) {
        return None;
    }
    Some(FailureClass::ConfigCorrupt)
}

/// `LOCK-HELD`: a lock the client documents exists and its holder is not alive.
///
/// The liveness probe is the detector's whole content, and it is host-bound:
/// `pid == 0` or a probe the host cannot run answers "alive", because condemning
/// a live holder is the failure this class exists to avoid. A repair takes the
/// tool's **own** advisory lock and refuses when a live holder exists; a stale
/// client lock is never deleted.
///
/// The holder comes from the caller when the caller has one, and from the lock
/// file's own body otherwise — see [`pid_named_by`]. Without that second source
/// the detector could only ever fire in a test: `Probe::live()` builds with
/// `..Probe::default()`, so no production sweep filled `lock_holder`, and
/// `let holder = probe.lock_holder?;` returned `None` before the liveness probe
/// was ever reached.
fn detect_lock_held(artifact: &Artifact, _home: &str, probe: &Probe) -> Option<FailureClass> {
    // A caller may supply the discovered lock directly. Otherwise the
    // adapter's declaration says this artifact has a client lock at all, and
    // the conventional sibling is the only path we may infer from it.
    let declared_lock;
    let lock_path = if probe.lock_path.is_empty() {
        artifact.lock_name?;
        let name = Path::new(&artifact.path).file_name()?;
        declared_lock = artifact
            .parent()?
            .join(format!("{}.lock", name.to_string_lossy()));
        declared_lock.as_path()
    } else {
        Path::new(&probe.lock_path)
    };
    // No lock present is skipped, not failed: an absent lock is the healthy case.
    if !lock_path.exists() {
        return None;
    }
    // The holder the evidence names, from whichever source has one. A lock that
    // names no pid is left unjudged rather than condemned.
    let holder = match probe.lock_holder {
        Some(holder) => Some(holder),
        None => pid_named_by(lock_path),
    }?;
    if holder == 0 || pid_alive(holder) {
        return None;
    }
    Some(FailureClass::LockHeld)
}

/// The pid a lock file names, when its whole body is one.
///
/// The clients that document a lock write the holder's pid into it and nothing
/// else, so a body that is exactly digits is that pid and nothing else is
/// searched for one: a JSON envelope, a namespaced key or an empty file names no
/// pid, and guessing one is how a live holder gets condemned.
///
/// The range check is the same caution in numbers. The kernel's default
/// `pid_max` is 4194304, so a body holding a larger number is a timestamp, a
/// counter or a version — not a pid — and is refused rather than probed.
fn pid_named_by(lock: &Path) -> Option<u32> {
    let body = fs::read_to_string(lock).ok()?;
    let trimmed = body.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let holder: u32 = trimmed.parse().ok()?;
    (holder > 0 && holder < 4_194_304).then_some(holder)
}

/// Whether a process is alive on this host.
///
/// A `kill(pid, 0)` in spirit: on Linux `/proc/<pid>` exists exactly while a
/// process does. Off Linux there is no portable, dependency-free probe, so the
/// answer is "alive" — the conservative direction, since reporting a live holder
/// as dead is the mistake that would tempt a repair into deleting it.
fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return true;
    }
    #[cfg(target_os = "linux")]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        true
    }
}

/// `PARTIAL-WRITE`: the file is truncated, or a staging temp matching the
/// client's own temp pattern sits beside it.
fn detect_partial_write(artifact: &Artifact, _home: &str, _probe: &Probe) -> Option<FailureClass> {
    let bytes = match fs::read(&artifact.path) {
        Ok(bytes) => bytes,
        Err(_) => return None,
    };
    if bytes.is_empty() {
        return None;
    }
    if artifact_is_truncated(artifact, &bytes) {
        return Some(FailureClass::PartialWrite);
    }
    // A leftover staging temp is debris: never itself a restore source, and the
    // detector reports it rather than sweeping it. The client's own glob is the
    // adapter's to name; this port reports any `.tmp`/`.new` sibling beside the
    // artifact, which is the shape every atomic writer in the corpus leaves.
    let parent = Path::new(&artifact.path).parent()?;
    let name = Path::new(&artifact.path)
        .file_name()?
        .to_string_lossy()
        .into_owned();
    for sibling in fs::read_dir(parent).ok()? {
        let Ok(entry) = sibling else { continue };
        let sibling_name = entry.file_name().to_string_lossy().into_owned();
        if sibling_name == name || sibling_name.ends_with(".bak") {
            continue;
        }
        if sibling_name.ends_with(".tmp") || sibling_name.ends_with(".new") {
            return Some(FailureClass::PartialWrite);
        }
    }
    None
}

/// `STALE-BACKUP`: a backup matching the client's own pattern is older than its
/// retention window, or is a single generation a newer write may have
/// overwritten.
///
/// This is the second class with an automatic licence (design §4), and the
/// licence is the client's own retention rule — never a prune the tool invented.
fn detect_stale_backup(artifact: &Artifact, _home: &str, _probe: &Probe) -> Option<FailureClass> {
    let backups = artifact.backups.as_ref()?;
    if !backups.owned {
        return None;
    }
    let parent = Path::new(&artifact.path).parent()?;
    let retention = std::time::Duration::from_secs(30 * 24 * 60 * 60);
    let cutoff = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs()
        .saturating_sub(retention.as_secs());
    for entry in fs::read_dir(parent).ok()? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if !crate::recovery::adapters::matches_backup_pattern(&name, backups.pattern) {
            continue;
        }
        // One sibling the tool cannot stat is *that sibling's* problem. These
        // were `.ok()?` inside the loop of a function returning
        // `Option<FailureClass>`, so a single unreadable entry returned `None`
        // for the whole directory and suppressed the finding for every other
        // backup beside it — the one class in the corpus whose licence is the
        // client's own retention rule went silent on a broken sibling.
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        // Only a regular file is a backup. A directory whose name matches the
        // pattern is aged by whatever moved into it last, and the client's own
        // prune refuses it for the same reason (chatbox's third safety
        // condition: "the target is not a regular file").
        if !meta.is_file() {
            continue;
        }
        let Ok(modified) = meta.modified() else {
            continue;
        };
        let Ok(elapsed) = modified.duration_since(std::time::UNIX_EPOCH) else {
            continue;
        };
        if elapsed.as_secs() < cutoff {
            return Some(FailureClass::StaleBackup);
        }
    }
    None
}

/// `SCHEMA-DRIFT`: it parses, but a version marker is stale, a legacy key shape
/// is present, or a one-time migration marker is absent or present-but-failed.
///
/// The parse here is the *tolerant* parse that distinguishes this class from
/// `CONFIG-CORRUPT`: "a *semantic* failure is never `CONFIG-CORRUPT`". The
/// detector never re-runs a migration and never deletes the legacy file the
/// migration left — it names the exact keys and the migration the client would
/// run, and that is the whole verb.
fn detect_schema_drift(artifact: &Artifact, _home: &str, _probe: &Probe) -> Option<FailureClass> {
    let facts = artifact.schema.as_ref()?;
    let doc = artifact_json_document(artifact)?;
    for key in facts.version_keys {
        // A marker the client has not written yet is not drift: the "absent"
        // arm is the migration marker below, which the client always writes.
        if let Some(found) = json_string_field(&doc, key)
            && found != facts.current_version
        {
            return Some(FailureClass::SchemaDrift);
        }
    }
    for key in facts.legacy_keys {
        if json_key_present(&doc, key) {
            return Some(FailureClass::SchemaDrift);
        }
    }
    if let Some(marker) = facts.migration_marker {
        let parent = artifact.parent()?;
        let marker_path = parent.join(marker);
        let present = marker_path.exists();
        // `marker_required` is the adapter's statement that the client writes
        // the marker before it can read the config, so a missing one is a
        // finding. A marker that is present but empty is the "present-but-failed"
        // case: the callback logged a failure and the marker says it never
        // reruns, so the migration must be applied by hand.
        if facts.marker_required && !present {
            return Some(FailureClass::SchemaDrift);
        }
        if present && marker_path.metadata().is_ok_and(|meta| meta.len() == 0) {
            return Some(FailureClass::SchemaDrift);
        }
    }
    None
}

/// `STATE-LOSS`: a session or history file fell out of the client's own
/// retention window, or a documented one-way state is missing.
///
/// The window is read from the adapter, which quotes the setting that names it,
/// so the report carries the client's effective value rather than the tool's
/// guess. The detector never prunes, never restores wholesale and never triggers
/// a one-way revert: deleting or restoring any of these is the documented
/// destructive act a recovery must never perform.
fn detect_state_loss(artifact: &Artifact, _home: &str, _probe: &Probe) -> Option<FailureClass> {
    // The number alone is not an attributable policy: the setting is the
    // evidence the report must quote, so an incomplete declaration is not a
    // licence to condemn a store by age.
    let window = artifact.retention_days?;
    if artifact.retention_setting?.trim().is_empty() {
        return None;
    }
    // Nor is the number a licence to age *any* file the window happens to be
    // declared on. The window is a policy over the client's transcripts, and the
    // mtime of a configuration file is the operator's last edit — nothing about
    // the store. See [`retention_names_a_store`].
    if !retention_names_a_store(artifact) {
        return None;
    }
    let path = Path::new(&artifact.path);
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    let age = std::time::SystemTime::now()
        .duration_since(modified)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let window_secs = window.saturating_mul(86_400);
    if age >= window_secs {
        return Some(FailureClass::StateLoss);
    }
    None
}

/// Whether the artifact is the session/history store a retention window is
/// *about*, rather than the file that merely carries the setting naming it.
///
/// How this was decided: the record has no role field, so the role is the
/// artifact's own `id`, which is the one place a registry record names what it
/// is. Five artifacts declare `retention_days: Some(30)`, and three of them are
/// configuration — claude-code's, gemini-cli's and tabnine's `settings`, because
/// that is where `cleanupPeriodDays` and `general.sessionRetention.maxAge` are
/// *written*. Their mtime says when the operator last edited a settings file,
/// never when a transcript aged out, so ageing them reported `STATE-LOSS` on any
/// install that had not touched its settings in a month. The two that name a
/// store — jan's `threads` and cursor's `reverts` — are the ones the client's
/// own policy deletes.
///
/// It is an allowlist of store roles rather than a blacklist of config roles on
/// purpose: `STATE-LOSS` carries no verb and its whole output is a report, so a
/// role the registry has not named yet stays silent instead of being condemned
/// by an mtime that was never about it. The cost is a missed report for a future
/// store under a new name, which is the direction this crate always takes when
/// evidence is thin — and the fix for that is an adapter declaring the role, not
/// this detector guessing at it.
fn retention_names_a_store(artifact: &Artifact) -> bool {
    matches!(
        artifact.id,
        "sessions"
            | "session"
            | "history"
            | "transcripts"
            | "transcript"
            | "threads"
            | "thread"
            | "reverts"
            | "revert"
            | "checkpoints"
            | "checkpoint"
    )
}

/// `SESSION-DB-CORRUPT`: a session store exists and its header is wrong, its
/// integrity check reports errors, it is locked, or its rows carry content that
/// makes a provider reject the request.
///
/// The only admitted data-plane repair is the compare-and-swap row UPDATE
/// `mediafix.rs` already uses, and only for crush.db content: no rebuild, no
/// delete, no rewrite from rows. The other six clients' stores are reported with
/// their own error code and never repaired.
fn detect_session_db_corrupt(
    artifact: &Artifact,
    _home: &str,
    probe: &Probe,
) -> Option<FailureClass> {
    if !matches!(artifact.shape, Shape::Sqlite) {
        return None;
    }
    // A client's own data-inconsistency code is direct evidence even when the
    // store is locked and its header cannot be read. Match only the code this
    // artifact declares: another client's taxonomy proves nothing here.
    if let Some(expected) = artifact.db_error_code
        && let Some(recorded) = probe.recorded()
        && (recorded.code.eq_ignore_ascii_case(expected) || recorded.body.contains(expected))
    {
        return Some(FailureClass::SessionDbCorrupt);
    }
    let path = Path::new(&artifact.path);
    let mut handle = match fs::File::open(path) {
        Ok(handle) => handle,
        Err(_) => return None,
    };
    use std::io::Read;
    let mut header = [0u8; 16];
    if handle.read_exact(&mut header).is_err() {
        // Too short to be a database at all.
        return Some(FailureClass::SessionDbCorrupt);
    }
    // The header is the client's own file format's magic: a store whose first
    // sixteen bytes are not this is not a store, and rebuilding one from rows is
    // the direction this class forbids.
    if &header != b"SQLite format 3\0" {
        return Some(FailureClass::SessionDbCorrupt);
    }
    // The row-level arm: content that makes a provider reject the request. It
    // only runs where the caller opened a store, because a DB the tool cannot
    // read is reported, never rebuilt.
    let store = probe.session_store.as_ref()?;
    let stores: &[&dyn crate::mediafix::SessionStore] = &[store.as_ref()];
    if rows_carry_provider_rejections(stores) {
        return Some(FailureClass::SessionDbCorrupt);
    }
    None
}

/// Whether any session in the stores carries content a provider rejects.
///
/// The two predicates are `mediafix`'s own, so the detector and the repair agree
/// on what is wrong: an oversized base64 media blob past the fixer's threshold,
/// and a C0 control byte that makes NVIDIA NIM reject the whole request with 422.
fn rows_carry_provider_rejections(stores: &[&dyn crate::mediafix::SessionStore]) -> bool {
    for store in stores {
        let Ok(sessions) = store.sessions() else {
            continue;
        };
        for session in sessions {
            let mut found = false;
            let _ = store.plan_rows(&session.id, &mut |_id, parts| {
                if crate::mediafix::matches_media_candidate_predicate(parts)
                    || crate::mediafix::matches_control_escape_predicate(parts)
                {
                    found = true;
                }
                Ok(())
            });
            if found {
                return true;
            }
        }
    }
    false
}

/// `CREDENTIAL-INVALID`: the credential artifact is present but empty, a declared
/// key holds an empty value, or a recorded 401/403/auth-denial exists — the last
/// of those read against a credential artifact only, never against every artifact
/// the client owns.
///
/// Recorded evidence only, never a live probe. The verb is none: the tool never
/// writes, copies or migrates a credential, and never blanks an IDE property to
/// make a client start — warp's "credentials and OAuth state are never copied"
/// and codeium's property-blanking rule are the two cited reasons.
fn detect_credential_invalid(
    artifact: &Artifact,
    _home: &str,
    probe: &Probe,
) -> Option<FailureClass> {
    // The recorded arm runs before the shape gate below, and that order is the
    // whole point. A recorded 401 or 403 is evidence about the *account*, and the
    // clients whose credential the tool cannot open — VS Code's secret storage,
    // a keychain entry, an encrypted blob, a JSONC or IDE-property settings file
    // holding a key — are precisely the ones a recorded denial exists to catch.
    // Gated on shape first, this branch was reachable only for a
    // `SecretStore`/`KeychainEntry` artifact, so Cody, jetbrains-ai and
    // llm-vscode never got here at all.
    //
    // It is scoped to the artifact that *is* the credential, though. Sitting
    // above every gate with no scope at all, one recorded denial made **every**
    // artifact of that client report `CREDENTIAL-INVALID` — the config file, the
    // session database, the lock — so the report never named the store the
    // operator has to re-authenticate. The scope is the artifact's declared
    // credential role: a surface the host owns and the tool may only report
    // (`SecretStore`, `KeychainEntry`, `IdeProperty`, `GuiHeld`), or a record
    // that names the keys an empty value condemns. That keeps the surfaces the
    // paragraph above is about in reach — jetbrains-ai's GUI-held store, Cody's
    // JetBrains property, codeium's and llm-vscode's key, librechat's and
    // wave's config, which declare their key names — and drops the plain config
    // and database artifacts that hold no credential fact at all.
    //
    // A 404 is `PROVIDER-ENDPOINT-DEAD` and must never share this branch, so
    // only the auth classes are read here; and a body that says "quota" is a
    // spend limit wearing an auth code's clothes, which belongs to
    // `detect_provider_quota_exhausted` rather than to a credential.
    let credential_surface = matches!(
        artifact.shape,
        Shape::SecretStore | Shape::KeychainEntry | Shape::IdeProperty | Shape::GuiHeld
    ) || !artifact.credential_keys.is_empty();
    if credential_surface
        && let Some(recorded) = probe.recorded()
        && matches!(recorded.status, 401 | 403)
        && !recorded.body.to_ascii_lowercase().contains("quota")
    {
        return Some(FailureClass::CredentialInvalid);
    }
    // Everything below reads the artifact's own bytes, so it applies only to a
    // shape the tool may open.
    if !matches!(artifact.shape, Shape::SecretStore | Shape::KeychainEntry) {
        return None;
    }
    // The read returns early when the artifact cannot be read at all, which is
    // why the recorded arm above cannot sit here: it would inherit this
    // early return and stay blind to every credential outside a file.
    let bytes = fs::read(&artifact.path).ok()?;
    if bytes.is_empty() {
        // An empty store is indistinguishable from being logged out, which is
        // cline's documented shape and the reason this is a finding.
        return Some(FailureClass::CredentialInvalid);
    }
    if let Ok(text) = std::str::from_utf8(&bytes) {
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            if artifact.credential_keys.contains(&name.trim()) && value.trim().is_empty() {
                return Some(FailureClass::CredentialInvalid);
            }
        }
    }
    if let Some(doc) = artifact_json_document(artifact) {
        for key in artifact.credential_keys {
            if json_string_field(&doc, key).is_some_and(|value| value.trim().is_empty()) {
                return Some(FailureClass::CredentialInvalid);
            }
        }
    }
    None
}

/// `TRUST-APPROVAL-LOSS`: the trust artifact is missing, the fingerprint it binds
/// no longer matches the transport config, or a class of approval the client
/// documents as not-restored-on-resume is absent.
///
/// The verb is none: the tool never re-grants and never copies a trust marker
/// between scopes or machines. A re-prompt is the client being correct.
fn detect_trust_approval_loss(
    artifact: &Artifact,
    _home: &str,
    _probe: &Probe,
) -> Option<FailureClass> {
    let key = artifact.trust_fingerprint_key?;
    let expected = artifact.transport_fingerprint?;
    let doc = artifact_json_document(artifact)?;
    // A store that binds no fingerprint yet is a client that has not approved
    // anything: that is the operator's to grant, not a drift the tool repairs.
    let found = json_string_field(&doc, key)?;
    if found != expected {
        return Some(FailureClass::TrustApprovalLoss);
    }
    // A documented approval class the store does not carry is the same loss.
    for class in artifact.trust_classes {
        if !json_key_present(&doc, class) {
            return Some(FailureClass::TrustApprovalLoss);
        }
    }
    None
}

/// `PLUGIN-MCP-BROKEN`: a registration whose stdio command is not resolvable on
/// the client's documented PATH order, whose remote URL does not parse, or which
/// the client reports failed, blocked or awaiting approval.
///
/// The verb is operator-toggled disable-without-delete, never a removal: the
/// single forbidden direction is removing an entry the way copilot-cli
/// auto-removes its stale permission entries. Repointing a dead stdio binary is
/// a repair; repointing a dead remote provider is `PROVIDER-ENDPOINT-DEAD`.
fn detect_plugin_mcp_broken(
    artifact: &Artifact,
    _home: &str,
    probe: &Probe,
) -> Option<FailureClass> {
    let doc = artifact_json_document(artifact)?;
    let map_key = artifact.mcp_entry_key?;
    let registrations = doc.get(map_key)?.as_object()?;
    for (_name, entry) in registrations {
        let Some(entry) = entry.as_object() else {
            continue;
        };
        // A stdio registration whose command is not on PATH and not a file.
        if let Some(command) = entry.get("command").and_then(|value| value.as_str())
            && !probe.command_resolves(command)
        {
            return Some(FailureClass::PluginMcpBroken);
        }
        // A remote registration whose URL does not parse. goose uses `uri`,
        // windsurf uses `serverUrl`, and a `type` of `sse` on goose is a
        // transport the client does not have.
        for key in ["url", "uri", "serverUrl"] {
            if let Some(url) = entry.get(key).and_then(|value| value.as_str())
                && !Probe::url_parses(url)
            {
                return Some(FailureClass::PluginMcpBroken);
            }
        }
    }
    None
}

/// `PROVIDER-ENDPOINT-DEAD`: a provider named in the artifact appears in the
/// offline dead-provider registry, or a recorded 404 carries no auth marker.
///
/// The registry is the researched list of endpoints that answer a greeting to
/// a probe and a failure to every call. The recorded arm is the same finding
/// from the other side: a 404 with no auth marker is the endpoint the provider
/// no longer serves, and a body that says `auth` or `api key` is a denial
/// wearing a 404's clothes, which belongs to `CREDENTIAL-INVALID`. A 401/403
/// is `CREDENTIAL-INVALID`'s evidence and the two must never share a repair
/// verb. The verb here is none: the tool never rewrites a correct config
/// because the endpoint behind it died — trae 4054 is the canonical false
/// positive.
fn detect_provider_endpoint_dead(
    artifact: &Artifact,
    _home: &str,
    probe: &Probe,
) -> Option<FailureClass> {
    if let Some(doc) = artifact_json_document(artifact) {
        for url in provider_base_urls(&doc) {
            if let Some(host) = crate::recovery::adapters::host_of(&url)
                && crate::recovery::adapters::dead_provider_note(&host).is_some()
            {
                return Some(FailureClass::ProviderEndpointDead);
            }
        }
    }
    // A response belongs to an endpoint-bearing surface, not to every sibling
    // credential, database, lock or env artifact in the same client.
    if matches!(
        artifact.shape,
        Shape::Json
            | Shape::Jsonc
            | Shape::Toml
            | Shape::Yaml
            | Shape::IdeProperty
            | Shape::GuiHeld
    ) && let Some(recorded) = probe.recorded()
        && recorded.status == 404
        && !recorded.body.to_ascii_lowercase().contains("auth")
        && !recorded.body.to_ascii_lowercase().contains("api key")
    {
        return Some(FailureClass::ProviderEndpointDead);
    }
    None
}

/// `ENV-CONFIG-INVALID`: an env-only value is malformed for its documented type,
/// or is silently coerced to a default, or silently ignored.
///
/// The report names the variable, the raw value and the coerced effective value,
/// because reporting only the effective value hides what the operator typed. A
/// path-relocating variable routes to `PATH-RELOCATED` and is never edited here.
fn detect_env_config_invalid(
    artifact: &Artifact,
    _home: &str,
    _probe: &Probe,
) -> Option<FailureClass> {
    if !matches!(artifact.shape, Shape::Env) {
        return None;
    }
    let text = fs::read_to_string(&artifact.path).ok()?;
    for row in artifact.env_rows {
        let raw = env_assignment(&text, row.name);
        let malformed = match raw {
            Some(value) => !coercion_is_valid(row.kind, &value),
            None => false,
        };
        if malformed {
            return Some(FailureClass::EnvConfigInvalid);
        }
    }
    None
}

/// `PATH-RELOCATED`: a relocation variable is set, so every other artifact this
/// registry would name now lives somewhere else.
///
/// The resolved root is a legitimate input to artifact *discovery*, so the
/// detector reports the effective root and the sweep re-scopes its paths to it —
/// but a repair never writes there, and the variable is never "fixed":
/// pointing a client at a different directory is a state migration, not a repair.
fn detect_path_relocated(artifact: &Artifact, home: &str, probe: &Probe) -> Option<FailureClass> {
    for name in artifact.relocation_vars {
        if let Some(value) = probe.env_value(name)
            && relocation_changes_root(value, home, artifact.default_roots)
        {
            // A relative value remains a relocation even when it resembles a
            // default: OpenHands anchors it to the import-time CWD, not home.
            return Some(FailureClass::PathRelocated);
        }
    }
    None
}

/// Whether a relocation value actually moves the client away from every
/// default root its adapter declares.
fn relocation_changes_root(value: &str, home: &str, default_roots: &[&str]) -> bool {
    let expanded = value
        .strip_prefix("~/")
        .map(|relative| crate::recovery::adapters::home_path(home, relative))
        .unwrap_or_else(|| value.to_string());
    if !Path::new(&expanded).is_absolute() {
        return true;
    }
    let candidate = expanded.trim_end_matches(['/', '\\']);
    !default_roots.iter().any(|root| {
        let default = root
            .strip_prefix("~/")
            .map(|relative| crate::recovery::adapters::home_path(home, relative))
            .unwrap_or_else(|| {
                if Path::new(root).is_absolute() {
                    (*root).to_string()
                } else {
                    crate::recovery::adapters::home_path(home, root)
                }
            });
        candidate == default.trim_end_matches(['/', '\\'])
    })
}

/// `PROVIDER-QUOTA-EXHAUSTED`: a recorded response classifies as quota or billing
/// exhaustion rather than throttle or credential.
///
/// Recorded classes only: the tool must never place a call to test a quota. A
/// throttle is not this class — a 429 that carries an honoured `retry-after` or
/// an overage status is the client's own backoff, and folding it in here is what
/// would make the operator's named manual case appear for a wait.
fn detect_provider_quota_exhausted(
    _artifact: &Artifact,
    _home: &str,
    probe: &Probe,
) -> Option<FailureClass> {
    let recorded = probe.recorded()?;
    if recorded.status == 402 {
        return Some(FailureClass::ProviderQuotaExhausted);
    }
    let code = recorded.code.to_ascii_lowercase();
    if [
        "insufficient_quota",
        "insufficient_credits",
        "usage_limit_reached",
        "budget_exceeded",
        "monthlylimitreached",
        "creditsexhausted",
    ]
    .iter()
    .any(|needle| code.contains(needle))
    {
        return Some(FailureClass::ProviderQuotaExhausted);
    }
    // A spend-limit 429 is marked `x-should-retry: false`; the throttle is not.
    if recorded.status == 429 && recorded.header("x-should-retry") == Some("false") {
        return Some(FailureClass::ProviderQuotaExhausted);
    }
    let body = recorded.body.to_ascii_lowercase();
    if recorded.status == 429
        && (body.contains("insufficient_quota") || body.contains("budget_exceeded"))
    {
        return Some(FailureClass::ProviderQuotaExhausted);
    }
    None
}

// ------------------------------------------------------- the read-side helpers

/// A document read in the artifact's declared JSON dialect — the one shape gate
/// every reading detector goes through.
///
/// The dialect follows the artifact's shape and the two must never be crossed:
/// a `Shape::Jsonc` file goes through the tolerant reader (comments and trailing
/// commas accepted), every other shape through the strict one. Routing here,
/// once, is what keeps a commented settings file from being silently unread —
/// the false negative `detect_provider_endpoint_dead`, `detect_plugin_mcp_broken`
/// and `detect_schema_drift` each exhibited before this gate learned the shape.
fn artifact_json_document(artifact: &Artifact) -> Option<serde_json::Value> {
    if artifact.shape == Shape::Jsonc {
        return crate::recovery::jsonc_document(&fs::read(&artifact.path).ok()?);
    }
    json_document(&artifact.path)
}

/// A parsed strict-JSON document, or `None` when the path is absent, empty, or
/// does not parse — the bare JSON read, kept deliberately strict.
///
/// This is the **strict** parse, not the tolerant one (the old doc comment
/// claimed otherwise, which is how the gap hid). A `Shape::Json` file carrying
/// a comment or a trailing comma is malformed JSON, and calling it so is
/// `CONFIG-CORRUPT`'s job — it must never be silently accepted. The tolerant
/// parse is the `Shape::Jsonc` branch of [`artifact_json_document`], which posts
/// through [`crate::recovery::jsonc_document`], the shared reader that strips
/// both.
///
/// Reading a document is what separates a *semantic* failure (`SCHEMA-DRIFT`,
/// which needs the document) from a *syntactic* one (`CONFIG-CORRUPT`, which
/// this returns `None` for so the shape detector can name it).
fn json_document(path: &str) -> Option<serde_json::Value> {
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// The first string a key holds anywhere in a document, searched depth-first.
fn json_string_field(doc: &serde_json::Value, key: &str) -> Option<String> {
    match doc {
        serde_json::Value::Object(map) => {
            if let Some(value) = map.get(key)
                && let Some(text) = value.as_str()
            {
                return Some(text.to_string());
            }
            for value in map.values() {
                if let Some(found) = json_string_field(value, key) {
                    return Some(found);
                }
            }
            None
        }
        serde_json::Value::Array(items) => {
            items.iter().find_map(|value| json_string_field(value, key))
        }
        _ => None,
    }
}

/// Whether a key appears anywhere in a document, at any depth.
fn json_key_present(doc: &serde_json::Value, key: &str) -> bool {
    match doc {
        serde_json::Value::Object(map) => {
            if map.contains_key(key) {
                return true;
            }
            map.values().any(|value| json_key_present(value, key))
        }
        serde_json::Value::Array(items) => items.iter().any(|value| json_key_present(value, key)),
        _ => false,
    }
}

/// Every base URL a document names, by the key each client writes it under.
///
/// `apiHost` is chatbox's, `base_url` is goose's and jan's, `baseUrl` is
/// codex's and droid's, `url` is the generic form. A single recursive walk
/// covers all of them, so a new client's key lands as data rather than code.
fn provider_base_urls(doc: &serde_json::Value) -> Vec<String> {
    const URL_KEYS: &[&str] = &["apiHost", "base_url", "baseUrl", "url", "uri"];
    let mut found = Vec::new();
    collect_urls(doc, URL_KEYS, &mut found);
    found
}

fn collect_urls(doc: &serde_json::Value, keys: &[&str], found: &mut Vec<String>) {
    match doc {
        serde_json::Value::Object(map) => {
            for (name, value) in map {
                if keys.contains(&name.as_str())
                    && let Some(text) = value.as_str()
                {
                    found.push(text.to_string());
                }
                collect_urls(value, keys, found);
            }
        }
        serde_json::Value::Array(items) => {
            for value in items {
                collect_urls(value, keys, found);
            }
        }
        _ => {}
    }
}

/// The value an `NAME=value` line carries, or `None` when the variable is absent.
///
/// Comments and blank lines are skipped the way every `.env` reader does, and a
/// quoted value is unquoted, so the raw string the report names is the one the
/// client parsed.
fn env_assignment(text: &str, name: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != name {
            continue;
        }
        let value = value.trim();
        let unquoted = value
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
            .or_else(|| {
                value
                    .strip_prefix('\'')
                    .and_then(|rest| rest.strip_suffix('\''))
            })
            .unwrap_or(value);
        return Some(unquoted.to_string());
    }
    None
}

/// Whether a raw value survives its client's own coercion.
///
/// Each arm is transcribed from the client's parser, and the *fallback* each
/// documents is what the report names beside the raw string.
fn coercion_is_valid(kind: crate::recovery::adapters::EnvKind, raw: &str) -> bool {
    use crate::recovery::adapters::EnvKind;
    if raw.trim().is_empty() {
        // An unset or empty value is the client's own default, not a coercion
        // the operator can see.
        return true;
    }
    match kind {
        EnvKind::PositiveInteger => raw.trim().parse::<u64>().is_ok_and(|value| value > 0),
        EnvKind::Json => serde_json::from_str::<serde_json::Value>(raw).is_ok(),
        EnvKind::LogLevel => matches!(
            raw.trim().to_ascii_uppercase().as_str(),
            "DEBUG" | "INFO" | "WARNING" | "WARN" | "ERROR" | "CRITICAL" | "FATAL"
        ),
        EnvKind::Url => {
            let Some((scheme, _)) = raw.trim().split_once("://") else {
                return false;
            };
            !scheme.is_empty()
        }
    }
}

/// The truncation check in the artifact's own grammar. Braces in a JSONC
/// comment are prose, not evidence that the document stopped mid-write.
fn artifact_is_truncated(artifact: &Artifact, bytes: &[u8]) -> bool {
    if artifact.shape == Shape::Jsonc {
        return std::str::from_utf8(bytes)
            .ok()
            .and_then(crate::recovery::strip_jsonc_comments)
            .is_some_and(|text| is_truncated(text.as_bytes()));
    }
    is_truncated(bytes)
}

/// Whether the bytes stop mid-structure, which is the truncated tail that
/// distinguishes `PARTIAL-WRITE` from `CONFIG-CORRUPT`.
///
/// A file that opens a brace and never closes it is truncated; a file that
/// closes every brace but whose top level is the wrong shape is corrupt. The
/// difference decides which class repairs it, and which one only reports.
fn is_truncated(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let text = text.trim();
    if text.is_empty() {
        return false;
    }
    let mut depth = 0i64;
    let mut in_string = false;
    let mut escaped = false;
    for character in text.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            '{' | '[' if !in_string => depth += 1,
            '}' | ']' if !in_string => depth -= 1,
            _ => {}
        }
    }
    depth > 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::adapters::{self, Adapter, Backups, Shape};

    /// A Chatbox artifact in a temp directory, with a caller-chosen body.
    fn artifact(body: &[u8], backups: bool) -> (tempfile::TempDir, Adapter, Artifact) {
        let dir = tempfile::tempdir().expect("temp dir");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let path = dir
            .path()
            .join("xyz.chatboxapp.ce")
            .join("config.json")
            .to_string_lossy()
            .into_owned();
        std::fs::create_dir_all(Path::new(&path).parent().expect("parent")).expect("dir");
        std::fs::write(&path, body).expect("write");
        let artifact = Artifact {
            id: "config",
            path: path.clone(),
            shape: Shape::Json,
            gate_installed: true,
            backups: backups.then(|| Backups {
                owned: true,
                pattern: "config-backup-",
                separator: '-',
                ..Backups::bare()
            }),
            ..Artifact::bare()
        };
        (dir, adapter, artifact)
    }

    /// A whole config is not a finding: the classifier's negative case is the
    /// one that keeps a healthy install silent.
    #[test]
    fn a_whole_config_is_not_a_finding() {
        let (_dir, _adapter, artifact) = artifact(b"{\"settings\":{\"theme\":\"dark\"}}", false);
        assert_eq!(classify(&artifact, "/home/omega"), None);
    }

    /// An empty file is the client's own "nothing configured yet" state, not
    /// corruption.
    #[test]
    fn an_empty_config_is_the_clients_own_default() {
        let (_dir, _adapter, artifact) = artifact(b"", false);
        assert_eq!(classify(&artifact, "/home/omega"), None);
    }

    /// A config whose top level is an array parses, but is not the shape — the
    /// semantic check the client's own validator lacks.
    #[test]
    fn an_array_top_level_is_corrupt_even_though_it_parses() {
        let (_dir, _adapter, artifact) = artifact(b"[{\"settings\":{}}]", false);
        assert_eq!(
            classify(&artifact, "/home/omega"),
            Some(FailureClass::ConfigCorrupt),
            "it parses but it is not the shape"
        );
    }

    /// A string top level is the same case.
    #[test]
    fn a_string_top_level_is_corrupt() {
        let (_dir, _adapter, artifact) = artifact(b"\"just a string\"", false);
        assert_eq!(
            classify(&artifact, "/home/omega"),
            Some(FailureClass::ConfigCorrupt)
        );
    }

    /// A truncated file is PARTIAL-WRITE, not CONFIG-CORRUPT: the file stops
    /// mid-structure, which is the debris detector's case, not the shape
    /// check's. This is the ordering the design's §1 forces.
    #[test]
    fn a_truncated_config_is_partial_write_not_config_corrupt() {
        let (_dir, _adapter, artifact) = artifact(b"{\"settings\":", false);
        assert_eq!(
            classify(&artifact, "/home/omega"),
            Some(FailureClass::PartialWrite),
            "a truncated tail is the partial-write case"
        );
    }

    /// A backup older than the client's retention window is stale, and a recent
    /// one is not. The retention rule is the client's own, never the tool's.
    #[test]
    fn a_backup_past_the_retention_window_is_stale() {
        let (dir, _adapter, artifact) = artifact(b"{\"settings\":{}}", true);
        let parent = Path::new(&artifact.path)
            .parent()
            .expect("parent")
            .to_path_buf();
        let stale = parent.join("config-backup-2020-01-01T00_00_00.000Z.json");
        std::fs::write(&stale, b"{\"old\":true}").expect("write stale");
        // Put the mtime well past the 30-day window.
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
        std::fs::File::open(&stale)
            .expect("open")
            .set_modified(old)
            .expect("set mtime");
        assert_eq!(
            classify(&artifact, "/home/omega"),
            Some(FailureClass::StaleBackup),
            "the client's own retention condemns it"
        );
    }

    /// A directory whose name matches the backup pattern is not a backup file,
    /// so it is never aged and condemned as one. The reads in this loop were
    /// `.ok()?` as well as unfiltered, which is the other half of the fix: one
    /// entry the tool cannot stat used to return `None` for the whole
    /// directory.
    #[test]
    fn a_backup_named_directory_is_not_a_stale_backup() {
        let (_dir, _adapter, artifact) = artifact(b"{\"settings\":{}}", true);
        let parent = Path::new(&artifact.path)
            .parent()
            .expect("parent")
            .to_path_buf();
        let aged = parent.join("config-backup-2020-01-01T00_00_00.000Z.json");
        std::fs::create_dir(&aged).expect("directory named like a backup");
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
        std::fs::File::open(&aged)
            .expect("open")
            .set_modified(old)
            .expect("set mtime");
        assert_eq!(
            classify(&artifact, "/home/omega"),
            None,
            "the client's own prune refuses a target that is not a regular file"
        );

        // The same directory beside a genuine stale backup still reports it: no
        // single entry decides the class for the whole directory.
        let stale = parent.join("config-backup-2019-01-01T00_00_00.000Z.json");
        std::fs::write(&stale, b"{\"old\":true}").expect("write stale");
        std::fs::File::open(&stale)
            .expect("open")
            .set_modified(old)
            .expect("set mtime");
        assert_eq!(
            classify(&artifact, "/home/omega"),
            Some(FailureClass::StaleBackup),
            "the regular file beside it is still condemned"
        );
    }

    /// A recent backup is not stale, so a healthy install reports nothing.
    #[test]
    fn a_recent_backup_is_not_stale() {
        let (dir, _adapter, artifact) = artifact(b"{\"settings\":{}}", true);
        let parent = Path::new(&artifact.path)
            .parent()
            .expect("parent")
            .to_path_buf();
        let fresh = parent.join("config-backup-2026-12-15T10_00_00.000Z.json");
        std::fs::write(&fresh, b"{\"fresh\":true}").expect("write fresh");
        assert_eq!(classify(&artifact, "/home/omega"), None);
    }

    /// A leftover staging temp beside the artifact is debris, reported as
    /// PARTIAL-WRITE and never swept.
    #[test]
    fn a_leftover_staging_temp_is_debris() {
        let (dir, _adapter, artifact) = artifact(b"{\"settings\":{}}", false);
        let parent = Path::new(&artifact.path).parent().expect("parent");
        std::fs::write(parent.join("config.json.tmp"), b"partial").expect("write temp");
        assert_eq!(
            classify(&artifact, "/home/omega"),
            Some(FailureClass::PartialWrite),
            "the debris is reported"
        );
    }

    /// **The ordering this pin carries.** A temp that belongs to some other
    /// write says nothing about this artifact, so a corrupt config beside one is
    /// named corrupt: with the sibling scans first, this file was reported
    /// `PARTIAL-WRITE` — neither named corrupt nor repaired — because
    /// `detect_partial_write` fires on *any* `.tmp` in the directory.
    #[test]
    fn an_unrelated_temp_beside_a_corrupt_config_does_not_mask_it() {
        let (_dir, _adapter, artifact) = artifact(b"[{\"settings\":{}}]", false);
        let parent = Path::new(&artifact.path).parent().expect("parent");
        std::fs::write(parent.join("somebody-elses-staging.tmp"), b"unrelated").expect("temp");
        assert_eq!(
            classify(&artifact, "/home/omega"),
            Some(FailureClass::ConfigCorrupt),
            "the artifact's own bytes are examined before the directory's"
        );
    }

    /// A `.bak` sibling is the tool's own backup, not debris — the artifact's
    /// rollback point, which the classifier must never mistake for a temp.
    #[test]
    fn a_backup_sibling_is_not_debris() {
        let (_dir, _adapter, artifact) = artifact(b"{\"settings\":{}}", true);
        let parent = Path::new(&artifact.path).parent().expect("parent");
        std::fs::write(format!("{}.bak", artifact.path), b"{\"settings\":{}}").expect("write bak");
        assert_eq!(classify(&artifact, "/home/omega"), None);
    }

    /// The truncation check itself: an unclosed brace is truncated, a closed
    /// one is not.
    #[test]
    fn the_truncation_check_reads_the_structure() {
        assert!(is_truncated(b"{\"a\":"));
        assert!(is_truncated(b"["));
        assert!(!is_truncated(b"{\"a\":1}"));
        assert!(!is_truncated(b"{}"));
        assert!(!is_truncated(b""));
    }

    /// A file at a caller-chosen path, so a detector can be driven with the
    /// evidence it reads.
    fn artifact_at(path: &Path, body: &[u8], shape: Shape) -> Artifact {
        std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        std::fs::write(path, body).expect("write");
        Artifact {
            id: "named",
            path: path.to_string_lossy().into_owned(),
            shape,
            gate_installed: true,
            ..Artifact::bare()
        }
    }

    fn bare_artifact(path: &Path, shape: Shape) -> Artifact {
        Artifact {
            id: "named",
            path: path.to_string_lossy().into_owned(),
            shape,
            gate_installed: true,
            ..Artifact::bare()
        }
    }

    #[test]
    fn jsonc_and_toml_are_checked_in_their_own_grammars() {
        let dir = tempfile::tempdir().expect("temp dir");
        let jsonc = dir.path().join("settings.jsonc");
        let valid_jsonc = b"{\n // a brace in prose: {\n \"url\": \"https://example.com//x\",\n}\n";
        let artifact = artifact_at(&jsonc, valid_jsonc, Shape::Jsonc);
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
        std::fs::write(&jsonc, b"{\"enabled\": nope}").expect("write corrupt JSONC");
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::ConfigCorrupt)
        );

        let toml = dir.path().join("config.toml");
        let artifact = artifact_at(
            &toml,
            b"model = \"gpt-5\"\n[mcp_servers.omega]\ncommand = \"omega\"\n",
            Shape::Toml,
        );
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
        std::fs::write(&toml, b"this is not toml").expect("write corrupt TOML");
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::ConfigCorrupt)
        );
    }

    /// A `Shape::Jsonc` file with a comment still reaches the reading detector:
    /// a strict parse would silently no-op on the comment, which is the false
    /// negative this routing closes. A whole, readable file with an
    /// unresolvable stdio command is `PLUGIN-MCP-BROKEN`, comments and all.
    #[test]
    fn a_commented_jsonc_config_still_reaches_the_reading_detectors() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.jsonc");
        std::fs::write(
            &path,
            b"{\n  // the operator's own note\n  \
              \"mcp\": { \"omega\": { \"command\": \"definitely-not-on-path\" } }\n}",
        )
        .expect("write");
        let artifact = Artifact {
            mcp_entry_key: Some("mcp"),
            ..bare_artifact(&path, Shape::Jsonc)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::PluginMcpBroken),
            "a commented JSONC registration is read, not silently skipped"
        );
    }

    /// The same reachability for `PROVIDER-ENDPOINT-DEAD`: a dead host named in a
    /// commented JSONC block is condemned, where the strict parse would have
    /// returned `None` and left a genuinely dead provider unexamined. This is the
    /// exact case both copilot-chat and cody hit on real hosts.
    #[test]
    fn a_commented_jsonc_dead_host_is_endpoint_dead() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("config.jsonc");
        std::fs::write(
            &path,
            b"{\n  // provider block\n  \
              \"settings\": { \"providers\": { \"gh\": { \
              \"apiHost\": \"https://models.github.ai/inference/v1\" } } }\n}",
        )
        .expect("write");
        let artifact = bare_artifact(&path, Shape::Jsonc);
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::ProviderEndpointDead)
        );
    }

    /// A `Shape::Json` file carrying a comment is malformed JSON and reads as
    /// `CONFIG-CORRUPT` — the strict parse is kept, so the JSONC tolerance never
    /// turns a plain `.json` file's stray comment into a silent acceptance.
    #[test]
    fn a_json_file_with_a_comment_is_corrupt_not_silently_accepted() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("config.json");
        std::fs::write(
            &path,
            b"{\n  // a comment a strict .json parser does not accept\n  \"settings\": {}\n}",
        )
        .expect("write");
        let artifact = bare_artifact(&path, Shape::Json);
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::ConfigCorrupt),
            "strict JSON stays strict: a stray comment is corruption, not a shrug"
        );
    }

    // ------------------------------------------------- every class, in order

    /// `SCHEMA-DRIFT`: it parses, and a version marker is stale. The parse
    /// succeeds, so this is the semantic case that is never `CONFIG-CORRUPT`.
    #[test]
    fn a_stale_version_marker_is_schema_drift_not_config_corrupt() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            b"{\"$schema\":\"https://old.example/settings.json\"}",
        )
        .expect("write");
        let artifact = Artifact {
            schema: Some(adapters::SchemaFacts {
                version_keys: &["$schema"],
                current_version: "https://claude.ai/schemas/settings.json",
                legacy_keys: &[],
                migration_marker: None,
                marker_required: false,
            }),
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::SchemaDrift),
            "it parses, so the shape check passes and the marker is what is stale"
        );
    }

    /// A legacy key shape a one-time migration removes is the same class, and
    /// the migration is never re-run: the report names the keys.
    #[test]
    fn a_legacy_key_shape_is_schema_drift() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"{\"oldKey\":\"v1\"}").expect("write");
        let artifact = Artifact {
            schema: Some(adapters::SchemaFacts {
                version_keys: &[],
                current_version: "",
                legacy_keys: &["oldKey"],
                migration_marker: None,
                marker_required: false,
            }),
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::SchemaDrift)
        );
    }

    /// A migration marker the client always writes is absent: the one-time
    /// migration never ran, and the tool never applies it by hand.
    #[test]
    fn an_absent_required_migration_marker_is_schema_drift() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("config.yaml");
        std::fs::write(&path, b"{\"a\":1}").expect("write");
        let artifact = Artifact {
            schema: Some(adapters::SchemaFacts {
                version_keys: &[],
                current_version: "",
                legacy_keys: &[],
                migration_marker: Some(".migrations"),
                marker_required: true,
            }),
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::SchemaDrift)
        );
    }

    /// A current-version config with no legacy keys is not flagged: the negative
    /// case that keeps a healthy install silent.
    #[test]
    fn a_current_version_config_is_not_schema_drift() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"{\"$schema\":\"current\"}").expect("write");
        std::fs::write(dir.path().join(".migrations"), b"done").expect("marker");
        let artifact = Artifact {
            schema: Some(adapters::SchemaFacts {
                version_keys: &["$schema"],
                current_version: "current",
                legacy_keys: &[],
                migration_marker: Some(".migrations"),
                marker_required: true,
            }),
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
    }

    /// `STATE-LOSS`: the store fell out of the client's own window, quoted from
    /// the setting that names it.
    #[test]
    fn a_store_outside_the_window_is_state_loss() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("sessions.json");
        std::fs::write(&path, b"{}").expect("write");
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
        std::fs::File::open(&path)
            .expect("open")
            .set_modified(old)
            .expect("set mtime");
        let artifact = Artifact {
            // The record must name the store the window is about: the detector
            // ages a transcript, and a record that declares no store role is a
            // file whose mtime says nothing about one. See
            // [`retention_names_a_store`].
            id: "sessions",
            retention_days: Some(30),
            retention_setting: Some("general.sessionRetention.maxAge"),
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::StateLoss),
            "the client prunes by policy and the tool will not"
        );
    }

    /// **The defect this pin carries.** Three adapters declare the window on
    /// their *settings* artifact, because that is where the setting is written —
    /// claude-code's `cleanupPeriodDays`, gemini-cli's and tabnine's
    /// `general.sessionRetention.maxAge`. Ageing that file reported `STATE-LOSS`
    /// about a configuration file on any install that had not edited it in a
    /// month.
    #[test]
    fn an_untouched_settings_file_is_not_a_lost_store() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"{\"theme\":\"dark\"}").expect("write");
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
        std::fs::File::open(&path)
            .expect("open")
            .set_modified(old)
            .expect("set mtime");
        let artifact = Artifact {
            id: "settings",
            retention_days: Some(30),
            retention_setting: Some("cleanupPeriodDays"),
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None,
            "the mtime of a settings file is the operator's last edit, never the \
             age of a transcript"
        );
    }

    /// A store inside the window is not a finding, so a healthy install reports
    /// nothing.
    #[test]
    fn a_store_inside_the_window_is_not_state_loss() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("sessions.json");
        std::fs::write(&path, b"{}").expect("write");
        let artifact = Artifact {
            retention_days: Some(30),
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
    }

    #[test]
    fn a_retention_number_without_its_setting_is_not_a_policy() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("sessions.json");
        std::fs::write(&path, b"{}").expect("write");
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
        std::fs::File::open(&path)
            .expect("open")
            .set_modified(old)
            .expect("set mtime");
        let artifact = Artifact {
            retention_days: Some(30),
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
    }

    /// `SESSION-DB-CORRUPT` header arm: a store whose magic is wrong is not a
    /// store, and rebuilding one from rows is the forbidden direction.
    #[test]
    fn a_store_with_the_wrong_header_is_session_db_corrupt() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("crush.db");
        std::fs::write(&path, b"not a database at all").expect("write");
        let artifact = bare_artifact(&path, Shape::Sqlite);
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::SessionDbCorrupt)
        );
    }

    /// A clean store is untouched, so a healthy crushes session is never swept.
    #[test]
    fn a_clean_database_is_not_session_db_corrupt() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("crush.db");
        std::fs::write(&path, b"SQLite format 3\0").expect("write");
        let artifact = bare_artifact(&path, Shape::Sqlite);
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
    }

    #[test]
    fn a_declared_database_error_code_is_direct_evidence() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("locked.db");
        let artifact = Artifact {
            db_error_code: Some("DATA_INCONSISTENT"),
            ..bare_artifact(&path, Shape::Sqlite)
        };
        let probe = Probe {
            recorded: Some(Recorded {
                code: "data_inconsistent".to_string(),
                ..Recorded::default()
            }),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &probe),
            Some(FailureClass::SessionDbCorrupt),
            "the code condemns the store even while its bytes cannot be opened"
        );
    }

    /// The row-level arm: content that makes a provider reject the request. The
    /// predicates are `mediafix`'s own, so the detector and the repair agree.
    #[test]
    fn rows_carrying_a_media_blob_are_session_db_corrupt() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("crush.db");
        std::fs::write(&path, b"SQLite format 3\0").expect("write");
        let mut store = crate::mediafix::MemoryStore::new();
        store.add_session("s1", "one");
        store.add_message(
            "m1",
            "s1",
            "[{\"type\":\"image\",\"data\":\"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJ\"}]",
        );
        let probe = Probe {
            session_store: Some(crate::recovery::runner::SessionHandle::new(store)),
            ..Probe::bare()
        };
        let artifact = bare_artifact(&path, Shape::Sqlite);
        assert_eq!(
            classify_with(&artifact, "/home/omega", &probe),
            Some(FailureClass::SessionDbCorrupt)
        );
    }

    /// `CREDENTIAL-INVALID` presence arm: an empty store is indistinguishable
    /// from being logged out, and the tool never writes it.
    #[test]
    fn an_empty_secret_store_is_credential_invalid() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("provider_secrets.enc");
        std::fs::write(&path, b"").expect("write");
        let artifact = bare_artifact(&path, Shape::SecretStore);
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::CredentialInvalid)
        );
    }

    /// A recorded 401 is `CREDENTIAL-INVALID` and a recorded 404 is
    /// `PROVIDER-ENDPOINT-DEAD`: the two must never share a branch.
    #[test]
    fn a_recorded_denial_is_credential_invalid_and_a_404_is_not() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("providers.json");
        std::fs::write(&path, b"{\"providers\":{\"p\":{\"apiKey\":\"k\"}}}").expect("write");
        let artifact = Artifact {
            credential_keys: &["providers"],
            ..bare_artifact(&path, Shape::SecretStore)
        };
        let denied = Probe {
            recorded: Some(Recorded::status(401)),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &denied),
            Some(FailureClass::CredentialInvalid)
        );
        let missing = Probe {
            recorded: Some(Recorded::status(404)),
            ..Probe::bare()
        };
        let endpoint = bare_artifact(&path, Shape::Json);
        assert_eq!(
            classify_with(&endpoint, "/home/omega", &missing),
            Some(FailureClass::ProviderEndpointDead),
            "a 404 belongs to PROVIDER-ENDPOINT-DEAD and must never be read \
             as the credential class's evidence"
        );
        assert_eq!(
            classify_with(&artifact, "/home/omega", &missing),
            None,
            "the same response is not repeated against a non-endpoint artifact"
        );
    }

    /// **The scope this pin carries.** A recorded denial names the credential,
    /// not every artifact the client owns: sitting above every gate with no
    /// scope, one 401 made the client's config file, its session database and
    /// its lock all report `CREDENTIAL-INVALID`, so the report never named the
    /// store the operator has to re-authenticate.
    #[test]
    fn a_recorded_denial_does_not_condemn_every_artifact_of_the_client() {
        let dir = tempfile::tempdir().expect("temp dir");
        let denied = Probe {
            recorded: Some(Recorded::status(401)),
            ..Probe::bare()
        };
        let config = dir.path().join("config.json");
        std::fs::write(&config, b"{\"settings\":{\"theme\":\"dark\"}}").expect("write");
        assert_eq!(
            classify_with(&bare_artifact(&config, Shape::Json), "/home/omega", &denied),
            None,
            "a config file that declares no credential fact is not the credential"
        );
        // The credential surface the class is about still answers to it.
        let store = dir.path().join("provider_secrets.enc");
        std::fs::write(&store, b"ciphertext").expect("write");
        assert_eq!(
            classify_with(
                &bare_artifact(&store, Shape::SecretStore),
                "/home/omega",
                &denied
            ),
            Some(FailureClass::CredentialInvalid)
        );
    }

    /// `TRUST-APPROVAL-LOSS`: the bound fingerprint no longer matches the
    /// transport config, which is why re-pointing a trusted name re-prompts.
    #[test]
    fn a_moved_transport_fingerprint_is_trust_approval_loss() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            b"{\"transportFingerprint\":\"sha256:old-transport\"}",
        )
        .expect("write");
        let artifact = Artifact {
            trust_fingerprint_key: Some("transportFingerprint"),
            transport_fingerprint: Some("sha256:new-transport"),
            trust_classes: &[],
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::TrustApprovalLoss)
        );
    }

    /// A matching fingerprint is not flagged, and the tool has no code path that
    /// re-grants one.
    #[test]
    fn a_matching_fingerprint_is_not_trust_approval_loss() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"{\"transportFingerprint\":\"same\"}").expect("write");
        let artifact = Artifact {
            trust_fingerprint_key: Some("transportFingerprint"),
            transport_fingerprint: Some("same"),
            trust_classes: &[],
            ..bare_artifact(&path, Shape::Json)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
    }

    /// `PLUGIN-MCP-BROKEN`: a stdio command that is not on PATH is broken, and
    /// one that is on PATH is not — the `which()` probe is what bites.
    #[test]
    fn an_unresolvable_stdio_command_is_plugin_mcp_broken() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("crush.json");
        std::fs::write(
            &path,
            b"{\"mcp\":{\"omega\":{\"command\":\"definitely-not-on-path\"}}}",
        )
        .expect("write");
        let artifact = Artifact {
            mcp_entry_key: Some("mcp"),
            ..bare_artifact(&path, Shape::Json)
        };
        let probe = Probe {
            path_env: dir.path().to_string_lossy().into_owned(),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &probe),
            Some(FailureClass::PluginMcpBroken)
        );
        // The same entry with a resolvable command is not broken, so a healthy
        // registration is never flagged.
        std::fs::write(dir.path().join("omega"), b"#!/bin/sh\n").expect("binary");
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            dir.path().join("omega"),
            std::fs::Permissions::from_mode(0o755),
        )
        .expect("mode");
        std::fs::write(&path, b"{\"mcp\":{\"omega\":{\"command\":\"omega\"}}}").expect("write");
        assert_eq!(
            classify_with(&artifact, "/home/omega", &probe),
            None,
            "a registration the tool can resolve is never flagged"
        );
    }

    /// A malformed sibling entry is skipped per entry, never treated as
    /// whole-file corruption.
    #[test]
    fn a_malformed_sibling_entry_is_skipped_per_entry() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("crush.json");
        std::fs::write(
            &path,
            b"{\"mcp\":{\"good\":{\"type\":\"remote\",\"url\":\"https://x.example/mcp\"},\
              \"bad\":{\"type\":\"remote\",\"url\":\"not a url\"}}}",
        )
        .expect("write");
        let artifact = Artifact {
            mcp_entry_key: Some("mcp"),
            ..bare_artifact(&path, Shape::Json)
        };
        // Still a finding, because one entry is broken — but it is the entry
        // that is named, not the file.
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::PluginMcpBroken)
        );
        let whole = std::fs::read_to_string(&path).expect("read");
        assert!(whole.contains("not a url"), "the bytes were not rewritten");
    }

    /// `PROVIDER-ENDPOINT-DEAD`: a base URL whose host the offline registry
    /// condemns, named with the registry's own words. A live host is never.
    #[test]
    fn a_dead_provider_host_is_endpoint_dead_and_a_live_one_is_not() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("config.json");
        std::fs::write(
            &path,
            b"{\"settings\":{\"providers\":{\"gh\":{\"apiHost\":\
              \"https://models.github.ai/inference/v1\"}}}}",
        )
        .expect("write");
        let artifact = bare_artifact(&path, Shape::Json);
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::ProviderEndpointDead)
        );
        std::fs::write(
            &path,
            b"{\"settings\":{\"providers\":{\"oai\":{\"apiHost\":\
              \"https://api.openai.com/v1\"}}}}",
        )
        .expect("write");
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None,
            "a live host is never condemned: the registry is a map, not a probe"
        );
    }

    /// `ENV-CONFIG-INVALID`: the raw value and the coerced default are both
    /// nameable, because reporting only the default hides what was typed.
    #[test]
    fn a_malformed_env_value_carries_its_raw_and_effective_pair() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(".env");
        std::fs::write(&path, b"AUDIT_LOG_LEVEL=verbose\n").expect("write");
        let artifact = Artifact {
            env_rows: &[adapters::EnvRow {
                name: "AUDIT_LOG_LEVEL",
                kind: adapters::EnvKind::LogLevel,
            }],
            ..bare_artifact(&path, Shape::Env)
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            Some(FailureClass::EnvConfigInvalid)
        );
        // The pair itself: the raw string, and the fallback the client computed.
        let text = std::fs::read_to_string(&path).expect("read");
        let raw = env_assignment(&text, "AUDIT_LOG_LEVEL").expect("the raw value");
        assert_eq!(
            raw, "verbose",
            "the report can name what the operator typed"
        );
        assert!(
            !coercion_is_valid(adapters::EnvKind::LogLevel, &raw),
            "and the coercion that silently landed on NONE"
        );
        // A valid level is not a finding, and an absent variable is not one.
        std::fs::write(&path, b"AUDIT_LOG_LEVEL=INFO\n").expect("write");
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
        std::fs::write(&path, b"# nothing\n").expect("write");
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
    }

    /// `PATH-RELOCATED`: a set relocation variable is reported, and an unset one
    /// is not. The detector never edits the variable.
    #[test]
    fn a_set_relocation_variable_is_path_relocated() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(".openhands");
        let artifact = Artifact {
            relocation_vars: &["OH_PERSISTENCE_DIR"],
            default_roots: &[".openhands"],
            ..bare_artifact(&path, Shape::Json)
        };
        let probe = Probe {
            env: vec![(
                "OH_PERSISTENCE_DIR".to_string(),
                "/data/openhands".to_string(),
            )],
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &probe),
            Some(FailureClass::PathRelocated)
        );
        // The negative case: unset is skipped, not failed.
        assert_eq!(
            classify_with(&artifact, "/home/omega", &Probe::bare()),
            None
        );
        // Explicitly naming the declared default is configuration, not a move.
        let unchanged = Probe {
            env: vec![(
                "OH_PERSISTENCE_DIR".to_string(),
                "/home/omega/.openhands".to_string(),
            )],
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &unchanged),
            None,
            "default_roots distinguishes an explicit default from a relocation"
        );
        // The effective root is the resolved value, and a *relative* one is the
        // anchored case the report must name.
        let relative = Probe {
            env: vec![("OH_PERSISTENCE_DIR".to_string(), "rel/tree".to_string())],
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &relative),
            Some(FailureClass::PathRelocated),
            "a relative value is honoured but anchored to the import-time CWD"
        );
    }

    /// `PROVIDER-QUOTA-EXHAUSTED`: a 402 and a spend-limit 429 are quota, and a
    /// throttle with a honoured `retry-after` is not.
    #[test]
    fn a_quota_response_is_quota_and_a_throttle_is_not() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        std::fs::write(&path, b"{}").expect("write");
        let artifact = bare_artifact(&path, Shape::Json);
        let quota = Probe {
            recorded: Some(Recorded::status(402)),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &quota),
            Some(FailureClass::ProviderQuotaExhausted)
        );
        let spend_limit = Probe {
            recorded: Some(Recorded {
                status: 429,
                headers: vec![("x-should-retry".to_string(), "false".to_string())],
                ..Recorded::default()
            }),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &spend_limit),
            Some(FailureClass::ProviderQuotaExhausted),
            "the spend limit is marked x-should-retry: false"
        );
        let throttle = Probe {
            recorded: Some(Recorded {
                status: 429,
                headers: vec![("retry-after".to_string(), "30".to_string())],
                ..Recorded::default()
            }),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &throttle),
            None,
            "a throttle is the client's own backoff, not the operator's manual case"
        );
        let code = Probe {
            recorded: Some(Recorded {
                status: 429,
                code: "insufficient_quota".to_string(),
                ..Recorded::default()
            }),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &code),
            Some(FailureClass::ProviderQuotaExhausted),
            "kilo-code's code is explicitly not retryable"
        );
    }

    /// `LOCK-HELD`: a lock whose holder pid is dead is reported, one alive is
    /// not, and no lock present is skipped.
    #[test]
    fn a_lock_with_a_dead_holder_is_lock_held() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("crush.db");
        std::fs::write(&path, b"SQLite format 3\0").expect("write");
        let artifact = bare_artifact(&path, Shape::Sqlite);
        let lock = dir.path().join("crush.db.lock");
        std::fs::write(&lock, b"4294967290\n").expect("write the lock");
        let dead = Probe {
            lock_path: lock.to_string_lossy().into_owned(),
            lock_holder: Some(4_294_967_290),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &dead),
            Some(FailureClass::LockHeld)
        );
        let alive = Probe {
            lock_path: lock.to_string_lossy().into_owned(),
            // This very process is the holder, so the lock is live.
            lock_holder: Some(std::process::id()),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &alive),
            None,
            "a live holder is never condemned"
        );
        // No lock present: skipped, not failed.
        let none = Probe {
            lock_path: dir
                .path()
                .join("absent.lock")
                .to_string_lossy()
                .into_owned(),
            lock_holder: Some(4_294_967_290),
            ..Probe::bare()
        };
        assert_eq!(classify_with(&artifact, "/home/omega", &none), None);
    }

    #[test]
    fn a_declared_lock_name_locates_the_artifacts_sibling_lock() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("crush.db");
        std::fs::write(&path, b"SQLite format 3\0").expect("write");
        std::fs::write(dir.path().join("crush.db.lock"), b"4294967290\n").expect("lock");
        let artifact = Artifact {
            lock_name: Some("crush.db"),
            ..bare_artifact(&path, Shape::Sqlite)
        };
        let probe = Probe {
            lock_holder: Some(4_294_967_290),
            ..Probe::bare()
        };
        assert_eq!(
            classify_with(&artifact, "/home/omega", &probe),
            Some(FailureClass::LockHeld)
        );
    }

    /// A lock with no holder pid cannot be judged, so it is never condemned:
    /// reporting a live holder as dead is the mistake that would tempt a repair
    /// into deleting it.
    #[test]
    fn a_lock_with_no_holder_pid_is_never_condemned() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("crush.db");
        std::fs::write(&path, b"SQLite format 3\0").expect("write");
        let artifact = bare_artifact(&path, Shape::Sqlite);
        let probe = Probe {
            lock_path: dir
                .path()
                .join("crush.db.lock")
                .to_string_lossy()
                .into_owned(),
            lock_holder: Some(0),
            ..Probe::bare()
        };
        assert_eq!(classify_with(&artifact, "/home/omega", &probe), None);
    }

    /// The holder a lock names is read from its own body when the caller has
    /// none — which is the only way this class is reachable outside a test,
    /// because no sweep fills `Probe::lock_holder`. Only a body that is exactly
    /// a pid is read: a JSON envelope, a namespaced key or a timestamp is not
    /// one, and guessing is how a live holder gets condemned.
    #[test]
    fn a_lock_body_is_read_as_a_holder_pid_only_when_it_is_exactly_one() {
        let dir = tempfile::tempdir().expect("temp dir");
        let lock = dir.path().join("crush.db.lock");
        std::fs::write(&lock, "4242\n").expect("write");
        assert_eq!(pid_named_by(&lock), Some(4242));
        std::fs::write(&lock, "{\"pid\": 4242}\n").expect("write");
        assert_eq!(pid_named_by(&lock), None, "a JSON body names no pid");
        std::fs::write(&lock, "").expect("write");
        assert_eq!(pid_named_by(&lock), None, "an empty lock names no pid");
        // A millisecond timestamp is not a pid: it is past the default pid_max.
        std::fs::write(&lock, "1766000000000\n").expect("write");
        assert_eq!(pid_named_by(&lock), None, "a timestamp is not a holder");
    }

    /// Every detector is in the sequence, so a class that stops declaring its
    /// evidence stops firing — a client that cannot exhibit a class is never
    /// flagged for it.
    #[test]
    fn every_class_has_a_detector_in_the_sequence() {
        assert_eq!(
            DETECTORS.len(),
            14,
            "the design's fourteen classes, one detector each"
        );
    }
}
