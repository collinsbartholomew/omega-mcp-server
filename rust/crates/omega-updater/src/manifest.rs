//! Rust port of Go file `internal/updater/manifest.go`.
//!
//! Port notes:
//! - Manifest struct with JSON unmarshaling for latest.json and GitHub API shape
//! - CompareVersions implements semver-ish comparison
//! - Token transport for GitHub hosts only

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::io;

/// GitHub hosts for token authentication.
const GITHUB_HOSTS: &[&str] = &[
    "github.com",
    "api.github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// Is this a GitHub host that should receive the auth token?
pub fn is_github_host(host: &str) -> bool {
    let host_lower = host.to_lowercase();
    GITHUB_HOSTS.iter().any(|h| host_lower == *h)
}

/// Manifest is the document a release publishes as latest.json.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub built_by: Option<String>,
    pub platforms: HashMap<String, Artifact>,
    /// artifactBase is the directory the manifest's archives live in.
    #[serde(skip)]
    pub artifact_base: String,
}

impl Manifest {
    /// Returns the artifact for the given platform.
    pub fn get_platform(&self, platform: &str) -> Option<&Artifact> {
        self.platforms.get(platform)
    }
}

/// Artifact describes one platform archive.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Artifact {
    pub name: String,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub size: Option<i64>,
    #[serde(default)]
    pub url: Option<String>,
    /// SignatureURL is where the artifact's detached signature lives.
    #[serde(default)]
    pub signature_url: Option<String>,
}

impl Artifact {
    /// Returns the signature file name for this artifact.
    pub fn signature_name(&self) -> String {
        if let Some(url) = &self.signature_url {
            url.trim().to_string()
        } else {
            format!("{}.sig", self.name)
        }
    }
}

/// Update is the outcome of a check.
#[derive(Debug, Clone)]
pub struct Update {
    pub available: bool,
    pub current: String,
    pub remote: Manifest,
    pub artifact: Artifact,
    pub platform: String,
}

/// Extract hostname from a URL for checking loopback.
fn extract_host(url: &str) -> &str {
    // Find scheme://
    let after_scheme = if let Some(s_idx) = url.find("://") {
        &url[s_idx + 3..]
    } else {
        url
    };
    // Find first / or end
    after_scheme.split('/').next().unwrap_or(after_scheme)
}

/// Extract scheme from a URL.
fn extract_scheme(url: &str) -> &str {
    if let Some(s_idx) = url.find("://") {
        &url[..s_idx]
    } else {
        "http"
    }
}

/// Check if a host is a loopback address.
pub fn is_loopback_host(host: &str) -> bool {
    let host = host.trim();

    // Check for localhost string
    let host_lower = host.to_lowercase();
    if host_lower == "localhost" {
        return true;
    }

    // Check for IP addresses
    if let Ok(addr) = host.parse::<std::net::IpAddr>() {
        match addr {
            std::net::IpAddr::V4(v4) => return v4 == std::net::Ipv4Addr::LOCALHOST,
            std::net::IpAddr::V6(v6) => return v6 == std::net::Ipv6Addr::LOCALHOST,
        }
    }

    false
}

/// Require HTTPS - reject URLs that are not https:// except for loopback.
pub fn require_https(raw: &str, what: &str) -> io::Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{what} URL must not be empty"),
        ));
    }

    let scheme = extract_scheme(trimmed);
    let host = extract_host(trimmed);

    match scheme {
        "https" => Ok(()),
        "http" => {
            if is_loopback_host(host) {
                Ok(())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{what} URL must use https: {trimmed}"),
                ))
            }
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{what} URL must use https: {trimmed}"),
        )),
    }
}

/// assetBase returns the directory part of a release asset URL.
fn asset_base(url: &str) -> String {
    if let Some(idx) = url.rfind('/') {
        if idx > 0 {
            return url[..idx + 1].to_string();
        }
    }
    url.to_string()
}

/// withArtifactBase adds the base URL to artifacts that don't have one.
fn with_artifact_base(platforms: &mut HashMap<String, Artifact>, base: &str) {
    if base.is_empty() {
        return;
    }
    for artifact in platforms.values_mut() {
        if artifact.url.is_none() {
            artifact.url = Some(format!("{}{}", base, artifact.name));
        }
    }
}

