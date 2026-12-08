//go:build !linux && !darwin && !windows

package installer

import "errors"

func installPlan(Options) (Plan, error) {
	return Plan{}, errors.New("unsupported operating system")
}

func uninstallPlan(Options) (Plan, error) {
	return Plan{}, errors.New("unsupported operating system")
}
