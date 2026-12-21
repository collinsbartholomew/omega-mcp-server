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
            if *seg == b || seg.starts_with("machine-one") || seg.starts_with("machine-five") {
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

/// A glob matcher over a whole relative path.
///
/// `*` matches within one path segment and `?` matches one character that is
/// not a separator, which is what an operator writing `tmp/*` in a
/// `.omega-unique` file means. `**` crosses separators, for the rare case of
/// "everywhere below here".
fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    gm(&p, &t)
}

fn gm(p: &[char], t: &[char]) -> bool {
    if p.is_empty() {
        return t.is_empty();
    }
    match p[0] {
        '*' => {
            if p.len() >= 2 && p[1] == '*' {
                let rest = &p[2..];
                let mut i = 0usize;
                // A `**/` prefix also matches "not below here at all".
                if !t.is_empty() && t[0] == '/' {
                    i = 1;
                }
                while i <= t.len() {
                    if gm(rest, &t[i..]) {
                        return true;
                    }
                    i += 1;
                }
                false
            } else {
                let mut i = 0usize;
                while i <= t.len() {
                    if gm(&p[1..], &t[i..]) {
                        return true;
                    }
                    // A single `*` never spans a separator.
                    if i < t.len() && t[i] != '/' {
                        i += 1;
                    } else {
                        break;
                    }
                }
                false
            }
        }
        '?' => !t.is_empty() && t[0] != '/' && gm(&p[1..], &t[1..]),
        c => !t.is_empty() && t[0] == c && gm(&p[1..], &t[1..]),
    }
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
        let ft = match e.file_type() {
            Ok(ft) => ft,
            Err(_) => match std::fs::symlink_metadata(&path) {
                Ok(m) => m.file_type(),
                // An entry that cannot be typed at all is skipped, not guessed.
                Err(_) => continue,
            },
        };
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

// ---------------------------------------------------------------------------
// Moving bytes
// ---------------------------------------------------------------------------

/// The shared baseline, relative to the `@OMEGA` root. Both nodes read and write
/// the same file so a deletion is recognised as a deletion on the next pass.
pub const FILE_STATE_REL: &str = ".omega-sync/files-state.json";

pub fn file_state_path(paths: &Paths) -> PathBuf {
    paths.omega.join(FILE_STATE_REL)
}

/// The baseline as stored on disk.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FileState {
    pub version: u32,
    pub updated_at: String,
    pub host: String,
    pub files: BTreeMap<String, Entry>,
}

pub fn load_file_state(path: &Path) -> Option<FileState> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Write the baseline atomically: a half-written baseline would misread every
/// deletion on the next pass.
pub fn write_file_state(path: &Path, state: &FileState) -> std::result::Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp-{}-{}", std::process::id(), crate::clock::now_micros()));
    let text = serde_json::to_string(state)?;
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// This node's manifest, gzipped, in the shape the peer's `file-manifest`
/// command answers with.
pub fn manifest_gzip(manifest: &BTreeMap<String, Entry>) -> std::result::Result<Vec<u8>, std::io::Error> {
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(6));
    use std::io::Write;
    enc.write_all(serde_json::to_string(manifest).unwrap_or_else(|_| "{}".to_string()).as_bytes())?;
    enc.finish()
}

/// Decode a peer's gzipped manifest.
pub fn manifest_ungzip(bytes: &[u8]) -> std::result::Result<BTreeMap<String, Entry>, Box<dyn std::error::Error>> {
    let mut d = flate2::read::GzDecoder::new(bytes);
    use std::io::Read;
    let mut text = String::new();
    d.read_to_string(&mut text)?;
    Ok(serde_json::from_str(&text)?)
}

