package mcp

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"strings"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	"omega/internal/jobs"
	"omega/internal/production"
	"omega/internal/providers/adapters"
	"omega/internal/providers/registry"
	"omega/internal/quality"
)

const (
	maxPromptLength = 100_000
	maxDimension    = 8192
	maxDurationSecs = 300
)

// validateGenerationInput validates common generation parameters against limits.
func validateGenerationInput(modelID, prompt string, width, height, duration int) error {
	if modelID == "" {
		return fmt.Errorf("model_id is required")
	}
	if prompt == "" {
		return fmt.Errorf("prompt is required")
	}
	if len(prompt) > maxPromptLength {
		return fmt.Errorf("prompt exceeds maximum length of %d characters", maxPromptLength)
	}
	if width < 0 || width > maxDimension {
		return fmt.Errorf("width must be between 0 and %d", maxDimension)
	}
	if height < 0 || height > maxDimension {
		return fmt.Errorf("height must be between 0 and %d", maxDimension)
	}
	if duration < 0 || duration > maxDurationSecs {
		return fmt.Errorf("duration must be between 0 and %d seconds", maxDurationSecs)
	}
	return nil
}

// notImplementedError returns a clear error for unimplemented tools.
func notImplementedError(tool string) error {
	return fmt.Errorf("%s is not yet implemented", tool)
}

// ToolServer wraps the MCP server with Omega business logic
type ToolServer struct {
	orchestrator jobs.JobManager
	registry     *registry.Registry
	// media runs the ffmpeg work; the store and continuity manager are the
	// database-backed APIs the production tools answer from. They are optional
	// because the server also runs without persistence: a tool that cannot
	// reach them says so instead of returning placeholder data.
	media      MediaEngine
	store      ProductionStore
	continuity ContinuityStore
}

func NewToolServer(orch jobs.JobManager, reg *registry.Registry) *ToolServer {
	return &ToolServer{
		orchestrator: orch,
		registry:     reg,
		media:        production.NewAssembler(),
	}
}

// WithEngine replaces the media engine (assembling, exporting, probing).
func (s *ToolServer) WithEngine(engine MediaEngine) *ToolServer {
	s.media = engine
	return s
}

// WithProduction wires the asset/timeline/export store.
func (s *ToolServer) WithProduction(store ProductionStore) *ToolServer {
	s.store = store
	return s
}

// WithContinuity wires the character-reference and scene-specification store.
func (s *ToolServer) WithContinuity(store ContinuityStore) *ToolServer {
	s.continuity = store
	return s
}

// RegisterTools registers all Omega production MCP tools
func (s *ToolServer) RegisterTools(server *mcp.Server) {
	// Generation tools
	mcp.AddTool(server, &mcp.Tool{
		Name:        "list_models",
		Description: "List available models by modality and verified availability",
	}, s.ListModels)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "generate_image",
		Description: "Create an image from a text prompt using a registered image model",
	}, s.GenerateImage)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "edit_image",
		Description: "Edit a reference image where supported by the model",
	}, s.EditImage)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "generate_video",
		Description: "Create video from text prompt using a registered video model",
	}, s.GenerateVideo)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "animate_image",
		Description: "Animate an approved image using image-to-video model",
	}, s.AnimateImage)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "generate_speech",
		Description: "Generate dialogue or narration using a TTS model",
	}, s.GenerateSpeech)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "generate_sound_effect",
		Description: "Generate sound effects using a supported provider",
	}, s.GenerateSoundEffect)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "transcribe_audio",
		Description: "Convert speech into text using a transcription model",
	}, s.TranscribeAudio)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "generate_3d_asset",
		Description: "Request a 3D asset generation task",
	}, s.Generate3DAsset)

	// Job management tools
	mcp.AddTool(server, &mcp.Tool{
		Name:        "submit_generation_job",
		Description: "Submit a generation job to the queue",
	}, s.SubmitJob)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "get_job_status",
		Description: "Get the status of a generation job",
	}, s.GetJobStatus)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "cancel_job",
		Description: "Cancel a running generation job",
	}, s.CancelJob)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "retry_failed_job",
		Description: "Retry a failed generation job",
	}, s.RetryFailedJob)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "get_job_result",
		Description: "Get the result of a completed generation job",
	}, s.GetJobResult)

	// Production and asset tools
	mcp.AddTool(server, &mcp.Tool{
		Name:        "register_asset",
		Description: "Register a generated asset in the production library",
	}, s.RegisterAsset)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "approve_asset",
		Description: "Approve an asset for production use",
	}, s.ApproveAsset)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "get_character_reference",
		Description: "Get a locked character reference for continuity",
	}, s.GetCharacterReference)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "get_scene_specification",
		Description: "Get the scene specification for a shot",
	}, s.GetSceneSpecification)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "check_continuity",
		Description: "Check continuity between shots or assets",
	}, s.CheckContinuity)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "assemble_timeline",
		Description: "Assemble clips into a timeline for final export",
	}, s.AssembleTimeline)

	mcp.AddTool(server, &mcp.Tool{
		Name:        "export_video",
		Description: "Export final video from assembled timeline",
	}, s.ExportVideo)
}

