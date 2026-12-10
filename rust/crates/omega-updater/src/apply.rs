//! Rust port of Go file `internal/updater/apply.go`.
//!
//! Port notes:
//! - Download-verify-extract flow
//! - Uses omega-fsx::replace for atomic replacement
//! - Supports tar.gz, zip, and .tgz archives

use crate::{artifact_signature_name, check_sha256, resolve_artifact_url};
use omega_fsx::replace;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

/// Apply downloads the artifact, verifies its checksum, extracts the binary and
/// replaces targetPath atomically.
///
/// Go: `func Apply(ctx context.Context, client *http.Client, manifestURL string, artifact Artifact, targetPath string, requireChecksum bool, publicKey []byte) error` in apply.go
pub async fn apply(
    _manifest_url: &str,
    artifact: &crate::ManifestArtifact,
    target_path: &str,
    _require_checksum: bool,
    _public_key: Option<&[u8]>,
) -> io::Result<()> {
    // TODO: Implement HTTP download
    // For now, this is a stub
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "HTTP download not yet implemented",
    ))
}

/// extract_binary pulls the omega-auto-services binary out of a tar.gz or zip archive.
pub(crate) fn extract_binary(name: &str, payload: &[u8]) -> io::Result<Vec<u8>> {
    if name.to_ascii_lowercase().ends_with(".zip") {
        extract_from_zip(name, payload)
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        extract_from_tar_gz(name, payload)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported archive format: {name}"),
        ))
    }
}

fn extract_from_zip(name: &str, payload: &[u8]) -> io::Result<Vec<u8>> {
    use zip::ZipArchive;

    let cursor = io::Cursor::new(payload);
    let mut archive =
        ZipArchive::new(cursor).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if is_binary_name(file.name()) {
            let mut binary = Vec::new();
            file.read_to_end(&mut binary)?;
            return Ok(binary);
        }
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "binary not found in archive",
    ))
}

fn extract_from_tar_gz(name: &str, payload: &[u8]) -> io::Result<Vec<u8>> {
    use flate2::read::GzDecoder;
    use tar::Archive;
    use tar::EntryType;

    let decoder = GzDecoder::new(payload);
    let mut archive = Archive::new(decoder);

    for entry in archive
        .entries()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
    {
        let mut entry = entry.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let header = entry.header();

        if matches!(header.entry_type(), EntryType::Regular)
            && is_binary_name(entry.path()?.to_str().unwrap_or(""))
        {
            let mut binary = Vec::new();
            entry.read_to_end(&mut binary)?;
            return Ok(binary);
        }
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "binary not found in archive",
    ))
}

/// Check if a file name inside an archive is the binary we want to extract.
pub(crate) fn is_binary_name(name: &str) -> bool {
    let base = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();

    // Common extensions to exclude
    for suffix in [".tar.gz", ".zip", ".sha256", ".txt", ".md", ".json"] {
        if base.ends_with(suffix) {
            return false;
        }
    }

    base.starts_with("omega-auto-services")
}

/// snapshot copies the current binary to "<target>.previous" before replacing it.
pub(crate) fn snapshot(target_path: &str) -> io::Result<()> {
    let path = Path::new(target_path);

    let data = match fs::read(path) {
        Ok(d) => d,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };

    let mode = fs::metadata(path)
        .map(|m| m.permissions())
        .unwrap_or_else(|_| fs::Permissions::from_mode(0o755));

    let dir = path
        .parent()
        .unwrap_or(Path::new("."))
        .to_str()
        .unwrap_or(".");

    let temp_path = format!("{dir}/.omega-previous");

    let temp = fs::File::create_new(format!("{}.tmp", temp_path))?;
    let mut temp = temp;
    temp.set_permissions(mode)?;
    temp.write_all(&data)?;
    temp.sync_all()?;
    temp.flush()?;
    drop(temp);

    fs::rename(&temp_path, format!("{}.previous", target_path))
}

/// restore_previous puts the "<target>.previous" snapshot back over the target.
pub(crate) fn restore_previous(target_path: &str) -> io::Result<()> {
    let previous = format!("{}.previous", target_path);
    let data = fs::read(&previous)?;
    let mode = fs::metadata(&previous)
        .map(|m| m.permissions())
        .unwrap_or_else(|_| fs::Permissions::from_mode(0o755));

    let temp = fs::File::create_new(format!("{}.tmp", target_path))?;
    let mut temp = temp;
    temp.set_permissions(mode)?;
    temp.write_all(&data)?;
    temp.sync_all()?;
    temp.flush()?;
    drop(temp);

    replace(
        Path::new(&format!("{}.tmp", target_path)),
        Path::new(target_path),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_binary_name() {
        assert!(is_binary_name("omega-auto-services"));
        assert!(is_binary_name("omega-auto-services.exe"));
        assert!(is_binary_name("omega-auto-services_1.2.3_linux_amd64"));
        assert!(!is_binary_name("omega-auto-services.tar.gz"));
        assert!(!is_binary_name("README.md"));
        assert!(!is_binary_name("checksum.sha256"));
    }
}