/// Fetch a peer's manifest over ssh.
pub fn get_remote_manifest(peer: Role, paths: &Paths) -> std::result::Result<BTreeMap<String, Entry>, Box<dyn std::error::Error>> {
    let host = crate::config::ssh_host_for(peer, &paths.home);
    let cmd = format!(
        "export PATH=\"$HOME/.local/bin:/usr/local/bin:/usr/bin:/bin:$PATH\"; exec \"$HOME/.local/bin/omega-sync-service\" file-manifest --gzip"
    );
    let opts = RunOpts::default().secs(120).max_output(512 * 1024 * 1024).env_vec(&shell::base_env(&paths.home));
    let r = shell::ssh_exec(&host, &cmd, &opts);
    if !r.ok() {
        return Err(format!("remote manifest failed rc={}: {}", r.status, r.stderr_trimmed()).into());
    }
    manifest_ungzip(&r.stdout).map_err(|e| format!("remote manifest decode failed: {e}").into())
}

/// Run one rsync direction over an explicit file list.
fn transfer_files(
    direction: Direction,
    peer: Role,
    paths: &Paths,
    log: &Logger,
    file_list: &[String],
    remote_home: &mut RemoteHome,
) -> bool {
    if file_list.is_empty() {
        return true;
    }
    let Some(remote_omega) = remote_home.omega_dir(peer, paths, log) else { return false };
    let host = crate::config::ssh_host_for(peer, &paths.home);
    let list_path = paths.tmp_dir.join(format!(
        "{}-{}-{}.from0",
        if direction == Direction::ToRemote { "toRemote" } else { "toLocal" },
        std::process::id(),
        crate::clock::now_micros()
    ));
    let mut payload = Vec::new();
    for p in file_list {
        payload.extend_from_slice(p.as_bytes());
        payload.push(0);
    }
    if std::fs::write(&list_path, &payload).is_err() {
        log.log("file sync: could not write the transfer list");
        return false;
    }
    let filters = rsync_filters(&[]);
    let args = rsync_args(direction, &host, &remote_omega, &paths.omega, &filters, Some(&list_path));
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let opts = RunOpts::default().secs(900).max_output(16 * 1024 * 1024).env_vec(&shell::base_env(&paths.home));
    let r = shell::run("rsync", &refs, &opts);
    let _ = std::fs::remove_file(&list_path);
    if !r.ok() {
        log.log(&format!(
            "file sync {} failed rc={}: {}",
            if direction == Direction::ToRemote { "toRemote" } else { "toLocal" },
            r.status,
            r.stderr_trimmed()
        ));
        return false;
    }
    true
}

/// Move deleted paths to a trash directory instead of unlinking them, so a
/// mistaken deletion is recoverable.
pub fn trash_local_paths(paths: &Paths, rel: &[String], stamp: &str) {
    for p in rel {
        let src = paths.omega.join(p);
        if !src.exists() {
            continue;
        }
        let dest = paths.trash_dir.join(format!("{stamp}/{}", p.replace('/', "__")));
        if let Some(parent) = dest.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::rename(&src, &dest);
    }
}

/// Trash the peer's deleted paths over ssh.
fn trash_remote_paths(peer: Role, paths: &Paths, log: &Logger, rel: &[String], stamp: &str) -> bool {
    if rel.is_empty() {
        return true;
    }
    let host = crate::config::ssh_host_for(peer, &paths.home);
    let mut quoted = String::new();
    for p in rel {
        quoted.push_str(&shell::sh_quote(p));
        quoted.push(' ');
    }
    // Each deleted path is moved under a per-pass trash directory rather than
    // unlinked, so a mistaken deletion is recoverable on the peer too.
    let script = format!(
        "set -e; t=\"$HOME/.local/state/omega-sync-service/trash/{stamp}\"; \
         mkdir -p \"$t\"; cd \"$HOME/@OMEGA\" || exit 0; \
         for f in {quoted}; do \
           d=\"$t/$(echo \"$f\" | tr / _)\"; \
           mkdir -p \"$(dirname \"$d\")\"; \
           mv \"$f\" \"$d\" 2>/dev/null || true; \
         done; true"
    );
    let opts = RunOpts::default().secs(120).env_vec(&shell::base_env(&paths.home));
    let r = shell::ssh_exec(&host, &script, &opts);
    if !r.ok() {
        log.log(&format!("remote trash failed rc={}", r.status));
    }
    r.ok()
}

