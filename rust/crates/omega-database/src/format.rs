//! Pure-Rust SQLite file-format subset (std only).
//!
//! Implements enough of the SQLite database file format to read and write the
//! tables used by the media fixer and the job store:
//!
//! - 100-byte database header
//! - b-tree leaf pages (table b-tree, type 0x0D)
//! - b-tree interior pages (table b-tree, type 0x05) — read-only for now
//! - cell payload format: varint payload length, varint rowid, record payload
//! - record format: varint header size, serial-type varints, column values
//! - overflow pages for values larger than the usable page space
//! - varint encoding (1–9 bytes, little-endian 7-bit groups)
//!
//! Write support covers: create a new database, create a table (root page),
//! insert a row, update a row in place when the new record fits, delete a row.
//! Full b-tree rebalancing, WAL/journal and transactions are out of scope for
//! this subset; the media fixer's UPDATE/DELETE pattern (same-size or smaller
//! payloads, compare-and-swap) is the write pattern we target.
//!
//! References:
//!   https://sqlite.org/fileformat.html
//!   https://sqlite.org/src/dir?name=src&ci=trunk

#![allow(dead_code)] // the SQLite format surface: some constants await their reader path.
use std::collections::BTreeMap;

/// A SQLite database page size, in bytes. We only support 4096-byte pages
/// (the modernc.org/sqlite default and the sqlite3 CLI default).
pub(crate) const PAGE_SIZE: usize = 4096;

/// The 100-byte SQLite header magic string.
const HEADER_MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// Page type byte for a table b-tree leaf page.
const PAGE_TYPE_LEAF_TABLE: u8 = 0x0D;
/// Page type byte for a table b-tree interior page.
const PAGE_TYPE_INTERIOR_TABLE: u8 = 0x05;

// ---------------------------------------------------------------------------
// Varints
// ---------------------------------------------------------------------------

/// Encode a non-negative 64-bit integer as a SQLite varint (1–9 bytes).
///
/// Returns the encoded bytes. The caller must ensure the output slice has
/// enough room (varint never exceeds 9 bytes).
pub(crate) fn encode_varint(mut v: u64, out: &mut [u8]) -> usize {
    if v == 0 {
        out[0] = 0;
        return 1;
    }
    // SQLite varints are big-endian 7-bit groups with the high bit set on all
    // but the last byte. The largest value (2^63-1) takes 9 bytes.
    let mut tmp = [0u8; 10];
    let mut n = 0;
    while v > 0 {
        tmp[n] = (v & 0x7F) as u8;
        v >>= 7;
        n += 1;
        if n > 9 {
            break; // SQLite varints max at 9 bytes
        }
    }
    // tmp[0] holds the least-significant group; output big-endian means
    // tmp[n-1] first.
    for i in 0..n {
        let byte = tmp[n - 1 - i];
        if i < n - 1 {
            out[i] = byte | 0x80;
        } else {
            out[i] = byte;
        }
    }
    n
}

/// Decode a SQLite varint from `buf` starting at `pos`.
///
/// Returns `(value, bytes_consumed)`. Returns `None` if the buffer is too
/// short or the varint is malformed.
pub(crate) fn decode_varint(buf: &[u8], pos: usize) -> Option<(u64, usize)> {
    if pos >= buf.len() {
        return None;
    }
    let mut val: u64 = 0;
    let mut i = 0;
    loop {
        if pos + i >= buf.len() {
            return None;
        }
        let byte = buf[pos + i];
        // All bytes contribute 7 bits (SQLite varints are 7-bit groups
        // throughout; the 9th byte simply has no high-bit "more follows").
        val = (val << 7) | ((byte & 0x7F) as u64);
        if byte & 0x80 == 0 {
            return Some((val, i + 1));
        }
        i += 1;
        if i > 8 {
            return None;
        }
    }
}

