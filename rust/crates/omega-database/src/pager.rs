//! Page-level read/write for a SQLite database file.
//!
//! The `Pager` owns a database file on disk and reads/writes 4096-byte pages.
//! Only table b-tree leaf pages (type 0x0D) are written; interior pages
//! (type 0x05) can be read but the subset targets single-level trees (one
//! root leaf page per table), which is exactly what `CREATE TABLE` without
//! many rows produces.
//!
//! Write strategy: pages are rewritten to a whole new file image, then the
//! image is committed atomically (see [`Pager::sync`]). A whole leaf page is
//! re-encoded whenever its cell set changes. Records that would not fit on
//! one leaf page are rejected with a returned error, never a panic. This
//! matches the media fixer's write pattern (blanking base64 blobs only
//! shrinks `parts`) and the initial load, which always fits.
//!
//! # Durability
//!
//! [`Pager::sync`] is one atomic commit: it rebuilds the complete file image
//! (every page in `1..=db_size`), writes it to a sibling temp file,
//! `sync_all()`s it, atomically `rename()`s it over the database path, and
//! then `sync_all()`s the parent directory. A crash after `sync` returns
//! never leaves a torn or lost page, and a crash mid-sync leaves the
//! pre-sync file untouched (the temp file may linger and is overwritten on
//! the next sync). An in-place page rewrite (the previous strategy) cannot
//! offer this, so pages are never rewritten in place anymore.
//!
//! # Row-size validation (why no overflow pages)
//!
//! `store.rs` keeps every row of a table in memory and rewrites the whole
//! root leaf page on every insert/update/delete — the whole table is one
//! leaf page, never an incremental b-tree with interior pages. Overflow pages
//! and interior b-tree splits cannot be implemented inside this file: they
//! need the store to stop rewriting the whole page per mutation and to read
//! overflow chains, which would mean rewriting `store.rs` (outside this
//! milestone). The whole-page fit check in [`encode_leaf_table_page`] and the
//! per-row limit in [`Table::write_root`] therefore reject oversized rows
//! with a returned error, which is the correct behaviour for this design:
//! the daemon's own writes (compare-and-swap `parts` blanking, small session
//! rows) are all well under the limit.

#![allow(dead_code)] // the SQLite pager surface: some pieces are only used by the tests.
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

use crate::format::{
    Header, PAGE_SIZE, Value, decode_cell, decode_varint, encode_record, encode_varint,
};

// ---------------------------------------------------------------------------
// Row-size validation
// ---------------------------------------------------------------------------

/// Largest serialized record a single row's cell may hold. A single cell
/// must fit inside one 4096-byte leaf page (this subset writes the whole
/// table as one page, and `store.rs` keeps every row in memory and re-encodes
/// the page on every mutation), so a row bigger than one page can never be
/// stored. The limit below is derived from the page layout (header 8 bytes,
/// pointer slot 2 bytes, and the varint framing of `encode_cell`) with
/// generous margin; the exact per-page fit check in
/// [`encode_leaf_table_page`] remains the authority for multi-row tables.
///
/// See the module documentation for why overflow pages are not implemented.
pub(crate) const MAX_RECORD_BYTES: usize = PAGE_SIZE - 32;

// ---------------------------------------------------------------------------
// Pager
// ---------------------------------------------------------------------------

/// A page number (1-based, as SQLite numbers pages).
pub(crate) type PageNo = u32;

/// The Pager: owns the database file and caches pages in memory.
pub(crate) struct Pager {
    /// The database file (read/write).
    file: File,
    /// The path of the database file (kept so [`Pager::sync`] can atomically
    /// replace it).
    path: PathBuf,
    /// Dirty pages awaiting flush: page number -> page contents.
    dirty: BTreeMap<PageNo, Vec<u8>>,
    /// The database header (decoded from page 1).
    header: Header,
    /// Total pages in the file (from the header).
    db_size: PageNo,
    /// Whether the in-memory header must be re-encoded into page 1 at commit.
    header_dirty: bool,
}

