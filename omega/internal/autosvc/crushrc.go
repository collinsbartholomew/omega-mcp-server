package autosvc

import (
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"

	"omega/internal/settings"
)

// crushrc.go owns the provider half of ~/.config/crush/crushrc. The daemon
// already owns <id>-models.rc allowlists; owning the provider blocks too means
// a fresh machine is fully configured by one sync and a removed account cannot
// leave a dead provider behind. The block contains no literal key: Crush reads
// each provider's <FAMILY>_AGENT_<N> variable at launch.

const (
	crushBegin = "# >>> omega managed providers (do not edit this block) >>>"
	crushEnd   = "# <<< omega managed providers <<<"
)

func WriteCrushrc(cfg Config, logger *slog.Logger) error {
	target := cfg.Clients.Crush
	if !target.Enabled || !clientInstalled(target.Path, target.OnlyIfInstalled) {
		return nil
	}
	if target.Path == "" {
		return errors.New("crush rc path is not configured")
	}
	providers := append([]Provider(nil), cfg.Providers...)
	sort.Slice(providers, func(i, j int) bool { return providers[i].ID < providers[j].ID })
	usable := make([]Provider, 0, len(providers))
	for _, provider := range providers {
		if !isEnvName(provider.KeyVar) || (provider.ClientBaseURL == "" && provider.BaseURL == "") {
			continue
		}
		usable = append(usable, provider)
	}
	if len(usable) == 0 {
		// A discovery failure must not erase a working file.
		return nil
	}

	// Bridge mode is the default: one provider entry pointing at the local
	// bridge, which holds every account key and rotates them. It is the only
	// mode that works for a Crush launched from a GUI (no shell exports), and
	// it needs no credential preamble at all. A direct mode client keeps the
	// per-account blocks below.
	if clientUsesBridge(target.Rotation) {
		return writeCrushrcBridge(cfg, target, logger)
	}

	var block strings.Builder
	block.WriteString(crushBegin + "\n")
	// Same rc fallback as the old hand-written file: a GUI launch may not see
	// the shell exports, so parse only credential lines when none is visible.
	families := map[string]bool{}
	for _, provider := range usable {
		if idx := strings.Index(provider.KeyVar, "_AGENT_"); idx > 0 {
			families[provider.KeyVar[:idx]] = true
		}
	}
	names := make([]string, 0, len(families))
	for family := range families {
		names = append(names, family)
	}
	sort.Strings(names)
	re := strings.Join(names, "|")
	if re != "" {
		// Credential lines are PARSED, never executed: a while/read loop with
		// parameter expansion and a charset check replaces the old
		// `eval "$(grep ...)"`, which allowed any payload the grep filters did
		// not catch (`;`, `|`, `&&`, redirects) to run in a GUI-launched Crush
		// that never executes the shell rc files itself.
		fmt.Fprintf(&block, "if [[ -z %s ]]; then\n", visibleCredentialTest(usable))
		block.WriteString("  for rc in \"$HOME/.zshrc\" \"$HOME/.zshenv\" \"$HOME/.bashrc\" \"$HOME/.profile\"; do\n")
		block.WriteString("    [[ -r \"$rc\" ]] || continue\n")
		block.WriteString("    while IFS= read -r omega_line; do\n")
		block.WriteString("      omega_line=\"${omega_line#\"${omega_line%%[![:space:]]*}\"}\"\n")
		block.WriteString("      omega_line=\"${omega_line#export }\"\n")
		block.WriteString("      omega_name=\"${omega_line%%=*}\"\n")
		block.WriteString("      omega_value=\"${omega_line#*=}\"\n")
		fmt.Fprintf(&block, "      case \"$omega_name\" in %s) ;; *) continue ;; esac\n", familyNameCases(names))
		block.WriteString("      case \"$omega_value\" in\n")
		block.WriteString("        \\\"*\\\"|\\'*\\') omega_value=\"${omega_value:1:${#omega_value}-2}\" ;;\n")
		block.WriteString("      esac\n")
		block.WriteString("      case \"$omega_value\" in *[!A-Za-z0-9._:+/=-]*) continue ;; esac\n")
		block.WriteString("      [[ -n \"$omega_value\" ]] || continue\n")
		block.WriteString("      export \"$omega_name=$omega_value\"\n")
		fmt.Fprintf(&block, "    done < <(grep -E '^[[:space:]]*(export[[:space:]]+)?(%s)_AGENT_[0-9]+[[:space:]]*=' \"$rc\" 2>/dev/null)\n", re)
		block.WriteString("  done\nfi\n")
	}
	timeout := int64((target.RequestTimeout.Duration() + time.Second - 1) / time.Second)
	if timeout <= 0 {
		timeout = 1500
	}
	fmt.Fprintf(&block, "option request-timeout %d\n\n", timeout)

	for _, provider := range usable {
		baseURL := provider.ClientBaseURL
		if strings.TrimSpace(baseURL) == "" {
			baseURL = provider.BaseURL
		}
		name := provider.Name
		if name == "" {
			name = provider.ID
		}
		// Crush reads the environment itself, so a key of the wrong family must
		// never reach the provider: NVIDIA answers any non-nvapi credential
		// with 401 "Invalid JWT serialization: Missing dot delimiter(s)", which
		// reads like an auth outage rather than a mis-exported variable.
		prefix := strings.TrimSpace(provider.KeyPrefix)
		fmt.Fprintf(&block, "if [[ -n \"${%s:-}\" ]]; then\n", provider.KeyVar)
		if prefix != "" {
			fmt.Fprintf(&block, "  if [[ \"${%s}\" == %s* ]]; then\n", provider.KeyVar, shellPatternLiteral(prefix))
		}
		fmt.Fprintf(&block, "  provider add %s \\\n", shellQuote(provider.ID))
		fmt.Fprintf(&block, "    --name %s \\\n", shellQuote(name))
		block.WriteString("    --type completions \\\n")
		fmt.Fprintf(&block, "    --base-url %s \\\n", shellQuote(baseURL))
		fmt.Fprintf(&block, "    --api-key %s \\\n", "\"${"+provider.KeyVar+"}\"")
		block.WriteString("    --discover-models false\n")
		rc := filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc")
		fmt.Fprintf(&block, "    if [[ -r %s ]]; then\n", shellQuote(rc))
		fmt.Fprintf(&block, "      source %s\n", shellQuote(rc))
		block.WriteString("    fi\n")
		if prefix != "" {
			block.WriteString("  else\n")
			fmt.Fprintf(&block, "    echo \"omega: %s does not look like a %s key; provider %s not added\" >&2\n",
				provider.KeyVar, prefix, provider.ID)
			block.WriteString("  fi\n")
		}
		block.WriteString("fi\n\n")
	}
	block.WriteString(crushEnd + "\n")

	existing, err := os.ReadFile(target.Path)
	if err != nil && !errors.Is(err, os.ErrNotExist) {
		return err
	}
	content := string(existing)
	if strings.TrimSpace(content) == "" {
		content = "#!/usr/bin/env bash\n# Generated by omega-auto-services; the managed block is rewritten on every sync.\n\n"
	}
	updated := replaceDelimitedBlock(content, crushBegin, crushEnd, block.String())
	return backupAndWrite(target.Path, []byte(updated), logger)
}

