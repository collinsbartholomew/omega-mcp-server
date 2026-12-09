// Package bridge is the in-process provider bridge: one HTTP listener that
// speaks OpenAI Chat/Responses shapes and the Gemini generateContent shape, so
// any client (including Antigravity's Gemini-only CLI) can use the managed
// accounts. It rotates accounts per model, honours tier/limit state produced by
// the daemon, and exposes MCP tools.
package bridge

import (
	"bytes"
	"context"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"sort"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"omega/internal/memory"
)

// Account is one upstream account the bridge may use.
type Account struct {
	ID         string // provider id (nvidia1, tokenharbor2, ...)
	Family     string // nvidia, tokenharbor
	BaseURL    string
	Key        string
	FreeSuffix bool // mixed free/paid provider (Token Harbor)
}

// Config is the bridge runtime configuration.
type Config struct {
	Bind         string
	Port         int
	AuthToken    string
	Rotation     string // least_used | round_robin | sticky
	Cooldown     time.Duration
	ModelsPolicy string // free_only | all
	Accounts     []Account
	// AllowAnonymous explicitly permits an empty AuthToken. Without it the
	// bridge refuses to start when AuthToken is empty, because serving paid
	// keys without auth is almost always a misconfiguration.
	AllowAnonymous bool
	// StateDir is the daemon provider state directory (account/model limits).
	StateDir string
	Memory   memory.Config
	// ToolOutputCap bounds every MCP tool result in characters (0 = default).
	ToolOutputCap int
	// MCPModels scopes the MCP surfaces (empty = everything).
	MCPModels []string
	Logger    *slog.Logger
}

// CatalogEntry is one model served by the bridge.
type CatalogEntry struct {
	// SeenAt records when the entry last served, so the roster can age a
	// model out after it stops being served.
	SeenAt    time.Time
	ID        string `json:"id"` // "<family>/<model>"
	Family    string `json:"family"`
	Model     string `json:"model"`
	Free      bool   `json:"free"`
	Label     string `json:"label,omitempty"`
	Context   int    `json:"context_window,omitempty"`
	MaxOutput int    `json:"max_output_tokens,omitempty"`
	// Modalities lists the input types the model accepts. A client that cannot
	// ask the provider (Crush reads it from the allowlist; Codex and Claude Code
	// only see what this catalog serves) learns from here whether images,
	// audio or video may be attached.
	Modalities []string `json:"modalities,omitempty"`
}

// modelCooldowns tracks per-(family/model,account) cooldowns rotating state so a
// single limited model does not bench the account for everything else.
var modelCooldowns sync.Map

func modelCooldownKey(accountID, model string) string { return accountID + "|" + model }

func setModelCooldown(accountID, model string, until time.Time) {
	modelCooldowns.Store(modelCooldownKey(accountID, model), until.UnixNano())
}

// modelCooldownUntil reports when a per-model bench on one account lifts.
func modelCooldownUntil(accountID, model string) (time.Time, bool) {
	value, ok := modelCooldowns.Load(modelCooldownKey(accountID, model))
	if !ok {
		return time.Time{}, false
	}
	until, ok := value.(int64)
	if !ok {
		return time.Time{}, false
	}
	return time.Unix(0, until), true
}

func modelCooling(accountID, model string, now time.Time) bool {
	value, ok := modelCooldowns.Load(modelCooldownKey(accountID, model))
	if !ok {
		return false
	}
	return time.Unix(0, value.(int64)).After(now)
}

type accountState struct {
	account       Account
	usage         atomic.Int64
	cooldownUntil atomic.Int64 // unix nanos
}

// The bridge reads the daemon's persisted tier/limit state without importing
// the daemon (which imports the bridge), so the JSON shapes are declared here.
type persistedAccount struct {
	Tier               string    `json:"tier"`
	PlanName           string    `json:"plan_name,omitempty"`
	OnPlan             bool      `json:"on_plan"`
	PlanExhausted      bool      `json:"plan_exhausted"`
	FreeExhausted      bool      `json:"free_exhausted"`
	ModelsEnabled      bool      `json:"models_enabled"`
	ModelsEnabledKnown bool      `json:"models_enabled_known,omitempty"`
	UsedPct            int       `json:"used_pct"`
	PlanUsedPct        int       `json:"plan_used_pct"`
	FreeModels         []string  `json:"free_models,omitempty"`
	ResetAt            time.Time `json:"reset_at,omitempty"`
	LimitKind          string    `json:"limit_kind,omitempty"`
	LimitUntil         time.Time `json:"limit_until,omitempty"`
}

type persistedModel struct {
	LimitKind  string    `json:"limit_kind,omitempty"`
	LimitUntil time.Time `json:"limit_until,omitempty"`
	// Free is the daemon's verdict on the billing class, used to mark a
	// family's mixed catalog.
	Free bool `json:"free,omitempty"`
	// ImageSupport/AudioSupport/VideoSupport carry the daemon's media-probe
	// verdicts ("yes"/"no") so every surface that lists models can advertise
	// which modalities a model accepts.
	ImageSupport string `json:"image_support,omitempty"`
	AudioSupport string `json:"audio_support,omitempty"`
	VideoSupport string `json:"video_support,omitempty"`
	// ContextWindow and MaxOutputTokens are the caps the daemon recorded for
	// the model, used when the provider's own catalog omits them (NVIDIA's
	// /v1/models carries neither).
	ContextWindow   int `json:"context_window,omitempty"`
	MaxOutputTokens int `json:"max_output_tokens,omitempty"`
}

type persistedProvider struct {
	Models map[string]persistedModel `json:"models"`
}

