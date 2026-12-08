package autosvc

import (
	"bytes"
	"errors"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

func TestAtomicWrite(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "file.txt")

	if err := atomicWrite(path, []byte("first"), 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}
	info, err := os.Stat(path)
	if err != nil {
		t.Fatalf("stat: %v", err)
	}
	assertPerm(t, info, 0o600)
	if got := string(readFile(t, path)); got != "first" {
		t.Errorf("content = %q", got)
	}

	if err := atomicWrite(path, []byte("second"), 0o600); err != nil {
		t.Fatalf("rewrite: %v", err)
	}
	if got := string(readFile(t, path)); got != "second" {
		t.Errorf("content = %q", got)
	}

	// A read-only destination must still be replaceable: Windows clears the
	// attribute and retries; a Unix rename ignores destination permissions.
	if err := os.Chmod(path, 0o444); err != nil {
		t.Fatalf("chmod read-only: %v", err)
	}
	if err := atomicWrite(path, []byte("third"), 0o600); err != nil {
		t.Fatalf("rewrite over read-only destination: %v", err)
	}
	if got := string(readFile(t, path)); got != "third" {
		t.Errorf("content = %q", got)
	}

	leftovers, err := filepath.Glob(filepath.Join(dir, ".omega-tmp-*"))
	if err != nil {
		t.Fatalf("glob: %v", err)
	}
	if len(leftovers) != 0 {
		t.Errorf("leftover temp files: %v", leftovers)
	}
}

func TestAtomicWriteMissingDirectory(t *testing.T) {
	path := filepath.Join(t.TempDir(), "missing", "file.txt")
	if err := atomicWrite(path, []byte("data"), 0o600); err == nil {
		t.Fatal("expected error")
	}
}

func TestEnsureDirs(t *testing.T) {
	cfg := testConfig(t)
	if err := ensureStateDirs(cfg); err != nil {
		t.Fatalf("ensure state dirs: %v", err)
	}
	if err := ensureConfigDir(cfg); err != nil {
		t.Fatalf("ensure config dir: %v", err)
	}
	for _, dir := range []string{cfg.StateDir, cfg.ProviderDir, cfg.ConfigDir} {
		info, err := os.Stat(dir)
		if err != nil {
			t.Fatalf("stat %s: %v", dir, err)
		}
		assertPerm(t, info, 0o700)
	}
}

func TestEnsureConfigDirTightensExistingPermissions(t *testing.T) {
	cfg := testConfig(t)
	if err := os.MkdirAll(cfg.ConfigDir, 0o755); err != nil {
		t.Fatalf("create config dir: %v", err)
	}
	if err := os.Chmod(cfg.ConfigDir, 0o755); err != nil {
		t.Fatalf("chmod: %v", err)
	}
	if err := ensureConfigDir(cfg); err != nil {
		t.Fatalf("ensure config dir: %v", err)
	}
	info, err := os.Stat(cfg.ConfigDir)
	if err != nil {
		t.Fatalf("stat: %v", err)
	}
	assertPerm(t, info, 0o700)
}

func TestReadLimited(t *testing.T) {
	path := filepath.Join(t.TempDir(), "data")
	if err := os.WriteFile(path, []byte("12345"), 0o600); err != nil {
		t.Fatalf("write: %v", err)
	}
	if _, err := readLimited(path, 5); err != nil {
		t.Errorf("exact limit: %v", err)
	}
	if _, err := readLimited(path, 4); err == nil {
		t.Error("expected error over limit")
	}
	if _, err := readLimited(filepath.Join(t.TempDir(), "missing"), 5); err == nil {
		t.Error("expected missing file error")
	}
}

func TestFileLock(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "lock")

	first, err := acquireLock(path)
	if err != nil {
		t.Fatalf("acquire first lock: %v", err)
	}
	if _, err := acquireLock(path); !errors.Is(err, ErrLockBusy) {
		t.Fatalf("second lock error = %v", err)
	}
	if err := first.Unlock(); err != nil {
		t.Fatalf("unlock: %v", err)
	}

	second, err := acquireLock(path)
	if err != nil {
		t.Fatalf("acquire after unlock: %v", err)
	}
	if err := second.Unlock(); err != nil {
		t.Fatalf("unlock second: %v", err)
	}
}

func TestCheckKeyPermissions(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("checkKeyPermissions is a no-op on Windows: mode bits are synthesized")
	}
	tests := []struct {
		mode    os.FileMode
		wantLog bool
	}{
		{mode: 0o600, wantLog: false},
		{mode: 0o640, wantLog: true},
		{mode: 0o604, wantLog: true},
		{mode: 0o644, wantLog: true},
	}
	for _, test := range tests {
		path := filepath.Join(t.TempDir(), "nim.env")
		if err := os.WriteFile(path, []byte("NVIDIA_NIM_API_KEY=secret-value\n"), 0o600); err != nil {
			t.Fatalf("write: %v", err)
		}
		if err := os.Chmod(path, test.mode); err != nil {
			t.Fatalf("chmod: %v", err)
		}
		var logs bytes.Buffer
		checkKeyPermissions(path, bufferLogger(&logs))
		if test.wantLog && !strings.Contains(logs.String(), "readable by group or others") {
			t.Errorf("mode %04o: expected warning, got %q", test.mode, logs.String())
		}
		if !test.wantLog && logs.Len() != 0 {
			t.Errorf("mode %04o: unexpected log %q", test.mode, logs.String())
		}
		if strings.Contains(logs.String(), "secret-value") {
			t.Error("secret leaked into logs")
		}
	}
}
