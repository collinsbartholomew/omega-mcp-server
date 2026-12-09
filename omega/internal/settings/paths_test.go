package settings

import (
	"strings"
	"testing"
)

func TestPathsResolveLinuxDefaults(t *testing.T) {
	home := "/home/omega"
	for name, got := range map[string]string{
		"crush":  CrushRcPath(home),
		"codex":  CodexPath(home),
		"claude": ClaudePath(home),
		"zed":    ZedSettingsPath(home, nil),
		"goose":  GooseProvidersDir(home),
		"deepai": DeepAICodePath(home),
	} {
		if strings.Contains(got, "AppData") || strings.Contains(got, "Program Files") {
			t.Errorf("%s resolved a Windows path on Linux: %s", name, got)
		}
	}
	if got := CrushRcPath(home); got != "/home/omega/.config/crush/crushrc" {
		t.Errorf("crush = %q", got)
	}
	if got := CodexPath(home); got != "/home/omega/.codex/config.toml" {
		t.Errorf("codex = %q", got)
	}
	config, env := HermesPaths(home)
	if config != "/home/omega/.hermes/config.yaml" || env != "/home/omega/.hermes/.env" {
		t.Errorf("hermes = %q, %q", config, env)
	}
}

func TestPathsHonourEnvOverrides(t *testing.T) {
	t.Setenv("CRUSH_GLOBAL_CONFIG", "/tmp/custom/crushrc")
	if got := CrushRcPath("/home/omega"); got != "/tmp/custom/crushrc" {
		t.Errorf("crush override = %q", got)
	}
	t.Setenv("CODEX_HOME", "/tmp/codexhome")
	if got := CodexPath("/home/omega"); got != "/tmp/codexhome/config.toml" {
		t.Errorf("codex override = %q", got)
	}
	t.Setenv("CLAUDE_CONFIG_DIR", "/tmp/claudedir")
	if got := ClaudePath("/home/omega"); got != "/tmp/claudedir/settings.json" {
		t.Errorf("claude override = %q", got)
	}
	t.Setenv("GOOSE_CONFIG_ROOT", "/tmp/gooseroot")
	if got := GooseProvidersDir("/home/omega"); got != "/tmp/gooseroot/custom_providers" {
		t.Errorf("goose override = %q", got)
	}
}
