package bridge

// responses.go implements the OpenAI Responses API surface Codex CLI uses.
// Codex (0.174.0+) refuses the retired `chat` wire API and speaks /v1/responses
// only, so requests are translated into the same chat-completions path the
// OpenAI and Gemini surfaces already share, and answers are translated back.

import (
	"bufio"
	"bytes"
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"sort"
	"strconv"
	"strings"
	"time"
)

// responsesRequest is the subset of POST /v1/responses the bridge translates.
// Unknown fields (store details, include, prompt_cache_key, text, ...) are
// ignored by encoding/json instead of rejected, so newer clients keep working.
type responsesRequest struct {
	Model              string          `json:"model"`
	Input              json.RawMessage `json:"input"`
	Instructions       string          `json:"instructions"`
	Tools              []responsesTool `json:"tools"`
	ToolChoice         json.RawMessage `json:"tool_choice"`
	MaxOutputTokens    *int            `json:"max_output_tokens"`
	Temperature        *float64        `json:"temperature"`
	TopP               *float64        `json:"top_p"`
	Stream             bool            `json:"stream"`
	Store              *bool           `json:"store"`
	Metadata           map[string]any  `json:"metadata"`
	PreviousResponseID string          `json:"previous_response_id"`
	Reasoning          json.RawMessage `json:"reasoning"`
	Verbosity          string          `json:"verbosity"`
}

// responsesTool accepts both the flat Responses function shape
// {type,function?} and an already-nested chat shape.
type responsesTool struct {
	Type        string             `json:"type"`
	Name        string             `json:"name"`
	Description string             `json:"description"`
	Parameters  json.RawMessage    `json:"parameters"`
	Strict      *bool              `json:"strict"`
	Function    *responsesFunction `json:"function"`
}

type responsesFunction struct {
	Name        string          `json:"name"`
	Description string          `json:"description"`
	Parameters  json.RawMessage `json:"parameters"`
	Strict      *bool           `json:"strict"`
}

type responsesInputItem struct {
	Type      string          `json:"type"`
	Role      string          `json:"role"`
	Content   json.RawMessage `json:"content"`
	CallID    string          `json:"call_id"`
	Name      string          `json:"name"`
	Arguments json.RawMessage `json:"arguments"`
	Output    json.RawMessage `json:"output"`
}

type responsesContentPart struct {
	Type     string          `json:"type"`
	Text     string          `json:"text"`
	ImageURL json.RawMessage `json:"image_url"`
	Detail   string          `json:"detail"`
}

// handleResponses serves the Responses API for Codex CLI. It decodes the
// Responses request, reuses the chat-completions executor (rotation, limits,
// cooldowns, auth, body cap) and translates the answer back.
func (s *Server) handleResponses(w http.ResponseWriter, r *http.Request) {
	if r.Method != http.MethodPost {
		// 405 with Allow, not a body decode that answers 400 for what is a
		// method mistake.
		w.Header().Set("Allow", http.MethodPost)
		writeResponsesError(w, http.StatusMethodNotAllowed, "POST required", "invalid_request_error", "method_not_allowed", 0)
		return
	}
	body, failure := readChatBody(r)
	if failure != nil {
		writeResponsesFailure(w, failure)
		return
	}
	var request responsesRequest
	if err := json.Unmarshal(body, &request); err != nil {
		writeResponsesError(w, http.StatusBadRequest, "invalid request body: "+err.Error(), "invalid_request_error", "invalid_request", 0)
		return
	}
	if request.Model == "" {
		writeResponsesError(w, http.StatusBadRequest, "model is required", "invalid_request_error", "invalid_request", 0)
		return
	}
	if request.PreviousResponseID != "" {
		// The bridge is stateless; conversation history is replayed in input.
		s.logger.Debug("bridge ignoring previous_response_id",
			"previous_response_id", request.PreviousResponseID, "model", request.Model)
	}
	chatBody, err := responsesToChat(request)
	if err != nil {
		writeResponsesError(w, http.StatusBadRequest, err.Error(), "invalid_request_error", "invalid_request", 0)
		return
	}
	call, failure := s.prepareChat(chatBody)
	if failure != nil {
		writeResponsesFailure(w, failure)
		return
	}
	ctx, cancel := upstreamContext(r.Context(), call.Stream)
	defer cancel()
	resp, failure := s.executeChat(ctx, call, r.Header)
	if failure != nil {
		writeResponsesFailure(w, failure)
		return
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		typ, code := responsesErrorForStatus(resp.StatusCode)
		// The provider's own status reaches the client, Retry-After included:
		// an overload the client can wait out must not read as a dead endpoint.
		writeResponsesError(w, resp.StatusCode, upstreamErrorMessage(resp), typ, code, retryAfterFrom(resp))
		return
	}
	streaming := call.Stream || strings.HasPrefix(strings.ToLower(resp.Header.Get("Content-Type")), "text/event-stream")
	if streaming {
		w.Header().Set("Content-Type", "text/event-stream")
		w.Header().Set("Cache-Control", "no-cache")
		// Stop proxies (nginx and friends) from buffering the SSE stream.
		w.Header().Set("X-Accel-Buffering", "no")
		w.WriteHeader(http.StatusOK)
		flushed := newFlushingWriter(w)
		flushed.Flush() // flush headers so the client sees the stream open
		streamResponses(flushed, resp.Body, request.Model)
		return
	}
	writeJSON(w, http.StatusOK, responsesFromChat(resp.Body, request.Model))
}

