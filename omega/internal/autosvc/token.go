package autosvc

import (
	"io"
	"log/slog"
	"os"
	"strings"
)

// The token command prints the credential a client config references so that
// config never embeds it. It exists because Codex dropped its `chat` wire API
// and only speaks the Responses API, which chat-only families such as NVIDIA
// NIM do not expose; the Omega bridge translates Responses to each family's
// native shape.
//
// Two credentials exist, and which one a client needs depends on where the
// client is pointed:
//
//	omega-auto-services token --provider nvidia1   # one account's own key,
//	                                              # for clients pointed directly
//	                                              # at the family endpoint
//	omega-auto-services token --bridge              # the bridge's auth token,
//	                                              # for clients pointed at the
//	                                              # bridge (Codex with NVIDIA)
const (
	tokenCommandName   = "token"
	tokenCommandFlag   = "--provider"
	tokenCommandBridge = "--bridge"
	// tokenCommandSelf is the absolute-path fallback a client config uses when
	// the binary is not on its PATH.
	tokenCommandSelf = "omega-auto-services"
)

// findProvider resolves an account id exactly as the writers name it, so
// "nvidia1" or the bare "tokenharbor" both work.
func findProvider(providers []Provider, id string) (Provider, bool) {
	for _, provider := range providers {
		if provider.ID == id {
			return provider, true
		}
	}
	return Provider{}, false
}

// runTokenCommand implements the token command. With --provider it prints
// that account's own key; with --bridge (or no flag) it prints the bridge
// auth token. Only the credential is ever written to stdout; warnings go to
// stderr and are dropped by the client's capture.
func runTokenCommand(args []string) int {
	provider := ""
	bridge := false
	for i := 0; i < len(args); i++ {
		switch {
		case args[i] == tokenCommandFlag && i+1 < len(args):
			provider = strings.TrimSpace(args[i+1])
			i++
		case strings.HasPrefix(args[i], tokenCommandFlag+"="):
			provider = strings.TrimSpace(strings.TrimPrefix(args[i], tokenCommandFlag+"="))
		case args[i] == tokenCommandBridge:
			bridge = true
		}
	}
	cfg, err := DefaultConfig()
	if err != nil {
		os.Stderr.WriteString("configuration error: " + err.Error() + "\n")
		return 2
	}
	if err := cfg.Validate(); err != nil {
		os.Stderr.WriteString("configuration validation failed: " + err.Error() + "\n")
		return 2
	}
	if provider == "" || bridge {
		// Bridge-pointed client: the bridge authenticates it with this one
		// credential and selects the upstream account itself.
		if cfg.BridgeToken == "" {
			os.Stderr.WriteString("bridge auth token is not configured; set bridge.auth_token in the settings file or OMEGA_BRIDGE_AUTH_TOKEN\n")
			return 1
		}
		os.Stdout.WriteString(cfg.BridgeToken + "\n")
		return 0
	}
	// Direct-pointed client: print exactly that account's own key.
	account, ok := findProvider(cfg.Providers, provider)
	if !ok {
		os.Stderr.WriteString("unknown provider: " + provider + "\n")
		return 1
	}
	// The client captures stdout, so warnings are simply dropped here.
	key, err := loadProviderKey(account, slog.New(slog.NewTextHandler(io.Discard, nil)))
	if err != nil {
		os.Stderr.WriteString(err.Error() + "\n")
		return 1
	}
	os.Stdout.WriteString(key + "\n")
	return 0
}
