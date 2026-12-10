package autosvc

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func testZedConfig(t *testing.T) (Config, string, string) {
	t.Helper()
	dir := t.TempDir()
	cfgDir := filepath.Join(dir, "crush")
	settingsPath := filepath.Join(dir, "zed", "settings.json")
	if err := os.MkdirAll(cfgDir, 0o755); err != nil {
		t.Fatal(err)
	}
	// The Zed settings directory holds the file the tests seed and read.
	if err := os.MkdirAll(filepath.Dir(settingsPath), 0o755); err != nil {
		t.Fatal(err)
	}
	cfg := Config{
		ConfigDir:       cfgDir,
		ZedEnabled:      true,
		ZedSettingsPath: settingsPath,
		Providers: []Provider{
			{ID: "nvidia1", Name: "NVIDIA 1", BaseURL: "https://integrate.api.nvidia.com/v1", KeyFile: filepath.Join(cfgDir, "nim.env")},
			{ID: "tokenharbor", Name: "Token Harbor", BaseURL: "https://tokenharbor.ai/v1", KeyFile: filepath.Join(cfgDir, "tokenharbor.env"), KeyVar: "TOKEN_HARBOR_API_KEY", FreeOnly: true, DefaultMaxTokens: 128000},
		},
	}
	return cfg, cfgDir, settingsPath
}

const zedRCNvidia1 = `model add 'nvidia1/nvidia/nemotron-3.5-super-vl-120b-a12b' --name 'nemotron-3.5-super-vl-120b-a12b' --supports-images true --max-attachments 0 --reasoning-effort max --context-window 262144 --default-max-tokens 32768
`

const zedRCTharbor = `model add 'tokenharbor/deepseek-v4.1-flash:free' --name 'DeepSeek V4.1 Flash (Free)' --supports-images true --max-attachments 0 --thinking toggleable --context-window 1048576 --default-max-tokens 128000
model add 'tokenharbor/mimo-v2.5:free' --name 'MiMo V2.5 (Free)' --supports-images false --max-attachments 0 --thinking toggleable --context-window 1048576
`

func writeZedRC(t *testing.T, cfgDir, providerID, content string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(cfgDir, providerID+"-models.rc"), []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
}

func writeZedKeys(t *testing.T, cfgDir string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(cfgDir, "nim.env"), []byte("export NVIDIA_NIM_API_KEY=nvapi-test-1\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(cfgDir, "tokenharbor.env"), []byte("export TOKEN_HARBOR_API_KEY=thk_live_test\n"), 0o600); err != nil {
		t.Fatal(err)
	}
}

type zedDoc struct {
	Theme     string `json:"theme"`
	Telemetry *struct {
		Diagnostics bool `json:"diagnostics"`
	} `json:"telemetry"`
	LanguageModels struct {
		OpenAICompatible map[string]struct {
			APIURL          string            `json:"api_url"`
			APIKey          string            `json:"api_key"`
			CustomHeaders   map[string]string `json:"custom_headers"`
			AvailableModels []struct {
				Name             string `json:"name"`
				DisplayName      string `json:"display_name"`
				ContextWindow    int    `json:"context_window"`
				MaxInputTokens   int    `json:"max_input_tokens"`
				MaxOutputTokens  int    `json:"max_output_tokens"`
				SupportsImages   bool   `json:"supports_images"`
				SupportsThinking bool   `json:"supports_thinking"`
			} `json:"available_models"`
		} `json:"openai_compatible"`
		Ollama *struct {
			APIURL string `json:"api_url"`
		} `json:"ollama"`
	} `json:"language_models"`
}

