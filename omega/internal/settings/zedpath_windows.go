//go:build windows

package settings

import "path/filepath"

// DefaultZedSettingsPath is Zed's per-user settings file on Windows
// (%APPDATA%\Zed\settings.json), falling back to the XDG-style location when
// APPDATA is not set (for example under a bare Task Scheduler context).
func DefaultZedSettingsPath(home string, getenv func(string) string) string {
	if appData := getenv("APPDATA"); appData != "" {
		return filepath.Join(appData, "Zed", "settings.json")
	}
	return filepath.Join(home, ".config", "zed", "settings.json")
}
