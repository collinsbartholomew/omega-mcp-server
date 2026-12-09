//go:build windows

package installer

import (
	"strings"
	"testing"
)

// The Windows setup must behave like a normal application install: the
// binaries land in Program Files (not wherever the archive was unpacked), the
// service is registered, and the install appears in Add/Remove Programs with a
// working uninstall command.
func TestWindowsPlanInstallsLikeAnApplication(t *testing.T) {
	plan, err := installPlan(Options{BinaryPath: `C:\Users\me\Downloads\omega-auto-services.exe`, UnitName: "omega-auto-services", WithTimer: true, Version: "1.3.3"})
	if err != nil {
		t.Fatal(err)
	}
	if !plan.NeedsRoot {
		t.Error("the plan does not request administrator rights")
	}
	joined := ""
	for _, step := range plan.Steps {
		joined += step.Description + " " + strings.Join(step.Command, " ") + "\n"
	}
	for _, want := range []string{
		`C:\Program Files\Omega\omega-auto-services.exe`,
		"sc.exe create omega-auto-services",
		"sc.exe failure omega-auto-services",
		"schtasks.exe /create /tn omega-auto-services-sync",
		`HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omega`,
		"/v DisplayName",
		"/v UninstallString",
		"/v DisplayVersion",
	} {
		if !strings.Contains(joined, want) {
			t.Errorf("the plan is missing %q:\n%s", want, joined)
		}
	}
}

// The install directory is overridable so a portable setup can still register
// the service without claiming Program Files.
func TestWindowsInstallDirOverride(t *testing.T) {
	dir := installDir(Options{InstallDir: `D:\omega`})
	if dir != `D:\omega` {
		t.Errorf("installDir = %q, want the override", dir)
	}
}

// The uninstall removes everything the install created, in an order that works
// while the service still exists.
func TestWindowsUninstallPlanRemovesEverything(t *testing.T) {
	plan, err := uninstallPlan(Options{BinaryPath: `C:\Program Files\Omega\omega-auto-services.exe`, UnitName: "omega-auto-services"})
	if err != nil {
		t.Fatal(err)
	}
	order := make([]string, 0, len(plan.Steps))
	for _, step := range plan.Steps {
		order = append(order, step.Description)
	}
	if len(order) < 5 {
		t.Fatalf("steps = %v, want the service, the task, the registry entry and the files", order)
	}
	if !strings.Contains(strings.Join(order, " "), "Add/Remove Programs") {
		t.Errorf("the uninstall leaves the Add/Remove Programs entry behind: %v", order)
	}
}
