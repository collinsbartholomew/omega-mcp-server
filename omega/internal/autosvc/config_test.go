package autosvc

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"omega/internal/settings"
)

func lookupFrom(values map[string]string) func(string) string {
	return func(key string) string {
		return values[key]
	}
}

func TestLoadConfigDefaults(t *testing.T) {
	cfg, err := loadConfig(lookupFrom(map[string]string{
		"HOME":                testHome(),
		"NVIDIA_AGENT_1":      "nvapi-test-1",
		"NVIDIA_AGENT_2":      "nvapi-test-2",
		"TOKENHARBOR_AGENT_1": "thk_live_test",
	}))
	if err != nil {
		t.Fatalf("load config: %v", err)
	}

	if cfg.Interval != 10*time.Minute {
		t.Errorf("interval = %v", cfg.Interval)
	}
	if cfg.ProbeTimeout != 15*time.Minute {
		t.Errorf("probe timeout = %v", cfg.ProbeTimeout)
	}
	if cfg.ModelsTimeout != time.Minute {
		t.Errorf("models timeout = %v", cfg.ModelsTimeout)
	}
	if cfg.Concurrency != 3 {
		t.Errorf("concurrency = %d", cfg.Concurrency)
	}
	if cfg.MaxProbeConcurrency != 6 {
		t.Errorf("max probe concurrency = %d", cfg.MaxProbeConcurrency)
	}
	if cfg.HealthyRecheckInterval != time.Hour {
		t.Errorf("healthy recheck interval = %v", cfg.HealthyRecheckInterval)
	}
	if cfg.MediaRecheckInterval != 6*time.Hour {
		t.Errorf("media recheck interval = %v", cfg.MediaRecheckInterval)
	}
	if cfg.OverloadCooldown != 2*time.Minute {
		t.Errorf("overload cooldown = %v", cfg.OverloadCooldown)
	}
	if cfg.BaseURL != "https://integrate.api.nvidia.com/v1" {
		t.Errorf("base URL = %q", cfg.BaseURL)
	}
	if cfg.ConfigDir != filepath.Join(testHome(), ".config", "crush") {
		t.Errorf("config dir = %q", cfg.ConfigDir)
	}
	if cfg.StateDir != filepath.Join(testHome(), ".local", "state", "omega-auto-services") {
		t.Errorf("state dir = %q", cfg.StateDir)
	}
	if cfg.ProviderDir != filepath.Join(cfg.StateDir, "providers") {
		t.Errorf("provider dir = %q", cfg.ProviderDir)
	}
	if cfg.LockFile != filepath.Join(cfg.StateDir, "lock") {
		t.Errorf("lock file = %q", cfg.LockFile)
	}
	if cfg.StatusFile != filepath.Join(cfg.StateDir, "status.json") {
		t.Errorf("status file = %q", cfg.StatusFile)
	}

	if cfg.ZedSettingsPath != filepath.Join(testHome(), ".config", "zed", "settings.json") {
		t.Errorf("zed settings path = %q", cfg.ZedSettingsPath)
	}

	if len(cfg.Providers) != 3 {
		t.Fatalf("providers = %d (%+v)", len(cfg.Providers), cfg.Providers)
	}
	first := cfg.Providers[0]
	if first.ID != "nvidia1" || first.Name != "NVIDIA 1" {
		t.Errorf("first provider = %+v", first)
	}
	if first.Key != "nvapi-test-1" || first.KeyVar != "NVIDIA_AGENT_1" {
		t.Errorf("first provider key = %q var = %q", first.Key, first.KeyVar)
	}
	if first.BaseURL != "https://integrate.api.nvidia.com/v1" {
		t.Errorf("first base URL = %q", first.BaseURL)
	}
	if first.Primary != "nvidia/nemotron-3.5-super-vl-120b-a12b" || first.Small != "nvidia/nemotron-3.5-lightning-30b-a3b" {
		t.Errorf("first provider defaults = %+v", first)
	}
	second := cfg.Providers[1]
	if second.ID != "nvidia2" || second.KeyVar != "NVIDIA_AGENT_2" {
		t.Errorf("second provider = %+v", second)
	}
	third := cfg.Providers[2]
	if third.ID != "tokenharbor" || third.Name != "Token Harbor 1" {
		t.Errorf("third provider = %+v", third)
	}
	if third.BaseURL != "https://tokenharbor.ai/v1" || !third.FreeOnly || third.DefaultMaxTokens != 128000 {
		t.Errorf("tokenharbor defaults = %+v", third)
	}
}

