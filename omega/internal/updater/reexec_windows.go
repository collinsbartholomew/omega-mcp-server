//go:build windows

package updater

import (
	"os"
	"os/exec"
	"time"
)

// Reexec starts the new binary and exits the current process. Windows cannot
// exec in place; the service manager (or the parent shell) sees a single
// restart, and the new process acquires the daemon lock after a short grace.
func Reexec(binaryPath string) error {
	command := exec.Command(binaryPath, os.Args[1:]...)
	command.Stdout = os.Stdout
	command.Stderr = os.Stderr
	command.Stdin = os.Stdin
	if err := command.Start(); err != nil {
		return err
	}
	time.Sleep(250 * time.Millisecond)
	os.Exit(0)
	return nil
}