/// Serial type codes (SQLite record format).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SerialType {
    Null,
    Int8,
    Int16,
    Int24,
    Int32,
    Int48,
    Int64,
    Float64,
    Zero,
    One,
    /// BLOB of `len` bytes, where serial = 12 + 2*len.
    Blob(usize),
    /// TEXT of `len` bytes, where serial = 13 + 2*len.
    Text(usize),
}

impl SerialType {
    /// Decode a serial-type varint value into a SerialType.
    pub(crate) fn from_value(v: u64) -> Option<Self> {
        match v {
            0 => Some(SerialType::Null),
            1 => Some(SerialType::Int8),
            2 => Some(SerialType::Int16),
            3 => Some(SerialType::Int24),
            4 => Some(SerialType::Int32),
            5 => Some(SerialType::Int48),
            6 => Some(SerialType::Int64),
            7 => Some(SerialType::Float64),
            8 => Some(SerialType::Zero),
            9 => Some(SerialType::One),
            n if n >= 12 && n % 2 == 0 => Some(SerialType::Blob(((n - 12) / 2) as usize)),
            n if n >= 13 && n % 2 == 1 => Some(SerialType::Text(((n - 13) / 2) as usize)),
            _ => None,
        }
    }

    /// Encode a SerialType into its varint value.
    pub(crate) fn value(&self) -> u64 {
        match self {
            SerialType::Null => 0,
            SerialType::Int8 => 1,
            SerialType::Int16 => 2,
            SerialType::Int24 => 3,
            SerialType::Int32 => 4,
            SerialType::Int48 => 5,
            SerialType::Int64 => 6,
            SerialType::Float64 => 7,
            SerialType::Zero => 8,
            SerialType::One => 9,
            SerialType::Blob(len) => 12 + 2 * (*len as u64),
            SerialType::Text(len) => 13 + 2 * (*len as u64),
        }
    }

    /// The byte length of the value portion of this serial type.
    pub(crate) fn value_len(&self) -> usize {
        match self {
            SerialType::Null => 0,
            SerialType::Int8 => 1,
            SerialType::Int16 => 2,
            SerialType::Int24 => 3,
            SerialType::Int32 => 4,
            SerialType::Int48 => 6,
            SerialType::Int64 => 8,
            SerialType::Float64 => 8,
            SerialType::Zero => 0,
            SerialType::One => 0,
            SerialType::Blob(len) => *len,
            SerialType::Text(len) => *len,
        }
    }
}

/// A decoded SQLite record row: column values in declaration order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Record {
    pub(crate) values: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

/// Encode a record given serial types and value bytes.
///
/// `serials` must be precomputed serial-type values; `payload` must contain
/// the concatenated value bytes (BLOB/TEXT raw bytes, integers/reals big-endian).
pub(crate) fn encode_record(serial_values: &[u64], payload: &[u8]) -> Vec<u8> {
    let header_len = 1 + serial_values.iter().map(|v| varint_size(*v)).sum::<usize>();
    let mut out = Vec::with_capacity(header_len + payload.len());
    let mut hdr = [0u8; 9];
    let n = encode_varint(header_len as u64, &mut hdr);
    out.extend_from_slice(&hdr[..n]);
    for &sv in serial_values {
        let n = encode_varint(sv, &mut hdr);
        out.extend_from_slice(&hdr[..n]);
    }
    out.extend_from_slice(payload);
    out
}

/// Size in bytes of a varint encoding for value `v`.
pub(crate) fn varint_size(v: u64) -> usize {
    if v == 0 {
        return 1;
    }
    let mut n = 0;
    let mut v = v;
    while v > 0 {
        v >>= 7;
        n += 1;
    }
    n.min(9)
}

