//! Rust port of Go file `internal/updater/manifest.go`.
//!
//! Port notes:
//! - Manifest struct with JSON unmarshaling for latest.json and GitHub API shape
//! - CompareVersions implements semver-ish comparison
//! - The token transport and the response body caps live in [`crate::http`].

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io;

use crate::http;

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

/// Check if a host is a loopback address. The port is dropped first, the way
/// Go's `parsed.Hostname()` drops it: "127.0.0.1:8080" is loopback.
pub fn is_loopback_host(host: &str) -> bool {
    let host = crate::http::strip_port(host.trim());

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
pub fn asset_base(url: &str) -> String {
    match url.rfind('/') {
        Some(idx) if idx > 0 => url[..=idx].to_string(),
        _ => String::new(),
    }
}

/// withArtifactBase adds the base URL to artifacts that don't have one.
pub fn with_artifact_base(
    platforms: &HashMap<String, Artifact>,
    base: &str,
) -> HashMap<String, Artifact> {
    if base.is_empty() {
        return platforms.clone();
    }
    platforms
        .iter()
        .map(|(key, artifact)| {
            let mut artifact = artifact.clone();
            if artifact.url.as_deref().unwrap_or("").is_empty() {
                artifact.url = Some(format!("{base}{}", artifact.name));
            }
            (key.clone(), artifact)
        })
        .collect()
}

/// githubLatestAssetURL maps a GitHub release download URL onto the API asset
/// URL of the same file, authenticating with the configured token.
pub fn github_latest_asset_url(raw_url: &str) -> Option<String> {
    let rest = raw_url
        .strip_prefix("https://")
        .or_else(|| raw_url.strip_prefix("http://"))?;
    let (host, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    if host != "github.com" {
        return None;
    }
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    // /{owner}/{repo}/releases/latest/download/{asset}
    if parts.len() < 6 || parts[2] != "releases" || parts[3] != "latest" || parts[4] != "download" {
        return None;
    }
    Some(format!(
        "https://api.github.com/repos/{}/{}/releases/latest",
        parts[0], parts[1]
    ))
}

/// fetchGitHubAsset downloads the named asset from a GitHub release through
/// the API (private repositories require the token on every request).
fn fetch_github_asset(agent: &ureq::Agent, api_url: &str) -> io::Result<Vec<u8>> {
    let mut release = http::get(agent, api_url)?;
    if release.status != 200 {
        return Err(io::Error::other(format!(
            "release request: HTTP {}",
            release.status
        )));
    }
    let body = release.read_all_capped(http::MAX_RELEASE_BYTES)?;
    let release: GitHubRelease = serde_json::from_slice(&body)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err.to_string()))?;

    for asset in &release.assets {
        if asset.name != "latest.json" {
            continue;
        }
        let mut asset_get = http::get(agent, &asset.url)?;
        if asset_get.status != 200 {
            return Err(io::Error::other(format!(
                "asset request: HTTP {}",
                asset_get.status
            )));
        }
        return asset_get.read_all_capped(http::MAX_MANIFEST_BYTES);
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "latest.json asset not found in release {}",
            release.tag_name
        ),
    ))
}

/// The GitHub releases-API shape for one release.
#[derive(Debug, Deserialize)]
struct GitHubRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

/// One asset of a GitHub release.
#[derive(Debug, Deserialize)]
struct GitHubAsset {
    name: String,
    #[serde(default)]
    browser_download_url: String,
    /// The API URL of the asset, which private repositories must fetch through.
    #[serde(default)]
    url: String,
}

