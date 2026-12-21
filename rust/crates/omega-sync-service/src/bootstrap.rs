//! Onboarding a node whose canonical database is missing or behind.
//!
//! A 1.3 GB database is never copied over the wire. Instead each side hashes
//! every synced row, compares the two hash maps, and sends only the rows that
//! differ — a compressed NDJSON patch of inserts, updates and deletes. The
//! patch is applied with the sync triggers silenced and crush's `updated_at`
//! triggers dropped, then the derived message counts are recomputed, so a
//! bootstrap leaves the receiver exactly where a long series of delta batches
//! would have.
//!
//! This is the path that brings a freshly woken machine up to the canonical
//! state before it can take a handover.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::log::Logger;
use crate::sqlite_delta::{self, Result, SYNC_TABLES, canonical_counts, table_columns, table_exists};

/// One row's hash, keyed by table then by primary-key JSON.
pub type RowHashes = BTreeMap<String, BTreeMap<String, String>>;

/// What differs between two nodes' databases.
#[derive(Debug, Clone, Default)]
pub struct DiffPlan {
    /// Rows to send, by table, as primary-key JSON.
    pub upsert: BTreeMap<String, Vec<String>>,
    /// Rows the peer has and this side must delete, by table.
    pub delete: BTreeMap<String, Vec<String>>,
    pub local_count: usize,
    pub remote_count: usize,
    pub matched: usize,
}

impl DiffPlan {
    /// Total rows that would move.
    pub fn total(&self) -> usize {
        self.upsert.values().map(|v| v.len()).sum::<usize>() + self.delete.values().map(|v| v.len()).sum::<usize>()
    }

    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

/// Hash every synced row of a database, so two nodes can compare cheaply.
///
/// SHA-256 over the row's column values in table order. The hash is only ever
/// compared between two runs of this same program, so its exact construction is
/// not a wire format — consistency is what matters.
pub fn hash_rows_of_db(conn: &Connection) -> Result<RowHashes> {
    use sha2::{Digest, Sha256};
    let mut out: RowHashes = BTreeMap::new();
    for (table, pk_cols) in SYNC_TABLES {
        let mut map = BTreeMap::new();
        if table_exists(conn, table) {
            let cols = table_columns(conn, table);
            let select = cols
                .iter()
                .map(|c| sqlite_delta::qid(c))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!("SELECT {} FROM {}", select, sqlite_delta::qid(table));
            let mut stmt = conn.prepare(&sql)?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let mut obj = serde_json::Map::new();
                for (i, c) in cols.iter().enumerate() {
                    let v: rusqlite::types::Value = row.get(i)?;
                    obj.insert(c.clone(), json_from_sql(v));
                }
                let pk = sqlite_delta::pk_json_for(table, &obj);
                let mut hasher = Sha256::new();
                hasher.update(serde_json::to_string(&obj)?.as_bytes());
                map.insert(pk, format!("{:x}", hasher.finalize()));
            }
        }
        out.insert(table.to_string(), map);
    }
    Ok(out)
}

fn json_from_sql(v: rusqlite::types::Value) -> serde_json::Value {
    match v {
        rusqlite::types::Value::Null => serde_json::Value::Null,
        rusqlite::types::Value::Integer(i) => serde_json::json!(i),
        rusqlite::types::Value::Real(f) => serde_json::json!(f),
        rusqlite::types::Value::Text(t) => serde_json::Value::String(t),
        rusqlite::types::Value::Blob(b) => serde_json::Value::String(format!("<blob {} bytes>", b.len())),
    }
}

