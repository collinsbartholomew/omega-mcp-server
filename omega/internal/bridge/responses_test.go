package bridge

// Responses API tests: request translation, response shape, streaming
// vocabulary, rotation through the shared chat path, auth and body limits.

import (
	"bufio"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"
)

// postResponses sends one Responses request through the bridge handler.
func postResponses(s *Server, path, body string, authorize bool) *httptest.ResponseRecorder {
	recorder := httptest.NewRecorder()
	request := httptest.NewRequest(http.MethodPost, path, strings.NewReader(body))
	if authorize {
		request.Header.Set("Authorization", "Bearer tok")
	}
	request.Header.Set("Content-Type", "application/json")
	s.Handler().ServeHTTP(recorder, request)
	return recorder
}

// TestResponsesTranslatesRequestToChat proves the Responses body reaches the
// upstream as a chat-completions body: instructions become a system message,
// flat tools become chat tools and max_output_tokens becomes max_tokens.
func TestResponsesTranslatesRequestToChat(t *testing.T) {
	resetCooldowns()
	var captured []byte
	var upstreamAuth string
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		captured, _ = io.ReadAll(r.Body)
		upstreamAuth = r.Header.Get("Authorization")
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":1,"total_tokens":4}}`)
	})
	s := newBridge(t, t.TempDir(), Account{ID: "thresp", Family: "thresp", BaseURL: server.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "thresp/deepseek-v4.1-flash:free", Family: "thresp", Model: "deepseek-v4.1-flash:free", Free: true}})

	body := `{
		"model":"thresp/deepseek-v4.1-flash:free",
		"instructions":"be brief",
		"input":[{"type":"message","role":"user","content":[
			{"type":"input_text","text":"hi"},
			{"type":"input_image","image_url":"data:image/png;base64,AA"}]}],
		"tools":[
			{"type":"function","name":"shell","description":"run a command","parameters":{"type":"object","properties":{"cmd":{"type":"string"}}}},
			{"type":"web_search"}],
		"tool_choice":{"type":"function","name":"shell"},
		"max_output_tokens":64,
		"temperature":0.2,
		"top_p":0.9,
		"store":false,
		"metadata":{"trace":"abc"},
		"previous_response_id":"resp_old",
		"reasoning":{"effort":"low"},
		"verbosity":"low",
		"unknown_field":{"x":1}
	}`
	recorder := postResponses(s, "/v1/responses", body, true)
	if recorder.Code != http.StatusOK {
		t.Fatalf("status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	if upstreamAuth != "Bearer k" {
		t.Fatalf("upstream auth = %q (client credentials must not leak)", upstreamAuth)
	}
	var chat map[string]any
	if err := json.Unmarshal(captured, &chat); err != nil {
		t.Fatalf("upstream body: %v (%s)", err, captured)
	}
	if chat["model"] != "deepseek-v4.1-flash:free" {
		t.Fatalf("upstream model = %v, want the bare catalog id", chat["model"])
	}
	if chat["max_tokens"] != float64(64) {
		t.Fatalf("max_tokens = %v, want 64 from max_output_tokens", chat["max_tokens"])
	}
	if chat["temperature"] != 0.2 || chat["top_p"] != 0.9 {
		t.Fatalf("sampling knobs not mapped: temp=%v top_p=%v", chat["temperature"], chat["top_p"])
	}
	if chat["store"] != false {
		t.Fatalf("store = %v, want false forwarded", chat["store"])
	}
	metadata, _ := chat["metadata"].(map[string]any)
	if metadata["trace"] != "abc" {
		t.Fatalf("metadata = %v", chat["metadata"])
	}
	messages, _ := chat["messages"].([]any)
	if len(messages) != 2 {
		t.Fatalf("messages = %v", chat["messages"])
	}
	system, _ := messages[0].(map[string]any)
	if system["role"] != "system" || system["content"] != "be brief" {
		t.Fatalf("instructions did not become a system message: %v", system)
	}
	user, _ := messages[1].(map[string]any)
	if user["role"] != "user" {
		t.Fatalf("user message = %v", user)
	}
	parts, _ := user["content"].([]any)
	if len(parts) != 2 {
		t.Fatalf("user content = %v", user["content"])
	}
	textPart, _ := parts[0].(map[string]any)
	if textPart["type"] != "text" || textPart["text"] != "hi" {
		t.Fatalf("input_text part = %v", textPart)
	}
	imagePart, _ := parts[1].(map[string]any)
	imageURL, _ := imagePart["image_url"].(map[string]any)
	if imagePart["type"] != "image_url" || imageURL["url"] != "data:image/png;base64,AA" {
		t.Fatalf("input_image part = %v", imagePart)
	}
	tools, _ := chat["tools"].([]any)
	if len(tools) != 1 {
		t.Fatalf("tools = %v (only function tools have a chat equivalent)", chat["tools"])
	}
	tool, _ := tools[0].(map[string]any)
	function, _ := tool["function"].(map[string]any)
	if tool["type"] != "function" || function["name"] != "shell" || function["description"] != "run a command" {
		t.Fatalf("tool schema not converted: %v", tool)
	}
	parameters, _ := function["parameters"].(map[string]any)
	if parameters["type"] != "object" {
		t.Fatalf("tool parameters = %v", function["parameters"])
	}
	choice, _ := chat["tool_choice"].(map[string]any)
	choiceFunction, _ := choice["function"].(map[string]any)
	if choice["type"] != "function" || choiceFunction["name"] != "shell" {
		t.Fatalf("tool_choice = %v", chat["tool_choice"])
	}
}

