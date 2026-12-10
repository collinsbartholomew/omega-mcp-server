package autosvc

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"gopkg.in/yaml.v3"

	"omega/internal/settings"
)

func clientTestConfig(t *testing.T) (Config, string) {
	t.Helper()
	dir := t.TempDir()
	cfg := testConfig(t)
	cfg.MCPEnabled = true
	cfg.ConfigDir = filepath.Join(dir, "crush")
	cfg.ProviderDir = filepath.Join(dir, "state")
	if err := os.MkdirAll(cfg.ConfigDir, 0o700); err != nil {
		t.Fatal(err)
	}
	cfg.Providers = []Provider{
		{
			ID: "tokenharbor", Name: "Token Harbor 1", Key: "thk_live_a", KeyVar: "TOKENHARBOR_AGENT_1",
			BaseURL: "https://tokenharbor.ai/v1", ClientBaseURL: "https://tokenharbor.ai/v1",
			FreeOnly: true, FreeSuffix: true,
		},
		{
			ID: "nvidia1", Name: "NVIDIA 1", Key: "nvapi-a", KeyVar: "NVIDIA_AGENT_1",
			BaseURL: "https://integrate.api.nvidia.com/v1", ClientBaseURL: "https://integrate.api.nvidia.com/v1",
		},
	}
	// The Codex writer targets the bridge, which needs its own token.
	cfg.BridgeEnabled = true
	cfg.BridgeBind = "127.0.0.1"
	cfg.BridgePort = 8091
	cfg.BridgeToken = "bridge-secret-token"
	cfg.Clients = settings.Clients{
		Codex: settings.CodexTarget{Enabled: true, Path: filepath.Join(dir, "codex", "config.toml")},
		Hermes: settings.HermesTarget{
			Enabled: true, Path: filepath.Join(dir, "hermes", "config.yaml"),
			EnvPath: filepath.Join(dir, "hermes", ".env"),
		},
		Antigravity: settings.AntigravityTarget{Enabled: true, Path: filepath.Join(dir, "gemini", "config", "mcp_config.json")},
	}
	writeModelRC(t, cfg.ConfigDir, "tokenharbor", "model add 'tokenharbor/deepseek-v4.1-flash:free' --name 'DeepSeek V4.1 Flash (Free)' --supports-images true --context-window 1048576\n")
	writeModelRC(t, cfg.ConfigDir, "nvidia1", "model add 'nvidia1/z-ai/glm-5.3-flash' --name 'glm-5.3-flash' --context-window 1048576\n")
	return cfg, dir
}

func writeModelRC(t *testing.T, cfgDir, providerID, content string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(cfgDir, providerID+"-models.rc"), []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
}

func TestWriteCodexConfigMergesAndIsIdempotent(t *testing.T) {
	cfg, dir := clientTestConfig(t)
	path := cfg.Clients.Codex.Path
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	foreign := "model = \"gpt-6\"\napproval_policy = \"on-request\"\n\n[mcp_servers.docs]\ncommand = \"docs\"\n"
	if err := os.WriteFile(path, []byte(foreign), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	got := string(data)
	// The curated primary model replaces a stale model line, and the account
	// is selected explicitly instead of relying on Codex's default.
	for _, want := range []string{
		"model = \"z-ai/glm-5.3-flash\"", "model_provider = \"nvidia1\"", "[mcp_servers.docs]", "[model_providers.tokenharbor]",
		"[model_providers.nvidia1]", "openai_base_url = \"http://127.0.0.1:8091/v1\"",
		// Codex 0.174 only accepts wire_api = "responses", and NVIDIA NIM has no
		// /v1/responses route (verified: 404 "page not found"), so every table
		// goes through the bridge, which translates Responses into the family's
		// native shape and rotates the upstream accounts.
		"[model_providers.nvidia1]\nname = \"NVIDIA 1\"\nbase_url = \"http://127.0.0.1:8091/v1\"\nwire_api = \"responses\"",
		// No key ever lands in the file: Codex reads the bridge credential from
		// the environment variable the daemon exports in the shell rc files.
		"env_key = \"OMEGA_BRIDGE_AUTH_TOKEN\"",
		"model_catalog_url = \"http://127.0.0.1:8091/v1/models\"",
	} {
		if !strings.Contains(got, want) {
			t.Errorf("codex config missing %q:\n%s", want, got)
		}
	}
	for _, unwanted := range []string{
		"https://integrate.api.nvidia.com", "bridge-secret-token", "nvapi-a",
		// No account key and no subprocess: the client just connects like any
		// other provider, with the variable carrying the one credential.
		"args = [", "command = \"/home",
	} {
		if strings.Contains(got, unwanted) {
			t.Errorf("codex config must not contain %q:\n%s", unwanted, got)
		}
	}
	// Codex refuses to load at all when either key is set; they are absent by
	// default so the client's own ChatGPT login keeps working.
	if strings.Contains(got, "requires_openai_auth") || strings.Contains(got, "[profiles.") {
		t.Errorf("codex config must not claim a ChatGPT login without one configured:\n%s", got)
	}
	first := got
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("second write: %v", err)
	}
	again, _ := os.ReadFile(path)
	if string(again) != first {
		t.Errorf("codex writer is not idempotent:\nfirst:\n%s\nagain:\n%s", first, again)
	}
	_ = dir
}

