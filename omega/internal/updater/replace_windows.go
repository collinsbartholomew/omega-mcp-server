//go:build windows

package updater

import (
	"errors"
	"os"
	"time"

	"golang.org/x/sys/windows"

	"omega/internal/fsx"
)

// replaceFile replaces newpath with oldpath. A running Windows executable
// cannot be overwritten in place, so the destination is first renamed to
// ".stale" (Windows allows renaming a running image) and the new file takes its
// place; a scheduled cleanup removes the .stale file on the next update.
func replaceFile(oldpath, newpath string) error {
	stale := newpath + ".stale"
	_ = os.Remove(stale)
	for attempt := 0; attempt < 10; attempt++ {
		if err := os.Rename(newpath, stale); err != nil {
			if errors.Is(err, windows.ERROR_SHARING_VIOLATION) || errors.Is(err, windows.ERROR_ACCESS_DENIED) {
				os.Chmod(newpath, 0o755)
				time.Sleep(30 * time.Millisecond)
				continue
			}
			if os.IsNotExist(err) {
				break
			}
			return err
		}
		break
	}
	if err := fsx.Replace(oldpath, newpath); err != nil {
		_ = os.Rename(stale, newpath) // restore the previous image
		return err
	}
	_ = os.Remove(stale)
	return nil
}
