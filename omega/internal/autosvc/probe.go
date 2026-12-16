package autosvc

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"omega/internal/version"
)

type Result int

const (
	ResultTransient Result = iota
	ResultOK
	ResultDead
	ResultAuth
	ResultNotRouted
	// ResultOverloaded means the provider queue was saturated. It says
	// nothing about the model, so the model keeps its previous state.
	ResultOverloaded
)

func (r Result) String() string {
	switch r {
	case ResultOK:
		return "ok"
	case ResultDead:
		return "dead"
	case ResultAuth:
		return "auth"
	case ResultNotRouted:
		return "not_routed"
	case ResultOverloaded:
		return "overloaded"
	default:
		return "transient"
	}
}

type probeLimit struct {
	kind  string
	until time.Time
}

type Prober struct {
	client      *http.Client
	baseURL     string
	apiKey      string
	apiKeyHeader string // header name used to send the key (default "Authorization")
	userAgent   string
	extraHeaders map[string]string
	slots        chan struct{}
	overloads    atomic.Int64
	// limits records model-level rate/quota limits observed while probing
	// (kind -> until) so the daemon can exclude the model and re-check it.
	limitMu sync.Mutex
	limits  map[string]probeLimit
	// lastErr keeps the provider's own failure text per model, so the
	// allowlist can explain why a catalog entry is missing (404 "not found for
	// account", 500 "CUDA error", ...) instead of silently dropping it.
	lastErrMu sync.Mutex
	lastErr   map[string]string
	// freeOnly keeps just the free models of the catalog. Providers that
	// expose a paid and a free surface on the same endpoint (Token Harbor)
	// must never let a billed route into a Crush allowlist.
	freeOnly bool
	// routes maps a model id to its provider-specific route when the catalog
	// names one, so a model served from /v1/systemone is probed there instead
	// of the default /chat/completions.
	routeMu sync.Mutex
	routes  map[string]string
	// mediaTimeout bounds one modality probe (image/audio/video). Media models
	// answer slowly, and a hung endpoint must not hold a provider slot for the
	// whole cycle context: each modality gets its own deadline.
	mediaTimeout time.Duration
}

// SetMediaTimeout installs the per-modality probe deadline.
func (p *Prober) SetMediaTimeout(timeout time.Duration) {
	if timeout <= 0 {
		return
	}
	p.mediaTimeout = timeout
}

func newHTTPClient(concurrency int) *http.Client {
	if concurrency < 1 {
		concurrency = 1
	}
	transport := &http.Transport{
		Proxy:                 http.ProxyFromEnvironment,
		DialContext:           (&net.Dialer{Timeout: 30 * time.Second, KeepAlive: 30 * time.Second}).DialContext,
		ForceAttemptHTTP2:     true,
		MaxIdleConns:          concurrency * 4,
		MaxIdleConnsPerHost:   concurrency * 2,
		IdleConnTimeout:       90 * time.Second,
		TLSHandshakeTimeout:   15 * time.Second,
		ExpectContinueTimeout: time.Second,
	}
	return &http.Client{Transport: transport}
}

func NewProber(client *http.Client, baseURL, apiKey string) *Prober {
	return &Prober{
		client:      client,
		baseURL:     strings.TrimRight(baseURL, "/"),
		apiKey:      apiKey,
		userAgent:   "omega-auto-services/" + version.Version,
		extraHeaders: map[string]string{},
	}
}

// SetAPIKeyHeader sets the header name used to send the API key. Defaults to
// "Authorization"; providers like AgentRouter use "x-api-key" instead.
func (p *Prober) SetAPIKeyHeader(header string) {
	p.apiKeyHeader = header
}

// SetExtraHeaders adds extra headers to every request the prober makes.
// AgentRouter's /v1/models endpoint requires Claude Code wire-image headers
// to pass its WAF.
func (p *Prober) SetExtraHeaders(headers map[string]string) {
	if p.extraHeaders == nil {
		p.extraHeaders = map[string]string{}
	}
	for k, v := range headers {
		p.extraHeaders[k] = v
	}
}

// SetSlots installs a shared limiter that caps the number of probe requests
// in flight across every provider. NVIDIA's router rejects requests that
// wait too long in its queue, so the daemon keeps its own footprint small
// and leaves headroom for the sessions running in Crush.
func (p *Prober) SetSlots(slots chan struct{}) {
	p.slots = slots
}

// SetFreeOnly restricts the catalog to free models.
func (p *Prober) SetFreeOnly(freeOnly bool) {
	p.freeOnly = freeOnly
}

