package autosvc

import (
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"

	"omega/internal/settings"
)

// Provider credentials live in the environment, one account per numbered
// variable: NVIDIA_AGENT_1, NVIDIA_AGENT_2, ..., TOKENHARBOR_AGENT_1, and so
// on. The daemon scans the numbering per configured family, so adding an
// account is exporting one variable. Numbers may have gaps (1, 3) and are
// preserved in the provider ID (nvidia1, nvidia3).
//
// Every malformed account is skipped with a warning instead of being probed or
// written into a config: an empty value, an unquoted key with whitespace inside,
// a key that does not carry the family prefix (a wrong/broken key), or a key
// that duplicates an earlier account. A broken account must never take the
// working ones down with it.
const (
	// maxAgentAccountsDefault bounds the numbering scan when the settings file
	// does not override it.
	maxAgentAccountsDefault = 99
	// envKeysFile names an optional file of KEY=VALUE lines used when a
	// credential is not in the environment (systemd/Task Scheduler/CI).
	envKeysFile = "OMEGA_KEYS_FILE"
)

// providerID names an account. Account 1 of a BareFirstID family keeps the
// historical bare id ("tokenharbor"); every other account carries its number.
func providerID(family settings.Family, n int) string {
	id := strings.ToLower(family.Prefix)
	if n > 1 || !family.BareFirstID {
		id += strconv.Itoa(n)
	}
	return id
}

// familyBaseURL resolves the endpoint for a family, honouring the global
// autoservices.base_url override where the family opts into it (NVIDIA).
func familyBaseURL(family settings.Family, globalBaseURL string) string {
	if family.UseGlobalBaseURL && strings.TrimSpace(globalBaseURL) != "" {
		return strings.TrimSpace(globalBaseURL)
	}
	return family.BaseURL
}

// discoverProviders scans <family>_AGENT_<n> for every enabled family and
// returns the usable providers plus human-readable warnings for the accounts it
// had to skip. Providers are returned in family order, then account number.
func discoverProviders(lookup func(string) string, families []settings.Family, maxAccounts int, globalBaseURL string) ([]Provider, []string) {
	if maxAccounts < 1 {
		maxAccounts = maxAgentAccountsDefault
	}
	var providers []Provider
	var warnings []string
	for _, family := range families {
		if !family.Enabled {
			warnings = append(warnings, fmt.Sprintf("%s accounts skipped: the family is disabled in settings", family.DisplayName))
			continue
		}
		baseURL := familyBaseURL(family, globalBaseURL)
		clientBaseURL := strings.TrimSpace(family.ClientBaseURL)
		if clientBaseURL == "" {
			clientBaseURL = family.BaseURL
		}

		seenKeys := make(map[string]string, 8)
		for n := 1; n <= maxAccounts; n++ {
			varName := strings.ToUpper(family.Prefix) + "_AGENT_" + strconv.Itoa(n)
			raw := lookup(varName)
			key, problem := normalizeAgentKey(raw, family.KeyPrefix)
			if key == "" {
				if problem != "" {
					warnings = append(warnings, fmt.Sprintf("%s: %s %s; account skipped", family.DisplayName, varName, problem))
				}
				continue
			}
			if other, duplicate := seenKeys[key]; duplicate {
				warnings = append(warnings, fmt.Sprintf("%s: %s duplicates the key of %s; account skipped to avoid probing one key twice", family.DisplayName, varName, other))
				continue
			}
			seenKeys[key] = varName
			providers = append(providers, Provider{
				ID:               providerID(family, n),
				Name:             family.DisplayName + " " + strconv.Itoa(n),
				Key:              key,
				KeyVar:           varName,
				KeyPrefix:        family.KeyPrefix,
				ModelsPolicy:     family.Models,
				BaseURL:          baseURL,
				ClientBaseURL:    clientBaseURL,
				Primary:          family.Primary,
				Small:            family.Small,
				FreeOnly:         family.FreeOnly,
				DefaultMaxTokens: family.DefaultMaxTokens,
				ReasoningEffort:  family.ReasoningEffort,
				TierURL:          family.TierURL,
				FreeSuffix:       family.FreeSuffix,
				HasPricing:       family.HasPricing,
				WireAPI:          family.WireAPI,
				FreeModelsField:  family.FreeModelsField,
				APIKeyHeader:     family.APIKeyHeader,
				ExtraHeaders:     family.ExtraHeaders,
			})
		}
	}
	return providers, warnings
}

