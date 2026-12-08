//go:build !windows

package autosvc

import "omega/internal/fsx"

// replaceFile atomically replaces newpath with oldpath. On Unix a rename over
// an existing file always succeeds, even while it is open.
func replaceFile(oldpath, newpath string) error {
	return fsx.Replace(oldpath, newpath)
}