// recordLimit stores a model-level limit observed in a probe response.
func (p *Prober) recordLimit(modelID, kind string, after time.Duration) {
	p.limitMu.Lock()
	defer p.limitMu.Unlock()
	if p.limits == nil {
		p.limits = map[string]probeLimit{}
	}
	var until time.Time
	if after > 0 {
		until = time.Now().Add(after)
	}
	if existing, ok := p.limits[modelID]; ok && existing.until.After(until) && !existing.until.IsZero() {
		return
	}
	p.limits[modelID] = probeLimit{kind: kind, until: until}
}

// retryAfterFrom reads the Retry-After header (seconds or HTTP date).
func retryAfterFrom(resp *http.Response) time.Duration {
	raw := strings.TrimSpace(resp.Header.Get("Retry-After"))
	if raw == "" {
		return 0
	}
	if seconds, err := strconv.Atoi(raw); err == nil {
		if seconds <= 0 {
			return 0
		}
		return time.Duration(seconds) * time.Second
	}
	if when, err := http.ParseTime(raw); err == nil {
		if d := time.Until(when); d > 0 {
			return d
		}
	}
	return 0
}

// Limits returns the model limits observed so far.
func (p *Prober) Limits() map[string]probeLimit {
	p.limitMu.Lock()
	defer p.limitMu.Unlock()
	out := make(map[string]probeLimit, len(p.limits))
	for id, limit := range p.limits {
		out[id] = limit
	}
	return out
}

// Overloads returns how many requests the endpoint answered with an
// overloaded response.
func (p *Prober) Overloads() int64 {
	return p.overloads.Load()
}

// acquireSlot takes a shared probe slot, waiting for one to free up.
func (p *Prober) acquireSlot(ctx context.Context) bool {
	if p.slots == nil || cap(p.slots) == 0 {
		return true
	}
	select {
	case p.slots <- struct{}{}:
		return true
	case <-ctx.Done():
		return false
	}
}

func (p *Prober) releaseSlot() {
	if p.slots == nil {
		return
	}
	<-p.slots
}

type statusError struct {
	Op   string
	Code int
}

func (e *statusError) Error() string {
	return fmt.Sprintf("%s HTTP %d", e.Op, e.Code)
}

var errNoModels = errors.New("model list is empty")

func (p *Prober) setHeaders(req *http.Request, contentType bool) {
	if p.apiKeyHeader == "" {
		p.apiKeyHeader = "Authorization"
		req.Header.Set(p.apiKeyHeader, "Bearer "+p.apiKey)
	} else {
		req.Header.Set(p.apiKeyHeader, p.apiKey)
	}
	req.Header.Set("Accept", "application/json")
	req.Header.Set("User-Agent", p.userAgent)
	for k, v := range p.extraHeaders {
		req.Header.Set(k, v)
	}
	if contentType {
		req.Header.Set("Content-Type", "application/json")
	}
}

type modelCatalog struct {
	IDs            []string
	ContextWindows map[string]int
	// Labels carries the provider's human-readable model name when it
	// advertises one (Token Harbor's "label"), used for --name and for the pi
	// and Zed config writers instead of the raw id.
	Labels map[string]string
	// Thinking marks models whose reasoning can be turned off
	// (Token Harbor's reasoning.can_disable). The allowlist writer emits
	// --thinking toggleable for those.
	Thinking map[string]bool
	// MaxOutput is the provider's advertised max output tokens per model.
	MaxOutput map[string]int
	// Free marks models served from the free tier (zero pricing or a :free id).
	Free map[string]bool
	// Endpoints maps a model id to its provider-specific route when the
	// catalog names one (100milionseek's /v1/systemone); empty means the
	// standard /chat/completions.
	Endpoints map[string]string
	// Vision carries the provider's own vision declaration per model
	// (Coarena's capabilities.vision): a fact from the catalog that fills the
	// same field a media probe would, without spending probes to learn it.
	Vision map[string]bool
}

func (p *Prober) fetchModels(ctx context.Context) ([]string, error) {
	catalog, err := p.fetchModelCatalog(ctx)
	if err != nil {
		return nil, err
	}
	return catalog.IDs, nil
}

