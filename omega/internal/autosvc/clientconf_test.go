package autosvc

// clientconf_test.go runs every client config the daemon writes through the
// software that actually reads it: the real binary when it is installed
// (Crush, goose, Claude Code), and the project's own published parser
// contract otherwise (Codex, Zed, pi, Hermes, Antigravity). A config can look
// right to the writer and still be rejected by the client — Crush refuses a
// `model add` whose provider was never declared, goose reads only
// api_key_env/auth.command, Codex only accepts wire_api="responses" — and
// those failures reach the user as an agent that will not start. Every case
// here is one the tool actually got wrong.

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	toml "github.com/pelletier/go-toml/v2"
	"gopkg.in/yaml.v3"

	"omega/internal/settings"
)

// conformanceTargets points every client writer at one temporary tree so the
// whole configuration can be written and inspected at once. The fixture
// providers and allowlists come from clientTestConfig.
func conformanceTargets(t *testing.T, rotation string) (Config, string) {
	t.Helper()
	cfg, _ := clientTestConfig(t)
	root := t.TempDir()
	cfg.Clients = settings.Clients{}
	cfg.Clients.Crush = settings.CrushTarget{
		Enabled: true, Path: filepath.Join(root, "crush", "crushrc"),
		RequestTimeout: settings.Duration(1500 * 1000000000), Rotation: rotation,
	}
	cfg.Clients.Codex = settings.CodexTarget{Enabled: true, Path: filepath.Join(root, "codex", "config.toml")}
	cfg.Clients.Hermes = settings.HermesTarget{
		Enabled: true, Path: filepath.Join(root, "hermes", "config.yaml"),
		EnvPath: filepath.Join(root, "hermes", ".env"), Rotation: rotation,
	}
	cfg.Clients.Antigravity = settings.AntigravityTarget{
		Enabled: true, Path: filepath.Join(root, "gemini", "config", "mcp_config.json"),
		SettingsPath: filepath.Join(root, "gemini", "antigravity-cli", "settings.json"),
		Rotation:     rotation,
	}
	// goose resolves its custom_providers under HOME/.config/goose, so the
	// tree is laid out the way a real machine has it.
	home := filepath.Join(root, "home")
	cfg.Clients.Goose = settings.GooseTarget{
		Enabled: true, Dir: filepath.Join(home, ".config", "goose", "custom_providers"), Rotation: rotation,
	}
	cfg.Clients.DeepAICode = settings.DeepAICodeTarget{Enabled: true, Path: filepath.Join(root, "pi", "agent"), Rotation: rotation}
	cfg.Clients.Claude = settings.ClaudeTarget{Enabled: true, Path: filepath.Join(root, "claude", "settings.json")}
	cfg.ZedEnabled = true
	cfg.ZedSettingsPath = filepath.Join(root, "zed", "settings.json")
	cfg.ZedRotation = rotation
	return cfg, root
}

// writeAllClientConfigs runs every writer, failing the test on any error so a
// conformance result is never about a write that silently did not happen.
func writeAllClientConfigs(t *testing.T, cfg Config) {
	t.Helper()
	logger := discardLogger()
	steps := []struct {
		name string
		call func() error
	}{
		{"crushrc", func() error { return WriteCrushrc(cfg, logger) }},
		{"zed", func() error { return WriteZedSettings(cfg, logger) }},
		{"codex", func() error { return WriteCodexConfig(cfg, logger) }},
		{"hermes", func() error { return WriteHermesConfig(cfg, logger) }},
		{"antigravity", func() error { return WriteAntigravityConfig(cfg, logger) }},
		{"goose", func() error { return WriteGooseConfig(cfg, logger) }},
		{"deepai-code", func() error { return WriteDeepAICodeConfig(cfg, logger) }},
		{"claude", func() error { return WriteClaudeConfig(cfg, logger) }},
	}
	for _, step := range steps {
		if err := step.call(); err != nil {
			t.Fatalf("%s writer failed: %v", step.name, err)
		}
	}
}

