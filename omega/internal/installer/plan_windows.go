//go:build windows

package installer

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

// installDir is where a Windows setup puts the binaries: Program Files, the
// location every other application on the machine uses, so the daemon's files
// live with the rest of the system's software instead of wherever the archive
// happened to be unpacked.
func installDir(o Options) string {
	if strings.TrimSpace(o.InstallDir) != "" {
		return o.InstallDir
	}
	programFiles := "C:\\Program Files"
	if pf := os.Getenv("ProgramFiles"); pf != "" {
		programFiles = pf
	}
	return filepath.Join(programFiles, "Omega")
}

func installPlan(o Options) (Plan, error) {
	plan := Plan{NeedsRoot: true}
	dir := installDir(o)
	exe := filepath.Join(dir, "omega-auto-services.exe")
	// The setup copies the binaries into Program Files first, so the service
	// and the scheduled task run from a location the operator did not have to
	// choose and cannot delete by accident.
	plan.Steps = append(plan.Steps,
		Step{Description: "create the install directory", Command: []string{"cmd.exe", "/c", "mkdir", dir}},
		Step{Description: "install the binaries", Command: []string{"cmd.exe", "/c", "copy", "/y", o.BinaryPath, exe}},
		Step{
			Description: "register the Windows service",
			Command:     []string{"sc.exe", "create", o.UnitName, "binPath=", fmt.Sprintf("\"%s\" run", exe), "start=", "auto", "DisplayName=", "Omega auto-services"},
		},
		Step{
			Description: "set restart-on-failure recovery",
			Command:     []string{"sc.exe", "failure", o.UnitName, "reset=", "86400", "actions=", "restart/5000/restart/10000/restart/30000"},
		},
		Step{Description: "start the service", Command: []string{"sc.exe", "start", o.UnitName}},
	)
	if o.WithTimer {
		plan.Steps = append(plan.Steps,
			Step{
				Description: "register the model-sync scheduled task",
				Command: []string{
					"schtasks.exe", "/create", "/tn", o.UnitName + "-sync",
					"/tr", fmt.Sprintf("\"%s\" once", exe),
					"/sc", "minute", "/mo", "30", "/f",
				},
			},
		)
	}
	// An installed application appears in Add/Remove Programs, with a working
	// uninstall entry; without it the only way back is a command line.
	plan.Steps = append(plan.Steps,
		Step{
			Description: "register in Add/Remove Programs",
			Command: []string{
				"reg.exe", "add", `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omega`,
				"/v", "DisplayName", "/t", "REG_SZ", "/d", "Omega auto-services", "/f",
			},
		},
		Step{
			Description: "record the uninstall command",
			Command: []string{
				"reg.exe", "add", `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omega`,
				"/v", "UninstallString", "/t", "REG_SZ", "/d", fmt.Sprintf("\"%s\" uninstall", exe), "/f",
			},
		},
		Step{
			Description: "record the installed version",
			Command: []string{
				"reg.exe", "add", `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omega`,
				"/v", "DisplayVersion", "/t", "REG_SZ", "/d", o.Version, "/f",
			},
		},
	)
	return plan, nil
}

func uninstallPlan(o Options) (Plan, error) {
	plan := Plan{NeedsRoot: true}
	dir := installDir(o)
	plan.Steps = append(plan.Steps,
		Step{Description: "stop the service", Command: []string{"sc.exe", "stop", o.UnitName}},
		Step{Description: "delete the service", Command: []string{"sc.exe", "delete", o.UnitName}},
		Step{Description: "remove the model-sync task", Command: []string{"schtasks.exe", "/delete", "/tn", o.UnitName + "-sync", "/f"}},
		Step{
			Description: "remove the Add/Remove Programs entry",
			Command:     []string{"reg.exe", "delete", `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omega`, "/f"},
		},
		Step{Description: "remove the installed files", Command: []string{"cmd.exe", "/c", "rmdir", "/s", "/q", dir}},
	)
	return plan, nil
}
