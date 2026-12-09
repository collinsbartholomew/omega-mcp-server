//go:build !windows

package installer

import "os"

// EnsureElevated is a no-op off Windows: the privilege model there is a UAC
// prompt, not a sudo-style re-exec, and every other platform either is
// already the right user or uses sudo, which the caller runs itself.
func EnsureElevated(args []string) (bool, error) {
	return false, nil
}

// envValue reads an environment variable with the platform's own casing.
func envValue(name string) string {
	return os.Getenv(name)
}
