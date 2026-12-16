package autosvc

import (
	"encoding/json"
	"fmt"
	"log/slog"
	"os"
	"strings"

	"omega/internal/settings"
)

// configUsage documents the settings commands.
func configUsage() {
	fmt.Fprintln(os.Stderr, "usage: omega-auto-services config <path|show|init|get|set|unset|validate|reset-defaults>")
	fmt.Fprintln(os.Stderr, "  path            print the settings file location")
	fmt.Fprintln(os.Stderr, "  show [--raw]    print the effective settings (defaults + file + env); secrets are masked unless --raw")
	fmt.Fprintln(os.Stderr, "  init [--force]  write a fresh settings file with every default")
	fmt.Fprintln(os.Stderr, "  get <key>       print one effective value (dot path, e.g. autoservices.interval)")
	fmt.Fprintln(os.Stderr, "  set <key> <v>   set one value in the file, then validate it")
	fmt.Fprintln(os.Stderr, "  unset <key>     remove a key from the file so the default applies again")
	fmt.Fprintln(os.Stderr, "  validate        validate the file without starting the daemon")
	fmt.Fprintln(os.Stderr, "  reset-defaults  overwrite the file with the built-in defaults")
}

// accountsPath is the one free-form section of the settings: the providers
// account map is keyed by credential variable name (NVIDIA_AGENT_1,
// TOKENHARBOR_AGENT_2, ...), so its keys cannot be checked against a fixed
// schema.
const accountsPath = "providers.accounts"

// runConfigCommand implements the `config` command group. It returns the exit
// code so Main can stay declarative.
func runConfigCommand(args []string, logger *slog.Logger) int {
	if len(args) == 0 {
		configUsage()
		return 2
	}
	lookup := defaultLookup()
	path := settings.Path(lookup)
	force := false
	raw := false
	for _, arg := range args[1:] {
		switch arg {
		case "--force", "-f":
			force = true
		case "--raw":
			raw = true
		}
	}

	fail := func(err error, what string) int {
		logger.Error(what, "error", err, "path", path)
		return 1
	}

	switch args[0] {
	case "path":
		fmt.Println(path)
		return 0
	case "show":
		loaded, err := settings.Load(path, lookup)
		if err != nil {
			return fail(err, "settings are invalid")
		}
		if !raw {
			loaded = loaded.Redacted()
		}
		out, err := json.MarshalIndent(loaded, "", "  ")
		if err != nil {
			return fail(err, "could not encode settings")
		}
		fmt.Println(string(out))
		return 0
	case "validate":
		if _, err := settings.Load(path, lookup); err != nil {
			return fail(err, "settings are invalid")
		}
		fmt.Println("ok")
		return 0
	case "init", "reset-defaults":
		if !force {
			if _, err := os.Stat(path); err == nil {
				fmt.Fprintf(os.Stderr, "%s already exists; pass --force to overwrite it\n", path)
				return 1
			}
		}
		// The generated file must match the paths the daemon uses, so the
		// defaults are built with the same XDG-aware lookup.
		if err := settings.Save(path, settings.DefaultsFor(settingsHome(lookup), lookup)); err != nil {
			return fail(err, "could not write defaults")
		}
		fmt.Println(path)
		return 0
	case "get":
		if len(args) < 2 {
			configUsage()
			return 2
		}
		loaded, err := settings.Load(path, lookup)
		if err != nil {
			return fail(err, "settings are invalid")
		}
		if !raw {
			loaded = loaded.Redacted()
		}
		doc, err := toDocument(loaded)
		if err != nil {
			return fail(err, "could not encode settings")
		}
		value, found := documentGet(doc, args[1])
		if !found {
			fmt.Fprintf(os.Stderr, "no such setting: %s\n", args[1])
			return 1
		}
		out, err := json.Marshal(value)
		if err != nil {
			return fail(err, "could not encode value")
		}
		fmt.Println(string(out))
		return 0
	case "set", "unset":
		if len(args) < 2 || (args[0] == "set" && len(args) < 3) {
			configUsage()
			return 2
		}
		// Edits work on the raw file overlay: the file keeps exactly the
		// keys the user wrote, so `unset` can remove a key (the default
		// applies again) and `set` never materializes unrelated defaults.
		base := settings.DefaultsFor(settingsHome(lookup), lookup)
		overlay, err := settings.ReadOverlay(path)
		if err != nil {
			return fail(err, "could not read settings file")
		}
		shape, err := shapeDocument(base)
		if err != nil {
			return fail(err, "could not encode defaults")
		}
		if args[0] == "set" {
			overlay, err = setOverlayValue(overlay, shape, args[1], coerceValue(args[2]))
		} else {
			overlay, err = unsetOverlayValue(overlay, shape, args[1])
		}
		if err != nil {
			fmt.Fprintln(os.Stderr, err)
			return 1
		}
		// Validation happens before the file is touched: an invalid edit
		// never lands.
		if _, err := base.MergeOverlay(overlay); err != nil {
			fmt.Fprintf(os.Stderr, "the change produces invalid settings: %v\n", err)
			return 1
		}
		if err := settings.WriteOverlay(path, overlay); err != nil {
			return fail(err, "could not write settings")
		}
		fmt.Println(path)
		return 0
	case "help", "-h", "--help":
		configUsage()
		return 0
	default:
		fmt.Fprintf(os.Stderr, "unknown config command %q\n", args[0])
		configUsage()
		return 2
	}
}