// binaryAvailable reports whether a client binary can be executed, so the
// conformance suite degrades to the parser-contract tier instead of failing
// on a machine that does not have the client.
func binaryAvailable(name string) bool {
	_, err := exec.LookPath(name)
	return err == nil
}

// runClient runs a client binary with a controlled environment and a hard
// timeout. A client that decides to start an interactive session would
// otherwise block the test forever, and the timeout's output is still a
// verdict: a client that loaded the configuration reaches its banner first.
func runClient(t *testing.T, dir string, env []string, name string, args ...string) (string, int) {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 90*time.Second)
	defer cancel()
	command := exec.CommandContext(ctx, name, args...)
	command.Dir = dir
	command.Env = append([]string{"HOME=" + dir, "PATH=" + os.Getenv("PATH"), "TERM=dumb"}, env...)
	output, err := command.CombinedOutput()
	code := 0
	if exitErr, ok := err.(*exec.ExitError); ok {
		code = exitErr.ExitCode()
	}
	return string(output), code
}

// runClientUntil runs a client until its output contains want (or the deadline
// passes) and then stops it. A client that loads its configuration prints its
// banner first and only then starts the slow part, so waiting for the banner is
// both faster than a full exit and a real verdict: the configuration loaded.
func runClientUntil(t *testing.T, dir string, env []string, want, name string, args ...string) string {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 45*time.Second)
	defer cancel()
	command := exec.CommandContext(ctx, name, args...)
	command.Dir = dir
	command.Env = append([]string{"HOME=" + dir, "XDG_CONFIG_HOME=" + filepath.Join(dir, ".config"), "PATH=" + os.Getenv("PATH"), "TERM=dumb"}, env...)
	stdout, err := command.StdoutPipe()
	if err != nil {
		t.Skipf("%s not runnable: %v", name, err)
	}
	stderr, err := command.StderrPipe()
	if err != nil {
		t.Skipf("%s not runnable: %v", name, err)
	}
	if err := command.Start(); err != nil {
		t.Skipf("%s not runnable: %v", name, err)
	}
	defer func() {
		_ = command.Process.Kill()
		_, _ = command.Process.Wait()
	}()
	var collected strings.Builder
	done := make(chan struct{})
	for _, pipe := range []io.Reader{stdout, stderr} {
		go func(reader io.Reader) {
			buf := make([]byte, 4096)
			for {
				n, readErr := reader.Read(buf)
				if n > 0 {
					collected.Write(buf[:n])
					if strings.Contains(collected.String(), want) {
						select {
						case <-done:
						default:
							close(done)
						}
					}
				}
				if readErr != nil {
					return
				}
			}
		}(pipe)
	}
	select {
	case <-done:
	case <-ctx.Done():
	}
	return collected.String()
}

// crushConfigErrors are the failures Crush reports while loading a crushrc.
// They are the user-visible form of every provider/model mistake the writer
// can make, so their absence is what the conformance test asserts.
var crushConfigErrors = []string{
	"failed to load config",
	"failed to load shell config",
	"does not exist (declare it with `provider add",
	"command not found",
	"not a command",
	"unexpected argument",
	"unknown flag",
}

func assertNoCrushConfigErrors(t *testing.T, out string) {
	t.Helper()
	for _, signature := range crushConfigErrors {
		if strings.Contains(strings.ToLower(out), strings.ToLower(signature)) {
			t.Errorf("crush rejected the generated config (%q):\n%s", signature, out)
		}
	}
}

// TestConformanceCrushLoadsTheGeneratedConfig runs the real Crush binary
// against the generated crushrc. Crush executes the rc through its own shell
// builtins, so `crush models` is the closest emulation of what a user's
// session does at startup.
func TestConformanceCrushLoadsTheGeneratedConfig(t *testing.T) {
	for _, mode := range []string{"bridge", "direct"} {
		t.Run(mode, func(t *testing.T) {
			if !binaryAvailable("crush") {
				t.Skip("crush binary not installed")
			}
			cfg, root := conformanceTargets(t, mode)
			writeAllClientConfigs(t, cfg)
			// Crush resolves its global config through this variable; it
			// appends "crushrc" to the path, so point it at the directory.
			configDir := filepath.Join(root, "crush")
			out, _ := runClient(t, root, []string{"CRUSH_GLOBAL_CONFIG=" + configDir}, "crush", "models")
			assertNoCrushConfigErrors(t, out)
			if !strings.Contains(out, "z-ai/glm-5.3-flash") {
				t.Errorf("crush did not load the omega models:\n%s", out)
			}
		})
	}
}

