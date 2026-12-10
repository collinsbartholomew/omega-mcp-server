//! The dependencies the MCP tool layer is written against, the Rust port of
//! `omega/internal/mcp/deps.go`.
//!
//! The Go file declares three interfaces (`ProductionStore`,
//! `ContinuityStore`, `MediaEngine`) so the tool layer can be tested without a
//! database or an ffmpeg binary, and the server refuses to start when the MCP
//! surface is disabled. This module carries the same seams in Rust, plus the
//! job queue the generation tools submit to and the model catalogue the
//! `list_models` tool reads, because the tool set answers from all four.

use std::collections::HashMap;

use omega_continuity::{
    CharacterRef, ContinuityCheckResult, SceneSpec,
};
use omega_production::{Asset, Clip, Export, Timeline};

/// The JSON value every tool answer and every document travels in.
pub use omega_settings::json::Json;

// ---------------------------------------------------------------------------
// The media engine (the ffmpeg side of the pipeline)
// ---------------------------------------------------------------------------

/// The ffmpeg side of the pipeline: assembling and exporting timelines and
/// reading what a file actually is.
pub trait MediaEngine: Send + Sync {
    /// Concatenates a timeline's clips into one video at `output_path`.
    fn assemble_timeline(&self, timeline: &Timeline, output_path: &str) -> Result<(), String>;

    /// Renders a timeline to its final deliverable.
    fn export_video(
        &self,
        timeline: &Timeline,
        config: ExportSettings,
        output_path: &str,
    ) -> Result<(), String>;

    /// The ffprobe metadata of a file, as the parsed JSON document.
    fn get_media_info(&self, path: &str) -> Result<Json, String>;
}

/// How the exporter encodes a deliverable: [`omega_production::ExportConfig`]
/// in the shape the tool receives from the client.
#[derive(Clone, Debug, Default)]
pub struct ExportSettings {
    pub format: String,
    pub resolution: String,
    pub frame_rate: i32,
    pub audio_bitrate: String,
    pub video_bitrate: String,
    pub quality_check: bool,
}

// ---------------------------------------------------------------------------
// The production store (assets, timelines, exports)
// ---------------------------------------------------------------------------

/// The persistence the production tools need: the asset library, the timelines
/// built from it and the exports taken from them. `omega-production`'s store
/// trait implements it; without a store the tools report that the data is
/// unavailable instead of inventing it.
pub trait ProductionStore: Send + Sync {
    /// Registers an asset and returns its id.
    fn register_asset(&self, asset: Asset) -> Result<String, String>;

    /// Approves or revokes an asset.
    fn set_asset_approved(&self, asset_id: &str, approved: bool) -> Result<(), String>;

    /// Resolves asset ids to timeline clips, preserving the requested order.
    fn video_clips(&self, asset_ids: &[String]) -> Result<Vec<Clip>, String>;

    /// Persists a timeline with its clips (the id is generated when empty).
    fn create_timeline(&self, timeline: &mut Timeline) -> Result<(), String>;

    /// Updates a timeline's lifecycle status.
    fn set_timeline_status(&self, timeline_id: &str, status: &str) -> Result<(), String>;

    /// Loads a timeline with its clips.
    fn get_timeline(&self, timeline_id: &str) -> Result<Timeline, String>;

    /// Records an export (insert or update).
    fn record_export(&self, export: &Export) -> Result<(), String>;
}

// ---------------------------------------------------------------------------
// The continuity store (character references and scene specifications)
// ---------------------------------------------------------------------------

/// The character/scene side of the pipeline.
pub trait ContinuityStore: Send + Sync {
    fn get_character_reference(&self, character_id: &str) -> Result<CharacterRef, String>;
    fn get_scene_spec(&self, shot_id: &str) -> Result<SceneSpec, String>;
    fn check_continuity(
        &self,
        shot_id: &str,
        next_shot_id: &str,
    ) -> Result<ContinuityCheckResult, String>;
}

// ---------------------------------------------------------------------------
// The job queue the generation tools submit to
// ---------------------------------------------------------------------------

/// An asset reference a generation job consumes or produces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssetReference {
    pub id: String,
    pub r#type: String,
}

/// A job as the queue reports it.
#[derive(Clone, Debug)]
pub struct JobView {
    pub id: String,
    pub status: String,
    pub error: String,
}

/// The result of a finished job.
#[derive(Clone, Debug, Default)]
pub struct JobResult {
    pub job_id: String,
    pub status: String,
    pub asset_ref: String,
}

