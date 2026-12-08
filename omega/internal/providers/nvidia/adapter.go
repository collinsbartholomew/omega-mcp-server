package nvidia

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"strings"
	"time"

	"omega/internal/providers/adapters"
	"omega/internal/providers/registry"
)

// privateNetBlocks are address ranges that must never be fetched from provider-supplied URLs (SSRF).
var privateNetBlocks = []*net.IPNet{
	mustParseCIDR("127.0.0.0/8"),
	mustParseCIDR("10.0.0.0/8"),
	mustParseCIDR("172.16.0.0/12"),
	mustParseCIDR("192.168.0.0/16"),
	mustParseCIDR("169.254.0.0/16"), // cloud metadata (e.g. 169.254.169.254)
	mustParseCIDR("::1/128"),
	mustParseCIDR("fc00::/7"),
	mustParseCIDR("fe80::/10"),
}

func mustParseCIDR(cidr string) *net.IPNet {
	_, netw, err := net.ParseCIDR(cidr)
	if err != nil {
		panic(fmt.Sprintf("invalid CIDR %s: %v", cidr, err))
	}
	return netw
}

// allowedFetchHost rejects private/loopback/link-local hosts and IPv6-mapped IPv4 private addresses.
func allowedFetchHost(rawURL string) error {
	u, err := url.Parse(rawURL)
	if err != nil {
		return fmt.Errorf("invalid URL %q: %w", rawURL, err)
	}
	host := u.Hostname()
	ip := net.ParseIP(host)
	if ip != nil {
		// IPv4-mapped IPv6 (::ffff:a.b.c.d) → check the IPv4 part.
		if ip4 := ip.To4(); ip4 != nil {
			ip = ip4
		}
		for _, block := range privateNetBlocks {
			if block.Contains(ip) {
				return fmt.Errorf("fetch to private/loopback address %s blocked", host)
			}
		}
		return nil
	}
	// DNS name: resolve and check all IPs (guard against DNS rebinding).
	addrs, err := net.DefaultResolver.LookupHost(context.Background(), host)
	if err != nil {
		return fmt.Errorf("cannot resolve host %q: %w", host, err)
	}
	for _, a := range addrs {
		ip := net.ParseIP(a)
		if ip == nil {
			continue
		}
		if ip4 := ip.To4(); ip4 != nil {
			ip = ip4
		}
		for _, block := range privateNetBlocks {
			if block.Contains(ip) {
				return fmt.Errorf("resolved address %s for host %s is private/loopback", a, host)
			}
		}
	}
	return nil
}

// ModelName represents a named NVIDIA model identifier.
type ModelName string

const (
	ModelFlux1Dev          ModelName = "flux.1-dev"
	ModelFlux1Schnell      ModelName = "flux.1-schnell"
	ModelFlux2Klein4B      ModelName = "flux.2-klein-4b"
	ModelFlux3ImageKlein   ModelName = "flux-3-image-klein"
	ModelSD3Medium         ModelName = "stable-diffusion-3-medium"
	ModelSDXL              ModelName = "stable-diffusion-xl"
	ModelTRELLIS           ModelName = "microsoft-trellis"
	ModelCosmos3Nano       ModelName = "cosmos3-nano"
	ModelSVD               ModelName = "stable-video-diffusion"
	ModelMagpieTTSZeroShot ModelName = "magpie-tts-zeroshot"
	ModelNemotronVoicechat ModelName = "nemotron-voicechat"
)

// Category mapping from model name
var modelCategoryMap = map[ModelName]registry.ModelCategory{
	ModelFlux1Dev:          registry.CategoryImage,
	ModelFlux1Schnell:      registry.CategoryImage,
	ModelFlux2Klein4B:      registry.CategoryImage,
	ModelFlux3ImageKlein:   registry.CategoryImage,
	ModelSD3Medium:         registry.CategoryImage,
	ModelSDXL:              registry.CategoryImage,
	ModelTRELLIS:           registry.Category3D,
	ModelCosmos3Nano:       registry.CategoryVideo,
	ModelSVD:               registry.CategoryVideo,
	ModelMagpieTTSZeroShot: registry.CategoryAudio,
	ModelNemotronVoicechat: registry.CategoryAudio,
}

// NVIDIAAdapter implements the adapters.Provider interface for NVIDIA APIs.
type NVIDIAAdapter struct {
	apiKey     string
	baseURL    string
	httpClient *http.Client
	category   registry.ModelCategory
	name       ModelName
	maxRetries int
	timeout    time.Duration
}

// New creates a new NVIDIA adapter for the given model.
func New(apiKey, baseURL string, category registry.ModelCategory, name ModelName, maxRetries int, timeout time.Duration) *NVIDIAAdapter {
	a := &NVIDIAAdapter{
		apiKey:     apiKey,
		baseURL:    baseURL,
		httpClient: &http.Client{Timeout: timeout},
		category:   category,
		name:       name,
		maxRetries: maxRetries,
		timeout:    timeout,
	}
	return a
}

func (a *NVIDIAAdapter) Name() string {
	return string(a.name)
}

func (a *NVIDIAAdapter) Category() registry.ModelCategory {
	return a.category
}

