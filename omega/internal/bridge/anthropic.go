package bridge

// anthropic.go implements the Anthropic Messages API surface Claude Code
// speaks, so a client that only knows Anthropic can use the managed accounts.
// Claude Code's own custom-provider support is limited to
// ANTHROPIC_BASE_URL/ANTHROPIC_AUTH_TOKEN (settings.json env block), which
// requires an Anthropic-compatible endpoint: this is it.
//
// The translation is request in, chat out on the way up, and a Messages
// response (including SSE streaming) on the way down, with the same account
// rotation, cooldowns and limit awareness as the OpenAI surface.

import (
	"bufio"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"strconv"
	"strings"
	"time"
)

// anthropicRequest is the subset of POST /v1/messages this bridge needs.
type anthropicRequest struct {
	Model     string             `json:"model"`
	System    json.RawMessage    `json:"system,omitempty"`
	Messages  []anthropicMessage `json:"messages"`
	MaxTokens int                `json:"max_tokens"`
	Stream    bool               `json:"stream"`
	Tools     []anthropicTool    `json:"tools,omitempty"`
}

type anthropicMessage struct {
	Role    string          `json:"role"`
	Content json.RawMessage `json:"content"`
}

type anthropicTool struct {
	Name        string          `json:"name"`
	Description string          `json:"description,omitempty"`
	InputSchema json.RawMessage `json:"input_schema,omitempty"`
}

// anthropicContentBlock is one block of a message's content; the content field
// accepts either a plain string or an array of blocks, which is why it is raw.
type anthropicContentBlock struct {
	Type string `json:"type"`
	Text string `json:"text,omitempty"`
	// tool use / tool result carry
	ID        string          `json:"id,omitempty"`
	Name      string          `json:"name,omitempty"`
	Input     json.RawMessage `json:"input,omitempty"`
	ToolUseID string          `json:"tool_use_id,omitempty"`
	// tool_result carries a nested content array
	Content json.RawMessage `json:"content,omitempty"`
	// image blocks
	Source *struct {
		Type      string `json:"type"`
		MediaType string `json:"media_type"`
		Data      string `json:"data"`
		URL       string `json:"url"`
	} `json:"source,omitempty"`
}