// TestLoadConfigLegacyKeyFilesStillWork keeps hosts that still keep per-account
// key files working: a family with no environment accounts falls back to
// nim*.env / tokenharbor*.env.
func TestLoadConfigLegacyKeyFilesStillWork(t *testing.T) {
	configDir := t.TempDir()
	for name, body := range map[string]string{
		"tokenharbor.env":  "export TOKEN_HARBOR_API_KEY=thk_live_one\n",
		"tokenharbor2.env": "export TOKEN_HARBOR_API_KEY_2=thk_live_two\n",
		"tokenharborX.env": "export TOKEN_HARBOR_API_KEY_X=thk_live_x\n",
	} {
		if err := os.WriteFile(filepath.Join(configDir, name), []byte(body), 0o600); err != nil {
			t.Fatalf("write %s: %v", name, err)
		}
	}

	cfg, err := loadConfig(lookupFrom(map[string]string{
		"HOME":             testHome(),
		"OMEGA_CONFIG_DIR": configDir,
	}))
	if err != nil {
		t.Fatalf("load config: %v", err)
	}

	byID := map[string]Provider{}
	for _, provider := range cfg.Providers {
		byID[provider.ID] = provider
	}
	for _, id := range []string{"tokenharbor", "tokenharbor2"} {
		provider, ok := byID[id]
		if !ok {
			t.Fatalf("provider %s was not discovered from its key file: %+v", id, byID)
		}
		if provider.BaseURL != "https://tokenharbor.ai/v1" || !provider.FreeOnly {
			t.Errorf("%s = %+v", id, provider)
		}
	}
	if _, ok := byID["tokenharbor3"]; ok {
		t.Error("tokenharbor3 must not appear without a key")
	}
	if len(cfg.Warnings) == 0 {
		t.Error("the malformed tokenharborX.env should have produced a warning")
	}
}