impl Pager {
    /// Open an existing database file, or create it if it does not exist.
    pub(crate) fn open_or_create(path: &std::path::Path) -> std::io::Result<Self> {
        let exists = path.exists();
        let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;

        let mut pager = Pager {
            file,
            path: path.to_path_buf(),
            dirty: BTreeMap::new(),
            header: Header::new(),
            db_size: 1,
            header_dirty: false,
        };

        // A zero-byte file is the torn state left by a process that died
        // between a write and its commit (`sync` is atomic, so this can only
        // happen before the very first commit). Reinitialize it rather than
        // fail the open.
        if exists && file_size == 0 {
            let mut header_page = pager.header.encode().to_vec();
            header_page.resize(PAGE_SIZE, 0);
            pager.write_page(1, header_page);
            pager.db_size = 1;
        } else if exists {
            pager.read_header()?;
        } else {
            // Create a fresh database: write page 1 with the header, padded
            // to a full page, no table root pages yet.
            let mut header_page = pager.header.encode().to_vec();
            header_page.resize(PAGE_SIZE, 0);
            pager.write_page(1, header_page);
            pager.db_size = 1;
        }

        Ok(pager)
    }

    fn read_header(&mut self) -> std::io::Result<()> {
        let mut buf = [0u8; PAGE_SIZE];
        self.file.seek(SeekFrom::Start(0))?;
        self.file.read_exact(&mut buf)?;
        self.header = Header::decode(&buf).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidData, "not a SQLite database")
        })?;
        self.db_size = self.header.database_size_pages.max(1);
        Ok(())
    }

    /// Find a table's b-tree root page by reading `sqlite_schema` on page 1.
    ///
    /// Databases created by the `sqlite3` CLI allocate root pages
    /// dynamically: an index, a `sqlite_sequence` table or an auto-vacuum
    /// pointer-map page can sit between the tables, so a caller must never
    /// assume that `messages` is on page 2 and `sessions` on page 3. The
    /// schema itself is a table b-tree whose header starts at byte 100 on
    /// page 1; its records are `(type, name, tbl_name, rootpage, sql)`.
    pub(crate) fn find_table_root(&mut self, table: &str) -> std::io::Result<Option<PageNo>> {
        let page = self.read_page(1)?;
        if page.len() < 100 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "page 1 is shorter than the database header",
            ));
        }
        self.find_table_in_schema(&page, 100, table, 0)
    }

    fn find_table_in_schema(
        &mut self,
        data: &[u8],
        base: usize,
        table: &str,
        depth: usize,
    ) -> std::io::Result<Option<PageNo>> {
        if depth > 64 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "sqlite_schema b-tree is too deep",
            ));
        }
        match data.get(base).copied() {
            Some(0x0D) => {
                let rows = decode_leaf_page_at(data, base).ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "bad sqlite_schema leaf page",
                    )
                })?;
                for (_rowid, payload) in rows {
                    let Some(values) = decode_record_values(&payload) else {
                        continue;
                    };
                    let is_table =
                        matches!(values.first(), Some(Value::Text(kind)) if kind == "table");
                    let is_named =
                        matches!(values.get(1), Some(Value::Text(name)) if name == table);
                    if is_table && is_named {
                        if let Some(Value::Integer(root)) = values.get(3) {
                            if *root > 0 && *root <= u32::MAX as i64 {
                                return Ok(Some(*root as PageNo));
                            }
                        }
                    }
                }
                Ok(None)
            }
            Some(0x05) => {
                let (rightmost, cells) = decode_interior_page_at(data, base).ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "bad sqlite_schema interior page",
                    )
                })?;
                for (_rowid, child_page) in cells {
                    let child_data = self.read_page(child_page)?;
                    if let Some(root) =
                        self.find_table_in_schema(&child_data, 0, table, depth + 1)?
                    {
                        return Ok(Some(root));
                    }
                }
                let right_data = self.read_page(rightmost)?;
                self.find_table_in_schema(&right_data, 0, table, depth + 1)
            }
            Some(0x00) => Ok(None),
            _ => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "unknown sqlite_schema page type",
            )),
        }
    }

    /// Read a page from the dirty set or disk. Clean pages are not cached
    /// beyond a single read (this subset is small enough that re-reading is
    /// fine).
    pub(crate) fn read_page(&mut self, page_no: PageNo) -> std::io::Result<Vec<u8>> {
        if let Some(dirty) = self.dirty.get(&page_no) {
            return Ok(dirty.clone());
        }
        if page_no < 1 || page_no > self.db_size {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("page {page_no} out of range (1..={})", self.db_size),
            ));
        }
        let mut buf = vec![0u8; PAGE_SIZE];
        self.file
            .seek(SeekFrom::Start(((page_no as u64) - 1) * PAGE_SIZE as u64))?;
        self.file.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// Mark a page as dirty (to be written on `sync`).
    pub(crate) fn write_page(&mut self, page_no: PageNo, data: Vec<u8>) {
        assert_eq!(data.len(), PAGE_SIZE, "page must be {PAGE_SIZE} bytes");
        self.dirty.insert(page_no, data);
    }

    /// Allocate a new page, extending the database.
    pub(crate) fn allocate_page(&mut self) -> PageNo {
        self.db_size += 1;
        self.header_dirty = true;
        self.db_size
    }

    /// Flush all dirty pages and the header to disk as one atomic commit.
    ///
    /// Builds the complete new file image in memory, writes it to a sibling
    /// temp file, `sync_all()`s it, atomically `rename()`s it over the
    /// database path, and `sync_all()`s the parent directory (so a growing
    /// file and the rename itself survive a power loss). The pre-sync file is
    /// never touched until the rename, so a crash mid-sync leaves the pre-sync
    /// state untouched and never a torn or half-written page. On failure the
    /// temp file is removed and the dirty pages are preserved so the caller
    /// can retry.
    pub(crate) fn sync(&mut self) -> std::io::Result<()> {
        if self.dirty.is_empty() && !self.header_dirty {
            // Nothing was written since the last commit.
            return Ok(());
        }

        // Bump the change counter and record the size in the header. Only
        // these four fields differ from the on-disk header; all other
        // header bytes (including schema content in page 1) are preserved
        // exactly as they were.
        self.header.file_change_counter = self.header.file_change_counter.wrapping_add(1);
        self.header.version_valid_for = self.header.file_change_counter;
        self.header.database_size_pages = self.db_size;

        // Build the complete file image in memory.
        let mut pages: Vec<Vec<u8>> = Vec::with_capacity(self.db_size as usize);
        for page_no in 1..=self.db_size {
            let mut page = self.read_page(page_no)?;
            debug_assert_eq!(page.len(), PAGE_SIZE);
            if page_no == 1 {
                patch_page_1_header(&mut page, &self.header);
            }
            pages.push(page);
        }

        // Sibling temp file in the same directory: rename is atomic there.
        let mut tmp_name = self.path.as_os_str().to_owned();
        tmp_name.push(format!(".tmp-{}", std::process::id()));
        let tmp_path = PathBuf::from(tmp_name);

        let image_result: std::io::Result<()> = (|| {
            {
                let mut tmp = File::create(&tmp_path)?;
                // Carry over the original file's permissions.
                if let Ok(meta) = std::fs::metadata(&self.path) {
                    let _ = std::fs::set_permissions(&tmp_path, meta.permissions());
                }
                for page in &pages {
                    tmp.write_all(page)?;
                }
                tmp.sync_all()?;
            }
            // Atomic commit.
            std::fs::rename(&tmp_path, &self.path)?;
            // Durability: the rename itself must survive a power loss.
            if let Some(parent) = self.path.parent()
                && parent.is_dir()
            {
                File::open(parent)?.sync_all()?;
            }
            Ok(())
        })();

        if image_result.is_err() {
            // Best effort: remove the temp file, keep the dirty pages so the
            // caller can retry (the pre-sync file is untouched).
            let _ = std::fs::remove_file(&tmp_path);
            return image_result;
        }

        // Re-open: the old fd pointed at the renamed old file.
        self.file = OpenOptions::new().read(true).write(true).open(&self.path)?;

        self.dirty.clear();
        self.header_dirty = false;
        Ok(())
    }

    /// Set the schema cookie (bumped on each schema change).
    pub(crate) fn set_schema_cookie(&mut self, cookie: u32) {
        self.header.schema_cookie = cookie;
        self.header_dirty = true;
    }

    pub(crate) fn schema_cookie(&self) -> u32 {
        self.header.schema_cookie
    }
}

