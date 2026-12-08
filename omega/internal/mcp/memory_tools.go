package mcp

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"

	mcpsdk "github.com/modelcontextprotocol/go-sdk/mcp"
	"omega/internal/memory"
)

// MemoryTools exposes the context-management store to any MCP client: the
// hidden PROGRESS.md ledger, the compaction checkpoint and search.
type MemoryTools struct {
	root    string
	cfg     memory.Config
	mu      sync.Mutex
	stores  map[string]*memory.Store
	enabled bool
}

// NewMemoryTools builds the tool set for a workspace root and policy.
func NewMemoryTools(root string, cfg memory.Config) *MemoryTools {
	if root == "" {
		root, _ = os.Getwd()
	}
	return &MemoryTools{root: root, cfg: cfg, stores: map[string]*memory.Store{}, enabled: cfg.Enabled}
}

// RegisterMemoryTools adds the memory tools to an MCP server.
func RegisterMemoryTools(server *mcpsdk.Server, root string, cfg memory.Config) {
	tools := NewMemoryTools(root, cfg)
	if !tools.enabled {
		return
	}
	mcpsdk.AddTool(server, &mcpsdk.Tool{
		Name:        "memory_instructions",
		Description: "Return the memory discipline block to follow (read/append/compact PROGRESS)",
	}, tools.Instructions)
	mcpsdk.AddTool(server, &mcpsdk.Tool{
		Name:        "progress_read",
		Description: "Read the hidden PROGRESS.md ledger, or one section of it",
	}, tools.Read)
	mcpsdk.AddTool(server, &mcpsdk.Tool{
		Name:        "progress_append",
		Description: "Append a one-line entry to the PROGRESS.md ledger (section: goal, plan, decisions, facts, questions, files, commands, errors)",
	}, tools.Append)
	mcpsdk.AddTool(server, &mcpsdk.Tool{
		Name:        "progress_update",
		Description: "Update an existing PROGRESS.md entry in place by its stable id (D3, F7, CP2, ...)",
	}, tools.Update)
	mcpsdk.AddTool(server, &mcpsdk.Tool{
		Name:        "progress_set_goal",
		Description: "Set or replace the Goal section of PROGRESS.md",
	}, tools.SetGoal)
	mcpsdk.AddTool(server, &mcpsdk.Tool{
		Name:        "context_compact",
		Description: "Persist a structured compaction checkpoint (decisions, facts, questions, errors, files) and return the compact digest to continue with",
	}, tools.Compact)
	mcpsdk.AddTool(server, &mcpsdk.Tool{
		Name:        "memory_search",
		Description: "Search PROGRESS.md and every checkpoint for content that was compacted away",
	}, tools.Search)
	mcpsdk.AddTool(server, &mcpsdk.Tool{
		Name:        "context_status",
		Description: "Report turn/token counts and whether compaction is due now",
	}, tools.Status)
}

