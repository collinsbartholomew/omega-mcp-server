// Package setup implements the Windows installer entry point: one executable
// an operator double-clicks, which elevates, installs the binaries, registers
// the service and the sync task, and records the install in Add/Remove
// Programs.
//
// The binaries travel inside the setup executable (embedded at build time from
// bin/windows) so a release is a single file; when the embed is empty the
// binaries sitting next to the setup executable are used instead, which is
// what a developer build does.
package setup

import (
	"embed"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

// Binaries are the four programs a complete installation serves. The daemon
// and the MCP server are what an agent needs; the API and worker serve the
// REST and job surfaces.
var Binaries = []string{
	"omega-auto-services.exe",
	"omega-media-mcp.exe",
	"omega-api.exe",
	"omega-worker.exe",
}

//go:embed assets/*
var embedded embed.FS

// Embedded returns the embedded payload when the build included it. A release
// build embeds; a development build embeds nothing and Setup falls back to the
// binaries next to the executable.
func Embedded() fs.FS {
	entries, err := embedded.ReadDir("assets")
	if err != nil || len(entries) == 0 {
		return nil
	}
	return embedded
}

// ResolveBinary returns the bytes of one binary, from the embed when present
// and from the directory holding this executable otherwise.
func ResolveBinary(name string) ([]byte, error) {
	if payload := Embedded(); payload != nil {
		data, err := fs.ReadFile(payload, filepath.Join("assets", name))
		if err == nil {
			return data, nil
		}
	}
	sibling, err := os.Executable()
	if err != nil {
		return nil, err
	}
	return os.ReadFile(filepath.Join(filepath.Dir(sibling), name))
}

// InstallDir is where the files go: Program Files, or an override for a
// portable install.
func InstallDir(override string) string {
	if strings.TrimSpace(override) != "" {
		return override
	}
	if pf := os.Getenv("ProgramFiles"); pf != "" {
		return filepath.Join(pf, "Omega")
	}
	return filepath.Join(`C:\Program Files`, "Omega")
}

// Steps is the ordered install plan, so the caller can print it first and the
// work is auditable. Each step names what it does and carries the binary it
// acts on where that applies.
type Step struct {
	Description string
	Binary      string
	Target      string
}

// Plan returns the install steps for a target directory.
func Plan(dir string) []Step {
	steps := make([]Step, 0, len(Binaries)+4)
	for _, name := range Binaries {
		steps = append(steps, Step{
			Description: "install " + name,
			Binary:      name,
			Target:      filepath.Join(dir, name),
		})
	}
	steps = append(steps,
		Step{Description: "register the Windows service", Target: "omega-auto-services"},
		Step{Description: "set restart-on-failure recovery", Target: "omega-auto-services"},
		Step{Description: "start the service", Target: "omega-auto-services"},
		Step{Description: "register the model-sync scheduled task", Target: "omega-auto-services-sync"},
		Step{Description: "record the install in Add/Remove Programs", Target: `HKLM\...\Uninstall\Omega`},
	)
	return steps
}

// WriteBinaries extracts every binary into dir with 0755. A file that already
// exists is replaced, so a re-install upgrades in place.
func WriteBinaries(dir string, log func(string)) error {
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	names := append([]string(nil), Binaries...)
	sort.Strings(names)
	for _, name := range names {
		data, err := ResolveBinary(name)
		if err != nil {
			return fmt.Errorf("reading %s: %w", name, err)
		}
		target := filepath.Join(dir, name)
		if err := os.WriteFile(target, data, 0o755); err != nil {
			return fmt.Errorf("writing %s: %w", target, err)
		}
		if log != nil {
			log("installed " + target)
		}
	}
	return nil
}

// CopyReader is the seam tests use to capture extracted bytes.
var CopyReader = io.Copy
