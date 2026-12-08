//go:build !windows

package settings

import "path/filepath"

// DefaultZedSettingsPath is Zed's per-user settings file. Zed uses
// ~/.config/zed on both Linux and macOS.
func DefaultZedSettingsPath(home string, getenv func(string) string) string {
	if xdg := getenv("XDG_CONFIG_HOME"); xdg != "" {
		return filepath.Join(xdg, "zed", "settings.json")
	}
	return filepath.Join(home, ".config", "zed", "settings.json")
}
