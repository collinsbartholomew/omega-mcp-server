package autosvc

// agents.go implements `omega-auto-services agents`: the permanent roster of
// named agents the tool dispatches to, and their live state. An agent is a
// stable identity that pins one account and one model, so a piece of work
// always runs on the same key (and spends the same quota) instead of whichever
// account the rotation happens to pick — which is what keeps a burst of quick
// tasks from consuming the accounts the heavy work depends on.

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"log/slog"
	"net/http"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"

	"omega/internal/bridge"
	"omega/internal/settings"
)

// agentsUsage is printed for an empty or malformed agents invocation.
const agentsUsage = `usage: omega-auto-services agents [list] [--json]
       omega-auto-services agents run <name> -- <prompt words...>

list (the default) shows the registered roster with each agent's account,
model and whether that account can serve the model right now. run sends one
turn through the named agent and prints the reply.`

// runAgentsCommand implements the agents command.
func runAgentsCommand(args []string, logger *slog.Logger) int {
	cfg, err := DefaultConfig()
	if err != nil {
		logger.Error("configuration error", "error", err)
		return 2
	}
	if len(args) > 0 && args[0] == "run" {
		if len(args) < 3 || args[2] != "--" {
			fmt.Fprintln(os.Stderr, agentsUsage)
			return 2
		}
		return runAgentTurn(cfg, args[1], strings.Join(args[3:], " "))
	}
	if len(args) > 0 && args[0] != "list" && args[0] != "--json" {
		fmt.Fprintln(os.Stderr, agentsUsage)
		return 2
	}
	asJSON := false
	for _, arg := range args {
		if arg == "--json" {
			asJSON = true
		}
	}
	return listAgents(cfg, asJSON, logger)
}

// listAgents prints the roster with each agent's live eligibility.
func listAgents(cfg Config, asJSON bool, logger *slog.Logger) int {
	settingsObj, err := settings.Load(cfg.SettingsPath, defaultLookup())
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	persistent := settingsObj.Agents.Persistent
	if len(persistent) == 0 {
		fmt.Println("no persistent agents registered; add agents.persistent entries to the settings file")
		return 0
	}
	catalog := agentCatalog(cfg, logger)
	rows := make([]map[string]any, 0, len(persistent))
	for _, agent := range persistent {
		tier := strings.TrimSpace(agent.Tier)
		if tier == "" {
			tier = "primary"
		}
		state := "no catalog (the bridge is not running)"
		if catalog != nil {
			state = agentState(catalog, agent)
		}
		rows = append(rows, map[string]any{
			"name": agent.Name, "tier": tier, "purpose": agent.Purpose,
			"account": agent.Account, "model": agent.Model, "state": state,
		})
	}
	sort.Slice(rows, func(i, j int) bool { return rows[i]["name"].(string) < rows[j]["name"].(string) })
	if asJSON {
		encoded, err := json.MarshalIndent(rows, "", "  ")
		if err != nil {
			fmt.Fprintln(os.Stderr, err)
			return 1
		}
		fmt.Println(string(encoded))
		return 0
	}
	fmt.Printf("%-10s %-8s %-10s %-48s %s\n", "NAME", "TIER", "ACCOUNT", "MODEL", "STATE")
	for _, row := range rows {
		fmt.Printf("%-10s %-8s %-10s %-48s %s\n", row["name"], row["tier"], row["account"], row["model"], row["state"])
	}
	return 0
}

// agentCatalog loads the served catalog so the roster can report live state.
// It returns nil when no catalog is available (no settings, no state dir), and
// the caller then reports the agent without a state rather than failing.
func agentCatalog(cfg Config, logger *slog.Logger) []bridge.CatalogEntry {
	if strings.TrimSpace(cfg.SettingsPath) == "" || cfg.ProviderDir == "" {
		return nil
	}
	settingsObj, err := settings.Load(cfg.SettingsPath, defaultLookup())
	if err != nil {
		return nil
	}
	reloaded := configFromSettings(settingsObj, defaultLookup(), cfg.SettingsPath)
	bridgeCfg := bridgeConfig(reloaded, logger)
	server := bridge.New(bridgeCfg)
	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	defer cancel()
	if err := server.RefreshCatalog(ctx); err != nil {
		return nil
	}
	return server.Catalog()
}

// agentState reports whether the agent's account can serve its model now. The
// model is matched by its bare id within the agent's family, because the served
// catalog qualifies ids by family ("nvidia/<model>") while an agent names an

