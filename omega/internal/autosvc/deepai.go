package autosvc

// deepai.go owns the deepai-code app's pi agent directory
// (~/.pi/agent/models.json + auth.json). The app reads both files at startup,
// keeps its own copies afterwards, and merges whatever Omega writes with what
// it already knows, so this writer merges too: foreign providers and foreign
// fields survive, only the accounts the daemon manages are refreshed.
//
// The contract that matters for credentials: models.json carries only $VAR
// references (pi expands them against the environment), while auth.json holds
// the literal keys the app needs for its own keychain. Both files are 0600.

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

const (
	deepAICodeAPI       = "openai-completions"
	deepAICodeModelsMax = 64 << 20
	deepAICodeAuthMax   = 8 << 20
)

// deepAICodeModel is one entry of the pi models array. The field set mirrors
// what the deepai-code app reads: identity, reasoning surface, input
// modalities, and the context window the catalog verified.
type deepAICodeModel struct {
	ID            string   `json:"id"`
	Name          string   `json:"name"`
	Reasoning     bool     `json:"reasoning"`
	Input         []string `json:"input"`
	ContextWindow int      `json:"contextWindow"`
}

type deepAICodeProvider struct {
	Name    string            `json:"name"`
	BaseURL string            `json:"baseUrl"`
	API     string            `json:"api"`
	APIKey  string            `json:"apiKey"`
	Models  []deepAICodeModel `json:"models"`
}

// WriteDeepAICodeConfig refreshes models.json and auth.json for every managed
// account. It never deletes a foreign provider, never embeds a key in
// models.json, and leaves both files untouched when the output would be
// byte-identical.
func WriteDeepAICodeConfig(cfg Config, logger *slog.Logger) error {
	target := cfg.Clients.DeepAICode
	if !target.Enabled {
		return nil
	}
	if strings.TrimSpace(target.Path) == "" {
		return errors.New("deepai-code agent directory is not configured")
	}
	agentDir := filepath.Clean(target.Path)

	providers := make(map[string]deepAICodeProvider)
	creds := make(map[string]json.RawMessage)
	for _, provider := range cfg.Providers {
		baseURL := strings.TrimSpace(provider.ClientBaseURL)
		if baseURL == "" {
			baseURL = strings.TrimSpace(provider.BaseURL)
		}
		if baseURL == "" {
			logger.Warn("deepai-code: provider has no base URL; skipped", "provider", provider.ID)
			continue
		}
		models, err := deepAICodeModelsFor(cfg, provider, logger)
		if err != nil {
			return fmt.Errorf("deepai-code: %w", err)
		}
		if len(models) == 0 {
			logger.Warn("deepai-code: no models in the allowlist; provider kept out of models.json", "provider", provider.ID)
			continue
		}
		name := strings.TrimSpace(provider.Name)
		if name == "" {
			name = provider.ID
		}
		providers[provider.ID] = deepAICodeProvider{
			Name:    name,
			BaseURL: strings.TrimRight(baseURL, "/"),
			API:     deepAICodeAPI,
			APIKey:  "$" + provider.KeyVar,
			Models:  models,
		}
		// auth.json carries the literal credential pi needs for its own
		// keychain; models.json only ever names the variable.
		key, err := loadProviderKey(provider, logger)
		if err != nil {
			logger.Warn("deepai-code: no usable key for the account; auth.json entry skipped", "provider", provider.ID, "error", err)
			continue
		}
		encoded, err := json.Marshal(map[string]string{"type": "api_key", "key": key})
		if err != nil {
			return fmt.Errorf("deepai-code: encode credential for %s: %w", provider.ID, err)
		}
		creds[provider.ID] = encoded
	}
	if len(providers) == 0 {
		// Nothing discovered (for example probing disabled and no accounts):
		// never erase a working configuration.
		logger.Warn("deepai-code: no providers to write; existing files kept")
		return nil
	}

	modelsPath := filepath.Join(agentDir, "models.json")
	if err := writeDeepAICodeModels(modelsPath, providers, logger); err != nil {
		return err
	}
	authPath := filepath.Join(agentDir, "auth.json")
	if err := writeDeepAICodeAuth(authPath, creds, logger); err != nil {
		return err
	}
	return nil
}

