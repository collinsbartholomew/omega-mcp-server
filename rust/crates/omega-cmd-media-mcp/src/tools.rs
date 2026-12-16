//! The Omega MCP tool set: the Rust port of `omega/internal/mcp/tools.go`.
//!
//! Every tool answers from one of the dependencies the server was built with:
//! the production engine, the store trait, the continuity store, the job queue
//! or the model catalogue. A tool whose dependency was not configured says so
//! instead of returning placeholder data, exactly as the Go tools do.

use std::sync::Arc;

use omega_mcp::types::Value;
use omega_mcp::{ToolDescriptor, ToolHandler, json_of, value_of};
use omega_production::{Asset, Export, Timeline};
use omega_settings::json::{self, Json};

use crate::deps::{
    AssetReference, ContinuityStore, EXPORT_FORMATS, ExportSettings, JobManager, JobView,
    MediaEngine, ModelSource, ProductionStore, err_unavailable, is_known_asset_type,
    parse_metadata, string_field,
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

/// One tool's handler: it reads the request document and answers with one.
type Handler = fn(&ToolServer, &Json) -> Result<Json, String>;

/// The boxed closure a registered tool runs.
type Bound = Box<dyn Fn(&Json) -> Result<Json, String> + Send + Sync>;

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

/// A registered tool: its name, its handler and the document schema the client
/// reads, bound to the tool server it answers from.
struct BoundTool {
    name: &'static str,
    run: Bound,
}

impl ToolHandler for BoundTool {
    fn name(&self) -> &str {
        self.name
    }

    fn handle(&self, input: Value) -> Result<Value, String> {
        // The tool's answer travels as JSON in both directions.
        (self.run)(&json_of(&input)).map(|answer| value_of(&answer))
    }
}

/// A tool's input schema: an object with the named string properties, the ones
/// in `required` marked as such.
fn schema(properties: &[(&str, &str)], required: &[&str]) -> Json {
    let fields: Vec<(String, Json)> = properties
        .iter()
        .map(|(name, description)| {
            (
                (*name).to_string(),
                json::object(vec![
                    ("type".to_string(), Json::String("string".to_string())),
                    (
                        "description".to_string(),
                        Json::String((*description).to_string()),
                    ),
                ]),
            )
        })
        .collect();
    json::object(vec![
        ("type".to_string(), Json::String("object".to_string())),
        ("properties".to_string(), Json::Object(fields)),
        (
            "required".to_string(),
            Json::Array(
                required
                    .iter()
                    .map(|name| Json::String((*name).to_string()))
                    .collect(),
            ),
        ),
    ])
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

/// Registers one tool, binding it to the tool server it answers from.
fn register(
    server: &mut omega_mcp::McpServer,
    tools: &Arc<ToolServer>,
    name: &'static str,
    input_schema: Json,
    run: Handler,
) {
    let tools = Arc::clone(tools);
    server.register(
        ToolDescriptor {
            name: name.to_string(),
            description: description_of(name).to_string(),
            input_schema,
        },
        BoundTool {
            name,
            run: Box::new(move |input| run(&tools, input)),
        },
    );
}

/// Registers the whole Omega tool set, the way the Go `RegisterTools` does.
pub fn register_tools(server: &mut omega_mcp::McpServer, tools: Arc<ToolServer>) {
    // Generation tools.
    register(
        server,
        &tools,
        "list_models",
        schema(
            &[
                (
                    "category",
                    "Filter by model category: image, video, audio, 3d",
                ),
                ("approved", "Only return production-approved models"),
            ],
            &[],
        ),
        list_models,
    );
    for (name, run) in [
        ("generate_image", generate_image as Handler),
        ("generate_video", generate_video),
        ("generate_speech", generate_speech),
        ("generate_sound_effect", generate_sound_effect),
        ("generate_3d_asset", generate_3d_asset),
    ] {
        register(
            server,
            &tools,
            name,
            schema(
                &[
                    ("model_id", "ID of the model to use"),
                    ("prompt", "Text description to generate"),
                ],
                &["model_id", "prompt"],
            ),
            run,
        );
    }
    register(
        server,
        &tools,
        "edit_image",
        schema(
            &[
                ("model_id", "ID of the image editing model"),
                ("prompt", "Edit instructions"),
                ("asset_ref", "Reference image asset reference"),
            ],
            &["model_id", "prompt", "asset_ref"],
        ),
        edit_image,
    );
    register(
        server,
        &tools,
        "generate_video",
        schema(
            &[
                ("model_id", "ID of the video generation model"),
                ("prompt", "Text description of the video"),
                ("duration", "Video duration in seconds"),
            ],
            &["model_id", "prompt"],
        ),
        generate_video,
    );
    register(
        server,
        &tools,
        "animate_image",
        schema(
            &[
                ("model_id", "ID of the image-to-video model"),
                ("prompt", "Animation instructions"),
                ("asset_ref", "Reference image asset to animate"),
            ],
            &["model_id", "prompt", "asset_ref"],
        ),
        animate_image,
    );
    register(
        server,
        &tools,
        "transcribe_audio",
        schema(
            &[
                ("model_id", "ID of the transcription model"),
                ("asset_ref", "Audio asset reference to transcribe"),
            ],
            &["model_id", "asset_ref"],
        ),
        transcribe_audio,
    );

    // Job management tools.
    register(
        server,
        &tools,
        "submit_generation_job",
        schema(
            &[
                ("model_id", "ID of the model to use"),
                ("prompt", "Text description to generate"),
                ("idempotency_key", "Key that deduplicates a resubmitted job"),
            ],
            &["model_id", "prompt"],
        ),
        submit_job,
    );
    register(
        server,
        &tools,
        "get_job_status",
        schema(&[("job_id", "The job to read")], &["job_id"]),
        get_job_status,
    );
    register(
        server,
        &tools,
        "cancel_job",
        schema(&[("job_id", "The job to cancel")], &["job_id"]),
        cancel_job,
    );
    register(
        server,
        &tools,
        "retry_failed_job",
        schema(&[("job_id", "The failed job to retry")], &["job_id"]),
        retry_failed_job,
    );
    register(
        server,
        &tools,
        "get_job_result",
        schema(&[("job_id", "The finished job to read")], &["job_id"]),
        get_job_result,
    );

    // Production and asset tools.
    register(
        server,
        &tools,
        "register_asset",
        schema(
            &[
                ("asset_ref", "The asset's storage reference"),
                ("type", "One of image, video, audio, 3d"),
                ("metadata", "Optional JSON metadata"),
            ],
            &["asset_ref", "type"],
        ),
        register_asset,
    );
    register(
        server,
        &tools,
        "approve_asset",
        schema(
            &[
                ("asset_id", "The asset to approve or revoke"),
                ("approved", "True to approve"),
            ],
            &["asset_id"],
        ),
        approve_asset,
    );
    register(
        server,
        &tools,
        "get_character_reference",
        schema(
            &[("character_id", "The character to look up")],
            &["character_id"],
        ),
        get_character_reference,
    );
    register(
        server,
        &tools,
        "get_scene_specification",
        schema(&[("shot_id", "The shot to look up")], &["shot_id"]),
        get_scene_specification,
    );
    register(
        server,
        &tools,
        "check_continuity",
        schema(
            &[
                ("shot_id", "The first shot"),
                ("next_shot_id", "The shot that follows it"),
            ],
            &["shot_id", "next_shot_id"],
        ),
        check_continuity,
    );
    register(
        server,
        &tools,
        "assemble_timeline",
        schema(
            &[("clip_ids", "The assets to assemble, in order")],
            &["clip_ids"],
        ),
        assemble_timeline,
    );
    register(
        server,
        &tools,
        "export_video",
        schema(
            &[
                ("timeline_id", "The timeline to export"),
                ("format", "mp4, mov or mkv"),
            ],
            &["timeline_id"],
        ),
        export_video,
    );
}

// ---------------------------------------------------------------------------
// The generation tools
// ---------------------------------------------------------------------------

fn list_models(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let category = string_field(input, "category").unwrap_or_default();
    let approved_only = string_field(input, "approved").as_deref() == Some("true");
    let entries = tools.models.entries(&category, approved_only);
    let models: Vec<Json> = entries
        .iter()
        .map(|model| {
            json::object(vec![
                ("id".to_string(), Json::String(model.id.clone())),
                ("provider".to_string(), Json::String(model.provider.clone())),
                ("category".to_string(), Json::String(model.category.clone())),
                ("name".to_string(), Json::String(model.name.clone())),
                (
                    "media_type".to_string(),
                    Json::String(model.media_type.clone()),
                ),
                ("approved".to_string(), Json::Bool(model.approved)),
                ("healthy".to_string(), Json::Bool(model.healthy)),
                ("asynchronous".to_string(), Json::Bool(model.asynchronous)),
                (
                    "max_resolution".to_string(),
                    Json::String(model.max_resolution.clone()),
                ),
                (
                    "licensing_notes".to_string(),
                    Json::String(model.licensing_notes.clone()),
                ),
            ])
        })
        .collect();
    Ok(json::object(vec![(
        "models".to_string(),
        Json::Array(models),
    )]))
}

fn generate_image(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let model_id = required(input, "model_id")?;
    let prompt = required(input, "prompt")?;
    validate_generation_input(
        &model_id,
        &prompt,
        number_or(input, "width", 0.0) as i32,
        number_or(input, "height", 0.0) as i32,
        0,
    )?;

    let mut params: Vec<(String, String)> = Vec::new();
    if let Some(width) = input.get("width").and_then(|v| v.as_f64())
        && width > 0.0
    {
        params.push(("width".to_string(), width.to_string()));
    }
    if let Some(height) = input.get("height").and_then(|v| v.as_f64())
        && height > 0.0
    {
        params.push(("height".to_string(), height.to_string()));
    }
    Ok(accepted(tools.jobs.submit(
        &model_id,
        &prompt,
        &params,
        &[],
        "",
    )?))
}

fn edit_image(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let model_id = required(input, "model_id")?;
    let prompt = required(input, "prompt")?;
    let asset_ref = required(input, "asset_ref")?;
    let assets = [AssetReference {
        id: asset_ref,
        r#type: "image".to_string(),
    }];
    Ok(accepted(tools.jobs.submit(
        &model_id,
        &prompt,
        &[],
        &assets,
        "",
    )?))
}

fn generate_video(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let model_id = required(input, "model_id")?;
    let prompt = required(input, "prompt")?;
    let duration = number_or(input, "duration", 0.0) as i32;
    validate_generation_input(&model_id, &prompt, 0, 0, duration)?;

    let mut params: Vec<(String, String)> = Vec::new();
    if duration > 0 {
        params.push(("duration".to_string(), duration.to_string()));
    }
    Ok(accepted(tools.jobs.submit(
        &model_id,
        &prompt,
        &params,
        &[],
        "",
    )?))
}

fn animate_image(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let model_id = required(input, "model_id")?;
    let prompt = required(input, "prompt")?;
    let asset_ref = required(input, "asset_ref")?;
    let assets = [AssetReference {
        id: asset_ref,
        r#type: "image".to_string(),
    }];
    Ok(accepted(tools.jobs.submit(
        &model_id,
        &prompt,
        &[],
        &assets,
        "",
    )?))
}

fn generate_speech(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let model_id = required(input, "model_id")?;
    let text = required(input, "prompt")?;
    validate_generation_input(&model_id, &text, 0, 0, 0)?;

    let mut params: Vec<(String, String)> = Vec::new();
    if let Some(voice_ref) = string_field(input, "voice_ref") {
        params.push(("voice_reference".to_string(), voice_ref));
    }
    Ok(accepted(tools.jobs.submit(
        &model_id,
        &text,
        &params,
        &[],
        "",
    )?))
}

fn generate_sound_effect(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let model_id = required(input, "model_id")?;
    let prompt = required(input, "prompt")?;
    validate_generation_input(&model_id, &prompt, 0, 0, 0)?;
    Ok(accepted(tools.jobs.submit(
        &model_id,
        &prompt,
        &[],
        &[],
        "",
    )?))
}

fn generate_3d_asset(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let model_id = required(input, "model_id")?;
    let prompt = required(input, "prompt")?;
    validate_generation_input(&model_id, &prompt, 0, 0, 0)?;
    Ok(accepted(tools.jobs.submit(
        &model_id,
        &prompt,
        &[],
        &[],
        "",
    )?))
}

fn transcribe_audio(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let model_id = required(input, "model_id")?;
    let asset_ref = required(input, "asset_ref")?;
    let assets = [AssetReference {
        id: asset_ref,
        r#type: "audio".to_string(),
    }];
    Ok(accepted(tools.jobs.submit(
        &model_id,
        "",
        &[],
        &assets,
        "",
    )?))
}

// ---------------------------------------------------------------------------
// The job management tools
// ---------------------------------------------------------------------------

fn submit_job(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let model_id = required(input, "model_id")?;
    let prompt = required(input, "prompt")?;
    let idempotency_key = string_field(input, "idempotency_key").unwrap_or_default();
    Ok(accepted(tools.jobs.submit(
        &model_id,
        &prompt,
        &[],
        &[],
        &idempotency_key,
    )?))
}

fn get_job_status(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let job_id = required(input, "job_id")?;
    job_answer(&tools.jobs.get_status(&job_id)?)
}

fn cancel_job(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let job_id = required(input, "job_id")?;
    tools.jobs.cancel(&job_id)?;
    Ok(json::object(vec![
        ("job_id".to_string(), Json::String(job_id)),
        ("status".to_string(), Json::String("cancelled".to_string())),
    ]))
}

fn retry_failed_job(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let job_id = required(input, "job_id")?;
    Ok(accepted(tools.jobs.retry(&job_id)?))
}

fn get_job_result(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let job_id = required(input, "job_id")?;
    let result = tools.jobs.get_result(&job_id)?;
    Ok(json::object(vec![
        ("job_id".to_string(), Json::String(result.job_id)),
        ("status".to_string(), Json::String(result.status)),
        (
            "asset_ref".to_string(),
            Json::String(result.asset_ref.clone()),
        ),
        // The storage layer, not the queue, knows the public URL.
        ("media_url".to_string(), Json::String(String::new())),
    ]))
}

// ---------------------------------------------------------------------------
// The production tools
// ---------------------------------------------------------------------------

fn register_asset(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let asset_ref = required(input, "asset_ref")?;
    let asset_type = string_field(input, "type").unwrap_or_default();
    let asset_type = asset_type.trim().to_lowercase();
    if !is_known_asset_type(&asset_type) {
        return Err(format!(
            "type must be one of image, video, audio, 3d (got {:?})",
            asset_type
        ));
    }
    let Some(store) = &tools.store else {
        return Err(err_unavailable("register_asset", "the asset library"));
    };

    let mut asset = Asset {
        id: String::new(),
        r#type: asset_type,
        mime_type: String::new(),
        uri: asset_ref.clone(),
        size_bytes: 0,
        duration_sec: 0.0,
        metadata: parse_metadata(&string_field(input, "metadata").unwrap_or_default())
            .into_iter()
            .map(|(key, value)| {
                let text = match value {
                    Json::String(text) => text,
                    other => omega_settings::json::marshal_compact(&other),
                };
                (key, text)
            })
            .collect(),
        approved: true,
    };

    // Record what the file on disk actually is. An asset whose bytes are not
    // here yet is still registered; it just carries no size or duration.
    if let Some(engine) = &tools.engine
        && let Ok(path) = omega_production::get_asset_path(&asset_ref)
    {
        if let Ok(meta) = std::fs::metadata(&path) {
            asset.size_bytes = meta.len() as i64;
        }
        if let Ok(info) = engine.get_media_info(&path)
            && let Ok(spec) = omega_production::media_spec(&info)
        {
            asset.duration_sec = spec.duration_sec;
        }
    }

    let asset_id = store.register_asset(asset)?;
    Ok(json::object(vec![(
        "asset_id".to_string(),
        Json::String(asset_id),
    )]))
}

fn approve_asset(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let asset_id = required(input, "asset_id")?;
    let approved = string_field(input, "approved").as_deref() == Some("true");
    let Some(store) = &tools.store else {
        return Err(err_unavailable("approve_asset", "the asset library"));
    };
    store.set_asset_approved(&asset_id, approved)?;
    Ok(json::object(vec![
        ("asset_id".to_string(), Json::String(asset_id)),
        ("approved".to_string(), Json::Bool(approved)),
    ]))
}

fn get_character_reference(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let character_id = required(input, "character_id")?;
    let Some(continuity) = &tools.continuity else {
        return Err(err_unavailable(
            "get_character_reference",
            "the character references",
        ));
    };
    let reference = continuity.get_character_reference(&character_id)?;
    Ok(json::object(vec![
        (
            "character_id".to_string(),
            Json::String(reference.id.clone()),
        ),
        // The reference is the locked record itself, serialised so the caller
        // gets every field the pipeline has to match, not a paraphrase.
        (
            "reference".to_string(),
            Json::String(json::marshal_compact(&character_reference(&reference))),
        ),
    ]))
}

fn get_scene_specification(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let shot_id = required(input, "shot_id")?;
    let Some(continuity) = &tools.continuity else {
        return Err(err_unavailable(
            "get_scene_specification",
            "the scene specifications",
        ));
    };
    let spec = continuity.get_scene_spec(&shot_id)?;
    Ok(json::object(vec![
        ("shot_id".to_string(), Json::String(spec.shot_id.clone())),
        (
            "specification".to_string(),
            Json::String(json::marshal_compact(&scene_spec(&spec))),
        ),
    ]))
}

fn check_continuity(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let shot_id = required(input, "shot_id")?;
    let next_shot_id = required(input, "next_shot_id")?;
    let Some(continuity) = &tools.continuity else {
        return Err(err_unavailable(
            "check_continuity",
            "the scene specifications",
        ));
    };
    let result = continuity.check_continuity(&shot_id, &next_shot_id)?;
    Ok(json::object(vec![
        ("shot_id".to_string(), Json::String(result.shot_id)),
        (
            "next_shot_id".to_string(),
            Json::String(result.next_shot_id),
        ),
        ("consistent".to_string(), Json::Bool(result.consistent)),
        (
            "issues".to_string(),
            Json::Array(result.issues.into_iter().map(Json::String).collect()),
        ),
    ]))
}

fn assemble_timeline(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let Some(clip_ids) = array_field(input, "clip_ids") else {
        return Err("clip_ids is required: a timeline needs at least one clip".to_string());
    };
    if clip_ids.is_empty() {
        return Err("clip_ids is required: a timeline needs at least one clip".to_string());
    }
    let ids: Vec<String> = clip_ids
        .iter()
        .filter_map(|value| value.as_str().map(str::to_string))
        .collect();
    if ids.is_empty() {
        return Err("clip_ids must be asset ids".to_string());
    }
    let Some(store) = &tools.store else {
        return Err(err_unavailable("assemble_timeline", "the asset library"));
    };
    let Some(engine) = &tools.engine else {
        return Err(err_unavailable("assemble_timeline", "ffmpeg"));
    };

    // The store resolves every id to a video asset and keeps the requested
    // order, so a clip that is missing or is not video fails here rather than
    // being dropped from the render.
    let mut clips = store.video_clips(&ids)?;
    for (i, clip) in clips.iter_mut().enumerate() {
        clip.order_index = i as i32;
    }

    let mut timeline = Timeline {
        id: String::new(),
        name: "assembled timeline".to_string(),
        clips,
    };
    store.create_timeline(&mut timeline)?;

    let output = omega_production::generated_path("assemblies", &timeline.id, "mp4")
        .map_err(|err| err.to_string())?;
    if let Err(err) = engine.assemble_timeline(&timeline, &output) {
        let _ = store.set_timeline_status(&timeline.id, "failed");
        return Err(format!("assembling timeline: {}", err));
    }
    store.set_timeline_status(&timeline.id, "assembled")?;

    Ok(json::object(vec![
        ("timeline_id".to_string(), Json::String(timeline.id)),
        ("status".to_string(), Json::String("assembled".to_string())),
    ]))
}

fn export_video(tools: &ToolServer, input: &Json) -> Result<Json, String> {
    let timeline_id = required(input, "timeline_id")?;
    let Some(store) = &tools.store else {
        return Err(err_unavailable("export_video", "the timeline store"));
    };
    let Some(engine) = &tools.engine else {
        return Err(err_unavailable("export_video", "ffmpeg"));
    };

    let format = string_field(input, "format")
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let format = if format.is_empty() {
        "mp4".to_string()
    } else {
        format
    };
    if !EXPORT_FORMATS.contains(&format.as_str()) {
        return Err(format!(
            "unsupported export format {:?}: the exporter produces mp4, mov or mkv",
            input.get("format").and_then(Json::as_str).unwrap_or("")
        ));
    }

    let timeline = store.get_timeline(&timeline_id)?;
    let export_id = crate::deps::new_id("export");
    let output = omega_production::generated_path("exports", &export_id, &format)
        .map_err(|err| err.to_string())?;

    let mut export = Export {
        id: export_id.clone(),
        timeline_id: timeline.id.clone(),
        format: format.to_string(),
        status: "pending".to_string(),
        download_url: String::new(),
    };
    store.record_export(&export)?;

    if let Err(err) = engine.export_video(
        &timeline,
        ExportSettings {
            format: format.to_string(),
            ..Default::default()
        },
        &output,
    ) {
        export.status = "failed".to_string();
        let _ = store.record_export(&export);
        return Err(format!("exporting timeline {}: {}", timeline.id, err));
    }

    export.status = "completed".to_string();
    export.download_url = output.clone();
    store.record_export(&export)?;

    Ok(json::object(vec![
        ("export_id".to_string(), Json::String(export_id)),
        ("status".to_string(), Json::String("completed".to_string())),
        ("download_url".to_string(), Json::String(output)),
    ]))
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Reads a required string field out of a tool input.
fn required(input: &Json, key: &str) -> Result<String, String> {
    match input.get(key).and_then(Json::as_str) {
        Some(value) if !value.is_empty() => Ok(value.to_string()),
        _ => Err(format!("{} is required", key)),
    }
}

/// Reads a numeric field, defaulting when it is absent or not a number.
fn number_or(input: &Json, key: &str, default: f64) -> f64 {
    input.get(key).and_then(|v| v.as_f64()).unwrap_or(default)
}

/// Reads a JSON array field out of a tool input.
fn array_field<'a>(input: &'a Json, key: &str) -> Option<&'a Vec<Json>> {
    match input.get(key) {
        Some(Json::Array(items)) => Some(items),
        _ => None,
    }
}

/// The answer a queued job reports.
fn accepted(job: JobView) -> Json {
    json::object(vec![
        ("job_id".to_string(), Json::String(job.id)),
        ("status".to_string(), Json::String(job.status)),
    ])
}

/// The answer a job status reports, with the error when it has one.
fn job_answer(job: &JobView) -> Result<Json, String> {
    let mut fields = vec![
        ("job_id".to_string(), Json::String(job.id.clone())),
        ("status".to_string(), Json::String(job.status.clone())),
    ];
    if !job.error.is_empty() {
        fields.push(("error".to_string(), Json::String(job.error.clone())));
    }
    Ok(json::object(fields))
}

/// A character reference as the JSON document the tool hands over.
fn character_reference(reference: &omega_continuity::CharacterRef) -> Json {
    json::object(vec![
        ("id".to_string(), Json::String(reference.id.clone())),
        ("name".to_string(), Json::String(reference.name.clone())),
        (
            "description".to_string(),
            Json::String(reference.description.clone()),
        ),
        (
            "face_description".to_string(),
            Json::String(reference.face_description.clone()),
        ),
        (
            "hair_description".to_string(),
            Json::String(reference.hair_description.clone()),
        ),
        (
            "body_proportions".to_string(),
            Json::String(reference.body_proportions.clone()),
        ),
        (
            "age_appearance".to_string(),
            Json::String(reference.age_appearance.clone()),
        ),
        (
            "clothing".to_string(),
            Json::String(reference.clothing.clone()),
        ),
        ("locked".to_string(), Json::Bool(reference.locked)),
        (
            "version".to_string(),
            Json::Number(reference.version.to_string()),
        ),
    ])
}

/// A scene specification as the JSON document the tool hands over.
fn scene_spec(spec: &omega_continuity::SceneSpec) -> Json {
    json::object(vec![
        ("id".to_string(), Json::String(spec.id.clone())),
        ("shot_id".to_string(), Json::String(spec.shot_id.clone())),
        (
            "start_state".to_string(),
            Json::String(spec.start_state.clone()),
        ),
        (
            "end_state".to_string(),
            Json::String(spec.end_state.clone()),
        ),
        (
            "camera_position".to_string(),
            Json::String(spec.camera_position.clone()),
        ),
        ("motion".to_string(), Json::String(spec.motion.clone())),
        (
            "continuity_req".to_string(),
            Json::String(spec.continuity_req.clone()),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::{ContinuityStoreImpl, JobStore, ModelCatalog};
    use omega_production::{Assembler, InMemoryStore};
    use std::collections::HashMap;
    use std::sync::Arc;

    fn document(text: &str) -> Json {
        omega_settings::json::parse(text.as_bytes()).expect("a valid document")
    }

    /// A tool server over every dependency, the way the binary wires it.
    fn server(continuity: Arc<dyn ContinuityStore>) -> ToolServer {
        ToolServer::new(JobStore::new().shared(), ModelCatalog::empty().shared())
            .with_engine(Arc::new(Assembler::new()))
            .with_production(Arc::new(InMemoryStore::new()))
            .with_continuity(continuity)
    }

    fn with_continuity() -> (ToolServer, Arc<ContinuityStoreImpl>) {
        let continuity = Arc::new(ContinuityStoreImpl::in_memory());
        let tools = server(Arc::clone(&continuity) as Arc<dyn ContinuityStore>);
        (tools, continuity)
    }

    /// Registers a video asset the clips can be resolved from.
    fn asset(store: &InMemoryStore, id: &str) -> String {
        store
            .register_asset(Asset {
                id: id.to_string(),
                r#type: "video".to_string(),
                mime_type: String::new(),
                uri: format!("clip-{}.mp4", id),
                size_bytes: 1,
                duration_sec: 1.0,
                metadata: HashMap::new(),
                approved: true,
            })
            .expect("the asset registers")
    }

    #[test]
    fn the_tool_set_covers_every_tool_the_go_server_registers() {
        let (tools, _) = with_continuity();
        let mut mcp = omega_mcp::McpServer::new(
            omega_mcp::Implementation::new("omega-media-mcp", "1.0.0"),
            30_000,
        );
        register_tools(&mut mcp, Arc::new(tools));

        let listed = mcp.tools();
        let names: Vec<&str> = listed.iter().map(|tool| tool.name.as_str()).collect();
        for expected in [
            "list_models",
            "generate_image",
            "edit_image",
            "generate_video",
            "animate_image",
            "generate_speech",
            "generate_sound_effect",
            "transcribe_audio",
            "generate_3d_asset",
            "submit_generation_job",
            "get_job_status",
            "cancel_job",
            "retry_failed_job",
            "get_job_result",
            "register_asset",
            "approve_asset",
            "get_character_reference",
            "get_scene_specification",
            "check_continuity",
            "assemble_timeline",
            "export_video",
        ] {
            assert!(names.contains(&expected), "{} is not registered", expected);
        }
    }

    #[test]
    fn a_tool_reports_a_missing_required_field() {
        let (tools, _) = with_continuity();
        let err = register_asset(&tools, &document(r#"{"type":"video"}"#))
            .expect_err("an asset reference is required");
        assert!(err.contains("asset_ref is required"), "{}", err);

        let err = register_asset(&tools, &document(r#"{"asset_ref":"a.mp4","type":"nope"}"#))
            .expect_err("an unknown type is refused");
        assert!(err.contains("type must be one of"), "{}", err);
    }

    #[test]
    fn register_asset_records_the_asset_and_reports_its_id() {
        let (tools, _) = with_continuity();
        let answer = register_asset(
            &tools,
            &document(
                r#"{"asset_ref":"clip-1.mp4","type":"video","metadata":"{\"source\":\"test\"}"}"#,
            ),
        )
        .expect("the asset registers");
        let asset_id = answer.get("asset_id").and_then(Json::as_str).unwrap_or("");
        assert!(asset_id.starts_with("asset_"), "{}", asset_id);
    }

    #[test]
    fn approve_asset_answers_with_the_verdict_it_reached() {
        let (tools, _) = with_continuity();
        let id = register_asset(
            &tools,
            &document(r#"{"asset_ref":"clip-2.mp4","type":"video"}"#),
        )
        .expect("the asset registers");
        let id = id
            .get("asset_id")
            .and_then(Json::as_str)
            .unwrap()
            .to_string();
        let answer = approve_asset(
            &tools,
            &document(&format!(r#"{{"asset_id":"{}","approved":"true"}}"#, id)),
        )
        .expect("the asset is approved");
        assert_eq!(
            answer.get("approved"),
            Some(&Json::Bool(true)),
            "{:?}",
            answer
        );

        let err = approve_asset(
            &tools,
            &document(r#"{"asset_id":"nope","approved":"true"}"#),
        )
        .expect_err("a missing asset fails");
        assert!(err.contains("not found"), "{}", err);
    }

    #[test]
    fn assemble_timeline_answers_from_the_store_and_the_engine() {
        let (tools, continuity) = with_continuity();
        // The store the tools answer from: the same one the tool server holds.
        let store = Arc::new(InMemoryStore::new());
        let tool_server = ToolServer::new(JobStore::new().shared(), ModelCatalog::empty().shared())
            .with_engine(Arc::new(Assembler::new()))
            .with_production(Arc::clone(&store) as Arc<dyn ProductionStore>)
            .with_continuity(Arc::clone(&continuity) as Arc<dyn ContinuityStore>);
        let first = asset(&store, "one");
        let second = asset(&store, "two");

        let err = assemble_timeline(&tool_server, &document(r#"{"clip_ids":[]}"#))
            .expect_err("an empty clip list is refused");
        assert!(err.contains("at least one clip"), "{}", err);

        let err = assemble_timeline(&tool_server, &document(r#"{"clip_ids":["missing"]}"#))
            .expect_err("a clip that is not a registered asset fails");
        assert!(err.contains("not found"), "{}", err);

        // The ids resolve; the encode itself needs ffmpeg, and a machine
        // without it gets the failure from the engine rather than a fake id.
        let answer = assemble_timeline(
            &tool_server,
            &document(&format!(r#"{{"clip_ids":["{}","{}"]}}"#, first, second)),
        );
        match answer {
            Ok(answer) => {
                let timeline_id = answer
                    .get("timeline_id")
                    .and_then(Json::as_str)
                    .unwrap_or("");
                assert!(timeline_id.starts_with("tl_"), "{}", timeline_id);
                assert_eq!(
                    answer.get("status"),
                    Some(&Json::String("assembled".to_string()))
                );
            }
            Err(err) => {
                // Without ffmpeg the engine says so; the timeline was still
                // created and marked failed.
                assert!(err.contains("assembling timeline"), "{}", err);
            }
        }
        let _ = tools;
    }

    #[test]
    fn export_video_refuses_a_format_the_exporter_does_not_produce() {
        let (tools, _) = with_continuity();
        let err = export_video(
            &tools,
            &document(r#"{"timeline_id":"tl_1","format":"avi"}"#),
        )
        .expect_err("an unsupported container is refused");
        assert!(err.contains("unsupported export format"), "{}", err);
        assert!(err.contains("mp4, mov or mkv"), "{}", err);
    }

    #[test]
    fn export_video_reports_a_timeline_that_is_not_there() {
        let (tools, _) = with_continuity();
        let err = export_video(&tools, &document(r#"{"timeline_id":"tl_missing"}"#))
            .expect_err("a missing timeline fails");
        assert!(err.contains("not found"), "{}", err);
    }

    #[test]
    fn a_tool_without_its_dependency_says_so_rather_than_guessing() {
        // No continuity store wired: the tools report that the data is not
        // configured instead of returning placeholder data.
        let tools = ToolServer::new(JobStore::new().shared(), ModelCatalog::empty().shared());
        let err = get_character_reference(&tools, &document(r#"{"character_id":"hero"}"#))
            .expect_err("no continuity store means no reference");
        assert!(
            err.contains("get_character_reference needs the character references"),
            "{}",
            err
        );

        let err = assemble_timeline(&tools, &document(r#"{"clip_ids":["one"]}"#))
            .expect_err("no store means no timeline");
        assert!(
            err.contains("assemble_timeline needs the asset library"),
            "{}",
            err
        );

        let err = export_video(
            &tools,
            &document(r#"{"timeline_id":"tl_1","format":"mp4"}"#),
        )
        .expect_err("no store means no export");
        assert!(
            err.contains("export_video needs the timeline store"),
            "{}",
            err
        );
    }

    #[test]
    fn the_continuity_tools_answer_from_the_store() {
        let (tools, continuity) = with_continuity();
        continuity
            .manager
            .lock()
            .unwrap()
            .create_character_reference(&omega_continuity::CharacterRef {
                id: "hero".to_string(),
                name: "Ada".to_string(),
                locked: true,
                version: 1,
                ..Default::default()
            })
            .expect("the reference is created");

        let answer = get_character_reference(&tools, &document(r#"{"character_id":"hero"}"#))
            .expect("the reference answers");
        let reference = answer.get("reference").and_then(Json::as_str).unwrap_or("");
        assert!(reference.contains("\"id\":\"hero\""), "{}", reference);

        let err = get_character_reference(&tools, &document(r#"{"character_id":"nobody"}"#))
            .expect_err("a missing reference fails");
        assert!(err.contains("not found"), "{}", err);
    }

    #[test]
    fn the_job_tools_answer_from_the_queue() {
        let (tools, _) = with_continuity();
        let answer = submit_job(
            &tools,
            &document(r#"{"model_id":"nvidia.flux.1-dev","prompt":"a lighthouse"}"#),
        )
        .expect("the job is queued");
        let job_id = answer
            .get("job_id")
            .and_then(Json::as_str)
            .unwrap()
            .to_string();

        let status = get_job_status(&tools, &document(&format!(r#"{{"job_id":"{}"}}"#, job_id)))
            .expect("the status answers");
        assert!(
            !status
                .get("status")
                .and_then(Json::as_str)
                .unwrap_or("")
                .is_empty(),
            "{:?}",
            status
        );

        let cancelled = cancel_job(&tools, &document(&format!(r#"{{"job_id":"{}"}}"#, job_id)))
            .expect("the job cancels");
        assert_eq!(
            cancelled.get("status"),
            Some(&Json::String("cancelled".to_string()))
        );

        let err = get_job_status(&tools, &document(r#"{"job_id":"job_missing"}"#))
            .expect_err("a missing job fails");
        assert!(err.contains("not found"), "{}", err);
    }

    #[test]
    fn the_generation_tools_validate_their_input() {
        let (tools, _) = with_continuity();
        let err = generate_image(&tools, &document(r#"{"model_id":"m","prompt":""}"#))
            .expect_err("a prompt is required");
        assert!(err.contains("prompt is required"), "{}", err);

        let err = generate_video(
            &tools,
            &document(r#"{"model_id":"m","prompt":"a scene","duration":9000}"#),
        )
        .expect_err("a duration beyond the limit is refused");
        assert!(err.contains("duration must be between"), "{}", err);

        let long = "x".repeat(MAX_PROMPT_LENGTH + 1);
        let err = generate_speech(
            &tools,
            &document(&format!(r#"{{"model_id":"m","prompt":"{}"}}"#, long)),
        )
        .expect_err("an over-long prompt is refused");
        assert!(err.contains("maximum length"), "{}", err);
    }

    #[test]
    fn the_model_catalogue_lists_the_models_it_was_loaded_with() {
        let catalog = ModelCatalog::load("configs/models.json");
        let tools = ToolServer::new(JobStore::new().shared(), catalog.shared());
        let answer = list_models(&tools, &document(r#"{}"#)).expect("the catalogue answers");
        // An absent document is an empty catalogue, not a failure.
        assert!(answer.get("models").is_some(), "{:?}", answer);

        let filtered = list_models(&tools, &document(r#"{"category":"image"}"#))
            .expect("a category filter answers");
        for model in match filtered.get("models") {
            Some(Json::Array(items)) => items.clone(),
            _ => Vec::new(),
        } {
            assert_eq!(
                model.get("category"),
                Some(&Json::String("image".to_string()))
            );
        }
    }

    #[test]
    fn a_tool_answer_is_json_the_transport_can_send() {
        let (tools, continuity) = with_continuity();
        continuity
            .manager
            .lock()
            .unwrap()
            .create_character_reference(&omega_continuity::CharacterRef {
                id: "hero".to_string(),
                name: "Ada".to_string(),
                ..Default::default()
            })
            .expect("the reference is created");
        let answer = get_character_reference(&tools, &document(r#"{"character_id":"hero"}"#))
            .expect("the reference answers");
        // The sanitising middleware re-encodes this document, so it has to be
        // valid JSON on its own.
        let frame = omega_settings::json::marshal_compact(&answer);
        assert!(frame.starts_with('{') && frame.ends_with('}'), "{}", frame);
    }
}
