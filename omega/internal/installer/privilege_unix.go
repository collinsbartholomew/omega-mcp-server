//go:build !windows

package installer

import "os"

// IsPrivileged reports whether the process can write system service locations.
func IsPrivileged() bool {
	return os.Geteuid() == 0
}