// Server is the HTTP bridge.
type Server struct {
	cfg    Config
	client *http.Client
	logger *slog.Logger

	mu       sync.RWMutex
	accounts map[string][]*accountState // family -> accounts
	catalog  []CatalogEntry
	byID     map[string]CatalogEntry
	// roster is the union of every catalog served, so a model that is
	// temporarily gated is recognised instead of reported as unknown.
	roster  map[string]CatalogEntry
	rrIndex map[string]int
}

const (
	// maxRequestBodyBytes caps request bodies (OpenAI and Gemini) so a huge
	// payload fails fast with 413 instead of being truncated into a decoder.
	maxRequestBodyBytes = int64(32 << 20)
)

// nonStreamUpstreamTimeout bounds non-streaming upstream requests. Streaming
// requests carry no total deadline: they are bounded per-hop by
// ResponseHeaderTimeout and stay open as long as the upstream streams.
//
// The bound is generous because the failure it prevents is the expensive kind:
// a reasoning model can spend minutes on one turn, and a provider queue holds a
// request while the model warms up. Cutting that short answers a turn the
// client would have waited for, and the retry the client then performs costs
// more than the wait did.
var nonStreamUpstreamTimeout = 300 * time.Second

// upstreamContext applies the request-scoped deadline policy: non-streaming
// upstream calls get a bounded context, streaming calls inherit the caller's
// context untouched so they can run as long as the model keeps producing.
func upstreamContext(ctx context.Context, stream bool) (context.Context, context.CancelFunc) {
	if stream {
		return ctx, func() {}
	}
	return context.WithTimeout(ctx, nonStreamUpstreamTimeout)
}

// New creates a bridge (call RefreshCatalog to populate models).
func New(cfg Config) *Server {
	logger := cfg.Logger
	if logger == nil {
		logger = slog.Default()
	}
	server := &Server{
		cfg: cfg, logger: logger, rrIndex: map[string]int{},
		client: &http.Client{Transport: &http.Transport{
			Proxy: http.ProxyFromEnvironment, ForceAttemptHTTP2: true,
			MaxIdleConns: 200, MaxIdleConnsPerHost: 50, IdleConnTimeout: 90 * time.Second,
			// A model that thinks before its first byte (or a provider queue
			// holding the request) exceeds the 30s a cold default allows, and
			// the failure reaches the client as a 503 on a model that answers
			// every later turn. The warmup absorbs the cold case; this bound
			// covers the rest.
			ResponseHeaderTimeout: 300 * time.Second,
			ExpectContinueTimeout: 10 * time.Second,
		}},
		accounts: map[string][]*accountState{},
		byID:     map[string]CatalogEntry{},
	}
	for _, account := range cfg.Accounts {
		server.accounts[account.Family] = append(server.accounts[account.Family], &accountState{account: account})
	}
	return server
}

func bytesReader(data []byte) io.Reader { return bytes.NewReader(data) }

// errBodyTooLarge is returned by readLimitedBody when the body exceeds the
// limit; callers map it to 413.
var errBodyTooLarge = errors.New("request body exceeds limit")

// readLimitedBody is the shared limited reader for request bodies: it reads at
// most limit bytes and reports errBodyTooLarge when the body is larger, so the
// caller can answer 413 instead of silently truncating.
func readLimitedBody(body io.Reader, limit int64) ([]byte, error) {
	data, err := io.ReadAll(io.LimitReader(body, limit+1))
	if err != nil {
		return nil, err
	}
	if int64(len(data)) > limit {
		return nil, errBodyTooLarge
	}
	return data, nil
}