// settingsHome resolves HOME for the defaults base.
func settingsHome(lookup func(string) string) string {
	if home := strings.TrimSpace(lookup("HOME")); home != "" {
		return home
	}
	home, _ := os.UserHomeDir()
	return home
}

func toDocument(s settings.Settings) (map[string]any, error) {
	raw, err := json.Marshal(s)
	if err != nil {
		return nil, err
	}
	var doc map[string]any
	if err := json.Unmarshal(raw, &doc); err != nil {
		return nil, err
	}
	// JSON drops a nil slice entirely, which would hide every list setting
	// (mcp.models, chatgpt_accounts) from the schema; an empty list states
	// "this key exists".
	mcp, _ := doc["mcp"].(map[string]any)
	if mcp != nil {
		if _, ok := mcp["models"]; !ok {
			mcp["models"] = []any{}
		}
	}
	clients, _ := doc["clients"].(map[string]any)
	if clients != nil {
		if codex, _ := clients["codex"].(map[string]any); codex != nil {
			if _, ok := codex["chatgpt_accounts"]; !ok {
				codex["chatgpt_accounts"] = []any{}
			}
		}
	}
	return doc, nil
}

// shapeDocument builds the schema of the settings: the defaults encoded as a
// generic document. It tells `set` and `unset` which key paths exist, so a
// typo fails loudly instead of writing a key nothing reads.
//
// A JSON document cannot express "this list exists but is empty", so every
// slice the schema declares is materialised here as an empty list; otherwise a
// list setting (mcp.models, chatgpt_accounts) could never be written.
func shapeDocument(base settings.Settings) (map[string]any, error) {
	// JSON cannot express "this list exists but is empty", so a nil slice is
	// dropped from the document and the setting could never be written. The
	// schema therefore materialises the list settings it knows about.
	const listPaths = `{"clients":{"codex":{"chatgpt_accounts":[]},"mcp":{"models":[]}}}`
	// A string setting tagged omitempty is empty in the defaults, so it drops
	// out of the document too and `config set` reports it as unknown - exactly
	// backwards for a key the operator must set once, like the pinned release
	// signing key. These paths are materialised empty so they can be written.
	const emptyStringPaths = `{"update":{"public_key":""},"agents":{"default_account":"","default_model":""}}`
	doc, err := toDocument(base)
	if err != nil {
		return nil, err
	}
	var lists map[string]any
	if err := json.Unmarshal([]byte(listPaths), &lists); err != nil {
		return nil, err
	}
	mergeShapeLists(doc, lists)
	var empties map[string]any
	if err := json.Unmarshal([]byte(emptyStringPaths), &empties); err != nil {
		return nil, err
	}
	mergeShapeLists(doc, empties)
	// The account map is free-form: its keys are credential variable names.
	providers, _ := doc["providers"].(map[string]any)
	if providers == nil {
		providers = map[string]any{}
		doc["providers"] = providers
	}
	if _, ok := providers["accounts"]; !ok {
		providers["accounts"] = map[string]any{}
	}
	return doc, nil
}

