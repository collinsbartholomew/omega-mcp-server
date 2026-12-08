package config

import (
	"os"
	"path/filepath"
	"testing"
	"time"
)

// isolate forces the environment-only path by pointing OMEGA_SETTINGS_FILE at a
// file that does not exist, so a settings file on the developer's machine
// cannot change the outcome.
func isolate(t *testing.T) {
	t.Helper()
	t.Setenv("OMEGA_SETTINGS_FILE", filepath.Join(t.TempDir(), "absent-settings.json"))
}

func TestLoadReturnsValidConfig(t *testing.T) {
	isolate(t)
	cfg, err := Load()
	if err != nil {
		t.Fatalf("Load() returned error: %v", err)
	}
	if cfg == nil {
		t.Fatal("Load() returned nil config")
	}
	if cfg.Server.Host == "" {
		t.Error("Server.Host should not be empty")
	}
	if cfg.Server.Port <= 0 {
		t.Error("Server.Port should be positive")
	}
	if cfg.NVIDIA.BaseURL == "" {
		t.Error("NVIDIA.BaseURL should not be empty")
	}
}

func TestLoadDefaults(t *testing.T) {
	isolate(t)
	cfg, err := Load()
	if err != nil {
		t.Fatalf("Load() returned error: %v", err)
	}
	if cfg.Database.Host != "localhost" {
		t.Errorf("expected default DB host localhost, got %s", cfg.Database.Host)
	}
	if cfg.Database.Port != 5432 {
		t.Errorf("expected default DB port 5432, got %d", cfg.Database.Port)
	}
	if cfg.NVIDIA.Timeout != 120*time.Second {
		t.Errorf("expected default NVIDIA timeout 120s, got %v", cfg.NVIDIA.Timeout)
	}
	if cfg.Job.WorkerCount != 4 {
		t.Errorf("expected default worker count 4, got %d", cfg.Job.WorkerCount)
	}
}

// TestLoadUsesSettingsFile proves the API/worker binaries honour the shared
// settings file when it exists, with environment variables still winning.
func TestLoadUsesSettingsFile(t *testing.T) {
	home := t.TempDir()
	path := filepath.Join(home, "omega", "settings.json")
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", path)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	body := `{"server":{"port":9123},"database":{"name":"from_file"},"job":{"worker_count":7}}`
	if err := os.WriteFile(path, []byte(body), 0o600); err != nil {
		t.Fatal(err)
	}

	cfg, err := Load()
	if err != nil {
		t.Fatalf("Load() returned error: %v", err)
	}
	if cfg.Server.Port != 9123 {
		t.Errorf("server port = %d, want 9123", cfg.Server.Port)
	}
	if cfg.Database.DBName != "from_file" {
		t.Errorf("database name = %q", cfg.Database.DBName)
	}
	if cfg.Job.WorkerCount != 7 {
		t.Errorf("worker count = %d, want 7", cfg.Job.WorkerCount)
	}

	t.Setenv("JOB_WORKER_COUNT", "11")
	cfg, err = Load()
	if err != nil {
		t.Fatalf("Load() with env override: %v", err)
	}
	if cfg.Job.WorkerCount != 11 {
		t.Errorf("environment must win over the file: %d", cfg.Job.WorkerCount)
	}
}
