package autosvc

import (
	"encoding/json"
	"errors"
	"fmt"
	"strconv"
	"strings"
)

// clientKeys returns an apiKey reference suitable for a client config ("$VAR")
// plus the literal key some clients store in their credential file.
func clientKeys(p Provider) (ref, literal string, err error) {
	if p.KeyFile != "" {
		name, nameErr := firstExportedVarName(p.KeyFile)
		if nameErr != nil {
			return "", "", nameErr
		}
		key, keyErr := readKeyFile(p.KeyFile, name)
		if keyErr != nil {
			return "", "", keyErr
		}
		return "$" + name, key, nil
	}
	if p.Key != "" {
		if p.KeyVar != "" {
			return "$" + p.KeyVar, p.Key, nil
		}
		return p.Key, p.Key, nil
	}
	return "", "", errors.New("no API key configured (no environment variable, no key file)")
}

// marshalClientDoc renders a raw JSON document with a stable trailing newline.
func marshalClientDoc(doc map[string]json.RawMessage) ([]byte, error) {
	out, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return nil, err
	}
	return append(out, '\n'), nil
}

// providerBaseURL prefers the provider's own endpoint so a second gateway
// (Token Harbor) does not get pointed at NVIDIA's API. It falls back to the
// configured default for providers that only set a shared base URL.
func providerBaseURL(p Provider, fallback string) string {
	if base := strings.TrimSpace(p.ClientBaseURL); base != "" {
		return base
	}
	if base := strings.TrimSpace(p.BaseURL); base != "" {
		return base
	}
	return fallback
}

// firstExportedVarName returns the name of the first "export NAME=..." line.
func firstExportedVarName(path string) (string, error) {
	data, err := readLimited(path, 1<<20)
	if err != nil {
		return "", err
	}
	for _, rawLine := range strings.Split(string(data), "\n") {
		line := strings.TrimSpace(rawLine)
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		line = strings.TrimPrefix(line, "export")
		line = strings.TrimSpace(line)
		name, _, ok := strings.Cut(line, "=")
		if !ok {
			continue
		}
		name = strings.TrimSpace(name)
		if name != "" {
			return name, nil
		}
	}
	return "", fmt.Errorf("no exported variable found in %s", path)
}

// rcModelEntry is one parsed "model add" line from a Crush allowlist.
type rcModelEntry struct {
	ID            string
	Name          string
	SupportsImage bool
	Reasoning     bool
	ContextWindow int
	MaxTokens     int
	Thinking      bool
}

// parseRCEntries parses every "model add '<provider>/<id>' [flags]" line.
func parseRCEntries(path, providerID string) ([]rcModelEntry, error) {
	data, err := readLimited(path, 8<<20)
	if err != nil {
		return nil, err
	}
	prefix := providerID + "/"
	var entries []rcModelEntry
	for _, rawLine := range strings.Split(string(data), "\n") {
		line := strings.TrimSpace(rawLine)
		if line == "" || strings.HasPrefix(line, "#") || !strings.HasPrefix(line, "model add") {
			continue
		}
		tokens, err := splitShellTokens(strings.TrimSpace(strings.TrimPrefix(line, "model add")))
		if err != nil {
			return nil, fmt.Errorf("%s: %w", path, err)
		}
		if len(tokens) == 0 {
			return nil, fmt.Errorf("%s: model add without a model reference", path)
		}
		ref := tokens[0]
		if !strings.HasPrefix(ref, prefix) {
			continue
		}
		entry := rcModelEntry{ID: strings.TrimPrefix(ref, prefix)}
		if entry.ID == "" {
			return nil, fmt.Errorf("%s: model add with empty model id", path)
		}
		if err := applyRCFlags(&entry, tokens[1:]); err != nil {
			return nil, fmt.Errorf("%s: model %s: %w", path, entry.ID, err)
		}
		entries = append(entries, entry)
	}
	return entries, nil
}

// valueFlags are "--flag value" pairs; boolFlags are "--flag [value]".
var rcValueFlags = map[string]func(*rcModelEntry, string){
	"--name":               func(e *rcModelEntry, v string) { e.Name = v },
	"--context-window":     func(e *rcModelEntry, v string) { e.ContextWindow = atoiClamped(v) },
	"--default-max-tokens": func(e *rcModelEntry, v string) { e.MaxTokens = atoiClamped(v) },
}

func applyRCFlags(e *rcModelEntry, tokens []string) error {
	for i := 0; i < len(tokens); i++ {
		flag := tokens[i]
		if !strings.HasPrefix(flag, "--") {
			return fmt.Errorf("unexpected argument %q", flag)
		}
		switch flag {
		case "--supports-images":
			if i+1 < len(tokens) && !strings.HasPrefix(tokens[i+1], "--") {
				e.SupportsImage = tokens[i+1] == "true"
				i++
			}
		case "--reasoning-effort":
			e.Reasoning = true
			if i+1 < len(tokens) && !strings.HasPrefix(tokens[i+1], "--") {
				i++
			}
		case "--thinking":
			// "--thinking toggleable" marks a model whose reasoning can be
			// switched off; "--thinking never" is not emitted by the writer.
			e.Reasoning = true
			if i+1 < len(tokens) && !strings.HasPrefix(tokens[i+1], "--") {
				e.Thinking = tokens[i+1] != "never"
				i++
			}
		default:
			if setter, ok := rcValueFlags[flag]; ok {
				if i+1 >= len(tokens) || strings.HasPrefix(tokens[i+1], "--") {
					return fmt.Errorf("flag %s requires a value", flag)
				}
				setter(e, tokens[i+1])
				i++
			} else if i+1 < len(tokens) && !strings.HasPrefix(tokens[i+1], "--") {
				i++ // unknown flag with a value; ignore both
			}
		}
	}
	return nil
}

func atoiClamped(v string) int {
	n, err := strconv.Atoi(strings.TrimSpace(v))
	if err != nil || n < 0 {
		return 0
	}
	return n
}

// splitShellTokens splits on whitespace, honoring single and double quotes.
func splitShellTokens(input string) ([]string, error) {
	var tokens []string
	i := 0
	for i < len(input) {
		for i < len(input) && (input[i] == ' ' || input[i] == '\t') {
			i++
		}
		if i >= len(input) {
			break
		}
		var sb strings.Builder
		quote := byte(0)
		for i < len(input) {
			c := input[i]
			if quote == 0 && (c == '\'' || c == '"') {
				quote = c
				i++
				continue
			}
			if quote != 0 && c == quote {
				quote = 0
				i++
				continue
			}
			if quote == 0 && (c == ' ' || c == '\t') {
				break
			}
			sb.WriteByte(c)
			i++
		}
		if quote != 0 {
			return nil, errors.New("unterminated quote")
		}
		tokens = append(tokens, sb.String())
	}
	return tokens, nil
}

func copyFile(src, dst string) error {
	data, err := readLimited(src, 64<<20)
	if err != nil {
		return err
	}
	return atomicWrite(dst, data, 0o600)
}
