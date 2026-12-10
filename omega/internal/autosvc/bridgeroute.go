package autosvc

import (
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"sort"
	"strings"

	"omega/internal/settings"
)

// bridgeroute.go decides whether a client talks to the providers directly or
// through the local bridge, and derives the bridge's URL and model list.
//
// The default is the bridge, and it is the only mode that works for a client
// launched outside the shell: one endpoint, one credential, and every account
// key stays on the daemon side of the bridge, which rotates them on limit
// reached. A direct client needs a provider key in its own environment, which
// a GUI launch never has — the 401 "No API key was sent" failures that made
// this default change.

// clientUsesBridge reports whether a client routes through the bridge. Every
// value except an explicit "direct" means bridge, so an unset Rotation (the
// common case) gets the mode that works everywhere.
func clientUsesBridge(rotation string) bool {
	return !strings.EqualFold(strings.TrimSpace(rotation), "direct")
}

// bridgeBaseURL is the endpoint a bridge-pointed client is configured with,
// including the /v1 path the OpenAI-compatible surfaces live under.
func bridgeBaseURL(cfg Config) string {
	bind := strings.TrimSpace(cfg.BridgeBind)
	if bind == "" {
		bind = "127.0.0.1"
	}
	port := cfg.BridgePort
	if port == 0 {
		port = 8091
	}
	host := bind
	switch host {
	case "0.0.0.0", "::", "[::]":
		// A wildcard bind is not a reachable address; loopback is.
		host = "127.0.0.1"
	}
	return fmt.Sprintf("http://%s:%d/v1", host, port)
}

// bridgeProviderName is the single provider id every bridge-pointed client
// registers. One entry serves every family: the model ids carry the family.
const bridgeProviderName = "omega"

// qualifyModel prefixes a model id with its family exactly once. NVIDIA's own
// ids carry an org segment ("nvidia/ising-calibration-1.5-31b"), so a naive
// prefix produced ids like "nvidia/nvidia/..."; a client cannot route those.
func qualifyModel(family, model string) string {
	model = strings.TrimPrefix(model, family+"/")
	if model == "" {
		return family + "/"
	}
	return family + "/" + model
}