/// Write the baseline to the peer, so the next pass on either side recognises
/// the same deletions.
fn push_file_state(peer: Role, paths: &Paths, log: &Logger, state: &FileState) -> bool {
    let host = crate::config::ssh_host_for(peer, &paths.home);
    let Ok(text) = serde_json::to_string(state) else { return false };
    let cmd = "mkdir -p \"$HOME/@OMEGA/.omega-sync\" && cat > \"$HOME/@OMEGA/.omega-sync/files-state.json\" && chmod 600 \"$HOME/@OMEGA/.omega-sync/files-state.json\"";
    let opts = RunOpts::default()
        .secs(60)
        .input(text.into_bytes())
        .env_vec(&shell::base_env(&paths.home));
    let r = shell::ssh_exec(&host, cmd, &opts);
    if !r.ok() {
        log.log(&format!("could not write the peer baseline rc={}", r.status));
    }
    r.ok()
}

/// One full bidirectional pass with a peer: compare, transfer, delete, verify
/// nothing, and record the new baseline on both sides.
pub fn sync_files_bidirectional(
    peer: Role,
    paths: &Paths,
    log: &Logger,
    enabled: bool,
    dry_run: bool,
) -> SyncReport {
    let mut report = SyncReport::empty();
    if !enabled {
        report.skipped = Some(true);
        return report;
    }
    let local = scan_manifest(&paths.omega);
    let remote = match get_remote_manifest(peer, paths) {
        Ok(m) => m,
        Err(e) => {
            report.ok = false;
            report.error = Some(e.to_string());
            log.log_error(&format!("files sync {peer}"), &e);
            return report;
        }
    };
    let baseline = load_file_state(&file_state_path(paths)).map(|s| s.files).unwrap_or_default();
    let plan = plan_sync(&local, &remote, &baseline, &[]);
    report.to_remote = plan.to_remote.len();
    report.to_local = plan.to_local.len();
    report.deleted_local = plan.delete_local.len();
    report.deleted_remote = plan.delete_remote.len();
    report.conflicts = plan.conflicts.len();
    report.unchanged = plan.unchanged;

    if !dry_run {
        let mut rh = RemoteHome::new();
        let mut ok = true;
        if !plan.to_remote.is_empty() {
            ok = transfer_files(Direction::ToRemote, peer, paths, log, &plan.to_remote, &mut rh) && ok;
        }
        if !plan.to_local.is_empty() {
            ok = transfer_files(Direction::ToLocal, peer, paths, log, &plan.to_local, &mut rh) && ok;
        }
        let stamp = crate::log::now_iso().replace([':', '.'], "-");
        if !plan.delete_remote.is_empty() {
            ok = trash_remote_paths(peer, paths, log, &plan.delete_remote, &stamp) && ok;
        }
        if !plan.delete_local.is_empty() {
            trash_local_paths(paths, &plan.delete_local, &stamp);
        }
        if !ok {
            report.ok = false;
            return report;
        }
        let host = crate::config::name_for_role(peer).unwrap_or("peer");
        let state = FileState {
            version: 1,
            updated_at: crate::log::now_iso(),
            host: host.to_string(),
            files: plan.next_baseline.clone(),
        };
        if let Err(e) = write_file_state(&file_state_path(paths), &state) {
            log.log_error("write local file state", &e);
        }
        push_file_state(peer, paths, log, &state);
    }

    log.log(&format!(
        "files sync {peer}: toRemote={} toLocal={} delLocal={} delRemote={} conflicts={} unchanged={}{}",
        report.to_remote, report.to_local, report.deleted_local, report.deleted_remote, report.conflicts, report.unchanged,
        if dry_run { " (dry)" } else { "" }
    ));
    report
}

