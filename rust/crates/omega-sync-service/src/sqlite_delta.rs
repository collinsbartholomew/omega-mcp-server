//! The canonical database and its row/column delta engine.
//!
//! The canonical DB (`@OMEGA/.crush/crush.db`, ~1.3 GB) is never copied whole
//! between nodes. Every node carries the same schema plus a set of `_omega_*`
//! sidecar tables, and SQLite triggers record each authored change as one row in
//! `_omega_changes` keyed by `(origin, origin_seq)`. Nodes exchange those rows in
//! batches, apply them last-writer-wins on a hybrid logical clock, and relay
//! changes they received on so a third node can reach them through the second.
//!
//! Two properties make this safe against the client that owns the schema:
//!
//! - Crush's own `updated_at` triggers are dropped while a batch is applied and
//!   restored after, so applying a remote row does not stamp a new local time on
//!   it (which would make every apply look like a fresh local edit).
//! - `applying = 1` in `_omega_sync_meta` silences the sync triggers for the
//!   duration of the apply, so applying a change does not record a change.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::log::Logger;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Rows exchanged per batch.
pub const DB_SYNC_BATCH: i64 = 50;

/// The synced tables in dependency order, each with its primary key.
pub const SYNC_TABLES: &[(&str, &[&str])] = &[
    ("sessions", &["id"]),
    ("messages", &["id"]),
    ("files", &["id"]),
    ("read_files", &["session_id", "path"]),
    ("compaction_ledger", &["id"]),
    ("disabled_skills", &["name"]),
    ("enabled_skills", &["name"]),
    ("mcp_disabled_servers", &["name"]),
    ("mcp_enabled_servers", &["name"]),
];

/// Columns left out of the update log because they are derived, not authored:
/// `sessions.message_count` is recomputed from `messages` on every apply.
pub const SKIP_UPDATE_LOG: &[(&str, &[&str])] = &[("sessions", &["message_count"])];

/// Crush's own triggers. The first three stamp `updated_at` from the wall clock
/// and must not fire while a remote row is being applied.
pub const CRUSH_TIMESTAMP_TRIGGERS: &[&str] = &[
    "update_sessions_updated_at",
    "update_messages_updated_at",
    "update_files_updated_at",
];

