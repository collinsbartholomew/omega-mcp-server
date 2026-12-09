package autosvc

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"omega/internal/settings"
)

// deepaiTestConfig builds a config whose rc allowlists exist on disk, which is
// the writer's real input.
func deepaiTestConfig(t *testing.T) (Config, string) {
	t.Helper()
	t.Setenv("NVIDIA_AGENT_1", "")
	t.Setenv("NVIDIA_AGENT_2", "")
	dir := t.TempDir()
	cfg := testConfig(t)
	cfg.ConfigDir = filepath.Join(dir, "crush")
	agentDir := filepath.Join(dir, "pi", "agent")
	cfg.Clients = settings.Clients{
		DeepAICode: settings.DeepAICodeTarget{Enabled: true, Path: agentDir},
	}
	if err := os.MkdirAll(cfg.ConfigDir, 0o700); err != nil {
		t.Fatal(err)
	}
	cfg.Providers = []Provider{
		{ID: "nvidia1", Name: "NVIDIA 1", Key: "nvapi-secret-value", KeyVar: "NVIDIA_AGENT_1", BaseURL: "https://integrate.api.nvidia.com/v1", ClientBaseURL: "https://integrate.api.nvidia.com/v1"},
		{ID: "nvidia2", Name: "NVIDIA 2", Key: "nvapi-secret-value-2", KeyVar: "NVIDIA_AGENT_2", BaseURL: "https://integrate.api.nvidia.com/v1", ClientBaseURL: "https://integrate.api.nvidia.com/v1"},
	}
	writeModelRC(t, cfg.ConfigDir, "nvidia1",
		"model add 'nvidia1/thinkingmachines/inkling-2-small' --name 'inkling-2-small' --supports-images false --max-attachments 0 --reasoning-effort max --context-window 1048576\n"+
			"model add 'nvidia1/google/gemma-3-12b-it' --name 'gemma-3-12b' --supports-images true --max-attachments 8 --reasoning-effort max --context-window 131072\n")
	writeModelRC(t, cfg.ConfigDir, "nvidia2",
		"model add 'nvidia2/moonshotai/kimi-k3.1-pro' --name 'kimi' --supports-images true --max-attachments 4 --context-window 1048576\n")
	return cfg, agentDir
}

func TestWriteDeepAICodeConfig(t *testing.T) {
	cfg, agentDir := deepaiTestConfig(t)
	if err := WriteDeepAICodeConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}

	var doc struct {
		Providers map[string]struct {
			Name    string `json:"name"`
			BaseURL string `json:"baseUrl"`
			API     string `json:"api"`
			APIKey  string `json:"apiKey"`
			Models  []struct {
				ID            string   `json:"id"`
				Name          string   `json:"name"`
				Reasoning     bool     `json:"reasoning"`
				Input         []string `json:"input"`
				ContextWindow int      `json:"contextWindow"`
			} `json:"models"`
		} `json:"providers"`
	}
	data, err := os.ReadFile(filepath.Join(agentDir, "models.json"))
	if err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatalf("models.json is not valid JSON: %v", err)
	}
	if len(doc.Providers) != 2 {
		t.Fatalf("providers = %d, want 2", len(doc.Providers))
	}
	p := doc.Providers["nvidia1"]
	if p.API != "openai-completions" {
		t.Errorf("api = %q", p.API)
	}
	if p.APIKey != "$NVIDIA_AGENT_1" {
		t.Errorf("models.json must carry a variable reference, got %q", p.APIKey)
	}
	if len(p.Models) != 2 {
		t.Fatalf("models = %d, want 2", len(p.Models))
	}
	// Entries are sorted by id.
	byID := map[string]int{}
	for i, m := range p.Models {
		byID[m.ID] = i
	}
	chat, hasChat := byID["thinkingmachines/inkling-2-small"]
	vision, hasVision := byID["google/gemma-3-12b-it"]
	if !hasChat || !hasVision {
		t.Fatalf("model ids = %v", p.Models)
	}
	if p.Models[chat].ContextWindow != 1048576 || !p.Models[chat].Reasoning {
		t.Errorf("chat model = %+v", p.Models[chat])
	}
	if p.Models[vision].ContextWindow != 131072 || len(p.Models[vision].Input) != 2 ||
		p.Models[vision].Input[0] != "text" || p.Models[vision].Input[1] != "image" {
		t.Errorf("vision model = %+v, want text+image input", p.Models[vision])
	}

	// The secret lands only in auth.json, never in models.json.
	if strings.Contains(string(data), "nvapi-secret-value") {
		t.Error("models.json must not contain a literal key")
	}
	var auth map[string]map[string]string
	authData, err := os.ReadFile(filepath.Join(agentDir, "auth.json"))
	if err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal(authData, &auth); err != nil {
		t.Fatalf("auth.json is not valid JSON: %v", err)
	}
	if auth["nvidia1"]["key"] != "nvapi-secret-value" || auth["nvidia1"]["type"] != "api_key" {
		t.Errorf("auth.json entry = %v", auth["nvidia1"])
	}

	// Modes: 0600 files, and the run is idempotent.
	for _, name := range []string{"models.json", "auth.json"} {
		info, err := os.Stat(filepath.Join(agentDir, name))
		if err != nil {
			t.Fatal(err)
		}
		if info.Mode().Perm() != 0o600 {
			t.Errorf("%s perm = %v", name, info.Mode().Perm())
		}
	}
	first := string(data)
	if err := WriteDeepAICodeConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("second write: %v", err)
	}
	again, _ := os.ReadFile(filepath.Join(agentDir, "models.json"))
	if string(again) != first {
		t.Errorf("writer is not idempotent")
	}
}