// Input/Output types for each tool

type ListModelsInput struct {
	Category string `json:"category,omitempty" jsonschema:"Filter by model category: image, video, audio, 3d"`
	Approved bool   `json:"approved,omitempty" jsonschema:"Only return production-approved models"`
}

type ListModelsOutput struct {
	Models []registry.ModelEntry `json:"models"`
}

func (s *ToolServer) ListModels(ctx context.Context, req *mcp.CallToolRequest, input ListModelsInput) (*mcp.CallToolResult, ListModelsOutput, error) {
	var models []registry.ModelEntry
	if input.Category != "" {
		cat := registry.ModelCategory(input.Category)
		for _, m := range s.registry.ListByCategory(cat) {
			if !input.Approved || m.Production.Approved {
				models = append(models, *m)
			}
		}
	} else {
		for _, m := range s.registry.Models {
			if !input.Approved || m.Production.Approved {
				models = append(models, *m)
			}
		}
	}
	return nil, ListModelsOutput{Models: models}, nil
}

type GenerateImageInput struct {
	ModelID string `json:"model_id" jsonschema:"ID of the image generation model to use"`
	Prompt  string `json:"prompt" jsonschema:"Text description of the image to generate"`
	Width   int    `json:"width,omitempty" jsonschema:"Image width in pixels"`
	Height  int    `json:"height,omitempty" jsonschema:"Image height in pixels"`
}

type GenerateImageOutput struct {
	JobID    string `json:"job_id"`
	Status   string `json:"status"`
	AssetRef string `json:"asset_ref"`
}

func (s *ToolServer) GenerateImage(ctx context.Context, req *mcp.CallToolRequest, input GenerateImageInput) (*mcp.CallToolResult, GenerateImageOutput, error) {
	if err := validateGenerationInput(input.ModelID, input.Prompt, input.Width, input.Height, 0); err != nil {
		return nil, GenerateImageOutput{}, err
	}
	params := map[string]interface{}{}
	if input.Width > 0 {
		params["width"] = input.Width
	}
	if input.Height > 0 {
		params["height"] = input.Height
	}

	job, err := s.orchestrator.Submit(ctx, &adapters.GenerationRequest{
		ModelID: input.ModelID,
		Prompt:  input.Prompt,
		Params:  params,
	})
	if err != nil {
		return nil, GenerateImageOutput{}, err
	}

	return nil, GenerateImageOutput{
		JobID:    job.ID,
		Status:   string(job.Status),
		AssetRef: "", // Will be populated when job completes
	}, nil
}

type EditImageInput struct {
	ModelID  string `json:"model_id" jsonschema:"ID of the image editing model"`
	Prompt   string `json:"prompt" jsonschema:"Edit instructions"`
	AssetRef string `json:"asset_ref" jsonschema:"Reference image asset reference"`
}

type EditImageOutput struct {
	JobID    string `json:"job_id"`
	Status   string `json:"status"`
	AssetRef string `json:"asset_ref"`
}

