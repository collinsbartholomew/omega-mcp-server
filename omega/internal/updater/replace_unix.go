//go:build !windows

package updater

import "omega/internal/fsx"

// replaceFile atomically replaces newpath with oldpath. Unix rename works over
// the running binary: the process keeps its unlinked image.
func replaceFile(oldpath, newpath string) error {
	return fsx.Replace(oldpath, newpath)
}