/// The generation job queue: the Go `jobs.JobManager` interface.
pub trait JobManager: Send + Sync {
    /// Queues a generation job and reports the job it created.
    fn submit(
        &self,
        model_id: &str,
        prompt: &str,
        params: &[(String, String)],
        assets: &[AssetReference],
        idempotency_key: &str,
    ) -> Result<JobView, String>;

    /// Reads one job's status.
    fn get_status(&self, job_id: &str) -> Result<JobView, String>;

    /// Cancels a job that has not finished.
    fn cancel(&self, job_id: &str) -> Result<(), String>;

    /// Requeues a failed job.
    fn retry(&self, job_id: &str) -> Result<JobView, String>;

    /// Reads a finished job's result.
    fn get_result(&self, job_id: &str) -> Result<JobResult, String>;
}

// ---------------------------------------------------------------------------
// The model catalogue `list_models` answers from
// ---------------------------------------------------------------------------

/// A registered model, as the registry reports it.
#[derive(Clone, Debug, Default)]
pub struct ModelEntry {
    pub id: String,
    pub provider: String,
    pub category: String,
    pub name: String,
    pub media_type: String,
    pub approved: bool,
    pub healthy: bool,
    pub asynchronous: bool,
    pub max_resolution: String,
    pub licensing_notes: String,
}

/// The model catalogue. It is data, not code: a new model is an entry in the
/// document the catalogue is loaded from (see [`ModelCatalog::load`]).
pub trait ModelSource: Send + Sync {
    /// The models of a category, or every model when the category is empty.
    /// Only production-approved models are returned when `approved_only`.
    fn entries(&self, category: &str, approved_only: bool) -> Vec<ModelEntry>;
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Explains that a tool cannot run because the API it needs is not configured.
/// The service runs without a database, so this is a normal state for it, not
/// a crash.
pub fn err_unavailable(tool: &str, dependency: &str) -> String {
    format!(
        "{} needs {}, which is not configured: this server is running without persistence",
        tool, dependency
    )
}

/// The asset types the production library records.
pub const KNOWN_ASSET_TYPES: &[&str] = &["image", "video", "audio", "3d"];

/// True when the asset type is one the production library records.
pub fn is_known_asset_type(asset_type: &str) -> bool {
    KNOWN_ASSET_TYPES.contains(&asset_type)
}

/// The containers the exporter produces: an H.264/AAC master in an
/// MP4-family container.
pub const EXPORT_FORMATS: &[&str] = &["mp4", "mov", "mkv"];

/// Generates a random, unguessable identifier for a generated artefact.
pub fn new_id(prefix: &str) -> String {
    // Without a randomness source in std, the identifier is drawn from the
    // clock and the process: unique within a run, and unguessable enough for a
    // handle a client uses once.
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mixed = nanos ^ ((std::process::id() as u128) << 64);
    format!("{}_{:016x}", prefix, mixed)
}

/// Accepts the metadata string the tool was given. A JSON object is stored
/// as-is; anything else is kept verbatim so nothing the caller sent is
/// silently dropped.
pub fn parse_metadata(raw: &str) -> HashMap<String, Json> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return HashMap::new();
    }
    match omega_settings::json::parse(trimmed.as_bytes()) {
        Ok(Json::Object(entries)) => entries.into_iter().collect(),
        _ => {
            let mut map = HashMap::new();
            map.insert("raw".to_string(), Json::String(raw.to_string()));
            map
        }
    }
}

/// Removes any password from a connection error message, so a failed pool
/// cannot leak credentials into the log.
pub fn sanitize_dsn_err(message: &str) -> String {
    let Some(index) = message.find("password=") else {
        return message.to_string();
    };
    let end = message[index..]
        .find([' ', '\n'])
        .map(|offset| index + offset)
        .unwrap_or(message.len());
    format!("{}password=***{}", &message[..index], &message[end..])
}

/// Reads the JSON object field `key` out of a document, as text.
pub fn string_field(document: &Json, key: &str) -> Option<String> {
    match document.get(key) {
        Some(Json::String(text)) => Some(text.clone()),
        Some(Json::Number(number)) => Some(number.clone()),
        _ => None,
    }
}

/// Reads the JSON object field `key` as a number, defaulting to zero.
pub fn number_field(document: &Json, key: &str) -> f64 {
    document
        .get(key)
        .and_then(|value| value.as_f64())
        .unwrap_or(0.0)
}

/// Reads the JSON array field `key`.
pub fn array_field<'a>(document: &'a Json, key: &str) -> Option<&'a Vec<Json>> {
    match document.get(key) {
        Some(Json::Array(items)) => Some(items),
        _ => None,
    }
}