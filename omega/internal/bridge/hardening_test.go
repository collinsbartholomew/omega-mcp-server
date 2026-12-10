package bridge

// Production-hardening tests: SSE passthrough flushing, rotation on every
// rate-limit status class, Retry-After propagation, request body limits,
// multi-source auth, catalog resilience and concurrent rotation.

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

// TestSSEPassthroughFlushesEveryChunk proves the client receives the first SSE
// chunk before the upstream handler finishes: the upstream writes a chunk,
// flushes, sleeps, then finishes. A buffering bridge would deliver everything
// only after the sleep.
func TestSSEPassthroughFlushesEveryChunk(t *testing.T) {
	firstSent := make(chan time.Time, 1)
	handlerDone := make(chan time.Time, 1)
	upstream := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/event-stream")
		w.WriteHeader(http.StatusOK)
		_, _ = io.WriteString(w, "data: {\"choices\":[{\"delta\":{\"content\":\"first\"}}]}\n\n")
		if f, ok := w.(http.Flusher); ok {
			f.Flush()
		}
		firstSent <- time.Now()
		time.Sleep(400 * time.Millisecond)
		_, _ = io.WriteString(w, "data: {\"choices\":[{\"delta\":{\"content\":\"second\"}}]}\n\n")
		handlerDone <- time.Now()
	})
	s := newBridge(t, t.TempDir(), Account{ID: "thsesa", Family: "thsesa", BaseURL: upstream.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "thsesa/a:free", Family: "thsesa", Model: "a:free", Free: true}})

	bridgeServer := httptest.NewServer(s.Handler())
	t.Cleanup(bridgeServer.Close)

	request, err := http.NewRequest(http.MethodPost, bridgeServer.URL+"/v1/chat/completions",
		strings.NewReader(`{"model":"thsesa/a:free","stream":true,"messages":[{"role":"user","content":"hi"}]}`))
	if err != nil {
		t.Fatal(err)
	}
	request.Header.Set("Authorization", "Bearer tok")
	resp, err := http.DefaultClient.Do(request)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.Header.Get("X-Accel-Buffering") != "no" {
		t.Errorf("X-Accel-Buffering = %q, want no", resp.Header.Get("X-Accel-Buffering"))
	}

	scanner := bufio.NewScanner(resp.Body)
	firstAt := time.Time{}
	chunks := 0
	for scanner.Scan() {
		line := scanner.Text()
		if strings.HasPrefix(line, "data: ") && strings.Contains(line, "first") {
			firstAt = time.Now()
			chunks++
			break
		}
	}
	if firstAt.IsZero() {
		t.Fatal("first chunk never arrived")
	}
	sent := <-firstSent
	done := <-handlerDone
	// Drain the rest so the handler can finish.
	go func() {
		for scanner.Scan() {
		}
	}()
	if firstAt.After(done) {
		t.Fatalf("first chunk arrived after the upstream handler finished (buffering): first=%v done=%v", firstAt, done)
	}
	if firstAt.Before(sent.Add(-50 * time.Millisecond)) {
		t.Fatalf("implausible timing: first=%v sent=%v", firstAt, sent)
	}
	_ = chunks
}

// TestSSEDetectedFromUpstreamContentType covers a client that did not ask for
// streaming but an upstream that answers text/event-stream anyway.
func TestSSEDetectedFromUpstreamContentType(t *testing.T) {
	upstream := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/event-stream")
		w.WriteHeader(http.StatusOK)
		_, _ = io.WriteString(w, "data: one\n\n")
		time.Sleep(150 * time.Millisecond)
		_, _ = io.WriteString(w, "data: two\n\n")
	})
	s := newBridge(t, t.TempDir(), Account{ID: "thses", Family: "thses", BaseURL: upstream.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "tokenharbor/a", Family: "thses", Model: "a", Free: true}})
	bridgeServer := httptest.NewServer(s.Handler())
	t.Cleanup(bridgeServer.Close)

	request, _ := http.NewRequest(http.MethodPost, bridgeServer.URL+"/v1/chat/completions",
		strings.NewReader(`{"model":"tokenharbor/a","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	resp, err := http.DefaultClient.Do(request)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.Header.Get("X-Accel-Buffering") != "no" {
		t.Errorf("X-Accel-Buffering = %q, want no (upstream SSE must disable buffering)", resp.Header.Get("X-Accel-Buffering"))
	}
	body, _ := io.ReadAll(resp.Body)
	if !strings.Contains(string(body), "data: two") {
		t.Fatalf("stream truncated: %q", string(body))
	}
}

// TestRotateOnPaymentRequiredAndServerError verifies 402 and 5xx rotate to the
// next account while 400/404 pass through without rotating.
func TestRotateOnPaymentRequiredAndServerError(t *testing.T) {
	for i, status := range []int{http.StatusPaymentRequired, http.StatusInternalServerError, http.StatusBadGateway} {
		stateDir := t.TempDir()
		var used atomic.Int64
		first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
			used.Add(1)
			w.WriteHeader(status)
		})
		second := upstream(t, func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
		})
		// Unique account ids per iteration: modelCooldowns is a package-global
		// keyed by account id, so reusing ids would leak cooldowns across runs.
		firstID, secondID := fmt.Sprintf("throt%d", i), fmt.Sprintf("throt%db", i)
		s := newBridge(t, stateDir,
			Account{ID: firstID, Family: "throt", BaseURL: first.URL, Key: "k1"},
			Account{ID: secondID, Family: "throt", BaseURL: second.URL, Key: "k2"})
		s.SetCatalog([]CatalogEntry{{ID: "throt/a:free", Family: "throt", Model: "a:free", Free: true}})

		recorder := httptest.NewRecorder()
		request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"throt/a:free","messages":[{"role":"user","content":"hi"}]}`))
		request.Header.Set("Authorization", "Bearer tok")
		s.Handler().ServeHTTP(recorder, request)
		if recorder.Code != http.StatusOK {
			t.Fatalf("status %d: status=%d body=%s", status, recorder.Code, recorder.Body.String())
		}
		if used.Load() != 1 {
			t.Fatalf("status %d: first account used %d times, want 1 (rotate on failure)", status, used.Load())
		}
		if eligible := s.eligible("throt", "a:free", true); len(eligible) != 1 || eligible[0].account.ID != secondID {
			t.Fatalf("status %d: failed account not cooling down: %+v", status, eligible)
		}
	}
}

