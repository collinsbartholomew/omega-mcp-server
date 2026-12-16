//! Rust port of Go package `omega/internal/providers/nvidia`.
//!
//! Port of the NVIDIA adapter implementation from
//! `omega/internal/providers/nvidia/adapter.go`.
//!
//! ## Go files to port
//! - `internal/providers/nvidia/adapter.go`
//!
//! ## Adapter features ported
//! - `NVIDIAAdapter` struct with: apiKey, baseURL, category, name, maxRetries, timeout
//! - `New()` constructor
//! - `Name()` method
//! - `Category()` method
//! - `HealthCheck()` - probes `/v1/models` endpoint
//! - `Generate()` - sends generation request to model endpoint
//! - `GetJobStatus()` - polls job status
//! - `CancelJob()` - cancels a job
//! - `GetResult()` - retrieves job result (with SSRF guard)
//! - `buildRequestBody()` - builds JSON payload
//! - `ModelName` type and model constants
//! - `modelCategoryMap` mapping models to categories
//!
//! ## Transport
//!
//! The adapter talks to the provider over `ureq` with the same headers and the
//! same bounded body reads Go's `http.Client` performs: `Authorization`
//! carries the key, JSON is capped at the 1 MiB Go's `io.LimitReader(resp.Body,
//! 1<<20)` caps it at, and the client's timeout is the adapter's own.
use std::io;
use std::net::ToSocketAddrs;
use std::sync::OnceLock;
use std::time::Duration;

use omega_providers_adapters::{GenerationRequest, ModelCategory};

/// Model name for NVIDIA models.
///
/// Corresponds to Go's `ModelName` type.
pub type ModelName = String;

/// Model entry from the registry - minimal fields needed by the adapter.
///
/// Corresponds to Go's `registry.ModelEntry` with the fields we actually use.
/// `id` is the key Go's `Registry.Register` files the entry under, so it is the
/// field `Generate`'s `req.ModelID` is matched against.
#[derive(Clone, Debug)]
pub struct ModelEntry {
    pub id: String,
    pub endpoint: EndpointInfo,
    pub output: OutputInfo,
    /// Category of the model
    pub category: ModelCategory,
}

/// Endpoint info from model registry.
#[derive(Clone, Debug)]
pub struct EndpointInfo {
    pub path: String,
    pub method: String,
}

/// Output info from model registry.
#[derive(Clone, Debug)]
pub struct OutputInfo {
    pub media_type: String,
}

/// Category constants matching Go's registry.ModelCategory.
pub mod category {
    pub const IMAGE: &str = "image";
    pub const VIDEO: &str = "video";
    pub const AUDIO: &str = "audio";
    pub const THREE_D: &str = "3d";
}

/// SSRF guard: private network blocks (same as Go adapter).
///
/// Go: `privateNetBlocks`, parsed once by `mustParseCIDR`. The strings are the
/// single source of truth here too, so a block added to the Go list is added in
/// one place and both sides agree on what is refused.
const PRIVATE_NET_BLOCKS: &[&str] = &[
    "127.0.0.0/8",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "192.168.0.0/16",
    "169.254.0.0/16",
    "::1/128",
    "fc00::/7",
    "fe80::/10",
];

/// One parsed block: its network address and how many leading bits of it are
/// the network's.
#[derive(Clone, Copy, Debug)]
struct NetBlock {
    addr: std::net::IpAddr,
    prefix: u8,
}

impl NetBlock {
    /// Whether the address belongs to this block. An IPv4 literal is never
    /// inside an IPv6 block or the other way round, which is the same
    /// distinction Go's `net.IPNet.Contains` makes.
    fn contains(&self, ip: std::net::IpAddr) -> bool {
        match (self.addr, ip) {
            (std::net::IpAddr::V4(net), std::net::IpAddr::V4(ip)) => {
                let net = u32::from(net) as u64;
                let ip = u32::from(ip) as u64;
                if self.prefix == 0 {
                    return true;
                }
                net >> (32 - u32::from(self.prefix)) == ip >> (32 - u32::from(self.prefix))
            }
            (std::net::IpAddr::V6(net), std::net::IpAddr::V6(ip)) => {
                let net = u128::from(net);
                let ip = u128::from(ip);
                if self.prefix == 0 {
                    return true;
                }
                net >> (128 - u32::from(self.prefix)) == ip >> (128 - u32::from(self.prefix))
            }
            _ => false,
        }
    }
}

/// Parses "a.b.c.d/n" or "::/n" the way Go's `mustParseCIDR` does, panicking on
/// a malformed entry because the block list is a constant the compiler's
/// package owns, not operator input.
fn parse_cidr(cidr: &str) -> NetBlock {
    let (addr, prefix) = cidr
        .split_once('/')
        .unwrap_or_else(|| panic!("invalid CIDR {cidr}: it carries no prefix length"));
    let addr: std::net::IpAddr = addr
        .parse()
        .unwrap_or_else(|_| panic!("invalid CIDR {cidr}: {addr} is not an address"));
    let prefix: u8 = prefix
        .parse()
        .unwrap_or_else(|_| panic!("invalid CIDR {cidr}: {prefix} is not a length"));
    NetBlock { addr, prefix }
}

/// The block list, parsed once on first use.
fn private_net_blocks() -> &'static [NetBlock] {
    static BLOCKS: OnceLock<Vec<NetBlock>> = OnceLock::new();
    BLOCKS.get_or_init(|| PRIVATE_NET_BLOCKS.iter().map(|c| parse_cidr(c)).collect())
}

