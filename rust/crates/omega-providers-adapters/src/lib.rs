//! Rust port of Go package `omega/internal/providers/adapters`.
//!
//! Port of types, Provider interface, and ProviderFactory from
//! `omega/internal/providers/adapters/interface.go`.
//!
//! ## Go files to port
//! - `internal/providers/adapters/interface.go`
//!
//! ## Types ported
//! - `GenerationRequest` (chat/responses wire shape)
//! - `GenerationResult` (chat/responses wire shape)
//! - `AssetReference` (image/audio/video/3d asset ref)
//! - `Provider` trait with: Name, Category, HealthCheck, Generate, GetJobStatus, CancelJob, GetResult
//! - `ProviderFactory` func type
//! - `Providers` registry map and `RegisterProvider` function

use std::io;

/// Model category from the provider registry.
///
/// Corresponds to Go's `registry.ModelCategory` which is just `type ModelCategory string`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelCategory(pub String);

impl AsRef<str> for ModelCategory {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ModelCategory {
    fn from(s: &str) -> Self {
        ModelCategory(s.to_string())
    }
}

/// Category constants.
pub mod category {
    pub const IMAGE: &str = "image";
    pub const VIDEO: &str = "video";
    pub const AUDIO: &str = "audio";
    pub const THREE_D: &str = "3d";
}

/// Wire-shape for a generation request coming from the chat/responses layer.
///
/// `input` has `#[serde(skip)]` because Go uses `json:"-"` - it's an optional
/// reference input (image, audio, etc.) that is not sent over the wire.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct GenerationRequest {
    pub model_id: String,
    pub prompt: String,
    #[serde(skip)]
    pub input: Option<Box<dyn io::Read + Send>>,
    pub params: std::collections::HashMap<String, serde_json::Value>,
    pub assets: Vec<AssetReference>,
    pub idempotency_key: String,
}

/// Wire-shape for a generation result coming from the provider layer.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct GenerationResult {
    pub job_id: String,
    pub status: String,
    pub model_id: String,
    pub asset_ref: String,
    pub media_type: String,
    pub size_bytes: i64,
    pub duration_sec: f64,
    pub metadata: std::collections::HashMap<String, serde_json::Value>,
    pub error: String,
}

/// Asset reference (image, video, audio, 3d).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AssetReference {
    pub id: String,
    pub r#type: String, // image, video, audio, 3d
    pub uri: String,
    pub mime_type: String,
}

/// Trait representing a provider of model generation capabilities.
///
/// This replaces the Go `adapters.Provider` interface.
pub trait Provider: Send + Sync + 'static {
    /// Provider name (e.g. "nvidia", "openai", "anthropic", "gemini").
    fn name(&self) -> &str;

    /// Provider category (image, video, audio, 3d).
    fn category(&self) -> &ModelCategory;

    /// Health check of the provider.
    fn health_check(&self) -> Result<(), anyhow::Error>;

    /// Generate a completion/generation.
    fn generate(&self, req: &GenerationRequest) -> Result<GenerationResult, anyhow::Error>;

    /// Get job status for asynchronous generation.
    fn get_job_status(&self, job_id: &str) -> Result<GenerationResult, anyhow::Error>;

    /// Cancel a running generation job.
    fn cancel_job(&self, job_id: &str) -> Result<(), anyhow::Error>;

    /// Get result data for a generation job.
    fn get_result(&self, job_id: &str) -> Result<Box<dyn io::Read + Send>, anyhow::Error>;
}

/// Factory function type: takes config, returns (Provider, error).
pub type ProviderFactory = Box<
    dyn FnOnce(
        std::collections::HashMap<String, serde_json::Value>,
    ) -> Result<Box<dyn Provider>, anyhow::Error>,
>;

/// Global registry of registered provider factories, keyed by provider name.
///
/// Replaces the Go `var Providers = make(map[string]ProviderFactory)`.
pub struct Providers {
    inner: std::collections::HashMap<String, ProviderFactory>,
}

impl Providers {
    pub fn new() -> Self {
        Self {
            inner: std::collections::HashMap::new(),
        }
    }

    pub fn register(&mut self, name: &str, factory: ProviderFactory) {
        self.inner.insert(name.to_string(), factory);
    }

    pub fn get(&self, name: &str) -> Option<&ProviderFactory> {
        self.inner.get(name)
    }
}

impl Default for Providers {
    fn default() -> Self {
        Self::new()
    }
}
