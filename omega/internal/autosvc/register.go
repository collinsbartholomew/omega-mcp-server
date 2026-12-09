package autosvc

// register.go implements `omega-auto-services register`, the one command that
// takes credentials for any number of providers and lets the tool do the rest:
// the keys are stored in the machine-local keys file the daemon already reads,
// the accounts are discovered from them on the next load, and every client
// config, allowlist and the bridge catalog are rewritten from there.
//
//	omega-auto-services register \
//	  'provider("nvidia") key("nvapi-...")' \
//	  'provider("hms") key("hms-...")'
//
// A provider given more than once fills the next account slot, so six
// 100milionseek keys register as hms1..hms6 exactly as the <FAMILY>_AGENT_<N>
// convention describes.

import (
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"

	"omega/internal/settings"
)

// registerUsage is printed for an empty or malformed register invocation.
const registerUsage = `usage: omega-auto-services register 'provider(\"nvidia\") key(\"nvapi-...\")' [...]
       omega-auto-services register --list          # show what is registered (keys redacted)

Each argument takes a provider name (display name, family prefix or family id)
and the key for one account. A provider named more than once fills the next
account slot, so the six 100milionseek keys become hms1..hms6. Keys are stored
in the machine-local keys file and every client config is rewritten after.`

// registerEntry is one parsed provider/key pair.
type registerEntry struct {
	Provider string
	Key      string
}

// parseRegisterEntry parses `provider(\"name\") key(\"value\")`, tolerating the
// quoting and spacing a shell leaves behind. It returns an error naming the
// offending argument, because a mistyped command that silently registers
// nothing is worse than a loud failure.
func parseRegisterEntry(arg string) (registerEntry, error) {
	provider, err := registerField(arg, "provider")
	if err != nil {
		return registerEntry{}, err
	}
	key, err := registerField(arg, "key")
	if err != nil {
		return registerEntry{}, err
	}
	if provider == "" || key == "" {
		return registerEntry{}, fmt.Errorf("%q: both provider() and key() must carry a value", arg)
	}
	return registerEntry{Provider: provider, Key: key}, nil
}

// registerField extracts the value of `name(\"value\")` from one argument.
func registerField(arg, name string) (string, error) {
	lower := strings.ToLower(arg)
	idx := strings.Index(lower, name+"(")
	if idx < 0 {
		return "", fmt.Errorf("%q: missing %s(\"...\")", arg, name)
	}
	rest := arg[idx+len(name)+1:]
	end := strings.Index(rest, ")")
	if end < 0 {
		return "", fmt.Errorf("%q: %s(\"...\") is not closed", arg, name)
	}
	value := strings.TrimSpace(rest[:end])
	value = strings.Trim(value, `"'`)
	return value, nil
}

// registerFamilies is the family list the register command matches names
// against, in a stable order.
func registerFamilies(s settings.Settings) []settings.Family {
	families := append([]settings.Family(nil), s.Providers.Families...)
	sort.Slice(families, func(i, j int) bool { return families[i].DisplayName < families[j].DisplayName })
	return families
}

// registerFamilyNames lists the names a provider may be given as.
func registerFamilyNames(families []settings.Family) []string {
	names := make([]string, 0, len(families))
	for _, family := range families {
		names = append(names, family.DisplayName)
	}
	return names
}

// registerFamily resolves a user-provided provider name to a family. Display
// name, prefix and family id all work, case-insensitively, because an operator
// types "nvidia", "HMS" or "100milionseek" interchangeably.
func registerFamily(families []settings.Family, name string) (settings.Family, bool) {
	want := strings.ToLower(strings.TrimSpace(name))
	for _, family := range families {
		for _, candidate := range []string{family.DisplayName, family.Prefix, family.Prefix} {
			if strings.ToLower(strings.TrimSpace(candidate)) == want {
				return family, true
			}
		}
	}
	return settings.Family{}, false
}

// registerKeyProblem reports why a key does not fit its family, or "" when it
// does. A mismatched key is a warning, not a refusal: the provider may accept a
// format this tool has not seen, and refusing would block a working key.
func registerKeyProblem(key string, family settings.Family) string {
	trimmed := strings.TrimSpace(key)
	if trimmed == "" {
		return "the key is empty"
	}
	if prefix := strings.TrimSpace(family.KeyPrefix); prefix != "" && !strings.HasPrefix(trimmed, prefix) {
		return fmt.Sprintf("expected the %s prefix; the provider may answer 401", prefix)
	}
	if strings.ContainsAny(trimmed, " \t\r\n") {
		return "the key contains whitespace"
	}
	return ""
}

