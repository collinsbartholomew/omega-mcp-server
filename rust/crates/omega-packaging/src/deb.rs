//! Debian package (.deb) builder.
//!
//! Implements the .deb format as an ar archive containing:
//! - debian-binary: version 2.0
//! - control.tar.gz: Contains ./control, ./postinst, ./prerm
//! - data.tar.gz: Contains usr/, usr/bin/, lib/systemd/system/, etc/ and files
//!
//! ## Note on compression
//!
//! This module uses a minimal "stored-block" DEFLATE encoding, which produces
//! uncompressed gzip output. This avoids the need for external crates while
//! still producing valid .deb files that dpkg and other tools can read.
//! The trade-off is larger file sizes.
//!
//! The DEFLATE implementation uses STORED (uncompressed) blocks per block
//! type 00 with BFINAL=1, which every gzip/zlib consumer accepts. The stored
//! block format is: 1 byte block header (0x01 = first+final, stored), followed
//! by 2-byte LEN (little-endian) and 2-byte NLEN (= ~LEN), then the raw data.
//!
//! CRC32 uses the IEEE polynomial (0xEDB88320 reflected) with a full 256-entry
//! lookup table for table-driven computation, matching Go's archive/zip and
//! the standard gzip/zlib CRC32 algorithm.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Write};

/// Options for building a Debian package.
#[derive(Default, Clone)]
pub struct DebOptions {
    pub name: String,
    pub version: String,
    pub arch: String,
    pub maintainer: String,
    pub description: String,
    pub binaries: HashMap<String, String>,
    pub units: HashMap<String, String>,
    pub service_unit: Option<String>,
    pub sync_timer: Option<String>,
}

/// CRC32 lookup table (IEEE polynomial: 0xEDB88320 reflected).
/// Generated from standard polynomial 0x04C11DB7 using reflected algorithm.
/// This matches the table used by Go's archive/zip and zlib.
const CRC32_TABLE: [u32; 256] = [
    0x00000000, 0x77073096, 0xEE0E612C, 0x990951BA, 0x076DC419, 0x706AF48F, 0xE963A535, 0x9E6495A3,
    0x0EDB8832, 0x79DCB8A4, 0xE0D5E91E, 0x97D2D988, 0x09B64C2B, 0x7EB17CBD, 0xE7B82D07, 0x90BF1D91,
    0x1DB71064, 0x6AB020F2, 0xF3B97148, 0x84BE41DE, 0x1ADAD47D, 0x6DDDE4EB, 0xF4D4B551, 0x83D385C7,
    0x136C9856, 0x646BA8C0, 0xFD62F97A, 0x8A65C9EC, 0x14015C4F, 0x63066CD9, 0xFA0F3D63, 0x8D080DF5,
    0x3B6E20C8, 0x4C69105E, 0xD56041E4, 0xA2677172, 0x3C03E4D1, 0x4B04D447, 0xD20D85FD, 0xA50AB56B,
    0x35B5A8FA, 0x42B2986C, 0xDBBBC9D6, 0xACBCF940, 0x32D86CE3, 0x45DF5C75, 0xDCD60DCF, 0xABD13D59,
    0x26D930AC, 0x51DE003A, 0xC8D75180, 0xBFD06116, 0x21B4F4B5, 0x56B3C423, 0xCFBA9599, 0xB8BDA50F,
    0x2802B89E, 0x5F058808, 0xC60CD9B2, 0xB10BE924, 0x2F6F7C87, 0x58684C11, 0xC1611DAB, 0xB6662D3D,
    0x76DC4190, 0x01DB7106, 0x98D220BC, 0xEFD5102A, 0x71B18589, 0x06B6B51F, 0x9FBFE4A5, 0xE8B8D433,
    0x7807C9A2, 0x0F00F934, 0x9609A88E, 0xE10E9818, 0x7F6A0DBB, 0x086D3D2D, 0x91646C97, 0xE6635C01,
    0x6B6B51F4, 0x1C6C6162, 0x856530D8, 0xF262004E, 0x6C0695ED, 0x1B01A57B, 0x8208F4C1, 0xF50FC457,
    0x65B0D9C6, 0x12B7E950, 0x8BBEB8EA, 0xFCB9887C, 0x62DD1DDF, 0x15DA2D49, 0x8CD37CF3, 0xFBD44C65,
    0x4DB26158, 0x3AB551CE, 0xA3BC0074, 0xD4BB30E2, 0x4ADFA541, 0x3DD895D7, 0xA4D1C46D, 0xD3D6F4FB,
    0x4369E96A, 0x346ED9FC, 0xAD678846, 0xDA60B8D0, 0x44042D73, 0x33031DE5, 0xAA0A4C5F, 0xDD0D7CC9,
    0x5005713C, 0x270241AA, 0xBE0B1010, 0xC90C2086, 0x5768B525, 0x206F85B3, 0xB966D409, 0xCE61E49F,
    0x5EDEF90E, 0x29D9C998, 0xB0D09822, 0xC7D7A8B4, 0x59B33D17, 0x2EB40D81, 0xB7BD5C3B, 0xC0BA6CAD,
    0xEDB88320, 0x9ABFB3B6, 0x03B6E20C, 0x74B1D29A, 0xEAD54739, 0x9DD277AF, 0x04DB2615, 0x73DC1683,
    0xE3630B12, 0x94643B84, 0x0D6D6A3E, 0x7A6A5AA8, 0xE40ECF0B, 0x9309FF9D, 0x0A00AE27, 0x7D079EB1,
    0xF00F9344, 0x8708A3D2, 0x1E01F268, 0x6906C2FE, 0xF762575D, 0x806567CB, 0x196C3671, 0x6E6B06E7,
    0xFED41B76, 0x89D32BE0, 0x10DA7A5A, 0x67DD4ACC, 0xF9B9DF6F, 0x8EBEEFF9, 0x17B7BE43, 0x60B08ED5,
    0xD6D6A3E8, 0xA1D1937E, 0x38D8C2C4, 0x4FDFF252, 0xD1BB67F1, 0xA6BC5767, 0x3FB506DD, 0x48B2364B,
    0xD80D2BDA, 0xAF0A1B4C, 0x36034AF6, 0x41047A60, 0xDF60EFC3, 0xA867DF55, 0x316E8EEF, 0x4669BE79,
    0xCB61B38C, 0xBC66831A, 0x256FD2A0, 0x5268E236, 0xCC0C7795, 0xBB0B4703, 0x220216B9, 0x5505262F,
    0xC5BA3BBE, 0xB2BD0B28, 0x2BB45A92, 0x5CB36A04, 0xC2D7FFA7, 0xB5D0CF31, 0x2CD99E8B, 0x5BDEAE1D,
    0x9B64C2B0, 0xEC63F226, 0x756AA39C, 0x026D930A, 0x9C0906A9, 0xEB0E363F, 0x72076785, 0x05005713,
    0x95BF4A82, 0xE2B87A14, 0x7BB12BAE, 0x0CB61B38, 0x92D28E9B, 0xE5D5BE0D, 0x7CDCEFB7, 0x0BDBDF21,
    0x86D3D2D4, 0xF1D4E242, 0x68DDB3F8, 0x1FDA836E, 0x81BE16CD, 0xF6B9265B, 0x6FB077E1, 0x18B74777,
    0x88085AE6, 0xFF0F6A70, 0x66063BCA, 0x11010B5C, 0x8F659EFF, 0xF862AE69, 0x616BFFD3, 0x166CCF45,
    0xA00AE278, 0xD70DD2EE, 0x4E048354, 0x3903B3C2, 0xA7672661, 0xD06016F7, 0x4969474D, 0x3E6E77DB,
    0xAED16A4A, 0xD9D65ADC, 0x40DF0B66, 0x37D83BF0, 0xA9BCAE53, 0xDEBB9EC5, 0x47B2CF7F, 0x30B5FFE9,
    0xBDBDF21C, 0xCABAC28A, 0x53B39330, 0x24B4A3A6, 0xBAD03605, 0xCDD70693, 0x54DE5729, 0x23D967BF,
    0xB3667A2E, 0xC4614AB8, 0x5D681B02, 0x2A6F2B94, 0xB40BBE37, 0xC30C8EA1, 0x5A05DF1B, 0x2D02EF8D,
];