/// Compare the two manifests after a pass: anything still different is named,
/// because a silent mismatch is how a node ends up serving stale work.
pub fn verify_files_bidirectional(
    peer: Role,
    paths: &Paths,
    log: &Logger,
) -> std::result::Result<(usize, Vec<String>), Box<dyn std::error::Error>> {
    let local = scan_manifest(&paths.omega);
    let remote = get_remote_manifest(peer, paths)?;
    let mut diffs = Vec::new();
    let mut paths_set: Vec<&String> = local.keys().chain(remote.keys()).collect();
    paths_set.sort();
    paths_set.dedup();
    for p in paths_set {
        if is_unique_rel(p, &[]) {
            continue;
        }
        if local.get(p) != remote.get(p) {
            diffs.push(p.clone());
        }
    }
    log.log(&format!("files verify {peer}: diffs={}", diffs.len()));
    Ok((diffs.len(), diffs))
}

/// Mirror the `.git` directories that are safe to mirror, and name every one
/// that was left alone and why.
pub fn sync_git_dirs(peer: Role, paths: &Paths, log: &Logger) -> (usize, Vec<String>) {
    let mut synced = 0;
    let mut skipped = Vec::new();
    let repos = find_git_repos(&paths.omega);
    if repos.is_empty() {
        return (0, skipped);
    }
    let host = crate::config::ssh_host_for(peer, &paths.home);
    let Some(remote_home) = RemoteHome::new().get(peer, paths, log) else {
        log.log("git sync: cannot resolve the peer home; leaving every repository alone");
        return (0, skipped);
    };
    // One round trip reports the peer's HEAD and lock state for every repo,
    // rather than an ssh call per repository.
    let mut probe = String::from("cd \"$HOME\" || exit 0; for d in ");
    let mut quoted = String::new();
    for r in &repos {
        if let Ok(rel) = r.strip_prefix(&paths.omega) {
            quoted.push_str(&shell::sh_quote(&rel.to_string_lossy()));
            quoted.push(' ');
        }
    }
    probe.push_str(&quoted);
    probe.push_str(
        "; do [ -d \"$d/.git\" ] || continue; h=$(git -C \"$d\" rev-parse HEAD 2>/dev/null || echo none); \
         l=no; for f in index.lock HEAD.lock config.lock packed-refs.lock; do [ -e \"$d/.git/$f\" ] && l=yes; done; \
         echo \"$d|$h|$l\"; done",
    );
    let opts = RunOpts::default().secs(120).env_vec(&shell::base_env(&paths.home));
    let r = shell::ssh_exec(&host, &probe, &opts);
    if !r.ok() {
        log.log("git sync: the peer could not report its repository state; leaving every repository alone");
        return (0, skipped);
    }
    let mut remote_state: BTreeMap<String, (String, bool)> = BTreeMap::new();
    for line in r.stdout_str().lines() {
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() == 3 {
            remote_state.insert(parts[0].to_string(), (parts[1].to_string(), parts[2] == "yes"));
        }
    }

    for repo in &repos {
        let Ok(rel) = repo.strip_prefix(&paths.omega) else { continue };
        let rel_s = rel.to_string_lossy().to_string();
        let git_dir = repo.join(".git");
        let local_locked = git_dir_is_locked(&git_dir);
        let local_head = head_of(repo);
        let (remote_head, remote_locked) = remote_state
            .get(&rel_s)
            .map(|(h, l)| (h.as_str(), *l))
            .unwrap_or(("none", false));

        match git_relation(local_head.as_deref(), Some(remote_head), local_locked, remote_locked) {
            GitRelation::Same => {}
            GitRelation::FastForward => {
                if mirror_git_dir(peer, paths, log, &rel_s, &remote_home) {
                    synced += 1;
                } else {
                    skipped.push(format!("{rel_s} (transfer failed)"));
                }
            }
            GitRelation::Diverged => {
                // Two histories: copying one .git over the other would mix them.
                // A fast-forward is the only safe move, and it is checked here.
                if is_fast_forward(repo, remote_head) {
                    if mirror_git_dir(peer, paths, log, &rel_s, &remote_home) {
                        synced += 1;
                    } else {
                        skipped.push(format!("{rel_s} (transfer failed)"));
                    }
                } else {
                    skipped.push(format!("{rel_s} (diverged)"));
                }
            }
            GitRelation::Unknown => {
                let why = if local_locked || remote_locked { "locked" } else { "head unknown" };
                skipped.push(format!("{rel_s} ({why})"));
            }
        }
    }
    if !skipped.is_empty() {
        log.log(&format!("git sync {peer}: mirrored {synced}, left alone {}: {}", skipped.len(), skipped.join(", ")));
    } else if synced > 0 {
        log.log(&format!("git sync {peer}: mirrored {synced} repositories"));
    }
    (synced, skipped)
}

