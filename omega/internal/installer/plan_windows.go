//go:build windows

package installer

import "fmt"

func installPlan(o Options) (Plan, error) {
	plan := Plan{NeedsRoot: true}
	binPath := fmt.Sprintf("\"%s\" run", o.BinaryPath)
	plan.Steps = append(plan.Steps,
		Step{
			Description: "register the Windows service",
			Command:     []string{"sc.exe", "create", o.UnitName, "binPath=", binPath, "start=", "auto", "DisplayName=", "Omega auto-services"},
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
					"/tr", fmt.Sprintf("\"%s\" once", o.BinaryPath),
					"/sc", "minute", "/mo", "30", "/f",
				},
			},
		)
	}
	return plan, nil
}

func uninstallPlan(o Options) (Plan, error) {
	plan := Plan{NeedsRoot: true}
	plan.Steps = append(plan.Steps,
		Step{Description: "stop the service", Command: []string{"sc.exe", "stop", o.UnitName}},
		Step{Description: "delete the service", Command: []string{"sc.exe", "delete", o.UnitName}},
		Step{Description: "remove the model-sync task", Command: []string{"schtasks.exe", "/delete", "/tn", o.UnitName + "-sync", "/f"}},
	)
	return plan, nil
}
