//go:build windows

package fsx

import (
	"os"
	"path/filepath"
	"testing"
)

// TestReplaceReadOnlyDestination covers the Windows specific failure mode:
// a read-only destination makes MoveFileEx fail with ERROR_ACCESS_DENIED
// until the read-only attribute is cleared.
func TestReplaceReadOnlyDestination(t *testing.T) {
	dir := t.TempDir()
	dst := filepath.Join(dir, "locked.json")
	src := filepath.Join(dir, "locked.json.new")

	if err := os.WriteFile(dst, []byte("old"), 0o600); err != nil {
		t.Fatal(err)
	}
	// Make the destination read-only.
	if err := os.Chmod(dst, 0o400); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(src, []byte("new"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := Replace(src, dst); err != nil {
		t.Fatalf("replace over read-only destination: %v", err)
	}
	data, err := os.ReadFile(dst)
	if err != nil {
		t.Fatal(err)
	}
	if string(data) != "new" {
		t.Errorf("content = %q, want %q", data, "new")
	}
}
