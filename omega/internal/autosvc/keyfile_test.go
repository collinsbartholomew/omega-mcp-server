package autosvc

import (
	"os"
	"path/filepath"
	"testing"
)

func TestReadKeyFile(t *testing.T) {
	tests := []struct {
		name    string
		content string
		want    string
		wantErr bool
	}{
		{name: "plain", content: "NVIDIA_NIM_API_KEY=nvapi-one\n", want: "nvapi-one"},
		{name: "export double quotes", content: "export NVIDIA_NIM_API_KEY=\"nvapi-two\"\n", want: "nvapi-two"},
		{name: "export single quotes", content: "export NVIDIA_NIM_API_KEY='nvapi-three'\n", want: "nvapi-three"},
		{name: "crlf and spaces", content: "  NVIDIA_NIM_API_KEY = nvapi-four  \r\n", want: "nvapi-four"},
		{name: "comments and other vars", content: "# comment\nOTHER=x\nNVIDIA_NIM_API_KEY=nvapi-five\n", want: "nvapi-five"},
		{name: "last wins", content: "NVIDIA_NIM_API_KEY=nvapi-first\nNVIDIA_NIM_API_KEY=nvapi-last\n", want: "nvapi-last"},
		{name: "inline comment", content: "NVIDIA_NIM_API_KEY=nvapi-six # rotate soon\n", want: "nvapi-six"},
		{name: "tab inline comment", content: "NVIDIA_NIM_API_KEY=nvapi-seven\t# rotate soon\n", want: "nvapi-seven"},
		{name: "quoted spaces", content: "NVIDIA_NIM_API_KEY='nvapi with spaces'\n", want: "nvapi with spaces"},
		{name: "no trailing newline", content: "NVIDIA_NIM_API_KEY=nvapi-eight", want: "nvapi-eight"},
		{name: "double export spacing", content: "export   NVIDIA_NIM_API_KEY=nvapi-nine\n", want: "nvapi-nine"},
		{name: "empty value", content: "NVIDIA_NIM_API_KEY=\n", wantErr: true},
		{name: "missing", content: "OTHER=value\n", wantErr: true},
		{name: "wrong var", content: "NVIDIA_NIM_API_KEY_2=nvapi-other\n", wantErr: true},
		{name: "not exported correctly", content: "exportNVIDIA_NIM_API_KEY=nvapi-ten\n", wantErr: true},
		{name: "only empty quotes", content: "NVIDIA_NIM_API_KEY=''\n", wantErr: true},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			path := filepath.Join(t.TempDir(), "nim.env")
			if err := os.WriteFile(path, []byte(test.content), 0o600); err != nil {
				t.Fatalf("write key file: %v", err)
			}
			got, err := readKeyFile(path, "NVIDIA_NIM_API_KEY")
			if test.wantErr {
				if err == nil {
					t.Fatalf("expected error, got %q", got)
				}
				return
			}
			if err != nil {
				t.Fatalf("read key: %v", err)
			}
			if got != test.want {
				t.Errorf("key = %q, want %q", got, test.want)
			}
		})
	}
}

func TestLoadProviderKeyUsesHardcodedKey(t *testing.T) {
	cfg := testConfig(t)
	provider := nvidia1Provider(cfg, "http://127.0.0.1:1/v1")

	key, err := loadProviderKey(provider, discardLogger())
	if err != nil {
		t.Fatalf("load key: %v", err)
	}
	if key != "test-key" {
		t.Errorf("key = %q, want test-key", key)
	}
}

func TestLoadProviderKeyEmptyKeyErrors(t *testing.T) {
	provider := Provider{ID: "test", Key: ""}
	if _, err := loadProviderKey(provider, discardLogger()); err == nil {
		t.Fatal("expected error for empty key")
	}
}
