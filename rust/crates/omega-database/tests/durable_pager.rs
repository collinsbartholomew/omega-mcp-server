//! Hermetic integration tests for the SQLite pager (atomic sync, u16 cell
//! counts, row-size validation). All tests use temp dirs with unique names
//! and never touch the network or a developer machine.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Barrier, Mutex};

use omega_database::format::Value;
use omega_database::store::{Database, Predicate};

fn unique_id() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    nanos ^ COUNTER.fetch_add(1, Ordering::SeqCst)
}

/// A unique temp directory for one test; cleaned up on drop.
struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "omega-pager-{tag}-{}-{}",
            std::process::id(),
            unique_id()
        ));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn db_path(&self) -> PathBuf {
        self.path.join("test.db")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Open `db` at the temp path and attach `messages`-like table at root page 2.
fn open_test_db(dir: &TempDir) -> Database {
    Database::open_or_create(&dir.db_path()).unwrap()
}

fn create_messages_table(db: &mut Database) -> u32 {
    db.create_table(
        "messages",
        vec![
            "id".to_string(),
            "parts".to_string(),
            "created_at".to_string(),
        ],
        "id",
    )
    .unwrap()
}

#[test]
fn round_trip_insert_read_update_delete() {
    let dir = TempDir::new("roundtrip");
    let root_page = {
        let mut db = open_test_db(&dir);
        let root_page = create_messages_table(&mut db);

        db.insert_row(
            "messages",
            "m1",
            &[Value::Text("sess1".to_string()), Value::Integer(100)],
        )
        .unwrap();
        db.insert_row(
            "messages",
            "m2",
            &[Value::Text("sess1".to_string()), Value::Integer(200)],
        )
        .unwrap();

        // Read back via a predicate.
        let pred = Predicate::eq("parts", Value::Text("sess1".to_string()));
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

        // Update CAS.
        let updated = db
            .update_row(
                "messages",
                "m1",
                &[("parts".to_string(), Value::Text("edited".to_string()))],
                Some(&Predicate::eq("parts", Value::Text("sess1".to_string()))),
            )
            .unwrap();
        assert!(updated);

        // Delete.
        let deleted = db.delete_row("messages", "m2", None).unwrap();
        assert!(deleted);

        assert_eq!(db.count_rows("messages", None).unwrap(), 1);

        db.sync().unwrap();
        root_page
    };

    // Reopen and verify persistence.
    let mut db = open_test_db(&dir);
    db.attach_table(
        "messages",
        vec![
            "id".to_string(),
            "parts".to_string(),
            "created_at".to_string(),
        ],
        "id",
        root_page,
    )
    .unwrap();
    let rows = db.select_rows("messages", &[], None, None, None).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].as_text("id"), Some("m1"));
    assert_eq!(rows[0].as_text("parts"), Some("edited"));
}

#[test]
fn oversized_row_fails_cleanly_not_panic() {
    let dir = TempDir::new("oversized");
    let mut db = open_test_db(&dir);
    let root_page = create_messages_table(&mut db);
    // Commit the empty table so the file on disk is valid; only the oversized
    // insert remains uncommitted.
    db.sync().unwrap();

    // A single part far larger than one 4096-byte leaf page.
    let huge = "x".repeat(12_000);
    let err = db
        .insert_row("messages", "big", &[Value::Text(huge), Value::Integer(1)])
        .unwrap_err();

    // Must be a returned error, not a panic (the test reaching this line
    // proves the daemon did not crash).
    let msg = err.to_string();
    assert!(
        msg.contains("too large") || msg.contains("overflow"),
        "unexpected error message: {msg}"
    );

    // Nothing was written: reopen must show the row is absent.
    drop(db);
    let mut db = open_test_db(&dir);
    db.attach_table(
        "messages",
        vec![
            "id".to_string(),
            "parts".to_string(),
            "created_at".to_string(),
        ],
        "id",
        root_page,
    )
    .unwrap();
    assert_eq!(db.count_rows("messages", None).unwrap(), 0);
}

#[test]
fn many_cells_exceeding_one_page_are_rejected_cleanly() {
    let dir = TempDir::new("tablefull");
    let mut db = open_test_db(&dir);
    let root_page = create_messages_table(&mut db);
    // Commit the empty table so the file on disk is valid; only the rows
    // below remain uncommitted.
    db.sync().unwrap();

    // Insert tiny rows until the whole table no longer fits one page. With
    // this layout ~100 rows overflow; the whole point is that the failure is
    // a returned error, never a panic.
    let mut saw_overflow = false;
    for i in 0..350u32 {
        let key = format!("k{i:04}");
        let result = db.insert_row("messages", &key, &[Value::Null, Value::Integer(i as i64)]);
        match result {
            Ok(_) => {}
            Err(err) => {
                assert!(
                    err.to_string().contains("overflow") || err.to_string().contains("too large"),
                    "unexpected error message: {err}"
                );
                saw_overflow = true;
                break;
            }
        }
    }
    assert!(saw_overflow, "expected the table to overflow one page");

    // The error is clean: a fresh reopen shows whatever is on disk, and the
    // count must equal the in-memory commits that synced so far (none).
    drop(db);
    let mut db = open_test_db(&dir);
    db.attach_table(
        "messages",
        vec![
            "id".to_string(),
            "parts".to_string(),
            "created_at".to_string(),
        ],
        "id",
        root_page,
    )
    .unwrap();
    assert_eq!(db.count_rows("messages", None).unwrap(), 0);
}