// responsesToChat converts a Responses request to an OpenAI chat-completions
// body: instructions become a leading system message, flat function tools
// become chat tools, and generation knobs map onto their chat equivalents.
func responsesToChat(request responsesRequest) ([]byte, error) {
	messages, err := responsesMessages(request)
	if err != nil {
		return nil, err
	}
	payload := map[string]any{"model": request.Model, "messages": messages}
	if request.MaxOutputTokens != nil {
		payload["max_tokens"] = *request.MaxOutputTokens
	}
	if request.Temperature != nil {
		payload["temperature"] = *request.Temperature
	}
	if request.TopP != nil {
		payload["top_p"] = *request.TopP
	}
	if request.Stream {
		payload["stream"] = true
		payload["stream_options"] = map[string]any{"include_usage": true}
	}
	if request.Store != nil {
		payload["store"] = *request.Store
	}
	if len(request.Metadata) > 0 {
		payload["metadata"] = request.Metadata
	}
	if tools := responsesTools(request.Tools); len(tools) > 0 {
		payload["tools"] = tools
		if choice := responsesToolChoice(request.ToolChoice); choice != nil {
			payload["tool_choice"] = choice
		}
	}
	return json.Marshal(payload)
}

// responsesMessages flattens input (string or items) and instructions into chat
// messages. Responses-only items (reasoning, item_reference) are skipped.
func responsesMessages(request responsesRequest) ([]any, error) {
	var messages []any
	if strings.TrimSpace(request.Instructions) != "" {
		messages = append(messages, map[string]any{"role": "system", "content": request.Instructions})
	}
	input := bytes.TrimSpace(request.Input)
	if len(input) == 0 || string(input) == "null" {
		if len(messages) == 0 {
			return nil, fmt.Errorf("input is required")
		}
		return messages, nil
	}
	if input[0] == '"' {
		var text string
		if err := json.Unmarshal(input, &text); err != nil {
			return nil, fmt.Errorf("invalid input: %w", err)
		}
		messages = append(messages, map[string]any{"role": "user", "content": text})
		return messages, nil
	}
	var items []responsesInputItem
	if err := json.Unmarshal(input, &items); err != nil {
		return nil, fmt.Errorf("invalid input: %w", err)
	}
	var pendingToolCalls []any
	flushToolCalls := func() {
		if len(pendingToolCalls) == 0 {
			return
		}
		messages = append(messages, map[string]any{
			"role": "assistant", "content": "",
			"tool_calls": append([]any(nil), pendingToolCalls...),
		})
		pendingToolCalls = nil
	}
	for _, item := range items {
		switch item.Type {
		case "function_call":
			pendingToolCalls = append(pendingToolCalls, map[string]any{
				"id": item.CallID, "type": "function",
				"function": map[string]any{"name": item.Name, "arguments": argumentsString(item.Arguments)},
			})
		case "function_call_output":
			flushToolCalls()
			messages = append(messages, map[string]any{
				"role": "tool", "tool_call_id": item.CallID,
				"content": toolOutputText(item.Output),
			})
		case "reasoning", "item_reference":
			// Responses-only history items have no chat equivalent.
		case "", "message":
			flushToolCalls()
			role := item.Role
			switch role {
			case "", "user":
				role = "user"
			case "developer":
				role = "system"
			case "system", "assistant":
			default:
				role = "user"
			}
			content, err := responsesContent(item.Content)
			if err != nil {
				return nil, err
			}
			if content == nil {
				continue
			}
			messages = append(messages, map[string]any{"role": role, "content": content})
		default:
			// Unknown item types are ignored rather than rejected.

		}
	}
	flushToolCalls()
	if len(messages) == 0 {
		return nil, fmt.Errorf("input is required")
	}
	return messages, nil
}