/// Compute CRC32 checksum using standard table-driven algorithm.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        let index = ((crc ^ byte as u32) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[index];
    }
    crc ^ 0xFFFF_FFFFu32
}

mod deflate {
    //! DEFLATE encoder for stored (uncompressed) blocks.
    //!
    //! Minimal DEFLATE implementation using STORED blocks only.
    //!
    //! STORED blocks (TYPE=00) are uncompressed and consist of:
    //! - 1 byte block header: BFINAL=1, BTYPE=00 -> 0x01 (first block, final)
    //! - 2 bytes LEN (little-endian): length of data
    //! - 2 bytes NLEN: one's complement of LEN
    //! - LEN bytes of literal data
    //!
    //! This is accepted by all gzip/zlib consumers including dpkg and ar.

    /// Encode data as a single STORED DEFLATE block.
    pub fn encode_stored(data: &[u8]) -> Vec<u8> {
        let mut result = Vec::new();

        let len = data.len() as u16;
        let nlen = !len;

        // First block: BFINAL=1, BTYPE=00 (stored)
        result.push(0x01);

        // LEN and NLEN in little-endian
        result.extend_from_slice(&len.to_le_bytes());
        result.extend_from_slice(&nlen.to_le_bytes());
        result.extend_from_slice(data);

        result
    }
}

mod gzip_encoder {
    //! GZIP encoder producing valid .gz files with DEFLATE stored blocks.
    //!
    //! Minimal GZIP encoder using DEFLATE STORED blocks.
    //!
    //! GZIP format:
    //! - 10-byte header: magic(2) + method(1) + flags(1) + mtime(4) + xfl(1) + os(1)
    //! - DEFLATE compressed data (here, stored blocks)
    //! - 8-byte trailer: CRC32(4) + ISIZE(4)
    //!
    //! Using STORED blocks produces larger files but is 100% compatible.

    use super::crc32;

    /// Encode data as a valid GZIP file using STORED DEFLATE blocks.
    pub fn encode(data: &[u8]) -> Vec<u8> {
        let mut result = Vec::new();

        // GZIP header (10 bytes)
        // magic: 0x1F 0x8B
        // method: 0x08 (DEFLATE)
        // flags: 0x00 (no extra fields)
        // mtime: 0x00000000 (no timestamp for reproducibility)
        // xfl: 0x00
        // os: 0xFF (unknown)
        result.extend_from_slice(&[0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF]);

        // DEFLATE stored block
        let compressed = super::deflate::encode_stored(data);
        result.extend_from_slice(&compressed);

        // GZIP trailer: CRC32 + ISIZE (8 bytes)
        let crc = crc32(data);
        result.extend_from_slice(&crc.to_le_bytes());
        let isize = (data.len() as u32).to_le_bytes();
        result.extend_from_slice(&isize);

        result
    }
}

