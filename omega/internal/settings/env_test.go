package settings

import (
	"strings"
	"testing"
)

func TestBridgeAllowAnonymousEnvOverride(t *testing.T) {
	s := Defaults(t.TempDir())
	s.Bridge.Enabled = true
	if err := applyEnv(&s, func(key string) string {
		if key == "OMEGA_BRIDGE_ALLOW_ANONYMOUS" {
			return "true"
		}
		return ""
	}); err != nil {
		t.Fatalf("applyEnv: %v", err)
	}
	if !s.Bridge.AllowAnonymous {
		t.Fatal("OMEGA_BRIDGE_ALLOW_ANONYMOUS=true did not set bridge.allow_anonymous")
	}
}

func TestBridgeAllowAnonymousEnvWithPinnedTokenRejected(t *testing.T) {
	s := Defaults(t.TempDir())
	s.Bridge.Enabled = true
	s.Bridge.AuthToken = "tok"
	if err := applyEnv(&s, func(key string) string {
		if key == "OMEGA_BRIDGE_ALLOW_ANONYMOUS" {
			return "true"
		}
		return ""
	}); err != nil {
		t.Fatalf("applyEnv: %v", err)
	}
	if err := s.Validate(); err == nil {
		t.Fatal("allow_anonymous with a pinned auth token via env was accepted")
	} else if !strings.Contains(err.Error(), "bridge.allow_anonymous") {
		t.Errorf("validation error does not name allow_anonymous: %v", err)
	}
}
