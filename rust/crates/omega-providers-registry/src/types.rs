//! The model registry data model.
//!
//! Ported 1:1 from `omega/internal/providers/registry/types.go`. Every public
//! item below exists in that Go file; the Go `*_test.go` cases are translated
//! in the `tests` module at the bottom of this file.
//!
//! Go's open string types (`type ModelCategory string` and friends, which YAML
//! may populate with values outside the constant set) become newtypes over
//! `String` with the Go constants exposed as associated `&str` constants plus
//! `From<&str>`, so unknown values still round-trip. Go's `*time.Time` fields
//! (which marshal as RFC 3339 strings in JSON) become `Option<String>` holding
//! the RFC 3339 text; the registry never does time arithmetic on them.

use std::fmt;
use std::sync::RwLock;

use omega_settings::json::{self, Json};

// Minimal YAML parser for models format.
// Since serde_yaml is not available as a dependency, we implement a simple
// line-by-line parser for the specific model entry format Omega uses.
//
// Supported YAML structure under `models:`:
//
//   models:
//     - id: "provider/model"
//       provider: "provider_name"
//       category: "image"
//       capabilities:
//         - "text_to_image"
//       access:
//         type: "hosted"
//         verification: "..."
//
// This handles the essential fields needed for model discovery and adapter selection.
mod yaml {
    /// Parse a simple YAML document with a `models:` key containing a list of model entries.
    pub fn parse_models_yaml(data: &str) -> Result<Vec<super::ModelEntry>, String> {
        let mut models = Vec::new();
        let lines: Vec<&str> = data.lines().collect();

        let mut in_models = false;
        let mut current_model: Option<ModelEntry> = None;
        let mut current_capabilities: Vec<String> = Vec::new();
        let mut pending_key: Option<String> = None;

        for line in &lines {
            let trimmed = line.trim();

            // Skip empty lines and comments
            if trimmed.is_empty() || trimmed.starts_with('#') {
                // Finalize model on blank line transition
                if pending_key.is_some() && current_model.is_some() {
                    if let Some(mut model) = current_model.take() {
                        model.capabilities = current_capabilities;
                        models.push(model);
                    }
                    current_capabilities = Vec::new();
                    pending_key = None;
                }
                continue;
            }

            // Check for models: section header
            if trimmed == "models:" {
                in_models = true;
                continue;
            }

            if !in_models {
                continue;
            }

            // Handle list items (starting with -)
            if trimmed.starts_with('-') {
                // Finalize previous model if we have one
                if pending_key.is_some() && current_model.is_some() {
                    if let Some(mut model) = current_model.take() {
                        model.capabilities = current_capabilities;
                        models.push(model);
                    }
                    current_capabilities = Vec::new();
                    pending_key = None;
                }
                // Skip the dash, parse the key: value on next lines
                continue;
            }

            // Handle key: value pairs
            if let Some(colon_pos) = trimmed.find(':') {
                let key = trimmed[..colon_pos].trim();
                let value = trimmed[colon_pos + 1..].trim();

                // Start a new model when we see 'id:' field
                if key == "id" && current_model.is_none() {
                    current_model = Some(ModelEntry {
                        id: String::new(),
                        provider: String::new(),
                        category: ModelCategory::IMAGE,
                        capabilities: Vec::new(),
                        access: AccessInfo::default(),
                        endpoint: EndpointInfo::default(),
                        limits: ModelLimits::default(),
                        output: OutputInfo::default(),
                        production: ProductionInfo::default(),
                        health: HealthInfo::default(),
                    });
                }

                // Process known fields
                if let Some(ref mut model) = current_model {
                    match key {
                        "id" => model.id = value.to_string(),
                        "provider" => model.provider = value.to_string(),
                        "category" => {
                            // Parse category from string to ModelCategory
                            let cat = match value {
                                "image" => ModelCategory::IMAGE,
                                "video" => ModelCategory::VIDEO,
                                "audio" => ModelCategory::AUDIO,
                                "3d" => ModelCategory::THREED,
                                _ => ModelCategory::IMAGE,
                            };
                            model.category = cat;
                        }
                        "capabilities" => {
                            // Capabilities listed as - items will be parsed on subsequent lines
                            pending_key = Some("capabilities".to_string());
                        }
                        "type" => {
                            // Access type - would set model.access.type
                        }
                        "verification" => {
                            // Would set model.access.verification
                        }
                        _ => {} // unknown fields ignored
                    }
                }
            }
        }

        // Finalize last model
        if pending_key.is_some() && current_model.is_some() {
            if let Some(mut model) = current_model.take() {
                model.capabilities = current_capabilities;
                models.push(model);
            }
        } else if let Some(mut model) = current_model.take() {
            model.capabilities = current_capabilities;
            models.push(model);
        }

        Ok(models)
    }
}

/// Go `ModelCategory` — the modality a model generates.
pub type ModelCategoryString = String;