/// The GitHub releases-API response shape, as the Go `release` struct decodes
/// it when the body is not a manifest: the asset that matters is `latest.json`.
#[derive(Debug, Deserialize)]
struct GitHubReleaseAssets {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

/// FetchManifest downloads and normalizes a manifest. url may point at a
/// latest.json asset or at a GitHub releases API "latest" endpoint.
///
/// The URL must use https:// (http:// is accepted for loopback hosts only, so
/// a test server can serve a manifest locally): the manifest decides which
/// binary is downloaded and executed, so it must not travel in the clear.
pub fn fetch_manifest(
    agent: &ureq::Agent,
    raw_url: &str,
    allow_prerelease: bool,
) -> io::Result<Manifest> {
    require_https(raw_url, "manifest")?;

    // A private repository does not serve the browser download URL
    // (releases/latest/download/...) anonymously, so the updater first asks
    // the GitHub API for the release and fetches the manifest asset from it.
    // A public repository needs no token and still works.
    if let Some(api_url) = github_latest_asset_url(raw_url)
        && let Ok(body) = fetch_github_asset(agent, &api_url)
        && !body.is_empty()
        && let Ok(manifest) = serde_json::from_slice::<Manifest>(&body)
        && !manifest.version.is_empty()
        && !manifest.platforms.is_empty()
    {
        {
            // The artifacts still download from the release page;
            // only the manifest itself came through the API.
            let base = asset_base(raw_url);
            return Ok(Manifest {
                platforms: with_artifact_base(&manifest.platforms, &base),
                artifact_base: base,
                ..manifest
            });
        }
    }

    let mut response = http::get(agent, raw_url)?;
    if response.status != 200 {
        return Err(io::Error::other(format!(
            "manifest request: HTTP {}",
            response.status
        )));
    }
    let body = response.read_all_capped(http::MAX_MANIFEST_BYTES)?;

    // The final URL is the one that served the manifest: a redirect (the
    // GitHub "latest-download" link) points at the directory the release
    // assets really live in.
    let final_url = if response.uri.is_empty() {
        raw_url.to_string()
    } else {
        response.uri.clone()
    };

    // Generic manifest first.
    if let Ok(manifest) = serde_json::from_slice::<Manifest>(&body)
        && !manifest.version.is_empty()
        && !manifest.platforms.is_empty()
    {
        {
            // Every artifact gets an absolute URL, so the updater downloads
            // exactly what the manifest names, whichever host served it.
            let base = asset_base(&final_url);
            return Ok(Manifest {
                platforms: with_artifact_base(&manifest.platforms, &base),
                artifact_base: base,
                ..manifest
            });
        }
    }

    // GitHub releases API: pick the latest.json asset and follow it.
    let Ok(release) = serde_json::from_slice::<GitHubReleaseAssets>(&body) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "response is neither a release manifest nor a GitHub release",
        ));
    };
    if release.tag_name.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "response is neither a release manifest nor a GitHub release",
        ));
    }
    if release.prerelease && !allow_prerelease {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "latest release is a prerelease and prereleases are disabled",
        ));
    }
    if let Some(asset) = release
        .assets
        .iter()
        .find(|asset| asset.name == "latest.json")
    {
        require_https(&asset.browser_download_url, "manifest")?;
        let manifest = fetch_manifest(agent, &asset.browser_download_url, allow_prerelease)?;
        // Remember the asset's directory so Apply can resolve per-platform
        // archives against the real release assets, not the API host.
        let base = asset_base(&asset.browser_download_url);
        return Ok(Manifest {
            platforms: with_artifact_base(&manifest.platforms, &base),
            artifact_base: base,
            ..manifest
        });
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "release has no latest.json asset",
    ))
}

/// PlatformFromArchive maps an archive file name to "goos-goarch".
///
/// Go: `var archivePattern = regexp.MustCompile(`_(linux|darwin|windows)_(amd64|arm64)\.(tar\.gz|zip)$`)`
pub fn platform_from_archive(name: &str) -> Option<String> {
    let archive = [".tar.gz", ".zip"]
        .into_iter()
        .find(|suffix| name.ends_with(suffix))?;
    let stem = &name[..name.len() - archive.len()];
    // The same two anchored components the Go regexp reads, right to left.
    let (stem, goarch) = stem.rsplit_once('_')?;
    let (_, goos) = stem.rsplit_once('_')?;
    if !matches!(goos, "linux" | "darwin" | "windows") {
        return None;
    }
    if !matches!(goarch, "amd64" | "arm64") {
        return None;
    }
    Some(format!("{goos}-{goarch}"))
}