// anthropicToOpenAI converts a Messages request into an OpenAI
// chat-completions payload.
func anthropicToOpenAI(model string, request anthropicRequest, stream bool) ([]byte, error) {
	var messages []any
	appendSystem := func(raw json.RawMessage) error {
		if len(strings.TrimSpace(string(raw))) == 0 {
			return nil
		}
		var text string
		if err := json.Unmarshal(raw, &text); err == nil {
			if text != "" {
				messages = append(messages, map[string]any{"role": "system", "content": text})
			}
			return nil
		}
		var blocks []anthropicContentBlock
		if err := json.Unmarshal(raw, &blocks); err != nil {
			return fmt.Errorf("system content: %w", err)
		}
		for _, block := range blocks {
			if block.Text != "" {
				messages = append(messages, map[string]any{"role": "system", "content": block.Text})
			}
		}
		return nil
	}
	if err := appendSystem(request.System); err != nil {
		return nil, err
	}
	for _, message := range request.Messages {
		role := message.Role
		if role != "user" && role != "assistant" {
			return nil, fmt.Errorf("unsupported role %q", role)
		}
		blocks, err := anthropicBlocks(message.Content)
		if err != nil {
			return nil, err
		}
		var texts []string
		var images []any
		var toolCalls []map[string]any
		for _, block := range blocks {
			switch block.Type {
			case "text":
				texts = append(texts, block.Text)
			case "image":
				if block.Source == nil {
					continue
				}
				url := block.Source.URL
				if url == "" && block.Source.Data != "" {
					url = "data:" + block.Source.MediaType + ";base64," + block.Source.Data
				}
				if url == "" {
					continue
				}
				images = append(images, map[string]any{"type": "image_url", "image_url": map[string]any{"url": url}})
			case "tool_use":
				arguments := "{}"
				if len(block.Input) > 0 {
					arguments = string(block.Input)
				}
				toolCalls = append(toolCalls, map[string]any{
					"id": block.ID, "type": "function",
					"function": map[string]any{"name": block.Name, "arguments": arguments},
				})
			case "tool_result":
				// Anthropic names the answered call tool_use_id; fall back to
				// id for a hand-written block.
				callID := block.ToolUseID
				if callID == "" {
					callID = block.ID
				}
				body, _ := anthropicToolResultText(block.Content)
				messages = append(messages, map[string]any{
					"role": "tool", "tool_call_id": callID, "content": body,
				})
			}
		}
		switch role {
		case "assistant":
			message := map[string]any{"role": "assistant"}
			if text := strings.Join(texts, ""); text != "" {
				message["content"] = text
			}
			if len(toolCalls) > 0 {
				message["tool_calls"] = toolCalls
			}
			if message["content"] != nil || message["tool_calls"] != nil {
				messages = append(messages, message)
			}
		default:
			if len(images) == 0 && len(texts) > 0 {
				messages = append(messages, map[string]any{"role": "user", "content": strings.Join(texts, "")})
				continue
			}
			content := make([]any, 0, len(images)+len(texts))
			content = append(content, images...)
			for _, text := range texts {
				content = append(content, map[string]any{"type": "text", "text": text})
			}
			if len(content) > 0 {
				messages = append(messages, map[string]any{"role": "user", "content": content})
			}
		}
	}
	if len(messages) == 0 {
		return nil, fmt.Errorf("no messages")
	}
	payload := map[string]any{"model": model, "messages": messages}
	if request.MaxTokens > 0 {
		payload["max_tokens"] = request.MaxTokens
	}
	if stream {
		payload["stream"] = true
		payload["stream_options"] = map[string]any{"include_usage": true}
	}
	if tools := anthropicToolsToOpenAI(request.Tools); len(tools) > 0 {
		payload["tools"] = tools
	}
	return json.Marshal(payload)
}

func anthropicBlocks(raw json.RawMessage) ([]anthropicContentBlock, error) {
	if len(strings.TrimSpace(string(raw))) == 0 {
		return nil, nil
	}
	var text string
	if err := json.Unmarshal(raw, &text); err == nil {
		if text == "" {
			return nil, nil
		}
		return []anthropicContentBlock{{Type: "text", Text: text}}, nil
	}
	var blocks []anthropicContentBlock
	if err := json.Unmarshal(raw, &blocks); err != nil {
		return nil, fmt.Errorf("content: %w", err)
	}
	return blocks, nil
}

func anthropicToolResultText(raw json.RawMessage) (string, error) {
	if len(strings.TrimSpace(string(raw))) == 0 {
		return "", nil
	}
	var text string
	if err := json.Unmarshal(raw, &text); err == nil {
		return text, nil
	}
	var blocks []anthropicContentBlock
	if err := json.Unmarshal(raw, &blocks); err != nil {
		return "", err
	}
	var parts []string
	for _, block := range blocks {
		if block.Text != "" {
			parts = append(parts, block.Text)
		}
	}
	return strings.Join(parts, "\n"), nil
}

func anthropicToolsToOpenAI(tools []anthropicTool) []map[string]any {
	var out []map[string]any
	for _, tool := range tools {
		if tool.Name == "" {
			continue
		}
		schema := json.RawMessage(tool.InputSchema)
		if len(strings.TrimSpace(string(schema))) == 0 {
			schema = json.RawMessage(`{"type":"object","properties":{}}`)
		}
		out = append(out, map[string]any{
			"type": "function",
			"function": map[string]any{
				"name": tool.Name, "description": tool.Description, "parameters": schema,
			},
		})
	}
	return out
}

