//! Rust port of the shared HTTP pieces of `internal/updater/manifest.go`
//! (`HTTPClient`, `updateTransport`, `tokenTransport`, `gitHubHosts`) plus the
//! body caps the Go code applies while reading a response.
//!
//! The Go package hands every call an `*http.Client`; here the same decisions
//! live in one [`http_client`] `Agent`: a two-minute global timeout (a stuck
//! update server can never hang the daemon) and a GitHub token that is only
//! ever sent to GitHub hosts. The manifest URL is operator-set, but the
//! artifact and signature URLs come from the manifest document, so an
//! unrestricted transport would hand a GitHub token to whatever host a
//! compromised or mistaken manifest named.

use std::io::{self, Read};
use std::time::Duration;

use ureq::http::HeaderMap;

/// The global timeout the Go `HTTPClient` applies.
const HTTP_TIMEOUT: Duration = Duration::from_secs(120);

/// 8 MiB is the manifest body cap the Go code applies in `FetchManifest`.
pub const MAX_MANIFEST_BYTES: u64 = 8 << 20;

/// 4 MiB is the GitHub release (asset list) body cap Go applies.
pub const MAX_RELEASE_BYTES: u64 = 4 << 20;

/// 1 MiB is the detached signature body cap Go applies in `FetchBytes`.
pub const MAX_SIGNATURE_BYTES: u64 = 1 << 20;

/// The GitHub hosts a release token is ever sent to.
const GITHUB_HOSTS: &[&str] = &[
    "github.com",
    "api.github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

/// Drops a trailing ":port" from a host, the way Go's `url.URL.Hostname()`
/// does. An IPv6 literal keeps its brackets.
pub fn strip_port(host: &str) -> &str {
    let host = host.trim();
    if let Some(rest) = host.strip_prefix('[') {
        // A bracketed IPv6 literal, with or without a port after it: Go's
        // Hostname() drops both the brackets and the port.
        return match rest.find(']') {
            Some(close) => &rest[..close],
            None => rest,
        };
    }
    match host.rfind(':') {
        Some(colon) if !host[..colon].contains(':') => &host[..colon],
        _ => host,
    }
}

/// Is this a GitHub host that should receive the auth token?
pub fn is_github_host(host: &str) -> bool {
    let host = strip_port(host).to_lowercase();
    GITHUB_HOSTS.contains(&host.as_str())
}

/// The hostname of a URL, for the token decision: the part between "://"
/// and the first "/", "?" or "#". IPv6 hosts keep their brackets, which is
/// fine here because only GitHub hosts are ever matched.
pub fn url_host(url: &str) -> &str {
    let after_scheme = match url.find("://") {
        Some(idx) => &url[idx + 3..],
        None => url,
    };
    let end = after_scheme
        .find(['/', '?', '#'])
        .unwrap_or(after_scheme.len());
    &after_scheme[..end]
}

/// The hostname of a URL without any port, which is what the loopback and
/// token decisions compare.
pub fn url_hostname(url: &str) -> &str {
    strip_port(url_host(url))
}

/// Load the GitHub token from the environment, exactly as the Go
/// `updateTransport` does: `OMEGA_UPDATE_TOKEN`, then the GitHub Actions
/// default `GH_TOKEN`. A public repository works without one.
pub fn github_token() -> Option<String> {
    for var in ["OMEGA_UPDATE_TOKEN", "GH_TOKEN"] {
        if let Ok(value) = std::env::var(var) {
            let token = value.trim();
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }
    None
}

/// The default client: bounded so a stuck update server can never hang the
/// daemon.
///
/// Go: `func HTTPClient() *http.Client { return &http.Client{Timeout: 2 *
/// time.Minute, Transport: updateTransport()} }`
pub fn http_client() -> ureq::Agent {
    let config = ureq::config::Config::builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .build();
    ureq::Agent::new_with_config(config)
}

/// A completed GET whose body has not been read yet. It carries the status,
/// the URI that ultimately served the response (the redirect's final hop,
/// which is what the Go `resp.Request.URL` sees), the response headers and
/// the unread body.
pub struct Get {
    pub status: u16,
    pub uri: String,
    headers: HeaderMap,
    reader: Box<dyn Read + Send + 'static>,
}

impl Get {
    /// The response body's length as the server reported it.
    pub fn content_length(&self) -> Option<u64> {
        self.headers
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok())
    }

    /// Reads the whole body, refusing anything past `cap` bytes the way Go's
    /// `io.LimitReader` plus "did it end" check does.
    pub fn read_all_capped(&mut self, cap: u64) -> io::Result<Vec<u8>> {
        read_capped(&mut self.reader, cap)
    }

    /// Consumes the response, handing back what the caller needs to know
    /// about it and the unread body as a stream. The streaming install in
    /// `apply` copies the body straight to disk without holding it whole.
    pub fn into_body(self) -> (ResponseInfo, Box<dyn Read + Send + 'static>) {
        (
            ResponseInfo {
                status: self.status,
                uri: self.uri.clone(),
                content_length: self.content_length(),
            },
            self.reader,
        )
    }
}

/// What the caller needs to know about a response before it reads the body.
#[derive(Debug, Clone)]
pub struct ResponseInfo {
    pub status: u16,
    pub uri: String,
    pub content_length: Option<u64>,
}

/// Reads a body to the end, refusing one byte past `cap` exactly the way Go's
/// `io.LimitReader` reads do: the copy stops, and the caller checks the count.
pub fn read_capped(reader: &mut (impl Read + ?Sized), cap: u64) -> io::Result<Vec<u8>> {
    let reader = &mut *reader;
    let mut body = Vec::new();
    reader.take(cap).read_to_end(&mut body)?;
    // A body that filled the cap may have more behind it: read one byte to
    // find out, so the copy fails instead of silently truncating.
    let mut probe = [0u8; 1];
    if reader.read(&mut probe)? > 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("response body larger than the {cap}-byte cap"),
        ));
    }
    Ok(body)
}

impl std::fmt::Debug for Get {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Get")
            .field("status", &self.status)
            .field("uri", &self.uri)
            .finish()
    }
}

/// The `Authorization` header value the transport attaches to `url`, or
/// `None` when the request must go out without credentials. Only GitHub hosts
/// ever see the token: the manifest names its own artifact URLs, so an
/// unrestricted header would hand the token to whatever host the manifest
/// names. Split out from [`get`] so the decision is testable without a
/// network.
pub fn authorization(url: &str) -> Option<String> {
    let token = github_token()?;
    if is_github_host(url_host(url)) {
        Some(format!("token {token}"))
    } else {
        None
    }
}

/// GETs `url`, attaching the GitHub token when the URL names a GitHub host,
/// and returns the unread response.
///
/// Go: the RoundTripper in `updateTransport` (the request is cloned and the
/// `Authorization: token ...` header is set only on GitHub hosts).
pub fn get(agent: &ureq::Agent, url: &str) -> io::Result<Get> {
    let mut request = agent.get(url);
    if let Some(authorization) = authorization(url) {
        request = request.header("Authorization", &authorization);
    }
    let response = request
        .call()
        .map_err(|err| io::Error::other(format!("GET {url}: {err}")))?;

    let status = response.status().as_u16();
    let uri = ureq::ResponseExt::get_uri(&response).to_string();
    let headers = response.headers().clone();
    let reader: Box<dyn Read + Send + 'static> = Box::new(response.into_body().into_reader());

    Ok(Get {
        status,
        uri,
        headers,
        reader,
    })
}