func readAll(body io.Reader) []byte {
	data, _ := io.ReadAll(io.LimitReader(body, 64<<20))
	return data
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

// limitScope says what a provider status limits: the whole account (the key
// is rate-limited, out of balance, unauthorized, or the endpoint is busy —
// bench the key) or one model on one account (the model is not routed on that
// key, or the request timed out — bench that model and keep the key routable
// for everything else).
type limitScope int

const (
	limitNone limitScope = iota
	limitAccount
	limitModel
)

// limitScopeFor classifies a provider's HTTP status by what it limits. Only
// the statuses in this table rotate; an error the caller must fix (400, 413,
// 422) is passed through untouched.
func limitScopeFor(status int) limitScope {
	switch status {
	case 0: // transport error: the host did not answer at all
		return limitAccount
	case http.StatusTooManyRequests, http.StatusPaymentRequired, http.StatusForbidden,
		http.StatusUnauthorized, http.StatusRequestTimeout, http.StatusConflict,
		http.StatusTooEarly:
		return limitAccount
	case http.StatusNotFound, http.StatusGone:
		// One key not routing a model says nothing about the next account's
		// copy of it, and nothing about this account's other models.
		return limitModel
	}
	if status >= 500 {
		return limitAccount
	}
	return limitNone
}

// rateLimitedStatus reports whether an HTTP status is a provider-side limit
// that should bench something; client errors (other 4xx) must not.
func rateLimitedStatus(status int) bool {
	return limitScopeFor(status) != limitNone
}

// relayWidestRetryAfter makes a relayed provider response carry the longest
// Retry-After seen across the rotation, not just the one the first account
// happened to send: a client that backs off should wait for the account that
// recovers last.
func relayWidestRetryAfter(resp *http.Response, widest time.Duration) {
	if resp == nil || widest <= 0 {
		return
	}
	if retryAfterFrom(resp) >= widest {
		return
	}
	resp.Header.Set("Retry-After", strconv.Itoa(retryAfterSeconds(widest)))
}

// overloadBench is how long an account that answered "service is busy" is
// stood down. A queue depth clears in seconds, so the account returns to the
// rotation almost immediately instead of being benched for the whole cooldown
// while its siblings absorb the traffic.
const overloadBench = 15 * time.Second

// isOverloadStatus reports whether a status means "the endpoint is busy"
// rather than "this key may not be used right now".
func isOverloadStatus(status int) bool {
	switch status {
	case http.StatusServiceUnavailable, http.StatusBadGateway, http.StatusGatewayTimeout:
		return true
	}
	return false
}

// sha256Digest returns a comparable digest so token length is not leaked by an
// early length check.
func sha256Digest(text string) []byte {
	sum := sha256.Sum256([]byte(text))
	return sum[:]
}

// candidateCredentials lists every credential source a client may use. Auth
// accepts when ANY source matches, so a client that sends a stale bearer token
// plus a fresh x-goog-api-key (or ?key=) is not rejected first-source-wins.
func candidateCredentials(r *http.Request) []string {
	var candidates []string
	if auth := r.Header.Get("Authorization"); strings.HasPrefix(auth, "Bearer ") {
		candidates = append(candidates, strings.TrimPrefix(auth, "Bearer "))
	}
	if key := r.Header.Get("x-goog-api-key"); key != "" {
		candidates = append(candidates, key)
	}
	// x-api-key is the Anthropic Messages contract (Claude Code sends it for
	// ANTHROPIC_API_KEY), and the bridge speaks that surface, so it is a
	// credential source here too.
	if key := r.Header.Get("x-api-key"); key != "" {
		candidates = append(candidates, key)
	}
	if key := r.URL.Query().Get("key"); key != "" {
		candidates = append(candidates, key)
	}
	return candidates
}

// requestAuthorized reports whether any credential source carries the token.
// Tokens themselves are never logged.
func (s *Server) requestAuthorized(r *http.Request) bool {
	expected := sha256Digest(s.cfg.AuthToken)
	for _, provided := range candidateCredentials(r) {
		if subtle.ConstantTimeCompare(sha256Digest(provided), expected) == 1 {
			return true
		}
	}
	return false
}

// containsModel matches both the free-suffixed and bare model id forms.
func containsModel(ids []string, model string) bool {
	for _, id := range ids {
		if id == model || id+":free" == model || strings.TrimSuffix(model, ":free") == id {
			return true
		}
	}
	return false
}

// Handler mounts every route behind token auth.
func (s *Server) Handler() http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("/v1/models", s.auth(s.handleModels))
	mux.HandleFunc("/v1/chat/completions", s.auth(s.handleChat))
	mux.HandleFunc("/v1/responses", s.authResponses(s.handleResponses))
	// Some Responses clients are configured with the bridge root as base_url,
	// so the unprefixed path is served too.
	mux.HandleFunc("/responses", s.authResponses(s.handleResponses))
	// Claude Code speaks the Anthropic Messages API and has no custom-provider
	// support beyond ANTHROPIC_BASE_URL, so the bridge serves that surface too.
	mux.HandleFunc("/v1/messages", s.auth(s.handleAnthropicMessages))
	mux.HandleFunc("/v1beta/models", s.auth(s.handleGeminiModels))
	mux.HandleFunc("/v1beta/models/", s.auth(s.handleGeminiModel))
	mux.HandleFunc("/v1/limits", s.auth(s.handleLimits))
	mux.HandleFunc("/healthz", s.handleHealth)
	return mux
}

func (s *Server) auth(next http.HandlerFunc) http.HandlerFunc {
	return s.authWith(next, func(w http.ResponseWriter) {
		writeJSON(w, http.StatusUnauthorized, map[string]string{"error": "unauthorized"})
	})
}

// authResponses is the same credential check with the Responses error envelope,
// so Codex CLI can parse an auth failure like any other API error.
func (s *Server) authResponses(next http.HandlerFunc) http.HandlerFunc {
	return s.authWith(next, func(w http.ResponseWriter) {
		writeResponsesError(w, http.StatusUnauthorized, "unauthorized", "invalid_request_error", "invalid_api_key", 0)
	})
}

// authWith applies the mandatory token check and lets each surface render its
// own unauthorized body.
func (s *Server) authWith(next http.HandlerFunc, unauthorized func(http.ResponseWriter)) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if s.cfg.AuthToken == "" {
			// Only reachable with an explicit AllowAnonymous configuration; Run
			// refuses to start an unauthenticated bridge otherwise.
			next(w, r)
			return
		}
		if !s.requestAuthorized(r) {
			unauthorized(w)
			return
		}
		next(w, r)
	}
}

func writeJSON(w http.ResponseWriter, status int, value any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(value)
}

func (s *Server) handleHealth(w http.ResponseWriter, r *http.Request) {
	s.mu.RLock()
	models := len(s.catalog)
	s.mu.RUnlock()
	writeJSON(w, http.StatusOK, map[string]any{"status": "ok", "models": models})
}

// handleModels serves the OpenAI model list (family-qualified ids, free flag).
func (s *Server) handleModels(w http.ResponseWriter, r *http.Request) {
	s.mu.RLock()
	entries := append([]CatalogEntry(nil), s.catalog...)
	s.mu.RUnlock()
	data := make([]map[string]any, 0, len(entries))
	for _, entry := range entries {
		payload := map[string]any{
			"id": entry.ID, "object": "model", "created": 0, "owned_by": entry.Family,
			"free": entry.Free, "context_length": entry.Context,
		}
		// Codex's model picker reads context_window and max_output_tokens from
		// this list, so the provider's own numbers are served under both the
		// OpenAI (context_window) and the bridge (context_length) spelling.
		if entry.Context > 0 {
			payload["context_window"] = entry.Context
		}
		if entry.MaxOutput > 0 {
			payload["max_output_tokens"] = entry.MaxOutput
		}
		if len(entry.Modalities) > 0 {
			// OpenAI has no modality field; every client that cares reads this
			// one, and clients that do not ignore unknown keys.
			payload["modalities"] = entry.Modalities
			payload["capabilities"] = map[string]any{
				"vision": containsString(entry.Modalities, "image"),
				"audio":  containsString(entry.Modalities, "audio"),
				"video":  containsString(entry.Modalities, "video"),
			}
		}
		data = append(data, payload)
	}
	writeJSON(w, http.StatusOK, map[string]any{"object": "list", "data": data})
}

