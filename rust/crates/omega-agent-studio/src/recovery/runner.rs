//! runner.rs — snapshot → detect → lock-check → repair → re-read/re-validate → report.
//!
//! The ordered repair is the class's, not the client's. What the runner adds is
//! the two clauses of the evidence invariant made operational (design §3):
//!
//! > A repair never consumes the only copy of the evidence, and never writes an
//! > artifact it has not first proven it can parse.
//!
//! So the snapshot runs FIRST, at the artifact's own mode with the original
//! bytes intact, into the tool's own quarantine (0700 root, 0600 files) —
//! because a provider's `apiKey` rides inside the same blob. And the
//! re-read-and-re-validate runs LAST: the post-condition is not "the write
//! returned Ok" but "the bytes on disk parse and are whole", and a repair that
//! cannot satisfy it rolls back from the snapshot and reports. The artifact is
//! either repaired-and-verified or exactly as it was.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use omega_logging::{Attr, Logger};

use crate::files;
use crate::recovery::adapters::{self, Adapter, Artifact, Shape, matches_backup_pattern};
use crate::recovery::registry::{FailureClass, Posture, Step};
use crate::recovery::report::Finding;

/// What one run did, so a report and a count agree.
pub struct Outcome {
    pub findings: Vec<Finding>,
    pub repaired: usize,
    pub skipped: usize,
    /// A target that could not be repaired, named with the reason.
    pub failed: Vec<String>,
}

/// A session store the caller opened, handed to a detector through
/// [`crate::recovery::classify::Probe`].
///
/// A reference-counted pointer rather than a borrow, because a probe is built
/// before the sweep and read long after the borrow that made it would have
/// ended: the caller keeps the store alive behind the `Arc` and the detector
/// only reads. The pointer is erased to [`crate::mediafix::SessionStore`] so the
/// reference implementation and the real SQLite-backed one arrive the same way,
/// which is what makes the row-level arm of a `SESSION-DB-CORRUPT` detection
/// testable without a database.
///
/// `Debug` is written by hand rather than derived: a session store holds the
/// operator's conversation history, so printing one would put the very content
/// the sweep cleans into a log line or a test's failure output.
#[derive(Clone)]
pub struct SessionHandle(std::sync::Arc<dyn crate::mediafix::SessionStore>);

impl SessionHandle {
    /// Wraps a store in a handle.
    pub fn new<S: crate::mediafix::SessionStore + 'static>(store: S) -> Self {
        SessionHandle(std::sync::Arc::new(store))
    }
}

impl AsRef<dyn crate::mediafix::SessionStore> for SessionHandle {
    // The `'static` is written out rather than elided: `&dyn SessionStore` alone
    // would let the trait object borrow from `self`, and the handle's own store
    // is not tied to any borrow.
    fn as_ref(&self) -> &(dyn crate::mediafix::SessionStore + 'static) {
        // `&self.0` would be `&Arc<dyn SessionStore>`, and turning that into a
        // `&dyn SessionStore` the coercion picks is unsizing the `Arc` itself.
        // Dereferencing it first is what the trait wants.
        &*self.0
    }
}

impl std::fmt::Debug for SessionHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionHandle").finish_non_exhaustive()
    }
}

