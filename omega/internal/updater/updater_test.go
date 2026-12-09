package updater

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
	"time"
)

func TestCompareVersions(t *testing.T) {
	tests := []struct {
		a, b string
		want int
	}{
		{"1.2.3", "1.2.3", 0},
		{"v1.3.0", "1.2.9", 1},
		{"1.2.9", "1.3.0", -1},
		{"2.0", "1.99.99", 1},
		{"1.0.0-alpha", "1.0.0", -1},
		{"1.0.0", "1.0.0-beta", 1},
		{"devel", "0.0.1", -1},
	}
	for _, test := range tests {
		got := CompareVersions(test.a, test.b)
		if (got > 0 && test.want <= 0) || (got < 0 && test.want >= 0) || (got == 0 && test.want != 0) {
			t.Errorf("CompareVersions(%q,%q) = %d, want sign %d", test.a, test.b, got, test.want)
		}
	}
}

func TestPlatformFromArchive(t *testing.T) {
	ts := map[string]string{
		"omega-auto-services_1.2.0_linux_amd64.tar.gz":  "linux-amd64",
		"omega-auto-services_1.2.0_darwin_arm64.tar.gz": "darwin-arm64",
		"omega-auto-services_1.2.0_windows_amd64.zip":   "windows-amd64",
	}
	for name, want := range ts {
		got, ok := PlatformFromArchive(name)
		if !ok || got != want {
			t.Errorf("%s -> %q,%v want %q", name, got, ok, want)
		}
	}
	if _, ok := PlatformFromArchive("random.txt"); ok {
		t.Error("non-archive parsed as platform")
	}
}

func makeArchive(t *testing.T, content string) []byte {
	t.Helper()
	var buf bytes.Buffer
	gz := gzip.NewWriter(&buf)
	tw := tar.NewWriter(gz)
	if err := tw.WriteHeader(&tar.Header{Name: "omega-auto-services", Mode: 0o755, Size: int64(len(content))}); err != nil {
		t.Fatal(err)
	}
	if _, err := tw.Write([]byte(content)); err != nil {
		t.Fatal(err)
	}
	_ = tw.Close()
	_ = gz.Close()
	return buf.Bytes()
}

func TestCheckAndApply(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("tar.gz artifact is produced for unix in this test")
	}
	platform := runtime.GOOS + "-" + runtime.GOARCH
	binaryContent := "#!/bin/sh\necho upgraded\n"
	archive := makeArchive(t, binaryContent)
	sum := sha256.Sum256(archive)

	mux := http.NewServeMux()
	server := httptest.NewServer(mux)
	defer server.Close()

	name := fmt.Sprintf("omega-auto-services_9.9.9_%s_%s.tar.gz", runtime.GOOS, runtime.GOARCH)
	manifest := Manifest{
		Version:   "9.9.9",
		Notes:     "test release",
		Platforms: map[string]Artifact{platform: {Name: name, SHA256: hex.EncodeToString(sum[:]), Size: int64(len(archive))}},
	}
	mux.HandleFunc("/latest.json", func(w http.ResponseWriter, r *http.Request) {
		_ = json.NewEncoder(w).Encode(manifest)
	})
	mux.HandleFunc("/"+name, func(w http.ResponseWriter, r *http.Request) {
		_, _ = w.Write(archive)
	})

	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()

	update, err := Check(ctx, server.Client(), server.URL+"/latest.json", "1.0.0", false)
	if err != nil {
		t.Fatalf("check: %v", err)
	}
	if !update.Available || update.Remote.Version != "9.9.9" {
		t.Fatalf("update = %+v", update)
	}

	target := filepath.Join(t.TempDir(), "omega-auto-services")
	if err := os.WriteFile(target, []byte("#!/bin/sh\necho old\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := Apply(ctx, server.Client(), server.URL+"/latest.json", update.Artifact, target, true, nil); err != nil {
		t.Fatalf("apply: %v", err)
	}
	got, err := os.ReadFile(target)
	if err != nil {
		t.Fatal(err)
	}
	if string(got) != binaryContent {
		t.Errorf("target content = %q", got)
	}
	previous, err := os.ReadFile(target + ".previous")
	if err != nil || !strings.Contains(string(previous), "old") {
		t.Errorf("previous snapshot missing or wrong: %q err=%v", previous, err)
	}
}

func TestApplyRejectsBadChecksum(t *testing.T) {
	platform := runtime.GOOS + "-" + runtime.GOARCH
	archive := makeArchive(t, "#!/bin/sh\necho x\n")
	name := fmt.Sprintf("omega-auto-services_9.9.9_%s_%s.tar.gz", runtime.GOOS, runtime.GOARCH)
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_, _ = w.Write(archive)
	}))
	defer server.Close()

	target := filepath.Join(t.TempDir(), "omega-auto-services")
	artifact := Artifact{Name: name, SHA256: strings.Repeat("0", 64), URL: server.URL + "/" + name}
	err := Apply(context.Background(), server.Client(), "", artifact, target, true, nil)
	if err == nil || !strings.Contains(err.Error(), "checksum") {
		t.Fatalf("expected checksum failure, got %v", err)
	}
	_ = platform
}

func TestFetchManifestFromGitHubAPI(t *testing.T) {
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/repos/acme/omega/releases/latest":
			_ = json.NewEncoder(w).Encode(map[string]any{
				"tag_name":   "v2.0.0",
				"prerelease": false,
				"assets": []map[string]any{
					{"name": "latest.json", "browser_download_url": serverURL(r) + "/asset/latest.json"},
				},
			})
		case "/asset/latest.json":
			_ = json.NewEncoder(w).Encode(Manifest{Version: "2.0.0", Platforms: map[string]Artifact{"linux-amd64": {Name: "a.tar.gz", SHA256: "abc"}}})
		default:
			http.NotFound(w, r)
		}
	}))
	defer server.Close()

	manifest, err := FetchManifest(context.Background(), server.Client(), server.URL+"/repos/acme/omega/releases/latest", false)
	if err != nil {
		t.Fatalf("fetch: %v", err)
	}
	if manifest.Version != "2.0.0" {
		t.Errorf("version = %q", manifest.Version)
	}
}

func serverURL(r *http.Request) string {
	scheme := "http"
	return scheme + "://" + r.Host
}