#[test]
fn table_with_more_than_255_cells_survives_reopen() {
    let dir = TempDir::new("u16count");
    let root_page = {
        let mut db = open_test_db(&dir);
        let root_page = db
            .create_table("tiny", vec!["id".to_string(), "v".to_string()], "id")
            .unwrap();

        // 300 rows: comfortably beyond the 255-cell u8 truncation that the
        // old encoding produced. Each row is tiny so the whole table fits
        // one page.
        for i in 0..300u32 {
            db.insert_row("tiny", &format!("k{i:04}"), &[]).unwrap();
        }
        assert_eq!(db.count_rows("tiny", None).unwrap(), 300);
        db.sync().unwrap();
        root_page
    };

    let mut db = open_test_db(&dir);
    db.attach_table(
        "tiny",
        vec!["id".to_string(), "v".to_string()],
        "id",
        root_page,
    )
    .unwrap();
    assert_eq!(db.count_rows("tiny", None).unwrap(), 300);
    let rows = db.select_rows("tiny", &[], None, None, None).unwrap();
    assert_eq!(rows.len(), 300);
    // Spot-check the rows survived: keys through the middle of the range.
    assert!(rows.iter().any(|r| r.as_text("id") == Some("k0150")));
}

#[test]
fn reopen_after_sync_durability() {
    let dir = TempDir::new("durability");
    let root_page = {
        let mut db = open_test_db(&dir);
        let root_page = create_messages_table(&mut db);
        // Commit once and let the Database (and its file handle) drop.
        db.insert_row(
            "messages",
            "one",
            &[Value::Text("payload-one".to_string()), Value::Integer(1)],
        )
        .unwrap();
        db.insert_row(
            "messages",
            "two",
            &[Value::Text("payload-two".to_string()), Value::Integer(2)],
        )
        .unwrap();
        db.sync().unwrap();
        root_page
    };

    // Reopen: the data must have survived the drop.
    let mut db = open_test_db(&dir);
    db.attach_table(
        "messages",
        vec![
            "id".to_string(),
            "parts".to_string(),
            "created_at".to_string(),
        ],
        "id",
        root_page,
    )
    .unwrap();
    let rows = db.select_rows("messages", &[], None, None, None).unwrap();
    assert_eq!(rows.len(), 2);
    let one = rows
        .iter()
        .find(|r| r.as_text("id") == Some("one"))
        .unwrap();
    assert_eq!(one.as_text("parts"), Some("payload-one"));
    let two = rows
        .iter()
        .find(|r| r.as_text("id") == Some("two"))
        .unwrap();
    assert_eq!(two.as_text("parts"), Some("payload-two"));
}

#[test]
fn concurrent_reader_while_writer_syncs() {
    let dir = TempDir::new("concurrent");
    let db_path = dir.db_path();

    let root_page = {
        let mut db = open_test_db(&dir);
        let root_page = create_messages_table(&mut db);
        db.insert_row(
            "messages",
            "initial",
            &[Value::Text("seed".to_string()), Value::Integer(1)],
        )
        .unwrap();
        db.sync().unwrap();
        root_page
    };

    let initial = 1usize;

    let barrier = std::sync::Arc::new(Barrier::new(2));
    let done = std::sync::Arc::new(std::sync::Mutex::new(false));
    let reader_iterations = std::sync::Arc::new(Mutex::new(0usize));
    let reader_errors = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));

    let reader_handle = {
        let done = done.clone();
        let reader_iterations = reader_iterations.clone();
        let reader_errors = reader_errors.clone();
        let db_path = db_path.clone();
        let barrier = barrier.clone();
        std::thread::spawn(move || {
            barrier.wait();
            loop {
                if *done.lock().unwrap() {
                    break;
                }
                // Fresh open of the on-disk file every time; atomic renames
                // guarantee every open sees a complete, valid database.
                let mut db = match Database::open_or_create(&db_path) {
                    Ok(db) => db,
                    Err(e) => {
                        reader_errors.lock().unwrap().push(format!("open: {e}"));
                        continue;
                    }
                };
                match db.attach_table(
                    "messages",
                    vec![
                        "id".to_string(),
                        "parts".to_string(),
                        "created_at".to_string(),
                    ],
                    "id",
                    root_page,
                ) {
                    Ok(()) => match db.count_rows("messages", None) {
                        Ok(count) => {
                            assert!(
                                count >= initial as i64,
                                "reader saw {count} rows, expected at least {initial}"
                            );
                            *reader_iterations.lock().unwrap() += 1;
                        }
                        Err(e) => reader_errors.lock().unwrap().push(format!("count: {e}")),
                    },
                    Err(e) => reader_errors.lock().unwrap().push(format!("attach: {e}")),
                }
            }
        })
    };

    let mut writer = Database::open_or_create(&db_path).unwrap();
    writer
        .attach_table(
            "messages",
            vec![
                "id".to_string(),
                "parts".to_string(),
                "created_at".to_string(),
            ],
            "id",
            root_page,
        )
        .unwrap();
    barrier.wait();

    for i in 0..20 {
        writer
            .insert_row(
                "messages",
                &format!("w{i:02}"),
                &[Value::Text(format!("p{i}")), Value::Integer(i as i64)],
            )
            .unwrap();
        // One atomic commit per iteration, interleaved with the reader.
        writer.sync().unwrap();
    }

    *done.lock().unwrap() = true;
    reader_handle.join().unwrap();

    assert!(
        *reader_iterations.lock().unwrap() >= 1,
        "reader never completed one iteration"
    );
    assert!(
        reader_errors.lock().unwrap().is_empty(),
        "reader errors: {:?}",
        reader_errors.lock().unwrap()
    );
}