// responsesContent converts string or part-array content into chat content.
func responsesContent(raw json.RawMessage) (any, error) {
	trimmed := bytes.TrimSpace(raw)
	if len(trimmed) == 0 || string(trimmed) == "null" {
		return nil, nil
	}
	if trimmed[0] == '"' {
		var text string
		if err := json.Unmarshal(trimmed, &text); err != nil {
			return nil, fmt.Errorf("invalid content: %w", err)
		}
		return text, nil
	}
	if trimmed[0] != '[' {
		// Tolerate an unexpected scalar/object by passing it through.
		return string(trimmed), nil
	}
	var parts []responsesContentPart
	if err := json.Unmarshal(trimmed, &parts); err != nil {
		return nil, fmt.Errorf("invalid content: %w", err)
	}
	var texts []string
	var images []any
	for _, part := range parts {
		switch part.Type {
		case "input_text", "output_text", "text":
			if part.Text != "" {
				texts = append(texts, part.Text)
			}
		case "input_image", "image_url":
			if image := responsesImage(part); image != nil {
				images = append(images, image)
			}
		default:
			// Unknown part types are dropped; they have no chat equivalent.
		}
	}
	if len(images) == 0 {
		return strings.Join(texts, ""), nil
	}
	content := make([]any, 0, len(images)+1)
	if text := strings.Join(texts, ""); text != "" {
		content = append(content, map[string]any{"type": "text", "text": text})
	}
	content = append(content, images...)
	return content, nil
}

// responsesImage maps a Responses input_image to a chat image_url part.
func responsesImage(part responsesContentPart) any {
	url := ""
	detail := part.Detail
	raw := bytes.TrimSpace(part.ImageURL)
	switch {
	case len(raw) > 0 && raw[0] == '"':
		_ = json.Unmarshal(raw, &url)
	case len(raw) > 0 && raw[0] == '{':
		var object struct {
			URL    string `json:"url"`
			Detail string `json:"detail"`
		}
		if json.Unmarshal(raw, &object) == nil {
			url = object.URL
			if object.Detail != "" {
				detail = object.Detail
			}
		}
	}
	if url == "" {
		return nil
	}
	imageURL := map[string]any{"url": url}
	if detail != "" {
		imageURL["detail"] = detail
	}
	return map[string]any{"type": "image_url", "image_url": imageURL}
}

// responsesTools converts flat Responses function tools to the chat shape;
// built-in tools have no chat equivalent and are omitted.
func responsesTools(tools []responsesTool) []any {
	out := make([]any, 0, len(tools))
	for _, tool := range tools {
		if tool.Function == nil && tool.Type != "function" {
			continue
		}
		fn := responsesFunction{
			Name: tool.Name, Description: tool.Description,
			Parameters: tool.Parameters, Strict: tool.Strict,
		}
		if tool.Function != nil {
			fn = *tool.Function
		}
		if fn.Name == "" {
			continue
		}
		function := map[string]any{"name": fn.Name}
		if fn.Description != "" {
			function["description"] = fn.Description
		}
		if params := bytes.TrimSpace(fn.Parameters); len(params) > 0 && string(params) != "null" {
			var decoded any
			if json.Unmarshal(params, &decoded) == nil {
				function["parameters"] = decoded
			}
		}
		if fn.Strict != nil {
			function["strict"] = *fn.Strict
		}
		out = append(out, map[string]any{"type": "function", "function": function})
	}
	return out
}

