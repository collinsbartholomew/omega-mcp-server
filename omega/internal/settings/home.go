package settings

// home.go resolves the operator's home directory for every code path that
// needs it. The obvious form (read $HOME) is not enough: a system unit runs
// with an almost empty environment, so HOME is unset there, and Go's
// os.UserHomeDir only reads $HOME back, so both fail together. The passwd
// database is the last resort and always works, which is what lets a
// system-tied service find its own configuration and the client files it
// manages.

import (
	"errors"
	osuser "os/user"
	"strings"
)

// ResolveHome returns the home directory for the given environment lookup, in
// order of preference: the HOME variable, the platform answer (which on
// Windows reads %USERPROFILE% and does not need HOME), and finally the passwd
// database entry for the running user. It returns an error only when every
// source fails, which means no configuration can be located at all.
func ResolveHome(lookup func(string) string) (string, error) {
	if lookup == nil {
		lookup = func(string) string { return "" }
	}
	if home := strings.TrimSpace(lookup("HOME")); home != "" {
		return home, nil
	}
	if home := strings.TrimSpace(lookup("USERPROFILE")); home != "" {
		return home, nil
	}
	if home := strings.TrimSpace(passwdHome()); home != "" {
		return home, nil
	}
	return "", errors.New("$HOME is not defined and the passwd database has no home for this user")
}

// passwdHome asks the account database directly. It avoids os.UserHomeDir on
// purpose: that function only reads $HOME and reports an error when it is
// unset, while user.Current consults the system's own account records.
func passwdHome() string {
	current, err := osuser.Current()
	if err != nil {
		return ""
	}
	return current.HomeDir
}