// TestResponsesInputShapes covers the string input form and the history items
// Codex replays (developer messages, function calls and their outputs).
func TestResponsesInputShapes(t *testing.T) {
	stringInput, _ := json.Marshal("hello")
	body, err := responsesToChat(responsesRequest{Model: "m", Input: stringInput})
	if err != nil {
		t.Fatal(err)
	}
	var chat struct {
		Messages []struct {
			Role    string `json:"role"`
			Content any    `json:"content"`
		} `json:"messages"`
	}
	if err := json.Unmarshal(body, &chat); err != nil {
		t.Fatal(err)
	}
	if len(chat.Messages) != 1 || chat.Messages[0].Role != "user" || chat.Messages[0].Content != "hello" {
		t.Fatalf("string input = %+v", chat.Messages)
	}

	history, _ := json.Marshal([]map[string]any{
		{"type": "message", "role": "developer", "content": "rules"},
		{"type": "function_call", "call_id": "call_1", "name": "shell", "arguments": `{"cmd":"ls"}`},
		{"type": "function_call_output", "call_id": "call_1", "output": "ok"},
		{"type": "reasoning", "summary": []any{}},
	})
	body, err = responsesToChat(responsesRequest{Model: "m", Input: history})
	if err != nil {
		t.Fatal(err)
	}
	var translated struct {
		Messages []struct {
			Role      string `json:"role"`
			Content   string `json:"content"`
			ToolCalls []struct {
				ID       string `json:"id"`
				Function struct {
					Name      string `json:"name"`
					Arguments string `json:"arguments"`
				} `json:"function"`
			} `json:"tool_calls"`
			ToolCallID string `json:"tool_call_id"`
		} `json:"messages"`
	}
	if err := json.Unmarshal(body, &translated); err != nil {
		t.Fatal(err)
	}
	if len(translated.Messages) != 3 {
		t.Fatalf("history messages = %+v", translated.Messages)
	}
	if translated.Messages[0].Role != "system" || translated.Messages[0].Content != "rules" {
		t.Fatalf("developer role not mapped to system: %+v", translated.Messages[0])
	}
	call := translated.Messages[1]
	if call.Role != "assistant" || len(call.ToolCalls) != 1 || call.ToolCalls[0].ID != "call_1" {
		t.Fatalf("function_call not translated: %+v", call)
	}
	if call.ToolCalls[0].Function.Name != "shell" || call.ToolCalls[0].Function.Arguments != `{"cmd":"ls"}` {
		t.Fatalf("function_call function = %+v", call.ToolCalls[0].Function)
	}
	if translated.Messages[2].Role != "tool" || translated.Messages[2].ToolCallID != "call_1" || translated.Messages[2].Content != "ok" {
		t.Fatalf("function_call_output not translated: %+v", translated.Messages[2])
	}
}

