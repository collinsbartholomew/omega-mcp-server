//! The zellij workspace: one session named [`config::SESSION`] holding one tab
//! per root session of the canonical database, each tab running
//! `crush -s <session-id>` with its working directory set to the project
//! directory that holds the canonical DB ([`config::Paths::canon_dir`]).
//!
//! This is the Rust port of the Node service's `buildWorkspace` and its
//! helpers (`cmdZellijWorkspace`, `fixLegacyWorkspaceClient`,
//! `stopWorkspaceCrushes`, `killAttachClients`, `zellijSessionActive`,
//! `zellijSessionListed`, `zellijSessionsRaw`, `crushSessionIds`), preserving
//! the behaviour those functions were recorded for:
//!
//! - The tab list comes from the canonical DB: every session whose
//!   `parent_session_id` is NULL, whose title is not NULL and not
//!   `'Untitled Session'`, ordered by `created_at`.
//! - **zellij 0.46 ignores `action new-tab`/`close-tab` while no client is
//!   attached.** So the session is created with `zellij attach
//!   --create-background`, waited on until active, and exactly ONE temporary
//!   headless client (`script -qc "exec zellij attach <session>" /dev/null`,
//!   detached, stdio ignored) is spawned for the duration of the tab setup and
//!   killed afterwards. That temporary client is what fixes the workspace
//!   rendering at ~25% of the terminal instead of full size: leaving it
//!   attached would clamp the operator's real terminal to the headless
//!   client's 80x24. Do not lose it.
//! - Before a fresh build: stop the crush processes whose working directory is
//!   the project dir or its `crush-sessions` subdir, delete any existing
//!   session, then recreate.
//! - Legacy attach clients (a `script -qc "… zellij -s omega-workspace …"`
//!   wrapper or a plain `zellij -s omega-workspace` attach that is not the
//!   server and not `--create-background`) are killed before anything else.
//! - After creating all tabs, tab 0 (the unnamed tab the session started
//!   with) is closed.
//! - A tab is only "built" if its session's own `crush -s <id>` process is
//!   actually running afterwards. Sessions whose process is NOT running are
//!   named in the report and the log — never passed off as built tabs
//!   (AGENTS.md rule 43). On the live system one empty placeholder session
//!   crashes the client on first render; the build names it.
//! - `fresh` rebuilds from scratch; otherwise an existing active session is
//!   left alone.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::config::{Paths, SESSION};
use crate::log::Logger;
use crate::shell::{self, Cmd, RunOpts};
use crate::sqlite_delta;

/// What one workspace build did.
#[derive(Debug, Clone)]
pub struct BuildReport {
    /// Whether the zellij session is active after the build.
    pub active: bool,
    /// How many `action new-tab` calls zellij accepted.
    pub added: usize,
    /// How many root sessions the canonical DB asked for (the named tabs).
    pub named: usize,
    /// Ids of requested sessions whose own `crush -s <id>` process is NOT
    /// running after the build. Empty means every tab truly came up.
    pub dead: Vec<String>,
    /// The working directory every tab was given.
    pub dir: PathBuf,
    /// The canonical DB the tab list came from.
    pub db: PathBuf,
}

// ---------------------------------------------------------------------------
// Pure decision rules (unit-tested without zellij)
// ---------------------------------------------------------------------------

/// The tab-name rule, ported exactly: runs of `\r`, `\n` or `|` collapse to a
/// single space, the result is trimmed, truncated to 40 characters, and an
/// empty result falls back to the session id.
pub fn sanitize_title(title: &str, id: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut in_break = false;
    for c in title.chars() {
        if matches!(c, '\r' | '\n' | '|') {
            in_break = true;
        } else {
            if in_break && !out.is_empty() {
                out.push(' ');
            }
            in_break = false;
            out.push(c);
        }
    }
    let truncated: String = out.trim().chars().take(40).collect();
    if truncated.is_empty() {
        id.to_string()
    } else {
        truncated
    }
}

/// The ids of the requested sessions that have NO live process, in the order
/// they were requested (`rows.map(id).filter(id => !alive.has(id))`).
pub fn dead_session_ids(rows: &[(String, String)], running: &BTreeSet<String>) -> Vec<String> {
    rows.iter()
        .map(|(id, _)| id.clone())
        .filter(|id| !running.contains(id))
        .collect()
}

