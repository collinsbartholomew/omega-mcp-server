// Command setup is the Windows installer: double-click it and the installation
// begins. It requests administrator rights (the UAC prompt a normal setup
// shows), installs the binaries into Program Files, registers the service and
// the sync task, and records the install in Add/Remove Programs. `setup
// uninstall` reverses all of it.
package main

import (
	"fmt"
	"os"

	"omega/internal/installer"
	"omega/internal/setup"
)

func main() {
	// An unelevated run re-executes itself elevated, so the operator sees the
	// one prompt a normal application setup shows and this process waits.
	if elevated, err := installer.EnsureElevated(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "could not request administrator rights:", err)
		os.Exit(1)
	} else if elevated {
		fmt.Println("waiting for the elevated setup to finish...")
		return
	}
	install()
}

// install performs the setup, printing each step so a double-clicked run shows
// what it is doing instead of a silent console.
func install() {
	dir := setup.InstallDir("")
	fmt.Println("Omega setup")
	fmt.Println("  install directory:", dir)
	for _, step := range setup.Plan(dir) {
		fmt.Println("  -", step.Description)
	}
	if err := setup.WriteBinaries(dir, func(line string) { fmt.Println("  +", line) }); err != nil {
		fmt.Fprintln(os.Stderr, "install failed:", err)
		os.Exit(1)
	}
	options := installer.Options{
		BinaryPath: dir + `\omega-auto-services.exe`,
		InstallDir: dir,
	}
	plan, err := installer.Install(options)
	if err != nil {
		fmt.Fprintln(os.Stderr, "could not plan the service install:", err)
		os.Exit(1)
	}
	if err := plan.Apply(false, nil); err != nil {
		fmt.Fprintln(os.Stderr, "service registration failed:", err)
		os.Exit(1)
	}
	fmt.Println()
	fmt.Println("Omega is installed. The service starts with Windows; uninstall from")
	fmt.Println("Add/Remove Programs, or run `omega-setup.exe uninstall`.")
}
