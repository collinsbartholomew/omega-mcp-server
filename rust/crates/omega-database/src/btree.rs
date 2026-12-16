//! SQLite table b-tree page construction and decoding (std-only).
//!
//! This module is the single source of truth for the on-disk b-tree layout:
//!
//! - leaf table b-tree pages (type 0x0D),
//! - interior table b-tree pages (type 0x05),
//! - overflow pages for payloads larger than the local portion.
//!
//! Everything is built bottom-up by [`crate::pager::Table::write_root`];
//! everything is read back through the decoders in this module.
//!
//! # Layout (4096-byte pages, reserved space = 0)
//!
//! A leaf page:
//!
//! ```text
//! offset 0   : u8   page type (0x0D)
//! offset 1   : u16  first freeblock offset (0)
//! offset 3   : u16  number of cells (u16 — the real format; u8 would
//!                  silently truncate for pages holding 256+ cells)
//! offset 5   : u16  first cell content offset
//! offset 7   : u8   fragmented free bytes (0)
//! ```
//!
//! followed by `K * 2` bytes of cell-pointer array (big-endian offset of each
//! cell, in key order), then unallocated space, then the cells packed at the
//! end of the page.
//!
//! A leaf cell is: `varint payload_len`, `varint rowid`, the local portion of
//! the payload, and — when the payload spills — a 4-byte big-endian overflow
//! page number.
//!
//! Interior pages add one 4-byte field to the header (the right-most child
//! pointer at offset 8) and use a 12-byte header. An interior cell is a
//! 4-byte big-endian left-child page number followed by a varint separator
//! rowid (the largest rowid in the left-child subtree).
//!
//! Overflow pages hold a 4-byte big-endian next-page number (0 = last) in
//! the first 4 bytes; the rest of the page holds payload bytes.

use crate::format::{PAGE_SIZE, encode_varint, decode_varint, varint_size};
use crate::pager::Pager;

/// Usable bytes in a page (page size minus reserved space; reserved = 0).
pub(crate) const USABLE: usize = PAGE_SIZE;

/// Maximum payload that fits in a leaf cell without overflowing, per the
/// SQLite threshold `U-35`, for a 4096-byte usable page.
pub(crate) const MAX_LOCAL_PAYLOAD: usize = USABLE - 35; // 4061

/// Minimum local payload for a cell that overflows, per the SQLite
/// threshold `((U-12)*32/255)-23` for a 4096-byte usable page.
pub(crate) const MIN_LOCAL_PAYLOAD: usize = ((USABLE - 12) * 32 / 255) - 23; // 489

/// Bytes of a record payload that stay in the leaf cell.
///
/// Mirrors the SQLite spec exactly: `P <= X` keeps everything local;
/// otherwise the local portion is `K` (when `K <= X`) or `M`.
pub(crate) fn local_payload_len(payload_len: usize) -> usize {
    if payload_len <= MAX_LOCAL_PAYLOAD {
        return payload_len;
    }
    let m = MIN_LOCAL_PAYLOAD;
    let k = m + ((payload_len - m) % (USABLE - 4));
    if k <= MAX_LOCAL_PAYLOAD {
        k
    } else {
        m
    }
}

/// Does this payload spill onto overflow pages?
#[inline]
pub(crate) fn has_overflow(payload_len: usize) -> bool {
    payload_len > MAX_LOCAL_PAYLOAD
}

/// Number of bytes spilled onto overflow pages.
#[inline]
pub(crate) fn overflow_payload_len(payload_len: usize) -> usize {
    if payload_len <= MAX_LOCAL_PAYLOAD {
        0
    } else {
        payload_len - local_payload_len(payload_len)
    }
}

/// Total bytes of a leaf cell for a given record payload.
pub(crate) fn leaf_cell_size(rowid: u64, payload_len: usize) -> usize {
    let local = local_payload_len(payload_len);
    let mut size =
        varint_size(payload_len as u64) + varint_size(rowid) + local;
    if has_overflow(payload_len) {
        size += 4;
    }
    size
}

/// Number of overflow pages for a payload of `payload_len` bytes.
pub(crate) fn overflow_page_count(payload_len: usize) -> usize {
    let remaining = overflow_payload_len(payload_len);
    if remaining == 0 {
        return 0;
    }
    remaining.div_ceil(USABLE - 4)
}

