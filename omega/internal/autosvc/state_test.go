package autosvc

import (
	"encoding/json"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
	"time"
)

func writeTestFile(t *testing.T, path, content string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatalf("create directory: %v", err)
	}
	if err := os.WriteFile(path, []byte(content), 0o600); err != nil {
		t.Fatalf("write %s: %v", path, err)
	}
}

func TestShellQuote(t *testing.T) {
	tests := map[string]string{
		"plain": "'plain'",
		"a b":   "'a b'",
		"it's":  `'it'\''s'`,
	}
	for input, want := range tests {
		if got := shellQuote(input); got != want {
			t.Errorf("shellQuote(%q) = %q, want %q", input, got, want)
		}
	}
}

func TestBuildAllowlist(t *testing.T) {
	provider := Provider{
		ID:      "nvidia1",
		Primary: "nvidia/nemotron-3-ultra-550b-a55b",
		Small:   "nvidia/nemotron-3.5-lightning-30b-a3b",
	}
	available := []string{
		"nvidia/z",
		"nvidia/nemotron-3.5-lightning-30b-a3b",
		"meta/llama",
		"nvidia/nemotron-3-ultra-550b-a55b",
	}
	want := strings.Join([]string{
		"model add 'nvidia1/meta/llama' --name 'llama' --supports-images false --max-attachments 0 --reasoning-effort max",
		"model add 'nvidia1/nvidia/nemotron-3-ultra-550b-a55b' --name 'nemotron-3-ultra-550b-a55b' --supports-images false --max-attachments 0 --reasoning-effort max --context-window 1048576 --default-max-tokens 32768",
		"model add 'nvidia1/nvidia/nemotron-3.5-lightning-30b-a3b' --name 'nemotron-3.5-lightning-30b-a3b' --supports-images false --max-attachments 0 --reasoning-effort max --context-window 1048576 --default-max-tokens 16384",
		"model add 'nvidia1/nvidia/z' --name 'z' --supports-images false --max-attachments 0 --reasoning-effort max",
		"model large 'nvidia1/nvidia/nemotron-3-ultra-550b-a55b'",
		"model small 'nvidia1/nvidia/nemotron-3.5-lightning-30b-a3b'",
		"",
	}, "\n")

	if got := string(buildAllowlist(provider, available)); got != want {
		t.Errorf("allowlist mismatch\n got:\n%s\nwant:\n%s", got, want)
	}
}

func TestBuildAllowlistFallbackDefaults(t *testing.T) {
	provider := Provider{
		ID:      "nvidia1",
		Primary: "org/preferred",
		Small:   "org/smallpref",
	}
	got := string(buildAllowlist(provider, []string{"org/b", "org/a"}))
	want := strings.Join([]string{
		"model add 'nvidia1/org/a' --name 'a' --supports-images false --max-attachments 0 --reasoning-effort max",
		"model add 'nvidia1/org/b' --name 'b' --supports-images false --max-attachments 0 --reasoning-effort max",
		"model large 'nvidia1/org/a'",
		"model small 'nvidia1/org/b'",
		"",
	}, "\n")
	if got != want {
		t.Errorf("allowlist mismatch\n got:\n%s\nwant:\n%s", got, want)
	}
}

func TestContextWindowForModel(t *testing.T) {
	tests := map[string]int{
		"bigcode/starcoder2-15b":                        16384,
		"google/gemma-3-12b-it":                         131072,
		"google/gemma-3-4b-it":                          131072,
		"minimaxai/minimax-m3.1-flash":                  262144,
		"mistralai/mistral-large-4-1t-a52b":             262144,
		"moonshotai/kimi-k3.1-pro":                      1048576,
		"nvidia/ising-calibration-1.5-31b":              262144,
		"nvidia/llama-3.1-nemoguard-8b-topic-control":   131072,
		"nvidia/llama-3.1-nemotron-safety-guard-8b-v3":  8192,
		"nvidia/nemotron-3-nano-omni-30b-a3b-reasoning": 262144,
		"nvidia/nemotron-3-ultra-550b-a55b":             1048576,
		"nvidia/nemotron-3.5-bolt-e4b":                  65536,
		"nvidia/nemotron-3.5-content-safety":            131072,
		"nvidia/nemotron-3.5-lightning-30b-a3b":         1048576,
		"nvidia/nemotron-3.5-super-vl-120b-a12b":        262144,
		"nvidia/riva-translate-4b-instruct-v2":          8192,
		"poolside/laguna-xs-2.1":                        262144,
		"stepfun-ai/step-5-preview":                     1048576,
		"z-ai/glm-5.3-flash":                            1048576,
		"org/unverified":                                0,
	}
	for id, want := range tests {
		if got := contextWindowForModel(id); got != want {
			t.Errorf("contextWindowForModel(%q) = %d, want %d", id, got, want)
		}
	}
}