// catalogEntry mirrors the fields the daemon reads from GET /v1/models. NVIDIA
// only returns id and context_window; Token Harbor additionally returns a
// label, a context_length, per-model pricing and a reasoning block.
type catalogEntry struct {
	ID    string `json:"id"`
	Label string `json:"label"`
	Name  string `json:"name"`
	// Endpoint is a provider-specific route for this model (100milionseek's
	// /v1/systemone, NVIDIA's /v1/decisions): probing it on /chat/completions
	// would 404 and drop a working model from the allowlist.
	Endpoint      string `json:"endpoint"`
	ContextWindow int    `json:"context_window"`
	ContextLength int    `json:"context_length"`
	MaxOutput     int    `json:"max_output_tokens"`
	// Pricing carries both spellings providers use: Token Harbor's
	// *_usd_per_1m and Coarena's prompt/completion/input_cache_write, and both
	// encodings (number or string). A block whose prices are all zero (or
	// absent) means free.
	Pricing *struct {
		Input      priceValue `json:"input_usd_per_1m"`
		Output     priceValue `json:"output_usd_per_1m"`
		CacheRead  priceValue `json:"cache_read_usd_per_1m"`
		CacheWrite priceValue `json:"cache_write_usd_per_1m"`
		Prompt     priceValue `json:"prompt"`
		Completion priceValue `json:"completion"`
		CacheInput priceValue `json:"input_cache_write"`
	} `json:"pricing"`
	Reasoning *struct {
		CanDisable *bool `json:"can_disable"`
	} `json:"reasoning"`
	// Capabilities carries what the provider itself declares (Coarena's
	// vision/tools/max_images block). A declared capability is a fact, not a
	// guess, so it populates the model state exactly like a probe verdict.
	Capabilities *struct {
		Vision        bool `json:"vision"`
		Tools         bool `json:"tools"`
		ImageURL      bool `json:"image_url"`
		ImageBase64   bool `json:"image_base64"`
		MaxImages     int  `json:"max_images"`
		MaxImageBytes int  `json:"max_image_bytes"`
	} `json:"capabilities"`
}

// isFree reports whether an entry is served from the free tier: an explicit
// ":free" id or a catalog entry whose every price is zero. A missing pricing
// block is not treated as free, so a paid-only endpoint (NVIDIA) is unaffected.
func (e catalogEntry) isFree() bool {
	if strings.HasSuffix(e.ID, ":free") || strings.HasSuffix(e.ID, "-free") {
		return true
	}
	if e.Pricing == nil {
		return false
	}
	// Every price field must be zero; an unrecognised field with a value would
	// leave the entry paid, which is the safe direction.
	return e.Pricing.Input.Zero() && e.Pricing.Output.Zero() &&
		e.Pricing.CacheRead.Zero() && e.Pricing.CacheWrite.Zero() &&
		e.Pricing.Prompt.Zero() && e.Pricing.Completion.Zero() &&
		e.Pricing.CacheInput.Zero()
}

// priceValue is a price that arrives as a JSON number or a JSON string
// (Coarena sends "0.00000018"). It keeps the safe assumption: unparsable or
// absent means "not free".
type priceValue struct {
	set   bool
	value float64
}

func (p *priceValue) UnmarshalJSON(data []byte) error {
	text := strings.Trim(string(data), `"`)
	if text == "" || text == "null" {
		return nil
	}
	value, err := strconv.ParseFloat(text, 64)
	if err != nil {
		return nil // an unreadable price is treated as unknown, not zero
	}
	p.set = true
	p.value = value
	return nil
}

// Zero reports whether the price is absent or numerically zero.
func (p priceValue) Zero() bool {
	return !p.set || p.value == 0
}