/// Patch the four pager-owned header fields in a page-1 image, preserving
/// every other byte from the on-disk page (schema content, freelist, largest
/// root, etc.). The 100-byte header layout (offsets 24-31, 28-31, 40-43,
/// 92-95) is the one owned by the pager; everything else is what SQLite
/// wrote and is kept verbatim.
fn patch_page_1_header(page: &mut [u8], header: &Header) {
    page[24..28].copy_from_slice(&header.file_change_counter.to_be_bytes());
    page[28..32].copy_from_slice(&header.database_size_pages.to_be_bytes());
    page[40..44].copy_from_slice(&header.schema_cookie.to_be_bytes());
    page[92..96].copy_from_slice(&header.version_valid_for.to_be_bytes());
}

// ---------------------------------------------------------------------------
// b-tree leaf page encoding / decoding
// ---------------------------------------------------------------------------

/// A cell ready to be written to a leaf table b-tree page.
#[derive(Debug, Clone)]
pub(crate) struct LeafCell {
    pub(crate) rowid: u64,
    pub(crate) payload: Vec<u8>, // record bytes
}

/// Encode a table b-tree leaf cell: varint payload length, varint rowid,
/// payload bytes.
pub(crate) fn encode_cell(rowid: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut tmp = [0u8; 9];
    let n = encode_varint(payload.len() as u64, &mut tmp);
    out.extend_from_slice(&tmp[..n]);
    let n = encode_varint(rowid, &mut tmp);
    out.extend_from_slice(&tmp[..n]);
    out.extend_from_slice(payload);
    out
}