pub const CANONICAL_DDL: &str = r#"
CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    parent_session_id TEXT,
    title TEXT NOT NULL,
    message_count INTEGER NOT NULL DEFAULT 0 CHECK (message_count >= 0),
    prompt_tokens  INTEGER NOT NULL DEFAULT 0 CHECK (prompt_tokens >= 0),
    completion_tokens  INTEGER NOT NULL DEFAULT 0 CHECK (completion_tokens>= 0),
    cost REAL NOT NULL DEFAULT 0.0 CHECK (cost >= 0.0),
    updated_at INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    summary_message_id TEXT, todos TEXT, channel TEXT,
    summary_cut_message_id TEXT, prev_summary_message_id TEXT, prev_summary_cut_message_id TEXT
);
CREATE TABLE IF NOT EXISTS messages (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    role TEXT NOT NULL,
    parts TEXT NOT NULL default '[]',
    model TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    finished_at INTEGER, provider TEXT, is_summary_message INTEGER DEFAULT 0 NOT NULL,
    prism_model_id TEXT, prism_model_name TEXT, prism_hypercredit_savings REAL,
    prism_dollar_savings REAL, model_name TEXT, prism_model_effort_id TEXT, prism_model_effort_name TEXT,
    FOREIGN KEY (session_id) REFERENCES sessions (id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS files (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    path TEXT NOT NULL,
    content TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    FOREIGN KEY (session_id) REFERENCES sessions (id) ON DELETE CASCADE,
    UNIQUE(path, session_id, version)
);
CREATE TABLE IF NOT EXISTS read_files (
    session_id TEXT NOT NULL CHECK (session_id != ''),
    path TEXT NOT NULL CHECK (path != ''),
    read_at INTEGER NOT NULL,
    FOREIGN KEY (session_id) REFERENCES sessions (id) ON DELETE CASCADE,
    PRIMARY KEY (path, session_id)
);
CREATE TABLE IF NOT EXISTS compaction_ledger (
    id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    seq INTEGER NOT NULL CHECK (seq >= 0),
    kind TEXT NOT NULL,
    text TEXT NOT NULL,
    relevance INTEGER NOT NULL DEFAULT 0 CHECK (relevance >= 0),
    sources TEXT NOT NULL DEFAULT '[]',
    retires TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL,
    FOREIGN KEY (session_id) REFERENCES sessions (id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS disabled_skills (name TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS enabled_skills (name TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS mcp_disabled_servers (name TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS mcp_enabled_servers (name TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS goose_db_version (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    version_id INTEGER NOT NULL,
    is_applied INTEGER NOT NULL,
    tstamp TIMESTAMP DEFAULT (datetime('now'))
);
CREATE INDEX IF NOT EXISTS idx_sessions_created_at ON sessions (created_at);
CREATE INDEX IF NOT EXISTS idx_messages_session_id ON messages (session_id);
CREATE INDEX IF NOT EXISTS idx_messages_created_at ON messages (created_at);
CREATE INDEX IF NOT EXISTS idx_messages_role_created_at ON messages (role, created_at);
CREATE INDEX IF NOT EXISTS idx_files_session_id ON files (session_id);
CREATE INDEX IF NOT EXISTS idx_files_path ON files (path);
CREATE INDEX IF NOT EXISTS idx_files_created_at ON files (created_at);
CREATE INDEX IF NOT EXISTS idx_read_files_session_id ON read_files (session_id);
CREATE INDEX IF NOT EXISTS idx_read_files_path ON read_files (path);
CREATE UNIQUE INDEX IF NOT EXISTS idx_compaction_ledger_session_seq ON compaction_ledger (session_id, seq);
"#;

pub const CRUSH_TRIGGERS_DDL: &str = r#"
CREATE TRIGGER IF NOT EXISTS update_sessions_updated_at AFTER UPDATE ON sessions BEGIN
  UPDATE sessions SET updated_at = strftime('%s','now') WHERE id = new.id;
END;
CREATE TRIGGER IF NOT EXISTS update_messages_updated_at AFTER UPDATE ON messages BEGIN
  UPDATE messages SET updated_at = strftime('%s','now') WHERE id = new.id;
END;
CREATE TRIGGER IF NOT EXISTS update_files_updated_at AFTER UPDATE ON files BEGIN
  UPDATE files SET updated_at = strftime('%s','now') WHERE id = new.id;
END;
CREATE TRIGGER IF NOT EXISTS update_session_message_count_on_insert AFTER INSERT ON messages BEGIN
  UPDATE sessions SET message_count = message_count + 1 WHERE id = new.session_id;
END;
CREATE TRIGGER IF NOT EXISTS update_session_message_count_on_delete AFTER DELETE ON messages BEGIN
  UPDATE sessions SET message_count = message_count - 1 WHERE id = old.session_id;
END;
"#;

/// The sidecar tables the delta engine owns.
pub const SIDECAR_DDL: &str = r#"
CREATE TABLE IF NOT EXISTS _omega_sync_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS _omega_changes (
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  origin TEXT NOT NULL,
  origin_seq INTEGER NOT NULL,
  tbl TEXT NOT NULL,
  pk TEXT NOT NULL,
  op TEXT NOT NULL,
  vals TEXT,
  ts INTEGER NOT NULL,
  UNIQUE(origin, origin_seq)
);
CREATE INDEX IF NOT EXISTS idx_omega_changes_seq ON _omega_changes(seq);
CREATE TABLE IF NOT EXISTS _omega_row_meta (
  tbl TEXT NOT NULL, pk TEXT NOT NULL, ts INTEGER NOT NULL, origin TEXT,
  PRIMARY KEY (tbl, pk)
);
CREATE TABLE IF NOT EXISTS _omega_in_cursor (peer TEXT PRIMARY KEY, seq INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS _omega_out_cursor (peer TEXT PRIMARY KEY, seq INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS _omega_peer_ack (peer TEXT PRIMARY KEY, seq INTEGER NOT NULL DEFAULT 0);
"#;

/// One authored change, in the exact shape exchanged between nodes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Change {
    pub seq: i64,
    pub origin: String,
    pub origin_seq: i64,
    pub tbl: String,
    /// The primary key as a JSON object, in primary-key column order.
    pub pk: String,
    /// `I`, `U` or `D`.
    pub op: String,
    /// Only the columns that changed, as a JSON object; null for a delete.
    pub vals: Option<String>,
    /// Hybrid logical clock timestamp in microseconds.
    pub ts: i64,
}

/// Row counts for every synced table plus a `quick_check` verdict.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Counts {
    pub sessions: i64,
    pub messages: i64,
    pub files: i64,
    pub read_files: i64,
    pub compaction_ledger: i64,
    pub disabled_skills: i64,
    pub enabled_skills: i64,
    pub mcp_disabled_servers: i64,
    pub mcp_enabled_servers: i64,
    pub quick_check: String,
}

impl Counts {
    /// The count of one synced table by name, or `None` when the table is
    /// unknown or could not be read.
    pub fn get(&self, table: &str) -> Option<i64> {
        Some(match table {
            "sessions" => self.sessions,
            "messages" => self.messages,
            "files" => self.files,
            "read_files" => self.read_files,
            "compaction_ledger" => self.compaction_ledger,
            "disabled_skills" => self.disabled_skills,
            "enabled_skills" => self.enabled_skills,
            "mcp_disabled_servers" => self.mcp_disabled_servers,
            "mcp_enabled_servers" => self.mcp_enabled_servers,
            _ => return None,
        })
    }

    /// Every synced table in dependency order.
    pub fn tables() -> &'static [&'static str] {
        &["sessions", "messages", "files", "read_files", "compaction_ledger", "disabled_skills", "enabled_skills", "mcp_disabled_servers", "mcp_enabled_servers"]
    }
}

/// What applying a batch did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ApplyStats {
    pub applied: usize,
    pub skipped: usize,
    pub relayed: usize,
    pub errors: usize,
}

/// Quote an identifier for SQLite.
pub fn qid(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Quote a string literal for SQLite.
pub fn sql_lit(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Open the canonical DB, creating its directory when writable.
pub fn open_db(path: &Path, readonly: bool) -> Result<Connection> {
    if !readonly {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
    let flags = if readonly {
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX
    } else {
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_NO_MUTEX
    };
    let conn = Connection::open_with_flags(path, flags)?;
    let _ = conn.execute_batch("PRAGMA busy_timeout = 15000");
    // The bundled SQLite is built with foreign keys ON by default, while the
    // canonical DB's owner (crush, against a system SQLite) runs with them off.
    // The delta engine applies deletes and inserts in an order that only works
    // without enforcement, and it recomputes derived counters itself, so the
    // same setting is made explicit here rather than inherited from the build.
    let _ = conn.execute_batch("PRAGMA foreign_keys = OFF");
    if !readonly {
        let _ = conn.execute_batch("PRAGMA journal_mode = WAL");
    }
    Ok(conn)
}

/// Whether a canonical DB exists and is not an empty file.
pub fn db_exists(path: &Path) -> bool {
    std::fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false)
}

/// Column names of a table, in table order.
pub fn table_columns(conn: &Connection, table: &str) -> Vec<String> {
    let sql = format!("PRAGMA table_info({})", qid(table));
    conn.prepare(&sql)
        .and_then(|mut st| {
            let rows = st
                .query_map([], |r| r.get::<_, String>(1))?
                .collect::<rusqlite::Result<Vec<_>>>();
            rows
        })
        .unwrap_or_default()
}

/// Whether a table exists in the main schema.
pub fn table_exists(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM main.sqlite_master WHERE type='table' AND name=?1",
        params![table],
        |_| Ok(()),
    )
    .is_ok()
}

pub fn meta_get(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row("SELECT value FROM _omega_sync_meta WHERE key=?1", params![key], |r| r.get::<_, String>(0))
        .optional()
        .ok()
        .flatten()
}

pub fn meta_set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO _omega_sync_meta(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn meta_get_i64(conn: &Connection, key: &str, def: i64) -> i64 {
    meta_get(conn, key).and_then(|v| v.parse().ok()).unwrap_or(def)
}

/// Current wall-clock microseconds, the source of a hybrid logical clock tick.
fn now_micros() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as i64)
        .unwrap_or(0)
}

/// Install (or reinstall) the sync triggers for every synced table.
///
/// Each authored insert, delete and per-column update records one row in
/// `_omega_changes` and refreshes the row's last-writer-wins metadata. The
/// triggers stay silent while `applying = 1`.
pub fn create_sync_triggers(conn: &Connection, force: bool) -> Result<()> {
    let existing: Vec<String> = {
        let mut st = conn.prepare("SELECT name FROM sqlite_master WHERE type='trigger' AND name LIKE '_omega_sync_%'")?;
        let rows = st.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    if !existing.is_empty() && !force {
        return Ok(());
    }
    for name in &existing {
        conn.execute(&format!("DROP TRIGGER IF EXISTS {}", qid(name)), [])?;
    }

    let now_us = "CAST((julianday('now')-2440587.5)*86400000000 AS INTEGER)";
    let applying_cond = "COALESCE((SELECT value FROM _omega_sync_meta WHERE key='applying'),'0') != '1'";
    let bump_prelude = format!(
        "UPDATE _omega_sync_meta SET value = CAST(MAX(CAST(value AS INTEGER), {now_us}) + 1 AS TEXT) WHERE key='last_ts';\n\
         UPDATE _omega_sync_meta SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT) WHERE key='local_seq';"
    );
    let origin = "(SELECT value FROM _omega_sync_meta WHERE key='node_id')";
    let seq = "CAST((SELECT value FROM _omega_sync_meta WHERE key='local_seq') AS INTEGER)";
    let ts = "CAST((SELECT value FROM _omega_sync_meta WHERE key='last_ts') AS INTEGER)";

    for (table, pk_cols) in SYNC_TABLES {
        if !table_exists(conn, table) {
            continue;
        }
        let cols = table_columns(conn, table);
        if cols.is_empty() {
            continue;
        }
        let json_obj = |pairs: &[(String, String)]| {
            let inner: Vec<String> = pairs
                .iter()
                .map(|(k, v)| format!("{}, {}", sql_lit(k), v))
                .collect();
            format!("json_object({})", inner.join(", "))
        };
        let pk_new = json_obj(&pk_cols.iter().map(|c| (c.to_string(), format!("NEW.{}", qid(c)))).collect::<Vec<_>>());
        let pk_old = json_obj(&pk_cols.iter().map(|c| (c.to_string(), format!("OLD.{}", qid(c)))).collect::<Vec<_>>());
        let all_vals = json_obj(&cols.iter().map(|c| (c.clone(), format!("NEW.{}", qid(c)))).collect::<Vec<_>>());
        let row_meta_upsert = |pk_expr: &str| {
            format!(
                "INSERT INTO _omega_row_meta(tbl,pk,ts,origin) VALUES ({}, {pk_expr}, {ts}, {origin}) \
                 ON CONFLICT(tbl,pk) DO UPDATE SET ts=excluded.ts, origin=excluded.origin;",
                sql_lit(table)
            )
        };

        conn.execute_batch(&format!(
            "CREATE TRIGGER {t} AFTER INSERT ON {qt} WHEN {ac} BEGIN {bp} \
             INSERT INTO _omega_changes(origin,origin_seq,tbl,pk,op,vals,ts) VALUES ({o}, {s}, {tl}, {pn}, 'I', {av}, {ts}); \
             {rm} END;",
            t = qid(&format!("_omega_sync_{table}_ins")),
            qt = qid(table),
            ac = applying_cond,
            bp = bump_prelude,
            o = origin,
            s = seq,
            tl = sql_lit(table),
            pn = pk_new,
            av = all_vals,
            ts = ts,
            rm = row_meta_upsert(&pk_new),
        ))?;

        conn.execute_batch(&format!(
            "CREATE TRIGGER {t} AFTER DELETE ON {qt} WHEN {ac} BEGIN {bp} \
             INSERT INTO _omega_changes(origin,origin_seq,tbl,pk,op,vals,ts) VALUES ({o}, {s}, {tl}, {po}, 'D', NULL, {ts}); \
             {rm} END;",
            t = qid(&format!("_omega_sync_{table}_del")),
            qt = qid(table),
            ac = applying_cond,
            bp = bump_prelude,
            o = origin,
            s = seq,
            tl = sql_lit(table),
            po = pk_old,
            ts = ts,
            rm = row_meta_upsert(&pk_old),
        ))?;

        let skip: BTreeSet<&str> = SKIP_UPDATE_LOG
            .iter()
            .find(|(t, _)| *t == *table)
            .map(|(_, c)| c.iter().copied().collect::<BTreeSet<&str>>())
            .unwrap_or_default();
        for col in &cols {
            if skip.contains(col.as_str()) {
                continue;
            }
            let safe: String = col.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect();
            let trig = format!("_omega_sync_{table}_u_{safe}");
            conn.execute_batch(&format!(
                "CREATE TRIGGER {tq} AFTER UPDATE OF {cq} ON {qt} \
                 WHEN NEW.{cq} IS NOT OLD.{cq} AND {ac} BEGIN {bp} \
                 INSERT INTO _omega_changes(origin,origin_seq,tbl,pk,op,vals,ts) \
                   VALUES ({o}, {s}, {tl}, {pn}, 'U', json_object({cl}, NEW.{cq}), {ts}); \
                 {rm} END;",
                tq = qid(&trig),
                cq = qid(col),
                qt = qid(table),
                ac = applying_cond,
                bp = bump_prelude,
                o = origin,
                s = seq,
                tl = sql_lit(table),
                pn = pk_new,
                cl = sql_lit(col),
                ts = ts,
                rm = row_meta_upsert(&pk_new),
            ))?;
        }
    }
    Ok(())
}

/// Create the sidecar tables and seed the node identity and clock.
pub struct InitSidecars<'a> {
    pub node_id: &'a str,
    /// Overwrite an existing `node_id` (used when seeding a fresh DB).
    pub force_node: bool,
    /// Rebuild the triggers even when they already exist.
    pub force_triggers: bool,
}

pub fn init_sync_sidecars(conn: &Connection, opts: InitSidecars<'_>) -> Result<()> {
    conn.execute_batch(SIDECAR_DDL)?;
    if meta_get(conn, "node_id").is_none() {
        meta_set(conn, "node_id", opts.node_id)?;
    }
    if opts.force_node && !opts.node_id.is_empty() {
        meta_set(conn, "node_id", opts.node_id)?;
    }
    if meta_get(conn, "last_ts").is_none() {
        meta_set(conn, "last_ts", &now_micros().to_string())?;
    }
    if meta_get(conn, "local_seq").is_none() {
        meta_set(conn, "local_seq", "0")?;
    }
    if meta_get(conn, "applying").is_none() {
        meta_set(conn, "applying", "0")?;
    }
    create_sync_triggers(conn, opts.force_triggers)?;
    if meta_get(conn, "node_id").is_none() && !opts.node_id.is_empty() {
        meta_set(conn, "node_id", opts.node_id)?;
    }
    Ok(())
}

/// Row counts plus `quick_check` for every synced table.
pub fn canonical_counts(conn: &Connection) -> Counts {
    let mut c = Counts {
        quick_check: match conn.query_row("PRAGMA quick_check", [], |r| r.get::<_, String>(0)) {
            Ok(v) => v,
            Err(e) => format!("error:{e}"),
        },
        ..Default::default()
    };
    for table in Counts::tables() {
        let sql = format!("SELECT count(*) FROM {}", qid(table));
        let n: i64 = conn.query_row(&sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        match *table {
            "sessions" => c.sessions = n,
            "messages" => c.messages = n,
            "files" => c.files = n,
            "read_files" => c.read_files = n,
            "compaction_ledger" => c.compaction_ledger = n,
            "disabled_skills" => c.disabled_skills = n,
            "enabled_skills" => c.enabled_skills = n,
            "mcp_disabled_servers" => c.mcp_disabled_servers = n,
            "mcp_enabled_servers" => c.mcp_enabled_servers = n,
            _ => {}
        }
    }
    c
}

pub fn get_cursor(conn: &Connection, table: &str, peer: &str) -> i64 {
    let sql = format!("SELECT seq FROM {} WHERE peer=?1", qid(table));
    conn.query_row(&sql, params![peer], |r| r.get::<_, i64>(0)).unwrap_or(0)
}

/// Advance a cursor, never backwards.
pub fn set_cursor(conn: &Connection, table: &str, peer: &str, seq: i64) -> Result<()> {
    let sql = format!(
        "INSERT INTO {}(peer,seq) VALUES(?1,?2) ON CONFLICT(peer) DO UPDATE SET seq=MAX(seq,excluded.seq)",
        qid(table)
    );
    conn.execute(&sql, params![peer, seq])?;
    Ok(())
}

/// Bring `sessions.message_count` back in line with the messages actually
/// present, for every session a batch touched.
pub fn recompute_message_counts(conn: &Connection, session_ids: &BTreeSet<String>) {
    for sid in session_ids {
        if sid.is_empty() {
            continue;
        }
        let n: i64 = conn
            .query_row("SELECT count(*) FROM messages WHERE session_id=?1", params![sid], |r| r.get::<_, i64>(0))
            .unwrap_or(0);
        let _ = conn.execute(
            "UPDATE sessions SET message_count=?1 WHERE id=?2 AND message_count != ?1",
            params![n, sid],
        );
    }
}

pub fn drop_crush_timestamp_triggers(conn: &Connection) {
    for name in CRUSH_TIMESTAMP_TRIGGERS {
        let _ = conn.execute(&format!("DROP TRIGGER IF EXISTS {}", qid(name)), []);
    }
}

pub fn ensure_crush_triggers(conn: &Connection, log: &Logger) {
    if let Err(e) = conn.execute_batch(CRUSH_TRIGGERS_DDL) {
        log.log_error("ensureCrushTriggers", &e);
    }
}

/// Build the primary-key JSON for a row, in primary-key column order.
pub fn pk_json_for(table: &str, row: &HashMap<String, serde_json::Value>) -> String {
    let pk_cols = SYNC_TABLES.iter().find(|(t, _)| *t == table).map(|(_, c)| *c).unwrap_or(&[][..]);
    let parts: Vec<String> = pk_cols
        .iter()
        .map(|c| {
            let v = row.get(*c).cloned().unwrap_or(serde_json::Value::Null);
            format!("{}:{}", serde_json::Value::String((*c).to_string()), compact_json(&v))
        })
        .collect();
    format!("{{{}}}", parts.join(","))
}

fn compact_json(v: &serde_json::Value) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "null".to_string())
}

/// Export every change after `since`, in seq order.
pub fn export_changes(conn: &Connection, since: i64, limit: i64) -> Result<Vec<Change>> {
    let sql = "SELECT seq, origin, origin_seq, tbl, pk, op, vals, ts FROM _omega_changes WHERE seq > ?1 ORDER BY seq LIMIT ?2";
    let mut st = conn.prepare(sql)?;
    let rows = st
        .query_map(params![since, limit], |r| {
            Ok(Change {
                seq: r.get(0)?,
                origin: r.get(1)?,
                origin_seq: r.get(2)?,
                tbl: r.get(3)?,
                pk: r.get(4)?,
                op: r.get(5)?,
                vals: r.get(6)?,
                ts: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Export as NDJSON, ending with the cursor marker the receiver reads.
pub fn export_changes_ndjson(conn: &Connection, since: i64, limit: i64) -> Result<(String, i64, usize)> {
    let rows = export_changes(conn, since, limit)?;
    let mut out = String::new();
    let mut cursor = since;
    for r in &rows {
        out.push_str(&serde_json::to_string(r)?);
        out.push('\n');
        cursor = r.seq;
    }
    let count = rows.len();
    out.push_str(&serde_json::json!({ "_omega_end": true, "cursor": cursor, "count": count }).to_string());
    out.push('\n');
    Ok((out, cursor, count))
}

/// Parse NDJSON produced by [`export_changes_ndjson`].
pub fn parse_ndjson_changes(text: &str) -> (Vec<Change>, Option<i64>) {
    let mut changes = Vec::new();
    let mut cursor = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v.get("_omega_end").is_some() {
            if let Some(c) = v.get("cursor").and_then(|c| c.as_i64()) {
                cursor = Some(c);
            }
            continue;
        }
        let Ok(ch) = serde_json::from_value::<Change>(v) else { continue };
        if !ch.tbl.is_empty() && !ch.pk.is_empty() && !ch.op.is_empty() {
            changes.push(ch);
        }
    }
    (changes, cursor)
}

/// Apply one change under last-writer-wins, then relay it into this node's log.
fn apply_one_change(
    conn: &Connection,
    ch: &Change,
    cols_cache: &mut HashMap<String, BTreeSet<String>>,
    touched: &mut BTreeSet<String>,
    log: &Logger,
) -> ApplyStats {
    let mut stats = ApplyStats::default();
    let table = ch.tbl.as_str();
    let Some((_, pk_cols)) = SYNC_TABLES.iter().find(|(t, _)| *t == table) else {
        return stats; // unknown-table
    };
    if !table_exists(conn, table) {
        return stats; // missing-table
    }
    let cols: BTreeSet<String> = cols_cache
        .entry(table.to_string())
        .or_insert_with(|| table_columns(conn, table).into_iter().collect())
        .clone();

    let Ok(pk_obj) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&ch.pk) else {
        return stats; // bad-pk
    };
    for k in pk_cols.iter() {
        if !pk_obj.contains_key(*k) {
            return stats; // bad-pk-fields
        }
    }
    let vals: Option<serde_json::Map<String, serde_json::Value>> = if ch.op != "D" {
        match ch.vals.as_deref().and_then(|v| serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(v).ok()) {
            Some(v) => Some(v),
            None => return stats, // bad-vals
        }
    } else {
        None
    };

    let ts = ch.ts;
    let origin = ch.origin.as_str();
    let meta: Option<(i64, String)> = conn
        .query_row(
            "SELECT ts, origin FROM _omega_row_meta WHERE tbl=?1 AND pk=?2",
            params![table, ch.pk],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let should_apply = match &meta {
        None => true,
        Some((mts, morigin)) => ts > *mts || (ts == *mts && origin > morigin.as_str()),
    };

    if should_apply {
        let where_sql = pk_cols.iter().map(|c| format!("{}=?", qid(c))).collect::<Vec<_>>().join(" AND ");
        let pk_values: Vec<serde_json::Value> = pk_cols.iter().map(|c| pk_obj[*c].clone()).collect();
        let pk_boxed = sql_values(&pk_values);
        let pk_refs: Vec<&dyn rusqlite::ToSql> = pk_boxed.iter().map(|b| b.as_ref()).collect();

        let result = if ch.op == "D" {
            if table == "messages" {
                if let Ok(sid) = conn.query_row(
                    &format!("SELECT session_id FROM {} WHERE id=?", qid("messages")),
                    pk_refs.as_slice(),
                    |r| r.get::<_, String>(0),
                ) {
                    touched.insert(sid);
                }
            } else if table == "sessions" {
                if let Some(id) = pk_obj.get("id").and_then(|v| v.as_str()) {
                    touched.insert(id.to_string());
                }
            }
            conn.execute(
                &format!("DELETE FROM {} WHERE {where_sql}", qid(table)),
                pk_refs.as_slice(),
            )
        } else {
            let vals = vals.as_ref().expect("vals checked above");
            // `message_count` is derived from `messages`, never carried across.
            let vcols: Vec<String> = vals
                .keys()
                .filter(|c| cols.contains(*c))
                .filter(|c| !(table == "sessions" && *c == "message_count"))
                .cloned()
                .collect();
            if vcols.is_empty() {
                Ok(0) // nothing to write
            } else {
                let set_sql = vcols.iter().map(|c| format!("{}=?", qid(c))).collect::<Vec<_>>().join(", ");
                let vvalues: Vec<serde_json::Value> = vcols.iter().map(|c| vals[c].clone()).collect();
                let vboxed = sql_values(&vvalues);
                let vrefs: Vec<&dyn rusqlite::ToSql> = vboxed.iter().map(|b| b.as_ref()).collect();
                let all_refs: Vec<&dyn rusqlite::ToSql> = vrefs.iter().chain(pk_refs.iter()).copied().collect();

                let exists: bool = conn
                    .query_row(
                        &format!("SELECT 1 FROM {} WHERE {where_sql}", qid(table)),
                        pk_refs.as_slice(),
                        |_| Ok(()),
                    )
                    .is_ok();

                if exists {
                    conn.execute(
                        &format!("UPDATE {} SET {set_sql} WHERE {where_sql}", qid(table)),
                        all_refs.as_slice(),
                    )
                } else {
                    // An update for a row that never arrived leaves it absent
                    // rather than inventing defaults for its missing columns.
                    let mut all_cols = vcols.clone();
                    let mut all_values = vvalues.clone();
                    for k in pk_cols.iter() {
                        if !all_cols.iter().any(|c| c == k) {
                            all_cols.push((*k).to_string());
                            all_values.push(pk_obj[*k].clone());
                        }
                    }
                    let placeholders = vec!["?"; all_cols.len()].join(",");
                    let cols_sql = all_cols.iter().map(|c| qid(c)).collect::<Vec<_>>().join(",");
                    let boxed = sql_values(&all_values);
                    let refs: Vec<&dyn rusqlite::ToSql> = boxed.iter().map(|b| b.as_ref()).collect();
                    let inserted = conn.execute(
                        &format!("INSERT INTO {} ({cols_sql}) VALUES ({placeholders})", qid(table)),
                        refs.as_slice(),
                    );
                    match inserted {
                        Ok(n) => Ok(n),
                        // An update for a row that never arrived is skipped
                        // cleanly instead of failing the whole batch.
                        Err(e) if ch.op == "U" => {
                            let _ = e;
                            Ok(0)
                        }
                        Err(e) => Err(e),
                    }
                }
            }
        };

        match result {
            Ok(_) => {
                if table == "messages" {
                    if let Some(sid) = vals.as_ref().and_then(|v| v.get("session_id")).and_then(|v| v.as_str()) {
                        touched.insert(sid.to_string());
                    }
                }
                if table == "sessions" {
                    if let Some(id) = pk_obj.get("id").and_then(|v| v.as_str()) {
                        touched.insert(id.to_string());
                    }
                }
                stats.applied += 1;
            }
            Err(e) => {
                stats.errors += 1;
                log.log_error(&format!("apply {}/{})", ch.tbl, ch.op), &e);
            }
        }
    }

    // Refresh last-writer-wins metadata for the row this change describes.
    if should_apply {
        let _ = conn.execute(
            "INSERT INTO _omega_row_meta(tbl,pk,ts,origin) VALUES(?1,?2,?3,?4) \
             ON CONFLICT(tbl,pk) DO UPDATE SET ts=excluded.ts, origin=excluded.origin",
            params![table, ch.pk, ts, origin],
        );
    }

    // Relay every unseen origin change into this node's log; `(origin,
    // origin_seq)` is what makes the relay idempotent.
    if !origin.is_empty() {
        let inserted = conn
            .execute(
                "INSERT OR IGNORE INTO _omega_changes(origin,origin_seq,tbl,pk,op,vals,ts) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![origin, ch.origin_seq, table, ch.pk, ch.op, ch.vals, ts],
            )
            .unwrap_or(0);
        if inserted > 0 {
            stats.relayed += 1;
        }
    }
    if !should_apply {
        stats.skipped += 1;
    }
    stats
}

/// Bind a JSON value as a SQLite parameter.
fn json_to_sql(v: &serde_json::Value) -> Box<dyn rusqlite::ToSql> {
    match v {
        serde_json::Value::Null => Box::new(rusqlite::types::Null),
        serde_json::Value::Bool(b) => Box::new(if *b { 1i64 } else { 0i64 }),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Box::new(i)
            } else if let Some(f) = n.as_f64() {
                Box::new(f)
            } else {
                Box::new(n.to_string())
            }
        }
        serde_json::Value::String(s) => Box::new(s.clone()),
        // Arrays and objects only ever arrive as the JSON text a column holds.
        other => Box::new(other.to_string()),
    }
}

fn sql_values(values: &[serde_json::Value]) -> Vec<Box<dyn rusqlite::ToSql>> {
    values.iter().map(json_to_sql).collect()
}

/// Apply a batch of changes in one transaction.
///
/// Crush's `updated_at` triggers are dropped for the duration so applying a
/// remote row does not stamp a fresh local time on it, and `applying = 1`
/// silences the sync triggers so applying does not record a change. The hybrid
/// logical clock is then carried forward to the newest timestamp seen: without
/// that, a node whose wall clock lags the peer would stamp its next local write
/// older than the change it just applied, and last-writer-wins would drop it.
pub fn apply_changes_to_db(conn: &Connection, changes: &[Change], log: &Logger) -> Result<ApplyStats> {
    let mut total = ApplyStats::default();
    if changes.is_empty() {
        return Ok(total);
    }
    let mut cols_cache: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut touched: BTreeSet<String> = BTreeSet::new();
    let mut max_ts: i64 = 0;
    let prev_applying = meta_get(conn, "applying").unwrap_or_else(|| "0".to_string());

    meta_set(conn, "applying", "1")?;
    drop_crush_timestamp_triggers(conn);
    conn.execute_batch("BEGIN IMMEDIATE")?;
    let outcome = (|| -> Result<()> {
        for ch in changes {
            let s = apply_one_change(conn, ch, &mut cols_cache, &mut touched, log);
            total.applied += s.applied;
            total.skipped += s.skipped;
            total.relayed += s.relayed;
            total.errors += s.errors;
            if ch.ts > max_ts {
                max_ts = ch.ts;
            }
        }
        recompute_message_counts(conn, &touched);
        if max_ts > meta_get_i64(conn, "last_ts", 0) {
            meta_set(conn, "last_ts", &(max_ts + 1).to_string())?;
        }
        meta_set(conn, "applying", &prev_applying)?;
        conn.execute_batch("COMMIT")?;
        Ok(())
    })();

    if outcome.is_err() {
        let _ = conn.execute_batch("ROLLBACK");
        let _ = meta_set(conn, "applying", &prev_applying);
        ensure_crush_triggers(conn, log);
        return Err(outcome.err().unwrap());
    }
    ensure_crush_triggers(conn, log);
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("crush.db");
        let conn = open_db(&path, false).unwrap();
        (dir, conn)
    }

    /// A database with the canonical schema, crush's triggers and the sync
    /// sidecars installed under a given node id.
    fn setup_db(dir: &tempfile::TempDir, node_id: &str) -> Connection {
        let conn = open_db(&dir.path().join("crush.db"), false).unwrap();
        conn.execute_batch(CANONICAL_DDL).unwrap();
        conn.execute_batch(CRUSH_TRIGGERS_DDL).unwrap();
        init_sync_sidecars(
            &conn,
            InitSidecars { node_id, force_node: true, force_triggers: true },
        )
        .unwrap();
        conn
    }

    fn scalar_i64(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap()
    }

    #[test]
    fn quoting_escapes_identifiers_and_literals() {
        assert_eq!(qid("plain"), "\"plain\"");
        assert_eq!(qid("we\"ird"), "\"we\"\"ird\"");
        assert_eq!(sql_lit("it's"), "'it''s'");
    }

    #[test]
    fn sidecars_and_triggers_install_cleanly() {
        let (_dir, conn) = temp_db();
        conn.execute_batch(CANONICAL_DDL).unwrap();
        conn.execute_batch(CRUSH_TRIGGERS_DDL).unwrap();
        init_sync_sidecars(&conn, InitSidecars { node_id: "local", force_node: true, force_triggers: true }).unwrap();
        assert_eq!(meta_get(&conn, "node_id").as_deref(), Some("local"));
        assert!(meta_get(&conn, "last_ts").is_some());
        assert_eq!(meta_get(&conn, "local_seq").as_deref(), Some("0"));
        let n: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master WHERE type='trigger' AND name LIKE '_omega_sync_%'", [], |r| r.get(0))
            .unwrap();
        assert!(n > 50, "expected a trigger per synced column, got {n}");
    }

    #[test]
    fn an_authored_insert_records_one_change_and_a_row_meta() {
        let (_dir, conn) = temp_db();
        conn.execute_batch(CANONICAL_DDL).unwrap();
        conn.execute_batch(CRUSH_TRIGGERS_DDL).unwrap();
        init_sync_sidecars(&conn, InitSidecars { node_id: "local", force_node: true, force_triggers: true }).unwrap();
        conn.execute("INSERT INTO read_files(session_id,path,read_at) VALUES('s1','/tmp/a',7)", [])
            .unwrap();
        let (text, _, count) = export_changes_ndjson(&conn, 0, 50).unwrap();
        assert_eq!(count, 1);
        let (changes, _) = parse_ndjson_changes(&text);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].tbl, "read_files");
        assert_eq!(changes[0].op, "I");
        assert_eq!(changes[0].origin, "local");
        // The row's last-writer-wins metadata is recorded alongside the change.
        let n: i64 = conn.query_row("SELECT count(*) FROM _omega_row_meta", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn an_authored_delete_is_logged_without_values() {
        let (_dir, conn) = temp_db();
        conn.execute_batch(CANONICAL_DDL).unwrap();
        conn.execute_batch(CRUSH_TRIGGERS_DDL).unwrap();
        init_sync_sidecars(&conn, InitSidecars { node_id: "local", force_node: true, force_triggers: true }).unwrap();
        conn.execute("INSERT INTO read_files(session_id,path,read_at) VALUES('s1','/tmp/a',7)", [])
            .unwrap();
        conn.execute("DELETE FROM read_files WHERE session_id='s1'", []).unwrap();
        let (text, _, _) = export_changes_ndjson(&conn, 0, 50).unwrap();
        let (changes, _) = parse_ndjson_changes(&text);
        assert_eq!(changes.len(), 2);
        let del = changes.iter().find(|c| c.op == "D").expect("a delete should be logged");
        assert!(del.vals.is_none(), "a delete carries no values");
    }

    #[test]
    fn counts_and_quick_check_come_back_together() {
        let (_dir, conn) = temp_db();
        conn.execute_batch(CANONICAL_DDL).unwrap();
        let c = canonical_counts(&conn);
        assert_eq!(c.quick_check, "ok");
        assert_eq!(c.sessions, 0);
        assert_eq!(c.get("read_files"), Some(0));
        assert_eq!(c.get("not_a_table"), None);
    }

    #[test]
    fn cursors_never_move_backwards() {
        let (_dir, conn) = temp_db();
        conn.execute_batch(SIDECAR_DDL).unwrap();
        set_cursor(&conn, "_omega_out_cursor", "M5", 10).unwrap();
        set_cursor(&conn, "_omega_out_cursor", "M5", 4).unwrap();
        assert_eq!(get_cursor(&conn, "_omega_out_cursor", "M5"), 10);
        assert_eq!(get_cursor(&conn, "_omega_out_cursor", "M1"), 0);
    }

    #[test]
    fn ndjson_round_trips_and_carries_the_cursor() {
        let (_dir, conn) = temp_db();
        conn.execute_batch(CANONICAL_DDL).unwrap();
        conn.execute_batch(CRUSH_TRIGGERS_DDL).unwrap();
        init_sync_sidecars(&conn, InitSidecars { node_id: "local", force_node: true, force_triggers: true }).unwrap();
        conn.execute("INSERT INTO enabled_skills(name) VALUES('goose')", []).unwrap();
        let (text, cursor, count) = export_changes_ndjson(&conn, 0, 50).unwrap();
        assert_eq!(count, 1);
        assert_eq!(cursor, 1);
        let (changes, end_cursor) = parse_ndjson_changes(&text);
        assert_eq!(changes.len(), 1);
        assert_eq!(end_cursor, Some(1));
        assert_eq!(changes[0].tbl, "enabled_skills");
        assert_eq!(changes[0].op, "I");
        assert_eq!(changes[0].origin, "local");
    }

    #[test]
    fn the_derived_message_count_is_never_logged_as_a_change() {
        let (_dir, conn) = temp_db();
        conn.execute_batch(CANONICAL_DDL).unwrap();
        conn.execute_batch(CRUSH_TRIGGERS_DDL).unwrap();
        init_sync_sidecars(&conn, InitSidecars { node_id: "local", force_node: true, force_triggers: true }).unwrap();
        conn.execute(
            "INSERT INTO sessions(id,title,updated_at,created_at) VALUES('s1','t',1,1)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO messages(id,session_id,role,created_at,updated_at) VALUES('m1','s1','user',1,1)", [])
            .unwrap();
        // message_count moved 0 -> 1 via the crush trigger. No *update* change
        // may carry it: it is derived, so carrying it across would let one node
        // overwrite another's count with a stale value. (The session's own INSERT
        // does carry the full row including its initial count, which is correct.)
        let (text, _, _) = export_changes_ndjson(&conn, 0, 50).unwrap();
        let (changes, _) = parse_ndjson_changes(&text);
        let leaked: Vec<&Change> = changes
            .iter()
            .filter(|c| c.tbl == "sessions" && c.op == "U")
            .filter(|c| c.vals.as_deref().map(|v| v.contains("message_count")).unwrap_or(false))
            .collect();
        assert!(leaked.is_empty(), "message_count leaked into an update: {leaked:?}");
        // The derived count still ends up correct on this node.
        let mc: i64 = conn
            .query_row("SELECT message_count FROM sessions WHERE id='s1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mc, 1);
    }

    #[test]
    fn a_peer_change_lands_here_and_is_relaid_without_being_relogged() {
        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        let a = setup_db(&dir_a, "local");
        let b = setup_db(&dir_b, "M5");

        a.execute("INSERT INTO enabled_skills(name) VALUES('goose')", []).unwrap();
        let (text, _, _) = export_changes_ndjson(&a, 0, 50).unwrap();
        let (changes, _) = parse_ndjson_changes(&text);
        assert_eq!(changes.len(), 1);

        let log = Logger::silent();
        let stats = apply_changes_to_db(&b, &changes, &log).unwrap();
        assert_eq!(stats.applied, 1);
        assert_eq!(stats.errors, 0);

        // The row landed on the receiving node.
        assert_eq!(
            scalar_i64(&b, "SELECT count(*) FROM enabled_skills WHERE name='goose'"),
            1
        );
        // It was relayed into the receiver's log still attributed to its origin,
        // so a third node can reach it through this one.
        let (btext, _, _) = export_changes_ndjson(&b, 0, 50).unwrap();
        let (bchanges, _) = parse_ndjson_changes(&btext);
        assert_eq!(bchanges.len(), 1);
        assert_eq!(bchanges[0].origin, "local");
        // Applying it did not record a change of the receiver's own.
        assert_eq!(scalar_i64(&b, "SELECT count(*) FROM _omega_changes WHERE origin='M5'"), 0);
        // And the receiver's clock moved past the newest timestamp it saw, so its
        // next local write is not older than the change it just applied.
        let last_ts = scalar_i64(&b, "SELECT CAST(value AS INTEGER) FROM _omega_sync_meta WHERE key='last_ts'");
        assert!(last_ts >= changes[0].ts + 1, "clock did not carry forward: {last_ts} vs {}", changes[0].ts);
    }

    #[test]
    fn an_older_change_never_overwrites_a_newer_row() {
        let dir = tempfile::tempdir().unwrap();
        let conn = setup_db(&dir, "M5");
        let log = Logger::silent();

        // A newer change from origin "local" arrives first and lands.
        let newer = Change {
            seq: 1,
            origin: "local".into(),
            origin_seq: 1,
            tbl: "enabled_skills".into(),
            pk: r#"{"name":"goose"}"#.into(),
            op: "I".into(),
            vals: Some(r#"{"name":"goose"}"#.into()),
            ts: 2_000,
        };
        apply_changes_to_db(&conn, &[newer], &log).unwrap();

        // An older change for the same row must be skipped, not applied.
        let older = Change {
            seq: 2,
            origin: "local".into(),
            origin_seq: 2,
            tbl: "enabled_skills".into(),
            pk: r#"{"name":"goose"}"#.into(),
            op: "D".into(),
            vals: None,
            ts: 1_000,
        };
        let stats = apply_changes_to_db(&conn, &[older], &log).unwrap();
        assert_eq!(stats.applied, 0);
        assert_eq!(stats.skipped, 1);
        assert_eq!(scalar_i64(&conn, "SELECT count(*) FROM enabled_skills WHERE name='goose'"), 1);
    }

    #[test]
    fn applying_a_delete_updates_the_derived_message_count() {
        let dir = tempfile::tempdir().unwrap();
        let conn = setup_db(&dir, "local");
        conn.execute(
            "INSERT INTO sessions(id,title,updated_at,created_at) VALUES('s1','t',1,1)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO messages(id,session_id,role,created_at,updated_at) VALUES('m1','s1','user',1,1)", [])
            .unwrap();
        assert_eq!(scalar_i64(&conn, "SELECT message_count FROM sessions WHERE id='s1'"), 1);

        // Delete the message the way a peer would: the row goes, and the count
        // follows, because the sync triggers are silent during the apply. The
        // timestamp has to be newer than the row's own metadata — a peer change
        // older than what this node already recorded is correctly refused.
        let peer_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_micros() as i64
            + 1_000_000;
        let del = Change {
            seq: 1,
            origin: "M5".into(),
            origin_seq: 7,
            tbl: "messages".into(),
            pk: r#"{"id":"m1"}"#.into(),
            op: "D".into(),
            vals: None,
            ts: peer_ts,
        };
        let log = Logger::silent();
        apply_changes_to_db(&conn, &[del], &log).unwrap();
        assert_eq!(scalar_i64(&conn, "SELECT count(*) FROM messages"), 0);
        assert_eq!(scalar_i64(&conn, "SELECT message_count FROM sessions WHERE id='s1'"), 0);
    }

    #[test]
    fn crush_timestamp_triggers_are_restored_after_an_apply() {
        let dir = tempfile::tempdir().unwrap();
        let conn = setup_db(&dir, "local");
        let log = Logger::silent();
        let ch = Change {
            seq: 1,
            origin: "M5".into(),
            origin_seq: 1,
            tbl: "enabled_skills".into(),
            pk: r#"{"name":"goose"}"#.into(),
            op: "I".into(),
            vals: Some(r#"{"name":"goose"}"#.into()),
            ts: 1_000,
        };
        apply_changes_to_db(&conn, &[ch], &log).unwrap();
        let restored = scalar_i64(
            &conn,
            "SELECT count(*) FROM sqlite_master WHERE type='trigger' AND name IN ('update_sessions_updated_at','update_messages_updated_at','update_files_updated_at')",
        );
        assert_eq!(restored, 3, "crush's own triggers must be back after an apply");
    }
}
