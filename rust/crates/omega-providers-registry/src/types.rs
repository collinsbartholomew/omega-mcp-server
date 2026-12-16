//! The model registry data model.
//!
//! Ported 1:1 from `omega/internal/providers/registry/types.go`, with the
//! capability field set every provider family shares (AGENTS.md rule 6: one
//! field set for every provider family, no per-family branch).
//!
//! ## What "capability" means here
//!
//! Every field under [`InputSupport`], [`ReasoningInfo`] and [`ModelEntry::free`]
//! is *probed*, never assumed (AGENTS.md rule 38). A value that has not been
//! probed yet is [`Support::Unknown`], which the writers and the bridge treat
//! as "not known" rather than as "not supported". The probe surface lives in
//! [`crate::capabilities`]; the values a probe produces are stored here.

use std::collections::BTreeMap;
use std::sync::{OnceLock, RwLock};

use serde::{Deserialize, Serialize};

// --- Open string types as newtypes over String ---
//
// The Go originals are `type X string`, so the values arrive as data (from the
// model file or from a live catalog) and cannot be `&'static str`. Every
// newtype below wraps a `String` so a parsed value round-trips unchanged; the
// constructors below are the canonical spellings the upstreams use, not a table
// of values to look up.

/// Go `ModelCategory` — the modality a model generates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ModelCategory(pub String);

impl ModelCategory {
    pub fn image() -> Self {
        Self("image".to_string())
    }
    pub fn video() -> Self {
        Self("video".to_string())
    }
    pub fn audio() -> Self {
        Self("audio".to_string())
    }
    pub fn three_d() -> Self {
        Self("3d".to_string())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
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

impl std::fmt::Display for ModelCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Go `AccessType` — how a model is reached.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AccessType(pub String);

impl AccessType {
    pub fn hosted() -> Self {
        Self("hosted".to_string())
    }
    pub fn hosted_preview() -> Self {
        Self("hosted_preview".to_string())
    }
    pub fn downloadable() -> Self {
        Self("downloadable".to_string())
    }
    pub fn pending() -> Self {
        Self("pending".to_string())
    }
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

/// Go `Capability` — what a model can do.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Capability(pub String);

impl Capability {
    pub fn text_to_image() -> Self {
        Self("text_to_image".to_string())
    }
    pub fn image_to_image() -> Self {
        Self("image_to_image".to_string())
    }
    pub fn text_to_video() -> Self {
        Self("text_to_video".to_string())
    }
    pub fn image_to_video() -> Self {
        Self("image_to_video".to_string())
    }
    pub fn video_to_video() -> Self {
        Self("video_to_video".to_string())
    }
    pub fn text_to_speech() -> Self {
        Self("text_to_speech".to_string())
    }
    pub fn speech_to_speech() -> Self {
        Self("speech_to_speech".to_string())
    }
    pub fn transcription() -> Self {
        Self("transcription".to_string())
    }
    pub fn text_to_3d() -> Self {
        Self("text_to_3d".to_string())
    }
    pub fn image_to_3d() -> Self {
        Self("image_to_3d".to_string())
    }
    pub fn chat() -> Self {
        Self("chat".to_string())
    }
    pub fn vision() -> Self {
        Self("vision".to_string())
    }
    pub fn audio_input() -> Self {
        Self("audio_input".to_string())
    }
    pub fn video_input() -> Self {
        Self("video_input".to_string())
    }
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

/// Whether a probed capability is present. `Unknown` is the only value a model
/// may carry before it has been probed (AGENTS.md rule 38): writing `No`
/// without a probe denies a capability the model may well have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    #[default]
    Unknown,
    Yes,
    No,
}

impl Support {
    pub fn is_yes(self) -> bool {
        matches!(self, Support::Yes)
    }
    /// Whether a probe established an answer at all.
    pub fn known(self) -> bool {
        !matches!(self, Support::Unknown)
    }
    /// Folds a probe result onto the tri-state. A probe that could not run
    /// answers `Unknown`, never a silent `No`.
    pub fn from_bool(value: bool) -> Self {
        if value { Support::Yes } else { Support::No }
    }
}

impl std::fmt::Display for Support {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Support::Unknown => "unknown",
            Support::Yes => "yes",
            Support::No => "no",
        };
        f.write_str(text)
    }
}

/// What a model accepts on the input side, all of it probed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputSupport {
    pub image: Support,
    pub video: Support,
    pub audio: Support,
    /// The true maximum number of attachments one request may carry. `None`
    /// means no probe has established a number yet: a writer must then report
    /// "unknown" rather than guess, because a count that is too low is a
    /// client-side failure the operator has to hit to discover.
    pub max_attachments: Option<u32>,
}