func (s *ToolServer) EditImage(ctx context.Context, req *mcp.CallToolRequest, input EditImageInput) (*mcp.CallToolResult, EditImageOutput, error) {
	if input.ModelID == "" {
		return nil, EditImageOutput{}, fmt.Errorf("model_id is required")
	}
	if input.Prompt == "" {
		return nil, EditImageOutput{}, fmt.Errorf("prompt is required")
	}
	if input.AssetRef == "" {
		return nil, EditImageOutput{}, fmt.Errorf("asset_ref is required")
	}
	job, err := s.orchestrator.Submit(ctx, &adapters.GenerationRequest{
		ModelID: input.ModelID,
		Prompt:  input.Prompt,
		Assets:  []adapters.AssetReference{{ID: input.AssetRef, Type: "image"}},
	})
	if err != nil {
		return nil, EditImageOutput{}, err
	}
	return nil, EditImageOutput{JobID: job.ID, Status: string(job.Status)}, nil
}

type GenerateVideoInput struct {
	ModelID  string `json:"model_id" jsonschema:"ID of the video generation model"`
	Prompt   string `json:"prompt" jsonschema:"Text description of the video"`
	Duration int    `json:"duration,omitempty" jsonschema:"Video duration in seconds"`
}

type GenerateVideoOutput struct {
	JobID    string `json:"job_id"`
	Status   string `json:"status"`
	AssetRef string `json:"asset_ref"`
}

func (s *ToolServer) GenerateVideo(ctx context.Context, req *mcp.CallToolRequest, input GenerateVideoInput) (*mcp.CallToolResult, GenerateVideoOutput, error) {
	if err := validateGenerationInput(input.ModelID, input.Prompt, 0, 0, input.Duration); err != nil {
		return nil, GenerateVideoOutput{}, err
	}
	params := map[string]interface{}{}
	if input.Duration > 0 {
		params["duration"] = input.Duration
	}
	job, err := s.orchestrator.Submit(ctx, &adapters.GenerationRequest{
		ModelID: input.ModelID,
		Prompt:  input.Prompt,
		Params:  params,
	})
	if err != nil {
		return nil, GenerateVideoOutput{}, err
	}
	return nil, GenerateVideoOutput{JobID: job.ID, Status: string(job.Status)}, nil
}

type AnimateImageInput struct {
	ModelID  string `json:"model_id" jsonschema:"ID of the image-to-video model"`
	Prompt   string `json:"prompt" jsonschema:"Animation instructions"`
	AssetRef string `json:"asset_ref" jsonschema:"Reference image asset to animate"`
}

type AnimateImageOutput struct {
	JobID  string `json:"job_id"`
	Status string `json:"status"`
}

func (s *ToolServer) AnimateImage(ctx context.Context, req *mcp.CallToolRequest, input AnimateImageInput) (*mcp.CallToolResult, AnimateImageOutput, error) {
	if input.ModelID == "" {
		return nil, AnimateImageOutput{}, fmt.Errorf("model_id is required")
	}
	if input.Prompt == "" {
		return nil, AnimateImageOutput{}, fmt.Errorf("prompt is required")
	}
	if input.AssetRef == "" {
		return nil, AnimateImageOutput{}, fmt.Errorf("asset_ref is required")
	}
	job, err := s.orchestrator.Submit(ctx, &adapters.GenerationRequest{
		ModelID: input.ModelID,
		Prompt:  input.Prompt,
		Assets:  []adapters.AssetReference{{ID: input.AssetRef, Type: "image"}},
	})
	if err != nil {
		return nil, AnimateImageOutput{}, err
	}
	return nil, AnimateImageOutput{JobID: job.ID, Status: string(job.Status)}, nil
}

type GenerateSpeechInput struct {
	ModelID  string `json:"model_id" jsonschema:"ID of the TTS model"`
	Text     string `json:"text" jsonschema:"Text to convert to speech"`
	VoiceRef string `json:"voice_ref,omitempty" jsonschema:"Optional voice sample reference"`
}

type GenerateSpeechOutput struct {
	JobID    string `json:"job_id"`
	Status   string `json:"status"`
	AssetRef string `json:"asset_ref"`
}