func (a *NVIDIAAdapter) HealthCheck(ctx context.Context) error {
	req, err := http.NewRequestWithContext(ctx, "GET", a.baseURL+"/v1/models", nil)
	if err != nil {
		return fmt.Errorf("creating health check request: %w", err)
	}
	req.Header.Set("Authorization", "Bearer "+a.apiKey)

	resp, err := a.httpClient.Do(req)
	if err != nil {
		return fmt.Errorf("health check request failed: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode >= 400 {
		return fmt.Errorf("health check failed with status %d", resp.StatusCode)
	}
	return nil
}

func (a *NVIDIAAdapter) Generate(ctx context.Context, req *adapters.GenerationRequest) (*adapters.GenerationResult, error) {
	model, ok := registry.GlobalRegistry.Get(req.ModelID)
	if !ok {
		return nil, fmt.Errorf("model %s not found in registry", req.ModelID)
	}

	url := a.baseURL + model.Endpoint.Path
	body, err := a.buildRequestBody(req, model)
	if err != nil {
		return nil, fmt.Errorf("building request body: %w", err)
	}

	httpReq, err := http.NewRequestWithContext(ctx, model.Endpoint.Method, url, strings.NewReader(string(body)))
	if err != nil {
		return nil, fmt.Errorf("creating request: %w", err)
	}

	httpReq.Header.Set("Authorization", "Bearer "+a.apiKey)
	httpReq.Header.Set("Accept", "application/json")
	httpReq.Header.Set("Content-Type", "application/json")

	resp, err := a.httpClient.Do(httpReq)
	if err != nil {
		return nil, fmt.Errorf("generation request failed: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode >= 400 {
		respBody, _ := io.ReadAll(resp.Body)
		return nil, fmt.Errorf("generation API returned status %d: %s", resp.StatusCode, string(respBody))
	}

	var result NVIDIAResponse
	if err := json.NewDecoder(io.LimitReader(resp.Body, 1<<20)).Decode(&result); err != nil {
		return nil, fmt.Errorf("decoding response: %w", err)
	}

	return &adapters.GenerationResult{
		JobID:     result.JobID,
		Status:    result.Status,
		ModelID:   req.ModelID,
		AssetRef:  result.AssetReference,
		MediaType: model.Output.MediaType,
		Metadata:  map[string]interface{}{"endpoint": model.Endpoint.Path},
	}, nil
}

func (a *NVIDIAAdapter) GetJobStatus(ctx context.Context, jobID string) (*adapters.GenerationResult, error) {
	url := fmt.Sprintf("%s/v1/jobs/%s", a.baseURL, url.PathEscape(jobID))
	req, err := http.NewRequestWithContext(ctx, "GET", url, nil)
	if err != nil {
		return nil, fmt.Errorf("creating status request: %w", err)
	}
	req.Header.Set("Authorization", "Bearer "+a.apiKey)

	resp, err := a.httpClient.Do(req)
	if err != nil {
		return nil, fmt.Errorf("status request failed: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode >= 400 {
		return nil, fmt.Errorf("status API returned status %d", resp.StatusCode)
	}

	var result NVIDIAResponse
	if err := json.NewDecoder(io.LimitReader(resp.Body, 1<<20)).Decode(&result); err != nil {
		return nil, fmt.Errorf("decoding status response: %w", err)
	}

	return &adapters.GenerationResult{
		JobID:    result.JobID,
		Status:   result.Status,
		AssetRef: result.AssetReference,
	}, nil
}

func (a *NVIDIAAdapter) CancelJob(ctx context.Context, jobID string) error {
	url := fmt.Sprintf("%s/v1/jobs/%s/cancel", a.baseURL, url.PathEscape(jobID))
	req, err := http.NewRequestWithContext(ctx, "POST", url, nil)
	if err != nil {
		return fmt.Errorf("creating cancel request: %w", err)
	}
	req.Header.Set("Authorization", "Bearer "+a.apiKey)

	resp, err := a.httpClient.Do(req)
	if err != nil {
		return fmt.Errorf("cancel request failed: %w", err)
	}
	defer resp.Body.Close()

	if resp.StatusCode >= 400 {
		return fmt.Errorf("cancel API returned status %d", resp.StatusCode)
	}
	return nil
}

func (a *NVIDIAAdapter) GetResult(ctx context.Context, jobID string) (io.ReadCloser, error) {
	url := fmt.Sprintf("%s/v1/jobs/%s/result", a.baseURL, url.PathEscape(jobID))
	if err := allowedFetchHost(url); err != nil {
		return nil, fmt.Errorf("blocked result URL fetch: %w", err)
	}
	req, err := http.NewRequestWithContext(ctx, "GET", url, nil)
	if err != nil {
		return nil, fmt.Errorf("creating result request: %w", err)
	}
	req.Header.Set("Authorization", "Bearer "+a.apiKey)

	resp, err := a.httpClient.Do(req)
	if err != nil {
		return nil, fmt.Errorf("result request failed: %w", err)
	}
	if resp.StatusCode >= 400 {
		resp.Body.Close()
		return nil, fmt.Errorf("result API returned status %d", resp.StatusCode)
	}
	return resp.Body, nil
}

func (a *NVIDIAAdapter) buildRequestBody(req *adapters.GenerationRequest, model *registry.ModelEntry) ([]byte, error) {
	payload := map[string]interface{}{
		"prompt": req.Prompt,
	}

	for k, v := range req.Params {
		payload[k] = v
	}

	if len(req.Assets) > 0 {
		payload["assets"] = req.Assets
	}

	return json.Marshal(payload)
}

type NVIDIAResponse struct {
	JobID          string                 `json:"job_id"`
	Status         string                 `json:"status"`
	AssetReference string                 `json:"asset_reference,omitempty"`
	MediaURL       string                 `json:"media_url,omitempty"`
	Error          string                 `json:"error,omitempty"`
	Metadata       map[string]interface{} `json:"metadata,omitempty"`
}