// chatPayload is the minimal chat-completions request shape every surface
// decodes: the model selects the account and stream selects the deadline.
type chatPayload struct {
	Model  string `json:"model"`
	Stream bool   `json:"stream"`
}

// chatCall is a decoded, model-resolved chat-completions request ready to be
// forwarded upstream.
type chatCall struct {
	Body   []byte
	Model  string // model id as the client asked (family-qualified or bare)
	Stream bool
	Entry  CatalogEntry
	Bare   string // upstream model id
}

// chatFailure is a request the bridge refused or could not route. Each surface
// renders it with its own error envelope and keeps the HTTP status.
type chatFailure struct {
	Status     int
	Message    string
	Type       string
	Code       string
	RetryAfter time.Duration
}

// readChatBody applies the shared 32 MiB request body cap so the OpenAI chat
// and Responses surfaces fail identically.
func readChatBody(r *http.Request) ([]byte, *chatFailure) {
	body, err := readLimitedBody(r.Body, maxRequestBodyBytes)
	if err != nil {
		if errors.Is(err, errBodyTooLarge) {
			return nil, &chatFailure{
				Status:  http.StatusRequestEntityTooLarge,
				Message: "request body too large", Type: "invalid_request_error", Code: "request_too_large",
			}
		}
		return nil, &chatFailure{
			Status:  http.StatusBadRequest,
			Message: "bad body", Type: "invalid_request_error", Code: "invalid_request",
		}
	}
	return body, nil
}

// prepareChat decodes and resolves a chat-completions body. The Responses
// surface translates its request into the same body first, so model
// resolution, body rewriting and stream detection stay on one path.
func (s *Server) prepareChat(body []byte) (*chatCall, *chatFailure) {
	var payload chatPayload
	if err := json.Unmarshal(body, &payload); err != nil || payload.Model == "" {
		return nil, &chatFailure{
			Status:  http.StatusBadRequest,
			Message: "model is required", Type: "invalid_request_error", Code: "invalid_request",
		}
	}
	entry, bare, ok := s.resolve(payload.Model)
	if !ok {
		// A model the bridge has served before is not unknown: it is gated
		// right now (a benched account, a probe in flight), which is a
		// retryable condition rather than the operator's typo. Only a model
		// this bridge has never served is a configuration error, and that
		// failure still carries what is served and what was meant.
		if rosterEntry, since, ok := s.rosterEntry(payload.Model); ok {
			return nil, &chatFailure{
				Status:  http.StatusServiceUnavailable,
				Message: fmt.Sprintf("model %s is known but not being served right now (last served %s ago); it will return when the account recovers", rosterEntry.ID, since.Round(time.Minute)),
				Type:    "server_error", Code: "model_unavailable",
			}
		}
		return nil, &chatFailure{
			Status:  http.StatusNotFound,
			Message: unknownModelMessage(s.servedIDs(), payload.Model),
			Type:    "invalid_request_error", Code: "model_not_found",
		}
	}
	return &chatCall{
		Body: rewriteModel(body, bare), Model: payload.Model, Stream: payload.Stream,
		Entry: entry, Bare: bare,
	}, nil
}

// executeChat sends a prepared call through account rotation and records the
// outcome against account state. Upstream client errors are returned as a
// response (so each surface can pass the status through); routing failures and
// exhausted rotations become chatFailure values.
func (s *Server) executeChat(ctx context.Context, call *chatCall, headers http.Header) (*http.Response, *chatFailure) {
	resp, accountID, err := s.forward(ctx, call.Entry.Family, call.Bare, call.Entry.Free, "/chat/completions", call.Body, headers)
	if err != nil {
		failure := &chatFailure{
			Status: http.StatusServiceUnavailable, Message: err.Error(),
			Type: "server_error", Code: "service_unavailable",
		}
		if le, isLimited := err.(*LimitExhausted); isLimited {
			failure.Status = http.StatusTooManyRequests
			failure.Type = "rate_limit_error"
			failure.Code = "rate_limit_exceeded"
			failure.RetryAfter = le.RetryAfter
		}
		return nil, failure
	}
	if resp.StatusCode >= 200 && resp.StatusCode < 300 {
		s.noteSuccess(accountID)
	} else {
		s.noteFailure(accountID, resp.StatusCode, retryAfterFrom(resp))
	}
	return resp, nil
}

// writeChatFailure renders a chatFailure in the chat-completions error shape.
func writeChatFailure(w http.ResponseWriter, failure *chatFailure) {
	if seconds := retryAfterSeconds(failure.RetryAfter); seconds > 0 {
		w.Header().Set("Retry-After", strconv.Itoa(seconds))
	}
	writeJSON(w, failure.Status, map[string]string{"error": failure.Message})
}