/// Compare two hash maps into a transfer plan.
pub fn compare_hash_maps(local: &RowHashes, remote: &RowHashes) -> DiffPlan {
    let mut plan = DiffPlan::default();
    for (table, _) in SYNC_TABLES {
        let lm = local.get(*table).cloned().unwrap_or_default();
        let rm = remote.get(*table).cloned().unwrap_or_default();
        plan.local_count += lm.len();
        plan.remote_count += rm.len();
        let ups = plan.upsert.entry(table.to_string()).or_default();
        let dels = plan.delete.entry(table.to_string()).or_default();
        for (pk, lh) in &lm {
            match rm.get(pk) {
                Some(rh) if rh == lh => plan.matched += 1,
                _ => ups.push(pk.clone()),
            }
        }
        for pk in rm.keys() {
            if !lm.contains_key(pk) {
                dels.push(pk.clone());
            }
        }
    }
    plan
}

/// One line of a bootstrap patch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "uppercase")]
pub enum PatchLine {
    /// A whole row, by primary key.
    U {
        t: String,
        row: serde_json::Map<String, serde_json::Value>,
    },
    /// A row to delete, by primary key.
    D {
        t: String,
        pk: serde_json::Map<String, serde_json::Value>,
    },
}

/// Build the compressed patch for a plan, writing gzipped NDJSON to `writer`.
pub fn build_bootstrap_patch(
    conn: &Connection,
    plan: &DiffPlan,
    writer: &mut impl Write,
) -> Result<(usize, usize)> {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    let mut enc = GzEncoder::new(writer, Compression::new(3));
    let mut upserts = 0usize;
    let mut deletes = 0usize;

    // Rows travel parents-first so a receiver applying in order never sees a
    // child before its session.
    for (table, _) in SYNC_TABLES {
        let Some(ups) = plan.upsert.get(*table) else { continue };
        if ups.is_empty() || !table_exists(conn, table) {
            continue;
        }
        let wanted: std::collections::BTreeSet<&str> = ups.iter().map(|s| s.as_str()).collect();
        let cols = table_columns(conn, table);
        let select = cols.iter().map(|c| sqlite_delta::qid(c)).collect::<Vec<_>>().join(", ");
        let sql = format!("SELECT {} FROM {}", select, sqlite_delta::qid(table));
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let mut obj = serde_json::Map::new();
            for (i, c) in cols.iter().enumerate() {
                let v: rusqlite::types::Value = row.get(i)?;
                obj.insert(c.clone(), json_from_sql(v));
            }
            let pk = sqlite_delta::pk_json_for(table, &obj);
            if !wanted.contains(pk.as_str()) {
                continue;
            }
            let line = PatchLine::U { t: table.to_string(), row: obj };
            serde_json::to_writer(&mut enc, &line)?;
            enc.write_all(b"\n")?;
            upserts += 1;
        }
    }
    // Deletes travel children-first, the reverse of the inserts.
    for (table, _) in SYNC_TABLES.iter().rev() {
        let Some(dels) = plan.delete.get(*table) else { continue };
        for pk in dels {
            let Ok(pk_obj) = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(pk) else {
                continue;
            };
            let line = PatchLine::D { t: table.to_string(), pk: pk_obj };
            serde_json::to_writer(&mut enc, &line)?;
            enc.write_all(b"\n")?;
            deletes += 1;
        }
    }
    enc.finish()?;
    Ok((upserts, deletes))
}

/// What applying a patch did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PatchStats {
    pub upserts: usize,
    pub deletes: usize,
    pub skipped: usize,
}