func TestBuildAllowlistWithoutPrimary(t *testing.T) {
	provider := Provider{ID: "nvidia2"}
	got := string(buildAllowlist(provider, []string{"org/a"}))
	want := "model add 'nvidia2/org/a' --name 'a' --supports-images false --max-attachments 0 --reasoning-effort max\n"
	if got != want {
		t.Errorf("allowlist = %q, want %q", got, want)
	}
}

func TestBuildAllowlistEmpty(t *testing.T) {
	provider := Provider{ID: "nvidia1", Primary: "org/a", Small: "org/b"}
	if got := buildAllowlist(provider, nil); len(got) != 0 {
		t.Errorf("allowlist = %q", got)
	}
}

func TestModelSupportsVision(t *testing.T) {
	vision := []string{
		"meta/llama-3.2-90b-vision-instruct",
		"microsoft/phi-3-vision-128k-instruct",
		"microsoft/kosmos-2",
		"adept/fuyu-8b",
		"nvidia/neva-22b",
		"nvidia/vila",
		"nvidia/nvclip",
		"google/deplot",
		"nvidia/nemotron-3.5-super-vl-120b-a12b",
		"nvidia/nemotron-3-nano-omni-30b-a3b-reasoning",
		"meta/llama-guard-4-12b",
		"qwen/qwen2.5-vl-72b-instruct",
		"openai/gpt-4o",
	}
	textOnly := []string{
		"bigcode/starcoder2-15b",
		"meta/codellama-70b",
		"mistralai/mixtral-8x22b-v0.1",
		"zyphra/zamba2-7b-instruct",
		"google/gemma-3-12b-it",
		"google/gemma-4-31b-it",
		"minimaxai/minimax-m3.1-flash",
		"stepfun-ai/step-5-preview",
		"meta/llama-3.3-70b-instruct",
		"mistralai/mistral-small-3.1",
		"deepseek-ai/deepseek-v4.1-flash",
		"nvidia/ai-synthetic-video-detector",
	}
	for _, id := range vision {
		if !modelSupportsVision(id) {
			t.Errorf("modelSupportsVision(%q) = false, want true", id)
		}
	}
	for _, id := range textOnly {
		if modelSupportsVision(id) {
			t.Errorf("modelSupportsVision(%q) = true, want false", id)
		}
	}
}

func TestBuildAllowlistVisionFlags(t *testing.T) {
	t.Setenv("OMEGA_FORCE_VISION", "true") // must be ignored: no force override anymore
	provider := Provider{ID: "nvidia4"}
	available := []string{
		"meta/llama-3.2-90b-vision-instruct",
		"bigcode/starcoder2-15b",
		"nvidia/nemotron-3.5-super-vl-120b-a12b",
		"google/gemma-3-12b-it",
	}
	want := strings.Join([]string{
		"model add 'nvidia4/bigcode/starcoder2-15b' --name 'starcoder2-15b' --supports-images false --max-attachments 0 --reasoning-effort max --context-window 16384",
		"model add 'nvidia4/google/gemma-3-12b-it' --name 'gemma-3-12b-it' --supports-images false --max-attachments 0 --reasoning-effort max --context-window 131072",
		"model add 'nvidia4/meta/llama-3.2-90b-vision-instruct' --name 'llama-3.2-90b-vision-instruct' --supports-images true --max-attachments 0 --reasoning-effort max",
		"model add 'nvidia4/nvidia/nemotron-3.5-super-vl-120b-a12b' --name 'nemotron-3.5-super-vl-120b-a12b' --supports-images true --max-attachments 0 --reasoning-effort max --context-window 262144",
		"",
	}, "\n")
	if got := string(buildAllowlist(provider, available)); got != want {
		t.Errorf("allowlist mismatch\n got:\n%s\nwant:\n%s", got, want)
	}
}

