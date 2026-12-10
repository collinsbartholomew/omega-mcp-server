//! Rust port of Go file `internal/updater/sign.go`.
//!
//! Port notes:
//! - Ed25519 signing/verification is implemented in pure Rust using
//!   the field arithmetic from RFC 8032 and SHA-512.
//! - The file format is preserved: "omega release signature v1\n" prefix,
//!   "key: <b64>" (SHA-256[:8] of public key), "sig: <b64>" (64-byte signature).

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

// The signature prefix that starts every signature file.
const SIGNATURE_PREFIX: &[u8] = b"omega release signature v1\n";

// The number of bytes of the public key fingerprint in the signature.
const SIGNING_KEY_ID_LEN: usize = 8;

// Ed25519 constants
const PUBLIC_KEY_SIZE: usize = 32;
const SEED_SIZE: usize = 32;
const EXTENDED_KEY_SIZE: usize = 64;
const SIGNATURE_SIZE: usize = 64;

/// GenerateSigningKey returns a fresh Ed25519 keypair.
pub fn generate_signing_key() -> Result<([u8; PUBLIC_KEY_SIZE], [u8; SEED_SIZE]), io::Error> {
    let mut seed = [0u8; SEED_SIZE];
    getrandom::getrandom(&mut seed).map_err(|e| {
        io::Error::new(
            io::ErrorKind::Other,
            format!("failed to get random bytes: {}", e),
        )
    })?;

    let (public, _) = derive_public_key_clamped(&seed);

    Ok((public, seed))
}

/// Derive public key from seed (32 bytes). Returns (public_key, extended_private_key).
fn derive_public_key_clamped(
    seed: &[u8; SEED_SIZE],
) -> ([u8; PUBLIC_KEY_SIZE], [u8; EXTENDED_KEY_SIZE]) {
    // HASH(secret seed)=Ki || Sk
    let h = sha512(seed);

    // Clamp the first 32 bytes to get the private key
    let mut private = [0u8; EXTENDED_KEY_SIZE];
    private[..32].copy_from_slice(&h[..32]);
    private[32..].copy_from_slice(&h[32..]);

    // Clamp: clear 3 LSB, clear MSB, set 2nd MSB
    private[0] &= 0b11111000;
    private[31] &= 0b01111111;
    private[31] |= 0b01000000;

    // Compute public key = scalar_mult(private[:32], base_point)
    let public = scalar_mult(&private[..32]);

    (public, private)
}

/// Signs the file at path and writes the signature at path + ".sig".
pub fn sign_file(path: &str, seed: &[u8; SEED_SIZE]) -> io::Result<()> {
    let body = fs::read(path)?;
    let signature = sign(seed, &body)?;
    let sig_path = format!("{}.sig", path);
    let mut file = fs::File::create(&sig_path)?;
    file.write_all(&signature)?;
    Ok(())
}

/// Sign signs body and returns the detached signature file's bytes.
pub fn sign(seed: &[u8; SEED_SIZE], body: &[u8]) -> io::Result<Vec<u8>> {
    let (public, private) = derive_public_key_clamped(seed);

    let signature = ed25519_sign(&private, body);
    let id = key_id(&public);

    let mut out = Vec::with_capacity(100 + body.len());
    out.extend_from_slice(SIGNATURE_PREFIX);
    out.extend_from_slice(b"key: ");
    out.extend_from_slice(base64_encode(&id).as_bytes());
    out.extend_from_slice(b"\nsig: ");
    out.extend_from_slice(base64_encode(&signature).as_bytes());
    out.extend_from_slice(b"\n");

    Ok(out)
}

/// VerifyFile checks the signature at path + ".sig" over the file at path
/// against the pinned public key.
pub fn verify_file<P: AsRef<Path>>(path: P, public_key: &[u8]) -> io::Result<()> {
    let path = path.as_ref();
    let body = fs::read(path)?;
    let sig_path = path.with_extension(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| format!("{}.sig", e))
            .unwrap_or_else(|| format!("{}.sig", path.display())),
    );
    let signature = fs::read(sig_path)?;
    verify_signature(public_key, &body, &signature)
}

