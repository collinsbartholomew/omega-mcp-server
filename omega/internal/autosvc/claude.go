package autosvc

// claude.go writes the Claude Code configuration. Claude Code has no custom
// OpenAI-compatible provider table: the only supported way to point it at a
// non-Anthropic endpoint is the ANTHROPIC_BASE_URL / ANTHROPIC_AUTH_TOKEN
// pair (through settings.json's env block). The bridge serves the Anthropic
// Messages API and rotates the managed accounts behind it, so this writer
// only has to point Claude Code there.
//
// The config is a merge: foreign keys survive, only the omega-owned env keys
// and the mcpServers.omega entry are managed, the file is rewritten atomically
// with a backup, and the only credential written is the bridge token (the
// managed accounts' keys never leave the environment).

import (
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"strings"
)

// claudeManagedEnvKeys are the env keys this writer owns in ~/.claude/settings.json.
var claudeManagedEnvKeys = []string{"ANTHROPIC_BASE_URL", "ANTHROPIC_AUTH_TOKEN"}

// WriteClaudeConfig merges the omega block into $CLAUDE_CONFIG_DIR/settings.json.
func WriteClaudeConfig(cfg Config, logger *slog.Logger) error {
	target := cfg.Clients.Claude
	if !target.Enabled || !clientInstalled(target.Path, target.OnlyIfInstalled) {
		return nil
	}
	if strings.TrimSpace(target.Path) == "" {
		return errors.New("claude settings path is not configured")
	}
	baseURL := strings.TrimSpace(cfg.Clients.Claude.BaseURL)
	if baseURL == "" {
		baseURL = codexBridgeBaseURL(cfg)
	}
	existing, err := os.ReadFile(target.Path)
	if err != nil && !errors.Is(err, os.ErrNotExist) {
		return err
	}
	doc := map[string]json.RawMessage{}
	if len(strings.TrimSpace(string(existing))) > 0 {
		if err := json.Unmarshal(existing, &doc); err != nil {
			return errors.New("existing claude settings are not valid JSON: " + err.Error())
		}
	}
	env := map[string]string{}
	// A non-object env block is the user's own shape; replacing it would
	// destroy their environment settings, so the writer refuses instead.
	if raw, ok := doc["env"]; ok && len(strings.TrimSpace(string(raw))) > 0 {
		var current map[string]string
		if err := json.Unmarshal(raw, &current); err != nil {
			return fmt.Errorf("claude settings have a non-object env section; remove or fix it and run again")
		}
		env = current
	}
	for _, key := range claudeManagedEnvKeys {
		delete(env, key)
	}
	env["ANTHROPIC_BASE_URL"] = strings.TrimRight(baseURL, "/")
	if cfg.BridgeToken != "" {
		// The bridge token is the only credential Claude Code needs; the
		// managed account keys stay in the environment on the daemon side.
		env["ANTHROPIC_AUTH_TOKEN"] = cfg.BridgeToken
	}
	encoded, err := json.Marshal(env)
	if err != nil {
		return err
	}
	doc["env"] = encoded

	// The bridge also speaks MCP: register omega when the MCP surface is on.
	// mcp.enabled=false (the global switch) turns every writer off, so a
	// config-population-only install carries no MCP entries at all.
	if cfg.Clients.Claude.MCP && cfg.MCPEnabled {
		servers := map[string]any{}
		if raw, ok := doc["mcpServers"]; ok {
			if err := json.Unmarshal(raw, &servers); err != nil {
				return errors.New("existing mcpServers is not a JSON object: " + err.Error())
			}
		}
		mcpCommand := "omega-auto-services"
		if exe, err := os.Executable(); err == nil && exe != "" {
			mcpCommand = exe
		}
		servers["omega"] = map[string]any{
			"command": mcpCommand,
			"args":    []string{"bridge", "mcp"},
		}
		encodedServers, err := json.Marshal(servers)
		if err != nil {
			return err
		}
		doc["mcpServers"] = encodedServers
	}
	out, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return err
	}
	return backupAndWrite(target.Path, append(out, '\n'), logger)
}