// TestResponsesNonStreamShape checks the exact response envelope Codex reads.
func TestResponsesNonStreamShape(t *testing.T) {
	resetCooldowns()
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"hello world"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":2,"total_tokens":12}}`)
	})
	s := newBridge(t, t.TempDir(), Account{ID: "threspshape", Family: "threspshape", BaseURL: server.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "threspshape/deepseek-v4.1-flash:free", Family: "threspshape", Model: "deepseek-v4.1-flash:free", Free: true}})

	recorder := postResponses(s, "/v1/responses", `{"model":"threspshape/deepseek-v4.1-flash:free","input":"hi"}`, true)
	if recorder.Code != http.StatusOK {
		t.Fatalf("status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	var response map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &response); err != nil {
		t.Fatal(err)
	}
	id, _ := response["id"].(string)
	if !strings.HasPrefix(id, "resp_") {
		t.Fatalf("id = %v, want resp_ prefix", response["id"])
	}
	if response["object"] != "response" || response["status"] != "completed" {
		t.Fatalf("envelope = %v", response)
	}
	if response["model"] != "threspshape/deepseek-v4.1-flash:free" {
		t.Fatalf("model = %v, want the requested family-qualified id", response["model"])
	}
	if created, _ := response["created_at"].(float64); created <= 0 {
		t.Fatalf("created_at = %v", response["created_at"])
	}
	if value, ok := response["incomplete_details"]; !ok || value != nil {
		t.Fatalf("incomplete_details = %v (present=%v), want null", value, ok)
	}
	if value, ok := response["error"]; !ok || value != nil {
		t.Fatalf("error = %v (present=%v), want null", value, ok)
	}
	output, _ := response["output"].([]any)
	if len(output) != 1 {
		t.Fatalf("output = %v", response["output"])
	}
	item, _ := output[0].(map[string]any)
	if item["type"] != "message" || item["role"] != "assistant" || item["status"] != "completed" {
		t.Fatalf("message item = %v", item)
	}
	if itemID, _ := item["id"].(string); !strings.HasPrefix(itemID, "msg_") {
		t.Fatalf("message id = %v", item["id"])
	}
	content, _ := item["content"].([]any)
	if len(content) != 1 {
		t.Fatalf("content = %v", item["content"])
	}
	part, _ := content[0].(map[string]any)
	if part["type"] != "output_text" || part["text"] != "hello world" {
		t.Fatalf("output_text part = %v", part)
	}
	if annotations, ok := part["annotations"].([]any); !ok || len(annotations) != 0 {
		t.Fatalf("annotations = %v", part["annotations"])
	}
	if response["output_text"] != "hello world" {
		t.Fatalf("output_text = %v", response["output_text"])
	}
	usage, _ := response["usage"].(map[string]any)
	if usage["input_tokens"] != float64(10) || usage["output_tokens"] != float64(2) || usage["total_tokens"] != float64(12) {
		t.Fatalf("usage = %v", usage)
	}
}

