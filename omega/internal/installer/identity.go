package installer

// identity.go resolves the operator a system service belongs to, the same way
// on every platform. The Linux unit does it with User=/HOME= lines, the macOS
// plist with EnvironmentVariables, and the Windows service with its registry
// Environment value; what each of them needs first is the same answer: which
// user is installing, and where their home is.
//
// Under sudo (or an elevated setup) the process user is root or
// Administrator, but the service belongs to the operator who invoked it, so
// SUDO_USER is consulted first.

import (
	"os"
	osuser "os/user"
	"strings"
)

// envLookup reads the process environment. It is a variable so tests can
// point the installer at a different environment without touching the process.
var envLookup = os.Getenv

// invokingOperator returns the installing operator's name and home. The home
// can be empty on a machine where no source knows it; callers turn that into
// an explicit error rather than guessing.
func invokingOperator() (name, home string) {
	if sudoUser := strings.TrimSpace(envLookup("SUDO_USER")); sudoUser != "" {
		if u, err := osuser.Lookup(sudoUser); err == nil && u.HomeDir != "" {
			return sudoUser, u.HomeDir
		}
	}
	if u, err := osuser.Current(); err == nil && u.HomeDir != "" {
		return u.Username, u.HomeDir
	}
	if h := strings.TrimSpace(envLookup("HOME")); h != "" {
		return "", h
	}
	return "", strings.TrimSpace(envLookup("USERPROFILE"))
}