// TestClientErrorsDoNotRotate verifies a 400 passes through untouched: no
// rotation to another account and no cooldown on the account. A 404/410 is a
// different animal — it means this key does not route the model — so it rotates.
func TestClientErrorsDoNotRotate(t *testing.T) {
	status := http.StatusBadRequest
	var used atomic.Int64
	otherUsed.Store(0)
	only := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		used.Add(1)
		w.WriteHeader(status)
		_, _ = io.WriteString(w, `{"error":"bad request"}`)
	})
	other := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		otherUsed.Add(1)
	})
	s := newBridge(t, t.TempDir(),
		Account{ID: "thcli", Family: "thcli", BaseURL: only.URL, Key: "k1"},
		Account{ID: "thcli2", Family: "thcli", BaseURL: other.URL, Key: "k2"})
	s.SetCatalog([]CatalogEntry{{ID: "thcli/a:free", Family: "thcli", Model: "a:free", Free: true}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"thcli/a:free","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != status {
		t.Fatalf("status %d passthrough: got %d", status, recorder.Code)
	}
	if used.Load() != 1 || otherUsed.Load() != 0 {
		t.Fatalf("client error rotated accounts: used=%d other=%d", used.Load(), otherUsed.Load())
	}
	if eligible := s.eligible("thcli", "a:free", true); len(eligible) != 2 {
		t.Fatalf("client error cooled the account down: %+v", eligible)
	}
}

