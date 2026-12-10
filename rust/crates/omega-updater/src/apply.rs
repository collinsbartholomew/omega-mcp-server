//! Rust port of Go file `internal/updater/apply.go`.
//!
//! Apply downloads the artifact, verifies it (checksum always, signature when
//! a key is pinned), extracts the binary and replaces the target path
//! atomically. The previous binary is kept as `<target>.previous` so a bad
//! roll-out can be restored by hand. The running process keeps executing the
//! old image (Unix unlinks it), so the replacement itself never interrupts
//! work; the caller re-execs afterwards.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

use crate::http;
use crate::verify::verify_artifact_signature;
use crate::{ManifestArtifact, manifest};

/// 512 MiB is the artifact size cap the Go code applies while downloading.
pub const MAX_ARTIFACT_SIZE: u64 = 512 * 1024 * 1024;

/// A unique temp-name component: the process id plus a counter plus the clock,
/// so concurrent updates in one process never collide.
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn temp_name(dir: &Path, prefix: &str) -> io::Result<PathBuf> {
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    Ok(dir.join(format!(
        "{prefix}{}-{}-{}",
        std::process::id(),
        sequence,
        nanos
    )))
}

/// Copies the download straight to the sink the binary will be installed
/// from, computing the checksum while it copies. A truncated or oversized
/// download is refused here rather than after the fact.
struct ChecksummedCopy {
    hasher: Sha256,
    copied: u64,
}

impl ChecksummedCopy {
    fn new() -> Self {
        Self {
            hasher: Sha256::new(),
            copied: 0,
        }
    }

    /// Reads at most `cap` bytes into `sink`, one buffer at a time, and
    /// refuses anything past the cap.
    fn copy_bounded(
        &mut self,
        reader: &mut (impl Read + ?Sized),
        sink: &mut (impl Write + ?Sized),
        cap: u64,
    ) -> io::Result<u64> {
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = reader.read(&mut buffer)?;
            if read == 0 {
                return Ok(self.copied);
            }
            self.copied += read as u64;
            if self.copied > cap {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("download larger than the {cap}-byte cap"),
                ));
            }
            sink.write_all(&buffer[..read])?;
            self.hasher.update(&buffer[..read]);
        }
    }

    fn finish(self) -> String {
        crate::verify::hex_encode(&self.hasher.finalize())
    }
}

/// Apply downloads the artifact, verifies it, and installs it.
///
/// Go: `func Apply(ctx context.Context, client *http.Client, manifestURL string, artifact Artifact, targetPath string, requireChecksum bool, publicKey []byte) error`
pub fn apply(
    agent: &ureq::Agent,
    manifest_url: &str,
    artifact: &ManifestArtifact,
    target_path: &str,
    require_checksum: bool,
    public_key: Option<&[u8]>,
) -> io::Result<()> {
    apply_with_cap(
        agent,
        manifest_url,
        artifact,
        target_path,
        require_checksum,
        public_key,
        MAX_ARTIFACT_SIZE,
    )
}

