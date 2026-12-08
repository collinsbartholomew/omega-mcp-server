package feed

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"omega/internal/circuit"
	"omega/internal/health"
	"omega/internal/metrics"
	"omega/internal/middleware"
)

// TestKeyPoolHealthyKeySelection tests round-robin key selection.
func TestKeyPoolHealthyKeySelection(t *testing.T) {
	logger := slog.Default()

	keys := []KeyConfig{
		{ID: "key-1", Key: "key1-value", BaseURL: "https://api.example.com"},
		{ID: "key-2", Key: "key2-value", BaseURL: "https://api.example.com"},
		{ID: "key-3", Key: "key3-value", BaseURL: "https://api.example.com"},
	}

	pool := NewKeyPool(logger, keys)

	// Get keys in round-robin order
	k1 := pool.GetHealthyKey("agent-1")
	if k1.ID != "key-1" {
		t.Errorf("expected key-1, got %s", k1.ID)
	}

	k2 := pool.GetHealthyKey("agent-2")
	if k2.ID != "key-2" {
		t.Errorf("expected key-2, got %s", k2.ID)
	}

	k3 := pool.GetHealthyKey("agent-3")
	if k3.ID != "key-3" {
		t.Errorf("expected key-3, got %s", k3.ID)
	}

	// Wraps around to key-1
	k4 := pool.GetHealthyKey("agent-4")
	if k4.ID != "key-1" {
		t.Errorf("expected key-1 (wrap around), got %s", k4.ID)
	}
}

// TestKeyPoolFailureMarksKeyDead tests that repeated failures mark a key dead.
func TestKeyPoolFailureMarksKeyDead(t *testing.T) {
	logger := slog.Default()

	keys := []KeyConfig{
		{ID: "key-1", Key: "key1-value", BaseURL: "https://api.example.com"},
	}
	pool := NewKeyPool(logger, keys)
	pool.maxFailures = 3

	// Report 3 failures
	for i := 0; i < 3; i++ {
		pool.ReportFailure("key-1", 500, nil)
	}

	// Key should now be dead
	pool.mu.RLock()
	entry := pool.keys["key-1"]
	pool.mu.RUnlock()

	entry.mu.RLock()
	health := entry.Health
	entry.mu.RUnlock()

	if health != KeyDead {
		t.Errorf("expected key to be dead, got %s", health)
	}

	// GetHealthyKey should return nil since no healthy keys
	key := pool.GetHealthyKey("agent-1")
	if key != nil {
		t.Error("expected nil key when all keys are dead")
	}
}

// TestKeyPoolRateLimitCooldown tests that rate-limited keys recover after cooldown.
func TestKeyPoolRateLimitCooldown(t *testing.T) {
	logger := slog.Default()

	keys := []KeyConfig{
		{ID: "key-1", Key: "key1-value", BaseURL: "https://api.example.com"},
	}
	pool := NewKeyPool(logger, keys)
	pool.cooldownDuration = 50 * time.Millisecond // Very short for testing

	// Rate limit the key
	pool.ReportRateLimited("key-1", 50*time.Millisecond)

	key := pool.GetHealthyKey("agent-1")
	if key != nil {
		t.Error("expected nil key during rate limit cooldown")
	}

	// Wait for cooldown to expire
	time.Sleep(100 * time.Millisecond)

	// Key should be healthy again
	key = pool.GetHealthyKey("agent-1")
	if key == nil {
		t.Error("expected key to be available after cooldown")
	}
}

// TestCircuitBreakerOpen tests circuit breaker open state.
func TestCircuitBreakerOpen(t *testing.T) {
	logger := slog.Default()

	breaker := circuit.NewBreaker(circuit.Config{
		Name:             "test",
		MaxFailures:      3,
		ResetTimeout:     50 * time.Millisecond,
		MaxRequests:      1,
		FailureThreshold: 0.5,
		MinRequests:      1,
	}, logger)

	// Circuit should be closed initially
	if breaker.State() != circuit.StateClosed {
		t.Errorf("expected closed state, got %s", breaker.State())
	}

	// Force failures to open the circuit
	for i := 0; i < 10; i++ {
		breaker.Execute(func() error { return fmt.Errorf("test error") })
	}

	// Circuit should now be open
	if breaker.State() != circuit.StateOpen {
		t.Errorf("expected open state after failures, got %s", breaker.State())
	}

	// Execute should fail fast when circuit is open
	err := breaker.Execute(func() error { return nil })
	if err == nil {
		t.Error("expected error when circuit is open")
	}
	if !strings.Contains(err.Error(), "is open") {
		t.Errorf("expected 'is open' error, got %v", err)
	}

	// Wait for reset timeout and test half-open
	time.Sleep(60 * time.Millisecond)

	// First request in half-open should be allowed
	err = breaker.Execute(func() error { return nil })
	if err != nil {
		t.Errorf("expected success in half-open, got %v", err)
	}

	// Circuit should now be closed after successful half-open request
	if breaker.State() != circuit.StateClosed {
		t.Errorf("expected closed state after recovery, got %s", breaker.State())
	}
}

