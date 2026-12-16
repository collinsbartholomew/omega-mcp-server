//! Store abstraction: `Database` and `Schema` ported from
//! `omega/internal/database` (pool.go, schema.go).
//!
//! The Go `database.Pool` wraps pgx (Postgres). The Rust port uses SQLite
//! instead, matching the media fixer's actual driver
//! (`modernc.org/sqlite`). The `Database` wraps the pager's b-tree tables
//! and provides row-level query methods that cover every SQL shape the media
//! fixer and the job store actually run (see `omega/internal/autosvc/mediafix.go`).
//!
//! Write pattern: all rows of a table are held in memory (`Table.rows`),
//! mutations update the in-memory map, and `write_root` persists the whole
//! leaf page back to the pager. This matches the media fixer's workload
//! (blanking base64 blobs only shrinks `parts`, compare-and-swap UPDATEs,
//! occasional DELETEs).

#![allow(dead_code)] // the storage subset: the predicate and row APIs land with the store work.
use crate::format::Value;
use crate::pager::{Pager, Table};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

// ---------------------------------------------------------------------------
// DataRow
// ---------------------------------------------------------------------------

/// A single row of data: column name -> value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DataRow {
    pub values: BTreeMap<String, Value>,
}

impl DataRow {
    pub fn new() -> Self {
        DataRow {
            values: BTreeMap::new(),
        }
    }

    pub fn get(&self, column: &str) -> Option<&Value> {
        self.values.get(column)
    }

    pub fn as_text(&self, column: &str) -> Option<&str> {
        self.values.get(column).and_then(|v| match v {
            Value::Text(s) => Some(s.as_str()),
            _ => None,
        })
    }

    pub fn as_i64(&self, column: &str) -> Option<i64> {
        self.values.get(column).and_then(|v| match v {
            Value::Integer(i) => Some(*i),
            _ => None,
        })
    }
}

// ---------------------------------------------------------------------------
// Query predicates
// ---------------------------------------------------------------------------

/// A query predicate: a boolean expression over row values.
#[derive(Debug, Clone)]
pub enum Predicate {
    /// `column = value`
    Eq { column: String, value: Value },
    /// `column <> value`
    Ne { column: String, value: Value },
    /// `column < value`
    Lt { column: String, value: Value },
    /// `column <= value`
    Le { column: String, value: Value },
    /// `column > value`
    Gt { column: String, value: Value },
    /// `column >= value`
    Ge { column: String, value: Value },
    /// `predicate AND predicate`
    And(Box<Predicate>, Box<Predicate>),
}

impl Predicate {
    pub fn eq(column: impl Into<String>, value: Value) -> Self {
        Predicate::Eq {
            column: column.into(),
            value,
        }
    }

    /// Evaluate the predicate against a row.
    pub(crate) fn eval(&self, row: &DataRow) -> bool {
        match self {
            Predicate::Eq { column, value } => match row.values.get(column) {
                Some(l) => values_eq(l, value),
                None => false,
            },
            Predicate::Ne { column, value } => match row.values.get(column) {
                Some(l) => !values_eq(l, value),
                None => true,
            },
            Predicate::Lt { column, value } => match (row.values.get(column), value) {
                (Some(Value::Integer(a)), Value::Integer(b)) => a < b,
                (Some(Value::Text(a)), Value::Text(b)) => a < b,
                _ => false,
            },
            Predicate::Le { column, value } => match (row.values.get(column), value) {
                (Some(Value::Integer(a)), Value::Integer(b)) => a <= b,
                (Some(Value::Text(a)), Value::Text(b)) => a <= b,
                _ => false,
            },
            Predicate::Gt { column, value } => match (row.values.get(column), value) {
                (Some(Value::Integer(a)), Value::Integer(b)) => a > b,
                (Some(Value::Text(a)), Value::Text(b)) => a > b,
                _ => false,
            },
            Predicate::Ge { column, value } => match (row.values.get(column), value) {
                (Some(Value::Integer(a)), Value::Integer(b)) => a >= b,
                (Some(Value::Text(a)), Value::Text(b)) => a >= b,
                _ => false,
            },
            Predicate::And(a, b) => a.eval(row) && b.eval(row),
        }
    }
}