// bridgeFamilyModels lists the models the bridge serves for one family, built
// from the daemon's own allowlists so writing a client config needs no network
// call. The bridge qualifies every id with the family name (an account id with
// its trailing digits stripped), which is exactly how a client must ask for it.
func bridgeFamilyModels(cfg Config) (map[string][]string, error) {
	families := map[string][]string{}
	seen := map[string]map[string]bool{}
	for _, provider := range cfg.Providers {
		family := strings.ToLower(strings.TrimSuffix(provider.ID, digitsOf(provider.ID)))
		entries, err := parseRCEntries(filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc"), provider.ID)
		if err != nil {
			if errors.Is(err, os.ErrNotExist) {
				continue
			}
			return nil, err
		}
		if seen[family] == nil {
			seen[family] = map[string]bool{}
		}
		for _, entry := range entries {
			id := qualifyModel(family, entry.ID)
			if seen[family][id] {
				continue
			}
			seen[family][id] = true
			families[family] = append(families[family], entry.ID)
		}
	}
	return families, nil
}

// bridgeModelIDs is the flat, sorted list of family-qualified ids the bridge
// serves, in the order a client's model picker shows them.
func bridgeModelIDs(cfg Config) ([]string, error) {
	families, err := bridgeFamilyModels(cfg)
	if err != nil {
		return nil, err
	}
	var ids []string
	for family, models := range families {
		for _, model := range models {
			ids = append(ids, family+"/"+model)
		}
	}
	sort.Strings(ids)
	return ids, nil
}

// bridgeTokenCommand is the command that prints the bridge's auth token, by
// absolute path so a client resolves it from any working directory.
func bridgeTokenCommand() string {
	if exe, err := os.Executable(); err == nil && exe != "" {
		return exe + " " + tokenCommandName + " " + tokenCommandBridge
	}
	return tokenCommandSelf + " " + tokenCommandName + " " + tokenCommandBridge
}

// bridgeTokenReference is the credential a bridge-pointed client config carries.
// Clients that expand shell (crushrc) get a command substitution with an env
// fast path; JSON/YAML clients reference the variable the daemon also writes
// into their companion dotenv/settings file.
func bridgeTokenReference() string {
	return "${OMEGA_BRIDGE_AUTH_TOKEN:-$(" + bridgeTokenCommand() + ")}"
}

// bridgeModelEntries is the deduplicated bridge model list with the flags a
// client's picker needs, ordered by id. The first account that serves a model
// wins, exactly as the bridge's catalog dedupes by id.
func bridgeModelEntries(cfg Config) ([]rcModelEntry, error) {
	var out []rcModelEntry
	seen := map[string]bool{}
	for _, provider := range cfg.Providers {
		family := strings.ToLower(strings.TrimSuffix(provider.ID, digitsOf(provider.ID)))
		entries, err := parseRCEntries(filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc"), provider.ID)
		if err != nil {
			if errors.Is(err, os.ErrNotExist) {
				continue
			}
			return nil, err
		}
		for _, entry := range entries {
			id := qualifyModel(family, entry.ID)
			if seen[id] {
				continue
			}
			seen[id] = true
			entry.ID = id
			out = append(out, entry)
		}
	}
	sort.Slice(out, func(i, j int) bool { return out[i].ID < out[j].ID })
	return out, nil
}

// withDirectRotation returns a copy of the configuration whose every client is
// set to direct routing. It exists so a bridge-pointed writer can fall back to
// the direct blocks (a client with no bridge credential is worse off than one
// pointed straight at its family) without recursing.
func (c Config) withDirectRotation() Config {
	out := c
	out.Clients.Crush.Rotation = "direct"
	out.Clients.Codex.Rotation = "direct"
	out.Clients.Hermes.Rotation = "direct"
	out.Clients.Antigravity.Rotation = "direct"
	out.Clients.Goose.Rotation = "direct"
	out.Clients.DeepAICode.Rotation = "direct"
	out.ZedRotation = "direct"
	return out
}

// withDirectZedRotation returns a copy whose Zed routing is direct. Zed's
// target lives outside the Clients block, so it needs its own fallback.
func (c Config) withDirectZedRotation() Config {
	out := c
	out.ZedRotation = "direct"
	return out
}

// bridgeCredentialVar is the environment variable that carries the bridge's
// auth token to the clients that resolve credentials from their environment
// (goose's api_key_env). The daemon exports it in the shell rc files so a
// client launched from a terminal resolves it the ordinary way.
const bridgeCredentialVar = "OMEGA_BRIDGE_AUTH_TOKEN"

// ensureBridgeCredentialExport writes the bridge token into the user's shell
// rc files inside a marked block, so every client that reads an environment
// variable (goose's api_key_env) finds it. The block is idempotent: the rc
// files are read as text, the block is replaced in place, and nothing else in
// the file is touched. A file that does not exist is skipped.
func ensureBridgeCredentialExport(cfg Config, logger *slog.Logger) error {
	if strings.TrimSpace(cfg.BridgeToken) == "" {
		return nil
	}
	home, err := os.UserHomeDir()
	if err != nil || home == "" {
		home = os.Getenv("HOME")
	}
	if home == "" {
		return errors.New("no home directory to export the bridge credential into")
	}
	block := shellExportBegin + "\nexport " + bridgeCredentialVar + "=" + shellQuote(cfg.BridgeToken) + "\n" + shellExportEnd + "\n"
	for _, name := range []string{".zshrc", ".bashrc", ".profile"} {
		path := filepath.Join(home, name)
		data, err := os.ReadFile(path)
		if err != nil {
			if errors.Is(err, os.ErrNotExist) {
				continue
			}
			return err
		}
		content := string(data)
		updated := replaceDelimitedBlock(content, shellExportBegin, shellExportEnd, block)
		if updated == content {
			continue
		}
		if err := backupAndWrite(path, []byte(updated), logger); err != nil {
			return err
		}
		logger.Info("bridge credential exported", "path", path)
	}
	return nil
}

const (
	shellExportBegin = "# >>> omega bridge credential (do not edit this block) >>>"
	shellExportEnd   = "# <<< omega bridge credential <<<"
)

// runEnvRefreshCommand re-exports every managed credential for the current
// user: the bridge token the clients authenticate with, plus every key the
// operator registered. It is the explicit form of what the daemon does on
// every start, for the case where the shell rc files were reset (a new shell
// profile, a machine re-image) and the variables have to come back without
// waiting for the daemon.
func runEnvRefreshCommand(logger *slog.Logger) int {
	cfg, err := DefaultConfig()
	if err != nil {
		logger.Error("configuration error", "error", err)
		return 2
	}
	if err := refreshManagedCredentials(cfg, logger); err != nil {
		logger.Error("env refresh failed", "error", err)
		return 1
	}
	return 0
}

// refreshManagedCredentials writes the bridge token and every registered key
// into the machine-local keys file the discovery reads, then exports them into
// the environment a shell launch inherits.
func refreshManagedCredentials(cfg Config, logger *slog.Logger) error {
	settingsObj, err := settings.Load(cfg.SettingsPath, defaultLookup())
	if err != nil {
		return err
	}
	keys := map[string]string{}
	if token := strings.TrimSpace(cfg.BridgeToken); token != "" {
		keys[bridgeCredentialVar] = token
	}
	path := strings.TrimSpace(settingsObj.Providers.KeysFile)
	if path != "" {
		registered, err := readRegisteredKeys(path)
		if err != nil && !os.IsNotExist(err) {
			return err
		}
		for name, value := range registered {
			keys[name] = value
		}
	}
	if len(keys) == 0 {
		logger.Info("no managed credentials to export")
		return nil
	}
	if err := exportCredentials(cfg, keys, logger); err != nil {
		return err
	}
	logger.Info("credentials exported", "count", len(keys))
	return nil
}

// exportCredentials writes the credential variables where a launch inherits
// them: the shell rc files on unix (the managed block), the per-user
// environment on Windows.
func exportCredentials(cfg Config, keys map[string]string, logger *slog.Logger) error {
	return exportCredentialsUnix(cfg, keys, logger)
}

// exportCredentialsUnix writes the credentials into the shell rc files inside
// the same managed block ensureBridgeCredentialExport uses, so a refresh and
// a daemon start write identical content. A file that does not exist is
// skipped rather than created: the operator chose their rc files.
func exportCredentialsUnix(cfg Config, keys map[string]string, logger *slog.Logger) error {
	home, err := os.UserHomeDir()
	if err != nil || home == "" {
		home = os.Getenv("HOME")
	}
	if home == "" {
		return errors.New("no home directory to export credentials into")
	}
	names := make([]string, 0, len(keys))
	for name := range keys {
		names = append(names, name)
	}
	sort.Strings(names)
	for _, name := range names {
		// On Windows the per-user environment is the launch surface; on unix the
		// rc block below is. Both are written so either surface resolves.
		if err := writeUserEnvVar(name, keys[name]); err != nil {
			return err
		}
	}
	var block strings.Builder
	block.WriteString(shellExportBegin + "\n")
	for _, name := range names {
		block.WriteString("export " + name + "=" + shellQuote(keys[name]) + "\n")
	}
	block.WriteString(shellExportEnd + "\n")
	for _, name := range []string{".zshrc", ".bashrc", ".profile"} {
		path := filepath.Join(home, name)
		data, err := os.ReadFile(path)
		if err != nil {
			if os.IsNotExist(err) {
				continue
			}
			return err
		}
		content := string(data)
		updated := replaceDelimitedBlock(content, shellExportBegin, shellExportEnd, block.String())
		if updated == content {
			continue
		}
		if err := backupAndWrite(path, []byte(updated), logger); err != nil {
			return err
		}
		logger.Info("credentials exported", "path", path)
	}
	return nil
}
