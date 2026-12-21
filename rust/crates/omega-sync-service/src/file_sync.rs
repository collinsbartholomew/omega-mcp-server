//! File synchronisation between the three nodes: rsync, never git.
//!
//! The operator's direction that shaped this module: drop `git pull`/`git push`
//! entirely and mirror the working trees with rsync, excluding everything each
//! repository's own `.gitignore` excludes. That removes the whole class of
//! failure the git path produced — divergent branches, rejected pushes,
//! auto-commits polluting history, and a 21-repository git cycle costing
//! ~40-50 s per pass per machine.
//!
//! ## How a direction is decided
//!
//! Each node scans its tree into a manifest (path -> size, mtime, kind) and
//! compares it with the peer's manifest against a **shared baseline** recorded
//! in `.omega-sync/files-state.json`. The baseline is what makes this safe
//! without git:
//!
//! - a file that differs on both sides but matches the baseline on one of them
//!   moved only on the other side, so it travels that way;
//! - a file that differs on both sides and matches the baseline on neither was
//!   edited on both — a conflict, resolved by newest mtime and reported;
//! - a file present on one side and absent on the other is a *deletion* when it
//!   matches the baseline, and a *new file* when it does not. Deletions travel,
//!   to a trash directory rather than straight to unlink.
//!
//! ## `.git`
//!
//! `.git` is mirrored too, but under two guards, because a torn repository is
//! worse than a stale one:
//!
//! - a repository whose `.git` holds a lock file (`index.lock`, `HEAD.lock`,
//!   `packed-refs.lock`, …) is skipped for this pass — something is writing to
//!   it right now;
//! - a repository whose two sides have **diverged** is skipped: neither HEAD is
//!   an ancestor of the other, so copying one `.git` over the other would mix
//!   two histories. A repository the peer has that this one has never seen is
//!   treated the same way, since ancestry cannot be checked without the commits.
//!
//! Only one Instabox machine runs at a time, so M1 and M5 converge freely; the
//! guards matter for the link to the local box, where git may be running.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::Paths;
use crate::log::Logger;
use crate::shell::{self, RunOpts};
use crate::Role;

/// One manifest entry: a file's size and mtime, or a symlink's target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// File size in bytes, or the link target's length.
    pub size: i64,
    /// Modification time in whole milliseconds since the epoch.
    pub mtime_ms: i64,
    /// `"f"` for a file, `"l"` for a symlink.
    pub kind: char,
    /// A symlink's target; empty for files.
    pub target: String,
}

impl Entry {
    /// The string two nodes compare to decide whether an entry is identical.
    pub fn sig(&self) -> String {
        if self.kind == 'l' {
            format!("l|{}", self.target)
        } else {
            format!("f|{}|{}", self.size, self.mtime_ms)
        }
    }
}

/// What one synchronisation pass did.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncReport {
    pub ok: bool,
    pub to_remote: usize,
    pub to_local: usize,
    pub deleted_local: usize,
    pub deleted_remote: usize,
    pub conflicts: usize,
    pub unchanged: usize,
    /// `.git` directories mirrored, and those deliberately left alone.
    pub git_synced: usize,
    pub git_skipped: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl SyncReport {
    pub fn empty() -> Self {
        Self { ok: true, ..Default::default() }
    }
}

/// The result of comparing two manifests against the baseline.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub to_remote: Vec<String>,
    pub to_local: Vec<String>,
    pub delete_local: Vec<String>,
    pub delete_remote: Vec<String>,
    pub conflicts: Vec<String>,
    pub unchanged: usize,
    /// The baseline the next pass should start from.
    pub next_baseline: BTreeMap<String, Entry>,
}

