package autosvc

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"sort"
	"strings"

	yaml "gopkg.in/yaml.v3"

	"omega/internal/settings"
)

// goose.go owns goose's declarative custom providers. goose reads one JSON file
// per provider from ~/.config/goose/custom_providers/<id>.json (%APPDATA%\Block
// \goose\config\custom_providers on Windows) and resolves the credential through
// its auth contract. goose's DeclarativeProviderConfig has NO literal-key field:
// api_key_env names an environment variable that goose resolves in its own
// process, and auth.command runs a command that prints the key to stdout.
// A GUI-launched goose inherits none of the shell's exports, so the file uses
// auth.command pointing at this tool's `token --provider <id>` command, which
// reads the key from wherever the operator keeps it. goose rejects a file that
// sets both "api_key_env" and "auth.command" ("mutually exclusive"), so exactly
// one is emitted — and a literal key in the file is not a shape goose reads at
// all, which is why it used to send requests with no Authorization header.
//
// The schema is goose's DeclarativeProviderConfig / ModelInfo / AuthConfig
// (verified against goose 1.57.0): name, engine, display_name, description,
// auth{command, timeout_seconds}, base_url, models[{name, context_limit, ...}],
// plus optional supports_streaming / requires_auth. DeclarativeProviderConfig
// does not deny unknown fields, but ModelInfo declares context_limit as
// Option<usize>, so a wrongly typed context_limit would fail the whole file: it
// is emitted only when the allowlist actually knows it. Nothing else is
// invented.
const (
	// gooseManagedKind is the managed-id ledger key for the provider files this
	// tool created.
	gooseManagedKind = "goose"
)

// gooseProvider is the subset of the declarative provider schema written here.
// Every field is explicit so the emitted key order is stable (encoding/json
// sorts map keys, but struct fields follow the declaration order, which keeps
// the file readable and the writer byte-for-byte idempotent).
type gooseProvider struct {
	Name        string `json:"name"`
	Engine      string `json:"engine"`
	DisplayName string `json:"display_name"`
	Description string `json:"description,omitempty"`
	// APIKeyEnv names the environment variable holding the credential. goose
	// resolves it in its own process, which is why the daemon exports it in
	// the shell rc files goose launches from (ensureBridgeCredentialExport).
	APIKeyEnv      string            `json:"api_key_env"`
	BaseURL        string            `json:"base_url"`
	Models         []gooseModel      `json:"models"`
	Headers        map[string]string `json:"headers,omitempty"`
	SupportsStream bool              `json:"supports_streaming"`
	RequiresAuth   bool              `json:"requires_auth"`
}

// gooseModel is one entry of goose's model list. resolved_model is left out on
// purpose: goose forwards `name` upstream unless a provider needs a different
// wire id, and a wrong resolved_model is worse than none.
type gooseModel struct {
	Name           string `json:"name"`
	ContextLimit   int    `json:"context_limit,omitempty"`
	SupportsVision bool   `json:"supports_vision,omitempty"`
	Reasoning      bool   `json:"reasoning,omitempty"`
}