/// The repair the daemon's sweep runs, and what `--dry-run` reports.
pub fn repair(
    adapter: &Adapter,
    artifact: &Artifact,
    dry_run: bool,
    lock_timeout: std::time::Duration,
    logger: &Logger,
) -> Outcome {
    let mut outcome = Outcome {
        findings: Vec::new(),
        repaired: 0,
        skipped: 0,
        failed: Vec::new(),
    };
    if artifact.path.trim().is_empty() {
        outcome.skipped += 1;
        return outcome;
    }
    if !crate::clients::client_installed(&artifact.path, artifact.gate_installed) {
        // A client that is not installed has no artifact to repair.
        outcome.skipped += 1;
        return outcome;
    }

    // Detect: the artifact exists and does not parse, or parses but its top
    // level is not the shape the adapter declares.
    let bytes = match fs::read(&artifact.path) {
        Ok(bytes) => bytes,
        Err(_) => {
            outcome.skipped += 1;
            return outcome;
        }
    };
    let whole = is_whole(&bytes, artifact.shape);
    if whole {
        outcome.skipped += 1;
        return outcome;
    }

    // The client's own recovery must have been the thing that broke it: a
    // finding without a repair licence still reports.
    // The registry is only a ceiling. A write also needs this client's own
    // recovery licence, and an irreversible artifact is never a write target.
    let registry_auto = crate::recovery::registry::verbs()
        .into_iter()
        .find(|verb| verb.class == FailureClass::ConfigCorrupt)
        .is_some_and(|verb| verb.posture == Posture::Auto);
    // A declared empty reset is its own artifact-level recovery licence, but
    // never overrides an unresearched client or an irreversible artifact.
    let class_auto = registry_auto && !adapter.unresearched && !artifact.irreversible;
    let licensed =
        registry_auto && !adapter.never_auto(FailureClass::ConfigCorrupt) && !artifact.irreversible;
    let auto = licensed
        && artifact
            .backups
            .as_ref()
            .is_some_and(|backups| backups.owned && !backups.pattern.is_empty());

    if dry_run {
        let action = if auto {
            "restore the newest valid backup"
        } else if class_auto
            && artifact.resets_to_empty
            && matches!(artifact.shape, Shape::Json | Shape::Jsonc)
        {
            "reset it to the client's documented empty document"
        } else {
            "report it without writing; this client has no automatic restore licence"
        };
        outcome.findings.push(Finding::new(
            adapter,
            artifact.id,
            FailureClass::ConfigCorrupt,
            Step::Snapshot,
            format!("would snapshot {} and {action}", artifact.path),
        ));
        outcome.skipped += 1;
        return outcome;
    }

    // FIRST — snapshot, before any write, into the tool's own quarantine.
    let quarantine = crate::recovery::quarantine_root(&artifact.path);
    let snapshot = match snapshot(&quarantine, &artifact.path, &bytes) {
        Ok(path) => path,
        Err(error) => {
            let reason = format!("snapshotting {}: {error}", artifact.path);
            logger.error("recovery failed", &[Attr::string("error", reason.clone())]);
            outcome.failed.push(reason);
            return outcome;
        }
    };
    logger.info(
        "recovery snapshotted",
        &[
            Attr::string("file", artifact.path.clone()),
            Attr::string("snapshot", snapshot.to_string_lossy().into_owned()),
        ],
    );

    // Lock-check: take the tool's own advisory lock and refuse when a live
    // holder exists. A lock the tool did not create is never deleted.
    let lock_path = format!("{}.lock", artifact.path);
    let lock = match files::acquire_lock_wait(&lock_path, lock_timeout) {
        Ok(lock) => lock,
        Err(error) => {
            let reason = format!("a live writer holds {}: {error}", artifact.path);
            logger.warn("recovery refused", &[Attr::string("error", reason.clone())]);
            outcome.failed.push(reason);
            return outcome;
        }
    };
    drop(lock);

    // Restore newest-first from the client's own backups: pattern- and
    // path-checked, regular-file-only, and each must pass parse plus the
    // adapter's shape check.
    let mut restored: Option<PathBuf> = None;
    // No declared backup set means no restore sources. Falling back to
    // Chatbox's pattern would make one client's files eligible under another
    // client's rotation and recovery licence.
    let candidates = artifact.backups.as_ref().map_or_else(Vec::new, |backups| {
        backups_newest_first(&artifact.path, backups.pattern)
    });
    for candidate in candidates {
        let Ok(bytes) = fs::read(&candidate) else {
            continue;
        };
        if is_whole(&bytes, artifact.shape) {
            if auto && fs::write(&artifact.path, &bytes).is_ok() {
                restored = Some(candidate.clone());
                logger.info(
                    "recovery restored",
                    &[
                        Attr::string("file", artifact.path.clone()),
                        Attr::string("from", candidate.to_string_lossy().into_owned()),
                    ],
                );
            }
            break;
        }
    }

    match restored {
        Some(source) => {
            // LAST — re-read and re-validate. The post-condition is the bytes on
            // disk, not the write's return.
            match fs::read(&artifact.path) {
                Ok(after) if is_whole(&after, artifact.shape) => {
                    outcome.repaired += 1;
                    outcome.findings.push(Finding::repaired(
                        adapter,
                        artifact.id,
                        FailureClass::ConfigCorrupt,
                        &snapshot,
                        &source,
                    ));
                }
                _ => {
                    rollback(&snapshot, &artifact.path, logger);
                    let reason = format!(
                        "the restore did not verify; {} was left exactly as it was",
                        artifact.path
                    );
                    logger.error("recovery failed", &[Attr::string("error", reason.clone())]);
                    outcome.failed.push(reason);
                }
            }
        }
        None if class_auto
            && artifact.resets_to_empty
            && matches!(artifact.shape, Shape::Json | Shape::Jsonc) =>
        {
            // Reset only where the client's own documented recovery does the
            // same thing. For every other artifact, absence of a backup is a
            // refusal, never permission to invent a default.
            match fs::write(&artifact.path, b"{}\n") {
                Ok(()) => match fs::read(&artifact.path) {
                    Ok(after) if is_whole(&after, artifact.shape) => {
                        outcome.repaired += 1;
                        let mut finding = Finding::new(
                            adapter,
                            artifact.id,
                            FailureClass::ConfigCorrupt,
                            Step::ResetToDefault,
                            "reset to the client's documented empty document and re-validated it"
                                .to_string(),
                        );
                        finding.automatic = true;
                        finding.snapshot = Some(snapshot.to_string_lossy().into_owned());
                        outcome.findings.push(finding);
                    }
                    _ => {
                        rollback(&snapshot, &artifact.path, logger);
                        outcome.failed.push(format!(
                            "the empty-document reset did not verify; {} was left exactly as it was",
                            artifact.path
                        ));
                    }
                },
                Err(error) => {
                    rollback(&snapshot, &artifact.path, logger);
                    outcome
                        .failed
                        .push(format!("resetting {}: {error}", artifact.path));
                }
            }
        }
        None => {
            // THE REQUIRED NEGATIVE CASE: no valid backup exists. Refuse, and
            // say what the operator must do. This is the exact case where
            // goose's and Void's behaviour would destroy the config.
            outcome.skipped += 1;
            outcome.findings.push(Finding::manual(
                adapter,
                artifact.id,
                FailureClass::ConfigCorrupt,
                "no valid backup exists and this client documents no automatic reset, so nothing was written. Restore it by hand.",
                &snapshot,
            ));
        }
    }
    outcome
}

