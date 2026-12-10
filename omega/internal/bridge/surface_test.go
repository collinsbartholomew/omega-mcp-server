package bridge

// Surface-contract tests for the bridge's HTTP behaviour: what a client sees
// when it sends a body the bridge cannot use, when it calls a path or a method
// the bridge does not serve, and when an upstream answers with nothing at all.
// Each of these used to be answered in a shape the client could not act on.

import (
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

// largeBodyReader supplies size bytes of payload without holding them in memory,
// so a body-cap test costs the limit, not twice the limit.
type largeBodyReader struct{ remaining int64 }

func (r *largeBodyReader) Read(p []byte) (int, error) {
	if r.remaining <= 0 {
		return 0, io.EOF
	}
	if int64(len(p)) > r.remaining {
		p = p[:r.remaining]
	}
	for i := range p {
		p[i] = 'x'
	}
	r.remaining -= int64(len(p))
	return len(p), nil
}

// A body that is not JSON at all must not be reported as a missing model: the
// caller has to fix the body, not the model field, and the two fixes are
// different. A valid body with no model still says so.
func TestChatInvalidBodyAndMissingModelAreDistinct(t *testing.T) {
	s := newBridge(t, t.TempDir(), Account{ID: "d2", Family: "d2", BaseURL: "http://127.0.0.1:1", Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "d2/a:free", Family: "d2", Model: "a:free", Free: true}})

	for _, tc := range []struct{ name, body, want string }{
		{"truncated json", `{"model":`, "invalid request body"},
		{"not json at all", `this is not json`, "invalid request body"},
		{"json but no model", `{"messages":[{"role":"user","content":"hi"}]}`, "model is required"},
	} {
		recorder := httptest.NewRecorder()
		request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions", strings.NewReader(tc.body))
		request.Header.Set("Authorization", "Bearer tok")
		s.Handler().ServeHTTP(recorder, request)
		if recorder.Code != http.StatusBadRequest {
			t.Fatalf("%s: status = %d, want 400", tc.name, recorder.Code)
		}
		if body := recorder.Body.String(); !strings.Contains(body, tc.want) {
			t.Fatalf("%s: body = %s, want it to say %q", tc.name, body, tc.want)
		}
		if tc.name != "json but no model" {
			if body := recorder.Body.String(); strings.Contains(body, "model is required") {
				t.Fatalf("%s: a malformed body must not read as a missing model: %s", tc.name, body)
			}
		}
	}
}

// An unserved path must answer in the bridge's own JSON error shape, naming the
// routes that do exist, instead of Go's stock text/plain 404: a client that
// misconfigured its base_url has to be able to read the answer.
func TestUnknownPathAnswersJSONWithTheRouteList(t *testing.T) {
	s := newBridge(t, t.TempDir())

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodGet, "/v1/typo", nil)
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusNotFound {
		t.Fatalf("status = %d, want 404", recorder.Code)
	}
	if got := recorder.Header().Get("Content-Type"); !strings.Contains(got, "application/json") {
		t.Fatalf("Content-Type = %q, want application/json (not Go's text/plain 404)", got)
	}
	var parsed struct {
		Error  string   `json:"error"`
		Routes []string `json:"routes"`
	}
	if err := json.Unmarshal(recorder.Body.Bytes(), &parsed); err != nil {
		t.Fatalf("body is not the bridge's JSON envelope: %v (%s)", err, recorder.Body.String())
	}
	if !strings.Contains(parsed.Error, "/v1/typo") {
		t.Errorf("the message does not name the path that was asked for: %s", parsed.Error)
	}
	for _, route := range []string{"/v1/chat/completions", "/v1/models", "/v1/messages", "/healthz"} {
		if !containsString(parsed.Routes, route) {
			t.Errorf("the route list omits %s: %v", route, parsed.Routes)
		}
	}
}

// Health probes are spelled both ways by the clients that reach this port, so
// both must answer: /health used to 404 while /healthz worked, which reads as
// an outage to anything probing the port.
func TestHealthAliasAnswersLikeHealthz(t *testing.T) {
	s := newBridge(t, t.TempDir())
	for _, path := range []string{"/healthz", "/health"} {
		recorder := httptest.NewRecorder()
		s.Handler().ServeHTTP(recorder, httptest.NewRequest(http.MethodGet, path, nil))
		if recorder.Code != http.StatusOK {
			t.Fatalf("GET %s: status = %d, want 200", path, recorder.Code)
		}
		var parsed map[string]any
		if err := json.Unmarshal(recorder.Body.Bytes(), &parsed); err != nil {
			t.Fatalf("GET %s: %v", path, err)
		}
		if parsed["status"] != "ok" {
			t.Errorf("GET %s: body = %v", path, parsed)
		}
	}
}

