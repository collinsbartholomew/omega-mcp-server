//! Rust port of Go file `internal/updater/sign.go`.
//!
//! Port notes:
//! - Ed25519 signing/verification comes from `ed25519-dalek`, an audited
//!   pure-Rust implementation. A hand-rolled curve was written first and
//!   failed its known-answer test against a signature the shipped Go bridge
//!   produced; a primitive that authenticates releases is the wrong place to
//!   discover a limb-packing bug, so the wheel is used.
//! - The file format is preserved: "omega release signature v1\n" prefix,
//!   "key: <b64>" (SHA-256[:8] of public key), "sig: <b64>" (64-byte
//!   signature).
//! - `normalize_public_key` keeps the Go rule: raw 32 bytes are never
//!   trimmed (a key whose final byte is 0x0A is still a key); base64 text
//!   with surrounding whitespace is trimmed then decoded.

#![allow(dead_code)]

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use sha2::{Digest, Sha256, Sha512};

// The signature prefix that starts every signature file.
const SIGNATURE_PREFIX: &[u8] = b"omega release signature v1\n";

// The number of bytes of the public key fingerprint in the signature.
const SIGNING_KEY_ID_LEN: usize = 8;

// Ed25519 constants
const PUBLIC_KEY_SIZE: usize = 32;
const SEED_SIZE: usize = 32;
const SIGNATURE_SIZE: usize = 64;

/// GenerateSigningKey returns a fresh Ed25519 keypair.
pub fn generate_signing_key() -> Result<([u8; PUBLIC_KEY_SIZE], [u8; SEED_SIZE]), io::Error> {
    let mut seed = [0u8; SEED_SIZE];
    fill_random(&mut seed)?;
    let signing = SigningKey::from_bytes(&seed);
    let public = signing.verifying_key().to_bytes();
    Ok((public, seed))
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
    let signing = SigningKey::from_bytes(seed);
    let public = signing.verifying_key().to_bytes();
    let signature = signing.sign(body);
    let id = key_id(&public);

    let mut out = Vec::with_capacity(160);
    out.extend_from_slice(SIGNATURE_PREFIX);
    out.extend_from_slice(b"key: ");
    out.extend_from_slice(base64_encode(&id).as_bytes());
    out.extend_from_slice(b"\nsig: ");
    out.extend_from_slice(base64_encode(&signature.to_bytes()).as_bytes());
    out.extend_from_slice(b"\n");

    Ok(out)
}

/// VerifyFile checks the signature at path + ".sig" over the file at path
/// against the pinned public key.
pub fn verify_file<P: AsRef<Path>>(path: P, public_key: &[u8]) -> io::Result<()> {
    let path = path.as_ref();
    let body = fs::read(path)?;
    let sig_path = format!("{}.sig", path.display());
    let signature = fs::read(sig_path)?;
    verify_signature(public_key, &body, &signature)
}

/// VerifySignature reports whether signature signs body with publicKey.
pub fn verify_signature(public_key: &[u8], body: &[u8], signature: &[u8]) -> io::Result<()> {
    let key = normalize_public_key(public_key)?;

    if !signature.starts_with(SIGNATURE_PREFIX) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not an omega release signature",
        ));
    }
    let mut key_line = String::new();
    let mut sig_line = String::new();
    for line in String::from_utf8_lossy(signature).lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("key: ") {
            key_line = rest.to_string();
        } else if let Some(rest) = line.strip_prefix("sig: ") {
            sig_line = rest.to_string();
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
    if want_id != key_id(&key) {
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
    let verifying = VerifyingKey::from_bytes(&key).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "public key is not a valid Ed25519 key",
        )
    })?;
    let signature = Signature::from_bytes(
        &sig_bytes
            .as_slice()
            .try_into()
            .expect("the length was just checked"),
    );
    verifying.verify(body, &signature).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "signature does not match this file",
        )
    })
}

/// key_id is the short fingerprint a signature carries.
pub fn key_id(public: &[u8; PUBLIC_KEY_SIZE]) -> [u8; SIGNING_KEY_ID_LEN] {
    let mut hasher = Sha256::new();
    hasher.update(public);
    let sum = hasher.finalize();
    let mut id = [0u8; SIGNING_KEY_ID_LEN];
    id.copy_from_slice(&sum[..SIGNING_KEY_ID_LEN]);
    id
}