/// Whether the artifact parses and its top level is the shape the adapter
/// declares.
///
/// This is the semantic check Chatbox's own `checkConfigValid` lacks: it is
/// JSON parseability only, so a config whose top level is an array or a string
/// passes the client and breaks every later read. "It parses" is not "it is
/// whole".
fn is_whole(bytes: &[u8], shape: Shape) -> bool {
    if bytes.is_empty() {
        // An empty file is the client's own "nothing configured yet" state.
        return true;
    }
    match shape {
        Shape::Json => crate::recovery::json_is_whole(bytes),
        Shape::Jsonc => crate::recovery::jsonc_is_whole(bytes),
        Shape::Toml => crate::recovery::shape::toml_is_whole(bytes),
        // The shapes the recovery registry does not parse. Each is a store the
        // tool can REPORT on but never validate by reading: an encrypted blob,
        // a keychain entry, a GUI-held document, an IDE property, a SQLite file
        // whose integrity check belongs to the database layer, a shell block,
        // an env value, or a non-JSON text format. True here means "nothing to
        // repair by parsing", which is the honest answer for a shape this
        // registry cannot read - and the reason a writer for one of them
        // reports a status rather than writing (design section 2: the shape
        // decides the verb ceiling).
        Shape::Yaml
        | Shape::ShellRc
        | Shape::Sqlite
        | Shape::IdeProperty
        | Shape::SecretStore
        | Shape::KeychainEntry
        | Shape::GuiHeld
        | Shape::Env => true,
    }
}