/// The basename of an argv[0] token: `/usr/bin/crush` and `crush` both name
/// `crush` (the Node service's `(^|\/)crush$` test).
fn prog_name(token: Option<&String>) -> &str {
    match token {
        Some(t) => t.rsplit('/').next().unwrap_or(t),
        None => "",
    }
}

/// True when the whitespace-normalised `joined` contains `zellij -s
/// <session>` — the Node regex `/zellij\s+-s\s+<session>/` applied to
/// `argv.join(' ')`. Normalising every whitespace run to one space makes the
/// substring check equivalent to the regex.
fn joined_mentions_zellij_s(joined: &str, session: &str) -> bool {
    let mut norm = String::with_capacity(joined.len());
    let mut pending_ws = false;
    for c in joined.chars() {
        if c.is_whitespace() {
            pending_ws = true;
        } else {
            if pending_ws && !norm.is_empty() {
                norm.push(' ');
            }
            pending_ws = false;
            norm.push(c);
        }
    }
    norm.contains(&format!("zellij -s {session}"))
}

/// The legacy-client predicate of `fixLegacyWorkspaceClient`: a `script`
/// wrapper around a legacy `zellij -s <session>` attach, or a plain
/// `zellij -s <session>` attach that is not the server, not an `attach`
/// subcommand and not a `--create-background` creator.
fn is_legacy_client(argv: &[String], session: &str) -> bool {
    match prog_name(argv.first()) {
        "script" => joined_mentions_zellij_s(&argv.join(" "), session),
        "zellij" => {
            if argv.iter().any(|a| a == "--server") {
                return false;
            }
            if argv.iter().any(|a| a == "attach" || a == "--create-background") {
                return false;
            }
            // The FIRST `-s` decides, exactly as `argv.indexOf('-s')` does:
            // a `-s` naming another session is not ours to kill.
            for (i, a) in argv.iter().enumerate() {
                if a == "-s" {
                    return argv.get(i + 1).is_some_and(|n| n == session);
                }
            }
            false
        }
        _ => false,
    }
}

/// The attach-client predicate of `killAttachClients`: a `script` wrapper
/// around `zellij attach <session>` (not the server), or a plain
/// `zellij attach <session>` that is not the server and not a background
/// creator. Used to drop the temporary headless client after the tabs are up.
fn is_attach_client(argv: &[String], session: &str) -> bool {
    match prog_name(argv.first()) {
        "script" => {
            let joined = argv.join(" ");
            joined.contains(&format!("zellij attach {session}")) && !joined.contains("--server")
        }
        "zellij" => {
            if argv.iter().any(|a| a == "--server" || a == "--create-background") {
                return false;
            }
            if !argv.iter().any(|a| a == "attach") {
                return false;
            }
            argv.iter().any(|a| a == session)
        }
        _ => false,
    }
}

/// The session id a `crush -s <id>` process names, if it is one
/// (`crushSessionIds`' predicate, per process).
fn crush_session_id(argv: &[String]) -> Option<String> {
    if prog_name(argv.first()) != "crush" {
        return None;
    }
    if argv.get(1).map(String::as_str) != Some("-s") {
        return None;
    }
    let id = argv.get(2)?;
    if id.is_empty() {
        return None;
    }
    Some(id.clone())
}

/// Whether `listing` (zellij's `list-sessions -n` output) shows the session.
/// The trailing space in the prefix match keeps `omega-workspace-x` from
/// matching the session `omega-workspace`.
fn session_listed_in(listing: &str, session: &str) -> bool {
    listing.lines().any(|l| l.trim().starts_with(&format!("{session} ")))
}

/// Whether the session is listed and has not EXITED
/// (`zellijSessionActive`: `startsWith(session + ' ') && !includes('EXITED')`).
fn session_active_in(listing: &str, session: &str) -> bool {
    listing
        .lines()
        .any(|l| l.trim().starts_with(&format!("{session} ")) && !l.contains("EXITED"))
}

