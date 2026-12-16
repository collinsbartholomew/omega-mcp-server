//! Rust port of Go package `omega/internal/database`.
//!
//! This crate owns the Omega persistence layer: a pure-Rust SQLite
//! reader/writer for the Crush session database (the media fixer's store),
//! a migration runner that applies `omega/migrations/*.sql` in order, and the
//! store abstraction (`Database`, `Schema`) that the Go `database.Pool` and
//! `database.Schema` provided on top of pgx.
//!
//! ## std-only constraint
//! No external crates are used. SQLite compatibility is implemented by hand
//! in `src/format.rs` (varints, header, b-tree pages, records), `src/pager.rs`
//! (page-level read/write), and `src/store.rs` (row-level query layer).
//! `src/query.rs` covers the SQL shapes the media fixer actually runs
//! (see `omega/internal/autosvc/mediafix.go`).
//!
//! ## Go files absorbed
//! - `internal/database/pool.go`   → `Database`, `Config`, `Health`, `Close`
//! - `internal/database/schema.go` → `Schema::migrate`, required-table check
//!
//! ## What is NOT ported (and why)
//! - PostgreSQL / pgx: the Rust crate uses SQLite instead, matching the
//!   media fixer's actual driver (`modernc.org/sqlite`). The Go `database`
//!   package's pgx pool is a deployment concern, not a data model.
//! - Full SQL: only the query shapes in scope are supported. Arbitrary SQL is
//!   not parsed.
//! - WAL/journal, transactions with rollback, b-tree rebalancing: the media
//!   fixer's write pattern (compare-and-swap UPDATE, same-size-or-smaller
//!   payloads, occasional DELETE) is the target.

pub mod format;
pub(crate) mod migration;
pub(crate) mod pager;
pub mod store;

#[cfg(test)]
mod tests {
    use super::format::Value;
    use super::store::*;
    use std::path::Path;
    use std::process::Command;
    use std::sync::OnceLock;

    /// Whether the host has the `sqlite3` CLI at all.
    ///
    /// Several of this module's tests build a database with the CLI and then
    /// read it back through the port's own reader, which is the only way to
    /// prove the reader against a file the port did not write. Rule 26 keeps
    /// tests hermetic, so a host without the CLI must SKIP those tests rather
    /// than fail them: a missing tool is an environment fact, not a defect in
    /// the code under test, and a suite that only passes on the author's
    /// machine is skipped, not merged.
    fn sqlite3_available() -> bool {
        static PRESENT: OnceLock<bool> = OnceLock::new();
        *PRESENT.get_or_init(|| {
            Command::new("sqlite3")
                .arg("--version")
                .output()
                .map(|output| output.status.success())
                .unwrap_or(false)
        })
    }

