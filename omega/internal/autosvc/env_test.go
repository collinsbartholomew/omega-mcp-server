package autosvc

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"omega/internal/settings"
)

func familiesForTest() []settings.Family {
	return settings.Defaults("/home/test").Providers.Families
}

func TestDiscoverProvidersNumberingAndGaps(t *testing.T) {
	lookup := lookupFrom(map[string]string{
		"NVIDIA_AGENT_1":      "nvapi-one",
		"NVIDIA_AGENT_3":      "nvapi-three",
		"TOKENHARBOR_AGENT_1": "thk_live_one",
		"TOKENHARBOR_AGENT_4": "thk_live_four",
	})
	providers, warnings := discoverProviders(lookup, familiesForTest(), 99, "")
	// The disabled coarena family warns once; every enabled family is clean.
	for _, warning := range warnings {
		if !strings.Contains(warning, "Coarena") {
			t.Fatalf("unexpected warnings: %v", warnings)
		}
	}
	var ids []string
	for _, p := range providers {
		ids = append(ids, p.ID)
	}
	want := []string{"nvidia1", "nvidia3", "tokenharbor", "tokenharbor4"}
	if strings.Join(ids, ",") != strings.Join(want, ",") {
		t.Fatalf("ids = %v, want %v (gaps must be preserved, tokenharbor account 1 keeps the bare id)", ids, want)
	}
	if providers[2].Name != "Token Harbor 1" || providers[3].Name != "Token Harbor 4" {
		t.Errorf("names = %q %q", providers[2].Name, providers[3].Name)
	}
}

func TestDiscoverProvidersSkipsBrokenAccounts(t *testing.T) {
	lookup := lookupFrom(map[string]string{
		"NVIDIA_AGENT_1":      "",
		"NVIDIA_AGENT_2":      "   ",
		"NVIDIA_AGENT_3":      "not-a-nim-key",
		"NVIDIA_AGENT_4":      "nvapi-good",
		"NVIDIA_AGENT_5":      "nvapi-good",
		"NVIDIA_AGENT_6":      "'nvapi-quoted'",
		"TOKENHARBOR_AGENT_1": "thk_live-one",
	})
	providers, warnings := discoverProviders(lookup, familiesForTest(), 99, "")
	var ids []string
	for _, p := range providers {
		ids = append(ids, p.ID)
	}
	// Account 5 duplicates account 4, account 3 has the wrong prefix.
	if strings.Join(ids, ",") != "nvidia4,nvidia6,tokenharbor" {
		t.Fatalf("ids = %v", ids)
	}
	if providers[1].Key != "nvapi-quoted" {
		t.Errorf("quoted key was not normalized: %q", providers[1].Key)
	}
	joined := strings.Join(warnings, "\n")
	if !strings.Contains(joined, "NVIDIA_AGENT_2") || !strings.Contains(joined, "empty") {
		t.Errorf("missing empty-value warning: %v", warnings)
	}
	if !strings.Contains(joined, "NVIDIA_AGENT_3") || !strings.Contains(joined, "prefix") {
		t.Errorf("missing wrong-prefix warning: %v", warnings)
	}
	if !strings.Contains(joined, "duplicates") {
		t.Errorf("missing duplicate warning: %v", warnings)
	}
}

func TestDiscoverProvidersBoundsAndUnknownFamilies(t *testing.T) {
	lookup := lookupFrom(map[string]string{
		"NVIDIA_AGENT_0":   "nvapi-zero",
		"NVIDIA_AGENT_100": "nvapi-hundred",
		"NVIDIA_AGENT_X":   "nvapi-x",
		"COARENA_AGENT_1":  "coa-one", // no configured family: ignored
	})
	providers, warnings := discoverProviders(lookup, familiesForTest(), 99, "")
	if len(providers) != 0 {
		t.Fatalf("providers = %+v", providers)
	}
	// Only the disabled coarena family may warn here.
	for _, warning := range warnings {
		if !strings.Contains(warning, "Coarena") {
			t.Fatalf("unexpected warning: %v", warning)
		}
	}
}

func TestDiscoverProvidersGlobalBaseURLOverride(t *testing.T) {
	lookup := lookupFrom(map[string]string{
		"NVIDIA_AGENT_1":      "nvapi-one",
		"TOKENHARBOR_AGENT_1": "thk_live-one",
	})
	providers, _ := discoverProviders(lookup, familiesForTest(), 99, "http://127.0.0.1:9/v1")
	if providers[0].BaseURL != "http://127.0.0.1:9/v1" {
		t.Errorf("nvidia base URL = %q (must honour the tunnel override)", providers[0].BaseURL)
	}
	if providers[1].BaseURL != "https://tokenharbor.ai/v1" {
		t.Errorf("tokenharbor base URL = %q (must stay its own endpoint)", providers[1].BaseURL)
	}
}