func (s *ToolServer) GenerateSpeech(ctx context.Context, req *mcp.CallToolRequest, input GenerateSpeechInput) (*mcp.CallToolResult, GenerateSpeechOutput, error) {
	if err := validateGenerationInput(input.ModelID, input.Text, 0, 0, 0); err != nil {
		return nil, GenerateSpeechOutput{}, err
	}
	params := map[string]interface{}{}
	if input.VoiceRef != "" {
		params["voice_reference"] = input.VoiceRef
	}
	job, err := s.orchestrator.Submit(ctx, &adapters.GenerationRequest{
		ModelID: input.ModelID,
		Prompt:  input.Text,
		Params:  params,
	})
	if err != nil {
		return nil, GenerateSpeechOutput{}, err
	}
	return nil, GenerateSpeechOutput{JobID: job.ID, Status: string(job.Status)}, nil
}

type GenerateSoundEffectInput struct {
	ModelID string `json:"model_id" jsonschema:"ID of the sound effect model"`
	Prompt  string `json:"prompt" jsonschema:"Description of the sound effect"`
}

type GenerateSoundEffectOutput struct {
	JobID    string `json:"job_id"`
	Status   string `json:"status"`
	AssetRef string `json:"asset_ref"`
}

func (s *ToolServer) GenerateSoundEffect(ctx context.Context, req *mcp.CallToolRequest, input GenerateSoundEffectInput) (*mcp.CallToolResult, GenerateSoundEffectOutput, error) {
	if err := validateGenerationInput(input.ModelID, input.Prompt, 0, 0, 0); err != nil {
		return nil, GenerateSoundEffectOutput{}, err
	}
	job, err := s.orchestrator.Submit(ctx, &adapters.GenerationRequest{
		ModelID: input.ModelID,
		Prompt:  input.Prompt,
	})
	if err != nil {
		return nil, GenerateSoundEffectOutput{}, err
	}
	return nil, GenerateSoundEffectOutput{JobID: job.ID, Status: string(job.Status)}, nil
}

type TranscribeAudioInput struct {
	ModelID  string `json:"model_id" jsonschema:"ID of the transcription model"`
	AssetRef string `json:"asset_ref" jsonschema:"Audio asset reference to transcribe"`
}

type TranscribeAudioOutput struct {
	JobID      string `json:"job_id"`
	Status     string `json:"status"`
	Transcript string `json:"transcript,omitempty"`
}

func (s *ToolServer) TranscribeAudio(ctx context.Context, req *mcp.CallToolRequest, input TranscribeAudioInput) (*mcp.CallToolResult, TranscribeAudioOutput, error) {
	if input.ModelID == "" {
		return nil, TranscribeAudioOutput{}, fmt.Errorf("model_id is required")
	}
	if input.AssetRef == "" {
		return nil, TranscribeAudioOutput{}, fmt.Errorf("asset_ref is required")
	}
	job, err := s.orchestrator.Submit(ctx, &adapters.GenerationRequest{
		ModelID: input.ModelID,
		Assets:  []adapters.AssetReference{{ID: input.AssetRef, Type: "audio"}},
	})
	if err != nil {
		return nil, TranscribeAudioOutput{}, err
	}
	return nil, TranscribeAudioOutput{JobID: job.ID, Status: string(job.Status)}, nil
}

type Generate3DAssetInput struct {
	ModelID string `json:"model_id" jsonschema:"ID of the 3D generation model"`
	Prompt  string `json:"prompt" jsonschema:"Description of the 3D asset"`
}

type Generate3DAssetOutput struct {
	JobID    string `json:"job_id"`
	Status   string `json:"status"`
	AssetRef string `json:"asset_ref"`
}

func (s *ToolServer) Generate3DAsset(ctx context.Context, req *mcp.CallToolRequest, input Generate3DAssetInput) (*mcp.CallToolResult, Generate3DAssetOutput, error) {
	if err := validateGenerationInput(input.ModelID, input.Prompt, 0, 0, 0); err != nil {
		return nil, Generate3DAssetOutput{}, err
	}
	job, err := s.orchestrator.Submit(ctx, &adapters.GenerationRequest{
		ModelID: input.ModelID,
		Prompt:  input.Prompt,
	})
	if err != nil {
		return nil, Generate3DAssetOutput{}, err
	}
	return nil, Generate3DAssetOutput{JobID: job.ID, Status: string(job.Status)}, nil
}