/// Encode a full leaf table b-tree page from cells.
///
/// Page header (type-0x0D layout per the SQLite file format):
///   offset 0:  page type (0x0D)
///   offset 1:  first freeblock offset (u16 BE, 0 = none)
///   offset 3:  number of cells (u16 BE)
///   offset 5:  cell content area start (u16 BE)
///   offset 7:  fragmented bytes (u8, 0)
///   offset 8:  cell pointer array (2 bytes per cell)
///
/// Cell content area holds all encoded cells, packed back to back.
///
/// Returns an error (never panics) if the cells do not fit one page — the
/// maximum-row/table size guard. The error message names the numbers so the
/// caller can tell what does not fit.
pub(crate) fn encode_leaf_table_page(cells: &[LeafCell]) -> std::io::Result<Vec<u8>> {
    let usable = PAGE_SIZE; // no reserved space
    let header_size = 8usize;
    let mut encoded_cells: Vec<Vec<u8>> = Vec::with_capacity(cells.len());
    let mut total_cell_bytes = 0usize;
    for cell in cells {
        let enc = encode_cell(cell.rowid, &cell.payload);
        total_cell_bytes += enc.len();
        encoded_cells.push(enc);
    }

    let ptr_array_len = cells.len() * 2;
    let content_start = header_size + ptr_array_len;
    if content_start + total_cell_bytes > usable {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!(
                "leaf page overflow: {content_start} bytes of header+pointers + {total_cell_bytes} bytes of cells do not fit one {usable}-byte page"
            ),
        ));
    }

    let mut page = vec![0u8; PAGE_SIZE];
    page[0] = 0x0D; // leaf table b-tree
    page[1..3].copy_from_slice(&0u16.to_be_bytes()); // first freeblock offset (none)
    page[3..5].copy_from_slice(&(cells.len() as u16).to_be_bytes()); // number of cells
    page[5..7].copy_from_slice(&(content_start as u16).to_be_bytes()); // cell content start
    page[7] = 0; // fragmented bytes (none)

    // Cell pointer array: offsets into the cell content area, in cell order.
    let mut pos = content_start;
    let mut ptr_off = header_size;
    for enc in &encoded_cells {
        page[ptr_off..ptr_off + 2].copy_from_slice(&(pos as u16).to_be_bytes());
        ptr_off += 2;
        page[pos..pos + enc.len()].copy_from_slice(enc);
        pos += enc.len();
    }

    Ok(page)
}

