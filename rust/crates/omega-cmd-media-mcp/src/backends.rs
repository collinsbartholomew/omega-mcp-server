//! The real implementations behind the tool layer's traits.
//!
//! Each one is the Rust port of the Go dependency it replaces: the ffmpeg
//! assembler for `MediaEngine`, the production store for `ProductionStore`,
//! the continuity manager for `ContinuityStore`, the in-memory orchestrator
//! for `JobManager`, and a JSON catalogue for `ModelSource`.

use std::collections::HashMap;
use std::sync::Mutex;

use omega_continuity::{CharacterRef, ContinuityCheckResult, Manager, SceneSpec};
use omega_jobs::{GenerationRequest, InMemoryOrchestrator, Job};
use omega_production::{Asset, Clip, Export, InMemoryStore, Timeline};
use omega_settings::json::{self, Json};

use crate::deps::{
    AssetReference, ContinuityStore, ExportSettings, JobManager, JobResult, JobView, MediaEngine,
    ModelEntry, ModelSource, ProductionStore,
};

// ---------------------------------------------------------------------------
// The media engine: the ffmpeg assembler
// ---------------------------------------------------------------------------

impl MediaEngine for omega_production::Assembler {
    fn assemble_timeline(&self, timeline: &Timeline, output_path: &str) -> Result<(), String> {
        omega_production::Assembler::assemble_timeline(
            self,
            &omega_production::Context::background(),
            timeline,
            output_path,
        )
        .map_err(|err| err.to_string())
    }

    fn export_video(
        &self,
        timeline: &Timeline,
        config: ExportSettings,
        output_path: &str,
    ) -> Result<(), String> {
        let config = omega_production::ExportConfig {
            format: Some(config.format).filter(|value| !value.is_empty()),
            resolution: Some(config.resolution).filter(|value| !value.is_empty()),
            frame_rate: (config.frame_rate > 0).then_some(config.frame_rate),
            audio_bitrate: Some(config.audio_bitrate).filter(|value| !value.is_empty()),
            video_bitrate: Some(config.video_bitrate).filter(|value| !value.is_empty()),
            quality_check: config.quality_check,
        };
        omega_production::Assembler::export_video(
            self,
            &omega_production::Context::background(),
            timeline,
            config,
            output_path,
        )
        .map_err(|err| err.to_string())
    }

    fn get_media_info(&self, path: &str) -> Result<Json, String> {
        omega_production::Assembler::get_media_info(
            self,
            &omega_production::Context::background(),
            path,
        )
        .map_err(|err| err.to_string())
    }
}

// ---------------------------------------------------------------------------
// The production store: the in-memory asset library
// ---------------------------------------------------------------------------

impl ProductionStore for InMemoryStore {
    fn register_asset(&self, asset: Asset) -> Result<String, String> {
        omega_production::StoreBackend::register_asset(self, asset).map_err(|err| err.to_string())
    }

    fn set_asset_approved(&self, asset_id: &str, approved: bool) -> Result<(), String> {
        omega_production::StoreBackend::set_asset_approved(self, asset_id, approved)
            .map_err(|err| err.to_string())
    }

    fn video_clips(&self, asset_ids: &[String]) -> Result<Vec<Clip>, String> {
        omega_production::StoreBackend::video_clips(self, asset_ids).map_err(|err| err.to_string())
    }

    fn create_timeline(&self, timeline: &mut Timeline) -> Result<(), String> {
        omega_production::StoreBackend::create_timeline(self, timeline)
            .map_err(|err| err.to_string())
    }

    fn set_timeline_status(&self, timeline_id: &str, status: &str) -> Result<(), String> {
        omega_production::StoreBackend::set_timeline_status(self, timeline_id, status)
            .map_err(|err| err.to_string())
    }

    fn get_timeline(&self, timeline_id: &str) -> Result<Timeline, String> {
        omega_production::StoreBackend::get_timeline(self, timeline_id)
            .map_err(|err| err.to_string())
    }