// ---------------------------------------------------------------------------
// The canonical DB's tab list
// ---------------------------------------------------------------------------

/// Every root session that gets a tab, in creation order:
/// `SELECT id, title FROM sessions WHERE parent_session_id IS NULL AND title
/// IS NOT NULL AND title != 'Untitled Session' ORDER BY created_at`.
pub fn root_sessions(conn: &rusqlite::Connection) -> sqlite_delta::Result<Vec<(String, String)>> {
    let mut st = conn.prepare(
        "SELECT id, title FROM sessions WHERE parent_session_id IS NULL AND title IS NOT NULL AND title != 'Untitled Session' ORDER BY created_at",
    )?;
    let rows = st
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

// ---------------------------------------------------------------------------
// Process discovery (a /proc primitive; empty elsewhere)
// ---------------------------------------------------------------------------

/// Every process except this one, as `(pid, argv)`, whose argv satisfies
/// `pred` — the Node service's `findProcessesByCmdline`.
#[cfg(unix)]
fn find_processes(pred: impl Fn(i32, &[String]) -> bool) -> Vec<(i32, Vec<String>)> {
    let mut out = Vec::new();
    let self_pid = i32::try_from(std::process::id()).unwrap_or(i32::MAX);
    let mut pids: Vec<i32> = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for e in entries.flatten() {
            if let Ok(pid) = e.file_name().to_string_lossy().parse::<i32>() {
                if pid != self_pid {
                    pids.push(pid);
                }
            }
        }
    }
    pids.sort_unstable();
    for pid in pids {
        if let Some(argv) = read_cmdline(pid) {
            // An empty argv is a zombie or a race; it satisfies nothing.
            if !argv.is_empty() && pred(pid, &argv) {
                out.push((pid, argv));
            }
        }
    }
    out
}

#[cfg(unix)]
fn read_cmdline(pid: i32) -> Option<Vec<String>> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let text = String::from_utf8_lossy(&raw);
    Some(text.split('\0').filter(|t| !t.is_empty()).map(str::to_string).collect())
}

/// Process discovery is a `/proc` primitive: on a platform without `/proc` no
/// processes are discovered, so the cleanup steps find no victims and the
/// liveness check reports every session dead (honest, never silent). zellij
/// itself is a unix terminal tool; on such a platform the workspace build
/// fails at `zellij` resolution rather than half-working.
#[cfg(not(unix))]
fn find_processes(_pred: impl Fn(i32, &[String]) -> bool) -> Vec<(i32, Vec<String>)> {
    Vec::new()
}

/// Whether a pid is still alive (Node's `process.kill(pid, 0)`).
#[cfg(unix)]
fn pid_alive(pid: i32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(not(unix))]
fn pid_alive(_pid: i32) -> bool {
    false
}

/// Signal one process. The shell builtin `kill` is used because the crate
/// carries no libc dependency; a pid that is already gone is not an error.
#[cfg(unix)]
fn signal_pid(pid: i32, signal: &str, env: &[(String, String)]) {
    let script = format!("kill -{signal} {pid}");
    let _ = shell::run("sh", &["-c", &script], &RunOpts::default().secs(5).env_vec(env));
}

#[cfg(not(unix))]
fn signal_pid(_pid: i32, _signal: &str, _env: &[(String, String)]) {}

/// The ids of every session a live `crush -s <id>` process is serving
/// (`crushSessionIds`).
pub fn crush_session_ids() -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for (_pid, argv) in find_processes(|_pid, argv| crush_session_id(argv).is_some()) {
        if let Some(id) = crush_session_id(&argv) {
            ids.insert(id);
        }
    }
    ids
}

// ---------------------------------------------------------------------------
// zellij operations
// ---------------------------------------------------------------------------

/// `zellijSessionsRaw`: the raw `list-sessions -n` output.
fn sessions_raw(env: &[(String, String)]) -> String {
    shell::run("zellij", &["list-sessions", "-n"], &RunOpts::default().secs(15).env_vec(env))
        .stdout_str()
}

fn session_listed_env(session: &str, env: &[(String, String)]) -> bool {
    session_listed_in(&sessions_raw(env), session)
}

