package packaging

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"errors"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// A deb is an ar archive of debian-binary, control.tar.gz and data.tar.gz.
// This test reads the package the way dpkg does, so a malformed archive fails
// here rather than on a user's machine.
func TestBuildDebProducesAValidArchive(t *testing.T) {
	dir := t.TempDir()
	bin := filepath.Join(dir, "omega-auto-services")
	if err := os.WriteFile(bin, []byte("binary-bytes"), 0o755); err != nil {
		t.Fatal(err)
	}
	unit := filepath.Join(dir, "omega-auto-services.service")
	if err := os.WriteFile(unit, []byte("[Unit]\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	deps := filepath.Join(dir, "test.deb")
	opt := DebOptions{
		Name: "omega-auto-services", Version: "1.3.4", Arch: "amd64",
		Maintainer: "Omega <omega@example.com>", Description: "Omega bridge",
		Binaries: map[string]string{"omega-auto-services": bin},
		Units:    map[string]string{"omega-auto-services.service": unit},
	}
	if err := BuildDeb(opt, deps); err != nil {
		t.Fatalf("BuildDeb: %v", err)
	}
	body, err := os.ReadFile(deps)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.HasPrefix(body, []byte("!<arch>\n")) {
		t.Fatalf("not an ar archive: %q", body[:8])
	}
	names := arMemberNames(t, body)
	if len(names) != 3 || names[0] != "debian-binary" || names[1] != "control.tar.gz" || names[2] != "data.tar.gz" {
		t.Fatalf("members = %v", names)
	}
	control := readTarBytes(t, body, "control.tar.gz", "./control")
	for _, want := range []string{"Package: omega-auto-services", "Version: 1.3.4", "Architecture: amd64", "Description: Omega bridge"} {
		if !strings.Contains(string(control), want) {
			t.Errorf("control is missing %q:\n%s", want, control)
		}
	}
	data := readTarBytes(t, body, "data.tar.gz", "usr/bin/omega-auto-services")
	if string(data) != "binary-bytes" {
		t.Errorf("installed binary = %q", data)
	}
	// The maintainer scripts belong to the control archive; in the data
	// archive dpkg would extract them to /postinst and /prerm and never run
	// them, so the service would never be enabled.
	postinst := readTarBytes(t, body, "control.tar.gz", "./postinst")
	if !strings.Contains(string(postinst), "systemctl enable --now omega-auto-services.service") {
		t.Errorf("postinst does not enable the service:\n%s", postinst)
	}
	for _, stray := range []string{"postinst", "prerm"} {
		for _, name := range archiveNames(t, body, "data.tar.gz") {
			if name == stray {
				t.Errorf("%s leaked into the data archive, where dpkg never runs it", stray)
			}
		}
	}
}

func TestHomebrewFormulaCarriesTheRelease(t *testing.T) {
	formula := HomebrewFormula("Omega", "1.3.4", "https://example.com/omega.tar.gz", "abc123", "The Omega bridge")
	for _, want := range []string{"class Omega < Formula", `version "1.3.4"`, `url "https://example.com/omega.tar.gz"`, `sha256 "abc123"`, `bin.install "omega-auto-services"`} {
		if !strings.Contains(formula, want) {
			t.Errorf("formula is missing %q:\n%s", want, formula)
		}
	}
}

// archiveNames lists the member names of one tarball inside an ar archive.
func archiveNames(t *testing.T, body []byte, member string) []string {
	t.Helper()
	raw, err := arP(t, body, member)
	if err != nil {
		t.Fatal(err)
	}
	gz, err := gzip.NewReader(bytes.NewReader(raw))
	if err != nil {
		t.Fatal(err)
	}
	tr := tar.NewReader(gz)
	var names []string
	for {
		header, err := tr.Next()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			t.Fatal(err)
		}
		names = append(names, header.Name)
	}
	return names
}

// arP is exec.Command("ar", "p", ...) output for one member.
func arP(t *testing.T, body []byte, member string) ([]byte, error) {
	t.Helper()
	path := filepath.Join(t.TempDir(), member+".deb")
	if err := os.WriteFile(path, body, 0o644); err != nil {
		return nil, err
	}
	out, err := exec.Command("ar", "p", path, member).Output()
	if err != nil {
		return nil, err
	}
	return out, nil
}

func arMemberNames(t *testing.T, body []byte) []string {
	t.Helper()
	var names []string
	rest := body[len("!<arch>\n"):]
	for len(rest) >= 60 {
		header := rest[:60]
		size := parseArSize(header[48:58])
		names = append(names, strings.TrimSuffix(strings.TrimSpace(string(header[:16])), "/"))
		next := 60 + size
		if size%2 == 1 {
			next++
		}
		if int(next) > len(rest) {
			break
		}
		rest = rest[next:]
	}
	return names
}

func parseArSize(field []byte) int {
	var size int
	for _, b := range field {
		if b == ' ' {
			break
		}
		size = size*10 + int(b-'0')
	}
	return size
}

func readTarBytes(t *testing.T, archive []byte, member, file string) []byte {
	t.Helper()
	rest := archive[len("!<arch>\n"):]
	for len(rest) >= 60 {
		header := rest[:60]
		size := parseArSize(header[48:58])
		name := strings.TrimSuffix(strings.TrimSpace(string(header[:16])), "/")
		next := 60 + size
		if size%2 == 1 {
			next++
		}
		var payload []byte
		if int(next) <= len(rest) {
			payload = rest[60:next]
		}
		if name == member {
			gzipReader, err := gzip.NewReader(bytes.NewReader(payload))
			if err != nil {
				t.Fatalf("%s is not gzip: %v", member, err)
			}
			tarReader := tar.NewReader(gzipReader)
			for {
				entry, err := tarReader.Next()
				if err == io.EOF {
					break
				}
				if err != nil {
					t.Fatal(err)
				}
				if entry.Name == file {
					out, _ := io.ReadAll(tarReader)
					return out
				}
			}
		}
		rest = rest[next:]
	}
	t.Fatalf("%s not found in %s", file, member)
	return nil
}

func TestPackageVersionSanitizes(t *testing.T) {
	for raw, want := range map[string]string{
		"v1.3.4":                   "1.3.4",
		"v1.3.4-3-gabc123":         "1.3.4",
		"v1.3.4-3-gabc123-dirty":   "1.3.4",
		"devel (unknown, unknown)": "0.0.0",
		"":                         "0.0.0",
		"2.0":                      "2.0",
	} {
		if got := PackageVersion(raw); got != want {
			t.Errorf("PackageVersion(%q) = %q, want %q", raw, got, want)
		}
	}
}

// TestDebMaintainerScriptsLiveInControl catches the packaging bug where the
// scripts were written into the data archive: dpkg extracts them to /postinst
// and /prerm at the filesystem root and never runs them, so `apt install`
// installs the binaries but never enables the service.
func TestDebMaintainerScriptsLiveInControl(t *testing.T) {
	dir := t.TempDir()
	dest := filepath.Join(dir, "omega_1.4.0_amd64.deb")
	units := map[string]string{
		"omega-auto-services.service":      writeUnit(t, dir, "omega-auto-services.service"),
		"omega-auto-services-sync.service": writeUnit(t, dir, "omega-auto-services-sync.service"),
		"omega-auto-services-sync.timer":   writeUnit(t, dir, "omega-auto-services-sync.timer"),
		"omega-config-recovery.service":    writeUnit(t, dir, "omega-config-recovery.service"),
	}
	if err := BuildDeb(DebOptions{
		Name: "omega", Version: "1.4.0", Arch: "amd64", Maintainer: "Omega <n@example.com>",
		Description: "test",
		Binaries:    map[string]string{"omega-auto-services": writeUnit(t, dir, "bin")},
		Units:       units,
		ServiceUnit: serviceUnitName(units),
		SyncTimer:   syncTimerName(units, serviceUnitName(units)),
	}, dest); err != nil {
		t.Fatal(err)
	}
	scripts := controlArchiveMembers(t, dest)
	for _, name := range []string{"./postinst", "./prerm"} {
		body, ok := scripts[name]
		if !ok {
			t.Fatalf("%s is not in the control archive; dpkg will never run it", name)
		}
		// The scripts must enable the units that ship, not a guessed name.
		if !strings.Contains(string(body), "omega-auto-services.service") {
			t.Errorf("%s does not enable the shipped unit: %s", name, body)
		}
		if !strings.Contains(string(body), "omega-auto-services-sync.timer") {
			t.Errorf("%s does not enable the shipped timer: %s", name, body)
		}
	}
	if _, ok := scripts["./control"]; !ok {
		t.Error("./control missing from the control archive")
	}
}

func writeUnit(t *testing.T, dir, name string) string {
	t.Helper()
	path := filepath.Join(dir, name)
	if err := os.WriteFile(path, []byte("[Unit]\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	return path
}

// controlArchiveMembers expands control.tar.gz the way dpkg-deb -e does and
// returns every member's body by name.
func controlArchiveMembers(t *testing.T, deb string) map[string][]byte {
	t.Helper()
	out, err := exec.Command("ar", "p", deb, "control.tar.gz").Output()
	if err != nil {
		t.Skipf("ar is unavailable: %v", err)
	}
	gz, err := gzip.NewReader(bytes.NewReader(out))
	if err != nil {
		t.Fatal(err)
	}
	members := map[string][]byte{}
	tr := tar.NewReader(gz)
	for {
		header, err := tr.Next()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			t.Fatal(err)
		}
		body, err := io.ReadAll(tr)
		if err != nil {
			t.Fatal(err)
		}
		members[header.Name] = body
	}
	return members
}

func TestUnitNamesComeFromTheUnitSet(t *testing.T) {
	units := map[string]string{
		"omega-auto-services.service":    "x",
		"omega-auto-services-sync.timer": "x",
		"omega-config-recovery.service":  "x",
	}
	if got := serviceUnitName(units); got != "omega-auto-services" {
		t.Errorf("service unit = %q", got)
	}
	if got := syncTimerName(units, "omega-auto-services"); got != "omega-auto-services-sync" {
		t.Errorf("sync timer = %q", got)
	}
}