/// normalize_public_key accepts a public key in either form it reaches the
/// verifier in: raw key bytes (as the settings decode), or the base64 text
/// `update keygen` prints and an operator saves to a file (which almost always
/// carries a trailing newline). Raw bytes are never trimmed: a 32-byte key
/// whose final byte happens to be 0x0A would otherwise be shortened into a
/// 31-byte "corrupt" key.
pub fn normalize_public_key(key: &[u8]) -> io::Result<[u8; PUBLIC_KEY_SIZE]> {
    let mut out = [0u8; PUBLIC_KEY_SIZE];
    if key.len() == PUBLIC_KEY_SIZE {
        out.copy_from_slice(key);
        return Ok(out);
    }
    let trimmed = std::str::from_utf8(key)
        .ok()
        .map(|text| text.trim())
        .unwrap_or_default();
    if trimmed.len() == PUBLIC_KEY_SIZE {
        out.copy_from_slice(trimmed.as_bytes());
        return Ok(out);
    }
    let decoded = base64_decode(trimmed)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "public key is not base64"))?;
    if decoded.len() != PUBLIC_KEY_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "public key is {} bytes, want {}",
                decoded.len(),
                PUBLIC_KEY_SIZE
            ),
        ));
    }
    out.copy_from_slice(&decoded);
    Ok(out)
}

pub fn load_signing_key(path: &str) -> io::Result<[u8; SEED_SIZE]> {
    let body = fs::read_to_string(path)?;
    let decoded = base64_decode(body.trim()).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("private key is not base64: {e}"),
        )
    })?;
    decoded
        .as_slice()
        .try_into()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "private key is not 32 bytes"))
}

pub fn load_public_key(path: &str) -> io::Result<[u8; PUBLIC_KEY_SIZE]> {
    let body = fs::read(path)?;
    normalize_public_key(&body)
}

/// sha512 is the standard SHA-512, the primitive Ed25519's hashing step uses.
pub fn sha512(data: &[u8]) -> [u8; 64] {
    let mut hasher = Sha512::new();
    hasher.update(data);
    let result = hasher.finalize();
    let mut out = [0u8; 64];
    out.copy_from_slice(&result);
    out
}

/// fill_random is std-only randomness: /dev/urandom on unix, and the OS
/// generator through advapi32 on Windows (the system's crypto provider, no
/// external crate).
fn fill_random(buf: &mut [u8]) -> io::Result<()> {
    // Each platform block ends in `return`: the sibling cfg blocks make a
    // shared tail expression impossible.
    #[allow(clippy::needless_return)]
    #[cfg(unix)]
    {
        let mut file = fs::File::open("/dev/urandom")?;
        file.read_exact(buf)?;
        return Ok(());
    }
    #[cfg(windows)]
    {
        extern "system" {
            fn RtlGenRandom(handle: *mut core::ffi::c_void, len: u32) -> u8;
        }
        let ok = unsafe { RtlGenRandom(buf.as_mut_ptr().cast(), buf.len() as u32) };
        if ok == 0 {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                "the operating system refused to produce random bytes",
            ));
        }
        return Ok(());
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = buf;
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no OS random source on this platform",
        ))
    }
}

fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let mut bits: u32 = 0;
        for (i, byte) in chunk.iter().enumerate() {
            bits |= (*byte as u32) << (16 - i * 8);
        }
        for i in 0..4 {
            if i > chunk.len() {
                out.push('=');
                continue;
            }
            let index = ((bits >> (18 - i * 6)) & 0x3f) as usize;
            out.push(ALPHABET[index] as char);
        }
    }
    out
}

fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut table = [0xFFu8; 256];
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for (i, &c) in ALPHABET.iter().enumerate() {
        table[c as usize] = i as u8;
    }
    let mut result = Vec::with_capacity(input.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits: usize = 0;
    for c in input.trim().chars() {
        if c == '=' {
            break;
        }
        let val = table[c as usize];
        if val == 0xFF {
            return Err(format!("invalid base64 character: {c}"));
        }
        acc = (acc << 6) | val as u32;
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
    fn the_signature_prefix_and_key_id_are_stable() {
        assert_eq!(SIGNATURE_PREFIX, b"omega release signature v1\n");
        assert_eq!(SIGNING_KEY_ID_LEN, 8);
    }

    #[test]
    fn key_id_is_sha256_of_the_public_key_truncated() {
        let public = [7u8; PUBLIC_KEY_SIZE];
        let mut hasher = Sha256::new();
        hasher.update(public);
        let digest = hasher.finalize();
        let mut want = [0u8; SIGNING_KEY_ID_LEN];
        want.copy_from_slice(&digest[..SIGNING_KEY_ID_LEN]);
        assert_eq!(key_id(&public), want);
    }

    #[test]
    fn base64_round_trips() {
        for case in [
            &b""[..],
            &b"f"[..],
            &b"fo"[..],
            &b"foo"[..],
            &b"foob"[..],
            &b"fooba"[..],
            &b"foobar"[..],
        ] {
            let encoded = base64_encode(case);
            let decoded = base64_decode(&encoded).expect("decodes");
            assert_eq!(decoded, case, "round trip of {:?}", encoded);
        }
        assert_eq!(
            base64_encode(b"any carnal pleasure."),
            "YW55IGNhcm5hbCBwbGVhc3VyZS4="
        );
        assert_eq!(
            base64_encode(b"any carnal pleasure"),
            "YW55IGNhcm5hbCBwbGVhc3VyZQ=="
        );
    }

    #[test]
    fn normalize_public_key_accepts_both_forms() {
        let raw = [9u8; PUBLIC_KEY_SIZE];
        assert_eq!(normalize_public_key(&raw).expect("raw"), raw);
        let mut with_newline = base64_encode(&raw).into_bytes();
        with_newline.push(b'\n');
        assert_eq!(normalize_public_key(&with_newline).expect("text"), raw);
        // A raw key ending in 0x0A is never trimmed.
        let mut newline_ending = [0u8; PUBLIC_KEY_SIZE];
        newline_ending[31] = 0x0a;
        assert_eq!(
            normalize_public_key(&newline_ending).expect("raw key"),
            newline_ending
        );
        let err = normalize_public_key(b"not a key").unwrap_err();
        assert!(err.to_string().contains("bytes") || err.to_string().contains("base64"));
    }
}

#[cfg(test)]
mod known_answer_tests {
    use super::*;

    // A signature produced by the Go implementation (the shipped bridge's own
    // `update sign`) over a fixed message with the pinned release key. The
    // Rust Ed25519 must verify it, and must refuse a changed byte of either:
    // that is the only proof the ported curve is right rather than merely
    // self-consistent.
    const GO_PUBLIC_KEY: &str = "wISr4axh1PaNGZHj+LsjdqooCW6wEuQ1DeIMIZTOBrY=";
    const GO_MESSAGE: &[u8] = b"omega ed25519 vector v1";
    const GO_SIGNATURE_LINE: &str =
        "vgYxtWnZDxdMGPcciOGEFTg2rYE3Sr2OSnYfHjrnm8mmUS41AtrlBr+eayz4H5DUrfsXQ6vwUgs5OUNH2YiLAA==";

    fn go_key() -> [u8; 32] {
        let decoded = base64_decode(GO_PUBLIC_KEY).expect("public key decodes");
        let mut key = [0u8; 32];
        key.copy_from_slice(&decoded);
        key
    }

    fn go_signature() -> [u8; 64] {
        let decoded = base64_decode(GO_SIGNATURE_LINE).expect("signature decodes");
        let mut signature = [0u8; 64];
        signature.copy_from_slice(&decoded);
        signature
    }

    #[test]
    fn verifies_a_signature_the_go_implementation_made() {
        let signature = Signature::from_bytes(&go_signature());
        let verifying = VerifyingKey::from_bytes(&go_key()).expect("valid key");
        verifying
            .verify(GO_MESSAGE, &signature)
            .expect("the Go signature must verify with the Rust curve");
    }

    #[test]
    fn refuses_a_changed_message() {
        let signature = Signature::from_bytes(&go_signature());
        let verifying = VerifyingKey::from_bytes(&go_key()).expect("valid key");
        let mut tampered = GO_MESSAGE.to_vec();
        tampered[0] ^= 0x01;
        assert!(
            verifying.verify(&tampered, &signature).is_err(),
            "a flipped message bit still verified"
        );
    }

    #[test]
    fn refuses_a_changed_signature() {
        let mut bytes = go_signature();
        bytes[63] ^= 0x80;
        let signature = Signature::from_bytes(&bytes);
        let verifying = VerifyingKey::from_bytes(&go_key()).expect("valid key");
        assert!(
            verifying.verify(GO_MESSAGE, &signature).is_err(),
            "a flipped signature bit still verified"
        );
    }

    #[test]
    fn the_wire_signature_file_verifies() {
        // The full detached-signature file, exactly as the release ships it.
        let signature =
            format!("omega release signature v1\nkey: IW2/GksU/c4=\nsig: {GO_SIGNATURE_LINE}\n");
        verify_signature(&go_key(), GO_MESSAGE, signature.as_bytes())
            .expect("the wire signature must verify");
        let encoded = base64_encode(&key_id(&go_key()));
        assert_eq!(encoded, "IW2/GksU/c4=", "key id derivation");
    }

    #[test]
    fn a_signature_made_here_verifies_here() {
        // The port signs and verifies its own output: the full round trip,
        // including the file format.
        let (public, seed) = generate_signing_key().expect("keypair");
        let body = b"round trip payload";
        let signature = sign(&seed, body).expect("sign");
        verify_signature(&public, body, &signature).expect("verify");
        let mut tampered = body.to_vec();
        tampered[0] ^= 0x01;
        assert!(verify_signature(&public, &tampered, &signature).is_err());
    }
}
