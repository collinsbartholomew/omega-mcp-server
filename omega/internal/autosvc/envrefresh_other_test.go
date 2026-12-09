//go:build !windows

package autosvc

import "testing"

// The unix seam is a no-op by design: the shell rc block is the launch surface
// there, and the platform file must not silently write the process
// environment of a running tool. This pins that contract.
func TestWriteUserEnvVarIsNoOpOffWindows(t *testing.T) {
	if err := writeUserEnvVar("OMEGA_BRIDGE_AUTH_TOKEN", "token"); err != nil {
		t.Errorf("writeUserEnvVar = %v, want nil off Windows", err)
	}
}
