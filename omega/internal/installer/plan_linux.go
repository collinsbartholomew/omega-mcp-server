//go:build linux

package installer

import (
	"fmt"
	"os"
	"os/user"
	"path/filepath"
	"strings"
)

const serviceUnit = `[Unit]
Description=Omega auto-services (%s)
After=network-online.target

[Service]
Type=simple
ExecStart=%s run
Restart=always
RestartSec=5
# A system-tied service still belongs to the operator who installed it: the
# home, the configs and the client files it manages are that user's, so the
# daemon runs as them and never as root.
%s
# KillSignal/reload keep systemd from treating a normal exit as stopped
WatchdogSec=0
UMask=0077
Environment=OMEGA_PROBING_ENABLED=%s
SyslogIdentifier=%s
Environment=PATH=/usr/local/bin:/usr/bin:/bin
MemoryMax=512M
MemoryHigh=256M
TasksMax=64
# Sandboxing: the daemon only writes its own state and the client configs it
# manages, so everything else stays read-only and it gains no capabilities.
NoNewPrivileges=true
ProtectSystem=strict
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
%s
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

// unitIdentity binds a unit to the operator who installed it. A system unit
// starts with an almost empty environment, so without these lines the
// service cannot find the home directory, the settings file or the client
// configs it manages, and it exits before doing any work. A user-scope unit
// already runs as that user with the session environment, and systemd
// rejects User= there, so both units omit nothing by accident: the block is
// generated for the scope the install actually uses.
func unitIdentity(userScope bool, userName, userGroup, userHome string) string {
	if userScope {
		return ""
	}
	return fmt.Sprintf("User=%s\nGroup=%s\nEnvironment=HOME=%s\nEnvironment=XDG_CONFIG_HOME=%s\n",
		userName, userGroup, userHome, filepath.Join(userHome, ".config"))
}

func unitDir(user bool) string {
	if user {
		home, err := os.UserHomeDir()
		if err != nil || home == "" {
			home = os.Getenv("HOME")
		}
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
	// Under sudo the process home is /root, but the service must configure and
	// manage the installing operator's files: resolve their home and identity.
	userName, userHome, userGroup := invokingUser()
	if userHome == "" {
		return Plan{}, fmt.Errorf("resolve the installing user's home directory")
	}
	plan := Plan{NeedsRoot: !o.User}
	plan.Steps = append(plan.Steps,
		Step{
			Description: "systemd service definition", WriteFile: servicePath, Mode: 0o644,
			Content: fmt.Sprintf(serviceUnit, o.UnitName, o.BinaryPath, unitIdentity(o.User, userName, userGroup, userHome), probing, o.UnitName, userHome, userHome, userHome, target),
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
				Content: fmt.Sprintf(syncUnit, o.BinaryPath, unitIdentity(o.User, userName, userGroup, userHome), o.UnitName),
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

// invokingUser resolves the operator the service must run as: under sudo that
// is SUDO_USER, otherwise the current user. A system install manages that
// user's home (settings, client configs, session databases), so pointing the
// unit at root's home would leave it configuring the wrong machine.
func invokingUser() (name, home, group string) {
	if sudoUser := strings.TrimSpace(os.Getenv("SUDO_USER")); sudoUser != "" {
		if h := userHomeByName(sudoUser); h != "" {
			name, home = sudoUser, h
		}
	}
	if home == "" {
		home, _ = os.UserHomeDir()
		name = currentUserName()
	}
	if name == "" {
		name = "omega"
	}
	group = userGroupByName(name)
	return name, home, group
}

// userHomeByName resolves a user's home directory from the passwd database,
// so a system unit never falls back to the invoking process's own home.
func userHomeByName(name string) string {
	record, err := user.Lookup(name)
	if err != nil {
		return ""
	}
	return record.HomeDir
}

// userGroupByName resolves a user's primary group name.
func userGroupByName(name string) string {
	record, err := user.Lookup(name)
	if err != nil {
		return name
	}
	group, err := user.LookupGroup(record.Gid)
	if err != nil || group == nil {
		return name
	}
	return group.Name
}

// currentUserName is the login name of the invoking user.
func currentUserName() string {
	if record, err := user.Current(); err == nil && record.Username != "" {
		return record.Username
	}
	return ""
}