// openAIToAnthropic converts a chat-completions response into the Messages
// shape, including tool_use blocks.
func openAIToAnthropic(body io.Reader, model string) map[string]any {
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
		} `json:"usage"`
	}
	_ = json.Unmarshal(raw, &parsed)
	content := []map[string]any{}
	stopReason := "end_turn"
	if len(parsed.Choices) > 0 {
		if parsed.Choices[0].Message.Content != "" {
			content = append(content, map[string]any{"type": "text", "text": parsed.Choices[0].Message.Content})
		}
		for _, call := range parsed.Choices[0].Message.ToolCalls {
			// The tool arguments arrive as a JSON *string*; Anthropic expects
			// input to be an object.
			content = append(content, map[string]any{
				"type": "tool_use", "id": call.ID, "name": call.Function.Name,
				"input": anthropicArgsObject(call.Function.Arguments),
			})
		}
		switch parsed.Choices[0].FinishReason {
		case "length":
			stopReason = "max_tokens"
		case "tool_calls":
			stopReason = "tool_use"
		case "content_filter":
			stopReason = "stop_sequence"
		}
	}
	return map[string]any{
		"id": "msg_" + randomToken(), "type": "message", "role": "assistant",
		"model": model, "content": content, "stop_reason": stopReason,
		"stop_sequence": nil,
		"usage": map[string]any{
			"input_tokens": parsed.Usage.PromptTokens, "output_tokens": parsed.Usage.CompletionTokens,
		},
	}
}

// streamAnthropic translates the upstream SSE into Anthropic's event protocol:
// message_start, content_block_start/delta/stop, message_delta and
// message_stop.
func (s *Server) streamAnthropic(w http.ResponseWriter, body io.Reader, model string, messageID string) {
	flusher, _ := w.(http.Flusher)
	write := func(event string, payload map[string]any) {
		raw, _ := json.Marshal(payload)
		_, _ = io.WriteString(w, "event: "+event+"\ndata: "+string(raw)+"\n\n")
		if flusher != nil {
			flusher.Flush()
		}
	}
	write("message_start", map[string]any{
		"type": "message_start",
		"message": map[string]any{
			"id": messageID, "type": "message", "role": "assistant",
			"model": model, "content": []any{}, "usage": map[string]any{"input_tokens": 0, "output_tokens": 0},
		},
	})
	reader := bufio.NewReader(body)
	textStarted := false
	// One counter allocates every block index, text and tool alike. The text
	// block used to be pinned to 0 while tool blocks counted from 0 too, so
	// text arriving after a tool call opened a second index 0 while another
	// block was still open - a protocol violation the client cannot parse.
	nextBlock := 0
	textBlock := -1
	toolBlocks := map[int]int{}
	// openOrder records every block as it opens, text and tool alike, so the
	// stop events at the end follow the same order the client opened them in.
	openOrder := []int{}
	outputTokens := 0
	stopReason := "end_turn"
	// finishReasonMap translates the upstream finish reason to Anthropic's
	// stop_reason vocabulary; an unmapped reason keeps the default.
	finishReasonMap := map[string]string{
		"stop":           "end_turn",
		"tool_calls":     "tool_use",
		"length":         "max_tokens",
		"content_filter": "refusal",
	}
	finishLoop := func() {
		// Blocks are stopped in open order: the map iteration order is
		// random, and a client that renders incrementally cannot have the
		// events arrive shuffled.
		for _, block := range openOrder {
			write("content_block_stop", map[string]any{"type": "content_block_stop", "index": block})
		}
		write("message_delta", map[string]any{
			"type":  "message_delta",
			"delta": map[string]any{"stop_reason": stopReason},
			"usage": map[string]any{"output_tokens": outputTokens},
		})
		write("message_stop", map[string]any{"type": "message_stop"})
	}
	for {
		line, err := reader.ReadString('\n')
		if line != "" {
			if payload, ok := ssePayload(line); ok {
				if payload == "[DONE]" {
					finishLoop()
					return
				}
				var chunk chatStreamChunk
				if json.Unmarshal([]byte(payload), &chunk) == nil {
					if chunk.Usage != nil {
						outputTokens = chunk.Usage.CompletionTokens
					}
					for _, choice := range chunk.Choices {
						if choice.Delta.Content != "" {
							if !textStarted {
								textBlock = nextBlock
								nextBlock++
								openOrder = append(openOrder, textBlock)
								write("content_block_start", map[string]any{
									"type": "content_block_start", "index": textBlock,
									"content_block": map[string]any{"type": "text", "text": ""},
								})
								textStarted = true
							}
							write("content_block_delta", map[string]any{
								"type": "content_block_delta", "index": textBlock,
								"delta": map[string]any{"type": "text_delta", "text": choice.Delta.Content},
							})
						}
						for _, call := range choice.Delta.ToolCalls {
							block, seen := toolBlocks[call.Index]
							if !seen {
								block = nextBlock
								nextBlock++
								toolBlocks[call.Index] = block
								openOrder = append(openOrder, block)
								write("content_block_start", map[string]any{
									"type": "content_block_start", "index": block,
									"content_block": map[string]any{"type": "tool_use", "id": call.ID, "name": call.Function.Name, "input": map[string]any{}},
								})
							}
							if call.Function.Arguments != "" {
								write("content_block_delta", map[string]any{
									"type": "content_block_delta", "index": block,
									"delta": map[string]any{"type": "input_json_delta", "partial_json": call.Function.Arguments},
								})
							}
						}
						if choice.FinishReason != "" {
							// The reason travels with the message delta, in
							// Anthropic's vocabulary: a tool turn is not an
							// ordinary end of turn.
							if mapped, ok := finishReasonMap[choice.FinishReason]; ok {
								stopReason = mapped
							}
						}
					}
				}
			}
		}
		if err != nil {
			finishLoop()
			return
		}
	}
}