fn session_active_env(session: &str, env: &[(String, String)]) -> bool {
    session_active_in(&sessions_raw(env), session)
}

/// Whether the named zellij session is active right now. `false` when zellij
/// is not installed or cannot answer — the caller decides whether that is an
/// error, so this never fails loudly on a box without the tool.
pub fn session_active(session: &str) -> bool {
    session_active_env(session, &[])
}

/// Delete the workspace session and wait until it is no longer listed.
/// `waits` is the Node service's retry budget (40 on the fresh path, 20 on
/// the recreate path), one 200 ms poll per retry.
fn delete_workspace_session(env: &[(String, String)], waits: usize) {
    let _ = shell::run(
        "zellij",
        &["delete-session", "-f", SESSION],
        &RunOpts::default().secs(20).env_vec(env),
    );
    poll_until(|| !session_listed_env(SESSION, env), waits, Duration::from_millis(200));
}

/// Kill the legacy attach clients that predate the `--create-background`
/// flow: SIGTERM, then SIGKILL 300 ms later (`fixLegacyWorkspaceClient`).
fn fix_legacy_workspace_client(env: &[(String, String)]) {
    let procs = find_processes(|_pid, argv| is_legacy_client(argv, SESSION));
    if procs.is_empty() {
        return;
    }
    for (pid, _) in &procs {
        signal_pid(*pid, "TERM", env);
    }
    std::thread::sleep(Duration::from_millis(300));
    for (pid, _) in &procs {
        signal_pid(*pid, "KILL", env);
    }
}

/// Stop the crush processes whose working directory is the project dir or its
/// `crush-sessions` subdir (`stopWorkspaceCrushes`): SIGTERM, wait up to 10
/// polls of 300 ms, then SIGKILL what is left.
fn stop_workspace_crushes(paths: &Paths, env: &[(String, String)]) {
    let dirs = [paths.omega.clone(), paths.omega.join("crush-sessions")];
    let victims: Vec<(i32, Vec<String>)> = find_processes(|pid, argv| {
        if prog_name(argv.first()) != "crush" {
            return false;
        }
        // The cwd decides: a tab's crush process, and nothing else named
        // crush is ours to stop.
        std::fs::read_link(format!("/proc/{pid}/cwd"))
            .map(|cwd| dirs.iter().any(|d| cwd == *d))
            .unwrap_or(false)
    });
    if victims.is_empty() {
        return;
    }
    for (pid, _) in &victims {
        signal_pid(*pid, "TERM", env);
    }
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(300));
        if !victims.iter().any(|(pid, _)| pid_alive(*pid)) {
            return;
        }
    }
    for (pid, _) in &victims {
        signal_pid(*pid, "KILL", env);
    }
}

/// Kill every attach client of the session (`killAttachClients`): SIGTERM,
/// then SIGKILL 300 ms later. This is what drops the temporary headless
/// client once the tabs are up.
fn kill_attach_clients(session: &str, env: &[(String, String)]) {
    let procs = find_processes(|_pid, argv| is_attach_client(argv, session));
    for (pid, _) in &procs {
        signal_pid(*pid, "TERM", env);
    }
    if !procs.is_empty() {
        std::thread::sleep(Duration::from_millis(300));
        for (pid, _) in &procs {
            signal_pid(*pid, "KILL", env);
        }
    }
}

