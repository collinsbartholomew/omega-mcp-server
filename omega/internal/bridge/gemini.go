package bridge

import (
	"bufio"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"sort"
	"strconv"
	"strings"
	"time"
)

// Gemini-compatible surface so Gemini-only clients (Antigravity CLI) can use the
// managed accounts by pointing GOOGLE_GEMINI_BASE_URL at the bridge. Requests
// are translated to OpenAI chat completions; responses (including SSE streams)
// are translated back to the Gemini wire shape, incrementally.

type geminiPart struct {
	Text             string                  `json:"text,omitempty"`
	InlineData       *geminiInline           `json:"inlineData,omitempty"`
	FunctionCall     *geminiFunctionCall     `json:"functionCall,omitempty"`
	FunctionResponse *geminiFunctionResponse `json:"functionResponse,omitempty"`
}

// geminiFunctionCall is a Gemini function-call part; args are free-form JSON,
// kept raw so the exact arguments survive the round trip.
type geminiFunctionCall struct {
	Name string          `json:"name"`
	Args json.RawMessage `json:"args,omitempty"`
}

// geminiFunctionResponse is a Gemini function-result part.
type geminiFunctionResponse struct {
	Name     string          `json:"name"`
	Response json.RawMessage `json:"response,omitempty"`
}

// geminiFunctionDeclaration is one function under
// tools[].functionDeclarations.
type geminiFunctionDeclaration struct {
	Name        string          `json:"name"`
	Description string          `json:"description,omitempty"`
	Parameters  json.RawMessage `json:"parameters,omitempty"`
}

type geminiToolDeclaration struct {
	FunctionDeclarations []geminiFunctionDeclaration `json:"functionDeclarations,omitempty"`
}

type geminiToolConfig struct {
	FunctionCallingConfig struct {
		Mode string `json:"mode,omitempty"`
	} `json:"functionCallingConfig,omitempty"`
}

type geminiInline struct {
	MIMEType string `json:"mimeType"`
	Data     string `json:"data"`
}

type geminiContent struct {
	Role  string       `json:"role,omitempty"`
	Parts []geminiPart `json:"parts"`
}

type geminiGenerationConfig struct {
	MaxOutputTokens *int     `json:"maxOutputTokens,omitempty"`
	Temperature     *float64 `json:"temperature,omitempty"`
	TopP            *float64 `json:"topP,omitempty"`
	StopSequences   []string `json:"stopSequences,omitempty"`
}

type geminiRequest struct {
	Contents          []geminiContent         `json:"contents"`
	SystemInstruction *geminiContent          `json:"systemInstruction,omitempty"`
	GenerationConfig  *geminiGenerationConfig `json:"generationConfig,omitempty"`
	Tools             []geminiToolDeclaration `json:"tools,omitempty"`
	ToolConfig        *geminiToolConfig       `json:"toolConfig,omitempty"`
}

// retryAfterForError maps a LimitExhausted to a Retry-After header value.
func retryAfterForError(err error) time.Duration {
	if le, ok := err.(*LimitExhausted); ok {
		return le.RetryAfter
	}
	return 0
}

// handleGeminiModels serves GET /v1beta/models.
func (s *Server) handleGeminiModels(w http.ResponseWriter, r *http.Request) {
	s.mu.RLock()
	entries := append([]CatalogEntry(nil), s.catalog...)
	s.mu.RUnlock()
	models := make([]map[string]any, 0, len(entries))
	for _, entry := range entries {
		models = append(models, map[string]any{
			"name":                       "models/" + entry.ID,
			"displayName":                displayName(entry),
			"inputTokenLimit":            entry.Context,
			"outputTokenLimit":           8192,
			"supportedGenerationMethods": []string{"generateContent", "streamGenerateContent"},
		})
	}
	writeJSON(w, http.StatusOK, map[string]any{"models": models})
}

func displayName(entry CatalogEntry) string {
	if entry.Label != "" {
		return entry.Label
	}
	return entry.Model
}

