package updater

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// TestFetchManifestRejectsInsecureURL proves the updater refuses a manifest
// that is fetched over plain http from a remote host: the manifest decides
// which binary is downloaded and run.
func TestFetchManifestRejectsInsecureURL(t *testing.T) {
	for _, raw := range []string{
		"http://example.com/latest.json",
		"ftp://example.com/latest.json",
		"file:///etc/passwd",
		"",
	} {
		if _, err := FetchManifest(context.Background(), http.DefaultClient, raw, false); err == nil {
			t.Errorf("FetchManifest(%q) was accepted", raw)
		}
	}
}

// TestFetchManifestAllowsLoopback proves a local test server still works.
func TestFetchManifestAllowsLoopback(t *testing.T) {
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_ = json.NewEncoder(w).Encode(Manifest{
			Version:   "1.2.3",
			Platforms: map[string]Artifact{"linux-amd64": {Name: "a.tar.gz", SHA256: "abc"}},
		})
	}))
	defer server.Close()

	if _, err := FetchManifest(context.Background(), server.Client(), server.URL+"/latest.json", false); err != nil {
		t.Fatalf("loopback manifest rejected: %v", err)
	}
}

// TestFetchManifestAddsAbsoluteArtifactURLs proves every artifact of a
// release manifest carries an absolute URL, so the updater downloads exactly
// what the manifest names.
func TestFetchManifestAddsAbsoluteArtifactURLs(t *testing.T) {
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_ = json.NewEncoder(w).Encode(Manifest{
			Version: "1.2.3",
			Platforms: map[string]Artifact{
				"linux-amd64":   {Name: "omega-auto-services_1.2.3_linux_amd64.tar.gz", SHA256: "abc"},
				"windows-amd64": {Name: "omega-auto-services_1.2.3_windows_amd64.zip", SHA256: "def", URL: "https://example.com/custom.zip"},
			},
		})
	}))
	defer server.Close()

	manifest, err := FetchManifest(context.Background(), server.Client(), server.URL+"/latest.json", false)
	if err != nil {
		t.Fatalf("fetch: %v", err)
	}
	linux := manifest.Platforms["linux-amd64"]
	if !strings.HasPrefix(linux.URL, server.URL+"/") {
		t.Errorf("artifact URL = %q, want an absolute URL below %q", linux.URL, server.URL+"/")
	}
	if !strings.HasSuffix(linux.URL, linux.Name) {
		t.Errorf("artifact URL = %q, want it to end with %q", linux.URL, linux.Name)
	}
	windows := manifest.Platforms["windows-amd64"]
	if windows.URL != "https://example.com/custom.zip" {
		t.Errorf("an explicit artifact URL was overwritten: %q", windows.URL)
	}
}

// TestApplyRejectsInsecureArtifactURL proves the download itself is refused
// for a remote plain-http host.
func TestApplyRejectsInsecureArtifactURL(t *testing.T) {
	target := filepath.Join(t.TempDir(), "omega-auto-services")
	err := Apply(context.Background(), http.DefaultClient, "", Artifact{
		Name: "omega-auto-services_1.2.3_linux_amd64.tar.gz",
		URL:  "http://example.com/omega-auto-services_1.2.3_linux_amd64.tar.gz",
	}, target, false, nil)
	if err == nil || !strings.Contains(err.Error(), "https") {
		t.Fatalf("expected an insecure URL failure, got %v", err)
	}
}

// TestRestorePreviousPutsTheOldImageBack proves the safety net of a failed
// replacement: the snapshot of the previous binary is restored.
func TestRestorePreviousPutsTheOldImageBack(t *testing.T) {
	dir := t.TempDir()
	target := filepath.Join(dir, "omega-auto-services")
	if err := os.WriteFile(target, []byte("new image"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(target+".previous", []byte("old image"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := restorePrevious(target); err != nil {
		t.Fatalf("restore: %v", err)
	}
	data, err := os.ReadFile(target)
	if err != nil {
		t.Fatal(err)
	}
	if string(data) != "old image" {
		t.Errorf("restored content = %q, want %q", data, "old image")
	}
}

// TestSnapshotKeepsTheMode proves the snapshot does not change the mode of the
// binary it copies.
func TestSnapshotKeepsTheMode(t *testing.T) {
	if os.PathSeparator == '\\' {
		t.Skip("file modes are synthesized from the read-only attribute on windows")
	}
	dir := t.TempDir()
	target := filepath.Join(dir, "omega-auto-services")
	if err := os.WriteFile(target, []byte("image"), 0o750); err != nil {
		t.Fatal(err)
	}
	if err := snapshot(target); err != nil {
		t.Fatalf("snapshot: %v", err)
	}
	info, err := os.Stat(target + ".previous")
	if err != nil {
		t.Fatal(err)
	}
	if info.Mode().Perm() != 0o750 {
		t.Errorf("snapshot mode = %04o, want 0750", info.Mode().Perm())
	}
}