// A key that cannot authenticate must never be handed back to the client as
// if it were the caller's problem: NVIDIA answers 401 for any non-nvapi
// credential, so the bridge rotates to the next account and benches this one.
func TestForwardRotatesOnUnauthorized(t *testing.T) {
	resetCooldowns()
	stateDir := t.TempDir()
	var used []string
	first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		used = append(used, "first")
		w.WriteHeader(http.StatusUnauthorized)
		_, _ = io.WriteString(w, `{"error":"Invalid JWT serialization: Missing dot delimiter(s)"}`)
	})
	second := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		used = append(used, "second")
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	})
	s := newBridge(t, stateDir,
		Account{ID: "nvauth", Family: "nvauth", BaseURL: first.URL, Key: "k1"},
		Account{ID: "nvauth2", Family: "nvauth", BaseURL: second.URL, Key: "k2"})
	s.SetCatalog([]CatalogEntry{{ID: "nvauth/a", Family: "nvauth", Model: "a", Free: true}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"nvauth/a","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK || !strings.Contains(recorder.Body.String(), "ok") {
		t.Fatalf("status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	if len(used) != 2 || used[0] != "first" || used[1] != "second" {
		t.Fatalf("rotation order = %v", used)
	}
	// The unauthorized account is benched: the retry uses the second account.
	// A fresh request each time — a consumed body reads empty the second time.
	used = nil
	recorder = httptest.NewRecorder()
	retry := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"nvauth/a","messages":[{"role":"user","content":"hi"}]}`))
	retry.Header.Set("Authorization", "Bearer tok")
	retry.Header.Set("Content-Type", "application/json")
	s.Handler().ServeHTTP(recorder, retry)
	if recorder.Code != http.StatusOK {
		t.Fatalf("retry status = %d body=%s", recorder.Code, recorder.Body.String())
	}
	if len(used) != 1 || used[0] != "second" {
		t.Fatalf("benched account was retried: %v", used)
	}
}

// A model one account does not route (404/410) must not bench the account: the
// next account may serve that very model, and this account stays eligible for
// every other model. When no account can serve it, the provider's own 404 is
// relayed instead of a synthetic 429.
func TestForwardRotatesOnUnroutableModel(t *testing.T) {
	resetCooldowns()
	stateDir := t.TempDir()
	var used []string
	first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		used = append(used, "first")
		w.WriteHeader(http.StatusNotFound)
		_, _ = io.WriteString(w, `{"error":"model not found"}`)
	})
	second := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		used = append(used, "second")
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	})
	s := newBridge(t, stateDir,
		Account{ID: "unroute", Family: "unroute", BaseURL: first.URL, Key: "k1"},
		Account{ID: "unroute2", Family: "unroute", BaseURL: second.URL, Key: "k2"})
	s.SetCatalog([]CatalogEntry{{ID: "unroute/a:free", Family: "unroute", Model: "a:free", Free: true}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"unroute/a:free","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK || !strings.Contains(recorder.Body.String(), "ok") {
		t.Fatalf("status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	if len(used) != 2 || used[0] != "first" || used[1] != "second" {
		t.Fatalf("rotation order = %v", used)
	}
	// The account is still routable for another model: only the unroutable
	// model was benched on it.
	if eligible := s.eligible("unroute", "b:free", true); len(eligible) != 2 {
		t.Fatalf("a 404 benched the whole account: %+v", eligible)
	}
	if eligible := s.eligible("unroute", "a:free", true); len(eligible) != 1 {
		t.Fatalf("the unroutable model was not benched on the failing account: %+v", eligible)
	}
}

func TestForwardRelaysUnroutableWhenNoAccountServesIt(t *testing.T) {
	resetCooldowns()
	stateDir := t.TempDir()
	first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusGone)
		_, _ = io.WriteString(w, `{"error":"end of life"}`)
	})
	s := newBridge(t, stateDir, Account{ID: "eol", Family: "eol", BaseURL: first.URL, Key: "k1"})
	s.SetCatalog([]CatalogEntry{{ID: "eol/a", Family: "eol", Model: "a", Free: true}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"eol/a","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusGone {
		t.Fatalf("status = %d, want the provider's 410 relayed", recorder.Code)
	}
	if !strings.Contains(recorder.Body.String(), "end of life") {
		t.Fatalf("body = %s, want the provider's reason", recorder.Body.String())
	}
}

var otherUsed atomic.Int64

// TestRetryAfterCarriedToClient verifies the maximum Retry-After across failed
// upstream responses is emitted on the bridge's 429 for both surfaces.
func TestRetryAfterCarriedToClient(t *testing.T) {
	first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Retry-After", "5")
		w.WriteHeader(http.StatusTooManyRequests)
	})
	second := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Retry-After", "12")
		w.WriteHeader(http.StatusTooManyRequests)
	})
	s := newBridge(t, t.TempDir(),
		Account{ID: "thraf", Family: "thraf", BaseURL: first.URL, Key: "k1"},
		Account{ID: "thraf2", Family: "thraf", BaseURL: second.URL, Key: "k2"})
	s.SetCatalog([]CatalogEntry{{ID: "thraf/a:free", Family: "thraf", Model: "a:free", Free: true}})

	// OpenAI surface: both accounts rate-limit, so every account is benched and
	// the request falls through to LimitExhausted with the max Retry-After.
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"thraf/a:free","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusTooManyRequests {
		t.Fatalf("openai status = %d body=%s", recorder.Code, recorder.Body.String())
	}
	if got := recorder.Header().Get("Retry-After"); got != "12" {
		t.Fatalf("openai Retry-After = %q, want 12 (max across upstreams)", got)
	}

	// Gemini surface: the earlier 429s benched both accounts for a:free, so
	// clear the cooldowns first. The same LimitExhausted Retry-After must
	// surface on this endpoint too.
	modelCooldowns.Range(func(key, _ any) bool {
		modelCooldowns.Delete(key)
		return true
	})
	for _, accounts := range s.accounts {
		for _, account := range accounts {
			account.cooldownUntil.Store(0)
		}
	}
	recorder = httptest.NewRecorder()
	request = httptest.NewRequest(http.MethodPost, "/v1beta/models/thraf/a:free:generateContent",
		strings.NewReader(`{"contents":[{"role":"user","parts":[{"text":"hi"}]}]}`))
	request.Header.Set("x-goog-api-key", "tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusTooManyRequests {
		t.Fatalf("gemini status = %d body=%s", recorder.Code, recorder.Body.String())
	}
	if got := recorder.Header().Get("Retry-After"); got != "12" {
		t.Fatalf("gemini Retry-After = %q, want 12", got)
	}
	var response map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &response); err != nil {
		t.Fatal(err)
	}
	if response["error"].(map[string]any)["status"] != "RESOURCE_EXHAUSTED" {
		t.Fatalf("gemini error envelope = %v", response)
	}
}

// TestChatBodyTooLargeReturns413 verifies the OpenAI surface answers 413 for an
// oversized body instead of decoding a truncated one.
func TestChatBodyTooLargeReturns413(t *testing.T) {
	var hit atomic.Bool
	upstream := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		hit.Store(true)
	})
	s := newBridge(t, t.TempDir(), Account{ID: "th413", Family: "th413", BaseURL: upstream.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "th413/a:free", Family: "th413", Model: "a:free", Free: true}})

	oversized := `{"model":"th413/a:free","messages":[{"role":"user","content":"` +
		strings.Repeat("x", int(maxRequestBodyBytes)) + `"}]}`
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(oversized))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusRequestEntityTooLarge {
		t.Fatalf("status = %d, want 413", recorder.Code)
	}
	if hit.Load() {
		t.Fatal("oversized body reached the upstream")
	}
}

// TestAuthAcceptsAnyMatchingCredential verifies every credential source is
// checked, not just the first non-empty one.
func TestAuthAcceptsAnyMatchingCredential(t *testing.T) {
	s := newBridge(t, t.TempDir(), Account{ID: "tokenharbor", Family: "tokenharbor", BaseURL: "http://127.0.0.1:1", Key: "k"})
	handler := s.Handler()

	cases := []struct {
		name   string
		setter func(r *http.Request)
		want   int
	}{
		{"wrong bearer plus matching x-goog-api-key", func(r *http.Request) {
			r.Header.Set("Authorization", "Bearer wrong")
			r.Header.Set("x-goog-api-key", "tok")
		}, http.StatusOK},
		// A URL query credential is only accepted on the Gemini surface: URLs
		// land in access logs and shell history, so the OpenAI-compatible
		// surfaces authenticate through headers alone.
		{"wrong bearer plus matching query key", func(r *http.Request) {
			r.Header.Set("Authorization", "Bearer wrong")
			r.URL.RawQuery = "key=tok"
		}, http.StatusUnauthorized},
		{"matching query key alone", func(r *http.Request) {
			r.URL.RawQuery = "key=tok"
		}, http.StatusUnauthorized},
		{"wrong x-goog-api-key plus matching bearer", func(r *http.Request) {
			r.Header.Set("Authorization", "Bearer tok")
			r.Header.Set("x-goog-api-key", "wrong")
		}, http.StatusOK},
		{"all wrong", func(r *http.Request) {
			r.Header.Set("Authorization", "Bearer wrong")
			r.Header.Set("x-goog-api-key", "wrong")
			r.URL.RawQuery = "key=wrong"
		}, http.StatusUnauthorized},
		{"no credentials", func(r *http.Request) {}, http.StatusUnauthorized},
	}
	for _, tc := range cases {
		recorder := httptest.NewRecorder()
		request := httptest.NewRequest(http.MethodGet, "/v1/models", nil)
		tc.setter(request)
		handler.ServeHTTP(recorder, request)
		if recorder.Code != tc.want {
			t.Fatalf("%s: status = %d, want %d", tc.name, recorder.Code, tc.want)
		}
	}
}

// TestRunRefusesEmptyToken verifies the bridge refuses to start unauthenticated
// unless AllowAnonymous is explicitly set.
func TestRunRefusesEmptyToken(t *testing.T) {
	s := New(Config{Bind: "127.0.0.1", Port: 0, AuthToken: "", Logger: discard()})
	err := s.Run(context.Background())
	if err == nil {
		t.Fatal("expected Run to refuse an empty auth token")
	}
	if !strings.Contains(err.Error(), "auth token") {
		t.Fatalf("error = %v", err)
	}

	// Explicit AllowAnonymous is allowed to start (and must stop cleanly).
	allowed := New(Config{Bind: "127.0.0.1", Port: 0, AuthToken: "", AllowAnonymous: true, Logger: discard()})
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan error, 1)
	go func() { done <- allowed.Run(ctx) }()
	time.Sleep(100 * time.Millisecond)
	cancel()
	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("anonymous run failed: %v", err)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("anonymous run did not stop")
	}
}