// TestResponsesNonStreamFunctionCall checks tool calls become function_call
// output items with the Responses fields.
func TestResponsesNonStreamFunctionCall(t *testing.T) {
	resetCooldowns()
	completion, _ := json.Marshal(map[string]any{
		"choices": []any{map[string]any{
			"message": map[string]any{
				"content": nil,
				"tool_calls": []any{map[string]any{
					"id": "call_9", "type": "function",
					"function": map[string]any{"name": "shell", "arguments": `{"cmd":"pwd"}`},
				}},
			},
			"finish_reason": "tool_calls",
		}},
	})
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = w.Write(completion)
	})
	s := newBridge(t, t.TempDir(), Account{ID: "threspcall", Family: "threspcall", BaseURL: server.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "threspcall/a:free", Family: "threspcall", Model: "a:free", Free: true}})

	recorder := postResponses(s, "/v1/responses", `{"model":"threspcall/a:free","input":"run pwd"}`, true)
	if recorder.Code != http.StatusOK {
		t.Fatalf("status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	var response map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &response); err != nil {
		t.Fatal(err)
	}
	if response["output_text"] != "" {
		t.Fatalf("output_text = %v", response["output_text"])
	}
	output, _ := response["output"].([]any)
	if len(output) != 1 {
		t.Fatalf("tool-call output = %v", response["output"])
	}
	item, _ := output[0].(map[string]any)
	if item["type"] != "function_call" || item["call_id"] != "call_9" || item["name"] != "shell" || item["arguments"] != `{"cmd":"pwd"}` {
		t.Fatalf("function_call item = %v", item)
	}
	if id, _ := item["id"].(string); !strings.HasPrefix(id, "fc_") {
		t.Fatalf("function_call id = %v", item["id"])
	}
}

// sseEvents parses a Responses SSE body into ordered event names and payloads.
func sseEvents(t *testing.T, raw string) (events []string, payloads []map[string]any, done bool) {
	t.Helper()
	scanner := bufio.NewScanner(strings.NewReader(raw))
	scanner.Buffer(make([]byte, 0, 64<<10), 1<<20)
	for scanner.Scan() {
		line := scanner.Text()
		if line == "data: [DONE]" {
			done = true
			continue
		}
		if strings.HasPrefix(line, "event: ") {
			events = append(events, strings.TrimPrefix(line, "event: "))
		}
		if strings.HasPrefix(line, "data: ") {
			var payload map[string]any
			if err := json.Unmarshal([]byte(strings.TrimPrefix(line, "data: ")), &payload); err != nil {
				t.Fatalf("invalid SSE data %q: %v", line, err)
			}
			payloads = append(payloads, payload)
		}
	}
	if err := scanner.Err(); err != nil {
		t.Fatal(err)
	}
	return events, payloads, done
}

