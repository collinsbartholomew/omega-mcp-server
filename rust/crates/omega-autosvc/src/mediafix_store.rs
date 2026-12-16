//! A [`SessionStore`] backed by a real [`omega_database::store::Database`]
//! SQLite file, so the media fixer sweeps an actual `crush.db` instead of the
//! in-memory [`MemoryStore`](crate::mediafix::MemoryStore).
//!
//! # Storage layout
//!
//! The fixer's two tables are attached by root page: `messages` and
//! `sessions`. [`Database::create_table`] returns the root page a table was
//! allocated on; `DatabaseStore::open` takes those pages for the two tables.
//! This milestone has no `sqlite_master`, so root pages must be recorded
//! alongside a database created by other tools. Databases created by this port
//! allocate table pages in creation order starting at page 2, so a
//! freshly created `crush.db` has `messages` on page 2 and `sessions` on page
//! 3.
//!
//! # Query shapes
//!
//! The reader has no `LIKE` operator, so the SQL pre-filters
//! (`mediaCandidatePredicate`, `controlEscapePredicate`) are evaluated in Rust
//! over the candidate rows the reader selects. That is exactly what they are
//! in Go anyway: loose pre-filters that [`is_base64_media`](crate::mediafix::is_base64_media)
//! and the control-byte stripper verify before anything is rewritten.
//!
//! Every mutating operation syncs the pager to disk before it returns, so a
//! sweep's compare-and-swap writes are durable as soon as they land (there are
//! no transactions in this subset of the pager; each write is its own commit).
//!
//! Go: the statements in `internal/autosvc/mediafix.go` spelled out verbatim
//! in the [`SessionStore`](crate::mediafix::SessionStore) trait doc comments.

use std::io;
use std::path::Path;
use std::sync::Mutex;

use omega_database::format::Value;
use omega_database::store::{DataRow, Database, OrderBy, Predicate};

use crate::mediafix::{
    Session, SessionStore, matches_control_escape_predicate, matches_media_candidate_predicate,
};

/// Columns of the `messages` table the fixer reads.
const MESSAGES_COLUMNS: &[&str] = &["id", "session_id", "parts", "created_at"];
/// Columns of the `sessions` table the fixer reads.
const SESSIONS_COLUMNS: &[&str] = &["id", "title", "message_count", "created_at"];

/// A [`SessionStore`] over a SQLite `crush.db` file.
///
/// The database handle is guarded by a mutex because [`SessionStore`] takes
/// `&self` while the pager's write methods need `&mut self` — the same reason
/// [`MemoryStore`](crate::mediafix::MemoryStore) guards its state with a
/// mutex.
pub struct DatabaseStore {
    db: Mutex<Database>,
}

impl DatabaseStore {
    /// Opens the database at `path` and attaches its `messages` and `sessions`
    /// tables at `messages_root` and `sessions_root`. Root pages are returned
    /// by [`Database::create_table`] when the tables are created.
    pub fn open(path: &Path, messages_root: u32, sessions_root: u32) -> io::Result<Self> {
        let mut db = Database::open_or_create(path)?;
        db.attach_table(
            "messages",
            MESSAGES_COLUMNS.iter().map(|c| c.to_string()).collect(),
            "id",
            messages_root,
        )?;
        db.attach_table(
            "sessions",
            SESSIONS_COLUMNS.iter().map(|c| c.to_string()).collect(),
            "id",
            sessions_root,
        )?;
        Ok(Self { db: Mutex::new(db) })
    }

    /// Wraps a database whose tables are already attached.
    pub fn new(db: Database) -> Self {
        Self { db: Mutex::new(db) }
    }

    /// Selects `columns` from `messages` for one session, oldest first.
    fn message_rows(
        db: &Database,
        columns: &[String],
        session_id: &str,
    ) -> io::Result<Vec<DataRow>> {
        let predicate = Some(&Predicate::eq(
            "session_id",
            Value::Text(session_id.to_string()),
        ));
        let order = Some(&OrderBy {
            column: "created_at".to_string(),
            ascending: true,
        });
        db.select_rows("messages", columns, predicate, order, None)
    }

    fn id_of(row: &DataRow) -> String {
        row.as_text("id")
            .map(|text| text.to_string())
            .unwrap_or_default()
    }
}

