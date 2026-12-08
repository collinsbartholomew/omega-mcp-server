package autosvc

import (
	"fmt"
	"log/slog"
	"strings"
)

func readKeyFile(path, varName string) (string, error) {
	data, err := readLimited(path, 1<<20)
	if err != nil {
		return "", err
	}

	var value string
	found := false
	for _, rawLine := range strings.Split(string(data), "\n") {
		line := strings.TrimSpace(strings.TrimSuffix(rawLine, "\r"))
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		if strings.HasPrefix(line, "export") {
			rest := strings.TrimPrefix(line, "export")
			if rest != "" && (rest[0] == ' ' || rest[0] == '\t') {
				line = strings.TrimSpace(rest)
			}
		}
		key, val, ok := strings.Cut(line, "=")
		if !ok || strings.TrimSpace(key) != varName {
			continue
		}
		val = strings.TrimSpace(val)
		quoted := false
		if len(val) >= 2 {
			if (val[0] == '"' && val[len(val)-1] == '"') || (val[0] == '\'' && val[len(val)-1] == '\'') {
				val = val[1 : len(val)-1]
				quoted = true
			}
		}
		if !quoted {
			if cut := strings.Index(val, " #"); cut >= 0 {
				val = strings.TrimSpace(val[:cut])
			}
			if cut := strings.Index(val, "\t#"); cut >= 0 {
				val = strings.TrimSpace(val[:cut])
			}
		}
		value = val
		found = true
	}
	if !found || value == "" {
		return "", fmt.Errorf("%s not found in %s", varName, path)
	}
	return value, nil
}

func loadProviderKey(provider Provider, logger *slog.Logger) (string, error) {
	if provider.Key != "" {
		return provider.Key, nil
	}
	// Fall back to key file
	if provider.KeyFile == "" {
		return "", fmt.Errorf("no API key configured for provider %s (no env key, no key file)", provider.ID)
	}
	// Key files name their variable after the account (NVIDIA_NIM_API_KEY,
	// NVIDIA_NIM_API_KEY_2, ... and TOKEN_HARBOR_API_KEY[_N] for Token Harbor).
	// The historical default keeps providers without an explicit KeyVar working.
	varName := provider.KeyVar
	if varName == "" {
		varName = "NVIDIA_NIM_API_KEY"
	}
	checkKeyPermissions(provider.KeyFile, logger)
	key, err := readKeyFile(provider.KeyFile, varName)
	if err != nil {
		return "", fmt.Errorf("provider %s: %w", provider.ID, err)
	}
	return key, nil
}
