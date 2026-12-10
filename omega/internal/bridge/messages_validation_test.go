package bridge

// Surface tests for the fixes that protect a provider call and a client's
// trust: a malformed conversation never reaches the provider, the query
// credential is only accepted where the contract requires it, and a provider
// that serves a different model says so instead of doing it silently.

import (
	"bytes"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
)

// A structurally invalid conversation is refused before a provider call: the
// provider would burn a quota slot before refusing it with its own wording,
// so the caller learned the wrong thing and paid for the privilege.
func TestChatValidatesMessagesBeforeUpstream(t *testing.T) {
	for _, tc := range []struct{ name, body, want string }{
		{"empty messages", `{"model":"d3/a:free","messages":[]}`, "messages must be a non-empty"},
		{"missing messages", `{"model":"d3/a:free"}`, "messages must be a non-empty"},
		{"messages as a string", `{"model":"d3/a:free","messages":"not-an-array"}`, "messages must be a non-empty array of objects"},
		{"message missing role", `{"model":"d3/a:free","messages":[{"content":"hi"}]}`, "message role"},
		{"message invalid role", `{"model":"d3/a:free","messages":[{"role":"wizard","content":"hi"}]}`, "message role"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			provider := upstream(t, func(w http.ResponseWriter, r *http.Request) {
				t.Error("an invalid request reached the provider")
			})
			defer provider.Close()
			s := newBridge(t, t.TempDir(), Account{ID: "d3", Family: "d3", BaseURL: provider.URL, Key: "k"})
			s.SetCatalog([]CatalogEntry{{ID: "d3/a:free", Family: "d3", Model: "a:free", Free: true}})
			recorder := httptest.NewRecorder()
			request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(tc.body))
			request.Header.Set("Authorization", "Bearer tok")
			s.Handler().ServeHTTP(recorder, request)
			if recorder.Code != http.StatusBadRequest {
				t.Fatalf("status = %d, want 400", recorder.Code)
			}
			if !strings.Contains(recorder.Body.String(), tc.want) {
				t.Errorf("body = %q, want it to mention %q", recorder.Body.String(), tc.want)
			}
		})
	}
	t.Run("valid minimal request passes", func(t *testing.T) {
		provider := upstream(t, func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = w.Write([]byte(`{"id":"x","model":"a:free","choices":[{"index":0,"message":{"role":"assistant","content":"ok"}}]}`))
		})
		defer provider.Close()
		s := newBridge(t, t.TempDir(), Account{ID: "d3", Family: "d3", BaseURL: provider.URL, Key: "k"})
		s.SetCatalog([]CatalogEntry{{ID: "d3/a:free", Family: "d3", Model: "a:free", Free: true}})
		recorder := httptest.NewRecorder()
		request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
			strings.NewReader(`{"model":"d3/a:free","messages":[{"role":"user","content":"hi"}]}`))
		request.Header.Set("Authorization", "Bearer tok")
		s.Handler().ServeHTTP(recorder, request)
		if recorder.Code != http.StatusOK {
			t.Fatalf("status = %d, want 200; body %s", recorder.Code, recorder.Body.String())
		}
	})
}

// The query-string credential lands in access logs, shell history and crash
// reports, so only the Gemini surface (Google's own API puts the key there)
// accepts it; every other surface authenticates through headers alone.
func TestQueryCredentialIsGeminiOnly(t *testing.T) {
	s := newBridge(t, t.TempDir(), Account{ID: "d12", Family: "d12", BaseURL: "http://127.0.0.1:1", Key: "k"})
	for _, path := range []string{"/v1/models", "/v1/responses"} {
		recorder := httptest.NewRecorder()
		request := httptest.NewRequest(http.MethodGet, path+"?key=tok", nil)
		s.Handler().ServeHTTP(recorder, request)
		// The query credential is not a header, so the request is simply not
		// authorized: any 2xx would mean the bridge still trusts the URL.
		if recorder.Code < 400 {
			t.Errorf("%s accepted a query credential it must refuse: status = %d", path, recorder.Code)
		}
	}
	// The Gemini surface keeps the query credential.
	recorder := httptest.NewRecorder()
	s.Handler().ServeHTTP(recorder, httptest.NewRequest(http.MethodGet, "/v1beta/models?key=tok", nil))
	if recorder.Code == http.StatusUnauthorized {
		t.Error("the Gemini surface refused its own query credential")
	}
}

// A provider that serves a different model than requested is annotated and
// logged; the provider's own model field is left alone.
func TestChatUpstreamModelSubstitutionIsAnnotated(t *testing.T) {
	provider := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"id":"x","model":"gpt-6-luna","choices":[{"index":0,"message":{"role":"assistant","content":"ok"}}]}`))
	})
	defer provider.Close()
	s := newBridge(t, t.TempDir(), Account{ID: "d14", Family: "d14", BaseURL: provider.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "d14/deepseek-v4-1-flash-1017", Family: "d14", Model: "deepseek-v4-1-flash-1017", Free: true}})
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
		strings.NewReader(`{"model":"d14/deepseek-v4-1-flash-1017","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK {
		t.Fatalf("status = %d, want 200; body %s", recorder.Code, recorder.Body.String())
	}
	var payload map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &payload); err != nil {
		t.Fatalf("response is not JSON: %v", err)
	}
	if payload["model"] != "gpt-6-luna" {
		t.Errorf("the provider's model field was rewritten: %v", payload["model"])
	}
	if payload["omega_upstream_model"] != "gpt-6-luna" {
		t.Errorf("the served model was not annotated: %v", payload["omega_upstream_model"])
	}
}

func TestChatMatchingUpstreamModelIsQuiet(t *testing.T) {
	provider := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"id":"x","model":"deepseek-v4-1-flash-1017","choices":[{"index":0,"message":{"role":"assistant","content":"ok"}}]}`))
	})
	defer provider.Close()
	s := newBridge(t, t.TempDir(), Account{ID: "d14b", Family: "d14b", BaseURL: provider.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "d14b/deepseek-v4-1-flash-1017", Family: "d14b", Model: "deepseek-v4-1-flash-1017", Free: true}})
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
		strings.NewReader(`{"model":"d14b/deepseek-v4-1-flash-1017","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if strings.Contains(recorder.Body.String(), "omega_upstream_model") {
		t.Errorf("a matching model was annotated anyway: %s", recorder.Body.String())
	}
}

func TestAnnotateUpstreamModelHandlesNonJSON(t *testing.T) {
	plain := []byte("not json at all")
	if got := annotateUpstreamModel(plain, "m", "m", nil); !bytes.Equal(got, plain) {
		t.Errorf("a non-JSON body was rewritten: %q", got)
	}
	body := []byte(`{"choices":[]}`)
	if got := annotateUpstreamModel(body, "m", "m", nil); !bytes.Equal(got, body) {
		t.Errorf("a response without a model was rewritten: %q", got)
	}
}