func (p *Prober) fetchModelCatalog(ctx context.Context) (modelCatalog, error) {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, apiURL(p.baseURL, "/models"), nil)
	if err != nil {
		return modelCatalog{}, err
	}
	p.setHeaders(req, false)

	resp, err := p.client.Do(req)
	if err != nil {
		return modelCatalog{}, err
	}
	defer resp.Body.Close()

	if resp.StatusCode != http.StatusOK {
		return modelCatalog{}, &statusError{Op: "model list", Code: resp.StatusCode}
	}

	var body struct {
		Data []catalogEntry `json:"data"`
	}
	if err := json.NewDecoder(io.LimitReader(resp.Body, 8<<20)).Decode(&body); err != nil {
		return modelCatalog{}, fmt.Errorf("invalid model list: %w", err)
	}

	catalog := modelCatalog{
		IDs:            make([]string, 0, len(body.Data)),
		ContextWindows: make(map[string]int),
		Labels:         make(map[string]string),
		Thinking:       make(map[string]bool),
		MaxOutput:      make(map[string]int),
		Free:           make(map[string]bool),
		Endpoints:      make(map[string]string),
		Vision:         make(map[string]bool),
	}
	seen := make(map[string]struct{}, len(body.Data))
	for _, entry := range body.Data {
		id := strings.TrimSpace(entry.ID)
		if id == "" {
			continue
		}
		if entry.isFree() {
			catalog.Free[id] = true
		}
		if p.freeOnly && !entry.isFree() {
			continue
		}
		if route := strings.TrimSpace(entry.Endpoint); route != "" {
			catalog.Endpoints[id] = route
		}
		if entry.Capabilities != nil && entry.Capabilities.Vision {
			catalog.Vision[id] = true
		}
		if entry.Label == "" && strings.TrimSpace(entry.Name) != "" {
			entry.Label = strings.TrimSpace(entry.Name)
		}
		contextWindow := entry.ContextWindow
		if contextWindow <= 0 {
			contextWindow = entry.ContextLength
		}
		if contextWindow > 0 {
			catalog.ContextWindows[id] = contextWindow
		}
		if entry.MaxOutput > 0 {
			catalog.MaxOutput[id] = entry.MaxOutput
		}
		if label := strings.TrimSpace(entry.Label); label != "" {
			catalog.Labels[id] = label
		}
		if entry.Reasoning != nil && entry.Reasoning.CanDisable != nil && *entry.Reasoning.CanDisable {
			catalog.Thinking[id] = true
		}
		if _, ok := seen[id]; ok {
			continue
		}
		seen[id] = struct{}{}
		catalog.IDs = append(catalog.IDs, id)
	}
	if len(catalog.IDs) == 0 {
		return modelCatalog{}, errNoModels
	}
	return catalog, nil
}

// probeOne probes a single model. It dispatches to the correct endpoint based
// on the model's classified type so liveness is tested against the right API
// surface (chat/completions vs embeddings vs reranking vs genai).
func (p *Prober) probeOne(ctx context.Context, modelID string) Result {
	return p.probeTyped(ctx, modelID, classifyModel(modelID))
}

func (p *Prober) probeTyped(ctx context.Context, modelID string, mtype ModelType) Result {
	switch mtype {
	case TypeEmbedding:
		if result := p.probeEmbedding(ctx, modelID); result != ResultNotRouted {
			return result
		}
		return p.probeChat(ctx, modelID)
	case TypeRerank:
		if result := p.probeRerank(ctx, modelID); result != ResultNotRouted {
			return result
		}
		return p.probeChat(ctx, modelID)
	case TypeImage, TypeVideo, TypeAudio, Type3D:
		if result := p.probeGenAI(ctx, modelID, mtype); result != ResultNotRouted {
			return result
		}
		return p.probeChat(ctx, modelID)
	default:
		return p.probeChat(ctx, modelID)
	}
}

// probeChat tests liveness via POST /chat/completions (OpenAI-compatible).
func (p *Prober) probeChat(ctx context.Context, modelID string) Result {
	payload, err := json.Marshal(struct {
		Model     string `json:"model"`
		Messages  []any  `json:"messages"`
		MaxTokens int    `json:"max_tokens"`
		Stream    bool   `json:"stream"`
	}{
		Model: modelID,
		Messages: []any{struct {
			Role    string `json:"role"`
			Content string `json:"content"`
		}{Role: "user", Content: "hi"}},
		MaxTokens: 16,
		Stream:    false,
	})
	if err != nil {
		return ResultTransient
	}

	req, err := http.NewRequestWithContext(ctx, http.MethodPost, apiURL(p.baseURL, p.route(modelID)), bytes.NewReader(payload))
	if err != nil {
		return ResultTransient
	}
	p.setHeaders(req, true)
	return p.doProbe(req, modelID)
}

// probeEmbedding tests liveness via POST /embeddings.
func (p *Prober) probeEmbedding(ctx context.Context, modelID string) Result {
	payload, err := json.Marshal(struct {
		Model string `json:"model"`
		Input string `json:"input"`
	}{Model: modelID, Input: "hi"})
	if err != nil {
		return ResultTransient
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, apiURL(p.baseURL, "/embeddings"), bytes.NewReader(payload))
	if err != nil {
		return ResultTransient
	}
	p.setHeaders(req, true)
	return p.doProbe(req, modelID)
}

// probeRerank tests liveness via POST /reranking.
func (p *Prober) probeRerank(ctx context.Context, modelID string) Result {
	payload, err := json.Marshal(struct {
		Model     string   `json:"model"`
		Query     string   `json:"query"`
		Documents []string `json:"documents"`
	}{Model: modelID, Query: "hi", Documents: []string{"hello"}})
	if err != nil {
		return ResultTransient
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, apiURL(p.baseURL, "/reranking"), bytes.NewReader(payload))
	if err != nil {
		return ResultTransient
	}
	p.setHeaders(req, true)
	return p.doProbe(req, modelID)
}