// handleAnthropicMessages serves POST /v1/messages.
func (s *Server) handleAnthropicMessages(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		w.Header().Set("Allow", http.MethodPost)
		writeAnthropicError(w, http.StatusMethodNotAllowed, "invalid_request_error", "POST required")
		return
	}
	// The same body cap as the OpenAI surface, mapped the same way: an
	// oversized body is 413 (the caller can send a smaller one), not a 400
	// that reads as a malformed request.
	body, err := readLimitedBody(r.Body, maxRequestBodyBytes)
	if err != nil {
		if errors.Is(err, errBodyTooLarge) {
			writeAnthropicError(w, http.StatusRequestEntityTooLarge, "invalid_request_error", "request body too large")
			return
		}
		writeAnthropicError(w, http.StatusBadRequest, "invalid_request_error", "request body could not be read")
		return
	}
	if len(strings.TrimSpace(string(body))) == 0 {
		writeAnthropicError(w, http.StatusBadRequest, "invalid_request_error", "request body is empty")
		return
	}
	var request anthropicRequest
	if err := json.Unmarshal(body, &request); err != nil {
		writeAnthropicError(w, http.StatusBadRequest, "invalid_request_error", "request is not valid JSON")
		return
	}
	if strings.TrimSpace(request.Model) == "" {
		writeAnthropicError(w, http.StatusBadRequest, "invalid_request_error", "model is required")
		return
	}
	if len(request.Messages) == 0 {
		writeAnthropicError(w, http.StatusBadRequest, "invalid_request_error", "messages are required")
		return
	}
	entry, upstreamModel, ok := s.resolve(request.Model)
	if !ok {
		// A model the bridge has served before is gated, not unknown, and that
		// is a retryable condition - the same distinction the chat surface
		// makes, in Anthropic's envelope.
		if rosterEntry, since, known := s.rosterEntry(request.Model); known {
			writeAnthropicError(w, http.StatusServiceUnavailable, "overloaded_error",
				fmt.Sprintf("model %s is known but not being served right now (last served %s ago); it will return when the account recovers", rosterEntry.ID, since.Round(time.Minute)))
			return
		}
		writeAnthropicError(w, http.StatusNotFound, "not_found_error", unknownModelMessage(s.servedIDs(), request.Model))
		return
	}
	chatBody, err := anthropicToOpenAI(upstreamModel, request, request.Stream)
	if err != nil {
		writeAnthropicError(w, http.StatusBadRequest, "invalid_request_error", err.Error())
		return
	}
	call := &chatCall{
		Body:   chatBody,
		Model:  request.Model,
		Stream: request.Stream,
		Entry:  entry,
		Bare:   upstreamModel,
	}
	ctx, cancel := upstreamContext(r.Context(), call.Stream)
	defer cancel()
	resp, failure := s.executeChat(ctx, call, r.Header)
	if failure != nil {
		writeAnthropicError(w, anthropicStatus(failure.Status), anthropicErrorType(anthropicStatus(failure.Status)), failure.Message)
		return
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		// The provider's own answer is relayed in Anthropic's envelope, with
		// its Retry-After: an overload Claude Code can wait out must not be
		// translated into a message that says nothing happened.
		if seconds := retryAfterSeconds(retryAfterFrom(resp)); seconds > 0 {
			w.Header().Set("Retry-After", strconv.Itoa(seconds))
		}
		writeAnthropicError(w, anthropicStatus(resp.StatusCode), anthropicErrorType(anthropicStatus(resp.StatusCode)), upstreamErrorMessage(resp))
		return
	}
	messageID := "msg_" + randomToken()
	streaming := call.Stream || strings.HasPrefix(strings.ToLower(resp.Header.Get("Content-Type")), "text/event-stream")
	if streaming {
		w.Header().Set("Content-Type", "text/event-stream")
		w.Header().Set("Cache-Control", "no-cache, no-store")
		w.Header().Set("X-Accel-Buffering", "no")
		w.WriteHeader(http.StatusOK)
		if flusher, ok := w.(http.Flusher); ok {
			flusher.Flush()
		}
		s.streamAnthropic(w, resp.Body, request.Model, messageID)
		return
	}
	translated := openAIToAnthropic(resp.Body, request.Model)
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(http.StatusOK)
	_ = json.NewEncoder(w).Encode(translated)
}

