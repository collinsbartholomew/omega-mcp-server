package autosvc

import (
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
)

// Environment accounts always win over the settings file, so scrub every
// credential variable to keep the test hermetic on machines that export them.
func scrubAgentEnv(t *testing.T) {
	t.Helper()
	for _, family := range []string{"NVIDIA_AGENT_", "TOKENHARBOR_AGENT_"} {
		for i := 0; i < 100; i++ {
			t.Setenv(family+strconv.Itoa(i), "")
		}
	}
	t.Setenv("OMEGA_KEYS_FILE", "")
}

// The Codex provider tables point at the bridge, and a client pointed
// directly at a family asks for that account's own key. `--provider <id>` must
// print exactly that account's key and never the bridge token, so a direct
// client (Crush, pi, Zed, Codex direct tables) never receives a credential it
// cannot use.
func TestTokenCommandPrintsProviderKey(t *testing.T) {
	home := t.TempDir()
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", filepath.Join(home, "settings.json"))
	scrubAgentEnv(t)
	if err := os.MkdirAll(home, 0o700); err != nil {
		t.Fatal(err)
	}
	// One inline account so the document validates without a real environment.
	settings := `{"bridge":{"enabled":true,"auth_token":"bridge-token-1"},"clients":{"codex":{"enabled":true}},"providers":{"accounts":{"NVIDIA_AGENT_1":"nvapi-token-test"}}}`
	if err := os.WriteFile(filepath.Join(home, "settings.json"), []byte(settings), 0o600); err != nil {
		t.Fatal(err)
	}

	code, out := captureStdout(t, func() int { return runTokenCommand([]string{tokenCommandFlag, "nvidia1"}) })
	if code != 0 {
		t.Fatalf("token command exited %d", code)
	}
	if got := strings.TrimSpace(out); got != "nvapi-token-test" {
		t.Fatalf("token = %q, want the provider's own key", got)
	}
	if strings.Contains(out, "bridge-token-1") {
		t.Fatal("the bridge token must not be handed to a direct endpoint")
	}
}

// A bridge-pointed client (Codex against NVIDIA, which has no /v1/responses
// route) asks for the bridge token with the bare command; that is the only
// credential the bridge accepts.
func TestTokenCommandPrintsBridgeToken(t *testing.T) {
	home := t.TempDir()
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", filepath.Join(home, "settings.json"))
	scrubAgentEnv(t)
	settings := `{"bridge":{"enabled":true,"auth_token":"bridge-token-1"},"providers":{"accounts":{"NVIDIA_AGENT_1":"nvapi-token-test"}}}`
	if err := os.WriteFile(filepath.Join(home, "settings.json"), []byte(settings), 0o600); err != nil {
		t.Fatal(err)
	}
	for _, args := range [][]string{nil, {tokenCommandBridge}} {
		code, out := captureStdout(t, func() int { return runTokenCommand(args) })
		if code != 0 {
			t.Fatalf("token %v exited %d", args, code)
		}
		if got := strings.TrimSpace(out); got != "bridge-token-1" {
			t.Fatalf("token %v = %q, want the bridge token", args, got)
		}
		if strings.Contains(out, "nvapi-token-test") {
			t.Fatal("the account key must not be handed to a bridge client")
		}
	}
}

func TestTokenCommandReportsUnknownProvider(t *testing.T) {
	home := t.TempDir()
	t.Setenv("HOME", home)
	t.Setenv("OMEGA_SETTINGS_FILE", filepath.Join(home, "settings.json"))
	scrubAgentEnv(t)
	if err := os.WriteFile(filepath.Join(home, "settings.json"), []byte(`{}`), 0o600); err != nil {
		t.Fatal(err)
	}
	code, out := captureStdout(t, func() int { return runTokenCommand([]string{tokenCommandFlag + "=nosuch"}) })
	if code == 0 {
		t.Fatal("unknown provider must fail")
	}
	if strings.TrimSpace(out) != "" {
		t.Fatalf("unknown provider printed %q", out)
	}
}
