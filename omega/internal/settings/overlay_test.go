package settings

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
	"time"
)

// deleteDotted removes a dotted key from a nested map, modelling what
// `config unset <key>` does to the overlay document before it is merged.
// Missing keys are a no-op: unsetting something that was never set must not
// be an error.
func deleteDotted(doc map[string]any, dotted string) {
	parts := strings.Split(dotted, ".")
	current := doc
	for i, part := range parts {
		if i == len(parts)-1 {
			delete(current, part)
			return
		}
		next, ok := current[part].(map[string]any)
		if !ok {
			return
		}
		current = next
	}
}

func deepCopyMap(src map[string]any) map[string]any {
	out := make(map[string]any, len(src))
	for key, value := range src {
		if nested, ok := value.(map[string]any); ok {
			value = deepCopyMap(nested)
		}
		out[key] = value
	}
	return out
}

func TestOverlay(t *testing.T) {
	base := Defaults(t.TempDir())
	defaultInterval := time.Duration(base.AutoServices.Interval)

	cases := []struct {
		name string
		doc  map[string]any
		// unset removes this dotted key from doc before merging, modelling
		// `config unset <key>`.
		unset string
		want  func(t *testing.T, s Settings)
	}{
		{
			name: "set a known path",
			doc: map[string]any{
				"autoservices": map[string]any{"interval": "5m"},
			},
			want: func(t *testing.T, s Settings) {
				t.Helper()
				if got := time.Duration(s.AutoServices.Interval); got != 5*time.Minute {
					t.Errorf("interval = %v, want 5m", got)
				}
			},
		},
		{
			name: "set a list element path",
			doc: map[string]any{
				"media_fix": map[string]any{"db_roots": []any{"/sessions/one", "/sessions/two"}},
			},
			want: func(t *testing.T, s Settings) {
				t.Helper()
				if want := []string{"/sessions/one", "/sessions/two"}; !reflect.DeepEqual(s.MediaFix.DBRoots, want) {
					t.Errorf("db_roots = %v, want %v", s.MediaFix.DBRoots, want)
				}
			},
		},
		{
			name: "set a free-form providers.accounts key",
			doc: map[string]any{
				"providers": map[string]any{
					"accounts": map[string]any{"NVIDIA_AGENT_1": "nvapi-1=sk-live"},
				},
			},
			want: func(t *testing.T, s Settings) {
				t.Helper()
				if got := s.Providers.Accounts["NVIDIA_AGENT_1"]; got != "nvapi-1=sk-live" {
					t.Errorf("accounts[NVIDIA_AGENT_1] = %q, want %q", got, "nvapi-1=sk-live")
				}
			},
		},
		{
			name: "unset an existing key",
			doc: map[string]any{
				"autoservices": map[string]any{"interval": "5m"},
			},
			unset: "autoservices.interval",
			want: func(t *testing.T, s Settings) {
				t.Helper()
				if got := time.Duration(s.AutoServices.Interval); got != defaultInterval {
					t.Errorf("interval = %v, want default %v", got, defaultInterval)
				}
			},
		},
		{
			name: "unset a missing key is a no-op",
			doc: map[string]any{
				"autoservices": map[string]any{"interval": "5m"},
			},
			unset: "media_fix.threshold",
			want: func(t *testing.T, s Settings) {
				t.Helper()
				if got := time.Duration(s.AutoServices.Interval); got != 5*time.Minute {
					t.Errorf("interval = %v, want 5m", got)
				}
				if got := s.MediaFix.Threshold; got != 2 {
					t.Errorf("threshold = %d, want 2", got)
				}
			},
		},
		{
			name: "restoreFamilyIdentity keeps overlaid identity fields",
			doc: map[string]any{
				"providers": map[string]any{
					"families": []any{
						map[string]any{"prefix": "NVIDIA", "primary": "nvidia/custom-model", "display_name": "Overlaid"},
					},
				},
			},
			want: func(t *testing.T, s Settings) {
				t.Helper()
				var nvidia *Family
				for i := range s.Providers.Families {
					if s.Providers.Families[i].Prefix == "NVIDIA" {
						nvidia = &s.Providers.Families[i]
					}
				}
				if nvidia == nil {
					t.Fatal("NVIDIA family missing after merge")
				}
				if nvidia.Primary != "nvidia/custom-model" {
					t.Errorf("primary = %q, want the overlaid value", nvidia.Primary)
				}
				if nvidia.DisplayName != "Overlaid" {
					t.Errorf("display_name = %q, want the overlaid value", nvidia.DisplayName)
				}
				if nvidia.BaseURL != base.Providers.Families[0].BaseURL {
					t.Errorf("base_url = %q, want the anchored default %q", nvidia.BaseURL, base.Providers.Families[0].BaseURL)
				}
				if nvidia.KeyPrefix != base.Providers.Families[0].KeyPrefix {
					t.Errorf("key_prefix = %q, want the anchored default %q", nvidia.KeyPrefix, base.Providers.Families[0].KeyPrefix)
				}
				if !nvidia.Enabled {
					t.Error("enabled should remain anchored true")
				}
			},
		},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			doc := deepCopyMap(tc.doc)
			if tc.unset != "" {
				deleteDotted(doc, tc.unset)
			}
			merged, err := base.MergeOverlay(doc)
			if err != nil {
				t.Fatalf("MergeOverlay: %v", err)
			}
			tc.want(t, merged)
		})
	}
}

func TestOverlayReadMissingAndMalformed(t *testing.T) {
	dir := t.TempDir()

	missing := filepath.Join(dir, "does-not-exist.json")
	doc, err := ReadOverlay(missing)
	if err != nil {
		t.Fatalf("a missing settings file should not error: %v", err)
	}
	if len(doc) != 0 {
		t.Errorf("a missing settings file should yield an empty document, got %v", doc)
	}

	malformed := filepath.Join(dir, "malformed.json")
	if err := os.WriteFile(malformed, []byte("{not valid json"), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := ReadOverlay(malformed); err == nil {
		t.Fatal("a malformed settings file should error")
	}

	empty := filepath.Join(dir, "empty.json")
	if err := os.WriteFile(empty, []byte("   \n"), 0o600); err != nil {
		t.Fatal(err)
	}
	doc, err = ReadOverlay(empty)
	if err != nil {
		t.Fatalf("ReadOverlay: %v", err)
	}
	if len(doc) != 0 {
		t.Errorf("an empty settings file should yield an empty document, got %v", doc)
	}
}

func TestOverlayWriteThenReadRoundTrip(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "settings.json")
	doc := map[string]any{
		"autoservices": map[string]any{"interval": "5m", "concurrency": 4},
		"media_fix":    map[string]any{"threshold": 3},
		"providers":    map[string]any{"accounts": map[string]any{"NVIDIA_AGENT_1": "nvapi-1=sk-live"}},
	}
	if err := WriteOverlay(path, doc); err != nil {
		t.Fatalf("WriteOverlay: %v", err)
	}
	info, err := os.Stat(path)
	if err != nil {
		t.Fatal(err)
	}
	if info.Mode().Perm()&0o077 != 0 {
		t.Errorf("overlay file is readable by group/others: %04o", info.Mode().Perm())
	}
	got, err := ReadOverlay(path)
	if err != nil {
		t.Fatalf("ReadOverlay: %v", err)
	}
	want, err := json.Marshal(doc)
	if err != nil {
		t.Fatal(err)
	}
	have, err := json.Marshal(got)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(want, have) {
		t.Errorf("round trip changed the document:\nhave=%s\nwant=%s", have, want)
	}
}