// responsesToolChoice maps a Responses tool_choice to the chat shape.
func responsesToolChoice(raw json.RawMessage) any {
	trimmed := bytes.TrimSpace(raw)
	if len(trimmed) == 0 || string(trimmed) == "null" {
		return nil
	}
	if trimmed[0] == '"' {
		var choice string
		if json.Unmarshal(trimmed, &choice) == nil {
			return choice
		}
		return nil
	}
	var choice struct {
		Type     string `json:"type"`
		Name     string `json:"name"`
		Function *struct {
			Name string `json:"name"`
		} `json:"function"`
	}
	if json.Unmarshal(trimmed, &choice) != nil {
		return nil
	}
	name := choice.Name
	if choice.Function != nil && choice.Function.Name != "" {
		name = choice.Function.Name
	}
	if choice.Type != "function" || name == "" {
		return nil
	}
	return map[string]any{"type": "function", "function": map[string]any{"name": name}}
}

// argumentsString normalizes a tool-call arguments value to the JSON string
// the Responses wire shape requires.
func argumentsString(raw json.RawMessage) string {
	trimmed := bytes.TrimSpace(raw)
	if len(trimmed) == 0 || string(trimmed) == "null" {
		return "{}"
	}
	if trimmed[0] == '"' {
		var text string
		if json.Unmarshal(trimmed, &text) == nil {
			if text == "" {
				return "{}"
			}
			return text
		}
	}
	return string(trimmed)
}

// toolOutputText flattens a function_call_output value to a chat tool message.
func toolOutputText(raw json.RawMessage) string {
	trimmed := bytes.TrimSpace(raw)
	if len(trimmed) == 0 || string(trimmed) == "null" {
		return ""
	}
	if trimmed[0] == '"' {
		var text string
		if json.Unmarshal(trimmed, &text) == nil {
			return text
		}
	}
	if trimmed[0] == '[' {
		var parts []responsesContentPart
		if json.Unmarshal(trimmed, &parts) == nil {
			var texts []string
			for _, part := range parts {
				if part.Text != "" {
					texts = append(texts, part.Text)
				}
			}
			if len(texts) > 0 {
				return strings.Join(texts, "")
			}
		}
	}
	return string(trimmed)
}

// chatUsage is the chat-completions usage object in both the non-stream and
// stream (final chunk) shapes.
type chatUsage struct {
	PromptTokens     int `json:"prompt_tokens"`
	CompletionTokens int `json:"completion_tokens"`
	TotalTokens      int `json:"total_tokens"`
}

type chatToolCall struct {
	ID       string `json:"id"`
	Type     string `json:"type"`
	Function struct {
		Name      string          `json:"name"`
		Arguments json.RawMessage `json:"arguments"`
	} `json:"function"`
}

type chatCompletionPayload struct {
	Choices []struct {
		Message struct {
			Content   string         `json:"content"`
			ToolCalls []chatToolCall `json:"tool_calls"`
		} `json:"message"`
		FinishReason string `json:"finish_reason"`
	} `json:"choices"`
	Usage chatUsage `json:"usage"`
}

type responsesUsage struct {
	InputTokens  int `json:"input_tokens"`
	OutputTokens int `json:"output_tokens"`
	TotalTokens  int `json:"total_tokens"`
}

// responsesFromChat converts a non-streaming chat completion to the Responses
// response shape.
func responsesFromChat(body io.Reader, model string) map[string]any {
	raw, _ := io.ReadAll(io.LimitReader(body, 64<<20))
	var parsed chatCompletionPayload
	_ = json.Unmarshal(raw, &parsed)
	text := ""
	var calls []chatToolCall
	if len(parsed.Choices) > 0 {
		text = parsed.Choices[0].Message.Content
		calls = parsed.Choices[0].Message.ToolCalls
	}
	output, outputText := responsesOutput(text, calls)
	return responsesEnvelope(model, "resp_"+randomToken(), time.Now().Unix(), "completed",
		output, outputText, responsesUsageFromChat(parsed.Usage))
}

func responsesOutput(text string, calls []chatToolCall) ([]any, string) {
	output := make([]any, 0, len(calls)+1)
	if text != "" || len(calls) == 0 {
		output = append(output, responsesMessageItem("msg_"+randomToken(), text, "completed"))
	}
	for _, call := range calls {
		output = append(output, responsesFunctionCallItem(call, "completed"))
	}
	return output, text
}