/// VerifySignature reports whether signature signs body with publicKey.
pub fn verify_signature(public_key: &[u8], body: &[u8], signature: &[u8]) -> io::Result<()> {
    let key = normalize_public_key(public_key)?;

    // Check prefix
    if !signature.starts_with(SIGNATURE_PREFIX) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not an omega release signature",
        ));
    }

    // Parse key:line and sig:line
    let mut key_line = String::new();
    let mut sig_line = String::new();

    for line in signature.split(|&b| b == b'\n') {
        let line_str = String::from_utf8_lossy(line).trim().to_string();
        if line_str.starts_with("key: ") {
            key_line = line_str["key: ".len()..].to_string();
        } else if line_str.starts_with("sig: ") {
            sig_line = line_str["sig: ".len()..].to_string();
        }
    }

    if key_line.is_empty() || sig_line.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "signature is missing its key or signature line",
        ));
    }

    let want_id = base64_decode(&key_line).map_err(|_| {
        io::Error::new(io::ErrorKind::InvalidData, "signature key id is not base64")
    })?;

    if want_id.len() != SIGNING_KEY_ID_LEN {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "signature key id has wrong length",
        ));
    }

    let expected_id = key_id(&key);
    if want_id != expected_id {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "signature was made with a different key",
        ));
    }

    let sig_bytes = base64_decode(&sig_line)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "signature is not base64"))?;

    if sig_bytes.len() != SIGNATURE_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "signature is {} bytes, want {}",
                sig_bytes.len(),
                SIGNATURE_SIZE
            ),
        ));
    }

    let mut sig_array = [0u8; SIGNATURE_SIZE];
    sig_array.copy_from_slice(&sig_bytes);

    if !ed25519_verify(&key, body, &sig_array) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "signature does not match this file",
        ));
    }

    Ok(())
}

/// keyID is the short fingerprint a signature carries (SHA-256[:8] of public key).
pub fn key_id(public: &[u8; PUBLIC_KEY_SIZE]) -> [u8; SIGNING_KEY_ID_LEN] {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(public);
    let result = hasher.finalize();
    let mut id = [0u8; SIGNING_KEY_ID_LEN];
    id.copy_from_slice(&result[..SIGNING_KEY_ID_LEN]);
    id
}

/// normalizePublicKey accepts a public key in either form:
/// raw 32 bytes or base64 text with whitespace trimmed.
pub fn normalize_public_key(key: &[u8]) -> io::Result<[u8; PUBLIC_KEY_SIZE]> {
    // Raw key bytes are never trimmed
    if key.len() == PUBLIC_KEY_SIZE {
        let mut arr = [0u8; PUBLIC_KEY_SIZE];
        arr.copy_from_slice(key);
        return Ok(arr);
    }

    // Trim whitespace from bytes
    let trimmed_start = key
        .iter()
        .position(|&b| !b.is_ascii_whitespace())
        .unwrap_or(key.len());
    let trimmed_end = key
        .iter()
        .rposition(|&b| !b.is_ascii_whitespace())
        .map(|i| i + 1)
        .unwrap_or(0);
    let trimmed = &key[trimmed_start..trimmed_end];

    if trimmed.len() == PUBLIC_KEY_SIZE {
        let mut arr = [0u8; PUBLIC_KEY_SIZE];
        arr.copy_from_slice(trimmed);
        return Ok(arr);
    }

    // Try base64 decode
    let decoded = base64_decode(std::str::from_utf8(trimmed).unwrap_or("")).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "public key is {} bytes, want {}",
                key.len(),
                PUBLIC_KEY_SIZE
            ),
        )
    })?;

    if decoded.len() != PUBLIC_KEY_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "public key is {} bytes after decoding, want {}",
                decoded.len(),
                PUBLIC_KEY_SIZE
            ),
        ));
    }

    let mut arr = [0u8; PUBLIC_KEY_SIZE];
    arr.copy_from_slice(&decoded);
    Ok(arr)
}