// nextAccountVar picks the variable name a new account for this family takes:
// the first <PREFIX>_AGENT_<N> slot not already in the keys file and not
// already in the environment, so registering a second key never overwrites the
// first. The second return value names the slot a duplicate key already holds.
func nextAccountVar(path string, existing map[string]string, family settings.Family) (string, string) {
	prefix := strings.ToUpper(strings.TrimSpace(family.Prefix))
	for n := 1; n <= maxAccountSlots; n++ {
		varName := prefix + "_AGENT_" + strconv.Itoa(n)
		if _, inFile := existing[varName]; inFile {
			continue
		}
		if value := strings.TrimSpace(os.Getenv(varName)); value != "" {
			continue
		}
		return varName, ""
	}
	return prefix + "_AGENT_1", ""
}

// maxAccountSlots bounds the account numbering a family can grow to, matching
// the discovery scan.
const maxAccountSlots = 99

// registerKeys writes the keys into the keys file and rewrites every client
// config from the resulting account set.
func registerKeys(cfg Config, entries []registerEntry, logger *slog.Logger) error {
	settingsObj, err := settings.Load(cfg.SettingsPath, defaultLookup())
	if err != nil {
		return err
	}
	path := strings.TrimSpace(settingsObj.Providers.KeysFile)
	if path == "" {
		path = defaultKeysFilePath(cfg)
	}
	existing, err := readRegisteredKeys(path)
	if err != nil && !os.IsNotExist(err) {
		return err
	}
	families := registerFamilies(settingsObj)
	assigned := make([]string, 0, len(entries))
	for _, entry := range entries {
		family, ok := registerFamily(families, entry.Provider)
		if !ok {
			return fmt.Errorf("unknown provider %q; known: %s", entry.Provider, strings.Join(registerFamilyNames(families), ", "))
		}
		if problem := registerKeyProblem(entry.Key, family); problem != "" {
			logger.Warn("key does not match the provider's format", "provider", family.DisplayName, "problem", problem)
		}
		varName, _ := nextAccountVar(path, existing, family)
		if existingKey, clash := existing[varName]; clash && existingKey == entry.Key {
			logger.Info("key already registered", "variable", varName)
			continue
		}
		existing[varName] = entry.Key
		assigned = append(assigned, varName)
	}
	if len(assigned) == 0 {
		logger.Info("nothing new to register")
		return nil
	}
	if err := writeRegisteredKeys(path, existing, logger); err != nil {
		return err
	}
	// The daemon only reads a keys file the settings name, so a first register
	// points the setting at the file it just wrote; later registrations find it
	// already set and leave it alone.
	if strings.TrimSpace(settingsObj.Providers.KeysFile) == "" {
		settingsObj.Providers.KeysFile = path
		if err := settings.Save(cfg.SettingsPath, settingsObj); err != nil {
			return fmt.Errorf("pointing the settings at %s: %w", path, err)
		}
		logger.Info("settings updated", "providers.keys_file", path)
	}
	logger.Info("keys stored", "path", path, "registered", len(assigned))
	// Reload the configuration the way the daemon does, then rewrite every
	// client config from the accounts these keys define.
	reloadedSettings, err := settings.Load(cfg.SettingsPath, defaultLookup())
	if err != nil {
		return err
	}
	reloaded := configFromSettings(reloadedSettings, defaultLookup(), cfg.SettingsPath)
	for _, warning := range reloaded.Warnings {
		logger.Warn("provider discovery", "warning", warning)
	}
	logger.Info("accounts discovered", "accounts", len(reloaded.Providers))
	for _, varName := range assigned {
		logger.Info("registered", "variable", varName)
	}
	writeClientConfigs(reloaded, logger)
	return nil
}

// defaultKeysFilePath is the machine-local keys file the tool owns: next to the
// settings file, so a machine's credentials never travel with the repository.
func defaultKeysFilePath(cfg Config) string {
	if strings.TrimSpace(cfg.SettingsPath) != "" {
		return filepath.Join(filepath.Dir(cfg.SettingsPath), "keys.env")
	}
	home, err := os.UserHomeDir()
	if err != nil || home == "" {
		return "keys.env"
	}
	return filepath.Join(home, ".config", "omega", "keys.env")
}