// probeGenAI tests liveness for media models on the genai host
// (ai.api.nvidia.com) at /v1/genai/<org>/<name>. A 422/400 means the route
// exists and validated our (minimal) body => model is live. 404 => not routed.
func (p *Prober) probeGenAI(ctx context.Context, modelID string, mtype ModelType) Result {
	host := genaiBaseURL(p.baseURL)
	payload, _ := json.Marshal(map[string]any{"model": modelID})
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, host+genaiPath(modelID), bytes.NewReader(payload))
	if err != nil {
		return ResultTransient
	}
	p.setHeaders(req, true)
	if !p.acquireSlot(ctx) {
		return ResultTransient
	}
	defer p.releaseSlot()
	resp, err := p.client.Do(req)
	if err != nil {
		return ResultTransient
	}
	defer resp.Body.Close()
	io.Copy(io.Discard, io.LimitReader(resp.Body, 1<<20))
	switch {
	case resp.StatusCode == http.StatusOK, resp.StatusCode == http.StatusAccepted:
		return ResultOK
	case resp.StatusCode == http.StatusUnauthorized || resp.StatusCode == http.StatusForbidden:
		return ResultAuth
	case resp.StatusCode == http.StatusNotFound, resp.StatusCode == http.StatusGone:
		return ResultNotRouted
	case resp.StatusCode == http.StatusBadRequest, resp.StatusCode == http.StatusUnprocessableEntity:
		// route exists, body failed validation => model is live
		return ResultOK
	case resp.StatusCode >= 400 && resp.StatusCode < 500:
		return ResultDead
	default:
		return ResultTransient
	}
}

// doProbe executes a probe request and classifies the HTTP result.
func (p *Prober) doProbe(req *http.Request, modelID string) Result {
	// The slot is acquired exactly once per probe, including its retry: the
	// retry must not try to re-acquire a semaphore it already holds.
	if !p.acquireSlot(req.Context()) {
		return ResultTransient
	}
	defer p.releaseSlot()
	return p.doProbeOnce(req, modelID, false)
}

// doProbeOnce performs one probe attempt. When a provider rejects the request
// with a max_tokens complaint (some models demand a larger minimum), the probe
// retries once with a realistic budget: marking such a model dead removes a
// reachable model from the allowlist.
func (p *Prober) doProbeOnce(req *http.Request, modelID string, retried bool) Result {
	resp, err := p.client.Do(req)
	if err != nil {
		return ResultTransient
	}
	defer resp.Body.Close()

	data, err := io.ReadAll(io.LimitReader(resp.Body, 1<<20))
	if err != nil {
		return ResultTransient
	}

	// The provider's own failure text (the "detail" of NVIDIA's RFC7807 body)
	// is kept per model so a config writer can explain an absent model.
	if resp.StatusCode != http.StatusOK {
		p.NoteModelError(modelID, probeErrorDetail(data))
	} else {
		p.NoteModelError(modelID, "")
	}

	switch {
	case resp.StatusCode == http.StatusOK:
		var body struct {
			Choices []json.RawMessage `json:"choices"`
			Data    []json.RawMessage `json:"data"`
			Results []json.RawMessage `json:"results"`
			Error   json.RawMessage   `json:"error"`
		}
		if err := json.Unmarshal(data, &body); err != nil {
			return ResultTransient
		}
		if len(body.Error) > 0 && string(body.Error) != "null" {
			return ResultTransient
		}
		// any of choices/data/results non-empty means the model responded
		if len(body.Choices) == 0 && len(body.Data) == 0 && len(body.Results) == 0 {
			return ResultDead
		}
		return ResultOK
	case resp.StatusCode == http.StatusUnauthorized || resp.StatusCode == http.StatusForbidden:
		return ResultAuth
	case resp.StatusCode == http.StatusNotFound, resp.StatusCode == http.StatusGone:
		// not routed / EOL: the model is outside what this endpoint serves
		return ResultNotRouted
	case resp.StatusCode == http.StatusBadRequest,
		resp.StatusCode == http.StatusMethodNotAllowed,
		resp.StatusCode == http.StatusUnprocessableEntity:
		if !retried && maxTokensComplaint(data) {
			if bumped, ok := bumpMaxTokens(req); ok {
				return p.doProbeOnce(bumped, modelID, true)
			}
		}
		return ResultDead
	case resp.StatusCode == http.StatusTooManyRequests:
		p.recordLimit(modelID, "rate", retryAfterFrom(resp))
		return ResultTransient
	case resp.StatusCode == http.StatusPaymentRequired:
		p.recordLimit(modelID, "balance", retryAfterFrom(resp))
		return ResultDead
	case resp.StatusCode == http.StatusRequestTimeout,
		resp.StatusCode == http.StatusConflict,
		resp.StatusCode == http.StatusTooEarly:
		return ResultTransient
	case resp.StatusCode == http.StatusServiceUnavailable:
		// The provider queue is saturated. This is not a model failure, so the
		// model keeps its state and the provider is paused for a cooldown.
		p.overloads.Add(1)
		return ResultOverloaded
	case resp.StatusCode >= 500:
		return ResultTransient
	default:
		return ResultTransient
	}
}

