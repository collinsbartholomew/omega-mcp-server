//! Rust port of Go file `internal/updater/apply.go`.
//!
//! The download, the extraction and the replace are the M4 boundary in this
//! workspace: the HTTP transport lands with the provider crates. What M2
//! establishes is the step order and the refusal semantics, so the Go
//! statements that carry them are preserved in the doc comments of each
//! function below.

/// 512 MiB is the artifact size cap the Go code applies while downloading.
pub const MAX_ARTIFACT_SIZE: u64 = 512 * 1024 * 1024;

/// The signature file name the Go code derives for one artifact.
/// The signature file name the Go code derives for one artifact: a manifest
/// URL when it carries one, beside the artifact otherwise.
pub fn artifact_signature_name(artifact: &crate::manifest::Artifact) -> String {
    match &artifact.signature_url {
        Some(url) if !url.trim().is_empty() => url.trim().to_string(),
        _ => format!("{}.sig", artifact.name),
    }
}

/// is_binary_name accepts the binary under any release naming scheme:
/// "omega-auto-services", "omega-auto-services.exe" or the versioned archive
/// member "omega-auto-services_1.2.3_linux_amd64".
pub fn is_binary_name(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    let stem = base
        .strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".tar.gz"))
        .unwrap_or(base);
    stem == "omega-auto-services"
        || stem.starts_with("omega-auto-services_")
        || stem.starts_with("omega-auto-services-")
}