/// Total bytes needed to encode an interior cell (4-byte left child + varint key).
#[inline]
pub(crate) fn interior_cell_size(rowid: u64) -> usize {
    4 + varint_size(rowid)
}

/// Does a group of `children` (each `(max_rowid, child_page)`) fit on one
/// interior page? An interior page with `n` children holds `n - 1` cells.
fn interior_group_fits(group: &[(u64, u32)]) -> bool {
    if group.is_empty() {
        return false;
    }
    let ncells = group.len() - 1;
    let mut bytes = 12 + 2 * ncells;
    for window in group.windows(2) {
        bytes += interior_cell_size(window[0].0);
    }
    bytes <= USABLE
}

/// Greedy-fill partition of `children` into interior pages. Each child is
/// `(max_rowid, child_page)`. Every produced group has at least 2 children.
fn partition_interior(children: &[(u64, u32)]) -> Vec<Vec<(u64, u32)>> {
    let mut groups: Vec<Vec<(u64, u32)>> = Vec::new();
    let mut index = 0usize;
    while index < children.len() {
        let mut group: Vec<(u64, u32)> = Vec::new();
        while index < children.len() {
            let mut candidate = group.clone();
            candidate.push(children[index]);
            if candidate.len() == 1 || interior_group_fits(&candidate) {
                group = candidate;
                index += 1;
            } else {
                break;
            }
        }
        if group.len() == 1 && !groups.is_empty() {
            // The group is a singleton — try to merge it into the previous
            // group (which is left in `groups`). If that does not fit, the
            // singleton stays on its own: an interior page with zero cells
            // is degenerate but still valid, and the tree remains correct.
            let orphan = group.pop().unwrap();
            let mut merged = groups.last_mut().unwrap().clone();
            merged.push(orphan);
            if interior_group_fits(&merged) {
                groups.last_mut().unwrap().clone_from(&merged);
                index -= 1; // re-process the merged child as part of the previous group
                continue;
            }
            groups.push(vec![orphan]);
            continue;
        }
        groups.push(group);
    }
    groups
}

/// Partition `recs` (sorted by rowid) into leaf-page plans, each holding as
/// many cells as fit.
fn partition_leaves(recs: &[(u64, Vec<u8>)]) -> Vec<Vec<(u64, Vec<u8>)>> {
    let mut leaves: Vec<Vec<(u64, Vec<u8>)>> = Vec::new();
    let mut current: Vec<(u64, Vec<u8>)> = Vec::new();
    let mut current_bytes = 0usize;
    let mut current_count = 0usize;
    for (rowid, record) in recs {
        let cell = leaf_cell_size(*rowid, record.len());
        let new_bytes = current_bytes + cell;
        let new_count = current_count + 1;
        let fits = 8 + 2 * new_count + new_bytes <= USABLE;
        if !current.is_empty() && !fits {
            leaves.push(std::mem::take(&mut current));
            current_bytes = 0;
            current_count = 0;
            current.push((*rowid, record.clone()));
            current_bytes = cell;
            current_count = 1;
        } else {
            current.push((*rowid, record.clone()));
            current_bytes = new_bytes;
            current_count = new_count;
        }
    }
    if !current.is_empty() {
        leaves.push(std::mem::take(&mut current));
    }
    if leaves.is_empty() {
        // An empty table gets one (empty) leaf page.
        leaves.push(Vec::new());
    }
    leaves
}

/// Encode one overflow page: 4-byte big-endian next-page number (0 = last),
/// followed by `payload` (clipped to at most `USABLE - 4` bytes).
pub(crate) fn encode_overflow_page(next: u32, payload: &[u8]) -> Vec<u8> {
    debug_assert!(payload.len() <= USABLE - 4);
    debug_assert!(payload.len() <= USABLE - 4);
    let mut page = vec![0u8; USABLE];
    page[0..4].copy_from_slice(&next.to_be_bytes());
    page[4..4 + payload.len()].copy_from_slice(payload);
    page
}

