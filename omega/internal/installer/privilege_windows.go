//go:build windows

package installer

import "golang.org/x/sys/windows"

// IsPrivileged reports whether the process token is elevated (Administrator).
func IsPrivileged() bool {
	return windows.GetCurrentProcessToken().IsElevated()
}
