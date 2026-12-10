// Package packaging builds the platform release artifacts from the binaries
// the release already produces, so `make packages` emits a real .deb and .rpm
// plus a Homebrew formula without depending on a toolchain that exists only on
// one machine. The deb is written natively (an ar archive of two tarballs);
// the rpm is delegated to rpmbuild when it is installed.
package packaging

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"time"
)

// DebOptions describes one Debian package.
type DebOptions struct {
	Name        string // "omega-auto-services"
	Version     string // "1.3.4" (no leading v)
	Arch        string // "amd64" or "arm64"
	Maintainer  string
	Description string
	Binaries    map[string]string // installed name -> source file
	Units       map[string]string // unit file name -> source file
	InstallDir  string            // destination prefix, usually /usr
	// ServiceUnit and SyncTimer are the units the maintainer scripts enable
	// and disable. They must be the names the installer actually writes; a
	// package that hardcodes a unit name it does not ship enables nothing.
	ServiceUnit string
	SyncTimer   string
}

// BuildDeb writes a .deb at dest. The package layout follows the Filesystem
// Hierarchy Standard: binaries in /usr/bin, units in /lib/systemd/system, an
// uninstall entry in DEBIAN control metadata that stops and removes both.
func BuildDeb(opt DebOptions, dest string) error {
	control := fmt.Sprintf(`Package: %s
Version: %s
Architecture: %s
Maintainer: %s
Section: utils
Priority: optional
Installed-Size: 40960
Description: %s
 Omega runs the local bridge that every AI coding client points at, holds
 the provider account keys on its own side, and rotates them on limit
 reached. This package installs the daemon, the model-sync timer and the
 config-recovery unit.
`, opt.Name, opt.Version, opt.Arch, opt.Maintainer, opt.Description)

	var data bytes.Buffer
	gz := gzip.NewWriter(&data)
	tw := tar.NewWriter(gz)
	// Directories first, so extraction order is valid.
	for _, dir := range []string{"usr/", "usr/bin/", "lib/", "lib/systemd/system/", "etc/"} {
		if err := writeTarEntry(tw, tarEntry{name: dir, mode: 0o755, typeflag: tar.TypeDir}); err != nil {
			return err
		}
	}
	for name, src := range opt.Binaries {
		body, err := os.ReadFile(src)
		if err != nil {
			return err
		}
		if err := writeTarEntry(tw, tarEntry{
			name: filepath.Join("usr/bin", name), mode: 0o755, typeflag: tar.TypeReg, body: body,
		}); err != nil {
			return err
		}
	}
	for name, src := range opt.Units {
		body, err := os.ReadFile(src)
		if err != nil {
			return err
		}
		if err := writeTarEntry(tw, tarEntry{
			name: filepath.Join("lib/systemd/system", name), mode: 0o644, typeflag: tar.TypeReg, body: body,
		}); err != nil {
			return err
		}
	}
	if err := tw.Close(); err != nil {
		return err
	}
	if err := gz.Close(); err != nil {
		return err
	}

	var meta bytes.Buffer
	mgz := gzip.NewWriter(&meta)
	mtw := tar.NewWriter(mgz)
	if err := writeTarEntry(mtw, tarEntry{
		name: "./control", mode: 0o644, typeflag: tar.TypeReg, body: []byte(control),
	}); err != nil {
		return err
	}
	// dpkg reads the maintainer scripts from the control archive, named with
	// a ./ prefix. Written into the data archive they are extracted to
	// /postinst and /prerm at the filesystem root and never run, so the
	// service is never enabled and two stray files are left behind.
	service := opt.ServiceUnit
	if service == "" {
		service = opt.Name
	}
	sync := opt.SyncTimer
	if sync == "" {
		sync = service + "-sync"
	}
	postinst := "#!/bin/sh\nset -e\nsystemctl daemon-reload\nsystemctl enable --now " + service + ".service\nsystemctl enable --now " + sync + ".timer\n"
	if err := writeTarEntry(mtw, tarEntry{
		name: "./postinst", mode: 0o755, typeflag: tar.TypeReg, body: []byte(postinst),
	}); err != nil {
		return err
	}
	prerm := "#!/bin/sh\nset -e\nsystemctl disable --now " + sync + ".timer || true\nsystemctl disable --now " + service + "-config-recovery.service || true\nsystemctl disable --now " + service + ".service || true\n"
	if err := writeTarEntry(mtw, tarEntry{
		name: "./prerm", mode: 0o755, typeflag: tar.TypeReg, body: []byte(prerm),
	}); err != nil {
		return err
	}
	if err := mtw.Close(); err != nil {
		return err
	}
	if err := mgz.Close(); err != nil {
		return err
	}

	f, err := os.Create(dest)
	if err != nil {
		return err
	}
	defer f.Close()
	if _, err := f.WriteString("!<arch>\n"); err != nil {
		return err
	}
	for _, part := range []struct {
		name string
		body []byte
	}{
		{"debian-binary", []byte("2.0\n")},
		{"control.tar.gz", meta.Bytes()},
		{"data.tar.gz", data.Bytes()},
	} {
		if err := writeArMember(f, part.name, part.body); err != nil {
			return err
		}
	}
	return nil
}