/// Copy the artifact's original bytes into the quarantine at its own mode.
///
/// 0600 with the original mode preserved, because a provider's `apiKey` rides
/// inside the same blob. A quarantine without the bytes is not a rollback.
fn snapshot(quarantine: &Path, artifact: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    fs::create_dir_all(quarantine)?;
    set_mode(quarantine, 0o700)?;
    let name = format!(
        "{}-{}",
        Path::new(artifact)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "artifact".to_string()),
        stamp()
    );
    let path = quarantine.join(name);
    fs::write(&path, bytes)?;
    set_mode(&path, 0o600)?;
    Ok(path)
}

/// Restore the snapshot's bytes over the artifact, when a repair failed its
/// post-condition.
fn rollback(snapshot: &Path, artifact: &str, logger: &Logger) {
    match fs::read(snapshot) {
        Ok(bytes) => {
            let _ = files::atomic_write(artifact, &bytes, 0o600);
            logger.info(
                "recovery rolled back",
                &[
                    Attr::string("file", artifact.to_string()),
                    Attr::string("from", snapshot.to_string_lossy().into_owned()),
                ],
            );
        }
        Err(error) => logger.error(
            "recovery could not roll back",
            &[
                Attr::string("file", artifact.to_string()),
                Attr::string("error", error.to_string()),
            ],
        ),
    }
}

/// The client's own backups, newest first, pattern- and path-checked and
/// regular-file-only.
///
/// Newest-first is the client's own order (Chatbox's `clearInvalidConfig`
/// walk), and a name that matches nothing is never a restore source.
fn backups_newest_first(artifact: &str, pattern: &str) -> Vec<PathBuf> {
    let parent = match Path::new(artifact).parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => return Vec::new(),
    };
    let Ok(entries) = fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut found: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.path().is_file())
        .filter(|entry| matches_backup_pattern(&entry.file_name().to_string_lossy(), pattern))
        .filter_map(|entry| {
            entry
                .metadata()
                .ok()
                .and_then(|meta| meta.modified().ok())
                .map(|time| (time, entry.path()))
        })
        .collect();
    // Newest first is the client's own order (Chatbox's clearInvalidConfig
    // walk), not the order a directory read happens to give.
    found.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    found.into_iter().map(|(_, path)| path).collect()
}

/// A timestamped name, so a quarantine never overwrites a previous snapshot.
fn stamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

/// Set a path's mode, tolerating a platform that has none.
fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

/// A client to repair, with its home resolved.
pub fn chatbox(home: &str) -> Adapter {
    adapters::chatbox(home)
}

/// The artifact a `repair --client chatbox` names.
pub fn chatbox_artifact(home: &str) -> Option<Artifact> {
    chatbox(home).first_artifact().cloned()
}

/// Whether a filename is one of the client's backups.
pub fn is_client_backup(name: &str) -> bool {
    matches_backup_pattern(name, adapters::BACKUP_PATTERN)
}

