//go:build !windows

package autosvc

import (
	"errors"
	"os"
	"syscall"
)

// ErrLockBusy reports that another cycle already holds the daemon lock.
var ErrLockBusy = errors.New("another cycle is already running")

type fileLock struct {
	file *os.File
}

// acquireLock takes an exclusive advisory lock on path. On Unix this is
// flock(2): it is released automatically when the process dies, so a killed
// cycle cannot leave the daemon locked out.
func acquireLock(path string) (*fileLock, error) {
	file, err := os.OpenFile(path, os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		return nil, err
	}
	if err := syscall.Flock(int(file.Fd()), syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		file.Close()
		if errors.Is(err, syscall.EWOULDBLOCK) || errors.Is(err, syscall.EAGAIN) {
			return nil, ErrLockBusy
		}
		return nil, err
	}
	return &fileLock{file: file}, nil
}

func (l *fileLock) Unlock() error {
	if l == nil || l.file == nil {
		return nil
	}
	unlockErr := syscall.Flock(int(l.file.Fd()), syscall.LOCK_UN)
	closeErr := l.file.Close()
	l.file = nil
	if unlockErr != nil {
		return unlockErr
	}
	return closeErr
}