/// Load the GitHub token from environment.
fn load_github_token() -> Option<String> {
    env::var("OMEGA_UPDATE_TOKEN")
        .ok()
        .or(env::var("GH_TOKEN").ok())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

/// FetchManifest downloads and normalizes a manifest.
pub async fn fetch_manifest(raw_url: &str, _allow_prerelease: bool) -> io::Result<Manifest> {
    require_https(raw_url, "manifest")?;

    // TODO: Implement HTTP client
    // For now, this is a stub
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "HTTP client not yet implemented",
    ))
}

/// CompareVersions compares dotted numeric versions.
/// Returns >0 when a is newer than b.
pub fn compare_versions(a: &str, b: &str) -> i32 {
    let parse = |v: String| {
        let v = v.trim();
        let v = v.strip_prefix('v').unwrap_or(v);

        let (num_part, pre) = if let Some(idx) = v.find(|c: char| c == '-' || c == '+') {
            (v[..idx].to_string(), Some(v[idx + 1..].to_string()))
        } else {
            (v.to_string(), None)
        };

        let parts: Vec<i32> = num_part
            .split('.')
            .map(|p| p.trim().parse().unwrap_or(0))
            .collect();

        (parts, pre)
    };

    let (a_nums, a_pre) = parse(a.to_string());
    let (b_nums, b_pre) = parse(b.to_string());

    let max_len = a_nums.len().max(b_nums.len());

    for i in 0..max_len {
        let av = a_nums.get(i).copied().unwrap_or(0);
        let bv = b_nums.get(i).copied().unwrap_or(0);

        if av != bv {
            return if av > bv { 1 } else { -1 };
        }
    }

    // Same version number, compare prerelease
    match (a_pre, b_pre) {
        (None, Some(_)) => 1, // Release is newer than prerelease
        (Some(_), None) => -1,
        (Some(a_pre), Some(b_pre)) => a_pre.cmp(&b_pre) as i32,
        (None, None) => 0,
    }
}

/// Platform name for current system.
fn platform_name() -> &'static str {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;

    let goos = match os {
        "linux" => "linux",
        "darwin" => "darwin",
        "windows" => "windows",
        _ => os,
    };

    let goarch = match arch {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        _ => arch,
    };

    Box::leak(format!("{goos}-{goarch}").into_boxed_str())
}

/// Check compares the running version with the manifest.
pub async fn check(
    url: &str,
    current_version: &str,
    _allow_prerelease: bool,
) -> io::Result<Update> {
    let manifest = fetch_manifest(url, false).await?;
    let platform = platform_name();
    let artifact = manifest.get_platform(platform).cloned().unwrap_or_default();

    let available = compare_versions(&manifest.version, current_version) > 0;

    Ok(Update {
        available,
        current: current_version.to_string(),
        remote: manifest,
        artifact,
        platform: platform.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compare_versions() {
        assert_eq!(compare_versions("1.2.3", "1.2.3"), 0);
        assert!(compare_versions("v1.3.0", "1.2.9") > 0);
        assert!(compare_versions("1.2.9", "1.3.0") < 0);
        assert!(compare_versions("2.0", "1.99.99") > 0);
        assert!(compare_versions("1.0.0-alpha", "1.0.0") < 0);
        assert!(compare_versions("1.0.0", "1.0.0-beta") > 0);
    }

    #[test]
    fn test_is_loopback_host() {
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("::1"));
        assert!(is_loopback_host("localhost"));
        assert!(!is_loopback_host("example.com"));
        assert!(!is_loopback_host("192.168.1.1"));
    }

    #[test]
    fn test_require_https() {
        assert!(require_https("https://example.com/latest.json", "manifest").is_ok());
        assert!(require_https("http://127.0.0.1/latest.json", "manifest").is_ok());
        assert!(require_https("http://example.com/latest.json", "manifest").is_err());
        assert!(require_https("", "manifest").is_err());
    }
}