    fn record_export(&self, export: &Export) -> Result<(), String> {
        omega_production::StoreBackend::record_export(self, export).map_err(|err| err.to_string())
    }
}

// ---------------------------------------------------------------------------
// The continuity store: the character-reference and scene-spec manager
// ---------------------------------------------------------------------------

/// The continuity manager over its own store, shared between the tool calls
/// that arrive concurrently.
#[derive(Default)]
pub struct ContinuityStoreImpl {
    /// The manager itself: a test can seed it, a caller only answers through it.
    pub(crate) manager: Mutex<Manager>,
}

impl ContinuityStoreImpl {
    /// A manager over the in-memory store: the no-database configuration the
    /// server also runs in.
    pub fn in_memory() -> Self {
        Self {
            manager: Mutex::new(Manager::with_store(Box::new(
                omega_continuity::InMemoryStore::default(),
            ))),
        }
    }

    /// A manager with no store: every tool reports that the data is
    /// unavailable, which is what the Go nil-handle case did.
    pub fn empty() -> Self {
        Self {
            manager: Mutex::new(Manager::new()),
        }
    }
}

impl ContinuityStore for ContinuityStoreImpl {
    fn get_character_reference(&self, character_id: &str) -> Result<CharacterRef, String> {
        self.manager
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_character_reference(character_id)
            .map_err(|err| err.to_string())
    }

    fn get_scene_spec(&self, shot_id: &str) -> Result<SceneSpec, String> {
        self.manager
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_scene_spec(shot_id)
            .map_err(|err| err.to_string())
    }

    fn check_continuity(
        &self,
        shot_id: &str,
        next_shot_id: &str,
    ) -> Result<ContinuityCheckResult, String> {
        self.manager
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .check_continuity(shot_id, next_shot_id)
            .map_err(|err| err.to_string())
    }
}

// ---------------------------------------------------------------------------
// The job queue: the in-memory orchestrator
// ---------------------------------------------------------------------------

/// The job queue the generation tools submit to, over the in-memory
/// orchestrator's own store.
#[derive(Clone)]
pub struct JobStore {
    orchestrator: InMemoryOrchestrator,
}

impl JobStore {
    pub fn new() -> Self {
        Self {
            orchestrator: InMemoryOrchestrator::new(),
        }
    }

    /// The queue, as a shared reference the tools hold.
    pub fn shared(self) -> std::sync::Arc<Self> {
        std::sync::Arc::new(self)
    }
}

impl Default for JobStore {
    fn default() -> Self {
        Self::new()
    }
}

impl JobManager for JobStore {
    fn submit(
        &self,
        model_id: &str,
        prompt: &str,
        params: &[(String, String)],
        assets: &[AssetReference],
        idempotency_key: &str,
    ) -> Result<JobView, String> {
        let mut request = GenerationRequest::new(model_id);
        request.prompt = prompt.to_string();
        request.params = params.iter().cloned().collect();
        request.assets = assets
            .iter()
            .map(|asset| omega_jobs::AssetRef {
                id: asset.id.clone(),
                r#type: asset.r#type.clone(),
                ..Default::default()
            })
            .collect();
        request.idempotency_key =
            (!idempotency_key.is_empty()).then(|| idempotency_key.to_string());

        let job = self.orchestrator.submit(
            Job::new(crate::deps::new_id("job"), model_id.to_string())
                .tap(|job| job.request = Some(request)),
        );
        Ok(job_view(&job?))
    }

    fn get_status(&self, job_id: &str) -> Result<JobView, String> {
        Ok(job_view(&self.orchestrator.get_status(job_id)?))
    }

    fn cancel(&self, job_id: &str) -> Result<(), String> {
        self.orchestrator.cancel(job_id)
    }

