//! Migration runner ported from `omega/internal/database` (pool.go, schema.go).
//!
//! Reads `omega/migrations/*.sql` files in version order, applies pending ones,
//! and records them in a `schema_migrations` table.
//!
//! ## Seam documentation
//!
//! The Go migration files are PostgreSQL-flavored (pgx): they use `JSONB`,
//! `TIMESTAMPTZ`, `DO $$ ... $$` blocks, `ALTER TABLE`, `GIN` indexes, etc.
//! The Rust port uses SQLite instead of PostgreSQL, so the migration runner
//! only handles a subset:
//!
//! - `CREATE TABLE [IF NOT EXISTS] name (...)` — parsed to extract the table
//!   name and column names; types are ignored (SQLite is flexible). The first
//!   column marked `PRIMARY KEY` is used as the row key.
//! - Everything else (`CREATE INDEX`, `ALTER TABLE`, `DO $$ ... $$`, `UPDATE`,
//!   `CHECK` constraints, `GIN` indexes, etc.) is skipped with a log message.
//!
//! This is the documented seam between the Go Postgres schema and the Rust
//! SQLite store. Tables needed by the media fixer (`messages`, `sessions`) and
//! the job store (`generation_jobs`, `assets`, etc.) are created via
//! `CREATE TABLE` parsing; any migration-only constructs that don't parse are
//! skipped.

#![allow(dead_code)] // the migration parser surface.
use crate::format::Value;
use crate::store::Database;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

/// A single migration file: version, filename, and raw SQL content.
#[derive(Debug, Clone)]
pub(crate) struct MigrationFile {
    pub(crate) version: String,
    pub(crate) filename: String,
    pub(crate) content: String,
}

/// Read and sort migration files from a directory.
///
/// Files must end in `.sql`. The version is extracted from the filename
/// prefix before the first underscore (e.g. `001_initial_schema.sql` → `001`).
/// Returns an empty vec if the directory doesn't exist.
pub(crate) fn read_migration_files(dir: &Path) -> io::Result<Vec<MigrationFile>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }

    let mut files: Vec<MigrationFile> = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            continue;
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        if !name.ends_with(".sql") {
            continue;
        }

        let content = fs::read_to_string(&path)?;
        // Extract version: prefix before first underscore, or whole stem
        let stem = name.trim_end_matches(".sql");
        let version = stem.split('_').next().unwrap_or(stem).to_string();

        files.push(MigrationFile {
            version,
            filename: name,
            content,
        });
    }

    // Sort by version (string sort works for zero-padded numbers like 001, 002)
    files.sort_by(|a, b| a.version.cmp(&b.version));
    Ok(files)
}

/// Split raw SQL into individual statements at top-level `;` characters.
/// Handles `--` comments and `$$`-quoted dollar strings (for DO blocks).
fn split_sql_statements(sql: &str) -> Vec<String> {
    let mut stmts = Vec::new();
    let mut current = String::new();
    let mut chars = sql.chars().peekable();
    let mut in_dollar = false;
    let mut _dollar_tag: Option<String> = None;
    let mut line_comment = false;

    while let Some(&ch) = chars.peek() {
        if in_dollar {
            current.push(ch);
            chars.next();
            // Check for end of dollar tag: $tag$
            if ch == '$' {
                let mut tag = String::new();
                tag.push('$');
                let mut lookahead = chars.clone();
                while let Some(&c) = lookahead.peek() {
                    if c == '$' {
                        tag.push('$');
                        lookahead.next();
                        // Check if this matches the opening tag
                        // Simplified: just look for $$ to end
                        break;
                    } else {
                        tag.push(c);
                        lookahead.next();
                    }
                }
                // Very simplified: if we see $$, end the dollar quote
                if tag.ends_with("$$") {
                    in_dollar = false;
                    _dollar_tag = None;
                }
            }
            continue;
        }

        if line_comment {
            if ch == '\n' {
                line_comment = false;
                current.push(ch);
            }
            chars.next();
            continue;
        }

        if ch == '-' && chars.peek().is_some_and(|&c| c == '-') {
            current.push(ch);
            chars.next();
            if let Some(&c2) = chars.peek() {
                current.push(c2);
                chars.next();
            }
            line_comment = true;
            continue;
        }

        if ch == ';' {
            current.push(ch);
            chars.next();
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                stmts.push(current.clone());
            }
            current.clear();
            continue;
        }

        if ch == '$' {
            // Possible start of dollar-quoted string
            current.push(ch);
            chars.next();
            in_dollar = true;
            continue;
        }

        current.push(ch);
        chars.next();
    }

    let trimmed = current.trim();
    if !trimmed.is_empty() {
        stmts.push(current);
    }

    stmts
}