// TestResponsesStreamSequence proves the stream speaks the Responses SSE
// vocabulary and ends with response.completed and the [DONE] sentinel.
func TestResponsesStreamSequence(t *testing.T) {
	resetCooldowns()
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/event-stream")
		w.WriteHeader(http.StatusOK)
		chunks := []string{
			`{"choices":[{"delta":{"content":"Hel"}}]}`,
			`{"choices":[{"delta":{"content":"lo"}}]}`,
			`{"choices":[{"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":2,"completion_tokens":1,"total_tokens":3}}`,
		}
		for _, chunk := range chunks {
			_, _ = io.WriteString(w, "data: "+chunk+"\n\n")
		}
		_, _ = io.WriteString(w, "data: [DONE]\n\n")
	})
	s := newBridge(t, t.TempDir(), Account{ID: "threspstream", Family: "threspstream", BaseURL: server.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "threspstream/a:free", Family: "threspstream", Model: "a:free", Free: true}})
	bridgeServer := httptest.NewServer(s.Handler())
	t.Cleanup(bridgeServer.Close)

	request, _ := http.NewRequest(http.MethodPost, bridgeServer.URL+"/v1/responses",
		strings.NewReader(`{"model":"threspstream/a:free","input":"hi","stream":true}`))
	request.Header.Set("Authorization", "Bearer tok")
	response, err := http.DefaultClient.Do(request)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = response.Body.Close() }()
	if response.StatusCode != http.StatusOK {
		body, _ := io.ReadAll(response.Body)
		t.Fatalf("status=%d body=%s", response.StatusCode, body)
	}
	if got := response.Header.Get("X-Accel-Buffering"); got != "no" {
		t.Fatalf("X-Accel-Buffering = %q", got)
	}
	raw, _ := io.ReadAll(response.Body)
	events, payloads, done := sseEvents(t, string(raw))
	want := []string{
		"response.created", "response.in_progress", "response.output_item.added",
		"response.content_part.added", "response.output_text.delta", "response.output_text.delta",
		"response.content_part.done", "response.output_text.done",
		"response.output_item.done", "response.completed",
	}
	if len(events) != len(want) {
		t.Fatalf("events = %v, want %v (body=%s)", events, want, raw)
	}
	for i := range want {
		if events[i] != want[i] {
			t.Fatalf("event %d = %q, want %q (events=%v)", i, events[i], want[i], events)
		}
		if payloads[i]["type"] != want[i] {
			t.Fatalf("payload %d type = %v, want %q", i, payloads[i]["type"], want[i])
		}
	}
	if !done {
		t.Fatal("stream did not end with data: [DONE]")
	}
	if delta, _ := payloads[4]["delta"].(string); delta != "Hel" {
		t.Fatalf("first delta = %v", payloads[4]["delta"])
	}
	if delta, _ := payloads[5]["delta"].(string); delta != "lo" {
		t.Fatalf("second delta = %v", payloads[5]["delta"])
	}
	if got, _ := payloads[7]["text"].(string); got != "Hello" {
		t.Fatalf("output_text.done text = %v", payloads[7]["text"])
	}
	// indices: 0 created, 1 in_progress, 2 output_item.added, 3 content_part.added,
	// 4/5 output_text.delta, 6 content_part.done, 7 output_text.done,
	// 8 output_item.done, 9 completed.
	completed, _ := payloads[9]["response"].(map[string]any)
	if completed["status"] != "completed" || completed["output_text"] != "Hello" {
		t.Fatalf("response.completed = %v", completed)
	}
	usage, _ := completed["usage"].(map[string]any)
	if usage["output_tokens"] != float64(1) || usage["total_tokens"] != float64(3) {
		t.Fatalf("stream usage = %v", usage)
	}
	output, _ := completed["output"].([]any)
	if len(output) != 1 {
		t.Fatalf("completed output = %v", completed["output"])
	}
}

