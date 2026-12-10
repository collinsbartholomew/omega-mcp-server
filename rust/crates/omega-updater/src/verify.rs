//! Rust port of Go file `internal/updater/verify.go`.
//!
//! Port notes:
//! - VerifyArtifact downloads and verifies an artifact
//! - Uses SHA-256 checksums and optional Ed25519 signatures

use crate::sign::verify_signature;
use std::io;

/// 512 MiB max artifact size

/// 1 MiB max signature size  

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

/// artifact_signature_name is the signature file published next to the artifact.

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
pub async fn verify_artifact_signature(
    manifest_url: &str,
    artifact: &crate::ManifestArtifact,
    payload: &[u8],
    public_key: &[u8],
) -> io::Result<()> {
    let sig_url = resolve_artifact_url(manifest_url, &artifact.signature_name());
    let signature = fetch_bytes(&sig_url).await?;
    verify_signature(public_key, payload, &signature)
}

// hex_decode decodes a hex digest, which the checksum path needs.
#[cfg(test)]
fn hex_decode(encoded: &str) -> [u8; 32] {
    let bytes = encoded.as_bytes();
    let mut out = [0u8; 32];
    for index in 0..32 {
        let hi = (bytes[index * 2] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (bytes[index * 2 + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out[index] = hi * 16 + lo;
    }
    out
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

        let decoded_hash = hex_decode(&encoded);

        // Compare bytes
        for i in 0..32 {
            assert_eq!(hash[i], decoded_hash[i]);
        }
    }
}
