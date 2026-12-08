package settings

import (
	"encoding/json"
	"strings"
	"testing"
)

// TestRedactedMasksEverySecret proves every credential of the settings tree
// is masked by Redacted and that the original is untouched.
func TestRedactedMasksEverySecret(t *testing.T) {
	s := DefaultSettings()
	s.Feed.AuthToken = "feed-token"
	s.Bridge.AuthToken = "bridge-token"
	s.Database.Password = "db-password"
	s.Storage.AccessKey = "access-key"
	s.Storage.SecretKey = "secret-key"
	s.NVIDIA.APIKey = "nvidia-key"
	s.Providers.Accounts = map[string]string{
		"NVIDIA_AGENT_1":     "nvapi-1",
		"TOKENHARBOR_AGENT1": "thk_1",
	}

	redacted := s.Redacted()
	secrets := map[string]string{
		"feed":       redacted.Feed.AuthToken,
		"bridge":     redacted.Bridge.AuthToken,
		"database":   redacted.Database.Password,
		"access key": redacted.Storage.AccessKey,
		"secret key": redacted.Storage.SecretKey,
		"nvidia":     redacted.NVIDIA.APIKey,
	}
	for name, value := range secrets {
		if value != RedactedValue {
			t.Errorf("%s secret = %q, want %q", name, value, RedactedValue)
		}
	}
	for name, value := range redacted.Providers.Accounts {
		if value != RedactedValue {
			t.Errorf("account %s = %q, want %q", name, value, RedactedValue)
		}
	}
	if !redacted.HasSecret() {
		t.Error("HasSecret reported no secret for a redacted copy")
	}

	// The original keeps its values: redaction never mutates the receiver.
	if s.Feed.AuthToken != "feed-token" || s.Providers.Accounts["NVIDIA_AGENT_1"] != "nvapi-1" {
		t.Error("Redacted modified the original settings")
	}
}

// TestRedactedOutputHidesNoRawSecret proves the redacted document carries no
// raw credential.
func TestRedactedOutputHidesNoRawSecret(t *testing.T) {
	s := DefaultSettings()
	s.Feed.AuthToken = "feed-token"
	s.Bridge.AuthToken = "bridge-token"
	s.Database.Password = "db-password"
	s.Storage.AccessKey = "access-key"
	s.Storage.SecretKey = "secret-key"
	s.NVIDIA.APIKey = "nvidia-key"
	s.Providers.Accounts = map[string]string{"NVIDIA_AGENT_1": "nvapi-1"}

	out, err := json.MarshalIndent(s.Redacted(), "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	for _, secret := range []string{
		"feed-token", "bridge-token", "db-password",
		"access-key", "secret-key", "nvidia-key", "nvapi-1",
	} {
		if strings.Contains(string(out), secret) {
			t.Errorf("redacted document leaked %q", secret)
		}
	}
	if !strings.Contains(string(out), RedactedValue) {
		t.Error("redacted document has no placeholder")
	}
}
