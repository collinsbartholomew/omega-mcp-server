package updater

import (
	"context"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
)

// A release larger than the cap is refused while it downloads rather than
// after the fact, and the bounded copy leaves no temp file behind.
func TestApplyRefusesAnOversizedArtifact(t *testing.T) {
	oversized := make([]byte, maxArtifactBytes+1)
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Length", strconv.Itoa(len(oversized)))
		_, _ = w.Write(oversized)
	}))
	defer server.Close()
	dir := t.TempDir()
	target := filepath.Join(dir, "omega-auto-services")
	if err := os.WriteFile(target, []byte("old"), 0o755); err != nil {
		t.Fatal(err)
	}
	artifact := Artifact{Name: "omega_v1.4.0_linux_amd64.tar.gz", Size: int64(len(oversized))}
	err := Apply(context.Background(), server.Client(), server.URL+"/latest.json", artifact, target, false, nil)
	if err == nil {
		t.Fatal("an oversized artifact was applied")
	}
	if !strings.Contains(err.Error(), "larger than") {
		t.Errorf("error does not name the cap: %v", err)
	}
	entries, _ := os.ReadDir(dir)
	for _, entry := range entries {
		if strings.HasPrefix(entry.Name(), ".omega-update") {
			t.Errorf("a temp file survived the refusal: %s", entry.Name())
		}
	}
	if body, _ := os.ReadFile(target); string(body) != "old" {
		t.Errorf("the previous binary was replaced: %q", body)
	}
}