type SubmitJobInput struct {
	ModelID        string `json:"model_id"`
	Prompt         string `json:"prompt"`
	IdempotencyKey string `json:"idempotency_key,omitempty"`
}

type SubmitJobOutput struct {
	JobID  string `json:"job_id"`
	Status string `json:"status"`
}

func (s *ToolServer) SubmitJob(ctx context.Context, req *mcp.CallToolRequest, input SubmitJobInput) (*mcp.CallToolResult, SubmitJobOutput, error) {
	if input.ModelID == "" {
		return nil, SubmitJobOutput{}, fmt.Errorf("model_id is required")
	}
	if input.Prompt == "" {
		return nil, SubmitJobOutput{}, fmt.Errorf("prompt is required")
	}
	job, err := s.orchestrator.Submit(ctx, &adapters.GenerationRequest{
		ModelID:        input.ModelID,
		Prompt:         input.Prompt,
		IdempotencyKey: input.IdempotencyKey,
	})
	if err != nil {
		return nil, SubmitJobOutput{}, err
	}
	return nil, SubmitJobOutput{JobID: job.ID, Status: string(job.Status)}, nil
}

type GetJobStatusInput struct {
	JobID string `json:"job_id"`
}

type GetJobStatusOutput struct {
	JobID  string `json:"job_id"`
	Status string `json:"status"`
	Error  string `json:"error,omitempty"`
}

func (s *ToolServer) GetJobStatus(ctx context.Context, req *mcp.CallToolRequest, input GetJobStatusInput) (*mcp.CallToolResult, GetJobStatusOutput, error) {
	job, err := s.orchestrator.GetStatus(ctx, input.JobID)
	if err != nil {
		return nil, GetJobStatusOutput{}, err
	}
	return nil, GetJobStatusOutput{JobID: job.ID, Status: string(job.Status), Error: job.Error}, nil
}

type CancelJobInput struct {
	JobID string `json:"job_id"`
}

type CancelJobOutput struct {
	JobID  string `json:"job_id"`
	Status string `json:"status"`
}

func (s *ToolServer) CancelJob(ctx context.Context, req *mcp.CallToolRequest, input CancelJobInput) (*mcp.CallToolResult, CancelJobOutput, error) {
	if err := s.orchestrator.Cancel(ctx, input.JobID); err != nil {
		return nil, CancelJobOutput{}, err
	}
	return nil, CancelJobOutput{JobID: input.JobID, Status: "cancelled"}, nil
}

type RetryFailedJobInput struct {
	JobID string `json:"job_id"`
}

type RetryFailedJobOutput struct {
	JobID  string `json:"job_id"`
	Status string `json:"status"`
}

func (s *ToolServer) RetryFailedJob(ctx context.Context, req *mcp.CallToolRequest, input RetryFailedJobInput) (*mcp.CallToolResult, RetryFailedJobOutput, error) {
	job, err := s.orchestrator.Retry(ctx, input.JobID)
	if err != nil {
		return nil, RetryFailedJobOutput{}, err
	}
	return nil, RetryFailedJobOutput{JobID: job.ID, Status: string(job.Status)}, nil
}

type GetJobResultInput struct {
	JobID string `json:"job_id"`
}

type GetJobResultOutput struct {
	JobID    string `json:"job_id"`
	Status   string `json:"status"`
	AssetRef string `json:"asset_ref,omitempty"`
	MediaURL string `json:"media_url,omitempty"`
}

func (s *ToolServer) GetJobResult(ctx context.Context, req *mcp.CallToolRequest, input GetJobResultInput) (*mcp.CallToolResult, GetJobResultOutput, error) {
	result, err := s.orchestrator.GetResult(ctx, input.JobID)
	if err != nil {
		return nil, GetJobResultOutput{}, err
	}
	return nil, GetJobResultOutput{
		JobID:    result.JobID,
		Status:   result.Status,
		AssetRef: result.AssetRef,
		MediaURL: "", // Would be populated from storage
	}, nil
}

