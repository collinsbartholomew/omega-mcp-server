package feed

import (
	"bytes"
	"context"
	"crypto/subtle"
	"encoding/json"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"strings"
	"sync"
	"time"
)

// ModelFeedServer provides HTTP endpoints for the Omega Production MCP server
// to discover available models and API keys with automatic failover.
type ModelFeedServer struct {
	keyPool   *KeyPool
	proxy     *ReverseProxy
	logger    *slog.Logger
	authToken string
	mu        sync.RWMutex
	agents    map[string]*AgentInfo
	baseURL   string
	port      int
}

// AgentInfo tracks a registered agent and its key/model assignments.
type AgentInfo struct {
	ID              string       `json:"id"`
	RegisteredAt    time.Time    `json:"registered_at"`
	LastHeartbeat   time.Time    `json:"last_heartbeat"`
	AssignedKeyID   string       `json:"assigned_key_id,omitempty"`
	PreferredModels []string     `json:"preferred_models,omitempty"`
	Capabilities    []string     `json:"capabilities,omitempty"`
	RequestCount    int64        `json:"request_count"`
	ErrorCount      int64        `json:"error_count"`
	mu              sync.RWMutex `json:"-"`
}

// NewModelFeedServer creates a new model feed server.
func NewModelFeedServer(keyPool *KeyPool, proxy *ReverseProxy, logger *slog.Logger, baseURL string, port int, authToken string) *ModelFeedServer {
	return &ModelFeedServer{
		keyPool:   keyPool,
		proxy:     proxy,
		logger:    logger,
		authToken: authToken,
		agents:    make(map[string]*AgentInfo),
		baseURL:   baseURL,
		port:      port,
	}
}

// RegisterAgent registers an agent with the model feed server.
func (mfs *ModelFeedServer) RegisterAgent(agentID, capabilities string) *AgentInfo {
	mfs.mu.Lock()
	defer mfs.mu.Unlock()

	agent := &AgentInfo{
		ID:            agentID,
		RegisteredAt:  time.Now(),
		LastHeartbeat: time.Now(),
		Capabilities:  parseCapabilities(capabilities),
	}
	mfs.agents[agentID] = agent

	mfs.logger.Info("agent registered", "agent", agentID, "capabilities", capabilities)
	return agent
}

// Heartbeat updates an agent's last heartbeat timestamp.
func (mfs *ModelFeedServer) Heartbeat(agentID string) {
	mfs.mu.Lock()
	defer mfs.mu.Unlock()

	if agent, ok := mfs.agents[agentID]; ok {
		agent.mu.Lock()
		agent.LastHeartbeat = time.Now()
		agent.RequestCount++
		agent.mu.Unlock()
	}
}

// RecordError increments an agent's error count.
func (mfs *ModelFeedServer) RecordError(agentID string) {
	mfs.mu.Lock()
	defer mfs.mu.Unlock()

	if agent, ok := mfs.agents[agentID]; ok {
		agent.mu.Lock()
		agent.ErrorCount++
		agent.mu.Unlock()
	}
}

// AssignKeyToAgent assigns a specific key to an agent for exclusive use.
func (mfs *ModelFeedServer) AssignKeyToAgent(agentID, keyID string) error {
	mfs.mu.Lock()
	defer mfs.mu.Unlock()

	agent, ok := mfs.agents[agentID]
	if !ok {
		return fmt.Errorf("agent %s not registered", agentID)
	}

	if err := mfs.keyPool.AssignKeyToAgent(keyID, agentID); err != nil {
		return err
	}

	agent.mu.Lock()
	agent.AssignedKeyID = keyID
	agent.mu.Unlock()

	mfs.logger.Info("key assigned to agent", "agent", agentID, "key", keyID)
	return nil
}

// ReleaseAgent releases an agent and its key assignments.
func (mfs *ModelFeedServer) ReleaseAgent(agentID string) {
	mfs.mu.Lock()
	defer mfs.mu.Unlock()

	if agent, ok := mfs.agents[agentID]; ok {
		agent.mu.Lock()
		keyID := agent.AssignedKeyID
		agent.AssignedKeyID = ""
		agent.mu.Unlock()

		if keyID != "" {
			mfs.keyPool.ReleaseKeyFromAgent(agentID)
			mfs.logger.Info("agent released", "agent", agentID, "key", keyID)
		}
	}

	delete(mfs.agents, agentID)
}