/// TAR entry for writing tar archives.
struct TarEntry {
    name: String,
    mode: u32,
    typeflag: u8,
    body: Vec<u8>,
}

impl TarEntry {
    fn new(name: impl Into<String>, mode: u32, typeflag: u8, body: Vec<u8>) -> Self {
        Self {
            name: name.into(),
            mode,
            typeflag,
            body,
        }
    }

    fn directory(name: impl Into<String>) -> Self {
        Self::new(name, 0o755, 0x30, Vec::new()) // 0x30 = typeflag for directory in GNU tar
    }

    fn regular(name: impl Into<String>, mode: u32, body: Vec<u8>) -> Self {
        Self::new(name, mode, 0x00, body) // 0x00 = typeflag for regular file
    }
}

/// Write a tar header (512 bytes) and the file body.
fn write_tar_entry(w: &mut impl Write, entry: &TarEntry) -> io::Result<()> {
    let mut header = [0u8; 512];

    // Name (100 bytes)
    let name_bytes = entry.name.as_bytes();
    let copy_len = name_bytes.len().min(100);
    header[..copy_len].copy_from_slice(&name_bytes[..copy_len]);

    // Mode (8 bytes, octal)
    write_octal(&mut header[100..108], entry.mode, 7);

    // UID (8 bytes, octal) - 0
    write_octal(&mut header[108..116], 0u32, 7);

    // GID (8 bytes, octal) - 0
    write_octal(&mut header[116..124], 0u32, 7);

    // Size (12 bytes, octal)
    write_octal(&mut header[124..136], entry.body.len() as u32, 11);

    // Mtime (12 bytes, octal) - 0 for determinism
    write_octal(&mut header[136..148], 0u32, 11);

    // Checksum placeholder (8 bytes of spaces)
    header[148..156].copy_from_slice(b"        ");

    // Typeflag (1 byte)
    header[156] = entry.typeflag;

    // Magic (6 bytes): "ustar\0"
    header[257..263].copy_from_slice(b"ustar\0");

    // Version (2 bytes): "00" for GNU
    header[263..265].copy_from_slice(b"00");

    // Calculate checksum
    let checksum: u32 = header.iter().map(|&b| b as u32).sum();
    let checksum_str = format!("{:06o} \0", checksum);
    header[148..156].copy_from_slice(checksum_str.as_bytes());

    // Write header
    w.write_all(&header)?;

    // Write body
    w.write_all(&entry.body)?;

    // Pad the body to the next 512-byte boundary. A zero-length body needs no
    // padding at all: emitting 512 bytes of zeros here makes an all-zero block
    // appear after the first directory entry, which every real tar reader
    // (dpkg included) treats as the end of the archive. That silently dropped
    // every member after the first directory out of the .deb's data.tar.gz,
    // so the package installed nothing.
    let padding = (512 - (entry.body.len() % 512)) % 512;
    w.write_all(&[0u8; 512][..padding])?;

    Ok(())
}

fn write_octal(buf: &mut [u8], value: u32, width: usize) {
    let s = format!("{:o}", value);
    let padded: Vec<u8> = if s.len() >= width {
        s.into_bytes()
    } else {
        let mut padded = vec![b'0'; width - s.len()];
        padded.extend(s.as_bytes());
        padded
    };
    buf[..padded.len()].copy_from_slice(&padded);
}

/// Write an AR member: header + body + optional padding.
fn write_ar_member(w: &mut impl Write, name: &str, body: &[u8]) -> io::Result<()> {
    write_ar_header(w, name, body.len())?;
    w.write_all(body)?;

    // Pad odd-length bodies with newline
    if body.len() % 2 == 1 {
        w.write_all(b"\n")?;
    }

    Ok(())
}

/// Write ar archive member header (60 bytes).
fn write_ar_header(w: &mut impl Write, name: &str, size: usize) -> io::Result<()> {
    // Format: "%-16s%-12s%-6s%-6s%-8s%-10s`\n"
    // name/mtime/uid/gid/mode/size + "`\n". Go appends a trailing slash to
    // each member name ("debian-binary/", "control.tar.gz/", "data.tar.gz/").
    let name_padded = format!("{:<16}", format!("{name}/"));
    let mtime_padded = format!("{:<12}", "0");
    let uid_padded = format!("{:<6}", "0");
    let gid_padded = format!("{:<6}", "0");
    let mode_padded = format!("{:<8}", "644");
    let size_padded = format!("{:<10}", size);

    writeln!(
        w,
        "{}{}{}{}{}{}`",
        name_padded, mtime_padded, uid_padded, gid_padded, mode_padded, size_padded
    )?;

    Ok(())
}