func visibleCredentialTest(providers []Provider) string {
	parts := make([]string, 0, len(providers))
	for _, provider := range providers {
		parts = append(parts, "${"+provider.KeyVar+":-}")
	}
	return "\"" + strings.Join(parts, "") + "\""
}

// familyNameCases renders the credential families as bash case patterns, so
// the rc fallback only ever exports a <FAMILY>_AGENT_<N> variable it knows.
func familyNameCases(names []string) string {
	patterns := make([]string, 0, len(names))
	for _, name := range names {
		patterns = append(patterns, name+"_AGENT_*")
	}
	return strings.Join(patterns, "|")
}

// shellPatternLiteral quotes the glob metacharacters of a literal string so it
// can be used as a bash [[ == pattern ]] suffix ("nvapi-*" matches every key
// that starts with the family prefix, and a prefix containing "*" or "["
// cannot smuggle a different match in).
func shellPatternLiteral(prefix string) string {
	var b strings.Builder
	for _, r := range prefix {
		switch r {
		case '*', '?', '[', ']':
			b.WriteByte('\\')
		}
		b.WriteRune(r)
	}
	return b.String()
}

// writeCrushrcBridge registers one Crush provider per family, each pointed at
// the local bridge with the bridge's own credential. This is what a normal
// provider endpoint looks like: a base URL and a key, no command to run and no
// environment variable to export, so a Crush launched from anywhere connects
// and runs. The model ids stay family-qualified because the bridge needs the
// family to pick the account, and the provider is named after the family so
// Crush's own "provider must be declared first" rule is satisfied.
func writeCrushrcBridge(cfg Config, target settings.CrushTarget, logger *slog.Logger) error {
	if strings.TrimSpace(cfg.BridgeToken) == "" {
		// Without the bridge's credential a bridge-pointed client could not
		// authenticate, so the direct blocks are the better answer.
		logger.Warn("bridge auth token is not configured; writing the direct provider blocks instead")
		return WriteCrushrc(cfg.withDirectRotation(), logger)
	}
	families, err := bridgeFamilyModels(cfg)
	if err != nil {
		return err
	}
	if len(families) == 0 {
		return nil
	}
	entries, err := bridgeModelEntries(cfg)
	if err != nil {
		return err
	}
	byFamily := map[string][]rcModelEntry{}
	for _, entry := range entries {
		family := entry.ID[:strings.Index(entry.ID, "/")]
		byFamily[family] = append(byFamily[family], entry)
	}
	names := make([]string, 0, len(families))
	for family := range families {
		names = append(names, family)
	}
	sort.Strings(names)

	var block strings.Builder
	block.WriteString(crushBegin + "\n")
	// The MCP surface is a default: Crush gets the omega server (the model
	// catalog, chat and limits tools) exactly as Claude and Antigravity do,
	// unless the operator turned the MCP off entirely.
	if cfg.MCPEnabled {
		exe := tokenCommandSelf
		if resolved, err := os.Executable(); err == nil && resolved != "" {
			exe = resolved
		}
		block.WriteString("mcp add omega \\\n")
		fmt.Fprintf(&block, "  --command %s \\\n", shellQuote(exe))
		// --args is repeated once per argument: crush reads each flag's single
		// value, so a space-separated list is parsed as an unknown flag. Only
		// the flags crush's parser accepts together are emitted: --env takes one
		// entry and conflicts with --timeout, so the timeout is left at crush's
		// own default (which is generous) and --env only names the settings file
		// when it is not the default location.
		// Only --command and repeated --args: crush's mcp add rejects every
		// other flag this writer tried (--env does not parse in any form,
		// --timeout conflicts with it), and the subcommand already resolves
		// the default settings path itself.
		block.WriteString("  --args bridge --args mcp\n\n")
	}
	base := bridgeBaseURL(cfg)
	for _, family := range names {
		if len(byFamily[family]) == 0 {
			continue
		}
		fmt.Fprintf(&block, "provider add %s \\\n", shellQuote(family))
		fmt.Fprintf(&block, "  --name %s \\\n", shellQuote(strings.ToUpper(family[:1])+family[1:]+" (Omega bridge)"))
		block.WriteString("  --type completions \\\n")
		fmt.Fprintf(&block, "  --base-url %s \\\n", shellQuote(base))
		// A plain literal credential: the bridge token, quoted for the shell.
		fmt.Fprintf(&block, "  --api-key %s \\\n", shellQuote(cfg.BridgeToken))
		block.WriteString("  --discover-models false\n")
		for _, entry := range byFamily[family] {
			block.WriteString(crushBridgeModelLine(entry))
		}
		block.WriteString("\n")
	}
	block.WriteString(crushEnd + "\n")

	existing, err := os.ReadFile(target.Path)
	if err != nil && !errors.Is(err, os.ErrNotExist) {
		return err
	}
	content := string(existing)
	if strings.TrimSpace(content) == "" {
		content = "#!/usr/bin/env bash\n# Generated by omega-auto-services; the managed block is rewritten on every sync.\n\n"
	}
	updated := replaceDelimitedBlock(content, crushBegin, crushEnd, block.String())
	return backupAndWrite(target.Path, []byte(updated), logger)
}

// crushBridgeModelLine renders one "model add" line for a bridge model,
// carrying the metadata the allowlist verified (vision, reasoning, context
// window, output cap) so the picker behaves exactly as it did for a direct
// provider.
func crushBridgeModelLine(entry rcModelEntry) string {
	name := entry.Name
	if name == "" {
		name = entry.ID
	}
	var b strings.Builder
	fmt.Fprintf(&b, "model add %s --name %s", shellQuote(entry.ID), shellQuote(name))
	if entry.SupportsImage {
		b.WriteString(" --supports-images true --max-attachments 0")
	} else {
		b.WriteString(" --supports-images false --max-attachments 0")
	}
	if entry.Thinking {
		b.WriteString(" --thinking always")
	} else if entry.Reasoning {
		b.WriteString(" --reasoning-effort max")
	}
	if entry.ContextWindow > 0 {
		fmt.Fprintf(&b, " --context-window %d", entry.ContextWindow)
	}
	if entry.MaxTokens > 0 {
		fmt.Fprintf(&b, " --default-max-tokens %d", entry.MaxTokens)
	}
	b.WriteString("\n")
	return b.String()
}