func responsesMessageItem(id, text, status string) map[string]any {
	return map[string]any{
		"type": "message", "id": id, "role": "assistant", "status": status,
		"content": []any{map[string]any{
			"type": "output_text", "text": text, "annotations": []any{},
		}},
	}
}

func responsesEmptyMessageItem(id, status string) map[string]any {
	return map[string]any{
		"type": "message", "id": id, "role": "assistant", "status": status,
		"content": []any{},
	}
}

func responsesFunctionCallItem(call chatToolCall, status string) map[string]any {
	return map[string]any{
		"type": "function_call", "id": "fc_" + randomToken(),
		"call_id": call.ID, "name": call.Function.Name,
		"arguments": argumentsString(call.Function.Arguments), "status": status,
	}
}

func responsesEnvelope(model, id string, created int64, status string, output []any, text string, usage responsesUsage) map[string]any {
	if output == nil {
		output = []any{}
	}
	return map[string]any{
		"id": id, "object": "response", "created_at": created, "status": status,
		"model": model, "output": output, "output_text": text, "usage": usage,
		"incomplete_details": nil, "error": nil,
	}
}

func responsesUsageFromChat(usage chatUsage) responsesUsage {
	return responsesUsage{
		InputTokens: usage.PromptTokens, OutputTokens: usage.CompletionTokens,
		TotalTokens: usage.TotalTokens,
	}
}

type chatStreamToolCall struct {
	Index    int    `json:"index"`
	ID       string `json:"id"`
	Function struct {
		Name      string `json:"name"`
		Arguments string `json:"arguments"`
	} `json:"function"`
}

type chatStreamChunk struct {
	Choices []struct {
		Delta struct {
			Content   string               `json:"content"`
			ToolCalls []chatStreamToolCall `json:"tool_calls"`
		} `json:"delta"`
		FinishReason string `json:"finish_reason"`
	} `json:"choices"`
	Usage *chatUsage `json:"usage"`
}

type streamedToolCall struct {
	index     int
	id        string
	name      string
	arguments strings.Builder
}

