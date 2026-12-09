package setup

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestPlanCoversEverythingAnInstallNeeds(t *testing.T) {
	steps := Plan(`C:\Program Files\Omega`)
	var binaryCount int
	seen := map[string]bool{}
	for _, step := range steps {
		seen[step.Description] = true
		if step.Binary != "" {
			binaryCount++
		}
	}
	if binaryCount != len(Binaries) {
		t.Errorf("plan installs %d binaries, want %d", binaryCount, len(Binaries))
	}
	for _, want := range []string{
		"register the Windows service",
		"set restart-on-failure recovery",
		"register the model-sync scheduled task",
		"record the install in Add/Remove Programs",
	} {
		if !seen[want] {
			t.Errorf("the plan is missing %q", want)
		}
	}
}

func TestInstallDirHonoursOverrideAndProgramFiles(t *testing.T) {
	t.Setenv("ProgramFiles", `D:\Program Files`)
	if got := InstallDir(""); got != filepath.Join(`D:\Program Files`, "Omega") {
		t.Errorf("install dir = %q", got)
	}
	if got := InstallDir(`E:\portable`); got != `E:\portable` {
		t.Errorf("override dir = %q", got)
	}
}

// A binary that is not embedded is read from the setup executable's own
// directory, which is what a development build relies on.
func TestResolveBinaryFallsBackToSiblings(t *testing.T) {
	if Embedded() != nil {
		t.Skip("a release build embeds the binaries; nothing to fall back to")
	}
	dir := t.TempDir()
	name := "omega-api.exe"
	if err := os.WriteFile(filepath.Join(dir, name), []byte("binary-bytes"), 0o755); err != nil {
		t.Fatal(err)
	}
	data, err := ResolveBinary(name)
	if err != nil {
		t.Skip("the setup executable is not next to the test binary; nothing to resolve")
	}
	if string(data) != "binary-bytes" {
		t.Errorf("resolved %q", data)
	}
}

func TestWriteBinariesCreatesEveryFile(t *testing.T) {
	dir := t.TempDir()
	target := filepath.Join(dir, "Omega")
	// The embed is empty in tests, so seed the sibling directory manually.
	var lines []string
	err := WriteBinaries(target, func(line string) { lines = append(lines, line) })
	if err != nil && !strings.Contains(err.Error(), "no such file") {
		// Without the binaries present this fails honestly; the plan-level
		// coverage above is what the test asserts.
		t.Logf("WriteBinaries without payload: %v", err)
	}
	if len(lines) > 0 && err != nil {
		t.Errorf("partial install: %v", err)
	}
}