impl InputSupport {
    /// The modalities a client may be told about, in the stable order the
    /// catalog publishes them. An unknown support never appears: advertising
    /// a modality that then fails is worse than omitting it.
    pub fn known_modalities(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.image.is_yes() {
            out.push("image".to_string());
        }
        if self.video.is_yes() {
            out.push("video".to_string());
        }
        if self.audio.is_yes() {
            out.push("audio".to_string());
        }
        out
    }

    /// The narrowest count the three modalities share, or `None` when no
    /// attachment count has been probed at all.
    pub fn attachment_limit(&self) -> Option<u32> {
        self.max_attachments
    }
}

/// The reasoning-effort surface a chat model exposes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReasoningInfo {
    /// Whether the model honours a reasoning-effort knob at all.
    pub supported: bool,
    /// The effort levels the model accepts, in the order it publishes them.
    pub efforts: Vec<String>,
    /// The level to use when the caller has no preference.
    pub default_effort: String,
}

impl ReasoningInfo {
    pub fn accepts(&self, effort: &str) -> bool {
        if !self.supported {
            return false;
        }
        if self.efforts.is_empty() {
            return effort == self.default_effort || effort.is_empty();
        }
        self.efforts.iter().any(|e| e == effort) || effort == self.default_effort
    }
}

/// Go `ModelEntry` — one model in `configs/models.yaml`.
///
/// The capability fields are universal: one field set for every provider
/// family, because a family that cannot answer one of them leaves it
/// [`Support::Unknown`] instead of getting its own shape (rule 6).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelEntry {
    /// The served id: exactly one family prefix over the upstream id in full.
    /// See [`crate::served`].
    pub id: String,
    pub provider: String,
    /// The provider's own id, in full and nested when the upstream hosts
    /// another provider's models. For a plain upstream this is the id with its
    /// family prefix removed, and the upstream call carries it verbatim.
    pub upstream_id: String,
    pub category: ModelCategory,
    pub capabilities: Vec<Capability>,
    pub access: AccessInfo,
    pub endpoint: EndpointInfo,
    pub limits: ModelLimits,
    pub output: OutputInfo,
    pub production: ProductionInfo,
    pub health_status: HealthInfo,

    // --- probed capability fields (AGENTS.md rule 38) ---
    /// Input modalities the model accepts, all of them probed.
    pub input: InputSupport,
    /// Context window in tokens, from the live catalog. `0` means the upstream
    /// published no number, which is not the same as "unlimited".
    pub context_window: i64,
    /// Maximum output tokens the model will produce.
    pub max_output_tokens: i64,
    /// The reasoning-effort surface.
    pub reasoning: ReasoningInfo,
    /// Whether this model is served from the free tier. Probed from the
    /// account's plan and the catalog's pricing, never assumed.
    pub free: Support,
}

impl ModelEntry {
    /// The context window as the writers should report it: the probed value
    /// first, then the file's own limit, then "unknown" (`None`).
    pub fn effective_context_window(&self) -> Option<i64> {
        let value = if self.context_window > 0 {
            self.context_window
        } else {
            self.limits.max_input_tokens.unwrap_or(0)
        };
        (value > 0).then_some(value)
    }

    /// The maximum output tokens, or `None` when the upstream published none.
    pub fn effective_max_output(&self) -> Option<i64> {
        (self.max_output_tokens > 0).then_some(self.max_output_tokens)
    }

    /// The modalities a client config may advertise for this model.
    pub fn advertised_modalities(&self) -> Vec<String> {
        self.input.known_modalities()
    }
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
        let models = self
            .models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        Self {
            models: RwLock::new(models),
        }
    }
}
impl PartialEq for Registry {
    fn eq(&self, other: &Self) -> bool {
        let a = self
            .models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let b = other
            .models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *a == *b
    }
}

impl Registry {
    pub fn new() -> Self {
        Self {
            models: RwLock::new(BTreeMap::new()),
        }
    }

    /// Registers one model. The id is normalised first (one family prefix, no
    /// repeated prefix, no stray slashes) so a wrongly-prefixed entry cannot
    /// reach a client config; the normalised id is the key.
    pub fn register(&self, model: ModelEntry) {
        let id = crate::served::normalize_served_id(&model.id);
        let mut model = model;
        model.id = id.clone();
        let mut guard = self
            .models
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = guard.insert(id, model);
    }