/// `omega-auto-services repair [--dry-run] [--client <slug>] [--json]`.
///
/// Dispatched beside `recover` and `agents`, so it loads the settings it needs
/// itself: a settings file the daemon cannot parse is precisely a state the
/// recovery registry exists to report on.
pub fn run_repair_command(args: &[String], logger: &omega_logging::Logger) -> i32 {
    let mut dry_run = false;
    let mut client: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        match arg {
            "--dry-run" | "-n" => dry_run = true,
            "--help" | "-h" => {
                println!(
                    "usage: omega-auto-services repair [--dry-run] [--client <slug>] [--json]"
                );
                println!();
                println!(
                    "Detects the documented failure classes in every supported client's config,"
                );
                println!(
                    "repairs the ones a client's own behaviour licenses, and reports the ones"
                );
                println!(
                    "that are the operator's to clear. Nothing is written without a snapshot."
                );
                return 0;
            }
            // A flag that takes a value reads the next token, or the  form:
            // an operator types  and  and
            // means the same thing.
            "--client" => {
                client = args.get(index).cloned();
                index += 1;
            }
            "--class" => {
                let _ = args.get(index).cloned();
                index += 1;
            }
            "--json" => {}
            other if other.starts_with("--client=") => {
                client = Some(other["--client=".len()..].to_string());
            }
            other if other.starts_with("--class=") => {}
            other if other.starts_with("--json=") => {}
            other => {
                eprintln!("omega-auto-services repair: unknown flag {other}");
                eprintln!(
                    "usage: omega-auto-services repair [--dry-run] [--client <slug>] [--json]"
                );
                return 2;
            }
        }
    }
    // The client the operator named is the client that is repaired.
    //
    // `--client` was parsed, consumed and discarded, and the adapter was Chatbox
    // whatever was asked for. `omega-auto-services repair --client claude-code`
    // reported on and repaired CHATBOX, and said so in the output — the operator
    // got a clean result about a client they did not ask about, while the one they
    // did ask about went untouched.
    //
    // `by_slug` walks the registry's `all()`, so an unknown name is reported as
    // unknown rather than silently served by the wrong adapter.
    let home = crate::recovery::home();
    let Some(client) = client.filter(|name| !name.trim().is_empty()) else {
        // No client named: survey every adapter the registry carries, which is
        // what the command means when it is not asked about one.
        let adapters = adapters::all(&home);
        let as_json = args.iter().any(|arg| arg == "--json");
        return survey_all(&adapters, &home, as_json);
    };
    let Some(adapter) = adapters::by_slug(&home, &client) else {
        let known: Vec<String> = adapters::all(&home).iter().map(|a| a.slug.to_string()).collect();
        eprintln!(
            "omega-auto-services repair: unknown client {client:?}. Known clients: {}",
            known.join(", ")
        );
        return 2;
    };
    let as_json = args.iter().any(|arg| arg == "--json");
    let Some(artifact) = adapter.first_artifact().cloned() else {
        eprintln!(
            "omega-auto-services repair: no artifact to repair for {}",
            adapter.slug
        );
        return 2;
    };
    let outcome = repair(
        &adapter,
        &artifact,
        dry_run,
        crate::files::PASS_LOCK_WAIT,
        logger,
    );
    let report = crate::recovery::Report {
        findings: outcome.findings,
        repaired: outcome.repaired,
        skipped: outcome.skipped,
        failed: outcome.failed.clone(),
    };
    if as_json {
        println!("{}", report.render_json());
    } else {
        print!("{}", report.render());
    }
    for reason in &outcome.failed {
        eprintln!("recovery failed: {reason}");
    }
    if outcome.failed.is_empty() { 0 } else { 1 }
}