func TestNormalizeAgentKey(t *testing.T) {
	tests := []struct {
		name, raw, prefix, wantKey, wantProblem string
	}{
		{name: "plain", raw: "nvapi-abc", prefix: "nvapi-", wantKey: "nvapi-abc"},
		{name: "whitespace", raw: "  nvapi-abc \r\n", prefix: "nvapi-", wantKey: "nvapi-abc"},
		{name: "double quoted", raw: `"nvapi-abc"`, prefix: "nvapi-", wantKey: "nvapi-abc"},
		{name: "single quoted", raw: `'nvapi-abc'`, prefix: "nvapi-", wantKey: "nvapi-abc"},
		{name: "empty", raw: "", prefix: "nvapi-", wantKey: ""},
		{name: "whitespace only", raw: "  ", prefix: "nvapi-", wantKey: "", wantProblem: "empty"},
		{name: "empty quotes", raw: `""`, prefix: "nvapi-", wantKey: "", wantProblem: "empty"},
		{name: "inner space", raw: `nvapi-a b`, prefix: "nvapi-", wantKey: "", wantProblem: "whitespace"},
		{name: "wrong prefix", raw: "sk-abc", prefix: "nvapi-", wantKey: "", wantProblem: "prefix"},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			key, problem := normalizeAgentKey(test.raw, test.prefix)
			if key != test.wantKey {
				t.Errorf("key = %q, want %q", key, test.wantKey)
			}
			if test.wantProblem == "" && problem != "" {
				t.Errorf("unexpected problem %q", problem)
			}
			if test.wantProblem != "" && !strings.Contains(problem, test.wantProblem) {
				t.Errorf("problem = %q, want it to mention %q", problem, test.wantProblem)
			}
		})
	}
}

func TestParseEnvAssignments(t *testing.T) {
	source := []byte(`# comment
export NVIDIA_AGENT_1=nvapi-one
export NVIDIA_AGENT_2="nvapi-two"
export NVIDIA_AGENT_3='nvapi-three'
NVIDIA_AGENT_4=nvapi-four
export NVIDIA_AGENT_5=$(cat /secret)
export NVIDIA_AGENT_6=` + "`cat /secret`" + `
export NVIDIA_AGENT_7="unterminated
export NVIDIA_AGENT_8=
export 9BAD=nope
some_command --flag
declare -x NVIDIA_AGENT_9=nvapi-nine
`)
	values := parseEnvAssignments(source)
	want := map[string]string{
		"NVIDIA_AGENT_1": "nvapi-one",
		"NVIDIA_AGENT_2": "nvapi-two",
		"NVIDIA_AGENT_3": "nvapi-three",
		"NVIDIA_AGENT_4": "nvapi-four",
		"NVIDIA_AGENT_9": "nvapi-nine",
	}
	for name, value := range want {
		if values[name] != value {
			t.Errorf("%s = %q, want %q", name, values[name], value)
		}
	}
	for _, name := range []string{"NVIDIA_AGENT_5", "NVIDIA_AGENT_6", "NVIDIA_AGENT_7", "NVIDIA_AGENT_8", "9BAD"} {
		if _, ok := values[name]; ok {
			t.Errorf("%s must not be parsed", name)
		}
	}
}

func TestDefaultLookupPrecedence(t *testing.T) {
	home := t.TempDir()
	t.Setenv("HOME", home)
	// The ambient environment may already export credential variables;
	// unset them so the precedence under test is deterministic.
	t.Setenv("NVIDIA_AGENT_1", "")
	t.Setenv("NVIDIA_AGENT_2", "")
	if err := os.WriteFile(filepath.Join(home, ".zshrc"), []byte("export NVIDIA_AGENT_1=nvapi-from-zshrc\nexport NVIDIA_AGENT_2=nvapi-zshrc-two\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	keysFile := filepath.Join(home, "keys.env")
	if err := os.WriteFile(keysFile, []byte("NVIDIA_AGENT_2=nvapi-from-file\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	t.Setenv("OMEGA_KEYS_FILE", keysFile)
	t.Setenv("NVIDIA_AGENT_3", "nvapi-from-process")

	lookup := defaultLookup()
	if got := lookup("NVIDIA_AGENT_1"); got != "nvapi-from-zshrc" {
		t.Errorf("zshrc fallback = %q", got)
	}
	if got := lookup("NVIDIA_AGENT_2"); got != "nvapi-from-file" {
		t.Errorf("keys file should beat the shell rc, got %q", got)
	}
	if got := lookup("NVIDIA_AGENT_3"); got != "nvapi-from-process" {
		t.Errorf("process env should win, got %q", got)
	}
	if got := lookup("NVIDIA_AGENT_9"); got != "" {
		t.Errorf("unknown var = %q", got)
	}
}

func TestAccountNumberFromKeyFile(t *testing.T) {
	tests := []struct {
		base, pattern string
		want          int
		wantOK        bool
	}{
		{"nim.env", "nim*.env", 1, true},
		{"nim2.env", "nim*.env", 2, true},
		{"nim12.env", "nim*.env", 12, true},
		{"tokenharbor.env", "tokenharbor*.env", 1, true},
		{"tokenharbor5.env", "tokenharbor*.env", 5, true},
		{"tokenharborX.env", "tokenharbor*.env", 0, false},
		{"nim0.env", "nim*.env", 0, false},
		{"nim100.env", "nim*.env", 0, false},
	}
	for _, test := range tests {
		got, ok := accountNumberFromKeyFile(test.base, test.pattern)
		if got != test.want || ok != test.wantOK {
			t.Errorf("%s -> %d,%v want %d,%v", test.base, got, ok, test.want, test.wantOK)
		}
	}
}
