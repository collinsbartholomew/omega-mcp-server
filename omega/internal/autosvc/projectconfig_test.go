package autosvc

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestFindAgentProjectsDetectsSupportedFolders(t *testing.T) {
	root := t.TempDir()
	project := filepath.Join(root, "work", "app")
	if err := os.MkdirAll(filepath.Join(project, ".crush"), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(filepath.Join(project, ".codex"), 0o700); err != nil {
		t.Fatal(err)
	}
	// A directory with no agent folder must not be picked up.
	if err := os.MkdirAll(filepath.Join(root, "work", "docs"), 0o700); err != nil {
		t.Fatal(err)
	}
	found := findAgentProjects([]string{root})
	if len(found) != 1 || found[0] != filepath.Clean(project) {
		t.Fatalf("found = %v, want only %s", found, project)
	}
	agents := detectAgents(project)
	if strings.Join(agents, ",") != "codex,crush" {
		t.Errorf("agents = %v", agents)
	}
}

func TestGenerateProjectConfigHiddenProtectedWithBackup(t *testing.T) {
	cfg := testConfig(t)
	project := t.TempDir()
	if err := os.MkdirAll(filepath.Join(project, ".crush"), 0o700); err != nil {
		t.Fatal(err)
	}
	cfg.Providers = []Provider{
		{ID: "nvidia1", KeyVar: "NVIDIA_AGENT_1", BaseURL: "https://integrate.api.nvidia.com/v1"},
		{ID: "tokenharbor", KeyVar: "TOKENHARBOR_AGENT_1", BaseURL: "https://tokenharbor.ai/v1"},
	}
	path, err := GenerateProjectConfig(project, cfg, discardLogger())
	if err != nil {
		t.Fatalf("generate: %v", err)
	}
	if want := filepath.Join(project, ".omega", "project.json"); path != want {
		t.Fatalf("path = %q, want %q", path, want)
	}
	dirInfo, err := os.Stat(filepath.Dir(path))
	if err != nil {
		t.Fatal(err)
	}
	if dirInfo.Mode().Perm() != 0o700 {
		t.Errorf("dir perm = %v, want 0700", dirInfo.Mode().Perm())
	}
	fileInfo, err := os.Stat(path)
	if err != nil {
		t.Fatal(err)
	}
	if fileInfo.Mode().Perm() != 0o600 {
		t.Errorf("file perm = %v, want 0600", fileInfo.Mode().Perm())
	}
	var doc ProjectConfig
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatal(err)
	}
	if doc.Project != filepath.Clean(project) {
		t.Errorf("project = %q", doc.Project)
	}
	if len(doc.Agents) != 1 || doc.Agents[0] != "crush" {
		t.Errorf("agents = %v", doc.Agents)
	}
	if strings.Join(doc.Settings.Families, ",") != "NVIDIA,TOKENHARBOR" {
		t.Errorf("families = %v", doc.Settings.Families)
	}

	// A user edit is backed up on the next generation, and restore returns it.
	if err := os.WriteFile(path, []byte("{\"project\":\"edited\"}\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := GenerateProjectConfig(project, cfg, discardLogger()); err != nil {
		t.Fatalf("regenerate: %v", err)
	}
	backup, err := os.ReadFile(filepath.Join(filepath.Dir(path), projectConfigBackup))
	if err != nil {
		t.Fatalf("backup: %v", err)
	}
	if strings.TrimSpace(string(backup)) != "{\"project\":\"edited\"}" {
		t.Errorf("backup = %q", backup)
	}
	if err := RestoreProjectConfig(project, discardLogger()); err != nil {
		t.Fatalf("restore: %v", err)
	}
	restored, _ := os.ReadFile(path)
	if strings.TrimSpace(string(restored)) != "{\"project\":\"edited\"}" {
		t.Errorf("restore did not return the user edit: %q", restored)
	}
	if _, err := os.Stat(filepath.Join(filepath.Dir(path), projectConfigBackup+".restored")); err != nil {
		t.Error("the replaced config was not kept for another revert")
	}
}

func TestGenerateProjectConfigIdempotentAndSkipsNonProjects(t *testing.T) {
	cfg := testConfig(t)
	project := t.TempDir()
	if err := os.MkdirAll(filepath.Join(project, ".crush"), 0o700); err != nil {
		t.Fatal(err)
	}
	if _, err := GenerateProjectConfig(project, cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	path := ProjectConfigPath(project)
	first, _ := os.Stat(path)
	if _, err := GenerateProjectConfig(project, cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	second, _ := os.Stat(path)
	if !first.ModTime().Equal(second.ModTime()) {
		t.Error("an unchanged project must not be rewritten")
	}
	// No agent folder: the command fails instead of writing a stray config.
	empty := t.TempDir()
	if _, err := GenerateProjectConfig(empty, cfg, discardLogger()); err == nil {
		t.Error("a directory without an agent folder must be rejected")
	}
	if _, err := os.Stat(ProjectConfigPath(empty)); err == nil {
		t.Error("a rejected project must not leave a config behind")
	}
	// Restore without a backup fails cleanly.
	fresh := t.TempDir()
	if err := os.MkdirAll(filepath.Join(fresh, ".crush"), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := RestoreProjectConfig(fresh, discardLogger()); err == nil {
		t.Error("restore without a backup must fail")
	}
}

func TestProjectScanRootsFromEnvAndHome(t *testing.T) {
	if roots := ProjectScanRoots(func(string) string { return "" }); roots != nil {
		t.Errorf("roots = %v, want none", roots)
	}
	roots := ProjectScanRoots(lookupFrom(map[string]string{"OMEGA_PROJECT_ROOTS": "/a, /b ,", "HOME": "/home/x"}))
	if strings.Join(roots, ",") != "/a,/b" {
		t.Errorf("roots = %v", roots)
	}
	home := ProjectScanRoots(lookupFrom(map[string]string{"HOME": "/home/x"}))
	if len(home) != 1 || home[0] != "/home/x" {
		t.Errorf("home roots = %v", home)
	}
}
