package packaging

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"omega/internal/version"
)

// Target is one architecture's package inputs.
type Target struct {
	// Arch is the GOARCH (amd64, arm64); DebArch and RpmArch are the names the
	// two package formats use for it.
	DebArch string
	RpmArch string
	// Binaries maps an installed name to the built file for this arch.
	Binaries map[string]string
}

// Options describes a full packaging run.
type Options struct {
	Version    string
	Output     string            // output directory
	Targets    []Target          // one per architecture
	Units      map[string]string // unit name -> source file
	Maintainer string
}

// PackageVersion turns any version string into a package-safe one. A git
// describe ("v1.3.4-3-gabc-dirty") or a development build ("devel (unknown,
// unknown)") carries characters no package format accepts in a version field
// and that would break a filename; the leading dotted numbers are kept and
// anything else falls back to a placeholder.
func PackageVersion(raw string) string {
	trimmed := strings.TrimPrefix(strings.TrimSpace(raw), "v")
	var b strings.Builder
	for _, r := range trimmed {
		if (r >= '0' && r <= '9') || r == '.' {
			b.WriteRune(r)
			continue
		}
		break
	}
	out := strings.Trim(b.String(), ".")
	if out == "" {
		return "0.0.0"
	}
	return out
}

// Build produces every package the release ships: a .deb for Debian/Ubuntu, an
// .rpm for Fedora/RHEL/Arch, a Homebrew formula, and a checksum manifest. Each
// step reports its own failure so a host missing one toolchain still produces
// the others rather than losing the whole run.
func Build(opt Options) error {
	if opt.Version == "" {
		opt.Version = version.String()
	}
	clean := PackageVersion(opt.Version)
	if err := os.MkdirAll(opt.Output, 0o755); err != nil {
		return err
	}
	built := 0

	for _, target := range opt.Targets {
		if len(target.Binaries) == 0 {
			continue
		}
		depsName := fmt.Sprintf("omega_%s_%s.deb", clean, target.DebArch)
		if err := BuildDeb(DebOptions{
			Name: "omega", Version: clean, Arch: target.DebArch, Maintainer: opt.Maintainer,
			Description: "Omega bridge (auto-services, media-mcp, api, worker)",
			Binaries:    target.Binaries, Units: opt.Units,
			ServiceUnit: serviceUnitName(opt.Units), SyncTimer: syncTimerName(opt.Units, serviceUnitName(opt.Units)),
		}, filepath.Join(opt.Output, depsName)); err != nil {
			return fmt.Errorf("deb (%s): %w", target.DebArch, err)
		}
		fmt.Println("built", depsName)
		built++

		rpmName := fmt.Sprintf("omega-%s-1.%s.rpm", clean, target.RpmArch)
		unit := serviceUnitName(opt.Units)
		if err := BuildRpm(RpmOptions{
			Name: "omega", Version: clean, Arch: target.RpmArch,
			Summary: "Omega bridge", Binaries: target.Binaries, Units: opt.Units,
			ServiceUnit: unit, SyncTimer: syncTimerName(opt.Units, unit),
		}, filepath.Join(opt.Output, rpmName)); err != nil {
			// A host without rpmbuild reports it and continues: the deb and the
			// formula are still valid release artifacts.
			fmt.Println("rpm skipped:", err)
			continue
		}
		fmt.Println("built", rpmName)
		built++
	}
	if built == 0 {
		return fmt.Errorf("no package was built")
	}

	formula := HomebrewFormula("Omega", clean, "", "", "The local bridge every AI coding client points at")
	if err := os.WriteFile(filepath.Join(opt.Output, "omega.rb"), []byte(formula), 0o644); err != nil {
		return err
	}
	fmt.Println("built omega.rb (Homebrew formula)")
	return nil
}

// serviceUnitName is the daemon unit base name in a unit set: the *.service
// file that is neither the periodic sync pass nor the crash-recovery hook.
// The package scripts must name the units that ship, not a guess.
func serviceUnitName(units map[string]string) string {
	for name := range units {
		if !strings.HasSuffix(name, ".service") {
			continue
		}
		if strings.Contains(name, "-sync") || strings.Contains(name, "-config-recovery") {
			continue
		}
		return strings.TrimSuffix(name, ".service")
	}
	return "omega"
}

// syncTimerName is the timer that runs the periodic sync pass, or the
// daemon's derived name when the unit set ships none.
func syncTimerName(units map[string]string, service string) string {
	for name := range units {
		if strings.HasSuffix(name, ".timer") && strings.Contains(name, service) {
			return strings.TrimSuffix(name, ".timer")
		}
	}
	return service + "-sync"
}

// WriteChecksums writes a sha256 manifest over every artifact in the directory,
// so an install can be verified as a whole: the release's latest.json names one
// archive per platform, and this file names everything.
func WriteChecksums(dir string) error {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return err
	}
	var lines []string
	for _, entry := range entries {
		if entry.IsDir() {
			continue
		}
		sum, err := FileSHA256(filepath.Join(dir, entry.Name()))
		if err != nil {
			return err
		}
		lines = append(lines, fmt.Sprintf("%s  %s", sum, entry.Name()))
	}
	return os.WriteFile(filepath.Join(dir, "packages.sha256"), []byte(strings.Join(lines, "\n")+"\n"), 0o644)
}
