package autosvc

import (
	"errors"
	"fmt"
	"io"
	"log/slog"
	"math/rand"
	"os"
	"path/filepath"
	"runtime"
	"time"
)

func ensureStateDirs(cfg Config) error {
	for _, dir := range []string{cfg.StateDir, cfg.ProviderDir} {
		if err := os.MkdirAll(dir, 0o700); err != nil {
			return err
		}
		if err := os.Chmod(dir, 0o700); err != nil {
			return err
		}
	}
	return nil
}

func ensureConfigDir(cfg Config) error {
	if err := os.MkdirAll(cfg.ConfigDir, 0o700); err != nil {
		return err
	}
	return os.Chmod(cfg.ConfigDir, 0o700)
}

func atomicWrite(path string, data []byte, perm os.FileMode) error {
	dir := filepath.Dir(path)
	file, err := os.CreateTemp(dir, ".omega-tmp-*")
	if err != nil {
		return err
	}
	tmp := file.Name()
	defer func() {
		if tmp != "" {
			os.Remove(tmp)
		}
	}()

	if err := file.Chmod(perm); err != nil {
		file.Close()
		return err
	}
	if _, err := file.Write(data); err != nil {
		file.Close()
		return err
	}
	if err := file.Sync(); err != nil {
		file.Close()
		return err
	}
	if err := file.Close(); err != nil {
		return err
	}
	if err := replaceFile(tmp, path); err != nil {
		return err
	}
	tmp = ""

	if dirFile, err := os.Open(dir); err == nil {
		if err := dirFile.Sync(); err != nil {
			dirFile.Close()
			return err
		}
		dirFile.Close()
	}
	return nil
}

func readLimited(path string, limit int64) ([]byte, error) {
	file, err := os.Open(path)
	if err != nil {
		return nil, err
	}
	defer file.Close()

	info, err := file.Stat()
	if err != nil {
		return nil, err
	}
	if info.Size() > limit {
		return nil, fmt.Errorf("%s exceeds %d bytes", path, limit)
	}
	return io.ReadAll(io.LimitReader(file, limit))
}

func checkKeyPermissions(path string, logger *slog.Logger) {
	// Windows has no POSIX mode bits; os.FileMode there is synthesized and
	// would produce a false warning.
	if runtime.GOOS == "windows" {
		return
	}
	info, err := os.Stat(path)
	if err != nil {
		return
	}
	if info.Mode().Perm()&0o077 != 0 {
		logger.Warn("key file is readable by group or others", "path", path, "mode", fmt.Sprintf("%04o", info.Mode().Perm()))
	}
}

// acquireLockWait waits up to the timeout for the daemon lock instead of
// failing immediately. A probe cycle can hold the lock for a long time (media
// probes are slow by design), and an operator running a write command by hand
// during a cycle should queue, not be turned away.
func acquireLockWait(path string, timeout time.Duration) (*fileLock, error) {
	deadline := time.Now().Add(timeout)
	for {
		lock, err := acquireLock(path)
		if err == nil {
			return lock, nil
		}
		if !errors.Is(err, ErrLockBusy) || !time.Now().Before(deadline) {
			return nil, err
		}
		jitter := 150 + rand.Intn(200) // 150-350ms
		time.Sleep(time.Duration(jitter) * time.Millisecond)
	}
}

// releaseAndReacquire releases the daemon lock for the duration of fn and
// installs the reacquired lock back into *lock. Storing the result is the
// point: Unlock closes the old lock object, so a replacement that is thrown
// away is dropped by the garbage collector and the daemon wakes from a long
// sweep holding nothing — the next sweep then finds its own lock busy and
// fails to take it back.
func releaseAndReacquire(lock **fileLock, path string, timeout time.Duration, fn func()) error {
	if *lock != nil {
		_ = (*lock).Unlock()
		*lock = nil
	}
	fn()
	reacquired, err := acquireLockWait(path, timeout)
	if err != nil {
		return err
	}
	*lock = reacquired
	return nil
}
