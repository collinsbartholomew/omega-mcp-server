package settings

import (
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func lookupFrom(home string, extra map[string]string) func(string) string {
	return func(key string) string {
		if key == "HOME" {
			return home
		}
		return extra[key]
	}
}

func testPath(t *testing.T) (string, string) {
	t.Helper()
	home := t.TempDir()
	return home, filepath.Join(home, ".config", "omega", "settings.json")
}

func TestLoadUsesDefaultsWhenFileMissing(t *testing.T) {
	home, path := testPath(t)
	loaded, err := Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if time.Duration(loaded.AutoServices.Interval) != 10*time.Minute {
		t.Errorf("interval = %v", time.Duration(loaded.AutoServices.Interval))
	}
	if loaded.AutoServices.Concurrency != 3 || loaded.AutoServices.ProbingEnabled != true {
		t.Errorf("defaults = %+v", loaded.AutoServices)
	}
	if len(loaded.Providers.Families) != 4 {
		t.Fatalf("families = %d", len(loaded.Providers.Families))
	}
	if loaded.MediaFix.Threshold != 2 || !loaded.MediaFix.Enabled {
		t.Errorf("media fix defaults = %+v", loaded.MediaFix)
	}
}

func TestFileOverridesDefaultsAndRejectsUnknownFields(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(`{"autoservices":{"interval":"5m","concurrency":8},"media_fix":{"threshold":5}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	loaded, err := Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if time.Duration(loaded.AutoServices.Interval) != 5*time.Minute || loaded.AutoServices.Concurrency != 8 {
		t.Errorf("file overrides not applied: %+v", loaded.AutoServices)
	}
	if loaded.MediaFix.Threshold != 5 || loaded.MediaFix.Keep != 1 {
		t.Errorf("partial section override = %+v", loaded.MediaFix)
	}

	if err := os.WriteFile(path, []byte(`{"autoservices":{"intervall":"5m"}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := Load(path, lookupFrom(home, nil)); err == nil || !strings.Contains(err.Error(), "unknown field") {
		t.Fatalf("typo was not rejected: %v", err)
	}
}

func TestEnvWinsOverFileAndClamps(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(`{"autoservices":{"interval":"5m"}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	loaded, err := Load(path, lookupFrom(home, map[string]string{"OMEGA_INTERVAL_SECONDS": "120"}))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if time.Duration(loaded.AutoServices.Interval) != 2*time.Minute {
		t.Errorf("env did not win: %v", time.Duration(loaded.AutoServices.Interval))
	}

	loaded, err = Load(path, lookupFrom(home, map[string]string{
		"OMEGA_INTERVAL_SECONDS": "1",
		"OMEGA_CONCURRENCY":      "1000",
	}))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if time.Duration(loaded.AutoServices.Interval) != 30*time.Second {
		t.Errorf("interval not clamped: %v", time.Duration(loaded.AutoServices.Interval))
	}
	if loaded.AutoServices.Concurrency != 64 {
		t.Errorf("concurrency not clamped: %d", loaded.AutoServices.Concurrency)
	}
}

func TestInvalidEnvRejected(t *testing.T) {
	home, path := testPath(t)
	for _, env := range []map[string]string{
		{"OMEGA_INTERVAL_SECONDS": "soon"},
		{"OMEGA_INTERVAL_SECONDS": "0"},
		{"OMEGA_CONCURRENCY": "many"},
		{"OMEGA_PROBING_ENABLED": "sometimes"},
	} {
		if _, err := Load(path, lookupFrom(home, env)); err == nil {
			t.Fatalf("expected error for %v", env)
		}
	}
}

func TestSaveRoundTripAndFileMode(t *testing.T) {
	home, path := testPath(t)
	original := Defaults(home)
	if err := Save(path, original); err != nil {
		t.Fatalf("save: %v", err)
	}
	info, err := os.Stat(path)
	if err != nil {
		t.Fatal(err)
	}
	if info.Mode().Perm()&0o077 != 0 {
		t.Errorf("settings file is readable by group/others: %04o", info.Mode().Perm())
	}
	loaded, err := Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if time.Duration(loaded.AutoServices.Interval) != time.Duration(original.AutoServices.Interval) {
		t.Error("round trip changed the interval")
	}
	if len(loaded.Providers.Families) != len(original.Providers.Families) {
		t.Error("round trip changed the provider families")
	}
}

func TestWriteDefaultsProducesCompleteDocument(t *testing.T) {
	home, path := testPath(t)
	if err := WriteDefaults(path); err != nil {
		t.Fatalf("write defaults: %v", err)
	}
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	var decoded map[string]any
	if err := json.Unmarshal(data, &decoded); err != nil {
		t.Fatalf("not valid JSON: %v", err)
	}
	for _, section := range []string{"autoservices", "media_fix", "providers", "feed", "logging", "server", "database", "storage", "nvidia", "mcp", "job"} {
		if _, ok := decoded[section]; !ok {
			t.Errorf("default document is missing section %q", section)
		}
	}
	_ = home
}

func TestValidateAggregatesProblems(t *testing.T) {
	s := Defaults("/home/test")
	s.AutoServices.BaseURL = "http://example.com/v1"
	s.Feed.Enabled = true
	s.Feed.AuthToken = ""
	s.Logging.Level = "loud"
	s.Providers.Families = append(s.Providers.Families, s.Providers.Families[0])
	err := s.Validate()
	if err == nil {
		t.Fatal("expected validation failure")
	}
	message := err.Error()
	for _, want := range []string{"autoservices.base_url", "feed.auth_token", "logging.level", "duplicate family prefix"} {
		if !strings.Contains(message, want) {
			t.Errorf("validation error missing %q: %s", want, message)
		}
	}
}

func TestDurationAndSizeJSON(t *testing.T) {
	var got struct {
		D Duration `json:"d"`
		S Size     `json:"s"`
	}
	if err := json.Unmarshal([]byte(`{"d":"1h30m","s":"512M"}`), &got); err != nil {
		t.Fatalf("unmarshal: %v", err)
	}
	if time.Duration(got.D) != 90*time.Minute {
		t.Errorf("duration = %v", time.Duration(got.D))
	}
	if int64(got.S) != 512<<20 {
		t.Errorf("size = %d", int64(got.S))
	}
	if err := json.Unmarshal([]byte(`{"d":600}`), &got); err != nil {
		t.Fatalf("numeric seconds: %v", err)
	}
	if time.Duration(got.D) != 10*time.Minute {
		t.Errorf("numeric duration = %v", time.Duration(got.D))
	}
	encoded, err := json.Marshal(Duration(45 * time.Minute))
	if err != nil || string(encoded) != `"45m0s"` {
		t.Errorf("marshal = %s, %v", encoded, err)
	}
}

// A bare number means seconds for Duration but bytes for Size: "timeout": 30
// and "max_db_bytes": 30 read very differently, pin both readings so the
// asymmetry stays intentional instead of being guessed at.
func TestBareNumberIsSecondsForDurationBytesForSize(t *testing.T) {
	var s Settings
	if err := json.Unmarshal([]byte(`{"nvidia":{"timeout":30},"media_fix":{"max_db_bytes":30}}`), &s); err != nil {
		t.Fatalf("unmarshal: %v", err)
	}
	if time.Duration(s.NVIDIA.Timeout) != 30*time.Second {
		t.Errorf("timeout = %v, want 30s (a bare duration number is seconds)", time.Duration(s.NVIDIA.Timeout))
	}
	if int64(s.MediaFix.MaxDBBytes) != 30 {
		t.Errorf("max_db_bytes = %d bytes, want 30 (a bare size number is bytes)", int64(s.MediaFix.MaxDBBytes))
	}
}

func TestWatcherReloadsOnChange(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(`{"autoservices":{"interval":"5m"}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	updates := make(chan time.Duration, 4)
	watcher := NewWatcher(path, 20*time.Millisecond, lookupFrom(home, nil), testLogger())
	go watcher.Run(ctx, func(s Settings) {
		updates <- time.Duration(s.AutoServices.Interval)
	})

	time.Sleep(60 * time.Millisecond) // let the watcher seed its state
	if err := os.WriteFile(path, []byte(`{"autoservices":{"interval":"7m"}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	select {
	case got := <-updates:
		if got != 7*time.Minute {
			t.Errorf("reloaded interval = %v", got)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("watcher did not report the change")
	}
}

func TestWatcherKeepsRunningSettingsOnInvalidEdit(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(`{"autoservices":{"interval":"5m"}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	reloads := make(chan struct{}, 4)
	watcher := NewWatcher(path, 20*time.Millisecond, lookupFrom(home, nil), testLogger())
	go watcher.Run(ctx, func(Settings) { reloads <- struct{}{} })

	time.Sleep(60 * time.Millisecond)
	if err := os.WriteFile(path, []byte(`{"autoservices":{"interval":"nonsense"}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	select {
	case <-reloads:
		t.Fatal("invalid settings were applied")
	case <-time.After(300 * time.Millisecond):
	}
}

func TestWatcherDetectsSameSizeEditWithinMtimeWindow(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	v1 := []byte(`{"autoservices":{"interval":"5m"}}`)
	v2 := []byte(`{"autoservices":{"interval":"6m"}}`) // exactly the same size as v1
	if err := os.WriteFile(path, v1, 0o600); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()

	updates := make(chan time.Duration, 4)
	watcher := NewWatcher(path, 10*time.Millisecond, lookupFrom(home, nil), testLogger())
	go watcher.Run(ctx, func(s Settings) {
		updates <- time.Duration(s.AutoServices.Interval)
	})

	time.Sleep(60 * time.Millisecond) // let the watcher seed its state from v1

	// v2 is the same size as v1; drag its mtime back to v1's so size+mtime
	// can no longer distinguish the two files. Only a content hash can.
	seeded, err := os.Stat(path)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, v2, 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.Chtimes(path, seeded.ModTime(), seeded.ModTime()); err != nil {
		t.Fatal(err)
	}

	select {
	case got := <-updates:
		if got != 6*time.Minute {
			t.Errorf("reloaded interval = %v, want 6m", got)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("watcher did not report the same-size change")
	}
}

func TestUpdateDefaultsAndEnv(t *testing.T) {
	home, path := testPath(t)
	loaded, err := Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if !loaded.Update.Enabled || !loaded.Update.RequireChecksum || !loaded.Update.AutoApply {
		t.Errorf("update defaults = %+v", loaded.Update)
	}
	if time.Duration(loaded.Update.CheckInterval) != 6*time.Hour {
		t.Errorf("check interval = %v", time.Duration(loaded.Update.CheckInterval))
	}

	loaded, err = Load(path, lookupFrom(home, map[string]string{
		"OMEGA_UPDATE_MANIFEST_URL": "https://example.com/latest.json",
		"OMEGA_UPDATE_AUTO_APPLY":   "false",
	}))
	if err != nil {
		t.Fatalf("load with env: %v", err)
	}
	if loaded.Update.ManifestURL != "https://example.com/latest.json" || loaded.Update.AutoApply {
		t.Errorf("update env overrides = %+v", loaded.Update)
	}
}

func TestUpdateRejectsInsecureManifestURL(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	body := `{"update":{"enabled":true,"manifest_url":"http://example.com/latest.json"}}`
	if err := os.WriteFile(path, []byte(body), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := Load(path, lookupFrom(home, nil)); err == nil || !strings.Contains(err.Error(), "update.manifest_url") {
		t.Fatalf("insecure manifest URL accepted: %v", err)
	}
}

func TestLoadBackfillsFamilyCapabilities(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	// File written before the capability fields existed.
	legacy := `{"providers":{"families":[{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-","base_url":"https://integrate.api.nvidia.com/v1"},
	{"prefix":"TOKENHARBOR","display_name":"Token Harbor","key_prefix":"thk_","base_url":"https://tokenharbor.ai/v1"}]}}`
	if err := os.WriteFile(path, []byte(legacy), 0o600); err != nil {
		t.Fatal(err)
	}
	loaded, err := Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	families := map[string]Family{}
	for _, family := range loaded.Providers.Families {
		families[family.Prefix] = family
	}
	if families["NVIDIA"].WireAPI != "chat" || families["NVIDIA"].HasPricing {
		t.Errorf("nvidia family not backfilled: %+v", families["NVIDIA"])
	}
	if families["TOKENHARBOR"].WireAPI != "responses" || !families["TOKENHARBOR"].HasPricing ||
		families["TOKENHARBOR"].TierURL == "" || !families["TOKENHARBOR"].FreeSuffix ||
		!families["TOKENHARBOR"].FreeModelsField {
		t.Errorf("tokenharbor family not backfilled: %+v", families["TOKENHARBOR"])
	}
}

// A settings file written before the DeepAI removal still loads: the
// deprecated key is dropped, not rejected.
func TestLoadDropsDeprecatedDeepAISections(t *testing.T) {
	path := filepath.Join(t.TempDir(), "settings.json")
	file := `{"autoservices":{"deepai":{"enabled":true,"path":"/tmp/pi"}},"clients":{"deepai":{"enabled":true,"path":"/tmp/pi2"}},"logging":{"level":"info"}}`
	if err := os.WriteFile(path, []byte(file), 0o600); err != nil {
		t.Fatal(err)
	}
	s, err := Load(path, func(string) string { return "" })
	if err != nil {
		t.Fatalf("Load: %v", err)
	}
	if !s.AutoServices.Zed.Enabled {
		t.Error("zed defaults must survive the deepai strip")
	}
	if s.Logging.Level != "info" {
		t.Errorf("level = %q", s.Logging.Level)
	}
}

// A settings file that reorders or lists a subset of the families must resolve
// each entry against its OWN prefix, not the position it lands on in the
// defaults array: otherwise a family inherits another family's base_url and
// the daemon sends that family's API key to a host it was never configured
// for.
func TestFamiliesResolveByIdentityNotIndex(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	// Token Harbor first, NVIDIA second: the reverse of the defaults order.
	file := `{"providers":{"families":[{"prefix":"TOKENHARBOR","display_name":"Token Harbor","key_prefix":"thk_"},{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-"}]}}`
	if err := os.WriteFile(path, []byte(file), 0o600); err != nil {
		t.Fatal(err)
	}
	loaded, err := Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if len(loaded.Providers.Families) != 2 {
		t.Fatalf("families = %d", len(loaded.Providers.Families))
	}
	if got := loaded.Providers.Families[0].BaseURL; got != "https://tokenharbor.ai/v1" {
		t.Errorf("tokenharbor base_url = %q, want its own endpoint", got)
	}
	if got := loaded.Providers.Families[1].BaseURL; got != "https://integrate.api.nvidia.com/v1" {
		t.Errorf("nvidia base_url = %q, want its own endpoint", got)
	}
	if !loaded.Providers.Families[0].HasPricing || loaded.Providers.Families[1].HasPricing {
		t.Errorf("capability flags leaked across families: %+v", loaded.Providers.Families)
	}
	if loaded.Providers.Families[0].WireAPI != "responses" || loaded.Providers.Families[1].WireAPI != "chat" {
		t.Errorf("wire_api leaked across families: %+v", loaded.Providers.Families)
	}

	// A single-entry file keeps only that family, with its own defaults.
	single := `{"providers":{"families":[{"prefix":"TOKENHARBOR","key_prefix":"thk_"}]}}`
	if err := os.WriteFile(path, []byte(single), 0o600); err != nil {
		t.Fatal(err)
	}
	loaded, err = Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load single: %v", err)
	}
	if len(loaded.Providers.Families) != 1 {
		t.Fatalf("families = %d, want 1", len(loaded.Providers.Families))
	}
	if got := loaded.Providers.Families[0].BaseURL; got != "https://tokenharbor.ai/v1" {
		t.Errorf("single-family base_url = %q", got)
	}

	// An unknown family keeps exactly what the file said.
	custom := `{"providers":{"families":[{"prefix":"MYLAB","display_name":"My Lab","key_prefix":"ml_","base_url":"https://api.mylab.example/v1"}]}}`
	if err := os.WriteFile(path, []byte(custom), 0o600); err != nil {
		t.Fatal(err)
	}
	loaded, err = Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load custom: %v", err)
	}
	if len(loaded.Providers.Families) != 1 {
		t.Fatalf("families = %d", len(loaded.Providers.Families))
	}
	if got := loaded.Providers.Families[0].BaseURL; got != "https://api.mylab.example/v1" {
		t.Errorf("custom base_url = %q", got)
	}
	if got := loaded.Providers.Families[0].KeyPrefix; got != "ml_" {
		t.Errorf("custom key_prefix = %q", got)
	}
}