/// Encode one leaf cell body (the local portion only — the overflow pages
/// live elsewhere and are referenced by number).
pub(crate) fn encode_leaf_cell_body(rowid: u64, payload: &[u8], overflow_page: u32) -> Vec<u8> {
    let local_len = local_payload_len(payload.len());
    let mut out = Vec::with_capacity(leaf_cell_size(rowid, payload.len()));
    let mut tmp = [0u8; 9];
    let n = encode_varint(payload.len() as u64, &mut tmp);
    out.extend_from_slice(&tmp[..n]);
    let n = encode_varint(rowid, &mut tmp);
    out.extend_from_slice(&tmp[..n]);
    out.extend_from_slice(&payload[..local_len]);
    if has_overflow(payload.len()) {
        out.extend_from_slice(&overflow_page.to_be_bytes());
    }
    out
}

/// Encode one interior cell body: 4-byte big-endian left child page number +
/// varint separator rowid.
fn encode_interior_cell_body(left_child: u32, key: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + 9);
    out.extend_from_slice(&left_child.to_be_bytes());
    let mut tmp = [0u8; 9];
    let n = encode_varint(key, &mut tmp);
    out.extend_from_slice(&tmp[..n]);
    out
}

/// Encode a single leaf page. `cells` are in key order.
/// `overflow_pages[cell_index]` is the overflow page the cell spills to
/// (ignored when the cell does not spill).
pub(crate) fn encode_leaf_page(
    cells: &[(u64, Vec<u8>)],
    overflow_pages: &[u32],
) -> Vec<u8> {
    let n = cells.len();
    debug_assert!(n <= u16::MAX as usize);
    let mut cell_bytes: Vec<Vec<u8>> = Vec::with_capacity(n);
    let mut total = 0usize;
    for (idx, (rowid, payload)) in cells.iter().enumerate() {
        let overflow_page = if has_overflow(payload.len()) {
            overflow_pages[idx]
        } else {
            0
        };
        let enc = encode_leaf_cell_body(*rowid, payload, overflow_page);
        total += enc.len();
        cell_bytes.push(enc);
    }

    assert!(
        8 + 2 * n + total <= USABLE,
        "leaf page overflows its capacity"
    );

    let mut page = vec![0u8; USABLE];
    let content_start = USABLE - total;
    page[0] = 0x0D;
    page[3..5].copy_from_slice(&(n as u16).to_be_bytes());
    page[5..7].copy_from_slice(&(content_start as u16).to_be_bytes());
    // offset 7: fragmented free bytes (0)

    let mut content = content_start;
    for (i, enc) in cell_bytes.iter().enumerate() {
        let ptr = 8 + i * 2;
        page[ptr..ptr + 2].copy_from_slice(&(content as u16).to_be_bytes());
        page[content..content + enc.len()].copy_from_slice(enc);
        content += enc.len();
    }
    page
}

/// Encode a single interior page. `children` holds `(max_rowid, child_page)`
/// pairs in key order and has at least 2 entries.
pub(crate) fn encode_interior_page(children: &[(u64, u32)]) -> Vec<u8> {
    assert!(children.len() >= 2, "an interior page needs >= 2 children");
    let ncells = children.len() - 1;
    let mut cell_bytes: Vec<Vec<u8>> = Vec::with_capacity(ncells);
    let mut total = 0usize;
    for window in children.windows(2) {
        let (key, left_child) = (window[0].0, window[0].1);
        let enc = encode_interior_cell_body(left_child, key);
        total += enc.len();
        cell_bytes.push(enc);
    }

    assert!(
        12 + 2 * ncells + total <= USABLE,
        "interior page overflows its capacity"
    );

    let mut page = vec![0u8; USABLE];
    page[0] = 0x05;
    page[3..5].copy_from_slice(&(ncells as u16).to_be_bytes());
    let content_start = USABLE - total;
    page[5..7].copy_from_slice(&(content_start as u16).to_be_bytes());
    let rightmost = children[children.len() - 1].1;
    page[8..12].copy_from_slice(&rightmost.to_be_bytes());

    let mut content = content_start;
    for (i, enc) in cell_bytes.iter().enumerate() {
        let ptr = 12 + i * 2;
        page[ptr..ptr + 2].copy_from_slice(&(content as u16).to_be_bytes());
        page[content..content + enc.len()].copy_from_slice(enc);
        content += enc.len();
    }
    page
}