// TestRefreshCatalogKeepsPreviousOnFailure verifies a failed /models fetch keeps
// the previously served catalog instead of clearing it.
func TestRefreshCatalogKeepsPreviousOnFailure(t *testing.T) {
	var fail atomic.Bool
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		if fail.Load() {
			w.WriteHeader(http.StatusBadGateway)
			return
		}
		_, _ = io.WriteString(w, `{"data":[{"id":"a:free","context_length":1000}]}`)
	})
	stateDir := t.TempDir()
	s := newBridge(t, stateDir, Account{ID: "tokenharbor", Family: "tokenharbor", BaseURL: server.URL, Key: "k", FreeSuffix: true})
	writeState(t, stateDir, "tokenharbor", map[string]any{"tier": "free"}, nil)

	if err := s.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	if got := len(s.Catalog()); got != 1 {
		t.Fatalf("initial catalog = %d models", got)
	}

	fail.Store(true)
	if err := s.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	catalog := s.Catalog()
	if len(catalog) != 1 || catalog[0].Model != "a:free" {
		t.Fatalf("failed fetch cleared the catalog: %+v", catalog)
	}
}

// TestRefreshCatalogRespectsModelsEnabled verifies the models_enabled gate uses
// the same rules as tier eligibility.
func TestRefreshCatalogRespectsModelsEnabled(t *testing.T) {
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		_, _ = io.WriteString(w, `{"data":[{"id":"a:free","context_length":1000}]}`)
	})
	stateDir := t.TempDir()
	s := newBridge(t, stateDir, Account{ID: "tokenharbor", Family: "tokenharbor", BaseURL: server.URL, Key: "k", FreeSuffix: true})

	writeState(t, stateDir, "tokenharbor", map[string]any{"tier": "free", "models_enabled": false, "models_enabled_known": true}, nil)
	if err := s.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	if got := len(s.Catalog()); got != 0 {
		t.Fatalf("models_enabled=false served %d models", got)
	}

	// Unknown flag (not known) must not gate anything.
	writeState(t, stateDir, "tokenharbor", map[string]any{"tier": "free", "models_enabled": false}, nil)
	if err := s.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	if got := len(s.Catalog()); got != 1 {
		t.Fatalf("unknown models_enabled served %d models, want 1", got)
	}

	writeState(t, stateDir, "tokenharbor", map[string]any{"tier": "free", "models_enabled": true, "models_enabled_known": true}, nil)
	if err := s.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	if got := len(s.Catalog()); got != 1 {
		t.Fatalf("models_enabled=true served %d models, want 1", got)
	}

	// eligible() must gate the same way.
	s2 := newBridge(t, stateDir, Account{ID: "tokenharbor", Family: "tokenharbor", BaseURL: server.URL, Key: "k", FreeSuffix: true})
	writeState(t, stateDir, "tokenharbor", map[string]any{"tier": "free", "models_enabled": false, "models_enabled_known": true}, nil)
	if eligible := s2.eligible("tokenharbor", "a:free", true); len(eligible) != 0 {
		t.Fatalf("eligible ignored models_enabled=false: %+v", eligible)
	}
}

