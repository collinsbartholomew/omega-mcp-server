package bridge

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"

	mcpsdk "github.com/modelcontextprotocol/go-sdk/mcp"
	omcp "omega/internal/mcp"
	"omega/internal/settings"
)

// MCPServer builds the stdio/HTTP MCP server exposing the bridge: model catalog,
// chat through the rotating accounts, live limits, and the memory tools.
func (s *Server) MCPServer() *mcpsdk.Server {
	// The instructions travel inside the initialize handshake, so the client
	// can put them in its system prompt: a discipline the agent is never told
	// about is a discipline it never follows.
	srv := mcpsdk.NewServer(&mcpsdk.Implementation{Name: "omega-bridge", Version: "1.0.0"},
		&mcpsdk.ServerOptions{Instructions: omcp.InstructionsFor(s.memoryRoot(), s.cfg.Memory)})
	mcpsdk.AddTool(srv, &mcpsdk.Tool{
		Name:        "list_models",
		Description: "List every model the bridge can serve, with free/pro markers and context size",
	}, s.mcpListModels)
	mcpsdk.AddTool(srv, &mcpsdk.Tool{
		Name:        "chat",
		Description: "Run one chat completion through the rotating provider accounts",
	}, s.mcpChat)
	mcpsdk.AddTool(srv, &mcpsdk.Tool{
		Name:        "limits_status",
		Description: "Report per-account tier and active provider limits used for rotation",
	}, s.mcpLimits)
	// Bridge tool results are capped and control-byte-free exactly like the
	// media-mcp server's: one unbounded or NUL-poisoned result 422s the whole
	// client session.
	srv.AddSendingMiddleware(omcp.SanitizeSending(s.cfg.ToolOutputCap))
	omcp.RegisterMemoryTools(srv, s.memoryRoot(), s.cfg.Memory)
	return srv
}

// defaultMemoryDir is the ledger directory under the operator's home used
// when memory.dir is not configured: the memory tools always have a root,
// never the client process's cwd (stdio agents launch us with no cwd set).
const defaultMemoryDir = ".local/state/omega/memory"

// memoryRoot resolves where the ledger lives for this deployment: the
// configured memory dir wins, then a directory under the resolved settings
// home. Never the client process's cwd (stdio agents launch us with no cwd set).
func (s *Server) memoryRoot() string {
	if dir := strings.TrimSpace(s.cfg.Memory.Dir); dir != "" {
		return dir
	}
	home, err := settings.ResolveHome(os.Getenv)
	if err != nil {
		return ""
	}
	return filepath.Join(home, defaultMemoryDir)
}

type MCPListModelsOutput struct {
	Models []CatalogEntry `json:"models"`
}

func (s *Server) mcpListModels(ctx context.Context, req *mcpsdk.CallToolRequest, input struct{}) (*mcpsdk.CallToolResult, MCPListModelsOutput, error) {
	// The operator scopes the MCP surface per model (settings.mcp.models,
	// family/* admits a whole family); empty means everything available.
	return nil, MCPListModelsOutput{Models: s.CatalogFor(s.modelScope())}, nil
}

func (s *Server) modelScope() []string {
	return s.cfg.MCPModels
}

// resolveInScope resolves a model id against the operator-scoped catalog
// (the same scope list_models serves), so a client scoped to a subset of
// models can never chat a model outside it through the MCP server. It
// mirrors resolve's matching over CatalogFor(scope) instead of the whole
// catalog.
func (s *Server) resolveInScope(id string) (CatalogEntry, string, bool) {
	return resolveEntry(s.CatalogFor(s.modelScope()), id)
}

// resolveEntry matches id over catalog exactly like resolve: full id, bare
// model id, then the model part after the family separator. First hit wins.
func resolveEntry(catalog []CatalogEntry, id string) (CatalogEntry, string, bool) {
	for _, entry := range catalog {
		if entry.ID == id {
			return entry, entry.Model, true
		}
	}
	for _, entry := range catalog {
		if entry.Model == id {
			return entry, entry.Model, true
		}
		if slash := strings.Index(entry.ID, "/"); slash >= 0 && entry.ID[slash+1:] == id {
			return entry, entry.Model, true
		}
	}
	return CatalogEntry{}, "", false
}

