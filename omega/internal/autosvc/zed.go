package autosvc

import (
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

// zed.go keeps Zed's language-model list in sync with the curated Crush
// allowlists.
//
// Zed only recognises a custom OpenAI-compatible endpoint nested under
// "language_models.openai_compatible.<name>"; a flat "language_models.<name>"
// entry is silently ignored, which is why an all-flat file shows no providers.
// Each provider entry carries api_url, api_key, an Authorization header, and
// the available_models list. The document is kept as raw JSON so every other
// setting the user has (theme, keymaps, other providers, top-level keys) is
// preserved byte for byte.

const zedCompatProvider = "openai_compatible"

type zedModel struct {
	Name             string `json:"name"`
	DisplayName      string `json:"display_name,omitempty"`
	MaxTokens        int    `json:"max_tokens,omitempty"`
	MaxInputTokens   int    `json:"max_input_tokens,omitempty"`
	MaxOutputTokens  int    `json:"max_output_tokens,omitempty"`
	ContextWindow    int    `json:"context_window,omitempty"`
	SupportsImages   bool   `json:"supports_images"`
	SupportsThinking bool   `json:"supports_thinking"`
}

type zedProvider struct {
	APIURL          string            `json:"api_url"`
	APIKey          string            `json:"api_key,omitempty"`
	CustomHeaders   map[string]string `json:"custom_headers,omitempty"`
	AvailableModels []zedModel        `json:"available_models"`
}

// WriteZedSettings is the direct-mode entry: one provider per account,
// each pointed at its family endpoint with its own key. The bridge is the
// default; writeZedBridge builds that shape.
// WriteZedSettings regenerates the Zed providers owned by this tool from the
// Crush allowlists. It never talks to the network and never removes keys it
// does not own.
// WriteZedSettingsFrom merges the given provider entries into Zed's settings
// and prunes what it previously owned but no longer writes. Both routing modes
// share it: the caller decides which entries exist.
func WriteZedSettings(cfg Config, logger *slog.Logger) error {
	if !cfg.ZedEnabled {
		return nil
	}
	if cfg.ZedSettingsPath == "" {
		return errors.New("zed settings path is not configured")
	}
	// Bridge mode (the default) is one entry pointing at the local bridge.
	if clientUsesBridge(cfg.ZedRotation) {
		return writeZedBridge(cfg, logger)
	}

	providers := make(map[string]zedProvider, len(cfg.Providers))
	for _, p := range cfg.Providers {
		rcPath := filepath.Join(cfg.ConfigDir, p.ID+"-models.rc")
		entries, err := parseRCEntries(rcPath, p.ID)
		if err != nil {
			if errors.Is(err, os.ErrNotExist) {
				logger.Warn("no Crush allowlist for provider; skipping zed entry", "provider", p.ID, "path", rcPath)
				continue
			}
			return fmt.Errorf("provider %s: %w", p.ID, err)
		}
		if len(entries) == 0 {
			logger.Warn("empty Crush allowlist for provider; skipping zed entry", "provider", p.ID, "path", rcPath)
			continue
		}
		_, literalKey, err := clientKeys(p)
		if err != nil {
			return fmt.Errorf("provider %s: %w", p.ID, err)
		}
		baseURL := providerBaseURL(p, "")
		if baseURL == "" {
			logger.Warn("provider has no base URL; skipping zed entry", "provider", p.ID)
			continue
		}
		models := make([]zedModel, 0, len(entries))
		for _, e := range entries {
			models = append(models, zedModel{
				Name:             e.ID,
				DisplayName:      e.Name,
				MaxTokens:        e.ContextWindow,
				MaxInputTokens:   e.ContextWindow,
				MaxOutputTokens:  e.MaxTokens,
				ContextWindow:    e.ContextWindow,
				SupportsImages:   e.SupportsImage,
				SupportsThinking: e.Reasoning,
			})
		}
		sort.Slice(models, func(i, j int) bool { return models[i].Name < models[j].Name })
		providers[p.ID] = zedProvider{
			APIURL:          baseURL,
			APIKey:          literalKey,
			AvailableModels: models,
		}
		logger.Info("zed provider built from allowlist", "provider", p.ID, "models", len(models))
	}

	return writeZedSettingsFrom(cfg, providers, logger)
}

func writeZedSettingsFrom(cfg Config, providers map[string]zedProvider, logger *slog.Logger) error {
	current := map[string]bool{}
	for id := range providers {
		current[id] = true
	}
	previous := loadManagedClientIDs(cfg, "zed")
	if len(providers) == 0 && len(previous) == 0 {
		return nil
	}

	root := map[string]json.RawMessage{}
	if data, err := readLimited(cfg.ZedSettingsPath, 8<<20); err == nil && len(strings.TrimSpace(string(data))) > 0 {
		if err := json.Unmarshal(stripJSONComments(data), &root); err != nil {
			return fmt.Errorf("existing zed settings are not valid JSON: %w", err)
		}
	} else if err != nil && !errors.Is(err, os.ErrNotExist) {
		return err
	}

	// A JSON null (or any other non-object) in either slot must not panic:
	// json.Unmarshal of "null" into a map leaves it nil, and the first
	// assignment into a nil map takes the whole daemon down.
	languageModels := map[string]json.RawMessage{}
	if raw, ok := root["language_models"]; ok && len(raw) > 0 {
		if err := json.Unmarshal(raw, &languageModels); err != nil {
			return fmt.Errorf("existing language_models is not valid JSON: %w", err)
		}
		if languageModels == nil {
			languageModels = map[string]json.RawMessage{}
		}
	}
	compat := map[string]json.RawMessage{}
	if raw, ok := languageModels[zedCompatProvider]; ok && len(raw) > 0 {
		if err := json.Unmarshal(raw, &compat); err != nil {
			return fmt.Errorf("existing openai_compatible providers are not valid JSON: %w", err)
		}
		if compat == nil {
			compat = map[string]json.RawMessage{}
		}
	}
	// Remove accounts that disappeared from the environment, and stale flat
	// entries from an older writer that Zed silently ignores but that still
	// duplicate (and thereby leak) the secret.
	owned := map[string]bool{}
	for id := range current {
		owned[id] = true
	}
	for _, id := range previous {
		owned[id] = true
		if !current[id] {
			delete(compat, id)
			delete(languageModels, id)
		}
	}
	for id := range owned {
		delete(languageModels, id)
	}
	for id, provider := range providers {
		raw, err := json.Marshal(provider)
		if err != nil {
			return err
		}
		compat[id] = raw
	}
	rawCompat, err := json.Marshal(compat)
	if err != nil {
		return err
	}
	if len(compat) == 0 {
		delete(languageModels, zedCompatProvider)
	} else {
		languageModels[zedCompatProvider] = rawCompat
	}
	rawLanguageModels, err := json.Marshal(languageModels)
	if err != nil {
		return err
	}
	root["language_models"] = rawLanguageModels

	out, err := marshalClientDoc(root)
	if err != nil {
		return err
	}
	if existing, err := readLimited(cfg.ZedSettingsPath, 8<<20); err == nil && string(existing) == string(out) {
		logger.Info("zed settings already up to date", "path", cfg.ZedSettingsPath)
		return saveManagedClientIDs(cfg, "zed", sortedProviderIDs(providers))
	}
	if err := os.MkdirAll(filepath.Dir(cfg.ZedSettingsPath), 0o700); err != nil {
		return err
	}
	if _, statErr := os.Stat(cfg.ZedSettingsPath); statErr == nil {
		if err := copyFile(cfg.ZedSettingsPath, cfg.ZedSettingsPath+".bak"); err != nil {
			return fmt.Errorf("backup existing zed settings: %w", err)
		}
	}
	if err := atomicWrite(cfg.ZedSettingsPath, out, 0o600); err != nil {
		return err
	}
	logger.Info("zed settings written", "path", cfg.ZedSettingsPath, "providers", len(providers))
	return saveManagedClientIDs(cfg, "zed", sortedProviderIDs(providers))
}

// stripJSONComments removes // and /* */ comments outside of strings. Zed
// settings are JSONC, so a hand-edited file with comments must still load.
func stripJSONComments(data []byte) []byte {
	var out []byte
	inString := false
	for i := 0; i < len(data); i++ {
		c := data[i]
		if inString {
			out = append(out, c)
			if c == '\\' && i+1 < len(data) {
				i++
				out = append(out, data[i])
				continue
			}
			if c == '"' {
				inString = false
			}
			continue
		}
		switch {
		case c == '"':
			inString = true
			out = append(out, c)
		case c == '/' && i+1 < len(data) && data[i+1] == '/':
			for i < len(data) && data[i] != '\n' {
				i++
			}
			out = append(out, '\n')
		case c == '/' && i+1 < len(data) && data[i+1] == '*':
			i += 2
			for i+1 < len(data) && !(data[i] == '*' && data[i+1] == '/') {
				i++
			}
			i++
		default:
			out = append(out, c)
		}
	}
	return out
}

// sortedProviderIDs is the managed set of a Zed write: the entries actually
// written, in a stable order, so the ledger matches the file.
func sortedProviderIDs(providers map[string]zedProvider) []string {
	ids := make([]string, 0, len(providers))
	for id := range providers {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	return ids
}

// writeZedBridge points Zed's one openai_compatible entry at the local bridge.
func writeZedBridge(cfg Config, logger *slog.Logger) error {
	if strings.TrimSpace(cfg.BridgeToken) == "" {
		logger.Warn("bridge auth token is not configured; writing the per-account entries instead")
		return WriteZedSettings(cfg.withDirectZedRotation(), logger)
	}
	entries, err := bridgeModelEntries(cfg)
	if err != nil {
		return err
	}
	if len(entries) == 0 {
		return nil
	}
	models := make([]zedModel, 0, len(entries))
	for _, e := range entries {
		models = append(models, zedModel{
			Name:             e.ID,
			DisplayName:      e.Name,
			MaxTokens:        e.ContextWindow,
			MaxInputTokens:   e.ContextWindow,
			MaxOutputTokens:  e.MaxTokens,
			ContextWindow:    e.ContextWindow,
			SupportsImages:   e.SupportsImage,
			SupportsThinking: e.Reasoning || e.Thinking,
		})
	}
	sort.Slice(models, func(i, j int) bool { return models[i].Name < models[j].Name })
	providers := map[string]zedProvider{
		bridgeProviderName: {
			APIURL:          bridgeBaseURL(cfg),
			APIKey:          cfg.BridgeToken,
			AvailableModels: models,
		},
	}
	// The shared writer prunes the per-account entries the previous run owned
	// (they are absent from this run's set), so a Zed that migrated to the
	// bridge keeps only endpoints it can reach.
	return writeZedSettingsFrom(cfg, providers, logger)
}