// TestNonStreamUpstreamTimeout verifies non-streaming upstream calls are
// bounded (shortened timeout for the test) while streaming calls carry no total
// deadline and outlive it.
func TestNonStreamUpstreamTimeout(t *testing.T) {
	original := nonStreamUpstreamTimeout
	nonStreamUpstreamTimeout = 50 * time.Millisecond
	t.Cleanup(func() { nonStreamUpstreamTimeout = original })

	// Non-streaming: the 500ms upstream response must exceed the 50ms budget.
	blocking := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		time.Sleep(500 * time.Millisecond)
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"late"}}]}`)
	})
	s := newBridge(t, t.TempDir(),
		Account{ID: "thto", Family: "thto", BaseURL: blocking.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "thto/a:free", Family: "thto", Model: "a:free", Free: true}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
		strings.NewReader(`{"model":"thto/a:free","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusServiceUnavailable {
		t.Fatalf("non-stream status = %d, want 503 (context deadline), body=%s", recorder.Code, recorder.Body.String())
	}

	// Streaming: the same slow upstream must succeed, proving no total deadline.
	resetCooldowns()
	streaming := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/event-stream")
		w.WriteHeader(http.StatusOK)
		time.Sleep(300 * time.Millisecond) // far beyond the shortened budget
		_, _ = io.WriteString(w, "data: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n\n")
	})
	s2 := newBridge(t, t.TempDir(),
		Account{ID: "thto2", Family: "thto2", BaseURL: streaming.URL, Key: "k"})
	s2.SetCatalog([]CatalogEntry{{ID: "thto2/a:free", Family: "thto2", Model: "a:free", Free: true}})

	recorder = httptest.NewRecorder()
	request = httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
		strings.NewReader(`{"model":"thto2/a:free","stream":true,"messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s2.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK || !strings.Contains(recorder.Body.String(), "late") {
		t.Fatalf("stream status = %d body=%s (streaming must not inherit the non-stream deadline)", recorder.Code, recorder.Body.String())
	}
}

// TestConcurrentRotation exercises 50 goroutines against 2 accounts where the
// first always rate-limits: every request must rotate to the healthy account
// and succeed. Run with -race.
func TestConcurrentRotation(t *testing.T) {
	resetCooldowns()
	var firstHits, secondHits atomic.Int64
	first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		firstHits.Add(1)
		w.Header().Set("Retry-After", "1")
		w.WriteHeader(http.StatusTooManyRequests)
	})
	second := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		secondHits.Add(1)
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	})
	s := newBridge(t, t.TempDir(),
		Account{ID: "thcon", Family: "thcon", BaseURL: first.URL, Key: "k1"},
		Account{ID: "thcon2", Family: "thcon", BaseURL: second.URL, Key: "k2"})
	s.SetCatalog([]CatalogEntry{{ID: "thcon/a:free", Family: "thcon", Model: "a:free", Free: true}})

	const workers = 50
	handler := s.Handler()
	var wg sync.WaitGroup
	failures := make([]string, workers)
	for i := 0; i < workers; i++ {
		wg.Add(1)
		go func(i int) {
			defer wg.Done()
			recorder := httptest.NewRecorder()
			request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
				strings.NewReader(fmt.Sprintf(`{"model":"thcon/a:free","messages":[{"role":"user","content":"hi %d"}]}`, i)))
			request.Header.Set("Authorization", "Bearer tok")
			handler.ServeHTTP(recorder, request)
			if recorder.Code != http.StatusOK || !strings.Contains(recorder.Body.String(), "ok") {
				failures[i] = strconv.Itoa(recorder.Code) + ": " + recorder.Body.String()
			}
		}(i)
	}
	wg.Wait()
	for i, failure := range failures {
		if failure != "" {
			t.Fatalf("worker %d failed: %s", i, failure)
		}
	}
	if secondHits.Load() != workers {
		t.Fatalf("healthy account served %d requests, want %d", secondHits.Load(), workers)
	}
	if firstHits.Load() == 0 {
		t.Fatal("rate-limited account was never tried")
	}
	if eligible := s.eligible("thcon", "a:free", true); len(eligible) != 1 || eligible[0].account.ID != "thcon2" {
		t.Fatalf("cooldown not applied after concurrent rotation: %+v", eligible)
	}
}

// TestRetryAfterFromHTTPDate covers the HTTP-date form of the header.
func TestRetryAfterFromHTTPDate(t *testing.T) {
	resp := &http.Response{Header: http.Header{}}
	resp.Header.Set("Retry-After", time.Now().Add(30*time.Second).UTC().Format("Mon, 02 Jan 2006 15:04:05 GMT"))
	if got := retryAfterFrom(resp); got <= 0 || got > 31*time.Second {
		t.Fatalf("retryAfterFrom(http-date) = %v", got)
	}
	resp.Header.Set("Retry-After", "")
	if got := retryAfterFrom(resp); got != 0 {
		t.Fatalf("empty Retry-After = %v", got)
	}
}

// TestLargeBodyWithinLimitStillWorks guards against over-eager 413s.
func TestLargeBodyWithinLimitStillWorks(t *testing.T) {
	upstream := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		if len(body) == 0 {
			t.Error("empty body reached upstream")
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	})
	s := newBridge(t, t.TempDir(), Account{ID: "thbig", Family: "thbig", BaseURL: upstream.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "thbig/a:free", Family: "thbig", Model: "a:free", Free: true}})

	big := `{"model":"thbig/a:free","messages":[{"role":"user","content":"` +
		strings.Repeat("x", 4<<20) + `"}]}`
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", bytes.NewReader([]byte(big)))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK {
		t.Fatalf("4MiB body rejected: status=%d body=%s", recorder.Code, recorder.Body.String())
	}
}

// /v1/limits must explain an account to an operator: the tier and plan it is
// on, how much of the allowance is spent, and when it resets — all facts the
// daemon already persists next to the limit state.
func TestLimitsExposesTierPlanAndUsage(t *testing.T) {
	reset := time.Now().Add(47 * time.Minute).UTC().Truncate(time.Second)
	stateDir := t.TempDir()
	writeState(t, stateDir, "lim1",
		map[string]any{
			"tier": "free", "plan_name": "Free", "on_plan": false,
			"free_exhausted": true, "used_pct": 92,
			"reset_at":   reset.Format(time.RFC3339),
			"limit_kind": "rate", "limit_until": reset.Format(time.RFC3339),
		}, nil)
	s := newBridge(t, stateDir, Account{ID: "lim1", Family: "lim", BaseURL: "http://127.0.0.1:1", Key: "k"})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodGet, "/v1/limits", nil)
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusOK {
		t.Fatalf("status = %d body=%s", recorder.Code, recorder.Body.String())
	}
	var parsed struct {
		Accounts []struct {
			Provider  string `json:"provider"`
			Tier      string `json:"tier"`
			Plan      string `json:"plan"`
			Kind      string `json:"limit_kind"`
			UsedPct   int    `json:"used_pct"`
			ResetAt   string `json:"reset_at"`
			Until     string `json:"limit_until"`
			Exhausted bool   `json:"exhausted"`
		} `json:"accounts"`
	}
	if err := json.Unmarshal(recorder.Body.Bytes(), &parsed); err != nil {
		t.Fatal(err)
	}
	if len(parsed.Accounts) != 1 {
		t.Fatalf("accounts = %+v", parsed.Accounts)
	}
	account := parsed.Accounts[0]
	if account.Provider != "lim1" || account.Tier != "free" || account.Plan != "Free" {
		t.Errorf("identity = %+v", account)
	}
	if account.UsedPct != 92 || account.ResetAt != reset.Format(time.RFC3339) {
		t.Errorf("usage = %+v, want 92%% resetting at %s", account, reset.Format(time.RFC3339))
	}
	if account.Kind != "rate" || account.Until != reset.Format(time.RFC3339) || !account.Exhausted {
		t.Errorf("limit state = %+v", account)
	}
}

// The reported failure: a slow model's first response outlasts a cold
// connection's patience, and the client sees a 503 "timeout awaiting response
// headers" on a model that answers every later turn. The warmup establishes
// the connection in parallel before the turn, so the real request finds a live
// upstream instead of paying the cold start on the client's clock.
func TestWarmupProtectsLaterTurnsFromAColdStart(t *testing.T) {
	resetCooldowns()
	resetWarms()
	stateDir := t.TempDir()
	var requests atomic.Int64
	slow := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if requests.Add(1) == 1 {
			// The cold start: a model that thinks before its first byte, or a
			// provider queue holding the request while the endpoint warms.
			time.Sleep(2 * time.Second)
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	}))
	t.Cleanup(slow.Close)
	s := newBridge(t, stateDir, Account{ID: "warm", Family: "warm", BaseURL: slow.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "warm/m", Family: "warm", Model: "m", Free: true}})

	serve := func(deadline time.Duration) (int, time.Duration) {
		ctx, cancel := context.WithTimeout(context.Background(), deadline)
		defer cancel()
		recorder := httptest.NewRecorder()
		request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"warm/m","messages":[{"role":"user","content":"hi"}]}`)).WithContext(ctx)
		request.Header.Set("Authorization", "Bearer tok")
		start := time.Now()
		s.Handler().ServeHTTP(recorder, request)
		return recorder.Code, time.Since(start)
	}

	// The first turn pays the cold start, and the warmup marks the account.
	if code, elapsed := serve(10 * time.Second); code != http.StatusOK {
		t.Fatalf("first turn status = %d", code)
	} else if elapsed < time.Second {
		t.Errorf("the first turn did not pay the cold start: %s", elapsed)
	}
	if at, ok := warmAt("warm", "m"); !ok || time.Since(at) > 5*time.Second {
		t.Errorf("the account was not marked warm: %v %v", at, ok)
	}

	// Every later turn is warm: the same request that needed seconds now
	// answers inside a deadline a client would actually use.
	if code, elapsed := serve(1500 * time.Millisecond); code != http.StatusOK {
		t.Fatalf("warm turn status = %d", code)
	} else if elapsed > 1500*time.Millisecond {
		t.Errorf("the warm turn was as slow as the cold one: %s", elapsed)
	}
}

// A client whose deadline expires during the cold start loses that turn, but
// the warmup keeps running on its own budget, so the next turn is warm. This
// is the difference between a one-off slow first turn and the reported
// failure: a 503 on every turn of a model that works.
func TestWarmupOutlivesTheClientsDeadline(t *testing.T) {
	resetCooldowns()
	resetWarms()
	stateDir := t.TempDir()
	var requests atomic.Int64
	slow := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if requests.Add(1) == 1 {
			time.Sleep(2 * time.Second)
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	}))
	t.Cleanup(slow.Close)
	s := newBridge(t, stateDir, Account{ID: "warm2", Family: "warm2", BaseURL: slow.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "warm2/m", Family: "warm2", Model: "m", Free: true}})

	ctx, cancel := context.WithTimeout(context.Background(), 800*time.Millisecond)
	defer cancel()
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"warm2/m","messages":[{"role":"user","content":"hi"}]}`)).WithContext(ctx)
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code == http.StatusOK {
		t.Skip("the cold start finished before the client deadline; nothing to prove")
	}
	// The client is gone; the warmup is not. Wait for it and confirm.
	deadline := time.Now().Add(5 * time.Second)
	for time.Now().Before(deadline) {
		if _, ok := warmAt("warm2", "m"); ok {
			return
		}
		time.Sleep(50 * time.Millisecond)
	}
	t.Error("the warmup died with the client's deadline")
}