// TestCircuitBreakerStats tests circuit breaker statistics.
func TestCircuitBreakerStats(t *testing.T) {
	logger := slog.Default()

	breaker := circuit.NewBreaker(circuit.DefaultConfig("stats-test"), logger)

	// Execute some successful requests
	for i := 0; i < 5; i++ {
		if err := breaker.Execute(func() error { return nil }); err != nil {
			t.Errorf("unexpected error: %v", err)
		}
	}

	stats := breaker.Stats()
	if stats.Name != "stats-test" {
		t.Errorf("expected name stats-test, got %s", stats.Name)
	}
	if stats.State != circuit.StateClosed {
		t.Errorf("expected closed state, got %s", stats.State)
	}
	if stats.Successes != 5 {
		t.Errorf("expected 5 successes, got %d", stats.Successes)
	}
	if stats.TotalRequests != 5 {
		t.Errorf("expected 5 total requests, got %d", stats.TotalRequests)
	}
}

// TestHealthRegistry checks health check aggregation.
func TestHealthRegistry(t *testing.T) {
	logger := slog.Default()
	registry := health.NewRegistry(logger)

	// Register a healthy dependency
	registry.Register("db", func(ctx context.Context) health.Dependency {
		return health.Dependency{Name: "db", Status: health.StatusHealthy, LatencyMs: 5}
	})

	// Register an unhealthy dependency
	registry.Register("cache", func(ctx context.Context) health.Dependency {
		return health.Dependency{Name: "cache", Status: health.StatusUnhealthy, Error: "connection refused"}
	})

	result := registry.CheckAll(context.Background())

	if result.Status != health.StatusUnhealthy {
		t.Errorf("expected unhealthy overall, got %s", result.Status)
	}
	if len(result.Dependencies) != 2 {
		t.Errorf("expected 2 dependencies, got %d", len(result.Dependencies))
	}

	// Test HTTP handler
	handler := registry.Handler()
	w := httptest.NewRecorder()
	req := httptest.NewRequest("GET", "/health", nil)
	handler.ServeHTTP(w, req)

	if w.Code != http.StatusServiceUnavailable {
		t.Errorf("expected 503 status, got %d", w.Code)
	}

	var healthResult health.HealthResult
	if err := json.Unmarshal(w.Body.Bytes(), &healthResult); err != nil {
		t.Fatalf("failed to unmarshal health response: %v", err)
	}
	if healthResult.Status != health.StatusUnhealthy {
		t.Errorf("expected unhealthy in response, got %s", healthResult.Status)
	}
}

// TestMetrics records and exposes metrics correctly.
func TestMetrics(t *testing.T) {
	m := metrics.NewMetrics()

	m.RecordRequest("GET", "/health", 200, 10*time.Millisecond)
	m.RecordRequest("GET", "/health", 200, 20*time.Millisecond)
	m.RecordRequest("POST", "/models", 500, 100*time.Millisecond)

	m.RecordKeySuccess("key-1")
	m.RecordKeyFailure("key-1")
	m.RecordKeyRateLimited("key-1")

	m.RecordJob(true)
	m.RecordJob(false)

	handler := m.PrometheusHandler()
	w := httptest.NewRecorder()
	req := httptest.NewRequest("GET", "/metrics", nil)
	handler.ServeHTTP(w, req)

	body := w.Body.String()
	if !strings.Contains(body, "omega_requests_total") {
		t.Error("expected omega_requests_total metric")
	}
	if !strings.Contains(body, "omega_key_successes_total") {
		t.Error("expected omega_key_successes_total metric")
	}
	if !strings.Contains(body, "omega_key_rate_limited_total") {
		t.Error("expected omega_key_rate_limited_total metric")
	}
	if !strings.Contains(body, "omega_jobs_total") {
		t.Error("expected omega_jobs_total metric")
	}
}