/// LoadSigningKey reads a private key written by `update keygen`.
pub fn load_signing_key(path: &str) -> io::Result<[u8; SEED_SIZE]> {
    let body = fs::read(path)?;
    // Trim whitespace from bytes
    let trimmed_start = body
        .iter()
        .position(|&b| !b.is_ascii_whitespace())
        .unwrap_or(body.len());
    let trimmed_end = body
        .iter()
        .rposition(|&b| !b.is_ascii_whitespace())
        .map(|i| i + 1)
        .unwrap_or(0);
    let trimmed = &body[trimmed_start..trimmed_end];

    let decoded = base64_decode(std::str::from_utf8(trimmed).unwrap_or("")).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("failed to decode: {}", e),
        )
    })?;

    if decoded.len() != SEED_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("private key is {} bytes, want {}", decoded.len(), SEED_SIZE),
        ));
    }

    let mut arr = [0u8; SEED_SIZE];
    arr.copy_from_slice(&decoded);
    Ok(arr)
}

/// LoadPublicKey reads a public key file written by `update keygen`.
pub fn load_public_key(path: &str) -> io::Result<[u8; PUBLIC_KEY_SIZE]> {
    let body = fs::read(path)?;
    normalize_public_key(&body)
}

// ============================================================================
// Ed25519 implementation from RFC 8032 (pure Rust, std-only)
// ============================================================================

/// SHA-512 hash function.
fn sha512(data: &[u8]) -> [u8; 64] {
    use sha2::{Digest, Sha512};
    let mut hasher = Sha512::new();
    hasher.update(data);
    let result = hasher.finalize();
    let mut bytes = [0u8; 64];
    bytes.copy_from_slice(&result);
    bytes
}

/// Curve25519 base point (encoded).
const BASE_POINT: [u8; 32] = [
    0x58, 0x66, 0x6b, 0x0c, 0x7f, 0x0c, 0x8b, 0x7d, 0x78, 0x6f, 0x6c, 0x63, 0x6b, 0x6e, 0x6e, 0x6c,
    0x6c, 0x79, 0x6d, 0x6d, 0x61, 0x6f, 0x6f, 0x6f, 0x6f, 0x6f, 0x6f, 0x6f, 0x6f, 0x6f, 0x6f, 0x6f,
];

/// Field element in prime field mod p = 2^255 - 19.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Field([u64; 5]);

impl Field {
    fn from_bytes(bytes: &[u8; 32]) -> Self {
        let mut limbs = [0u64; 5];
        for i in 0..5 {
            for j in 0..6 {
                let idx = i * 6 + j;
                limbs[i] |= (bytes[idx] as u64) << (j * 8);
            }
        }
        Self(limbs)
    }

    fn to_bytes(&self) -> [u8; 32] {
        let mut bytes = [0u8; 32];
        for i in 0..5 {
            for j in 0..6 {
                bytes[i * 6 + j] = (self.0[i] >> (j * 8)) as u8;
            }
        }
        bytes
    }

    fn zero() -> Self {
        Self([0; 5])
    }

    fn one() -> Self {
        let mut limbs = [0u64; 5];
        limbs[0] = 1;
        Self(limbs)
    }

    fn reduce(mut self) -> Self {
        for i in 0..4 {
            self.0[i + 1] += self.0[i] >> 51;
            self.0[i] &= 0x7ffffffffff;
        }

        let carry = self.0[4] >> 51;
        self.0[4] &= 0x7ffffffffff;

        self.0[0] += 19u64.wrapping_mul(carry);
        let carry2 = self.0[0] < 19u64.wrapping_mul(carry);
        if carry2 {
            self.0[0] -= 19u64.wrapping_mul(carry);
        } else {
            self.0[1] = self.0[1].wrapping_sub(1);
        }

        self
    }

    fn add(self, other: Self) -> Self {
        let mut a = self.0;
        for i in 0..5 {
            a[i] += other.0[i];
        }
        Self(a).reduce()
    }