// handleChat proxies OpenAI chat completions, rotating accounts per model.
func (s *Server) handleChat(w http.ResponseWriter, r *http.Request) {
	body, failure := readChatBody(r)
	if failure != nil {
		writeChatFailure(w, failure)
		return
	}
	call, failure := s.prepareChat(body)
	if failure != nil {
		writeChatFailure(w, failure)
		return
	}
	// Non-streaming upstream calls get a bounded context; streaming calls must
	// stay open for as long as the model keeps producing tokens.
	ctx, cancel := upstreamContext(r.Context(), call.Stream)
	defer cancel()
	resp, failure := s.executeChat(ctx, call, r.Header)
	if failure != nil {
		writeChatFailure(w, failure)
		return
	}
	defer func() { _ = resp.Body.Close() }()
	streaming := call.Stream || strings.HasPrefix(strings.ToLower(resp.Header.Get("Content-Type")), "text/event-stream")
	copyHeaders(w.Header(), resp.Header)
	if streaming {
		// Stop proxies (nginx and friends) from buffering the SSE stream.
		w.Header().Set("X-Accel-Buffering", "no")
	}
	w.WriteHeader(resp.StatusCode)
	if streaming {
		if flusher, ok := w.(http.Flusher); ok {
			flusher.Flush() // flush headers so the client sees the stream open
		}
		_, _ = io.CopyBuffer(newFlushingWriter(w), resp.Body, make([]byte, 32<<10))
		return
	}
	_, _ = io.Copy(w, resp.Body)
}

// flushingWriter flushes after every Write so SSE chunks reach the client as
// they arrive instead of sitting in buffers.
type flushingWriter struct {
	http.ResponseWriter
	flusher http.Flusher
}

func newFlushingWriter(w http.ResponseWriter) *flushingWriter {
	fw := &flushingWriter{ResponseWriter: w}
	if flusher, ok := w.(http.Flusher); ok {
		fw.flusher = flusher
	}
	return fw
}

func (w *flushingWriter) Write(p []byte) (int, error) {
	n, err := w.ResponseWriter.Write(p)
	if err == nil && w.flusher != nil {
		w.flusher.Flush()
	}
	return n, err
}

func (w *flushingWriter) Flush() {
	if w.flusher != nil {
		w.flusher.Flush()
	}
}

func (s *Server) resolve(id string) (CatalogEntry, string, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	if entry, ok := s.byID[id]; ok {
		return entry, entry.Model, true
	}
	// Bare ids are accepted when unambiguous: a client that types the model
	// without its family prefix still resolves, and the entry it reaches
	// forwards the id the provider actually accepts (Model keeps it in full).
	for _, entry := range s.catalog {
		if entry.Model == id {
			return entry, entry.Model, true
		}
		if slash := strings.Index(entry.ID, "/"); slash >= 0 && entry.ID[slash+1:] == id {
			return entry, entry.Model, true
		}
	}
	return CatalogEntry{}, "", false
}

func rewriteModel(body []byte, model string) []byte {
	var payload map[string]any
	if err := json.Unmarshal(body, &payload); err != nil {
		return body
	}
	payload["model"] = model
	out, err := json.Marshal(payload)
	if err != nil {
		return body
	}
	return out
}

// copyClientHeaders forwards safe client headers only; Authorization, the
// Gemini key header and query credentials must never leak upstream.
func copyClientHeaders(dst, src http.Header) {
	for key, values := range src {
		switch strings.ToLower(key) {
		case "authorization", "x-goog-api-key", "x-api-key", "api-key", "host", "content-length":
			continue
		}
		for _, value := range values {
			dst.Add(key, value)
		}
	}
}

func copyHeaders(dst, src http.Header) {
	for key, values := range src {
		switch http.CanonicalHeaderKey(key) {
		case "Content-Length", "Transfer-Encoding", "Connection":
			continue
		}
		for _, value := range values {
			dst.Add(key, value)
		}
	}
}

