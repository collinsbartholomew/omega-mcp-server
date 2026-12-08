//go:build !windows

package updater

import (
	"os"
	"syscall"
)

// Reexec replaces the current process image with binaryPath, keeping the same
// PID (so a service manager sees no stop/start) and the same arguments.
func Reexec(binaryPath string) error {
	return syscall.Exec(binaryPath, os.Args, os.Environ())
}