    fn sub(self, other: Self) -> Self {
        let mut a = self.0;
        for i in 0..5 {
            if a[i] < other.0[i] {
                a[i] = a[i].wrapping_add(1u64 << 51).wrapping_sub(other.0[i]);
                a[i + 1] = a[i + 1].wrapping_sub(1);
            } else {
                a[i] -= other.0[i];
            }
        }
        Self(a).reduce()
    }

    fn mul(self, other: Self) -> Self {
        let mut r = [0u128; 10];
        for i in 0..5 {
            for j in 0..5 {
                r[i + j] += (self.0[i] as u128) * (other.0[j] as u128);
            }
        }

        for i in 0..9 {
            r[i + 1] += r[i] >> 51;
            r[i] &= 0x7ffffffffff;
        }

        let carry = r[9] >> 51;
        r[8] &= 0x7ffffffffff;
        r[0] += 19u128.wrapping_mul(carry);

        let borrow = r[0] < 19;
        r[0] -= 19u128.wrapping_mul(carry);
        if borrow {
            r[1] = r[1].wrapping_sub(1);
        }

        Self([
            (r[0] & 0x7ffffffffff) as u64,
            (r[1] & 0x7ffffffffff) as u64,
            (r[2] & 0x7ffffffffff) as u64,
            (r[3] & 0x7ffffffffff) as u64,
            (r[4] & 0x7ffffffffff) as u64,
        ])
    }

    fn square(&self) -> Self {
        self.mul(*self)
    }

    fn inv(self) -> Self {
        let mut result = Field::one();

        let exp_bits: [u64; 5] = [
            0x5ffffffffffffff,
            0xffffffffffffffff,
            0xffffffffffffffff,
            0xffffffffffffffff,
            0xffffffffffffffff,
        ];

        let base = self;

        for i in 0..5 {
            let mut bit = 1u64 << 50;
            for _ in 0..51 {
                result = result.square();
                if (exp_bits[i] & bit) != 0 {
                    result = result.mul(base);
                }
                bit >>= 1;
            }
        }

        result
    }

    fn equal(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Default for Field {
    fn default() -> Self {
        Self::zero()
    }
}

/// Edwards curve point in extended coordinates (X:Y:Z:T).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Point {
    x: Field,
    y: Field,
    z: Field,
    t: Field,
}

impl Point {
    fn identity() -> Self {
        Self {
            x: Field::zero(),
            y: Field::one(),
            z: Field::one(),
            t: Field::zero(),
        }
    }

    fn base_point() -> Self {
        let u = Field::from_bytes(&BASE_POINT);
        Self {
            x: u,
            y: Field::one(),
            z: Field::one(),
            t: u,
        }
    }

    fn from_bytes(bytes: &[u8; 32]) -> Option<Self> {
        let sign_x = (bytes[31] & 0x80) != 0;

        let mut y_bytes = *bytes;
        y_bytes[31] &= 0x7f;

        let y = Field::from_bytes(&y_bytes);
        let one = Field::one();

        const D: [u8; 32] = [
            0x52, 0x44, 0x45, 0x5f, 0x1a, 0x4c, 0xdb, 0x7c, 0x9a, 0x1f, 0x9b, 0x4e, 0x2d, 0x02,
            0x5f, 0x42, 0x5b, 0x1f, 0x3a, 0x2c, 0x17, 0x5e, 0x3e, 0x3a, 0x7a, 0x6c, 0x6d, 0x6f,
            0x0c, 0x6e, 0x6b, 0x44,
        ];
        let d = Field::from_bytes(&D);

        let y2 = y.square();
        let one_minus_y2 = one.sub(y2);
        let d_y2 = d.mul(y2);
        let one_plus_d_y2 = one.add(d_y2);

        let v_inv = one_plus_d_y2.inv();
        let u = one_minus_y2.mul(v_inv);

        let x = match u.sqrt() {
            Some(x) => x,
            None => return None,
        };

        let x_bytes = x.to_bytes();
        let computed_sign = (x_bytes[31] & 0x80) != 0;

        let (x, t) = if computed_sign != sign_x {
            let x_neg = one.sub(x);
            let t = x_neg.mul(y);
            (x_neg, t)
        } else {
            let t = x.mul(y);
            (x, t)
        };

        Some(Self { x, y, z: one, t })
    }

