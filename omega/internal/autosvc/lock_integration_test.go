//go:build !windows

package autosvc

// lock_integration_test.go drives the real binary to prove the two lock
// behaviours the sync unit depends on: `once` waits for an in-flight pass
// instead of failing, and the idle daemon does not hold the lock. The binary
// is built into a temp dir by the test itself, so nothing outside the module
// is assumed.

import (
	"context"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"syscall"
	"testing"
	"time"
)

var (
	buildOnce sync.Once
	builtPath string
	buildErr  error
)

// moduleRoot walks up from this file to the directory holding go.mod, so the
// build runs from the module root regardless of the test's working directory.
func moduleRoot(t *testing.T) string {
	t.Helper()
	_, self, _, _ := runtime.Caller(0)
	dir := filepath.Dir(self)
	for {
		if _, err := os.Stat(filepath.Join(dir, "go.mod")); err == nil {
			return dir
		}
		parent := filepath.Dir(dir)
		if parent == dir {
			t.Fatal("no go.mod found above the test file")
		}
		dir = parent
	}
}

// daemonBinary builds cmd/auto-services once per test run into a temp dir.
func daemonBinary(t *testing.T) string {
	t.Helper()
	buildOnce.Do(func() {
		dir, err := os.MkdirTemp("", "omega-lock-test-")
		if err != nil {
			buildErr = err
			return
		}
		out := filepath.Join(dir, "omega-auto-services")
		cmd := exec.Command("go", "build", "-o", out, "./cmd/auto-services")
		cmd.Dir = moduleRoot(t)
		if built, err := cmd.CombinedOutput(); err != nil {
			buildErr = err
			t.Logf("go build output:\n%s", built)
			return
		}
		builtPath = out
	})
	if buildErr != nil {
		t.Skipf("cannot build the daemon binary: %v", buildErr)
	}
	return builtPath
}

// lockedSettings writes a settings file that loads a valid configuration with
// probing disabled, so a pass exits right after taking the lock.
func lockedSettings(t *testing.T, stateDir string, interval string) string {
	t.Helper()
	settings := map[string]any{
		"autoservices": map[string]any{
			"probing_enabled": false,
			"interval":        interval,
			"reload_interval": "0",
		},
		"providers": map[string]any{
			"families": []any{
				map[string]any{
					"prefix":       "NVIDIA",
					"display_name": "NVIDIA",
					"key_prefix":   "nvapi-",
					"base_url":     "https://integrate.api.nvidia.com/v1",
				},
			},
			"accounts":  map[string]any{},
			"keys_file": "",
		},
		"feed":      map[string]any{"enabled": false, "port": 3010},
		"limits":    map[string]any{"enabled": false},
		"media_fix": map[string]any{"enabled": false},
	}
	body, err := json.Marshal(settings)
	if err != nil {
		t.Fatalf("marshal settings: %v", err)
	}
	path := filepath.Join(stateDir, "settings.json")
	if err := os.WriteFile(path, body, 0o600); err != nil {
		t.Fatalf("write settings: %v", err)
	}
	return path
}

// TestOnceWaitsForDaemonLock: a held lock is waited out, not failed on. Before
// the fix the sync unit exited with "another cycle is already running" the
// moment a daemon sweep or refresh held the lock.
func TestOnceWaitsForDaemonLock(t *testing.T) {
	binary := daemonBinary(t)
	stateDir := t.TempDir()
	settingsPath := lockedSettings(t, stateDir, "10m")
	lockFile := filepath.Join(stateDir, "lock")

	held, err := os.OpenFile(lockFile, os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		t.Fatalf("open lock file: %v", err)
	}
	defer held.Close()
	if err := syscall.Flock(int(held.Fd()), syscall.LOCK_EX); err != nil {
		t.Fatalf("acquire flock: %v", err)
	}
	released := make(chan struct{})
	go func() {
		time.Sleep(300 * time.Millisecond)
		_ = syscall.Flock(int(held.Fd()), syscall.LOCK_UN)
		close(released)
	}()

	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, binary, "once")
	cmd.Env = []string{
		"HOME=" + stateDir,
		"OMEGA_SETTINGS_FILE=" + settingsPath,
		"OMEGA_PROBING_ENABLED=false",
		"OMEGA_PROJECT_ROOTS=",
	}
	output, err := cmd.CombinedOutput()
	<-released

	if err != nil {
		t.Fatalf("once exited with %v; output:\n%s", err, output)
	}
	out := string(output)
	if !strings.Contains(out, "probing disabled; nothing to do") {
		t.Errorf("once never reached the probing check; output:\n%s", out)
	}
	if strings.Contains(out, "acquire lock") {
		t.Errorf("once failed on the lock instead of waiting; output:\n%s", out)
	}
}

// TestDaemonYieldsLockWhileIdle: the running daemon takes the lock per pass
// and releases it between passes, which is what lets the sync unit run at all.
func TestDaemonYieldsLockWhileIdle(t *testing.T) {
	binary := daemonBinary(t)
	stateDir := t.TempDir()
	settingsPath := lockedSettings(t, stateDir, "1s")

	cmd := exec.Command(binary, "run")
	cmd.Env = []string{
		"HOME=" + stateDir,
		"OMEGA_SETTINGS_FILE=" + settingsPath,
		"OMEGA_PROBING_ENABLED=false",
		"OMEGA_PROJECT_ROOTS=",
	}
	if err := cmd.Start(); err != nil {
		t.Fatalf("start daemon: %v", err)
	}

	// The daemon finishes its startup writes and enters the idle loop; the
	// lock must already be free by then. Sampling it from this process is the
	// observable half of the lock-yield refactor.
	time.Sleep(5 * time.Second)

	lockFile := filepath.Join(stateDir, "lock")
	probe, err := os.OpenFile(lockFile, os.O_CREATE|os.O_RDWR, 0o600)
	if err != nil {
		t.Fatalf("open lock file: %v", err)
	}
	if err := syscall.Flock(int(probe.Fd()), syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		t.Errorf("the idle daemon still holds the lock: %v", err)
	} else {
		_ = syscall.Flock(int(probe.Fd()), syscall.LOCK_UN)
	}
	probe.Close()

	if err := cmd.Process.Signal(syscall.SIGTERM); err != nil {
		t.Errorf("send SIGTERM: %v", err)
	}
	done := make(chan error, 1)
	go func() { done <- cmd.Wait() }()
	select {
	case <-done:
	case <-time.After(15 * time.Second):
		t.Error("daemon did not exit after SIGTERM")
		_ = cmd.Process.Kill()
		<-done
	}
}