/// Read an overflow chain, collecting `needed` bytes (clipped to the last page).
/// Returns the payload bytes plus the page numbers in the chain (in order).
fn read_overflow_chain(
    pager: &mut Pager,
    first_page: u32,
    needed: usize,
) -> std::io::Result<(Vec<u8>, Vec<u32>)> {
    let mut out = Vec::with_capacity(needed);
    let mut pages = Vec::new();
    let mut page_no = first_page;
    while out.len() < needed {
        if page_no == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "overflow chain ended early",
            ));
        }
        let data = pager.read_page(page_no)?;
        pages.push(page_no);
        let next = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
        let space = data.len().saturating_sub(4);
        let take = (needed - out.len()).min(space);
        out.extend_from_slice(&data[4..4 + take]);
        if next == 0 {
            break;
        }
        page_no = next;
    }
    Ok((out, pages))
}

/// Decode one cell from a leaf page, including any overflow chain.
/// Returns `(rowid, payload, overflow_pages_visited)`.
fn decode_cell(
    pager: &mut Pager,
    data: &[u8],
    cell_off: usize,
    cell_end: usize,
) -> std::io::Result<(u64, Vec<u8>, Vec<u32>)> {
    let (payload_len, n1) = decode_varint(data, cell_off).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "bad payload varint")
    })?;
    let (rowid, n2) = decode_varint(data, cell_off + n1).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, "bad rowid varint")
    })?;
    let local_start = cell_off + n1 + n2;
    let local_len = cell_end - local_start;
    if local_len >= payload_len as usize {
        // Entirely local payload (no overflow pointer).
        let payload = data[local_start..local_start + payload_len as usize].to_vec();
        return Ok((rowid, payload, Vec::new()));
    }
    if local_len < 4 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "local cell too short to hold the overflow pointer",
        ));
    }
    // Local payload (minus the 4-byte overflow pointer) + 4-byte pointer.
    let overflow_page = u32::from_be_bytes([
        data[local_start + local_len - 4],
        data[local_start + local_len - 3],
        data[local_start + local_len - 2],
        data[local_start + local_len - 1],
    ]);
    let mut payload = data[local_start..local_start + local_len - 4].to_vec();
    let needed = payload_len as usize - payload.len();
    let (overflow_bytes, overflow_pages) = read_overflow_chain(pager, overflow_page, needed)?;
    payload.extend_from_slice(&overflow_bytes);
    Ok((rowid, payload, overflow_pages))
}

/// Decode a leaf page. Returns `(rowid, record bytes)` rows in key order.
pub(crate) fn decode_leaf_page(
    pager: &mut Pager,
    data: &[u8],
) -> std::io::Result<Vec<(u64, Vec<u8>)>> {
    if data.is_empty() || data[0] != 0x0D {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "leaf page type byte is not 0x0D",
        ));
    }
    let cell_count = u16::from_be_bytes([data[3], data[4]]) as usize;
    let content_start = u16::from_be_bytes([data[5], data[6]]) as usize;
    let ptr_array_start = 8usize;
    let mut cells = Vec::with_capacity(cell_count);
    for i in 0..cell_count {
        let p = ptr_array_start + i * 2;
        if p + 2 > data.len() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "leaf page pointer array out of bounds",
            ));
        }
        let cell_off = u16::from_be_bytes([data[p], data[p + 1]]) as usize;
        if cell_off < content_start || cell_off >= USABLE {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "leaf cell offset out of bounds",
            ));
        }
        let next_off = if i + 1 < cell_count {
            let q = ptr_array_start + (i + 1) * 2;
            u16::from_be_bytes([data[q], data[q + 1]]) as usize
        } else {
            USABLE
        };
        if next_off <= cell_off || next_off > USABLE {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "leaf cell offsets are out of order",
            ));
        }
        let (rowid, payload, _overflow_pages) = decode_cell(pager, data, cell_off, next_off)?;
        cells.push((rowid, payload));
    }
    Ok(cells)
}

