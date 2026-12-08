//go:build windows

package settings

import (
	"os"
	"path/filepath"
)

// DefaultGooseProvidersDir is goose's declarative custom-provider directory on
// Windows: %APPDATA%\Block\goose\config\custom_providers. APPDATA missing
// (a bare service context) falls back to <home>\AppData\Roaming so the daemon
// does not write a silently wrong location.
func DefaultGooseProvidersDir(home string) string {
	base := os.Getenv("APPDATA")
	if base == "" {
		base = filepath.Join(home, "AppData", "Roaming")
	}
	return filepath.Join(base, "Block", "goose", "config", "custom_providers")
}
