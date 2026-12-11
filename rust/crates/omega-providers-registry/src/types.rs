//! The model registry data model.
//!
//! Ported 1:1 from `omega/internal/providers/registry/types.go`.

use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

// --- Json value used by the YAML parser below ---
// Mirrors omega_settings::json::Json (dependency-free, serde-free).
#[allow(dead_code)] // used by the not-yet-ported YAML parser below
#[derive(Clone)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

// --- Open string types as newtypes over &'static str ---

/// Go `ModelCategory` — the modality a model generates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ModelCategory(pub &'static str);

impl ModelCategory {
    pub const IMAGE: ModelCategory = ModelCategory("image");
    pub const VIDEO: ModelCategory = ModelCategory("video");
    pub const AUDIO: ModelCategory = ModelCategory("audio");
    pub const THREED: ModelCategory = ModelCategory("3d");
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl From<&'static str> for ModelCategory {
    fn from(s: &'static str) -> Self {
        ModelCategory(s)
    }
}

/// Go `AccessType` — how a model is reached.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AccessType(pub &'static str);

impl AccessType {
    pub const HOSTED: AccessType = AccessType("hosted");
    pub const HOSTED_PREVIEW: AccessType = AccessType("hosted_preview");
    pub const DOWNLOADABLE: AccessType = AccessType("downloadable");
    pub const PENDING: AccessType = AccessType("pending");
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl From<&'static str> for AccessType {
    fn from(s: &'static str) -> Self {
        AccessType(s)
    }
}

/// Go `Capability` — what a model can do.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Capability(pub &'static str);

impl Capability {
    pub const TEXT_TO_IMAGE: Capability = Capability("text_to_image");
    pub const IMAGE_TO_IMAGE: Capability = Capability("image_to_image");
    pub const TEXT_TO_VIDEO: Capability = Capability("text_to_video");
    pub const IMAGE_TO_VIDEO: Capability = Capability("image_to_video");
    pub const VIDEO_TO_VIDEO: Capability = Capability("video_to_video");
    pub const TEXT_TO_SPEECH: Capability = Capability("text_to_speech");
    pub const SPEECH_TO_SPEECH: Capability = Capability("speech_to_speech");
    pub const TRANSCRIPTION: Capability = Capability("transcription");
    pub const TEXT_TO_3D: Capability = Capability("text_to_3d");
    pub const IMAGE_TO_3D: Capability = Capability("image_to_3d");
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl From<&'static str> for Capability {
    fn from(s: &'static str) -> Self {
        Capability(s)
    }
}

// --- Model data types per omega/internal/providers/registry/types.go ---

/// Go `ModelEntry` — one model in `configs/models.yaml`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelEntry {
    pub id: String,
    pub provider: String,
    pub category: ModelCategory,
    pub capabilities: Vec<Capability>,
    pub access: AccessInfo,
    pub endpoint: EndpointInfo,
    pub limits: ModelLimits,
    pub output: OutputInfo,
    pub production: ProductionInfo,
    pub health_status: HealthInfo,
}

/// Go `AccessInfo`. `last_checked` is Go's `*time.Time` (RFC 3339 in JSON).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessInfo {
    pub r#type: AccessType,
    pub verification: String,
    pub last_checked: Option<String>,
    pub account_status: String,
}

/// Go `EndpointInfo`. Source: `omega/internal/providers/registry/types.go` (`EndpointInfo`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EndpointInfo {
    pub base_url: String,
    pub path: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub auth_type: String,
}

/// Go `ModelLimits`. Source: `omega/internal/providers/registry/types.go` (`ModelLimits`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelLimits {
    pub max_input_tokens: Option<i64>,
    pub max_duration_sec: Option<i64>,
    pub max_resolution: String,
    pub requires_reference_image: bool,
    pub asynchronous: bool,
    pub rate_limit_rpm: Option<i64>,
}

/// Go `OutputInfo`. Source: `omega/internal/providers/registry/types.go` (`OutputInfo`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OutputInfo {
    pub media_type: String,
    pub file_extensions: Vec<String>,
    pub max_file_size_mb: Option<i64>,
}

/// Go `ProductionInfo`. Source: `omega/internal/providers/registry/types.go` (`ProductionInfo`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProductionInfo {
    pub approved: bool,
    pub commercial_use: bool,
    pub licensing_notes: String,
}