func TestWriteZedSettingsNestsAndPreserves(t *testing.T) {
	cfg, cfgDir, settingsPath := testZedConfig(t)
	writeZedKeys(t, cfgDir)
	writeZedRC(t, cfgDir, "nvidia1", zedRCNvidia1)
	writeZedRC(t, cfgDir, "tokenharbor", zedRCTharbor)

	if err := os.MkdirAll(filepath.Dir(settingsPath), 0o700); err != nil {
		t.Fatal(err)
	}
	existing := `{
  "theme": "One Dark",
  "telemetry": {"diagnostics": false},
  "language_models": {
    "ollama": {"api_url": "http://localhost:11434"},
    "openai_compatible": {
      "other": {"api_url": "https://other.example/v1", "available_models": [{"name": "other"}]}
    }
  }
}`
	if err := os.WriteFile(settingsPath, []byte(existing), 0o600); err != nil {
		t.Fatal(err)
	}

	if err := WriteZedSettings(cfg, discardLogger()); err != nil {
		t.Fatalf("write zed settings: %v", err)
	}

	var doc zedDoc
	if err := json.Unmarshal(readFile(t, settingsPath), &doc); err != nil {
		t.Fatalf("decode settings: %v", err)
	}
	if doc.Theme != "One Dark" || doc.Telemetry == nil || doc.Telemetry.Diagnostics {
		t.Errorf("foreign top-level keys were not preserved: %+v", doc)
	}
	if doc.LanguageModels.Ollama == nil || doc.LanguageModels.Ollama.APIURL != "http://localhost:11434" {
		t.Error("foreign language_models provider was not preserved")
	}
	if _, ok := doc.LanguageModels.OpenAICompatible["other"]; !ok {
		t.Error("foreign openai_compatible provider was not preserved")
	}

	th, ok := doc.LanguageModels.OpenAICompatible["tokenharbor"]
	if !ok {
		t.Fatalf("tokenharbor provider missing: %+v", doc.LanguageModels.OpenAICompatible)
	}
	if th.APIURL != "https://tokenharbor.ai/v1" {
		t.Errorf("api_url = %q", th.APIURL)
	}
	if th.APIKey != "thk_live_test" {
		t.Errorf("api_key = %q", th.APIKey)
	}
	if len(th.CustomHeaders) != 0 {
		t.Errorf("credentials must not be duplicated in custom_headers: %v", th.CustomHeaders)
	}
	if len(th.AvailableModels) != 2 {
		t.Fatalf("models = %d", len(th.AvailableModels))
	}
	first := th.AvailableModels[0]
	if first.Name != "deepseek-v4.1-flash:free" || first.DisplayName != "DeepSeek V4.1 Flash (Free)" {
		t.Errorf("model = %+v", first)
	}
	if first.ContextWindow != 1048576 || first.MaxInputTokens != 1048576 || first.MaxOutputTokens != 128000 {
		t.Errorf("context/max tokens = %d %d %d", first.ContextWindow, first.MaxInputTokens, first.MaxOutputTokens)
	}
	if !first.SupportsImages || !first.SupportsThinking {
		t.Errorf("capabilities = %+v", first)
	}

	nv, ok := doc.LanguageModels.OpenAICompatible["nvidia1"]
	if !ok {
		t.Fatal("nvidia1 provider missing")
	}
	if nv.APIURL != "https://integrate.api.nvidia.com/v1" {
		t.Errorf("nvidia api_url = %q", nv.APIURL)
	}

	// A second run must be a byte-for-byte no-op.
	before := readFile(t, settingsPath)
	if err := WriteZedSettings(cfg, discardLogger()); err != nil {
		t.Fatalf("second write: %v", err)
	}
	if string(readFile(t, settingsPath)) != string(before) {
		t.Error("second write changed the settings file")
	}
}