/// CompareVersions compares dotted numeric versions.
/// Returns >0 when a is newer than b.
pub fn compare_versions(a: &str, b: &str) -> i32 {
    let parse = |v: String| {
        let v = v.trim();
        let v = v.strip_prefix('v').unwrap_or(v);

        let (num_part, pre) = if let Some(idx) = v.find(['-', '+']) {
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

/// Check compares the running version with the manifest and resolves the
/// archive for this platform.
pub fn check(
    agent: &ureq::Agent,
    url: &str,
    current_version: &str,
    allow_prerelease: bool,
) -> io::Result<Update> {
    let manifest = fetch_manifest(agent, url, allow_prerelease)?;
    let platform = crate::platform::platform_name();
    // Go: a manifest with no artifact for this platform is an error, not an
    // empty update.
    let Some(artifact) = manifest.get_platform(platform).cloned() else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "release {} has no artifact for {platform}",
                manifest.version
            ),
        ));
    };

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
        assert!(is_loopback_host("127.0.0.1:8080"));
        assert!(is_loopback_host("[::1]:8080"));
        assert!(is_loopback_host("localhost:1234"));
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

    #[test]
    fn test_platform_from_archive() {
        assert_eq!(
            platform_from_archive("omega-auto-services_1.2.0_linux_amd64.tar.gz").as_deref(),
            Some("linux-amd64")
        );
        assert_eq!(
            platform_from_archive("omega-auto-services_1.2.0_darwin_arm64.tar.gz").as_deref(),
            Some("darwin-arm64")
        );
        assert_eq!(
            platform_from_archive("omega-auto-services_1.2.0_windows_amd64.zip").as_deref(),
            Some("windows-amd64")
        );
        assert!(platform_from_archive("random.txt").is_none());
    }

    /// A loopback HTTP server for the duration of one test: it answers `count`
    /// requests with `handler` and then returns. The Go tests use `httptest`;
    /// this is the same shape with no dependency.
    fn test_server<F>(count: usize, handler: F) -> (String, std::thread::JoinHandle<()>)
    where
        F: Fn(&str) -> (u16, String) + Send + 'static,
    {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("local_addr");
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming().take(count) {
                use std::io::Write as _;
                let Ok(mut stream) = stream else { continue };
                let mut buffer = [0u8; 8192];
                let read = std::io::Read::read(&mut stream, &mut buffer).unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                let (status, body) = handler(&request);
                let reason = match status {
                    200 => "OK",
                    404 => "Not Found",
                    _ => "OK",
                };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
                let _ = stream.flush();
            }
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn test_fetch_manifest_rejects_insecure_url() {
        for raw in [
            "http://example.com/latest.json",
            "ftp://example.com/latest.json",
            "file:///etc/passwd",
            "",
        ] {
            let agent = http::http_client();
            let err = fetch_manifest(&agent, raw, false).expect_err(raw);
            let message = err.to_string();
            assert!(
                message.contains("https") || message.contains("empty"),
                "unexpected error for {raw:?}: {message}"
            );
        }
    }

    #[test]
    fn test_fetch_manifest_allows_loopback_and_absolutizes_artifact_urls() {
        fn handler(request: &str) -> (u16, String) {
            assert!(request.starts_with("GET "), "unexpected request: {request}");
            (
                200,
                r#"{"version":"1.2.3","platforms":{"linux-amd64":{"name":"omega-auto-services_1.2.3_linux_amd64.tar.gz","sha256":"abc"},
                "windows-amd64":{"name":"omega-auto-services_1.2.3_windows_amd64.zip","sha256":"def","url":"https://example.com/custom.zip"}}}"#
                    .to_string(),
            )
        }
        let (base, handle) = test_server(1, handler);
        let agent = http::http_client();
        let manifest = fetch_manifest(&agent, &format!("{base}/latest.json"), false)
            .expect("loopback manifest");

        let linux = &manifest.platforms["linux-amd64"];
        assert!(
            linux
                .url
                .as_deref()
                .is_some_and(|url| url.starts_with(&format!("{base}/")))
        );
        assert!(
            linux
                .url
                .as_deref()
                .is_some_and(|url| url.ends_with(&linux.name))
        );
        assert_eq!(
            manifest.platforms["windows-amd64"].url.as_deref(),
            Some("https://example.com/custom.zip")
        );
        handle.join().expect("server thread");
    }

    #[test]
    fn test_fetch_manifest_from_github_api() {
        // The release names the asset URLs on the same server that served the
        // release, which is what the Go test does with r.Host.
        fn handler(request: &str) -> (u16, String) {
            let host = request
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("host").then(|| value.trim())
                })
                .unwrap_or("127.0.0.1")
                .to_string();
            let base = format!("http://{host}");
            let path = request.split(' ').nth(1).unwrap_or("/");
            let (status, body) = match path {
                "/repos/acme/omega/releases/latest" => (
                    200,
                    r#"{"tag_name":"v2.0.0","prerelease":false,"assets":[
                        {"name":"latest.json","size":10,"browser_download_url":"PLACEHOLDER/asset/latest.json","url":"PLACEHOLDER/asset/latest.json"},
                        {"name":"other.zip","size":1,"browser_download_url":"PLACEHOLDER/other.zip","url":"PLACEHOLDER/other.zip"}]}"#
                        .to_string(),
                ),
                _ => (
                    200,
                    r#"{"version":"2.0.0","platforms":{"linux-amd64":{"name":"a.tar.gz","sha256":"abc"}}}"#
                        .to_string(),
                ),
            };
            (status, body.replace("PLACEHOLDER", &base))
        }
        let (base, handle) = test_server(2, handler);
        let agent = http::http_client();
        let manifest = fetch_manifest(
            &agent,
            &format!("{base}/repos/acme/omega/releases/latest"),
            false,
        )
        .expect("github api manifest");
        assert_eq!(manifest.version, "2.0.0");
        assert_eq!(manifest.platforms["linux-amd64"].name, "a.tar.gz");
        handle.join().expect("server thread");
    }

    #[test]
    fn test_check_reports_the_platform_artifact() {
        let platform = crate::platform::platform_name().to_string();
        let file_platform = platform.replace('-', "_");
        let in_body = platform.clone();
        let in_name = file_platform.clone();
        let handler = move |_request: &str| -> (u16, String) {
            (
                200,
                format!(
                    r#"{{"version":"9.9.9","platforms":{{"{in_body}":{{"name":"omega-auto-services_9.9.9_{in_name}.tar.gz","sha256":"abc"}}}}}}"#
                ),
            )
        };
        let (base, handle) = test_server(1, handler);
        let agent = http::http_client();
        let update = check(&agent, &format!("{base}/latest.json"), "1.0.0", false).expect("check");
        assert!(update.available);
        assert_eq!(update.current, "1.0.0");
        assert_eq!(update.platform, platform);
        assert_eq!(
            update.artifact.name,
            format!("omega-auto-services_9.9.9_{file_platform}.tar.gz")
        );
        handle.join().expect("server thread");
    }

    #[test]
    fn test_github_host_and_token_decisions() {
        assert!(http::is_github_host("github.com"));
        assert!(http::is_github_host("api.github.com:443"));
        assert!(!http::is_github_host("example.com"));
        assert_eq!(
            http::url_host("https://api.github.com/repos/x/y"),
            "api.github.com"
        );
        assert_eq!(
            http::url_host("https://example.com:8443/a?b#c"),
            "example.com:8443"
        );
    }
}