/// Paths that are never shared: machine-identifying, volatile, or socket-like.
///
/// This is deliberately a pattern rather than a list of machine names in code:
/// a new machine is covered by the same rule, and the operator can add their own
/// through `uniqueGlobs` or a `.omega-unique` file (AGENTS.md rules 6 and 39).
pub fn is_unique_rel(rel: &str, extra_globs: &[String]) -> bool {
    let builtin = [
        ".omega-unique",
        "machine-one",
        "machine-five",
        "instabox-machine-one",
        "instabox-machine-five",
    ];
    let segments: Vec<&str> = rel.split('/').collect();
    for seg in &segments {
        for b in builtin {
            if *seg == *b || seg.starts_with("machine-one") || seg.starts_with("machine-five") {
                return true;
            }
        }
    }
    if segments.iter().any(|s| *s == ".omega-unique") {
        return true;
    }
    let base = segments.last().copied().unwrap_or("");
    if base.ends_with(".pid") || base.ends_with(".sock") {
        return true;
    }
    if base == ".DS_Store" || base == "Thumbs.db" {
        return true;
    }
    for g in extra_globs {
        let g = g.trim().trim_start_matches("./");
        if g.is_empty() {
            continue;
        }
        if g.contains('*') || g.contains('?') {
            if glob_match(g, rel) {
                return true;
            }
        } else if rel == g || rel.starts_with(&format!("{g}/")) {
            return true;
        }
    }
    false
}

/// A small `*`/`?` glob matcher over a whole relative path.
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    // Iterative wildcard match with backtracking on the last `*`.
    let mut pi = 0usize;
    let mut ti = 0usize;
    let mut star: Option<usize> = None;
    let mut star_t = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' ) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            star_t = ti;
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Files that are volatile or owned by the database engine, never synced.
fn is_excluded_file(rel: &str) -> bool {
    let base = rel.rsplit('/').next().unwrap_or(rel);
    if base.starts_with(".omega-sync-tmp") || base.starts_with(".omega-sync.") {
        return true;
    }
    // The canonical database and its write-ahead files belong to the delta
    // engine, which moves rows between nodes; copying the file would be both
    // enormous and unsafe.
    if rel.contains(".crush/crush.db") || rel.contains("crush-sessions/.crush/crush.db") {
        return true;
    }
    if rel.contains(".crush/logs/") || rel.ends_with(".crush/logs") {
        return true;
    }
    false
}

/// Directories the scanner never descends into.
fn is_excluded_dir(rel: &str, name: &str) -> bool {
    if name == ".git" || name == ".omega-sync" || name == "node_modules" || name == "target" {
        return true;
    }
    if name == ".crush" && (rel.ends_with(".crush/logs") || rel == "crush-sessions/.crush") {
        return true;
    }
    false
}

/// Scan a tree into a manifest, skipping unique, volatile and `.git` paths.
pub fn scan_manifest(root: &Path) -> BTreeMap<String, Entry> {
    let mut out = BTreeMap::new();
    walk(root, root, "", &mut out);
    out
}

fn walk(root: &Path, dir: &Path, rel: &str, out: &mut BTreeMap<String, Entry>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let child_rel = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let path = e.path();
        let ft = e.file_type().unwrap_or_else(|_| std::fs::symlink_metadata(&path).map(|m| m.file_type()).unwrap_or_else(|_| std::fs::Metadata::new().file_type()));
        if ft.is_symlink() {
            if is_excluded_file(&child_rel) {
                continue;
            }
            if let Ok(target) = std::fs::read_link(&path) {
                let meta = std::fs::symlink_metadata(&path).ok();
                let mtime = meta
                    .as_ref()
                    .and_then(|m| m.modified().ok())
                    .map(|t| t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0))
                    .unwrap_or(0);
                out.insert(
                    child_rel,
                    Entry { size: target.to_string_lossy().len() as i64, mtime_ms: mtime, kind: 'l', target: target.to_string_lossy().into_owned() },
                );
            }
            continue;
        }
        if ft.is_dir() {
            if is_excluded_dir(rel, &name) {
                continue;
            }
            walk(root, &path, &child_rel, out);
            continue;
        }
        if ft.is_file() {
            if is_excluded_file(&child_rel) {
                continue;
            }
            if let Ok(m) = std::fs::metadata(&path) {
                let mtime = m.modified().ok().map(|t| t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)).unwrap_or(0);
                out.insert(child_rel, Entry { size: m.len() as i64, mtime_ms: mtime, kind: 'f', target: String::new() });
            }
        }
    }
}

