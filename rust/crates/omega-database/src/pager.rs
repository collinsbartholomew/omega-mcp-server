//! Page-level read/write for a SQLite database file.
//!
//! The `Pager` owns a database file on disk and reads/writes 4096-byte pages.
//! It keeps a small in-memory cache and persists the 100-byte header on every
//! sync. Only table b-tree leaf pages (type 0x0D) are written; interior pages
//! (type 0x05) can be read but the subset targets single-level trees (one
//! root leaf page per table), which is exactly what `CREATE TABLE` without
//! many rows produces.
//!
//! Write strategy: pages are rewritten in place. A whole leaf page is
//! re-encoded whenever its cell set changes. Overflow pages are not yet
//! implemented — records that would not fit on a leaf page cause an error.
//! This matches the media fixer's write pattern (blanking base64 blobs only
//! shrinks `parts`), and the initial load always fits.

#![allow(dead_code)] // the SQLite pager surface: page allocation lands with the writer.
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::format::{
    Header, PAGE_SIZE, Value, decode_cell, decode_varint, encode_record, encode_varint,
};

// ---------------------------------------------------------------------------
// Pager
// ---------------------------------------------------------------------------

/// A page number (1-based, as SQLite numbers pages).
pub(crate) type PageNo = u32;

/// The Pager: owns the database file and caches pages in memory.
pub(crate) struct Pager {
    /// The database file (read/write).
    file: File,
    /// Dirty pages awaiting flush: page number -> page contents.
    dirty: BTreeMap<PageNo, Vec<u8>>,
    /// The database header (decoded from page 1).
    header: Header,
    /// Total pages in the file (from the header).
    db_size: PageNo,
    /// Whether the header is dirty and needs rewriting.
    header_dirty: bool,
}

impl Pager {
    /// Open an existing database file, or create it if it does not exist.
    pub(crate) fn open_or_create(path: &Path) -> std::io::Result<Self> {
        let exists = path.exists();
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;

        let mut pager = Pager {
            file,
            dirty: BTreeMap::new(),
            header: Header::new(),
            db_size: 1,
            header_dirty: false,
        };

        if exists {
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

    /// Flush all dirty pages and the header to disk.
    pub(crate) fn sync(&mut self) -> std::io::Result<()> {
        let mut pages: Vec<PageNo> = self.dirty.keys().copied().collect();
        pages.sort();
        for page_no in pages {
            let data = self.dirty.get(&page_no).cloned().unwrap();
            self.file
                .seek(SeekFrom::Start(((page_no as u64) - 1) * PAGE_SIZE as u64))?;
            self.file.write_all(&data)?;
        }
        self.dirty.clear();

        if self.header_dirty {
            self.header.database_size_pages = self.db_size;
            self.file.seek(SeekFrom::Start(0))?;
            self.file.write_all(&self.header.encode())?;
            self.header_dirty = false;
        }

        self.file.flush()?;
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
/// Page header: type 0x0D, first freeblock (0 = none), cell count, cell
/// content start, fragmented bytes (0). Cell pointer array follows the
/// header, then the cell content area.
pub(crate) fn encode_leaf_table_page(cells: &[LeafCell]) -> Vec<u8> {
    let usable = PAGE_SIZE - 1; // no reserved space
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
        // Record does not fit: this subset does not spill to overflow yet.
        panic!("leaf page overflow: {content_start} + {total_cell_bytes} > {usable}");
    }

    let mut page = vec![0u8; PAGE_SIZE];
    page[0] = 0x0D; // leaf table b-tree
    page[1] = 0; // first freeblock offset (none, single byte since it's 0)
    page[4] = cells.len() as u8;
    page[5..7].copy_from_slice(&(content_start as u16).to_be_bytes());
    // page[6] is already 0 from vec initialization (fragmented bytes = 0)

    // Cell pointer array: offsets into the cell content area, in cell order.
    let mut pos = content_start;
    let mut ptr_off = 8;
    for enc in &encoded_cells {
        page[ptr_off..ptr_off + 2].copy_from_slice(&(pos as u16).to_be_bytes());
        ptr_off += 2;
        page[pos..pos + enc.len()].copy_from_slice(enc);
        pos += enc.len();
    }

    page
}

/// Decode a table b-tree leaf page (type 0x0D) into `(rowid, record bytes)`
/// pairs.
pub(crate) fn decode_leaf_page(data: &[u8]) -> Option<Vec<(u64, Vec<u8>)>> {
    if data.is_empty() || data[0] != 0x0D {
        return None;
    }
    let ncells = data[4] as usize;
    let mut rows = Vec::with_capacity(ncells);
    for i in 0..ncells {
        let ptr = 8 + i * 2;
        if ptr + 2 > data.len() {
            return None;
        }
        let cell_off = u16::from_be_bytes([data[ptr], data[ptr + 1]]) as usize;
        let (cell, _) = decode_cell(&data[cell_off..])?;
        rows.push((cell.rowid, cell.payload));
    }
    Some(rows)
}

/// Decode a table b-tree interior page (type 0x05). Returns the leftmost
/// child page and a list of `(rowid, right_child_page)` separator cells.
pub(crate) fn decode_interior_page(data: &[u8]) -> Option<(u32, Vec<(u64, u32)>)> {
    if data.is_empty() || data[0] != 0x05 {
        return None;
    }
    let ncells = data[4] as usize;
    let leftmost = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);
    let mut cells = Vec::with_capacity(ncells);
    let mut offset = 12;
    for _ in 0..ncells {
        let (left_child, n1) = decode_varint(data, offset)?;
        offset += n1;
        let (rowid, n2) = decode_varint(data, offset)?;
        offset += n2;
        cells.push((rowid, left_child as u32));
    }
    Some((leftmost, cells))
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
                let (_leftmost, cells) = decode_interior_page(data).ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, "bad interior page")
                })?;
                for (rowid, child_page) in cells {
                    let child_data = pager.read_page(child_page)?;
                    self.collect_page(pager, &child_data, key_col_idx)?;
                    let _ = rowid;
                }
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
            cells.push(LeafCell {
                rowid: *rowid,
                payload,
            });
        }
        let page = encode_leaf_table_page(&cells);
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
        let page = encode_leaf_table_page(&[]);
        self.write_page(root_page, page);
        Ok(root_page)
    }
}
