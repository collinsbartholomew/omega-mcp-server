package autosvc

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"omega/internal/settings"
)

func claudeTestConfig(t *testing.T) Config {
	t.Helper()
	t.Setenv("NVIDIA_AGENT_1", "")
	cfg := testConfig(t)
	cfg.MCPEnabled = true
	dir := t.TempDir()
	cfg.Clients = settings.Clients{
		Claude: settings.ClaudeTarget{
			Enabled:         true,
			Path:            filepath.Join(dir, ".claude", "settings.json"),
			MCP:             true,
			OnlyIfInstalled: false,
		},
	}
	cfg.BridgeToken = "bridge-secret-token"
	cfg.BridgeBind = "127.0.0.1"
	cfg.BridgePort = 8091
	return cfg
}

func TestWriteClaudeConfig(t *testing.T) {
	cfg := claudeTestConfig(t)
	path := cfg.Clients.Claude.Path
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	foreign := `{"model":"opus-4.6","env":{"MY_VAR":"1"},"permissions":{"allow":["Bash"]}}`
	if err := os.WriteFile(path, []byte(foreign), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteClaudeConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	got := string(data)
	var doc struct {
		Model      string            `json:"model"`
		Env        map[string]string `json:"env"`
		McpServers map[string]struct {
			Command string   `json:"command"`
			Args    []string `json:"args"`
		} `json:"mcpServers"`
		Permissions map[string]any `json:"permissions"`
	}
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatal(err)
	}
	// Foreign top-level keys and the user's own env entries survive.
	if doc.Model != "opus-4.6" || doc.Permissions == nil {
		t.Errorf("foreign keys were dropped:\n%s", got)
	}
	if doc.Env["MY_VAR"] != "1" {
		t.Errorf("user env dropped: %v", doc.Env)
	}
	if doc.Env["ANTHROPIC_BASE_URL"] != "http://127.0.0.1:8091/v1" {
		t.Errorf("base url = %q, want the bridge", doc.Env["ANTHROPIC_BASE_URL"])
	}
	if doc.Env["ANTHROPIC_AUTH_TOKEN"] != "bridge-secret-token" {
		t.Errorf("auth token = %q", doc.Env["ANTHROPIC_AUTH_TOKEN"])
	}
	if doc.McpServers["omega"].Command == "" || len(doc.McpServers["omega"].Args) == 0 {
		t.Errorf("mcp registration missing: %v", doc.McpServers)
	}
	info, err := os.Stat(path)
	if err != nil {
		t.Fatal(err)
	}
	if info.Mode().Perm() != 0o600 {
		t.Errorf("perm = %v", info.Mode().Perm())
	}
	// Idempotent and the previous version is backed up.
	first := got
	if err := WriteClaudeConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	again, _ := os.ReadFile(path)
	if string(again) != first {
		t.Error("writer is not idempotent")
	}
	if _, err := os.Stat(path + ".bak"); err != nil {
		t.Error("backup missing after the first rewrite")
	}
	// A managed key is removed again when the account disappears.
	if err := os.WriteFile(path, []byte(`{"env":{"MY_VAR":"1","ANTHROPIC_AUTH_TOKEN":"stale"}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteClaudeConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	data, _ = os.ReadFile(path)
	if !strings.Contains(string(data), "MY_VAR") || !strings.Contains(string(data), "ANTHROPIC_AUTH_TOKEN") {
		t.Errorf("managed keys not refreshed:\n%s", data)
	}
	if strings.Contains(string(data), "stale") {
		t.Error("a stale managed value survived")
	}
}
