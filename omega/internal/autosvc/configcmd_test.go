package autosvc

import (
	"encoding/json"
	"io"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func captureStdout(t *testing.T, fn func() int) (int, string) {
	t.Helper()
	original := os.Stdout
	reader, writer, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	os.Stdout = writer
	code := fn()
	writer.Close()
	os.Stdout = original
	data, _ := io.ReadAll(reader)
	return code, string(data)
}

func TestConfigCommandLifecycle(t *testing.T) {
	home := t.TempDir()
	path := filepath.Join(home, "settings.json")
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", path)
	logger := discardLogger()

	if code := runConfigCommand([]string{"init"}, logger); code != 0 {
		t.Fatalf("init failed: %d", code)
	}
	if _, err := os.Stat(path); err != nil {
		t.Fatalf("settings file not created: %v", err)
	}
	if code := runConfigCommand([]string{"init"}, logger); code == 0 {
		t.Fatal("init without --force must refuse to overwrite")
	}
	if code := runConfigCommand([]string{"init", "--force"}, logger); code != 0 {
		t.Fatalf("init --force failed: %d", code)
	}

	if code := runConfigCommand([]string{"set", "autoservices.interval", "5m"}, logger); code != 0 {
		t.Fatalf("set failed: %d", code)
	}
	code, out := captureStdout(t, func() int {
		return runConfigCommand([]string{"get", "autoservices.interval"}, logger)
	})
	if code != 0 || strings.TrimSpace(out) != `"5m0s"` {
		t.Fatalf("get = %d %q", code, out)
	}

	// Invalid value: the file must stay untouched.
	before, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if code := runConfigCommand([]string{"set", "autoservices.base_url", "http://example.com/v1"}, logger); code == 0 {
		t.Fatal("invalid base URL was accepted")
	}
	after, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if string(before) != string(after) {
		t.Error("a rejected change still rewrote the file")
	}

	// unset restores the default.
	if code := runConfigCommand([]string{"unset", "autoservices.interval"}, logger); code != 0 {
		t.Fatalf("unset failed: %d", code)
	}
	code, out = captureStdout(t, func() int {
		return runConfigCommand([]string{"get", "autoservices.interval"}, logger)
	})
	if code != 0 || strings.TrimSpace(out) != `"10m0s"` {
		t.Fatalf("default not restored: %q", out)
	}

	if code := runConfigCommand([]string{"validate"}, logger); code != 0 {
		t.Fatalf("validate failed: %d", code)
	}
	code, out = captureStdout(t, func() int {
		return runConfigCommand([]string{"path"}, logger)
	})
	if code != 0 || strings.TrimSpace(out) != path {
		t.Fatalf("path = %q want %q", out, path)
	}
}

func TestConfigCommandRejectsUnknownKeyAndListIndex(t *testing.T) {
	home := t.TempDir()
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", filepath.Join(home, "settings.json"))
	logger := discardLogger()
	if code := runConfigCommand([]string{"init"}, logger); code != 0 {
		t.Fatal("init failed")
	}
	if code := runConfigCommand([]string{"set", "autoservices.nope", "1"}, logger); code == 0 {
		t.Fatal("unknown key accepted")
	}
	if code := runConfigCommand([]string{"set", "providers.families.9.enabled", "false"}, logger); code == 0 {
		t.Fatal("out-of-range index accepted")
	}
	if code := runConfigCommand([]string{"set", "providers.families.0.enabled", "false"}, logger); code != 0 {
		t.Fatal("valid list edit rejected")
	}
}

func TestConfigCommandResetDefaults(t *testing.T) {
	home := t.TempDir()
	path := filepath.Join(home, "settings.json")
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", path)
	logger := discardLogger()
	if code := runConfigCommand([]string{"init"}, logger); code != 0 {
		t.Fatal("init failed")
	}
	if code := runConfigCommand([]string{"set", "autoservices.concurrency", "9"}, logger); code != 0 {
		t.Fatal("set failed")
	}
	if code := runConfigCommand([]string{"reset-defaults", "--force"}, logger); code != 0 {
		t.Fatal("reset failed")
	}
	code, out := captureStdout(t, func() int {
		return runConfigCommand([]string{"get", "autoservices.concurrency"}, logger)
	})
	if code != 0 || strings.TrimSpace(out) != "3" {
		t.Fatalf("concurrency after reset = %q", out)
	}
}

// TestConfigSetDoesNotMaterializeDefaults proves that editing one key leaves
// the rest of the file alone: the defaults are not baked into the file.
func TestConfigSetDoesNotMaterializeDefaults(t *testing.T) {
	home := t.TempDir()
	path := filepath.Join(home, "settings.json")
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", path)
	logger := discardLogger()

	if code := runConfigCommand([]string{"set", "autoservices.interval", "5m"}, logger); code != 0 {
		t.Fatalf("set failed: %d", code)
	}
	doc := readSettingsDoc(t, path)
	if len(doc) != 1 {
		t.Fatalf("file holds %d top level sections, want only autoservices: %v", len(doc), doc)
	}
	autoservices, ok := doc["autoservices"].(map[string]any)
	if !ok {
		t.Fatalf("autoservices section missing: %v", doc)
	}
	if len(autoservices) != 1 {
		t.Fatalf("autoservices holds %d keys, want only interval: %v", len(autoservices), autoservices)
	}
	if autoservices["interval"] != "5m" {
		t.Errorf("interval = %v, want 5m", autoservices["interval"])
	}
}

// TestConfigUnsetRemovesTheKey proves that unset removes the key from the
// file (so the default applies again) instead of writing the default value.
func TestConfigUnsetRemovesTheKey(t *testing.T) {
	home := t.TempDir()
	path := filepath.Join(home, "settings.json")
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", path)
	logger := discardLogger()

	raw := `{"autoservices":{"interval":"5m"},"logging":{"level":"debug"}}`
	if err := os.WriteFile(path, []byte(raw), 0o600); err != nil {
		t.Fatal(err)
	}
	if code := runConfigCommand([]string{"unset", "autoservices.interval"}, logger); code != 0 {
		t.Fatalf("unset failed: %d", code)
	}
	doc := readSettingsDoc(t, path)
	autoservices, _ := doc["autoservices"].(map[string]any)
	if _, exists := autoservices["interval"]; exists {
		t.Errorf("interval still in the file: %v", autoservices)
	}
	if logging, _ := doc["logging"].(map[string]any); logging["level"] != "debug" {
		t.Errorf("an unrelated key was lost: %v", doc)
	}
	code, out := captureStdout(t, func() int {
		return runConfigCommand([]string{"get", "autoservices.interval"}, logger)
	})
	if code != 0 || strings.TrimSpace(out) != `"10m0s"` {
		t.Fatalf("default not restored: %d %q", code, out)
	}
}

// TestConfigUnsetRejectsUnknownAndMissingKeys proves the error cases.
func TestConfigUnsetRejectsUnknownAndMissingKeys(t *testing.T) {
	home := t.TempDir()
	path := filepath.Join(home, "settings.json")
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", path)
	logger := discardLogger()

	if err := os.WriteFile(path, []byte(`{"logging":{"level":"debug"}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	before, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	// A key that does not exist in the settings schema.
	if code := runConfigCommand([]string{"unset", "autoservices.nope"}, logger); code == 0 {
		t.Fatal("unknown key was unset")
	}
	// A key that exists in the schema but not in the file.
	if code := runConfigCommand([]string{"unset", "autoservices.interval"}, logger); code == 0 {
		t.Fatal("missing key was unset")
	}
	after, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if string(before) != string(after) {
		t.Error("a rejected unset still rewrote the file")
	}
}

// TestConfigShowRedactsSecrets proves that no raw secret reaches the output
// of `config show`, and that --raw still shows the real values.
func TestConfigShowRedactsSecrets(t *testing.T) {
	home := t.TempDir()
	path := filepath.Join(home, "settings.json")
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", path)
	logger := discardLogger()

	secrets := map[string]string{
		"feed.auth_token":                  "feed-token-secret",
		"bridge.auth_token":                "bridge-token-secret",
		"database.password":                "database-password-secret",
		"storage.access_key":               "storage-access-secret",
		"storage.secret_key":               "storage-secret-secret",
		"nvidia.api_key":                   "nvidia-key-secret",
		"providers.accounts.NVIDIA_AGENT1": "account-key-secret",
	}
	for key, value := range secrets {
		if code := runConfigCommand([]string{"set", key, value}, logger); code != 0 {
			t.Fatalf("set %s failed: %d", key, code)
		}
	}

	code, out := captureStdout(t, func() int {
		return runConfigCommand([]string{"show"}, logger)
	})
	if code != 0 {
		t.Fatalf("show failed: %d", code)
	}
	for key, value := range secrets {
		if strings.Contains(out, value) {
			t.Errorf("show leaked the secret of %s", key)
		}
	}
	if !strings.Contains(out, "REDACTED") {
		t.Error("show did not mark the secrets as redacted")
	}

	code, raw := captureStdout(t, func() int {
		return runConfigCommand([]string{"show", "--raw"}, logger)
	})
	if code != 0 {
		t.Fatalf("show --raw failed: %d", code)
	}
	for key, value := range secrets {
		if !strings.Contains(raw, value) {
			t.Errorf("show --raw did not show the secret of %s", key)
		}
	}
}

// TestConfigGetRedactsSecrets proves the single value command masks secrets
// too, unless --raw is given.
func TestConfigGetRedactsSecrets(t *testing.T) {
	home := t.TempDir()
	path := filepath.Join(home, "settings.json")
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", path)
	logger := discardLogger()

	if code := runConfigCommand([]string{"set", "nvidia.api_key", "nvidia-key-secret"}, logger); code != 0 {
		t.Fatalf("set failed: %d", code)
	}
	code, out := captureStdout(t, func() int {
		return runConfigCommand([]string{"get", "nvidia.api_key"}, logger)
	})
	if code != 0 {
		t.Fatalf("get failed: %d", code)
	}
	if strings.Contains(out, "nvidia-key-secret") {
		t.Errorf("get leaked the secret: %q", out)
	}
	code, out = captureStdout(t, func() int {
		return runConfigCommand([]string{"get", "nvidia.api_key", "--raw"}, logger)
	})
	if code != 0 || !strings.Contains(out, "nvidia-key-secret") {
		t.Errorf("get --raw = %d %q", code, out)
	}
}

// TestConfigInitUsesXDGBase proves the generated file carries the same paths
// the daemon uses: the XDG base, not a hardcoded ~/.config.
func TestConfigInitUsesXDGBase(t *testing.T) {
	home := t.TempDir()
	xdg := filepath.Join(home, "xdg-config")
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", "")
	t.Setenv("XDG_CONFIG_HOME", xdg)
	t.Setenv("XDG_STATE_HOME", filepath.Join(home, "xdg-state"))
	logger := discardLogger()

	want := filepath.Join(xdg, "omega", "settings.json")
	code, out := captureStdout(t, func() int {
		return runConfigCommand([]string{"init"}, logger)
	})
	if code != 0 {
		t.Fatalf("init failed: %d", code)
	}
	if strings.TrimSpace(out) != want {
		t.Fatalf("init wrote %q, want %q", strings.TrimSpace(out), want)
	}
	doc := readSettingsDoc(t, want)
	autoservices, _ := doc["autoservices"].(map[string]any)
	if got := autoservices["config_dir"]; got != filepath.Join(xdg, "crush") {
		t.Errorf("config_dir = %v, want %v", got, filepath.Join(xdg, "crush"))
	}
	if got := autoservices["state_dir"]; got != filepath.Join(home, "xdg-state", "omega-auto-services") {
		t.Errorf("state_dir = %v", got)
	}
}

// readSettingsDoc decodes the settings file into a generic document.
func readSettingsDoc(t *testing.T, path string) map[string]any {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("read %s: %v", path, err)
	}
	var doc map[string]any
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatalf("decode %s: %v", path, err)
	}
	return doc
}
