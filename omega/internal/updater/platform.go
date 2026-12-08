package updater

import "runtime"

func platformName() string {
	return runtime.GOOS + "-" + runtime.GOARCH
}
