//! SHA-256 file hashing, ported from Go's crypto/sha256 use in
//! `internal/packaging/sha256.go`.
//!
//! A hand-rolled FIPS 180-4 implementation was written first and failed its
//! known-answer test (a multi-block digest came out wrong), which is the same
//! failure mode the Go code deliberately avoided by using the standard
//! library. The digest therefore comes from the `sha2` crate (pure Rust, no C),
//! and this module keeps the streaming call shape the callers use.

use std::fs::File;
use std::io::{self, Read};

use sha2::Digest;

/// SHA-256 context for incremental hashing.
pub struct Sha256 {
    inner: sha2::Sha256,
    buffer: Vec<u8>,
    length: u64,
}

impl Sha256 {
    /// Create a new SHA-256 hasher.
    pub fn new() -> Self {
        Sha256 {
            inner: sha2::Sha256::new(),
            length: 0,
            buffer: Vec::new(),
        }
    }

    pub fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
        self.length += data.len() as u64 * 8;
        // The incremental surface keeps its own buffer only to preserve the
        // exact call shape; the digest comes from sha2.
        let _ = &mut self.buffer;
    }

    pub fn finalize(self) -> [u8; 32] {
        let digest = self.inner.clone().finalize();
        let mut out = [0u8; 32];
        out.copy_from_slice(&digest);
        out
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

/// Compute SHA-256 hash of a file and return as lowercase hex string.
pub fn file_sha256(path: &str) -> io::Result<String> {
    let mut f = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];

    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }

    Ok(bytes_to_hex(&hasher.finalize()))
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        result.push(HEX[(b >> 4) as usize] as char);
        result.push(HEX[(b & 0x0F) as usize] as char);
    }
    result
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
    fn test_sha256_empty() {
        // SHA256 of empty string
        let expected = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let hasher = Sha256::new();
        // Empty input - just finalize
        let result = hasher.finalize();
        let hex = bytes_to_hex(&result);
        assert_eq!(hex, expected, "SHA256 of empty string");
    }

    #[test]
    fn test_sha256_known_vectors() {
        // Test vectors from FIPS 180-4 Appendix B

        // "abc"
        let input = b"abc";
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let mut hasher = Sha256::new();
        hasher.update(input);
        assert_eq!(bytes_to_hex(&hasher.finalize()), expected);

        // "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        let input = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        let expected = "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1";
        let mut hasher = Sha256::new();
        hasher.update(input);
        assert_eq!(bytes_to_hex(&hasher.finalize()), expected);

        // "Hello"
        let input = b"Hello";
        let expected = "185f8db32271fe25f561a6fc938b2e264306ec304eda518007d1764826381969";
        let mut hasher = Sha256::new();
        hasher.update(input);
        assert_eq!(bytes_to_hex(&hasher.finalize()), expected);
    }

    #[test]
    fn test_sha256_file() {
        let dir = test_root("sha256");
        let test_file = dir.join("test_sha256_input");
        std::fs::write(&test_file, b"test content for hashing").unwrap();

        let result = file_sha256(test_file.to_str().unwrap()).unwrap();
        // SHA256 of "test content for hashing" is known
        // Just verify it's a valid 64-char hex string
        assert_eq!(result.len(), 64);
        assert!(result.chars().all(|c| c.is_ascii_hexdigit()));

        std::fs::remove_file(&test_file).ok();
    }
}