// tinyPNG is a valid 1x1 transparent PNG used to test image input support.
const tinyPNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=="

// tinyWAV is a valid 1-second silent WAV header used to test audio input support.
const tinyWAV = "UklGRiQAAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YQAAAAA="

// tinyMP4 is a minimal valid MP4 (ftyp+moov+mdat) used to test video input support.
const tinyMP4 = "AAAAIGZ0eXBpc29tAAACAGlzb21pc28yYXZjMW1wNDEAAAAIZnJlZQAAAr1tZGF0AAAAMm1vb3YAAABsbXZoZAAAAAAAAAAAAAAAAAAAA+gAAAPoAAEAAAEAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAIAAAOQdHJhawAAAFx0a2hkAAAAAwAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAQAAAAAABAAAAAQAAAAEAABAAAAABAAAAAAAAAAAAAAAAAAAAAAABAAAAAQAAAAEAABAAAAABAAAAAAAAAAAAAAAAAAAAAAABAAAAAQAAAAEAABAAAAABAAAAAAAAAAAAAAAAAAAAAAABAAAAAQAAAAEAABAAAAA"

// mediaResult reports whether a chat model accepts a given media input.
// known=false means the answer is inconclusive (rate limit, transient error,
// not routed) and callers should fall back to the name heuristic.
type mediaResult struct {
	supported bool
	known     bool
}

// probeChatMedia tests media input support via POST /chat/completions with a
// minimal media payload. modality is "image", "audio", or "video".
func (p *Prober) probeChatMedia(ctx context.Context, modelID, modality string) mediaResult {
	var content []any
	switch modality {
	case "image":
		content = []any{
			map[string]any{"type": "image_url", "image_url": map[string]string{"url": "data:image/png;base64," + tinyPNG}},
			map[string]any{"type": "text", "text": "describe this image"},
		}
	case "audio":
		content = []any{
			map[string]any{"type": "input_audio", "input_audio": map[string]string{"data": tinyWAV, "format": "wav"}},
			map[string]any{"type": "text", "text": "transcribe this audio"},
		}
	case "video":
		content = []any{
			map[string]any{"type": "video_url", "video_url": map[string]string{"url": "data:video/mp4;base64," + tinyMP4}},
			map[string]any{"type": "text", "text": "describe this video"},
		}
	default:
		return mediaResult{}
	}

	payload, err := json.Marshal(struct {
		Model     string `json:"model"`
		Messages  []any  `json:"messages"`
		MaxTokens int    `json:"max_tokens"`
		Stream    bool   `json:"stream"`
	}{
		Model:     modelID,
		Messages:  []any{map[string]any{"role": "user", "content": content}},
		MaxTokens: 16,
		Stream:    false,
	})
	if err != nil {
		return mediaResult{}
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, apiURL(p.baseURL, "/chat/completions"), bytes.NewReader(payload))
	if err != nil {
		return mediaResult{}
	}
	p.setHeaders(req, true)

	if !p.acquireSlot(ctx) {
		return mediaResult{}
	}
	defer p.releaseSlot()

	resp, err := p.client.Do(req)
	if err != nil {
		return mediaResult{}
	}
	defer resp.Body.Close()
	data, err := io.ReadAll(io.LimitReader(resp.Body, 1<<20))
	if err != nil {
		return mediaResult{}
	}
	switch {
	case resp.StatusCode == http.StatusOK:
		var body struct {
			Choices []json.RawMessage `json:"choices"`
			Error   json.RawMessage   `json:"error"`
		}
		if json.Unmarshal(data, &body) == nil && len(body.Error) == 0 && len(body.Choices) > 0 {
			return mediaResult{supported: true, known: true}
		}
		return mediaResult{}
	case resp.StatusCode == http.StatusBadRequest, resp.StatusCode == http.StatusUnprocessableEntity:
		lower := strings.ToLower(string(data))
		// Image-only models reject plain text in messages.
		if strings.Contains(lower, "does not support text") {
			return mediaResult{supported: true, known: true}
		}
		// Explicit modality rejection.
		switch modality {
		case "image":
			if strings.Contains(lower, "image") || strings.Contains(lower, "vision") || strings.Contains(lower, "multi-modal") || strings.Contains(lower, "modality") {
				return mediaResult{supported: false, known: true}
			}
		case "audio":
			if strings.Contains(lower, "audio") || strings.Contains(lower, "audio tower") || strings.Contains(lower, "does not support audio") {
				return mediaResult{supported: false, known: true}
			}
		case "video":
			if strings.Contains(lower, "video") || strings.Contains(lower, "does not support video") {
				return mediaResult{supported: false, known: true}
			}
		}
		return mediaResult{}
	default:
		return mediaResult{}
	}
}