// streamResponses translates the upstream chat-completions SSE stream into the
// Responses SSE vocabulary. Every event is written through the flushing writer,
// so Codex sees deltas as the model produces them.
func streamResponses(w *flushingWriter, body io.Reader, model string) {
	responseID := "resp_" + randomToken()
	messageID := "msg_" + randomToken()
	created := time.Now().Unix()
	emit := func(event string, payload map[string]any) {
		raw, err := json.Marshal(payload)
		if err != nil {
			return
		}
		_, _ = io.WriteString(w, "event: "+event+"\ndata: "+string(raw)+"\n\n")
	}
	base := func(status string, output []any) map[string]any {
		return responsesEnvelope(model, responseID, created, status, output, "", responsesUsage{})
	}
	emit("response.created", map[string]any{"type": "response.created", "response": base("in_progress", nil)})
	emit("response.in_progress", map[string]any{"type": "response.in_progress", "response": base("in_progress", nil)})

	var text strings.Builder
	textStarted := false
	usage := chatUsage{}
	toolCalls := map[int]*streamedToolCall{}
	// streamTermination records how the upstream stream ended so a truncated
	// response is reported as incomplete instead of completed: a mid-stream
	// network drop and a missing [DONE] sentinel both mean the client has a
	// partial answer it must not treat as final.
	sawDone := false
	finishReason := ""
	reader := bufio.NewReader(body)
	for {
		line, err := reader.ReadString('\n')
		if payload, ok := ssePayload(line); ok {
			if payload == "[DONE]" {
				sawDone = true
				break
			}
			var chunk chatStreamChunk
			if json.Unmarshal([]byte(payload), &chunk) == nil {
				if chunk.Usage != nil {
					usage = *chunk.Usage
				}
				for _, choice := range chunk.Choices {
					if choice.FinishReason != "" {
						finishReason = choice.FinishReason
					}
					if choice.Delta.Content != "" {
						if !textStarted {
							emit("response.output_item.added", map[string]any{
								"type": "response.output_item.added", "output_index": 0,
								"item": responsesEmptyMessageItem(messageID, "in_progress"),
							})
							emit("response.content_part.added", map[string]any{
								"type": "response.content_part.added", "item_id": messageID,
								"output_index": 0, "content_index": 0,
								"part": map[string]any{"type": "output_text", "text": "", "annotations": []any{}},
							})
							textStarted = true
						}
						text.WriteString(choice.Delta.Content)
						emit("response.output_text.delta", map[string]any{
							"type": "response.output_text.delta", "item_id": messageID,
							"output_index": 0, "content_index": 0,
							"delta": choice.Delta.Content, "logprobs": []any{},
						})
					}
					for _, toolCall := range choice.Delta.ToolCalls {
						entry := toolCalls[toolCall.Index]
						if entry == nil {
							entry = &streamedToolCall{index: toolCall.Index}
							toolCalls[toolCall.Index] = entry
						}
						if toolCall.ID != "" {
							entry.id = toolCall.ID
						}
						if toolCall.Function.Name != "" {
							entry.name = toolCall.Function.Name
						}
						entry.arguments.WriteString(toolCall.Function.Arguments)
					}
				}
			}
		}
		if err != nil {
			break
		}
	}

	// A stream that ended without a [DONE] sentinel or with a truncating finish
	// reason is reported incomplete, with the partial output still attached, so
	// a strict client can retry instead of committing the answer.
	status := "completed"
	if !sawDone || finishReason == "length" || finishReason == "max_tokens" {
		status = "incomplete"
	}
	incompleteReason := ""
	if status == "incomplete" {
		if finishReason == "length" || finishReason == "max_tokens" {
			incompleteReason = "max_output_tokens"
		} else {
			incompleteReason = "upstream_stream_truncated"
		}
	}
	closeText := func() {
		emit("response.content_part.done", map[string]any{
			"type": "response.content_part.done", "item_id": messageID,
			"output_index": 0, "content_index": 0,
			"part": map[string]any{"type": "output_text", "text": text.String(), "annotations": []any{}},
		})
		emit("response.output_text.done", map[string]any{
			"type": "response.output_text.done", "item_id": messageID,
			"output_index": 0, "content_index": 0, "text": text.String(), "logprobs": []any{},
		})
	}

	finalOutput := make([]any, 0, len(toolCalls)+1)
	if textStarted {
		item := responsesMessageItem(messageID, text.String(), responsesItemStatus(status))
		closeText()
		emit("response.output_item.done", map[string]any{
			"type": "response.output_item.done", "output_index": 0, "item": item,
		})
		finalOutput = append(finalOutput, item)
	} else if len(toolCalls) == 0 {
		// Keep the response shape even when a model answers with nothing.
		emit("response.output_item.added", map[string]any{
			"type": "response.output_item.added", "output_index": 0,
			"item": responsesEmptyMessageItem(messageID, "in_progress"),
		})
		emit("response.content_part.added", map[string]any{
			"type": "response.content_part.added", "item_id": messageID,
			"output_index": 0, "content_index": 0,
			"part": map[string]any{"type": "output_text", "text": "", "annotations": []any{}},
		})
		item := responsesMessageItem(messageID, "", "completed")
		emit("response.output_item.done", map[string]any{
			"type": "response.output_item.done", "output_index": 0, "item": item,
		})
		finalOutput = append(finalOutput, item)
	}
	indexes := make([]int, 0, len(toolCalls))
	for index := range toolCalls {
		indexes = append(indexes, index)
	}
	sort.Ints(indexes)
	for _, index := range indexes {
		call := toolCalls[index]
		itemID := "fc_" + randomToken()
		outputIndex := len(finalOutput)
		arguments := strings.TrimSpace(call.arguments.String())
		if arguments == "" {
			arguments = "{}"
		}
		// The arguments are streamed in chunks as they arrive, not once at the
		// end: Codex and other strict Responses clients render function-call
		// arguments from the delta events, and some refuse to render anything
		// without the terminal done event.
		emit("response.output_item.added", map[string]any{
			"type": "response.output_item.added", "output_index": outputIndex,
			"item": map[string]any{
				"type": "function_call", "id": itemID, "call_id": call.id,
				"name": call.name, "arguments": "", "status": "in_progress",
			},
		})
		emit("response.function_call_arguments.delta", map[string]any{
			"type": "response.function_call_arguments.delta", "item_id": itemID,
			"output_index": outputIndex, "delta": arguments,
		})
		emit("response.function_call_arguments.done", map[string]any{
			"type": "response.function_call_arguments.done", "item_id": itemID,
			"output_index": outputIndex, "arguments": arguments,
		})
		item := map[string]any{
			"type": "function_call", "id": itemID, "call_id": call.id,
			"name": call.name, "arguments": arguments, "status": "completed",
		}
		emit("response.output_item.done", map[string]any{
			"type": "response.output_item.done", "output_index": outputIndex, "item": item,
		})
		finalOutput = append(finalOutput, item)
	}
	final := responsesEnvelope(model, responseID, created, status, finalOutput, text.String(), responsesUsageFromChat(usage))
	if incompleteReason != "" {
		final["incomplete_details"] = map[string]any{"reason": incompleteReason}
	}
	emit("response.completed", map[string]any{"type": "response.completed", "response": final})
	_, _ = io.WriteString(w, "data: [DONE]\n\n")
}