// mergeShapeLists copies empty lists from src into dst where dst lacks the key
// or holds a JSON null (a nil slice marshals as null, which is not a list the
// walker can enter).
func mergeShapeLists(dst, src map[string]any) {
	for key, value := range src {
		target, ok := dst[key]
		if !ok || target == nil {
			dst[key] = value
			continue
		}
		dstMap, dstOK := target.(map[string]any)
		srcMap, srcOK := value.(map[string]any)
		if dstOK && srcOK {
			mergeShapeLists(dstMap, srcMap)
		}
	}
}

// documentGet walks a dot path ("providers.families.0.enabled").
func documentGet(doc map[string]any, path string) (any, bool) {
	current := any(doc)
	for _, part := range strings.Split(path, ".") {
		switch node := current.(type) {
		case map[string]any:
			value, ok := node[part]
			if !ok {
				return nil, false
			}
			current = value
		case []any:
			index, err := parseIndex(part)
			if err != nil {
				return nil, false
			}
			current = node[index]
		default:
			return nil, false
		}
	}
	return current, true
}

// setOverlayValue sets one key in the raw file overlay.
//
// The overlay and the schema are walked in parallel: the overlay holds the
// file's own values, the schema knows which key paths exist. Intermediate
// objects are created on demand, so only the edited path is written and the
// defaults are never materialized into the file.
func setOverlayValue(overlay, shape map[string]any, path string, value any) (map[string]any, error) {
	parts := strings.Split(path, ".")
	if len(parts) == 0 || parts[0] == "" {
		return nil, fmt.Errorf("empty setting path")
	}
	node, err := setInNode(overlay, shape, parts, "", value)
	if err != nil {
		return nil, err
	}
	updated, ok := node.(map[string]any)
	if !ok {
		return nil, fmt.Errorf("no such setting: %s", path)
	}
	return updated, nil
}

func setInNode(node, shape any, parts []string, prefix string, value any) (any, error) {
	if len(parts) == 0 {
		return nil, fmt.Errorf("empty setting path")
	}
	part := parts[0]
	last := len(parts) == 1
	freeform := isFreeformPath(prefix)

	switch container := node.(type) {
	case map[string]any:
		shapeMap, _ := shape.(map[string]any)
		if last {
			if !freeform {
				if _, known := shapeMap[part]; !known {
					return nil, fmt.Errorf("no such setting: %s", joinPath(prefix, part))
				}
			}
			container[part] = value
			return container, nil
		}
		childShape, ok := shapeMap[part]
		if !ok {
			if !freeform {
				return nil, fmt.Errorf("no such setting: %s", joinPath(prefix, part))
			}
			childShape = map[string]any{}
		}
		if freeform {
			// The account map holds plain strings; there is nothing below it.
			return nil, fmt.Errorf("no such setting: %s", joinPath(prefix, part))
		}
		child, exists := container[part]
		// A JSON null (a list setting that was never filled) is an empty
		// container, not an unknown key; the next path element decides whether
		// it is a list or a map when the schema's own value is null too.
		if !exists || child == nil {
			if isIndexLike(peekNextPart(parts)) {
				childShape = []any{}
			} else if childShape == nil {
				childShape = map[string]any{}
			}
			switch childShape.(type) {
			case map[string]any:
				child = map[string]any{}
			case []any:
				child = []any{}
			default:
				return nil, fmt.Errorf("no such setting: %s", joinPath(prefix, part))
			}
			container[part] = child
		}
		updated, err := setInNode(child, childShape, parts[1:], joinPath(prefix, part), value)
		if err != nil {
			return nil, err
		}
		container[part] = updated
		return container, nil
	case []any:
		index, err := parseIndex(part)
		if err != nil {
			return nil, err
		}
		// The file's list can be shorter than the element being written (the
		// settings were just introduced), so the list grows to the index and
		// the elements in between stay nil (the CLI fills them).
		shapeList, _ := shape.([]any)
		for index >= len(container) {
			container = append(container, nil)
		}
		for index >= len(shapeList) {
			shapeList = append(shapeList, nil)
		}
		if index >= len(shapeList) {
			return nil, fmt.Errorf("no such setting: %s", joinPath(prefix, part))
		}
		if last {
			container[index] = value
			return container, nil
		}
		updated, err := setInNode(container[index], shapeList[index], parts[1:], joinPath(prefix, part), value)
		if err != nil {
			return nil, err
		}
		container[index] = updated
		return container, nil
	default:
		return nil, fmt.Errorf("no such setting: %s", joinPath(prefix, part))
	}
}