// Production tools: they answer from the asset library, the continuity store
// and the ffmpeg assembler, and report clearly when one of those is not
// available instead of returning placeholder data.

type RegisterAssetInput struct {
	AssetRef string `json:"asset_ref"`
	Type     string `json:"type"`
	Metadata string `json:"metadata,omitempty"`
}

type RegisterAssetOutput struct {
	AssetID string `json:"asset_id"`
}

func (s *ToolServer) RegisterAsset(ctx context.Context, req *mcp.CallToolRequest, input RegisterAssetInput) (*mcp.CallToolResult, RegisterAssetOutput, error) {
	if input.AssetRef == "" {
		return nil, RegisterAssetOutput{}, fmt.Errorf("asset_ref is required")
	}
	if !knownAssetTypes[strings.ToLower(strings.TrimSpace(input.Type))] {
		return nil, RegisterAssetOutput{}, fmt.Errorf("type must be one of image, video, audio, 3d (got %q)", input.Type)
	}
	if s.store == nil {
		return nil, RegisterAssetOutput{}, errUnavailable("register_asset", "the asset library")
	}

	metadata, err := parseMetadata(input.Metadata)
	if err != nil {
		return nil, RegisterAssetOutput{}, err
	}

	asset := production.Asset{
		Type:     strings.ToLower(strings.TrimSpace(input.Type)),
		URI:      input.AssetRef,
		Metadata: metadata,
	}
	// Record what the file on disk actually is. An asset whose bytes are not
	// here yet is still registered; it just carries no size or duration.
	if path, pathErr := production.GetAssetPath(input.AssetRef); pathErr == nil {
		if stat, statErr := os.Stat(path); statErr == nil {
			asset.SizeBytes = stat.Size()
		}
		if info, infoErr := s.media.GetMediaInfo(ctx, path); infoErr == nil {
			if spec, specErr := quality.MediaSpecFromProbe(info); specErr == nil {
				asset.DurationSec = spec.DurationSec
			}
		}
	}

	assetID, err := s.store.RegisterAsset(ctx, asset)
	if err != nil {
		return nil, RegisterAssetOutput{}, err
	}
	return nil, RegisterAssetOutput{AssetID: assetID}, nil
}

type ApproveAssetInput struct {
	AssetID  string `json:"asset_id"`
	Approved bool   `json:"approved"`
}

type ApproveAssetOutput struct {
	AssetID  string `json:"asset_id"`
	Approved bool   `json:"approved"`
}

func (s *ToolServer) ApproveAsset(ctx context.Context, req *mcp.CallToolRequest, input ApproveAssetInput) (*mcp.CallToolResult, ApproveAssetOutput, error) {
	if input.AssetID == "" {
		return nil, ApproveAssetOutput{}, fmt.Errorf("asset_id is required")
	}
	if s.store == nil {
		return nil, ApproveAssetOutput{}, errUnavailable("approve_asset", "the asset library")
	}
	if err := s.store.SetAssetApproved(ctx, input.AssetID, input.Approved); err != nil {
		return nil, ApproveAssetOutput{}, err
	}
	return nil, ApproveAssetOutput{AssetID: input.AssetID, Approved: input.Approved}, nil
}

type GetCharacterReferenceInput struct {
	CharacterID string `json:"character_id"`
}

type GetCharacterReferenceOutput struct {
	CharacterID string `json:"character_id"`
	Reference   string `json:"reference"`
}

func (s *ToolServer) GetCharacterReference(ctx context.Context, req *mcp.CallToolRequest, input GetCharacterReferenceInput) (*mcp.CallToolResult, GetCharacterReferenceOutput, error) {
	if input.CharacterID == "" {
		return nil, GetCharacterReferenceOutput{}, fmt.Errorf("character_id is required")
	}
	if s.continuity == nil {
		return nil, GetCharacterReferenceOutput{}, errUnavailable("get_character_reference", "the character references")
	}
	ref, err := s.continuity.GetCharacterReference(ctx, input.CharacterID)
	if err != nil {
		return nil, GetCharacterReferenceOutput{}, err
	}
	// The reference is the locked record itself, serialised so the caller gets
	// every field the pipeline has to match, not a paraphrase.
	reference, err := json.Marshal(ref)
	if err != nil {
		return nil, GetCharacterReferenceOutput{}, fmt.Errorf("serialising character reference: %w", err)
	}
	return nil, GetCharacterReferenceOutput{CharacterID: ref.ID, Reference: string(reference)}, nil
}