// writeArMember writes one ar member. The format is fixed: a 60-byte header of
// space-padded decimal fields and the "`\n" magic, then the body padded to an
// even length. A .deb is exactly this container holding debian-binary,
// control.tar.gz and data.tar.gz.
func writeArMember(w io.Writer, name string, body []byte) error {
	header := fmt.Sprintf("%-16s%-12s%-6s%-6s%-8s%-10s`\n",
		name+"/", "0", "0", "0", "644", fmt.Sprintf("%d", len(body)))
	if len(header) != 60 {
		return fmt.Errorf("ar header for %s is %d bytes", name, len(header))
	}
	if _, err := io.WriteString(w, header); err != nil {
		return err
	}
	if _, err := w.Write(body); err != nil {
		return err
	}
	if len(body)%2 == 1 {
		if _, err := io.WriteString(w, "\n"); err != nil {
			return err
		}
	}
	return nil
}

type tarEntry struct {
	name     string
	mode     int64
	typeflag byte
	body     []byte
}

func writeTarEntry(tw *tar.Writer, entry tarEntry) error {
	header := &tar.Header{
		Name:     entry.name,
		Mode:     entry.mode,
		Typeflag: entry.typeflag,
		Size:     int64(len(entry.body)),
		ModTime:  time.Now(),
		Format:   tar.FormatGNU,
	}
	if err := tw.WriteHeader(header); err != nil {
		return err
	}
	if len(entry.body) == 0 {
		return nil
	}
	_, err := io.Copy(tw, bytes.NewReader(entry.body))
	return err
}

// HomebrewFormula renders a formula for the tarball release. Homebrew is the
// macOS install path where no native package builder exists on the build host.
func HomebrewFormula(class, version, url, sha256, description string) string {
	return fmt.Sprintf(`class %s < Formula
  desc "%s"
  homepage "https://github.com/collinsbartholomew/omega-mcp-server"
  version "%s"
  url "%s"
  sha256 "%s"

  def install
    bin.install "omega-auto-services" => "omega-auto-services"
    bin.install "omega-media-mcp" => "omega-media-mcp"
  end

  def post_install
    system bin/"omega-auto-services", "install", "--user"
  end
end
`, class, description, version, url, sha256)
}

// FindUnit returns the unit files the package should ship, in a stable order.
func FindUnit(dir string) (map[string]string, error) {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return nil, err
	}
	units := map[string]string{}
	for _, entry := range entries {
		if entry.IsDir() {
			continue
		}
		name := entry.Name()
		if strings.HasSuffix(name, ".service") || strings.HasSuffix(name, ".timer") {
			units[name] = filepath.Join(dir, name)
		}
	}
	return units, nil
}