/// Go `HealthInfo`. The two timestamps are Go's `*time.Time` (RFC 3339 in JSON).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HealthInfo {
    pub last_health_check: Option<String>,
    pub last_successful_gen: Option<String>,
    pub consecutive_failures: i64,
    pub known_errors: Vec<String>,
    pub is_healthy: bool,
}

// --- Registry with in-memory storage and RWLock emulation via RwLock.

/// Go `Registry` struct. Source: `omega/internal/providers/registry/types.go` (`Registry`).
///
/// The `RwLock` interior (required for `&self` mutation and `Sync`) does not
/// implement `Clone`/`PartialEq`, so those two traits are implemented by hand
/// and clone/compare the shared map contents.
#[derive(Debug, Default)]
pub struct Registry {
    models: RwLock<BTreeMap<String, ModelEntry>>,
}

impl Clone for Registry {
    fn clone(&self) -> Self {
        let models = self.models.read().unwrap().clone();
        Self {
            models: RwLock::new(models),
        }
    }
}
impl PartialEq for Registry {
    fn eq(&self, other: &Self) -> bool {
        let a = self.models.read().unwrap();
        let b = other.models.read().unwrap();
        *a == *b
    }
}

impl Registry {
    pub fn new() -> Self {
        Self {
            models: RwLock::new(BTreeMap::new()),
        }
    }
    pub fn register(&self, model: ModelEntry) {
        let id = model.id.clone();
        let mut guard = self.models.write().unwrap();
        let _ = guard.insert(id, model.clone());
    }
    pub fn get(&self, id: &str) -> Option<ModelEntry> {
        self.models.read().unwrap().get(id).cloned()
    }
    pub fn list_by_category(&self, cat: &ModelCategory) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap()
            .values()
            .filter(|m| &m.category == cat)
            .cloned()
            .collect()
    }
    pub fn list_healthy(&self) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap()
            .values()
            .filter(|m| m.health_status.is_healthy)
            .cloned()
            .collect()
    }
    pub fn list_approved(&self) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap()
            .values()
            .filter(|m| m.production.approved)
            .cloned()
            .collect()
    }
    pub fn load_from_file(_path: &std::path::Path) -> Result<(), String> {
        Err("YAML loading needs serde_yaml dependency".into())
    }
}

pub static GLOBAL_REGISTRY: OnceLock<Registry> = OnceLock::new();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_registry_register_and_get() {
        let reg = Registry::new();
        reg.register(ModelEntry {
            id: "m".into(),
            provider: "p".into(),
            category: ModelCategory::IMAGE,
            capabilities: vec![],
            ..Default::default()
        });
        assert!(reg.get("m").is_some());
        assert!(reg.get("n").is_none());
    }
    #[test]
    fn test_registry_list_by_category() {
        let reg = Registry::new();
        reg.register(ModelEntry {
            id: "i1".into(),
            category: ModelCategory::IMAGE,
            capabilities: vec![],
            ..Default::default()
        });
        reg.register(ModelEntry {
            id: "v1".into(),
            category: ModelCategory::VIDEO,
            capabilities: vec![],
            ..Default::default()
        });
        reg.register(ModelEntry {
            id: "i2".into(),
            category: ModelCategory::IMAGE,
            capabilities: vec![],
            ..Default::default()
        });
        assert_eq!(reg.list_by_category(&ModelCategory::IMAGE).len(), 2);
        assert_eq!(reg.list_by_category(&ModelCategory::VIDEO).len(), 1);
    }
    #[test]
    fn test_registry_list_healthy() {
        let reg = Registry::new();
        reg.register(ModelEntry {
            id: "h1".into(),
            health_status: HealthInfo {
                is_healthy: true,
                ..Default::default()
            },
            ..Default::default()
        });
        reg.register(ModelEntry {
            id: "u1".into(),
            health_status: HealthInfo {
                is_healthy: false,
                ..Default::default()
            },
            ..Default::default()
        });
        assert_eq!(reg.list_healthy().len(), 1);
    }
    #[test]
    fn test_registry_list_approved() {
        let reg = Registry::new();
        reg.register(ModelEntry {
            id: "a1".into(),
            production: ProductionInfo {
                approved: true,
                ..Default::default()
            },
            ..Default::default()
        });
        reg.register(ModelEntry {
            id: "u1".into(),
            production: ProductionInfo {
                approved: false,
                ..Default::default()
            },
            ..Default::default()
        });
        assert_eq!(reg.list_approved().len(), 1);
    }
}