/// Decide what travels, and in which direction, from two manifests and the
/// shared baseline. Pure, so the whole decision is testable without a peer.
pub fn plan_sync(
    local: &BTreeMap<String, Entry>,
    remote: &BTreeMap<String, Entry>,
    baseline: &BTreeMap<String, Entry>,
    unique_globs: &[String],
) -> Plan {
    let mut plan = Plan::default();
    let mut paths: Vec<&String> = local.keys().chain(remote.keys()).chain(baseline.keys()).collect();
    paths.sort();
    paths.dedup();

    for p in paths {
        if is_unique_rel(p, unique_globs) {
            continue;
        }
        let l = local.get(p);
        let r = remote.get(p);
        let b = baseline.get(p);
        let same = |a: Option<&Entry>, c: Option<&Entry>| match (a, c) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        };
        match (l, r) {
            (Some(le), Some(re_)) => {
                if le == re_ {
                    plan.unchanged += 1;
                    plan.next_baseline.insert(p.clone(), le.clone());
                } else if same(Some(le), b) && !same(Some(re_), b) {
                    // Only the remote side moved: pull it.
                    plan.to_local.push(p.clone());
                    plan.next_baseline.insert(p.clone(), re_.clone());
                } else if same(Some(re_), b) && !same(Some(le), b) {
                    // Only the local side moved: push it.
                    plan.to_remote.push(p.clone());
                    plan.next_baseline.insert(p.clone(), le.clone());
                } else {
                    // Edited on both sides: newest wins, and the conflict is named.
                    plan.conflicts.push(p.clone());
                    if le.mtime_ms >= re_.mtime_ms {
                        plan.to_remote.push(p.clone());
                        plan.next_baseline.insert(p.clone(), le.clone());
                    } else {
                        plan.to_local.push(p.clone());
                        plan.next_baseline.insert(p.clone(), re_.clone());
                    }
                }
            }
            (Some(le), None) => {
                if same(Some(le), b) {
                    // It was shared and the peer deleted it: the deletion travels.
                    plan.delete_local.push(p.clone());
                } else {
                    plan.to_remote.push(p.clone());
                    plan.next_baseline.insert(p.clone(), le.clone());
                }
            }
            (None, Some(re_)) => {
                if same(Some(re_), b) {
                    plan.delete_remote.push(p.clone());
                } else {
                    plan.to_local.push(p.clone());
                    plan.next_baseline.insert(p.clone(), re_.clone());
                }
            }
            (None, None) => {}
        }
    }
    plan
}

// ---------------------------------------------------------------------------
// `.git` guards
// ---------------------------------------------------------------------------

/// Lock files whose presence means a git process is writing to this repository.
pub const GIT_LOCK_FILES: &[&str] = &[
    "index.lock",
    "HEAD.lock",
    "config.lock",
    "shallow.lock",
    "packed-refs.lock",
    "commit-graph.lock",
];

/// Whether a `.git` directory currently holds a lock, meaning it is mid-write.
pub fn git_dir_is_locked(git_dir: &Path) -> bool {
    for name in GIT_LOCK_FILES {
        if git_dir.join(name).exists() {
            return true;
        }
    }
    // A lock anywhere under refs/ or objects/ also means an in-flight write.
    for sub in ["refs", "objects"] {
        let dir = git_dir.join(sub);
        let Ok(stack) = walk_locks(&dir, 0) else { continue };
        if stack {
            return true;
        }
    }
    false
}

fn walk_locks(dir: &Path, depth: usize) -> Result<bool, ()> {
    if depth > 8 {
        return Ok(false);
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return Ok(false) };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".lock") {
            return Ok(true);
        }
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() && walk_locks(&e.path(), depth + 1)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// How two sides' HEADs relate, and therefore whether `.git` may be mirrored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitRelation {
    /// Both sides are at the same commit: nothing to move.
    Same,
    /// One is an ancestor of the other: a fast-forward, safe to mirror.
    FastForward,
    /// Neither contains the other: copying would mix two histories.
    Diverged,
    /// The peer's commit is not present here, so ancestry cannot be checked.
    Unknown,
}

/// Decide the `.git` relationship from the two HEADs and whether either side is
/// mid-write. Pure, so the safety rule is testable without two repositories.
pub fn git_relation(local_head: Option<&str>, remote_head: Option<&str>, local_locked: bool, remote_locked: bool) -> GitRelation {
    if local_locked || remote_locked {
        // Something is writing right now; mirroring could tear the repository.
        return GitRelation::Unknown;
    }
    match (local_head, remote_head) {
        (None, None) => GitRelation::Same,
        (Some(a), Some(b)) if a == b => GitRelation::Same,
        (Some(_), None) | (None, Some(_)) => GitRelation::Unknown,
        (Some(_), Some(_)) => {
            // Ancestry is decided by the caller, which has the repositories;
            // without that evidence two different commits are treated as
            // diverged rather than guessed at.
            GitRelation::Diverged
        }
    }
}