func (t *MemoryTools) store(session string) (*memory.Store, error) {
	if session == "" {
		session = "default"
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	if existing, ok := t.stores[session]; ok {
		return existing, nil
	}
	store, err := memory.Open(t.root, session, t.cfg)
	if err != nil {
		return nil, err
	}
	t.stores[session] = store
	return store, nil
}

type MemorySessionInput struct {
	Session string `json:"session,omitempty" jsonschema:"Session id; one ledger per session (default: default)"`
}

type MemoryInstructionsOutput struct {
	Instructions string `json:"instructions"`
}

func (t *MemoryTools) Instructions(ctx context.Context, req *mcpsdk.CallToolRequest, input struct{}) (*mcpsdk.CallToolResult, MemoryInstructionsOutput, error) {
	return nil, MemoryInstructionsOutput{Instructions: memory.Instructions}, nil
}

type ProgressReadInput struct {
	MemorySessionInput
	Section    string `json:"section,omitempty" jsonschema:"Optional section: goal, plan, decisions, facts, questions, files, commands, errors"`
	DigestOnly bool   `json:"digest_only,omitempty" jsonschema:"Return only the compact digest instead of the full ledger"`
}

type ProgressReadOutput struct {
	Content string `json:"content"`
	Digest  string `json:"digest"`
	Path    string `json:"path"`
}

func (t *MemoryTools) Read(ctx context.Context, req *mcpsdk.CallToolRequest, input ProgressReadInput) (*mcpsdk.CallToolResult, ProgressReadOutput, error) {
	store, err := t.store(input.Session)
	if err != nil {
		return nil, ProgressReadOutput{}, err
	}
	digest := store.Digest()
	if input.DigestOnly {
		return nil, ProgressReadOutput{Digest: digest, Path: store.LedgerPath()}, nil
	}
	content, err := store.Read(input.Section)
	if err != nil {
		return nil, ProgressReadOutput{}, err
	}
	return nil, ProgressReadOutput{Content: content, Digest: digest, Path: store.LedgerPath()}, nil
}

type ProgressAppendInput struct {
	MemorySessionInput
	Section string `json:"section" jsonschema:"Section to append to"`
	Entry   string `json:"entry" jsonschema:"One-line entry (ids are assigned automatically)"`
}

type ProgressAppendOutput struct {
	ID   string `json:"id,omitempty"`
	Path string `json:"path"`
}

func (t *MemoryTools) Append(ctx context.Context, req *mcpsdk.CallToolRequest, input ProgressAppendInput) (*mcpsdk.CallToolResult, ProgressAppendOutput, error) {
	store, err := t.store(input.Session)
	if err != nil {
		return nil, ProgressAppendOutput{}, err
	}
	id, err := store.Append(input.Section, input.Entry)
	if err != nil {
		return nil, ProgressAppendOutput{}, err
	}
	return nil, ProgressAppendOutput{ID: id, Path: store.LedgerPath()}, nil
}

type ProgressUpdateInput struct {
	MemorySessionInput
	Section string `json:"section" jsonschema:"Section holding the entry: decisions, facts, questions, errors, files, commands, plan"`
	ID      string `json:"id" jsonschema:"Stable entry id such as D3 or CP2"`
	Text    string `json:"text" jsonschema:"Replacement text (the id is preserved)"`
}

type ProgressUpdateOutput struct {
	Updated bool   `json:"updated"`
	Path    string `json:"path"`
}

func (t *MemoryTools) Update(ctx context.Context, req *mcpsdk.CallToolRequest, input ProgressUpdateInput) (*mcpsdk.CallToolResult, ProgressUpdateOutput, error) {
	store, err := t.store(input.Session)
	if err != nil {
		return nil, ProgressUpdateOutput{}, err
	}
	updated, err := store.Update(input.Section, input.ID, input.Text)
	if err != nil {
		return nil, ProgressUpdateOutput{}, err
	}
	return nil, ProgressUpdateOutput{Updated: updated, Path: store.LedgerPath()}, nil
}

type SetGoalInput struct {
	MemorySessionInput
	Goal string `json:"goal"`
}

type SetGoalOutput struct {
	Path string `json:"path"`
}

func (t *MemoryTools) SetGoal(ctx context.Context, req *mcpsdk.CallToolRequest, input SetGoalInput) (*mcpsdk.CallToolResult, SetGoalOutput, error) {
	store, err := t.store(input.Session)
	if err != nil {
		return nil, SetGoalOutput{}, err
	}
	if err := store.SetGoal(input.Goal); err != nil {
		return nil, SetGoalOutput{}, err
	}
	return nil, SetGoalOutput{Path: store.LedgerPath()}, nil
}

type CompactInput struct {
	MemorySessionInput
	Summary         string   `json:"summary" jsonschema:"Short summary of the compacted span"`
	Goal            string   `json:"goal,omitempty"`
	Decisions       []string `json:"decisions,omitempty"`
	Facts           []string `json:"facts,omitempty"`
	Questions       []string `json:"questions,omitempty"`
	Errors          []string `json:"errors,omitempty"`
	Files           []string `json:"files,omitempty"`
	Commands        []string `json:"commands,omitempty"`
	Turns           int      `json:"turns,omitempty"`
	EstimatedTokens int      `json:"estimated_tokens,omitempty"`
	DroppedBytes    int64    `json:"dropped_bytes,omitempty"`
}

func (t *MemoryTools) Compact(ctx context.Context, req *mcpsdk.CallToolRequest, input CompactInput) (*mcpsdk.CallToolResult, memory.CompactResult, error) {
	store, err := t.store(input.Session)
	if err != nil {
		return nil, memory.CompactResult{}, err
	}
	result, err := store.Compact(memory.Checkpoint{
		Summary: input.Summary, Goal: input.Goal,
		Decisions: input.Decisions, Facts: input.Facts, Questions: input.Questions,
		Errors: input.Errors, Files: input.Files, Commands: input.Commands,
		Turns: input.Turns, EstTokens: input.EstimatedTokens, DroppedBytes: input.DroppedBytes,
	})
	if err != nil {
		return nil, memory.CompactResult{}, err
	}
	return nil, result, nil
}

type SearchInput struct {
	MemorySessionInput
	Query string `json:"query"`
	Limit int    `json:"limit,omitempty"`
}

type SearchOutput struct {
	Hits []memory.Hit `json:"hits"`
}

func (t *MemoryTools) Search(ctx context.Context, req *mcpsdk.CallToolRequest, input SearchInput) (*mcpsdk.CallToolResult, SearchOutput, error) {
	store, err := t.store(input.Session)
	if err != nil {
		return nil, SearchOutput{}, err
	}
	if input.Query == "" {
		return nil, SearchOutput{}, fmt.Errorf("query is required")
	}
	return nil, SearchOutput{Hits: store.Search(input.Query, input.Limit)}, nil
}

type StatusInput struct {
	MemorySessionInput
	Turns           int `json:"turns,omitempty"`
	EstimatedTokens int `json:"estimated_tokens,omitempty"`
	ContextWindow   int `json:"context_window,omitempty" jsonschema:"Optional model context window so the percentage trigger can be evaluated"`
}

type StatusOutput struct {
	Status memory.Status `json:"status"`
	Digest string        `json:"digest"`
}

func (t *MemoryTools) Status(ctx context.Context, req *mcpsdk.CallToolRequest, input StatusInput) (*mcpsdk.CallToolResult, StatusOutput, error) {
	store, err := t.store(input.Session)
	if err != nil {
		return nil, StatusOutput{}, err
	}
	return nil, StatusOutput{Status: store.Status(input.Turns, input.EstimatedTokens, input.ContextWindow), Digest: store.Digest()}, nil
}

// InstructionsFor renders the handshake block for one deployment: the generic
// discipline plus the concrete paths and numbers this install uses, because a
// block that does not name the ledger path or the session id is a block the
// agent cannot follow.
func InstructionsFor(root string, cfg memory.Config) string {
	ledger := "<workspace>/.omega/progress/PROGRESS-<session>.md"
	if strings.TrimSpace(root) != "" {
		ledger = filepath.Join(root, ".omega", "progress", "PROGRESS-<session>.md")
	}
	return fmt.Sprintf(`Memory discipline (Omega MCP):
- Your ledger for this workspace is %s. Start each session with progress_read, and report the session id the tools give you back.
- Append one line with progress_append after every milestone, decision, verified fact, failed approach or expensive command result; pick the section it belongs to (decisions, facts, questions, errors, files).
- Call context_status periodically; when it reports compaction due (or about every %d turns), call context_compact with a structured summary: decisions, facts, open questions, errors, files, turns and estimated_tokens from your own usage. Never drop decisions, open questions, goal changes or errors.
- Recover compacted-away detail with memory_search instead of re-reading large files.
- One line per entry, never store secrets, always report the session id in your replies.`,
		ledger, cfg.AfterTurns)
}
