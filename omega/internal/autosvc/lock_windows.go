//go:build windows

package autosvc

import (
	"errors"
	"os"

	"golang.org/x/sys/windows"
)

// ErrLockBusy reports that another cycle already holds the daemon lock.
var ErrLockBusy = errors.New("another cycle is already running")

type fileLock struct {
	file       *os.File
	overlapped windows.Overlapped
}

// acquireLock takes an exclusive lock on the first byte of path via
// LockFileEx with LOCKFILE_FAIL_IMMEDIATELY. Windows releases the lock when
// the handle closes, so a crashed cycle cannot wedge the daemon.
func acquireLock(path string) (*fileLock, error) {
	file, err := os.OpenFile(path, os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		return nil, err
	}
	lock := &fileLock{file: file}
	err = windows.LockFileEx(
		windows.Handle(file.Fd()),
		windows.LOCKFILE_EXCLUSIVE_LOCK|windows.LOCKFILE_FAIL_IMMEDIATELY,
		0, 1, 0, &lock.overlapped,
	)
	if err != nil {
		file.Close()
		if errors.Is(err, windows.ERROR_LOCK_VIOLATION) {
			return nil, ErrLockBusy
		}
		return nil, err
	}
	return lock, nil
}

func (l *fileLock) Unlock() error {
	if l == nil || l.file == nil {
		return nil
	}
	unlockErr := windows.UnlockFileEx(windows.Handle(l.file.Fd()), 0, 1, 0, &l.overlapped)
	closeErr := l.file.Close()
	l.file = nil
	if unlockErr != nil {
		return unlockErr
	}
	return closeErr
}