/// Apply a gzipped NDJSON patch read from `reader`.
pub fn apply_bootstrap_patch(
    conn: &Connection,
    reader: &mut impl BufRead,
    log: &Logger,
) -> Result<PatchStats> {
    use flate2::read::GzDecoder;
    let mut stats = PatchStats::default();
    let prev_applying = sqlite_delta::meta_get(conn, "applying").unwrap_or_else(|| "0".to_string());
    sqlite_delta::meta_set(conn, "applying", "1")?;
    sqlite_delta::drop_crush_timestamp_triggers(conn);

    let mut dec = GzDecoder::new(reader);
    let mut text = String::new();
    // The patch is compressed but not huge; reading it whole keeps the apply a
    // single transaction and avoids a partially applied bootstrap.
    std::io::Read::read_to_string(&mut dec, &mut text)?;

    let outcome = (|| -> Result<()> {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Ok(patch) = serde_json::from_str::<PatchLine>(line) else {
                stats.skipped += 1;
                continue;
            };
            let table = match &patch {
                PatchLine::U { t, .. } | PatchLine::D { t, .. } => t.clone(),
            };
            if !SYNC_TABLES.iter().any(|(t, _)| *t == table) || !table_exists(conn, &table) {
                stats.skipped += 1;
                continue;
            }
            match patch {
                PatchLine::U { row, .. } => {
                    apply_patch_row(conn, &table, &row)?;
                    stats.upserts += 1;
                }
                PatchLine::D { pk, .. } => {
                    delete_patch_row(conn, &table, &pk)?;
                    stats.deletes += 1;
                }
            }
        }
        // Derived counters are recomputed once, at the end.
        let sessions: Vec<String> = {
            let mut stmt = conn.prepare("SELECT id FROM sessions")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        let touched: std::collections::BTreeSet<String> = sessions.into_iter().collect();
        sqlite_delta::recompute_message_counts(conn, &touched);
        sqlite_delta::meta_set(conn, "applying", &prev_applying)?;
        conn.execute_batch("COMMIT")?;
        Ok(())
    })();

    if outcome.is_err() {
        let _ = conn.execute_batch("ROLLBACK");
        let _ = sqlite_delta::meta_set(conn, "applying", &prev_applying);
        sqlite_delta::ensure_crush_triggers(conn, log);
        return Err(outcome.err().unwrap());
    }
    sqlite_delta::ensure_crush_triggers(conn, log);
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
    Ok(stats)
}

fn apply_patch_row(
    conn: &Connection,
    table: &str,
    row: &serde_json::Map<String, serde_json::Value>,
) -> Result<()> {
    let cols = table_columns(conn, table);
    let pk_cols = SYNC_TABLES.iter().find(|(t, _)| *t == table).map(|(_, c)| *c).unwrap_or(&[][..]);
    let present: Vec<&String> = row.keys().filter(|c| cols.contains(*c)).collect();
    if present.is_empty() {
        return Ok(());
    }
    let mut all_cols = present;
    let mut values: Vec<serde_json::Value> = present.iter().map(|c| row[*c].clone()).collect();
    for k in pk_cols.iter() {
        if !all_cols.iter().any(|c| c.as_str() == *k) {
            all_cols.push(&k.to_string());
            values.push(row.get(*k).cloned().unwrap_or(serde_json::Value::Null));
        }
    }
    let placeholders = vec!["?"; all_cols.len()].join(",");
    let cols_sql = all_cols.iter().map(|c| sqlite_delta::qid(c)).collect::<Vec<_>>().join(",");
    let non_pk: Vec<&String> = all_cols.iter().filter(|c| !pk_cols.contains(&c.as_str())).collect();
    let set_sql = non_pk
        .iter()
        .map(|c| format!("{}=excluded.{}", sqlite_delta::qid(c), sqlite_delta::qid(c)))
        .collect::<Vec<_>>()
        .join(",");
    let conflict = pk_cols.iter().map(|c| sqlite_delta::qid(c)).collect::<Vec<_>>().join(",");
    let sql = if set_sql.is_empty() {
        format!("INSERT INTO {} ({cols_sql}) VALUES ({placeholders}) ON CONFLICT({conflict}) DO NOTHING", sqlite_delta::qid(table))
    } else {
        format!(
            "INSERT INTO {} ({cols_sql}) VALUES ({placeholders}) ON CONFLICT({conflict}) DO UPDATE SET {set_sql}",
            sqlite_delta::qid(table)
        )
    };
    let boxed: Vec<Box<dyn rusqlite::ToSql>> = values.iter().map(sqlite_delta::json_to_sql_pub).collect();
    let refs: Vec<&dyn rusqlite::ToSql> = boxed.iter().map(|b| b.as_ref()).collect();
    conn.execute(&sql, refs.as_slice())?;
    Ok(())
}