// TestLoadConfigEnvBeatsLegacyKeyFile makes the environment authoritative: a
// family with any environment account ignores its legacy key files entirely.
func TestLoadConfigEnvBeatsLegacyKeyFile(t *testing.T) {
	configDir := t.TempDir()
	if err := os.WriteFile(filepath.Join(configDir, "tokenharbor.env"), []byte("export TOKEN_HARBOR_API_KEY=thk_live_legacy\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(configDir, "tokenharbor2.env"), []byte("export TOKEN_HARBOR_API_KEY_2=thk_live_legacy_two\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg, err := loadConfig(lookupFrom(map[string]string{
		"HOME":                testHome(),
		"OMEGA_CONFIG_DIR":    configDir,
		"TOKENHARBOR_AGENT_1": "thk_live_env",
	}))
	if err != nil {
		t.Fatalf("load config: %v", err)
	}
	if len(cfg.Providers) != 1 {
		t.Fatalf("providers = %+v", cfg.Providers)
	}
	if cfg.Providers[0].Key != "thk_live_env" || cfg.Providers[0].KeyFile != "" {
		t.Errorf("environment key did not win: %+v", cfg.Providers[0])
	}
}

// TestProviderFamiliesCanBeDisabled covers the kill switch for a whole family.
func TestProviderFamiliesCanBeDisabled(t *testing.T) {
	configDir := t.TempDir()
	if err := os.WriteFile(filepath.Join(configDir, "tokenharbor.env"), []byte("export TOKEN_HARBOR_API_KEY=thk_live_one\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg, err := loadConfig(lookupFrom(map[string]string{
		"HOME":                      testHome(),
		"OMEGA_CONFIG_DIR":          configDir,
		"TOKENHARBOR_AGENT_1":       "thk_live_env",
		"OMEGA_TOKENHARBOR_ENABLED": "false",
		"OMEGA_NVIDIA_ENABLED":      "false",
		"NVIDIA_AGENT_1":            "nvapi-test-1",
	}))
	if err != nil {
		t.Fatalf("load config: %v", err)
	}
	if len(cfg.Providers) != 0 {
		t.Fatalf("disabled families still produced providers: %+v", cfg.Providers)
	}
}

func TestLoadConfigXDGAndOverrides(t *testing.T) {
	values := map[string]string{
		"HOME":                         testHome(),
		"XDG_CONFIG_HOME":              testPath("/xdg-config"),
		"XDG_STATE_HOME":               testPath("/xdg-state"),
		"OMEGA_CONFIG_DIR":             testPath("/custom/config"),
		"OMEGA_STATE_DIR":              testPath("/custom/state"),
		"OMEGA_BASE_URL":               "http://127.0.0.1:1234/v1",
		"OMEGA_INTERVAL_SECONDS":       "120",
		"OMEGA_PROBE_TIMEOUT_SECONDS":  "600",
		"OMEGA_MODELS_TIMEOUT_SECONDS": "30",
		"OMEGA_CONCURRENCY":            "6",
		"NVIDIA_AGENT_1":               "nvapi-test-1",
	}
	cfg, err := loadConfig(lookupFrom(values))
	if err != nil {
		t.Fatalf("load config: %v", err)
	}

	if cfg.ConfigDir != testPath("/custom/config") || cfg.StateDir != testPath("/custom/state") {
		t.Errorf("directories = %q %q", cfg.ConfigDir, cfg.StateDir)
	}
	if cfg.Interval != 2*time.Minute || cfg.ProbeTimeout != 10*time.Minute || cfg.ModelsTimeout != 30*time.Second {
		t.Errorf("timeouts = %v %v %v", cfg.Interval, cfg.ProbeTimeout, cfg.ModelsTimeout)
	}
	if cfg.Concurrency != 6 {
		t.Errorf("concurrency = %d", cfg.Concurrency)
	}
	for _, provider := range cfg.Providers {
		if provider.BaseURL != "http://127.0.0.1:1234/v1" {
			t.Errorf("provider %s base URL = %q", provider.ID, provider.BaseURL)
		}
	}

	withoutOverrides := map[string]string{
		"HOME":            testHome(),
		"XDG_CONFIG_HOME": testPath("/xdg-config"),
		"XDG_STATE_HOME":  testPath("/xdg-state"),
	}
	cfg, err = loadConfig(lookupFrom(withoutOverrides))
	if err != nil {
		t.Fatalf("load config: %v", err)
	}
	if cfg.ConfigDir != filepath.Join(testPath("/xdg-config"), "crush") {
		t.Errorf("XDG config dir = %q", cfg.ConfigDir)
	}
	if cfg.StateDir != filepath.Join(testPath("/xdg-state"), "omega-auto-services") {
		t.Errorf("XDG state dir = %q", cfg.StateDir)
	}
}

func TestLoadConfigClampsMinimumsAndMaximums(t *testing.T) {
	cfg, err := loadConfig(lookupFrom(map[string]string{
		"HOME":                         testHome(),
		"OMEGA_INTERVAL_SECONDS":       "1",
		"OMEGA_PROBE_TIMEOUT_SECONDS":  "1",
		"OMEGA_MODELS_TIMEOUT_SECONDS": "1",
		"OMEGA_CONCURRENCY":            "1000",
	}))
	if err != nil {
		t.Fatalf("load config: %v", err)
	}
	if cfg.Interval != 30*time.Second {
		t.Errorf("interval = %v", cfg.Interval)
	}
	if cfg.ProbeTimeout != 30*time.Second {
		t.Errorf("probe timeout = %v", cfg.ProbeTimeout)
	}
	if cfg.ModelsTimeout != 5*time.Second {
		t.Errorf("models timeout = %v", cfg.ModelsTimeout)
	}
	if cfg.Concurrency != 64 {
		t.Errorf("concurrency = %d", cfg.Concurrency)
	}
}

func TestLoadConfigRejectsInvalidValues(t *testing.T) {
	tests := []struct {
		name  string
		key   string
		value string
	}{
		{name: "interval text", key: "OMEGA_INTERVAL_SECONDS", value: "soon"},
		{name: "interval zero", key: "OMEGA_INTERVAL_SECONDS", value: "0"},
		{name: "interval negative", key: "OMEGA_INTERVAL_SECONDS", value: "-5"},
		{name: "probe text", key: "OMEGA_PROBE_TIMEOUT_SECONDS", value: "later"},
		{name: "probe zero", key: "OMEGA_PROBE_TIMEOUT_SECONDS", value: "0"},
		{name: "models text", key: "OMEGA_MODELS_TIMEOUT_SECONDS", value: "quick"},
		{name: "models zero", key: "OMEGA_MODELS_TIMEOUT_SECONDS", value: "0"},
		{name: "concurrency text", key: "OMEGA_CONCURRENCY", value: "many"},
		{name: "concurrency zero", key: "OMEGA_CONCURRENCY", value: "0"},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			values := map[string]string{"HOME": testHome(), test.key: test.value}
			if _, err := loadConfig(lookupFrom(values)); err == nil {
				t.Fatalf("expected error for %s=%s", test.key, test.value)
			}
		})
	}
}