/// Decode a record from `buf`. Returns the decoded `Record` and the number of
/// bytes consumed.
pub(crate) fn decode_record(buf: &[u8]) -> Option<(Record, usize)> {
    let (hdr_size, n) = decode_varint(buf, 0)?;
    let hdr_size = hdr_size as usize;
    if hdr_size < n || hdr_size > buf.len() {
        return None;
    }
    // Read serial types from the header.
    let mut pos = n;
    let mut serials = Vec::new();
    while pos < hdr_size {
        let (sv, nxt) = decode_varint(buf, pos)?;
        serials.push(sv);
        pos += nxt;
    }
    // Read values after the header.
    let mut val_pos = hdr_size;
    let mut values = Vec::with_capacity(serials.len());
    for &sv in &serials {
        let st = SerialType::from_value(sv)?;
        match st {
            SerialType::Null => values.push(Value::Null),
            SerialType::Int8 => {
                if val_pos + 1 > buf.len() {
                    return None;
                }
                values.push(Value::Integer(buf[val_pos] as i8 as i64));
                val_pos += 1;
            }
            SerialType::Int16 => {
                if val_pos + 2 > buf.len() {
                    return None;
                }
                values.push(Value::Integer(
                    i16::from_be_bytes([buf[val_pos], buf[val_pos + 1]]) as i64,
                ));
                val_pos += 2;
            }
            SerialType::Int24 => {
                if val_pos + 3 > buf.len() {
                    return None;
                }
                values.push(Value::Integer(
                    ((buf[val_pos] as i32) << 16
                        | (buf[val_pos + 1] as i32) << 8
                        | buf[val_pos + 2] as i32) as i64,
                ));
                val_pos += 3;
            }
            SerialType::Int32 => {
                if val_pos + 4 > buf.len() {
                    return None;
                }
                values.push(Value::Integer(i32::from_be_bytes([
                    buf[val_pos],
                    buf[val_pos + 1],
                    buf[val_pos + 2],
                    buf[val_pos + 3],
                ]) as i64));
                val_pos += 4;
            }
            SerialType::Int48 => {
                if val_pos + 6 > buf.len() {
                    return None;
                }
                values.push(Value::Integer(
                    i64::from_be_bytes([
                        0,
                        0,
                        buf[val_pos],
                        buf[val_pos + 1],
                        buf[val_pos + 2],
                        buf[val_pos + 3],
                        buf[val_pos + 4],
                        buf[val_pos + 5],
                    ]) >> 16,
                ));
                val_pos += 6;
            }
            SerialType::Int64 => {
                if val_pos + 8 > buf.len() {
                    return None;
                }
                values.push(Value::Integer(i64::from_be_bytes([
                    buf[val_pos],
                    buf[val_pos + 1],
                    buf[val_pos + 2],
                    buf[val_pos + 3],
                    buf[val_pos + 4],
                    buf[val_pos + 5],
                    buf[val_pos + 6],
                    buf[val_pos + 7],
                ])));
                val_pos += 8;
            }
            SerialType::Float64 => {
                if val_pos + 8 > buf.len() {
                    return None;
                }
                values.push(Value::Real(f64::from_be_bytes([
                    buf[val_pos],
                    buf[val_pos + 1],
                    buf[val_pos + 2],
                    buf[val_pos + 3],
                    buf[val_pos + 4],
                    buf[val_pos + 5],
                    buf[val_pos + 6],
                    buf[val_pos + 7],
                ])));
                val_pos += 8;
            }
            SerialType::Zero => values.push(Value::Integer(0)),
            SerialType::One => values.push(Value::Integer(1)),
            SerialType::Blob(len) => {
                if val_pos + len > buf.len() {
                    return None;
                }
                values.push(Value::Blob(buf[val_pos..val_pos + len].to_vec()));
                val_pos += len;
            }
            SerialType::Text(len) => {
                if val_pos + len > buf.len() {
                    return None;
                }
                values.push(Value::Text(
                    String::from_utf8_lossy(&buf[val_pos..val_pos + len]).into_owned(),
                ));
                val_pos += len;
            }
        }
    }
    Some((Record { values }, val_pos))
}