// A GET on a POST-only surface is a method mistake, not a malformed request:
// answering 400 sends the caller looking at the body it did send.
func TestNonPostOnThePostSurfacesIsRejectedWith405(t *testing.T) {
	s := newBridge(t, t.TempDir(), Account{ID: "d10", Family: "d10", BaseURL: "http://127.0.0.1:1", Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "d10/a:free", Family: "d10", Model: "a:free", Free: true}})

	for _, path := range []string{"/v1/chat/completions", "/v1/responses", "/responses", "/v1/messages"} {
		recorder := httptest.NewRecorder()
		request := httptest.NewRequest(http.MethodGet, path, nil)
		request.Header.Set("Authorization", "Bearer tok")
		s.Handler().ServeHTTP(recorder, request)
		if recorder.Code != http.StatusMethodNotAllowed {
			t.Fatalf("GET %s: status = %d, want 405", path, recorder.Code)
		}
		if got := recorder.Header().Get("Allow"); got != http.MethodPost {
			t.Errorf("GET %s: Allow = %q, want POST", path, got)
		}
		if got := recorder.Header().Get("Content-Type"); !strings.Contains(got, "application/json") {
			t.Errorf("GET %s: Content-Type = %q, want the JSON envelope", path, got)
		}
	}
}

// The Anthropic surface caps a body like every other surface: an oversized one
// is 413 (the caller can send a smaller body), not a 400 that reads as a
// malformed request, and an empty one is 400.
func TestAnthropicBodyCapAndEmptyBody(t *testing.T) {
	var hit atomic.Bool
	up := upstream(t, func(w http.ResponseWriter, r *http.Request) { hit.Store(true) })
	s := newBridge(t, t.TempDir(), Account{ID: "d11", Family: "d11", BaseURL: up.URL + "/v1", Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "d11/a:free", Family: "d11", Model: "a:free", Free: true}})

	oversized := httptest.NewRequest(http.MethodPost, "/v1/messages", &largeBodyReader{remaining: maxRequestBodyBytes + 1})
	oversized.Header.Set("Authorization", "Bearer tok")
	recorder := httptest.NewRecorder()
	s.Handler().ServeHTTP(recorder, oversized)
	if recorder.Code != http.StatusRequestEntityTooLarge {
		t.Fatalf("oversized body: status = %d, want 413", recorder.Code)
	}
	if hit.Load() {
		t.Fatal("an oversized body reached the upstream")
	}

	empty := httptest.NewRequest(http.MethodPost, "/v1/messages", nil)
	empty.Header.Set("Authorization", "Bearer tok")
	recorder = httptest.NewRecorder()
	s.Handler().ServeHTTP(recorder, empty)
	if recorder.Code != http.StatusBadRequest {
		t.Fatalf("empty body: status = %d, want 400", recorder.Code)
	}
	if body := recorder.Body.String(); !strings.Contains(body, "empty") {
		t.Errorf("empty body: message does not say the body is empty: %s", body)
	}
}

