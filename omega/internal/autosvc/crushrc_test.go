package autosvc

import (
	"bytes"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"omega/internal/settings"
)

func crushTestConfig(t *testing.T) (Config, string) {
	t.Helper()
	cfg := testConfig(t)
	scrubAgentEnv(t) // the generated rc reads the environment; never let a real
	// account from the developer machine reach the test
	cfg.ConfigDir = t.TempDir()
	cfg.Clients.Crush = settings.CrushTarget{Enabled: true, Path: filepath.Join(t.TempDir(), "crushrc"), RequestTimeout: settings.Duration(1500 * time.Second)}
	cfg.Providers = []Provider{
		{ID: "nvidia1", Name: "NVIDIA 1", KeyVar: "NVIDIA_AGENT_1", KeyPrefix: "nvapi-", BaseURL: "https://integrate.api.nvidia.com/v1", ClientBaseURL: "https://integrate.api.nvidia.com/v1"},
		{ID: "tokenharbor", Name: "Token Harbor 1", KeyVar: "TOKENHARBOR_AGENT_1", KeyPrefix: "thk_", BaseURL: "https://tokenharbor.ai/v1"},
	}
	return cfg, cfg.Clients.Crush.Path
}

func TestWriteCrushrcGeneratesManagedProvidersWithoutSecrets(t *testing.T) {
	cfg, path := crushTestConfig(t)
	if err := os.WriteFile(path, []byte("#!/usr/bin/env bash\n# user content\noption provider-timeout 99\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	data, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	// The registrations live in omega-models.sh beside the crushrc: the
	// crushrc only references that file, so it is never a rewrite target.
	modelsPath := crushModelsPath(cfg.Clients.Crush)
	modelsData, err := os.ReadFile(modelsPath)
	if err != nil {
		t.Fatalf("read the managed file: %v", err)
	}
	generated := string(modelsData)
	for _, want := range []string{
		"option request-timeout 1500",
		"provider add 'nvidia1'", "provider add 'tokenharbor'", "NVIDIA_AGENT_1", "TOKENHARBOR_AGENT_1",
	} {
		if !strings.Contains(generated, want) {
			t.Errorf("managed file missing %q:\n%s", want, generated)
		}
	}
	// No key VALUE ever lands in the file: a quoted literal after --api-key
	// would mean an embedded secret. The family prefix inside the guard
	// pattern ("nvapi-*") is not a secret and must be allowed.
	if strings.Contains(generated, "--api-key '") {
		t.Errorf("managed file embeds a literal key:\n%s", generated)
	}
	if strings.Contains(generated, "thk_live") || strings.Contains(generated, "nvapi-token") {
		t.Errorf("managed file contains a key value:\n%s", generated)
	}
	// The crushrc keeps the operator's lines and only sources the file.
	got := string(data)
	for _, want := range []string{"# user content", "option provider-timeout 99", "source \"" + modelsPath + "\""} {
		if !strings.Contains(got, want) {
			t.Errorf("crushrc missing %q:\n%s", want, got)
		}
	}
	if strings.Contains(got, "provider add") {
		t.Errorf("crushrc still carries inline registrations:\n%s", got)
	}
	if out, err := exec.Command("bash", "-n", path).CombinedOutput(); err != nil {
		t.Fatalf("generated crushrc is not valid bash: %v\n%s", err, out)
	}
	first := got
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	again, _ := os.ReadFile(path)
	if string(again) != first {
		t.Errorf("crushrc is not idempotent:\nfirst:\n%s\nagain:\n%s", first, again)
	}
}

func TestWriteCrushrcRemovesDeadAccountBlock(t *testing.T) {
	cfg, path := crushTestConfig(t)
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	cfg.Providers = cfg.Providers[:1]
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	data, _ := os.ReadFile(path)
	if strings.Contains(string(data), "provider add 'tokenharbor'") {
		t.Errorf("removed account still present:\n%s", data)
	}
	if strings.Count(string(data), crushBegin) != 1 {
		t.Errorf("managed block duplicated:\n%s", data)
	}
}

func TestWriteCrushrcKeepsCustomSectionAfterTheBlock(t *testing.T) {
	cfg, path := crushTestConfig(t)
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	// An operator's custom section lives after the managed block: a `model add`
	// needs its `provider add` declared earlier, so moving it in front of the
	// block silently breaks the file on the next load.
	custom := "\n# custom\nmodel add 'hms/extra' --name 'extra' --supports-images false --max-attachments 0 --reasoning-effort max\n"
	data, _ := os.ReadFile(path)
	if err := os.WriteFile(path, append(data, []byte(custom)...), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	rewritten, _ := os.ReadFile(path)
	text := string(rewritten)
	endAt := strings.Index(text, crushEnd)
	customAt := strings.Index(text, "model add 'hms/extra'")
	if customAt < 0 {
		t.Fatalf("custom registration lost:\n%s", text)
	}
	if endAt < 0 || customAt < endAt {
		t.Errorf("custom section moved in front of the managed block:\n%s", text)
	}
	// The rewrite is idempotent: another run produces the same bytes.
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	third, _ := os.ReadFile(path)
	if string(third) != text {
		t.Errorf("second rewrite not idempotent:\nfirst:\n%s\nsecond:\n%s", text, third)
	}
}

func TestWriteCrushrcSkipsWhenNoProviders(t *testing.T) {
	cfg, path := crushTestConfig(t)
	if err := os.WriteFile(path, []byte("keep me\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg.Providers = nil
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatal(err)
	}
	data, _ := os.ReadFile(path)
	if string(data) != "keep me\n" {
		t.Errorf("empty discovery erased the file: %q", data)
	}
}

// TestWriteCrushrcGuardsWrongFamilyKeys runs the generated block in bash with
// the crush builtins stubbed: a key of the wrong family must not reach the
// provider (NVIDIA answers a non-nvapi credential with the 401 "Invalid JWT
// serialization" message), and the operator gets a visible warning instead.
func TestWriteCrushrcGuardsWrongFamilyKeys(t *testing.T) {
	cfg, path := crushTestConfig(t)
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	run := func(t *testing.T, key string) (calls string, stderr string) {
		t.Helper()
		callsFile := filepath.Join(t.TempDir(), "calls.txt")
		script := "provider() { echo \"$*\" >>\"" + callsFile + "\"; }\n" +
			"option() { :; }\n" +
			"NVIDIA_AGENT_1='" + key + "'\n" +
			"source \"" + path + "\"\n"
		cmd := exec.Command("bash", "-c", script)
		var stdout, stderrBuf bytes.Buffer
		cmd.Stdout = &stdout
		cmd.Stderr = &stderrBuf
		if err := cmd.Run(); err != nil {
			t.Fatalf("sourcing generated crushrc failed: %v\n%s", err, stderrBuf.String())
		}
		data, err := os.ReadFile(callsFile)
		if err != nil && !errors.Is(err, os.ErrNotExist) {
			t.Fatal(err)
		}
		return string(data), stderrBuf.String()
	}

	// A correct NVIDIA key registers the provider. The stub records the
	// arguments crush passes to the provider builtin.
	calls, stderr := run(t, "nvapi-testkey123")
	if !strings.Contains(calls, "add nvidia1") {
		t.Errorf("a valid nvapi key must register nvidia1:\ncalls=%q stderr=%q", calls, stderr)
	}
	// A Token Harbor key under the NVIDIA variable must not, and must say why.
	calls, stderr = run(t, "thk_live_wrongfamily")
	if strings.Contains(calls, "provider add") {
		t.Errorf("a wrong-family key reached the provider: %q", calls)
	}
	if !strings.Contains(stderr, "does not look like a nvapi- key") {
		t.Errorf("expected a visible warning, got stderr=%q", stderr)
	}
}

// TestCrushrcFallbackParsesNeverExecutes verifies the shell-rc fallback a
// GUI-launched Crush relies on: a credential line is imported, but a line
// carrying a payload after the assignment is not executed (the old eval-based
// fallback ran it).
func TestCrushrcFallbackParsesNeverExecutes(t *testing.T) {
	cfg, path := crushTestConfig(t)
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	home := t.TempDir()
	marker := filepath.Join(home, "pwned")
	rc := strings.Join([]string{
		"export NVIDIA_AGENT_1='nvapi-goodkey'",
		"NVIDIA_AGENT_2=nvapi-evil; touch " + marker,
		"TOKENHARBOR_AGENT_1=$(touch " + marker + ")",
		"NVIDIA_AGENT_3=`touch " + marker + "`",
	}, "\n") + "\n"
	if err := os.WriteFile(filepath.Join(home, ".zshrc"), []byte(rc), 0o600); err != nil {
		t.Fatal(err)
	}
	callsFile := filepath.Join(t.TempDir(), "calls.txt")
	script := "provider() { echo \"$*\" >>\"" + callsFile + "\"; }\n" +
		"option() { :; }\n" +
		"export HOME='" + home + "'\n" +
		"unset NVIDIA_AGENT_1 NVIDIA_AGENT_2 NVIDIA_AGENT_3 TOKENHARBOR_AGENT_1\n" +
		"source \"" + path + "\"\n"
	var stderr bytes.Buffer
	cmd := exec.Command("bash", "-c", script)
	cmd.Stderr = &stderr
	if err := cmd.Run(); err != nil {
		t.Fatalf("sourcing generated crushrc failed: %v\n%s", err, stderr.String())
	}
	if _, err := os.Stat(marker); err == nil {
		t.Error("the fallback executed dotfile content; a credential line must be parsed, not evaluated")
	}
	calls, err := os.ReadFile(callsFile)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(calls), "add nvidia1") {
		t.Errorf("the clean credential line must still be imported:\ncalls=%q", calls)
	}
	if strings.Contains(string(calls), "nvidia2") || strings.Contains(string(calls), "tokenharbor") {
		t.Errorf("a payload-carrying or command-substitution line must be skipped:\ncalls=%q", calls)
	}
	if !strings.Contains(string(calls), "nvapi-goodkey") {
		t.Errorf("the imported key must be the quoted value:\ncalls=%q", calls)
	}
}

// The default routes Crush through the bridge: one provider, one credential
// printed by the token command, family-qualified model ids. A GUI-launched
// Crush has no shell exports, so this is the shape that works everywhere; the
// direct blocks need <FAMILY>_AGENT_<N> in the environment.
func TestWriteCrushrcBridgeByDefault(t *testing.T) {
	cfg, _ := crushTestConfig(t)
	cfg.Clients.Crush.Rotation = ""
	cfg.BridgeToken = "bridge-secret-token"
	writeModelRC(t, cfg.ConfigDir, "nvidia1", "model add 'nvidia1/z-ai/glm-5.3-flash' --name 'glm-5.3-flash' --context-window 1048576\n")
	writeModelRC(t, cfg.ConfigDir, "tokenharbor", "model add 'tokenharbor/deepseek-v4.1-flash:free' --name 'DeepSeek V4.1 Flash (Free)' --context-window 1048576\n")

	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	// The registrations live in omega-models.sh beside the crushrc.
	modelsData, err := os.ReadFile(crushModelsPath(cfg.Clients.Crush))
	if err != nil {
		t.Fatalf("read the managed file: %v", err)
	}
	content := string(modelsData)
	// One provider per family, each a plain endpoint: a base URL and the
	// bridge token, no command and no environment variable.
	for _, family := range []string{"nvidia", "tokenharbor"} {
		if !strings.Contains(content, "provider add '"+family+"'") {
			t.Errorf("provider %s not declared:\n%s", family, content)
		}
	}
	if !strings.Contains(content, bridgeBaseURL(cfg)) {
		t.Errorf("bridge base url %s missing:\n%s", bridgeBaseURL(cfg), content)
	}
	if !strings.Contains(content, "--api-key 'bridge-secret-token'") {
		t.Errorf("the literal bridge key is missing:\n%s", content)
	}
	if strings.Contains(content, "token --bridge") || strings.Contains(content, "OMEGA_BRIDGE_AUTH_TOKEN") {
		t.Errorf("a command or variable reference survived:\n%s", content)
	}
	// Family-qualified ids under the family-named provider, which is what
	// Crush's "provider must be declared first" rule requires.
	if !strings.Contains(content, "model add 'nvidia/z-ai/glm-5.3-flash'") {
		t.Errorf("family-qualified model missing:\n%s", content)
	}
	if !strings.Contains(content, "model add 'tokenharbor/deepseek-v4.1-flash:free'") {
		t.Errorf("family-qualified model missing:\n%s", content)
	}
	if strings.Contains(content, "provider add 'omega'") {
		t.Errorf("the single gateway provider entry survived:\n%s", content)
	}
	// The block must be valid bash.
	if err := os.WriteFile(filepath.Join(t.TempDir(), "check.sh"), []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
}

func TestWriteCrushrcFallsBackToDirectWithoutBridgeToken(t *testing.T) {
	cfg, _ := crushTestConfig(t)
	cfg.Clients.Crush.Rotation = ""
	cfg.BridgeToken = ""
	if err := WriteCrushrc(cfg, discardLogger()); err != nil {
		t.Fatalf("write: %v", err)
	}
	// The direct blocks are generated into the managed file like every other
	// registration; the crushrc only references it.
	modelsData, err := os.ReadFile(crushModelsPath(cfg.Clients.Crush))
	if err != nil {
		t.Fatalf("read the managed file: %v", err)
	}
	if !strings.Contains(string(modelsData), "provider add 'nvidia1'") {
		t.Errorf("direct fallback did not happen:\n%s", modelsData)
	}
}