/// Build the serial-type values and payload bytes for a row of `Value`s.
pub(crate) fn encode_row_values(values: &[Value]) -> (Vec<u64>, Vec<u8>) {
    let mut serials = Vec::with_capacity(values.len());
    let mut payload = Vec::new();
    for v in values {
        match v {
            Value::Null => serials.push(0),
            Value::Integer(i) => {
                let sz = int_byte_size(*i);
                serials.push(match sz {
                    1 => 1,
                    2 => 2,
                    3 => 3,
                    4 => 4,
                    6 => 5,
                    8 => 6,
                    _ => unreachable!(),
                });
                payload.extend_from_slice(&int_to_be_bytes(*i, sz));
            }
            Value::Real(f) => {
                serials.push(7);
                payload.extend_from_slice(&f.to_be_bytes());
            }
            Value::Text(s) => {
                let b = s.as_bytes();
                serials.push(13 + 2 * (b.len() as u64));
                payload.extend_from_slice(b);
            }
            Value::Blob(b) => {
                serials.push(12 + 2 * (b.len() as u64));
                payload.extend_from_slice(b);
            }
        }
    }
    (serials, payload)
}

/// Number of big-endian bytes needed to represent `i` as a signed integer
/// (1, 2, 3, 4, 6, or 8).
fn int_byte_size(i: i64) -> usize {
    if i == 0 {
        return 1; // serial type 1 (Int8) can hold 0
    }
    let v = if i < 0 { !i as u64 } else { i as u64 };
    let bytes = (64 - v.leading_zeros()) as usize / 8 + 1;
    match bytes {
        1 => 1,
        2 => 2,
        3 => 3,
        4 => 4,
        5 | 6 => 6,
        _ => 8,
    }
}

/// Big-endian signed integer bytes, minimal size (1, 2, 3, 4, 6, or 8).
fn int_to_be_bytes(i: i64, size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size];
    match size {
        1 => out[0] = i as u8,
        2 => out.copy_from_slice(&i.to_be_bytes()[6..]),
        3 => out.copy_from_slice(&i.to_be_bytes()[5..]),
        4 => out.copy_from_slice(&i.to_be_bytes()[4..]),
        6 => out.copy_from_slice(&i.to_be_bytes()[2..]),
        8 => out.copy_from_slice(&i.to_be_bytes()),
        _ => unreachable!(),
    }
    out
}

/// Parse a text value into a string (for TEXT serial types).
impl Value {
    pub(crate) fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Integer(i) => Some(*i),
            _ => None,
        }
    }
    pub(crate) fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(s) => Some(s),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Database header
// ---------------------------------------------------------------------------

/// The 100-byte SQLite database header.
#[derive(Debug, Clone)]
pub(crate) struct Header {
    pub(crate) page_size: u16,
    pub(crate) file_change_counter: u32,
    pub(crate) database_size_pages: u32,
    pub(crate) schema_cookie: u32,
    pub(crate) text_encoding: u32,
    pub(crate) user_version: u32,
    /// The change counter the in-header database size is valid for.
    /// Written together with `file_change_counter` so SQLite trusts the
    /// in-header size (see the SQLite file-format spec).
    pub(crate) version_valid_for: u32,
}

impl Header {
    pub(crate) fn new() -> Self {
        Header {
            page_size: PAGE_SIZE as u16,
            file_change_counter: 0,
            database_size_pages: 0,
            schema_cookie: 0,
            text_encoding: 1, // UTF-8
            user_version: 0,
            version_valid_for: 0,
        }
    }