func TestWriteZedSettingsRemovesStaleFlatAndDeadAccounts(t *testing.T) {
	cfg, cfgDir, settingsPath := testZedConfig(t)
	writeZedKeys(t, cfgDir)
	writeZedRC(t, cfgDir, "nvidia1", zedRCNvidia1)
	writeZedRC(t, cfgDir, "tokenharbor", zedRCTharbor)
	existing := `{
  "language_models": {
    "tokenharbor": {"api_url": "https://stale.example/v1", "api_key": "thk_live_stale"},
    "openai_compatible": {"other": {"api_url": "https://other.example/v1", "available_models": []}}
  }
}`
	if err := os.WriteFile(settingsPath, []byte(existing), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteZedSettings(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	var doc map[string]any
	data, _ := os.ReadFile(settingsPath)
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatal(err)
	}
	models := doc["language_models"].(map[string]any)
	if _, ok := models["tokenharbor"]; ok {
		t.Errorf("flat duplicate managed provider survived: %s", data)
	}
	if _, ok := models["nvidia1"]; ok {
		t.Errorf("flat nvidia1 duplicate survived: %s", data)
	}
	compat := models["openai_compatible"].(map[string]any)
	if _, ok := compat["tokenharbor"]; !ok {
		t.Fatal("managed tokenharbor missing from openai_compatible")
	}

	cfg.Providers = cfg.Providers[1:] // remove nvidia1
	if err := WriteZedSettings(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	data, _ = os.ReadFile(settingsPath)
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatal(err)
	}
	compat = doc["language_models"].(map[string]any)["openai_compatible"].(map[string]any)
	if _, ok := compat["nvidia1"]; ok {
		t.Errorf("removed account survived in zed: %s", data)
	}
}

func TestWriteZedSettingsDisabled(t *testing.T) {
	cfg, cfgDir, settingsPath := testZedConfig(t)
	cfg.ZedEnabled = false
	writeZedKeys(t, cfgDir)
	writeZedRC(t, cfgDir, "tokenharbor", zedRCTharbor)

	if err := WriteZedSettings(cfg, discardLogger()); err != nil {
		t.Fatalf("disabled writer returned an error: %v", err)
	}
	if _, err := os.Stat(settingsPath); !os.IsNotExist(err) {
		t.Error("disabled writer created a settings file")
	}
}

func TestWriteZedSettingsRequiresAllowlist(t *testing.T) {
	cfg, cfgDir, settingsPath := testZedConfig(t)
	writeZedKeys(t, cfgDir)

	if err := WriteZedSettings(cfg, discardLogger()); err != nil {
		t.Fatalf("empty writer: %v", err)
	}
	if _, err := os.Stat(settingsPath); !os.IsNotExist(err) {
		t.Error("writer created a settings file without a previously managed provider")
	}
}

// "language_models": null and "openai_compatible": null are valid JSON that a
// hand edit can produce; both must not panic the writer (and with it the
// daemon's client-config sync).
func TestWriteZedSettingsSurvivesNullMaps(t *testing.T) {
	cfg := testConfig(t)
	cfg.ZedEnabled = true
	cfg.ConfigDir = t.TempDir()
	cfg.ZedSettingsPath = filepath.Join(t.TempDir(), "settings.json")
	if err := os.WriteFile(cfg.ZedSettingsPath, []byte(`{"language_models":{"openai_compatible":null}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg.Providers = []Provider{
		{ID: "nvidia1", Name: "NVIDIA 1", KeyVar: "NVIDIA_AGENT_1", Key: "nvapi-x", BaseURL: "https://integrate.api.nvidia.com/v1"},
	}
	writeModelRC(t, cfg.ConfigDir, "nvidia1", "model add 'nvidia1/z-ai/glm-5.3-flash' --name 'glm' --context-window 131072\n")
	defer func() {
		if r := recover(); r != nil {
			t.Fatalf("write-zed panicked: %v", r)
		}
	}()
	if err := WriteZedSettings(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(cfg.ZedSettingsPath)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(data), "nvidia1") {
		t.Error("provider was not written")
	}
}

// The default points Zed at the bridge: one entry, the bridge token as the
// literal api_key of a 0600 machine-local file (Zed has no env interpolation
// and no auth command), family-qualified model ids, and the per-account
// entries pruned.
func TestWriteZedSettingsBridgeByDefault(t *testing.T) {
	cfg := testConfig(t)
	cfg.ZedEnabled = true
	cfg.ZedSettingsPath = filepath.Join(t.TempDir(), "zed", "settings.json")
	cfg.BridgeToken = "bridge-secret-token"
	cfg.Providers = []Provider{
		{
			ID: "nvidia1", Name: "NVIDIA 1", KeyVar: "NVIDIA_AGENT_1", KeyPrefix: "nvapi-",
			BaseURL: "https://integrate.api.nvidia.com/v1", ClientBaseURL: "https://integrate.api.nvidia.com/v1",
		},
	}
	if err := os.MkdirAll(cfg.ConfigDir, 0o700); err != nil {
		t.Fatal(err)
	}
	writeModelRC(t, cfg.ConfigDir, "nvidia1", "model add 'nvidia1/z-ai/glm-5.3-flash' --name 'glm-5.3-flash' --context-window 1048576\n")

	if err := WriteZedSettings(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(cfg.ZedSettingsPath)
	if err != nil {
		t.Fatal(err)
	}
	var doc struct {
		LanguageModels struct {
			OpenAICompatible map[string]struct {
				APIURL string `json:"api_url"`
				APIKey string `json:"api_key"`
				Models []struct {
					Name string `json:"name"`
				} `json:"available_models"`
			} `json:"openai_compatible"`
		} `json:"language_models"`
	}
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatalf("%s: %v", data, err)
	}
	entry, ok := doc.LanguageModels.OpenAICompatible[bridgeProviderName]
	if !ok {
		t.Fatalf("no bridge entry: %s", data)
	}
	if entry.APIURL != bridgeBaseURL(cfg) {
		t.Errorf("api_url = %q, want the bridge", entry.APIURL)
	}
	if entry.APIKey != "bridge-secret-token" {
		t.Errorf("api_key = %q, want the bridge token", entry.APIKey)
	}
	if len(entry.Models) != 1 || entry.Models[0].Name != "nvidia/z-ai/glm-5.3-flash" {
		t.Errorf("models = %+v, want the family-qualified id", entry.Models)
	}
	if _, stale := doc.LanguageModels.OpenAICompatible["nvidia1"]; stale {
		t.Error("the per-account entry survived")
	}
	info, err := os.Stat(cfg.ZedSettingsPath)
	if err != nil {
		t.Fatal(err)
	}
	assertPerm(t, info, 0o600)
}