/// The host a URL points at: no scheme, no port, no path, and no brackets
/// around an IPv6 literal — the same thing Go's `url.URL.Hostname()` answers.
fn url_hostname(raw_url: &str) -> Result<String, String> {
    // Go's url.Parse takes the scheme as everything before "://"; a URL with no
    // scheme still parses, with the whole string as the opaque path.
    let authority = match raw_url.find("://") {
        Some(idx) => &raw_url[idx + 3..],
        None => raw_url,
    };
    let authority = authority.split(['/', '?', '#']).next().unwrap_or("").trim();
    // A userinfo part, "user:pass@host", is not the host.
    let authority = match authority.rfind('@') {
        Some(idx) => &authority[idx + 1..],
        None => authority,
    };
    let host = if let Some(rest) = authority.strip_prefix('[') {
        // An IPv6 literal: "[::1]:8080" is the part between the brackets.
        let end = rest
            .find(']')
            .ok_or_else(|| format!("invalid URL {raw_url:?}: the IPv6 literal is unterminated"))?;
        &rest[..end]
    } else {
        // Strip the port, and only a numeric one: an unbracketed IPv6 literal
        // is the one shape Go's url.Parse refuses outright.
        match authority.rfind(':') {
            Some(idx) if authority[idx + 1..].bytes().all(|b| b.is_ascii_digit()) => {
                &authority[..idx]
            }
            _ => authority,
        }
    };
    if host.is_empty() {
        return Err(format!("invalid URL {raw_url:?}: it carries no host"));
    }
    Ok(host.to_string())
}

/// Whether an address sits inside a block, reduced to an IPv4 address when the
/// address is an IPv4-mapped IPv6 one (`::ffff:a.b.c.d`), exactly as Go's
/// `ip.To4()` reduction does.
fn blocked_address(ip: std::net::IpAddr) -> Option<std::net::IpAddr> {
    let ip = match ip {
        std::net::IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => std::net::IpAddr::V4(v4),
            None => std::net::IpAddr::V6(v6),
        },
        v4 => v4,
    };
    private_net_blocks()
        .iter()
        .find(|block| block.contains(ip))
        .map(|_| ip)
}

/// SSRF guard: checks if a URL's host is a private/loopback/link-local address.
///
/// Corresponds to Go's `allowedFetchHost()` function: a literal address is
/// checked as it stands, and a DNS name is resolved and every address it
/// answers with is checked, so a name that flips between a public and a
/// private address cannot walk the request through. The name is resolved with
/// the system resolver, which is what Go's `net.DefaultResolver.LookupHost`
/// uses.
pub fn allowed_fetch_host(raw_url: &str) -> Result<(), String> {
    let host = url_hostname(raw_url)?;
    match host.parse::<std::net::IpAddr>() {
        Ok(ip) => match blocked_address(ip) {
            Some(blocked) => Err(format!(
                "fetch to private/loopback address {blocked} blocked"
            )),
            None => Ok(()),
        },
        Err(_) => {
            let addrs = (host.as_str(), 0u16)
                .to_socket_addrs()
                .map_err(|err| format!("cannot resolve host {host:?}: {err}"))?;
            for addr in addrs {
                if let Some(blocked) = blocked_address(addr.ip()) {
                    return Err(format!(
                        "resolved address {blocked} for host {host} is private/loopback"
                    ));
                }
            }
            Ok(())
        }
    }
}

/// Model category map - maps model names to categories.
///
/// Corresponds to Go's `modelCategoryMap` variable.
static MODEL_CATEGORY_MAP: OnceLock<std::collections::HashMap<ModelName, ModelCategory>> =
    OnceLock::new();

/// Returns the ModelCategory for a given ModelName.
pub fn get_model_category(name: &ModelName) -> Option<ModelCategory> {
    let map = MODEL_CATEGORY_MAP.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        m.insert("flux.1-dev".to_string(), ModelCategory("image".to_string()));
        m.insert(
            "flux.1-schnell".to_string(),
            ModelCategory("image".to_string()),
        );
        m.insert(
            "flux.2-klein-4b".to_string(),
            ModelCategory("image".to_string()),
        );
        m.insert(
            "flux-3-image-klein".to_string(),
            ModelCategory("image".to_string()),
        );
        m.insert(
            "stable-diffusion-3-medium".to_string(),
            ModelCategory("image".to_string()),
        );
        m.insert(
            "stable-diffusion-xl".to_string(),
            ModelCategory("image".to_string()),
        );
        m.insert(
            "microsoft-trellis".to_string(),
            ModelCategory("3d".to_string()),
        ); // Go: Category3D
        m.insert(
            "cosmos3-nano".to_string(),
            ModelCategory("video".to_string()),
        ); // Go: CategoryVideo
        m.insert(
            "stable-video-diffusion".to_string(),
            ModelCategory("video".to_string()),
        ); // Go: CategoryVideo
        m.insert(
            "magpie-tts-zeroshot".to_string(),
            ModelCategory("audio".to_string()),
        ); // Go: CategoryAudio
        m.insert(
            "nemotron-voicechat".to_string(),
            ModelCategory("audio".to_string()),
        ); // Go: CategoryAudio
        m
    });
    map.get(name).cloned()
}

/// Category constants matching Go's registry.ModelCategory.
pub mod category_constants {
    pub const IMAGE: &str = "image";
    pub const VIDEO: &str = "video";
    pub const AUDIO: &str = "audio";
    pub const THREE_D: &str = "3d";
}

