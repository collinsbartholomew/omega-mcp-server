//go:build windows

package fslock

import (
	"errors"
	"os"

	"golang.org/x/sys/windows"
)

// osFile wraps the handle with the OVERLAPPED structure Windows needs for an
// offset-based byte-range lock; UnlockFileEx must receive the same value that
// LockFileEx used, so it lives on the lock and not on the stack.
type osFile struct {
	file       *os.File
	overlapped windows.Overlapped
}

// Acquire takes an exclusive LockFileEx lock on the first byte of path. The
// lock is released when the handle closes, including on process crash.
func Acquire(path string) (*Lock, error) {
	file, err := os.OpenFile(path, os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		return nil, err
	}
	lock := &Lock{file: &osFile{file: file}}
	err = windows.LockFileEx(
		windows.Handle(file.Fd()),
		windows.LOCKFILE_EXCLUSIVE_LOCK|windows.LOCKFILE_FAIL_IMMEDIATELY,
		0, 1, 0, &lock.file.overlapped,
	)
	if err != nil {
		file.Close()
		if errors.Is(err, windows.ERROR_LOCK_VIOLATION) {
			return nil, ErrBusy
		}
		return nil, err
	}
	return lock, nil
}

// Unlock releases the lock and closes its handle.
func (l *Lock) Unlock() error {
	if l == nil || l.file == nil {
		return nil
	}
	unlockErr := windows.UnlockFileEx(windows.Handle(l.file.file.Fd()), 0, 1, 0, &l.file.overlapped)
	closeErr := l.file.file.Close()
	l.file = nil
	if unlockErr != nil {
		return unlockErr
	}
	return closeErr
}
