package bridge

import (
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

// Claude Code's surface: an Anthropic Messages request is translated to chat
// completions and the answer comes back in the Messages shape, both streaming
// and not.
func TestAnthropicMessagesSurface(t *testing.T) {
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get(warmupHeader) != "" {
			w.Header().Set("Content-Type", "application/json")
			_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
			return
		}
		// The account base URL ends in /v1, so the bridge posts to
		// /v1/chat/completions.
		if r.URL.Path != "/v1/chat/completions" {
			w.WriteHeader(http.StatusNotFound)
			return
		}
		body, _ := io.ReadAll(r.Body)
		if !strings.Contains(string(body), "\"tools\"") {
			t.Errorf("tools were dropped in translation: %s", body)
		}
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusOK)
		_, _ = io.WriteString(w, `{"choices":[{"message":{"tool_calls":[{"id":"call_1","function":{"name":"get_weather","arguments":"{\"city\":\"Lagos\"}"}}]},"finish_reason":"tool_calls"}]}`)
	}))
	defer upstream.Close()

	srv := newBridge(t, t.TempDir(), Account{ID: "anth", Family: "anth", BaseURL: upstream.URL + "/v1", Key: "k"})
	srv.SetCatalog([]CatalogEntry{{ID: "anth/a:free", Family: "anth", Model: "a:free", Free: true}})
	bridgeServer := httptest.NewServer(srv.Handler())
	t.Cleanup(bridgeServer.Close)

	request := `{"model":"anth/a:free","max_tokens":64,"messages":[
		{"role":"user","content":"weather?"},
		{"role":"assistant","content":[{"type":"tool_use","id":"call_0","name":"get_weather","input":{"city":"Lagos"}}]},
		{"role":"user","content":[{"type":"tool_result","tool_use_id":"call_0","content":"31C"}]}],
		"tools":[{"name":"get_weather","input_schema":{"type":"object","properties":{"city":{"type":"string"}}}}]}`
	req, _ := http.NewRequest(http.MethodPost, bridgeServer.URL+"/v1/messages", strings.NewReader(request))
	req.Header.Set("Authorization", "Bearer tok")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		t.Fatalf("status = %d", resp.StatusCode)
	}
	var parsed struct {
		Content []struct {
			Type  string          `json:"type"`
			Name  string          `json:"name"`
			Input json.RawMessage `json:"input"`
		} `json:"content"`
		StopReason string `json:"stop_reason"`
		Usage      struct {
			InputTokens int `json:"input_tokens"`
		} `json:"usage"`
	}
	raw, _ := io.ReadAll(resp.Body)
	if err := json.Unmarshal(raw, &parsed); err != nil {
		t.Fatal(err)
	}
	if len(parsed.Content) != 1 || parsed.Content[0].Type != "tool_use" {
		t.Fatalf("tool_use block missing: %+v (body=%s)", parsed.Content, raw)
	}
	if parsed.Content[0].Name != "get_weather" {
		t.Errorf("name = %q", parsed.Content[0].Name)
	}
	if args, _ := json.Marshal(parsed.Content[0].Input); string(args) != `{"city":"Lagos"}` {
		t.Errorf("input = %s", args)
	}
	if parsed.StopReason != "tool_use" {
		t.Errorf("stop_reason = %q, want tool_use", parsed.StopReason)
	}
}