// handleGeminiModel serves GET metadata and the two generateContent methods.
func (s *Server) handleGeminiModel(w http.ResponseWriter, r *http.Request) {
	path := strings.TrimPrefix(r.URL.Path, "/v1beta/models/")
	altSSE := r.URL.Query().Get("alt") == "sse"

	method := "generateContent"
	if idx := strings.LastIndex(path, ":"); idx >= 0 {
		method = path[idx+1:]
		path = path[:idx]
	}
	if method != "generateContent" && method != "streamGenerateContent" && !altSSE {
		writeGeminiError(w, http.StatusNotFound, "unsupported method "+method, "NOT_FOUND")
		return
	}
	if altSSE {
		method = "streamGenerateContent"
	}
	entry, bare, ok := s.resolve(path)
	if !ok {
		writeGeminiError(w, http.StatusNotFound, "unknown model "+path, "NOT_FOUND")
		return
	}
	if r.Method == http.MethodGet {
		writeJSON(w, http.StatusOK, map[string]any{
			"name": "models/" + entry.ID, "displayName": displayName(entry),
			"inputTokenLimit": entry.Context, "outputTokenLimit": 8192,
			"supportedGenerationMethods": []string{"generateContent", "streamGenerateContent"},
		})
		return
	}
	if r.Method != http.MethodPost {
		writeGeminiError(w, http.StatusMethodNotAllowed, "method not allowed", "FAILED_PRECONDITION")
		return
	}

	body, err := readLimitedBody(r.Body, maxRequestBodyBytes)
	if err != nil {
		if errors.Is(err, errBodyTooLarge) {
			writeGeminiError(w, http.StatusRequestEntityTooLarge, "request too large", "RESOURCE_EXHAUSTED")
			return
		}
		writeGeminiError(w, http.StatusBadRequest, "invalid Gemini request: "+err.Error(), "INVALID_ARGUMENT")
		return
	}
	var request geminiRequest
	if err := json.Unmarshal(body, &request); err != nil {
		writeGeminiError(w, http.StatusBadRequest, "invalid Gemini request: "+err.Error(), "INVALID_ARGUMENT")
		return
	}
	stream := method == "streamGenerateContent"
	upstream, err := geminiToOpenAI(bare, request, stream)
	if err != nil {
		writeGeminiError(w, http.StatusBadRequest, err.Error(), "INVALID_ARGUMENT")
		return
	}
	ctx, cancel := upstreamContext(r.Context(), stream)
	defer cancel()
	resp, accountID, ferr := s.forward(ctx, entry.Family, bare, entry.Free, "/chat/completions", upstream, r.Header)
	if ferr != nil {
		if le, isLimited := ferr.(*LimitExhausted); isLimited {
			if seconds := retryAfterSeconds(le.RetryAfter); seconds > 0 {
				w.Header().Set("Retry-After", strconv.Itoa(seconds))
			}
			writeGeminiError(w, http.StatusTooManyRequests, le.Error(), "RESOURCE_EXHAUSTED")
			return
		}
		writeGeminiError(w, http.StatusServiceUnavailable, ferr.Error(), "INTERNAL")
		return
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		s.noteFailure(accountID, resp.StatusCode, retryAfterHeader(resp))
		code, message := upstreamErrorCode(resp)
		// The provider's own status and its Retry-After reach the client: an
		// overload it can wait out must not read as a dead endpoint.
		if seconds := retryAfterSeconds(retryAfterFrom(resp)); seconds > 0 {
			w.Header().Set("Retry-After", strconv.Itoa(seconds))
		}
		writeGeminiError(w, resp.StatusCode, message, code)
		return
	}
	s.noteSuccess(accountID)

	if stream {
		w.Header().Set("Content-Type", "text/event-stream")
		w.Header().Set("X-Accel-Buffering", "no")
		w.WriteHeader(http.StatusOK)
		streamGemini(w, resp.Body, entry.ID)
		return
	}
	writeJSON(w, http.StatusOK, openAIToGemini(resp.Body, entry.ID))
}