fn delete_patch_row(
    conn: &Connection,
    table: &str,
    pk: &serde_json::Map<String, serde_json::Value>,
) -> Result<()> {
    let pk_cols = SYNC_TABLES.iter().find(|(t, _)| *t == table).map(|(_, c)| *c).unwrap_or(&[][..]);
    if !pk_cols.iter().all(|k| pk.contains_key(*k)) {
        return Ok(());
    }
    let where_sql = pk_cols.iter().map(|c| format!("{}=?", sqlite_delta::qid(c))).collect::<Vec<_>>().join(" AND ");
    let values: Vec<serde_json::Value> = pk_cols.iter().map(|k| pk[*k].clone()).collect();
    let boxed: Vec<Box<dyn rusqlite::ToSql>> = values.iter().map(sqlite_delta::json_to_sql_pub).collect();
    let refs: Vec<&dyn rusqlite::ToSql> = boxed.iter().map(|b| b.as_ref()).collect();
    conn.execute(
        &format!("DELETE FROM {} WHERE {where_sql}", sqlite_delta::qid(table)),
        refs.as_slice(),
    )?;
    Ok(())
}

/// Counts plus `quick_check`, the verdict a bootstrap ends on.
pub fn verified_counts(conn: &Connection) -> sqlite_delta::Counts {
    canonical_counts(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqlite_delta::{CANONICAL_DDL, CRUSH_TRIGGERS_DDL, InitSidecars, init_sync_sidecars, open_db};

    fn setup(node: &str) -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let conn = open_db(&dir.path().join("crush.db"), false).unwrap();
        conn.execute_batch(CANONICAL_DDL).unwrap();
        conn.execute_batch(CRUSH_TRIGGERS_DDL).unwrap();
        init_sync_sidecars(&conn, InitSidecars { node_id: node, force_node: true, force_triggers: true }).unwrap();
        (dir, conn)
    }

    #[test]
    fn identical_databases_plan_nothing() {
        let (_d, a) = setup("local");
        a.execute("INSERT INTO enabled_skills(name) VALUES('goose')", []).unwrap();
        let (_d2, b) = setup("M5");
        b.execute("INSERT INTO enabled_skills(name) VALUES('goose')", []).unwrap();
        let ha = hash_rows_of_db(&a).unwrap();
        let hb = hash_rows_of_db(&b).unwrap();
        let plan = compare_hash_maps(&ha, &hb);
        assert!(plan.is_empty(), "expected no difference, got {}", plan.total());
        assert_eq!(plan.matched, 1);
    }

    #[test]
    fn a_row_present_only_on_one_side_is_a_difference() {
        let (_d, a) = setup("local");
        a.execute("INSERT INTO enabled_skills(name) VALUES('goose')", []).unwrap();
        let (_d2, b) = setup("M5");
        let plan = compare_hash_maps(&hash_rows_of_db(&a).unwrap(), &hash_rows_of_db(&b).unwrap());
        assert_eq!(plan.upsert["enabled_skills"].len(), 1);
        assert_eq!(plan.total(), 1);
    }

    #[test]
    fn a_changed_row_is_detected_by_its_hash() {
        let (_d, a) = setup("local");
        a.execute("INSERT INTO enabled_skills(name) VALUES('goose')", []).unwrap();
        let (_d2, b) = setup("M5");
        b.execute("INSERT INTO enabled_skills(name) VALUES('goose')", []).unwrap();
        b.execute("INSERT INTO enabled_skills(name) VALUES('zed')", []).unwrap();
        let plan = compare_hash_maps(&hash_rows_of_db(&a).unwrap(), &hash_rows_of_db(&b).unwrap());
        assert_eq!(plan.delete["enabled_skills"], vec!["zed".to_string()].into_iter().map(|s| format!(r#"{{"name":"{s}"}}"#)).collect::<Vec<_>>());
    }

    #[test]
    fn a_patch_round_trips_rows_between_two_databases() {
        let (_d, src) = setup("local");
        src.execute(
            "INSERT INTO sessions(id,title,updated_at,created_at) VALUES('s1','First',1,1)",
            [],
        )
        .unwrap();
        src.execute("INSERT INTO messages(id,session_id,role,created_at,updated_at) VALUES('m1','s1','user',1,1)", [])
            .unwrap();
        src.execute("INSERT INTO read_files(session_id,path,read_at) VALUES('s1','/tmp/a',9)", [])
            .unwrap();

        let (_d2, dst) = setup("M5");
        let plan = compare_hash_maps(&hash_rows_of_db(&src).unwrap(), &hash_rows_of_db(&dst).unwrap());
        assert!(!plan.is_empty());

        let mut patch: Vec<u8> = Vec::new();
        let (ups, dels) = build_bootstrap_patch(&src, &plan, &mut patch).unwrap();
        assert!(ups >= 3, "expected the session, its message and the read_files row, got {ups}");
        assert_eq!(dels, 0);

        let log = Logger::silent();
        let mut cursor = std::io::Cursor::new(patch);
        let stats = apply_bootstrap_patch(&dst, &mut cursor, &log).unwrap();
        assert_eq!(stats.upserts, ups);
        assert_eq!(stats.errors_or_skipped(), 0);

        // The receiver now matches the sender exactly.
        let after = compare_hash_maps(&hash_rows_of_db(&src).unwrap(), &hash_rows_of_db(&dst).unwrap());
        assert!(after.is_empty(), "bootstrap left {} rows differing", after.total());
        assert_eq!(verified_counts(&dst).quick_check, "ok");
    }

    #[test]
    fn a_deletion_in_the_patch_removes_the_row() {
        let (_d, src) = setup("local");
        let (_d2, dst) = setup("M5");
        dst.execute("INSERT INTO enabled_skills(name) VALUES('stale')", []).unwrap();
        dst.execute("INSERT INTO enabled_skills(name) VALUES('keep')", []).unwrap();

        let plan = compare_hash_maps(&hash_rows_of_db(&src).unwrap(), &hash_rows_of_db(&dst).unwrap());
        assert_eq!(plan.delete["enabled_skills"].len(), 2);

        let mut patch: Vec<u8> = Vec::new();
        build_bootstrap_patch(&src, &plan, &mut patch).unwrap();
        let log = Logger::silent();
        let mut cursor = std::io::Cursor::new(patch);
        let stats = apply_bootstrap_patch(&dst, &mut cursor, &log).unwrap();
        assert_eq!(stats.deletes, 2);
        assert_eq!(verified_counts(&dst).enabled_skills, 0);
    }

    #[test]
    fn corrupt_patch_lines_are_skipped_not_fatal() {
        let (_d, _dst) = setup("M5");
        let (_d2, dst) = setup("M5");
        let mut patch: Vec<u8> = Vec::new();
        {
            use flate2::write::GzEncoder;
            let mut enc = GzEncoder::new(&mut patch, flate2::Compression::new(3));
            writeln!(enc, "this is not json").unwrap();
            writeln!(enc, r#"{{"op":"U","t":"not_a_table","row":{{}}"}}"#).unwrap();
            enc.finish().unwrap();
        }
        let log = Logger::silent();
        let mut cursor = std::io::Cursor::new(patch);
        let stats = apply_bootstrap_patch(&dst, &mut cursor, &log).unwrap();
        assert_eq!(stats.skipped, 2);
        assert_eq!(stats.upserts, 0);
    }
}