impl SessionStore for DatabaseStore {
    /// Go: `SELECT id, title, message_count FROM sessions ORDER BY created_at DESC`.
    fn sessions(&self) -> Result<Vec<Session>, String> {
        let db = self
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let order = Some(&OrderBy {
            column: "created_at".to_string(),
            ascending: false,
        });
        let columns: Vec<String> = SESSIONS_COLUMNS.iter().map(|c| c.to_string()).collect();
        let rows = db
            .select_rows("sessions", &columns, None, order, None)
            .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .map(|row| Session {
                id: Self::id_of(&row),
                title: row
                    .as_text("title")
                    .map(|text| text.to_string())
                    .unwrap_or_default(),
                message_count: row.as_i64("message_count").unwrap_or(0),
            })
            .collect())
    }

    /// Go: `SELECT COUNT(*), COALESCE(MAX(rowid), 0) FROM messages WHERE session_id = ?`.
    fn session_state(&self, session_id: &str) -> Result<(i64, i64), String> {
        let db = self
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let predicate = Some(&Predicate::eq(
            "session_id",
            Value::Text(session_id.to_string()),
        ));
        let count = db
            .count_rows("messages", predicate)
            .map_err(|error| error.to_string())?;
        let max_row_id = db
            .max_rowid("messages", predicate)
            .map_err(|error| error.to_string())?;
        Ok((count, max_row_id))
    }

    /// Go: `SELECT id, parts FROM messages WHERE session_id = ? AND
    /// <mediaCandidatePredicate> ORDER BY created_at ASC, id ASC`, streamed one
    /// row at a time. Ties on `created_at` fall back to rowid (insertion)
    /// order, which matches `id ASC` for rows inserted in creation order.
    fn plan_rows(
        &self,
        session_id: &str,
        visit: &mut dyn FnMut(&str, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        let db = self
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let columns: Vec<String> = MESSAGES_COLUMNS.iter().map(|c| c.to_string()).collect();
        let rows =
            Self::message_rows(&db, &columns, session_id).map_err(|error| error.to_string())?;
        drop(db);
        for row in rows {
            let id = Self::id_of(&row);
            let Some(parts) = row.as_text("parts") else {
                continue;
            };
            if !matches_media_candidate_predicate(parts) {
                continue;
            }
            visit(&id, parts)?;
        }
        Ok(())
    }

    /// Go: `SELECT parts FROM messages WHERE id = ?`.
    fn message_parts(&self, id: &str) -> Result<Option<String>, String> {
        let db = self
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let predicate = Some(&Predicate::eq("id", Value::Text(id.to_string())));
        let columns: Vec<String> = vec!["parts".to_string()];
        let rows = db
            .select_rows("messages", &columns, predicate, None, None)
            .map_err(|error| error.to_string())?;
        Ok(rows
            .first()
            .and_then(|row| row.as_text("parts").map(|text| text.to_string())))
    }

    /// Go: `UPDATE messages SET parts = ? WHERE id = ? AND parts = ?`
    /// (compare-and-swap; true iff a row was rewritten).
    fn update_parts(&self, id: &str, parts: &str, expected: &str) -> Result<bool, String> {
        let mut db = self
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let predicate = Some(&Predicate::And(
            Box::new(Predicate::eq("id", Value::Text(id.to_string()))),
            Box::new(Predicate::eq("parts", Value::Text(expected.to_string()))),
        ));
        let updated = db
            .update_row(
                "messages",
                id,
                &[("parts".to_string(), Value::Text(parts.to_string()))],
                predicate,
            )
            .map_err(|error| error.to_string())?;
        if updated {
            db.sync().map_err(|error| error.to_string())?;
        }
        Ok(updated)
    }

    /// Go: `SELECT parts FROM messages WHERE session_id = ?` (verification
    /// pass), streamed one row at a time.
    fn each_message_parts(
        &self,
        session_id: &str,
        visit: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        let db = self
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let columns: Vec<String> = vec!["parts".to_string()];
        let rows =
            Self::message_rows(&db, &columns, session_id).map_err(|error| error.to_string())?;
        drop(db);
        for row in rows {
            let Some(parts) = row.as_text("parts") else {
                continue;
            };
            visit(parts)?;
        }
        Ok(())
    }

    /// Go: `SELECT id FROM messages WHERE <controlEscapePredicate> LIMIT ?`.
    fn control_candidate_ids(&self, max_rows: i64) -> Result<Vec<String>, String> {
        let db = self
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let rows = db
            .select_rows("messages", &["id".to_string()], None, None, None)
            .map_err(|error| error.to_string())?;
        drop(db);
        Ok(rows
            .into_iter()
            .filter_map(|row| row.as_text("id").map(|text| text.to_string()))
            .filter(|id| {
                self.message_parts(id)
                    .ok()
                    .flatten()
                    .is_some_and(|parts| matches_control_escape_predicate(&parts))
            })
            .take(max_rows as usize)
            .collect())
    }

    /// Go: `SELECT id, LENGTH(parts) FROM messages WHERE session_id = ? ORDER
    /// BY created_at ASC`.
    fn message_sizes_oldest_first(&self, session_id: &str) -> Result<Vec<(String, i64)>, String> {
        let db = self
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let columns: Vec<String> = MESSAGES_COLUMNS.iter().map(|c| c.to_string()).collect();
        let rows =
            Self::message_rows(&db, &columns, session_id).map_err(|error| error.to_string())?;
        drop(db);
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let id = Self::id_of(&row);
                let parts = row.as_text("parts")?;
                Some((id, parts.len() as i64))
            })
            .collect())
    }

    /// Go: `DELETE FROM messages WHERE id = ?`.
    fn delete_message(&self, id: &str) -> Result<bool, String> {
        let mut db = self
            .db
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let deleted = db
            .delete_row("messages", id, None)
            .map_err(|error| error.to_string())?;
        if deleted {
            db.sync().map_err(|error| error.to_string())?;
        }
        Ok(deleted)
    }
}