    fn retry(&self, job_id: &str) -> Result<JobView, String> {
        Ok(job_view(&self.orchestrator.retry(job_id)?))
    }

    fn get_result(&self, job_id: &str) -> Result<JobResult, String> {
        let job = self.orchestrator.get_status(job_id)?;
        let asset_ref = job
            .result
            .as_ref()
            .map(|result| result.asset_ref.clone())
            .unwrap_or_default();
        Ok(JobResult {
            job_id: job.id,
            status: job.status.as_str().to_string(),
            asset_ref,
        })
    }
}

/// Renders a job the way the tools report it.
fn job_view(job: &Job) -> JobView {
    JobView {
        id: job.id.clone(),
        status: job.status.as_str().to_string(),
        error: job.error.clone().unwrap_or_default(),
    }
}

/// A small helper so a request can be attached to a job at construction.
trait Tap: Sized {
    fn tap(self, with: impl FnOnce(&mut Self)) -> Self {
        let mut value = self;
        with(&mut value);
        value
    }
}

impl Tap for Job {}

// ---------------------------------------------------------------------------
// The model catalogue
// ---------------------------------------------------------------------------

/// The model catalogue: a JSON document of models, because models are data.
///
/// The Go registry read `configs/models.yaml`; this port reads the same
/// catalogue as JSON from the path it is given (the environment's
/// `OMEGA_MODELS_FILE`, or `configs/models.json`), and an absent document is
/// an empty catalogue rather than a failure, exactly as Go's
/// `GlobalRegistry.LoadFromFile` warning was.
pub struct ModelCatalog {
    entries: Vec<ModelEntry>,
}

impl ModelCatalog {
    /// An empty catalogue.
    pub fn empty() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Reads the catalogue at `path`, or hands back an empty one when the
    /// document is not there.
    pub fn load(path: &str) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => match json::parse(&bytes) {
                Ok(Json::Array(items)) => Self {
                    entries: items.iter().map(entry_of).collect(),
                },
                Ok(Json::Object(entries)) => match entries.iter().find(|(k, _)| k == "models") {
                    Some((_, Json::Array(items))) => Self {
                        entries: items.iter().map(entry_of).collect(),
                    },
                    _ => Self::empty(),
                },
                _ => Self::empty(),
            },
            Err(_) => Self::empty(),
        }
    }

    /// The catalogue as a shared reference.
    pub fn shared(self) -> std::sync::Arc<Self> {
        std::sync::Arc::new(self)
    }
}

impl Default for ModelCatalog {
    fn default() -> Self {
        Self::empty()
    }
}

impl ModelSource for ModelCatalog {
    fn entries(&self, category: &str, approved_only: bool) -> Vec<ModelEntry> {
        self.entries
            .iter()
            .filter(|model| category.is_empty() || model.category == category)
            .filter(|model| !approved_only || model.approved)
            .cloned()
            .collect()
    }
}

/// Reads one model entry out of a catalogue document.
fn entry_of(document: &Json) -> ModelEntry {
    let nested = |key: &str| document.get(key).cloned().unwrap_or(Json::Null);
    let text = |value: &Json| match value {
        Json::String(text) => text.clone(),
        Json::Number(number) => number.clone(),
        _ => String::new(),
    };
    let flag = |value: &Json| value.as_bool().unwrap_or(false);

    ModelEntry {
        id: text(&nested("id")),
        provider: text(&nested("provider")),
        category: text(&nested("category")),
        name: text(&nested("name")),
        media_type: text(&nested("media_type")),
        approved: flag(&nested("approved")),
        healthy: flag(&nested("healthy")),
        asynchronous: flag(&nested("asynchronous")),
        max_resolution: text(&nested("max_resolution")),
        licensing_notes: text(&nested("licensing_notes")),
    }
}

/// The metadata the catalogue's `approved` field can sit under.
fn _unused_map() -> HashMap<String, Json> {
    HashMap::new()
}