// WriteGooseConfig writes one declarative provider file per account and removes
// the files of accounts that no longer exist. It is merge-only in the sense
// that it never touches a file it did not create: only ids recorded in the
// managed ledger are pruned.
func WriteGooseConfig(cfg Config, logger *slog.Logger) error {
	target := cfg.Clients.Goose
	if !target.Enabled || !clientInstalled(target.Dir, target.OnlyIfInstalled) {
		return nil
	}
	if strings.TrimSpace(target.Dir) == "" {
		return errors.New("goose custom_providers dir is not configured")
	}
	if err := validateProviderEnvNames(cfg); err != nil {
		return err
	}
	providers := append([]Provider(nil), cfg.Providers...)
	sort.Slice(providers, func(i, j int) bool { return providers[i].ID < providers[j].ID })

	// Bridge mode (the default) registers one provider that points at the
	// local bridge: goose needs a single credential, every family is served by
	// one endpoint, and the per-account files this writer used to emit are
	// pruned below. A direct-mode client keeps the per-account files.
	if clientUsesBridge(target.Rotation) {
		return writeGooseBridge(cfg, target, logger)
	}

	managed := loadManagedClientIDs(cfg, gooseManagedKind)
	written := make([]string, 0, len(providers))
	for _, provider := range providers {
		baseURL := providerBaseURL(provider, "")
		if provider.KeyVar == "" || baseURL == "" {
			continue
		}
		models, err := gooseModels(filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc"), provider.ID)
		if err != nil {
			return err
		}
		if len(models) == 0 {
			// An empty allowlist means the account is not usable yet; leaving
			// the previous file in place is better than publishing a provider
			// with no models.
			logger.Warn("goose provider skipped: no models in the allowlist", "provider", provider.ID)
			continue
		}
		doc := gooseProvider{
			Name:           provider.ID,
			Engine:         "openai",
			DisplayName:    gooseDisplayName(provider),
			Description:    "Managed by omega-auto-services; edits are overwritten on the next sync.",
			APIKeyEnv:      provider.KeyVar,
			BaseURL:        baseURL,
			Models:         models,
			SupportsStream: true,
			RequiresAuth:   true,
		}
		encoded, err := json.MarshalIndent(doc, "", "  ")
		if err != nil {
			return err
		}
		encoded = append(encoded, '\n')
		path := gooseProviderPath(target.Dir, provider.ID)
		if err := backupAndWrite(path, encoded, logger); err != nil {
			return err
		}
		written = append(written, provider.ID)
	}

	// Prune the files of accounts that disappeared from the environment.
	for _, id := range managed {
		if containsString(written, id) {
			continue
		}
		path := gooseProviderPath(target.Dir, id)
		if err := os.Remove(path); err != nil && !errors.Is(err, os.ErrNotExist) {
			return err
		}
		logger.Info("goose provider removed", "path", path)
	}
	// goose refuses to start a session without an active provider, so a
	// machine with no default account still gets one: the first account this
	// pass wrote. Without it a fresh install has provider files goose never
	// reads.
	account := strings.TrimSpace(cfg.Agents.DefaultAccount)
	if !containsString(written, account) {
		if len(written) > 0 {
			account = written[0]
		}
	}
	if account != "" {
		model := strings.TrimSpace(cfg.Agents.DefaultModel)
		if model == "" {
			// The same allowlist-derived default the bridge mode uses, in the
			// account-qualified form a direct provider serves.
			model = gooseDirectModel(cfg, account)
		}
		if err := writeGooseActive(cfg, target, account, model, logger); err != nil {
			return err
		}
	}
	return saveManagedClientIDs(cfg, gooseManagedKind, written)
}

// gooseConfigPath is goose's own config.yaml, the file whose sibling folder is
// the custom_providers directory this writer owns.
func gooseConfigPath(dir string) string {
	return filepath.Join(filepath.Dir(filepath.Clean(dir)), "config.yaml")
}

// writeGooseActive points goose's own config.yaml at the chosen account and
// model. Installing declarative provider files is not enough on its own: goose
// only routes a turn through one when active_provider names it. Only the two
// keys (and the account's enabled/configured flags) are touched, so comments
// and key order in the surrounding file survive, and the file is backed up
// before it is replaced.
func writeGooseActive(cfg Config, target settings.GooseTarget, account, model string, logger *slog.Logger) error {
	path := gooseConfigPath(target.Dir)
	raw, err := os.ReadFile(path)
	if err != nil {
		if !errors.Is(err, os.ErrNotExist) {
			return err
		}
		// A machine that has never run goose has no config.yaml, and goose
		// refuses to start a session without an active provider: create the
		// minimal document rather than leaving the client unusable. The
		// extensions block goose itself maintains is left to goose.
		if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
			return err
		}
		seed := "active_provider: " + account + "\nproviders:\n  " + account + ":\n    enabled: true\n    configured: true\n"
		if model != "" {
			seed += "    model: " + model + "\n"
		}
		return atomicWrite(path, []byte(seed), 0o600)
	}
	var doc yaml.Node
	if err := yaml.Unmarshal(raw, &doc); err != nil {
		return fmt.Errorf("goose config.yaml is not valid YAML: %w", err)
	}
	root := documentMapping(&doc)
	if root == nil {
		logger.Warn("goose config.yaml has no mapping root; skipping active provider update", "path", path)
		return nil
	}
	setMappingScalar(root, "active_provider", account, "")
	entry := ensureMappingNode(ensureMappingNode(root, "providers"), account)
	setMappingScalar(entry, "enabled", "true", "!!bool")
	setMappingScalar(entry, "configured", "true", "!!bool")
	if model != "" {
		setMappingScalar(entry, "model", model, "")
	}
	var buf bytes.Buffer
	encoder := yaml.NewEncoder(&buf)
	encoder.SetIndent(2)
	if err := encoder.Encode(&doc); err != nil {
		_ = encoder.Close()
		return err
	}
	if err := encoder.Close(); err != nil {
		return err
	}
	if bytes.Equal(buf.Bytes(), raw) {
		return nil
	}
	return backupAndWrite(path, buf.Bytes(), logger)
}

// documentMapping returns the top-level mapping node of a YAML document.
func documentMapping(doc *yaml.Node) *yaml.Node {
	if doc == nil {
		return nil
	}
	if doc.Kind == yaml.DocumentNode && len(doc.Content) == 1 {
		doc = doc.Content[0]
	}
	if doc.Kind != yaml.MappingNode {
		return nil
	}
	return doc
}