// A family whose warmup route does not answer (a Responses-only gateway has no
// /chat/completions) must not be waited for on every turn.
func TestWarmupSkipsFamiliesWithoutAWarmupRoute(t *testing.T) {
	resetWarms()
	stateDir := t.TempDir()
	var hits atomic.Int64
	noChat := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		// The warmup is recognisable by its minimal body; a real turn on the
		// same route is served normally.
		body, _ := io.ReadAll(r.Body)
		if strings.Contains(string(body), `"hi"`) && strings.Contains(string(body), `"max_tokens":1`) {
			hits.Add(1)
			w.WriteHeader(http.StatusNotFound)
			_, _ = io.WriteString(w, `{"error":"no chat route"}`)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	}))
	t.Cleanup(noChat.Close)
	s := newBridge(t, stateDir, Account{ID: "nochat", Family: "nochat", BaseURL: noChat.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "nochat/m", Family: "nochat", Model: "m", Free: true}})

	serve := func() {
		recorder := httptest.NewRecorder()
		request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"nochat/m","messages":[{"role":"user","content":"hi"}]}`))
		request.Header.Set("Authorization", "Bearer tok")
		s.Handler().ServeHTTP(recorder, request)
		if recorder.Code != http.StatusOK {
			t.Fatalf("status = %d body = %s", recorder.Code, recorder.Body.String())
		}
	}
	serve()
	first := hits.Load()
	serve()
	if hits.Load() != first {
		t.Errorf("the unwarmable family was probed again: %d -> %d", first, hits.Load())
	}
}

// resetWarms clears the package-global warmup map so tests that run repeatedly
// or share account ids do not inherit a warm connection.
func resetWarms() {
	warmups.Range(func(key, _ any) bool {
		warmups.Delete(key)
		return true
	})
}

// An overload must not bench an account for the whole cooldown: the queue
// depth clears in seconds, and the account is back in the rotation on the next
// request instead of leaving its siblings to absorb the traffic alone.
func TestOverloadStandsAnAccountDownBriefly(t *testing.T) {
	resetCooldowns()
	resetWarms()
	stateDir := t.TempDir()
	var used []string
	var mu sync.Mutex
	record := func(name string) {
		mu.Lock()
		used = append(used, name)
		mu.Unlock()
	}
	busy := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		record("busy")
		w.WriteHeader(http.StatusServiceUnavailable)
		_, _ = io.WriteString(w, `{"error":"Overloaded"}`)
	})
	ready := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		record("ready")
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"}}]}`)
	})
	s := newBridge(t, stateDir,
		Account{ID: "ov1", Family: "ov", BaseURL: busy.URL, Key: "k1"},
		Account{ID: "ov2", Family: "ov", BaseURL: ready.URL, Key: "k2"})
	s.SetCatalog([]CatalogEntry{{ID: "ov/m", Family: "ov", Model: "m", Free: true}})

	serve := func() int {
		recorder := httptest.NewRecorder()
		request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"ov/m","messages":[{"role":"user","content":"hi"}]}`))
		request.Header.Set("Authorization", "Bearer tok")
		s.Handler().ServeHTTP(recorder, request)
		return recorder.Code
	}
	if code := serve(); code != http.StatusOK {
		t.Fatalf("first turn status = %d: the ready account must serve it", code)
	}
	// The busy account is benched, so the second turn uses the ready one.
	if code := serve(); code != http.StatusOK {
		t.Fatalf("second turn status = %d", code)
	}
	mu.Lock()
	got := append([]string(nil), used...)
	mu.Unlock()
	if !containsString(got, "ready") {
		t.Fatalf("the ready account never served a turn: %v", got)
	}
	// The busy account is stood down, not benched for the cooldown, so it is
	// back in the rotation within seconds.
	deadline := time.Now().Add(20 * time.Second)
	for time.Now().Before(deadline) {
		if len(s.eligible("ov", "m", true)) == 2 {
			return
		}
		time.Sleep(50 * time.Millisecond)
	}
	t.Error("the busy account did not return to the rotation after the stand-down")
}

// When every account is busy the client is told the provider's own status, not
// a synthetic 429: an overload is recoverable and a client that retries should
// see 503, while a quota sees 429 with the Retry-After.
func TestAllAccountsOverloadedRelaysTheProviderStatus(t *testing.T) {
	resetCooldowns()
	resetWarms()
	stateDir := t.TempDir()
	busy := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Retry-After", "7")
		w.WriteHeader(http.StatusServiceUnavailable)
		_, _ = io.WriteString(w, `{"error":"Overloaded","type":"Overloaded"}`)
	})
	s := newBridge(t, stateDir, Account{ID: "ovonly", Family: "ovonly", BaseURL: busy.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "ovonly/m", Family: "ovonly", Model: "m", Free: true}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"ovonly/m","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusServiceUnavailable {
		t.Fatalf("status = %d, want the provider's 503 (body %s)", recorder.Code, recorder.Body.String())
	}
	if !strings.Contains(recorder.Body.String(), "Overloaded") {
		t.Errorf("body = %s, want the provider's own answer", recorder.Body.String())
	}
	if got := recorder.Header().Get("Retry-After"); got != "7" {
		t.Errorf("Retry-After = %q, want the provider's 7", got)
	}
}

// A client that every account refuses must be told why: an account-level
// limit with its recovery time, a per-model bench, or no accounts at all.
// "No eligible account" alone reads as a configuration error and sends the
// reader looking in the wrong place.
func TestNoEligibleAccountExplainsWhy(t *testing.T) {
	resetCooldowns()
	resetWarms()
	stateDir := t.TempDir()
	limited := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Retry-After", "90")
		w.WriteHeader(http.StatusTooManyRequests)
		_, _ = io.WriteString(w, `{"error":"rate"}`)
	})
	s := newBridge(t, stateDir, Account{ID: "why1", Family: "why", BaseURL: limited.URL, Key: "k1"})
	s.SetCatalog([]CatalogEntry{{ID: "why/m", Family: "why", Model: "m", Free: true}})

	// The first turn benches the account for the provider's Retry-After.
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"why/m","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)

	// The next turn finds no eligible account and says which one, and until
	// when, in the error it returns.
	recorder = httptest.NewRecorder()
	request = httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(`{"model":"why/m","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	body := recorder.Body.String()
	if !strings.Contains(body, "why1") {
		t.Errorf("the message does not name the benched account: %s", body)
	}
	if !strings.Contains(body, "provider limit") {
		t.Errorf("the message does not give the reason: %s", body)
	}
	if !strings.Contains(body, "until") {
		t.Errorf("the message does not say when the account recovers: %s", body)
	}
}

