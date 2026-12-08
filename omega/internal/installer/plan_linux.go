//go:build linux

package installer

import (
	"fmt"
	"os"
	"path/filepath"
)

const serviceUnit = `[Unit]
Description=Omega auto-services (%s)
After=network-online.target

[Service]
Type=simple
ExecStart=%s run
Restart=always
RestartSec=5
# KillSignal/reload keep systemd from treating a normal exit as stopped
WatchdogSec=0
UMask=0077
Environment=OMEGA_PROBING_ENABLED=%s
SyslogIdentifier=%s
Environment=HOME=%s
Environment=XDG_CONFIG_HOME=%s
MemoryMax=512M
MemoryHigh=256M
TasksMax=64
# Sandboxing: the daemon only writes its own state and the client configs it
# manages, so everything else stays read-only and it gains no capabilities.
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=read-only
PrivateTmp=true
PrivateDevices=true
ProtectKernelTunables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
RestrictNamespaces=true
RestrictSUIDSGID=true
LockPersonality=true
CapabilityBoundingSet=
AmbientCapabilities=
SystemCallArchitectures=native
ReadWritePaths=%s/.local/state/omega-auto-services %s/.config/omega %s/.config/crush

[Install]
WantedBy=%s
`

const syncUnit = `[Unit]
Description=Omega model sync (Crush/pi/Zed allowlists)

[Service]
Type=oneshot
ExecStart=%s once
UMask=0077
Environment=OMEGA_PROBING_ENABLED=true
SyslogIdentifier=%s-sync
`

const syncTimer = `[Unit]
Description=Refresh Omega model allowlists periodically

[Timer]
OnBootSec=2min
OnUnitActiveSec=%s
Persistent=true

[Install]
WantedBy=timers.target
`

func unitDir(user bool) string {
	if user {
		home, _ := os.UserHomeDir()
		return filepath.Join(home, ".config", "systemd", "user")
	}
	return "/etc/systemd/system"
}

func installPlan(o Options) (Plan, error) {
	dir := unitDir(o.User)
	target := "multi-user.target"
	// The continuous daemon runs only the session media fix and the live limit
	// monitor; model discovery is the periodic sync pass below, so the daemon
	// unit never adds probe traffic next to the user's own sessions.
	probing := "false"
	if o.User {
		target = "default.target"
	}
	scope := []string{"--user"}
	if !o.User {
		scope = nil
	}
	servicePath := filepath.Join(dir, o.UnitName+".service")
	home, err := os.UserHomeDir()
	if err != nil {
		return Plan{}, fmt.Errorf("resolve home directory: %w", err)
	}
	plan := Plan{NeedsRoot: !o.User}
	plan.Steps = append(plan.Steps,
		Step{
			Description: "systemd service definition", WriteFile: servicePath, Mode: 0o644,
			Content: fmt.Sprintf(serviceUnit, o.UnitName, o.BinaryPath, probing, o.UnitName, home, filepath.Join(home, ".config"), home, home, home, target),
		},
		Step{Description: "reload systemd", Command: append([]string{"systemctl"}, append(scope, "daemon-reload")...)},
		Step{Description: "enable and start the daemon", Command: append([]string{"systemctl"}, append(scope, "enable", "--now", o.UnitName+".service")...)},
	)
	if o.WithTimer {
		syncPath := filepath.Join(dir, o.UnitName+"-sync.service")
		timerPath := filepath.Join(dir, o.UnitName+"-sync.timer")
		plan.Steps = append(plan.Steps,
			Step{
				Description: "model-sync service definition", WriteFile: syncPath, Mode: 0o644,
				Content: fmt.Sprintf(syncUnit, o.BinaryPath, o.UnitName),
			},
			Step{
				Description: "model-sync timer definition", WriteFile: timerPath, Mode: 0o644,
				Content: fmt.Sprintf(syncTimer, "30min"),
			},
			Step{Description: "reload systemd", Command: append([]string{"systemctl"}, append(scope, "daemon-reload")...)},
			Step{Description: "enable and start the sync timer", Command: append([]string{"systemctl"}, append(scope, "enable", "--now", o.UnitName+"-sync.timer")...)},
		)
	}
	return plan, nil
}

func uninstallPlan(o Options) (Plan, error) {
	dir := unitDir(o.User)
	scope := []string{"--user"}
	if !o.User {
		scope = nil
	}
	plan := Plan{NeedsRoot: !o.User}
	plan.Steps = append(plan.Steps,
		Step{Description: "stop and disable the daemon", Command: append([]string{"systemctl"}, append(scope, "disable", "--now", o.UnitName+".service")...)},
		Step{Description: "stop and disable the sync timer", Command: append([]string{"systemctl"}, append(scope, "disable", "--now", o.UnitName+"-sync.timer")...)},
		Step{Description: "remove unit files", Command: []string{
			"rm", "-f",
			filepath.Join(dir, o.UnitName+".service"),
			filepath.Join(dir, o.UnitName+"-sync.service"),
			filepath.Join(dir, o.UnitName+"-sync.timer"),
		}},
		Step{Description: "reload systemd", Command: append([]string{"systemctl"}, append(scope, "daemon-reload")...)},
	)
	return plan, nil
}