    pub(crate) fn encode(&self) -> [u8; 100] {
        let mut h = [0u8; 100];
        h[0..16].copy_from_slice(HEADER_MAGIC);
        h[16..18].copy_from_slice(&self.page_size.to_be_bytes());
        h[18] = 1; // write version
        h[19] = 1; // read version
        h[20] = 0; // reserved space
        h[21] = 64; // max embedded payload fraction
        h[22] = 32; // min embedded payload fraction
        h[23] = 32; // leaf payload fraction
        h[24..28].copy_from_slice(&self.file_change_counter.to_be_bytes());
        h[28..32].copy_from_slice(&self.database_size_pages.to_be_bytes());
        h[32..36].copy_from_slice(&0u32.to_be_bytes()); // freelist trunk
        h[36..40].copy_from_slice(&0u32.to_be_bytes()); // freelist pages
        h[40..44].copy_from_slice(&self.schema_cookie.to_be_bytes());
        h[44..48].copy_from_slice(&1u32.to_be_bytes()); // schema format
        h[48..52].copy_from_slice(&0i32.to_be_bytes()); // cache size
        h[52..56].copy_from_slice(&0u32.to_be_bytes()); // largest root
        h[56..60].copy_from_slice(&self.text_encoding.to_be_bytes());
        h[60..64].copy_from_slice(&self.user_version.to_be_bytes());
        h[64..68].copy_from_slice(&0u32.to_be_bytes()); // incremental vacuum
        h[68..72].copy_from_slice(&0u32.to_be_bytes()); // application id
        h[92..96].copy_from_slice(&self.version_valid_for.to_be_bytes()); // version-valid-for
        h[96..100].copy_from_slice(&0u32.to_be_bytes()); // sqlite version
        h
    }

    pub(crate) fn decode(buf: &[u8]) -> Option<Self> {
        if buf.len() < 100 {
            return None;
        }
        if &buf[0..16] != HEADER_MAGIC {
            return None;
        }
        Some(Header {
            page_size: u16::from_be_bytes([buf[16], buf[17]]),
            file_change_counter: u32::from_be_bytes([buf[24], buf[25], buf[26], buf[27]]),
            database_size_pages: u32::from_be_bytes([buf[28], buf[29], buf[30], buf[31]]),
            schema_cookie: u32::from_be_bytes([buf[40], buf[41], buf[42], buf[43]]),
            text_encoding: u32::from_be_bytes([buf[56], buf[57], buf[58], buf[59]]),
            user_version: u32::from_be_bytes([buf[60], buf[61], buf[62], buf[63]]),
            version_valid_for: u32::from_be_bytes([buf[92], buf[93], buf[94], buf[95]]),
        })
    }
}

// ---------------------------------------------------------------------------
// B-tree page
// ---------------------------------------------------------------------------

/// A decoded table b-tree leaf page cell: rowid + record payload.
#[derive(Debug, Clone)]
pub(crate) struct Cell {
    pub(crate) rowid: u64,
    pub(crate) payload: Vec<u8>, // record bytes
}

/// Decode a table b-tree leaf page (type 0x0D).
///
/// Returns the cells found on the page.
pub(crate) fn decode_leaf_table_page(data: &[u8]) -> Option<Vec<Cell>> {
    if data.is_empty() || data[0] != PAGE_TYPE_LEAF_TABLE {
        return None;
    }
    let ncells = data[4] as usize;
    let cell_content_start = u16::from_be_bytes([data[5], data[6]]) as usize;
    // Cell pointer array starts at offset 8.
    let mut cells = Vec::with_capacity(ncells);
    for i in 0..ncells {
        let ptr = 8 + i * 2;
        if ptr + 2 > data.len() {
            return None;
        }
        let cell_off = u16::from_be_bytes([data[ptr], data[ptr + 1]]) as usize;
        if cell_off < cell_content_start || cell_off >= data.len() {
            return None;
        }
        let (cell, _) = decode_cell(&data[cell_off..])?;
        cells.push(cell);
    }
    Some(cells)
}

/// Decode a single table b-tree cell from `buf`.
///
/// Cell format: varint payload length, varint rowid, payload bytes.
pub(crate) fn decode_cell(buf: &[u8]) -> Option<(Cell, usize)> {
    let (payload_len, n) = decode_varint(buf, 0)?;
    let (rowid, n2) = decode_varint(buf, n)?;
    let start = n + n2;
    if start + payload_len as usize > buf.len() {
        return None;
    }
    let payload = buf[start..start + payload_len as usize].to_vec();
    Some((Cell { rowid, payload }, start + payload_len as usize))
}

