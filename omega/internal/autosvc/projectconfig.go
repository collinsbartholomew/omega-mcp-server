package autosvc

// projectconfig.go gives every project that hosts a supported AI agent its own
// Omega configuration. A directory that contains an agent folder (.crush,
// .codex, .claude, .gemini, .hermes, .goose, .zed) is an agent workspace, and
// this module writes a hidden, protected project config into it:
//
//	<project>/.omega/project.json     0600, created and refreshed by the daemon
//	<project>/.omega/project.json.bak 0600, the previous version, always kept
//
// The directory is hidden (a dotfolder) so it never disturbs the project, and
// 0600 inside 0700 so it is not world-readable; the user can still edit it,
// and `omega-auto-services project restore <path>` puts the backup back.
//
// The generated file never carries a credential: it records the project, the
// agents found, and the project-scoped defaults (families, model policy,
// memory toggle, bridge endpoint).

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"
)

const (
	projectConfigDirName  = ".omega"
	projectConfigFileName = "project.json"
	projectConfigBackup   = "project.json.bak"
	// projectScanMaxDepth bounds the automatic walk so a home directory with a
	// deep tree cannot make a startup scan expensive.
	projectScanMaxDepth = 5
	// projectScanSkipDirs are never descended into.
)

var projectScanSkipDirs = map[string]bool{
	"node_modules": true, ".git": true, ".cache": true, "dist": true,
	"target": true, "vendor": true, ".npm": true, ".cargo": true,
	"go": true, ".local": true, "Library": true, ".config": true, ".zoom": true,
}

// agentFolders maps a hidden agent-state folder to the tool that owns it. Any
// of these folders in a directory marks the directory as an agent workspace.
var agentFolders = []struct{ Folder, Name string }{
	{".crush", "crush"},
	{".codex", "codex"},
	{".claude", "claude-code"},
	{".gemini", "antigravity"},
	{".hermes", "hermes"},
	{".goose", "goose"},
	{".zed", "zed"},
}

// ProjectConfig is the document written into <project>/.omega/project.json.
type ProjectConfig struct {
	Project     string         `json:"project"`
	Agents      []string       `json:"agents"`
	GeneratedAt string         `json:"generated_at"`
	GeneratedBy string         `json:"generated_by"`
	Settings    ProjectSetting `json:"settings"`
}

// ProjectSetting holds the project-scoped defaults. Credentials are never part
// of it; accounts come from the environment exactly like every other project.
type ProjectSetting struct {
	// Families lists the provider families this project may use; empty means
	// every discovered account.
	Families []string `json:"families,omitempty"`
	// ModelsPolicy is free_only (default) or all.
	ModelsPolicy string `json:"models_policy,omitempty"`
	// Memory turns the context-management ledger on or off for this project.
	Memory *bool `json:"memory_enabled,omitempty"`
	// BridgeURL is the local endpoint for clients without custom providers.
	BridgeURL string `json:"bridge_url,omitempty"`
}

// detectAgents returns the agent tools a directory hosts, sorted.
func detectAgents(dir string) []string {
	var agents []string
	for _, entry := range agentFolders {
		info, err := os.Stat(filepath.Join(dir, entry.Folder))
		if err != nil || !info.IsDir() {
			continue
		}
		agents = append(agents, entry.Name)
	}
	sort.Strings(agents)
	return agents
}

// findAgentProjects walks the roots up to projectScanMaxDepth and returns
// every directory that hosts at least one agent folder, including the root
// itself. The walk is read-only and skips the usual huge directories.
func findAgentProjects(roots []string) []string {
	return findAgentProjectsWithin(context.Background(), roots)
}

// findAgentProjectsWithin is the project walk with a deadline: between
// directories it asks the context, so a budget that expires stops descending
// instead of running a home directory for minutes.
func findAgentProjectsWithin(ctx context.Context, roots []string) []string {
	seen := map[string]bool{}
	var found []string
	var visit func(dir string, depth int)
	visit = func(dir string, depth int) {
		if ctx.Err() != nil {
			return
		}
		clean := filepath.Clean(dir)
		if seen[clean] {
			return
		}
		seen[clean] = true
		if agents := detectAgents(clean); len(agents) > 0 {
			found = append(found, clean)
			// A project inside a project keeps its own config; keep descending.
		}
		if depth >= projectScanMaxDepth {
			return
		}
		entries, err := os.ReadDir(clean)
		if err != nil {
			return
		}
		for _, entry := range entries {
			if !entry.IsDir() {
				continue
			}
			name := entry.Name()
			if strings.HasPrefix(name, ".") && name != projectConfigDirName {
				continue // hidden folders are dotdirs of other tools
			}
			if projectScanSkipDirs[name] {
				continue
			}
			visit(filepath.Join(clean, name), depth+1)
		}
	}
	for _, root := range roots {
		if strings.TrimSpace(root) == "" {
			continue
		}
		visit(root, 0)
	}
	sort.Strings(found)
	return found
}

// ProjectConfigPath returns the config file path for a project root.
func ProjectConfigPath(project string) string {
	return filepath.Join(filepath.Clean(project), projectConfigDirName, projectConfigFileName)
}

