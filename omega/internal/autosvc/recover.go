package autosvc

// recover.go implements the config-recovery path. The daemon rewrites the
// client configs (Crush rc, Codex, Claude, goose, pi, Zed, Hermes, Antigravity)
// on every sync, so those files stop working the moment the daemon is not
// running: they point at the local bridge, which is gone. A force-killed daemon
// (OOM kill, SIGKILL, a machine reboot mid-write) used to leave every agent on
// the machine unable to start until an operator noticed.
//
// `omega-auto-services recover` reverts every managed client config to the
// backup the writers keep (<file>.bak — the operator's own content from before
// the tool touched it) and turns the MCP off, so the user's tools work again
// immediately. The recovery is explicit (an operator, or the recovery unit,
// runs it) rather than happening on the next daemon start, because reverting
// the configs of a daemon that is merely restarting would break the working
// setup for nothing.

import (
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"strings"

	"omega/internal/settings"
)

// recoverTargets lists every client config the writers own, in the order they
// are reverted (most specific first so a failure names the file that matters).
func recoverTargets(cfg Config) []recoverTarget {
	targets := []recoverTarget{
		{Name: "crush rc", Path: cfg.Clients.Crush.Path},
		{Name: "codex config", Path: cfg.Clients.Codex.Path},
		{Name: "claude settings", Path: cfg.Clients.Claude.Path},
		{Name: "hermes config", Path: cfg.Clients.Hermes.Path},
		{Name: "hermes env", Path: cfg.Clients.Hermes.EnvPath},
		{Name: "antigravity mcp config", Path: cfg.Clients.Antigravity.Path},
		{Name: "antigravity settings", Path: cfg.Clients.Antigravity.SettingsPath},
		{Name: "zed settings", Path: cfg.ZedSettingsPath},
	}
	if agentDir := strings.TrimSpace(cfg.Clients.DeepAICode.Path); agentDir != "" {
		// An unconfigured agent directory must not resolve to "models.json"
		// in the working directory: a target with no path is not a target.
		targets = append(targets,
			recoverTarget{Name: "pi models", Path: filepath.Join(agentDir, "models.json")},
			recoverTarget{Name: "pi auth", Path: filepath.Join(agentDir, "auth.json")},
		)
	}
	return targets
}

// recoverTarget is one client file and the goose directory that holds many.
type recoverTarget struct {
	Name string
	Path string
}

// runRecoverCommand reverts every managed client config to its backup and
// turns the MCP off, so the operator's tools start again without the daemon.
func runRecoverCommand(args []string, logger *slog.Logger) int {
	cfg, err := DefaultConfig()
	if err != nil {
		logger.Error("configuration error", "error", err)
		return 2
	}
	dryRun := false
	for _, arg := range args {
		switch arg {
		case "--dry-run", "-n":
			dryRun = true
		case "--help", "-h":
			fmt.Println("usage: omega-auto-services recover [--dry-run]")
			fmt.Println()
			fmt.Println("Reverts every managed client config to the backup taken before the tool")
			fmt.Println("wrote it, and turns the MCP off, so the user's tools work without the")
			fmt.Println("daemon running. Run this after a force-kill (OOM, SIGKILL, power loss).")
			return 0
		}
	}
	reverted, kept, err := recoverConfigs(cfg, dryRun, logger)
	if err != nil {
		logger.Error("recovery failed", "error", err)
		return 1
	}
	// Turning the MCP off is what makes the reverted configs inert: with it on,
	// the next daemon start re-registers the omega entry in every client.
	if !dryRun {
		if err := disableMCP(cfg, logger); err != nil {
			logger.Error("could not turn the MCP off", "error", err)
			return 1
		}
		logger.Info("mcp disabled; run `omega-auto-services recover --undo` semantics by setting mcp.enabled=true again")
	}
	if dryRun {
		logger.Info("dry run", "would_revert", reverted, "unchanged", kept)
		return 0
	}
	logger.Info("recovery complete", "reverted", reverted, "unchanged", kept)
	return 0
}

// recoverConfigs restores every managed config from its backup. A file with no
// backup was never written by the tool (or the operator has not run a sync yet)
// and is counted as unchanged rather than deleted: an agent's own config is
// never destroyed by a recovery.
func recoverConfigs(cfg Config, dryRun bool, logger *slog.Logger) (reverted, kept int, err error) {
	targets := append(recoverTargets(cfg), gooseRecoverTargets(cfg)...)
	for _, target := range targets {
		if strings.TrimSpace(target.Path) == "" {
			continue
		}
		backup := target.Path + ".bak"
		backupContent, readErr := os.ReadFile(backup)
		if readErr != nil {
			kept++
			continue
		}
		current, _ := os.ReadFile(target.Path)
		if string(current) == string(backupContent) {
			kept++
			continue
		}
		if dryRun {
			logger.Info("would revert", "file", target.Path, "from", backup)
			reverted++
			continue
		}
		if err := atomicWrite(target.Path, backupContent, 0o600); err != nil {
			return reverted, kept, fmt.Errorf("reverting %s: %w", target.Path, err)
		}
		logger.Info("reverted", "file", target.Path, "from", backup)
		reverted++
	}
	return reverted, kept, nil
}

// gooseRecoverTargets adds the goose custom-provider files, which are one file
// per account inside the goose directory.
func gooseRecoverTargets(cfg Config) []recoverTarget {
	dir := strings.TrimSpace(cfg.Clients.Goose.Dir)
	if dir == "" {
		return nil
	}
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil
	}
	var targets []recoverTarget
	for _, entry := range entries {
		if entry.IsDir() || !strings.HasSuffix(entry.Name(), ".json") {
			continue
		}
		targets = append(targets, recoverTarget{
			Name: "goose provider " + strings.TrimSuffix(entry.Name(), ".json"),
			Path: filepath.Join(dir, entry.Name()),
		})
	}
	return targets
}

// disableMCP turns the MCP off in the settings file so a restarted daemon does
// not immediately re-register the omega entry in every client. The value is
// written through the settings package so the file keeps its shape.
func disableMCP(cfg Config, logger *slog.Logger) error {
	settingsObj, err := settings.Load(cfg.SettingsPath, defaultLookup())
	if err != nil {
		return err
	}
	if !settingsObj.MCP.Enabled {
		logger.Info("mcp already off")
		return nil
	}
	settingsObj.MCP.Enabled = false
	if err := settings.Save(cfg.SettingsPath, settingsObj); err != nil {
		return err
	}
	logger.Info("mcp disabled in the settings file")
	return nil
}
