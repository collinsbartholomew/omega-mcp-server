package packaging

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"io"
	"os"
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
	postinst := readTarBytes(t, body, "data.tar.gz", "postinst")
	if !strings.Contains(string(postinst), "systemctl enable --now omega-auto-services.service") {
		t.Errorf("postinst does not enable the service:\n%s", postinst)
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