/// The commit a repository is on, or `None` when it has no commits yet.
fn head_of(repo: &Path) -> Option<String> {
    let opts = RunOpts::default().secs(20).cwd(repo);
    let r = shell::run("git", &["rev-parse", "HEAD"], &opts);
    if !r.ok() {
        return None;
    }
    let h = r.stdout_trimmed();
    if h.is_empty() || h == "none" {
        None
    } else {
        Some(h)
    }
}

/// Whether the peer's commit is reachable from this repository, i.e. this side
/// can fast-forward to it.
fn is_fast_forward(repo: &Path, remote_head: &str) -> bool {
    if remote_head == "none" || remote_head.is_empty() {
        return false;
    }
    // The peer's commit must be present here to prove ancestry; a commit this
    // repository has never seen cannot be fast-forwarded to.
    let cat = shell::run("git", &["cat-file", "-e", remote_head], &RunOpts::default().secs(20).cwd(repo));
    if !cat.ok() {
        return false;
    }
    let local = match head_of(repo) {
        Some(h) => h,
        None => return true, // nothing local: taking the peer's is a fast-forward
    };
    let ff = shell::run(
        "git",
        &["merge-base", "--is-ancestor", &local, remote_head],
        &RunOpts::default().secs(20).cwd(repo),
    );
    ff.ok()
}

/// Mirror one repository's `.git` to the peer.
fn mirror_git_dir(peer: Role, paths: &Paths, log: &Logger, rel: &str, remote_home: &str) -> bool {
    let host = crate::config::ssh_host_for(peer, &paths.home);
    let src = format!("{}/{}", paths.omega.join(rel).to_string_lossy(), ".git");
    let dest = format!("{host}:{remote_home}/@OMEGA/{rel}/.git");
    let args = ["-a", "--partial", "--timeout=600", &src, &dest];
    let opts = RunOpts::default().secs(900).env_vec(&shell::base_env(&paths.home));
    let r = shell::run("rsync", &args, &opts);
    if !r.ok() {
        log.log(&format!("git mirror {rel} failed rc={}: {}", r.status, r.stderr_trimmed()));
    }
    r.ok()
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
        assert!(!is_excluded_file("@PROJECTS/x/src/main.rs"));
        // The sync's own state directory is excluded as a directory, so the
        // scanner never descends into it in the first place.
        assert!(is_excluded_dir("", ".omega-sync"));
        assert!(is_excluded_dir("", ".git"));
        assert!(!is_excluded_dir("", ".crush"));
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
        // This side still has a file the peer no longer has, and it matches the
        // baseline: the peer deleted it, so this side's copy goes too.
        l.insert("gone.txt".to_string(), file(10, 100));
        b.insert("gone.txt".to_string(), file(10, 100));
        let plan = plan_sync(&l, &r, &b, &[]);
        assert_eq!(plan.delete_local, vec!["gone.txt".to_string()]);
        assert!(plan.to_remote.is_empty(), "a deletion is not a new file to push");

        // The mirror image: the peer has it, this side does not, baseline
        // matches — this side deleted it and the deletion travels.
        let mut l3 = BTreeMap::new();
        let mut r3 = BTreeMap::new();
        let mut b3 = BTreeMap::new();
        r3.insert("gone.txt".to_string(), file(10, 100));
        b3.insert("gone.txt".to_string(), file(10, 100));
        let plan3 = plan_sync(&l3, &r3, &b3, &[]);
        assert_eq!(plan3.delete_remote, vec!["gone.txt".to_string()]);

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