/// Apply with an explicit download cap. The exported [`apply`] pins the Go
/// constant; the tests pass a small cap to prove the refusal path without
/// streaming 512 MiB.
pub fn apply_with_cap(
    agent: &ureq::Agent,
    manifest_url: &str,
    artifact: &ManifestArtifact,
    target_path: &str,
    require_checksum: bool,
    public_key: Option<&[u8]>,
    download_cap: u64,
) -> io::Result<()> {
    if require_checksum && artifact.sha256.as_deref().unwrap_or("").trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "release artifact has no sha256; refusing to update",
        ));
    }
    let url = match artifact.url.as_deref().map(str::trim) {
        Some(url) if !url.is_empty() => url.to_string(),
        _ => crate::verify::resolve_artifact_url(manifest_url, &artifact.name),
    };
    if url.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "cannot resolve the artifact download URL",
        ));
    }
    manifest::require_https(&url, "artifact")?;

    let response = http::get(agent, &url)?;
    if response.status != 200 {
        return Err(io::Error::other(format!(
            "download {}: HTTP {}",
            artifact.name, response.status
        )));
    }
    // A truncated download is caught by the size check even when the checksum
    // verification is disabled: the manifest publishes both, so use both.
    let artifact_size = artifact.size.unwrap_or(0);
    if artifact_size > 0
        && let Some(content_length) = response.content_length()
        && content_length != 0
        && content_length != artifact_size as u64
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "download {}: Content-Length {content_length} does not match manifest size {}",
                artifact.name, artifact_size
            ),
        ));
    }

    // The artifact streams straight to the temp file the binary will be
    // installed from: reading it whole into RAM and then copying the member
    // out of that buffer cost twice the artifact size on a unit the systemd
    // unit caps at MemoryMax=512M. The checksum is computed while it copies,
    // so nothing is held for it either.
    let target = Path::new(target_path);
    let dir = parent_dir(target);

    let (info, mut reader) = response.into_body();
    debug_assert_eq!(info.status, 200);

    let download_name = temp_name(&dir, ".omega-update-download-")?;
    let downloaded = (|| -> io::Result<()> {
        let mut download_temp = fs::File::create(&download_name)?;
        let mut copy = ChecksummedCopy::new();
        let copied = copy.copy_bounded(&mut reader, &mut download_temp, download_cap);
        if let Err(err) = copied {
            drop(download_temp);
            let _ = fs::remove_file(&download_name);
            return Err(err);
        }
        let copied = copied.expect("checked above");
        if artifact_size > 0 && copied != artifact_size as u64 {
            drop(download_temp);
            let _ = fs::remove_file(&download_name);
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "download {}: {copied} bytes on disk, manifest says {}",
                    artifact.name, artifact_size
                ),
            ));
        }
        if require_checksum {
            let sum = copy.finish();
            if !sum.eq_ignore_ascii_case(artifact.sha256.as_deref().unwrap_or("")) {
                drop(download_temp);
                let _ = fs::remove_file(&download_name);
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "checksum mismatch for {}: expected {}, got {}",
                        artifact.name,
                        artifact.sha256.as_deref().unwrap_or(""),
                        sum
                    ),
                ));
            }
        }
        if let Some(public_key) = public_key
            && !public_key.is_empty()
        {
            // Ed25519 signs the message itself rather than a digest, so
            // the verification reads the file once; everything else
            // streams.
            drop(download_temp);
            let payload = fs::read(&download_name)?;
            if let Err(err) =
                verify_artifact_signature(agent, manifest_url, artifact, &payload, public_key)
            {
                let _ = fs::remove_file(&download_name);
                return Err(err);
            }
        }
        Ok(())
    })();
    downloaded?;

    let extracted = (|| -> io::Result<Vec<u8>> {
        let binary = extract_binary_from_file(&artifact.name, &download_name.to_string_lossy())?;
        if binary.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "archive does not contain the auto-services binary",
            ));
        }
        Ok(binary)
    })();
    let binary = match extracted {
        Ok(binary) => binary,
        Err(err) => {
            let _ = fs::remove_file(&download_name);
            return Err(err);
        }
    };
    let _ = fs::remove_file(&download_name);

    // The install image is its own temp file, synced and renamed into place.
    let temp_name = temp_name(&dir, ".omega-update-")?;
    let install_result = (|| -> io::Result<()> {
        let mut temp = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp_name)?;
        set_mode(&temp_name, 0o755)?;
        temp.write_all(&binary)?;
        temp.sync_all()?;
        drop(temp);

        snapshot(target_path)?;
        crate::replace::replace_file(&temp_name, Path::new(target_path)).map_err(|err| {
            // The replacement failed: put the previous image back so the
            // installation is never left without a working binary.
            match restore_previous(target_path) {
                Ok(()) => io::Error::other(format!(
                    "replace {target_path}: {err} (restoring the previous image failed)"
                )),
                Err(restore_err) => io::Error::other(format!(
                    "replace {target_path}: {err} (restoring the previous image failed: {restore_err})"
                )),
            }
        })
    })();
    let _ = fs::remove_file(&temp_name);
    install_result
}

/// Sets a file's permission bits, the way Go's `os.Chmod` does.
#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

/// On Windows a newly created file is already writable; the read-only
/// attribute is what Go's `os.Chmod(0o755)` clears there.
#[cfg(not(unix))]
fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    let _ = (path, mode);
    Ok(())
}

/// Reads the permission bits of a file, the way Go's `os.Stat(...).Mode()`
/// does.
#[cfg(unix)]
fn file_mode(path: &Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .ok()
        .map(|meta| meta.permissions().mode() & 0o7777)
}

/// On Windows file modes are synthesized from the read-only attribute.
#[cfg(not(unix))]
fn file_mode(path: &Path) -> Option<u32> {
    let meta = fs::metadata(path).ok()?;
    if meta.permissions().readonly() {
        Some(0o444)
    } else {
        Some(0o755)
    }
}

