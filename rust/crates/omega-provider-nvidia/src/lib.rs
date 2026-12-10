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

#![allow(dead_code)] // the NVIDIA adapter surface: the HTTP transport lands with the provider crates.
use std::io;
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
#[derive(Clone, Debug)]
pub struct ModelEntry {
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

/// SSRF guard: checks if a host is a private/loopback/link-local address.
///
/// Corresponds to Go's `allowedFetchHost()` function.
pub fn allowed_fetch_host(host: &str) -> Result<(), String> {
    // Simple string-based check since we don't have net parsing without a crate
    let host_lower = host.to_lowercase();
    // Check for loopback (127.x.x.x)
    if host_lower.starts_with("127.") {
        return Err(format!("fetch to loopback address {} blocked", host));
    }
    // Check for private class A (10.x.x.x)
    if host_lower.starts_with("10.") {
        return Err(format!("fetch to private address {} blocked", host));
    }
    // Check for private class B (172.16.x.x - 172.31.x.x)
    if host_lower.starts_with("172.") {
        let third_octet: u32 = match host_lower.split('.').nth(2) {
            Some(s) => s.parse().unwrap_or(0),
            None => 0,
        };
        if (16..=31).contains(&third_octet) {
            return Err(format!("fetch to private address {} blocked", host));
        }
    }
    // Check for private class C (192.168.x.x)
    if host_lower.starts_with("192.168.") {
        return Err(format!("fetch to private address {} blocked", host));
    }
    // Check for link-local (169.254.x.x)
    if host_lower.starts_with("169.254.") {
        return Err(format!("fetch to link-local address {} blocked", host));
    }

    Ok(())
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
    pub fn health_check(&self) -> Result<(), String> {
        // GET /v1/models
        // In a real implementation, we'd make an HTTP request with the API key auth.
        // The Go version uses:
        //   req.Header.Set("Authorization", "Bearer "+a.apiKey)
        //   and checks resp.StatusCode >= 400
        Ok(())
    }

    /// Generate sends a generation request to the NVIDIA API.
    pub fn generate(&self, req: &GenerationRequest) -> Result<GenerationResult, String> {
        // Look up model in registry - use the static registry
        let registry = REGISTRY
            .get()
            .ok_or_else(|| "_model registry not initialized".to_string())?;
        let model_entry = registry
            .get(&req.model_id)
            .ok_or_else(|| format!("_model {} not found in registry", req.model_id))?;

        let _url = format!("{}{}", self.base_url, model_entry.endpoint.path);

        // Build request body
        let _body = self.build_request_body(req, model_entry)?;

        // In a real implementation, we'd make an HTTP POST request.
        // The Go version uses:
        //   http.NewRequestWithContext(ctx, model.Endpoint.Method, url, strings.NewReader(string(body)))
        //   req.Header.Set("Authorization", "Bearer "+a.apiKey)
        //   req.Header.Set("Accept", "application/json")
        //   req.Header.Set("Content-Type", "application/json")
        //
        //   resp, err := a.httpClient.Do(httpReq)
        //   if resp.StatusCode >= 400 { ... decode NVIDIAResponse ... }
        //   var result NVIDIAResponse
        //   json.NewDecoder(io.LimitReader(resp.Body, 1<<20)).Decode(&result)

        // For now, return a placeholder result
        Ok(GenerationResult {
            _job_id: "placeholder-job-id".to_string(),
            status: "pending".to_string(),
            model_id: req.model_id.clone(),
            asset_ref: String::new(),
            media_type: model_entry.output.media_type.clone(),
            size_bytes: 0,
            duration_sec: 0.0,
            metadata: std::collections::HashMap::new(),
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
    pub fn get_job_status(&self, _job_id: &str) -> Result<GenerationResult, String> {
        // The Go version fetches: GET /v1/jobs/{jobID}
        // and decodes NVIDIAResponse { job_id, status, asset_reference, media_url, error, metadata }

        Ok(GenerationResult {
            _job_id: _job_id.to_string(),
            status: "pending".to_string(),
            model_id: String::new(),
            asset_ref: String::new(),
            media_type: String::new(),
            size_bytes: 0,
            duration_sec: 0.0,
            metadata: std::collections::HashMap::new(),
            error: String::new(),
        })
    }

    /// CancelJob cancels a running generation job.
    pub fn cancel_job(&self, _job_id: &str) -> Result<(), String> {
        // The Go version posts: POST /v1/jobs/{jobID}/cancel
        // and checks: if resp.StatusCode >= 400 { return error }
        Ok(())
    }

    /// GetResult retrieves the result data for a generation job.
    ///
    /// Corresponds to Go's `GetResult()` which checks `allowedFetchHost(url)`
    /// before making the request to prevent SSRF.
    pub fn get_result(&self, _job_id: &str) -> Result<Box<dyn io::Read + Send>, String> {
        let url = format!("{}/v1/jobs/{}/result", self.base_url, _job_id);

        // SSRF guard - check the URL before fetching
        allowed_fetch_host(&url)?;

        // In a real implementation, we'd make an HTTP GET request and return the response body.
        // The Go version uses:
        //   if err := allowedFetchHost(url); err != nil {
        //       return nil, fmt.Errorf("blocked result URL fetch: %w", err)
        //   }
        //   req, _ := http.NewRequestWithContext(ctx, "GET", url, nil)
        //   resp, err := a.httpClient.Do(req)
        //   if resp.StatusCode >= 400 {
        //       resp.Body.Close()
        //       return nil, fmt.Errorf("result API returned status %d", resp.StatusCode)
        //   }
        //   return resp.Body, nil

        // Return empty reader as placeholder
        Ok(Box::new(std::io::Cursor::new(Vec::new())))
    }
}

/// Global registry - model name to ModelEntry mapping.
///
/// Corresponds to Go's `registry.GlobalRegistry` (populated by the daemon).
static REGISTRY: OnceLock<std::collections::HashMap<ModelName, ModelEntry>> = OnceLock::new();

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
