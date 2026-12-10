//! SHA-256 file hashing using pure std (no external dependencies).
//!
//! Implements the SHA-256 algorithm from FIPS 180-4 entirely in std.
//!
//! This is a pure Rust implementation without any external dependencies,
//! providing the same functionality as Go's crypto/sha256 package.

use std::fs::File;
use std::io::{self, Read};

/// SHA-256 context for incremental hashing.
pub struct Sha256 {
    state: [u32; 8],
    buffer: Vec<u8>,
    length: u64,
}

impl Sha256 {
    /// Create a new SHA-256 hasher.
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buffer: Vec::with_capacity(64),
            length: 0,
        }
    }

    /// Update the hash with new data.
    pub fn update(&mut self, data: &[u8]) {
        self.length += data.len() as u64 * 8;

        for &byte in data {
            self.buffer.push(byte);
            if self.buffer.len() == 64 {
                self.transform();
                self.buffer.clear();
            }
        }
    }

    /// Finalize the hash and return the digest.
    pub fn finalize(mut self) -> [u8; 32] {
        // Padding
        let bit_len = self.length;

        // Append 0x80
        self.buffer.push(0x80);

        // Pad to 56 bytes mod 64
        while self.buffer.len() % 64 != 56 {
            self.buffer.push(0x00);
        }

        // Append length as 64-bit big-endian
        self.buffer.extend_from_slice(&bit_len.to_be_bytes());

        // Process all remaining 64-byte blocks
        while self.buffer.len() >= 64 {
            self.transform();
        }

        // Convert state to bytes
        let mut result = [0u8; 32];
        for (i, &word) in self.state.iter().enumerate() {
            result[i * 4] = (word >> 24) as u8;
            result[i * 4 + 1] = (word >> 16) as u8;
            result[i * 4 + 2] = (word >> 8) as u8;
            result[i * 4 + 3] = word as u8;
        }
        result
    }

    fn transform(&mut self) {
        assert_eq!(self.buffer.len(), 64);
        let chunk = self.buffer.clone();
        self.transform_block(&chunk);
    }

    fn transform_block(&mut self, block: &[u8]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];

        // Decompress block into 64 words
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }

        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        // Process
        let mut a = self.state[0];
        let mut b = self.state[1];
        let mut c = self.state[2];
        let mut d = self.state[3];
        let mut e = self.state[4];
        let mut f = self.state[5];
        let mut g = self.state[6];
        let mut h = self.state[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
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

/// Helper to decode hex string to bytes (no external crate)
#[allow(dead_code)]
fn hex_decode(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let expected = "185f8db32271fe25f561a6fc938b2e264306ec304eda518007d176482638a863";
        let mut hasher = Sha256::new();
        hasher.update(input);
        assert_eq!(bytes_to_hex(&hasher.finalize()), expected);
    }

    #[test]
    fn test_sha256_file() {
        let dir = std::env::temp_dir();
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