// A provider that answers a plain 500 is broken, not out of quota for this key.
// Benching the account for the whole cooldown over one internal error takes a
// healthy key out of the rotation for two minutes while its siblings absorb the
// traffic, so the stand-down is capped at the short bench an overload gets.
func TestPlainServerErrorGetsTheShortStandDown(t *testing.T) {
	resetCooldowns()
	stateDir := t.TempDir()
	var hits atomic.Int64
	first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		hits.Add(1)
		w.WriteHeader(http.StatusInternalServerError)
	})
	// The cooldown is two minutes: the bug this guards against is a 500 costing
	// the full two.
	s := newBridge(t, stateDir, Account{ID: "d8", Family: "d8", BaseURL: first.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "d8/a:free", Family: "d8", Model: "a:free", Free: true}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/chat/completions",
		strings.NewReader(`{"model":"d8/a:free","messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusInternalServerError {
		t.Fatalf("status = %d, want the provider's 500 relayed", recorder.Code)
	}

	account := s.accounts["d8"][0]
	remaining := time.Until(time.Unix(0, account.cooldownUntil.Load()))
	if remaining <= 0 || remaining > overloadBench {
		t.Fatalf("account benched for %v, want at most %v", remaining, overloadBench)
	}
	until, ok := modelCooldownUntil("d8", "a:free")
	if !ok {
		t.Fatal("the model was not benched at all")
	}
	if modelRemaining := time.Until(until); modelRemaining <= 0 || modelRemaining > overloadBench {
		t.Fatalf("model benched for %v, want at most %v", modelRemaining, overloadBench)
	}
}

// A provider that answers an error status with no body at all must not be
// relayed as an empty response: the client would see a bare 500 it cannot
// attribute. The bridge substitutes its own envelope, so every surface that
// renders the relayed body (the Messages translator reads it) has something to
// show.
func TestEmptyUpstreamBodyIsReplacedByTheBridgeEnvelope(t *testing.T) {
	resetCooldowns()
	stateDir := t.TempDir()
	// No body, no Retry-After, no Content-Type: the emptiest possible answer.
	first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusInternalServerError)
	})
	s := newBridge(t, stateDir, Account{ID: "d8b", Family: "d8b", BaseURL: first.URL + "/v1", Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "d8b/a:free", Family: "d8b", Model: "a:free", Free: true}})

	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, "/v1/messages",
		strings.NewReader(`{"model":"d8b/a:free","max_tokens":64,"messages":[{"role":"user","content":"hi"}]}`))
	request.Header.Set("Authorization", "Bearer tok")
	s.Handler().ServeHTTP(recorder, request)
	if recorder.Code != http.StatusBadGateway {
		t.Fatalf("status = %d, want 502 (the Anthropic folding of a 500)", recorder.Code)
	}
	body := recorder.Body.String()
	if strings.TrimSpace(body) == "" {
		t.Fatal("an empty upstream body was relayed as an empty response")
	}
	var parsed struct {
		Type  string `json:"type"`
		Error struct {
			Message string `json:"message"`
		} `json:"error"`
	}
	if err := json.Unmarshal(recorder.Body.Bytes(), &parsed); err != nil {
		t.Fatalf("the relayed body is not parseable: %v (%s)", err, body)
	}
	if !strings.Contains(parsed.Error.Message, "omega bridge") {
		t.Errorf("the message does not identify the bridge: %q", parsed.Error.Message)
	}
	if !strings.Contains(parsed.Error.Message, "500") {
		t.Errorf("the message does not carry the upstream status: %q", parsed.Error.Message)
	}
	if !strings.Contains(parsed.Error.Message, "empty body") {
		t.Errorf("the message does not say the body was empty: %q", parsed.Error.Message)
	}
}

// A suggestion only helps when it is the model the caller probably meant. A
// candidate qualifies by sitting in the same family as the ask (the prefix
// before the first "/") or by sharing enough of the asked id's own tokens that
// the model name is recognisably the same; a candidate from another family that
// merely shares a word ("gemini") sends the caller to the wrong account, and an
// ask with neither is answered with no suggestion at all.
func TestSuggestionsStayInTheAskedFamilyOrShareTheModelName(t *testing.T) {
	served := []string{
		"coarena/gemini-3-8-flash",
		"coarena/gpt-6-luna",
		"nvidia/gemini-4-argon",
	}

	// The family is right and one model is close: it leads, and the model from
	// the other family that merely shares the word "gemini" is not offered.
	got := closestModels(served, "coarena/gemini-9-nova", 3)
	if len(got) == 0 || got[0] != "coarena/gemini-3-8-flash" {
		t.Fatalf("closest = %v, want coarena/gemini-3-8-flash first", got)
	}
	if containsString(got, "nvidia/gemini-4-argon") {
		t.Errorf("a different family was suggested for a same-family typo: %v", got)
	}

	// The family prefix was mistyped but the model name is the served one: two
	// shared tokens qualify it even across families.
	got = closestModels(served, "coarena/gemini-4-argon", 3)
	if !containsString(got, "nvidia/gemini-4-argon") {
		t.Errorf("the same model name in another family was not suggested: %v", got)
	}

	// Neither the family nor the model name is shared: nothing qualifies.
	got = closestModels([]string{"coarena/gemini-3-8-flash", "nvidia/stepfun-ai/step-5-preview"},
		"tokenharbor/llama-9-mega", 3)
	if len(got) != 0 {
		t.Errorf("an unrelated ask produced suggestions: %v", got)
	}
}

// The unknown-model message is capped: a bridge serving a hundred models must
// not answer one typo with a hundred ids, and what it does disclose is the part
// of the catalog closest to the ask.
func TestUnknownModelMessageCapsWhatItDiscloses(t *testing.T) {
	served := make([]string, 0, 40)
	for i := 0; i < 40; i++ {
		served = append(served, fmt.Sprintf("family%02d/model", i))
	}
	message := unknownModelMessage(served, "family00/typo")
	if !strings.Contains(message, "unknown model family00/typo") {
		t.Fatalf("the message does not name the asked-for model: %s", message)
	}
	segment := message
	if idx := strings.Index(segment, "; did you mean"); idx >= 0 {
		segment = segment[:idx]
	}
	listed := 0
	for _, part := range strings.Split(segment, ",") {
		if strings.Contains(part, "/") {
			listed++
		}
	}
	if listed > unknownModelListed {
		t.Fatalf("%d ids disclosed, want at most %d: %s", listed, unknownModelListed, message)
	}
	if !strings.Contains(message, "(+35 more)") {
		t.Errorf("the undisclosed remainder is not counted: %s", message)
	}
	if !strings.Contains(segment, "family00/model") {
		t.Errorf("the sample does not lead with what is closest to the ask: %s", segment)
	}
}

// The Anthropic SSE surface must allocate one index per block from a single
// counter: the text block used to be pinned to 0 while tool blocks also
// counted from 0, so text arriving after a tool call opened a second index 0
// while another block was open. The stop events must also arrive in the order
// the blocks were opened (the map iteration order is random), and stop_reason
// must be Anthropic's word for the upstream's reason, not always end_turn.
// The marshalled event's keys are sorted, so "index" precedes "type".
const (
	content_block_stop_index_0 = "\"index\":0,\"type\":\"content_block_stop\""
	content_block_stop_index_1 = "\"index\":1,\"type\":\"content_block_stop\""
)

func TestAnthropicSSEBlockIndexesAreUnique(t *testing.T) {
	sse := "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"f\",\"arguments\":\"{}\"}}]}}]}\n\n" +
		"data: {\"choices\":[{\"delta\":{\"content\":\"then text\"}}]}\n\n" +
		"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n" +
		"data: [DONE]\n\n"
	recorder := httptest.NewRecorder()
	s := newBridge(t, t.TempDir())
	s.streamAnthropic(recorder, strings.NewReader(sse), "m", "msg_1")

	body := recorder.Body.String()
	starts := map[float64]int{}
	opens, closes := 0, 0
	for _, line := range strings.Split(body, "\n") {
		if !strings.HasPrefix(line, "data: ") {
			continue
		}
		var event map[string]any
		if json.Unmarshal([]byte(strings.TrimPrefix(line, "data: ")), &event) != nil {
			continue
		}
		switch event["type"] {
		case "content_block_start":
			index, _ := event["index"].(float64)
			starts[index]++
			opens++
		case "content_block_stop":
			closes++
		case "message_delta":
			delta, _ := event["delta"].(map[string]any)
			if delta["stop_reason"] != "tool_use" {
				t.Errorf("stop_reason = %v, want tool_use for finish_reason tool_calls", delta["stop_reason"])
			}
		}
	}
	for index, count := range starts {
		if count != 1 {
			t.Errorf("block index %v was started %d times, want exactly 1", index, count)
		}
	}
	if opens != 2 || closes != 2 {
		t.Errorf("opened %d blocks, closed %d, want 2 and 2", opens, closes)
	}
	// The stop events must follow open order. A map's JSON keys are sorted,
	// so "index" precedes "type" in the marshalled event.
	stopAt := strings.Index(body, content_block_stop_index_0)
	secondAt := strings.Index(body, content_block_stop_index_1)
	if stopAt < 0 || secondAt < 0 || stopAt > secondAt {
		t.Errorf("stop events arrived out of block order (first=%d second=%d):\n%s", stopAt, secondAt, body)
	}
}

// The upstream body must reach the provider as the client sent it, except
// for the model field. A map round-trip reordered keys, dropped unknown
// fields, and turned large integers into float64s; the in-place edit leaves
// every other byte alone.
func TestRewriteModelLeavesTheRestOfTheBodyAlone(t *testing.T) {
	body := []byte(`{"model":"bare-id","messages":[{"role":"user","content":"hi"}],"temperature":0,"max_tokens":9007199254740993,"metadata":{"trace":"abc"},"stream":false}`)
	got := rewriteModel(body, "nvidia/nemotron-3.5-bolt-e4b")
	want := `{"model":"nvidia/nemotron-3.5-bolt-e4b","messages":[{"role":"user","content":"hi"}],"temperature":0,"max_tokens":9007199254740993,"metadata":{"trace":"abc"},"stream":false}`
	if string(got) != want {
		t.Errorf("rewriteModel changed the body:\n got %s\nwant %s", got, want)
	}
	// An already-correct model leaves the body byte-identical.
	if again := rewriteModel(got, "nvidia/nemotron-3.5-bolt-e4b"); string(again) != string(got) {
		t.Errorf("a correct model was rewritten:\n got %s", again)
	}
}