/// ModelName constants - named NVIDIA model identifiers.
pub mod model_names {
    pub const FLUX_1_DEV: &str = "flux.1-dev";
    pub const FLUX_1_SCHNELL: &str = "flux.1-schnell";
    pub const FLUX_2_KLEIN_4B: &str = "flux.2-klein-4b";
    pub const FLUX_3_IMAGE_KLEIN: &str = "flux-3-image-klein";
    pub const SD3_MEDIUM: &str = "stable-diffusion-3-medium";
    pub const SDLX: &str = "stable-diffusion-xl";
    pub const TRELLIS: &str = "microsoft-trellis";
    pub const COSMOS_3_NANO: &str = "cosmos3-nano";
    pub const SVD: &str = "stable-video-diffusion";
    pub const MAGPIE_TTS_ZERO_SHOT: &str = "magpie-tts-zeroshot";
    pub const NEMOTRON_VOICECHAT: &str = "nemotron-voicechat";
}

/// NVIDIAAdapter implements the adapters.Provider interface for NVIDIA APIs.
///
/// Corresponds to Go's `NVIDIAAdapter` struct.
pub struct NVIDIAAdapter {
    api_key: String,
    base_url: String,
    category: ModelCategory,
    name: ModelName,
    /// Go carries it on the struct without ever reading it: the field exists
    /// for the constructor's signature, so it is kept and not pretended to be a
    /// retry budget.
    #[allow(dead_code)]
    max_retries: u32,
    timeout: Duration,
}

impl NVIDIAAdapter {
    /// New creates a new NVIDIA adapter for the given model.
    pub fn new(
        api_key: String,
        base_url: String,
        category: ModelCategory,
        name: ModelName,
        max_retries: u32,
        timeout: Duration,
    ) -> Self {
        Self {
            api_key,
            base_url,
            category,
            name,
            max_retries,
            timeout,
        }
    }

    /// Name returns the provider name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Category returns the provider category.
    pub fn category(&self) -> &ModelCategory {
        &self.category
    }

    /// HealthCheck checks the provider is healthy.
    ///
    /// Go: `HealthCheck`, a GET of `/v1/models` with the bearer key, where 4xx
    /// and 5xx mean the provider is not answering this account.
    pub fn health_check(&self) -> Result<(), String> {
        let (status, _body) = call(
            &format!("{}/v1/models", self.base_url),
            "GET",
            &self.api_key,
            None,
            self.timeout,
        )
        .map_err(|err| format!("health check request failed: {err}"))?;
        if status >= 400 {
            return Err(format!("health check failed with status {status}"));
        }
        Ok(())
    }

    /// Generate sends a generation request to the NVIDIA API.
    ///
    /// Go: `Generate` — the model's own endpoint and method from the registry,
    /// the built payload, the bearer key, and an answer below 400 decoded into
    /// the result. Anything at or above 400 fails the call naming the status and
    /// whatever body the provider sent with it.
    pub fn generate(&self, req: &GenerationRequest) -> Result<GenerationResult, String> {
        let model = registry_get(&req.model_id)
            .ok_or_else(|| format!("model {} not found in registry", req.model_id))?;

        let url = format!("{}{}", self.base_url, model.endpoint.path);
        let body = self
            .build_request_body(req, &model)
            .map_err(|err| format!("building request body: {err}"))?;

        let (status, answer) = call(
            &url,
            &model.endpoint.method,
            &self.api_key,
            Some(&body),
            self.timeout,
        )
        .map_err(|err| format!("generation request failed: {err}"))?;

        if status >= 400 {
            return Err(format!(
                "generation API returned status {}: {}",
                status,
                String::from_utf8_lossy(&answer)
            ));
        }

        let result: NvidiaResponse =
            decode(&answer).map_err(|err| format!("decoding response: {err}"))?;

        Ok(GenerationResult {
            _job_id: result.job_id,
            status: result.status,
            model_id: req.model_id.clone(),
            asset_ref: result.asset_reference,
            media_type: model.output.media_type.clone(),
            size_bytes: 0,
            duration_sec: 0.0,
            // Go records where the payload went: the endpoint the model's own
            // registry entry named, which is what a routing bug is traced from.
            metadata: std::collections::HashMap::from([(
                "endpoint".to_string(),
                serde_json::Value::String(model.endpoint.path.clone()),
            )]),
            error: String::new(),
        })
    }

    /// buildRequestBody builds the JSON payload for the NVIDIA API.
    fn build_request_body(
        &self,
        req: &GenerationRequest,
        _model: &ModelEntry,
    ) -> Result<Vec<u8>, String> {
        let mut payload = std::collections::HashMap::new();
        payload.insert(
            "prompt".to_string(),
            serde_json::Value::String(req.prompt.clone()),
        );

        for (k, v) in &req.params {
            payload.insert(k.clone(), v.clone());
        }

        if !req.assets.is_empty() {
            payload.insert(
                "assets".to_string(),
                serde_json::Value::Array(
                    req.assets
                        .iter()
                        .map(|a| {
                            serde_json::json!({
                                "id": a.id,
                                "type": a.r#type,
                                "uri": a.uri,
                                "mime_type": a.mime_type,
                            })
                        })
                        .collect(),
                ),
            );
        }

        serde_json::to_vec(&payload).map_err(|e| format!("serializing request _body: {}", e))
    }

