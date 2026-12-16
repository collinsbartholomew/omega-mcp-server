package autosvc

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"os"
	"os/signal"
	"strings"
	"syscall"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"omega/internal/bridge"
	"omega/internal/memory"
	"omega/internal/settings"
	"omega/internal/version"
)

func bridgeUsage() {
	fmt.Fprintln(os.Stderr, "usage: omega-auto-services bridge <run|mcp|models|limits>")
	fmt.Fprintln(os.Stderr, "  run     serve the OpenAI- and Gemini-compatible bridge over HTTP")
	fmt.Fprintln(os.Stderr, "  mcp     serve the bridge tools (and memory tools) over MCP stdio")
	fmt.Fprintln(os.Stderr, "  models  print the served model catalog as JSON")
	fmt.Fprintln(os.Stderr, "  limits  print per-account tier and limit state as JSON")
}

// bridgeConfig builds the bridge runtime configuration from the daemon config.
func bridgeConfig(cfg Config, logger *slog.Logger) bridge.Config {
	accounts := make([]bridge.Account, 0, len(cfg.Providers))
	for _, provider := range cfg.Providers {
		family := strings.ToLower(strings.TrimSuffix(provider.ID, digitsOf(provider.ID)))
		accounts = append(accounts, bridge.Account{
			ID:           provider.ID,
			Family:       family,
			BaseURL:      provider.ClientBaseURL,
			Key:          provider.Key,
			FreeSuffix:   provider.FreeSuffix,
			APIKeyHeader: provider.APIKeyHeader,
			ExtraHeaders: provider.ExtraHeaders,
		})
	}
	return bridge.Config{
		Bind: cfg.BridgeBind, Port: cfg.BridgePort, AuthToken: cfg.BridgeToken, AllowAnonymous: cfg.BridgeAllowAnonymous,
		Rotation: cfg.BridgeRotation, Cooldown: cfg.BridgeCooldown,
		ModelsPolicy: cfg.BridgeModelsPolicy, Accounts: accounts, StateDir: cfg.ProviderDir,
		Memory: memoryConfigFromSettings(cfg.Memory), Logger: logger,
		ToolOutputCap: cfg.MCPToolOutputCap,
		MCPModels:     append([]string(nil), cfg.MCPModels...),
	}
}

func digitsOf(id string) string {
	i := len(id)
	for i > 0 && id[i-1] >= '0' && id[i-1] <= '9' {
		i--
	}
	return id[i:]
}

func memoryConfigFromSettings(m settings.Memory) memory.Config {
	return memory.Config{
		Enabled: m.Enabled, Dir: m.Dir, Redact: m.Redact,
		AfterTurns: m.Compaction.AfterTurns, TokenPct: m.Compaction.TokenBudgetPct,
		TokenLimit: m.Compaction.TokenBudget, KeepTurns: m.Compaction.KeepTurns,
		ToolCap: m.Compaction.ToolOutputCap, Strategy: m.Compaction.Strategy, Model: m.Compaction.Model,
	}
}

// runBridgeCommand implements the `bridge` command group.
func runBridgeCommand(args []string, cfg Config, logger *slog.Logger) int {
	if len(args) == 0 {
		bridgeUsage()
		return 2
	}
	bridgeCfg := bridgeConfig(cfg, logger)
	server := bridge.New(bridgeCfg)

	switch args[0] {
	case "run":
		ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
		defer stop()
		if err := server.RefreshCatalog(ctx); err != nil {
			logger.Warn("initial catalog refresh failed", "error", err)
		}
		server.StartCatalogRefresher(ctx, time.Minute)
		logger.Info("bridge starting", "version", version.String(), "models", len(server.Catalog()))
		if err := server.Run(ctx); err != nil {
			logger.Error("bridge stopped", "error", err)
			return 1
		}
		return 0
	case "mcp":
		if !cfg.MCPEnabled {
			// The MCP surface is a config choice: when it is off the command
			// refuses to start, so a client launch can never resurrect it.
			fmt.Fprintln(os.Stderr, "omega MCP is disabled (mcp.enabled=false)")
			return 2
		}
		ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
		defer stop()
		if err := server.RefreshCatalog(ctx); err != nil {
			logger.Warn("initial catalog refresh failed", "error", err)
		}
		server.StartCatalogRefresher(ctx, time.Minute)
		if err := server.MCPServer().Run(ctx, &mcp.StdioTransport{}); err != nil {
			logger.Error("bridge MCP stopped", "error", err)
			return 1
		}
		return 0
	case "models":
		if err := server.RefreshCatalog(context.Background()); err != nil {
			logger.Error("catalog refresh failed", "error", err)
			return 1
		}
		out, _ := json.MarshalIndent(server.Catalog(), "", "  ")
		fmt.Println(string(out))
		return 0
	case "limits":
		if err := server.RefreshCatalog(context.Background()); err != nil {
			logger.Warn("catalog refresh failed", "error", err)
		}
		out, _ := json.MarshalIndent(accountLimits(cfg), "", "  ")
		fmt.Println(string(out))
		return 0
	case "help", "-h", "--help":
		bridgeUsage()
		return 0
	default:
		bridgeUsage()
		return 2
	}
}

func accountLimits(cfg Config) []map[string]any {
	var out []map[string]any
	for _, provider := range cfg.Providers {
		state := loadAccountState(cfg, provider)
		out = append(out, map[string]any{
			"provider": provider.ID, "tier": string(state.Tier), "plan": state.PlanName,
			"on_plan": state.OnPlan, "free_exhausted": state.FreeExhausted,
			"plan_exhausted": state.PlanExhausted, "used_pct": state.UsedPct,
			"limit_kind": state.LimitKind, "limit_until": state.LimitUntil,
			"reset_at": state.ResetAt, "checked_at": state.CheckedAt,
		})
	}
	return out
}

// startBridge runs the bridge alongside the daemon when enabled. It returns a
// cancel function so a settings reload can restart it with the new policy.
func startBridge(ctx context.Context, cfg Config, logger *slog.Logger) context.CancelFunc {
	if !cfg.BridgeEnabled {
		return func() {}
	}
	bridgeCtx, cancel := context.WithCancel(ctx)
	server := bridge.New(bridgeConfig(cfg, logger))
	// The catalog is built from the daemon's own persisted state files - local
	// reads, no provider traffic - and it is built BEFORE the listener binds,
	// because a bridge that answers "unknown model" for a model whose entry is
	// already on disk is worse than a bridge that binds a few milliseconds
	// later. The client-config writes and the project scan happen after this,
	// so neither extends the window the port is unavailable.
	if err := server.RefreshCatalog(bridgeCtx); err != nil {
		logger.Warn("bridge catalog refresh failed", "error", err)
	}
	server.StartCatalogRefresher(bridgeCtx, time.Minute)
	go func() {
		logger.Info("bridge started", "bind", cfg.BridgeBind, "port", cfg.BridgePort, "models", len(server.Catalog()))
		if err := server.Run(bridgeCtx); err != nil {
			logger.Error("bridge stopped", "error", err)
		}
	}()
	return cancel
}