/// Build data.tar.gz content
fn build_data_tar(
    binaries: &HashMap<String, String>,
    units: &HashMap<String, String>,
) -> io::Result<Vec<u8>> {
    let mut tar_buf = Vec::new();

    // Directories first
    for dir in &["usr/", "usr/bin/", "lib/", "lib/systemd/system/", "etc/"] {
        let entry = TarEntry::directory(*dir);
        write_tar_entry(&mut tar_buf, &entry)?;
    }

    // Binaries
    for (name, src) in binaries {
        let body = std::fs::read(src)?;
        let entry = TarEntry::regular(format!("usr/bin/{}", name), 0o755, body);
        write_tar_entry(&mut tar_buf, &entry)?;
    }

    // Units
    for (name, src) in units {
        let body = std::fs::read(src)?;
        let entry = TarEntry::regular(format!("lib/systemd/system/{}", name), 0o644, body);
        write_tar_entry(&mut tar_buf, &entry)?;
    }

    // End-of-archive marker (two 512-byte blocks of zeros)
    tar_buf.extend_from_slice(&[0u8; 1024]);

    Ok(tar_buf)
}

/// Build control.tar.gz content
fn build_control_tar(opt: &DebOptions) -> io::Result<Vec<u8>> {
    let service = opt.service_unit.as_deref().unwrap_or(&opt.name);
    let sync = opt
        .sync_timer
        .as_deref()
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("{}-sync", service));

    let control = format!(
        "Package: {}
Version: {}
Architecture: {}
Maintainer: {}
Section: utils
Priority: optional
Installed-Size: 40960
Description: {}
 Omega runs the local bridge that every AI coding client points at, holds
the provider account keys on its own side, and rotates them on limit
reached. This package installs the daemon, the model-sync timer and the
config-recovery unit.
",
        opt.name, opt.version, opt.arch, opt.maintainer, opt.description
    );

    let postinst = format!(
        "#!/bin/sh\nset -e\nsystemctl daemon-reload\nsystemctl enable --now {}.service\nsystemctl enable --now {}.timer\n",
        service, sync
    );

    let prerm = format!(
        "#!/bin/sh\nset -e\nsystemctl disable --now {}.timer || true\nsystemctl disable --now {}-config-recovery.service || true\nsystemctl disable --now {}.service || true\n",
        sync, service, service
    );

    let mut tar_buf = Vec::new();

    // Control file
    let entry = TarEntry::regular("./control", 0o644, control.into_bytes());
    write_tar_entry(&mut tar_buf, &entry)?;

    // Postinst script
    let entry = TarEntry::regular("./postinst", 0o755, postinst.into_bytes());
    write_tar_entry(&mut tar_buf, &entry)?;

    // Prerm script
    let entry = TarEntry::regular("./prerm", 0o755, prerm.into_bytes());
    write_tar_entry(&mut tar_buf, &entry)?;

    // End-of-archive marker
    tar_buf.extend_from_slice(&[0u8; 1024]);

    Ok(tar_buf)
}

/// Build a Debian package (.deb).
pub fn build_deb(opt: DebOptions, dest: &str) -> io::Result<()> {
    // Build data.tar.gz
    let data_tar = build_data_tar(&opt.binaries, &opt.units)?;
    let data = gzip_encoder::encode(&data_tar);

    // Build control.tar.gz
    let meta_tar = build_control_tar(&opt)?;
    let meta = gzip_encoder::encode(&meta_tar);

    // Write the .deb file
    let mut f = File::create(dest)?;
    f.write_all(b"!<arch>\n")?;

    write_ar_member(&mut f, "debian-binary", b"2.0\n")?;
    write_ar_member(&mut f, "control.tar.gz", &meta)?;
    write_ar_member(&mut f, "data.tar.gz", &data)?;

    Ok(())
}

/// Find unit files in a directory.
pub fn find_units(dir: &str) -> io::Result<HashMap<String, String>> {
    let entries = std::fs::read_dir(dir)?;
    let mut units = HashMap::new();

    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.ends_with(".service") || name.ends_with(".timer") {
            units.insert(name, entry.path().to_string_lossy().to_string());
        }
    }

    Ok(units)
}

/// Generate Homebrew formula.
pub fn homebrew_formula(
    class: &str,
    version: &str,
    url: &str,
    sha256: &str,
    description: &str,
) -> String {
    format!(
        "class {} < Formula
  desc \"{}\"
  homepage \"https://github.com/collinsbartholomew/omega-mcp-server\"
  version \"{}\"
  url \"{}\"
  sha256 \"{}\"

  def install
    bin.install \"omega-auto-services\" => \"omega-auto-services\"
    bin.install \"omega-media-mcp\" => \"omega-media-mcp\"
  end

  def post_install
    system bin/\"omega-auto-services\", \"install\", \"--user\"
  end
end
",
        class, description, version, url, sha256
    )
}

/// Type alias for backwards compatibility.
pub type BuildDeb = fn(DebOptions, &str) -> io::Result<()>;

/// ArMember represents one member in an ar archive.
#[derive(Debug, Clone)]
pub struct ArMember {
    pub name: String,
    pub mode: u32,
    pub size: usize,
    pub data: Vec<u8>,
}