// writeGeminiError mirrors the Gemini error envelope so client SDKs can parse it.
func writeGeminiError(w http.ResponseWriter, status int, message, code string) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(map[string]any{
		"error": map[string]any{"code": status, "message": message, "status": code},
	})
}

// LimitExhausted means every eligible account refused the model (rate limit,
// quota or auth) within the request; it carries the earliest retry hint.
type LimitExhausted struct {
	RetryAfter time.Duration
}

func (e *LimitExhausted) Error() string {
	if e.RetryAfter > 0 {
		return fmt.Sprintf("no eligible account for %.0fs", e.RetryAfter.Seconds())
	}
	return "no eligible account"
}

// retryAfterHeader returns the Retry-After hint carried by an upstream response.
func retryAfterHeader(resp *http.Response) time.Duration {
	return retryAfterFrom(resp)
}

// upstreamErrorCode extracts a provider error body as a Gemini code/message pair.
func upstreamErrorCode(resp *http.Response) (string, string) {
	message := upstreamErrorMessage(resp)
	code := "INTERNAL"
	switch {
	case resp.StatusCode == http.StatusTooManyRequests:
		code = "RESOURCE_EXHAUSTED"
	case resp.StatusCode == 404:
		code = "NOT_FOUND"
	case resp.StatusCode >= 400 && resp.StatusCode < 500:
		code = "INVALID_ARGUMENT"
	}
	return code, message
}

// geminiToOpenAI converts a Gemini generateContent body to an OpenAI chat body,
// mapping explicit generation config (including zero values), inline images, and
// tool-role turns.
func geminiToOpenAI(model string, request geminiRequest, stream bool) ([]byte, error) {
	var messages []any
	// callIDByName remembers the synthetic id a Gemini function call received,
	// so the matching functionResponse becomes a tool message with the right
	// tool_call_id.
	callIDByName := map[string]string{}
	callSeq := 0

	appendMessage := func(role string, parts []geminiPart) error {
		var texts []string
		var images []any
		var calls []map[string]any
		for _, part := range parts {
			switch {
			case part.Text != "":
				texts = append(texts, part.Text)
			case part.InlineData != nil:
				if !strings.HasPrefix(part.InlineData.MIMEType, "image/") {
					return fmt.Errorf("unsupported inline mime type %q", part.InlineData.MIMEType)
				}
				images = append(images, map[string]any{
					"type": "image_url",
					"image_url": map[string]string{
						"url": "data:" + part.InlineData.MIMEType + ";base64," + part.InlineData.Data,
					},
				})
			case part.FunctionCall != nil:
				callSeq++
				callID := fmt.Sprintf("call_%s_%d", geminiSlug(part.FunctionCall.Name), callSeq)
				callIDByName[part.FunctionCall.Name] = callID
				arguments := string(part.FunctionCall.Args)
				if arguments == "" {
					arguments = "{}"
				}
				calls = append(calls, map[string]any{
					"id":   callID,
					"type": "function",
					"function": map[string]any{
						"name":      part.FunctionCall.Name,
						"arguments": arguments,
					},
				})
			case part.FunctionResponse != nil:
				// A tool result becomes a tool message naming the call it
				// answers; without one the upstream would see the JSON as a
				// user message.
				callID := callIDByName[part.FunctionResponse.Name]
				if callID == "" {
					callID = "call_unknown"
				}
				body := string(part.FunctionResponse.Response)
				if body == "" {
					body = "{}"
				}
				messages = append(messages, map[string]any{
					"role": "tool", "tool_call_id": callID, "name": part.FunctionResponse.Name,
					"content": body,
				})
			default:
				return fmt.Errorf("unsupported part: no text, inlineData, functionCall or functionResponse")
			}
		}
		if len(calls) > 0 {
			message := map[string]any{"role": role, "tool_calls": calls}
			if text := strings.Join(texts, ""); text != "" {
				message["content"] = text
			}
			messages = append(messages, message)
			return nil
		}
		if len(texts) == 0 && len(images) == 0 {
			return nil
		}
		switch len(images) {
		case 0:
			messages = append(messages, map[string]any{"role": role, "content": strings.Join(texts, "")})
		default:
			content := make([]any, 0, len(images)+1)
			for _, image := range images {
				content = append(content, image)
			}
			if text := strings.Join(texts, ""); text != "" {
				content = append(content, map[string]any{"type": "text", "text": text})
			}
			messages = append(messages, map[string]any{"role": role, "content": content})
		}
		return nil
	}
	if request.SystemInstruction != nil {
		if err := appendMessage("system", request.SystemInstruction.Parts); err != nil {
			return nil, err
		}
	}
	for _, content := range request.Contents {
		role := content.Role
		switch role {
		case "", "user":
			role = "user"
		case "model":
			role = "assistant"
		case "tool":
			// Function results already became tool messages inside
			// appendMessage; anything left is a plain tool answer.
			role = "user"
		}
		if err := appendMessage(role, content.Parts); err != nil {
			return nil, err
		}
	}
	if len(messages) == 0 {
		return nil, fmt.Errorf("no contents")
	}
	payload := map[string]any{"model": model, "messages": messages}
	if stream {
		payload["stream"] = true
		payload["stream_options"] = map[string]any{"include_usage": true}
	}
	if cfg := request.GenerationConfig; cfg != nil {
		if cfg.MaxOutputTokens != nil {
			payload["max_tokens"] = *cfg.MaxOutputTokens
		}
		if cfg.Temperature != nil {
			payload["temperature"] = *cfg.Temperature
		}
		if cfg.TopP != nil {
			payload["top_p"] = *cfg.TopP
		}
		if len(cfg.StopSequences) > 0 {
			payload["stop"] = cfg.StopSequences
		}
	}
	if tools := geminiToolsToOpenAI(request.Tools); len(tools) > 0 {
		payload["tools"] = tools
	}
	if choice := geminiToolChoice(request.ToolConfig); choice != "" {
		payload["tool_choice"] = choice
	}
	return json.Marshal(payload)
}