// bareModelID strips the account prefix and then the family prefix from a
// model id, leaving the id exactly as the served catalog carries it: NVIDIA's
// own ids keep their org segment ("stepfun-ai/step-5-preview"), so only the
// qualifier the tool adds is removed.
func bareModelID(model, account string) string {
	if account != "" {
		model = strings.TrimPrefix(model, account+"/")
		model = strings.TrimPrefix(model, agentFamily(account)+"/")
	}
	return model
}

// agentState reports whether the agent's account can serve its model now. The
// model is matched by its bare id within the agent's family, because the served
// catalog qualifies ids by family ("nvidia/<model>") while an agent names an
// account ("nvidia1") that belongs to that family.
func agentState(catalog []bridge.CatalogEntry, agent settings.PersistentAgent) string {
	bare := bareModelID(agent.Model, agent.Account)
	family := agentFamily(agent.Account)
	if family == "" {
		// An agent without an account accepts whatever the rotation picks.
		for _, entry := range catalog {
			if entry.Model == bare {
				return "ready"
			}
		}
		return "model not in the served catalog"
	}
	for _, entry := range catalog {
		if entry.Model == bare && strings.HasPrefix(entry.ID, family+"/") {
			return "ready"
		}
	}
	return "model not in the served catalog"
}

// agentFamily strips the trailing digits from an account id, the same way the
// bridge derives a family from it.
func agentFamily(account string) string {
	trimmed := strings.TrimRight(account, "0123456789")
	if trimmed == account {
		return ""
	}
	return strings.ToLower(trimmed)
}

// runAgentTurn sends one turn through the named agent and prints the reply.
// The agent's account and model are sent as-is so the bridge routes the turn
// to exactly that key.
func runAgentTurn(cfg Config, name, prompt string) int {
	settingsObj, err := settings.Load(cfg.SettingsPath, defaultLookup())
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	var agent *settings.PersistentAgent
	for i := range settingsObj.Agents.Persistent {
		if settingsObj.Agents.Persistent[i].Name == name {
			agent = &settingsObj.Agents.Persistent[i]
			break
		}
	}
	if agent == nil {
		fmt.Fprintf(os.Stderr, "unknown agent %q; run `omega-auto-services agents` for the roster\n", name)
		return 2
	}
	if strings.TrimSpace(prompt) == "" {
		fmt.Fprintln(os.Stderr, "a prompt is required")
		return 2
	}
	token := strings.TrimSpace(cfg.BridgeToken)
	if token == "" {
		fmt.Fprintln(os.Stderr, "the bridge has no auth token configured")
		return 1
	}
	base := cfg.BridgeBind
	if base == "" {
		base = "127.0.0.1"
	}
	port := cfg.BridgePort
	if port == 0 {
		port = 8091
	}
	model := agent.Model
	if agent.Account != "" && !strings.HasPrefix(model, agent.Account+"/") {
		model = agent.Account + "/" + model
	}
	body, err := json.Marshal(map[string]any{
		"model":      model,
		"max_tokens": 2048,
		"messages":   []map[string]string{{"role": "user", "content": prompt}},
	})
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	url := fmt.Sprintf("http://%s:%d/v1/chat/completions", base, port)
	request, err := http.NewRequest(http.MethodPost, url, bytes.NewReader(body))
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	request.Header.Set("Authorization", "Bearer "+token)
	request.Header.Set("Content-Type", "application/json")
	response, err := http.DefaultClient.Do(request)
	if err != nil {
		fmt.Fprintf(os.Stderr, "the turn failed: %v\n", err)
		return 1
	}
	defer response.Body.Close()
	payload, err := io.ReadAll(response.Body)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	if response.StatusCode < 200 || response.StatusCode >= 300 {
		fmt.Fprintf(os.Stderr, "the turn was refused (%d): %s\n", response.StatusCode, strings.TrimSpace(string(payload)))
		return 1
	}
	var parsed struct {
		Choices []struct {
			Message struct {
				Content string `json:"content"`
			} `json:"message"`
		} `json:"choices"`
	}
	if err := json.Unmarshal(payload, &parsed); err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	if len(parsed.Choices) == 0 {
		fmt.Fprintln(os.Stderr, "the provider answered without a message")
		return 1
	}
	fmt.Println(parsed.Choices[0].Message.Content)
	return 0
}

// agentStateDir is where the roster's per-agent ledger would live if it needs
// one later; named here so the path is decided once.
func agentStateDir(cfg Config) string {
	return filepath.Join(cfg.StateDir, "agents")
}