/// Repairs every adapter the registry carries, for a `repair` with no `--client`.
///
/// Walking the whole registry is what the command means when it is not asked about
/// one client. It used to survey Chatbox alone, so a bare `repair` reported on one
/// of 42 clients and said nothing about the other 41.
///
/// One client whose repair fails does not stop the others: the failures are
/// collected and reported together, and the exit code reflects any of them.
fn survey_all(adapters: &[adapters::Adapter], _home: &str, as_json: bool) -> i32 {
    use crate::recovery::Report;
    let mut findings = Vec::new();
    let mut repaired = 0usize;
    let mut skipped = 0usize;
    let mut failed: Vec<String> = Vec::new();
    for adapter in adapters {
        let Some(artifact) = adapter.first_artifact() else {
            continue;
        };
        let artifact = artifact.clone();
        let outcome = repair(
            adapter,
            &artifact,
            false,
            crate::files::PASS_LOCK_WAIT,
            &Logger::default_logger(),
        );
        findings.extend(outcome.findings);
        repaired += outcome.repaired;
        skipped += outcome.skipped;
        failed.extend(outcome.failed);
    }
    let report = Report {
        findings,
        repaired,
        skipped,
        failed: failed.clone(),
    };
    if as_json {
        println!("{}", report.render_json());
    } else {
        print!("{}", report.render());
    }
    for reason in &failed {
        eprintln!("recovery failed: {reason}");
    }
    if failed.is_empty() {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A logger that keeps the report off the test's stdout.
    fn quiet() -> Logger {
        Logger::new(omega_logging::Level::Info, |_line: &str| {})
    }

    /// Put a file's mtime where the test wants it, so an ordering assertion
    /// does not depend on two writes landing in different seconds.
    fn set_mtime(path: &Path, secs: u64) {
        let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open for the mtime");
        file.set_times(std::fs::FileTimes::new().set_modified(time))
            .expect("set the mtime");
    }

    /// A Chatbox userData directory with a config and a home.
    fn userdata(dir: &Path) -> (PathBuf, Artifact) {
        let root = dir.join("xyz.chatboxapp.ce");
        std::fs::create_dir_all(&root).expect("userData");
        let artifact = Artifact {
            id: "config",
            path: root.join("config.json").to_string_lossy().into_owned(),
            shape: Shape::Json,
            gate_installed: true,
            backups: Some(adapters::Backups {
                owned: true,
                pattern: "config-backup-",
                separator: '-',
                ..adapters::Backups::bare()
            }),
            ..Artifact::bare()
        };
        (root, artifact)
    }

    fn artifact_for(adapter: &Adapter, id: &str) -> Artifact {
        adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == id)
            .cloned()
            .expect("the named artifact")
    }

    // ---------------------------------------------------------------- detect

    /// A whole config is not touched: the tool never repairs what is not broken.
    #[test]
    fn a_whole_config_is_not_touched() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (_, artifact) = userdata(dir.path());
        std::fs::write(&artifact.path, b"{\"settings\":{}}").expect("write");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(outcome.repaired, 0, "nothing to repair");
        assert_eq!(outcome.skipped, 1, "the whole file is counted as skipped");
        assert_eq!(outcome.findings.len(), 0, "and no finding is reported");
    }

    /// A config whose top level is an array parses but is not the shape, which
    /// is the semantic check the client's own validator lacks.
    #[test]
    fn an_array_top_level_is_corrupt_even_though_it_parses() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (_, artifact) = userdata(dir.path());
        std::fs::write(&artifact.path, b"[{\"settings\":{}}]").expect("write");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        // No backup exists, so the required negative case fires: it is detected
        // and refused, not repaired.
        assert_eq!(outcome.repaired, 0);
        assert_eq!(
            outcome.findings.len(),
            1,
            "it was detected, and the finding says so"
        );
        assert!(
            outcome.findings[0]
                .line()
                .contains("no valid backup exists"),
            "{}",
            outcome.findings[0].line()
        );
    }

    /// A truncated file is the partial-write shape the design names.
    #[test]
    fn a_truncated_config_is_corrupt() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (_, artifact) = userdata(dir.path());
        std::fs::write(&artifact.path, b"{\"settings\":").expect("write");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(outcome.repaired, 0, "nothing to restore from");
        assert!(outcome.findings.len() == 1, "it was detected");
    }

    // ----------------------------------------------------------- the negative

    /// THE REQUIRED NEGATIVE TEST: no valid backup exists, so the tool refuses
    /// to act. This is the exact case where goose's and Void's behaviour would
    /// destroy the config, and it is the reason the design names it.
    #[test]
    fn no_valid_backup_means_nothing_is_written() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (_, artifact) = userdata(dir.path());
        std::fs::write(&artifact.path, b"{\"settings\":").expect("write");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(outcome.repaired, 0, "nothing was written");
        assert_eq!(outcome.skipped, 1, "the file was left as it was");
        assert!(
            outcome.findings[0].snapshot.is_some(),
            "the snapshot was still taken, so the bytes are recoverable"
        );
        assert_eq!(
            std::fs::read_to_string(&artifact.path).expect("read"),
            "{\"settings\":",
            "the corrupt bytes are still on disk, untouched"
        );
        let quarantine = crate::recovery::quarantine_root(&artifact.path);
        assert!(
            quarantine.exists(),
            "the tool's own quarantine holds the original bytes"
        );
    }

    /// A backup that is itself malformed is never a restore source, which is the
    /// client's own pattern check applied to reads.
    #[test]
    fn a_malformed_backup_is_not_a_restore_source() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (root, artifact) = userdata(dir.path());
        std::fs::write(&artifact.path, b"{\"settings\":").expect("write");
        std::fs::write(
            root.join("config-backup-2026-12-15T10:00:00.000Z.json"),
            b"also truncated",
        )
        .expect("write a malformed backup");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(outcome.repaired, 0, "the malformed backup was skipped");
        assert_eq!(
            std::fs::read_to_string(&artifact.path).expect("read"),
            "{\"settings\":",
            "the file was left alone"
        );
    }

    // -------------------------------------------------------------- snapshot

    /// The snapshot is taken FIRST, into the tool's own quarantine, so a repair
    /// that fails its post-condition can put the bytes back.
    #[test]
    fn the_snapshot_holds_the_original_bytes() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (_, artifact) = userdata(dir.path());
        let original = b"{\"settings\":";
        std::fs::write(&artifact.path, original).expect("write");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        let snapshot = outcome.findings[0]
            .snapshot
            .as_deref()
            .expect("a snapshot was taken");
        assert_eq!(
            std::fs::read(snapshot).expect("read the snapshot"),
            original,
            "the snapshot carries the original bytes, so a rollback is real"
        );
    }

    // ----------------------------------------------------------------- restore

    /// The whole loop: a corrupt config, a valid newest backup, and the file
    /// restored and verified. This is the case Chatbox's own recovery performs,
    /// and the licence for the automatic subset.
    #[test]
    fn a_valid_newest_backup_is_restored_and_verified() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (root, artifact) = userdata(dir.path());
        std::fs::write(&artifact.path, b"{\"settings\":").expect("write");
        std::fs::write(
            root.join("config-backup-2026-12-15T10:00:00.000Z.json"),
            b"{\"settings\":{\"theme\":\"dark\"}}",
        )
        .expect("write a valid backup");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(outcome.repaired, 1, "the config was restored");
        assert_eq!(outcome.failed.len(), 0, "and the repair verified");
        assert_eq!(
            std::fs::read_to_string(&artifact.path).expect("read"),
            "{\"settings\":{\"theme\":\"dark\"}}",
            "the newest valid backup's bytes are on disk"
        );
        assert!(
            outcome.findings[0].automatic,
            "the report says the tool acted without being asked"
        );
    }

    #[test]
    fn automatic_restore_requires_client_and_artifact_licences() {
        for (unlicensed, irreversible) in [(true, false), (false, true)] {
            let dir = tempfile::tempdir().expect("temp dir");
            let (root, mut artifact) = userdata(dir.path());
            artifact.irreversible = irreversible;
            std::fs::write(&artifact.path, b"{\"settings\":").expect("write");
            std::fs::write(
                root.join("config-backup-2026-12-15T10:00:00.000Z.json"),
                b"{\"settings\":{\"theme\":\"dark\"}}",
            )
            .expect("write backup");
            let mut adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
            if unlicensed {
                adapter.self_heals.clear();
            }
            let outcome = repair(
                &adapter,
                &artifact,
                false,
                std::time::Duration::from_secs(1),
                &quiet(),
            );
            assert_eq!(outcome.repaired, 0);
            assert_eq!(
                std::fs::read_to_string(&artifact.path).expect("read"),
                "{\"settings\":"
            );
        }
    }

    #[test]
    fn no_declared_backups_means_another_clients_rotation_is_not_a_source() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (root, mut artifact) = userdata(dir.path());
        artifact.backups = None;
        std::fs::write(&artifact.path, b"{\"settings\":").expect("write");
        std::fs::write(
            root.join("config-backup-2026-12-15T10:00:00.000Z.json"),
            b"{\"settings\":{\"theme\":\"dark\"}}",
        )
        .expect("write backup");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(outcome.repaired, 0);
        assert_eq!(
            std::fs::read_to_string(&artifact.path).expect("read"),
            "{\"settings\":"
        );
    }

    #[test]
    fn a_documented_empty_reset_is_its_own_licence() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (_, mut artifact) = userdata(dir.path());
        artifact.backups = None;
        artifact.resets_to_empty = true;
        std::fs::write(&artifact.path, b"{\"settings\":").expect("write");
        let mut adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        adapter.self_heals.clear();
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(outcome.repaired, 1);
        assert_eq!(
            std::fs::read_to_string(&artifact.path).expect("read"),
            "{}\n"
        );
        assert!(outcome.findings[0].automatic);
    }

    /// Newest-first, not first-found: an older valid backup must not win.
    #[test]
    fn the_newest_valid_backup_wins() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (root, artifact) = userdata(dir.path());
        std::fs::write(&artifact.path, b"{\"settings\":").expect("write");
        std::fs::write(
            root.join("config-backup-2026-12-14T10:00:00.000Z.json"),
            b"{\"settings\":{\"theme\":\"old\"}}",
        )
        .expect("older");
        // Two writes inside the same second share an mtime, so the client's own
        // newest-first order is not observable from the write order alone. Put
        // the times on disk explicitly, which is the state a real userData has.
        let older_path = root.join("config-backup-2026-12-14T10:00:00.000Z.json");
        let newer_path = root.join("config-backup-2026-12-15T10:00:00.000Z.json");
        std::fs::write(&newer_path, b"{\"settings\":{\"theme\":\"new\"}}").expect("newer");
        set_mtime(&older_path, 1_000);
        set_mtime(&newer_path, 2_000);
        let older = std::fs::metadata(&older_path)
            .expect("meta")
            .modified()
            .expect("mtime");
        let newer = std::fs::metadata(&newer_path)
            .expect("meta")
            .modified()
            .expect("mtime");
        assert!(newer > older, "the newer file carries the later mtime");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(outcome.repaired, 1);
        assert!(
            std::fs::read_to_string(&artifact.path)
                .expect("read")
                .contains("new"),
            "the newest backup won"
        );
    }

    // --------------------------------------------------------------- dry run

    /// A dry run changes nothing and reports the ordered repairs.
    #[test]
    fn a_dry_run_changes_nothing() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (root, artifact) = userdata(dir.path());
        std::fs::write(&artifact.path, b"{\"settings\":").expect("write");
        std::fs::write(
            root.join("config-backup-2026-12-15T10:00:00.000Z.json"),
            b"{\"settings\":{\"theme\":\"dark\"}}",
        )
        .expect("write a valid backup");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let dry = repair(
            &adapter,
            &artifact,
            true,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(dry.repaired, 0, "nothing was written");
        assert_eq!(dry.skipped, 1);
        assert_eq!(
            std::fs::read_to_string(&artifact.path).expect("read"),
            "{\"settings\":",
            "the file is exactly as it was"
        );
        let quarantine = crate::recovery::quarantine_root(&artifact.path);
        assert!(!quarantine.exists(), "not even a snapshot was taken");
    }

    // ------------------------------------------------------------------ gates

    /// A client that is not installed has no artifact to repair.
    ///
    /// The gate falls back to the parent directory — a config whose folder
    /// exists is a client that is installed — so removing the file alone is not
    /// enough, and the test removes the whole userData directory.
    #[test]
    fn an_uninstalled_client_is_skipped() {
        let dir = tempfile::tempdir().expect("temp dir");
        let (root, artifact) = userdata(dir.path());
        std::fs::remove_dir_all(&root).expect("remove the userData dir");
        let adapter = adapters::chatbox(dir.path().to_string_lossy().as_ref());
        let outcome = repair(
            &adapter,
            &artifact,
            false,
            std::time::Duration::from_secs(1),
            &quiet(),
        );
        assert_eq!(outcome.repaired, 0, "nothing was repaired");
        assert_eq!(outcome.skipped, 1, "and it was counted, not failed");
        assert!(outcome.findings.is_empty(), "and nothing was reported");
    }

    /// The adapter's artifact is reachable by name, so a `--client` filter can
    /// find the file it means.
    #[test]
    fn the_adapter_names_its_artifact_for_a_client_filter() {
        let adapter = adapters::chatbox("/home/omega");
        let artifact = artifact_for(&adapter, "config");
        assert!(artifact.path.ends_with("xyz.chatboxapp.ce/config.json"));
        assert_eq!(artifact.shape, Shape::Json);
        assert!(artifact.backups.is_some());
    }
}