// setMappingScalar replaces or inserts a scalar value in a mapping node,
// mutating the existing value node so its position (and comment) is kept.
func setMappingScalar(mapping *yaml.Node, key, value, tag string) {
	if existing := mappingValue(mapping, key); existing != nil {
		existing.Kind = yaml.ScalarNode
		existing.Tag = tag
		existing.Value = value
		existing.Content = nil
		return
	}
	mapping.Content = append(mapping.Content,
		&yaml.Node{Kind: yaml.ScalarNode, Value: key, Tag: "!!str"},
		&yaml.Node{Kind: yaml.ScalarNode, Tag: tag, Value: value})
}

// ensureMappingNode returns the mapping stored under key, creating it when it
// is absent or not a mapping.
func ensureMappingNode(mapping *yaml.Node, key string) *yaml.Node {
	if existing := mappingValue(mapping, key); existing != nil {
		if existing.Kind != yaml.MappingNode {
			// A non-mapping value here is the user's own content (a scalar or
			// a list under providers/<account>): promoting it to a map would
			// silently drop it, so a fresh sibling key is used instead and the
			// user's value stays readable in the file.
			sibling := &yaml.Node{Kind: yaml.MappingNode, Tag: "!!map"}
			mapping.Content = append(mapping.Content,
				&yaml.Node{Kind: yaml.ScalarNode, Value: key, Tag: "!!str"}, sibling)
			return sibling
		}
		return existing
	}
	created := &yaml.Node{Kind: yaml.MappingNode, Tag: "!!map"}
	mapping.Content = append(mapping.Content,
		&yaml.Node{Kind: yaml.ScalarNode, Value: key, Tag: "!!str"}, created)
	return created
}

// mappingValue returns the value node stored under key, or nil.
func mappingValue(mapping *yaml.Node, key string) *yaml.Node {
	for i := 0; i+1 < len(mapping.Content); i += 2 {
		if mapping.Content[i].Value == key {
			return mapping.Content[i+1]
		}
	}
	return nil
}

// gooseProviderPath is the file goose loads for one provider id.
func gooseProviderPath(dir, id string) string {
	return filepath.Join(dir, id+".json")
}

// gooseDisplayName keeps the human name the account was discovered with (for
// example "NVIDIA 2") while making it clearly distinct from a model.
func gooseDisplayName(provider Provider) string {
	name := strings.TrimSpace(provider.Name)
	if name == "" {
		name = provider.ID
	}
	return name + " (Omega)"
}

// gooseModels turns a parsed allowlist into goose model entries. The context
// limit comes from --context-window, which the same writer feeds Crush and Zed,
// so every client agrees on the model window.
func gooseModels(rcPath, providerID string) ([]gooseModel, error) {
	entries, err := parseRCEntries(rcPath, providerID)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return nil, nil
		}
		return nil, err
	}
	models := make([]gooseModel, 0, len(entries))
	for _, entry := range entries {
		model := gooseModel{Name: entry.ID, ContextLimit: entry.ContextWindow, SupportsVision: entry.SupportsImage, Reasoning: entry.Reasoning || entry.Thinking}
		models = append(models, model)
	}
	return models, nil
}

func containsString(values []string, want string) bool {
	for _, value := range values {
		if value == want {
			return true
		}
	}
	return false
}