/// The git repositories under a root: directories holding a `.git`.
pub fn find_git_repos(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    find_repos_walk(root, root, 0, &mut out);
    out
}

fn find_repos_walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name == ".git" || name == "node_modules" || name == "target" || name == ".omega-sync" {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        if !ft.is_dir() {
            continue;
        }
        let path = e.path();
        if path.join(".git").is_dir() {
            out.push(path.clone());
            // A repository inside a repository is not descended into.
            continue;
        }
        find_repos_walk(root, &path, depth + 1, out);
    }
}

/// The rsync filter set shared by every transfer: honour each repository's own
/// `.gitignore`, and never move the volatile or machine-unique paths.
pub fn rsync_filters(unique_globs: &[String]) -> Vec<String> {
    let mut f = vec![
        // rsync reads every directory's .gitignore and applies its patterns.
        ":- .gitignore".to_string(),
        "- .omega-sync/".to_string(),
        "- .crush/logs/".to_string(),
        "- *.pid".to_string(),
        "- *.sock".to_string(),
        "- .DS_Store".to_string(),
        "- Thumbs.db".to_string(),
    ];
    for g in unique_globs {
        let g = g.trim();
        if !g.is_empty() {
            f.push(format!("- {g}"));
        }
    }
    f
}

/// Build the rsync argument vector for one direction.
pub fn rsync_args(
    direction: Direction,
    host: &str,
    remote_omega: &str,
    local_omega: &Path,
    filters: &[String],
    files_from: Option<&Path>,
) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "-a".into(),
        "-z".into(),
        "--partial".into(),
        "--timeout=600".into(),
    ];
    for f in filters {
        a.push("--filter".into());
        a.push(f.clone());
    }
    if let Some(ff) = files_from {
        a.push("--from0".into());
        a.push(format!("--files-from={}", ff.to_string_lossy()));
    }
    let dest = format!("{host}:{remote_omega}");
    match direction {
        Direction::ToRemote => {
            a.push(format!("{}/", local_omega.to_string_lossy()));
            a.push(dest);
        }
        Direction::ToLocal => {
            a.push(dest);
            a.push(format!("{}/", local_omega.to_string_lossy()));
        }
    }
    a
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    ToRemote,
    ToLocal,
}

/// Resolve a peer's home over ssh once, and cache it: rsync cannot be given a
/// `~/...` path (it quotes the tilde, producing `/data/home/~/@OMEGA/`).
pub struct RemoteHome {
    cache: BTreeMap<Role, String>,
}

impl RemoteHome {
    pub fn new() -> Self {
        Self { cache: BTreeMap::new() }
    }

    pub fn get(&mut self, peer: Role, paths: &Paths, log: &Logger) -> Option<String> {
        if let Some(h) = self.cache.get(&peer) {
            return Some(h.clone());
        }
        let host = crate::config::ssh_host_for(peer, &paths.home);
        let opts = RunOpts::default().secs(15).env_vec(&shell::base_env(&paths.home));
        let r = shell::ssh_exec(&host, "printf %s \"$HOME\"", &opts);
        let h = r.stdout_trimmed().trim_end_matches('/').to_string();
        if !r.ok() || !h.starts_with('/') {
            log.log_error("resolve remote HOME", &format!("{peer}: rc={} out={h}", r.status));
            return None;
        }
        self.cache.insert(peer, h.clone());
        Some(h)
    }

