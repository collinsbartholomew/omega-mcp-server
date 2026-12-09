package bridge

import (
	"context"
	"encoding/json"
	"io"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func discard() *slog.Logger { return slog.New(slog.NewTextHandler(io.Discard, nil)) }

// resetCooldowns clears the package-global model cooldown map so tests that run
// repeatedly (-count=N) or share account ids do not inherit stale state.
func resetCooldowns() {
	modelCooldowns.Range(func(key, _ any) bool {
		modelCooldowns.Delete(key)
		return true
	})
}

// upstream starts a fake provider. Requests the bridge sends to establish a
// connection (the warmup pass) are answered without reaching the handler: they
// are infrastructure, not turns, and a test that counts upstream requests
// counts turns.
func upstream(t *testing.T, handler http.HandlerFunc) *httptest.Server {
	t.Helper()
	wrapped := http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get(warmupHeader) != "" {
			w.Header().Set("Content-Type", "application/json")
			_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
			return
		}
		handler(w, r)
	})
	server := httptest.NewServer(wrapped)
	t.Cleanup(server.Close)
	return server
}

func newBridge(t *testing.T, stateDir string, accounts ...Account) *Server {
	t.Helper()
	s := New(Config{
		Bind: "127.0.0.1", Port: 0, AuthToken: "tok", Rotation: "least_used",
		Cooldown: time.Minute, ModelsPolicy: "free_only", Accounts: accounts, StateDir: stateDir, Logger: discard(),
	})
	return s
}

func writeState(t *testing.T, dir, id string, account any, provider any) {
	t.Helper()
	if account != nil {
		data, _ := json.Marshal(account)
		if err := os.WriteFile(filepath.Join(dir, id+".account.json"), data, 0o600); err != nil {
			t.Fatal(err)
		}
	}
	if provider != nil {
		data, _ := json.Marshal(provider)
		if err := os.WriteFile(filepath.Join(dir, id+".state.json"), data, 0o600); err != nil {
			t.Fatal(err)
		}
	}
}

func TestEligibilitySkipsExhaustedAndLimitedAccounts(t *testing.T) {
	stateDir := t.TempDir()
	first := upstream(t, func(w http.ResponseWriter, r *http.Request) {})
	second := upstream(t, func(w http.ResponseWriter, r *http.Request) {})
	s := newBridge(t, stateDir,
		Account{ID: "tokenharbor", Family: "tokenharbor", BaseURL: first.URL, Key: "k1"},
		Account{ID: "tokenharbor5", Family: "tokenharbor", BaseURL: second.URL, Key: "k5"},
	)
	// First account has no free allowance left; second has a model-level limit
	// on one model only.
	writeState(t, stateDir, "tokenharbor", map[string]any{"tier": "free", "free_exhausted": true}, nil)
	writeState(t, stateDir, "tokenharbor5", map[string]any{"tier": "free"},
		map[string]any{"models": map[string]any{"a:free": map[string]any{"limit_kind": "rate", "limit_until": time.Now().Add(time.Hour)}}})

	eligible := s.eligible("tokenharbor", "a:free", true)
	if len(eligible) != 0 {
		t.Fatalf("expected no eligible account (exhausted + limited), got %d", len(eligible))
	}
	eligible = s.eligible("tokenharbor", "b:free", true)
	if len(eligible) != 1 || eligible[0].account.ID != "tokenharbor5" {
		t.Fatalf("expected tokenharbor5 for b:free, got %+v", eligible)
	}
}