// writeGooseBridge registers one goose provider per family, each pointed at
// the local bridge with the bridge's own credential named by api_key_env.
// goose has no literal-key field, and a command to run is exactly what made a
// GUI-launched goose fail, so the credential arrives the ordinary way: an
// environment variable, exported by the same shell rc files the direct mode
// already read (ensureBridgeCredentialExport below). The bridge rotates the
// accounts behind one endpoint, so each family is one provider with the full
// model list.
func writeGooseBridge(cfg Config, target settings.GooseTarget, logger *slog.Logger) error {
	if strings.TrimSpace(cfg.BridgeToken) == "" {
		logger.Warn("bridge auth token is not configured; writing the per-account providers instead")
		return WriteGooseConfig(cfg.withDirectRotation(), logger)
	}
	entries, err := bridgeModelEntries(cfg)
	if err != nil {
		return err
	}
	if len(entries) == 0 {
		return nil
	}
	byFamily := map[string][]rcModelEntry{}
	familyOrder := []string{}
	for _, entry := range entries {
		family := entry.ID[:strings.Index(entry.ID, "/")]
		if _, seen := byFamily[family]; !seen {
			familyOrder = append(familyOrder, family)
		}
		byFamily[family] = append(byFamily[family], entry)
	}
	sort.Strings(familyOrder)
	base := bridgeBaseURL(cfg)
	written := make([]string, 0, len(familyOrder))
	for _, family := range familyOrder {
		models := make([]gooseModel, 0, len(byFamily[family]))
		for _, entry := range byFamily[family] {
			models = append(models, gooseModel{
				Name:           entry.ID,
				ContextLimit:   entry.ContextWindow,
				SupportsVision: entry.SupportsImage,
				Reasoning:      entry.Reasoning || entry.Thinking,
			})
		}
		doc := gooseProvider{
			Name:           family,
			Engine:         "openai",
			DisplayName:    strings.ToUpper(family[:1]) + family[1:] + " (Omega bridge)",
			Description:    "Managed by omega-auto-services; edits are overwritten on the next sync.",
			APIKeyEnv:      bridgeCredentialVar,
			BaseURL:        base,
			Models:         models,
			SupportsStream: true,
			RequiresAuth:   true,
		}
		encoded, err := json.MarshalIndent(doc, "", "  ")
		if err != nil {
			return err
		}
		encoded = append(encoded, '\n')
		path := gooseProviderPath(target.Dir, family)
		if err := backupAndWrite(path, encoded, logger); err != nil {
			return err
		}
		written = append(written, family)
	}
	// The single gateway entry (and any per-account file) is pruned: goose
	// would otherwise keep offering providers whose keys it cannot resolve.
	for _, id := range loadManagedClientIDs(cfg, gooseManagedKind) {
		if containsString(written, id) {
			continue
		}
		accountPath := gooseProviderPath(target.Dir, id)
		if err := os.Remove(accountPath); err != nil && !errors.Is(err, os.ErrNotExist) {
			return err
		}
		logger.Info("goose provider removed", "path", accountPath)
	}
	// The credential variable must exist in the shell goose is launched from.
	if err := ensureBridgeCredentialExport(cfg, logger); err != nil {
		logger.Warn("could not export the bridge credential to the shell rc", "error", err)
	}
	model := gooseBridgeModel(cfg, entries)
	// The active provider must be the family that serves the active model, so
	// goose's status line and the bridge's routing agree.
	active := strings.TrimSpace(cfg.Agents.DefaultAccount)
	if !containsString(written, active) {
		active = ""
		if family := familyOfModel(model); containsString(written, family) {
			active = family
		}
	}
	if active == "" && len(familyOrder) > 0 {
		active = familyOrder[0]
	}
	if err := writeGooseActive(cfg, target, active, model, logger); err != nil {
		return err
	}
	return saveManagedClientIDs(cfg, gooseManagedKind, written)
}

// gooseBridgeModel picks the model the bridge entry advertises as active: the
// configured default when it names a bridge model, otherwise the allowlist's
// own primary selection, otherwise the first served model. An active provider
// without a model is the one state goose refuses to run in.
func gooseBridgeModel(cfg Config, entries []rcModelEntry) string {
	if model := strings.TrimSpace(cfg.Agents.DefaultModel); model != "" {
		return model
	}
	providers := append([]Provider(nil), cfg.Providers...)
	sort.Slice(providers, func(i, j int) bool { return providers[i].ID < providers[j].ID })
	for _, provider := range providers {
		if large, _ := parseRCSelections(filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc")); large != "" {
			family := strings.ToLower(strings.TrimSuffix(provider.ID, digitsOf(provider.ID)))
			// The selection carries the account prefix ("nvidia1/...") and may
			// already carry the family ("nvidia1/nvidia/..."); strip both so the
			// bridge sees exactly one family prefix.
			ref := strings.TrimPrefix(large, provider.ID+"/")
			ref = strings.TrimPrefix(ref, family+"/")
			return family + "/" + ref
		}
	}
	if len(entries) > 0 {
		return entries[0].ID
	}
	return ""
}

// familyOfModel is the family prefix of a family-qualified model id, or "" for
// a bare id.
func familyOfModel(model string) string {
	if idx := strings.Index(model, "/"); idx > 0 {
		return model[:idx]
	}
	return ""
}

// gooseDirectModel picks the active model for a direct-mode account: the
// allowlist's own primary selection, otherwise its first model. The id carries
// the account prefix because that is how the per-account entry serves it.
func gooseDirectModel(cfg Config, account string) string {
	if large, _ := parseRCSelections(filepath.Join(cfg.ConfigDir, account+"-models.rc")); large != "" {
		return large
	}
	entries, err := parseRCEntries(filepath.Join(cfg.ConfigDir, account+"-models.rc"), account)
	if err != nil || len(entries) == 0 {
		return ""
	}
	return account + "/" + entries[0].ID
}
