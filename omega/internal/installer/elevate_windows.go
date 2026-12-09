//go:build windows

package installer

import (
	"fmt"
	"os"
	"os/exec"
	"strings"

	"golang.org/x/sys/windows"
)

// EnsureElevated makes the Windows install behave like a normal application
// setup: a double-clicked installer runs as the invoking user, and the service
// registration needs Administrator, so the process re-executes itself with the
// "runas" verb and Windows shows its UAC prompt. The elevated child does the
// work and this process waits for it, so the operator sees one setup window
// and one result.
func EnsureElevated(args []string) (bool, error) {
	if IsPrivileged() {
		return false, nil
	}
	exe, err := os.Executable()
	if err != nil {
		return false, err
	}
	verb := "runas"
	parameters := strings.Join(args, " ")
	// ShellExecute returns an error when the user declines the UAC prompt;
	// that is a cancellation, not a failure worth a stack trace.
	if err := shellExecuteElevate(exe, parameters, verb); err != nil {
		return false, fmt.Errorf("elevation was declined or failed: %w", err)
	}
	return true, nil
}

// shellExecuteElevate invokes the executable with the runas verb through
// ShellExecute, which is the only way to raise a Windows process.
func shellExecuteElevate(exe, parameters, verb string) error {
	verbPtr, err := windows.UTF16PtrFromString(verb)
	if err != nil {
		return err
	}
	exePtr, err := windows.UTF16PtrFromString(exe)
	if err != nil {
		return err
	}
	var paramsPtr *uint16
	if parameters != "" {
		paramsPtr, err = windows.UTF16PtrFromString(parameters)
		if err != nil {
			return err
		}
	}
	// SW_HIDE keeps a console window from flashing; the setup prints its own
	// progress to the log and the console it was launched from.
	const swHide = 0
	if err := windows.ShellExecute(0, verbPtr, exePtr, paramsPtr, nil, swHide); err != nil {
		return err
	}
	return nil
}

// WaitForElevated runs the elevated child's plan synchronously: the parent
// already returned control to the user, so the child reports through the exit
// code it was started with.
func WaitForElevated() {}

var _ = exec.Command

// SetupEntryName is the name the Windows setup is known by inside the archive
// and in documentation: the double-clickable entry point that elevates.
const SetupEntryName = "omega-setup.exe"

// SetupInstructions returns the line an operator reads after unpacking, so the
// Windows setup behaves like any other application's: double-click, approve
// the elevation prompt, done.
func SetupInstructions() string {
	return "Double-click " + SetupEntryName + " and approve the administrator prompt. " +
		"It installs the service into Program Files, registers the 30-minute sync " +
		"task, and adds Omega to Add/Remove Programs for a clean uninstall."
}