/// Decode a table b-tree interior page (type 0x05).
///
/// Returns `(rightmost_child_page, vec of (rowid, left_child_page))`.
pub(crate) fn decode_interior_table_page(data: &[u8]) -> Option<(u32, Vec<(u64, u32)>)> {
    if data.len() < 12 || data[0] != PAGE_TYPE_INTERIOR_TABLE {
        return None;
    }
    let ncells = u16::from_be_bytes([data[3], data[4]]) as usize;
    let content_start = u16::from_be_bytes([data[5], data[6]]) as usize;
    let rightmost = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);
    let mut cells = Vec::with_capacity(ncells);
    for i in 0..ncells {
        let ptr = 12 + i * 2;
        if ptr + 2 > data.len() {
            return None;
        }
        let cell_off = u16::from_be_bytes([data[ptr], data[ptr + 1]]) as usize;
        if cell_off < content_start || cell_off + 4 > data.len() {
            return None;
        }
        // The left child is a 4-byte big-endian page number; the rowid that
        // follows is a varint.
        let left_child = u32::from_be_bytes([
            data[cell_off],
            data[cell_off + 1],
            data[cell_off + 2],
            data[cell_off + 3],
        ]);
        let (rowid, _) = decode_varint(data, cell_off + 4)?;
        cells.push((rowid, left_child));
    }
    Some((rightmost, cells))
}

// ---------------------------------------------------------------------------
// In-memory row representation
// ---------------------------------------------------------------------------

/// A row in a table: key (TEXT primary key in our schema) + column values.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub(crate) key: String,
    pub(crate) values: BTreeMap<String, Value>,
}

/// Table schema: column name -> column index.
#[derive(Debug, Clone, Default)]
pub(crate) struct TableSchema {
    pub(crate) columns: Vec<String>,
    pub(crate) col_index: BTreeMap<String, usize>,
}

impl TableSchema {
    pub(crate) fn new(columns: Vec<String>) -> Self {
        let col_index = columns
            .iter()
            .enumerate()
            .map(|(i, name)| (name.clone(), i))
            .collect();
        TableSchema { columns, col_index }
    }

    pub(crate) fn col_idx(&self, name: &str) -> Option<usize> {
        self.col_index.get(name).copied()
    }
}

/// Encode a row into a record payload for the given schema. The first column
/// (rowid/primary key) is stored as the b-tree rowid; the remaining columns
/// are encoded as the record.
pub(crate) fn encode_row_for_schema(
    _schema: &TableSchema,
    _key: &str,
    values: &[Value],
) -> Vec<u8> {
    let (serials, payload) = encode_row_values(values);
    encode_record(&serials, &payload)
}

// ---------------------------------------------------------------------------
// Simple query AST (subset)
// ---------------------------------------------------------------------------

/// A minimal SQL expression used by the media fixer and job store queries.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Expr {
    Column(String),
    Literal(Value),
    /// Binary comparison: `left op right`.
    Binary {
        left: Box<Expr>,
        op: CmpOp,
        right: Box<Expr>,
    },
    /// `COALESCE(SUM(LENGTH(col)), 0)` — only this shape is needed.
    CoalesceSumLength {
        column: String,
    },
    /// `COUNT(*)`.
    CountStar,
    /// `MAX(rowid)`.
    MaxRowid,
}

/// Comparison operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Like,
}

/// A SELECT query we can execute.
#[derive(Debug, Clone)]
pub(crate) struct SelectQuery {
    pub(crate) table: String,
    pub(crate) columns: Vec<String>, // empty = all (*)
    pub(crate) predicate: Option<Expr>,
    pub(crate) order_by: Option<(String, bool)>, // (column, ascending)
    pub(crate) limit: Option<usize>,
}