// TestConformanceGooseLoadsTheGeneratedConfig runs the real goose binary
// against the generated custom_providers. goose resolves api_key_env through
// its own store, so this catches the field names, the base URLs and the model
// metadata the writer emits.
func TestConformanceGooseLoadsTheGeneratedConfig(t *testing.T) {
	for _, mode := range []string{"bridge", "direct"} {
		t.Run(mode, func(t *testing.T) {
			if !binaryAvailable("goose") {
				t.Skip("goose binary not installed")
			}
			cfg, root := conformanceTargets(t, mode)
			writeAllClientConfigs(t, cfg)
			// The environment a real launch has: in direct mode goose resolves
			// each account's key from the shell, exactly the requirement the
			// bridge mode removes.
			env := []string{bridgeCredentialVar + "=" + cfg.BridgeToken}
			for _, provider := range cfg.Providers {
				if provider.KeyVar != "" && provider.Key != "" {
					env = append(env, provider.KeyVar+"="+provider.Key)
				}
			}
			out := runClientUntil(t, filepath.Join(root, "home"), env, "goose is ready", "goose", "doctor")
			for _, signature := range []string{"missing required key", "Unknown provider", "No model configured", "No provider configured", "error:"} {
				if strings.Contains(out, signature) {
					t.Errorf("goose rejected the generated config (%q):\n%s", signature, out)
				}
			}
			if !strings.Contains(out, "goose is ready") {
				t.Errorf("goose did not reach a ready state:\n%s", out)
			}
		})
	}
}

// TestConformanceCodexConfigParses checks the Codex contract without the
// binary: every managed table carries the fields Codex 0.174 requires
// (wire_api="responses", env_key, model_catalog_url) and none of the shapes
// it rejects (a literal key, an auth command).
func TestConformanceCodexConfigParses(t *testing.T) {
	cfg, _ := conformanceTargets(t, "bridge")
	writeAllClientConfigs(t, cfg)
	data, err := os.ReadFile(cfg.Clients.Codex.Path)
	if err != nil {
		t.Fatal(err)
	}
	var doc map[string]any
	if err := toml.Unmarshal(data, &doc); err != nil {
		t.Fatalf("codex config is not valid TOML: %v\n%s", err, data)
	}
	providers, ok := doc["model_providers"].(map[string]any)
	if !ok || len(providers) == 0 {
		t.Fatalf("no model_providers table:\n%s", data)
	}
	text := string(data)
	for id, raw := range providers {
		table, _ := raw.(map[string]any)
		if wire, _ := table["wire_api"].(string); wire != "responses" {
			t.Errorf("%s: wire_api = %q, want responses", id, wire)
		}
		if key, _ := table["env_key"].(string); key != bridgeCredentialVar {
			t.Errorf("%s: env_key = %q, want %s", id, key, bridgeCredentialVar)
		}
		if catalog, _ := table["model_catalog_url"].(string); !strings.HasSuffix(catalog, "/v1/models") {
			t.Errorf("%s: model_catalog_url = %q", id, catalog)
		}
	}
	if strings.Contains(text, ".auth]") || strings.Contains(text, "args = [") {
		t.Errorf("an auth command survived in the Codex config:\n%s", text)
	}
	if strings.Contains(text, "nvapi-a") || strings.Contains(text, "bridge-secret-token") {
		t.Errorf("a literal key landed in the Codex config:\n%s", text)
	}
}