/// Spawn the ONE temporary headless client zellij 0.46 needs for tab
/// creation: `script -qc "exec zellij attach <session>" /dev/null`, detached
/// (its own process group, Node's `detached: true`), stdio ignored. It is
/// killed by [`kill_attach_clients`] as soon as the tabs exist, so the
/// operator's real terminal is never clamped to its 80x24 size.
fn spawn_temp_client(home: &Path) -> std::io::Result<Child> {
    let mut cmd = Command::new("script");
    cmd.args(["-qc", &format!("exec zellij attach {SESSION}"), "/dev/null"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .envs(shell::base_env(home));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn()
}

/// Wait (bounded) for the temporary client's `script` process to exit so it
/// is not left as a zombie; kill it outright if it somehow outlived the
/// cleanup.
fn reap_child(child: &mut Child, log: &Logger) {
    for _ in 0..50 {
        match child.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => return,
        }
    }
    log.log("workspace: temporary client outlived cleanup; killing it");
    let _ = child.kill();
    let _ = child.wait();
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

/// Truncate to at most `max` characters, for the log fragments the Node
/// service sliced at 160/300 characters.
fn snip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// The cause a failed command names: its stderr, else its spawn/timeout
/// error, else its exit status (AGENTS.md rule 43).
fn cmd_cause(c: &Cmd) -> String {
    let err = c.stderr_trimmed();
    if !err.is_empty() {
        return err;
    }
    if let Some(e) = &c.error {
        return e.clone();
    }
    format!("exit status {}", c.status)
}

/// Poll `cond` up to `tries` times, sleeping `step` between failed polls —
/// the Node service's `for (i < N) { if (cond) break; sleepSync(ms); }`.
fn poll_until(cond: impl Fn() -> bool, tries: usize, step: Duration) {
    for _ in 0..tries {
        if cond() {
            return;
        }
        std::thread::sleep(step);
    }
}

// ---------------------------------------------------------------------------
// The build itself
// ---------------------------------------------------------------------------

/// Build (or, with `fresh`, rebuild) the operator's workspace from the
/// canonical DB and report what came up.
///
/// An existing active session is left alone unless `fresh` is set; a fresh
/// build stops the workspace's crush processes, deletes the session and
/// recreates it from scratch. Errors name the real cause (AGENTS.md rule 43);
/// sessions whose crush process did not survive are reported in
/// [`BuildReport::dead`] rather than hidden.
pub fn build_workspace(paths: &Paths, fresh: bool, log: &Logger) -> sqlite_delta::Result<BuildReport> {
    if !sqlite_delta::db_exists(&paths.canon_db) {
        return Err(format!(
            "canonical db missing at {} — bootstrap/sync it first",
            paths.canon_db.display()
        )
        .into());
    }
    let env = shell::base_env(&paths.home);

    // Legacy attach clients clamp the terminal; kill them before anything else.
    fix_legacy_workspace_client(&env);

    let mut active = session_active_env(SESSION, &env);
    if fresh {
        stop_workspace_crushes(paths, &env);
        if session_listed_env(SESSION, &env) {
            delete_workspace_session(&env, 40);
        }
        active = false;
    }

    let mut temp_client: Option<Child> = None;
    let outcome = build_tabs(paths, &env, log, fresh, active, &mut temp_client);

    // The Node service's `finally`: drop the temporary headless client so the
    // operator's real terminal is never clamped to its size. This runs even
    // when the build failed halfway through.
    if let Some(mut child) = temp_client.take() {
        std::thread::sleep(Duration::from_millis(150));
        kill_attach_clients(SESSION, &env);
        std::thread::sleep(Duration::from_millis(200));
        reap_child(&mut child, log);
    }
    outcome
}

/// Create the session (when needed) and one tab per root session. Split out
/// of [`build_workspace`] so the caller owns the temporary-client cleanup in
/// every outcome, error included.
fn build_tabs(
    paths: &Paths,
    env: &[(String, String)],
    log: &Logger,
    fresh: bool,
    active: bool,
    temp_client: &mut Option<Child>,
) -> sqlite_delta::Result<BuildReport> {
    if !active {
        if session_listed_env(SESSION, env) {
            delete_workspace_session(env, 20);
        }
        let cr = shell::run(
            "zellij",
            &["attach", "--create-background", SESSION],
            &RunOpts::default().secs(20).env_vec(env),
        );
        if !cr.ok() {
            return Err(format!(
                "zellij attach --create-background failed: {}",
                snip(&cmd_cause(&cr), 300)
            )
            .into());
        }
        poll_until(|| session_active_env(SESSION, env), 60, Duration::from_millis(250));
        if !session_active_env(SESSION, env) {
            return Err("zellij session did not become active".into());
        }
        // zellij 0.46 ignores `action new-tab`/`close-tab` while no client is
        // attached: attach one temporary headless client for the tab setup,
        // then drop it so the operator's real terminal is never clamped to
        // its 80x24 size (the ~25%-of-the-terminal rendering defect).
        match spawn_temp_client(&paths.home) {
            Ok(child) => *temp_client = Some(child),
            Err(e) => {
                return Err(format!(
                    "cannot spawn the temporary headless client (`script -qc 'exec zellij attach {SESSION}' /dev/null`): {e}"
                )
                .into());
            }
        }
        std::thread::sleep(Duration::from_millis(1200));
    }

    let conn = sqlite_delta::open_db(&paths.canon_db, true)?;
    let rows = root_sessions(&conn)?;
    drop(conn);

    if !session_active_env(SESSION, env) {
        return Err("workspace session disappeared before adding tabs".into());
    }

    let mut added = 0usize;
    for (id, title) in &rows {
        let name = sanitize_title(title, id);
        let dir = paths.canon_dir.to_string_lossy().into_owned();
        let args: Vec<&str> = vec![
            "-s",
            SESSION,
            "action",
            "new-tab",
            "-n",
            name.as_str(),
            "-c",
            dir.as_str(),
            "--",
            "crush",
            "-s",
            id.as_str(),
        ];
        let a = shell::run("zellij", &args, &RunOpts::default().secs(20).env_vec(env));
        if a.ok() {
            added += 1;
        } else {
            log.log(&format!(
                "workspace: new-tab failed for {id}: {}",
                snip(&cmd_cause(&a), 160)
            ));
        }
    }

    if added > 0 {
        std::thread::sleep(Duration::from_millis(350));
        let _ = shell::run(
            "zellij",
            &["-s", SESSION, "action", "close-tab", "-t", "0"],
            &RunOpts::default().secs(15).env_vec(env),
        );
    }

    // A tab is only built if its session's own process is alive: a client
    // that dies on start (an empty session can crash a TUI on first render)
    // is named here, never passed off as a built tab.
    std::thread::sleep(Duration::from_millis(1500));
    let alive = crush_session_ids();
    let dead = dead_session_ids(&rows, &alive);
    if !dead.is_empty() {
        log.log(&format!(
            "workspace: {}/{} session process(es) not running: {} (tab kept; see the client's own log)",
            dead.len(),
            rows.len(),
            dead.join(", ")
        ));
    }
    log.log(&format!(
        "workspace: built {SESSION} in {dir} (named tabs added={added} total={total} processes={procs}, fresh={fresh})",
        dir = paths.canon_dir.display(),
        total = rows.len(),
        procs = rows.len() - dead.len(),
    ));

    Ok(BuildReport {
        active: session_active_env(SESSION, env),
        added,
        named: rows.len(),
        dead,
        dir: paths.canon_dir.clone(),
        db: paths.canon_db.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    fn argv(tokens: &[&str]) -> Vec<String> {
        tokens.iter().map(|t| t.to_string()).collect()
    }

    // ---- the title rule ----------------------------------------------------

    #[test]
    fn titles_lose_the_characters_that_break_a_tab_name() {
        assert_eq!(sanitize_title("plain title", "id"), "plain title");
        assert_eq!(sanitize_title("line one\r\nline two", "id"), "line one line two");
        assert_eq!(sanitize_title("a|b|c", "id"), "a b c");
        // A run of breaking characters collapses to a single space.
        assert_eq!(sanitize_title("a\r|\n|b", "id"), "a b");
        // Surrounding whitespace is trimmed away.
        assert_eq!(sanitize_title("  padded  ", "id"), "padded");
    }

    #[test]
    fn titles_are_truncated_to_forty_characters() {
        let long = "x".repeat(100);
        assert_eq!(sanitize_title(&long, "id").chars().count(), 40);
        // Exactly forty survive untouched.
        let exact = "y".repeat(40);
        assert_eq!(sanitize_title(&exact, "id"), exact);
        // Multibyte characters count as characters, not bytes.
        let wide = "é".repeat(50);
        assert_eq!(sanitize_title(&wide, "id").chars().count(), 40);
    }

    #[test]
    fn an_empty_title_falls_back_to_the_session_id() {
        assert_eq!(sanitize_title("", "abc-123"), "abc-123");
        assert_eq!(sanitize_title("   ", "abc-123"), "abc-123");
        assert_eq!(sanitize_title("|||\r\n", "abc-123"), "abc-123");
    }

    // ---- the dead-process rule ---------------------------------------------

    #[test]
    fn dead_sessions_are_the_requested_ids_without_a_live_process() {
        let rows = vec![
            ("s1".to_string(), "First".to_string()),
            ("s2".to_string(), "Second".to_string()),
            ("s3".to_string(), "Third".to_string()),
        ];
        let running: BTreeSet<String> = ["s1", "s3"].iter().map(|s| s.to_string()).collect();
        assert_eq!(dead_session_ids(&rows, &running), vec!["s2".to_string()]);
    }

    #[test]
    fn a_full_running_set_reports_nothing_dead_and_row_order_is_kept() {
        let rows = vec![
            ("s3".to_string(), "T".to_string()),
            ("s1".to_string(), "O".to_string()),
        ];
        let running: BTreeSet<String> = ["s1", "s2", "s3"].iter().map(|s| s.to_string()).collect();
        assert!(dead_session_ids(&rows, &running).is_empty());
        // With nothing running, the dead list follows the requested order,
        // not the running set's.
        let none: BTreeSet<String> = BTreeSet::new();
        assert_eq!(
            dead_session_ids(&rows, &none),
            vec!["s3".to_string(), "s1".to_string()]
        );
    }

    // ---- the process command-line predicates --------------------------------

    #[test]
    fn legacy_clients_are_recognised_by_their_command_line() {
        // A `script` wrapper around a legacy attach.
        assert!(is_legacy_client(
            &argv(&["script", "-qc", "exec zellij -s omega-workspace", "/dev/null"]),
            SESSION
        ));
        // A plain legacy attach, however the binary is spelled.
        assert!(is_legacy_client(&argv(&["/usr/bin/zellij", "-s", "omega-workspace"]), SESSION));
        // The server itself, background creators and attach clients are left alone.
        assert!(!is_legacy_client(&argv(&["zellij", "--server"]), SESSION));
        assert!(!is_legacy_client(
            &argv(&["zellij", "attach", "--create-background", "omega-workspace"]),
            SESSION
        ));
        assert!(!is_legacy_client(&argv(&["zellij", "attach", "omega-workspace"]), SESSION));
        // A different session is not ours; an unrelated process never is.
        assert!(!is_legacy_client(&argv(&["zellij", "-s", "something-else"]), SESSION));
        assert!(!is_legacy_client(&argv(&["zellij", "-s"]), SESSION));
        assert!(!is_legacy_client(&argv(&["crush", "-s", "abc"]), SESSION));
        assert!(!is_legacy_client(&[], SESSION));
    }

    #[test]
    fn workspace_attach_clients_are_recognised_for_the_cleanup_kill() {
        assert!(is_attach_client(
            &argv(&["script", "-qc", "exec zellij attach omega-workspace", "/dev/null"]),
            SESSION
        ));
        assert!(is_attach_client(&argv(&["zellij", "attach", "omega-workspace"]), SESSION));
        // The server, the background creator and other sessions are left alone.
        assert!(!is_attach_client(&argv(&["zellij", "--server"]), SESSION));
        assert!(!is_attach_client(
            &argv(&["zellij", "attach", "--create-background", "omega-workspace"]),
            SESSION
        ));
        assert!(!is_attach_client(&argv(&["zellij", "attach", "other-session"]), SESSION));
        assert!(!is_attach_client(
            &argv(&["script", "-qc", "exec zellij attach other-session", "/dev/null"]),
            SESSION
        ));
        assert!(!is_attach_client(&argv(&["crush", "-s", "abc"]), SESSION));
    }

    #[test]
    fn crush_session_ids_come_from_the_dash_s_argument() {
        assert_eq!(
            crush_session_id(&argv(&["crush", "-s", "abc-123"])).as_deref(),
            Some("abc-123")
        );
        assert_eq!(
            crush_session_id(&argv(&["/usr/local/bin/crush", "-s", "x"])).as_deref(),
            Some("x")
        );
        assert_eq!(crush_session_id(&argv(&["crush"])), None);
        assert_eq!(crush_session_id(&argv(&["crush", "-s"])), None);
        assert_eq!(crush_session_id(&argv(&["crush", "-s", ""])), None);
        assert_eq!(crush_session_id(&argv(&["zellij", "-s", "omega-workspace"])), None);
        assert_eq!(crush_session_id(&[]), None);
    }

    // ---- the session-listing predicates -------------------------------------

    #[test]
    fn listing_predicates_read_the_zellij_output_shape() {
        let listing = "omega-workspace  (created 2026-12-21 09:00:00, ATTACHED)\nscratch  (created 2026-12-20, EXITED)\n";
        assert!(session_listed_in(listing, "omega-workspace"));
        assert!(session_active_in(listing, "omega-workspace"));
        // An EXITED session is listed but not active.
        assert!(session_listed_in(listing, "scratch"));
        assert!(!session_active_in(listing, "scratch"));
        // A name that is a prefix of another session must not match.
        assert!(!session_listed_in("omega-workspace-x  (ATTACHED)\n", "omega-workspace"));
        // An empty listing matches nothing.
        assert!(!session_listed_in("", "omega-workspace"));
        assert!(!session_active_in("", "omega-workspace"));
    }

    // ---- the canonical DB's tab list ----------------------------------------

    fn temp_canon_db() -> (tempfile::TempDir, rusqlite::Connection) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("crush.db");
        let conn = sqlite_delta::open_db(&path, false).unwrap();
        conn.execute_batch(sqlite_delta::CANONICAL_DDL).unwrap();
        (dir, conn)
    }

    fn seed_session(conn: &rusqlite::Connection, id: &str, title: &str, parent: Option<&str>, created: i64) {
        conn.execute(
            "INSERT INTO sessions(id,parent_session_id,title,updated_at,created_at) VALUES(?1,?2,?3,0,?4)",
            params![id, parent, title, created],
        )
        .unwrap();
    }

    #[test]
    fn root_sessions_are_the_titled_roots_in_created_order() {
        let (_dir, conn) = temp_canon_db();
        seed_session(&conn, "r2", "Second", None, 200);
        seed_session(&conn, "r1", "First", None, 100);
        // A child session and the untitled placeholder are excluded.
        seed_session(&conn, "child", "Child of r1", Some("r1"), 50);
        seed_session(&conn, "u1", "Untitled Session", None, 150);
        let rows = root_sessions(&conn).unwrap();
        assert_eq!(
            rows,
            vec![
                ("r1".to_string(), "First".to_string()),
                ("r2".to_string(), "Second".to_string()),
            ]
        );
    }

    #[test]
    fn a_missing_or_corrupt_db_errors_instead_of_panicking() {
        let dir = tempfile::tempdir().unwrap();
        // Missing: the read-only open must fail, not panic.
        let missing = dir.path().join("nope").join("crush.db");
        assert!(sqlite_delta::open_db(&missing, true).is_err());
        // Corrupt: opening may succeed lazily, but reading the schema must fail.
        let bad = dir.path().join("crush.db");
        std::fs::write(&bad, b"definitely not a sqlite file").unwrap();
        let res = sqlite_delta::open_db(&bad, true).and_then(|c| root_sessions(&c));
        assert!(res.is_err());
    }

    #[test]
    fn build_workspace_without_a_canonical_db_reports_the_real_cause() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let log = Logger::silent();
        let err = build_workspace(&paths, false, &log).unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("canonical db missing"), "{msg}");
        assert!(msg.contains(&paths.canon_db.display().to_string()), "{msg}");
    }

    // ---- the live-binary path (skipped when zellij is absent) ---------------

    /// True when a real `zellij` binary answers on PATH. Anything that needs
    /// one is skipped rather than failed when it is absent (hermetic rule).
    fn zellij_installed() -> bool {
        shell::run("zellij", &["--version"], &RunOpts::default().ms(3000)).ok()
    }

    #[test]
    fn an_unknown_session_is_never_active_when_zellij_is_installed() {
        if !zellij_installed() {
            return; // skipped: no zellij binary on this host
        }
        // `list-sessions` only: no session is created, no display is needed.
        assert!(!session_active("omega-workspace-not-a-real-session-42"));
    }
}