/// Decode a table b-tree leaf page (type 0x0D) into `(rowid, record bytes)`
/// pairs.
pub(crate) fn decode_leaf_page(data: &[u8]) -> Option<Vec<(u64, Vec<u8>)>> {
    decode_leaf_page_at(data, 0)
}

/// Decode a leaf page whose b-tree header starts at `base`. Page 1 carries
/// the 100-byte database header before its b-tree header; every other page
/// has `base == 0`.
pub(crate) fn decode_leaf_page_at(data: &[u8], base: usize) -> Option<Vec<(u64, Vec<u8>)>> {
    if base + 8 > data.len() || data[base] != 0x0D {
        return None;
    }
    let ncells = u16::from_be_bytes([data[base + 3], data[base + 4]]) as usize;
    let content_start = u16::from_be_bytes([data[base + 5], data[base + 6]]) as usize;
    let mut rows = Vec::with_capacity(ncells);
    for i in 0..ncells {
        let ptr = base + 8 + i * 2;
        if ptr + 2 > data.len() {
            return None;
        }
        let cell_off = u16::from_be_bytes([data[ptr], data[ptr + 1]]) as usize;
        if cell_off < content_start || cell_off >= data.len() {
            return None;
        }
        let (cell, _) = decode_cell(&data[cell_off..])?;
        rows.push((cell.rowid, cell.payload));
    }
    Some(rows)
}

/// Decode a table b-tree interior page (type 0x05). Returns the rightmost
/// child page and a list of `(rowid, left_child_page)` separator cells.
///
/// Interior cells live at offsets named by the cell pointer array; the
/// rightmost child is a separate field in the page header. Traversal must
/// visit every left child and then the rightmost child.
pub(crate) fn decode_interior_page(data: &[u8]) -> Option<(u32, Vec<(u64, u32)>)> {
    decode_interior_page_at(data, 0)
}