// unsetOverlayValue removes one key from the raw file overlay, so the default
// applies again. A key that is not in the file is an error: the caller asked
// to remove something that was never set.
func unsetOverlayValue(overlay, shape map[string]any, path string) (map[string]any, error) {
	parts := strings.Split(path, ".")
	if len(parts) == 0 || parts[0] == "" {
		return nil, fmt.Errorf("empty setting path")
	}
	node, err := unsetInNode(overlay, shape, parts, "")
	if err != nil {
		return nil, err
	}
	updated, ok := node.(map[string]any)
	if !ok {
		return nil, fmt.Errorf("no such setting: %s", path)
	}
	return updated, nil
}

func unsetInNode(node, shape any, parts []string, prefix string) (any, error) {
	if len(parts) == 0 {
		return nil, fmt.Errorf("empty setting path")
	}
	part := parts[0]
	last := len(parts) == 1

	switch container := node.(type) {
	case map[string]any:
		child, exists := container[part]
		if !exists {
			return nil, fmt.Errorf("%s is not set in the settings file", joinPath(prefix, part))
		}
		if last {
			delete(container, part)
			return container, nil
		}
		shapeMap, _ := shape.(map[string]any)
		childShape, ok := shapeMap[part]
		if !ok {
			return nil, fmt.Errorf("no such setting: %s", joinPath(prefix, part))
		}
		updated, err := unsetInNode(child, childShape, parts[1:], joinPath(prefix, part))
		if err != nil {
			return nil, err
		}
		container[part] = updated
		return container, nil
	case []any:
		index, err := parseIndex(part)
		if err != nil {
			return nil, err
		}
		if last {
			// Removing a list element shifts the following indexes; the
			// validation after the edit rejects an inconsistent list.
			out := make([]any, 0, len(container)-1)
			out = append(out, container[:index]...)
			out = append(out, container[index+1:]...)
			return out, nil
		}
		shapeList, _ := shape.([]any)
		if index >= len(shapeList) {
			return nil, fmt.Errorf("no such setting: %s", joinPath(prefix, part))
		}
		updated, err := unsetInNode(container[index], shapeList[index], parts[1:], joinPath(prefix, part))
		if err != nil {
			return nil, err
		}
		container[index] = updated
		return container, nil
	default:
		return nil, fmt.Errorf("no such setting: %s", joinPath(prefix, part))
	}
}

// isFreeformPath reports whether the keys below the given path are free-form
// (the providers account map is keyed by credential variable name).
func isFreeformPath(prefix string) bool {
	return prefix == accountsPath
}

func joinPath(prefix, part string) string {
	if prefix == "" {
		return part
	}
	return prefix + "." + part
}

// parseIndex validates the numeric form of a list index; the bound is checked
// by the caller, which grows the list on demand.
func parseIndex(part string) (int, error) {
	index := 0
	if _, err := fmt.Sscanf(part, "%d", &index); err != nil || index < 0 || index > 1024 {
		return 0, fmt.Errorf("invalid list index %q", part)
	}
	return index, nil
}

// coerceValue converts a command-line value to the JSON type the field has:
// booleans, numbers, arrays/objects (JSON), otherwise a plain string.
func coerceValue(raw string) any {
	switch strings.ToLower(strings.TrimSpace(raw)) {
	case "true":
		return true
	case "false":
		return false
	}
	if strings.HasPrefix(raw, "[") || strings.HasPrefix(raw, "{") || strings.HasPrefix(raw, `"`) {
		var decoded any
		if err := json.Unmarshal([]byte(raw), &decoded); err == nil {
			return decoded
		}
	}
	// json.Unmarshal rejects trailing data, unlike a streaming decoder, so
	// "5m" stays a duration string instead of being read as the number 5.
	var number json.Number
	if err := json.Unmarshal([]byte(raw), &number); err == nil {
		return number
	}
	return raw
}

// isIndexLike reports whether a path element addresses a list element.
func isIndexLike(part string) bool {
	if part == "" {
		return false
	}
	for _, r := range part {
		if r < '0' || r > '9' {
			return false
		}
	}
	return true
}

// peekNextPart returns the element after the one being walked.
func peekNextPart(parts []string) string {
	if len(parts) < 2 {
		return ""
	}
	return parts[1]
}