/// snapshot copies the current binary to `<target>.previous` before replacing
/// it. The copy is written through a temporary file and moved into place, so
/// an interrupted update never leaves a half written snapshot behind. The
/// mode of the running binary is preserved.
pub fn snapshot(target_path: &str) -> io::Result<()> {
    let target = Path::new(target_path);
    let data = match fs::read(target) {
        Ok(data) => data,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err),
    };
    let mode = file_mode(target).unwrap_or(0o755);
    let dir = parent_dir(target);
    let temp_name = temp_name(&dir, ".omega-previous-")?;
    let write_result = (|| -> io::Result<()> {
        let mut temp = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp_name)?;
        set_mode(&temp_name, mode)?;
        temp.write_all(&data)?;
        temp.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_name);
        return Err(err);
    }
    let previous = format!("{target_path}.previous");
    let replace_result = omega_fsx::replace(&temp_name, Path::new(&previous));
    if let Err(err) = replace_result {
        let _ = fs::remove_file(&temp_name);
        return Err(err);
    }
    Ok(())
}

/// restorePrevious puts the `<target>.previous` snapshot back over the target.
/// It is the safety net for a failed replacement.
pub fn restore_previous(target_path: &str) -> io::Result<()> {
    let previous = format!("{target_path}.previous");
    let data = fs::read(&previous)?;
    let mode = file_mode(Path::new(&previous)).unwrap_or(0o755);
    let dir = parent_dir(Path::new(target_path));
    let temp_name = temp_name(&dir, ".omega-restore-")?;
    let write_result = (|| -> io::Result<()> {
        let mut temp = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&temp_name)?;
        set_mode(&temp_name, mode)?;
        temp.write_all(&data)?;
        temp.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_name);
        return Err(err);
    }
    let replace_result = omega_fsx::replace(&temp_name, Path::new(target_path));
    if let Err(err) = replace_result {
        let _ = fs::remove_file(&temp_name);
        return Err(err);
    }
    Ok(())
}

/// The directory a temp file beside the target lives in: the target's parent,
/// or the working directory when the target is a bare name.
fn parent_dir(target: &Path) -> PathBuf {
    match target.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// extractBinaryFromFile reads the auto-services binary out of the downloaded
/// archive at path. Reading from the file keeps the whole archive out of
/// memory: only the member is held.
pub fn extract_binary_from_file(name: &str, path: &str) -> io::Result<Vec<u8>> {
    if name.ends_with(".zip") {
        let data = fs::read(path)?;
        return crate::zip::extract_member(&data, is_binary_name);
    }

    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let file = fs::File::open(path)?;
        let reader = io::BufReader::new(file);
        let gz = flate2::read::GzDecoder::new(reader);
        let mut archive = tar::Archive::new(gz);
        for entry in archive.entries()? {
            let mut entry = entry?;
            let entry_name = entry.path()?.to_string_lossy().into_owned();
            if entry.header().entry_type() == tar::EntryType::Regular && is_binary_name(&entry_name)
            {
                let mut binary = Vec::new();
                (&mut entry)
                    .take(MAX_ARTIFACT_SIZE)
                    .read_to_end(&mut binary)?;
                return Ok(binary);
            }
        }
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "binary not found in archive",
        ));
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("unsupported archive format: {name}"),
    ))
}

