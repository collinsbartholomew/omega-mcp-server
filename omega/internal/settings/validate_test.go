package settings

import (
	"strings"
	"testing"
)

func TestBridgeAnonymousRequiresLoopback(t *testing.T) {
	open := func(bind string) Settings {
		s := Defaults(t.TempDir())
		s.Bridge.Enabled = true
		s.Bridge.AllowAnonymous = true
		s.Bridge.Bind = bind
		return s
	}
	if err := open("127.0.0.1").Validate(); err != nil {
		t.Fatalf("loopback anonymous bridge rejected: %v", err)
	}
	if err := open("0.0.0.0").Validate(); err == nil {
		t.Fatal("anonymous bridge on a public bind was accepted")
	}
	s := Defaults(t.TempDir())
	s.Bridge.Enabled = true
	if err := s.Validate(); err == nil {
		t.Fatal("bridge without a token was accepted")
	}
}

func TestBridgeAnonymousForbidsAPinnedToken(t *testing.T) {
	s := Defaults(t.TempDir())
	s.Bridge.Enabled = true
	s.Bridge.AllowAnonymous = true
	s.Bridge.AuthToken = "tok"
	s.Bridge.Bind = "127.0.0.1"
	if err := s.Validate(); err == nil {
		t.Fatal("anonymous bridge with a pinned token was accepted")
	} else if !strings.Contains(err.Error(), "bridge.allow_anonymous") {
		t.Errorf("validation error does not name allow_anonymous: %v", err)
	}
	// Opening the bridge with no token on loopback is still fine.
	s.Bridge.AuthToken = ""
	if err := s.Validate(); err != nil {
		t.Fatalf("anonymous loopback bridge without a token rejected: %v", err)
	}
}