    pub fn get(&self, id: &str) -> Option<ModelEntry> {
        self.models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(id)
            .cloned()
    }

    /// Resolves a client-facing id to the entry it names, using the one
    /// implementation in [`crate::served`]: the served id, its `:free` form,
    /// or the upstream's full provider id.
    pub fn resolve(&self, id: &str) -> Option<ModelEntry> {
        let entries = self.list();
        crate::served::resolve(&entries, id).map(|index| entries[index].clone())
    }

    /// Every registered model, in id order.
    pub fn list(&self) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .cloned()
            .collect()
    }

    pub fn list_by_category(&self, cat: &ModelCategory) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .filter(|m| &m.category == cat)
            .cloned()
            .collect()
    }
    pub fn list_healthy(&self) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .filter(|m| m.health_status.is_healthy)
            .cloned()
            .collect()
    }
    pub fn list_approved(&self) -> Vec<ModelEntry> {
        self.models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .values()
            .filter(|m| m.production.approved)
            .cloned()
            .collect()
    }
    pub fn len(&self) -> usize {
        self.models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }
    pub fn is_empty(&self) -> bool {
        self.models
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .is_empty()
    }

    /// Loads the model file and returns the populated registry plus every
    /// normalisation and duplicate note the load produced, so a malformed or
    /// duplicated entry is reported at load instead of surfacing in a client
    /// config later.
    pub fn load_from_file(path: &std::path::Path) -> Result<(Self, Vec<LoadNote>), String> {
        crate::loader::load_registry(path)
    }

    /// Loads the model file into the process-wide registry, returning the
    /// notes. This is the path the daemon uses at startup.
    pub fn load_from_file_global(path: &std::path::Path) -> Result<Vec<LoadNote>, String> {
        let (registry, notes) = Self::load_from_file(path)?;
        let _ = GLOBAL_REGISTRY.get_or_init(|| registry);
        Ok(notes)
    }
}

/// What the loader had to fix or drop on the way in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadNote {
    /// The id the entry arrived with.
    pub id: String,
    pub kind: LoadNoteKind,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadNoteKind {
    /// The id was rewritten: a repeated family prefix, stray slashes or
    /// surrounding whitespace.
    NormalisedId,
    /// A second entry claimed the same normalised id; the first won.
    Duplicate,
    /// The entry carried no family prefix at all, so the loader could not
    /// decide which family it belongs to.
    UnknownFamily,
}

impl std::fmt::Display for LoadNoteKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            LoadNoteKind::NormalisedId => "normalised-id",
            LoadNoteKind::Duplicate => "duplicate",
            LoadNoteKind::UnknownFamily => "unknown-family",
        };
        f.write_str(text)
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
            category: ModelCategory::image(),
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
            category: ModelCategory::image(),
            capabilities: vec![],
            ..Default::default()
        });
        reg.register(ModelEntry {
            id: "v1".into(),
            category: ModelCategory::video(),
            capabilities: vec![],
            ..Default::default()
        });
        reg.register(ModelEntry {
            id: "i2".into(),
            category: ModelCategory::image(),
            capabilities: vec![],
            ..Default::default()
        });
        assert_eq!(reg.list_by_category(&ModelCategory::image()).len(), 2);
        assert_eq!(reg.list_by_category(&ModelCategory::video()).len(), 1);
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
    #[test]
    fn test_register_normalises_a_repeated_family_prefix() {
        let reg = Registry::new();
        reg.register(ModelEntry {
            id: "nvidia/nvidia/nemotron".into(),
            ..Default::default()
        });
        assert!(reg.get("nvidia/nvidia/nemotron").is_none());
        assert!(reg.get("nvidia/nemotron").is_some());
    }

    #[test]
    fn test_effective_context_window_prefers_the_probed_value() {
        let mut model = ModelEntry {
            context_window: 128_000,
            ..Default::default()
        };
        assert_eq!(model.effective_context_window(), Some(128_000));
        model.limits.max_input_tokens = Some(64_000);
        assert_eq!(model.effective_context_window(), Some(128_000));
        model.context_window = 0;
        assert_eq!(model.effective_context_window(), Some(64_000));
        model.limits.max_input_tokens = None;
        assert_eq!(model.effective_context_window(), None);
    }

    #[test]
    fn test_unprobed_capabilities_are_unknown_not_no() {
        let model = ModelEntry::default();
        assert!(!model.input.image.is_yes());
        assert!(!model.input.image.known());
        assert!(model.advertised_modalities().is_empty());
        assert_eq!(model.free, Support::Unknown);
    }
}