// forward sends a request to an eligible account, rotating on any provider
// rate/account limit (429, 402, 403, 5xx). Client errors such as 400/404 are
// passed through untouched and never rotate or bench an account. The largest
// Retry-After seen across failed upstream responses is carried into
// LimitExhausted so clients can back off correctly.
//
// A provider that answers a server-busy status (503/502/504) is asking the
// caller to wait, not reporting a broken account: when every account is busy
// the bridge waits the provider's own hint (five seconds by default, capped at
// ten) and retries the whole rotation once, so a transient overload serves the
// turn instead of failing the agent run.
func (s *Server) forward(ctx context.Context, family, model string, free bool, path string, body []byte, headers http.Header) (*http.Response, string, error) {
	accounts := s.eligible(family, model, free)
	if len(accounts) == 0 {
		// Every account of the family is unavailable for this model right now.
		// The reasons are the difference between a transient bench and a
		// configuration error, so they travel with the message.
		reasons := s.ineligibleReasons(family, model, free, time.Now())
		if len(reasons) == 0 {
			return nil, "", fmt.Errorf("no eligible account for %s", model)
		}
		return nil, "", fmt.Errorf("no eligible account for %s: %s", model, strings.Join(reasons, "; "))
	}
	order := s.order(accounts)
	// Establish the connection before the turn needs it: a slow model's first
	// response can outlast a cold connection's patience, and the warmup is
	// parallel across the accounts that can serve the model.
	s.warmAccounts(ctx, order, model)
	const busyRounds = 2
	var lastErr error
	var maxRetryAfter time.Duration
	anyLimited := false
	accountLimited := false
	// lastUnroutable is the provider's own answer for a model no account could
	// serve (404/410): it is relayed instead of a synthetic 429, so the client
	// sees why the model is unavailable.
	var lastUnroutable *http.Response
	for round := 0; round < busyRounds; round++ {
		busyOnly := true
		anyLimited = false
		if round > 0 {
			wait := 5 * time.Second
			if maxRetryAfter > 0 && maxRetryAfter < wait {
				wait = maxRetryAfter
			}
			s.logger.Debug("bridge waiting out provider overload", "wait", wait.String(), "round", round)
			select {
			case <-ctx.Done():
				return nil, "", ctx.Err()
			case <-time.After(wait):
			}
		}
		for _, account := range order {
			request, err := http.NewRequestWithContext(ctx, http.MethodPost, strings.TrimRight(account.account.BaseURL, "/")+path, bytesReader(body))
			if err != nil {
				return nil, "", err
			}
			copyClientHeaders(request.Header, headers)
			request.Header.Set("Authorization", "Bearer "+account.account.Key)
			request.Header.Set("Content-Type", "application/json")
			resp, err := s.client.Do(request)
			if err != nil {
				lastErr = err
				busyOnly = false
				s.noteFailure(account.account.ID, 0, 0)
				continue
			}
			switch limitScopeFor(resp.StatusCode) {
			case limitNone:
				// A turn that reached the provider established the connection,
				// so the account is warm for this model without a separate
				// probe being worth its round trip.
				markWarm(account.account.ID, model)
				return resp, account.account.ID, nil
			case limitModel:
				// The model is not routable on this key. Bench the model on this
				// account only — the key stays eligible for its other models and
				// the next account gets its chance at this one.
				after := retryAfterFrom(resp)
				s.noteModelFailure(account.account.ID, model, resp.StatusCode, after)
				busyOnly = false
				anyLimited = true
				if lastUnroutable == nil {
					lastUnroutable = resp
				} else {
					_ = resp.Body.Close()
				}
				lastErr = fmt.Errorf("provider %s does not serve %s (HTTP %d)", account.account.ID, model, resp.StatusCode)
				continue
			case limitAccount:
				after := retryAfterFrom(resp)
				if after > maxRetryAfter {
					maxRetryAfter = after
				}
				if resp.StatusCode < 500 {
					busyOnly = false
				}
				anyLimited = true
				accountLimited = true
				// A provider-side overload (503/502/504) is a queue depth, not a
				// broken key: the account is stood down for seconds, not for the
				// whole cooldown, so the next request already spreads back to it.
				// A real limit (429/402/403) benches for its Retry-After or the
				// configured cooldown.
				bench := s.cfg.Cooldown
				if isOverloadStatus(resp.StatusCode) {
					bench = overloadBench
					if after > 0 && after < bench {
						bench = after
					}
					s.logger.Warn("bridge rotating after provider overload", "provider", account.account.ID, "status", resp.StatusCode, "stand_down", bench.String())
				} else {
					s.logger.Warn("bridge rotating after provider limit", "provider", account.account.ID, "status", resp.StatusCode, "retry_after", after.String())
				}
				s.noteFailure(account.account.ID, resp.StatusCode, bench)
				s.noteModelFailure(account.account.ID, model, resp.StatusCode, bench)
				// The provider's own answer survives so a caller that must see the
				// truth (every account busy) is answered with the truth.
				if lastUnroutable == nil {
					lastUnroutable = resp
				} else {
					_ = resp.Body.Close()
				}
				lastErr = fmt.Errorf("provider %s returned HTTP %d", account.account.ID, resp.StatusCode)
				continue
			}
		}
		// Every account reported a provider-side overload: wait once and try
		// the whole rotation again before giving up.
		if !(anyLimited && busyOnly && round+1 < busyRounds) {
			break
		}
	}
	if accountLimited {
		// When every account answered the same way, the client is told what the
		// provider said: an overload relays the provider's own status and body,
		// and a quota keeps the 429 with the Retry-After collected here. A
		// synthetic 429 over a real 503 makes a recoverable overload look like
		// an exhausted quota.
		if lastUnroutable != nil {
			relayWidestRetryAfter(lastUnroutable, maxRetryAfter)
			return lastUnroutable, "", nil
		}
		return nil, "", &LimitExhausted{RetryAfter: maxRetryAfter}
	}
	if lastUnroutable != nil {
		relayWidestRetryAfter(lastUnroutable, maxRetryAfter)
		return lastUnroutable, "", nil
	}
	if lastErr == nil {
		lastErr = &LimitExhausted{}
	}
	return nil, "", lastErr
}

// ineligibleReasons explains, per account, why eligible() skipped it. The
// message a client sees when every account is skipped should say which
// accounts were unavailable and until when, because "no eligible account"
// alone sends the reader looking for a config problem that does not exist.
func (s *Server) ineligibleReasons(family, model string, free bool, now time.Time) []string {
	s.mu.RLock()
	accounts := append([]*accountState(nil), s.accounts[family]...)
	s.mu.RUnlock()
	reasons := make([]string, 0, len(accounts))
	for _, account := range accounts {
		if until := account.cooldownUntil.Load(); until > now.UnixNano() {
			reasons = append(reasons, fmt.Sprintf("%s until %s (provider limit)", account.account.ID, time.Unix(0, until).Format("15:04:05")))
			continue
		}
		if modelCooling(account.account.ID, model, now) {
			if until, ok := modelCooldownUntil(account.account.ID, model); ok {
				reasons = append(reasons, fmt.Sprintf("%s for this model until %s", account.account.ID, until.Format("15:04:05")))
				continue
			}
			reasons = append(reasons, fmt.Sprintf("%s for this model", account.account.ID))
			continue
		}
		state := s.loadAccountState(account.account.ID)
		if free {
			if state.FreeExhausted {
				reasons = append(reasons, fmt.Sprintf("%s free tier exhausted", account.account.ID))
			}
			continue
		}
		if !state.OnPlan {
			reasons = append(reasons, fmt.Sprintf("%s not on a plan", account.account.ID))
		}
	}
	if len(accounts) == 0 {
		reasons = append(reasons, "no accounts for this family")
	}
	return reasons
}