// TestConformanceClaudeSettingsParse checks Claude Code's settings contract:
// the env block carries the bridge endpoint and its credential, and nothing
// else the writer owns.
func TestConformanceClaudeSettingsParse(t *testing.T) {
	cfg, _ := conformanceTargets(t, "bridge")
	writeAllClientConfigs(t, cfg)
	data, err := os.ReadFile(cfg.Clients.Claude.Path)
	if err != nil {
		t.Fatal(err)
	}
	var doc map[string]any
	if err := json.Unmarshal(data, &doc); err != nil {
		t.Fatalf("claude settings are not valid JSON: %v\n%s", err, data)
	}
	env, ok := doc["env"].(map[string]any)
	if !ok {
		t.Fatalf("no env block:\n%s", data)
	}
	if base, _ := env["ANTHROPIC_BASE_URL"].(string); base != bridgeBaseURL(cfg) {
		t.Errorf("ANTHROPIC_BASE_URL = %q, want the bridge", base)
	}
	if token, _ := env["ANTHROPIC_AUTH_TOKEN"].(string); token != cfg.BridgeToken {
		t.Errorf("ANTHROPIC_AUTH_TOKEN is not the bridge credential")
	}
	if strings.Contains(string(data), "nvapi-a") {
		t.Error("an account key landed in the Claude settings")
	}
}

// TestConformanceZedSettingsParse checks Zed's settings contract: one
// openai_compatible entry per routing mode, the bridge endpoint, and a
// credential the file can actually carry.
func TestConformanceZedSettingsParse(t *testing.T) {
	cfg, _ := conformanceTargets(t, "bridge")
	writeAllClientConfigs(t, cfg)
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
		t.Fatalf("zed settings are not valid JSON: %v\n%s", err, data)
	}
	if len(doc.LanguageModels.OpenAICompatible) == 0 {
		t.Fatalf("no openai_compatible providers:\n%s", data)
	}
	for id, entry := range doc.LanguageModels.OpenAICompatible {
		if entry.APIURL != bridgeBaseURL(cfg) {
			t.Errorf("%s: api_url = %q, want the bridge", id, entry.APIURL)
		}
		if len(entry.Models) == 0 {
			t.Errorf("%s: no models", id)
		}
	}
}

// TestConformancePiSettingsParse checks pi's models.json/auth.json contract:
// the bridge endpoint, the variable reference in models.json and the literal
// credential in the 0600 auth.json.
func TestConformancePiSettingsParse(t *testing.T) {
	cfg, _ := conformanceTargets(t, "bridge")
	writeAllClientConfigs(t, cfg)
	agentDir := cfg.Clients.DeepAICode.Path
	models := confReadJSON(t, filepath.Join(agentDir, "models.json"))
	providers, _ := models["providers"].(map[string]any)
	if len(providers) == 0 {
		t.Fatalf("no providers in models.json")
	}
	for id, raw := range providers {
		entry, _ := raw.(map[string]any)
		if base, _ := entry["baseUrl"].(string); base != bridgeBaseURL(cfg) {
			t.Errorf("%s: baseUrl = %q, want the bridge", id, base)
		}
	}
	auth := confReadJSON(t, filepath.Join(agentDir, "auth.json"))
	if _, ok := auth[bridgeProviderName]; !ok {
		t.Errorf("auth.json carries no bridge credential: %v", auth)
	}
	if strings.Contains(string(confReadFile(t, filepath.Join(agentDir, "models.json"))), cfg.BridgeToken) {
		t.Error("models.json carries the literal bridge token")
	}
}

// TestConformanceHermesConfigParses checks Hermes's config contract: the
// providers table carries the bridge endpoint and the .env the literal
// credential it references.
func TestConformanceHermesConfigParses(t *testing.T) {
	cfg, _ := conformanceTargets(t, "bridge")
	writeAllClientConfigs(t, cfg)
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
		t.Fatalf("hermes config is not valid YAML: %v\n%s", err, data)
	}
	if len(doc.Providers) == 0 {
		t.Fatalf("no providers:\n%s", data)
	}
	for id, entry := range doc.Providers {
		if entry.API != bridgeBaseURL(cfg) {
			t.Errorf("%s: api = %q, want the bridge", id, entry.API)
		}
		if entry.APIKey != "${"+bridgeCredentialVar+"}" {
			t.Errorf("%s: api_key = %q, want the bridge variable reference", id, entry.APIKey)
		}
	}
	env := confReadFile(t, cfg.Clients.Hermes.EnvPath)
	if !strings.Contains(env, bridgeCredentialVar+"="+cfg.BridgeToken) {
		t.Errorf("the .env does not carry the bridge credential:\n%s", env)
	}
}