// readRegisteredKeys reads the keys file into a map. A missing file is an empty
// map, because registering the first key is the common case.
func readRegisteredKeys(path string) (map[string]string, error) {
	data, err := readLimited(path, 1<<20)
	if err != nil {
		if os.IsNotExist(err) {
			return map[string]string{}, nil
		}
		return nil, err
	}
	keys := make(map[string]string)
	for _, rawLine := range strings.Split(string(data), "\n") {
		line := strings.TrimSpace(strings.TrimSuffix(rawLine, "\r"))
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		line = strings.TrimPrefix(line, "export ")
		name, value, ok := strings.Cut(line, "=")
		if !ok {
			continue
		}
		name = strings.TrimSpace(name)
		value = strings.TrimSpace(value)
		// A value may be quoted, may carry a trailing comment, or both:
		// "nvapi-b", nvapi-b, and 'nvapi-b' # note all mean the same key.
		// The comment is stripped first so a quoted value behind one still
		// loses its quotes.
		if !keyFileQuoted(value) {
			if cut := strings.Index(value, " #"); cut >= 0 {
				value = strings.TrimSpace(value[:cut])
			}
			if cut := strings.Index(value, "\t#"); cut >= 0 {
				value = strings.TrimSpace(value[:cut])
			}
		}
		if keyFileQuoted(value) {
			value = value[1 : len(value)-1]
		}
		if name != "" && value != "" {
			keys[name] = value
		}
	}
	return keys, nil
}

// writeRegisteredKeys writes the keys file in a stable order, 0600, with a
// backup, so a register never loses the keys it already holds.
func writeRegisteredKeys(path string, keys map[string]string, logger *slog.Logger) error {
	names := make([]string, 0, len(keys))
	for name := range keys {
		names = append(names, name)
	}
	sort.Strings(names)
	var body strings.Builder
	body.WriteString("# Managed by omega-auto-services. One <FAMILY>_AGENT_<N> key per line;\n")
	body.WriteString("# the daemon reads this file after the environment, so a GUI-launched\n")
	body.WriteString("# agent resolves the same credentials a shell does.\n")
	for _, name := range names {
		body.WriteString(name + "=" + keys[name] + "\n")
	}
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		return err
	}
	return backupAndWrite(path, []byte(body.String()), logger)
}

// printRegisteredKeys lists the registered accounts with their keys redacted.
func printRegisteredKeys(cfg Config) int {
	settingsObj, err := settings.Load(cfg.SettingsPath, defaultLookup())
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	path := strings.TrimSpace(settingsObj.Providers.KeysFile)
	if path == "" {
		path = defaultKeysFilePath(cfg)
	}
	keys, err := readRegisteredKeys(path)
	if err != nil {
		if os.IsNotExist(err) {
			fmt.Printf("no keys registered yet (%s does not exist)\n", path)
			return 0
		}
		fmt.Fprintln(os.Stderr, err)
		return 1
	}
	names := make([]string, 0, len(keys))
	for name := range keys {
		names = append(names, name)
	}
	sort.Strings(names)
	for _, name := range names {
		fmt.Printf("%-28s %s\n", name, redactKey(keys[name]))
	}
	return 0
}

// redactKey shows enough of a key to recognise it and nothing more.
func redactKey(key string) string {
	if len(key) <= 8 {
		return "****"
	}
	return key[:4] + "..." + key[len(key)-4:]
}

// runRegisterCommand implements the register command. It stores the keys and
// then hands every writer the same configuration the daemon would load, so the
// rest of the system (accounts, allowlists, client configs, bridge catalog)
// follows without a second step.
func runRegisterCommand(args []string, logger *slog.Logger) int {
	cfg, err := DefaultConfig()
	if err != nil {
		logger.Error("configuration error", "error", err)
		return 2
	}
	if len(args) == 1 && (args[0] == "--list" || args[0] == "list") {
		return printRegisteredKeys(cfg)
	}
	if len(args) == 0 {
		fmt.Fprintln(os.Stderr, registerUsage)
		return 2
	}
	entries := make([]registerEntry, 0, len(args))
	for _, arg := range args {
		entry, err := parseRegisterEntry(arg)
		if err != nil {
			fmt.Fprintln(os.Stderr, err)
			return 2
		}
		entries = append(entries, entry)
	}
	if err := registerKeys(cfg, entries, logger); err != nil {
		logger.Error("register failed", "error", err)
		return 1
	}
	return 0
}

// keyFileQuoted reports whether a value is wrapped in one pair of quotes.
func keyFileQuoted(value string) bool {
	if len(value) < 2 {
		return false
	}
	return (value[0] == '"' && value[len(value)-1] == '"') ||
		(value[0] == '\'' && value[len(value)-1] == '\'')
}
