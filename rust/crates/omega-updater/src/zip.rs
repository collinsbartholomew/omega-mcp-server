//! A minimal std-only ZIP reader, the subset `internal/updater/apply.go` needs
//! from Go's `archive/zip`: walk the central directory, find the first member
//! the caller wants, and return its bytes. Stored and deflated members are
//! supported (the Windows release archives are one of the two); everything
//! else is refused the way Go's zip reader refuses a method it cannot handle.

use std::io;

const EOCD_SIGNATURE: u32 = 0x0605_4b50;
const EOCD64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
const EOCD64_SIGNATURE: u32 = 0x0606_4b50;
const CENTRAL_FILE_SIGNATURE: u32 = 0x0201_4b50;
const LOCAL_FILE_SIGNATURE: u32 = 0x0403_4b50;

/// One central-directory entry.
#[derive(Debug)]
struct Entry {
    name: String,
    method: u16,
    compressed_size: u64,
    uncompressed_size: u64,
    local_offset: u64,
}

fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

fn u64_at(data: &[u8], at: usize) -> u64 {
    u64::from_le_bytes([
        data[at],
        data[at + 1],
        data[at + 2],
        data[at + 3],
        data[at + 4],
        data[at + 5],
        data[at + 6],
        data[at + 7],
    ])
}

/// Locates the End of Central Directory record, searching backwards from the
/// end of the file the way Go's zip reader does (the comment length is the
/// only framing).
fn find_eocd(data: &[u8]) -> Option<usize> {
    let start = data.len().saturating_sub(22 + 0xffff);
    (start..=data.len().saturating_sub(22))
        .rev()
        .find(|&at| u32_at(data, at) == EOCD_SIGNATURE)
}

/// Reads the central directory, using the ZIP64 records when the classic
/// fields are saturated (a release archive crossing 4 GiB or holding more
/// than 65535 members).
fn central_directory(data: &[u8]) -> io::Result<Vec<Entry>> {
    let eocd = find_eocd(data).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "not a zip archive: no end record",
        )
    })?;

    let mut count = u16_at(data, eocd + 10) as u64;
    let mut offset = u32_at(data, eocd + 16) as u64;

    if count == 0xffff || offset == 0xffff_ffff {
        // The ZIP64 locator sits directly before the classic record.
        let locator = eocd
            .checked_sub(20)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "truncated zip64 locator"))?;
        if u32_at(data, locator) != EOCD64_LOCATOR_SIGNATURE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "truncated zip64 archive: no locator",
            ));
        }
        let eocd64 = u64_at(data, locator + 8) as usize;
        if eocd64 + 56 > data.len() || u32_at(data, eocd64) != EOCD64_SIGNATURE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "bad zip64 end record",
            ));
        }
        count = u64_at(data, eocd64 + 32);
        offset = u64_at(data, eocd64 + 48);
    }

    let mut entries = Vec::with_capacity(count.min(1024) as usize);
    let mut at = offset as usize;
    for _ in 0..count {
        if at + 46 > data.len() || u32_at(data, at) != CENTRAL_FILE_SIGNATURE {
            break;
        }
        let method = u16_at(data, at + 10);
        let compressed_size = u32_at(data, at + 20) as u64;
        let uncompressed_size = u32_at(data, at + 24) as u64;
        let name_len = u16_at(data, at + 28) as usize;
        let extra_len = u16_at(data, at + 30) as usize;
        let comment_len = u16_at(data, at + 32) as usize;
        let local_offset = u32_at(data, at + 42) as u64;
        let name = String::from_utf8_lossy(&data[at + 46..at + 46 + name_len]).into_owned();
        entries.push(Entry {
            name,
            method,
            compressed_size,
            uncompressed_size,
            local_offset,
        });
        at += 46 + name_len + extra_len + comment_len;
    }
    Ok(entries)
}

/// Extracts the first member of the zip archive for which `want` is true.
pub fn extract_member(data: &[u8], want: impl Fn(&str) -> bool) -> io::Result<Vec<u8>> {
    for entry in central_directory(data)? {
        if !want(&entry.name) {
            continue;
        }
        return read_member(data, &entry);
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "binary not found in archive",
    ))
}

/// Reads one member's bytes. The member must be a file the caller already
/// chose; the directory entry gives the compression method and the size, and
/// the local header ahead of the data gives the name and extra lengths.
fn read_member(data: &[u8], entry: &Entry) -> io::Result<Vec<u8>> {
    let at = entry.local_offset as usize;
    if at + 30 > data.len() || u32_at(data, at) != LOCAL_FILE_SIGNATURE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "bad local file header in archive",
        ));
    }
    let name_len = u16_at(data, at + 26) as usize;
    let extra_len = u16_at(data, at + 28) as usize;
    let start = at + 30 + name_len + extra_len;
    let end = start + entry.compressed_size as usize;
    if end > data.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "archive member runs past the end of the file",
        ));
    }
    let raw = &data[start..end];
    match entry.method {
        0 => {
            let mut stored = raw.to_vec();
            stored.truncate(entry.uncompressed_size as usize);
            Ok(stored)
        }
        8 => inflate_raw(raw, entry.uncompressed_size),
        other => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported zip compression method {other}"),
        )),
    }
}