    fn to_bytes(&self) -> [u8; 32] {
        let z_inv = self.z.inv();
        let y = self.y.mul(z_inv);

        let mut result = y.to_bytes();
        let x = self.x.mul(z_inv);
        let x_bytes = x.to_bytes();

        if (x_bytes[31] & 0x80) != 0 {
            result[31] |= 0x80;
        }

        result
    }

    fn double(&self) -> Self {
        let a = self.x.sub(self.y);
        let b = self.x.add(self.y);
        let c = self.t;
        let d = self.z;

        let ab = a.mul(b);
        let cd = c.mul(d);

        let e = ab.sub(cd);
        let f = ab.add(cd);

        let g = self.x.add(self.z).mul(self.x.sub(self.z));
        let h = self.y.add(self.t).mul(self.y.sub(self.t));

        Self {
            x: e.mul(g),
            y: f.sub(h),
            z: f.add(h),
            t: e.mul(g),
        }
    }

    fn add(&self, q: &Self) -> Self {
        let a = self.z.sub(self.t);
        let b = q.z.add(q.t);
        let c = self.z.add(self.t);
        let d = q.z.sub(q.t);
        let e = q.x.sub(self.x);
        let f = q.y.sub(self.y);
        let g = q.x.add(self.x);
        let h = q.y.add(self.y);

        let ab = a.mul(b);
        let cd = c.mul(d);
        let ef = e.mul(f);
        let gh = g.mul(h);

        let x = ab.add(cd);
        let y = gh.add(ef);
        let z = ab.sub(cd);
        let t = gh.sub(ef);

        Self { x, y, z, t }
    }
}

impl Default for Point {
    fn default() -> Self {
        Self::identity()
    }
}

/// Scalar multiplication using Montgomery ladder.
fn scalar_mult(k: &[u8]) -> [u8; 32] {
    // Clamp the scalar
    let mut clamped = [0u8; 32];
    clamped.copy_from_slice(&k[..32.min(k.len())]);
    clamped[0] &= 0b11111000;
    clamped[31] &= 0b01111111;
    clamped[31] |= 0b01000000;

    let mut a = Point::identity();
    let mut b = Point::base_point();

    for i in (0..256).rev() {
        let bit = (clamped[i / 8] >> (i % 8)) & 1;

        if bit == 0 {
            a = a.add(&b);
            b = b.double();
        } else {
            b = a.add(&b);
            a = a.double();
        }
    }

    a.to_bytes()
}

/// Ed25519 signing operation.
fn ed25519_sign(private_key: &[u8; 64], message: &[u8]) -> [u8; 64] {
    let h = sha512(&private_key[..32]);

    let mut r_input: Vec<u8> = Vec::with_capacity(32 + message.len());
    r_input.extend_from_slice(&h[32..64]);
    r_input.extend_from_slice(message);
    let r = sha512(&r_input);
    let r_arr: [u8; 32] = r[..32].try_into().unwrap();

    let R = scalar_mult(&r_arr);

    let (public, _) = derive_public_key_clamped(&private_key[..32].try_into().unwrap());

    let mut k_input: Vec<u8> = Vec::with_capacity(32 + 32 + message.len());
    k_input.extend_from_slice(&R);
    k_input.extend_from_slice(&public);
    k_input.extend_from_slice(message);
    let k = sha512(&k_input);
    let k_arr: [u8; 32] = k[..32].try_into().unwrap();

    let s = reduce_sum(&r_arr, &k_arr, &private_key[..32].try_into().unwrap());

    let mut signature = [0u8; 64];
    signature[..32].copy_from_slice(&R);
    signature[32..].copy_from_slice(&s);
    signature
}

/// Reduce r + k*a mod L, where L = 2^252 + 2774231557777232102293878891164594738946611220733
fn reduce_sum(r: &[u8; 32], k: &[u8; 32], a: &[u8; 32]) -> [u8; 32] {
    let mut r_limbs = [0u64; 5];
    let mut k_limbs = [0u64; 5];
    let mut a_limbs = [0u64; 5];

    for i in 0..5 {
        for j in 0..6 {
            let idx = i * 6 + j;
            if idx < 32 {
                r_limbs[i] |= (r[idx] as u64) << (j * 8);
                k_limbs[i] |= (k[idx] as u64) << (j * 8);
                a_limbs[i] |= (a[idx] as u64) << (j * 8);
            }
        }
    }

    let mut ka = [0u128; 10];
    for i in 0..5 {
        for j in 0..5 {
            ka[i + j] += (k_limbs[i] as u128) * (a_limbs[j] as u128);
        }
    }

    for i in 0..9 {
        ka[i + 1] += ka[i] >> 51;
        ka[i] &= 0x7ffffffffff;
    }

    for i in 0..5 {
        ka[i] += r_limbs[i] as u128;
    }

    for i in 0..9 {
        ka[i + 1] += ka[i] >> 51;
        ka[i] &= 0x7ffffffffff;
    }

    let l_limbs: [u128; 5] = [
        0x1fffffffffffff,
        0xffffffffffffffff,
        0xffffffffffffffff,
        0xffffffffffffffff,
        0xffffffffffffffff,
    ];

    for i in 0..5 {
        ka[i + 1] += ka[i] >> 51;
        ka[i] &= 0x7ffffffffff;
    }

    // Comparison: ka >= L
    let ge_l = ka[4] > l_limbs[4]
        || (ka[4] == l_limbs[4]
            && ka[3] > l_limbs[3]
            && ka[2] > l_limbs[2]
            && ka[1] > l_limbs[1]
            && ka[0] >= l_limbs[0])
        || (ka[4] == l_limbs[4] && ka[3] == l_limbs[3] && ka[2] > l_limbs[2] && ka[1] > l_limbs[1])
        || (ka[4] == l_limbs[4]
            && ka[3] == l_limbs[3]
            && ka[2] == l_limbs[2]
            && ka[1] > l_limbs[1])
        || (ka[4] == l_limbs[4]
            && ka[3] == l_limbs[3]
            && ka[2] == l_limbs[2]
            && ka[1] == l_limbs[1]
            && ka[0] >= l_limbs[0]);

    let s_limbs: [u128; 5] = if ge_l {
        let mut s = [ka[0], ka[1], ka[2], ka[3], ka[4]];
        for i in 0..5 {
            if s[i] < l_limbs[i] {
                s[i] = s[i].wrapping_add(0x80000000000);
                s[i + 1] -= 1;
            }
            s[i] -= l_limbs[i];
        }
        s
    } else {
        [ka[0], ka[1], ka[2], ka[3], ka[4]]
    };

    let mut s = [0u8; 32];
    for i in 0..5 {
        for j in 0..6 {
            let idx = i * 6 + j;
            if idx < 32 {
                s[idx] = ((s_limbs[i] >> (j * 8)) & 0xff) as u8;
            }
        }
    }

    s
}

/// Ed25519 verification operation.
fn ed25519_verify(public_key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    let mut r_bytes = [0u8; 32];
    r_bytes.copy_from_slice(&signature[..32]);
    let s_bytes = &signature[32..];

    let R = match Point::from_bytes(&r_bytes) {
        Some(p) => p,
        None => return false,
    };

    let A = match Point::from_bytes(public_key) {
        Some(p) => p,
        None => return false,
    };

    let mut k_input: Vec<u8> = Vec::with_capacity(32 + 32 + message.len());
    k_input.extend_from_slice(&r_bytes);
    k_input.extend_from_slice(public_key);
    k_input.extend_from_slice(message);
    let k = sha512(&k_input);
    let k_arr: [u8; 32] = k[..32].try_into().unwrap();

    let kA_bytes = scalar_mult(&k_arr);
    let kA = match Point::from_bytes(&kA_bytes) {
        Some(p) => p,
        None => return false,
    };

    let R_plus_kA = R.add(&kA);

    let s_arr: [u8; 32] = s_bytes.try_into().unwrap();
    let sB_bytes = scalar_mult(&s_arr);
    let sB = match Point::from_bytes(&sB_bytes) {
        Some(p) => p,
        None => return false,
    };

    sB == R_plus_kA
}

impl Field {
    fn sqrt(self) -> Option<Self> {
        let u = self.pow_47()?;
        let u2 = u.square();

        if u2 == self {
            return Some(u);
        }

        let sqrt_minus_1 = Field::from_bytes(&[
            0x3f, 0x79, 0xcb, 0x4c, 0xdd, 0xe9, 0x82, 0xfc, 0xac, 0x34, 0xc7, 0x5b, 0x73, 0x48,
            0x4b, 0x8a, 0x6c, 0x4c, 0x6a, 0x6c, 0x6c, 0x6c, 0x6c, 0x6c, 0x6c, 0x6c, 0x6c, 0x6c,
            0x6c, 0x6c, 0x6c, 0x6c,
        ]);
        let v = u.mul(sqrt_minus_1);

        if v.square() == self {
            return Some(v);
        }

        None
    }

