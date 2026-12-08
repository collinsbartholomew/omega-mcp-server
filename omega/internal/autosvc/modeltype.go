package autosvc

import (
	"strings"
)

// ModelType classifies a model by its API surface so the prober uses the
// correct endpoint and the config writer sets the correct fields.
type ModelType string

const (
	TypeChat      ModelType = "chat"
	TypeEmbedding ModelType = "embedding"
	TypeRerank    ModelType = "rerank"
	TypeImage     ModelType = "image"
	TypeVideo     ModelType = "video"
	TypeAudio     ModelType = "audio"
	Type3D        ModelType = "3d"
	TypeUnknown   ModelType = "unknown"
)

// classifyModel infers the model type from its ID. NVIDIA's /v1/models does
// not expose type metadata, so this is name-based. Order matters: check the
// most specific families first.
func classifyModel(id string) ModelType {
	l := strings.ToLower(id)
	switch {
	// embeddings
	case strings.Contains(l, "embed"), strings.Contains(l, "nv-embedqa"), strings.Contains(l, "nemoretriever"),
		strings.Contains(l, "nvclip"):
		return TypeEmbedding
	// reranking
	case strings.Contains(l, "rerank"):
		return TypeRerank
	// 3D
	case strings.Contains(l, "trellis"):
		return Type3D
	// video
	case strings.Contains(l, "cosmos"), strings.Contains(l, "stable-video-diffusion"), strings.Contains(l, "svd"),
		strings.Contains(l, "synthetic-video-detector"):
		return TypeVideo
	// audio: TTS + ASR/STT
	case strings.Contains(l, "magpie"), strings.Contains(l, "-tts"), strings.Contains(l, "riva-tts"),
		strings.Contains(l, "parakeet"), strings.Contains(l, "canary"), strings.Contains(l, "whisper"),
		strings.Contains(l, "riva-asr"), strings.Contains(l, "-asr"), strings.Contains(l, "-stt"),
		strings.Contains(l, "voicechat"):
		return TypeAudio
	// image generation
	case strings.Contains(l, "flux"), strings.Contains(l, "stable-diffusion"), strings.Contains(l, "sd3"),
		strings.Contains(l, "sdxl"), strings.Contains(l, "sd-3"), strings.Contains(l, "sd-xl"),
		strings.Contains(l, "dall"), strings.Contains(l, "imagen"):
		return TypeImage
	case strings.Contains(l, "gliner2-pii"):
		return TypeUnknown
	default:
		return TypeChat
	}
}

// isGenAI reports whether the model lives on the genai host (ai.api.nvidia.com)
// rather than the OpenAI-compatible integrate host.
func (t ModelType) isGenAI() bool {
	switch t {
	case TypeImage, TypeVideo, TypeAudio, Type3D:
		return true
	}
	return false
}

// genaiPath builds the NVIDIA genai route for a model ID: /v1/genai/<org>/<name>.
func genaiPath(id string) string {
	return "/v1/genai/" + id
}

// genaiBaseURL derives the genai host from an integrate base URL.
// e.g. https://integrate.api.nvidia.com/v1 -> https://ai.api.nvidia.com
func genaiBaseURL(baseURL string) string {
	b := strings.TrimRight(baseURL, "/")
	b = strings.TrimSuffix(b, "/v1")
	if strings.Contains(b, "integrate.api.nvidia.com") {
		return strings.Replace(b, "integrate.api.nvidia.com", "ai.api.nvidia.com", 1)
	}
	return b
}