/// Decode an interior page whose b-tree header starts at `base`, for the
/// schema table on page 1.
pub(crate) fn decode_interior_page_at(data: &[u8], base: usize) -> Option<(u32, Vec<(u64, u32)>)> {
    if base + 12 > data.len() || data[base] != 0x05 {
        return None;
    }
    let ncells = u16::from_be_bytes([data[base + 3], data[base + 4]]) as usize;
    let content_start = u16::from_be_bytes([data[base + 5], data[base + 6]]) as usize;
    let rightmost = u32::from_be_bytes([
        data[base + 8],
        data[base + 9],
        data[base + 10],
        data[base + 11],
    ]);
    let mut cells = Vec::with_capacity(ncells);
    for i in 0..ncells {
        let ptr = base + 12 + i * 2;
        if ptr + 2 > data.len() {
            return None;
        }
        let cell_off = u16::from_be_bytes([data[ptr], data[ptr + 1]]) as usize;
        if cell_off < content_start || cell_off >= data.len() {
            return None;
        }
        if cell_off + 4 > data.len() {
            return None;
        }
        // Interior table cells are a 4-byte big-endian left-child page
        // number followed by a varint rowid; the page number is not a varint.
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

/// Encode a row's column `Value`s into a record payload (serial types +
/// value bytes) for storage in a b-tree cell.
pub(crate) fn encode_record_values(values: &[Value]) -> Vec<u8> {
    let (serials, payload) = crate::format::encode_row_values(values);
    encode_record(&serials, &payload)
}

/// Decode a record payload into `Value`s.
pub(crate) fn decode_record_values(buf: &[u8]) -> Option<Vec<Value>> {
    let (record, _) = crate::format::decode_record(buf)?;
    Some(record.values)
}

// ---------------------------------------------------------------------------
// Table scan on the pager
// ---------------------------------------------------------------------------

/// A materialized table: all rows read from a b-tree root page.
#[derive(Debug, Clone, Default)]
pub(crate) struct Table {
    /// rowid -> (key, values). The "key" is the TEXT primary key column's
    /// value; the rowid is SQLite's internal rowid.
    pub(crate) rows: BTreeMap<u64, (String, Vec<Value>)>,
    pub(crate) key_to_rowid: BTreeMap<String, u64>,
}

impl Table {
    pub(crate) fn new() -> Self {
        Table::default()
    }

    /// Read every row from a table b-tree rooted at `root_page`.
    pub(crate) fn read_from_root(
        &mut self,
        pager: &mut Pager,
        root_page: PageNo,
        key_col_idx: usize,
    ) -> std::io::Result<()> {
        let data = pager.read_page(root_page)?;
        self.collect_page(pager, &data, key_col_idx)
    }

    fn collect_page(
        &mut self,
        pager: &mut Pager,
        data: &[u8],
        key_col_idx: usize,
    ) -> std::io::Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        match data[0] {
            0x0D => {
                let rows = decode_leaf_page(data).ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, "bad leaf page")
                })?;
                for (rowid, payload) in rows {
                    let values = decode_record_values(&payload).ok_or_else(|| {
                        std::io::Error::new(std::io::ErrorKind::InvalidData, "bad record")
                    })?;
                    let key = values
                        .get(key_col_idx)
                        .and_then(|v| match v {
                            Value::Text(s) => Some(s.clone()),
                            _ => None,
                        })
                        .unwrap_or_default();
                    let key_clone = key.clone();
                    self.rows.insert(rowid, (key, values));
                    self.key_to_rowid.insert(key_clone, rowid);
                }
                Ok(())
            }
            0x05 => {
                let (rightmost, cells) = decode_interior_page(data).ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, "bad interior page")
                })?;
                for (rowid, child_page) in cells {
                    let child_data = pager.read_page(child_page)?;
                    self.collect_page(pager, &child_data, key_col_idx)?;
                    let _ = rowid;
                }
                let right_data = pager.read_page(rightmost)?;
                self.collect_page(pager, &right_data, key_col_idx)?;
                Ok(())
            }
            _ => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "unknown b-tree page type",
            )),
        }
    }

    /// Rewrite the root leaf page with all current rows (in place, no
    /// rebalancing). Callers use this after insert/update/delete.
    ///
    /// Returns a clean error (never a panic) when the table cannot be
    /// represented in one leaf page: an individual row exceeding
    /// [`MAX_RECORD_BYTES`], or the whole table exceeding one page.
    pub(crate) fn write_root(
        &self,
        pager: &mut Pager,
        root_page: PageNo,
        key_col_idx: usize,
    ) -> std::io::Result<()> {
        let mut cells: Vec<LeafCell> = Vec::with_capacity(self.rows.len());
        for (rowid, (_key, values)) in &self.rows {
            // The key is the first text column; we store it as the record's
            // first value too (so decodes are self-describing). Build the
            // record from `values` directly.
            let payload = encode_record_values(values);
            if payload.len() > MAX_RECORD_BYTES {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    format!(
                        "row {rowid} is too large to store: {} bytes of record exceeds the {MAX_RECORD_BYTES}-byte limit",
                        payload.len()
                    ),
                ));
            }
            cells.push(LeafCell {
                rowid: *rowid,
                payload,
            });
        }
        let page = encode_leaf_table_page(&cells)?;
        pager.write_page(root_page, page);
        let _ = key_col_idx;
        Ok(())
    }
}

impl Pager {
    /// Create a new empty table b-tree: allocate a leaf page, write an empty
    /// page, and return the root page number.
    pub(crate) fn create_empty_table(&mut self) -> std::io::Result<PageNo> {
        let root_page = self.allocate_page();
        let page = encode_leaf_table_page(&[])?;
        self.write_page(root_page, page);
        Ok(root_page)
    }
}