/// Decode a leaf page, also reporting the overflow pages each cell visited.
/// Returns `(rowid, record bytes, overflow_pages)` in cell order.
pub(crate) fn decode_leaf_page_full(
    pager: &mut Pager,
    data: &[u8],
) -> std::io::Result<Vec<(u64, Vec<u8>, Vec<u32>)>> {
    if data.is_empty() || data[0] != 0x0D {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "leaf page type byte is not 0x0D",
        ));
    }
    let cell_count = u16::from_be_bytes([data[3], data[4]]) as usize;
    let content_start = u16::from_be_bytes([data[5], data[6]]) as usize;
    let ptr_array_start = 8usize;
    let mut cells = Vec::with_capacity(cell_count);
    for i in 0..cell_count {
        let p = ptr_array_start + i * 2;
        if p + 2 > data.len() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "leaf page pointer array out of bounds",
            ));
        }
        let cell_off = u16::from_be_bytes([data[p], data[p + 1]]) as usize;
        if cell_off < content_start || cell_off >= USABLE {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "leaf cell offset out of bounds",
            ));
        }
        let next_off = if i + 1 < cell_count {
            let q = ptr_array_start + (i + 1) * 2;
            u16::from_be_bytes([data[q], data[q + 1]]) as usize
        } else {
            USABLE
        };
        if next_off <= cell_off || next_off > USABLE {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "leaf cell offsets are out of order",
            ));
        }
        let (rowid, payload, overflow_pages) = decode_cell(pager, data, cell_off, next_off)?;
        cells.push((rowid, payload, overflow_pages));
    }
    Ok(cells)
}

/// Decode an interior page's header. Returns `(right_most_child, cells)`
/// where each cell is `(left_child_page, separator_key)` in key order.
pub(crate) fn decode_interior_page(data: &[u8]) -> Option<(u32, Vec<(u32, u64)>)> {
    if data.is_empty() || data[0] != 0x05 {
        return None;
    }
    let ncells = u16::from_be_bytes([data[3], data[4]]) as usize;
    let rightmost = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);
    let ptr_array_start = 12usize;
    let mut cells = Vec::with_capacity(ncells);
    let mut prev_off = 0usize;
    for i in 0..ncells {
        let p = ptr_array_start + i * 2;
        if p + 2 > data.len() {
            return None;
        }
        let cell_off = u16::from_be_bytes([data[p], data[p + 1]]) as usize;
        if cell_off < ptr_array_start || cell_off + 4 > data.len() {
            return None;
        }
        if i > 0 && cell_off <= prev_off {
            return None;
        }
        prev_off = cell_off;
        let left_child = u32::from_be_bytes([
            data[cell_off],
            data[cell_off + 1],
            data[cell_off + 2],
            data[cell_off + 3],
        ]);
        let (key, _) = decode_varint(data, cell_off + 4)?;
        cells.push((left_child, key));
    }
    Some((rightmost, cells))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_payload_fits() {
        assert_eq!(local_payload_len(100), 100);
        assert_eq!(local_payload_len(MAX_LOCAL_PAYLOAD), MAX_LOCAL_PAYLOAD);
        // A 4096-byte record payload spills. Local = K when K <= X else M.
        // M = 489; K = 489 + ((4096-489) % 4092) = 4096 > X(4061) → M = 489.
        assert_eq!(local_payload_len(4096), MIN_LOCAL_PAYLOAD);
        assert_eq!(overflow_payload_len(4096), 4096 - MIN_LOCAL_PAYLOAD);
    }

    #[test]
    fn overflow_page_count_is_exact() {
        assert_eq!(overflow_page_count(4096), 1);
        let big = 1_000_000usize;
        let pages = overflow_page_count(big);
        let payload = overflow_payload_len(big);
        assert_eq!(payload.div_ceil(USABLE - 4), pages);
        assert!(payload > 0);
        assert!(pages >= 2);
    }

    #[test]
    fn interior_group_fits_counts_cells() {
        // 2 children → 1 cell; 3 children → 2 cells.
        let two = vec![(1u64, 2u32), (2u64, 3u32)];
        let three = vec![(1u64, 2u32), (2u64, 3u32), (3u64, 4u32)];
        assert!(interior_group_fits(&two));
        assert!(interior_group_fits(&three));
        // A group of many children does not fit on one page.
        let mut group: Vec<(u64, u32)> = (0u64..800).map(|i| (i * 7, 10 + i as u32)).collect();
        assert!(!interior_group_fits(&group), "a 800-child group cannot fit");
        group.truncate(3);
        assert!(interior_group_fits(&group));
    }
}