// probeChatMedia tests media input support via POST /chat/completions with a
// minimal media payload. modality is "image", "audio", or "video".

type modelResult struct {
	id     string
	result Result
	media  map[string]mediaResult // modality -> result
}

func (p *Prober) probeAll(ctx context.Context, ids []string, concurrency int) (map[string]Result, bool) {
	results, _, timedOut := p.probeAllFull(ctx, ids, concurrency, nil)
	return results, timedOut
}

// probeAllFull probes every model for liveness and, for chat models listed in
// mediaTargets, also probes image/audio/video input support. The media map
// only contains conclusive answers.
//
// Media probes cost three extra requests per model, so they are only run for
// models whose media support is unknown or due for a re-check. Re-probing
// every model on every cycle used to saturate the NVIDIA router queue and
// made concurrent Crush sessions fail with 503 responses.
func (p *Prober) probeAllFull(ctx context.Context, ids []string, concurrency int, mediaTargets map[string]bool) (map[string]Result, map[string]map[string]mediaResult, bool) {
	if concurrency < 1 {
		concurrency = 1
	}

	jobs := make(chan string)
	results := make(chan modelResult)
	var workers sync.WaitGroup
	var overloaded atomic.Bool

	for i := 0; i < concurrency; i++ {
		workers.Go(func() {
			for id := range jobs {
				mr := modelResult{id: id, result: p.probeOne(ctx, id)}
				if mr.result == ResultOverloaded {
					overloaded.Store(true)
				}
				// Media probes only make sense for a model that answered a
				// prompt; probing the modalities of a dead model only burns
				// requests.
				if mr.result == ResultOK && classifyModel(id) == TypeChat && mediaTargets[id] {
					mr.media = map[string]mediaResult{}
					for _, modality := range []string{"image", "audio", "video"} {
						mr.media[modality] = p.probeChatMedia(ctx, id, modality)
					}
				}
				results <- mr
			}
		})
	}

	go func() {
		workers.Wait()
		close(results)
	}()

	go func() {
		defer close(jobs)
		for _, id := range ids {
			// The provider queue is saturated: stop sending more requests
			// instead of piling onto a queue that already gave up.
			if overloaded.Load() {
				return
			}
			select {
			case jobs <- id:
			case <-ctx.Done():
				return
			}
		}
	}()

	out := make(map[string]Result, len(ids))
	media := make(map[string]map[string]mediaResult, len(ids))
	for result := range results {
		out[result.id] = result.result
		if len(result.media) > 0 {
			media[result.id] = result.media
		}
	}
	return out, media, ctx.Err() != nil
}

// mediaProbeContext derives the context one modality probe runs under: the
// cycle context is the parent, so cancellation still works, but a slow or
// hung media endpoint cannot burn the whole cycle budget.
func (p *Prober) mediaProbeContext(parent context.Context) (context.Context, context.CancelFunc) {
	if p.mediaTimeout <= 0 {
		return parent, func() {}
	}
	return context.WithTimeout(parent, p.mediaTimeout)
}

// NoteModelError records the provider's failure text for one model; an empty
// text clears it.
func (p *Prober) NoteModelError(modelID, text string) {
	p.lastErrMu.Lock()
	defer p.lastErrMu.Unlock()
	if p.lastErr == nil {
		p.lastErr = map[string]string{}
	}
	if text == "" {
		delete(p.lastErr, modelID)
		return
	}
	p.lastErr[modelID] = text
}

// ModelError returns the last provider failure text for a model.
func (p *Prober) ModelError(modelID string) string {
	p.lastErrMu.Lock()
	defer p.lastErrMu.Unlock()
	return p.lastErr[modelID]
}

