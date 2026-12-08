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
