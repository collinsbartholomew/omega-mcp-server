//go:build !windows

package autosvc

// writeUserEnvVar is the platform seam for persisting a credential where a
// launch inherits it. On unix the shell rc files already do that (the managed
// block in exportCredentialsUnix), so nothing writes the process environment
// itself: the operator's own shell is the environment.
func writeUserEnvVar(name, value string) error {
	_ = name
	_ = value
	return nil
}
