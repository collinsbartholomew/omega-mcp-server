//go:build !windows

package settings

import "path/filepath"

// DefaultGooseProvidersDir is goose's declarative custom-provider directory.
// goose reads it from its own config dir (~/.config/goose on Linux and
// macOS), not from XDG_CONFIG_HOME, so the two must not be mixed up.
func DefaultGooseProvidersDir(home string) string {
	return filepath.Join(home, ".config", "goose", "custom_providers")
}