// normalizeAgentKey trims an environment value, strips one layer of matching
// quotes, and validates the family key prefix. It returns an empty key plus a
// short problem description when the account must be skipped.
func normalizeAgentKey(raw, keyPrefix string) (key, problem string) {
	trimmed := strings.TrimSpace(strings.TrimSuffix(raw, "\r"))
	if trimmed == "" {
		if raw != "" {
			return "", "is empty (only whitespace)"
		}
		return "", ""
	}
	trimmed = stripMatchingQuotes(trimmed)
	trimmed = strings.TrimSpace(trimmed)
	if trimmed == "" {
		return "", "is empty after removing quotes"
	}
	if strings.ContainsAny(trimmed, " \t\r\n") {
		return "", "contains whitespace inside the value (quote the export correctly)"
	}
	if keyPrefix != "" && !strings.HasPrefix(trimmed, keyPrefix) {
		return "", fmt.Sprintf("does not look like a %q key (missing prefix %q)", keyPrefix, keyPrefix)
	}
	return trimmed, ""
}

func stripMatchingQuotes(value string) string {
	if len(value) >= 2 {
		if (value[0] == '"' && value[len(value)-1] == '"') || (value[0] == '\'' && value[len(value)-1] == '\'') {
			return value[1 : len(value)-1]
		}
	}
	return value
}

// legacyKeyFileProviders keeps hosts that still keep per-account key files
// working (nim.env/nim2.env..., tokenharbor.env/...). A family that already has
// environment accounts is left alone, so the environment always wins and a
// stale file can never shadow a rotated key.
func legacyKeyFileProviders(configDir string, families []settings.Family, existing []Provider, lookup func(string) string, globalBaseURL string) ([]Provider, []string) {
	haveFamily := make(map[string]bool, len(families))
	for _, p := range existing {
		haveFamily[strings.ToLower(strings.TrimSuffix(p.ID, digitsSuffix(p.ID)))] = true
	}
	var providers []Provider
	var warnings []string
	for _, family := range families {
		prefix := strings.ToLower(family.Prefix)
		if haveFamily[prefix] || family.LegacyGlob == "" || !family.Enabled {
			continue
		}
		paths, err := filepath.Glob(filepath.Join(configDir, family.LegacyGlob))
		if err != nil {
			continue
		}
		sort.Strings(paths)
		baseURL := familyBaseURL(family, globalBaseURL)
		clientBaseURL := strings.TrimSpace(family.ClientBaseURL)
		if clientBaseURL == "" {
			clientBaseURL = family.BaseURL
		}
		for _, path := range paths {
			n, ok := accountNumberFromKeyFile(filepath.Base(path), family.LegacyGlob)
			if !ok {
				warnings = append(warnings, fmt.Sprintf("%s: %s does not encode an account number; file skipped", family.DisplayName, filepath.Base(path)))
				continue
			}
			varName, err := firstExportedVarName(path)
			if err != nil {
				warnings = append(warnings, fmt.Sprintf("%s: %s has no exported variable; file skipped", family.DisplayName, filepath.Base(path)))
				continue
			}
			key, err := readKeyFile(path, varName)
			if err != nil {
				warnings = append(warnings, fmt.Sprintf("%s: %s is unreadable (%v); file skipped", family.DisplayName, filepath.Base(path), err))
				continue
			}
			key, problem := normalizeAgentKey(key, family.KeyPrefix)
			if key == "" {
				warnings = append(warnings, fmt.Sprintf("%s: %s %s; file skipped", family.DisplayName, filepath.Base(path), problem))
				continue
			}
			providers = append(providers, Provider{
				ID:               providerID(family, n),
				Name:             family.DisplayName + " " + strconv.Itoa(n),
				Key:              key,
				KeyVar:           varName,
				KeyFile:          path,
				BaseURL:          baseURL,
				ClientBaseURL:    clientBaseURL,
				Primary:          family.Primary,
				Small:            family.Small,
				FreeOnly:         family.FreeOnly,
				DefaultMaxTokens: family.DefaultMaxTokens,
				ReasoningEffort:  family.ReasoningEffort,
				TierURL:          family.TierURL,
				FreeSuffix:       family.FreeSuffix,
				HasPricing:       family.HasPricing,
				WireAPI:          family.WireAPI,
				FreeModelsField:  family.FreeModelsField,
			})
		}
	}
	return providers, warnings
}

// digitsSuffix returns the trailing digits of an ID ("nvidia3" -> "3").
func digitsSuffix(id string) string {
	i := len(id)
	for i > 0 && id[i-1] >= '0' && id[i-1] <= '9' {
		i--
	}
	return id[i:]
}