/// Extract the table name from a CREATE TABLE statement.
/// Returns `Some(table_name)` or `None`.
fn parse_create_table_table_name(stmt: &str) -> Option<String> {
    let s = stmt.trim();
    let lower = s.to_lowercase();
    let start = lower.find("create table")?;
    let mut after = &s[start + "create table".len()..];
    after = after.trim_start();

    // Strip optional "IF NOT EXISTS" (case-insensitive)
    if lower[start..].starts_with("create table if not exists") {
        after = after
            .strip_prefix("IF NOT EXISTS")
            .or_else(|| after.strip_prefix("If Not Exists"))
            .or_else(|| after.strip_prefix("if not exists"))
            .unwrap_or(after);
        after = after.trim_start();
    }

    // Table name is the first word before `(` or whitespace
    let end = after
        .find('(')
        .or_else(|| after.find(|c: char| c.is_whitespace()))
        .unwrap_or(after.len());
    let name = after[..end].trim();
    let name = name.trim_end_matches(';').trim().trim_matches('"');
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// Parse column definitions from a CREATE TABLE statement's parenthesized list.
/// Returns (column_names, primary_key_column_name).
fn parse_create_table_columns(stmt: &str) -> Option<(Vec<String>, Option<String>)> {
    let s = stmt.trim();
    let open = s.find('(')?;
    let close = s.rfind(')')?;
    let inner = &s[open + 1..close];

    // Split by commas at the top level (not inside nested parens)
    let mut columns = Vec::new();
    let mut primary_key = None;
    let mut depth = 0;
    let mut current = String::new();

    for ch in inner.chars() {
        match ch {
            '(' => {
                depth += 1;
                current.push(ch);
            }
            ')' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => {
                let col_def = current.trim();
                if !col_def.is_empty()
                    && let Some((name, is_pk)) = parse_column_def(col_def)
                {
                    columns.push(name.clone());
                    if is_pk {
                        primary_key = Some(name);
                    }
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    // Last column definition
    let col_def = current.trim();
    if !col_def.is_empty()
        && let Some((name, is_pk)) = parse_column_def(col_def)
    {
        columns.push(name.clone());
        if is_pk {
            primary_key = Some(name);
        }
    }

    if columns.is_empty() {
        None
    } else {
        Some((columns, primary_key))
    }
}

/// Parse a single column definition. Returns (column_name, is_primary_key).
fn parse_column_def(col_def: &str) -> Option<(String, bool)> {
    // Column name is the first word
    let name_end = col_def
        .find(|c: char| c.is_whitespace() || c == ',' || c == '(')
        .unwrap_or(col_def.len());
    let name = col_def[..name_end].trim().trim_matches('"');
    if name.is_empty() || name.to_lowercase() == "constraint" {
        return None;
    }

    // Check for PRIMARY KEY constraint (inline or separate)
    let upper = col_def.to_uppercase();
    let is_pk = upper.contains("PRIMARY KEY");

    Some((name.to_string(), is_pk))
}

/// Apply a single CREATE TABLE statement to the database.
fn apply_create_table(db: &mut Database, stmt: &str) -> io::Result<()> {
    let table_name = match parse_create_table_table_name(stmt) {
        Some(n) => n,
        None => return Ok(()),
    };

    let (columns, primary_key) = match parse_create_table_columns(stmt) {
        Some(c) => c,
        None => return Ok(()),
    };

    let key_col = primary_key.unwrap_or_else(|| columns[0].clone());

    // Check if table already exists
    if db.table(&table_name).is_some() {
        return Ok(());
    }

    db.create_table(&table_name, columns, &key_col)?;
    Ok(())
}

/// Run all pending migrations against the database.
///
/// Creates the `schema_migrations` table if needed, reads migration files from
/// `migrations_dir`, and applies any not yet recorded. Only `CREATE TABLE`
/// statements are executed; all other statement types are skipped.
pub(crate) fn run_migrations(db: &mut Database, migrations_dir: &Path) -> io::Result<()> {
    // Ensure schema_migrations table exists
    db.create_table(
        "schema_migrations",
        vec!["version".to_string(), "applied_at".to_string()],
        "version",
    )?;

    // Get already-applied versions
    let mut applied: BTreeMap<String, bool> = BTreeMap::new();
    if let Ok(rows) = db.select_rows(
        "schema_migrations",
        &["version".to_string()],
        None,
        None,
        None,
    ) {
        for row in rows {
            if let Some(v) = row.as_text("version") {
                applied.insert(v.to_string(), true);
            }
        }
    }

    let files = read_migration_files(migrations_dir)?;
    for mf in files {
        if applied.contains_key(&mf.version) {
            continue;
        }

        // Split and execute statements
        let statements = split_sql_statements(&mf.content);
        for stmt in &statements {
            let trimmed = stmt.trim();
            let lower = trimmed.to_lowercase();
            if lower.starts_with("create table") {
                if let Err(e) = apply_create_table(db, trimmed) {
                    eprintln!(
                        "warning: failed to apply CREATE TABLE in migration {}: {}",
                        mf.version, e
                    );
                }
            } else {
                // Skip non-CREATE TABLE statements (indexes, ALTER TABLE, etc.)
                // Log a debug message for the seam
                let first_word = trimmed.split_whitespace().next().unwrap_or("");
                eprintln!(
                    "debug: migration {} skipping statement type: {}",
                    mf.version, first_word
                );
            }
        }

        // Record the migration as applied
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        db.insert_row(
            "schema_migrations",
            &mf.version,
            &[Value::Text(mf.version.clone()), Value::Integer(now as i64)],
        )?;

        db.sync()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_sql_statements_basic() {
        let sql = "CREATE TABLE foo (id TEXT); CREATE TABLE bar (name TEXT);";
        let stmts = split_sql_statements(sql);
        assert_eq!(stmts.len(), 2);
        assert!(stmts[0].contains("CREATE TABLE foo"));
        assert!(stmts[1].contains("CREATE TABLE bar"));
    }

    #[test]
    fn split_sql_statements_ignores_semicolons_in_comments() {
        let sql =
            "CREATE TABLE foo (id TEXT); -- comment with ; inside\nCREATE TABLE bar (name TEXT);";
        let stmts = split_sql_statements(sql);
        assert_eq!(stmts.len(), 2);
    }

    #[test]
    fn parse_table_name() {
        let stmt = "CREATE TABLE IF NOT EXISTS generation_jobs (id TEXT PRIMARY KEY)";
        let name = parse_create_table_table_name(stmt).unwrap();
        assert_eq!(name, "generation_jobs");

        let stmt2 = "CREATE TABLE assets (id TEXT, job_id TEXT)";
        let name2 = parse_create_table_table_name(stmt2).unwrap();
        assert_eq!(name2, "assets");
    }

    #[test]
    fn parse_columns_and_pk() {
        let stmt = "CREATE TABLE messages (id TEXT PRIMARY KEY, session_id TEXT, parts TEXT)";
        let (cols, pk) = parse_create_table_columns(stmt).unwrap();
        assert_eq!(cols, vec!["id", "session_id", "parts"]);
        assert_eq!(pk, Some("id".to_string()));
    }

    #[test]
    fn parse_columns_no_pk() {
        let stmt = "CREATE TABLE foo (a TEXT, b INTEGER)";
        let (cols, pk) = parse_create_table_columns(stmt).unwrap();
        assert_eq!(cols, vec!["a", "b"]);
        assert_eq!(pk, None);
    }

    #[test]
    fn parse_column_def_skips_constraint() {
        let stmt = "CONSTRAINT fk_job FOREIGN KEY (job_id) REFERENCES jobs(id)";
        assert!(parse_column_def(stmt).is_none());
    }

    #[test]
    fn read_migration_files_nonexistent_dir() {
        let dir = std::path::Path::new("/tmp/nonexistent-migrations-dir-xyz");
        let files = read_migration_files(dir).unwrap();
        assert!(files.is_empty());
    }
}
