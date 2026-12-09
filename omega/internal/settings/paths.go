package settings

// paths.go resolves where each supported client keeps its configuration, per
// operating system. A config the tool cannot find is a config the tool cannot
// write, so these are not cosmetic: on Windows the clients live under
// %APPDATA% and %USERPROFILE%, not under a dotfile in $HOME.
//
// Every function honours the client's own environment override first (a
// launched shell may have CRUSH_GLOBAL_CONFIG or CODEX_HOME set), then falls
// back to the platform default, then to the Unix default so a machine the
// tool has never seen still resolves.

import (
	"os"
	"path/filepath"
	"runtime"
)

// userHome is the operator's home directory, resolved the same way the OS
// does. It returns empty when no source knows the home (see ResolveHome for
// why the passwd fallback matters).
func userHome() string {
	home, err := ResolveHome(os.Getenv)
	if err != nil {
		return ""
	}
	return home
}

// appData is the roaming application-data directory on Windows
// (%APPDATA%, normally C:\Users\<user>\AppData\Roaming); it is empty elsewhere.
func appData() string {
	if runtime.GOOS != "windows" {
		return ""
	}
	if dir := os.Getenv("APPDATA"); dir != "" {
		return dir
	}
	if home := userHome(); home != "" {
		return filepath.Join(home, "AppData", "Roaming")
	}
	return ""
}

// localAppData is the local application-data directory on Windows; empty
// elsewhere.
func localAppData() string {
	if runtime.GOOS != "windows" {
		return ""
	}
	if dir := os.Getenv("LOCALAPPDATA"); dir != "" {
		return dir
	}
	if home := userHome(); home != "" {
		return filepath.Join(home, "AppData", "Local")
	}
	return ""
}

// firstNonEmpty returns the first value that is set, or the fallback.
func firstNonEmpty(values ...string) string {
	for _, value := range values {
		if value != "" {
			return value
		}
	}
	return ""
}

// CrushRcPath is the crushrc the daemon writes. Crush searches the current
// directory, then the global config; the global one is the stable target.
func CrushRcPath(home string) string {
	if override := os.Getenv("CRUSH_GLOBAL_CONFIG"); override != "" {
		// The override points at a config file the operator chose.
		return override
	}
	if runtime.GOOS == "windows" {
		profile := firstNonEmpty(os.Getenv("USERPROFILE"), home)
		if profile != "" {
			return filepath.Join(profile, ".config", "crush", "crushrc")
		}
	}
	return filepath.Join(home, ".config", "crush", "crushrc")
}

// CodexPath is Codex's config.toml.
func CodexPath(home string) string {
	if override := os.Getenv("CODEX_HOME"); override != "" {
		return filepath.Join(override, "config.toml")
	}
	return filepath.Join(firstNonEmpty(home, userHome()), ".codex", "config.toml")
}

// ClaudePath is Claude Code's settings.json.
func ClaudePath(home string) string {
	if override := os.Getenv("CLAUDE_CONFIG_DIR"); override != "" {
		return filepath.Join(override, "settings.json")
	}
	return filepath.Join(firstNonEmpty(home, userHome()), ".claude", "settings.json")
}

// ZedSettingsPath is Zed's settings.json.
func ZedSettingsPath(home string, lookup func(string) string) string {
	_ = lookup
	if dir := appData(); dir != "" {
		return filepath.Join(dir, "Zed", "settings.json")
	}
	return filepath.Join(firstNonEmpty(home, userHome()), ".config", "zed", "settings.json")
}

// GooseProvidersDir is goose's declarative custom_providers directory.
func GooseProvidersDir(home string) string {
	if override := os.Getenv("GOOSE_CONFIG_ROOT"); override != "" {
		return filepath.Join(override, "custom_providers")
	}
	if dir := appData(); dir != "" {
		return filepath.Join(dir, "Block", "goose", "config", "custom_providers")
	}
	return filepath.Join(firstNonEmpty(home, userHome()), ".config", "goose", "custom_providers")
}

// HermesPaths is hermes's config and its companion .env.
func HermesPaths(home string) (config, env string) {
	base := filepath.Join(firstNonEmpty(home, userHome()), ".hermes")
	return filepath.Join(base, "config.yaml"), filepath.Join(base, ".env")
}

// AntigravityMCPPath is the Antigravity MCP config (mcp_config.json).
func AntigravityMCPPath(home string) string {
	mcpConfig, _ := AntigravityPaths(home)
	return mcpConfig
}

// AntigravitySettingsPath is the Antigravity CLI settings.json.
func AntigravitySettingsPath(home string) string {
	_, settingsPath := AntigravityPaths(home)
	return settingsPath
}

// AntigravityPaths is the Antigravity (Gemini CLI) MCP config and its CLI
// settings: the MCP config under ~/.gemini/config, the CLI settings next to it.
func AntigravityPaths(home string) (mcpConfig, settingsPath string) {
	base := filepath.Join(firstNonEmpty(home, userHome()), ".gemini")
	return filepath.Join(base, "config", "mcp_config.json"), filepath.Join(base, "antigravity-cli", "settings.json")
}

// DeepAICodePath is the deepai-code agent directory (pi).
func DeepAICodePath(home string) string {
	return filepath.Join(firstNonEmpty(home, userHome()), ".pi", "agent")
}