type GetSceneSpecificationInput struct {
	ShotID string `json:"shot_id"`
}

type GetSceneSpecificationOutput struct {
	ShotID        string `json:"shot_id"`
	Specification string `json:"specification"`
}

func (s *ToolServer) GetSceneSpecification(ctx context.Context, req *mcp.CallToolRequest, input GetSceneSpecificationInput) (*mcp.CallToolResult, GetSceneSpecificationOutput, error) {
	if input.ShotID == "" {
		return nil, GetSceneSpecificationOutput{}, fmt.Errorf("shot_id is required")
	}
	if s.continuity == nil {
		return nil, GetSceneSpecificationOutput{}, errUnavailable("get_scene_specification", "the scene specifications")
	}
	spec, err := s.continuity.GetSceneSpec(ctx, input.ShotID)
	if err != nil {
		return nil, GetSceneSpecificationOutput{}, err
	}
	specification, err := json.Marshal(spec)
	if err != nil {
		return nil, GetSceneSpecificationOutput{}, fmt.Errorf("serialising scene specification: %w", err)
	}
	return nil, GetSceneSpecificationOutput{ShotID: spec.ShotID, Specification: string(specification)}, nil
}

type CheckContinuityInput struct {
	ShotID     string `json:"shot_id"`
	NextShotID string `json:"next_shot_id"`
}

type CheckContinuityOutput struct {
	ShotID     string   `json:"shot_id"`
	NextShotID string   `json:"next_shot_id"`
	Consistent bool     `json:"consistent"`
	Issues     []string `json:"issues,omitempty"`
}

func (s *ToolServer) CheckContinuity(ctx context.Context, req *mcp.CallToolRequest, input CheckContinuityInput) (*mcp.CallToolResult, CheckContinuityOutput, error) {
	if input.ShotID == "" {
		return nil, CheckContinuityOutput{}, fmt.Errorf("shot_id is required")
	}
	if input.NextShotID == "" {
		return nil, CheckContinuityOutput{}, fmt.Errorf("next_shot_id is required")
	}
	if s.continuity == nil {
		return nil, CheckContinuityOutput{}, errUnavailable("check_continuity", "the scene specifications")
	}
	result, err := s.continuity.CheckContinuity(ctx, input.ShotID, input.NextShotID)
	if err != nil {
		return nil, CheckContinuityOutput{}, err
	}
	return nil, CheckContinuityOutput{
		ShotID:     result.ShotID,
		NextShotID: result.NextShotID,
		Consistent: result.Consistent,
		Issues:     result.Issues,
	}, nil
}

type AssembleTimelineInput struct {
	ClipIDs []string `json:"clip_ids"`
}

type AssembleTimelineOutput struct {
	TimelineID string `json:"timeline_id"`
	Status     string `json:"status"`
}

