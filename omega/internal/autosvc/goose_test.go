package autosvc

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	yaml "gopkg.in/yaml.v3"

	"omega/internal/settings"
)

func gooseTestConfig(t *testing.T) (Config, string) {
	t.Helper()
	cfg, _ := clientTestConfig(t)
	dir := filepath.Join(t.TempDir(), "goose", "custom_providers")
	// "direct" keeps the per-account files these tests assert; the bridge
	// default has its own test below.
	cfg.Clients.Goose = settings.GooseTarget{Enabled: true, Dir: dir, Rotation: "direct"}
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	return cfg, dir
}

func TestWriteGooseConfigWritesOneFilePerAccount(t *testing.T) {
	cfg, dir := gooseTestConfig(t)
	if err := WriteGooseConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	for _, id := range []string{"nvidia1", "tokenharbor"} {
		data, err := os.ReadFile(filepath.Join(dir, id+".json"))
		if err != nil {
			t.Fatalf("%s: %v", id, err)
		}
		var doc map[string]any
		if err := json.Unmarshal(data, &doc); err != nil {
			t.Fatalf("%s is not valid JSON: %v\n%s", id, err, data)
		}
		if doc["name"] != id {
			t.Errorf("%s: name = %v, want %q", id, doc["name"], id)
		}
		if doc["engine"] != "openai" {
			t.Errorf("%s: engine = %v", id, doc["engine"])
		}
		models, _ := doc["models"].([]any)
		if len(models) == 0 {
			t.Errorf("%s: no models: %s", id, data)
		}
		info, err := os.Stat(filepath.Join(dir, id+".json"))
		if err != nil {
			t.Fatal(err)
		}
		assertPerm(t, info, 0o600)
	}

	nvidia, _ := os.ReadFile(filepath.Join(dir, "nvidia1.json"))
	var nim gooseProvider
	if err := json.Unmarshal(nvidia, &nim); err != nil {
		t.Fatal(err)
	}
	// goose has no literal-key field: the credential is the environment
	// variable the shell rc files export, resolved in goose's own process.
	if nim.APIKeyEnv != "NVIDIA_AGENT_1" {
		t.Errorf("api_key_env = %q, want NVIDIA_AGENT_1", nim.APIKeyEnv)
	}
	if strings.Contains(string(nvidia), "nvapi-a") {
		t.Error("the provider file carries the literal account key")
	}
	if nim.BaseURL != "https://integrate.api.nvidia.com/v1" {
		t.Errorf("base_url = %q", nim.BaseURL)
	}
	if len(nim.Models) != 1 || nim.Models[0].Name != "z-ai/glm-5.3-flash" || nim.Models[0].ContextLimit != 1048576 {
		t.Errorf("models = %+v", nim.Models)
	}
	if !strings.Contains(string(nvidia), "\"display_name\": \"NVIDIA 1 (Omega)\"") {
		t.Errorf("display_name missing:\n%s", nvidia)
	}
	// The provider file must never carry the literal account key, in any file
	// of the goose directory.
	assertNoSecretInTree(t, dir, "nvapi-a", "")
}

func TestWriteGooseConfigIsIdempotentAndUnchangedSkipsWrite(t *testing.T) {
	cfg, dir := gooseTestConfig(t)
	if err := WriteGooseConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(dir, "nvidia1.json")
	first, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	if err := WriteGooseConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	again, _ := os.ReadFile(path)
	if string(again) != string(first) {
		t.Errorf("goose writer is not idempotent:\nfirst:\n%s\nagain:\n%s", first, again)
	}
	if _, err := os.Stat(path + ".bak"); err == nil {
		t.Errorf("an unchanged provider file must not be backed up and rewritten")
	}
}

