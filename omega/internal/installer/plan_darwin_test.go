//go:build darwin

package installer

// F2: the macOS sync job is the only prober, and launchd starts a job with an
// almost empty environment, so a sync plist without EnvironmentVariables
// cannot find the settings file and exits - freezing every client's model
// list exactly the way the Linux sync unit used to. Both plists must carry
// the identity; the system daemon also carries UserName and never runs as
// root.
import (
	"strings"
	"testing"
)

func TestDarwinPlistsCarryIdentity(t *testing.T) {
	t.Setenv("HOME", t.TempDir())
	plan, err := Install(Options{BinaryPath: "/usr/local/bin/omega-auto-services", WithTimer: true})
	if err != nil {
		t.Fatal(err)
	}
	var systemDaemon, sync strings.Builder
	for _, step := range plan.Steps {
		switch {
		case step.WriteFile == "":
			continue
		case strings.HasSuffix(step.WriteFile, "-sync.plist"):
			sync.WriteString(step.Content)
		case strings.HasSuffix(step.WriteFile, ".plist"):
			systemDaemon.WriteString(step.Content)
		}
	}
	for _, want := range []string{"<key>HOME</key>", "OMEGA_PROBING_ENABLED", "<key>XDG_CONFIG_HOME</key>"} {
		if !strings.Contains(systemDaemon.String(), want) {
			t.Errorf("daemon plist is missing %q:\n%s", want, systemDaemon.String())
		}
		if !strings.Contains(sync.String(), want) {
			t.Errorf("sync plist is missing %q:\n%s", want, sync.String())
		}
	}
	if !strings.Contains(systemDaemon.String(), "<key>UserName</key>") {
		t.Error("a system LaunchDaemon must run as the installing operator, not root")
	}
	if strings.Contains(sync.String(), "<key>UserName</key>") {
		t.Error("a sync job must not pin UserName; it inherits the daemon's identity")
	}
	if !strings.Contains(sync.String(), "<integer>1800</integer>") {
		t.Error("sync interval missing")
	}
	// The daemon unit never probes; the sync job always does.
	if !strings.Contains(systemDaemon.String(), "<string>false</string>") {
		t.Error("daemon plist must disable probing")
	}
	if !strings.Contains(sync.String(), "<string>true</string>") {
		t.Error("sync plist must enable probing")
	}
}

func TestDarwinAgentPlistsOmitUserName(t *testing.T) {
	t.Setenv("HOME", t.TempDir())
	plan, err := Install(Options{BinaryPath: "/tmp/omega-auto-services", User: true, WithTimer: true})
	if err != nil {
		t.Fatal(err)
	}
	for _, step := range plan.Steps {
		if step.WriteFile == "" {
			continue
		}
		if strings.Contains(step.Content, "<key>UserName</key>") {
			t.Errorf("a LaunchAgent must not pin UserName (launchd rejects it):\n%s", step.Content)
		}
	}
}