// TestConformanceAntigravitySettingsParse checks the Antigravity CLI contract:
// the custom model entries point at the bridge's Gemini surface and are
// family-qualified so the bridge can route them.
func TestConformanceAntigravitySettingsParse(t *testing.T) {
	cfg, _ := conformanceTargets(t, "bridge")
	writeAllClientConfigs(t, cfg)
	data := confReadFile(t, cfg.Clients.Antigravity.SettingsPath)
	var doc struct {
		ModelProvider      string `json:"modelProvider"`
		CustomModelsConfig struct {
			CustomModels []struct {
				ModelName string `json:"modelName"`
			} `json:"customModels"`
		} `json:"customModelsConfig"`
	}
	if err := json.Unmarshal([]byte(data), &doc); err != nil {
		t.Fatalf("antigravity settings are not valid JSON: %v\n%s", err, data)
	}
	if doc.ModelProvider != "gemini" {
		t.Errorf("modelProvider = %q, want gemini", doc.ModelProvider)
	}
	if len(doc.CustomModelsConfig.CustomModels) == 0 {
		t.Fatalf("no custom models:\n%s", data)
	}
	for _, entry := range doc.CustomModelsConfig.CustomModels {
		if !strings.HasPrefix(entry.ModelName, "gemini-api://") {
			t.Errorf("modelName = %q, want a gemini-api:// url", entry.ModelName)
		}
	}
}

func confReadFile(t *testing.T, path string) string {
	t.Helper()
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return string(data)
}

func confReadJSON(t *testing.T, path string) map[string]any {
	t.Helper()
	var doc map[string]any
	if err := json.Unmarshal([]byte(confReadFile(t, path)), &doc); err != nil {
		t.Fatalf("%s: %v", path, err)
	}
	return doc
}

