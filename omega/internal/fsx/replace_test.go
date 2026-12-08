package fsx

import (
	"os"
	"path/filepath"
	"runtime"
	"testing"
)

// TestReplaceOverExistingFile proves the replacement swaps the content and
// leaves the destination in place (no ".omega-replaced" leftovers).
func TestReplaceOverExistingFile(t *testing.T) {
	dir := t.TempDir()
	dst := filepath.Join(dir, "settings.json")
	src := filepath.Join(dir, "settings.json.new")

	if err := os.WriteFile(dst, []byte("old"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(src, []byte("new"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := Replace(src, dst); err != nil {
		t.Fatalf("replace: %v", err)
	}
	data, err := os.ReadFile(dst)
	if err != nil {
		t.Fatal(err)
	}
	if string(data) != "new" {
		t.Errorf("content = %q, want %q", data, "new")
	}
	if _, err := os.Stat(src); !os.IsNotExist(err) {
		t.Errorf("source still present after replace: %v", err)
	}
	if _, err := os.Stat(dst + ".omega-replaced"); !os.IsNotExist(err) {
		t.Errorf("backup file left behind: %v", err)
	}
}

// TestReplaceKeepsMode proves the replacement does not change the mode of the
// file it installs.
func TestReplaceKeepsMode(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("file modes are synthesized from the read-only attribute on windows")
	}
	dir := t.TempDir()
	dst := filepath.Join(dir, "secret.json")
	src := filepath.Join(dir, "secret.json.new")
	if err := os.WriteFile(dst, []byte("old"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(src, []byte("new"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := Replace(src, dst); err != nil {
		t.Fatalf("replace: %v", err)
	}
	info, err := os.Stat(dst)
	if err != nil {
		t.Fatal(err)
	}
	if info.Mode().Perm() != 0o600 {
		t.Errorf("mode = %04o, want 0600", info.Mode().Perm())
	}
}

// TestReplaceMissingDestination proves a replacement also works when the
// destination does not exist yet.
func TestReplaceMissingDestination(t *testing.T) {
	dir := t.TempDir()
	dst := filepath.Join(dir, "fresh.json")
	src := filepath.Join(dir, "fresh.json.new")
	if err := os.WriteFile(src, []byte("hello"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := Replace(src, dst); err != nil {
		t.Fatalf("replace: %v", err)
	}
	data, err := os.ReadFile(dst)
	if err != nil {
		t.Fatal(err)
	}
	if string(data) != "hello" {
		t.Errorf("content = %q", data)
	}
}
