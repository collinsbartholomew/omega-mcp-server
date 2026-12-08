package settings

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"
)

// Load builds the effective settings: defaults, then the file (when present),
// then environment overrides, then normalization and validation.
//
// The decoder rejects unknown fields so a typo in the file fails loudly
// instead of being silently ignored.
func Load(path string, lookup func(string) string) (Settings, error) {
	home := strings.TrimSpace(lookup("HOME"))
	if home == "" {
		home, _ = os.UserHomeDir()
	}
	if path == "" {
		path = Path(lookup)
	}
	current := DefaultsFor(home, lookup)

	data, err := os.ReadFile(path)
	switch {
	case err == nil:
		data = stripDeprecatedSections(data)
		decoder := json.NewDecoder(bytes.NewReader(data))
		decoder.DisallowUnknownFields()
		if decodeErr := decoder.Decode(&current); decodeErr != nil {
			return Settings{}, fmt.Errorf("settings %s: %w", path, decodeErr)
		}
	case errors.Is(err, os.ErrNotExist):
	default:
		return Settings{}, fmt.Errorf("read settings %s: %w", path, err)
	}

	applyFamilyDefaults(&current, rawFileMap(data))
	if err := applyEnv(&current, lookup); err != nil {
		return Settings{}, err
	}
	normalize(&current)
	if err := current.Validate(); err != nil {
		return Settings{}, err
	}
	return current, nil
}

// rawFileMap parses the file as generic JSON so a family entry that omits a
// newer capability key can be backfilled from defaults (arrays decode as a whole
// unit, so absent fields would otherwise fall back to zero values).
func rawFileMap(data []byte) map[string]any {
	if len(data) == 0 {
		return nil
	}
	var doc map[string]any
	if err := json.Unmarshal(data, &doc); err != nil {
		return nil
	}
	return doc
}

// deprecatedSections are keys removed from the schema. A settings file written
// before their removal still loads: the key is dropped here instead of failing
// the strict decode, because a daemon that cannot read its own settings file
// cannot start at all.
var deprecatedSections = []struct{ parent, key string }{
	{"autoservices", "deepai"},
	{"clients", "deepai"},
}

func stripDeprecatedSections(data []byte) []byte {
	if len(data) == 0 {
		return data
	}
	var doc map[string]any
	if err := json.Unmarshal(data, &doc); err != nil {
		return data // the strict decoder reports the real problem
	}
	changed := false
	for _, section := range deprecatedSections {
		parent, ok := doc[section.parent].(map[string]any)
		if !ok {
			continue
		}
		if _, stale := parent[section.key]; stale {
			delete(parent, section.key)
			changed = true
		}
	}
	if !changed {
		return data
	}
	out, err := json.Marshal(doc)
	if err != nil {
		return data // unreachable for a document that just decoded
	}
	return out
}

// applyFamilyDefaults rebuilds every family in the file from the default for
// the SAME PREFIX, not the same index. JSON decodes a file array into the
// defaults slice positionally, so a reordered or partial list would inherit a
// different family's base_url and silently send that family's API keys to a
// host they were never configured for. Fields the file sets win, including
// explicit false/0, and the file's ordering is preserved.
func applyFamilyDefaults(s *Settings, doc map[string]any) {
	if doc == nil {
		return
	}
	providers, _ := doc["providers"].(map[string]any)
	familiesRaw, _ := providers["families"].([]any)
	if len(familiesRaw) == 0 {
		return
	}
	defaults := DefaultSettings()
	byPrefix := map[string]Family{}
	for _, family := range defaults.Providers.Families {
		byPrefix[strings.ToLower(strings.TrimSpace(family.Prefix))] = family
	}
	decodedByPrefix := map[string]Family{}
	for _, family := range s.Providers.Families {
		decodedByPrefix[strings.ToLower(strings.TrimSpace(family.Prefix))] = family
	}
	resolved := make([]Family, 0, len(familiesRaw))
	for _, entry := range familiesRaw {
		raw, _ := entry.(map[string]any)
		if raw == nil {
			continue
		}
		prefix, _ := raw["prefix"].(string)
		key := strings.ToLower(strings.TrimSpace(prefix))
		family, known := byPrefix[key]
		if !known {
			// A user-defined family keeps exactly what the strict decode read.
			if decoded, ok := decodedByPrefix[key]; ok {
				resolved = append(resolved, decoded)
			}
			continue
		}
		setString := func(field *string, name string) {
			if value, ok := raw[name].(string); ok {
				*field = value
			}
		}
		setBool := func(field *bool, name string) {
			if value, ok := raw[name].(bool); ok {
				*field = value
			}
		}
		setInt := func(field *int, name string) {
			if value, ok := raw[name].(float64); ok {
				*field = int(value)
			}
		}
		setString(&family.Prefix, "prefix")
		setString(&family.DisplayName, "display_name")
		setString(&family.KeyPrefix, "key_prefix")
		setString(&family.BaseURL, "base_url")
		setString(&family.ClientBaseURL, "client_base_url")
		setString(&family.Primary, "primary")
		setString(&family.Small, "small")
		setString(&family.LegacyGlob, "legacy_glob")
		setString(&family.ReasoningEffort, "reasoning_effort")
		setString(&family.TierURL, "tier_url")
		setString(&family.WireAPI, "wire_api")
		setBool(&family.FreeOnly, "free_only")
		setBool(&family.Enabled, "enabled")
		setBool(&family.BareFirstID, "bare_first_id")
		setBool(&family.UseGlobalBaseURL, "use_global_base_url")
		setBool(&family.FreeSuffix, "free_suffix")
		setBool(&family.HasPricing, "has_pricing")
		setBool(&family.FreeModelsField, "free_models_field")
		setInt(&family.DefaultMaxTokens, "default_max_tokens")
		resolved = append(resolved, family)
	}
	if len(resolved) > 0 {
		s.Providers.Families = resolved
	}
}