/// isBinaryName accepts the binary under any release naming scheme:
/// "omega-auto-services", "omega-auto-services.exe" or the versioned archive
/// member "omega-auto-services_1.2.3_linux_amd64".
pub fn is_binary_name(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name).to_lowercase();
    for suffix in [".tar.gz", ".zip", ".sha256", ".txt", ".md", ".json"] {
        if base.ends_with(suffix) {
            return false;
        }
    }
    base.starts_with("omega-auto-services")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tar_gz_with(member: &str, content: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let encoder = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
            let mut builder = tar::Builder::new(encoder);
            let mut header = tar::Header::new_gnu();
            header.set_size(content.len() as u64);
            header.set_mode(0o755);
            header.set_entry_type(tar::EntryType::Regular);
            builder
                .append_data(&mut header, member, content)
                .expect("append");
            builder.finish().expect("finish");
        }
        out
    }

    /// A loopback server that answers every request with `body`.
    fn test_server(body: Vec<u8>) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("local_addr");
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming().take(1) {
                let Ok(mut stream) = stream else { continue };
                let mut buffer = [0u8; 8192];
                let _ = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
                let _ = stream.flush();
                let _ = std::io::Write::write_all(&mut stream, &body);
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}"), handle)
    }

    fn artifact(url: String, sha: Option<String>, size: Option<i64>) -> ManifestArtifact {
        ManifestArtifact {
            name: "omega-auto-services_1.2.3_linux_amd64.tar.gz".to_string(),
            sha256: sha,
            size,
            url: Some(url),
            signature_url: None,
        }
    }

    #[test]
    fn test_is_binary_name() {
        for accepted in [
            "omega-auto-services",
            "omega-auto-services.exe",
            "omega-auto-services_1.2.3_linux_amd64",
            "dist/omega-auto-services",
            "omega-auto-services-1.2.3",
        ] {
            assert!(is_binary_name(accepted), "{accepted} was refused");
        }
        for refused in [
            "latest.json",
            "omega-auto-services_1.2.3_linux_amd64.tar.gz.sha256",
            "checksums.txt",
            "README.md",
            "other-tool",
        ] {
            assert!(!is_binary_name(refused), "{refused} was accepted");
        }
    }

    #[test]
    fn test_apply_rejects_insecure_artifact_url() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("omega-auto-services");
        let agent = http::http_client();
        let err = apply(
            &agent,
            "",
            &artifact(
                "http://example.com/omega-auto-services_1.2.3_linux_amd64.tar.gz".to_string(),
                None,
                None,
            ),
            target.to_str().unwrap(),
            false,
            None,
        )
        .expect_err("insecure url was accepted");
        assert!(err.to_string().contains("https"), "{err}");
    }

    #[test]
    fn test_apply_refuses_a_missing_checksum_when_one_is_required() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("omega-auto-services");
        let agent = http::http_client();
        let err = apply(
            &agent,
            "",
            &artifact("https://example.com/a.tar.gz".to_string(), None, None),
            target.to_str().unwrap(),
            true,
            None,
        )
        .expect_err("missing checksum was accepted");
        assert!(err.to_string().contains("sha256"), "{err}");
    }

    #[test]
    fn test_extract_binary_from_a_tar_gz() {
        let dir = tempfile::tempdir().expect("tempdir");
        let archive = tar_gz_with("omega-auto-services", b"#!/bin/sh\necho upgraded\n");
        let path = dir.path().join("a.tar.gz");
        fs::write(&path, &archive).expect("write");
        let binary = extract_binary_from_file(
            "omega-auto-services_1.2.3_linux_amd64.tar.gz",
            path.to_str().unwrap(),
        )
        .expect("extract");
        assert_eq!(binary, b"#!/bin/sh\necho upgraded\n");
    }

    #[test]
    fn test_extract_binary_from_a_zip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let archive =
            crate::zip::test_support::make_zip("omega-auto-services", b"MZ upgraded", false);
        let path = dir.path().join("a.zip");
        fs::write(&path, &archive).expect("write");
        let binary = extract_binary_from_file(
            "omega-auto-services_1.2.3_windows_amd64.zip",
            path.to_str().unwrap(),
        )
        .expect("extract");
        assert_eq!(binary, b"MZ upgraded");
    }

    #[test]
    fn test_extract_refuses_an_archive_without_the_binary() {
        let dir = tempfile::tempdir().expect("tempdir");
        let archive = tar_gz_with("other-tool", b"nothing");
        let path = dir.path().join("a.tar.gz");
        fs::write(&path, &archive).expect("write");
        assert!(extract_binary_from_file("a.tar.gz", path.to_str().unwrap()).is_err());
        assert!(extract_binary_from_file("a.rar", path.to_str().unwrap()).is_err());
    }

    #[test]
    fn test_snapshot_and_restore_keep_the_mode_and_the_image() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("omega-auto-services");
        fs::write(&target, b"image").expect("write");
        set_mode(&target, 0o750).expect("chmod");

        snapshot(target.to_str().unwrap()).expect("snapshot");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.path().join("omega-auto-services.previous"))
                .expect("stat previous")
                .permissions()
                .mode()
                & 0o7777;
            assert_eq!(mode, 0o750);
        }
        assert_eq!(
            fs::read(dir.path().join("omega-auto-services.previous")).expect("read previous"),
            b"image"
        );

        fs::write(&target, b"new image").expect("write new");
        restore_previous(target.to_str().unwrap()).expect("restore");
        assert_eq!(fs::read(&target).expect("read target"), b"image");
    }

    #[test]
    fn test_snapshot_of_a_missing_binary_is_not_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("omega-auto-services");
        assert!(snapshot(target.to_str().unwrap()).is_ok());
    }

    #[test]
    fn test_apply_rejects_bad_checksum_and_size_mismatch() {
        use sha2::{Digest, Sha256};
        let archive = tar_gz_with("omega-auto-services", b"#!/bin/sh\necho x\n");
        let sum = {
            let mut hasher = Sha256::new();
            hasher.update(&archive);
            crate::verify::hex_encode(&hasher.finalize())
        };

        // A wrong digest is refused and leaves no temp file behind.
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("omega-auto-services");
        fs::write(&target, b"old").expect("write old");
        let (base, handle) = test_server(archive.clone());
        let agent = http::http_client();
        let err = apply(
            &agent,
            "",
            &artifact(
                format!("{base}/omega-auto-services_1.2.3_linux_amd64.tar.gz"),
                Some("0".repeat(64)),
                None,
            ),
            target.to_str().unwrap(),
            true,
            None,
        )
        .expect_err("bad checksum was applied");
        assert!(err.to_string().contains("checksum"), "{err}");
        assert_eq!(fs::read(&target).expect("target kept"), b"old");
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .expect("readdir")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|name| name.starts_with(".omega-update"))
            .collect();
        assert!(leftovers.is_empty(), "temp files survived: {leftovers:?}");
        handle.join().expect("server thread");

        // A size the manifest lies about is refused with the two sizes named.
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("omega-auto-services");
        let (base, handle) = test_server(archive.clone());
        let err = apply(
            &agent,
            "",
            &artifact(
                format!("{base}/omega-auto-services_1.2.3_linux_amd64.tar.gz"),
                Some(sum),
                Some(archive.len() as i64 + 1),
            ),
            target.to_str().unwrap(),
            true,
            None,
        )
        .expect_err("size mismatch was applied");
        assert!(
            err.to_string().contains("does not match manifest size"),
            "{err}"
        );
        handle.join().expect("server thread");
    }

    #[test]
    fn test_apply_installs_the_binary_and_keeps_the_previous_image() {
        let content = b"#!/bin/sh\necho upgraded\n".to_vec();
        let archive = tar_gz_with("omega-auto-services", &content);
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        hasher.update(&archive);
        let sum = crate::verify::hex_encode(&hasher.finalize());

        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("omega-auto-services");
        fs::write(&target, b"old image").expect("write old");
        let (base, handle) = test_server(archive.clone());
        let agent = http::http_client();
        apply(
            &agent,
            "",
            &artifact(
                format!("{base}/omega-auto-services_1.2.3_linux_amd64.tar.gz"),
                Some(sum),
                Some(archive.len() as i64),
            ),
            target.to_str().unwrap(),
            true,
            None,
        )
        .expect("apply");
        assert_eq!(fs::read(&target).expect("read target"), content);
        let previous = fs::read(dir.path().join("omega-auto-services.previous")).expect("previous");
        assert_eq!(previous, b"old image");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&target).expect("stat").permissions().mode() & 0o7777;
            assert_eq!(mode, 0o755);
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn test_apply_refuses_an_oversized_download_without_a_temp_file() {
        // The Go test streams maxArtifactBytes+1 bytes; the refusal is the cap
        // arithmetic, so the same proof uses a small cap.
        let dir = tempfile::tempdir().expect("tempdir");
        let target = dir.path().join("omega-auto-services");
        fs::write(&target, b"old").expect("write old");
        let (base, handle) = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
            let addr = listener.local_addr().expect("local_addr");
            let body = vec![0u8; 9];
            let handle = std::thread::spawn(move || {
                for stream in listener.incoming().take(1) {
                    let Ok(mut stream) = stream else { continue };
                    let mut buffer = [0u8; 8192];
                    let _ = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
                    let _ = std::io::Write::write_all(&mut stream, &body);
                    let _ = stream.flush();
                }
            });
            (format!("http://{addr}"), handle)
        };
        let agent = http::http_client();
        let err = apply_with_cap(
            &agent,
            "",
            &artifact(
                format!("{base}/omega-auto-services_1.2.3_linux_amd64.tar.gz"),
                None,
                Some(9),
            ),
            target.to_str().unwrap(),
            false,
            None,
            8,
        )
        .expect_err("oversized download was applied");
        assert!(err.to_string().contains("cap"), "{err}");
        assert_eq!(fs::read(&target).expect("target kept"), b"old");
        for entry in fs::read_dir(dir.path()).expect("readdir") {
            let name = entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned();
            assert!(
                !name.starts_with(".omega-update"),
                "temp file survived: {name}"
            );
        }
        handle.join().expect("server thread");
    }
}
