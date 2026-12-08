//go:build windows

package fsx

import (
	"errors"
	"os"
	"syscall"
	"time"
	"unsafe"

	"golang.org/x/sys/windows"
)

const (
	// replaceFileWriteThrough asks ReplaceFileW to flush the metadata to
	// disk before returning.
	replaceFileWriteThrough = 0x00000001
	// replaceAttempts is how often the replacement is retried before the
	// "move the destination aside" fallback kicks in.
	replaceAttempts = 10
)

var (
	kernel32         = syscall.NewLazyDLL("kernel32.dll")
	procReplaceFileW = kernel32.NewProc("ReplaceFileW")
)

// replace moves src onto dst with MoveFileEx(MOVEFILE_REPLACE_EXISTING).
//
// Windows refuses the replacement in two cases Unix allows: the destination is
// read-only (ERROR_ACCESS_DENIED) or another process holds it open without
// FILE_SHARE_DELETE (ERROR_SHARING_VIOLATION, common with editors, indexers
// and antivirus software). The replacement is therefore retried briefly after
// the read-only attribute is cleared, ReplaceFileW is tried as a fallback
// (it keeps the destination's ACLs), and the last resort moves the
// destination aside instead of deleting it.
func replace(src, dst string) error {
	srcPtr, err := windows.UTF16PtrFromString(src)
	if err != nil {
		return err
	}
	dstPtr, err := windows.UTF16PtrFromString(dst)
	if err != nil {
		return err
	}

	var lastErr error
	for attempt := 0; attempt < replaceAttempts; attempt++ {
		err := windows.MoveFileEx(srcPtr, dstPtr, windows.MOVEFILE_REPLACE_EXISTING|windows.MOVEFILE_WRITE_THROUGH)
		if err == nil {
			return nil
		}
		lastErr = err
		switch {
		case errors.Is(err, windows.ERROR_ACCESS_DENIED):
			// A read-only destination blocks the replacement; clear the
			// attribute so the next attempt can succeed.
			if info, statErr := os.Stat(dst); statErr == nil && info.Mode().Perm()&0o200 == 0 {
				_ = os.Chmod(dst, info.Mode().Perm()|0o200)
			}
		case errors.Is(err, windows.ERROR_SHARING_VIOLATION):
			time.Sleep(20 * time.Millisecond)
		default:
			if replaceErr := replaceFileW(dstPtr, srcPtr); replaceErr == nil {
				return nil
			}
			return err
		}
	}

	// ReplaceFileW keeps the destination's security descriptor and streams.
	if err := replaceFileW(dstPtr, srcPtr); err == nil {
		return nil
	}

	// Last resort: move the destination aside instead of deleting it, so a
	// failure cannot leave the user without either file.
	backup := dst + ".omega-replaced"
	_ = os.Remove(backup)
	if err := os.Rename(dst, backup); err != nil {
		return lastErr
	}
	if err := os.Rename(src, dst); err != nil {
		_ = os.Rename(backup, dst) // restore the original
		return err
	}
	_ = os.Remove(backup)
	return nil
}

// replaceFileW calls the Win32 ReplaceFileW, which swaps the destination for
// the replacement while keeping the destination's attributes and ACLs.
func replaceFileW(dst, src *uint16) error {
	result, _, callErr := procReplaceFileW.Call(
		uintptr(unsafe.Pointer(dst)),
		uintptr(unsafe.Pointer(src)),
		0,
		uintptr(replaceFileWriteThrough),
		0,
		0,
	)
	if result == 0 {
		return callErr
	}
	return nil
}
