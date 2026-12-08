package settings

import "testing"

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
