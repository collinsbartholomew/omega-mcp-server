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

impl Default for DebOptions {
    fn default() -> Self {
        Self {
            name: String::new(),
            version: String::new(),
            arch: String::new(),
            maintainer: String::new(),
            description: String::new(),
            binaries: HashMap::new(),
            units: HashMap::new(),
            service_unit: None,
            sync_timer: None,
        }
    }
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

/// DEFLATE encoder for stored (uncompressed) blocks.
mod deflate {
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

/// GZIP encoder producing valid .gz files with DEFLATE stored blocks.
mod gzip_encoder {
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

    // Pad to 512-byte boundary
    let padding = if entry.body.is_empty() {
        512
    } else {
        512 - (entry.body.len() % 512)
    };
    w.write_all(&[0u8; 512][..padding.min(512)])?;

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
    // name/mtime/uid/gid/mode/size + "`\n"
    let name_padded = format!("{:<16}", name);
    let mtime_padded = format!("{:<12}", "0");
    let uid_padded = format!("{:<6}", "0");
    let gid_padded = format!("{:<6}", "0");
    let mode_padded = format!("{:<8}", "644");
    let size_padded = format!("{:<10}", size);

    write!(
        w,
        "{}{}{}{}{}{}`\n",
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
        "#!/bin/sh\nset -e\nsystemctl disable --now {}.timer || true\nsystemctl disable --now {}-{}-config-recovery.service || true\nsystemctl disable --now {}.service || true\n",
        sync, service, service, service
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
        "
class {} < Formula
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper to decode hex string to bytes (no external crate)
    fn hex_decode(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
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
        let dir = std::env::temp_dir();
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
        let dir = std::env::temp_dir();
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

        std::fs::remove_file(&bin_path).ok();
        std::fs::remove_file(&deb_path).ok();
    }
}