func ssePayload(line string) (string, bool) {
	line = strings.TrimRight(line, "\r\n")
	if !strings.HasPrefix(line, "data:") {
		return "", false
	}
	return strings.TrimSpace(strings.TrimPrefix(line, "data:")), true
}

// writeResponsesFailure renders a shared chatFailure in the Responses envelope.
func writeResponsesFailure(w http.ResponseWriter, failure *chatFailure) {
	typ, code := failure.Type, failure.Code
	if typ == "" || code == "" {
		typ, code = responsesErrorForStatus(failure.Status)
	}
	writeResponsesError(w, failure.Status, failure.Message, typ, code, failure.RetryAfter)
}

// writeResponsesError writes the Responses error envelope; Retry-After is kept
// for 429s so clients back off through rotation.
func writeResponsesError(w http.ResponseWriter, status int, message, typ, code string, retryAfter time.Duration) {
	if seconds := retryAfterSeconds(retryAfter); seconds > 0 {
		w.Header().Set("Retry-After", strconv.Itoa(seconds))
	}
	writeJSON(w, status, map[string]any{"error": map[string]any{
		"message": message, "type": typ, "param": nil, "code": code,
	}})
}

func responsesErrorForStatus(status int) (string, string) {
	switch {
	case status == http.StatusTooManyRequests:
		return "rate_limit_error", "rate_limit_exceeded"
	case status == http.StatusPaymentRequired:
		return "insufficient_quota", "insufficient_quota"
	case status == http.StatusUnauthorized:
		return "invalid_request_error", "invalid_api_key"
	case status == http.StatusForbidden:
		return "permission_error", "permission_denied"
	case status == http.StatusNotFound:
		return "invalid_request_error", "model_not_found"
	case status == http.StatusRequestEntityTooLarge:
		return "invalid_request_error", "request_too_large"
	case status >= 500:
		return "server_error", "server_error"
	default:
		return "invalid_request_error", "invalid_request"
	}
}

// upstreamErrorMessage extracts a provider error message (OpenAI shape) and
// falls back to the raw body or the status.
func upstreamErrorMessage(resp *http.Response) string {
	raw := readAll(resp.Body)
	message := strings.TrimSpace(string(raw))
	var parsed struct {
		Error struct {
			Message string `json:"message"`
		} `json:"error"`
		Message string `json:"message"`
	}
	if err := json.Unmarshal(raw, &parsed); err == nil {
		if parsed.Error.Message != "" {
			message = parsed.Error.Message
		} else if parsed.Message != "" {
			message = parsed.Message
		}
	}
	if message == "" {
		message = fmt.Sprintf("upstream HTTP %d", resp.StatusCode)
	}
	return message
}

// randomToken returns the random suffix Responses ids use.
func randomToken() string {
	var buffer [12]byte
	if _, err := rand.Read(buffer[:]); err != nil {
		return strconv.FormatInt(time.Now().UnixNano(), 16)
	}
	return hex.EncodeToString(buffer[:])
}

// responsesItemStatus maps the response status onto an output item status.
func responsesItemStatus(status string) string {
	if status == "incomplete" {
		return "incomplete"
	}
	return "completed"
}
