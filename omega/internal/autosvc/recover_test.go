package autosvc

import (
	"os"
	"path/filepath"
	"testing"

	"omega/internal/settings"
)

func TestRecoverRevertsFromBackupAndKeepsTheRest(t *testing.T) {
	dir := t.TempDir()
	crushPath := filepath.Join(dir, "crushrc")
	zedPath := filepath.Join(dir, "settings.json")
	gooseDir := filepath.Join(dir, "goose")
	if err := os.MkdirAll(gooseDir, 0o700); err != nil {
		t.Fatal(err)
	}
	// The operator's own files, then the tool's rewrite, each with the backup
	// the writers keep.
	if err := os.WriteFile(crushPath, []byte("# mine\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(crushPath+".bak", []byte("# mine\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(crushPath, []byte("# omega managed\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(zedPath, []byte(`{"user":1}`), 0o600); err != nil { // no backup
		t.Fatal(err)
	}
	goosePath := filepath.Join(gooseDir, "nvidia.json")
	if err := os.WriteFile(goosePath, []byte(`{"omega":true}`), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(goosePath+".bak", []byte(`{"mine":true}`), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg := Config{
		Clients: settings.Clients{
			Crush: settings.CrushTarget{Path: crushPath},
			Goose: settings.GooseTarget{Dir: gooseDir},
		},
		ZedSettingsPath: zedPath,
	}
	reverted, kept, err := recoverConfigs(cfg, false, discardLogger())
	if err != nil {
		t.Fatal(err)
	}
	if reverted != 2 || kept != 1 {
		t.Fatalf("reverted = %d kept = %d, want 2 and 1", reverted, kept)
	}
	data, _ := os.ReadFile(crushPath)
	if string(data) != "# mine\n" {
		t.Errorf("crushrc = %q, want the operator's content", data)
	}
	gooseData, _ := os.ReadFile(goosePath)
	if string(gooseData) != `{"mine":true}` {
		t.Errorf("goose file = %q, want the operator's content", gooseData)
	}
	// A file the tool never touched is left alone.
	zedData, _ := os.ReadFile(zedPath)
	if string(zedData) != `{"user":1}` {
		t.Errorf("a file without a backup was modified: %q", zedData)
	}
}

// A dry run reports the same plan without touching anything.
func TestRecoverDryRunChangesNothing(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "crushrc")
	if err := os.WriteFile(path, []byte("omega"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path+".bak", []byte("mine"), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg := Config{Clients: settings.Clients{Crush: settings.CrushTarget{Path: path}}}
	reverted, _, err := recoverConfigs(cfg, true, discardLogger())
	if err != nil {
		t.Fatal(err)
	}
	if reverted != 1 {
		t.Fatalf("would revert = %d, want 1", reverted)
	}
	data, _ := os.ReadFile(path)
	if string(data) != "omega" {
		t.Errorf("a dry run wrote %q", data)
	}
}

// The recovery never destroys an operator's own file: one without a backup is
// skipped, not removed.
func TestRecoverSkipsFilesWithoutABackup(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "crushrc")
	if err := os.WriteFile(path, []byte("omega only"), 0o600); err != nil {
		t.Fatal(err)
	}
	cfg := Config{Clients: settings.Clients{Crush: settings.CrushTarget{Path: path}}}
	reverted, kept, err := recoverConfigs(cfg, false, discardLogger())
	if err != nil {
		t.Fatal(err)
	}
	if reverted != 0 || kept != 1 {
		t.Fatalf("reverted = %d kept = %d, want 0 and 1", reverted, kept)
	}
	data, _ := os.ReadFile(path)
	if string(data) != "omega only" {
		t.Errorf("the file was modified: %q", data)
	}
}
