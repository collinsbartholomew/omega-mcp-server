package settings

import (
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

func TestDefaultGooseProvidersDir(t *testing.T) {
	home := t.TempDir()
	got := DefaultGooseProvidersDir(home)
	if runtime.GOOS == "windows" {
		if !strings.Contains(strings.ToLower(got), "block") || !strings.HasSuffix(got, filepath.Join("config", "custom_providers")) {
			t.Errorf("windows path = %q", got)
		}
		return
	}
	// goose does not honour XDG_CONFIG_HOME: its config dir is ~/.config/goose.
	if want := filepath.Join(home, ".config", "goose", "custom_providers"); got != want {
		t.Errorf("unix path = %q, want %q", got, want)
	}
}

func TestGooseClientSettingsAndEnv(t *testing.T) {
	home, path := testPath(t)
	defaults, err := Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	// The install gate defaults OFF on every client target: a fresh machine has
	// no config files yet, and gating on a file's own existence makes the
	// first write impossible — the daemon could never tell "not installed"
	// from "installed but never configured".
	if !defaults.Clients.Goose.Enabled || defaults.Clients.Goose.OnlyIfInstalled {
		t.Errorf("goose must default to enabled and NOT install-gated: %+v", defaults.Clients.Goose)
	}
	if defaults.Clients.Goose.Dir == "" {
		t.Error("goose dir default is empty")
	}

	dir := filepath.Join(home, "custom-goose")
	loaded, err := Load(path, lookupFrom(home, map[string]string{
		"OMEGA_GOOSE_ENABLED":           "false",
		"OMEGA_GOOSE_DIR":               dir,
		"OMEGA_GOOSE_ONLY_IF_INSTALLED": "true",
	}))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if loaded.Clients.Goose.Enabled || loaded.Clients.Goose.Dir != dir {
		t.Errorf("goose env override = %+v", loaded.Clients.Goose)
	}
}

func TestCodexChatGPTAccountsFileAndEnv(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(`{"clients":{"codex":{"chatgpt_accounts":["work"],"reasoning_effort":"high"}}}`), 0o600); err != nil {
		t.Fatal(err)
	}
	loaded, err := Load(path, lookupFrom(home, nil))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if len(loaded.Clients.Codex.ChatGPTAccounts) != 1 || loaded.Clients.Codex.ChatGPTAccounts[0] != "work" {
		t.Errorf("accounts = %v", loaded.Clients.Codex.ChatGPTAccounts)
	}
	if loaded.Clients.Codex.ReasoningEffort != "high" {
		t.Errorf("reasoning effort = %q", loaded.Clients.Codex.ReasoningEffort)
	}

	loaded, err = Load(path, lookupFrom(home, map[string]string{"OMEGA_CODEX_CHATGPT_ACCOUNTS": " work , personal ,, "}))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if want := []string{"work", "personal"}; strings.Join(loaded.Clients.Codex.ChatGPTAccounts, "|") != strings.Join(want, "|") {
		t.Errorf("env accounts = %v, want %v", loaded.Clients.Codex.ChatGPTAccounts, want)
	}
}

func TestValidateCodexChatGPTAccounts(t *testing.T) {
	home, path := testPath(t)
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	// A trailing number would look like a provider id derived from FAMILY_AGENT_N.
	good := `{"clients":{"codex":{"chatgpt_accounts":["work", "personal-max"]}}}`
	if err := os.WriteFile(path, []byte(good), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := Load(path, lookupFrom(home, nil)); err != nil {
		t.Fatalf("valid ids rejected: %v", err)
	}

	for _, tc := range []struct{ id, want string }{
		{"Work", "not a valid account id"},
		{"nvidia1", "collides"},
		{"tokenharbor2", "collides"},
		{"openai", "reserved"},
		{"2fa", "not a valid account id"},
		{"work", "more than once"},
	} {
		file := `{"clients":{"codex":{"chatgpt_accounts":["` + tc.id + `", "work"]}}}`
		if tc.id == "work" {
			file = `{"clients":{"codex":{"chatgpt_accounts":["work", "work"]}}}`
		}
		if err := os.WriteFile(path, []byte(file), 0o600); err != nil {
			t.Fatal(err)
		}
		_, err := Load(path, lookupFrom(home, nil))
		if tc.want == "" {
			if err != nil {
				t.Errorf("%q must be accepted: %v", tc.id, err)
			}
			continue
		}
		if err == nil || !strings.Contains(err.Error(), tc.want) {
			t.Errorf("%q: err = %v, want %q", tc.id, err, tc.want)
		}
	}
}

func TestValidateGooseDirWhenEnabled(t *testing.T) {
	s := DefaultSettings()
	s.Clients.Goose.Dir = "  "
	if err := s.Validate(); err == nil || !strings.Contains(err.Error(), "clients.goose.dir") {
		t.Errorf("empty goose dir must be reported: %v", err)
	}
	s.Clients.Goose.Enabled = false
	if err := s.Validate(); err != nil {
		t.Errorf("a disabled goose writer must not require a dir: %v", err)
	}
}

func TestAgentsDefaultsFromEnvAndValidation(t *testing.T) {
	home, path := testPath(t)
	loaded, err := Load(path, lookupFrom(home, map[string]string{
		"OMEGA_AGENTS_DEFAULT_ACCOUNT": "tokenharbor5",
		"OMEGA_AGENTS_DEFAULT_MODEL":   "deepseek-v4.1-flash:free",
	}))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if loaded.Agents.DefaultAccount != "tokenharbor5" || loaded.Agents.DefaultModel != "deepseek-v4.1-flash:free" {
		t.Fatalf("agents = %+v", loaded.Agents)
	}
	if err := loaded.Validate(); err != nil {
		t.Errorf("valid agents rejected: %v", err)
	}
	broken := loaded
	broken.Agents.DefaultModel = ""
	if err := broken.Validate(); err == nil {
		t.Error("an account without a model was accepted")
	}
}