// accountNumberFromKeyFile maps a legacy key file name to its account number:
// nim.env and tokenharbor.env are account 1, nim2.env and tokenharbor2.env are
// account 2, and so on.
func accountNumberFromKeyFile(base, pattern string) (int, bool) {
	prefix := strings.TrimSuffix(pattern, "*.env")
	rest := strings.TrimSuffix(strings.TrimPrefix(base, prefix), ".env")
	if rest == "" {
		return 1, true
	}
	n, err := strconv.Atoi(rest)
	if err != nil || n < 2 || n > maxAgentAccountsDefault {
		return 0, false
	}
	return n, true
}

// defaultLookup resolves a credential from, in order: the process environment,
// the optional OMEGA_KEYS_FILE, then the user's shell rc files. The shell
// fallback exists because the probing daemon runs as a service and does not
// inherit an interactive shell's environment; keys exported in ~/.zshrc are
// still picked up without duplicating them into a unit file.
func defaultLookup() func(string) string {
	home, _ := os.UserHomeDir()
	fileEnv := parseEnvAssignments(readFileQuietly(os.Getenv(envKeysFile)))
	shellEnv := map[string]string{}
	for _, name := range []string{".zshrc", ".zshenv", ".zprofile", ".bashrc", ".bash_profile", ".profile"} {
		if home == "" {
			break
		}
		for key, value := range parseEnvAssignments(readFileQuietly(filepath.Join(home, name))) {
			if _, exists := shellEnv[key]; !exists {
				shellEnv[key] = value
			}
		}
	}
	return func(name string) string {
		if value := strings.TrimSpace(os.Getenv(name)); value != "" {
			return value
		}
		// Only credential variables are read from the keys file and the shell
		// rc. Every other OMEGA_* setting must come from the real process
		// environment, so a personal ~/.zshrc can never silently redirect the
		// daemon (for example by exporting OMEGA_BASE_URL).
		if !isAgentCredentialVar(name) {
			return ""
		}
		if value := strings.TrimSpace(fileEnv[name]); value != "" {
			return value
		}
		return shellEnv[name]
	}
}

func readFileQuietly(path string) []byte {
	if path == "" {
		return nil
	}
	data, err := os.ReadFile(path)
	if err != nil {
		return nil
	}
	return data
}

// parseEnvAssignments extracts KEY=VALUE and export KEY=VALUE lines from a
// shell file. It never executes anything: lines with command substitution,
// backticks, unclosed quotes, or no assignment are ignored so a complex shell
// rc file can be read safely.
func parseEnvAssignments(data []byte) map[string]string {
	values := map[string]string{}
	if len(data) == 0 {
		return values
	}
	for _, rawLine := range strings.Split(string(data), "\n") {
		line := strings.TrimSpace(strings.TrimSuffix(rawLine, "\r"))
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		line = strings.TrimPrefix(line, "export ")
		line = strings.TrimPrefix(line, "declare -x ")
		if strings.ContainsAny(line, "`") || strings.Contains(line, "$(") {
			continue
		}
		name, value, ok := strings.Cut(line, "=")
		if !ok {
			continue
		}
		name = strings.TrimSpace(name)
		if !isEnvName(name) {
			continue
		}
		value = strings.TrimSpace(value)
		if value == "" {
			continue
		}
		if value[0] == '"' || value[0] == '\'' {
			quote := value[0]
			end := strings.IndexByte(value[1:], quote)
			if end < 0 {
				continue // unterminated quote; do not guess
			}
			// Everything after the closing quote is a trailing comment.
			value = value[1 : 1+end]
		} else if cut := strings.Index(value, " #"); cut >= 0 {
			value = strings.TrimSpace(value[:cut])
		} else if cut := strings.Index(value, "\t#"); cut >= 0 {
			value = strings.TrimSpace(value[:cut])
		}
		if value == "" {
			continue
		}
		values[name] = value
	}
	return values
}

// isAgentCredentialVar reports whether a name matches <FAMILY>_AGENT_<N>.
func isAgentCredentialVar(name string) bool {
	idx := strings.LastIndex(name, "_AGENT_")
	if idx <= 0 {
		return false
	}
	suffix := name[idx+len("_AGENT_"):]
	if suffix == "" {
		return false
	}
	for _, r := range suffix {
		if r < '0' || r > '9' {
			return false
		}
	}
	return true
}

func isEnvName(name string) bool {
	if name == "" {
		return false
	}
	for i, r := range name {
		switch {
		case r == '_':
		case r >= 'A' && r <= 'Z':
		case r >= 'a' && r <= 'z':
		case i > 0 && r >= '0' && r <= '9':
		default:
			return false
		}
	}
	return true
}