// probeErrorDetail extracts the human-readable reason from a provider error
// body: NVIDIA answers RFC7807 ({"status":..,"title":..,"detail":..}), the
// genai host answers {"error": "..."} and plain gateways answer text.
func probeErrorDetail(body []byte) string {
	trimmed := strings.TrimSpace(string(body))
	if trimmed == "" || trimmed == "null" {
		return ""
	}
	var rfc7807 struct {
		Detail string `json:"detail"`
		Title  string `json:"title"`
	}
	if json.Unmarshal(body, &rfc7807) == nil && rfc7807.Detail != "" {
		return rfc7807.Detail
	}
	var envelope struct {
		Error any `json:"error"`
	}
	if json.Unmarshal(body, &envelope) == nil && envelope.Error != nil {
		switch typed := envelope.Error.(type) {
		case string:
			return typed
		case map[string]any:
			if message, ok := typed["message"].(string); ok {
				return message
			}
		}
	}
	if len(trimmed) > 200 {
		trimmed = trimmed[:200] + "..."
	}
	return trimmed
}

// SetRoutes installs the per-model route map from a catalog fetch.
func (p *Prober) SetRoutes(routes map[string]string) {
	p.routeMu.Lock()
	defer p.routeMu.Unlock()
	if len(routes) == 0 {
		p.routes = nil
		return
	}
	p.routes = make(map[string]string, len(routes))
	for id, route := range routes {
		p.routes[id] = route
	}
}

// route returns the route one model must be probed on.
func (p *Prober) route(modelID string) string {
	p.routeMu.Lock()
	defer p.routeMu.Unlock()
	if route, ok := p.routes[modelID]; ok && route != "" {
		return route
	}
	return "/chat/completions"
}

// apiURL joins a family base URL with an endpoint path, honouring the two
// shapes providers use: a base that already ends in /v1 (".../v1" + a route
// like /chat/completions) and a base that does not (Coarena's ".../api", whose
// routes are /v1/chat/completions).
func apiURL(base, path string) string {
	trimmed := strings.TrimRight(strings.TrimSpace(base), "/")
	route := path
	switch {
	case strings.HasPrefix(route, "/v1/"):
		// A catalog route carries its own version segment: drop the base's.
		return strings.TrimSuffix(trimmed, "/v1") + route
	case strings.HasSuffix(trimmed, "/v1"):
		return trimmed + route
	default:
		return trimmed + "/v1" + route
	}
}

// maxTokensComplaint reports whether an error body complains about the request
// token budget (a model whose minimum max_tokens is above the probe's).
func maxTokensComplaint(body []byte) bool {
	text := strings.ToLower(string(body))
	for _, marker := range []string{"max_tokens", "max tokens", "minimum", "too low", "must be greater", "between 1 and"} {
		if strings.Contains(text, marker) {
			return true
		}
	}
	return false
}

// bumpMaxTokens rebuilds a probe request with a realistic token budget.
func bumpMaxTokens(req *http.Request) (*http.Request, bool) {
	if req.GetBody == nil {
		return nil, false
	}
	body, err := req.GetBody()
	if err != nil {
		return nil, false
	}
	data, err := io.ReadAll(io.LimitReader(body, 1<<20))
	if err != nil {
		return nil, false
	}
	var payload map[string]any
	if json.Unmarshal(data, &payload) != nil {
		return nil, false
	}
	payload["max_tokens"] = 1024
	encoded, err := json.Marshal(payload)
	if err != nil {
		return nil, false
	}
	cloned := req.Clone(req.Context())
	cloned.Body = io.NopCloser(bytes.NewReader(encoded))
	cloned.ContentLength = int64(len(encoded))
	return cloned, true
}

// NonChatModels lists the catalog ids the provider serves from a route that is
// not a chat endpoint (a judge/decision/custom surface such as /v1/systemone).
// They are excluded from every chat allowlist: a chat client cannot speak them.
func (c modelCatalog) NonChatModels() []string {
	if len(c.Endpoints) == 0 {
		return nil
	}
	var out []string
	for id, route := range c.Endpoints {
		if isChatRoute(route) {
			continue
		}
		out = append(out, id)
	}
	return out
}

// isChatRoute reports whether an endpoint route is a chat-completions route.
// A responses route is also a chat route for families that speak Responses
// (the probe uses chat, which Responses-only gateways do not expose, so it is
// listed here for documentation; the prober treats it as non-chat only when
// the family has no chat route).
func isChatRoute(route string) bool {
	switch strings.TrimRight(route, "/") {
	case "/v1/chat/completions", "/chat/completions", "/v1/completions":
		return true
	}
	return false
}
