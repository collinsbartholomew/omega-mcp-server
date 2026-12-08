package autosvc

import (
	"encoding/json"
	"testing"

	"omega/internal/settings"
)

// Free detection must understand both pricing spellings: a paid entry read as
// free lets a billed route into an allowlist (and the reverse hides a free
// model).
func TestCatalogFreeDetection(t *testing.T) {
	thFamily := settings.Defaults("/tmp").Providers.Families
	_ = thFamily
	cases := []struct {
		name string
		raw  string
		free bool
	}{
		{"tokenharbor zero usd", `{"id":"a:free","pricing":{"input_usd_per_1m":0,"output_usd_per_1m":0}}`, true},
		{"tokenharbor paid usd", `{"id":"a","pricing":{"input_usd_per_1m":0.5,"output_usd_per_1m":1}}`, false},
		{"coarena zero prompt", `{"id":"b","pricing":{"prompt":0,"completion":0}}`, true},
		{"coarena paid prompt (numbers)", `{"id":"b","pricing":{"prompt":0.00000018,"completion":0.00000072}}`, false},
		{"coarena paid prompt (strings)", `{"id":"b","pricing":{"prompt":"0.00000018","completion":"0.00000072"}}`, false},
		{"coarena zero prompt (strings)", `{"id":"b","pricing":{"prompt":"0","completion":"0"}}`, true},
		{"coarena paid cache only", `{"id":"c","pricing":{"prompt":0,"completion":0,"input_cache_write":0.00000075}}`, false},
		{"no pricing block", `{"id":"d"}`, false},
		{"free id suffix", `{"id":"e:free"}`, true},
		{"free hyphen suffix", `{"id":"f-free"}`, true},
	}
	for _, tc := range cases {
		var entry catalogEntry
		if err := json.Unmarshal([]byte(tc.raw), &entry); err != nil {
			t.Fatalf("%s: %v", tc.name, err)
		}
		if got := entry.isFree(); got != tc.free {
			t.Errorf("%s: isFree = %v, want %v", tc.name, got, tc.free)
		}
	}
}
