package bridge

import (
	"context"
	"os"
	"strings"
	"testing"

	"omega/internal/memory"
	"omega/internal/settings"
)

func TestMCPChatEnforcesModelScope(t *testing.T) {
	srv := New(Config{MCPModels: []string{"nvidia/*"}})
	srv.SetCatalog([]CatalogEntry{
		{ID: "nvidia/nemotron:free", Family: "nvidia", Model: "nemotron:free", Free: true},
		{ID: "tokenharbor/a:free", Family: "tokenharbor", Model: "a:free", Free: true},
	})

	// A model inside the scope is admitted: it fails only because there is no
	// upstream account to talk to, never because of the scope.
	_, _, err := srv.mcpChat(context.Background(), nil, MCPChatInput{Model: "nvidia/nemotron:free", Prompt: "hello"})
	if err != nil && strings.Contains(err.Error(), "scope") {
		t.Fatalf("in-scope model rejected by the MCP scope: %v", err)
	}

	// A model outside the scope is refused with a clear error naming the
	// scope, and no upstream call is attempted.
	_, _, err = srv.mcpChat(context.Background(), nil, MCPChatInput{Model: "tokenharbor/a:free", Prompt: "hello"})
	if err == nil {
		t.Fatal("out-of-scope model was accepted for MCP chat")
	}
	if !strings.Contains(err.Error(), "tokenharbor/a:free") {
		t.Fatalf("scope error does not name the model: %v", err)
	}
	if !strings.Contains(err.Error(), "nvidia/*") {
		t.Fatalf("scope error does not name the MCP scope: %v", err)
	}
}

func TestMemoryRootFallsBackToHome(t *testing.T) {
	srv := New(Config{Memory: memory.Config{}})
	root := srv.memoryRoot()
	if root == "" {
		t.Fatal("memory root is empty for a default configuration")
	}
	home, err := settings.ResolveHome(os.Getenv)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.HasPrefix(root, home) {
		t.Fatalf("memory root %q is not under the resolved home %q", root, home)
	}
}

func TestMemoryRootConfiguredDirWins(t *testing.T) {
	srv := New(Config{Memory: memory.Config{Dir: "/run/omega/memory"}})
	if got := srv.memoryRoot(); got != "/run/omega/memory" {
		t.Fatalf("configured memory dir did not win: got %q", got)
	}
}
