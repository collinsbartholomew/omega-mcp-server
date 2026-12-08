// Package fslock provides short-lived cross-process advisory locks for files
// that are read-modify-written by more than one Omega process (for example the
// memory session index shared by several MCP clients).
package fslock

import "errors"

// ErrBusy reports that another process currently holds the lock.
var ErrBusy = errors.New("lock is held by another process")

// Lock is an acquired exclusive advisory lock. osFile is an alias of os.File
// on Unix and wraps the handle plus OVERLAPPED state on Windows.
type Lock struct {
	file *osFile
}
