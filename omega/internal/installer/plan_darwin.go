//go:build darwin

package installer

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

// launchdPlist is the daemon job. A system LaunchDaemon carries UserName so
// it runs as the installing operator, never as root; a LaunchAgent already
// runs as that user and must not carry the key. Both carry the environment
// launchd does not give them, which is the same identity problem the Linux
// unit solves with Environment=HOME= lines.
const launchdPlist = `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>%s</string>
  <key>ProgramArguments</key>
  <array><string>%s</string><string>run</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
%s  <key>StandardOutPath</key><string>%s/%s.log</string>
  <key>StandardErrorPath</key><string>%s/%s.err</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>HOME</key><string>%s</string>
    <key>XDG_CONFIG_HOME</key><string>%s/.config</string>
    <key>OMEGA_PROBING_ENABLED</key><string>false</string>
  </dict>
</dict>
</plist>
`

// syncPlist is the periodic probing pass. Its environment matters most of all:
// without HOME it cannot find the settings file and exits before doing any
// work, which freezes every client's model list exactly the way the Linux
// sync unit used to.
const syncPlist = `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>%s-sync</string>
  <key>ProgramArguments</key>
  <array><string>%s</string><string>once</string></array>
  <key>RunAtLoad</key><true/>
  <key>StartInterval</key><integer>1800</integer>
  <key>StandardOutPath</key><string>%s/%s-sync.log</string>
  <key>StandardErrorPath</key><string>%s/%s-sync.err</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>HOME</key><string>%s</string>
    <key>XDG_CONFIG_HOME</key><string>%s/.config</string>
    <key>OMEGA_PROBING_ENABLED</key><string>true</string>
  </dict>
</dict>
</plist>
`

func xmlEscape(value string) string {
	value = strings.ReplaceAll(value, "&", "&"+"amp;")
	value = strings.ReplaceAll(value, "<", "&"+"lt;")
	value = strings.ReplaceAll(value, ">", "&"+"gt;")
	return value
}

func plistDir(user bool) string {
	if user {
		home, _ := os.UserHomeDir()
		return filepath.Join(home, "Library", "LaunchAgents")
	}
	return "/Library/LaunchDaemons"
}

func domain(user bool) string {
	if user {
		return fmt.Sprintf("gui/%d", os.Getuid())
	}
	return "system"
}

// logDir is where the jobs write their logs: /var/log for a system daemon
// (root owns it), and the operator's own Library/Logs for a per-user agent,
// which cannot write to /var/log.
func logDir(user bool, home string) string {
	if user {
		return filepath.Join(home, "Library", "Logs")
	}
	return "/var/log"
}

func installPlan(o Options) (Plan, error) {
	dir := plistDir(o.User)
	label := "dev.omega." + o.UnitName
	plistPath := filepath.Join(dir, label+".plist")
	plan := Plan{NeedsRoot: !o.User}

	userName, userHome := invokingOperator()
	if userHome == "" {
		return Plan{}, fmt.Errorf("resolve the installing user's home directory")
	}
	if !o.User && userName == "" {
		return Plan{}, fmt.Errorf("resolve the installing user's name for the system daemon")
	}
	userNameLine := ""
	if !o.User {
		userNameLine = "  <key>UserName</key><string>" + xmlEscape(userName) + "</string>\n"
	}
	logs := logDir(o.User, userHome)

	plan.Steps = append(plan.Steps,
		Step{
			Description: "launchd daemon definition", WriteFile: plistPath, Mode: 0o644,
			Content: fmt.Sprintf(launchdPlist, label, xmlEscape(o.BinaryPath), userNameLine,
				logs, o.UnitName, logs, o.UnitName, xmlEscape(userHome), xmlEscape(filepath.Join(userHome, ".config"))),
		},
		Step{Description: "load the daemon", Command: []string{"launchctl", "bootstrap", domain(o.User), plistPath}},
	)
	if o.WithTimer {
		syncLabel := label + "-sync"
		syncPath := filepath.Join(dir, syncLabel+".plist")
		plan.Steps = append(plan.Steps,
			Step{
				Description: "model-sync launchd definition", WriteFile: syncPath, Mode: 0o644,
				Content: fmt.Sprintf(syncPlist, syncLabel, xmlEscape(o.BinaryPath),
					logs, o.UnitName, logs, o.UnitName, xmlEscape(userHome), xmlEscape(filepath.Join(userHome, ".config"))),
			},
			Step{Description: "load the sync job", Command: []string{"launchctl", "bootstrap", domain(o.User), syncPath}},
		)
	}
	return plan, nil
}

func uninstallPlan(o Options) (Plan, error) {
	dir := plistDir(o.User)
	label := "dev.omega." + o.UnitName
	plan := Plan{NeedsRoot: !o.User}
	plan.Steps = append(plan.Steps,
		Step{Description: "unload the daemon", Command: []string{"launchctl", "bootout", domain(o.User) + "/" + label}},
		Step{Description: "remove plist files", Command: []string{
			"rm", "-f",
			filepath.Join(dir, label+".plist"), filepath.Join(dir, label+"-sync.plist"),
		}},
	)
	return plan, nil
}