func TestLoadRCModels(t *testing.T) {
	path := filepath.Join(t.TempDir(), "nvidia1-models.rc")
	writeTestFile(t, path, strings.Join([]string{
		"# generated",
		"model add 'nvidia1/org/a' --name 'a' --supports-images false --max-attachments 0 --reasoning-effort max",
		`model add "nvidia1/org/b"`,
		"model add nvidia1/org/c --name c",
		"model add 'nvidia2/org/wrong' --name 'wrong'",
		"model large 'nvidia1/org/a'",
		"",
	}, "\n"))

	state, ok := loadRCModels(path, "nvidia1")
	if !ok {
		t.Fatal("expected models")
	}
	if state.Models["org/a"].Status != StatusOK {
		t.Errorf("org/a = %+v", state.Models["org/a"])
	}
	if state.Models["org/b"].Status != StatusOK {
		t.Errorf("org/b = %+v", state.Models["org/b"])
	}
	if state.Models["org/c"].Status != StatusOK {
		t.Errorf("org/c = %+v", state.Models["org/c"])
	}
	if _, exists := state.Models["org/wrong"]; exists {
		t.Error("wrong provider prefix was accepted")
	}
	if len(state.Models) != 3 {
		t.Errorf("models = %d", len(state.Models))
	}
}

func TestFirstShellToken(t *testing.T) {
	tests := []struct {
		input   string
		want    string
		wantErr bool
	}{
		{input: "'nvidia1/a' --name 'a'", want: "nvidia1/a"},
		{input: `"nvidia1/b" --name "b"`, want: "nvidia1/b"},
		{input: "nvidia1/c --name c", want: "nvidia1/c"},
		{input: "", wantErr: true},
		{input: "'unterminated", wantErr: true},
	}
	for _, test := range tests {
		got, err := firstShellToken(test.input)
		if test.wantErr {
			if err == nil {
				t.Errorf("expected error for %q, got %q", test.input, got)
			}
			continue
		}
		if err != nil || got != test.want {
			t.Errorf("firstShellToken(%q) = %q, %v", test.input, got, err)
		}
	}
}

func TestLoadProviderStateJSON(t *testing.T) {
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, "")
	writeTestFile(t, filepath.Join(cfg.ProviderDir, "nvidia1.state.json"), `{
  "updated_at": "2026-01-02T03:04:05Z",
  "models": {
    "a": {"status": "ok", "consecutive_failures": 0},
    "b": {"status": "fail", "consecutive_failures": 2},
    "c": {"status": "weird", "consecutive_failures": -4},
    "d": {"status": "ok", "consecutive_failures": 99999999}
  }
}`)

	state, source := loadProviderState(cfg, provider, discardLogger())
	if source != "json" {
		t.Errorf("source = %q", source)
	}
	if state.Models["a"].Status != StatusOK {
		t.Errorf("a = %+v", state.Models["a"])
	}
	if state.Models["b"].Status != StatusFail || state.Models["b"].ConsecutiveFailures != 2 {
		t.Errorf("b = %+v", state.Models["b"])
	}
	if state.Models["c"].Status != StatusFail || state.Models["c"].ConsecutiveFailures != 0 {
		t.Errorf("c = %+v", state.Models["c"])
	}
	if state.Models["d"].ConsecutiveFailures != 1_000_000 {
		t.Errorf("d = %+v", state.Models["d"])
	}
}

