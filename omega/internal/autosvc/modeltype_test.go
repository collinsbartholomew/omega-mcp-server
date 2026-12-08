package autosvc

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestClassifyModel(t *testing.T) {
	cases := map[string]ModelType{
		"nvidia/embed-qa-4":                       TypeEmbedding,
		"nvidia/llama-3.2-nv-embedqa-1b-v1":       TypeEmbedding,
		"nvidia/llama-nemotron-embed-vl-1b-v2":    TypeEmbedding,
		"nvidia/nvclip":                           TypeEmbedding,
		"nvidia/rerank-qa-1b":                     TypeRerank,
		"black-forest-labs/flux.1-dev":            TypeImage,
		"stabilityai/stable-diffusion-3-medium":   TypeImage,
		"nvidia/cosmos-predict1-7b":               TypeVideo,
		"stabilityai/stable-video-diffusion":      TypeVideo,
		"nvidia/ai-synthetic-video-detector":      TypeVideo,
		"fastino/gliner2-pii":                     TypeUnknown,
		"nvidia/magpie-tts-multilingual":          TypeAudio,
		"nvidia/parakeet-tdt-0.6b-v3":             TypeAudio,
		"nvidia/canary-1b":                        TypeAudio,
		"microsoft/trellis":                       Type3D,
		"moonshotai/kimi-k2.6":                    TypeChat,
		"nvidia/llama-3.1-nemotron-ultra-253b-v1": TypeChat,
		"meta/llama-3.2-90b-vision-instruct":      TypeChat,
	}
	for id, want := range cases {
		if got := classifyModel(id); got != want {
			t.Errorf("classifyModel(%q) = %s, want %s", id, got, want)
		}
	}
}

func TestProbeTypedDispatchesByEndpoint(t *testing.T) {
	var hit string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		hit = r.URL.Path
		w.Header().Set("Content-Type", "application/json")
		switch r.URL.Path {
		case "/v1/embeddings":
			json.NewEncoder(w).Encode(map[string]any{"data": []any{map[string]any{"embedding": []float64{1}}}})
		case "/v1/reranking":
			json.NewEncoder(w).Encode(map[string]any{"results": []any{map[string]any{"index": 0}}})
		default:
			json.NewEncoder(w).Encode(map[string]any{"choices": []any{map[string]any{"message": map[string]string{"content": "hi"}}}})
		}
	}))
	defer srv.Close()

	p := NewProber(srv.Client(), srv.URL+"/v1", "k")

	if r := p.probeTyped(context.Background(), "nvidia/embed-qa-4", TypeEmbedding); r != ResultOK {
		t.Errorf("embedding probe = %v, want OK (hit %s)", r, hit)
	}
	if hit != "/v1/embeddings" {
		t.Errorf("embedding hit %s, want /v1/embeddings", hit)
	}

	if r := p.probeTyped(context.Background(), "nvidia/rerank-1b", TypeRerank); r != ResultOK {
		t.Errorf("rerank probe = %v, want OK (hit %s)", r, hit)
	}
	if hit != "/v1/reranking" {
		t.Errorf("rerank hit %s, want /v1/reranking", hit)
	}

	if r := p.probeTyped(context.Background(), "moonshotai/kimi-k2.6", TypeChat); r != ResultOK {
		t.Errorf("chat probe = %v, want OK (hit %s)", r, hit)
	}
	if hit != "/v1/chat/completions" {
		t.Errorf("chat hit %s, want /v1/chat/completions", hit)
	}
}

func TestGenaiBaseURL(t *testing.T) {
	got := genaiBaseURL("https://integrate.api.nvidia.com/v1")
	if got != "https://ai.api.nvidia.com" {
		t.Errorf("genaiBaseURL = %q, want https://ai.api.nvidia.com", got)
	}
}