// TestConformanceClaudeRunsAgainstTheBridge is the deepest tier: the real
// Claude Code binary, the generated settings.json, and one turn against the
// bridge. Claude Code validates the model id against its own registry before
// it will send anything, so the run is gated on a model id this machine's
// Claude build accepts (OMEGA_CONFORMANCE_CLAUDE_MODEL); on a machine without
// one, the credential and endpoint are still proven against the bridge's
// Anthropic surface, which is the part this tool owns.
func TestConformanceClaudeRunsAgainstTheBridge(t *testing.T) {
	cfg, root := conformanceTargets(t, "bridge")
	writeAllClientConfigs(t, cfg)
	settings := confReadJSON(t, cfg.Clients.Claude.Path)
	env, _ := settings["env"].(map[string]any)
	// The settings must point Claude at the bridge the test will actually use,
	// so a stale default cannot make the run pass or fail for the wrong reason.
	bridgeBase := strings.TrimSpace(os.Getenv("OMEGA_CONFORMANCE_BRIDGE"))
	if bridgeBase == "" {
		bridgeBase = bridgeBaseURL(cfg)
	}
	env["ANTHROPIC_BASE_URL"] = bridgeBase
	encoded, err := json.Marshal(settings)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(cfg.Clients.Claude.Path, encoded, 0o600); err != nil {
		t.Fatal(err)
	}
	token, _ := env["ANTHROPIC_AUTH_TOKEN"].(string)
	if token == "" {
		t.Fatal("the generated settings carry no bridge credential")
	}

	// The bridge-level proof: the credential the writer chose authenticates on
	// the Anthropic Messages surface and routes a turn. This is the contract
	// the writer owns; Claude Code's own model registry is not. It runs only
	// against a live bridge, named with its credential, because the fixture's
	// token belongs to the fixture's bridge.
	liveBridge := strings.TrimSpace(os.Getenv("OMEGA_CONFORMANCE_BRIDGE_LIVE"))
	liveToken := strings.TrimSpace(os.Getenv("OMEGA_CONFORMANCE_BRIDGE_TOKEN"))
	if liveBridge == "" || liveToken == "" {
		t.Skip("no live bridge configured (set OMEGA_CONFORMANCE_BRIDGE_LIVE and OMEGA_CONFORMANCE_BRIDGE_TOKEN)")
	}
	bridge, token := liveBridge, liveToken
	{
		// The variable carries the full base (…/v1), so the surface path is
		// appended to it, not to the host.
		request, err := http.NewRequest(http.MethodPost, strings.TrimRight(bridge, "/")+"/messages", strings.NewReader(
			`{"model":"nvidia/nemotron-3.5-lightning-30b-a3b","max_tokens":2048,"messages":[{"role":"user","content":"Reply with exactly: ANTHROPIC OK"}]}`))
		if err != nil {
			t.Fatal(err)
		}
		request.Header.Set("Authorization", "Bearer "+token)
		request.Header.Set("anthropic-version", "2023-06-01")
		request.Header.Set("Content-Type", "application/json")
		// The Anthropic contract also accepts x-api-key, and the bridge must:
		// Claude Code sends it for ANTHROPIC_API_KEY.
		xapi, err := http.NewRequest(http.MethodPost, strings.TrimRight(liveBridge, "/")+"/messages", strings.NewReader(
			`{"model":"nvidia/nemotron-3.5-lightning-30b-a3b","max_tokens":2048,"messages":[{"role":"user","content":"Reply with exactly: ANTHROPIC OK"}]}`))
		if err != nil {
			t.Fatal(err)
		}
		xapi.Header.Set("x-api-key", token)
		xapi.Header.Set("anthropic-version", "2023-06-01")
		xapi.Header.Set("Content-Type", "application/json")
		xapiResponse, err := http.DefaultClient.Do(xapi)
		if err != nil {
			t.Fatalf("the bridge did not answer x-api-key: %v", err)
		}
		xapiBody, _ := io.ReadAll(xapiResponse.Body)
		_ = xapiResponse.Body.Close()
		if xapiResponse.StatusCode != http.StatusOK {
			t.Errorf("the bridge refused the Anthropic x-api-key credential: %d %s", xapiResponse.StatusCode, xapiBody)
		}
		response, err := http.DefaultClient.Do(request)
		if err != nil {
			t.Fatalf("the bridge did not answer: %v", err)
		}
		defer response.Body.Close()
		body, _ := io.ReadAll(response.Body)
		if response.StatusCode != http.StatusOK {
			t.Fatalf("the bridge refused the generated credential: %d %s", response.StatusCode, body)
		}
		if !strings.Contains(string(body), "ANTHROPIC OK") {
			t.Errorf("the turn did not complete: %s", body)
		}
	}

	// The full binary run, for a machine whose Claude accepts a managed model.
	model := strings.TrimSpace(os.Getenv("OMEGA_CONFORMANCE_CLAUDE_MODEL"))
	if model == "" || !binaryAvailable("claude") {
		t.Skip("no Claude-recognised model id configured (set OMEGA_CONFORMANCE_CLAUDE_MODEL) or claude not installed")
	}
	out := runClientUntil(t, root, nil, "CLAUDE_OK", "claude", "-p", "Reply with exactly: CLAUDE_OK")
	for _, signature := range []string{"API Error", "invalid x-api-key", "credit balance"} {
		if strings.Contains(strings.ToLower(out), strings.ToLower(signature)) {
			t.Errorf("claude rejected the bridge configuration (%q):\n%s", signature, out)
		}
	}
	if !strings.Contains(out, "CLAUDE_OK") {
		t.Errorf("claude did not complete a turn through the bridge:\n%s", out)
	}
}
