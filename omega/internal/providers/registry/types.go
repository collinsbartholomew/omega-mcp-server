package registry

import (
	"sync"
	"time"
)

type ModelCategory string

const (
	CategoryImage ModelCategory = "image"
	CategoryVideo ModelCategory = "video"
	CategoryAudio ModelCategory = "audio"
	Category3D    ModelCategory = "3d"
)

type AccessType string

const (
	AccessHosted        AccessType = "hosted"
	AccessHostedPreview AccessType = "hosted_preview"
	AccessDownloadable  AccessType = "downloadable"
	AccessPending       AccessType = "pending"
)

type Capability string

const (
	CapTextToImage    Capability = "text_to_image"
	CapImageToImage   Capability = "image_to_image"
	CapTextToVideo    Capability = "text_to_video"
	CapImageToVideo   Capability = "image_to_video"
	CapVideoToVideo   Capability = "video_to_video"
	CapTextToSpeech   Capability = "text_to_speech"
	CapSpeechToSpeech Capability = "speech_to_speech"
	CapTranscription  Capability = "transcription"
	CapTextTo3D       Capability = "text_to_3d"
	CapImageTo3D      Capability = "image_to_3d"
)

type ModelEntry struct {
	ID           string         `json:"id" yaml:"id"`
	Provider     string         `json:"provider" yaml:"provider"`
	Category     ModelCategory  `json:"category" yaml:"category"`
	Capabilities []Capability   `json:"capabilities" yaml:"capabilities"`
	Access       AccessInfo     `json:"access" yaml:"access"`
	Endpoint     EndpointInfo   `json:"endpoint" yaml:"endpoint"`
	Limits       ModelLimits    `json:"limits" yaml:"limits"`
	Output       OutputInfo     `json:"output" yaml:"output"`
	Production   ProductionInfo `json:"production" yaml:"production"`
	Health       HealthInfo     `json:"health" yaml:"health"`
}

type AccessInfo struct {
	Type          AccessType `json:"type" yaml:"type"`
	Verification  string     `json:"verification" yaml:"verification"`
	LastChecked   *time.Time `json:"last_checked,omitempty" yaml:"last_checked,omitempty"`
	AccountStatus string     `json:"account_status" yaml:"account_status"`
}

type EndpointInfo struct {
	BaseURL  string            `json:"base_url" yaml:"base_url"`
	Path     string            `json:"path" yaml:"path"`
	Method   string            `json:"method" yaml:"method"`
	Headers  map[string]string `json:"headers,omitempty" yaml:"headers,omitempty"`
	AuthType string            `json:"auth_type" yaml:"auth_type"`
}

type ModelLimits struct {
	MaxInputTokens    int    `json:"max_input_tokens,omitempty" yaml:"max_input_tokens,omitempty"`
	MaxDurationSec    int    `json:"max_duration_sec,omitempty" yaml:"max_duration_sec,omitempty"`
	MaxResolution     string `json:"max_resolution,omitempty" yaml:"max_resolution,omitempty"`
	RequiresReference bool   `json:"requires_reference_image" yaml:"requires_reference_image"`
	Asynchronous      bool   `json:"asynchronous" yaml:"asynchronous"`
	RateLimitRPM      int    `json:"rate_limit_rpm,omitempty" yaml:"rate_limit_rpm,omitempty"`
}

type OutputInfo struct {
	MediaType      string   `json:"media_type" yaml:"media_type"`
	FileExtensions []string `json:"file_extensions" yaml:"file_extensions"`
	MaxFileSizeMB  int      `json:"max_file_size_mb,omitempty" yaml:"max_file_size_mb,omitempty"`
}

type ProductionInfo struct {
	Approved       bool   `json:"approved" yaml:"approved"`
	CommercialUse  bool   `json:"commercial_use" yaml:"commercial_use"`
	LicensingNotes string `json:"licensing_notes,omitempty" yaml:"licensing_notes,omitempty"`
}

type HealthInfo struct {
	LastHealthCheck     *time.Time `json:"last_health_check,omitempty" yaml:"last_health_check,omitempty"`
	LastSuccessfulGen   *time.Time `json:"last_successful_gen,omitempty" yaml:"last_successful_gen,omitempty"`
	ConsecutiveFailures int        `json:"consecutive_failures" yaml:"consecutive_failures"`
	KnownErrors         []string   `json:"known_errors,omitempty" yaml:"known_errors,omitempty"`
	IsHealthy           bool       `json:"is_healthy" yaml:"is_healthy"`
}

type Registry struct {
	mu     sync.RWMutex
	Models map[string]*ModelEntry
}

func NewRegistry() *Registry {
	return &Registry{
		Models: make(map[string]*ModelEntry),
	}
}

func (r *Registry) Register(model *ModelEntry) {
	r.Models[model.ID] = model
}

func (r *Registry) Get(id string) (*ModelEntry, bool) {
	r.mu.RLock()
	defer r.mu.RUnlock()
	m, ok := r.Models[id]
	return m, ok
}

func (r *Registry) ListByCategory(cat ModelCategory) []*ModelEntry {
	var result []*ModelEntry
	for _, m := range r.Models {
		if m.Category == cat {
			result = append(result, m)
		}
	}
	return result
}

func (r *Registry) ListHealthy() []*ModelEntry {
	var result []*ModelEntry
	for _, m := range r.Models {
		if m.Health.IsHealthy {
			result = append(result, m)
		}
	}
	return result
}

func (r *Registry) ListApproved() []*ModelEntry {
	var result []*ModelEntry
	for _, m := range r.Models {
		if m.Production.Approved {
			result = append(result, m)
		}
	}
	return result
}
