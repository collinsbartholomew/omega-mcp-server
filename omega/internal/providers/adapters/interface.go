package adapters

import (
	"context"
	"io"

	"omega/internal/providers/registry"
)

type GenerationRequest struct {
	ModelID        string                 `json:"model_id"`
	Prompt         string                 `json:"prompt"`
	Input          io.Reader              `json:"-"` // Optional reference input (image, audio, etc.)
	Params         map[string]interface{} `json:"params"`
	Assets         []AssetReference       `json:"assets"`
	IdempotencyKey string                 `json:"idempotency_key,omitempty"`
}

type GenerationResult struct {
	JobID       string                 `json:"job_id"`
	Status      string                 `json:"status"`
	ModelID     string                 `json:"model_id"`
	AssetRef    string                 `json:"asset_ref"`
	MediaType   string                 `json:"media_type"`
	SizeBytes   int64                  `json:"size_bytes"`
	DurationSec float64                `json:"duration_sec"`
	Metadata    map[string]interface{} `json:"metadata"`
	Error       string                 `json:"error,omitempty"`
}

type AssetReference struct {
	ID       string `json:"id"`
	Type     string `json:"type"` // image, video, audio, 3d
	URI      string `json:"uri"`
	MimeType string `json:"mime_type"`
}

type Provider interface {
	Name() string
	Category() registry.ModelCategory
	HealthCheck(ctx context.Context) error
	Generate(ctx context.Context, req *GenerationRequest) (*GenerationResult, error)
	GetJobStatus(ctx context.Context, jobID string) (*GenerationResult, error)
	CancelJob(ctx context.Context, jobID string) error
	GetResult(ctx context.Context, jobID string) (io.ReadCloser, error)
}

type ProviderFactory func(config map[string]interface{}) (Provider, error)

var Providers = make(map[string]ProviderFactory)

func RegisterProvider(name string, factory ProviderFactory) {
	Providers[name] = factory
}
