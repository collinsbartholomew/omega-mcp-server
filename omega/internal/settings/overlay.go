package settings

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"omega/internal/fsx"
)

// ReadOverlay reads the settings file as a generic JSON document.
//
// The overlay is the file exactly as the user wrote it: it is not merged with
// the defaults, so a key that is absent from the file is simply absent. That
// is what makes `config unset` able to remove a key (the default applies
// again) without baking the other defaults into the file.
//
// A missing file yields an empty document and no error; a malformed file is
// an error, because the caller must not overwrite something it cannot read.
func ReadOverlay(path string) (map[string]any, error) {
	data, err := os.ReadFile(path)
	switch {
	case err == nil:
	case errors.Is(err, os.ErrNotExist):
		return map[string]any{}, nil
	default:
		return nil, fmt.Errorf("read settings %s: %w", path, err)
	}
	if len(bytes.TrimSpace(data)) == 0 {
		return map[string]any{}, nil
	}
	var doc map[string]any
	if err := json.Unmarshal(data, &doc); err != nil {
		return nil, fmt.Errorf("settings %s: %w", path, err)
	}
	if doc == nil {
		doc = map[string]any{}
	}
	return doc, nil
}

// MergeOverlay decodes an overlay document on top of the receiver and returns
// the effective settings: the file's values win over the base, the result is
// normalized and validated.
//
// The decoder rejects unknown fields, so a typo in the file fails loudly
// instead of being silently ignored.
func (s Settings) MergeOverlay(doc map[string]any) (Settings, error) {
	if doc == nil {
		doc = map[string]any{}
	}
	// The incoming families were resolved by prefix at Load time; keep them so
	// the positional array decode below cannot hand one family another
	// family's endpoint.
	incoming := s.Providers.Families
	raw, err := json.Marshal(doc)
	if err != nil {
		return Settings{}, err
	}
	decoder := json.NewDecoder(bytes.NewReader(raw))
	decoder.DisallowUnknownFields()
	if err := decoder.Decode(&s); err != nil {
		return Settings{}, fmt.Errorf("settings overlay: %w", err)
	}
	restoreFamilyIdentity(&s, incoming)
	normalize(&s)
	if err := s.Validate(); err != nil {
		return Settings{}, err
	}
	return s, nil
}

// restoreFamilyIdentity re-anchors every decoded family on the family with the
// same prefix from the pre-overlay settings: the decoded entry keeps the
// overlay's explicit values, and the anchor supplies whatever the overlay left
// at its zero value, so an untouched field never falls back to another
// family's value or to zero.
func restoreFamilyIdentity(s *Settings, incoming []Family) {
	byPrefix := map[string]Family{}
	for _, family := range incoming {
		byPrefix[strings.ToLower(strings.TrimSpace(family.Prefix))] = family
	}
	for index, family := range s.Providers.Families {
		key := strings.ToLower(strings.TrimSpace(family.Prefix))
		anchor, ok := byPrefix[key]
		if !ok {
			continue
		}
		if family.DisplayName == "" {
			family.DisplayName = anchor.DisplayName
		}
		if family.KeyPrefix == "" {
			family.KeyPrefix = anchor.KeyPrefix
		}
		if family.BaseURL == "" {
			family.BaseURL = anchor.BaseURL
		}
		if family.ClientBaseURL == "" {
			family.ClientBaseURL = anchor.ClientBaseURL
		}
		if family.Primary == "" {
			family.Primary = anchor.Primary
		}
		if family.Small == "" {
			family.Small = anchor.Small
		}
		if family.LegacyGlob == "" {
			family.LegacyGlob = anchor.LegacyGlob
		}
		if family.ReasoningEffort == "" {
			family.ReasoningEffort = anchor.ReasoningEffort
		}
		if family.TierURL == "" {
			family.TierURL = anchor.TierURL
		}
		if family.WireAPI == "" {
			family.WireAPI = anchor.WireAPI
		}
		if !family.FreeOnly {
			family.FreeOnly = anchor.FreeOnly
		}
		if !family.Enabled {
			family.Enabled = anchor.Enabled
		}
		if !family.BareFirstID {
			family.BareFirstID = anchor.BareFirstID
		}
		if !family.UseGlobalBaseURL {
			family.UseGlobalBaseURL = anchor.UseGlobalBaseURL
		}
		if !family.FreeSuffix {
			family.FreeSuffix = anchor.FreeSuffix
		}
		if !family.HasPricing {
			family.HasPricing = anchor.HasPricing
		}
		if !family.FreeModelsField {
			family.FreeModelsField = anchor.FreeModelsField
		}
		if family.DefaultMaxTokens == 0 {
			family.DefaultMaxTokens = anchor.DefaultMaxTokens
		}
		s.Providers.Families[index] = family
	}
}

// WriteOverlay writes an overlay document to path with the same guarantees as
// Save: atomic replacement, 0600 file mode and a 0700 parent directory.
//
// Unlike Save it does not add the defaults: the document is written exactly
// as given, so editing one key never materializes the rest of the surface.
func WriteOverlay(path string, doc map[string]any) error {
	out, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return err
	}
	out = append(out, '\n')
	return writeFileAtomic(path, out)
}

// writeFileAtomic writes data to path through a temporary file in the same
// directory and replaces the destination atomically.
func writeFileAtomic(path string, data []byte) error {
	dir := filepath.Dir(path)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return err
	}
	tmp, err := os.CreateTemp(dir, ".settings-*")
	if err != nil {
		return err
	}
	name := tmp.Name()
	defer func() { _ = os.Remove(name) }()
	if err := tmp.Chmod(0o600); err != nil {
		_ = tmp.Close()
		return err
	}
	if _, err := tmp.Write(data); err != nil {
		_ = tmp.Close()
		return err
	}
	if err := tmp.Sync(); err != nil {
		_ = tmp.Close()
		return err
	}
	if err := tmp.Close(); err != nil {
		return err
	}
	return fsx.Replace(name, path)
}