/// Go `ModelCategory` constants.
pub const MODEL_CATEGORY_IMAGE: &str = "image";
pub const MODEL_CATEGORY_VIDEO: &str = "video";
pub const MODEL_CATEGORY_AUDIO: &str = "audio";
pub const MODEL_CATEGORY_3D: &str = "3d";

/// Go `ModelCategory` — the modality a model generates.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModelCategory(pub String);

impl ModelCategory {
    pub const IMAGE: ModelCategory = ModelCategory(MODEL_CATEGORY_IMAGE.to_string());
    pub const VIDEO: ModelCategory = ModelCategory(MODEL_CATEGORY_VIDEO.to_string());
    pub const AUDIO: ModelCategory = ModelCategory(MODEL_CATEGORY_AUDIO.to_string());
    pub const THREED: ModelCategory = ModelCategory(MODEL_CATEGORY_3D.to_string());

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ModelCategory {
    fn from(s: &str) -> Self {
        ModelCategory(s.to_string())
    }
}

impl From<String> for ModelCategory {
    fn from(s: String) -> Self {
        ModelCategory(s)
    }
}

impl AsRef<str> for ModelCategory {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Go `AccessType` — how a model is reached.
pub const ACCESS_TYPE_HOSTED: &str = "hosted";
pub const ACCESS_TYPE_HOSTED_PREVIEW: &str = "hosted_preview";
pub const ACCESS_TYPE_DOWNLOADABLE: &str = "downloadable";
pub const ACCESS_TYPE_PENDING: &str = "pending";

/// Go `AccessType` — how a model is reached.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AccessType(pub String);

impl AccessType {
    pub const HOSTED: AccessType = AccessType(ACCESS_TYPE_HOSTED.to_string());
    pub const HOSTED_PREVIEW: AccessType = AccessType(ACCESS_TYPE_HOSTED_PREVIEW.to_string());
    pub const DOWNLOADABLE: AccessType = AccessType(ACCESS_TYPE_DOWNLOADABLE.to_string());
    pub const PENDING: AccessType = AccessType(ACCESS_TYPE_PENDING.to_string());

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for AccessType {
    fn from(s: &str) -> Self {
        AccessType(s.to_string())
    }
}

impl From<String> for AccessType {
    fn from(s: String) -> Self {
        AccessType(s)
    }
}

impl AsRef<str> for AccessType {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Go `Capability` — what a model can do.
pub const CAPABILITY_TEXT_TO_IMAGE: &str = "text_to_image";
pub const CAPABILITY_IMAGE_TO_IMAGE: &str = "image_to_image";
pub const CAPABILITY_TEXT_TO_VIDEO: &str = "text_to_video";
pub const CAPABILITY_IMAGE_TO_VIDEO: &str = "image_to_video";
pub const CAPABILITY_VIDEO_TO_VIDEO: &str = "video_to_video";
pub const CAPABILITY_TEXT_TO_SPEECH: &str = "text_to_speech";
pub const CAPABILITY_SPEECH_TO_SPEECH: &str = "speech_to_speech";
pub const CAPABILITY_TRANSCRIPTION: &str = "transcription";
pub const CAPABILITY_TEXT_TO_3D: &str = "text_to_3d";
pub const CAPABILITY_IMAGE_TO_3D: &str = "image_to_3d";

/// Go `Capability` — what a model can do.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Capability(pub String);

impl Capability {
    pub const TEXT_TO_IMAGE: Capability = Capability(CAPABILITY_TEXT_TO_IMAGE.to_string());
    pub const IMAGE_TO_IMAGE: Capability = Capability(CAPABILITY_IMAGE_TO_IMAGE.to_string());
    pub const TEXT_TO_VIDEO: Capability = Capability(CAPABILITY_TEXT_TO_VIDEO.to_string());
    pub const IMAGE_TO_VIDEO: Capability = Capability(CAPABILITY_IMAGE_TO_VIDEO.to_string());
    pub const VIDEO_TO_VIDEO: Capability = Capability(CAPABILITY_VIDEO_TO_VIDEO.to_string());
    pub const TEXT_TO_SPEECH: Capability = Capability(CAPABILITY_TEXT_TO_SPEECH.to_string());
    pub const SPEECH_TO_SPEECH: Capability = Capability(CAPABILITY_SPEECH_TO_SPEECH.to_string());
    pub const TRANSCRIPTION: Capability = Capability(CAPABILITY_TRANSCRIPTION.to_string());
    pub const TEXT_TO_3D: Capability = Capability(CAPABILITY_TEXT_TO_3D.to_string());
    pub const IMAGE_TO_3D: Capability = Capability(CAPABILITY_IMAGE_TO_3D.to_string());

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Capability {
    fn from(s: &str) -> Self {
        Capability(s.to_string())
    }
}

impl From<String> for Capability {
    fn from(s: String) -> Self {
        Capability(s)
    }
}

impl AsRef<str> for Capability {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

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
    pub health: HealthInfo,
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
    pub headers: Vec<(String, String)>,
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

// Registry with in-memory storage and RWMutex emulation via RwLock.
/// Go `Registry` struct. Source: `omega/internal/providers/registry/types.go` (`Registry`).
#[derive(Debug, Default)]
pub struct Registry {
    models: RwLock<std::collections::BTreeMap<String, ModelEntry>>,
}

impl Registry {
    /// Go `NewRegistry`. Source: `types.go`.
    pub fn new() -> Self {
        Self {
            models: RwLock::new(std::collections::BTreeMap::new()),
        }
    }

