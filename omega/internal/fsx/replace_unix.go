//go:build !windows

package fsx

import "os"

// replace renames src over dst. On Unix a rename over an existing file always
// succeeds, even while the destination is open.
func replace(src, dst string) error {
	return os.Rename(src, dst)
}