func TestLoadProviderStateCorruptJSONFallsBackToTSV(t *testing.T) {
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, "")
	writeTestFile(t, filepath.Join(cfg.ProviderDir, "nvidia1.state.json"), "{not json")
	writeTestFile(t, filepath.Join(cfg.ProviderDir, "nvidia1.status.tsv"), "a\tok\t0\t1700000000\n")

	state, source := loadProviderState(cfg, provider, discardLogger())
	if source != "legacy" {
		t.Errorf("source = %q", source)
	}
	if state.Models["a"].Status != StatusOK {
		t.Errorf("a = %+v", state.Models["a"])
	}
}

func TestLoadLegacyTSV(t *testing.T) {
	path := filepath.Join(t.TempDir(), "nvidia1.status.tsv")
	writeTestFile(t, path, strings.Join([]string{
		"a\tok\t0\t1700000000",
		"b\tfail\t3\t",
		"malformed line",
		"\tonly-empty-id\t1\t0",
		"c\tweird\t-5\tnot-a-number",
		"",
	}, "\n"))

	state, ok := loadLegacyTSV(path)
	if !ok {
		t.Fatal("expected legacy state")
	}
	if state.Models["a"].Status != StatusOK || !state.Models["a"].CheckedAt.Equal(time.Unix(1_700_000_000, 0)) {
		t.Errorf("a = %+v", state.Models["a"])
	}
	if state.Models["b"].Status != StatusFail || state.Models["b"].ConsecutiveFailures != 3 {
		t.Errorf("b = %+v", state.Models["b"])
	}
	if state.Models["c"].Status != StatusFail || state.Models["c"].ConsecutiveFailures != 0 {
		t.Errorf("c = %+v", state.Models["c"])
	}
	if len(state.Models) != 3 {
		t.Errorf("models = %d", len(state.Models))
	}
}

func TestLoadLegacyTSVEmpty(t *testing.T) {
	path := filepath.Join(t.TempDir(), "empty.tsv")
	writeTestFile(t, path, "")
	if _, ok := loadLegacyTSV(path); ok {
		t.Fatal("expected no legacy state from an empty file")
	}
}

func TestLoadProviderStateFallsBackToRC(t *testing.T) {
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, "")
	writeTestFile(t, filepath.Join(cfg.ConfigDir, "nvidia1-models.rc"), "model add 'nvidia1/a' --name 'a'\n")

	state, source := loadProviderState(cfg, provider, discardLogger())
	if source != "rc" {
		t.Errorf("source = %q", source)
	}
	if !reflect.DeepEqual(state.OKIDs(), []string{"a"}) {
		t.Errorf("models = %v", state.OKIDs())
	}
}

func TestLoadProviderStateEmpty(t *testing.T) {
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, "")
	state, source := loadProviderState(cfg, provider, discardLogger())
	if source != "none" {
		t.Errorf("source = %q", source)
	}
	if state.Models == nil || len(state.Models) != 0 {
		t.Errorf("models = %+v", state.Models)
	}
}

func TestSaveAndLoadProviderState(t *testing.T) {
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, "")
	if err := ensureStateDirs(cfg); err != nil {
		t.Fatalf("create state dirs: %v", err)
	}

	now := time.Unix(1_700_000_000, 0)
	want := ProviderState{
		UpdatedAt: now,
		Models: map[string]ModelState{
			"a": {Status: StatusOK, CheckedAt: now, ContextWindow: 131072},
			"b": {Status: StatusFail, ConsecutiveFailures: 2, CheckedAt: now},
		},
	}
	path := filepath.Join(cfg.ProviderDir, "nvidia1.state.json")
	if err := saveProviderState(path, want); err != nil {
		t.Fatalf("save state: %v", err)
	}
	info, err := os.Stat(path)
	if err != nil {
		t.Fatalf("stat state: %v", err)
	}
	assertPerm(t, info, 0o600)

	got, source := loadProviderState(cfg, provider, discardLogger())
	if source != "json" {
		t.Errorf("source = %q", source)
	}
	if !reflect.DeepEqual(got, want) {
		t.Errorf("state = %+v, want %+v", got, want)
	}
}

