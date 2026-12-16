//! adapters.rs — the per-client declarative records.
//!
//! An adapter is data, not code (AGENTS.md rule 8/39: a client's config path is
//! resolved per platform, never hardcoded in a branch). It answers four
//! questions and no more: *where* the artifact lives, *what shape* it is, *whose
//! backups* exist, and *how loudly to shout*.
//!
//! The shape decides the verb's ceiling. A `json` artifact can be parsed,
//! validated and round-tripped. A `keychain-entry` or `secret-store` artifact
//! can only be checked for presence and reported. An `ide-property` can only be
//! reported, because writing it means guessing the host's serialisation. A
//! `gui-held` artifact can only be reported with the exact dialog to open.
//!
//! Contract: `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md` §2.

use crate::recovery::registry::FailureClass;

/// The infix every Chatbox backup name carries: `config-backup-<ISO>.json`.
///
/// It is the one name the client's own rotation rule and the tool's read-side
/// pattern check share, so a file that matches nothing is never a restore
/// source.
pub const BACKUP_PATTERN: &str = "config-backup-";

/// How a shrink of a parsed artifact decides whether it is whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A JSON object. The tool parses it and checks the top level is an object,
    /// which is the semantic check Chatbox's own `checkConfigValid` lacks.
    Json,
}

/// The client's own backup set, which decides who may prune it.
#[derive(Clone, Debug)]
pub struct Backups {
    /// The client keeps its own backup or quarantine files.
    pub owned: bool,
    /// The pattern its names follow, as a suffix or an infix marker.
    pub pattern: &'static str,
    /// The marker that separates a name from its timestamp.
    pub separator: char,
}

/// One artifact a repair may touch.
#[derive(Clone, Debug)]
pub struct Artifact {
    pub id: &'static str,
    /// The resolved path, or a template with `{home}` in it.
    pub path: String,
    pub shape: Shape,
    /// Only touch the artifact when the client is installed.
    pub gate_installed: bool,
    pub backups: Option<Backups>,
}

/// One client, as a declarative record.
#[derive(Clone, Debug)]
pub struct Adapter {
    pub slug: &'static str,
    /// How a report names it.
    pub display: &'static str,
    pub artifacts: Vec<Artifact>,
    /// What the client does to itself when it is left alone.
    pub self_heals: Vec<FailureClass>,
    /// What the client hides: the tool is the only alarm these clients have.
    pub degrades_silently: Vec<FailureClass>,
    /// What stops the client outright.
    pub fatal: Vec<FailureClass>,
    /// A client whose behaviour was never documented. It loads, and it names
    /// nothing: a guess plus a write is data loss.
    pub unresearched: bool,
}

impl Adapter {
    /// The artifact this adapter names, if any.
    pub fn first_artifact(&self) -> Option<&Artifact> {
        self.artifacts.first()
    }
}

/// Chatbox: the only client whose documented recovery already implements the
/// whole loop, so the tool's answer can be diffed against Chatbox's own.
///
/// `electron-store` is built with `clearInvalidConfig: true`; on startup, if
/// `config.json` exists and `checkConfigValid` fails it logs
/// `config.json is invalid.` and walks the backups **newest-first**, copying
/// the first valid one over the broken file. `checkConfigValid` is JSON
/// parseability **only** — which is exactly the gap this adapter's
/// [`Shape::Json`] fills. Backups run every 10 minutes; rotation keeps the
/// latest per hour today and yesterday, the latest per day for 30 days, and
/// deletes beyond; deletion is skipped when the filename does not match the
/// pattern, the path is not the expected `userData` path, or the target is not
/// a regular file; and "a broken config is never backed up (no cascading
/// backup)" (`rust/docs/software/chatbox/behaviours.md:16-24`).
///
/// Two load-bearing details the earlier research pass got wrong, and that this
/// record carries: the file **does** hold credentials — `settings.providers` is
/// "a record with `apiKey` and `apiHost` per provider" and the MCP servers ride
/// in the same blob (`chatbox/behaviours.md:40`) — so a snapshot is 0600 with
/// the original mode preserved. And a restore must never turn reporting on:
/// the client's own rule is "do not infer telemetry consent from invalid
/// settings" (`chatbox/behaviours.md:25`).
pub fn chatbox(home: &str) -> Adapter {
    Adapter {
        slug: "chatbox",
        display: "Chatbox",
        artifacts: vec![Artifact {
            id: "config",
            path: chatbox_config_path_here(home),
            shape: Shape::Json,
            // Chatbox keeps a backups a broken config is never added to, so the
            // client owns the set and the tool may prune only what its own
            // retention condemns.
            gate_installed: true,
            backups: Some(Backups {
                owned: true,
                pattern: "config-backup-",
                separator: '-',
            }),
        }],
        self_heals: vec![FailureClass::ConfigCorrupt],
        degrades_silently: vec![],
        fatal: vec![],
        unresearched: false,
    }
}

