package mcp

import (
	"context"
	"fmt"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	"omega/internal/jobs"
	"omega/internal/providers/adapters"
	"omega/internal/providers/registry"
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
}

func NewToolServer(orch jobs.JobManager, reg *registry.Registry) *ToolServer {
	return &ToolServer{
		orchestrator: orch,
		registry:     reg,
	}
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

// Production tool stubs - to be implemented with full database backing

type RegisterAssetInput struct {
	AssetRef string `json:"asset_ref"`
	Type     string `json:"type"`
	Metadata string `json:"metadata,omitempty"`
}

type RegisterAssetOutput struct {
	AssetID string `json:"asset_id"`
}

func (s *ToolServer) RegisterAsset(ctx context.Context, req *mcp.CallToolRequest, input RegisterAssetInput) (*mcp.CallToolResult, RegisterAssetOutput, error) {
	return nil, RegisterAssetOutput{}, notImplementedError("register_asset")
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
	return nil, ApproveAssetOutput{}, notImplementedError("approve_asset")
}

type GetCharacterReferenceInput struct {
	CharacterID string `json:"character_id"`
}

type GetCharacterReferenceOutput struct {
	CharacterID string `json:"character_id"`
	Reference   string `json:"reference"`
}

func (s *ToolServer) GetCharacterReference(ctx context.Context, req *mcp.CallToolRequest, input GetCharacterReferenceInput) (*mcp.CallToolResult, GetCharacterReferenceOutput, error) {
	return nil, GetCharacterReferenceOutput{}, notImplementedError("get_character_reference")
}

type GetSceneSpecificationInput struct {
	ShotID string `json:"shot_id"`
}

type GetSceneSpecificationOutput struct {
	ShotID        string `json:"shot_id"`
	Specification string `json:"specification"`
}

func (s *ToolServer) GetSceneSpecification(ctx context.Context, req *mcp.CallToolRequest, input GetSceneSpecificationInput) (*mcp.CallToolResult, GetSceneSpecificationOutput, error) {
	return nil, GetSceneSpecificationOutput{}, notImplementedError("get_scene_specification")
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
	return nil, CheckContinuityOutput{}, notImplementedError("check_continuity")
}

type AssembleTimelineInput struct {
	ClipIDs []string `json:"clip_ids"`
}

type AssembleTimelineOutput struct {
	TimelineID string `json:"timeline_id"`
	Status     string `json:"status"`
}

func (s *ToolServer) AssembleTimeline(ctx context.Context, req *mcp.CallToolRequest, input AssembleTimelineInput) (*mcp.CallToolResult, AssembleTimelineOutput, error) {
	return nil, AssembleTimelineOutput{}, notImplementedError("assemble_timeline")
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

func (s *ToolServer) ExportVideo(ctx context.Context, req *mcp.CallToolRequest, input ExportVideoInput) (*mcp.CallToolResult, ExportVideoOutput, error) {
	return nil, ExportVideoOutput{}, notImplementedError("export_video")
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