fn values_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Integer(x), Value::Integer(y)) => x == y,
        (Value::Real(x), Value::Real(y)) => x == y,
        (Value::Text(x), Value::Text(y)) => x == y,
        (Value::Blob(x), Value::Blob(y)) => x == y,
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// OrderBy
// ---------------------------------------------------------------------------

/// `ORDER BY column ASC|DESC`.
#[derive(Debug, Clone)]
pub struct OrderBy {
    pub column: String,
    pub ascending: bool,
}

// ---------------------------------------------------------------------------
// TableInfo
// ---------------------------------------------------------------------------

/// Metadata for one table: schema, root page, in-memory rows.
pub struct TableInfo {
    pub columns: Vec<String>, // column names in declaration order
    pub key_col: String,      // primary key column name
    pub key_col_idx: usize,   // index of key column in columns
    pub root_page: u32,       // b-tree root page number
    pub(crate) rows: Table,   // in-memory rows
}

impl TableInfo {
    pub fn col_idx(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == name)
    }

    /// Build a DataRow from a stored row (key + positional values).
    pub(crate) fn to_data_row(&self, key: &str, values: &[Value]) -> DataRow {
        let mut row = DataRow::new();
        row.values
            .insert(self.key_col.clone(), Value::Text(key.to_string()));
        for (i, col) in self.columns.iter().enumerate() {
            if let Some(v) = values.get(i) {
                row.values.insert(col.clone(), v.clone());
            }
        }
        row
    }
}

// ---------------------------------------------------------------------------
// Database
// ---------------------------------------------------------------------------

/// The Database: wraps a Pager and table metadata.
///
/// All queries execute against in-memory tables; mutations are persisted by
/// rewriting the table's root b-tree page on `sync`.
pub struct Database {
    pager: Pager,
    tables: BTreeMap<String, TableInfo>,
}

impl Database {
    /// Open an existing database file, or create it if it does not exist.
    pub fn open_or_create(path: &Path) -> io::Result<Self> {
        let pager = Pager::open_or_create(path)?;
        Ok(Database {
            pager,
            tables: BTreeMap::new(),
        })
    }

    /// Find an existing table's b-tree root page from `sqlite_schema`.
    ///
    /// A database the `sqlite3` CLI or another writer created does not place
    /// its tables on predictable page numbers, so callers that did not create
    /// the table themselves must resolve its root page by name first. Returns
    /// `Ok(None)` when the table is absent.
    pub fn find_table_root(&mut self, name: &str) -> io::Result<Option<u32>> {
        self.pager.find_table_root(name)
    }