// geminiToolsToOpenAI maps tools[].functionDeclarations onto the OpenAI
// function-tool shape. A declaration whose parameters are absent is passed
// through with an empty object schema, which every provider accepts.
func geminiToolsToOpenAI(decls []geminiToolDeclaration) []map[string]any {
	var tools []map[string]any
	for _, decl := range decls {
		for _, fn := range decl.FunctionDeclarations {
			if fn.Name == "" {
				continue
			}
			parameters := json.RawMessage(fn.Parameters)
			if len(strings.TrimSpace(string(parameters))) == 0 {
				parameters = json.RawMessage(`{"type":"object","properties":{}}`)
			}
			tools = append(tools, map[string]any{
				"type": "function",
				"function": map[string]any{
					"name":        fn.Name,
					"description": fn.Description,
					"parameters":  parameters,
				},
			})
		}
	}
	return tools
}

func geminiToolChoice(config *geminiToolConfig) string {
	if config == nil {
		return ""
	}
	switch strings.ToUpper(strings.TrimSpace(config.FunctionCallingConfig.Mode)) {
	case "AUTO":
		return "auto"
	case "ANY":
		return "required"
	case "NONE":
		return "none"
	default:
		return ""
	}
}

// geminiSlug makes a function name safe for a synthetic tool_call id.
func geminiSlug(name string) string {
	var b strings.Builder
	for _, r := range strings.ToLower(name) {
		switch {
		case r >= 'a' && r <= 'z', r >= '0' && r <= '9':
			b.WriteRune(r)
		default:
			b.WriteRune('-')
		}
	}
	if b.Len() == 0 {
		return "fn"
	}
	return b.String()
}