    /// The peer's `@OMEGA/` directory, with the trailing slash rsync wants.
    pub fn omega_dir(&mut self, peer: Role, paths: &Paths, log: &Logger) -> Option<String> {
        self.get(peer, paths, log).map(|h| format!("{h}/@OMEGA/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(size: i64, mtime: i64) -> Entry {
        Entry { size, mtime_ms: mtime, kind: 'f', target: String::new() }
    }

    #[test]
    fn machine_identifying_paths_are_never_shared() {
        assert!(is_unique_rel("machine-one.secret", &[]));
        assert!(is_unique_rel("@PROJECTS/instabox-machine-five/notes", &[]));
        assert!(is_unique_rel(".omega-unique", &[]));
        assert!(is_unique_rel("daemon.pid", &[]));
        assert!(is_unique_rel("deep/nested/thing.sock", &[]));
        assert!(!is_unique_rel("@PROJECTS/some-project/src/main.rs", &[]));
    }

    #[test]
    fn operator_globs_extend_the_rule() {
        assert!(is_unique_rel("scratch/keep-me", &[ "scratch".to_string() ]));
        assert!(is_unique_rel("tmp/a.bin", &[ "tmp/*".to_string() ]));
        assert!(!is_unique_rel("keep/a.bin", &[ "tmp/*".to_string() ]));
    }

    #[test]
    fn the_glob_matcher_handles_stars_and_question_marks() {
        assert!(glob_match("tmp/*", "tmp/anything"));
        assert!(glob_match("*.log", "a.log"));
        assert!(!glob_match("*.log", "dir/a.log"));
        assert!(glob_match("?.txt", "b.txt"));
        assert!(!glob_match("?.txt", "bb.txt"));
    }

    #[test]
    fn volatile_and_database_paths_are_excluded() {
        assert!(is_excluded_file("@OMEGA/.crush/crush.db"));
        assert!(is_excluded_file("@OMEGA/.crush/crush.db-wal"));
        assert!(is_excluded_file("crush-sessions/.crush/crush.db"));
        assert!(is_excluded_file(".crush/logs/crush.log"));
        assert!(is_excluded_file(".omega-sync/files-state.json"));
        assert!(!is_excluded_file("@PROJECTS/x/src/main.rs"));
    }

    #[test]
    fn an_unchanged_file_is_left_alone() {
        let mut l = BTreeMap::new();
        l.insert("a.txt".to_string(), file(10, 100));
        let mut r = l.clone();
        let plan = plan_sync(&l, &r, &BTreeMap::new(), &[]);
        assert_eq!(plan.unchanged, 1);
        assert!(plan.to_remote.is_empty() && plan.to_local.is_empty());
    }

    #[test]
    fn a_file_that_only_the_peer_touched_is_pulled() {
        let mut l = BTreeMap::new();
        let mut r = BTreeMap::new();
        let mut b = BTreeMap::new();
        l.insert("a.txt".to_string(), file(10, 100));
        b.insert("a.txt".to_string(), file(10, 100));
        r.insert("a.txt".to_string(), file(20, 200));
        let plan = plan_sync(&l, &r, &b, &[]);
        assert_eq!(plan.to_local, vec!["a.txt".to_string()]);
        assert!(plan.to_remote.is_empty());
        assert!(plan.conflicts.is_empty());
    }

    #[test]
    fn a_file_only_the_local_side_touched_is_pushed() {
        let mut l = BTreeMap::new();
        let mut r = BTreeMap::new();
        let mut b = BTreeMap::new();
        l.insert("a.txt".to_string(), file(20, 200));
        b.insert("a.txt".to_string(), file(10, 100));
        r.insert("a.txt".to_string(), file(10, 100));
        let plan = plan_sync(&l, &r, &b, &[]);
        assert_eq!(plan.to_remote, vec!["a.txt".to_string()]);
        assert!(plan.to_local.is_empty());
    }

    #[test]
    fn edits_on_both_sides_are_a_conflict_and_newest_wins() {
        let mut l = BTreeMap::new();
        let mut r = BTreeMap::new();
        let mut b = BTreeMap::new();
        l.insert("a.txt".to_string(), file(30, 300));
        r.insert("a.txt".to_string(), file(20, 200));
        b.insert("a.txt".to_string(), file(10, 100));
        let plan = plan_sync(&l, &r, &b, &[]);
        assert_eq!(plan.conflicts, vec!["a.txt".to_string()]);
        assert_eq!(plan.to_remote, vec!["a.txt".to_string()], "the newer side wins");
        assert!(plan.to_local.is_empty());
    }

    #[test]
    fn a_deletion_travels_only_when_it_matches_the_baseline() {
        let mut l = BTreeMap::new();
        let mut r = BTreeMap::new();
        let mut b = BTreeMap::new();
        // The peer still has it and it matches the baseline: the local delete
        // is real and must propagate.
        l.insert("gone.txt".to_string(), file(10, 100));
        b.insert("gone.txt".to_string(), file(10, 100));
        let plan = plan_sync(&l, &r, &b, &[]);
        assert_eq!(plan.delete_remote, vec!["gone.txt".to_string()]);

        // A file the peer has that was never in the baseline is new, not deleted.
        let mut l2 = BTreeMap::new();
        let mut r2 = BTreeMap::new();
        r2.insert("fresh.txt".to_string(), file(5, 50));
        let plan2 = plan_sync(&l2, &r2, &BTreeMap::new(), &[]);
        assert_eq!(plan2.to_local, vec!["fresh.txt".to_string()]);
        assert!(plan2.delete_remote.is_empty());
    }

    #[test]
    fn a_locked_git_directory_is_never_mirrored() {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join(".git");
        std::fs::create_dir_all(&git).unwrap();
        assert!(!git_dir_is_locked(&git));
        std::fs::write(git.join("index.lock"), b"").unwrap();
        assert!(git_dir_is_locked(&git));
        assert_eq!(git_relation(Some("a"), Some("b"), true, false), GitRelation::Unknown);
    }

    #[test]
    fn a_lock_under_refs_also_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join(".git");
        std::fs::create_dir_all(git.join("refs/heads")).unwrap();
        assert!(!git_dir_is_locked(&git));
        std::fs::write(git.join("refs/heads/main.lock"), b"").unwrap();
        assert!(git_dir_is_locked(&git));
    }

    #[test]
    fn identical_heads_need_no_transfer() {
        assert_eq!(git_relation(Some("abc"), Some("abc"), false, false), GitRelation::Same);
        assert_eq!(git_relation(None, None, false, false), GitRelation::Same);
    }

    #[test]
    fn a_missing_head_on_one_side_is_unknown_not_a_guess() {
        assert_eq!(git_relation(Some("abc"), None, false, false), GitRelation::Unknown);
        assert_eq!(git_relation(None, Some("abc"), false, false), GitRelation::Unknown);
    }

    #[test]
    fn two_different_heads_are_diverged_until_proven_otherwise() {
        assert_eq!(git_relation(Some("abc"), Some("def"), false, false), GitRelation::Diverged);
    }

    #[test]
    fn a_remote_lock_blocks_even_when_heads_match() {
        assert_eq!(git_relation(Some("abc"), Some("abc"), false, true), GitRelation::Unknown);
    }

    #[test]
    fn repositories_are_found_but_not_their_nested_directories() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("proj/.git")).unwrap();
        std::fs::create_dir_all(dir.path().join("proj/nested/.git")).unwrap();
        std::fs::create_dir_all(dir.path().join("plain")).unwrap();
        let repos = find_git_repos(dir.path());
        assert_eq!(repos.len(), 1, "a repository inside a repository is not a second one");
        assert!(repos[0].ends_with("proj"));
    }

    #[test]
    fn the_filter_set_honours_gitignore_and_the_volatile_paths() {
        let f = rsync_filters(&["scratch".to_string()]);
        assert!(f.iter().any(|x| x == ":- .gitignore"));
        assert!(f.iter().any(|x| x == "- .omega-sync/"));
        assert!(f.iter().any(|x| x == "- scratch"));
    }

    #[test]
    fn rsync_arguments_point_the_right_way_round() {
        let filters = rsync_filters(&[]);
        let local = Path::new("/home/someone/@OMEGA");
        let up = rsync_args(Direction::ToRemote, "user@host", "/home/remote/@OMEGA/", local, &filters, None);
        assert!(up.iter().position(|x| x == "user@host:/home/remote/@OMEGA/").unwrap() > up.iter().position(|x| x.starts_with("/home/someone")).unwrap());
        let down = rsync_args(Direction::ToLocal, "user@host", "/home/remote/@OMEGA/", local, &filters, None);
        assert!(down.iter().position(|x| x == "user@host:/home/remote/@OMEGA/").unwrap() < down.iter().position(|x| x.starts_with("/home/someone")).unwrap());
        assert!(up.contains(&"--partial".to_string()));
        assert!(up.iter().any(|x| x == ":- .gitignore"));
    }

    #[test]
    fn a_files_from_list_is_passed_through_when_given() {
        let filters = rsync_filters(&[]);
        let args = rsync_args(
            Direction::ToRemote,
            "h",
            "/r/@OMEGA/",
            Path::new("/l/@OMEGA"),
            &filters,
            Some(Path::new("/tmp/list.from0")),
        );
        assert!(args.iter().any(|x| x == "--from0"));
        assert!(args.iter().any(|x| x == "--files-from=/tmp/list.from0"));
    }
}