func TestLoadConfigEmptyValuesUseDefaults(t *testing.T) {
	cfg, err := loadConfig(lookupFrom(map[string]string{
		"HOME":                         testHome(),
		"OMEGA_INTERVAL_SECONDS":       "   ",
		"OMEGA_PROBE_TIMEOUT_SECONDS":  "",
		"OMEGA_MODELS_TIMEOUT_SECONDS": "",
		"OMEGA_CONCURRENCY":            "",
	}))
	if err != nil {
		t.Fatalf("load config: %v", err)
	}
	if cfg.Interval != 10*time.Minute || cfg.ProbeTimeout != 15*time.Minute || cfg.ModelsTimeout != time.Minute || cfg.Concurrency != 3 {
		t.Errorf("defaults = %v %v %v %d", cfg.Interval, cfg.ProbeTimeout, cfg.ModelsTimeout, cfg.Concurrency)
	}
}

func TestLoadConfigRejectsRelativeHome(t *testing.T) {
	if _, err := loadConfig(lookupFrom(map[string]string{"HOME": "relative/home"})); err == nil {
		t.Fatal("expected error for relative HOME")
	}
}

// A system unit starts with no HOME and Go's own home lookup only reads
// HOME, so the passwd database is what lets the daemon load its settings
// under systemd. This is the failure the sync pass hit: exit 2, no refresh.
func TestLoadConfigWithoutHomeEnv(t *testing.T) {
	dir := t.TempDir()
	settingsPath := filepath.Join(dir, "settings.json")
	if err := os.WriteFile(settingsPath, []byte(`{}`), 0o600); err != nil {
		t.Fatal(err)
	}
	t.Setenv("HOME", "")
	lookup := lookupFrom(map[string]string{"OMEGA_SETTINGS_FILE": settingsPath})
	cfg, err := loadConfig(lookup)
	if err != nil {
		t.Fatalf("load config without HOME: %v", err)
	}
	if cfg.Interval != 10*time.Minute {
		t.Errorf("interval = %v, want the 10m default", cfg.Interval)
	}
	if cfg.StateDir == "" {
		t.Error("state dir was not resolved")
	}
}

func TestLoadConfigErrorsWhenNoHomeIsKnowable(t *testing.T) {
	// An OMEGA_SETTINGS_FILE cannot save a run with no home at all: every
	// state and config path is derived from it.
	t.Setenv("HOME", "")
	t.Setenv("USERPROFILE", "")
	if _, err := settings.ResolveHome(func(string) string { return "" }); err == nil {
		t.Skip("this machine resolves a home without HOME (passwd lookup succeeded)")
	}
	if _, err := loadConfig(lookupFrom(map[string]string{"OMEGA_SETTINGS_FILE": "/tmp/settings.json"})); err == nil {
		t.Error("expected an error when no home can be resolved")
	}
}