// eligible filters accounts by tier/limit state for the model class.
func (s *Server) eligible(family, model string, free bool) []*accountState {
	s.mu.RLock()
	accounts := append([]*accountState(nil), s.accounts[family]...)
	s.mu.RUnlock()
	now := time.Now()
	var out []*accountState
	for _, account := range accounts {
		if until := account.cooldownUntil.Load(); until > now.UnixNano() {
			continue
		}
		if modelCooling(account.account.ID, model, now) {
			continue
		}
		state := s.loadAccountState(account.account.ID)
		if free {
			if state.FreeExhausted {
				continue
			}
			if state.ModelsEnabledKnown && !state.ModelsEnabled {
				continue
			}
			if len(state.FreeModels) > 0 && !containsModel(state.FreeModels, model) {
				continue
			}
		} else if !state.OnPlan || state.PlanExhausted {
			continue
		}
		if state.LimitKind != "" && (state.LimitUntil.IsZero() || state.LimitUntil.After(now)) {
			continue
		}
		if ms, ok := s.loadModelState(account.account.ID, model); ok && ms.LimitKind != "" && (ms.LimitUntil.IsZero() || ms.LimitUntil.After(now)) {
			continue
		}
		out = append(out, account)
	}
	return out
}

func (s *Server) order(accounts []*accountState) []*accountState {
	switch strings.ToLower(s.cfg.Rotation) {
	case "round_robin":
		s.mu.Lock()
		index := s.rrIndex[""] % len(accounts)
		s.rrIndex[""]++
		s.mu.Unlock()
		return append(append([]*accountState{}, accounts[index:]...), accounts[:index]...)
	case "sticky":
		return accounts
	default: // least_used
		sort.SliceStable(accounts, func(i, j int) bool {
			return accounts[i].usage.Load() < accounts[j].usage.Load()
		})
		return accounts
	}
}

func (s *Server) noteSuccess(accountID string) {
	for _, accounts := range s.accounts {
		for _, account := range accounts {
			if account.account.ID == accountID {
				account.usage.Add(1)
				account.cooldownUntil.Store(0)
			}
		}
	}
}

// noteFailure benches an account for a provider-side limit only. rateLimited
// covers 429/403/402 and 5xx; client errors (other 4xx) must not punish the
// account. Retry-After wins over the configured cooldown.
func (s *Server) noteFailure(accountID string, status int, retryAfter time.Duration) {
	if !rateLimitedStatus(status) {
		return
	}
	until := time.Now().Add(s.cfg.Cooldown)
	if retryAfter > 0 {
		until = time.Now().Add(retryAfter)
	}
	for _, accounts := range s.accounts {
		for _, account := range accounts {
			if account.account.ID == accountID {
				account.cooldownUntil.Store(until.UnixNano())
			}
		}
	}
}

// noteModelFailure benches one account for a single model, leaving the rest of
// its models routable (mirrors the daemon's per-model limits).
func (s *Server) noteModelFailure(accountID, model string, status int, retryAfter time.Duration) {
	if !rateLimitedStatus(status) {
		return
	}
	until := time.Now().Add(s.cfg.Cooldown)
	if retryAfter > 0 {
		until = time.Now().Add(retryAfter)
	}
	setModelCooldown(accountID, model, until)
}

// handleLimits exposes the account/model limit state the daemon persists.
// handleLimits exposes the account/model limit state the daemon persists:
// the tier and plan an account is on, how much of the allowance is spent and
// when it resets, plus any live limit. An operator reading this knows why a
// family is unavailable without tailing the daemon's journal.
func (s *Server) handleLimits(w http.ResponseWriter, r *http.Request) {
	type accountLimit struct {
		Provider  string `json:"provider"`
		Tier      string `json:"tier"`
		Plan      string `json:"plan,omitempty"`
		OnPlan    bool   `json:"on_plan,omitempty"`
		Kind      string `json:"limit_kind,omitempty"`
		Until     string `json:"limit_until,omitempty"`
		Reset     string `json:"reset_at,omitempty"`
		UsedPct   int    `json:"used_pct,omitempty"`
		Exhausted bool   `json:"exhausted,omitempty"`
	}
	var out []accountLimit
	seen := map[string]bool{}
	for _, accounts := range s.accounts {
		for _, account := range accounts {
			if seen[account.account.ID] {
				continue
			}
			seen[account.account.ID] = true
			state := s.loadAccountState(account.account.ID)
			out = append(out, accountLimit{
				Provider: account.account.ID, Tier: state.Tier, Plan: state.PlanName,
				OnPlan: state.OnPlan,
				Kind:   state.LimitKind, Until: stringifyTime(state.LimitUntil),
				Reset:     stringifyTime(state.ResetAt),
				UsedPct:   state.UsedPct,
				Exhausted: state.FreeExhausted || state.PlanExhausted,
			})
		}
	}
	writeJSON(w, http.StatusOK, map[string]any{"accounts": out})
}

func stringifyTime(t time.Time) string {
	if t.IsZero() {
		return ""
	}
	return t.UTC().Format(time.RFC3339)
}

// retryAfterSeconds rounds a duration up to whole seconds for the Retry-After
// header (a sub-second hint must not serialize as 0).
func retryAfterSeconds(d time.Duration) int {
	if d <= 0 {
		return 0
	}
	return int((d + time.Second - 1) / time.Second)
}

// Run serves until ctx is done. It refuses to start an unauthenticated bridge:
// with AuthToken empty and no explicit AllowAnonymous, every managed provider
// key would be reachable by anyone who can reach the port.
func (s *Server) Run(ctx context.Context) error {
	if s.cfg.AuthToken == "" && !s.cfg.AllowAnonymous {
		s.logger.Error("bridge refusing to start: no auth token configured",
			"hint", "set bridge.auth_token (or OMEGA_BRIDGE_AUTH_TOKEN) to a non-empty token, or set allow_anonymous=true explicitly to serve without authentication")
		return fmt.Errorf("bridge: auth token is empty and allow_anonymous is not set; refusing to serve unauthenticated")
	}
	server := &http.Server{
		Addr:              fmt.Sprintf("%s:%d", s.cfg.Bind, s.cfg.Port),
		Handler:           s.Handler(),
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       120 * time.Second,
	}
	go func() {
		<-ctx.Done()
		shutdownCtx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
		defer cancel()
		_ = server.Shutdown(shutdownCtx)
	}()
	s.logger.Info("bridge listening", "addr", server.Addr, "models", len(s.Catalog()))
	if err := server.ListenAndServe(); err != nil && err != http.ErrServerClosed {
		return err
	}
	return nil
}