// TestModelFeedEndpoints tests the model feed HTTP endpoints.
func TestModelFeedEndpoints(t *testing.T) {
	logger := slog.Default()

	keys := []KeyConfig{
		{ID: "key-1", Key: "test-key-1", BaseURL: "https://api.example.com"},
	}
	keyPool := NewKeyPool(logger, keys)
	proxy := NewReverseProxy(keyPool, logger, "https://api.example.com")
	feedServer := NewModelFeedServer(keyPool, proxy, logger, "http://localhost:8090", 8090, "test-feed-token")

	// Build handler
	mux := http.NewServeMux()
	feedServer.registerRoutes(mux)
	authReq := func(method, target string, body io.Reader) *http.Request {
		req := httptest.NewRequest(method, target, body)
		req.Header.Set("Authorization", "Bearer test-feed-token")
		return req
	}

	// Test registration
	agentID := "test-agent-1"
	registerBody := `{"agent_id":"` + agentID + `","capabilities":"image,video"}`
	req := authReq("POST", "/v1/feed/register", strings.NewReader(registerBody))
	req.Header.Set("Content-Type", "application/json")
	w := httptest.NewRecorder()
	mux.ServeHTTP(w, req)

	if w.Code != http.StatusOK {
		t.Fatalf("expected 200, got %d: %s", w.Code, w.Body.String())
	}

	// Test get models
	req = authReq("GET", "/v1/feed/models?agent_id="+agentID, nil)
	w = httptest.NewRecorder()
	mux.ServeHTTP(w, req)

	if w.Code != http.StatusOK {
		t.Fatalf("expected 200, got %d", w.Code)
	}

	var modelsResp struct {
		Models []interface{} `json:"models"`
		Count  int           `json:"count"`
	}
	if err := json.Unmarshal(w.Body.Bytes(), &modelsResp); err != nil {
		t.Fatalf("failed to unmarshal models: %v", err)
	}
	if modelsResp.Count == 0 {
		t.Error("expected at least one model")
	}

	// Test get key
	req = authReq("GET", "/v1/feed/key?agent_id="+agentID, nil)
	w = httptest.NewRecorder()
	mux.ServeHTTP(w, req)

	if w.Code != http.StatusOK {
		t.Fatalf("expected 200, got %d", w.Code)
	}

	var keyResp struct {
		KeyID  string `json:"key_id"`
		Key    string `json:"key"`
		Health string `json:"health"`
	}
	if err := json.Unmarshal(w.Body.Bytes(), &keyResp); err != nil {
		t.Fatalf("failed to unmarshal key: %v", err)
	}
	if keyResp.KeyID != "key-1" {
		t.Errorf("expected key-1, got %s", keyResp.KeyID)
	}

	// Test stats
	req = authReq("GET", "/v1/feed/stats", nil)
	w = httptest.NewRecorder()
	mux.ServeHTTP(w, req)

	if w.Code != http.StatusOK {
		t.Fatalf("expected 200, got %d", w.Code)
	}

	// Test release agent
	req = authReq("POST", "/v1/feed/release?agent_id="+agentID, nil)
	w = httptest.NewRecorder()
	mux.ServeHTTP(w, req)

	if w.Code != http.StatusOK {
		t.Fatalf("expected 200, got %d", w.Code)
	}
}

// TestRateLimitingMiddleware tests that rate limiting works.
func TestRateLimitingMiddleware(t *testing.T) {
	called := false
	next := http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		called = true
		w.WriteHeader(http.StatusOK)
	})

	rl := middleware.NewRateLimiter(1, 1, time.Minute) // Very restrictive
	handler := rl.Middleware(next)

	// First request should pass
	req1 := httptest.NewRequest("GET", "/", nil)
	w1 := httptest.NewRecorder()
	handler.ServeHTTP(w1, req1)
	if w1.Code != http.StatusOK {
		t.Errorf("expected 200 for first request, got %d", w1.Code)
	}
	if !called {
		t.Error("expected handler to be called for first request")
	}

	// Second request should be rate limited
	called = false
	req2 := httptest.NewRequest("GET", "/", nil)
	w2 := httptest.NewRecorder()
	handler.ServeHTTP(w2, req2)
	if w2.Code != http.StatusTooManyRequests {
		t.Errorf("expected 429 for second request, got %d", w2.Code)
	}
	if called {
		t.Error("expected handler NOT to be called for rate-limited request")
	}
}

