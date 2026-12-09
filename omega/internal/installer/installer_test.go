//go:build linux

package installer

import (
	"io"
	"log/slog"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func discard() *slog.Logger { return slog.New(slog.NewTextHandler(io.Discard, nil)) }

func TestInstallPlanSystemd(t *testing.T) {
	plan, err := Install(Options{BinaryPath: "/opt/omega/omega-auto-services", WithTimer: true})
	if err != nil {
		t.Fatalf("install plan: %v", err)
	}
	if !plan.NeedsRoot {
		t.Error("system install must require root")
	}
	joined := plan.Summary()
	for _, want := range []string{"systemd service definition", "reload systemd", "enable and start the daemon", "model-sync timer definition"} {
		if !strings.Contains(joined, want) {
			t.Errorf("plan missing %q:\n%s", want, joined)
		}
	}
	var content strings.Builder
	for _, step := range plan.Steps {
		content.WriteString(step.Content)
		if step.WriteFile != "" && !strings.HasPrefix(step.WriteFile, "/etc/systemd/system/") {
			t.Errorf("system unit written outside /etc/systemd/system: %s", step.WriteFile)
		}
	}
	body := content.String()
	if !strings.Contains(body, "ExecStart=/opt/omega/omega-auto-services run") {
		t.Errorf("unit does not run the installed binary:\n%s", body)
	}
	// The scheduler only runs media fix and limit monitoring; probing lives in
	// the periodic sync pass, so the daemon unit never probes.
	if !strings.Contains(body, "Environment=OMEGA_PROBING_ENABLED=false") {
		t.Error("daemon unit must not probe (media fix + limits only)")
	}
	// The idle timer runs the probing pass.
	for _, step := range plan.Steps {
		if step.WriteFile == "" || !strings.HasSuffix(step.WriteFile, "-sync.service") {
			continue
		}
		if !strings.Contains(step.Content, "Environment=OMEGA_PROBING_ENABLED=true") {
			t.Errorf("sync unit must enable probing:\n%s", step.Content)
		}
	}
	// A system unit starts with an almost empty environment.
	if !strings.Contains(body, "Environment=HOME=") || !strings.Contains(body, "Environment=XDG_CONFIG_HOME=") {
		t.Errorf("unit must set HOME and XDG_CONFIG_HOME:\n%s", body)
	}
	if !strings.Contains(body, "OnUnitActiveSec=30min") {
		t.Error("sync timer interval missing")
	}
}

func TestInstallPlanUserMode(t *testing.T) {
	home := t.TempDir()
	t.Setenv("HOME", home)
	plan, err := Install(Options{BinaryPath: "/tmp/omega-auto-services", User: true})
	if err != nil {
		t.Fatalf("install plan: %v", err)
	}
	if plan.NeedsRoot {
		t.Error("user install must not require root")
	}
	for _, step := range plan.Steps {
		if step.WriteFile != "" && !strings.HasPrefix(step.WriteFile, home) {
			t.Errorf("user unit written outside HOME: %s", step.WriteFile)
		}
	}
}

func TestInstallRejectsRelativeBinary(t *testing.T) {
	if _, err := Install(Options{BinaryPath: "relative/path"}); err == nil {
		t.Fatal("relative binary path accepted")
	}
}

func TestUninstallPlan(t *testing.T) {
	plan, err := Uninstall(Options{BinaryPath: "/opt/omega/omega-auto-services"})
	if err != nil {
		t.Fatalf("uninstall plan: %v", err)
	}
	joined := plan.Summary()
	if !strings.Contains(joined, "stop and disable the daemon") {
		t.Errorf("uninstall plan:\n%s", joined)
	}
}

func TestApplyDryRunWritesNothing(t *testing.T) {
	home := t.TempDir()
	t.Setenv("HOME", home)
	plan, err := Install(Options{BinaryPath: "/tmp/omega-auto-services", User: true, WithTimer: true})
	if err != nil {
		t.Fatal(err)
	}
	if err := plan.Apply(true, discard()); err != nil {
		t.Fatalf("dry-run apply: %v", err)
	}
	entries, _ := os.ReadDir(filepath.Join(home, ".config", "systemd", "user"))
	if len(entries) != 0 {
		t.Errorf("dry-run wrote %d files", len(entries))
	}
}

// The generated systemd unit must be sandboxed and must still allow the
// daemon to write its state and the client configs it owns.
func TestSystemdUnitSandboxed(t *testing.T) {
	plan, err := Install(Options{BinaryPath: "/opt/omega/omega-auto-services", WithTimer: true})
	if err != nil {
		t.Fatal(err)
	}
	var unit string
	for _, step := range plan.Steps {
		if strings.Contains(step.Content, "Description=Omega auto-services") {
			unit = step.Content
		}
	}
	if unit == "" {
		t.Fatal("no systemd unit in the plan")
	}
	for _, want := range []string{
		"NoNewPrivileges=true", "ProtectSystem=strict",
		"CapabilityBoundingSet=", "ReadWritePaths=", "MemoryMax=512M",
		// The service belongs to the installing operator, not to root.
		"User=", "Environment=HOME=", "Environment=PATH=",
	} {
		if !strings.Contains(unit, want) {
			t.Errorf("unit is missing %q:\n%s", want, unit)
		}
	}
	// ProtectHome=read-only must NOT come back: the daemon writes the client
	// configs, the per-project .omega files and the Crush session databases
	// the media fix maintains, all of which live under the operator's home.
	if strings.Contains(unit, "ProtectHome=read-only") {
		t.Errorf("unit marks the home read-only, which breaks every client write:\n%s", unit)
	}
}

// The periodic sync pass runs with OMEGA_PROBING_ENABLED=true and is the only
// thing that refreshes the model allowlists. A system unit exports no HOME,
// so a sync unit without the operator identity cannot even load its settings
// and exits 2, which freezes every client's model list. Both units must carry
// the identity.
func TestSyncUnitCarriesOperatorIdentity(t *testing.T) {
	plan, err := Install(Options{BinaryPath: "/opt/omega/omega-auto-services", WithTimer: true})
	if err != nil {
		t.Fatal(err)
	}
	for _, step := range plan.Steps {
		if step.WriteFile == "" || !strings.HasSuffix(step.WriteFile, "-sync.service") {
			continue
		}
		for _, want := range []string{"User=", "Environment=HOME=", "Environment=XDG_CONFIG_HOME=", "ExecStart=/opt/omega/omega-auto-services once"} {
			if !strings.Contains(step.Content, want) {
				t.Errorf("sync unit is missing %q:\n%s", want, step.Content)
			}
		}
	}
	// A user-scope unit already runs as the operator; systemd rejects User=
	// there, so neither unit may carry it.
	home := t.TempDir()
	t.Setenv("HOME", home)
	userPlan, err := Install(Options{BinaryPath: "/tmp/omega-auto-services", User: true, WithTimer: true})
	if err != nil {
		t.Fatal(err)
	}
	for _, step := range userPlan.Steps {
		if step.WriteFile == "" {
			continue
		}
		if strings.Contains(step.Content, "User=") {
			t.Errorf("user unit carries User=, which systemd rejects:\n%s", step.Content)
		}
	}
}