    /// Register an existing table (reads its rows from the b-tree root page).
    /// `key_col` is the name of the TEXT primary key column; `root_page` is
    /// the page the table's b-tree root was allocated on (returned by
    /// [`Database::create_table`] when the table was created).
    pub fn attach_table(
        &mut self,
        name: &str,
        columns: Vec<String>,
        key_col: &str,
        root_page: u32,
    ) -> io::Result<()> {
        let key_col_idx = columns.iter().position(|c| c == key_col).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("key column {key_col} not in schema"),
            )
        })?;

        let mut rows = Table::new();
        rows.read_from_root(&mut self.pager, root_page, key_col_idx)?;

        let info = TableInfo {
            columns,
            key_col: key_col.to_string(),
            key_col_idx,
            root_page,
            rows,
        };
        self.tables.insert(name.to_string(), info);
        Ok(())
    }

    /// Create a new empty table and attach it. Returns the root page number.
    pub fn create_table(
        &mut self,
        name: &str,
        columns: Vec<String>,
        key_col: &str,
    ) -> io::Result<u32> {
        let root_page = self.pager.create_empty_table()?;
        let key_col_idx = columns.iter().position(|c| c == key_col).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("key column {key_col} not in schema"),
            )
        })?;

        let info = TableInfo {
            columns,
            key_col: key_col.to_string(),
            key_col_idx,
            root_page,
            rows: Table::new(),
        };
        self.tables.insert(name.to_string(), info);
        Ok(root_page)
    }

    pub(crate) fn table(&self, name: &str) -> Option<&TableInfo> {
        self.tables.get(name)
    }

    pub(crate) fn table_mut(&mut self, name: &str) -> Option<&mut TableInfo> {
        self.tables.get_mut(name)
    }

    /// `SELECT columns FROM table WHERE predicate ORDER BY ... LIMIT ...`
    pub fn select_rows(
        &self,
        table: &str,
        columns: &[String], // empty = all columns
        predicate: Option<&Predicate>,
        order_by: Option<&OrderBy>,
        limit: Option<usize>,
    ) -> io::Result<Vec<DataRow>> {
        let info = self
            .tables
            .get(table)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("table {table}")))?;

        let mut result: Vec<DataRow> = info
            .rows
            .rows
            .values()
            .filter_map(|(key, values)| {
                let row = info.to_data_row(key, values);
                predicate.is_none_or(|p| p.eval(&row)).then_some(row)
            })
            .collect();

        // Order by
        if let Some(ob) = order_by {
            result.sort_by(|a, b| {
                let av = a.values.get(&ob.column);
                let bv = b.values.get(&ob.column);
                match (av, bv) {
                    (Some(Value::Text(x)), Some(Value::Text(y))) => x.cmp(y),
                    (Some(Value::Integer(x)), Some(Value::Integer(y))) => x.cmp(y),
                    _ => std::cmp::Ordering::Equal,
                }
            });
            if !ob.ascending {
                result.reverse();
            }
        }

        // Limit
        if let Some(lim) = limit {
            result.truncate(lim);
        }

        // Project columns
        if !columns.is_empty() {
            let projected: Vec<DataRow> = result
                .iter()
                .map(|row| {
                    let mut out = DataRow::new();
                    for col in columns {
                        if let Some(v) = row.values.get(col) {
                            out.values.insert(col.clone(), v.clone());
                        }
                    }
                    out
                })
                .collect();
            return Ok(projected);
        }

        Ok(result)
    }

    /// `INSERT INTO table (key_col, ...) VALUES (...)` — the key is the
    /// primary key; remaining values map to the non-key columns in order.
    pub fn insert_row(&mut self, table: &str, key: &str, values: &[Value]) -> io::Result<u64> {
        let info = self
            .tables
            .get_mut(table)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("table {table}")))?;

        // Build positional values in column order (key first).
        let mut positional = Vec::with_capacity(info.columns.len());
        let mut val_iter = values.iter();
        for col in &info.columns {
            if col == &info.key_col {
                positional.push(Value::Text(key.to_string()));
            } else {
                positional.push(val_iter.next().cloned().unwrap_or(Value::Null));
            }
        }

        let rowid = info.rows.rows.len() as u64 + 1;
        info.rows.rows.insert(rowid, (key.to_string(), positional));
        info.rows.key_to_rowid.insert(key.to_string(), rowid);

        // Persist
        info.rows
            .write_root(&mut self.pager, info.root_page, info.key_col_idx)?;
        Ok(rowid)
    }

    /// `UPDATE table SET assignments WHERE predicate` with compare-and-swap
    /// on the key: only update if the row exists and matches the predicate.
    /// Returns true if a row was updated.
    pub fn update_row(
        &mut self,
        table: &str,
        key: &str,
        assignments: &[(String, Value)],
        predicate: Option<&Predicate>,
    ) -> io::Result<bool> {
        let info = self
            .tables
            .get_mut(table)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("table {table}")))?;

        let Some(&rowid) = info.rows.key_to_rowid.get(key) else {
            return Ok(false);
        };

        // Clone the old values for predicate checking, and pre-compute column
        // indices for the assignments to avoid borrow conflicts.
        let old_values = info
            .rows
            .rows
            .get(&rowid)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "row missing"))?;
        let old_row = info.to_data_row(key, &old_values);
        if let Some(pred) = predicate
            && !pred.eval(&old_row)
        {
            return Ok(false);
        }

        let assignment_idxs: Vec<(usize, Value)> = assignments
            .iter()
            .filter_map(|(col, val)| info.col_idx(col).map(|idx| (idx, val.clone())))
            .collect();

        let Some(values) = info.rows.rows.get_mut(&rowid) else {
            return Ok(false);
        };
        for (idx, val) in assignment_idxs {
            values.1[idx] = val;
        }

        // Persist
        info.rows
            .write_root(&mut self.pager, info.root_page, info.key_col_idx)?;
        Ok(true)
    }

    /// `DELETE FROM table WHERE predicate` — delete the row with the given
    /// key if it matches the predicate. Returns true if a row was deleted.
    pub fn delete_row(
        &mut self,
        table: &str,
        key: &str,
        predicate: Option<&Predicate>,
    ) -> io::Result<bool> {
        let info = self
            .tables
            .get_mut(table)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("table {table}")))?;

        let Some(&rowid) = info.rows.key_to_rowid.get(key) else {
            return Ok(false);
        };

        let old_values = info.rows.rows.get(&rowid).map(|(_, v)| v.clone());
        let Some(values) = old_values else {
            return Ok(false);
        };
        let old_row = info.to_data_row(key, &values);
        if let Some(pred) = predicate
            && !pred.eval(&old_row)
        {
            return Ok(false);
        }

        info.rows.rows.remove(&rowid);
        info.rows.key_to_rowid.remove(key);

        // Persist
        info.rows
            .write_root(&mut self.pager, info.root_page, info.key_col_idx)?;
        Ok(true)
    }

    /// `SELECT COUNT(*) FROM table WHERE predicate`
    pub fn count_rows(&self, table: &str, predicate: Option<&Predicate>) -> io::Result<i64> {
        let info = self
            .tables
            .get(table)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("table {table}")))?;

        Ok(info
            .rows
            .rows
            .values()
            .filter_map(|(key, values)| {
                let row = info.to_data_row(key, values);
                predicate.is_none_or(|p| p.eval(&row)).then_some(())
            })
            .count() as i64)
    }

    /// `SELECT MAX(rowid) FROM table WHERE predicate`
    pub fn max_rowid(&self, table: &str, predicate: Option<&Predicate>) -> io::Result<i64> {
        let info = self
            .tables
            .get(table)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("table {table}")))?;

        Ok(info
            .rows
            .rows
            .keys()
            .filter(|rowid| {
                if let Some((_key, values)) = info.rows.rows.get(rowid) {
                    let row = info.to_data_row("", values);
                    predicate.is_none_or(|p| p.eval(&row))
                } else {
                    false
                }
            })
            .max()
            .map(|r| *r as i64)
            .unwrap_or(0))
    }

    /// `SELECT COALESCE(SUM(LENGTH(column)), 0) FROM table WHERE predicate`
    /// For TEXT values, LENGTH is the byte length; for others, 0.
    pub(crate) fn sum_length(
        &self,
        table: &str,
        column: &str,
        predicate: Option<&Predicate>,
    ) -> io::Result<i64> {
        let info = self
            .tables
            .get(table)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("table {table}")))?;

        let col_idx = info.col_idx(column).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, format!("column {column}"))
        })?;

        let mut total: i64 = 0;
        for (_key, values) in info.rows.rows.values() {
            let row = info.to_data_row("", values);
            if predicate.is_none_or(|p| p.eval(&row))
                && let Some(Value::Text(s)) = values.get(col_idx)
            {
                total += s.len() as i64;
            }
        }
        Ok(total)
    }

    /// Flush all dirty pages and the header to disk.
    pub fn sync(&mut self) -> io::Result<()> {
        self.pager.sync()
    }

    pub(crate) fn schema_cookie(&self) -> u32 {
        self.pager.schema_cookie()
    }

    pub(crate) fn set_schema_cookie(&mut self, cookie: u32) {
        self.pager.set_schema_cookie(cookie);
    }
}