func TestWriteDeepAICodeConfigMergesForeignProviders(t *testing.T) {
	cfg, agentDir := deepaiTestConfig(t)
	if err := os.MkdirAll(agentDir, 0o700); err != nil {
		t.Fatal(err)
	}
	foreign := `{"$schema":"https://pi.dev/schema.json","providers":{"hand-written":{"name":"Mine","baseUrl":"https://example.com/v1","api":"openai-completions","apiKey":"$MINE","models":[{"id":"x","name":"x","reasoning":false,"input":["text"],"contextWindow":4096}]}}}`
	if err := os.WriteFile(filepath.Join(agentDir, "models.json"), []byte(foreign), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteDeepAICodeConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(filepath.Join(agentDir, "models.json"))
	if err != nil {
		t.Fatal(err)
	}
	got := string(data)
	if !strings.Contains(got, "$schema") {
		t.Error("the foreign top-level key was dropped")
	}
	if !strings.Contains(got, "hand-written") {
		t.Error("the foreign provider was dropped")
	}
	if !strings.Contains(got, "nvidia1") {
		t.Error("the managed provider was not written")
	}
}

func TestWriteDeepAICodeConfigSkipsWithoutAllowlist(t *testing.T) {
	cfg, agentDir := deepaiTestConfig(t)
	if err := os.Remove(filepath.Join(cfg.ConfigDir, "nvidia2-models.rc")); err != nil {
		t.Fatal(err)
	}
	if err := WriteDeepAICodeConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	var doc struct {
		Providers map[string]json.RawMessage `json:"providers"`
	}
	data, err := os.ReadFile(filepath.Join(agentDir, "models.json"))
	if err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatal(err)
	}
	if _, stale := doc.Providers["nvidia2"]; stale {
		t.Error("a provider with no allowlist must not appear")
	}
	if _, ok := doc.Providers["nvidia1"]; !ok {
		t.Error("the provider with an allowlist must appear")
	}
}

// The default routes pi at the bridge: one provider, the bridge credential in
// auth.json (0600) so the app's keychain resolves it without any shell export,
// and family-qualified model ids. The per-account entries are pruned.
func TestWriteDeepAICodeConfigBridgeByDefault(t *testing.T) {
	cfg, agentDir := deepaiTestConfig(t)
	cfg.BridgeToken = "bridge-secret-token"

	if err := WriteDeepAICodeConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	models := readJSONDoc(t, filepath.Join(agentDir, "models.json"))
	providers, _ := models["providers"].(map[string]any)
	entry, ok := providers[bridgeProviderName].(map[string]any)
	if !ok {
		t.Fatalf("no bridge provider in models.json: %v", providers)
	}
	if base, _ := entry["baseUrl"].(string); base != bridgeBaseURL(cfg) {
		t.Errorf("baseUrl = %q, want the bridge", base)
	}
	if key, _ := entry["apiKey"].(string); key != "$OMEGA_BRIDGE_AUTH_TOKEN" {
		t.Errorf("apiKey = %q, want the bridge variable reference", key)
	}
	if _, stale := providers["nvidia1"]; stale {
		t.Error("the per-account provider survived in models.json")
	}
	// The literal token lives in auth.json only, and that file is 0600.
	auth := readJSONDoc(t, filepath.Join(agentDir, "auth.json"))
	if value, _ := auth[bridgeProviderName].(map[string]any); value == nil || value["key"] != "bridge-secret-token" {
		t.Errorf("auth.json does not carry the bridge token: %v", auth)
	}
	info, err := os.Stat(filepath.Join(agentDir, "auth.json"))
	if err != nil {
		t.Fatal(err)
	}
	assertPerm(t, info, 0o600)
}

// readJSONDoc reads a pi JSON document as a generic map for assertions.
func readJSONDoc(t *testing.T, path string) map[string]any {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	var doc map[string]any
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatalf("%s: %v", path, err)
	}
	return doc
}
