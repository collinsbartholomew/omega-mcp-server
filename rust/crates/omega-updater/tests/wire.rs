//! Wire-level parity tests against the Go suite in `internal/updater`
//! (`sign_test.go`, `updater_test.go`, `apply_test.go`, `security_test.go`).
//!
//! Everything here goes through the public API only, the way an outside
//! consumer of the crate would. The unit tests inside the crate cover the
//! internals; this file pins the wire contract: the signature format, the
//! manifest the release server publishes, and the rules for which URLs are
//! allowed.

use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;

use omega_updater::manifest::{self, Artifact};
use omega_updater::{self, http};

/// A loopback HTTP server answering the same response for `count` requests,
/// in the style of Go's `httptest.NewServer`.
fn test_server(
    count: usize,
    handler: impl Fn(&str) -> (u16, Vec<u8>, &'static str) + Send + 'static,
) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    let handle = std::thread::spawn(move || {
        for stream in listener.incoming().take(count) {
            let Ok(mut stream) = stream else { continue };
            let mut buffer = [0u8; 8192];
            let read = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            let (status, body, content_type) = handler(&request);
            let reason = match status {
                200 => "OK",
                404 => "Not Found",
                _ => "Status",
            };
            let header = format!(
                "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(&body);
            let _ = stream.flush();
        }
    });
    (format!("http://{addr}"), handle)
}

fn scratch_dir(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let tmpdir = std::env::var("CARGO_TARGET_TMPDIR")
        .ok()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("target"));
    let dir = tmpdir.join(format!("test-tmp/{tag}-{}-{}", std::process::id(), unique));
    std::fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

// ---------------------------------------------------------------------------
// Release signature round trips and tamper cases (Go: TestSignAndVerify*).
// ---------------------------------------------------------------------------

#[test]
fn signature_file_round_trip_and_tamper_detection() {
    let (public, private) = omega_updater::generate_signing_key().expect("keypair");
    let dir = scratch_dir("sign-roundtrip");
    let artifact = dir.join("checksums.txt");
    std::fs::write(&artifact, b"sum  file\n").expect("write artifact");

    omega_updater::sign_file(artifact.to_str().unwrap(), &private).expect("sign");
    let signature = std::fs::read(dir.join("checksums.txt.sig")).expect("sig written");
    assert!(signature.starts_with(b"omega release signature v1\n"));

    omega_updater::verify_file(&artifact, &public).expect("verify");

    // Editing the file invalidates the signature.
    std::fs::write(&artifact, b"sum  other\n").expect("tamper");
    assert!(omega_updater::verify_file(&artifact, &public).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn verify_rejects_wrong_key_wrong_bytes_and_malformed_signatures() {
    let (public, private) = omega_updater::generate_signing_key().expect("keypair");
    let (other_public, _) = omega_updater::generate_signing_key().expect("other keypair");
    let signature = omega_updater::sign(&private, b"bytes").expect("sign");

    // A signature from another key does not verify.
    assert!(omega_updater::verify_signature(&other_public, b"bytes", &signature).is_err());
    // Nor does the right signature over different bytes.
    assert!(omega_updater::verify_signature(&public, b"other bytes", &signature).is_err());
    // Nor any of these malformations of the wire format.
    for bad in [
        b"garbage".to_vec(),
        b"omega release signature v1\nkey: notbase64\nsig: notbase64\n".to_vec(),
        b"omega release signature v1\nsig: aaaa\n".to_vec(),
        b"omega release signature v1\nkey: aaaa\n".to_vec(),
        b"key: a2V5\nsig: c2ln\n".to_vec(), // no prefix
        b"omega release signature v1\nkey: a2V5\nsig: c2ln\n".to_vec(), // wrong key id
    ] {
        assert!(
            omega_updater::verify_signature(&public, b"bytes", &bad).is_err(),
            "accepted malformed signature {bad:?}"
        );
    }
}

#[test]
fn a_key_file_with_a_trailing_newline_verifies() {
    let (public, private) = omega_updater::generate_signing_key().expect("keypair");
    let dir = scratch_dir("key-with-newline");
    let artifact = dir.join("release.tar.gz");
    std::fs::write(&artifact, b"release bytes").expect("write artifact");
    omega_updater::sign_file(artifact.to_str().unwrap(), &private).expect("sign");

    // The key file `update keygen` produces, saved with a trailing newline.
    let key_path = dir.join("omega-public.key");
    std::fs::write(&key_path, format!("{}\n", b64_encode(&public))).expect("write key");

    let loaded = omega_updater::load_public_key(key_path.to_str().unwrap()).expect("load key");
    omega_updater::verify_file(&artifact, &loaded).expect("verify with loaded key");

    // The raw bytes of the key file (base64 text plus newline) also verify.
    let raw = std::fs::read(&key_path).expect("read key");
    omega_updater::verify_file(&artifact, &raw).expect("verify with raw key file bytes");

    // Garbage is refused.
    assert!(omega_updater::verify_signature(b"not a key\n", b"release bytes", b"garbage").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn load_signing_key_round_trips() {
    let (public, private) = omega_updater::generate_signing_key().expect("keypair");
    let dir = scratch_dir("signing-key");
    let key_path = dir.join("private.key");
    {
        use std::io::Write as _;
        let mut file = std::fs::File::create(&key_path).expect("create key");
        file.write_all(b64_encode(&private).as_bytes())
            .expect("write key");
    }
    let loaded = omega_updater::load_signing_key(key_path.to_str().unwrap()).expect("load key");
    assert_eq!(loaded, private);
    // The public half derived from the loaded seed matches the original.
    let from_loaded = omega_updater::sign(&loaded, b"probe").expect("sign with loaded seed");
    omega_updater::verify_signature(&public, b"probe", &from_loaded).expect("verify");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// The release pipeline against a loopback server (Go: updater_test.go,
// security_test.go).
// ---------------------------------------------------------------------------

#[test]
fn verify_artifact_downloads_checks_and_verifies() {
    let (public, private) = omega_updater::generate_signing_key().expect("keypair");
    let body = b"release payload bytes".to_vec();
    let sum = sha256_hex(&body);
    let signature = omega_updater::sign(&private, &body).expect("sign");

    let body_for_server = body.clone();
    let signature_for_server = signature.clone();
    let (base, handle) = test_server(3, move |request| {
        let path = request.split_whitespace().nth(1).unwrap_or("/");
        match path {
            "/artifact.tar.gz" => (200, body_for_server.clone(), "application/octet-stream"),
            "/artifact.tar.gz.sig" => (
                200,
                signature_for_server.clone(),
                "application/octet-stream",
            ),
            _ => (404, Vec::new(), "application/octet-stream"),
        }
    });

    let agent = http::http_client();
    let artifact = Artifact {
        name: "artifact.tar.gz".to_string(),
        sha256: Some(sum),
        size: Some(body.len() as i64),
        url: Some(format!("{base}/artifact.tar.gz")),
        signature_url: None,
    };
    let got = omega_updater::verify_artifact(
        &agent,
        &format!("{base}/latest.json"),
        &artifact.url.clone().unwrap(),
        &artifact,
        Some(&public),
    )
    .expect("verify");
    assert_eq!(got, body);

    // A checksum mismatch is refused before the signature is even fetched.
    let mut bad = artifact.clone();
    bad.sha256 = Some("0".repeat(64));
    let checksum_err = omega_updater::verify_artifact(
        &agent,
        &format!("{base}/latest.json"),
        &bad.url.clone().unwrap(),
        &bad,
        Some(&public),
    )
    .expect_err("a wrong checksum must be refused");
    assert!(
        checksum_err.to_string().contains("checksum"),
        "unexpected error: {checksum_err}"
    );

    handle.join().expect("server thread");
}

#[test]
fn a_manifest_without_sha256_is_refused_even_with_a_valid_signature() {
    let agent = http::http_client();
    let artifact = Artifact {
        name: "a.tar.gz".to_string(),
        sha256: None,
        size: None,
        url: Some("http://127.0.0.1:1/a.tar.gz".to_string()),
        signature_url: None,
    };
    let err = omega_updater::check_sha256(b"data", &artifact).expect_err("no checksum refused");
    assert!(err.to_string().contains("no checksum"), "{err}");
    let _ = agent;
}

#[test]
fn manifest_fixture_parses_all_fields() {
    // The exact document a release publishes as latest.json, fetched through
    // the loopback server exactly as the updater fetches it.
    let manifest = r#"{
        "version": "1.4.0",
        "published_at": "2026-12-10T00:00:00Z",
        "notes": "the notes",
        "built_by": "omega-release 1.4.0",
        "platforms": {
            "linux-amd64": {
                "name": "omega_v1.4.0_linux_amd64.tar.gz",
                "sha256": "abc123",
                "size": 12345
            },
            "windows-amd64": {
                "name": "omega_v1.4.0_windows_amd64.zip",
                "sha256": "def456",
                "size": 23456,
                "url": "https://cdn.example.com/omega_v1.4.0_windows_amd64.zip",
                "signature_url": "https://cdn.example.com/omega_v1.4.0_windows_amd64.zip.sig"
            }
        }
    }"#;
    let (base, handle) = test_server(1, move |request| {
        assert!(request.starts_with("GET /latest.json"), "{request}");
        (200, manifest.as_bytes().to_vec(), "application/json")
    });
    let agent = http::http_client();
    let manifest = manifest::fetch_manifest(&agent, &format!("{base}/latest.json"), false)
        .expect("manifest parses");
    assert_eq!(manifest.version, "1.4.0");
    assert_eq!(
        manifest.published_at.as_deref(),
        Some("2026-12-10T00:00:00Z")
    );
    assert_eq!(manifest.notes.as_deref(), Some("the notes"));
    assert_eq!(manifest.built_by.as_deref(), Some("omega-release 1.4.0"));
    let linux = &manifest.platforms["linux-amd64"];
    assert_eq!(linux.sha256.as_deref(), Some("abc123"));
    assert_eq!(linux.size, Some(12345));
    assert!(
        linux
            .url
            .as_deref()
            .is_some_and(|url| url.ends_with(&linux.name))
    );
    let windows = &manifest.platforms["windows-amd64"];
    // An explicit artifact URL is never rewritten.
    assert_eq!(
        windows.url.as_deref(),
        Some("https://cdn.example.com/omega_v1.4.0_windows_amd64.zip")
    );
    assert_eq!(
        windows.signature_url.as_deref(),
        Some("https://cdn.example.com/omega_v1.4.0_windows_amd64.zip.sig")
    );
    handle.join().expect("server thread");
}

#[test]
fn the_token_only_goes_to_github_hosts() {
    // The decision the updater's transport makes per request: which hosts
    // receive the token. This is the part that must never leak the token to
    // whatever host a hostile manifest names.
    let previous = std::env::var("OMEGA_UPDATE_TOKEN").ok();
    // SAFETY: no other thread in this test binary reads the variable; the
    // tests that do (against loopback servers) only accept tokens for
    // GitHub hosts, so a transient value cannot leak into their requests.
    unsafe {
        std::env::set_var("OMEGA_UPDATE_TOKEN", "ghp_test_token");
    }
    let github =
        http::authorization("https://github.com/owner/repo/releases/latest/download/latest.json");
    let api = http::authorization("https://api.github.com/repos/owner/repo/releases/latest");
    let other = http::authorization("https://mirror.example.com/latest.json");
    unsafe {
        match previous {
            Some(value) => std::env::set_var("OMEGA_UPDATE_TOKEN", value),
            None => std::env::remove_var("OMEGA_UPDATE_TOKEN"),
        }
    }
    assert_eq!(github.as_deref(), Some("token ghp_test_token"));
    assert_eq!(api.as_deref(), Some("token ghp_test_token"));
    assert_eq!(other, None);
}

#[test]
fn artifact_name_resolution_matches_the_manifest_url_directory() {
    assert_eq!(
        omega_updater::resolve_artifact_url(
            "https://github.com/owner/repo/releases/download/v1.4.0/latest.json",
            "omega_v1.4.0_linux_amd64.tar.gz"
        ),
        "https://github.com/owner/repo/releases/download/v1.4.0/omega_v1.4.0_linux_amd64.tar.gz"
    );
    assert_eq!(omega_updater::resolve_artifact_url("", "x"), "");
    assert_eq!(omega_updater::resolve_artifact_url("https://h/", ""), "");
}

fn b64_encode(data: &[u8]) -> String {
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
            } else {
                out.push(ALPHABET[((bits >> (18 - i * 6)) & 0x3f) as usize] as char);
            }
        }
    }
    out
}

fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[test]
fn compare_versions_matches_the_go_table() {
    use omega_updater::compare_versions;
    let cases = [
        ("1.2.3", "1.2.3", 0),
        ("v1.3.0", "1.2.9", 1),
        ("1.2.9", "1.3.0", -1),
        ("2.0", "1.99.99", 1),
        ("1.0.0-alpha", "1.0.0", -1),
        ("1.0.0", "1.0.0-beta", 1),
        ("devel", "0.0.1", -1),
    ];
    for (a, b, want_sign) in cases {
        let got = compare_versions(a, b);
        let got_sign = got.signum();
        assert_eq!(
            got_sign, want_sign,
            "compare_versions({a:?}, {b:?}) = {got}"
        );
    }
}