// SetCatalog replaces the served catalog (used by tests and the models CLI).
func (s *Server) SetCatalog(entries []CatalogEntry) {
	byID := make(map[string]CatalogEntry, len(entries))
	for _, entry := range entries {
		byID[entry.ID] = entry
	}
	s.mu.Lock()
	s.catalog = append([]CatalogEntry(nil), entries...)
	s.byID = byID
	s.roster = mergeRoster(s.roster, s.catalog)
	s.mu.Unlock()
}

// Catalog returns a snapshot of the served models.
func (s *Server) Catalog() []CatalogEntry {
	return s.CatalogFor(nil)
}

// CatalogFor returns the catalog filtered by the operator's scope: an empty
// scope returns everything.
func (s *Server) CatalogFor(scope []string) []CatalogEntry {
	s.mu.RLock()
	defer s.mu.RUnlock()
	if len(scope) == 0 {
		return append([]CatalogEntry(nil), s.catalog...)
	}
	allowed := make([]string, 0, len(scope))
	for _, id := range scope {
		if id = strings.TrimSpace(id); id != "" {
			allowed = append(allowed, id)
		}
	}
	out := make([]CatalogEntry, 0, len(s.catalog))
	for _, entry := range s.catalog {
		for _, id := range allowed {
			if entry.ID == id || strings.HasPrefix(entry.ID, strings.TrimSuffix(id, "*")) || id == "*" {
				out = append(out, entry)
				break
			}
		}
	}
	return out
}

// unknownModelMessage builds the "unknown model" failure text: the model as
// asked for, the served ids (or a sample when the catalog is large), and any
// close matches, so the caller can correct the id without a second round trip.
func unknownModelMessage(served []string, asked string) string {
	if len(served) == 0 {
		return "unknown model " + asked + " (no models are being served yet)"
	}
	var b strings.Builder
	b.WriteString("unknown model ")
	b.WriteString(asked)
	shown := served
	if len(shown) > 12 {
		shown = shown[:12]
	}
	b.WriteString("; served models: ")
	b.WriteString(strings.Join(shown, ", "))
	if len(served) > len(shown) {
		b.WriteString(fmt.Sprintf(" (+%d more)", len(served)-len(shown)))
	}
	if matches := closestModels(served, asked, 4); len(matches) > 0 {
		b.WriteString("; did you mean ")
		b.WriteString(strings.Join(matches, ", "))
	}
	b.WriteString("?")
	return b.String()
}

// servedIDs is the catalog's model ids, sorted, for error text.
func (s *Server) servedIDs() []string {
	s.mu.RLock()
	defer s.mu.RUnlock()
	ids := make([]string, 0, len(s.catalog))
	for _, entry := range s.catalog {
		ids = append(ids, entry.ID)
	}
	sort.Strings(ids)
	return ids
}

// closestModels returns the served ids that share the longest suffix or
// substring with the asked-for id, so "gemini-4-argon" suggests the models
// that are actually served.
func closestModels(served []string, asked string, limit int) []string {
	type scored struct {
		id    string
		score int
	}
	var list []scored
	lower := strings.ToLower(asked)
	askedTokens := modelTokens(lower)
	for _, id := range served {
		idLower := strings.ToLower(id)
		bare := idLower
		if slash := strings.Index(bare, "/"); slash >= 0 {
			bare = bare[slash+1:]
		}
		score := commonPrefixLen(lower, bare) + commonPrefixLen(lower, idLower)
		for _, token := range askedTokens {
			if len(token) > 1 && strings.Contains(bare, token) {
				score += len(token)
			}
		}
		if score > 0 {
			list = append(list, scored{id: id, score: score})
		}
	}
	sort.Slice(list, func(i, j int) bool {
		if list[i].score != list[j].score {
			return list[i].score > list[j].score
		}
		return list[i].id < list[j].id
	})
	if len(list) > limit {
		list = list[:limit]
	}
	out := make([]string, 0, len(list))
	for _, entry := range list {
		out = append(out, entry.id)
	}
	return out
}

// modelTokens splits a model id on the separators clients write, keeping the
// pieces that carry meaning (a bare digit segment does not).
func modelTokens(id string) []string {
	fields := strings.FieldsFunc(id, func(r rune) bool {
		return r == '-' || r == '/' || r == '_' || r == '.' || r == ':'
	})
	out := make([]string, 0, len(fields))
	for _, field := range fields {
		if len(field) > 1 {
			out = append(out, field)
		}
	}
	return out
}

// commonPrefixLen is the length of the shared leading run of two strings.
func commonPrefixLen(a, b string) int {
	limit := len(a)
	if len(b) < limit {
		limit = len(b)
	}
	for i := 0; i < limit; i++ {
		if a[i] != b[i] {
			return i
		}
	}
	return limit
}

// rosterEntry reports the roster entry a requested id refers to, and how long
// ago it last served. An id in the roster is a model this bridge has served, so
// a request for it mid-refresh is answered with "known but unavailable" rather
// than an unknown-model dead end.
func (s *Server) rosterEntry(asked string) (CatalogEntry, time.Duration, bool) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	entry, ok := s.roster[asked]
	if !ok {
		for id, candidate := range s.roster {
			if candidate.Model == asked {
				entry, ok = candidate, true
				break
			}
			_ = id
		}
	}
	if !ok {
		return CatalogEntry{}, 0, false
	}
	return entry, time.Since(entry.SeenAt), true
}