type MCPChatInput struct {
	Model       string  `json:"model" jsonschema:"Model id as returned by list_models (family/model)"`
	System      string  `json:"system,omitempty"`
	Prompt      string  `json:"prompt"`
	MaxTokens   int     `json:"max_tokens,omitempty"`
	Temperature float64 `json:"temperature,omitempty"`
}

type MCPChatOutput struct {
	Text     string `json:"text"`
	Provider string `json:"provider"`
	Model    string `json:"model"`
}

func (s *Server) mcpChat(ctx context.Context, req *mcpsdk.CallToolRequest, input MCPChatInput) (*mcpsdk.CallToolResult, MCPChatOutput, error) {
	if input.Prompt == "" {
		return nil, MCPChatOutput{}, fmt.Errorf("prompt is required")
	}
	entry, bare, ok := s.resolveInScope(input.Model)
	if !ok {
		return nil, MCPChatOutput{}, fmt.Errorf("model %q is outside the MCP model scope %v", input.Model, s.modelScope())
	}
	messages := []map[string]string{}
	if input.System != "" {
		messages = append(messages, map[string]string{"role": "system", "content": input.System})
	}
	messages = append(messages, map[string]string{"role": "user", "content": input.Prompt})
	payload := map[string]any{"model": bare, "messages": messages, "stream": false}
	if input.MaxTokens > 0 {
		payload["max_tokens"] = input.MaxTokens
	}
	if input.Temperature > 0 {
		payload["temperature"] = input.Temperature
	}
	body, err := json.Marshal(payload)
	if err != nil {
		return nil, MCPChatOutput{}, err
	}
	// MCP chat is always non-streaming, so it gets the bounded upstream context.
	ctx, cancel := upstreamContext(ctx, false)
	defer cancel()
	resp, accountID, err := s.forward(ctx, entry.Family, bare, entry.Free, "/chat/completions", body, nil)
	if err != nil {
		return nil, MCPChatOutput{}, err
	}
	defer func() { _ = resp.Body.Close() }()
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		s.noteFailure(accountID, resp.StatusCode, retryAfterFrom(resp))
		return nil, MCPChatOutput{}, fmt.Errorf("upstream HTTP %d", resp.StatusCode)
	}
	s.noteSuccess(accountID)
	data, _ := io.ReadAll(io.LimitReader(resp.Body, 16<<20))
	var parsed struct {
		Choices []struct {
			Message struct {
				Content string `json:"content"`
			} `json:"message"`
		} `json:"choices"`
	}
	_ = json.Unmarshal(data, &parsed)
	text := ""
	if len(parsed.Choices) > 0 {
		text = parsed.Choices[0].Message.Content
	}
	return nil, MCPChatOutput{Text: text, Provider: accountID, Model: bare}, nil
}

type MCPLimitsOutput struct {
	Accounts []map[string]any `json:"accounts"`
}

func (s *Server) mcpLimits(ctx context.Context, req *mcpsdk.CallToolRequest, input struct{}) (*mcpsdk.CallToolResult, MCPLimitsOutput, error) {
	seen := map[string]bool{}
	var accounts []map[string]any
	for _, list := range s.accounts {
		for _, account := range list {
			if seen[account.account.ID] {
				continue
			}
			seen[account.account.ID] = true
			state := s.loadAccountState(account.account.ID)
			accounts = append(accounts, map[string]any{
				"provider": account.account.ID, "tier": state.Tier,
				"plan": state.PlanName, "on_plan": state.OnPlan,
				"free_exhausted": state.FreeExhausted,
				"plan_exhausted": state.PlanExhausted,
				"used_pct":       state.UsedPct,
				"reset_at":       stringifyTime(state.ResetAt),
				"limit_kind":     state.LimitKind, "limit_until": stringifyTime(state.LimitUntil),
			})
		}
	}
	return nil, MCPLimitsOutput{Accounts: accounts}, nil
}