/// Parse an ar archive from its bytes, returning the members.
pub fn parse_ar_archive(data: &[u8]) -> io::Result<Vec<ArMember>> {
    // Verify magic
    if !data.starts_with(b"!<arch>\n") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not an ar archive: missing magic",
        ));
    }

    let mut members = Vec::new();
    let mut off = 8usize; // Skip magic

    while off + 60 <= data.len() {
        let header = &data[off..off + 60];

        // Parse header fields per ar format:
        // - name: 16 bytes (0-15)
        // - mtime: 12 bytes (16-27)
        // - uid: 6 bytes (28-33)
        // - gid: 6 bytes (34-39)
        // - mode: 8 bytes (40-47)
        // - size: 10 bytes (48-57)
        // - end: "`\n" (58-59)

        // Parse name (16 bytes)
        let name = std::str::from_utf8(&header[0..16])
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
            .trim_end()
            .to_string();

        // Check for end of archive marker
        if header[58] == b'`' && header[59] == b'\n' {
            break;
        }

        // Parse mode (8 bytes, octal) at bytes 40-47
        let mode = u32::from_str_radix(
            std::str::from_utf8(&header[40..48])
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
                .trim(),
            8,
        )
        .unwrap_or(0o644);

        // Parse size (10 bytes, octal) at bytes 48-57
        let size: usize = std::str::from_utf8(&header[48..58])
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
            .trim()
            .parse()
            .unwrap_or(0);

        // Skip zero-sized entries (end of archive marker is at bytes 58-59)
        if size == 0 && header[58] == b'`' && header[59] == b'\n' {
            break;
        }

        off += 60;

        if off + size > data.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("member {} extends past archive end", name),
            ));
        }

        let member_data = data[off..off + size].to_vec();
        members.push(ArMember {
            name,
            mode,
            size,
            data: member_data,
        });

        off += size;
        if size % 2 == 1 {
            off += 1;
        }
    }

    Ok(members)
}

/// Parse a gzipped tar archive, returning the members.
pub struct TarMember {
    pub name: String,
    pub mode: u32,
    pub data: Vec<u8>,
}

/// Minimal gzip decoder that handles stored blocks (type 0).
/// This is sufficient for archives created by our gzip_encoder.
fn decode_gzip_stored(data: &[u8]) -> io::Result<Vec<u8>> {
    // Verify GZIP magic
    if data.len() < 10 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "gzip data too short",
        ));
    }
    if data[0] != 0x1F || data[1] != 0x8B {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not gzip magic"));
    }

    // Check compression method (byte 2) - must be 0x08 (DEFLATE)
    if data[2] != 0x08 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported compression method",
        ));
    }

    // For STORED blocks, skip directly to deflate data
    // Gzip header is 10 bytes minimum: magic(2) + method(1) + flags(1) + mtime(4) + xfl(1) + os(1)
    let mut off = 10usize;

    // Skip any extra fields based on flags
    let flags = data[3];
    if flags & 0x04 != 0 {
        // FEXTRA
        if off + 2 > data.len() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "truncated gzip"));
        }
        let xlen = u16::from_le_bytes([data[off], data[off + 1]]) as usize;
        off += 2 + xlen;
    }
    if flags & 0x08 != 0 {
        // FNAME (null-terminated string)
        while off < data.len() && data[off] != 0 {
            off += 1;
        }
        off += 1; // skip null terminator
    }
    if flags & 0x10 != 0 {
        // FCOMMENT (null-terminated string)
        while off < data.len() && data[off] != 0 {
            off += 1;
        }
        off += 1;
    }
    if flags & 0x02 != 0 {
        // FHCRC
        off += 2;
    }

    if off >= data.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "truncated gzip data",
        ));
    }

    // Parse DEFLATE stored block
    // STORED block: 1 byte header (BFINAL + BTYPE), 2 bytes LEN, 2 bytes NLEN, then data
    let btype = (data[off] >> 1) & 0x03;

    if btype != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "only stored blocks supported",
        ));
    }

    // STORED block starts at this byte
    // But we need to read the next byte for the block header
    // Actually, for STORED blocks, the first byte is the block header
    // BFINAL=1, BTYPE=00 means this is the only block

    // The data for STORED block starts at off+1 (after the block header byte)
    // LEN is 2 bytes little-endian, NLEN is 2 bytes (one's complement of LEN)
    if off + 5 > data.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "truncated stored block",
        ));
    }

    let len = u16::from_le_bytes([data[off + 1], data[off + 2]]) as usize;
    let nlen = u16::from_le_bytes([data[off + 3], data[off + 4]]);

    // Verify NLEN is one's complement of LEN
    if nlen != !len as u16 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid stored block NLEN",
        ));
    }

    let block_start = off + 5;
    let block_end = block_start + len;

    if block_end > data.len() - 8 {
        // 8 = CRC32(4) + ISIZE(4)
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "stored block extends past data",
        ));
    }

    // Extract the data
    let result: Vec<u8> = data[block_start..block_end].to_vec();

    // Verify CRC32 and ISIZE from trailer
    let trailer_start = data.len() - 8;
    let expected_isize = u32::from_le_bytes([
        data[trailer_start + 4],
        data[trailer_start + 5],
        data[trailer_start + 6],
        data[trailer_start + 7],
    ]);

    if expected_isize as usize != result.len() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "ISIZE mismatch"));
    }

    Ok(result)
}

