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
// \goose\config\custom_providers on Windows) and resolves the API key from the
// credentials. The variable named by api_key_env is resolved in goose's own
// process, which a GUI launch never inherits, so the file carries the literal
// key (0600, machine-local, exactly like the Hermes .env and Zed settings) and
// api_key_env as a comment for operators.
//
// The schema is goose's DeclarativeProviderConfig / ModelInfo
// (crates/oi-kit-providers/src/declarative.rs and
// crates/oi-kit-provider-types/src/base.rs): name, engine, display_name,
// api_key_env, base_url, models[{name, context_limit, ...}], plus optional
// supports_streaming / requires_auth. DeclarativeProviderConfig does not deny
// unknown fields, but ModelInfo declares context_limit as Option<usize>, so a
// wrongly typed context_limit would fail the whole file: it is emitted only
// when the allowlist actually knows it. Nothing else is invented.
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
	// APIKey is the literal credential: goose resolves api_key_env in its own
	// process, and a GUI launch never exports the shell's variables.
	APIKey         string            `json:"api_key"`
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
		key, keyErr := loadProviderKey(provider, logger)
		if keyErr != nil {
			logger.Warn("goose provider skipped: no usable key", "provider", provider.ID, "error", keyErr)
			continue
		}
		doc := gooseProvider{
			Name:           provider.ID,
			Engine:         "openai",
			DisplayName:    gooseDisplayName(provider),
			Description:    "Managed by omega-auto-services; edits are overwritten on the next sync.",
			APIKey:         key,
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
	if account := strings.TrimSpace(cfg.Agents.DefaultAccount); account != "" && containsString(written, account) {
		if err := writeGooseActive(cfg, target, account, strings.TrimSpace(cfg.Agents.DefaultModel), logger); err != nil {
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
		if errors.Is(err, os.ErrNotExist) {
			logger.Warn("goose config.yaml not found; skipping active provider update", "path", path)
			return nil
		}
		return err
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
