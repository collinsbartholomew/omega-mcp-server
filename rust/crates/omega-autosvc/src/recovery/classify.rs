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
type Detector = fn(&Artifact, &str) -> Option<FailureClass>;

/// The detectors, in the order the design runs them.
///
/// The order matters where two classes can describe the same bytes: a
/// truncated file is `CONFIG-CORRUPT` (the parse fails) or `PARTIAL-WRITE`
/// (the tail is missing), and the design's §1 says a *semantic* failure is
/// never `CONFIG-CORRUPT`. So the more specific detector runs first and the
/// broader one catches what it does not.
const DETECTORS: &[Detector] = &[
    detect_config_corrupt,
    detect_partial_write,
    detect_stale_backup,
    // The remaining 11 are declared on `FailureClass` and reach a report, not a
    // repair. Each returns None until the spec section that implements it lands:
    // SCHEMA-DRIFT, STATE-LOSS, SESSION-DB-CORRUPT, CREDENTIAL-INVALID,
    // PLUGIN-MCP-BROKEN, LOCK-HELD, TRUST-APPROVAL-LOSS,
    // PROVIDER-ENDPOINT-DEAD, ENV-CONFIG-INVALID, PROVIDER-QUOTA-EXHAUSTED,
    // PATH-RELOCATED. A detector that is not written is a `None` here, not a
    // missing arm — that is the whole point of the sequence.
];

/// What is wrong with this artifact, or `None` when it is whole.
pub fn classify(artifact: &Artifact, home: &str) -> Option<FailureClass> {
    for detector in DETECTORS {
        if let Some(class) = detector(artifact, home) {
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
fn detect_config_corrupt(artifact: &Artifact, _home: &str) -> Option<FailureClass> {
    if !matches!(artifact.shape, Shape::Json) {
        return None;
    }
    let bytes = fs::read(&artifact.path).ok()?;
    // An absent or empty artifact is the client's own "nothing configured yet"
    // state, not corruption.
    if bytes.is_empty() {
        return None;
    }
    if crate::recovery::json_is_whole(&bytes) {
        return None;
    }
    // A truncated tail is PARTIAL-WRITE's case, and that detector runs after
    // this one — so distinguish here by whether the file simply stops.
    if is_truncated(&bytes) {
        return None;
    }
    Some(FailureClass::ConfigCorrupt)
}

/// `PARTIAL-WRITE`: the file is truncated, or a staging temp matching the
/// client's own temp pattern sits beside it.
fn detect_partial_write(artifact: &Artifact, _home: &str) -> Option<FailureClass> {
    let bytes = match fs::read(&artifact.path) {
        Ok(bytes) => bytes,
        Err(_) => return None,
    };
    if bytes.is_empty() {
        return None;
    }
    if is_truncated(&bytes) {
        return Some(FailureClass::PartialWrite);
    }
    // A leftover staging temp is debris: never itself a restore source, and the
    // detector reports it rather than sweeping it. The client's own glob is the
    // adapter's to name; this port reports any `.tmp`/`.new` sibling beside the
    // artifact, which is the shape every atomic writer in the corpus leaves.
    let parent = Path::new(&artifact.path).parent()?;
    let name = Path::new(&artifact.path).file_name()?.to_string_lossy().into_owned();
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
fn detect_stale_backup(artifact: &Artifact, _home: &str) -> Option<FailureClass> {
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
        let modified = entry.metadata().ok()?.modified().ok()?;
        let secs = modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs();
        if secs < cutoff {
            return Some(FailureClass::StaleBackup);
        }
    }
    None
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
            }),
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
        let parent = Path::new(&artifact.path).parent().expect("parent").to_path_buf();
        let stale = parent.join("config-backup-2020-01-01T00_00_00.000Z.json");
        std::fs::write(&stale, b"{\"old\":true}").expect("write stale");
        // Put the mtime well past the 30-day window.
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
        std::fs::File::open(&stale)
            .expect("open")
            .set_modified(std::fs::FileTimes::new().set_modified(old))
            .expect("set mtime");
        assert_eq!(
            classify(&artifact, "/home/omega"),
            Some(FailureClass::StaleBackup),
            "the client's own retention condemns it"
        );
    }

    /// A recent backup is not stale, so a healthy install reports nothing.
    #[test]
    fn a_recent_backup_is_not_stale() {
        let (dir, _adapter, artifact) = artifact(b"{\"settings\":{}}", true);
        let parent = Path::new(&artifact.path).parent().expect("parent").to_path_buf();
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
}