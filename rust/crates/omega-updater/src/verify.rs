//! Rust port of Go file `internal/updater/verify.go`.
//!
//! Port notes:
//! - VerifyArtifact downloads and verifies an artifact
//! - Uses SHA-256 checksums and optional Ed25519 signatures

use crate::sign::verify_signature;
use std::io::{self, Read, Write};
use std::sync::LazyLock;

/// 512 MiB max artifact size
const MAX_ARTIFACT_SIZE: u64 = 512 * 1024 * 1024;

/// 1 MiB max signature size  
const MAX_SIGNATURE_SIZE: u64 = 1024 * 1024;

/// Fetch a URL and return its bytes using the provided client.
///
/// Go: `func FetchBytes(ctx context.Context, client *http.Client, url string) ([]byte, error)` in verify.go
pub async fn fetch_bytes(_url: &str) -> io::Result<Vec<u8>> {
    // TODO: Implement HTTP client
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "HTTP client not yet implemented",
    ))
}

/// VerifyArtifact downloads the artifact, verifies it, and returns its bytes.
///
/// Go: `func VerifyArtifact(ctx context.Context, client *http.Client, manifestURL, url string, artifact Artifact, publicKey []byte) ([]byte, error)` in verify.go
pub async fn verify_artifact(
    _manifest_url: &str,
    _url: &str,
    _artifact: &crate::ManifestArtifact,
    _public_key: Option<&[u8]>,
) -> io::Result<Vec<u8>> {
    // TODO: Implement full verify
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "HTTP client not yet implemented",
    ))
}

/// check_sha256 compares the artifact against the digest the manifest names.
pub fn check_sha256(body: &[u8], artifact: &crate::ManifestArtifact) -> io::Result<()> {
    let want = artifact
        .sha256
        .as_ref()
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    if want.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the manifest names no checksum for {}", artifact.name),
        ));
    }

    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(body);
    let got = hex_encode(&hasher.finalize());

    if got != want {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "checksum mismatch for {}: have {}, want {}",
                artifact.name, got, want
            ),
        ));
    }

    Ok(())
}

/// Hex encode a 32-byte hash.
fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Hex decode a string.
fn hex_decode(s: &str) -> io::Result<[u8; 32]> {
    let s = s.trim().to_lowercase();
    if s.len() != 64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("hex string length {} != 64", s.len()),
        ));
    }

    let mut bytes = [0u8; 32];
    for i in 0..32 {
        let byte_str = &s[i * 2..i * 2 + 2];
        bytes[i] = u8::from_str_radix(byte_str, 16)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    }

    Ok(bytes)
}

/// artifact_signature_name is the signature file published next to the artifact.
pub fn artifact_signature_name(artifact: &crate::ManifestArtifact) -> String {
    if let Some(name) = &artifact.signature_url {
        name.trim().to_string()
    } else {
        format!("{}.sig", artifact.name)
    }
}

/// resolve_artifact_url builds the asset URL from the manifest URL's directory.
pub fn resolve_artifact_url(manifest_url: &str, name: &str) -> String {
    if manifest_url.is_empty() || name.is_empty() {
        return String::new();
    }

    let mut base = manifest_url.to_string();
    if let Some(idx) = base.rfind('/') {
        if idx > 0 {
            base = base[..idx + 1].to_string();
        }
    }
    base + name
}

/// verify_artifact_signature verifies an already-downloaded artifact.
async fn verify_artifact_signature(
    manifest_url: &str,
    artifact: &crate::ManifestArtifact,
    payload: &[u8],
    public_key: &[u8],
) -> io::Result<()> {
    let sig_url = resolve_artifact_url(manifest_url, &artifact_signature_name(artifact));
    let signature = fetch_bytes(&sig_url).await?;
    verify_signature(public_key, payload, &signature)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex_encode_decode() {
        use sha2::{Digest, Sha256};
        let data = b"test data";
        let mut hasher = Sha256::new();
        hasher.update(data);
        let hash = hasher.finalize();

        let encoded = hex_encode(&hash);
        assert_eq!(encoded.len(), 64);

        let decoded = hex_decode(&encoded).unwrap();
        let decoded_hash = decoded.as_slice();

        // Compare bytes
        for i in 0..32 {
            assert_eq!(hash[i], decoded_hash[i]);
        }
    }
}