func TestWriteCodexRemovesDuplicateProviderTable(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	path := cfg.Clients.Codex.Path
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	existing := "model = \"gpt-6\"\n\n[model_providers.nvidia1]\nname = \"stale user copy\"\nbase_url = \"https://wrong/v1\"\n"
	if err := os.WriteFile(path, []byte(existing), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	data, _ := os.ReadFile(path)
	got := string(data)
	if strings.Count(got, "[model_providers.nvidia1]") != 1 {
		t.Errorf("duplicate provider table:\n%s", got)
	}
	if strings.Contains(got, "stale user copy") {
		t.Errorf("stale hand-written provider survived:\n%s", got)
	}
}

func TestWriteHermesRefreshesRotatedEnvAndPrunesDeadProvider(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	// "direct" keeps the per-account entries this test asserts; the bridge
	// default has its own test.
	cfg.Clients.Hermes.Rotation = "direct"
	path := cfg.Clients.Hermes.Path
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg.Clients.Hermes.EnvPath, []byte("# NVIDIA_AGENT_1=old\nTOKENHARBOR_AGENT_1=old\nEXISTING=1\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteHermesConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	env, _ := os.ReadFile(cfg.Clients.Hermes.EnvPath)
	if strings.Contains(string(env), "old") {
		t.Errorf("stale credential survived:\n%s", env)
	}
	for _, want := range []string{"NVIDIA_AGENT_1=nvapi-a", "TOKENHARBOR_AGENT_1=thk_live_a", "EXISTING=1"} {
		if !strings.Contains(string(env), want) {
			t.Errorf("env missing %q:\n%s", want, env)
		}
	}
	cfg.Providers = cfg.Providers[1:]
	if err := WriteHermesConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	doc, _ := os.ReadFile(path)
	if strings.Contains(string(doc), "tokenharbor:") {
		t.Errorf("removed provider survived in yaml:\n%s", doc)
	}
}

func TestWriteAntigravityDedupesModelsAndCleansUp(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	cfg.Clients.Antigravity.SettingsPath = filepath.Join(t.TempDir(), "antigravity-cli", "settings.json")
	// "direct" keeps the per-account model ids this test asserts; the bridge
	// default has its own test.
	cfg.Clients.Antigravity.Rotation = "direct"
	cfg.Clients.Antigravity.GeminiBaseURL = "http://127.0.0.1:8091"
	cfg.Providers = append(cfg.Providers, Provider{
		ID: "nvidia2", Name: "NVIDIA 2", Key: "nvapi-b", KeyVar: "NVIDIA_AGENT_2",
		BaseURL: "https://integrate.api.nvidia.com/v1", ClientBaseURL: "https://integrate.api.nvidia.com/v1",
	})
	writeModelRC(t, cfg.ConfigDir, "nvidia2", "model add 'nvidia2/z-ai/glm-5.3-flash' --name 'glm-5.3-flash' --context-window 1048576\n")
	if err := os.MkdirAll(filepath.Dir(cfg.Clients.Antigravity.Path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg.Clients.Antigravity.Path, []byte("{\n // jsonc comment\n \"mcpServers\": {}\n}\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteAntigravityConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, _ := os.ReadFile(cfg.Clients.Antigravity.SettingsPath)
	if strings.Count(string(data), "nvidia1/z-ai/glm-5.3-flash") != 1 || strings.Contains(string(data), "nvidia2/z-ai/glm-5.3-flash") {
		t.Errorf("model list not deduped by model id:\n%s", data)
	}
	cfg.Clients.Antigravity.GeminiBaseURL = ""
	if err := WriteAntigravityConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	cleaned, _ := os.ReadFile(cfg.Clients.Antigravity.SettingsPath)
	if strings.Contains(string(cleaned), "customModelsConfig") || strings.Contains(string(cleaned), "modelProvider") {
		t.Errorf("managed antigravity keys survived cleanup:\n%s", cleaned)
	}
}

func TestWriteHermesConfigMergesProvidersAndEnv(t *testing.T) {
	cfg, dir := clientTestConfig(t)
	cfg.Clients.Hermes.Rotation = "direct"
	path := cfg.Clients.Hermes.Path
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	existing := "model:\n  provider: openrouter\n  default: x\nterminal:\n  backend: docker\n"
	if err := os.WriteFile(path, []byte(existing), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg.Clients.Hermes.EnvPath, []byte("EXISTING=1\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteHermesConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	var doc map[string]any
	if err := yaml.Unmarshal(data, &doc); err != nil {
		t.Fatalf("invalid yaml: %v", err)
	}
	if doc["terminal"].(map[string]any)["backend"] != "docker" {
		t.Error("foreign hermes settings lost")
	}
	providers := doc["providers"].(map[string]any)
	entry := providers["tokenharbor"].(map[string]any)
	if entry["api"] != "https://tokenharbor.ai/v1" || entry["api_key"] != "${TOKENHARBOR_AGENT_1}" {
		t.Errorf("provider entry = %v", entry)
	}
	models := entry["models"].([]any)
	if len(models) != 1 || models[0] != "deepseek-v4.1-flash:free" {
		t.Errorf("models = %v", models)
	}
	env, _ := os.ReadFile(cfg.Clients.Hermes.EnvPath)
	if !strings.Contains(string(env), "EXISTING=1") || !strings.Contains(string(env), "TOKENHARBOR_AGENT_1=thk_live_a") {
		t.Errorf("env file = %s", env)
	}
	_ = dir
}

func TestWriteAntigravityRegistersMCPAndPreservesServers(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	path := cfg.Clients.Antigravity.Path
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	existing := `{"mcpServers":{"other":{"command":"other"}}}`
	if err := os.WriteFile(path, []byte(existing), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg.Clients.Antigravity.Rotation = "direct"
	cfg.Clients.Antigravity.GeminiBaseURL = "http://127.0.0.1:8091"
	if err := WriteAntigravityConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	var doc map[string]any
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatalf("invalid json: %v", err)
	}
	servers := doc["mcpServers"].(map[string]any)
	if _, ok := servers["other"]; !ok {
		t.Error("foreign mcp server lost")
	}
	omega := servers["omega"].(map[string]any)
	args := omega["args"].([]any)
	if args[0] != "bridge" || args[1] != "mcp" {
		t.Errorf("omega server = %v", omega)
	}
	settingsPath := filepath.Join(filepath.Dir(filepath.Dir(path)), "antigravity-cli", "settings.json")
	settingsData, err := os.ReadFile(settingsPath)
	if err != nil {
		t.Fatalf("antigravity settings not written: %v", err)
	}
	if !strings.Contains(string(settingsData), "gemini-api://http://127.0.0.1:8091/models/tokenharbor/deepseek-v4.1-flash:free") {
		t.Errorf("custom model entry missing:\n%s", settingsData)
	}
}

func TestValidateProviderEnvNames(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	if err := validateProviderEnvNames(cfg); err != nil {
		t.Fatalf("valid config rejected: %v", err)
	}
	cfg.Providers[1].KeyVar = "TOKENHARBOR_AGENT_1"
	if err := validateProviderEnvNames(cfg); err == nil || !strings.Contains(err.Error(), "share") {
		t.Fatalf("duplicate variable accepted: %v", err)
	}
	cfg.Providers[1].KeyVar = "not-a-family-var"
	if err := validateProviderEnvNames(cfg); err == nil {
		t.Fatal("bad variable name accepted")
	}
}

func codexSeed(t *testing.T, path, content string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
}

// codexFirstTableLine is the index of the first [table] heading; every root key
// must come before it or TOML reads it as part of that table.
func codexFirstTableLine(doc string) int {
	for i, line := range strings.Split(doc, "\n") {
		if strings.HasPrefix(strings.TrimSpace(line), "[") {
			return i
		}
	}
	return len(strings.Split(doc, "\n"))
}

func codexRootLine(doc, key string) int {
	for i, line := range strings.Split(doc, "\n") {
		trimmed := strings.TrimSpace(line)
		if strings.HasPrefix(trimmed, key+" =") {
			return i
		}
	}
	return -1
}

func TestWriteCodexSelectsModelAboveTables(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	path := cfg.Clients.Codex.Path
	codexSeed(t, path, "approval_policy = \"never\"\n\n[mcp_servers.docs]\ncommand = \"docs\"\n")
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, _ := os.ReadFile(path)
	doc := string(data)
	firstTable := codexFirstTableLine(doc)
	for _, key := range []string{"model", "model_provider", "approval_policy"} {
		at := codexRootLine(doc, key)
		if at < 0 {
			t.Errorf("%s not written:\n%s", key, doc)
			continue
		}
		if at > firstTable {
			t.Errorf("%s is written below the first table (line %d > %d):\n%s", key, at, firstTable, doc)
		}
	}
	if !strings.Contains(doc, "model_provider = \"nvidia1\"") {
		t.Errorf("model_provider must name the primary account:\n%s", doc)
	}
	if !strings.Contains(doc, "model = \"z-ai/glm-5.3-flash\"") {
		t.Errorf("model must come from the allowlist:\n%s", doc)
	}
	if !strings.Contains(doc, "[mcp_servers.docs]") {
		t.Errorf("foreign table lost:\n%s", doc)
	}
	// An explicit user value is never overwritten; the security-shaped defaults
	// are filled in so a generated file cannot run with a wider sandbox.
	if !strings.Contains(doc, "approval_policy = \"never\"") {
		t.Errorf("existing approval_policy must win:\n%s", doc)
	}
	if !strings.Contains(doc, "sandbox_mode = \"workspace-write\"") {
		t.Errorf("sandbox_mode default missing:\n%s", doc)
	}

	first := doc
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	again, _ := os.ReadFile(path)
	if string(again) != first {
		t.Errorf("codex writer is not idempotent:\nfirst:\n%s\nagain:\n%s", first, again)
	}
	if strings.Count(doc, "model_provider =") != 1 || strings.Count(doc, "model =") != 1 {
		t.Errorf("root key duplicated:\n%s", doc)
	}
}

func TestWriteCodexMovesStaleRootKeysAboveTables(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	path := cfg.Clients.Codex.Path
	// The old writer appended its block at the end of the file, so the keys it
	// wrote there actually lived inside the last [model_providers.*] table.
	codexSeed(t, path, "model = \"stale-model\"\nmodel_provider = \"stale\"\n\n[mcp_servers.docs]\ncommand = \"docs\"\n\n[model_providers.old]\nname = \"old\"\nmodel = \"stale-nested\"\n")
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	data, _ := os.ReadFile(path)
	doc := string(data)
	if strings.Contains(doc, "stale-model") || strings.Contains(doc, "model_provider = \"stale\"") {
		t.Errorf("stale root selection survived:\n%s", doc)
	}
	if codexRootLine(doc, "model") > codexFirstTableLine(doc) {
		t.Errorf("model ended up below a table:\n%s", doc)
	}
	if !strings.Contains(doc, "[mcp_servers.docs]") {
		t.Errorf("foreign table lost:\n%s", doc)
	}
}

func TestWriteCodexChatGPTAccountsEmitProviderAndProfile(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	path := cfg.Clients.Codex.Path
	cfg.Clients.Codex.ChatGPTAccounts = []string{" tokenharbor ", "tokenharbor", "chatgpt", "nvidia1", ""}
	writeModelRC(t, cfg.ConfigDir, "chatgpt", "model add 'chatgpt/gpt-5.6-sol' --name 'GPT 5.6 Sol' --context-window 400000\nmodel large 'chatgpt/gpt-5.6-sol'\n")
	codexSeed(t, path, "# my codex config\n")
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, _ := os.ReadFile(path)
	doc := string(data)
	if !strings.Contains(doc, "[model_providers.chatgpt]\nname = \"chatgpt (ChatGPT)\"\nbase_url = \"https://chatgpt.com/backend-api/codex\"\nwire_api = \"responses\"\nrequires_openai_auth = true\n") {
		t.Errorf("chatgpt provider table wrong:\n%s", doc)
	}
	if strings.Contains(doc, "[model_providers.chatgpt]\nname = \"chatgpt (ChatGPT)\"\nbase_url = \"https://chatgpt.com/backend-api/codex\"\nwire_api = \"responses\"\nenv_key") {
		t.Errorf("an OAuth provider must not carry env_key:\n%s", doc)
	}
	if !strings.Contains(doc, "[profiles.chatgpt]\nmodel = \"gpt-5.6-sol\"\nmodel_provider = \"chatgpt\"\n") {
		t.Errorf("chatgpt profile missing:\n%s", doc)
	}
	// tokenharbor/nvidia1 are environment accounts: a ChatGPT id that
	// collides with one would duplicate its table and break the TOML.
	if strings.Count(doc, "[model_providers.tokenharbor]") != 1 || strings.Count(doc, "[model_providers.nvidia1]") != 1 {
		t.Errorf("duplicate provider table:\n%s", doc)
	}
	if strings.Contains(doc, "[profiles.tokenharbor]") || strings.Contains(doc, "[profiles.nvidia1]") {
		t.Errorf("an environment account must not get a profile table:\n%s", doc)
	}
	first := doc
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	again, _ := os.ReadFile(path)
	if string(again) != first {
		t.Errorf("not idempotent:\nfirst:\n%s\nagain:\n%s", first, again)
	}
	// The literal credentials must never reach the file.
	assertNoSecretInTree(t, filepath.Dir(path), "nvapi-a", "")
	assertNoSecretInTree(t, filepath.Dir(path), "thk_live_a", "")
}

func TestWriteCodexPrunesRemovedManagedTables(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	path := cfg.Clients.Codex.Path
	cfg.Clients.Codex.ChatGPTAccounts = []string{"chatgpt"}
	codexSeed(t, path, "")
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	cfg.Clients.Codex.ChatGPTAccounts = nil
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	data, _ := os.ReadFile(path)
	doc := string(data)
	if strings.Contains(doc, "chatgpt") {
		t.Errorf("removed ChatGPT account survived:\n%s", doc)
	}
	if !strings.Contains(doc, "[model_providers.nvidia1]") {
		t.Errorf("environment provider lost:\n%s", doc)
	}
}

func TestCodexUsesConfiguredDefaultAgent(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	// Give the account two models so the choice is a real one, not the only entry.
	writeModelRC(t, cfg.ConfigDir, "tokenharbor", "model add 'tokenharbor/deepseek-v4-flash:free' --name 'a'\nmodel add 'tokenharbor/deepseek-v4.1-flash:free' --name 'b'\n")
	cfg.Agents = settings.Agents{DefaultAccount: "tokenharbor", DefaultModel: "deepseek-v4.1-flash:free"}
	if err := WriteCodexConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(cfg.Clients.Codex.Path)
	if err != nil {
		t.Fatal(err)
	}
	body := string(data)
	if !strings.Contains(body, "model_provider = \"tokenharbor\"") {
		t.Errorf("model_provider not switched to the configured account:\n%s", body)
	}
	if !strings.Contains(body, "model = \"deepseek-v4.1-flash:free\"") {
		t.Errorf("model not switched to the configured model:\n%s", body)
	}
}

// Bridge mode (the default) points the Antigravity CLI at the bridge's Gemini
// surface without the user configuring gemini_base_url, and lists one
// family-qualified entry per model instead of one per account.
func TestWriteAntigravityBridgeByDefault(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	cfg.Clients.Antigravity.SettingsPath = filepath.Join(t.TempDir(), "antigravity-cli", "settings.json")
	if err := WriteAntigravityConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(cfg.Clients.Antigravity.SettingsPath)
	if err != nil {
		t.Fatal(err)
	}
	var doc struct {
		ModelProvider      string `json:"modelProvider"`
		CustomModelsConfig struct {
			CustomModels []struct {
				ModelName string `json:"modelName"`
			} `json:"customModels"`
		} `json:"customModelsConfig"`
	}
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatalf("%s: %v", data, err)
	}
	if doc.ModelProvider != "gemini" {
		t.Errorf("modelProvider = %q", doc.ModelProvider)
	}
	names := make([]string, 0, len(doc.CustomModelsConfig.CustomModels))
	for _, entry := range doc.CustomModelsConfig.CustomModels {
		names = append(names, entry.ModelName)
	}
	// Family-qualified ids against the bridge's /v1beta Gemini surface, one
	// entry per model (the accounts are the bridge's business now).
	want := []string{
		"gemini-api://http://127.0.0.1:8091/v1beta/models/nvidia/z-ai/glm-5.3-flash",
		"gemini-api://http://127.0.0.1:8091/v1beta/models/tokenharbor/deepseek-v4.1-flash:free",
	}
	if len(names) != len(want) {
		t.Fatalf("models = %v, want %v", names, want)
	}
	for _, id := range want {
		if !containsString(names, id) {
			t.Errorf("model %s missing from %v", id, names)
		}
	}
}

// The default routes hermes through the bridge: one provider, the bridge token
// in the .env the config references, family-qualified ids, and the per-account
// entries pruned.
func TestWriteHermesConfigBridgeByDefault(t *testing.T) {
	cfg, _ := clientTestConfig(t)
	dir := t.TempDir()
	cfg.Clients.Hermes = settings.HermesTarget{
		Enabled: true, Path: filepath.Join(dir, "hermes", "config.yaml"),
		EnvPath: filepath.Join(dir, "hermes", ".env"),
	}
	if err := os.MkdirAll(filepath.Dir(cfg.Clients.Hermes.Path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := WriteHermesConfig(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(cfg.Clients.Hermes.Path)
	if err != nil {
		t.Fatal(err)
	}
	var doc struct {
		Providers map[string]struct {
			API    string   `yaml:"api"`
			APIKey string   `yaml:"api_key"`
			Models []string `yaml:"models"`
		} `yaml:"providers"`
	}
	if err := yaml.Unmarshal(data, &doc); err != nil {
		t.Fatalf("%s: %v", data, err)
	}
	entry, ok := doc.Providers[bridgeProviderName]
	if !ok {
		t.Fatalf("no bridge provider: %s", data)
	}
	if entry.API != bridgeBaseURL(cfg) {
		t.Errorf("api = %q, want the bridge", entry.API)
	}
	if entry.APIKey != "${OMEGA_BRIDGE_AUTH_TOKEN}" {
		t.Errorf("api_key = %q, want the bridge variable reference", entry.APIKey)
	}
	if _, stale := doc.Providers["nvidia1"]; stale {
		t.Error("the per-account provider survived")
	}
	env, err := os.ReadFile(cfg.Clients.Hermes.EnvPath)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(env), "OMEGA_BRIDGE_AUTH_TOKEN=bridge-secret-token") {
		t.Errorf("the .env does not carry the bridge token:\n%s", env)
	}
}