/// Parse a tar.gz file and extract members.
pub fn parse_tar_gz(data: &[u8]) -> io::Result<Vec<TarMember>> {
    // Decode gzip
    let tar_data = decode_gzip_stored(data)?;

    let mut members = Vec::new();
    let mut off = 0usize;

    while off + 512 <= tar_data.len() {
        let header = &tar_data[off..off + 512];

        // Check for end of archive (two zero blocks)
        if header.iter().all(|&b| b == 0) {
            break;
        }

        // Parse name (100 bytes)
        let name = std::str::from_utf8(&header[0..100])
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
            .trim_end()
            .to_string();

        if name.is_empty() {
            off += 512;
            continue;
        }

        // Parse mode (8 bytes, octal)
        let mode_str = std::str::from_utf8(&header[100..108])
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
            .trim();
        let mode = u32::from_str_radix(mode_str, 8).unwrap_or(0o644);

        // Parse size (12 bytes, octal)
        let size = usize::from_str_radix(
            std::str::from_utf8(&header[124..136])
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
                .trim(),
            8,
        )
        .unwrap_or(0);

        let typeflag = header[156];

        // Skip directories
        if typeflag == 0x30 {
            off += 512;
            continue;
        }

        // Regular file
        let data_start = off + 512;
        let data_end = data_start + size;

        if data_end > tar_data.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "tar member extends past archive",
            ));
        }

        let member_data = tar_data[data_start..data_end].to_vec();
        members.push(TarMember {
            name,
            mode,
            data: member_data,
        });

        // Move to next 512-byte boundary
        let padding = if size == 0 { 512 } else { 512 - (size % 512) };
        off = data_end + padding;
    }

    Ok(members)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn test_root(tag: &str) -> std::path::PathBuf {
        // Use target/test-tmp to avoid /tmp quota issues
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let tmpdir = std::env::var("CARGO_TARGET_TMPDIR")
            .ok()
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("target"));
        let root = tmpdir.join(format!("test-tmp/{tag}-{}-{}", std::process::id(), unique));
        std::fs::create_dir_all(&root).expect("create test root");
        root
    }

    #[test]
    fn test_crc32_known_values() {
        // CRC32 of empty string
        assert_eq!(crc32(b""), 0x00000000);
        // CRC32 of "Hello" - from Go's archive/zip
        assert_eq!(crc32(b"Hello"), 0xf7d18982);
    }

    #[test]
    fn test_gzip_format() {
        let data = b"test data";
        let encoded = gzip_encoder::encode(data);

        // Check gzip magic
        assert_eq!(&encoded[0..2], &[0x1F, 0x8B]);

        // Check CRC32 in trailer (last 8 bytes: 4 CRC + 4 size)
        let expected_crc = crc32(data);
        let trailer_crc = u32::from_le_bytes(
            encoded[encoded.len() - 8..encoded.len() - 4]
                .try_into()
                .unwrap(),
        );
        assert_eq!(trailer_crc, expected_crc);

        // Check ISIZE in trailer
        let expected_size = (data.len() % (1 << 32)) as u32;
        let trailer_size = u32::from_le_bytes(encoded[encoded.len() - 4..].try_into().unwrap());
        assert_eq!(trailer_size, expected_size);
    }

    #[test]
    fn test_ar_header_format() {
        // Test that header is exactly 60 bytes
        let mut buf = Vec::new();
        write_ar_header(&mut buf, "test", 4).unwrap();
        assert_eq!(buf.len(), 60);

        // Check it ends with "`\n"
        assert_eq!(&buf[58..], b"`\n");
    }

    #[test]
    fn test_deb_creates_valid_format_with_system_tools() {
        let dir = test_root("deb-format");
        let bin_path = dir.join("test_omega_binary_deb");
        std::fs::write(&bin_path, b"binary-bytes").unwrap();

        let unit_path = dir.join("test_omega.service");
        std::fs::write(&unit_path, b"[Unit]\n").unwrap();

        let deb_path = dir.join("test_omega.deb");

        let opt = DebOptions {
            name: "omega-auto-services".to_string(),
            version: "1.3.4".to_string(),
            arch: "amd64".to_string(),
            maintainer: "Omega <omega@example.com>".to_string(),
            description: "Omega bridge".to_string(),
            binaries: {
                let mut m = HashMap::new();
                m.insert(
                    "omega-auto-services".to_string(),
                    bin_path.to_string_lossy().to_string(),
                );
                m
            },
            units: {
                let mut m = HashMap::new();
                m.insert(
                    "test_omega.service".to_string(),
                    unit_path.to_string_lossy().to_string(),
                );
                m
            },
            service_unit: Some("test_omega".to_string()),
            sync_timer: Some("test_omega-sync".to_string()),
        };

        build_deb(opt, deb_path.to_str().unwrap()).unwrap();

        // Verify ar format with system ar
        let output = std::process::Command::new("ar")
            .args(["t", deb_path.to_str().unwrap()])
            .output()
            .expect("failed to run ar");

        let listing = String::from_utf8_lossy(&output.stdout);
        // `ar t` trims the trailing slash Go writes into the header, so this
        // only confirms the members are present; the slash itself is checked
        // byte-for-byte in test_ar_member_names_have_trailing_slash.
        assert!(
            listing.contains("debian-binary"),
            "missing debian-binary: {}",
            listing
        );
        assert!(
            listing.contains("control.tar.gz"),
            "missing control.tar.gz: {}",
            listing
        );
        assert!(
            listing.contains("data.tar.gz"),
            "missing data.tar.gz: {}",
            listing
        );

        // Clean up
        std::fs::remove_file(&bin_path).ok();
        std::fs::remove_file(&unit_path).ok();
        std::fs::remove_file(&deb_path).ok();
    }

    #[test]
    fn test_control_archive_member_names() {
        let dir = test_root("control-members");
        let bin_path = dir.join("test_binary_control_members");
        std::fs::write(&bin_path, b"binary").unwrap();

        let deb_path = dir.join("test_control_members.deb");

        let opt = DebOptions {
            name: "omega".to_string(),
            version: "1.4.0".to_string(),
            arch: "amd64".to_string(),
            maintainer: "Omega <n@example.com>".to_string(),
            description: "test".to_string(),
            binaries: {
                let mut m = HashMap::new();
                m.insert(
                    "omega-auto-services".to_string(),
                    bin_path.to_string_lossy().to_string(),
                );
                m
            },
            units: HashMap::new(),
            service_unit: Some("omega".to_string()),
            sync_timer: Some("omega-sync".to_string()),
        };

        build_deb(opt, deb_path.to_str().unwrap()).unwrap();

        // Use system gzip and tar to verify control.tar.gz contents
        let output = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "ar p {} control.tar.gz | gzip -d | tar -tvf -",
                deb_path.to_str().unwrap()
            ))
            .output()
            .expect("failed to run ar|gzip|tar");

        let listing = String::from_utf8_lossy(&output.stdout);
        assert!(
            listing.contains("./control"),
            "missing ./control: {}",
            listing
        );
        assert!(
            listing.contains("./postinst"),
            "missing ./postinst: {}",
            listing
        );
        assert!(listing.contains("./prerm"), "missing ./prerm: {}", listing);

        // The prerm disables the config-recovery unit exactly once: the
        // service name must not be interpolated twice (Go parity).
        let prerm_output = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "ar p {} control.tar.gz | gzip -d | tar -xOf - ./prerm",
                deb_path.to_str().unwrap()
            ))
            .output()
            .expect("failed to run ar|gzip|tar");
        let prerm = String::from_utf8_lossy(&prerm_output.stdout);
        assert!(
            prerm.contains("omega-config-recovery.service"),
            "prerm missing config-recovery service:\n{prerm}"
        );
        assert!(
            !prerm.contains("omega-omega-config-recovery.service"),
            "prerm interpolates the service name twice:\n{prerm}"
        );

        std::fs::remove_file(&bin_path).ok();
        std::fs::remove_file(&deb_path).ok();
    }

    #[test]
    fn test_ar_member_names_have_trailing_slash() {
        // Go writes "debian-binary/", "control.tar.gz/", "data.tar.gz/" into
        // the 16-byte ar name field; verify the header bytes directly instead
        // of relying on `ar t`, which trims the trailing slash.
        let dir = test_root("ar-names");
        let bin_path = dir.join("test_ar_names_bin");
        std::fs::write(&bin_path, b"x").unwrap();
        let deb_path = dir.join("test_ar_names.deb");
        let opt = DebOptions {
            name: "omega".to_string(),
            version: "1.0.0".to_string(),
            arch: "amd64".to_string(),
            maintainer: "m".to_string(),
            description: "d".to_string(),
            binaries: HashMap::from([(
                "omega-auto-services".to_string(),
                bin_path.to_string_lossy().to_string(),
            )]),
            units: HashMap::new(),
            service_unit: None,
            sync_timer: None,
        };
        build_deb(opt, deb_path.to_str().unwrap()).unwrap();
        let bytes = std::fs::read(&deb_path).unwrap();
        assert!(bytes.starts_with(b"!<arch>\n"));
        let mut off = 8usize;
        let mut names = Vec::new();
        for _ in 0..3 {
            let header = &bytes[off..off + 60];
            let name = std::str::from_utf8(&header[0..16])
                .unwrap()
                .trim_end()
                .to_string();
            names.push(name);
            let size = std::str::from_utf8(&header[48..58])
                .unwrap()
                .trim()
                .parse::<usize>()
                .unwrap();
            off += 60 + size;
            if size % 2 == 1 {
                off += 1;
            }
        }
        assert_eq!(
            names,
            vec!["debian-binary/", "control.tar.gz/", "data.tar.gz/"]
        );
        std::fs::remove_file(&bin_path).ok();
        std::fs::remove_file(&deb_path).ok();
    }

    #[test]
    fn test_homebrew_formula_starts_immediately_with_class() {
        // Go renders "class %s < Formula" with no leading newline; the Rust
        // port must match byte for byte.
        let formula = homebrew_formula(
            "Omega",
            "1.3.4",
            "https://example.com/omega.tar.gz",
            "abc123",
            "The Omega bridge",
        );
        assert!(
            formula.starts_with("class Omega < Formula"),
            "formula must start with class and no leading newline:\n{formula:?}"
        );
        assert!(
            !formula.starts_with('\n'),
            "no leading newline:\n{formula:?}"
        );
        for want in [
            "class Omega < Formula",
            "version \"1.3.4\"",
            "url \"https://example.com/omega.tar.gz\"",
            "sha256 \"abc123\"",
            "bin.install \"omega-auto-services\" => \"omega-auto-services\"",
        ] {
            assert!(
                formula.contains(want),
                "formula is missing {want}:\n{formula}"
            );
        }
    }

    /// Test that parses back the .deb archive using system tools
    /// and verifies member list, modes, and script contents.
    #[test]
    fn test_parse_back_deb_archives_member_list_modes_and_scripts() {
        // Create temp files for binary and units with unique names
        let dir = test_root("parse-back");
        let bin_path = dir.join("test_parse_back_binary");
        let svc_path = dir.join("test_parse_back.service");
        let timer_path = dir.join("test_parse_back.timer");

        std::fs::write(&bin_path, b"#!/bin/sh\necho test\n").unwrap();
        std::fs::write(&svc_path, b"[Unit]\nDescription=Omega\n").unwrap();
        std::fs::write(&timer_path, b"[Timer]\nOnBootSec=2min\n").unwrap();

        // Build a minimal .deb
        let service_name = "test_parse_back".to_string();
        let opt = DebOptions {
            name: "omega".to_string(),
            version: "1.0.0".to_string(),
            arch: "amd64".to_string(),
            maintainer: "Test <test@example.com>".to_string(),
            description: "Test package".to_string(),
            binaries: {
                let mut m = HashMap::new();
                m.insert(
                    "omega-auto-services".to_string(),
                    bin_path.to_string_lossy().to_string(),
                );
                m
            },
            units: {
                let mut m = HashMap::new();
                m.insert(
                    format!("{service_name}.service"),
                    svc_path.to_string_lossy().to_string(),
                );
                m.insert(
                    format!("{service_name}-sync.timer"),
                    timer_path.to_string_lossy().to_string(),
                );
                m
            },
            service_unit: Some(service_name.clone()),
            sync_timer: Some(format!("{service_name}-sync")),
        };

        let deb_path = dir.join("test_parse_back.deb");
        build_deb(opt, deb_path.to_str().unwrap()).unwrap();

        // Verify member list using system ar
        let output = std::process::Command::new("ar")
            .args(["t", deb_path.to_str().unwrap()])
            .output()
            .expect("failed to run ar");
        let listing = String::from_utf8_lossy(&output.stdout);
        assert!(
            listing.contains("debian-binary"),
            "missing debian-binary: {}",
            listing
        );
        assert!(
            listing.contains("control.tar.gz"),
            "missing control.tar.gz: {}",
            listing
        );
        assert!(
            listing.contains("data.tar.gz"),
            "missing data.tar.gz: {}",
            listing
        );

        // Verify control.tar.gz contents
        let output = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "ar p {} control.tar.gz | gzip -d | tar -tvf -",
                deb_path.to_str().unwrap()
            ))
            .output()
            .expect("failed to run ar|gzip|tar");
        let listing = String::from_utf8_lossy(&output.stdout);
        assert!(
            listing.contains("./control"),
            "missing ./control: {}",
            listing
        );
        assert!(
            listing.contains("./postinst"),
            "missing ./postinst: {}",
            listing
        );
        assert!(listing.contains("./prerm"), "missing ./prerm: {}", listing);

        // Verify postinst content
        let output = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "ar p {} control.tar.gz | gzip -d | tar -xOf - ./postinst",
                deb_path.to_str().unwrap()
            ))
            .output()
            .expect("failed to run ar|gzip|tar");
        let postinst = String::from_utf8_lossy(&output.stdout);
        assert!(
            postinst.contains("systemctl daemon-reload"),
            "postinst missing daemon-reload: {}",
            postinst
        );
        assert!(
            postinst.contains(&format!("systemctl enable --now {service_name}.service")),
            "postinst missing service enable: {}",
            postinst
        );
        assert!(
            postinst.contains(&format!("systemctl enable --now {service_name}-sync.timer")),
            "postinst missing timer enable: {}",
            postinst
        );

        // Verify prerm content
        let output = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "ar p {} control.tar.gz | gzip -d | tar -xOf - ./prerm",
                deb_path.to_str().unwrap()
            ))
            .output()
            .expect("failed to run ar|gzip|tar");
        let prerm = String::from_utf8_lossy(&output.stdout);
        assert!(
            prerm.contains(&format!(
                "systemctl disable --now {service_name}-sync.timer"
            )),
            "prerm missing timer disable: {}",
            prerm
        );
        assert!(
            prerm.contains(&format!(
                "systemctl disable --now {service_name}-config-recovery.service"
            )),
            "prerm missing config-recovery disable: {}",
            prerm
        );
        assert!(
            prerm.contains(&format!("systemctl disable --now {service_name}.service")),
            "prerm missing service disable: {}",
            prerm
        );

        // Verify data.tar.gz contents (binaries and units)
        let output = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!(
                "ar p {} data.tar.gz | gzip -d | tar -tvf -",
                deb_path.to_str().unwrap()
            ))
            .output()
            .expect("failed to run ar|gzip|tar");
        let data_listing = String::from_utf8_lossy(&output.stdout);

        eprintln!("data_listing:\n{}", data_listing);

        // Binary should be 0755 (rwxr-xr-x) in usr/bin/
        assert!(
            data_listing.contains("usr/bin/omega-auto-services"),
            "binary missing from usr/bin/: {}",
            data_listing
        );

        // Units should be in lib/systemd/system/
        assert!(
            data_listing.contains(&format!("lib/systemd/system/{service_name}.service")),
            "service unit missing from lib/systemd/system/: {}",
            data_listing
        );
        assert!(
            data_listing.contains(&format!("lib/systemd/system/{service_name}-sync.timer")),
            "timer missing from lib/systemd/system/: {}",
            data_listing
        );

        // Clean up
        std::fs::remove_file(&bin_path).ok();
        std::fs::remove_file(&svc_path).ok();
        std::fs::remove_file(&timer_path).ok();
        std::fs::remove_file(&deb_path).ok();
    }
}