// buildProjectConfig renders the document for one project.
func buildProjectConfig(project string, cfg Config) (ProjectConfig, error) {
	absolute, err := filepath.Abs(project)
	if err != nil {
		return ProjectConfig{}, err
	}
	agents := detectAgents(absolute)
	if len(agents) == 0 {
		return ProjectConfig{}, fmt.Errorf("no agent folder in %s", absolute)
	}
	families := make([]string, 0, len(cfg.Providers))
	for _, provider := range cfg.Providers {
		if idx := strings.Index(provider.KeyVar, "_AGENT_"); idx > 0 {
			family := provider.KeyVar[:idx]
			if !containsString(families, family) {
				families = append(families, family)
			}
		}
	}
	sort.Strings(families)
	memory := cfg.Memory.Enabled
	return ProjectConfig{
		Project:     absolute,
		Agents:      agents,
		GeneratedAt: time.Now().UTC().Format(time.RFC3339),
		GeneratedBy: "omega-auto-services",
		Settings: ProjectSetting{
			Families:     families,
			ModelsPolicy: cfg.ModelsPolicy,
			Memory:       &memory,
			BridgeURL:    codexBridgeBaseURL(cfg),
		},
	}, nil
}

// GenerateProjectConfig writes (or refreshes) the config of one project. An
// existing file is backed up to project.json.bak first, so a bad edit is one
// command away from being undone. The write is idempotent: unchanged content
// leaves the file, its mtime and its backup untouched.
func GenerateProjectConfig(project string, cfg Config, logger *slog.Logger) (string, error) {
	configDir := filepath.Join(filepath.Clean(project), projectConfigDirName)
	path := filepath.Join(configDir, projectConfigFileName)
	doc, err := buildProjectConfig(project, cfg)
	if err != nil {
		return "", err
	}
	content, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return "", err
	}
	content = append(content, '\n')
	if err := os.MkdirAll(configDir, 0o700); err != nil {
		return "", err
	}
	if existing, err := os.ReadFile(path); err == nil {
		if string(existing) == string(content) {
			return path, nil // already current
		}
		if err := copyFile(path, filepath.Join(configDir, projectConfigBackup)); err != nil {
			logger.Warn("project config backup failed", "path", path, "error", err)
		}
	}
	if err := atomicWrite(path, content, 0o600); err != nil {
		return "", err
	}
	logger.Info("project config written", "path", path, "agents", doc.Agents)
	return path, nil
}

// RestoreProjectConfig puts the backup back over the config file. It refuses
// to run without a backup so a typo cannot destroy the file.
func RestoreProjectConfig(project string, logger *slog.Logger) error {
	configDir := filepath.Join(filepath.Clean(project), projectConfigDirName)
	path := filepath.Join(configDir, projectConfigFileName)
	backup := filepath.Join(configDir, projectConfigBackup)
	data, err := os.ReadFile(backup)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return fmt.Errorf("no backup for %s; nothing to restore", path)
		}
		return err
	}
	// The current file becomes the next backup before the restore lands, so a
	// restore is itself revertible.
	if existing, err := os.ReadFile(path); err == nil && string(existing) != string(data) {
		nextBackup := filepath.Join(configDir, projectConfigBackup+".restored")
		if err := atomicWrite(nextBackup, existing, 0o600); err != nil {
			logger.Warn("could not keep the replaced config", "path", nextBackup, "error", err)
		}
	}
	if err := atomicWrite(path, data, 0o600); err != nil {
		return err
	}
	logger.Info("project config restored", "path", path)
	return nil
}

// projectScanBudget bounds one project-config scan in wall time. The walk is
// depth-limited too, but a wide tree can still take minutes, and this runs in
// a goroutine off the daemon's startup where nothing would ever notice.
const projectScanBudget = 30 * time.Second

// RunProjectConfigSync scans the given roots and writes a config for every
// agent project found. It never removes a config, so a moved or renamed
// project keeps its file until the user deletes it.
func RunProjectConfigSync(roots []string, cfg Config, logger *slog.Logger) (int, error) {
	projects := findAgentProjects(roots)
	for _, project := range projects {
		if _, err := GenerateProjectConfig(project, cfg, logger); err != nil {
			logger.Warn("project config skipped", "project", project, "error", err)
		}
	}
	return len(projects), nil
}

// runProjectConfigSyncWithin is RunProjectConfigSync that stops scanning at
// the deadline: the walk checks the clock between directories, so a budget
// that expires mid-scan leaves the projects it already found configured and
// the next start picks up the rest.
func runProjectConfigSyncWithin(ctx context.Context, roots []string, cfg Config, logger *slog.Logger) (int, error) {
	projects := findAgentProjectsWithin(ctx, roots)
	for _, project := range projects {
		if _, err := GenerateProjectConfig(project, cfg, logger); err != nil {
			logger.Warn("project config skipped", "project", project, "error", err)
		}
	}
	return len(projects), nil
}

// ProjectScanRoots resolves the roots the daemon scans: OMEGA_PROJECT_ROOTS
// (comma separated) when set, otherwise the home directory.
func ProjectScanRoots(lookup func(string) string) []string {
	if raw := strings.TrimSpace(lookup("OMEGA_PROJECT_ROOTS")); raw != "" {
		var roots []string
		for _, part := range strings.Split(raw, ",") {
			if part = strings.TrimSpace(part); part != "" {
				roots = append(roots, part)
			}
		}
		return roots
	}
	if home := strings.TrimSpace(lookup("HOME")); home != "" {
		return []string{home}
	}
	return nil
}