// anthropicStatus keeps a provider-side status that the Messages API has a name
// for and folds everything else into 502.
func anthropicStatus(status int) int {
	switch status {
	case http.StatusBadRequest, http.StatusUnauthorized, http.StatusForbidden,
		http.StatusNotFound, http.StatusTooManyRequests:
		return status
	case http.StatusServiceUnavailable:
		return http.StatusBadGateway
	default:
		if status >= 500 {
			return http.StatusBadGateway
		}
		return status
	}
}

// anthropicErrorType names the Anthropic error classes.
func anthropicErrorType(status int) string {
	switch status {
	case http.StatusBadRequest:
		return "invalid_request_error"
	case http.StatusUnauthorized:
		return "authentication_error"
	case http.StatusForbidden:
		return "permission_error"
	case http.StatusNotFound:
		return "not_found_error"
	case http.StatusTooManyRequests:
		return "rate_limit_error"
	default:
		return "api_error"
	}
}

func writeAnthropicError(w http.ResponseWriter, status int, errType, message string) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(map[string]any{
		"type":  "error",
		"error": map[string]any{"type": errType, "message": message},
	})
}

var _ = fmt.Sprintf

// anthropicArgsObject unwraps the OpenAI arguments string into the JSON object
// Anthropic's tool_use.input expects, defaulting to {} for an empty or invalid
// payload.
func anthropicArgsObject(raw json.RawMessage) json.RawMessage {
	// The OpenAI wire format carries the arguments as a JSON string, so the
	// raw bytes are the quoted form: decode one layer to reach the object.
	var text string
	if json.Unmarshal(raw, &text) == nil {
		raw = json.RawMessage(strings.TrimSpace(text))
	}
	if len(strings.TrimSpace(string(raw))) == 0 {
		return json.RawMessage(`{}`)
	}
	var object any
	if json.Unmarshal(raw, &object) != nil {
		return json.RawMessage(`{}`)
	}
	return raw
}
