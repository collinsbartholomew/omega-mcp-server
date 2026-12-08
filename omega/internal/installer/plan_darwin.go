//go:build darwin

package installer

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

const launchdPlist = `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>%s</string>
  <key>ProgramArguments</key>
  <array><string>%s</string><string>run</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardOutPath</key><string>/var/log/%s.log</string>
  <key>StandardErrorPath</key><string>/var/log/%s.err</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>HOME</key><string>%s</string>
    <key>OMEGA_PROBING_ENABLED</key><string>false</string>
  </dict>
</dict>
</plist>
`

const syncPlist = `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>%s-sync</string>
  <key>ProgramArguments</key>
  <array><string>%s</string><string>once</string></array>
  <key>RunAtLoad</key><true/>
  <key>StartInterval</key><integer>1800</integer>
</dict>
</plist>
`

// daemonHome is the HOME the daemon must run with: launchd starts an agent
// with an almost empty environment, so without it the settings file and the
// ~/.zshrc accounts would not resolve.
func daemonHome() string {
	if home, err := os.UserHomeDir(); err == nil {
		return home
	}
	return "/tmp"
}

func xmlEscape(value string) string {
	replacer := strings.NewReplacer("&", "&amp;", "<", "&lt;", ">", "&gt;")
	return replacer.Replace(value)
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

func installPlan(o Options) (Plan, error) {
	dir := plistDir(o.User)
	label := "dev.omega." + o.UnitName
	plistPath := filepath.Join(dir, label+".plist")
	plan := Plan{NeedsRoot: !o.User}
	plan.Steps = append(plan.Steps,
		Step{
			Description: "launchd daemon definition", WriteFile: plistPath, Mode: 0o644,
			Content: fmt.Sprintf(launchdPlist, label, xmlEscape(o.BinaryPath), o.UnitName, o.UnitName, xmlEscape(daemonHome())),
		},
		Step{Description: "load the daemon", Command: []string{"launchctl", "bootstrap", domain(o.User), plistPath}},
	)
	if o.WithTimer {
		syncLabel := label + "-sync"
		syncPath := filepath.Join(dir, syncLabel+".plist")
		plan.Steps = append(plan.Steps,
			Step{
				Description: "model-sync launchd definition", WriteFile: syncPath, Mode: 0o644,
				Content: fmt.Sprintf(syncPlist, label, xmlEscape(o.BinaryPath)),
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
