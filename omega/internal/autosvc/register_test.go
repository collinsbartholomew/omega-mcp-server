package autosvc

import (
	"os"
	"path/filepath"
	"strconv"
	"testing"

	"omega/internal/settings"
)

func TestParseRegisterEntry(t *testing.T) {
	for _, tc := range []struct {
		arg      string
		provider string
		key      string
		wantErr  bool
	}{
		{arg: `provider("nvidia") key("nvapi-abc")`, provider: "nvidia", key: "nvapi-abc"},
		{arg: `provider('hms') key('hms-xyz')`, provider: "hms", key: "hms-xyz"},
		{arg: `provider( "coarena" ) key( "coa_1" )`, provider: "coarena", key: "coa_1"},
		{arg: `key("nvapi-abc") provider("nvidia")`, provider: "nvidia", key: "nvapi-abc"},
		{arg: `provider("nvidia")`, wantErr: true},
		{arg: `key("nvapi-abc")`, wantErr: true},
		{arg: `provider("nvidia") key("nvapi-abc"`, wantErr: true},
	} {
		entry, err := parseRegisterEntry(tc.arg)
		if tc.wantErr {
			if err == nil {
				t.Errorf("%q: expected an error, got %+v", tc.arg, entry)
			}
			continue
		}
		if err != nil {
			t.Errorf("%q: %v", tc.arg, err)
			continue
		}
		if entry.Provider != tc.provider || entry.Key != tc.key {
			t.Errorf("%q: got %+v, want %s/%s", tc.arg, entry, tc.provider, tc.key)
		}
	}
}

func TestNextAccountVarFillsSlotsInOrder(t *testing.T) {
	// The environment on a real machine holds the operator's keys, so the
	// slots are scrubbed first: this test is about slot arithmetic, not about
	// whatever the developer's shell happens to export.
	for n := 1; n <= 6; n++ {
		t.Setenv("HMS_AGENT_"+strconv.Itoa(n), "")
	}
	family := settings.Family{DisplayName: "100milionseek", Prefix: "HMS"}
	existing := map[string]string{"HMS_AGENT_1": "hms-a"}
	if varName, _ := nextAccountVar("", existing, family); varName != "HMS_AGENT_2" {
		t.Errorf("second register = %s, want HMS_AGENT_2", varName)
	}
	if varName, _ := nextAccountVar("", map[string]string{}, family); varName != "HMS_AGENT_1" {
		t.Errorf("first register = %s, want HMS_AGENT_1", varName)
	}
	t.Setenv("HMS_AGENT_3", "hms-env")
	existing["HMS_AGENT_2"] = "hms-b"
	if varName, _ := nextAccountVar("", existing, family); varName != "HMS_AGENT_4" {
		t.Errorf("register past an environment slot = %s, want HMS_AGENT_4", varName)
	}
}

func TestRegisterWritesKeysAndSkipsDuplicates(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "keys.env")
	if err := writeRegisteredKeys(path, map[string]string{"NVIDIA_AGENT_1": "nvapi-a"}, discardLogger()); err != nil {
		t.Fatal(err)
	}
	info, err := os.Stat(path)
	if err != nil {
		t.Fatal(err)
	}
	assertPerm(t, info, 0o600)
	keys, err := readRegisteredKeys(path)
	if err != nil || keys["NVIDIA_AGENT_1"] != "nvapi-a" {
		t.Fatalf("read back = %v (%v)", keys, err)
	}
	if err := writeRegisteredKeys(path, map[string]string{"NVIDIA_AGENT_1": "nvapi-a", "HMS_AGENT_1": "hms-a"}, discardLogger()); err != nil {
		t.Fatal(err)
	}
	keys, _ = readRegisteredKeys(path)
	if len(keys) != 2 || keys["HMS_AGENT_1"] != "hms-a" {
		t.Errorf("second write lost a key: %v", keys)
	}
	// A read of a file with comments and quoting round-trips.
	body := "# comment\n\nNVIDIA_AGENT_2='nvapi-b' # trailing\nexport HMS_AGENT_2=\"hms-b\"\n"
	if err := os.WriteFile(path, []byte(body), 0o600); err != nil {
		t.Fatal(err)
	}
	keys, _ = readRegisteredKeys(path)
	if keys["NVIDIA_AGENT_2"] != "nvapi-b" || keys["HMS_AGENT_2"] != "hms-b" {
		t.Errorf("parsing = %v", keys)
	}
}

func TestRegisterKeyProblem(t *testing.T) {
	family := settings.Family{KeyPrefix: "nvapi-"}
	if problem := registerKeyProblem("nvapi-abc", family); problem != "" {
		t.Errorf("a matching key reported %q", problem)
	}
	if problem := registerKeyProblem("hms-abc", family); problem == "" {
		t.Error("a mismatched key was accepted silently")
	}
	if problem := registerKeyProblem("  ", family); problem == "" {
		t.Error("an empty key was accepted")
	}
}