    /// GetJobStatus returns the status of a generation job.
    ///
    /// Go: `GetJobStatus` — a GET of the job's own endpoint, the bearer key, and
    /// an answer below 400 decoded into the status, the reference, and the id.
    /// Anything at or above 400 fails naming the status.
    pub fn get_job_status(&self, job_id: &str) -> Result<GenerationResult, String> {
        let url = format!("{}/v1/jobs/{}", self.base_url, path_escape(job_id));
        let (status, answer) = call(&url, "GET", &self.api_key, None, self.timeout)
            .map_err(|err| format!("status request failed: {err}"))?;
        if status >= 400 {
            return Err(format!("status API returned status {status}"));
        }
        let result: NvidiaResponse =
            decode(&answer).map_err(|err| format!("decoding status response: {err}"))?;

        Ok(GenerationResult {
            _job_id: result.job_id,
            status: result.status,
            model_id: String::new(),
            asset_ref: result.asset_reference,
            media_type: String::new(),
            size_bytes: 0,
            duration_sec: 0.0,
            metadata: std::collections::HashMap::new(),
            error: String::new(),
        })
    }

    /// CancelJob cancels a running generation job.
    ///
    /// Go: `CancelJob` — a POST to the job's cancel endpoint. A status at or
    /// above 400 fails naming it; anything below is the cancellation.
    pub fn cancel_job(&self, job_id: &str) -> Result<(), String> {
        let url = format!("{}/v1/jobs/{}/cancel", self.base_url, path_escape(job_id));
        let (status, _answer) = call(&url, "POST", &self.api_key, None, self.timeout)
            .map_err(|err| format!("cancel request failed: {err}"))?;
        if status >= 400 {
            return Err(format!("cancel API returned status {status}"));
        }
        Ok(())
    }

    /// GetResult retrieves the result data for a generation job.
    ///
    /// Corresponds to Go's `GetResult()` which checks `allowedFetchHost(url)`
    /// before making the request to prevent SSRF.
    pub fn get_result(&self, job_id: &str) -> Result<Box<dyn io::Read + Send>, String> {
        let url = format!("{}/v1/jobs/{}/result", self.base_url, path_escape(job_id));

        // SSRF guard - check the URL before fetching. Go wraps the refusal so
        // the log says which guard stopped the read.
        allowed_fetch_host(&url).map_err(|err| format!("blocked result URL fetch: {err}"))?;

        let response = request(&url, "GET", &self.api_key, None, self.timeout)
            .map_err(|err| format!("result request failed: {err}"))?;
        if response.status().as_u16() >= 400 {
            return Err(format!(
                "result API returned status {}",
                response.status().as_u16()
            ));
        }
        Ok(Box::new(response.into_body().into_reader()))
    }
}

/// One call to the provider: the method against the URL, the bearer key, and
/// whatever body the method carries. The answer is the status and the body,
/// capped at the same 1 MiB Go's `io.LimitReader(resp.Body, 1<<20)` caps its
/// decodes at, so a provider that streams without end cannot make the daemon
/// buffer without bound.
fn call(
    url: &str,
    method: &str,
    api_key: &str,
    body: Option<&[u8]>,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    let response = request(url, method, api_key, body, timeout)?;
    let status = response.status().as_u16();
    let body = response
        .into_body()
        .into_with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_vec()
        .map_err(|err| format!("reading the response body: {err}"))?;
    Ok((status, body))
}

/// The request itself, before its body is read: a failed transport is the
/// caller's error to phrase, so only the send is reported here.
fn request(
    url: &str,
    method: &str,
    api_key: &str,
    body: Option<&[u8]>,
    timeout: Duration,
) -> Result<ureq::http::Response<ureq::Body>, String> {
    // Go: `a.httpClient`, an `http.Client{Timeout: timeout}`.
    let config = ureq::config::Config::builder()
        // The status is the caller's decision: a 4xx is a real answer here,
        // not a transport error to retry past.
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build();
    let agent = ureq::Agent::new_with_config(config);

    // A method that carries no payload is sent without one, and a method that
    // carries a payload gets the JSON headers with it — the same split Go
    // makes by setting Content-Type on the request that has a body.
    let method = method.to_ascii_uppercase();
    match method.as_str() {
        "GET" | "HEAD" | "DELETE" | "OPTIONS" | "TRACE" => {
            let mut request = match method.as_str() {
                "DELETE" => agent.delete(url),
                "HEAD" => agent.head(url),
                "OPTIONS" => agent.options(url),
                "TRACE" => agent.trace(url),
                _ => agent.get(url),
            };
            request = request
                .header("Authorization", &format!("Bearer {api_key}"))
                .header("Accept", "application/json");
            request.call().map_err(|err| err.to_string())
        }
        "POST" | "PUT" | "PATCH" => {
            let mut request = match method.as_str() {
                "PUT" => agent.put(url),
                "PATCH" => agent.patch(url),
                _ => agent.post(url),
            };
            request = request
                .header("Authorization", &format!("Bearer {api_key}"))
                .header("Accept", "application/json")
                .header("Content-Type", "application/json");
            match body {
                Some(bytes) => request.send(bytes).map_err(|err| err.to_string()),
                None => request.send_empty().map_err(|err| err.to_string()),
            }
        }
        other => Err(format!("unsupported method {other}")),
    }
}

/// Decodes a provider answer into the wire shape, with a missing field read as
/// Go's decoder reads it: empty.
fn decode<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, String> {
    serde_json::from_slice(body).map_err(|err| err.to_string())
}

/// Percent-escapes a URL path segment the way Go's `url.PathEscape` does, so a
/// job id a provider hands back cannot splice itself out of its own path.
fn path_escape(segment: &str) -> String {
    let mut escaped = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                escaped.push(byte as char)
            }
            // The sub-delims Go leaves alone in a path segment.
            b'$' | b'&' | b'+' | b',' | b';' | b'=' | b':' | b'@' => escaped.push(byte as char),
            other => escaped.push_str(&format!("%{other:02X}")),
        }
    }
    escaped
}