// deepAICodeModelsFor reads the provider's Crush allowlist, which is the one
// artifact that already carries the verified model metadata, and maps it onto
// the pi model shape.
func deepAICodeModelsFor(cfg Config, provider Provider, logger *slog.Logger) ([]deepAICodeModel, error) {
	rcPath := filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc")
	entries, err := parseRCEntries(rcPath, provider.ID)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return nil, nil
		}
		return nil, err
	}
	// The Crush rc only carries the image flag (its model add line must stay
	// within Crush's own flag set), so audio/video verdicts come from the
	// daemon's persisted state for the same provider.
	state, _ := loadProviderState(cfg, provider, logger)
	audio := map[string]bool{}
	video := map[string]bool{}
	for id, model := range state.Models {
		audio[id] = model.AudioSupport == MediaYes
		video[id] = model.VideoSupport == MediaYes
	}
	models := make([]deepAICodeModel, 0, len(entries))
	for _, entry := range entries {
		model := deepAICodeModel{
			ID:            entry.ID,
			Name:          entry.Name,
			Reasoning:     entry.Reasoning,
			Input:         []string{"text"},
			ContextWindow: entry.ContextWindow,
		}
		if model.Name == "" {
			model.Name = entry.ID
		}
		// Every modality the daemon verified reaches the app: pi's models.json
		// input list is the only place a deepai-code user learns what a model
		// accepts, so an unlisted modality is a model the client cannot use.
		if entry.SupportsImage {
			model.Input = append(model.Input, "image")
		}
		if audio[entry.ID] {
			model.Input = append(model.Input, "audio")
		}
		if video[entry.ID] {
			model.Input = append(model.Input, "video")
		}
		models = append(models, model)
	}
	sort.Slice(models, func(i, j int) bool { return models[i].ID < models[j].ID })
	return models, nil
}

func writeDeepAICodeModels(path string, providers map[string]deepAICodeProvider, logger *slog.Logger) error {
	doc, err := loadDeepAICodeDoc(path, "models.json", deepAICodeModelsMax)
	if err != nil {
		return err
	}
	var rawProviders json.RawMessage
	if existing, ok := doc["providers"]; ok {
		rawProviders = existing
	}
	providersDoc := map[string]json.RawMessage{}
	if len(rawProviders) > 0 {
		if err := json.Unmarshal(rawProviders, &providersDoc); err != nil {
			return fmt.Errorf("deepai-code: parse providers: %w", err)
		}
	}
	if providersDoc == nil {
		providersDoc = map[string]json.RawMessage{}
	}
	for id, provider := range providers {
		encoded, err := json.Marshal(provider)
		if err != nil {
			return fmt.Errorf("deepai-code: encode provider %s: %w", id, err)
		}
		providersDoc[id] = encoded
	}
	providersJSON, err := json.Marshal(providersDoc)
	if err != nil {
		return fmt.Errorf("deepai-code: encode providers: %w", err)
	}
	if doc == nil {
		doc = map[string]json.RawMessage{}
	}
	doc["providers"] = providersJSON
	// Re-marshal the whole document so foreign keys keep their position and
	// formatting stays stable between runs.
	out, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return fmt.Errorf("deepai-code: marshal models.json: %w", err)
	}
	out = append(out, '\n')
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		return err
	}
	return backupAndWrite(path, out, logger)
}

func writeDeepAICodeAuth(path string, creds map[string]json.RawMessage, logger *slog.Logger) error {
	doc, err := loadDeepAICodeDoc(path, "auth.json", deepAICodeAuthMax)
	if err != nil {
		return err
	}
	for id, credential := range creds {
		doc[id] = credential
	}
	out, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return fmt.Errorf("deepai-code: marshal auth.json: %w", err)
	}
	out = append(out, '\n')
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		return err
	}
	return backupAndWrite(path, out, logger)
}

// loadDeepAICodeDoc reads an existing pi document as a raw top-level map so
// $schema and keys this writer does not know survive the round trip. A file
// that is absent or empty yields an empty document.
func loadDeepAICodeDoc(path, name string, limit int64) (map[string]json.RawMessage, error) {
	data, err := readLimited(path, limit)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return map[string]json.RawMessage{}, nil
		}
		return nil, fmt.Errorf("read %s: %w", name, err)
	}
	if len(strings.TrimSpace(string(data))) == 0 {
		return map[string]json.RawMessage{}, nil
	}
	var doc map[string]json.RawMessage
	if err := json.Unmarshal(data, &doc); err != nil {
		return nil, fmt.Errorf("parse %s: %w", name, err)
	}
	if doc == nil {
		doc = map[string]json.RawMessage{}
	}
	return doc, nil
}