// normalize clamps values a healthy daemon needs. It never fails: an operator
// who writes a silly value gets a working daemon with the closest sane value,
// and validate.go rejects the values that must be errors instead.
func normalize(s *Settings) {
	clampInterval := func(field *Duration, minimum time.Duration) {
		if time.Duration(*field) < minimum {
			*field = Duration(minimum)
		}
	}
	clampRange := func(field *int, minimum, maximum int) {
		if *field < minimum {
			*field = minimum
		}
		if *field > maximum {
			*field = maximum
		}
	}
	clampInterval(&s.AutoServices.Interval, 30*time.Second)
	clampInterval(&s.AutoServices.ModelListRefreshInterval, 10*time.Second)
	clampInterval(&s.AutoServices.ProbeTimeout, 30*time.Second)
	clampInterval(&s.AutoServices.ProviderTimeout, 30*time.Second)
	clampInterval(&s.AutoServices.FullRerunInterval, time.Hour)
	clampInterval(&s.AutoServices.ModelsTimeout, 5*time.Second)
	clampInterval(&s.AutoServices.HealthyRecheckInterval, time.Minute)
	clampInterval(&s.AutoServices.MediaRecheckInterval, 10*time.Minute)
	clampInterval(&s.AutoServices.OverloadCooldown, 0)
	clampInterval(&s.Providers.TierRecheckInterval, time.Minute)
	clampInterval(&s.Limits.MonitorInterval, time.Minute)
	clampInterval(&s.Limits.ModelCooldown, time.Minute)
	clampInterval(&s.Limits.AccountCooldown, time.Minute)
	clampInterval(&s.Feed.ReadTimeout, 5*time.Second)
	clampInterval(&s.Feed.WriteTimeout, 5*time.Second)
	clampInterval(&s.MediaFix.Interval, 10*time.Second)
	clampInterval(&s.Update.CheckInterval, 10*time.Minute)
	clampInterval(&s.Bridge.Cooldown, time.Second)

	clampRange(&s.AutoServices.Concurrency, 1, 64)
	clampRange(&s.AutoServices.MaxProbeConcurrency, 1, 64)
	clampRange(&s.Feed.RateLimitRPS, 1, 100000)
	_ = clampRange
	if s.MediaFix.Keep < 0 {
		s.MediaFix.Keep = 0
	}
	if s.MediaFix.Threshold < 1 {
		s.MediaFix.Threshold = 1
	}
}

// Save writes a settings document to disk with 0600 permissions, creating the
// parent directory (0700) when needed. `omega-auto-services config init` uses
// it to materialise a complete, editable settings file.
func Save(path string, doc Settings) error {
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		return err
	}
	data, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return err
	}
	if err := writeFileAtomic(path, append(data, '\n')); err != nil {
		return err
	}
	return os.Chmod(path, 0o600)
}

// WriteDefaults writes the complete default document, the way
// `config init` and `config reset-defaults` do.
func WriteDefaults(path string) error {
	home, err := os.UserHomeDir()
	if err != nil {
		return err
	}
	return Save(path, DefaultsFor(home, os.Getenv))
}