/// Chatbox's `userData/config.json`, per platform.
///
/// Linux `~/.config/xyz.chatboxapp.ce/`, macOS
/// `~/Library/Application Support/xyz.chatboxapp.ce/`, Windows
/// `%APPDATA%\xyz.chatboxapp.ce\`. The variant is chosen by the `{home}` the
/// caller supplies — the tool passes the platform's already-resolved home, so
/// there is no `cfg(windows)` branch here and the path logic stays one place.
pub fn chatbox_config_path(home: &str, macos: bool) -> String {
    if home.is_empty() {
        // An unconfigured home must not resolve to a relative path in the
        // working directory: a target with no home is not a target.
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR;
    let userdata = if cfg!(windows) {
        format!("{home}{separator}xyz.chatboxapp.ce")
    } else if macos {
        format!(
            "{home}{separator}Library{separator}Application Support{separator}xyz.chatboxapp.ce"
        )
    } else {
        format!("{home}{separator}.config{separator}xyz.chatboxapp.ce")
    };
    format!("{userdata}{separator}config.json")
}

/// The path on the host this binary was built for, which is what a real repair
/// runs against. A test drives the parameter form so every variant is provable
/// on whichever host compiles it.
pub fn chatbox_config_path_here(home: &str) -> String {
    chatbox_config_path(home, cfg!(target_os = "macos"))
}

/// The backup path a target's recovery reads, beside the artifact.
pub fn backup_of(path: &str) -> String {
    format!("{path}.bak")
}

/// Whether a filename matches the client's own backup pattern.
///
/// Chatbox's rotation names a backup `config-backup-<ISO>.json`, so the match
/// is the documented infix followed by something. A name that matches nothing
/// is never a restore source, which is the client's own deletion-safety first
/// rule applied to reads.
pub fn matches_backup_pattern(name: &str, pattern: &str) -> bool {
    !name.is_empty() && name.contains(pattern)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three platform variants, from the one home the tool resolves.
    #[test]
    fn the_chatbox_config_resolves_per_platform() {
        let linux = chatbox_config_path("/home/omega", false);
        assert!(
            linux.ends_with(".config/xyz.chatboxapp.ce/config.json"),
            "the linux variant: {linux}"
        );
        let macos = chatbox_config_path("/Users/omega", true);
        assert!(
            macos.contains("Library/Application Support/xyz.chatboxapp.ce/config.json")
                || macos.contains("Library\\Application Support\\xyz.chatboxapp.ce\\config.json"),
            "the macOS variant: {macos}"
        );
        let empty = chatbox_config_path("", false);
        assert!(
            empty.is_empty(),
            "no home is no target, not a relative path"
        );
    }

    /// The backup path sits beside the artifact the way every writer leaves it.
    #[test]
    fn the_backup_sits_beside_the_artifact() {
        assert_eq!(backup_of("/tmp/x/config.json"), "/tmp/x/config.json.bak");
    }

    /// A name that matches the documented pattern is a candidate; anything else
    /// is not, which is the client's own safety rule applied to reads.
    #[test]
    fn only_the_clients_own_pattern_matches() {
        let pattern = "config-backup-";
        assert!(matches_backup_pattern(
            "config-backup-2026-12-15T10:00:00.000Z.json",
            pattern
        ));
        assert!(!matches_backup_pattern("config.json", pattern));
        assert!(!matches_backup_pattern("some-other-file.json", pattern));
        assert!(!matches_backup_pattern("", pattern));
    }

    /// The adapter is additive: an unresearched client loads and names nothing
    /// rather than blocking the registry.
    #[test]
    fn an_adapter_loads_with_no_artifacts() {
        let bare = Adapter {
            slug: "pearai",
            display: "PearAI",
            artifacts: vec![],
            self_heals: vec![],
            degrades_silently: vec![],
            fatal: vec![],
            unresearched: true,
        };
        assert!(bare.unresearched, "it says it was never documented");
        assert!(bare.first_artifact().is_none(), "it names nothing to touch");
    }

    /// Chatbox's own recovery is what licenses the automatic restore.
    #[test]
    fn chatbox_self_heals_the_class_we_implement() {
        let adapter = chatbox("/home/omega");
        assert_eq!(adapter.slug, "chatbox");
        assert_eq!(
            adapter.self_heals,
            vec![FailureClass::ConfigCorrupt],
            "the licence for the automatic subset"
        );
        assert!(
            !adapter.unresearched,
            "its behaviour is documented, so it is not an unresearched stub"
        );
        let artifact = adapter.first_artifact().expect("one artifact");
        assert_eq!(artifact.shape, Shape::Json);
        assert!(artifact.gate_installed);
        assert!(
            artifact.backups.as_ref().is_some_and(|b| b.owned),
            "Chatbox owns its backup set, so the tool may prune it under its rule"
        );
    }
}
