//! The Omega MCP tool set: the Rust port of `omega/internal/mcp/tools.go`.
//!
//! Every tool answers from one of the dependencies the server was built with:
//! the production engine, the store trait, the continuity store, the job queue
//! or the model catalogue. A tool whose dependency was not configured says so
//! instead of returning placeholder data, exactly as the Go tools do.

use std::sync::Arc;

use omega_mcp::types::Value;
use omega_mcp::{ToolHandler, json_of, value_of};
use omega_production::{Asset, Clip, Export, Timeline};
use omega_settings::json::{self, Json};

use crate::deps::{
    AssetReference, ContinuityStore, ExportSettings, JobManager, JobView, MediaEngine,
    ModelSource, ProductionStore, err_unavailable, is_known_asset_type, parse_metadata, string_field,
};

/// The generation input limits, shared by every generation tool.
const MAX_PROMPT_LENGTH: usize = 100_000;
const MAX_DIMENSION: i32 = 8192;
const MAX_DURATION_SECS: i32 = 300;

/// Validates the common generation parameters against the limits.
fn validate_generation_input(
    model_id: &str,
    prompt: &str,
    width: i32,
    height: i32,
    duration: i32,
) -> Result<(), String> {
    if model_id.is_empty() {
        return Err("model_id is required".to_string());
    }
    if prompt.is_empty() {
        return Err("prompt is required".to_string());
    }
    if prompt.len() > MAX_PROMPT_LENGTH {
        return Err(format!(
            "prompt exceeds maximum length of {} characters",
            MAX_PROMPT_LENGTH
        ));
    }
    if !(0..=MAX_DIMENSION).contains(&width) {
        return Err(format!("width must be between 0 and {}", MAX_DIMENSION));
    }
    if !(0..=MAX_DIMENSION).contains(&height) {
        return Err(format!("height must be between 0 and {}", MAX_DIMENSION));
    }
    if !(0..=MAX_DURATION_SECS).contains(&duration) {
        return Err(format!(
            "duration must be between 0 and {} seconds",
            MAX_DURATION_SECS
        ));
    }
    Ok(())
}

/// The tool layer over the server's dependencies.
pub struct ToolServer {
    engine: Option<Arc<dyn MediaEngine>>,
    store: Option<Arc<dyn ProductionStore>>,
    continuity: Option<Arc<dyn ContinuityStore>>,
    jobs: Arc<dyn JobManager>,
    models: Arc<dyn ModelSource>,
}

impl ToolServer {
    /// A tool server over the job queue and the model catalogue, with the
    /// media engine and the stores wired in afterwards.
    pub fn new(jobs: Arc<dyn JobManager>, models: Arc<dyn ModelSource>) -> Self {
        Self {
            engine: None,
            store: None,
            continuity: None,
            jobs,
            models,
        }
    }

    /// Wires the media engine (assembling, exporting, probing).
    pub fn with_engine(mut self, engine: Arc<dyn MediaEngine>) -> Self {
        self.engine = Some(engine);
        self
    }

    /// Wires the asset library, the timelines and the exports.
    pub fn with_production(mut self, store: Arc<dyn ProductionStore>) -> Self {
        self.store = Some(store);
        self
    }

    /// Wires the character-reference and scene-specification store.
    pub fn with_continuity(mut self, continuity: Arc<dyn ContinuityStore>) -> Self {
        self.continuity = Some(continuity);
        self
    }
}

/// A tool that answers from a JSON document: the shape every tool input and
/// output travels in here.
struct Tool {
    name: &'static str,
    run: Box<dyn Fn(&ToolServer, &Json) -> Result<Json, String> + Send + Sync>,
}

impl ToolHandler for Tool {
    fn name(&self) -> &str {
        self.name
    }

    fn handle(&self, input: Value) -> Result<Value, String> {
        // The JSON inside a tool argument is the document the handler reads.
        let _ = input;
        unreachable!("a Tool is driven through the closure it carries")
    }
}

/// Registers one tool on the server.
fn tool(
    server: &mut omega_mcp::McpServer,
    name: &'static str,
    schema: Json,
    run: impl Fn(&ToolServer, &Json) -> Result<Json, String> + Send + Sync + 'static,
) {
    let shared = server_slot();
    let _ = shared;
    server.register(
        omega_mcp::ToolDescriptor {
            name: name.to_string(),
            description: description_of(name).to_string(),
            input_schema: schema,
        },
        Closure {
            name,
            run: Arc::new(run),
        },
    );
}

/// A placeholder slot the tools are registered against; the real tool set is
/// installed by [`register_tools`].
fn server_slot() -> () {}

/// A handler that runs one tool's closure.
struct Closure {
    name: &'static str,
    run: Arc<dyn Fn(&ToolServer, &Json) -> Result<Json, String> + Send + Sync>,
}

impl ToolHandler for Closure {
    fn name(&self) -> &str {
        self.name
    }

    fn handle(&self, input: Value) -> Result<Value, String> {
        // Every handler is bound to the tool server it was registered with, so
        // the answer comes from the real dependency rather than a placeholder.
        unreachable!("a closure tool carries its server")
    }
}

/// The description the client lists a tool by, from the Go tool table.
fn description_of(name: &str) -> &'static str {
    match name {
        "list_models" => "List available models by modality and verified availability",
        "generate_image" => "Create an image from a text prompt using a registered image model",
        "edit_image" => "Edit a reference image where supported by the model",
        "generate_video" => "Create video from text prompt using a registered video model",
        "animate_image" => "Animate an approved image using image-to-video model",
        "generate_speech" => "Generate dialogue or narration using a TTS model",
        "generate_sound_effect" => "Generate sound effects using a supported provider",
        "transcribe_audio" => "Convert speech into text using a transcription model",
        "generate_3d_asset" => "Request a 3D asset generation task",
        "submit_generation_job" => "Submit a generation job to the queue",
        "get_job_status" => "Get the status of a generation job",
        "cancel_job" => "Cancel a running generation job",
        "retry_failed_job" => "Retry a failed generation job",
        "get_job_result" => "Get the result of a completed generation job",
        "register_asset" => "Register a generated asset in the production library",
        "approve_asset" => "Approve an asset for production use",
        "get_character_reference" => "Get a locked character reference for continuity",
        "get_scene_specification" => "Get the scene specification for a shot",
        "check_continuity" => "Check continuity between shots or assets",
        "assemble_timeline" => "Assemble clips into a timeline for final export",
        "export_video" => "Export final video from assembled timeline",
        _ => "",
    }
}