// An unknown model must tell the caller what is available and what it may have
// meant: a bare 404 leaves an operator guessing which prefix their client is
// missing, and the fix is one typo away.
func TestUnknownModelErrorIsActionable(t *testing.T) {
	stateDir := t.TempDir()
	s := newBridge(t, stateDir)
	s.SetCatalog([]CatalogEntry{
		{ID: "nvidia/stepfun-ai/step-5-preview", Family: "nvidia", Model: "stepfun-ai/step-5-preview"},
		{ID: "coarena/gemini-3-8-flash", Family: "coarena", Model: "gemini-3-8-flash"},
	})
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
		strings.NewReader(`{"model":"coarena/gemini-4-argon","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusNotFound {
		t.Fatalf("status = %d", recorder.Code)
	}
	body := recorder.Body.String()
	if !strings.Contains(body, "unknown model coarena/gemini-4-argon") {
		t.Errorf("the message does not name the asked-for model: %s", body)
	}
	if !strings.Contains(body, "nvidia/stepfun-ai/step-5-preview") {
		t.Errorf("the message does not list what is served: %s", body)
	}
	if !strings.Contains(body, "did you mean coarena/gemini-3-8-flash") {
		t.Errorf("the message does not suggest the near match: %s", body)
	}
}

func TestClosestModelsRanksBySimilarity(t *testing.T) {
	served := []string{"coarena/gemini-3-8-flash", "coarena/gpt-6-luna", "nvidia/stepfun-ai/step-5-preview"}
	got := closestModels(served, "gemini-4-argon", 3)
	if len(got) == 0 || got[0] != "coarena/gemini-3-8-flash" {
		t.Errorf("closest = %v, want coarena/gemini-3-8-flash first", got)
	}
	if got := closestModels(served, "", 3); len(got) != 0 {
		t.Errorf("an empty ask matched %v", got)
	}
}

// A model the bridge has served before is not unknown: it is gated. A client
// that asks for one mid-refresh (a benched account, a probe in flight) must be
// told it will return, not handed an unknown-model dead end that reads like a
// typo.
func TestGatedModelReportsKnownButUnavailable(t *testing.T) {
	stateDir := t.TempDir()
	s := newBridge(t, stateDir, Account{ID: "gate", Family: "gate", BaseURL: "http://127.0.0.1:1", Key: "k"})
	// The roster learns the model before it is gated out of the live catalog.
	s.SetCatalog([]CatalogEntry{{ID: "gate/m", Family: "gate", Model: "m", Free: true}})
	s.serveUntilRostered(t, "gate/m")
	s.SetCatalog(nil) // every account benched: the live catalog no longer serves it

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
		strings.NewReader(`{"model":"gate/m","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusServiceUnavailable {
		t.Fatalf("status = %d, want 503 (retryable), body %s", recorder.Code, recorder.Body.String())
	}
	if !strings.Contains(recorder.Body.String(), "known but not being served right now") {
		t.Errorf("body = %s", recorder.Body.String())
	}
}

// A model the bridge has never served is still an unknown-model error, and the
// message stays actionable.
func TestNeverServedModelIsStillUnknown(t *testing.T) {
	s := newBridge(t, t.TempDir(), Account{ID: "nv2", Family: "nv2", BaseURL: "http://127.0.0.1:1", Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "nv2/live", Family: "nv2", Model: "live", Free: true}})
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
		strings.NewReader(`{"model":"nv2/never-existed","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusNotFound {
		t.Fatalf("status = %d, want 404", recorder.Code)
	}
	if !strings.Contains(recorder.Body.String(), "nv2/live") {
		t.Errorf("the message does not list what is served: %s", recorder.Body.String())
	}
}

// serveUntilRostered waits until the bridge's roster contains the id, so a test
// can rely on the model being recognised after it stops serving.
func (s *Server) serveUntilRostered(t *testing.T, id string) {
	t.Helper()
	deadline := time.Now().Add(2 * time.Second)
	for time.Now().Before(deadline) {
		if _, _, ok := s.rosterEntry(id); ok {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	t.Fatalf("%s never reached the roster", id)
}

// A provider whose catalog ids carry the family prefix (NVIDIA reports
// nvidia/nemotron-...) must still resolve the id a client types without the
// prefix. The served catalog carries exactly one prefix, and the bare id is
// what the entry's Model is, so both forms reach the same model.
func TestBareIdResolvesForPrefixedProviders(t *testing.T) {
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write([]byte(`{"data":[{"id":"nvidia/nemotron-3.5-super-vl-120b-a12b"}]}`))
	}))
	t.Cleanup(upstream.Close)
	s := newBridge(t, t.TempDir(), Account{ID: "nvp", Family: "nvidia", BaseURL: upstream.URL, Key: "k"})
	if err := s.RefreshCatalog(context.Background()); err != nil {
		t.Fatal(err)
	}
	catalog := s.Catalog()
	if len(catalog) != 1 || catalog[0].ID != "nvidia/nemotron-3.5-super-vl-120b-a12b" {
		t.Fatalf("catalog = %+v", catalog)
	}
	// Model keeps the id the upstream endpoint accepts: a bare id 404s on this
	// provider, so forwarding it would break every turn.
	if catalog[0].Model != "nvidia/nemotron-3.5-super-vl-120b-a12b" {
		t.Errorf("Model = %q, want the full id the provider accepts", catalog[0].Model)
	}
	for _, asked := range []string{"nvidia/nemotron-3.5-super-vl-120b-a12b", "nemotron-3.5-super-vl-120b-a12b"} {
		entry, upstream, ok := s.resolve(asked)
		if !ok {
			t.Errorf("%q did not resolve", asked)
			continue
		}
		if entry.ID != catalog[0].ID {
			t.Errorf("%q resolved to %+v", asked, entry)
		}
		// Whichever form the client sends, the id forwarded upstream is the one
		// the provider answers.
		if upstream != "nvidia/nemotron-3.5-super-vl-120b-a12b" {
			t.Errorf("%q would forward %q upstream", asked, upstream)
		}
	}
}
