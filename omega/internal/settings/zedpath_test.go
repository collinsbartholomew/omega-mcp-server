package settings

import (
	"path/filepath"
	"runtime"
	"testing"
)

func TestDefaultZedSettingsPath(t *testing.T) {
	home := t.TempDir()
	appData := `C:\Users\test\AppData\Roaming`
	getenv := func(key string) string {
		if key == "APPDATA" {
			return appData
		}
		return ""
	}

	got := DefaultZedSettingsPath(home, getenv)
	if runtime.GOOS == "windows" {
		if want := filepath.Join(appData, "Zed", "settings.json"); got != want {
			t.Errorf("windows path = %q, want %q", got, want)
		}
	} else {
		if want := filepath.Join(home, ".config", "zed", "settings.json"); got != want {
			t.Errorf("unix path = %q, want %q", got, want)
		}
		// Zed honours XDG_CONFIG_HOME on Linux.
		xdg := func(key string) string {
			if key == "XDG_CONFIG_HOME" {
				return "/xdg"
			}
			return ""
		}
		if got := DefaultZedSettingsPath(home, xdg); got != filepath.Join("/xdg", "zed", "settings.json") {
			t.Errorf("xdg path = %q", got)
		}
	}

	// APPDATA unset (bare service context) falls back to the XDG-style path.
	if got := DefaultZedSettingsPath(home, func(string) string { return "" }); got != filepath.Join(home, ".config", "zed", "settings.json") {
		if runtime.GOOS != "windows" || got != filepath.Join(home, ".config", "zed", "settings.json") {
			t.Errorf("fallback path = %q", got)
		}
	}
}
