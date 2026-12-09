package settings

import (
	"os"
	"testing"
)

func TestResolveHomePrefersTheEnvironment(t *testing.T) {
	got, err := ResolveHome(func(string) string { return "/from/env" })
	if err != nil || got != "/from/env" {
		t.Fatalf("ResolveHome = %q, %v; want /from/env", got, err)
	}
}

// A system unit exports no HOME, and os.UserHomeDir only reads HOME, so the
// account database is the only remaining source. This is what lets the
// daemon and the periodic sync pass find their settings under systemd.
func TestResolveHomeFallsBackToTheAccountDatabase(t *testing.T) {
	want := passwdHome()
	if want == "" {
		t.Skip("no account database on this machine")
	}
	t.Setenv("HOME", "")
	t.Setenv("USERPROFILE", "")
	got, err := ResolveHome(os.Getenv)
	if err != nil {
		t.Fatalf("ResolveHome without HOME: %v", err)
	}
	if got != want {
		t.Errorf("ResolveHome = %q, want %q", got, want)
	}
}

func TestResolveHomeErrorsWhenNothingKnowsTheHome(t *testing.T) {
	if _, err := ResolveHome(func(string) string { return "" }); err == nil && passwdHome() == "" {
		t.Error("expected an error when no source knows the home")
	}
}