func (s *ToolServer) AssembleTimeline(ctx context.Context, req *mcp.CallToolRequest, input AssembleTimelineInput) (*mcp.CallToolResult, AssembleTimelineOutput, error) {
	if len(input.ClipIDs) == 0 {
		return nil, AssembleTimelineOutput{}, fmt.Errorf("clip_ids is required: a timeline needs at least one clip")
	}
	if s.store == nil {
		return nil, AssembleTimelineOutput{}, errUnavailable("assemble_timeline", "the asset library")
	}
	if s.media == nil {
		return nil, AssembleTimelineOutput{}, errUnavailable("assemble_timeline", "ffmpeg")
	}

	// The store resolves every id to a video asset and keeps the requested
	// order, so a clip that is missing or is not video fails here rather than
	// being dropped from the render.
	clips, err := s.store.VideoClips(ctx, input.ClipIDs)
	if err != nil {
		return nil, AssembleTimelineOutput{}, err
	}
	for i := range clips {
		clips[i].OrderIndex = i
	}

	timeline := &production.Timeline{Name: "assembled timeline", Clips: clips}
	if err := s.store.CreateTimeline(ctx, timeline); err != nil {
		return nil, AssembleTimelineOutput{}, err
	}

	output, err := production.GeneratedPath("assemblies", timeline.ID, "mp4")
	if err != nil {
		return nil, AssembleTimelineOutput{}, err
	}
	if err := s.media.AssembleTimeline(ctx, timeline, output); err != nil {
		_ = s.store.SetTimelineStatus(ctx, timeline.ID, "failed")
		return nil, AssembleTimelineOutput{}, fmt.Errorf("assembling timeline: %w", err)
	}
	if err := s.store.SetTimelineStatus(ctx, timeline.ID, "assembled"); err != nil {
		return nil, AssembleTimelineOutput{}, err
	}
	return nil, AssembleTimelineOutput{TimelineID: timeline.ID, Status: "assembled"}, nil
}

type ExportVideoInput struct {
	TimelineID string `json:"timeline_id"`
	Format     string `json:"format,omitempty"`
}

type ExportVideoOutput struct {
	ExportID    string `json:"export_id"`
	Status      string `json:"status"`
	DownloadURL string `json:"download_url,omitempty"`
}

// exportFormats are the containers the exporter produces: an H.264/AAC master
// in an MP4-family container.
var exportFormats = map[string]bool{"mp4": true, "mov": true, "mkv": true}

func (s *ToolServer) ExportVideo(ctx context.Context, req *mcp.CallToolRequest, input ExportVideoInput) (*mcp.CallToolResult, ExportVideoOutput, error) {
	if input.TimelineID == "" {
		return nil, ExportVideoOutput{}, fmt.Errorf("timeline_id is required")
	}
	if s.store == nil {
		return nil, ExportVideoOutput{}, errUnavailable("export_video", "the timeline store")
	}
	if s.media == nil {
		return nil, ExportVideoOutput{}, errUnavailable("export_video", "ffmpeg")
	}

	format := strings.ToLower(strings.TrimSpace(input.Format))
	if format == "" {
		format = "mp4"
	}
	if !exportFormats[format] {
		return nil, ExportVideoOutput{}, fmt.Errorf("unsupported export format %q: the exporter produces mp4, mov or mkv", input.Format)
	}

	timeline, err := s.store.GetTimeline(ctx, input.TimelineID)
	if err != nil {
		return nil, ExportVideoOutput{}, err
	}

	exportID := newID("export")
	output, err := production.GeneratedPath("exports", exportID, format)
	if err != nil {
		return nil, ExportVideoOutput{}, err
	}

	export := &production.Export{ID: exportID, TimelineID: timeline.ID, Format: format, Status: "pending"}
	if err := s.store.RecordExport(ctx, export); err != nil {
		return nil, ExportVideoOutput{}, err
	}
	if err := s.media.ExportVideo(ctx, timeline, production.ExportConfig{Format: format}, output); err != nil {
		export.Status = "failed"
		_ = s.store.RecordExport(ctx, export)
		return nil, ExportVideoOutput{}, fmt.Errorf("exporting timeline %s: %w", timeline.ID, err)
	}
	export.Status = "completed"
	export.DownloadURL = output
	if err := s.store.RecordExport(ctx, export); err != nil {
		return nil, ExportVideoOutput{}, err
	}
	return nil, ExportVideoOutput{ExportID: exportID, Status: "completed", DownloadURL: output}, nil
}

// GenerationRequest is used internally by MCP tools
type GenerationRequest struct {
	ModelID string                    `json:"model_id"`
	Prompt  string                    `json:"prompt"`
	Params  map[string]interface{}    `json:"params,omitempty"`
	Assets  []adapters.AssetReference `json:"assets,omitempty"`
}

type AssetReference struct {
	ID       string `json:"id"`
	Type     string `json:"type"`
	URI      string `json:"uri,omitempty"`
	MimeType string `json:"mime_type,omitempty"`
}