// GetAvailableModels returns the list of available models across all healthy keys.
func (mfs *ModelFeedServer) GetAvailableModels(agentID string) ([]ModelInfo, error) {
	// Get a healthy key for this agent (this acquires its own lock internally)
	keyEntry := mfs.keyPool.GetHealthyKey(agentID)
	if keyEntry == nil {
		return nil, fmt.Errorf("no healthy API keys available")
	}

	// Return model info based on what we know from the registry/state
	models := mfs.getModelsFromRegistry(keyEntry)
	return models, nil
}

// getModelsFromRegistry returns model information for a given key entry.
// In production, this would query the NVIDIA NIM /models endpoint.
func (mfs *ModelFeedServer) getModelsFromRegistry(keyEntry *KeyEntry) []ModelInfo {
	// Return known media generation models
	models := []ModelInfo{
		{
			ID:           "nvidia/flux.1-dev",
			Name:         "FLUX.1-dev",
			Category:     "image",
			Capabilities: []string{"text_to_image"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/flux.1-schnell",
			Name:         "FLUX.1-schnell",
			Category:     "image",
			Capabilities: []string{"text_to_image"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/flux.2-klein-4b",
			Name:         "FLUX.2 Klein 4B",
			Category:     "image",
			Capabilities: []string{"text_to_image", "image_to_image"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/flux-3-image-klein",
			Name:         "FLUX.3 Image Klein",
			Category:     "image",
			Capabilities: []string{"text_to_image", "image_to_image"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/stable-diffusion-3-medium",
			Name:         "Stable Diffusion 3 Medium",
			Category:     "image",
			Capabilities: []string{"text_to_image"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/stable-diffusion-xl",
			Name:         "Stable Diffusion XL",
			Category:     "image",
			Capabilities: []string{"text_to_image"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/microsoft-trellis",
			Name:         "Microsoft TRELLIS",
			Category:     "3d",
			Capabilities: []string{"text_to_3d", "image_to_3d"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/cosmos3-nano",
			Name:         "Cosmos3 Nano",
			Category:     "video",
			Capabilities: []string{"text_to_video", "image_to_video", "video_to_video"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/stable-video-diffusion",
			Name:         "Stable Video Diffusion",
			Category:     "video",
			Capabilities: []string{"image_to_video"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/magpie-tts-zeroshot",
			Name:         "Magpie TTS ZeroShot",
			Category:     "audio",
			Capabilities: []string{"text_to_speech"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
		{
			ID:           "nvidia/nemotron-voicechat",
			Name:         "Nemotron Voicechat",
			Category:     "audio",
			Capabilities: []string{"speech_to_speech"},
			KeyID:        keyEntry.ID,
			BaseURL:      keyEntry.BaseURL,
			Healthy:      true,
		},
	}
	return models
}

// ModelInfo describes an available model with its assigned key.
type ModelInfo struct {
	ID           string   `json:"id"`
	Name         string   `json:"name"`
	Category     string   `json:"category"`
	Capabilities []string `json:"capabilities"`
	KeyID        string   `json:"key_id"`
	BaseURL      string   `json:"base_url"`
	Healthy      bool     `json:"healthy"`
}

// GetKeyForAgent returns the API key and base URL for an agent.
func (mfs *ModelFeedServer) GetKeyForAgent(agentID string) (KeyInfo, error) {
	mfs.mu.RLock()
	agent, ok := mfs.agents[agentID]
	mfs.mu.RUnlock()

	if !ok {
		return KeyInfo{}, fmt.Errorf("agent %s not registered", agentID)
	}

	agent.mu.RLock()
	keyID := agent.AssignedKeyID
	agent.mu.RUnlock()

	if keyID == "" {
		// Auto-assign a healthy key
		keyEntry := mfs.keyPool.GetHealthyKey(agentID)
		if keyEntry == nil {
			return KeyInfo{}, fmt.Errorf("no healthy API keys available for agent %s", agentID)
		}
		mfs.mu.Lock()
		agent.mu.Lock()
		agent.AssignedKeyID = keyEntry.ID
		agent.mu.Unlock()
		mfs.mu.Unlock()
		keyID = keyEntry.ID
	}

	keyEntry := mfs.keyPool.GetKeyByID(keyID)
	if keyEntry == nil {
		return KeyInfo{}, fmt.Errorf("key %s not found in pool", keyID)
	}

	keyEntry.mu.RLock()
	defer keyEntry.mu.RUnlock()

	return KeyInfo{
		KeyID:   keyEntry.ID,
		Key:     keyEntry.Key,
		BaseURL: keyEntry.BaseURL,
		Health:  keyEntry.Health,
	}, nil
}

// KeyInfo provides key information to an agent.
type KeyInfo struct {
	KeyID   string    `json:"key_id"`
	Key     string    `json:"key"`
	BaseURL string    `json:"base_url"`
	Health  KeyHealth `json:"health"`
}

// GetAgentIDs returns all registered agent IDs.
func (mfs *ModelFeedServer) GetAgentIDs() []string {
	mfs.mu.RLock()
	defer mfs.mu.RUnlock()
	ids := make([]string, 0, len(mfs.agents))
	for id := range mfs.agents {
		ids = append(ids, id)
	}
	return ids
}

func (mfs *ModelFeedServer) GetStats() ModelFeedStats {
	mfs.mu.RLock()
	agentCount := len(mfs.agents)
	mfs.mu.RUnlock()

	return ModelFeedStats{
		RegisteredAgents: agentCount,
		HealthyKeys:      mfs.keyPool.GetHealthyCount(),
		TotalKeys:        mfs.keyPool.GetTotalCount(),
		KeyStats:         mfs.keyPool.GetStats(),
	}
}

type ModelFeedStats struct {
	RegisteredAgents int        `json:"registered_agents"`
	HealthyKeys      int        `json:"healthy_keys"`
	TotalKeys        int        `json:"total_keys"`
	KeyStats         []KeyStats `json:"key_stats"`
}

// parseCapabilities parses a comma-separated capabilities string.
func parseCapabilities(caps string) []string {
	if caps == "" {
		return nil
	}
	parts := splitAndTrim(caps, ",")
	result := make([]string, 0, len(parts))
	for _, p := range parts {
		if p != "" {
			result = append(result, p)
		}
	}
	return result
}

func splitAndTrim(s, sep string) []string {
	parts := strings.Split(s, sep)
	result := make([]string, len(parts))
	for i, p := range parts {
		result[i] = strings.TrimSpace(p)
	}
	return result
}

// HTTP handlers

func (mfs *ModelFeedServer) requireAuth(next http.HandlerFunc) http.HandlerFunc {
	if mfs.authToken == "" {
		return next // no auth configured (dev mode only)
	}
	return func(w http.ResponseWriter, r *http.Request) {
		token := r.Header.Get("Authorization")
		expected := "Bearer " + mfs.authToken
		// Constant-time comparison: the token gates the whole key pool.
		if len(token) == len(expected) && subtle.ConstantTimeCompare([]byte(token), []byte(expected)) == 1 {
			next(w, r)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusUnauthorized)
		json.NewEncoder(w).Encode(map[string]string{"error": "unauthorized"})
	}
}

func (mfs *ModelFeedServer) registerRoutes(mux *http.ServeMux) {
	mux.HandleFunc("/v1/feed/models", mfs.requireAuth(mfs.handleGetModels))
	mux.HandleFunc("/v1/feed/key", mfs.requireAuth(mfs.handleGetKey))
	mux.HandleFunc("/v1/feed/register", mfs.requireAuth(mfs.handleRegisterAgent))
	mux.HandleFunc("/v1/feed/heartbeat", mfs.requireAuth(mfs.handleHeartbeat))
	mux.HandleFunc("/v1/feed/release", mfs.requireAuth(mfs.handleReleaseAgent))
	mux.HandleFunc("/v1/feed/stats", mfs.requireAuth(mfs.handleStats))
	mux.HandleFunc("/v1/feed/keys", mfs.requireAuth(mfs.handleKeyStats))
	mux.HandleFunc("/v1/feed/recover", mfs.requireAuth(mfs.handleRecoverKey))
	mux.HandleFunc("/v1/chat/completions", mfs.requireAuth(mfs.handleChatCompletions))
}

func (mfs *ModelFeedServer) handleGetModels(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodGet {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	agentID := r.URL.Query().Get("agent_id")
	if agentID == "" {
		http.Error(w, "agent_id is required", http.StatusBadRequest)
		return
	}

	models, err := mfs.GetAvailableModels(agentID)
	if err != nil {
		mfs.logger.Error("failed to get models", "agent", agentID, "error", err)
		http.Error(w, err.Error(), http.StatusServiceUnavailable)
		return
	}

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"agent_id": agentID,
		"models":   models,
		"count":    len(models),
	})
}

func (mfs *ModelFeedServer) handleGetKey(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodGet {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	agentID := r.URL.Query().Get("agent_id")
	if agentID == "" {
		http.Error(w, "agent_id is required", http.StatusBadRequest)
		return
	}

	keyInfo, err := mfs.GetKeyForAgent(agentID)
	if err != nil {
		mfs.logger.Error("failed to get key", "agent", agentID, "error", err)
		http.Error(w, err.Error(), http.StatusServiceUnavailable)
		return
	}

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(keyInfo)
}

func (mfs *ModelFeedServer) handleRegisterAgent(w http.ResponseWriter, r *http.Request) {
	r.Body = http.MaxBytesReader(w, r.Body, 64<<10)
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	var req struct {
		AgentID      string `json:"agent_id"`
		Capabilities string `json:"capabilities,omitempty"`
	}
	if err := json.NewDecoder(r.Body).Decode(&req); err != nil {
		http.Error(w, "invalid request body", http.StatusBadRequest)
		return
	}

	if req.AgentID == "" {
		http.Error(w, "agent_id is required", http.StatusBadRequest)
		return
	}

	agent := mfs.RegisterAgent(req.AgentID, req.Capabilities)

	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"agent_id":      agent.ID,
		"registered_at": agent.RegisteredAt,
		"status":        "registered",
	})
}

func (mfs *ModelFeedServer) handleHeartbeat(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	agentID := r.URL.Query().Get("agent_id")
	if agentID == "" {
		http.Error(w, "agent_id is required", http.StatusBadRequest)
		return
	}

	mfs.Heartbeat(agentID)
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"agent_id":  agentID,
		"status":    "alive",
		"timestamp": time.Now(),
	})
}

func (mfs *ModelFeedServer) handleReleaseAgent(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost && r.Method != http.MethodDelete {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	agentID := r.URL.Query().Get("agent_id")
	if agentID == "" {
		http.Error(w, "agent_id is required", http.StatusBadRequest)
		return
	}

	mfs.ReleaseAgent(agentID)
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"agent_id": agentID,
		"status":   "released",
	})
}

func (mfs *ModelFeedServer) handleStats(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodGet {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	stats := mfs.GetStats()
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(stats)
}

func (mfs *ModelFeedServer) handleKeyStats(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodGet {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	stats := mfs.keyPool.GetStats()
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"keys":    stats,
		"healthy": mfs.keyPool.GetHealthyCount(),
		"total":   mfs.keyPool.GetTotalCount(),
	})
}

func (mfs *ModelFeedServer) handleRecoverKey(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	keyID := r.URL.Query().Get("key_id")
	if keyID == "" {
		http.Error(w, "key_id is required", http.StatusBadRequest)
		return
	}

	if mfs.keyPool.ForceRecoverKey(keyID) {
		w.Header().Set("Content-Type", "application/json")
		json.NewEncoder(w).Encode(map[string]interface{}{
			"key_id": keyID,
			"status": "recovered",
		})
	} else {
		http.Error(w, "key not found", http.StatusNotFound)
	}
}

// handleChatCompletions proxies OpenAI-compatible chat/completions requests
// to the NVIDIA NIM API with automatic key rotation and failover.
func (mfs *ModelFeedServer) handleChatCompletions(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		http.Error(w, "method not allowed", http.StatusMethodNotAllowed)
		return
	}

	// Read and cap request body
	r.Body = http.MaxBytesReader(w, r.Body, 4<<20) // 4MiB cap
	body, err := io.ReadAll(r.Body)
	if err != nil {
		http.Error(w, "failed to read request body", http.StatusBadRequest)
		return
	}

	// Get a healthy key for proxying
	keyEntry := mfs.keyPool.GetHealthyKey("")
	if keyEntry == nil {
		http.Error(w, "no healthy API keys available", http.StatusServiceUnavailable)
		return
	}

	// Every family base URL already ends in /v1, so the path is appended,
	// never prefixed again: "https://integrate.api.nvidia.com/v1" +
	// "/v1/chat/completions" would 404 on every request.
	targetURL := joinUpstreamPath(keyEntry.BaseURL, "/v1/chat/completions")
	req, err := http.NewRequestWithContext(r.Context(), http.MethodPost, targetURL, bytes.NewReader(body))
	if err != nil {
		http.Error(w, "failed to create request", http.StatusInternalServerError)
		return
	}

	req.Header.Set("Authorization", "Bearer "+keyEntry.Key)
	req.Header.Set("Accept", "application/json")
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("User-Agent", "omega-auto-services-proxy/1.0")

	maxAttempts := mfs.keyPool.GetTotalCount()
	if maxAttempts < 1 {
		maxAttempts = 1
	}

	var lastErr error
	for attempt := 0; attempt < maxAttempts; attempt++ {
		if attempt > 0 {
			newKey := mfs.keyPool.GetHealthyKey("")
			if newKey == nil || newKey.ID == keyEntry.ID {
				break
			}
			keyEntry = newKey
			req.Header.Set("Authorization", "Bearer "+keyEntry.Key)
		}
		// http.Client consumes the request body; a retry must present a fresh
		// reader or the provider receives an empty body.
		req.Body = io.NopCloser(bytes.NewReader(body))
		req.ContentLength = int64(len(body))

		resp, err := mfs.proxy.client.Do(req)
		if err != nil {
			lastErr = fmt.Errorf("request failed: %w", err)
			if r.Context().Err() != nil {
				// The caller disconnected; the key is not at fault.
				break
			}
			mfs.keyPool.ReportFailure(keyEntry.ID, 0, err)
			continue
		}

		if resp.StatusCode >= 200 && resp.StatusCode < 300 {
			mfs.keyPool.ReportSuccess(keyEntry.ID)
			w.Header().Set("Content-Type", resp.Header.Get("Content-Type"))
			w.WriteHeader(resp.StatusCode)
			_, _ = io.Copy(w, resp.Body)
			resp.Body.Close()
			return
		}

		respBody, _ := io.ReadAll(io.LimitReader(resp.Body, 4<<10))
		resp.Body.Close()

		if resp.StatusCode == http.StatusTooManyRequests {
			mfs.keyPool.ReportRateLimited(keyEntry.ID, 10*time.Second)
		} else {
			mfs.keyPool.ReportFailure(keyEntry.ID, resp.StatusCode, fmt.Errorf("HTTP %d", resp.StatusCode))
		}

		lastErr = fmt.Errorf("HTTP %d from %s: %s", resp.StatusCode, keyEntry.ID, strings.TrimSpace(string(respBody)))

		if resp.StatusCode == http.StatusUnauthorized || resp.StatusCode == http.StatusForbidden {
			break
		}
	}

	// The upstream body can echo prompt text; log it, never return it.
	mfs.logger.Warn("feed chat proxy gave up", "error", lastErr)
	http.Error(w, "upstream request failed on every account", http.StatusServiceUnavailable)
}

func (mfs *ModelFeedServer) handleHealth(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Content-Type", "application/json")
	json.NewEncoder(w).Encode(map[string]interface{}{
		"status":       "healthy",
		"service":      "omega-auto-services-model-feed",
		"healthy_keys": mfs.keyPool.GetHealthyCount(),
		"total_keys":   mfs.keyPool.GetTotalCount(),
	})
}

// Start starts the model feed HTTP server.
func (mfs *ModelFeedServer) Start(ctx context.Context) error {
	mux := http.NewServeMux()
	mfs.registerRoutes(mux)

	server := &http.Server{
		Addr:    fmt.Sprintf(":%d", mfs.port),
		Handler: mux,
	}

	go func() {
		<-ctx.Done()
		shutdownCtx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
		defer cancel()
		server.Shutdown(shutdownCtx)
	}()

	mfs.logger.Info("model feed server starting", "port", mfs.port)
	return server.ListenAndServe()
}

// RegisterRoutes registers all feed HTTP routes on the mux. Exported wrapper for registerRoutes.
func (mfs *ModelFeedServer) RegisterRoutes(mux *http.ServeMux) {
	mfs.registerRoutes(mux)
}

// joinUpstreamPath appends a path to a provider base URL that already ends in
// a version segment (/v1), so a family base of https://host/v1 and a path of
// /v1/chat/completions compose to https://host/v1/chat/completions instead of
// the doubled /v1/v1/chat/completions, which every OpenAI-compatible provider
// answers with 404.
func joinUpstreamPath(baseURL, path string) string {
	trimmed := strings.TrimRight(strings.TrimSpace(baseURL), "/")
	if trimmed == "" {
		return path
	}
	rest := strings.TrimLeft(strings.TrimSpace(path), "/")
	baseSegments := strings.Split(trimmed, "/")
	pathSegments := strings.Split(rest, "/")
	if len(pathSegments) > 1 && baseSegments[len(baseSegments)-1] == pathSegments[0] {
		pathSegments = pathSegments[1:]
	}
	return trimmed + "/" + strings.Join(pathSegments, "/")
}

// feedRetryAfter reads a Retry-After header (delta-seconds) without trusting
// its magnitude, bounded to 30 minutes so a sick upstream cannot bench a key
// forever.
func feedRetryAfter(header string, now time.Time) time.Duration {
	raw := strings.TrimSpace(header)
	if raw == "" {
		return 0
	}
	if seconds, err := time.ParseDuration(raw + "s"); err == nil && seconds > 0 {
		if seconds > 30*time.Minute {
			return 30 * time.Minute
		}
		return seconds
	}
	return 0
}
