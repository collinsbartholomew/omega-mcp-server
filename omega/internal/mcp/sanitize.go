package mcp

// sanitize.go keeps this server from ever handing a client content that
// poisons its own session. A single NUL or other C0 control byte in a tool
// result makes a provider reject the whole request with 422 "input rejected by
// content safety screening", which kills every later turn of the session, and
// an unbounded result is what turns a session into a 40 MB history in the
// first place. Every tool result therefore goes through sanitizeToolResult:
// control bytes are stripped and the text is capped.

import (
	"context"
	"encoding/json"
	"strings"

	mcpsdk "github.com/modelcontextprotocol/go-sdk/mcp"
)

// DefaultToolOutputCap is the per-result text budget (characters). It matches
// the value that proved out in practice for agent sessions: generous enough
// for a real result, small enough that a session stays cheap.
const DefaultToolOutputCap = 30000

// SanitizeSending is the middleware applied to every outgoing JSON-RPC
// response. Tool results carry two representations: the structured payload
// and its JSON text. A control byte in the structured payload would be
// re-encoded as a \u00xx escape in the text, so the structured payload is
// cleaned first and the text re-encoded from it.
func SanitizeSending(cap int) mcpsdk.Middleware {
	if cap <= 0 {
		cap = DefaultToolOutputCap
	}
	return func(next mcpsdk.MethodHandler) mcpsdk.MethodHandler {
		return func(ctx context.Context, method string, req mcpsdk.Request) (mcpsdk.Result, error) {
			result, err := next(ctx, method, req)
			if err != nil || result == nil {
				return result, err
			}
			call, ok := result.(*mcpsdk.CallToolResult)
			if !ok || len(call.Content) == 0 {
				return result, nil
			}
			if call.StructuredContent != nil {
				call.StructuredContent = sanitizeValue(call.StructuredContent)
			}
			for i := range call.Content {
				switch content := call.Content[i].(type) {
				case *mcpsdk.TextContent:
					text := content.Text
					if call.StructuredContent != nil && i == 0 {
						// Re-encode from the cleaned payload so the escape
						// forms cannot survive.
						if encoded, err := json.Marshal(call.StructuredContent); err == nil {
							text = string(encoded)
						}
					}
					content.Text = SanitizeText(text, cap)
				}
			}
			return result, nil
		}
	}
}

// sanitizeValue walks a tool result payload and strips control bytes from
// every string it contains, leaving structure and numbers untouched.
func sanitizeValue(value any) any {
	switch typed := value.(type) {
	case string:
		return stripControls(typed)
	case map[string]any:
		for key, inner := range typed {
			typed[key] = sanitizeValue(inner)
		}
		return typed
	case []any:
		for i, inner := range typed {
			typed[i] = sanitizeValue(inner)
		}
		return typed
	default:
		return value
	}
}

// SanitizeText strips C0 control bytes (keeping tab, newline and carriage
// return) and caps the result, marking a truncation so the client knows the
// output is partial rather than ending mid-token.
func SanitizeText(text string, cap int) string {
	if cap <= 0 {
		cap = DefaultToolOutputCap
	}
	clean := stripControls(text)
	if len([]rune(clean)) <= cap {
		return clean
	}
	runes := []rune(clean)
	return string(runes[:cap]) + "\n...[output truncated at " + itoa(cap) + " characters]"
}

func stripControls(text string) string {
	if !strings.ContainsFunc(text, isControl) {
		return text
	}
	var b strings.Builder
	b.Grow(len(text))
	for _, r := range text {
		if isControl(r) {
			continue
		}
		b.WriteRune(r)
	}
	return b.String()
}

func isControl(r rune) bool {
	switch r {
	case '\t', '\n', '\r':
		return false
	}
	return r < 0x20 || r == 0x7f
}

func itoa(n int) string {
	out, _ := json.Marshal(n)
	return strings.Trim(string(out), `"`)
}