    /// Run `sqlite3 <db> <sql>` and return stdout.
    fn sqlite3_cli(db_path: &str, sql: &str) -> Result<String, String> {
        let output = Command::new("sqlite3")
            .arg(db_path)
            .arg(sql)
            .output()
            .map_err(|e| format!("sqlite3 not found: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).into());
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    /// Create a sqlite3 CLI database with messages + sessions schema and seed data.
    /// Returns the db path.
    /// Create a sqlite3 CLI database with messages + sessions schema and seed
    /// data, or `None` when the host has no `sqlite3` CLI: the caller skips the
    /// test rather than failing it, because a missing tool is an environment
    /// fact and rule 26 keeps tests hermetic.
    fn create_sqlite3_db() -> Option<String> {
        if !sqlite3_available() {
            return None;
        }
        let path = std::env::temp_dir().join(format!("sqlite3-rt-{}.db", std::process::id()));
        let path_str = path.to_str().unwrap().to_string();
        let _ = std::fs::remove_file(&path);

        let schema = r#"
            CREATE TABLE messages (id TEXT PRIMARY KEY, session_id TEXT, role TEXT, parts TEXT, created_at INTEGER, updated_at INTEGER);
            CREATE TABLE sessions (id TEXT PRIMARY KEY, title TEXT, message_count INTEGER, created_at INTEGER);
        "#;
        sqlite3_cli(&path_str, schema).expect("create schema");

        // Insert seed data matching media fixer patterns
        sqlite3_cli(
            &path_str,
            "INSERT INTO sessions VALUES ('sess1', 'Session 1', 3, 1000);",
        )
        .unwrap();
        sqlite3_cli(
            &path_str,
            "INSERT INTO sessions VALUES ('sess2', 'Session 2', 1, 2000);",
        )
        .unwrap();
        sqlite3_cli(&path_str, "INSERT INTO messages VALUES ('m1', 'sess1', 'assistant', '{\"parts\":\"hello\"}', 100, 100);").unwrap();
        sqlite3_cli(&path_str, "INSERT INTO messages VALUES ('m2', 'sess1', 'assistant', '{\"parts\":\"world\"}', 200, 200);").unwrap();
        sqlite3_cli(&path_str, "INSERT INTO messages VALUES ('m3', 'sess2', 'assistant', '{\"parts\":\"foo\"}', 300, 300);").unwrap();
        Some(path_str)
    }

    #[test]
    fn insert_and_select() {
        let path = std::env::temp_dir().join(format!("omega-db-test-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);

        let mut db = Database::open_or_create(&path).unwrap();
        db.create_table(
            "messages",
            vec![
                "id".to_string(),
                "session_id".to_string(),
                "parts".to_string(),
                "created_at".to_string(),
            ],
            "id",
        )
        .unwrap();

        db.insert_row(
            "messages",
            "msg1",
            &[
                Value::Text("sess1".to_string()),
                Value::Text("hello".to_string()),
                Value::Integer(100),
            ],
        )
        .unwrap();
        db.insert_row(
            "messages",
            "msg2",
            &[
                Value::Text("sess1".to_string()),
                Value::Text("world".to_string()),
                Value::Integer(200),
            ],
        )
        .unwrap();

        let pred = Predicate::eq("session_id", Value::Text("sess1".to_string()));
        let rows = db
            .select_rows(
                "messages",
                &["id".to_string(), "parts".to_string()],
                Some(&pred),
                None,
                None,
            )
            .unwrap();
        assert_eq!(rows.len(), 2);

        // Count
        let count = db.count_rows("messages", Some(&pred)).unwrap();
        assert_eq!(count, 2);

        // Sum length
        let total = db.sum_length("messages", "parts", Some(&pred)).unwrap();
        assert_eq!(total, 10); // "hello" + "world"

        // Update CAS
        let updated = db
            .update_row(
                "messages",
                "msg1",
                &[("parts".to_string(), Value::Text("updated".to_string()))],
                Some(&Predicate::eq("parts", Value::Text("hello".to_string()))),
            )
            .unwrap();
        assert!(updated);

        let rows = db
            .select_rows(
                "messages",
                &["id".to_string(), "parts".to_string()],
                Some(&Predicate::eq("id", Value::Text("msg1".to_string()))),
                None,
                None,
            )
            .unwrap();
        assert_eq!(rows[0].as_text("parts"), Some("updated"));

        // Delete
        let deleted = db.delete_row("messages", "msg2", None).unwrap();
        assert!(deleted);

        let count = db.count_rows("messages", None).unwrap();
        assert_eq!(count, 1);

        db.sync().unwrap();
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn open_existing_database_persists() {
        let path = std::env::temp_dir().join(format!("omega-db-persist-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);

        let root_page = {
            let mut db = Database::open_or_create(&path).unwrap();
            let root_page = db
                .create_table(
                    "messages",
                    vec![
                        "id".to_string(),
                        "session_id".to_string(),
                        "parts".to_string(),
                    ],
                    "id",
                )
                .unwrap();
            db.insert_row(
                "messages",
                "msg1",
                &[
                    Value::Text("sess1".to_string()),
                    Value::Text("data".to_string()),
                ],
            )
            .unwrap();
            db.sync().unwrap();
            root_page
        };

        let mut db = Database::open_or_create(&path).unwrap();
        db.attach_table(
            "messages",
            vec![
                "id".to_string(),
                "session_id".to_string(),
                "parts".to_string(),
            ],
            "id",
            root_page,
        )
        .unwrap();
        let count = db.count_rows("messages", None).unwrap();
        assert_eq!(count, 1);

        let _ = std::fs::remove_file(&path);
    }

    // -----------------------------------------------------------------------
    // Round-trip against sqlite3 CLI (the "real system" data format)
    // -----------------------------------------------------------------------

    #[test]
    fn read_sqlite3_cli_database() {
        let Some(path) = create_sqlite3_db() else {
            eprintln!("skipped: sqlite3 CLI is not installed on this host");
            return;
        };

        // Our code: resolve the table from sqlite_schema, exactly as a
        // database created by another tool requires. The CLI allocates an
        // auto-index and (when auto-vacuum is on) a pointer-map page, so
        // `messages` is not necessarily page 2.
        let mut db = Database::open_or_create(Path::new(&path)).unwrap();
        let messages_root = db
            .find_table_root("messages")
            .unwrap()
            .expect("messages table root page");
        db.attach_table(
            "messages",
            vec![
                "id".to_string(),
                "session_id".to_string(),
                "role".to_string(),
                "parts".to_string(),
                "created_at".to_string(),
                "updated_at".to_string(),
            ],
            "id",
            messages_root,
        )
        .unwrap();

        // Read all messages
        let rows = db.select_rows("messages", &[], None, None, None).unwrap();
        assert_eq!(rows.len(), 3, "expected 3 messages from sqlite3 DB");

        // Verify specific rows
        let m1 = rows.iter().find(|r| r.as_text("id") == Some("m1")).unwrap();
        assert_eq!(m1.as_text("session_id"), Some("sess1"));
        assert_eq!(m1.as_text("parts"), Some("{\"parts\":\"hello\"}"));

        let m2 = rows.iter().find(|r| r.as_text("id") == Some("m2")).unwrap();
        assert_eq!(m2.as_text("session_id"), Some("sess1"));

        let m3 = rows.iter().find(|r| r.as_text("id") == Some("m3")).unwrap();
        assert_eq!(m3.as_text("session_id"), Some("sess2"));

        // Media fixer query: SELECT ... WHERE session_id = ? ORDER BY created_at ASC, id ASC
        let pred = Predicate::eq("session_id", Value::Text("sess1".to_string()));
        let sess1_rows = db
            .select_rows(
                "messages",
                &[
                    "id".to_string(),
                    "parts".to_string(),
                    "created_at".to_string(),
                ],
                Some(&pred),
                Some(&OrderBy {
                    column: "created_at".to_string(),
                    ascending: true,
                }),
                None,
            )
            .unwrap();
        assert_eq!(sess1_rows.len(), 2);
        assert_eq!(sess1_rows[0].as_text("id"), Some("m1"));
        assert_eq!(sess1_rows[1].as_text("id"), Some("m2"));

        // Session query: SELECT id, title, message_count FROM sessions ORDER BY created_at DESC
        let sessions_root = db
            .find_table_root("sessions")
            .unwrap()
            .expect("sessions table root page");
        db.attach_table(
            "sessions",
            vec![
                "id".to_string(),
                "title".to_string(),
                "message_count".to_string(),
                "created_at".to_string(),
            ],
            "id",
            sessions_root,
        )
        .unwrap();
        let sess_rows = db
            .select_rows(
                "sessions",
                &[
                    "id".to_string(),
                    "title".to_string(),
                    "message_count".to_string(),
                ],
                None,
                Some(&OrderBy {
                    column: "created_at".to_string(),
                    ascending: false,
                }),
                None,
            )
            .unwrap();
        assert_eq!(sess_rows.len(), 2);
        assert_eq!(sess_rows[0].as_text("id"), Some("sess2")); // created_at=2000 first (DESC)
        assert_eq!(sess_rows[1].as_text("id"), Some("sess1")); // created_at=1000 second

        // Aggregate: COUNT(*), MAX(rowid)
        let count = db.count_rows("messages", None).unwrap();
        assert_eq!(count, 3);
        let max_rowid = db.max_rowid("messages", None).unwrap();
        assert!(max_rowid >= 1);

        // Aggregate: SUM(LENGTH(parts))
        let pred = Predicate::eq("session_id", Value::Text("sess1".to_string()));
        let total = db.sum_length("messages", "parts", Some(&pred)).unwrap();
        // "{\"parts\":\"hello\"}" = 17 bytes, "{\"parts\":\"world\"}" = 17 bytes
        assert_eq!(total, 34);

        // UPDATE CAS: blank parts of m1
        let updated = db
            .update_row(
                "messages",
                "m1",
                &[("parts".to_string(), Value::Text("".to_string()))],
                Some(&Predicate::eq(
                    "parts",
                    Value::Text("{\"parts\":\"hello\"}".to_string()),
                )),
            )
            .unwrap();
        assert!(updated);

        // Verify the UPDATE via our Rust code (sqlite3 CLI cannot be used here
        // because the messages table was created with `id TEXT PRIMARY KEY`,
        // which gives sqlite3 CLI an auto-index that our Rust writer does not
        // maintain, so CLI reads of `WHERE id=...` would return stale data).
        let rust_rows = db
            .select_rows(
                "messages",
                &["parts".to_string()],
                Some(&Predicate::eq("id", Value::Text("m1".to_string()))),
                None,
                None,
            )
            .unwrap();
        assert_eq!(rust_rows.first().and_then(|r| r.as_text("parts")), Some(""));

        // DELETE: remove m2
        let deleted = db.delete_row("messages", "m2", None).unwrap();
        assert!(deleted);

        let count = db.count_rows("messages", None).unwrap();
        assert_eq!(count, 2);

        db.sync().unwrap();

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn write_then_read_via_sqlite3_cli() {
        let path = std::env::temp_dir().join(format!("omega-write-rt-{}.db", std::process::id()));
        let path_str = path.to_str().unwrap().to_string();
        let _ = std::fs::remove_file(&path);

        // Create schema via sqlite3 CLI (no PRIMARY KEY to avoid auto-index
        // complications; our Rust code uses "id" as the row key regardless).
        sqlite3_cli(
            &path_str,
            "CREATE TABLE messages (id TEXT, session_id TEXT, parts TEXT, created_at INTEGER, updated_at INTEGER);",
        )
        .expect("create schema");

        // Attach via our Rust code, resolving the root page from the schema
        // the CLI wrote rather than assuming page 2.
        let mut db = Database::open_or_create(Path::new(&path)).unwrap();
        let messages_root = db
            .find_table_root("messages")
            .unwrap()
            .expect("messages table root page");
        db.attach_table(
            "messages",
            vec![
                "id".to_string(),
                "session_id".to_string(),
                "parts".to_string(),
                "created_at".to_string(),
                "updated_at".to_string(),
            ],
            "id",
            messages_root,
        )
        .unwrap();

        // Insert via our Rust code
        db.insert_row(
            "messages",
            "rt1",
            &[
                Value::Text("sess1".to_string()),
                Value::Text("{\"media\":\"base64image\"}".to_string()),
                Value::Integer(1000),
                Value::Integer(1000),
            ],
        )
        .unwrap();
        db.insert_row(
            "messages",
            "rt2",
            &[
                Value::Text("sess1".to_string()),
                Value::Text("{\"media\":\"text\"}".to_string()),
                Value::Integer(2000),
                Value::Integer(2000),
            ],
        )
        .unwrap();
        db.sync().unwrap();

        // Read via sqlite3 CLI
        let out = sqlite3_cli(
            &path_str,
            "SELECT id, parts FROM messages WHERE session_id='sess1' ORDER BY created_at;",
        )
        .unwrap();
        let lines: Vec<&str> = out.trim().lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("rt1"));
        assert!(lines[0].contains("base64image"));
        assert!(lines[1].contains("rt2"));

        // Verify count via sqlite3 CLI
        let out = sqlite3_cli(&path_str, "SELECT COUNT(*) FROM messages;").unwrap();
        assert_eq!(out.trim(), "2");

        // Verify update via sqlite3 CLI after our CAS update
        let pred = Predicate::eq(
            "parts",
            Value::Text("{\"media\":\"base64image\"}".to_string()),
        );
        let updated = db
            .update_row(
                "messages",
                "rt1",
                &[("parts".to_string(), Value::Text("".to_string()))],
                Some(&pred),
            )
            .unwrap();
        assert!(updated);
        db.sync().unwrap();

        let out = sqlite3_cli(&path_str, "SELECT parts FROM messages WHERE id='rt1';").unwrap();
        assert_eq!(out.trim(), "");

        // Verify delete via sqlite3 CLI
        let deleted = db.delete_row("messages", "rt2", None).unwrap();
        assert!(deleted);
        db.sync().unwrap();

        let out = sqlite3_cli(&path_str, "SELECT COUNT(*) FROM messages;").unwrap();
        assert_eq!(out.trim(), "1");

        let _ = std::fs::remove_file(&path);
    }

    /// A table larger than one leaf page becomes an interior b-tree. Both the
    /// schema resolver and the row scan must walk every child, including the
    /// rightmost child stored in the page header rather than in a cell.
    #[test]
    fn reads_a_multi_level_sqlite3_table() {
        if !sqlite3_available() {
            eprintln!("skipped: sqlite3 CLI is not installed on this host");
            return;
        }
        let path = std::env::temp_dir().join(format!("sqlite3-big-{}.db", std::process::id()));
        let path_str = path.to_str().unwrap().to_string();
        let _ = std::fs::remove_file(&path);

        sqlite3_cli(
            &path_str,
            "CREATE TABLE messages (id TEXT, session_id TEXT, parts TEXT);",
        )
        .expect("create schema");
        sqlite3_cli(
            &path_str,
            "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c WHERE x < 400) \
             INSERT INTO messages SELECT 'm' || x, 'sess1', 'part-' || x FROM c;",
        )
        .expect("seed rows");

        let mut db = Database::open_or_create(Path::new(&path)).unwrap();
        let root = db
            .find_table_root("messages")
            .unwrap()
            .expect("messages table root page");
        db.attach_table(
            "messages",
            vec![
                "id".to_string(),
                "session_id".to_string(),
                "parts".to_string(),
            ],
            "id",
            root,
        )
        .unwrap();

        assert_eq!(db.count_rows("messages", None).unwrap(), 400);
        let rows = db
            .select_rows(
                "messages",
                &["id".to_string()],
                Some(&Predicate::eq("id", Value::Text("m400".to_string()))),
                None,
                None,
            )
            .unwrap();
        assert_eq!(rows.len(), 1, "the rightmost leaf must be visited");

        let _ = std::fs::remove_file(&path);
    }
}