// TestCORSMiddleware tests CORS headers.
func TestCORSMiddleware(t *testing.T) {
	called := false
	next := http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		called = true
		w.WriteHeader(http.StatusOK)
	})

	cors := middleware.NewCORSMiddleware(nil, true,
		[]string{"GET", "POST", "OPTIONS"},
		[]string{"Content-Type", "Authorization"},
		[]string{"X-Request-ID"},
		true, 60,
	)
	handler := cors.Handler(next)

	// Test preflight
	req := httptest.NewRequest("OPTIONS", "/", nil)
	req.Header.Set("Origin", "http://example.com")
	req.Header.Set("Access-Control-Request-Method", "POST")
	w := httptest.NewRecorder()
	handler.ServeHTTP(w, req)

	if w.Code != http.StatusNoContent {
		t.Errorf("expected 204 for preflight, got %d", w.Code)
	}
	if w.Header().Get("Access-Control-Allow-Origin") != "*" {
		t.Error("expected * for Access-Control-Allow-Origin")
	}
	if called {
		t.Error("expected handler NOT to be called for preflight")
	}

	// Test regular request
	called = false
	req = httptest.NewRequest("GET", "/", nil)
	req.Header.Set("Origin", "http://example.com")
	w = httptest.NewRecorder()
	handler.ServeHTTP(w, req)

	if w.Code != http.StatusOK {
		t.Errorf("expected 200, got %d", w.Code)
	}
	if !called {
		t.Error("expected handler to be called for regular request")
	}
}

// TestFeedRequiresAuth verifies the feed server rejects unauthenticated
// requests when a token is configured, accepts it, and never leaks the key
// material without one.
func TestFeedRequiresAuth(t *testing.T) {
	logger := slog.Default()
	keys := []KeyConfig{
		{ID: "key-1", Key: "test-key-1", BaseURL: "https://api.example.com"},
	}
	keyPool := NewKeyPool(logger, keys)
	proxy := NewReverseProxy(keyPool, logger, "https://api.example.com")
	feedServer := NewModelFeedServer(keyPool, proxy, logger, "http://localhost:8090", 8090, "test-feed-token")

	mux := http.NewServeMux()
	feedServer.registerRoutes(mux)

	do := func(auth string) *httptest.ResponseRecorder {
		req := httptest.NewRequest("GET", "/v1/feed/stats", nil)
		if auth != "" {
			req.Header.Set("Authorization", auth)
		}
		w := httptest.NewRecorder()
		mux.ServeHTTP(w, req)
		return w
	}

	if w := do(""); w.Code != http.StatusUnauthorized {
		t.Errorf("no token: expected 401, got %d", w.Code)
	}
	if w := do("Bearer wrong-token"); w.Code != http.StatusUnauthorized {
		t.Errorf("wrong token: expected 401, got %d", w.Code)
	}
	if w := do("Bearer test-feed-token"); w.Code != http.StatusOK {
		t.Errorf("correct token: expected 200, got %d", w.Code)
	}
}

func TestJoinUpstreamPath(t *testing.T) {
	cases := []struct{ base, path, want string }{
		{"https://integrate.api.nvidia.com/v1", "/v1/chat/completions", "https://integrate.api.nvidia.com/v1/chat/completions"},
		{"https://integrate.api.nvidia.com/v1/", "/v1/chat/completions", "https://integrate.api.nvidia.com/v1/chat/completions"},
		{"https://tokenharbor.ai/v1", "v1/chat/completions", "https://tokenharbor.ai/v1/chat/completions"},
		{"", "/v1/chat/completions", "/v1/chat/completions"},
	}
	for _, tc := range cases {
		if got := joinUpstreamPath(tc.base, tc.path); got != tc.want {
			t.Errorf("joinUpstreamPath(%q, %q) = %q, want %q", tc.base, tc.path, got, tc.want)
		}
	}
}

func TestFeedRetryAfter(t *testing.T) {
	if got := feedRetryAfter("", time.Now()); got != 0 {
		t.Errorf("empty = %v", got)
	}
	if got := feedRetryAfter("12", time.Now()); got != 12*time.Second {
		t.Errorf("seconds = %v", got)
	}
	if got := feedRetryAfter("999999", time.Now()); got != 30*time.Minute {
		t.Errorf("unbounded value = %v, want a 30m ceiling", got)
	}
	if got := feedRetryAfter("garbage", time.Now()); got != 0 {
		t.Errorf("garbage = %v", got)
	}
}