// TestResponsesRotatesOnPaymentRequiredAndServerError proves the Responses
// surface shares handleChat's rotation and cooldown behaviour.
func TestResponsesRotatesOnPaymentRequiredAndServerError(t *testing.T) {
	for i, status := range []int{http.StatusPaymentRequired, http.StatusInternalServerError} {
		resetCooldowns()
		var firstHits atomic.Int64
		first := upstream(t, func(w http.ResponseWriter, r *http.Request) {
			firstHits.Add(1)
			w.WriteHeader(status)
			_, _ = io.WriteString(w, `{"error":{"message":"nope"}}`)
		})
		second := upstream(t, func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Content-Type", "application/json")
			_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"rotated"},"finish_reason":"stop"}]}`)
		})
		family := fmt.Sprintf("thresprot%d", i)
		firstID, secondID := family+"a", family+"b"
		s := newBridge(t, t.TempDir(),
			Account{ID: firstID, Family: family, BaseURL: first.URL, Key: "k1"},
			Account{ID: secondID, Family: family, BaseURL: second.URL, Key: "k2"})
		modelID := family + "/a:free"
		s.SetCatalog([]CatalogEntry{{ID: modelID, Family: family, Model: "a:free", Free: true}})

		recorder := postResponses(s, "/v1/responses", `{"model":"`+modelID+`","input":"hi"}`, true)
		if recorder.Code != http.StatusOK {
			t.Fatalf("status %d: bridge status=%d body=%s", status, recorder.Code, recorder.Body.String())
		}
		var response map[string]any
		if err := json.Unmarshal(recorder.Body.Bytes(), &response); err != nil {
			t.Fatal(err)
		}
		if !strings.HasPrefix(fmt.Sprint(response["id"]), "resp_") || response["output_text"] != "rotated" {
			t.Fatalf("status %d: response = %v", status, response)
		}
		if firstHits.Load() != 1 {
			t.Fatalf("status %d: failing account used %d times, want 1", status, firstHits.Load())
		}
		if eligible := s.eligible(family, "a:free", true); len(eligible) != 1 || eligible[0].account.ID != secondID {
			t.Fatalf("status %d: failed account not cooling down: %+v", status, eligible)
		}
	}
}

// TestResponsesLimitErrorEnvelope checks the Responses envelope and Retry-After
// on an exhausted rotation.
func TestResponsesLimitErrorEnvelope(t *testing.T) {
	resetCooldowns()
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Retry-After", "7")
		w.WriteHeader(http.StatusTooManyRequests)
		_, _ = io.WriteString(w, `{"error":{"message":"slow down"}}`)
	})
	s := newBridge(t, t.TempDir(), Account{ID: "thresp429", Family: "thresp429", BaseURL: server.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "thresp429/a:free", Family: "thresp429", Model: "a:free", Free: true}})

	recorder := postResponses(s, "/v1/responses", `{"model":"thresp429/a:free","input":"hi"}`, true)
	if recorder.Code != http.StatusTooManyRequests {
		t.Fatalf("status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	if got := recorder.Header().Get("Retry-After"); got != "7" {
		t.Fatalf("Retry-After = %q, want 7", got)
	}
	var envelope map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &envelope); err != nil {
		t.Fatal(err)
	}
	errObject, _ := envelope["error"].(map[string]any)
	if errObject["type"] != "rate_limit_error" || errObject["code"] != "rate_limit_exceeded" {
		t.Fatalf("error envelope = %v", envelope)
	}
	if _, ok := errObject["param"]; !ok {
		t.Fatalf("error envelope missing param: %v", envelope)
	}
}

// TestResponsesUpstreamClientErrorEnvelope checks a provider 400 keeps its
// status but is rendered in the Responses error envelope.
func TestResponsesUpstreamClientErrorEnvelope(t *testing.T) {
	resetCooldowns()
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusBadRequest)
		_, _ = io.WriteString(w, `{"error":{"message":"bad request from provider"}}`)
	})
	s := newBridge(t, t.TempDir(), Account{ID: "thresp400", Family: "thresp400", BaseURL: server.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "thresp400/a:free", Family: "thresp400", Model: "a:free", Free: true}})

	recorder := postResponses(s, "/v1/responses", `{"model":"thresp400/a:free","input":"hi"}`, true)
	if recorder.Code != http.StatusBadRequest {
		t.Fatalf("status=%d body=%s", recorder.Code, recorder.Body.String())
	}
	var envelope map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &envelope); err != nil {
		t.Fatal(err)
	}
	errObject, _ := envelope["error"].(map[string]any)
	if errObject["message"] != "bad request from provider" || errObject["type"] != "invalid_request_error" {
		t.Fatalf("error envelope = %v", envelope)
	}
}

// TestResponsesRejectsMissingToken covers both mounted paths and the error
// envelope.
func TestResponsesRejectsMissingToken(t *testing.T) {
	s := newBridge(t, t.TempDir())
	for _, path := range []string{"/v1/responses", "/responses"} {
		recorder := postResponses(s, path, `{"model":"m","input":"hi"}`, false)
		if recorder.Code != http.StatusUnauthorized {
			t.Fatalf("%s status = %d, want 401", path, recorder.Code)
		}
		var envelope map[string]any
		if err := json.Unmarshal(recorder.Body.Bytes(), &envelope); err != nil {
			t.Fatal(err)
		}
		errObject, _ := envelope["error"].(map[string]any)
		if errObject["type"] != "invalid_request_error" || errObject["code"] != "invalid_api_key" {
			t.Fatalf("%s error envelope = %v", path, envelope)
		}
	}
}

// TestResponsesBodyTooLargeReturns413 proves the shared 32 MiB cap applies to
// the Responses surface and that no oversized body reaches the upstream.
func TestResponsesBodyTooLargeReturns413(t *testing.T) {
	var hit atomic.Bool
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		hit.Store(true)
	})
	s := newBridge(t, t.TempDir(), Account{ID: "thresp413", Family: "thresp413", BaseURL: server.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "thresp413/a:free", Family: "thresp413", Model: "a:free", Free: true}})

	oversized := `{"model":"thresp413/a:free","input":"` + strings.Repeat("x", int(maxRequestBodyBytes)) + `"}`
	recorder := postResponses(s, "/v1/responses", oversized, true)
	if recorder.Code != http.StatusRequestEntityTooLarge {
		t.Fatalf("status = %d, want 413", recorder.Code)
	}
	if hit.Load() {
		t.Fatal("oversized body reached the upstream")
	}
	var envelope map[string]any
	if err := json.Unmarshal(recorder.Body.Bytes(), &envelope); err != nil {
		t.Fatal(err)
	}
	errObject, _ := envelope["error"].(map[string]any)
	if errObject["code"] != "request_too_large" {
		t.Fatalf("error envelope = %v", envelope)
	}
}

// TestResponsesRootRoute covers the unprefixed /responses mount.
func TestResponsesRootRoute(t *testing.T) {
	resetCooldowns()
	server := upstream(t, func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, `{"choices":[{"message":{"content":"root"},"finish_reason":"stop"}]}`)
	})
	s := newBridge(t, t.TempDir(), Account{ID: "thresproot", Family: "thresproot", BaseURL: server.URL, Key: "k"})
	s.SetCatalog([]CatalogEntry{{ID: "thresproot/a:free", Family: "thresproot", Model: "a:free", Free: true}})

	recorder := postResponses(s, "/responses", `{"model":"thresproot/a:free","input":"hi"}`, true)
	if recorder.Code != http.StatusOK || !strings.Contains(recorder.Body.String(), `"output_text":"root"`) {
		t.Fatalf("root route = %d %s", recorder.Code, recorder.Body.String())
	}
}

// A stream that stops without a [DONE] sentinel (or with finish_reason
// "length") must be reported incomplete, with the partial output attached and
// incomplete_details.reason set, instead of a success the client will commit.
func TestResponsesStreamTruncationIsIncomplete(t *testing.T) {
	upstream := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/event-stream")
		w.WriteHeader(http.StatusOK)
		flusher := w.(http.Flusher)
		for _, chunk := range []string{
			`{"choices":[{"delta":{"content":"partial"}}]}`,
			`{"choices":[{"delta":{},"finish_reason":"length"}]}`,
		} {
			_, _ = io.WriteString(w, "data: "+chunk+"\n\n")
			flusher.Flush()
		}
		// Intentionally no data: [DONE]: the stream is cut.
	}))
	defer upstream.Close()

	srv := newBridge(t, t.TempDir(), Account{ID: "trunc", Family: "trunc", BaseURL: upstream.URL + "/v1", Key: "k"})
	srv.SetCatalog([]CatalogEntry{{ID: "trunc/a:free", Family: "trunc", Model: "a:free", Free: true}})
	bridgeServer := httptest.NewServer(srv.Handler())
	t.Cleanup(bridgeServer.Close)
	req, _ := http.NewRequest(http.MethodPost, bridgeServer.URL+"/v1/responses",
		strings.NewReader(`{"model":"trunc/a:free","input":"hi","stream":true}`))
	req.Header.Set("Authorization", "Bearer tok")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	raw, _ := io.ReadAll(resp.Body)
	events, payloads, _ := sseEvents(t, string(raw))
	if len(events) == 0 || events[len(events)-1] != "response.completed" {
		t.Fatalf("events = %v", events)
	}
	final := payloads[len(events)-1]["response"].(map[string]any)
	if final["status"] != "incomplete" {
		t.Errorf("status = %v, want incomplete:\n%s", final["status"], raw)
	}
	details, _ := final["incomplete_details"].(map[string]any)
	if details == nil || details["reason"] != "max_output_tokens" {
		t.Errorf("incomplete_details = %v, want max_output_tokens", final["incomplete_details"])
	}
	if !strings.Contains(fmt.Sprintf("%v", final["output"]), "partial") {
		t.Errorf("the partial output must still be attached: %v", final["output"])
	}
}