func TestWriteGooseConfigPrunesRemovedAccount(t *testing.T) {
	cfg, dir := gooseTestConfig(t)
	if err := WriteGooseConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	// A file the daemon never wrote must survive: only managed ids are pruned.
	foreign := filepath.Join(dir, "handwritten.json")
	if err := os.WriteFile(foreign, []byte("{\n  \"name\": \"handwritten\"\n}\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg.Providers = cfg.Providers[1:] // drop tokenharbor
	if err := WriteGooseConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(filepath.Join(dir, "tokenharbor.json")); !os.IsNotExist(err) {
		t.Errorf("removed account left its provider file behind (err = %v)", err)
	}
	if _, err := os.Stat(filepath.Join(dir, "nvidia1.json")); err != nil {
		t.Errorf("surviving account lost its file: %v", err)
	}
	if _, err := os.Stat(foreign); err != nil {
		t.Errorf("hand-written provider file was removed: %v", err)
	}
}

func TestWriteGooseConfigDisabledAndMissingDir(t *testing.T) {
	cfg, dir := gooseTestConfig(t)
	cfg.Clients.Goose.Enabled = false
	if err := WriteGooseConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	if entries, _ := os.ReadDir(dir); len(entries) != 0 {
		t.Errorf("disabled writer created %d files", len(entries))
	}
	cfg.Clients.Goose = settings.GooseTarget{Enabled: true}
	if err := WriteGooseConfig(cfg, discardLogger()); err == nil {
		t.Error("an empty dir must be an error, not a silent no-op")
	}
}

func TestWriteGooseActiveProviderPointsConfigAtDefault(t *testing.T) {
	cfg, dir := gooseTestConfig(t)
	parent := filepath.Dir(dir)
	original := "active_provider: nvidia\nproviders:\n  nvidia:\n    enabled: true\n    model: z-ai/glm-4.7\n    configured: true\nGOOSE_THINKING_EFFORT: max\n"
	if err := os.WriteFile(filepath.Join(parent, "config.yaml"), []byte(original), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg.Agents = settings.Agents{DefaultAccount: "tokenharbor", DefaultModel: "deepseek-v4.1-flash:free"}
	if err := WriteGooseConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(filepath.Join(parent, "config.yaml"))
	if err != nil {
		t.Fatal(err)
	}
	var doc map[string]any
	if err := yaml.Unmarshal(data, &doc); err != nil {
		t.Fatalf("config.yaml is not valid YAML: %v\n%s", err, data)
	}
	if doc["active_provider"] != "tokenharbor" {
		t.Errorf("active_provider = %v, want tokenharbor", doc["active_provider"])
	}
	providers, _ := doc["providers"].(map[string]any)
	entry, _ := providers["tokenharbor"].(map[string]any)
	if entry["model"] != "deepseek-v4.1-flash:free" {
		t.Errorf("tokenharbor model = %v", entry["model"])
	}
	if doc["GOOSE_THINKING_EFFORT"] != "max" {
		t.Errorf("unrelated key lost: %v", doc["GOOSE_THINKING_EFFORT"])
	}
	if _, err := os.Stat(filepath.Join(parent, "config.yaml.bak")); err != nil {
		t.Errorf("config.yaml was not backed up: %v", err)
	}
}

// goose refuses to start a session without an active provider, so a machine
// with no configured default still gets one: the first account this pass
// wrote, with its model from the allowlist. The old behaviour (leave
// config.yaml untouched) left a fresh install with provider files goose never
// reads, which is exactly what the conformance harness caught.
func TestWriteGooseActiveProviderDefaultsToFirstAccount(t *testing.T) {
	cfg, dir := gooseTestConfig(t)
	parent := filepath.Dir(dir)
	if err := WriteGooseConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(filepath.Join(parent, "config.yaml"))
	if err != nil {
		t.Fatalf("config.yaml was not created: %v", err)
	}
	var doc struct {
		ActiveProvider string `yaml:"active_provider"`
		Providers      map[string]struct {
			Model string `yaml:"model"`
		} `yaml:"providers"`
	}
	if err := yaml.Unmarshal(data, &doc); err != nil {
		t.Fatalf("%s: %v", data, err)
	}
	if doc.ActiveProvider == "" {
		t.Fatalf("no active provider:\n%s", data)
	}
	entry, ok := doc.Providers[doc.ActiveProvider]
	if !ok {
		t.Fatalf("active provider %q has no entry:\n%s", doc.ActiveProvider, data)
	}
	if entry.Model == "" {
		t.Errorf("the active provider has no model:\n%s", data)
	}
}

// The default is the bridge: one provider entry pointing at the local bridge,
// whose credential this tool's token command prints. goose launched from a GUI
// (no shell exports) resolves that command, while the per-account files needed
// a key in goose's own environment and failed with 401 "No API key was sent".
func TestWriteGooseConfigBridgeByDefault(t *testing.T) {
	cfg, dir := gooseTestConfig(t)
	cfg.Clients.Goose.Rotation = ""
	// An empty rotation means bridge: the setting is opt-out, not opt-in.
	if !clientUsesBridge(cfg.Clients.Goose.Rotation) {
		t.Fatal("an unset rotation must select the bridge")
	}
	if err := WriteGooseConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	for _, family := range []string{"nvidia", "tokenharbor"} {
		data, err := os.ReadFile(filepath.Join(dir, family+".json"))
		if err != nil {
			t.Fatalf("%s: %v", family, err)
		}
		var doc map[string]any
		if err := json.Unmarshal(data, &doc); err != nil {
			t.Fatalf("%s is not valid JSON: %v", family, err)
		}
		if doc["name"] != family {
			t.Errorf("%s: name = %v", family, doc["name"])
		}
		if base, _ := doc["base_url"].(string); base != bridgeBaseURL(cfg) {
			t.Errorf("%s: base_url = %q, want the bridge", family, base)
		}
		if env, _ := doc["api_key_env"].(string); env != bridgeCredentialVar {
			t.Errorf("%s: api_key_env = %q, want %s", family, env, bridgeCredentialVar)
		}
		if _, stale := doc["auth"]; stale {
			t.Errorf("%s: an auth.command block survived; a client must just connect", family)
		}
		models, _ := doc["models"].([]any)
		if len(models) == 0 {
			t.Errorf("%s: no models", family)
		}
		info, err := os.Stat(filepath.Join(dir, family+".json"))
		if err != nil {
			t.Fatal(err)
		}
		assertPerm(t, info, 0o600)
	}
	// No account key may appear anywhere. The unnumbered account id
	// "tokenharbor" doubles as its family name, so the file that must be gone
	// is the account-numbered one: the family entry above may stay.
	for _, id := range []string{"nvidia1", "tokenharbor2"} {
		if _, err := os.Stat(filepath.Join(dir, id+".json")); !os.IsNotExist(err) {
			t.Errorf("%s.json still present after the bridge mode", id)
		}
	}
	assertNoSecretInTree(t, dir, "nvapi-a", "")
}