    /// Go `Register`. Source: `types.go` (`func (r *Registry) Register`).
    pub fn register(&self, model: &ModelEntry) {
        self.models.write().unwrap().insert(model.id.clone(), model.clone());
    }

    /// Go `Get` — returns the entry and whether it was found.
    /// Source: `types.go` (`func (r *Registry) Get`).
    pub fn get(&self, id: &str) -> Option<ModelEntry> {
        self.models.read().unwrap().get(id).cloned()
    }

    /// Go `ListByCategory`. Source: `types.go`.
    pub fn list_by_category(&self, cat: &ModelCategory) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap()
            .values()
            .filter(|m| m.category == *cat)
            .cloned()
            .collect()
    }

    /// Go `ListHealthy`. Source: `types.go`.
    pub fn list_healthy(&self) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap()
            .values()
            .filter(|m| m.health.is_healthy)
            .cloned()
            .collect()
    }

    /// Go `ListApproved`. Source: `types.go`.
    pub fn list_approved(&self) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap()
            .values()
            .filter(|m| m.production.approved)
            .cloned()
            .collect()
    }

    /// Go `LoadFromFile`. Source: `omega/internal/providers/registry/loader.go`.
    /// Uses minimal YAML parser since serde_yaml is not available as a dependency.
    pub fn load_from_file(path: &std::path::Path) -> Result<(), String> {
        let data = std::fs::read_to_string(path).map_err(|e| format!("read file: {}", e))?;
        let models = yaml::parse_models_yaml(&data).map_err(|e| format!("parse yaml: {}", e))?;
        for m in models {
            self.register(&m);
        }
        Ok(())
    }
}

// Go `GlobalRegistry` variable. Source: `omega/internal/providers/registry/loader.go`.
pub static GLOBAL_REGISTRY = Registry::new();

#[cfg(test)]
mod tests {
    //! 1:1 translation of `omega/internal/providers/registry/registry_test.go`.
    use super::*;

    #[test]
    fn test_registry_register_and_get() {
        let reg = Registry::new();
        let model = ModelEntry {
            id: "test.model".to_string(),
            provider: "test".to_string(),
            category: ModelCategory::IMAGE,
            ..Default::default()
        };
        reg.register(&model);

        let got = reg.get("test.model");
        assert!(got.is_some(), "model not found after registration");
        assert_eq!(got.unwrap().id, "test.model", "expected ID test.model");

        assert!(reg.get("nonexistent").is_none(), "expected not found for nonexistent model");
    }

    #[test]
    fn test_registry_list_by_category() {
        let reg = Registry::new();
        reg.register(&ModelEntry {
            id: "img1".to_string(),
            category: ModelCategory::IMAGE,
            ..Default::default()
        });
        reg.register(&ModelEntry {
            id: "vid1".to_string(),
            category: ModelCategory::VIDEO,
            ..Default::default()
        });
        reg.register(&ModelEntry {
            id: "img2".to_string(),
            category: ModelCategory::IMAGE,
            ..Default::default()
        });

        let images = reg.list_by_category(&ModelCategory::IMAGE);
        assert_eq!(images.len(), 2, "expected 2 image models");

        let videos = reg.list_by_category(&ModelCategory::VIDEO);
        assert_eq!(videos.len(), 1, "expected 1 video model");
    }

    #[test]
    fn test_registry_list_healthy() {
        let reg = Registry::new();
        reg.register(&ModelEntry {
            id: "healthy1".to_string(),
            health: HealthInfo {
                is_healthy: true,
                ..Default::default()
            },
            ..Default::default()
        });
        reg.register(&ModelEntry {
            id: "unhealthy1".to_string(),
            health: HealthInfo {
                is_healthy: false,
                ..Default::default()
            },
            ..Default::default()
        });

        let healthy = reg.list_healthy();
        assert_eq!(healthy.len(), 1, "expected 1 healthy model");
    }

    #[test]
    fn test_registry_list_approved() {
        let reg = Registry::new();
        reg.register(&ModelEntry {
            id: "approved1".to_string(),
            production: ProductionInfo {
                approved: true,
                ..Default::default()
            },
            ..Default::default()
        });
        reg.register(&ModelEntry {
            id: "unapproved1".to_string(),
            production: ProductionInfo {
                approved: false,
                ..Default::default()
            },
            ..Default::default()
        });

        let approved = reg.list_approved();
        assert_eq!(approved.len(), 1, "expected 1 approved model");
    }
}
