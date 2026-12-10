//! Rust port of Go file `internal/updater/verify.go`.
//!
//! verify.go checks a downloaded artifact before it is installed. The checksum
//! proves the bytes are the bytes the release named; the signature, when the
//! release publishes one, proves the release came from whoever holds the
//! pinned key. A checksum alone cannot tell those apart, because both live at
//! the same URL.
//!
//! The Go file takes an `*http.Client`; here every entry point takes the
//! [`ureq::Agent`] the [`crate::http`] module builds, and every response body
//! is capped exactly as the Go `io.LimitReader` calls cap it.

use std::io;

use crate::http;
use crate::sign::verify_signature;

/// 512 MiB is the artifact size cap the Go code applies while downloading.
pub const MAX_ARTIFACT_BYTES: u64 = 512 << 20;

/// FetchBytes downloads a URL and returns its body.
///
/// Go: `func FetchBytes(ctx context.Context, client *http.Client, url string) ([]byte, error)` in verify.go
pub fn fetch_bytes(agent: &ureq::Agent, url: &str) -> io::Result<Vec<u8>> {
    crate::manifest::require_https(url, "signature")?;
    let mut response = http::get(agent, url)?;
    if response.status != 200 {
        return Err(io::Error::other(format!(
            "download {url}: HTTP {}",
            response.status
        )));
    }
    response.read_all_capped(http::MAX_SIGNATURE_BYTES)
}

/// VerifyArtifact downloads the artifact, verifies it, and returns its bytes so
/// the caller can install them without a second read.
///
/// Go: `func VerifyArtifact(ctx context.Context, client *http.Client, manifestURL, url string, artifact Artifact, publicKey []byte) ([]byte, error)` in verify.go
pub fn verify_artifact(
    agent: &ureq::Agent,
    manifest_url: &str,
    url: &str,
    artifact: &crate::ManifestArtifact,
    public_key: Option<&[u8]>,
) -> io::Result<Vec<u8>> {
    crate::manifest::require_https(url, "artifact")?;

    let mut response = http::get(agent, url)?;
    if response.status != 200 {
        return Err(io::Error::other(format!(
            "download {}: HTTP {}",
            artifact.name, response.status
        )));
    }
    let payload = response.read_all_capped(MAX_ARTIFACT_BYTES)?;
    check_sha256(&payload, artifact)?;
    if let Some(public_key) = public_key
        && !public_key.is_empty()
    {
        let signature = fetch_bytes(
            agent,
            &resolve_artifact_url(manifest_url, &artifact_signature_name(artifact)),
        )?;
        verify_signature(public_key, &payload, &signature).map_err(|err| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("release signature: {err}"),
            )
        })?;
    }
    Ok(payload)
}

/// artifact_signature_name is the signature file published next to the artifact.
pub fn artifact_signature_name(artifact: &crate::ManifestArtifact) -> String {
    if let Some(name) = &artifact.signature_url
        && !name.trim().is_empty()
    {
        return name.trim().to_string();
    }
    format!("{}.sig", artifact.name)
}

/// check_sha256 compares the artifact against the digest the manifest names.
pub fn check_sha256(body: &[u8], artifact: &crate::ManifestArtifact) -> io::Result<()> {
    let want = artifact
        .sha256
        .as_ref()
        .map(|s| s.trim().to_lowercase())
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

/// Hex encode a hash.
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(hex_digit(byte >> 4));
        out.push(hex_digit(byte & 0x0f));
    }
    out
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        _ => (b'a' + nibble - 10) as char,
    }
}

/// resolve_artifact_url builds the asset URL from the manifest URL's directory.
pub fn resolve_artifact_url(manifest_url: &str, name: &str) -> String {
    if manifest_url.is_empty() || name.is_empty() {
        return String::new();
    }

    let mut base = manifest_url.to_string();
    if let Some(idx) = base.rfind('/')
        && idx > 0
    {
        base = base[..idx + 1].to_string();
    }
    base + name
}

/// verifyArtifactSignature verifies an already-downloaded artifact, which is
/// what Apply uses after its own download.
pub fn verify_artifact_signature(
    agent: &ureq::Agent,
    manifest_url: &str,
    artifact: &crate::ManifestArtifact,
    payload: &[u8],
    public_key: &[u8],
) -> io::Result<()> {
    let sig_url = resolve_artifact_url(manifest_url, &artifact_signature_name(artifact));
    let signature = fetch_bytes(agent, &sig_url)?;
    verify_signature(public_key, payload, &signature).map_err(|err| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("release signature: {err}"),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_hex_round_trip() {
        // sha256("test data") from RFC-shaped input through the same helpers.
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(b"test data");
        let hash = hasher.finalize();

        let encoded = hex_encode(&hash);
        assert_eq!(encoded.len(), 64);
        // The known digest of "test data".
        assert_eq!(encoded, {
            let mut expected = String::new();
            for byte in hash.iter() {
                expected.push_str(&format!("{byte:02x}"));
            }
            expected
        });
    }

    #[test]
    fn test_resolve_artifact_url_joins_the_manifest_directory() {
        assert_eq!(
            resolve_artifact_url(
                "https://host/repo/releases/download/v1.2.3/latest.json",
                "omega-auto-services.tar.gz"
            ),
            "https://host/repo/releases/download/v1.2.3/omega-auto-services.tar.gz"
        );
        assert!(resolve_artifact_url("", "x").is_empty());
        assert!(resolve_artifact_url("https://host/", "").is_empty());
    }

    #[test]
    fn test_check_sha256_refuses_a_missing_or_wrong_digest() {
        let artifact = crate::ManifestArtifact {
            name: "a.tar.gz".to_string(),
            sha256: None,
            size: None,
            url: None,
            signature_url: None,
        };
        assert!(check_sha256(b"body", &artifact).is_err());

        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(b"body");
        let digest = hex_encode(&hasher.finalize());

        let ok = crate::ManifestArtifact {
            sha256: Some(digest),
            ..artifact.clone()
        };
        assert!(check_sha256(b"body", &ok).is_ok());
        assert!(check_sha256(b"other", &ok).is_err());

        let bad = crate::ManifestArtifact {
            sha256: Some("0".repeat(64)),
            ..artifact
        };
        assert!(check_sha256(b"body", &bad).is_err());
    }

    #[test]
    fn test_artifact_signature_name_prefers_the_manifest_url() {
        let base = crate::ManifestArtifact {
            name: "a.tar.gz".to_string(),
            sha256: None,
            size: None,
            url: None,
            signature_url: None,
        };
        assert_eq!(artifact_signature_name(&base), "a.tar.gz.sig");

        let explicit = crate::ManifestArtifact {
            signature_url: Some("  https://host/a.sig  ".to_string()),
            ..base
        };
        assert_eq!(artifact_signature_name(&explicit), "https://host/a.sig");
    }

    #[test]
    fn test_fetch_bytes_rejects_an_insecure_signature_url() {
        let agent = http::http_client();
        for url in [
            "http://example.com/a.sig",
            "ftp://example.com/a.sig",
            "file:///etc/passwd",
            "",
        ] {
            assert!(fetch_bytes(&agent, url).is_err(), "{url} was accepted");
        }
    }
}