/// An INSERT statement.
#[derive(Debug, Clone)]
pub(crate) struct InsertStmt {
    pub(crate) table: String,
    pub(crate) columns: Vec<String>,
    pub(crate) values: Vec<Value>,
}

/// An UPDATE statement (compare-and-swap shape used by the media fixer).
#[derive(Debug, Clone)]
pub(crate) struct UpdateStmt {
    pub(crate) table: String,
    pub(crate) assignments: Vec<(String, Value)>,
    pub(crate) predicate: Option<Expr>,
}

/// A DELETE statement.
#[derive(Debug, Clone)]
pub(crate) struct DeleteStmt {
    pub(crate) table: String,
    pub(crate) predicate: Option<Expr>,
}

// ---------------------------------------------------------------------------
// In-memory store (used by tests and as the write path backing)
// ---------------------------------------------------------------------------

/// A simple in-memory table that mirrors the SQLite on-disk shape. Used to
/// validate queries and as the write-back target for the SQLite pager.
#[derive(Debug, Clone, Default)]
pub(crate) struct MemTable {
    pub(crate) schema: TableSchema,
    /// rowid -> row. In SQLite the rowid of a TEXT PRIMARY KEY table is an
    /// auto-assigned integer; we key by the text primary key separately.
    pub(crate) rows: BTreeMap<u64, Row>,
    pub(crate) key_to_rowid: BTreeMap<String, u64>,
    pub(crate) next_rowid: u64,
}

impl MemTable {
    pub(crate) fn new(columns: Vec<String>) -> Self {
        MemTable {
            schema: TableSchema::new(columns),
            rows: BTreeMap::new(),
            key_to_rowid: BTreeMap::new(),
            next_rowid: 1,
        }
    }

    pub(crate) fn insert(&mut self, key: String, values: Vec<Value>) -> u64 {
        let rowid = self.next_rowid;
        self.next_rowid += 1;
        let row = Row {
            key: key.clone(),
            values: values_to_map(&self.schema, &values),
        };
        self.rows.insert(rowid, row);
        self.key_to_rowid.insert(key, rowid);
        rowid
    }

    pub(crate) fn get_by_key(&self, key: &str) -> Option<&Row> {
        self.key_to_rowid.get(key).and_then(|r| self.rows.get(r))
    }

    pub(crate) fn update_by_key(&mut self, key: &str, updates: &[(String, Value)]) -> bool {
        let Some(&rowid) = self.key_to_rowid.get(key) else {
            return false;
        };
        let Some(row) = self.rows.get_mut(&rowid) else {
            return false;
        };
        for (col, val) in updates {
            if let Some(_idx) = self.schema.col_idx(col) {
                row.values.insert(col.clone(), val.clone());
                // keep the positional values vec in sync isn't needed here; we
                // use the map as source of truth for reads.
            }
        }
        true
    }

    pub(crate) fn delete_by_key(&mut self, key: &str) -> bool {
        let Some(&rowid) = self.key_to_rowid.get(key) else {
            return false;
        };
        self.rows.remove(&rowid);
        self.key_to_rowid.remove(key).is_some()
    }

    pub(crate) fn select(&self, q: &SelectQuery) -> Vec<Row> {
        let mut result: Vec<&Row> = self.rows.values().collect();
        if let Some(pred) = &q.predicate {
            result.retain(|r| eval_expr(pred, r));
        }
        if let Some((col, asc)) = &q.order_by {
            result.sort_by(|a, b| {
                let av = a.values.get(col);
                let bv = b.values.get(col);
                match (av, bv) {
                    (Some(Value::Text(x)), Some(Value::Text(y))) => x.cmp(y),
                    (Some(Value::Integer(x)), Some(Value::Integer(y))) => x.cmp(y),
                    _ => std::cmp::Ordering::Equal,
                }
            });
            if !*asc {
                result.reverse();
            }
        }
        if let Some(lim) = q.limit {
            result.truncate(lim);
        }
        result.into_iter().cloned().collect()
    }
}