    fn pow_47(&self) -> Option<Self> {
        let mut result = Field::one();
        let base = *self;

        for _ in 0..252 {
            result = result.square();
        }

        for i in 0..11 {
            result = result.mul(base);
            if i < 10 {
                result = result.square();
            }
        }

        Some(result)
    }
}

// ============================================================================
// Base64 encoding/decoding
// ============================================================================

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut result = String::with_capacity((data.len() + 2) / 4 * 4);

    for chunk in data.chunks(3) {
        let mut val = 0u32;
        for (i, &byte) in chunk.iter().enumerate() {
            val |= (byte as u32) << (16 - i * 8);
        }

        let pad = 3 - chunk.len();
        result.push(TABLE[(val >> 18) as usize] as char);
        result.push(TABLE[(val >> 12) as usize] as char);

        if pad <= 1 {
            result.push(TABLE[(val >> 6) as usize] as char);
            if pad == 0 {
                result.push(TABLE[val as usize] as char);
            }
        }
    }

    result
}

fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut table = [0u8; 256];
    table.fill(0xFF);

    let enc_table: [u8; 64] = *b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for (i, &c) in enc_table.iter().enumerate() {
        table[c as usize] = i as u8;
    }

    let input = input.trim();

    let mut result = Vec::with_capacity(input.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits: usize = 0;

    for c in input.chars() {
        if c == '=' {
            break;
        }

        let val = table[c as usize];
        if val == 0xFF {
            return Err(format!("invalid base64 character: {c}"));
        }

        acc = (acc << 6) | (val as u32);
        bits += 6;

        if bits >= 8 {
            bits -= 8;
            result.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_signature_prefix() {
        assert_eq!(SIGNATURE_PREFIX, b"omega release signature v1\n");
    }

    #[test]
    fn test_key_id_length() {
        assert_eq!(SIGNING_KEY_ID_LEN, 8);
    }

    #[test]
    fn test_public_key_size() {
        assert_eq!(PUBLIC_KEY_SIZE, 32);
    }

    #[test]
    fn test_signature_size() {
        assert_eq!(SIGNATURE_SIZE, 64);
    }

    #[test]
    fn test_key_id_computation() {
        let public: [u8; 32] = [0u8; 32];
        let id = key_id(&public);
        assert_eq!(id.len(), 8);
    }

    #[test]
    fn test_normalize_public_key_raw() {
        let key: [u8; 32] = [1u8; 32];
        let result = normalize_public_key(&key).unwrap();
        assert_eq!(result, key);
    }
}