func TestLoadProviderStateEmptyJSONObject(t *testing.T) {
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, "")
	writeTestFile(t, filepath.Join(cfg.ProviderDir, "nvidia1.state.json"), "{}\n")

	state, source := loadProviderState(cfg, provider, discardLogger())
	if source != "json" {
		t.Errorf("source = %q", source)
	}
	if state.Models == nil {
		t.Error("models map is nil")
	}
}

func TestResolveMediaProbeOverridesHeuristic(t *testing.T) {
	// probe says no for a name that looks vision-capable
	if resolveMedia("meta/llama-3.2-90b-vision-instruct", map[string]string{"meta/llama-3.2-90b-vision-instruct": MediaNo}) {
		t.Error("probe 'no' must override heuristic 'true'")
	}
	// probe says yes for a name the heuristic misses
	if !resolveMedia("someorg/custom-vlm-9000", map[string]string{"someorg/custom-vlm-9000": MediaYes}) {
		t.Error("probe 'yes' must override heuristic 'false'")
	}
	// unknown probe falls back to heuristic
	if !resolveMedia("microsoft/phi-3-vision-128k-instruct", nil) {
		t.Error("heuristic fallback failed for vision name")
	}
	if resolveMedia("bigcode/starcoder2-15b", nil) {
		t.Error("heuristic fallback failed for text-only name")
	}
}

func TestBuildAllowlistVisionProbeFlags(t *testing.T) {
	provider := Provider{ID: "nvidia1"}
	available := []string{"org/vlm-probed", "meta/llama-3.2-90b-vision-instruct"}
	support := map[string]string{
		"org/vlm-probed":                     MediaYes,
		"meta/llama-3.2-90b-vision-instruct": MediaNo,
	}
	got := string(buildAllowlistVision(provider, available, support))
	want := strings.Join([]string{
		"model add 'nvidia1/meta/llama-3.2-90b-vision-instruct' --name 'llama-3.2-90b-vision-instruct' --supports-images false --max-attachments 0 --reasoning-effort max",
		"model add 'nvidia1/org/vlm-probed' --name 'vlm-probed' --supports-images true --max-attachments 0 --reasoning-effort max",
		"",
	}, "\n")
	if got != want {
		t.Errorf("allowlist mismatch\n got:\n%s\nwant:\n%s", got, want)
	}
}

// WriteAllowlists must produce an rc that validates even when a model is
// rate-limited: limited models are written as comments (drop_limited_models),
// so they are not part of the expected set. Before the fix the writer asked
// for them as active lines and validation failed, so the rc was never written
// while any limit was active.
func TestWriteAllowlistsValidatesWithLimitedModels(t *testing.T) {
	cfg := testConfig(t)
	cfg.DropLimitedModels = true
	cfg.Providers = []Provider{
		{ID: "nvidia1", Name: "NVIDIA 1", KeyVar: "NVIDIA_AGENT_1", BaseURL: "https://integrate.api.nvidia.com/v1"},
	}
	service, err := NewService(cfg, discardLogger())
	if err != nil {
		t.Fatal(err)
	}
	state := ProviderState{
		Models: map[string]ModelState{
			"deepseek-v4.1-flash":      {Status: StatusOK},
			"moonshotai/kimi-k3.1-pro": {Status: StatusOK, LimitKind: "429", LimitReason: "rate limited", LimitUntil: time.Now().Add(time.Hour)},
		},
	}
	path := filepath.Join(cfg.ProviderDir, "nvidia1.state.json")
	if err := os.MkdirAll(cfg.ProviderDir, 0o700); err != nil {
		t.Fatal(err)
	}
	data, _ := json.Marshal(state)
	if err := os.WriteFile(path, data, 0o600); err != nil {
		t.Fatal(err)
	}
	if err := service.WriteAllowlists(); err != nil {
		t.Fatalf("write-rc with an active limit must succeed: %v", err)
	}
	out, err := os.ReadFile(filepath.Join(cfg.ConfigDir, "nvidia1-models.rc"))
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(out), "deepseek-v4.1-flash") {
		t.Error("the healthy model must be registered")
	}
	if !strings.Contains(string(out), "limited") {
		t.Errorf("the limited model must be recorded as a comment:\n%s", out)
	}
}