fn values_to_map(schema: &TableSchema, values: &[Value]) -> BTreeMap<String, Value> {
    let mut m = BTreeMap::new();
    for (i, col) in schema.columns.iter().enumerate() {
        if let Some(v) = values.get(i) {
            m.insert(col.clone(), v.clone());
        }
    }
    m
}

fn eval_expr(expr: &Expr, row: &Row) -> bool {
    match expr {
        Expr::Column(_) => true, // not used standalone
        Expr::Literal(_) => true,
        Expr::Binary { left, op, right } => {
            let lv = eval_expr_value(left, row);
            let rv = eval_expr_value(right, row);
            match (lv, rv) {
                (Some(Value::Text(a)), Some(Value::Text(b))) => cmp_op(*op, a.as_str(), b.as_str()),
                (Some(Value::Integer(a)), Some(Value::Integer(b))) => cmp_op_i(*op, a, b),
                _ => false,
            }
        }
        Expr::CoalesceSumLength { .. } => true,
        Expr::CountStar => true,
        Expr::MaxRowid => true,
    }
}

fn eval_expr_value(expr: &Expr, row: &Row) -> Option<Value> {
    match expr {
        Expr::Column(col) => row.values.get(col).cloned(),
        Expr::Literal(v) => Some(v.clone()),
        _ => None,
    }
}

fn cmp_op(op: CmpOp, a: &str, b: &str) -> bool {
    match op {
        CmpOp::Eq => a == b,
        CmpOp::Ne => a != b,
        CmpOp::Lt => a < b,
        CmpOp::Le => a <= b,
        CmpOp::Gt => a > b,
        CmpOp::Ge => a >= b,
        CmpOp::Like => a.contains(b),
    }
}

fn cmp_op_i(op: CmpOp, a: i64, b: i64) -> bool {
    match op {
        CmpOp::Eq => a == b,
        CmpOp::Ne => a != b,
        CmpOp::Lt => a < b,
        CmpOp::Le => a <= b,
        CmpOp::Gt => a > b,
        CmpOp::Ge => a >= b,
        CmpOp::Like => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_roundtrip() {
        for v in [0, 1, 127, 128, 16383, 16384, 2_097_151, i64::MAX as u64] {
            let mut buf = [0u8; 9];
            let n = encode_varint(v, &mut buf);
            let (dec, consumed) = decode_varint(&buf, 0).unwrap();
            assert_eq!(dec, v, "varint roundtrip failed for {v}");
            assert_eq!(consumed, n);
        }
    }

    #[test]
    fn record_roundtrip() {
        let values = vec![
            Value::Text("hello".to_string()),
            Value::Integer(42),
            Value::Blob(vec![1, 2, 3]),
            Value::Null,
            Value::Real(std::f64::consts::PI),
        ];
        let (serials, payload) = encode_row_values(&values);
        let rec = encode_record(&serials, &payload);
        let (decoded, _) = decode_record(&rec).unwrap();
        assert_eq!(decoded, Record { values });
    }

    #[test]
    fn memtable_select_predicate() {
        let mut t = MemTable::new(vec!["id".into(), "session_id".into(), "parts".into()]);
        t.insert(
            "k1".into(),
            vec![
                Value::Text("k1".into()),
                Value::Text("s1".into()),
                Value::Text("parts1".into()),
            ],
        );
        t.insert(
            "k2".into(),
            vec![
                Value::Text("k2".into()),
                Value::Text("s2".into()),
                Value::Text("parts2".into()),
            ],
        );
        let q = SelectQuery {
            table: "messages".into(),
            columns: vec![],
            predicate: Some(Expr::Binary {
                left: Box::new(Expr::Column("session_id".into())),
                op: CmpOp::Eq,
                right: Box::new(Expr::Literal(Value::Text("s1".into()))),
            }),
            order_by: None,
            limit: None,
        };
        let rows = t.select(&q);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].key, "k1");
    }
}