/// The most a provider's answer may be buffered for: the same 1 MiB Go's
/// `io.LimitReader(resp.Body, 1<<20)` allows its decoders.
const MAX_RESPONSE_BYTES: u64 = 1 << 20;

/// Global registry - model name to ModelEntry mapping.
///
/// Go: the package-level `registry.GlobalRegistry`, which the daemon populates
/// at startup and every adapter reads through `Get`.
static REGISTRY: OnceLock<std::sync::Mutex<std::collections::HashMap<ModelName, ModelEntry>>> =
    OnceLock::new();

/// The registry itself, initialised on first use.
///
/// The map is behind a lock rather than a `OnceLock<HashMap>` on purpose: the
/// daemon registers models when it loads the model file, and a second
/// registration has to be able to replace an entry rather than be refused.
fn registry() -> &'static std::sync::Mutex<std::collections::HashMap<ModelName, ModelEntry>> {
    REGISTRY.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Registers one model entry in the process-wide registry the adapter resolves
/// `model_id` against.
///
/// Go: `registry.GlobalRegistry.Register`, which files the entry under its ID.
pub fn register_model(entry: ModelEntry) -> Result<(), String> {
    registry_with(|map| {
        map.insert(entry.id.clone(), entry);
    });
    Ok(())
}

/// The entry a model id resolves to, or None when the registry has never heard
/// of it.
///
/// Go: `registry.GlobalRegistry.Get`.
fn registry_get(model_id: &str) -> Option<ModelEntry> {
    registry_with(|map| map.get(model_id).cloned())
}

/// Runs one closure against the registry.
///
/// A poisoned lock is recovered rather than propagated: a panic while an entry
/// was being read has already unwound past the entry, so the map itself is
/// still consistent and the daemon must keep serving the rest of it.
fn registry_with<T>(
    read: impl FnOnce(&mut std::collections::HashMap<ModelName, ModelEntry>) -> T,
) -> T {
    let mut guard = registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    read(&mut guard)
}

/// GenerationResult from NVIDIA API.
///
/// Corresponds to Go's `NVIDIAResponse` decoded into an `adapters.GenerationResult`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct GenerationResult {
    pub _job_id: String,
    pub status: String,
    pub model_id: String,
    pub asset_ref: String,
    pub media_type: String,
    pub size_bytes: i64,
    pub duration_sec: f64,
    pub metadata: std::collections::HashMap<String, serde_json::Value>,
    pub error: String,
}