// openAIToGemini converts a non-streaming OpenAI response to a Gemini response.
func openAIToGemini(body io.Reader, model string) map[string]any {
	raw, _ := io.ReadAll(io.LimitReader(body, 64<<20))
	var parsed struct {
		Choices []struct {
			Message struct {
				Content   string `json:"content"`
				ToolCalls []struct {
					ID       string `json:"id"`
					Function struct {
						Name      string          `json:"name"`
						Arguments json.RawMessage `json:"arguments"`
					} `json:"function"`
				} `json:"tool_calls"`
			} `json:"message"`
			FinishReason string `json:"finish_reason"`
		} `json:"choices"`
		Usage struct {
			PromptTokens     int `json:"prompt_tokens"`
			CompletionTokens int `json:"completion_tokens"`
			TotalTokens      int `json:"total_tokens"`
		} `json:"usage"`
	}
	_ = json.Unmarshal(raw, &parsed)
	text := ""
	finish := "STOP"
	parts := []map[string]any{}
	if len(parsed.Choices) > 0 {
		text = parsed.Choices[0].Message.Content
		if text != "" {
			parts = append(parts, map[string]any{"text": text})
		}
		// tool_calls become functionCall parts; dropping them made Gemini
		// clients see a tool-using model answer with plain text only.
		for _, call := range parsed.Choices[0].Message.ToolCalls {
			arguments := geminiArgsObject(call.Function.Arguments)
			parts = append(parts, map[string]any{
				"functionCall": map[string]any{"name": call.Function.Name, "args": arguments},
			})
		}
		switch parsed.Choices[0].FinishReason {
		case "length":
			finish = "MAX_TOKENS"
		case "content_filter":
			finish = "SAFETY"
		case "tool_calls":
			finish = "STOP" // Gemini signals tool use through the part itself
		}
	}
	return map[string]any{
		"candidates": []map[string]any{{
			"content":      map[string]any{"role": "model", "parts": parts},
			"finishReason": finish,
			"index":        0,
		}},
		"usageMetadata": map[string]any{
			"promptTokenCount":     parsed.Usage.PromptTokens,
			"candidatesTokenCount": parsed.Usage.CompletionTokens,
			"totalTokenCount":      parsed.Usage.TotalTokens,
		},
		"modelVersion": model,
	}
}