func TestForwardRotatesOnRateLimitAndCoolsDown(t *testing.T) {
	resetCooldowns()
	stateDir := t.TempDir()
	var used []string
	first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		used = append(used, "first")
		w.WriteHeader(http.StatusTooManyRequests)
		_, _ = io.WriteString(w, `{"error":"rate"}`)
	})
	second := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		used = append(used, "second")
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	})
	s := newBridge(t, stateDir,
		Account{ID: "tokenharbor", Family: "tokenharbor", BaseURL: first.URL, Key: "k1"},
		Account{ID: "tokenharbor2", Family: "tokenharbor", BaseURL: second.URL, Key: "k2"},
	)
	s.SetCatalog([]CatalogEntry{{ID: "tokenharbor/a:free", Family: "tokenharbor", Model: "a:free", Free: true}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"tokenharbor/a:free","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	request.Header.Set("Content-Type", "application/json")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK || !strings.Contains(recorder.Body.String(), "ok") {
		t.Fatalf("status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	if len(used) != 2 || used[0] != "first" || used[1] != "second" {
		t.Fatalf("rotation order = %v", used)
	}

	// The first account must now be cooling down, so the second is used alone.
	eligible := s.eligible("tokenharbor", "a:free", true)
	if len(eligible) != 1 || eligible[0].account.ID != "tokenharbor2" {
		t.Fatalf("cooldown not applied: %+v", eligible)
	}
}

func TestGeminiTranslation(t *testing.T) {
	sixFour := 64
	pointTwo := 0.2
	body, err := geminiToOpenAI("deepseek-v4.1-flash:free", geminiRequest{
		Contents:          []geminiContent{{Role: "user", Parts: []geminiPart{{Text: "hello"}}}},
		SystemInstruction: &geminiContent{Parts: []geminiPart{{Text: "be brief"}}},
		GenerationConfig:  &geminiGenerationConfig{MaxOutputTokens: &sixFour, Temperature: &pointTwo},
	}, false)
	if err != nil {
		t.Fatal(err)
	}
	var decoded struct {
		Messages []struct {
			Role    string `json:"role"`
			Content any    `json:"content"`
		} `json:"messages"`
		MaxTokens   int      `json:"max_tokens"`
		Temperature *float64 `json:"temperature"`
	}
	if err := json.Unmarshal(body, &decoded); err != nil {
		t.Fatal(err)
	}
	messages := decoded.Messages
	if len(messages) != 2 {
		t.Fatalf("messages = %v", messages)
	}
	if decoded.MaxTokens != 64 || decoded.Temperature == nil || *decoded.Temperature != 0.2 {
		t.Fatalf("generation config not translated: max=%d temp=%v", decoded.MaxTokens, decoded.Temperature)
	}

	openAI := `{"choices":[{"message":{"content":"hi there"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":2,"total_tokens":5}}`
	gemini := openAIToGemini(strings.NewReader(openAI), "m")
	candidates := gemini["candidates"].([]map[string]any)
	parts := candidates[0]["content"].(map[string]any)["parts"].([]map[string]any)
	if parts[0]["text"] != "hi there" || candidates[0]["finishReason"] != "STOP" {
		t.Fatalf("gemini response = %+v", gemini)
	}
	if gemini["usageMetadata"].(map[string]any)["totalTokenCount"] != 5 {
		t.Errorf("usage = %v", gemini["usageMetadata"])
	}
}

func TestGeminiSurfaceEndToEnd(t *testing.T) {
	stateDir := t.TempDir()
	calls := 0
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		calls++
		if r.URL.Path == "/models" {
			_, _ = io.WriteString(w, `{"data":[{"id":"a:free","context_length":1000}]}`)
			return
		}
		raw, _ := io.ReadAll(r.Body)
		if !strings.Contains(string(raw), `"model":"g:free"`) {
			t.Errorf("model not rewritten: %s", raw)
		}
		if r.Header.Get("Authorization") != "Bearer k" {
			t.Errorf("upstream auth = %q (client credentials must not leak)", r.Header.Get("Authorization"))
		}
		if r.Header.Get("x-goog-api-key") != "" {
			t.Error("client Gemini key leaked upstream")
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"pong"},"finish_reason":"stop"}]}`)
	})
	s := newBridge(t, stateDir, Account{ID: "tokenharbor", Family: "tokenharbor", BaseURL: server.URL, Key: "k", FreeSuffix: true})
	s.SetCatalog([]CatalogEntry{{ID: "tokenharbor/g:free", Family: "tokenharbor", Model: "g:free", Free: true, Context: 1000}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1beta/models/tokenharbor/g:free:generateContent",
		strings.NewReader(`{"contents":[{"role":"user","parts":[{"text":"ping"}]}]}`))
	request.Header.Set("x-goog-api-key", "tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK {
		t.Fatalf("status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	var response map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &response); err != nil {
		t.Fatal(err)
	}
	candidates := response["candidates"].([]any)
	content := candidates[0].(map[string]any)["content"].(map[string]any)
	parts := content["parts"].([]any)
	if parts[0].(map[string]any)["text"] != "pong" {
		t.Fatalf("response = %+v", response)
	}

	// Model list surface.
	recorder = httptest.NewRecorder()
	request = httptest.NewRequest(http.MethodGet, "/v1beta/models", nil)
	request.Header.Set("x-goog-api-key", "tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK || !strings.Contains(recorder.Body.String(), "models/tokenharbor/g:free") {
		t.Fatalf("gemini models = %d %s", recorder.Code, recorder.Body.String())
	}
}

func TestBridgeRejectsMissingToken(t *testing.T) {
	s := newBridge(t, t.TempDir())
	recorder := httptest.NewRecorder()
	s.Handler().ServeHTTP(recorder, httptest.NewRequest(http.MethodGet, "/v1/models", nil))
	if recorder.Code != http.StatusUnauthorized {
		t.Fatalf("status = %d", recorder.Code)
	}
}

func TestRefreshCatalogAppliesPolicyAndExhaustion(t *testing.T) {
	stateDir := t.TempDir()
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		_, _ = io.WriteString(w, `{"data":[
			{"id":"free:free","pricing":{"input_usd_per_1m":0,"output_usd_per_1m":0,"cache_read_usd_per_1m":0,"cache_write_usd_per_1m":0}},
			{"id":"paid","pricing":{"input_usd_per_1m":3,"output_usd_per_1m":15,"cache_read_usd_per_1m":0,"cache_write_usd_per_1m":0}}]}`)
	})
	s := newBridge(t, stateDir, Account{ID: "tokenharbor", Family: "tokenharbor", BaseURL: server.URL, Key: "k", FreeSuffix: true})
	writeState(t, stateDir, "tokenharbor", map[string]any{"tier": "free"}, nil)

	if err := s.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	catalog := s.Catalog()
	if len(catalog) != 1 || catalog[0].Model != "free:free" || !catalog[0].Free {
		t.Fatalf("free key catalog = %+v", catalog)
	}

	writeState(t, stateDir, "tokenharbor", map[string]any{"tier": "pro", "on_plan": true}, nil)
	s.cfg.ModelsPolicy = "all"
	if err := s.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	if got := len(s.Catalog()); got != 2 {
		t.Fatalf("pro key with policy all = %d models", got)
	}

	writeState(t, stateDir, "tokenharbor", map[string]any{"tier": "free", "free_exhausted": true}, nil)
	s.cfg.ModelsPolicy = "free_only"
	if err := s.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	if got := len(s.Catalog()); got != 0 {
		t.Fatalf("exhausted free key still served %d models", got)
	}
}

// Gemini clients declare functions under tools[].functionDeclarations and read
// them back as functionCall parts. Both directions must survive the bridge:
// before this, tools were silently dropped in each direction.
func TestGeminiToolCallingRoundTrip(t *testing.T) {
	// Request direction: declarations + tool config reach the upstream, and a
	// functionResponse turn becomes a tool message.
	request := geminiRequest{
		Contents: []geminiContent{
			{Role: "user", Parts: []geminiPart{{Text: "weather in Lagos?"}}},
			{Role: "model", Parts: []geminiPart{{FunctionCall: &geminiFunctionCall{Name: "get_weather", Args: json.RawMessage(`{"city":"Lagos"}`)}}}},
			{Role: "tool", Parts: []geminiPart{{FunctionResponse: &geminiFunctionResponse{Name: "get_weather", Response: json.RawMessage(`{"temp":31}`)}}}},
		},
		Tools: []geminiToolDeclaration{{FunctionDeclarations: []geminiFunctionDeclaration{
			{Name: "get_weather", Description: "current weather", Parameters: json.RawMessage(`{"type":"object","properties":{"city":{"type":"string"}}}`)},
		}}},
		ToolConfig: &geminiToolConfig{},
	}
	request.ToolConfig.FunctionCallingConfig.Mode = "AUTO"
	body, err := geminiToOpenAI("m", request, false)
	if err != nil {
		t.Fatalf("translate: %v", err)
	}
	var payload struct {
		Messages []struct {
			Role       string `json:"role"`
			Content    any    `json:"content"`
			ToolCallID string `json:"tool_call_id"`
			Name       string `json:"name"`
			ToolCalls  []struct {
				ID       string `json:"id"`
				Function struct {
					Name      string `json:"name"`
					Arguments string `json:"arguments"`
				} `json:"function"`
			} `json:"tool_calls"`
		} `json:"messages"`
		Tools []struct {
			Type     string `json:"type"`
			Function struct {
				Name string `json:"name"`
			} `json:"function"`
		} `json:"tools"`
		ToolChoice string `json:"tool_choice"`
	}
	if err := json.Unmarshal(body, &payload); err != nil {
		t.Fatal(err)
	}
	if len(payload.Tools) != 1 || payload.Tools[0].Function.Name != "get_weather" {
		t.Errorf("tools not forwarded: %s", body)
	}
	if payload.ToolChoice != "auto" {
		t.Errorf("tool_choice = %q", payload.ToolChoice)
	}
	if len(payload.Messages) != 3 {
		t.Fatalf("messages = %d: %s", len(payload.Messages), body)
	}
	assistant := payload.Messages[1]
	if len(assistant.ToolCalls) != 1 || assistant.ToolCalls[0].Function.Name != "get_weather" ||
		assistant.ToolCalls[0].Function.Arguments != `{"city":"Lagos"}` {
		t.Errorf("function call not converted: %+v", assistant)
	}
	tool := payload.Messages[2]
	if tool.Role != "tool" || tool.ToolCallID != assistant.ToolCalls[0].ID || tool.Name != "get_weather" {
		t.Errorf("function response not converted: %+v", tool)
	}

	// Response direction: tool_calls become functionCall parts.
	gemini := openAIToGemini(strings.NewReader(`{"choices":[{"message":{"tool_calls":[{"id":"call_1","function":{"name":"get_weather","arguments":"{\"city\":\"Lagos\"}"}}]},"finish_reason":"tool_calls"}]}`), "m")
	parts := gemini["candidates"].([]map[string]any)[0]["content"].(map[string]any)["parts"].([]map[string]any)
	if len(parts) != 1 {
		t.Fatalf("parts = %+v", parts)
	}
	call, ok := parts[0]["functionCall"].(map[string]any)
	if !ok || call["name"] != "get_weather" {
		t.Fatalf("function call not emitted: %+v", parts[0])
	}
	if args, _ := json.Marshal(call["args"]); string(args) != `{"city":"Lagos"}` {
		t.Errorf("args = %s", args)
	}
}

// A usage-only final chunk (the include_usage shape) must still deliver
// usageMetadata to the Gemini client.
func TestGeminiStreamDeliversUsageOnlyChunk(t *testing.T) {
	srv := newBridge(t, t.TempDir(), Account{ID: "gus", Family: "gus", BaseURL: "http://127.0.0.1:1", Key: "k"})
	srv.SetCatalog([]CatalogEntry{{ID: "gus/a:free", Family: "gus", Model: "a:free", Free: true}})
	rec := httptest.NewRecorder()
	streamGemini(rec, strings.NewReader(
		"data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n"+
			"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n"+
			"data: {\"choices\":[],\"usage\":{\"prompt_tokens\":7,\"completion_tokens\":2,\"total_tokens\":9}}\n\n"+
			"data: [DONE]\n\n"), "gus/a:free")
	if !strings.Contains(rec.Body.String(), "usageMetadata") {
		t.Fatalf("usage metadata never delivered:\n%s", rec.Body.String())
	}
	if !strings.Contains(rec.Body.String(), `"totalTokenCount":9`) {
		t.Errorf("usage values wrong:\n%s", rec.Body.String())
	}
	if !strings.Contains(rec.Body.String(), "STOP") {
		t.Errorf("finish reason missing:\n%s", rec.Body.String())
	}
}

// A provider that answers 503 on every account is asking the caller to wait,
// not reporting a broken account: the bridge must wait once and retry instead
// of failing the turn.
func TestForwardWaitsOutBusyOverload(t *testing.T) {
	var attempts int
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		attempts++
		if attempts == 1 {
			w.WriteHeader(http.StatusServiceUnavailable)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.Write([]byte(`{"choices":[{"message":{"role":"assistant","content":"served"}}]}`))
	}))
	defer upstream.Close()
	srv := newBridge(t, t.TempDir(), Account{ID: "hms", Family: "hms", BaseURL: upstream.URL + "/v1", Key: "k"})
	srv.SetCatalog([]CatalogEntry{{ID: "hms/a:free", Family: "hms", Model: "a:free", Free: true}})
	resp, _, err := srv.forward(context.Background(), "hms", "a:free", true, "/chat/completions", []byte(`{"model":"a:free"}`), nil)
	if err != nil {
		t.Fatalf("forward: %v", err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		t.Errorf("status = %d, want 200 after the retry", resp.StatusCode)
	}
	if attempts != 2 {
		t.Errorf("attempts = %d, want one retry", attempts)
	}
}
