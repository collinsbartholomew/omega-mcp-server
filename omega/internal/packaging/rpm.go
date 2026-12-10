package packaging

import (
	"bytes"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"text/template"
)

// RpmOptions describes one RPM package.
type RpmOptions struct {
	Name     string
	Version  string
	Release  string
	Arch     string // "x86_64" or "aarch64"
	Summary  string
	License  string
	Binaries map[string]string
	Units    map[string]string
	Requires []string
	// ServiceUnit and SyncTimer are the units the scripts enable and disable;
	// they must be the names the installer actually writes.
	ServiceUnit string
	SyncTimer   string
}

// rpmSpec is the spec file rpmbuild consumes.
const rpmSpecTemplate = `Name:           {{.Name}}
Version:        {{.Version}}
Release:        {{.Release}}
Summary:        {{.Summary}}
License:        {{.License}}
BuildArch:      {{.Arch}}
{{if .Requires}}Requires:       {{range .Requires}}{{.}} {{end}}{{end}}

%description
Omega runs the local bridge that every AI coding client points at, holds the
provider account keys on its own side, and rotates them on limit reached.

%install
mkdir -p %{buildroot}/usr/bin
mkdir -p %{buildroot}/lib/systemd/system
{{range $installed, $src := .Binaries}}install -m 0755 {{$src}} %{buildroot}/usr/bin/{{$installed}}
{{end}}{{range $unit, $src := .Units}}install -m 0644 {{$src}} %{buildroot}/lib/systemd/system/{{$unit}}
{{end}}
%files
/usr/bin/*
/lib/systemd/system/*

%post
systemctl daemon-reload
systemctl enable --now {{serviceUnit .}}.service
systemctl enable --now {{syncTimer .}}.timer

%preun
systemctl disable --now {{syncTimer .}}.timer || true
systemctl disable --now {{serviceUnit .}}-config-recovery.service || true
systemctl disable --now {{serviceUnit .}}.service || true
`

// BuildRpm produces an .rpm using rpmbuild. It returns an error naming the
// missing tool when rpmbuild is not installed, so a release host without it
// fails loudly instead of silently shipping a package it cannot build.
func BuildRpm(opt RpmOptions, dest string) error {
	rpmbuild, err := exec.LookPath("rpmbuild")
	if err != nil {
		return fmt.Errorf("rpmbuild is required to build the rpm: %w", err)
	}
	if opt.Release == "" {
		opt.Release = "1"
	}
	if opt.License == "" {
		opt.License = "MIT"
	}
	// rpmbuild runs %install from its own build directory, so a relative
	// source path (the Makefile passes bin/<name>) resolves to nothing there
	// and the build fails with a bare "Bad exit status from %install".
	// Absolutising is what lets the release pipeline pass the paths it has.
	for installed, src := range opt.Binaries {
		if absolute, err := filepath.Abs(src); err == nil {
			opt.Binaries[installed] = absolute
		}
	}
	for unit, src := range opt.Units {
		if absolute, err := filepath.Abs(src); err == nil {
			opt.Units[unit] = absolute
		}
	}
	dir, err := os.MkdirTemp("", "omega-rpm-")
	if err != nil {
		return err
	}
	defer os.RemoveAll(dir)

	funcs := template.FuncMap{
		"serviceUnit": func(o RpmOptions) string {
			if o.ServiceUnit != "" {
				return o.ServiceUnit
			}
			return o.Name
		},
		"syncTimer": func(o RpmOptions) string {
			if o.SyncTimer != "" {
				return o.SyncTimer
			}
			return o.Name + "-sync"
		},
	}
	var spec bytes.Buffer
	if err := template.Must(template.New("spec").Funcs(funcs).Parse(rpmSpecTemplate)).Execute(&spec, opt); err != nil {
		return err
	}
	specPath := filepath.Join(dir, opt.Name+".spec")
	if err := os.WriteFile(specPath, spec.Bytes(), 0o644); err != nil {
		return err
	}
	outDir := filepath.Join(dir, "out")
	cmd := exec.Command(rpmbuild, "-bb", "--define", "_topdir "+dir,
		"--define", "_rpmdir "+outDir, specPath)
	cmd.Stdout, cmd.Stderr = os.Stdout, os.Stderr
	if err := cmd.Run(); err != nil {
		return fmt.Errorf("rpmbuild: %w", err)
	}
	// rpmbuild writes into <_rpmdir>/<arch>/<name>-<ver>-<rel>.<arch>.rpm.
	matches, _ := filepath.Glob(filepath.Join(outDir, "*", "*.rpm"))
	if len(matches) == 0 {
		matches, _ = filepath.Glob(filepath.Join(outDir, "*.rpm"))
	}
	if len(matches) == 0 {
		return fmt.Errorf("rpmbuild produced no rpm")
	}
	return copyFile(matches[0], dest)
}

func copyFile(src, dest string) error {
	body, err := os.ReadFile(src)
	if err != nil {
		return err
	}
	return os.WriteFile(dest, body, 0o644)
}