// streamGemini translates an OpenAI SSE stream to incremental Gemini events. It
// writes each event as it arrives (never buffering the whole answer), emits
// usageMetadata on the chunk that carries it, and ends on the finish reason per
// the Gemini streaming contract (no [DONE] sentinel).
func streamGemini(w http.ResponseWriter, body io.Reader, model string) {
	flusher, _ := w.(http.Flusher)
	reader := bufio.NewReader(body)
	emit := func(candidate map[string]any, usage *struct {
		PromptTokens     int `json:"prompt_tokens"`
		CompletionTokens int `json:"completion_tokens"`
		TotalTokens      int `json:"total_tokens"`
	}) {
		event := map[string]any{"candidates": []any{candidate}, "modelVersion": model}
		if usage != nil {
			event["usageMetadata"] = map[string]any{
				"promptTokenCount":     usage.PromptTokens,
				"candidatesTokenCount": usage.CompletionTokens,
				"totalTokenCount":      usage.TotalTokens,
			}
		}
		raw, _ := json.Marshal(event)
		_, _ = w.Write([]byte("data: " + string(raw) + "\n\n"))
		if flusher != nil {
			flusher.Flush()
		}
	}
	// Tool-call fragments are accumulated across chunks and emitted as one
	// complete functionCall part at the end of the stream; text flushes per
	// chunk so clients see the answer as it forms.
	toolParts := map[int]*struct {
		name strings.Builder
		args strings.Builder
	}{}
	toolSeen := false
	finishReason := ""
	writeFinish := func() {
		candidate := map[string]any{"index": 0}
		parts := []map[string]any{}
		if toolSeen {
			indexes := make([]int, 0, len(toolParts))
			for index := range toolParts {
				indexes = append(indexes, index)
			}
			sort.Ints(indexes)
			for _, index := range indexes {
				call := toolParts[index]
				arguments := geminiArgsObject(json.RawMessage(call.args.String()))
				parts = append(parts, map[string]any{
					"functionCall": map[string]any{"name": call.name.String(), "args": arguments},
				})
			}
		}
		if len(parts) > 0 {
			candidate["content"] = map[string]any{"role": "model", "parts": parts}
			candidate["finishReason"] = "STOP"
		} else {
			// An empty finish chunk: the content part arrived with the finish
			// reason, so a bare role part keeps the candidate well-formed.
			candidate["content"] = map[string]any{"role": "model", "parts": []map[string]any{}}
			candidate["finishReason"] = geminiFinish(finishReason)
		}
		emit(candidate, nil)
	}
	for {
		line, err := reader.ReadString('\n')
		if line != "" {
			line = strings.TrimRight(line, "\r\n")
			if strings.HasPrefix(line, "data: ") {
				payload := strings.TrimPrefix(line, "data: ")
				if payload == "[DONE]" {
					writeFinish()
					return
				}
				var chunk struct {
					Choices []struct {
						Delta struct {
							Content   string `json:"content"`
							ToolCalls []struct {
								Index    int `json:"index"`
								Function struct {
									Name      string          `json:"name"`
									Arguments json.RawMessage `json:"arguments"`
								} `json:"function"`
							} `json:"tool_calls"`
						} `json:"delta"`
						FinishReason string `json:"finish_reason"`
					} `json:"choices"`
					Usage *struct {
						PromptTokens     int `json:"prompt_tokens"`
						CompletionTokens int `json:"completion_tokens"`
						TotalTokens      int `json:"total_tokens"`
					} `json:"usage"`
				}
				if json.Unmarshal([]byte(payload), &chunk) == nil {
					for _, choice := range chunk.Choices {
						for _, toolCall := range choice.Delta.ToolCalls {
							entry := toolParts[toolCall.Index]
							if entry == nil {
								entry = &struct {
									name strings.Builder
									args strings.Builder
								}{}
								toolParts[toolCall.Index] = entry
								toolSeen = true
							}
							if toolCall.Function.Name != "" {
								entry.name.WriteString(toolCall.Function.Name)
							}
							if len(toolCall.Function.Arguments) > 0 {
								entry.args.Write(toolCall.Function.Arguments)
							}
						}
						if choice.Delta.Content != "" {
							emit(map[string]any{
								"content": map[string]any{"role": "model", "parts": []map[string]any{{"text": choice.Delta.Content}}},
								"index":   0,
							}, nil)
						}
						if choice.FinishReason != "" {
							finishReason = choice.FinishReason
						}
					}
					// The usage-only chunk (stream_options.include_usage) has no
					// choices: emitting it is the only way a Gemini client ever
					// sees usageMetadata on a streamed answer.
					if chunk.Usage != nil && len(chunk.Choices) == 0 {
						emit(map[string]any{"index": 0, "finishReason": geminiFinish(finishReason),
							"content": map[string]any{"role": "model", "parts": []map[string]any{}}}, chunk.Usage)
					}
				}
			}
		}
		if err != nil {
			writeFinish()
			return
		}
	}
}

func geminiFinish(reason string) string {
	switch reason {
	case "length":
		return "MAX_TOKENS"
	case "content_filter":
		return "SAFETY"
	default:
		return "STOP"
	}
}

// geminiArgsObject turns the OpenAI tool-call arguments (a JSON *string* on
// the wire) into the JSON *object* Gemini's functionCall.args expects. A
// provider that emits invalid JSON yields {} rather than a broken candidate.
func geminiArgsObject(raw json.RawMessage) json.RawMessage {
	var text string
	if json.Unmarshal(raw, &text) == nil {
		raw = json.RawMessage(strings.TrimSpace(text))
	}
	if len(strings.TrimSpace(string(raw))) == 0 {
		return json.RawMessage(`{}`)
	}
	var probe any
	if json.Unmarshal(raw, &probe) != nil {
		return json.RawMessage(`{}`)
	}
	return raw
}