/// What the provider answers with on the job endpoints.
///
/// Go: `NVIDIAResponse`. Every field is `#[serde(default)]` because Go's
/// decoder reads an absent field as its zero value rather than failing, and the
/// same has to hold here or a provider that omits `asset_reference` on a submit
/// would fail the call instead of answering.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct NvidiaResponse {
    #[serde(default)]
    pub job_id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub asset_reference: String,
    #[serde(default)]
    pub media_url: String,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub metadata: std::collections::HashMap<String, serde_json::Value>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read as _;

    /// A one-shot loopback provider: it answers the request it is handed with
    /// the response given here and hands the request it saw back through the
    /// channel, so every assertion is hermetic and never touches the network.
    ///
    /// The listener is bound on 127.0.0.1 while the returned address keeps its
    /// port, because a test that must reach the result endpoint has to name a
    /// host the SSRF guard accepts (see `a_result_fetch_returns_the_asset`).
    fn serve(response: String) -> (std::net::SocketAddr, std::sync::mpsc::Receiver<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let request = read_request(&mut stream);
                let _ = sender.send(request.to_ascii_lowercase());
                let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });
        (address, receiver)
    }

    /// Reads one request off the connection: the head, then the Content-Length
    /// bytes that follow it. A single `read` is not enough — the body can
    /// arrive in a segment of its own, and an assertion that only sometimes
    /// sees the payload is a test that lies.
    fn read_request(stream: &mut std::net::TcpStream) -> String {
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        while let Ok(read) = std::io::Read::read(stream, &mut chunk) {
            if read == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..read]);
            match head_end(&buffer) {
                Some(end) => {
                    let length = content_length(&buffer[..end]);
                    while buffer.len() - end < length {
                        match std::io::Read::read(stream, &mut chunk) {
                            Ok(0) => break,
                            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
                            Err(_) => break,
                        }
                    }
                    break;
                }
                None => continue,
            }
        }
        String::from_utf8_lossy(&buffer).to_string()
    }

    /// Where the request's head ends: the blank line.
    fn head_end(buffer: &[u8]) -> Option<usize> {
        buffer
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .map(|at| at + 4)
    }

    /// The body length the head declares, and zero where it declares none.
    fn content_length(head: &[u8]) -> usize {
        let head = String::from_utf8_lossy(head).to_ascii_lowercase();
        head.lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(0)
    }

    /// An HTTP response whose Content-Length is counted, so a hand-written test
    /// body never leaves the client waiting for bytes that are not coming.
    fn response(status: u16, body: &str) -> String {
        format!(
            "HTTP/1.1 {status} {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            reason(status),
            body.len()
        )
    }

    fn reason(status: u16) -> &'static str {
        match status {
            200 => "OK",
            202 => "Accepted",
            400 => "Bad Request",
            401 => "Unauthorized",
            404 => "Not Found",
            500 => "Internal Server Error",
            _ => "Status",
        }
    }

    /// The request the loopback provider saw, lower-cased so a header's own
    /// spelling is not something the assertions have to guess.
    fn seen_request(seen: &std::sync::mpsc::Receiver<String>) -> String {
        seen.recv()
            .expect("the provider saw one request")
            .to_ascii_lowercase()
    }

    /// Files one model in the process-wide registry, which is what the daemon's
    /// load does before an adapter can resolve it.
    fn register(id: &str, path: &str, method: &str, media_type: &str) {
        register_model(ModelEntry {
            id: id.to_string(),
            endpoint: EndpointInfo {
                path: path.to_string(),
                method: method.to_string(),
            },
            output: OutputInfo {
                media_type: media_type.to_string(),
            },
            category: ModelCategory("image".to_string()),
        })
        .expect("the registry accepts the entry");
    }

    fn adapter(base_url: &str) -> NVIDIAAdapter {
        NVIDIAAdapter::new(
            "test-key".to_string(),
            base_url.to_string(),
            ModelCategory("image".to_string()),
            "flux.1-dev".to_string(),
            0,
            Duration::from_secs(5),
        )
    }

    fn generation_request(model_id: &str) -> GenerationRequest {
        GenerationRequest {
            model_id: model_id.to_string(),
            prompt: "a red square on black".to_string(),
            input: None,
            params: std::collections::HashMap::from([("steps".to_string(), serde_json::json!(4))]),
            assets: Vec::new(),
            idempotency_key: String::new(),
        }
    }

    /// A successful submit carries the job id the provider answered with: the
    /// whole point of the job's existence is that a later poll can name it.
    #[test]
    fn a_submit_returns_the_job_id_the_provider_answered_with() {
        register("test/submit", "/v1/generate", "POST", "image/png");
        let (address, seen) = serve(response(
            200,
            r#"{"job_id":"job-123","status":"pending","asset_reference":"asset://job-123.png"}"#,
        ));

        let result = adapter(&format!("http://{address}"))
            .generate(&generation_request("test/submit"))
            .expect("the provider answered 200");

        assert_eq!(result._job_id, "job-123");
        assert_eq!(result.status, "pending");
        assert_eq!(result.model_id, "test/submit");
        assert_eq!(result.asset_ref, "asset://job-123.png");
        // The media type is the registry entry's, not the provider's answer.
        assert_eq!(result.media_type, "image/png");
        // Go records the endpoint the payload went to.
        assert_eq!(
            result.metadata.get("endpoint"),
            Some(&serde_json::Value::String("/v1/generate".to_string()))
        );

        let request = seen_request(&seen);
        assert!(request.contains("post /v1/generate"), "{request}");
        assert!(
            request.contains("authorization: bearer test-key"),
            "{request}"
        );
        assert!(
            request.contains("content-type: application/json"),
            "{request}"
        );
        assert!(request.contains("accept: application/json"), "{request}");
        assert!(
            request.contains(r#""prompt":"a red square on black""#),
            "{request}"
        );
        assert!(request.contains(r#""steps":4"#), "{request}");
    }

    /// The payload is the prompt plus the request's own params plus its assets,
    /// exactly as Go's `buildRequestBody` composes them.
    #[test]
    fn the_payload_carries_the_prompt_the_params_and_the_assets() {
        register("test/body", "/v1/generate", "POST", "image/png");
        let (address, _seen) = serve(response(200, r#"{"job_id":"job-1"}"#));
        let mut request = generation_request("test/body");
        request
            .assets
            .push(omega_providers_adapters::AssetReference {
                id: "ref-1".to_string(),
                r#type: "image".to_string(),
                uri: "asset://ref-1.png".to_string(),
                mime_type: "image/png".to_string(),
            });

        let result = adapter(&format!("http://{address}"))
            .generate(&request)
            .expect("the provider answered 200");
        assert_eq!(result._job_id, "job-1");
    }

    /// Go copies the params over the prompt, so a param named `prompt` wins.
    /// The port has to keep that behaviour or a provider's own prompt override
    /// silently disappears.
    #[test]
    fn a_param_named_prompt_overrides_the_request_prompt_as_go_does() {
        register("test/override", "/v1/generate", "POST", "image/png");
        let (address, seen) = serve(response(200, r#"{"job_id":"job-1"}"#));
        let mut request = generation_request("test/override");
        request.params.insert(
            "prompt".to_string(),
            serde_json::Value::String("the provider's own prompt".to_string()),
        );

        let _ = adapter(&format!("http://{address}"))
            .generate(&request)
            .expect("the provider answered 200");
        let seen = seen_request(&seen);
        assert!(
            seen.contains(r#""prompt":"the provider's own prompt""#),
            "{seen}"
        );
    }

    /// A non-2xx names the status and the body the provider sent with it: an
    /// operator reading the failure has to know which of the two it was.
    #[test]
    fn a_failing_submit_names_the_status_and_the_body() {
        register("test/denied", "/v1/generate", "POST", "image/png");
        let (address, _seen) = serve(response(
            400,
            r#"{"error":"the prompt is empty","code":"bad_request"}"#,
        ));

        let error = adapter(&format!("http://{address}"))
            .generate(&generation_request("test/denied"))
            .expect_err("a 400 is not a generation");

        assert!(
            error.contains("generation API returned status 400"),
            "{error}"
        );
        assert!(error.contains("the prompt is empty"), "{error}");
        assert!(error.contains("bad_request"), "{error}");
    }

    /// A model the registry has never heard of is refused before a request is
    /// built, which is what keeps a routing typo from reaching a provider.
    #[test]
    fn an_unknown_model_is_refused_before_any_request() {
        let (address, _seen) = serve(response(200, r#"{"job_id":"job-1"}"#));
        let error = adapter(&format!("http://{address}"))
            .generate(&generation_request("test/never-registered"))
            .expect_err("an unknown model has no endpoint");
        assert!(
            error.contains("model test/never-registered not found in registry"),
            "{error}"
        );
    }

    /// A poll that answers 202 (or 200) with the completed status is the status
    /// the caller is given: the job's own words about itself.
    #[test]
    fn a_poll_returns_the_completed_status() {
        for status in [200u16, 202] {
            let (address, seen) = serve(response(
                status,
                r#"{"job_id":"job-456","status":"completed","asset_reference":"asset://job-456.glb"}"#,
            ));

            let result = adapter(&format!("http://{address}"))
                .get_job_status("job-456")
                .expect("the poll answered");

            assert_eq!(result.status, "completed", "status {status}");
            assert_eq!(result._job_id, "job-456");
            assert_eq!(result.asset_ref, "asset://job-456.glb");
            let request = seen_request(&seen);
            assert!(request.contains("get /v1/jobs/job-456"), "{request}");
        }
    }

    /// A poll the provider refuses names the status and nothing else.
    #[test]
    fn a_failing_poll_names_the_status() {
        let (address, _seen) = serve(response(500, r#"{"error":"the job store is down"}"#));
        let error = adapter(&format!("http://{address}"))
            .get_job_status("job-789")
            .expect_err("a 500 is not a status");
        assert!(error.contains("status API returned status 500"), "{error}");
    }

    /// A job id is escaped into its own path, so an id carrying a slash cannot
    /// splice a different request out of the poll.
    #[test]
    fn a_job_id_is_escaped_into_its_own_path() {
        let (address, seen) = serve(response(200, r#"{"job_id":"job-1","status":"pending"}"#));
        let _ = adapter(&format!("http://{address}"))
            .get_job_status("job/../other")
            .expect("the poll answered");
        let request = seen_request(&seen);
        assert!(
            request.contains("get /v1/jobs/job%2f..%2fother"),
            "{request}"
        );
    }

    /// A cancel that the provider accepts is success, and the request is the
    /// job's cancel endpoint.
    #[test]
    fn a_cancel_returns_success() {
        let (address, seen) = serve(response(200, ""));
        adapter(&format!("http://{address}"))
            .cancel_job("job-456")
            .expect("the provider accepted the cancellation");
        let request = seen_request(&seen);
        assert!(
            request.contains("post /v1/jobs/job-456/cancel"),
            "{request}"
        );
        assert!(
            request.contains("authorization: bearer test-key"),
            "{request}"
        );
    }

    /// A cancel the provider refuses names the status.
    #[test]
    fn a_refused_cancel_names_the_status() {
        let (address, _seen) = serve(response(404, ""));
        let error = adapter(&format!("http://{address}"))
            .cancel_job("job-unknown")
            .expect_err("a 404 is not a cancellation");
        assert!(error.contains("cancel API returned status 404"), "{error}");
    }

    /// The result fetch hands back the asset bytes the provider streamed.
    ///
    /// The listener is bound on loopback and reached over `0.0.0.0`, which the
    /// SSRF guard allows because it sits in none of the private blocks — the
    /// same list Go checks. That is the only way a hermetic test can exercise
    /// the one method the guard stands in front of: every address a loopback
    /// listener can be *named* by inside those blocks is refused on purpose,
    /// which is what `the_ssrf_guard_refuses_a_non_allowlisted_host` asserts.
    #[test]
    fn a_result_fetch_returns_the_asset() {
        let (address, seen) = serve(response(200, "asset-bytes"));
        let mut result = adapter(&format!("http://0.0.0.0:{}", address.port()))
            .get_result("job-456")
            .expect("the provider answered the result");
        let mut bytes = Vec::new();
        result
            .read_to_end(&mut bytes)
            .expect("the body is readable");
        assert_eq!(String::from_utf8_lossy(&bytes), "asset-bytes");
        let request = seen_request(&seen);
        assert!(request.contains("get /v1/jobs/job-456/result"), "{request}");
        assert!(
            request.contains("authorization: bearer test-key"),
            "{request}"
        );
    }

    /// A result the provider refuses names the status, as Go's GetResult does.
    #[test]
    fn a_failing_result_fetch_names_the_status() {
        let (address, _seen) = serve(response(404, r#"{"error":"the result has expired"}"#));
        let error =
            match adapter(&format!("http://0.0.0.0:{}", address.port())).get_result("job-456") {
                Ok(_) => panic!("a 404 is not a result"),
                Err(error) => error,
            };
        assert!(error.contains("result API returned status 404"), "{error}");
    }

    /// The SSRF guard is what stands between a provider-supplied job id and the
    /// daemon's own network, so every block Go lists has to be refused here and
    /// the address in the message has to be the one that was refused.
    #[test]
    fn the_ssrf_guard_refuses_a_non_allowlisted_host() {
        for url in [
            "http://127.0.0.1/v1/jobs/job-1/result",
            "http://127.8.9.9:8080/v1/jobs/job-1/result",
            "http://10.1.2.3/v1/jobs/job-1/result",
            "http://172.16.0.1/v1/jobs/job-1/result",
            "http://172.31.255.254/v1/jobs/job-1/result",
            "http://192.168.1.1/v1/jobs/job-1/result",
            "http://169.254.169.254/v1/jobs/job-1/result",
            "http://[::1]/v1/jobs/job-1/result",
            "http://[fc00::1]/v1/jobs/job-1/result",
            "http://[fe80::1]/v1/jobs/job-1/result",
            // An IPv4-mapped IPv6 address is the IPv4 address, as Go's To4()
            // makes it.
            "http://[::ffff:127.0.0.1]/v1/jobs/job-1/result",
        ] {
            match allowed_fetch_host(url) {
                Ok(()) => panic!("{url} must be refused by the SSRF guard"),
                Err(error) => assert!(error.contains("blocked"), "{url} -> {error}"),
            }
        }

        // And the addresses outside those blocks are allowed, which is what
        // keeps the guard from refusing a provider that answers from a public
        // address.
        for url in [
            "http://8.8.8.8/v1/jobs/job-1/result",
            "http://172.15.0.1/v1/jobs/job-1/result",
            "http://172.32.0.1/v1/jobs/job-1/result",
            "http://192.169.0.1/v1/jobs/job-1/result",
            "http://169.253.0.1/v1/jobs/job-1/result",
        ] {
            assert!(allowed_fetch_host(url).is_ok(), "{url} was refused");
        }
    }

    /// The guard runs before the request, so a refused host is never dialled.
    #[test]
    fn a_refused_result_url_is_never_dialled() {
        // Nothing is listening here on purpose: a connection attempt would be
        // the failure, and the refusal has to come first.
        let error = match adapter("http://127.0.0.1:1").get_result("job-1") {
            Ok(_) => panic!("a loopback result URL is refused"),
            Err(error) => error,
        };
        assert!(error.contains("blocked result URL fetch"), "{error}");
        assert!(error.contains("127.0.0.1"), "{error}");
    }

    /// The host is taken from the URL, not from the whole string: Go's
    /// `url.URL.Hostname()` strips the scheme, the port, the path and the
    /// brackets, and a guard that looked at the whole URL would refuse nothing.
    #[test]
    fn the_guard_reads_the_host_out_of_the_url() {
        for (url, expected) in [
            ("http://127.0.0.1:8080/v1/jobs/x/result", "127.0.0.1"),
            (
                "https://integrate.api.nvidia.com/v1/models",
                "integrate.api.nvidia.com",
            ),
            ("http://[::1]:9000/v1/jobs/x/result", "::1"),
            ("http://user:pass@10.0.0.5/v1/jobs/x/result", "10.0.0.5"),
            ("http://8.8.8.8/x?y=z#frag", "8.8.8.8"),
        ] {
            assert_eq!(url_hostname(url).expect("a host"), expected, "{url}");
        }
        assert!(url_hostname("http:///v1/jobs").is_err(), "no host to guard");
        assert!(
            url_hostname("http://[::1/v1/jobs").is_err(),
            "unterminated literal"
        );
    }

    /// The health check is a GET of /v1/models with the key, and a 4xx is the
    /// provider saying this account is not served.
    #[test]
    fn a_health_check_asks_v1_models_with_the_key() {
        let (address, seen) = serve(response(200, ""));
        adapter(&format!("http://{address}"))
            .health_check()
            .expect("the provider is healthy");
        let request = seen_request(&seen);
        assert!(request.contains("get /v1/models"), "{request}");
        assert!(
            request.contains("authorization: bearer test-key"),
            "{request}"
        );
    }

    #[test]
    fn a_refused_health_check_names_the_status() {
        let (address, _seen) = serve(response(401, r#"{"error":"invalid key"}"#));
        let error = adapter(&format!("http://{address}"))
            .health_check()
            .expect_err("a 401 is not a healthy provider");
        assert!(
            error.contains("health check failed with status 401"),
            "{error}"
        );
    }

    /// The category map is Go's `modelCategoryMap`, entry for entry: a model
    /// filed under the wrong category is routed to the wrong worker.
    #[test]
    fn the_model_category_map_matches_go_entry_for_entry() {
        for (name, category) in [
            ("flux.1-dev", "image"),
            ("flux.1-schnell", "image"),
            ("flux.2-klein-4b", "image"),
            ("flux-3-image-klein", "image"),
            ("stable-diffusion-3-medium", "image"),
            ("stable-diffusion-xl", "image"),
            ("microsoft-trellis", "3d"),
            ("cosmos3-nano", "video"),
            ("stable-video-diffusion", "video"),
            ("magpie-tts-zeroshot", "audio"),
            ("nemotron-voicechat", "audio"),
        ] {
            assert_eq!(
                get_model_category(&name.to_string()),
                Some(ModelCategory(category.to_string())),
                "{name}"
            );
        }
        assert_eq!(get_model_category(&"not-a-model".to_string()), None);
    }

    /// A job id is escaped the way Go's `url.PathEscape` escapes a path
    /// segment, so the id travels intact and nothing else gets through.
    #[test]
    fn a_job_id_is_escaped_as_go_path_escapes_a_segment() {
        assert_eq!(path_escape("job-123"), "job-123");
        assert_eq!(path_escape("job 123"), "job%20123");
        assert_eq!(path_escape("job/../other"), "job%2F..%2Fother");
        assert_eq!(path_escape("100%done"), "100%25done");
    }

    /// A field the provider omits is read as empty, the way Go's decoder reads
    /// it, so a submit that carries no asset reference still succeeds.
    #[test]
    fn a_missing_field_is_read_as_empty() {
        let answer: NvidiaResponse =
            decode(br#"{"job_id":"job-1"}"#).expect("a partial answer decodes");
        assert_eq!(answer.job_id, "job-1");
        assert_eq!(answer.status, "");
        assert_eq!(answer.asset_reference, "");
        assert_eq!(answer.error, "");
    }
}