/// Inflates a raw deflate stream (no zlib header), which is what ZIP method 8
/// stores. The uncompressed size the directory names is the output budget; a
/// member that would exceed it is refused rather than inflated further.
fn inflate_raw(raw: &[u8], uncompressed_size: u64) -> io::Result<Vec<u8>> {
    use flate2::{Decompress, FlushDecompress, Status};

    let mut inflater = Decompress::new(false);
    let mut out: Vec<u8> = Vec::with_capacity(uncompressed_size as usize);
    loop {
        // decompress_vec writes into the spare capacity, so there has to be
        // some: reserve one more round of output each time it fills.
        out.reserve(64 * 1024);
        let before_in = inflater.total_in();
        let before_out = inflater.total_out();
        let status = inflater
            .decompress_vec(raw, &mut out, FlushDecompress::Sync)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;

        match status {
            Status::StreamEnd => return Ok(out),
            Status::Ok | Status::BufError => {
                let progressed =
                    inflater.total_in() > before_in || inflater.total_out() > before_out;
                if !progressed {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "zip deflate stream made no progress",
                    ));
                }
                if out.len() as u64 > uncompressed_size {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "zip member is larger than the directory says",
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// Builds a zip archive with one member: a local header, the data and a
    /// matching central directory and end record, the way any writer produces.
    pub fn make_zip(name: &str, content: &[u8], deflate: bool) -> Vec<u8> {
        use flate2::{Compress, Compression, FlushCompress};

        let (method, stored) = if deflate {
            let mut deflater = Compress::new(Compression::fast(), false);
            // compress_vec writes into the spare capacity and never grows
            // the vector, so the output room is reserved first.
            let mut stored = Vec::with_capacity(content.len() + 64);
            deflater
                .compress_vec(content, &mut stored, FlushCompress::Finish)
                .expect("deflate");
            (8u16, stored)
        } else {
            (0u16, content.to_vec())
        };

        let name_bytes = name.as_bytes();
        let crc = crc32(content);

        let mut out = Vec::new();
        let local_offset = out.len() as u32;
        out.extend_from_slice(&LOCAL_FILE_SIGNATURE.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0u16.to_le_bytes()); // date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(stored.len() as u32).to_le_bytes());
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&stored);

        let central_offset = out.len() as u32;
        out.extend_from_slice(&CENTRAL_FILE_SIGNATURE.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version made by
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(stored.len() as u32).to_le_bytes());
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out.extend_from_slice(&0u16.to_le_bytes()); // disk start
        out.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        out.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        out.extend_from_slice(&local_offset.to_le_bytes());
        out.extend_from_slice(name_bytes);

        let central_size = (46 + name_bytes.len()) as u32;
        out.extend_from_slice(&EOCD_SIGNATURE.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // disk number
        out.extend_from_slice(&0u16.to_le_bytes()); // central dir disk
        out.extend_from_slice(&1u16.to_le_bytes()); // entries this disk
        out.extend_from_slice(&1u16.to_le_bytes()); // entries total
        out.extend_from_slice(&central_size.to_le_bytes());
        out.extend_from_slice(&central_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out
    }

    /// A CRC-32 (IEEE) over the member bytes, the checksum every zip entry
    /// carries; the reader does not verify it, but the writer needs one.
    pub fn crc32(bytes: &[u8]) -> u32 {
        let mut table = [0u32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            let mut value = index as u32;
            for _ in 0..8 {
                value = if value & 1 != 0 {
                    0xedb8_8320 ^ (value >> 1)
                } else {
                    value >> 1
                };
            }
            *slot = value;
        }
        let mut crc = 0xffff_ffff;
        for byte in bytes {
            crc = table[((crc ^ *byte as u32) & 0xff) as usize] ^ (crc >> 8);
        }
        crc ^ 0xffff_ffff
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{crc32, make_zip};
    use super::*;

    #[test]
    fn reads_a_stored_member() {
        let zip = make_zip("omega-auto-services", b"#!/bin/sh\necho hi\n", false);
        let member = extract_member(&zip, |name| name == "omega-auto-services").expect("member");
        assert_eq!(member, b"#!/bin/sh\necho hi\n");
    }

    #[test]
    fn reads_a_deflated_member() {
        let content: Vec<u8> = b"#!/bin/sh\necho upgraded\n".repeat(64).to_vec();
        let zip = make_zip("omega-auto-services", &content, true);
        let member =
            extract_member(&zip, |name| name.starts_with("omega-auto-services")).expect("member");
        assert_eq!(member, content);
    }

    #[test]
    fn the_writers_checksum_is_the_readers_checksum() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        let zip = make_zip("omega-auto-services", b"123456789", false);
        assert!(extract_member(&zip, |_| true).is_ok());
    }

    #[test]
    fn refuses_a_missing_member_or_broken_archive() {
        let zip = make_zip("readme.txt", b"nothing here", false);
        assert!(extract_member(&zip, |name| name == "omega-auto-services").is_err());
        assert!(extract_member(b"not a zip at all", |_| true).is_err());
    }
}
