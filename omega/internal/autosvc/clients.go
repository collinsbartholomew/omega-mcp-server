package autosvc

import (
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"slices"
	"sort"
	"strconv"
	"strings"

	"gopkg.in/yaml.v3"

	"omega/internal/settings"
)

// This file writes the native provider configuration of external coding agents
// (Codex CLI, Hermes Agent, Antigravity) from the same curated model lists the
// Crush/pi/Zed writers use. Every writer is merge-only: it owns a delimited
// block or a named section and preserves everything else.

const (
	codexBegin = "# >>> omega managed providers (do not edit this block) >>>"
	codexEnd   = "# <<< omega managed providers <<<"
	// codexChatGPTBaseURL is Codex's own ChatGPT backend (the URL its built-in
	// `openai` provider uses); a ChatGPT-plan account points here.
	codexChatGPTBaseURL = "https://chatgpt.com/backend-api/codex"
	// The root keys the writer owns. TOML requires them before every table, so
	// they are re-emitted at the top of the file on every run.
	codexKeyModel           = "model"
	codexKeyModelProvider   = "model_provider"
	codexKeyReasoningEffort = "model_reasoning_effort"
	codexKeyApprovalPolicy  = "approval_policy"
	codexKeySandboxMode     = "sandbox_mode"
	codexKeyOpenAIBaseURL   = "openai_base_url"
	// modelProvidersPrefix is the TOML table prefix every provider lives under.
	modelProvidersPrefix = "model_providers."
)

// validateProviderEnvNames guarantees that every account references a unique,
// correctly prefixed environment variable before any client config is written.
func validateProviderEnvNames(cfg Config) error {
	seen := map[string]string{}
	for _, provider := range cfg.Providers {
		name := provider.KeyVar
		if name == "" && provider.KeyFile == "" {
			return fmt.Errorf("provider %s has no credential variable", provider.ID)
		}
		if name == "" {
			continue
		}
		if !isAgentCredentialVar(name) {
			return fmt.Errorf("provider %s uses %q, which is not a <FAMILY>_AGENT_<N> variable", provider.ID, name)
		}
		if other, duplicate := seen[name]; duplicate {
			return fmt.Errorf("providers %s and %s share the credential variable %q", other, provider.ID, name)
		}
		seen[name] = provider.ID
	}
	return nil
}

func clientInstalled(path string, onlyIfInstalled bool) bool {
	if !onlyIfInstalled {
		return true
	}
	if _, err := os.Stat(path); err == nil {
		return true
	}
	if info, err := os.Stat(filepath.Dir(path)); err == nil && info.IsDir() {
		return true
	}
	return false
}

func backupAndWrite(path string, content []byte, logger *slog.Logger) error {
	if current, err := os.ReadFile(path); err == nil {
		if string(current) == string(content) {
			logger.Info("client config already up to date", "path", path)
			return nil
		}
		// The backup goes through the atomic writer, so it is always 0600 (a
		// pre-existing 0644 .bak kept its loose mode otherwise) and a symlink
		// planted at path.bak is replaced instead of being followed.
		if err := atomicWrite(path+".bak", current, 0o600); err != nil {
			logger.Warn("could not refresh the config backup", "path", path+".bak", "error", err)
		}
	} else if !errors.Is(err, os.ErrNotExist) {
		// A config the writer cannot read is never silently overwritten
		// without a backup: surface it instead of losing the rollback point.
		return err
	}
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		return err
	}
	if err := atomicWrite(path, content, 0o600); err != nil {
		return err
	}
	logger.Info("client config written", "path", path)
	return nil
}

// WriteCodexConfig writes the root model selection and [model_providers.*]
// entries for every account into $CODEX_HOME/config.toml, replacing only its
// own delimited block.
//
// Two kinds of account are supported:
//   - environment accounts (<FAMILY>_AGENT_<N>): a provider table pointed at
//     the Omega bridge with wire_api = "responses" (the only value Codex
//     0.174 accepts). Chat-only families such as NVIDIA NIM have no Responses
//     endpoint of their own, so the bridge is mandatory and also rotates the
//     upstream accounts. The bridge token is fetched at runtime by
//     `omega-auto-services token` (auth.command), so no credential is ever
//     written to disk.
//   - ChatGPT-plan accounts (settings.clients.codex.chatgpt_accounts, logged in
//     with `codex login`): a provider table with requires_openai_auth and no
//     env_key, so Codex sends the stored ChatGPT token; each one also gets a
//     legacy [profiles.<id>] table for `codex --profile <id>`.
func WriteCodexConfig(cfg Config, logger *slog.Logger) error {
	target := cfg.Clients.Codex
	if !target.Enabled || !clientInstalled(target.Path, target.OnlyIfInstalled) {
		return nil
	}
	if err := validateProviderEnvNames(cfg); err != nil {
		return err
	}
	// Every managed account goes through the bridge: Codex 0.174 speaks only the
	// Responses API, and chat-only families (NVIDIA NIM verified by probe) do
	// not implement it, so a direct table would 404 on the first request.
	providers := append([]Provider(nil), cfg.Providers...)
	sort.Slice(providers, func(i, j int) bool { return providers[i].ID < providers[j].ID })
	chatGPT := codexChatGPTAccounts(target, providers)
	// Codex routes every provider named "openai" to (and sends the login
	// token to) https://chatgpt.com/backend-api/codex. Pointing openai_base_url
	// at the first managed account keeps the built-in id equivalent to the
	// managed entries, and a ChatGPT login equivalent when there is none.
	openAIBaseURL := ""
	if len(providers) > 0 {
		openAIBaseURL = codexBridgeBaseURL(cfg)
	} else if len(chatGPT) > 0 {
		openAIBaseURL = codexChatGPTBaseURL
	}

	var block strings.Builder
	block.WriteString(codexBegin + "\n")
	// Codex reads the model list from model_catalog_url (the bridge), so the
	// writer performs no HTTP call of its own and never fails on a bridge that
	// happens to be down at the moment the config is written.
	for _, provider := range providers {
		codexProviderTable(&block, cfg, provider.ID, provider.Name, codexBridgeBaseURL(cfg),
			codexProviderWire(provider), codexTokenCommand(provider), false)
	}
	// The reserved built-in ids Codex refuses to override. An account named
	// "openai" would make the whole config unloadable, so it is skipped.
	for _, id := range chatGPT {
		if codexReservedProviderID(id) {
			logger.Warn("codex chatgpt account skipped", "account", id, "reason", "reserved Codex provider id")
			continue
		}
		codexProviderTable(&block, cfg, id, id+" (ChatGPT)", codexChatGPTBaseURL, "responses", "", true)
		// A config.toml profile is the pre-0.134 way to switch accounts. It is
		// still read, so emit it; modern Codex also accepts <id>.config.toml.
		model := codexAccountModel(cfg, id)
		if model == "" {
			continue
		}
		fmt.Fprintf(&block, "[profiles.%s]\n", id)
		fmt.Fprintf(&block, "%s = %q\n", codexKeyModel, model)
		fmt.Fprintf(&block, "%s = %q\n", codexKeyModelProvider, id)
		block.WriteString("\n")
	}
	block.WriteString(codexEnd + "\n")

	existing, err := os.ReadFile(target.Path)
	if err != nil && !errors.Is(err, os.ErrNotExist) {
		return err
	}
	managed := map[string]bool{}
	for _, provider := range providers {
		managed[provider.ID] = true
	}
	for _, id := range chatGPT {
		managed[id] = true
	}
	// Accounts the previous run recorded are removed before the block is
	// regenerated, so a deleted account cannot leave a stale provider table.
	for _, id := range loadManagedClientIDs(cfg, "codex") {
		managed[id] = true
	}
	// A hand-written [model_providers.<id>] outside the managed block would
	// make the TOML invalid (duplicate table), so it is removed too.
	content := stripManagedProviderTables(string(existing), managed)
	content = removeDelimitedBlock(content, codexBegin, codexEnd)
	updated := codexSelectModel(content, cfg, providers, chatGPT, openAIBaseURL, block.String())
	if err := backupAndWrite(target.Path, []byte(updated), logger); err != nil {
		return err
	}
	return saveManagedClientIDs(cfg, "codex", append(providerIDs(providers), chatGPT...))
}

// codexProviderTable appends one [model_providers.<id>] table.
func codexProviderTable(block *strings.Builder, cfg Config, id, name, baseURL, wire, authCommand string, chatGPT bool) {
	if name = strings.TrimSpace(name); name == "" {
		name = id
	}
	fmt.Fprintf(block, "[model_providers.%s]\n", id)
	fmt.Fprintf(block, "name = %q\n", name)
	fmt.Fprintf(block, "base_url = %q\n", baseURL)
	fmt.Fprintf(block, "wire_api = %q\n", wire)
	if chatGPT {
		block.WriteString("requires_openai_auth = true\n")
	}
	// model_catalog_url is the only supported way to hand Codex a fixed model
	// list. A `models` array inside the provider table is not part of Codex's
	// schema at all: codex-rs warns "X unrecognized configuration settings"
	// on every startup and ignores the key. The bridge serves the catalog, so
	// the ids are family-qualified and stay in sync with what it can route.
	if !chatGPT {
		fmt.Fprintf(block, "model_catalog_url = %q\n", codexCatalogURL(baseURL))
	}
	if !chatGPT {
		// The table points at the bridge, so the credential Codex needs is the
		// bridge token: the variable the daemon exports in the shell rc files.
		// A command would make Codex run a subprocess per session, and sending
		// an account key would fail — NVIDIA parses any non-nvapi credential as
		// a JWT and answers 401 "Invalid JWT serialization".
		fmt.Fprintf(block, "env_key = %q\n", bridgeCredentialVar)
	}
	block.WriteString("\n")
}

// codexProviderWire is the wire API Codex sends. Codex 0.174 dropped the
// chat wire, so "responses" is the only value it accepts. Families that only
// speak chat (NVIDIA NIM, verified: POST /v1/responses returns 404 "page not
// found") are reached through the bridge, which translates Responses into the
// family's native shape; a direct entry would 404 on the first request.
func codexProviderWire(provider Provider) string {
	return "responses"
}

// codexCatalogURL is the model catalog endpoint of the bridge. Codex fetches
// it to populate the picker, so only models the bridge can actually route
// show up, with their real context windows.
func codexCatalogURL(baseURL string) string {
	return strings.TrimRight(baseURL, "/") + "/models"
}

// providerModels returns the catalog model IDs that belong to one provider's
// family. The bridge qualifies every model id with its family prefix
// ("nvidia/", "tokenharbor/"), so we derive the family from the provider id by
// stripping trailing digits and matching the model prefix.

// codexBridgeBaseURL is the endpoint Codex talks to. The bridge speaks the
// Responses API Codex requires in front of families that only speak chat, and
// rotates accounts and keys behind it. Overridable for a remote bridge.
func codexBridgeBaseURL(cfg Config) string {
	if base := strings.TrimSpace(cfg.Clients.Codex.BaseURL); base != "" {
		return strings.TrimRight(base, "/")
	}
	return fmt.Sprintf("http://%s:%d/v1", bridgeHost(cfg.BridgeBind), cfg.BridgePort)
}

// bridgeHost resolves the bind address into something a client can dial.
func bridgeHost(host string) string {
	switch strings.TrimSpace(host) {
	case "", "0.0.0.0", "::", "[::]":
		return "127.0.0.1"
	default:
		return strings.TrimSpace(host)
	}
}

// codexTokenCommand is the executable Codex runs to obtain the bridge's auth
// token. Every managed provider table points at the bridge (NVIDIA NIM has no
// /v1/responses route and Codex 0.174 only speaks Responses), so the bridge
// token is the one credential the auth contract needs; the bridge selects and
// rotates the upstream account itself.
func codexTokenCommand(provider Provider) string {
	if provider.KeyVar == "" && provider.KeyFile == "" {
		return ""
	}
	if exe, err := os.Executable(); err == nil && exe != "" {
		return exe
	}
	return tokenCommandSelf
}

// OAuth account ids: an id that collides with an environment account would
// emit the same table twice and make the file unparsable, so it is dropped with
// a warning instead. A malformed id is rejected earlier by settings validation.
func codexChatGPTAccounts(target settings.CodexTarget, providers []Provider) []string {
	taken := make(map[string]bool, len(providers))
	for _, provider := range providers {
		taken[provider.ID] = true
	}
	var ids []string
	for _, raw := range target.ChatGPTAccounts {
		id := strings.TrimSpace(raw)
		if id == "" || taken[id] || containsString(ids, id) {
			continue
		}
		ids = append(ids, id)
	}
	sort.Strings(ids)
	return ids
}

// decisionValue keeps the value the file already set, or returns the default.
func decisionValue(present map[string]string, key, fallback string) string {
	if value := present[key]; value != "" {
		return value
	}
	return fallback
}

// codexSelectModel rewrites the top-level model selection. In TOML a root key
// written after a table heading belongs to that table, which is why the writer
// removes whatever it finds and re-emits the selection before the first table
// instead of appending to the end of the file.
func codexSelectModel(content string, cfg Config, providers []Provider, chatGPT []string, baseURL, block string) string {
	lines := strings.Split(strings.TrimRight(content, "\n"), "\n")
	// ownedDecision marks the keys the writer only fills in when absent; the
	// model selection is always rewritten.
	ownedDecision := map[string]bool{
		codexKeyApprovalPolicy: true,
		codexKeySandboxMode:    true,
	}
	ownedRewrite := map[string]bool{
		codexKeyModel:           true,
		codexKeyModelProvider:   true,
		codexKeyReasoningEffort: true,
		codexKeyOpenAIBaseURL:   true,
	}
	// present records every root key the file already sets, with its value.
	// Only keys above the first table heading count: later ones belong to a
	// table.
	present := map[string]string{}
	var restLines []string
	inTables := false
	for _, line := range lines {
		trimmed := strings.TrimSpace(line)
		if strings.HasPrefix(trimmed, "[") {
			inTables = true
		}
		if inTables {
			// Everything from the first table heading on is preserved verbatim.
			restLines = append(restLines, line)
			continue
		}
		if trimmed == "" || strings.HasPrefix(trimmed, "#") {
			restLines = append(restLines, line)
			continue
		}
		key, _, ok := strings.Cut(trimmed, "=")
		key = strings.TrimSpace(key)
		if !ok || key == "" {
			restLines = append(restLines, line)
			continue
		}
		// A value the user already decided is kept, but re-emitted in the
		// writer's own order below: leaving it in place would make the output
		// depend on where a previous run happened to put it.
		if ownedDecision[key] {
			_, value, _ := strings.Cut(trimmed, "=")
			value = strings.TrimSpace(value)
			if unquoted, err := strconv.Unquote(value); err == nil {
				value = unquoted
			}
			present[key] = value
		}
		// The model selection, plus the decisions kept above, are re-emitted
		// first; every other root key stays where the user wrote it.
		if ownedDecision[key] || ownedRewrite[key] {
			continue
		}
		restLines = append(restLines, line)
	}
	rest := strings.TrimLeft(strings.TrimRight(strings.Join(restLines, "\n"), "\n"), "\n")

	root := &strings.Builder{}
	primary, model := codexPrimaryAccount(cfg, providers, chatGPT)
	if primary != "" {
		fmt.Fprintf(root, "%s = %q\n", codexKeyModelProvider, primary)
	}
	if model != "" {
		fmt.Fprintf(root, "%s = %q\n", codexKeyModel, model)
	}
	if effort := strings.TrimSpace(cfg.Clients.Codex.ReasoningEffort); effort != "" {
		fmt.Fprintf(root, "%s = %q\n", codexKeyReasoningEffort, effort)
	}
	// Codex resolves the built-in openai provider's base URL from this root key
	// (the provider itself cannot be redefined), so it points at the bridge.
	if baseURL != "" {
		fmt.Fprintf(root, "%s = %q\n", codexKeyOpenAIBaseURL, baseURL)
	}
	// approval_policy and sandbox_mode are only filled in when the file does
	// not already decide them: an explicit user value always wins.
	// The file's own value always wins; a default is invented only for a key
	// the user never set. Kept values are re-emitted here so a second run
	// writes the same bytes whatever their original position was.
	fmt.Fprintf(root, "%s = %q\n", codexKeyApprovalPolicy, decisionValue(present, codexKeyApprovalPolicy, "on-request"))
	fmt.Fprintf(root, "%s = %q\n", codexKeySandboxMode, decisionValue(present, codexKeySandboxMode, "workspace-write"))

	// The root keys always come first, whatever their count, so a second run
	// re-emits exactly the same bytes.
	prefix := strings.TrimRight(root.String(), "\n")
	if rest != "" {
		if prefix != "" {
			prefix += "\n\n"
		}
		prefix += rest
	}
	return joinManagedBlock(prefix, block, false)
}

// codexPrimaryAccount picks the account a default session uses: the account
// named by settings.agents.default_account when it exists, else the first
// environment account (they are sorted by id), else the first ChatGPT account.
func codexPrimaryAccount(cfg Config, providers []Provider, chatGPT []string) (string, string) {
	if want := strings.TrimSpace(cfg.Agents.DefaultAccount); want != "" {
		for _, provider := range providers {
			if provider.ID == want {
				return want, codexAccountModel(cfg, want)
			}
		}
		if slices.Contains(chatGPT, want) {
			return want, codexAccountModel(cfg, want)
		}
	}
	if len(providers) > 0 {
		primary := providers[0].ID
		return primary, codexAccountModel(cfg, primary)
	}
	if len(chatGPT) > 0 {
		primary := chatGPT[0]
		return primary, codexAccountModel(cfg, primary)
	}
	return "", ""
}

// codexAccountModel picks one model from an account's allowlist: the provider's
// primary model when it is still listed, else the model the allowlist marks as
// large (or small), else the first entry. An account without an allowlist (a
// ChatGPT plan account Omega does not manage) has no model to pick, which is
// not an error: the provider table alone is still useful.
func codexAccountModel(cfg Config, accountID string) string {
	rcPath := filepath.Join(cfg.ConfigDir, accountID+"-models.rc")
	entries, err := parseRCEntries(rcPath, accountID)
	if err != nil || len(entries) == 0 {
		return ""
	}
	listed := make(map[string]bool, len(entries))
	for _, entry := range entries {
		listed[entry.ID] = true
	}
	if want := strings.TrimSpace(cfg.Agents.DefaultModel); want != "" && listed[want] {
		return want
	}
	for _, provider := range cfg.Providers {
		if provider.ID == accountID && provider.Primary != "" && listed[provider.Primary] {
			return provider.Primary
		}
	}
	large, small := parseRCSelections(rcPath)
	for _, candidate := range []string{large, small} {
		if rest, ok := strings.CutPrefix(candidate, accountID+"/"); ok && listed[rest] {
			return rest
		}
	}
	return entries[0].ID
}

// parseRCSelections returns the `model large` / `model small` references a
// generated allowlist declares (empty when the file or the lines are absent).
func parseRCSelections(rcPath string) (large, small string) {
	data, err := readLimited(rcPath, 8<<20)
	if err != nil {
		return "", ""
	}
	for _, raw := range strings.Split(string(data), "\n") {
		line := strings.TrimSpace(raw)
		tokens, err := splitShellTokens(line)
		if err != nil || len(tokens) < 3 || tokens[0] != "model" {
			continue
		}
		switch tokens[1] {
		case "large":
			large = tokens[2]
		case "small":
			small = tokens[2]
		}
	}
	return large, small
}

// replaceDelimitedBlock swaps this tool's own block (begin marker through end
// marker) for a freshly generated one. The operator's text before the begin
// marker and after the end marker both keep their position: the ordering in
// these files is semantic (a `model add` needs its `provider add` declared
// earlier), so a custom section written after the block must stay after it.
// Gluing the tail into the prefix — the previous behaviour — silently moved a
// custom section in front of the block and broke the file on the next load.
func replaceDelimitedBlock(content, begin, end, block string) string {
	prefix, suffix := splitDelimitedBlock(content, begin, end)
	return assembleManagedBlock(prefix, block, suffix)
}

// splitDelimitedBlock cuts the file at this tool's markers: the prefix is the
// text before the begin marker, the suffix the text after the end marker. A
// file without both markers is all prefix.
func splitDelimitedBlock(content, begin, end string) (prefix, suffix string) {
	start := strings.Index(content, begin)
	if start < 0 {
		return content, ""
	}
	stop := strings.Index(content[start:], end)
	if stop < 0 {
		return content, ""
	}
	return content[:start], content[start+stop+len(end):]
}

// assembleManagedBlock joins the three parts with idempotent spacing: one blank
// line separates the prefix from the block, and the suffix stays after the
// block. A second run sees exactly the bytes it wrote.
func assembleManagedBlock(prefix, block, suffix string) string {
	var out strings.Builder
	head := strings.TrimRight(prefix, "\n")
	if strings.TrimSpace(head) != "" {
		out.WriteString(head)
		out.WriteString("\n\n")
	}
	out.WriteString(block)
	if !strings.HasSuffix(block, "\n") {
		out.WriteString("\n")
	}
	tail := strings.Trim(suffix, "\n")
	if strings.TrimSpace(tail) != "" {
		out.WriteString("\n")
		out.WriteString(tail)
		out.WriteString("\n")
	}
	return out.String()
}

// joinManagedBlock appends a managed block to the text that precedes it.
// trailingBlank adds one separating blank line to the prefix when it does not
// already end with one, which is what keeps the writer idempotent: the second
// run sees the same separator it just wrote and re-emits identical bytes.
func joinManagedBlock(prefix, block string, trailingBlank bool) string {
	if strings.TrimSpace(prefix) == "" {
		return block
	}
	if trailingBlank && !strings.HasSuffix(prefix, "\n\n") {
		prefix += "\n"
	}
	return prefix + "\n" + block
}

// removeDelimitedBlock drops this tool's own block (begin marker through end
// marker) and returns the remaining text with its trailing newline trimmed.
func removeDelimitedBlock(content, begin, end string) string {
	if start := strings.Index(content, begin); start >= 0 {
		if stop := strings.Index(content[start:], end); stop >= 0 {
			content = content[:start] + content[start+stop+len(end):]
		}
	}
	return strings.TrimRight(content, "\n")
}

// WriteHermesConfig merges providers into ~/.hermes/config.yaml and seeds
// ~/.hermes/.env with the credential variables Hermes resolves `${VAR}` against.
func WriteHermesConfig(cfg Config, logger *slog.Logger) error {
	target := cfg.Clients.Hermes
	if !target.Enabled || !clientInstalled(target.Path, target.OnlyIfInstalled) {
		return nil
	}
	// Bridge mode (the default) is one provider entry pointing at the local
	// bridge: the account keys stay on the daemon side of it, so hermes needs
	// no per-account variable in its own environment.
	if clientUsesBridge(target.Rotation) {
		return writeHermesBridge(cfg, target, logger)
	}
	if err := validateProviderEnvNames(cfg); err != nil {
		return err
	}
	doc := map[string]any{}
	if data, err := os.ReadFile(target.Path); err == nil && len(strings.TrimSpace(string(data))) > 0 {
		if err := yaml.Unmarshal(data, &doc); err != nil {
			return fmt.Errorf("existing hermes config is invalid YAML: %w", err)
		}
	}
	// A providers value that is not a mapping belongs to the user (a string, a
	// list, a scalar): replacing it would silently destroy their config, so
	// the writer refuses instead.
	providers, isMap := doc["providers"].(map[string]any)
	if doc["providers"] != nil && !isMap {
		return fmt.Errorf("hermes config has a non-mapping providers section; remove or fix it and run again")
	}
	if providers == nil {
		providers = map[string]any{}
	}
	managed := map[string]bool{}
	for _, provider := range cfg.Providers {
		managed[provider.ID] = true
	}
	for _, id := range loadManagedClientIDs(cfg, "hermes") {
		if !managed[id] {
			delete(providers, id)
		}
	}
	envLines := map[string]string{}
	for _, provider := range cfg.Providers {
		entries, err := parseRCEntries(filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc"), provider.ID)
		if err != nil {
			if errors.Is(err, os.ErrNotExist) {
				continue
			}
			return err
		}
		models := make([]string, 0, len(entries))
		for _, entry := range entries {
			models = append(models, entry.ID)
		}
		baseURL := strings.TrimSpace(provider.ClientBaseURL)
		if baseURL == "" {
			baseURL = provider.BaseURL
		}
		ref := "${" + provider.KeyVar + "}"
		providers[provider.ID] = map[string]any{
			"api":             baseURL,
			"api_key":         ref,
			"discover_models": false,
			"models":          models,
		}
		if provider.Key != "" && provider.KeyVar != "" {
			envLines[provider.KeyVar] = provider.Key
		}
	}
	doc["providers"] = providers
	out, err := yaml.Marshal(doc)
	if err != nil {
		return err
	}
	// Seed/refresh .env first: config.yaml references the variables, so a
	// rotated key must never be paired with a stale dotenv value.
	if target.EnvPath != "" && len(envLines) > 0 {
		existingEnv, _ := os.ReadFile(target.EnvPath)
		env := mergeEnvFile(string(existingEnv), envLines)
		if err := backupAndWrite(target.EnvPath, []byte(env), logger); err != nil {
			return err
		}
	}
	if err := backupAndWrite(target.Path, out, logger); err != nil {
		return err
	}
	return saveManagedClientIDs(cfg, "hermes", providerIDs(cfg.Providers))
}

// WriteAntigravityConfig registers the Omega MCP server in Antigravity's
// mcp_config.json (the only way a client without custom providers can reach the
// managed models). When a Gemini base URL is configured it also writes the CLI
// custom-model entries that point at the bridge.
func WriteAntigravityConfig(cfg Config, logger *slog.Logger) error {
	target := cfg.Clients.Antigravity
	if !target.Enabled || !clientInstalled(target.Path, target.OnlyIfInstalled) {
		return nil
	}
	doc := map[string]any{}
	if data, err := os.ReadFile(target.Path); err == nil && len(strings.TrimSpace(string(data))) > 0 {
		if err := json.Unmarshal(stripJSONComments(data), &doc); err != nil {
			return fmt.Errorf("existing Antigravity mcp_config.json is invalid: %w", err)
		}
	}
	// A non-object mcpServers value is a user's own shape; never replace it.
	servers, isServersMap := doc["mcpServers"].(map[string]any)
	if doc["mcpServers"] != nil && !isServersMap {
		return fmt.Errorf("antigravity mcp_config has a non-object mcpServers section; remove or fix it and run again")
	}
	if servers == nil {
		servers = map[string]any{}
	}
	exe, err := os.Executable()
	if err != nil {
		return err
	}
	// The MCP registration is a config choice: with mcp.enabled=false the
	// client keeps its own servers and no omega entry is written.
	if !cfg.MCPEnabled {
		if _, managed := servers["omega"]; managed {
			delete(servers, "omega")
			doc["mcpServers"] = servers
			out, err := json.MarshalIndent(doc, "", "  ")
			if err != nil {
				return err
			}
			return backupAndWrite(target.Path, append(out, '\n'), logger)
		}
		return nil
	}
	entry := map[string]any{
		"command": exe,
		"args":    []string{"bridge", "mcp"},
	}
	if cfg.SettingsPath != "" {
		entry["env"] = map[string]string{"OMEGA_SETTINGS_FILE": cfg.SettingsPath}
	}
	servers["omega"] = entry
	doc["mcpServers"] = servers
	out, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return err
	}
	out = append(out, '\n')
	if err := backupAndWrite(target.Path, out, logger); err != nil {
		return err
	}

	// CLI settings are an explicit target; deriving them from the MCP config
	// path silently relocated them whenever the user overrode the path.
	settingsPath := target.SettingsPath
	if strings.TrimSpace(settingsPath) == "" {
		settingsPath = filepath.Join(filepath.Dir(filepath.Dir(target.Path)), "antigravity-cli", "settings.json")
	}
	settingsDoc := map[string]any{}
	if data, err := os.ReadFile(settingsPath); err == nil && len(strings.TrimSpace(string(data))) > 0 {
		if err := json.Unmarshal(stripJSONComments(data), &settingsDoc); err != nil {
			return fmt.Errorf("existing Antigravity settings.json is invalid: %w", err)
		}
	}
	// Bridge mode (the default) points the CLI at the bridge's Gemini surface
	// without the user having to configure gemini_base_url: the models are
	// family-qualified and the bridge rotates the accounts behind them.
	geminiBase := strings.TrimSpace(target.GeminiBaseURL)
	bridgeMode := clientUsesBridge(target.Rotation)
	if bridgeMode && geminiBase == "" {
		geminiBase = strings.TrimSuffix(bridgeBaseURL(cfg), "/v1") + "/v1beta"
	}
	if geminiBase == "" {
		// This tool previously configured the CLI; remove only its own keys. A
		// hand-written customModelsConfig belongs to the user and is never
		// touched: only a config this writer produced carries omegaManaged.
		if managed, owned := settingsDoc["customModelsConfig"].(map[string]any); owned {
			if omega, _ := managed["omegaManaged"].(bool); omega {
				delete(settingsDoc, "modelProvider")
				delete(settingsDoc, "customModelsConfig")
				out, err := json.MarshalIndent(settingsDoc, "", "  ")
				if err != nil {
					return err
				}
				return backupAndWrite(settingsPath, append(out, '\n'), logger)
			}
		}
		return nil
	}
	custom := make([]map[string]any, 0, len(cfg.Providers)*4)
	if bridgeMode {
		// One family-qualified entry per model: the bridge rotates the accounts
		// behind it, so listing nvidia1..5 copies duplicates every model.
		entries, err := bridgeModelEntries(cfg)
		if err != nil {
			return err
		}
		for _, entry := range entries {
			custom = append(custom, map[string]any{
				"modelName": "gemini-api://" + strings.TrimRight(geminiBase, "/") + "/models/" + entry.ID,
				"label":     entry.Name,
			})
		}
	} else {
		seenModels := map[string]bool{}
		for _, provider := range cfg.Providers {
			entries, err := parseRCEntries(filepath.Join(cfg.ConfigDir, provider.ID+"-models.rc"), provider.ID)
			if err != nil {
				continue
			}
			for _, entry := range entries {
				// The bridge rotates accounts itself, so one entry per model id
				// is enough; listing nvidia1..5 copies duplicates every model.
				if seenModels[entry.ID] {
					continue
				}
				seenModels[entry.ID] = true
				custom = append(custom, map[string]any{
					"modelName": "gemini-api://" + strings.TrimRight(geminiBase, "/") + "/models/" + provider.ID + "/" + entry.ID,
					"label":     entry.Name,
				})
			}
		}
	}
	settingsDoc["modelProvider"] = "gemini"
	settingsDoc["customModelsConfig"] = map[string]any{"omegaManaged": true, "customModels": custom}
	settingsOut, err := json.MarshalIndent(settingsDoc, "", "  ")
	if err != nil {
		return err
	}
	return backupAndWrite(settingsPath, append(settingsOut, '\n'), logger)
}

// stripManagedProviderTables removes [model_providers.<id>] tables (and their
// sub-tables) that the writer owns but that live outside the managed block.
// Leaving them in place duplicates the table and makes the TOML unparsable.
func stripManagedProviderTables(content string, managed map[string]bool) string {
	// No table heading at all means no managed table to strip: return the bytes
	// untouched instead of re-normalizing the trailing newlines.
	if !strings.Contains(content, "["+modelProvidersPrefix) {
		return content
	}
	lines := strings.Split(content, "\n")
	out := make([]string, 0, len(lines))
	skipping := false
	for _, line := range lines {
		trimmed := strings.TrimSpace(line)
		if trimmed == codexBegin || trimmed == codexEnd {
			skipping = false
			out = append(out, line)
			continue
		}
		if strings.HasPrefix(trimmed, "[") {
			table := strings.Trim(trimmed, "[] \t")
			skipping = false
			for id := range managed {
				if table == modelProvidersPrefix+id || strings.HasPrefix(table, modelProvidersPrefix+id+".") {
					skipping = true
					break
				}
			}
		}
		if !skipping {
			out = append(out, line)
		}
	}
	return strings.TrimRight(strings.Join(out, "\n"), "\n") + "\n"
}

// mergeEnvFile refreshes the variables this tool owns in a dotenv file and
// appends missing ones. A rotated key replaces the old line, including a
// commented-out or exported variant, instead of being skipped by a substring
// match.
func mergeEnvFile(existing string, values map[string]string) string {
	seen := map[string]bool{}
	var out []string
	for _, line := range strings.Split(strings.TrimRight(existing, "\n"), "\n") {
		candidate := strings.TrimSpace(line)
		candidate = strings.TrimSpace(strings.TrimPrefix(candidate, "#"))
		candidate = strings.TrimSpace(strings.TrimPrefix(candidate, "export "))
		name, _, ok := strings.Cut(candidate, "=")
		name = strings.TrimSpace(name)
		if ok {
			if value, wanted := values[name]; wanted && !seen[name] {
				if envValueSafe(value) {
					out = append(out, name+"="+value)
				} else {
					out = append(out, name+"="+strconv.Quote(value))
				}
				seen[name] = true
				continue
			}
		}
		if strings.TrimSpace(line) != "" {
			out = append(out, line)
		}
	}
	names := make([]string, 0, len(values))
	for name := range values {
		if !seen[name] {
			names = append(names, name)
		}
	}
	sort.Strings(names)
	for _, name := range names {
		if envValueSafe(values[name]) {
			out = append(out, name+"="+values[name])
		} else {
			out = append(out, name+"="+strconv.Quote(values[name]))
		}
	}
	return strings.Join(out, "\n") + "\n"
}

// envValueSafe reports whether a dotenv value can be written without quotes.
func envValueSafe(value string) bool {
	if value == "" {
		return false
	}
	for _, r := range value {
		if !(r >= 'a' && r <= 'z' || r >= 'A' && r <= 'Z' || r >= '0' && r <= '9' ||
			strings.ContainsRune("._:+/=-", r)) {
			return false
		}
	}
	return true
}

func managedClientPath(cfg Config, kind string) string {
	return filepath.Join(cfg.ConfigDir, "clients-managed-"+kind+".json")
}

// loadManagedClientIDs returns the provider ids the writer created last time,
// so accounts removed from the environment can be pruned from client files.
func loadManagedClientIDs(cfg Config, kind string) []string {
	data, err := readLimited(managedClientPath(cfg, kind), 1<<20)
	if err != nil {
		return nil
	}
	var ids []string
	if err := json.Unmarshal(data, &ids); err != nil {
		return nil
	}
	return ids
}

func saveManagedClientIDs(cfg Config, kind string, ids []string) error {
	sort.Strings(ids)
	raw, err := json.Marshal(ids)
	if err != nil {
		return err
	}
	return atomicWrite(managedClientPath(cfg, kind), append(raw, '\n'), 0o600)
}

func providerIDs(providers []Provider) []string {
	ids := make([]string, 0, len(providers))
	for _, provider := range providers {
		ids = append(ids, provider.ID)
	}
	sort.Strings(ids)
	return ids
}

// validateProviderEnvNamesUnique enforces that no two providers share a
// credential variable name without demanding the strict <FAMILY>_AGENT_<N>
// form. The pi/Zed writers accept legacy names (e.g. TOKENHARBOR_API_KEY) that
// the strict check rejects, but a shared name would still point two providers
// at one key, so uniqueness is validated everywhere.
func validateProviderEnvNamesUnique(cfg Config) error {
	seen := map[string]string{}
	for _, provider := range cfg.Providers {
		if provider.KeyVar == "" {
			continue
		}
		if !isEnvName(provider.KeyVar) {
			return fmt.Errorf("provider %s: %q is not a valid env variable name", provider.ID, provider.KeyVar)
		}
		if other, duplicate := seen[provider.KeyVar]; duplicate {
			return fmt.Errorf("providers %s and %s share the credential variable %q", other, provider.ID, provider.KeyVar)
		}
		seen[provider.KeyVar] = provider.ID
	}
	return nil
}

// codexReservedProviderID lists the built-in provider ids Codex refuses to let
// a custom table override: setting one makes the whole config unloadable
// (validate_reserved_model_provider_ids in codex-rs).
func codexReservedProviderID(id string) bool {
	switch id {
	case "openai", "ollama", "lmstudio", "amazon-bedrock", "amazon-bedrock-runtime", "gcp":
		return true
	default:
		return false
	}
}

// writeHermesBridge writes one hermes provider that points at the local
// bridge, with the bridge token in the .env the config references. The
// per-account entries and their now-dead key lines are pruned.
func writeHermesBridge(cfg Config, target settings.HermesTarget, logger *slog.Logger) error {
	if strings.TrimSpace(cfg.BridgeToken) == "" {
		logger.Warn("bridge auth token is not configured; writing the per-account providers instead")
		return WriteHermesConfig(cfg.withDirectRotation(), logger)
	}
	entries, err := bridgeModelEntries(cfg)
	if err != nil {
		return err
	}
	if len(entries) == 0 {
		return nil
	}
	doc := map[string]any{}
	if data, err := os.ReadFile(target.Path); err == nil && len(strings.TrimSpace(string(data))) > 0 {
		if err := yaml.Unmarshal(data, &doc); err != nil {
			return fmt.Errorf("existing hermes config is invalid YAML: %w", err)
		}
	}
	providers, isMap := doc["providers"].(map[string]any)
	if doc["providers"] != nil && !isMap {
		return fmt.Errorf("hermes config has a non-mapping providers section; remove or fix it and run again")
	}
	if providers == nil {
		providers = map[string]any{}
	}
	// Drop the per-account entries this writer used to own (and any stale key
	// lines in the .env), then write the single bridge entry.
	for _, id := range loadManagedClientIDs(cfg, "hermes") {
		if id == bridgeProviderName {
			continue
		}
		delete(providers, id)
	}
	for _, provider := range cfg.Providers {
		delete(providers, provider.ID)
	}
	models := make([]string, 0, len(entries))
	for _, entry := range entries {
		models = append(models, entry.ID)
	}
	envLines := map[string]string{"OMEGA_BRIDGE_AUTH_TOKEN": cfg.BridgeToken}
	providers[bridgeProviderName] = map[string]any{
		"api":             bridgeBaseURL(cfg),
		"api_key":         "${OMEGA_BRIDGE_AUTH_TOKEN}",
		"discover_models": false,
		"models":          models,
	}
	doc["providers"] = providers
	out, err := yaml.Marshal(doc)
	if err != nil {
		return err
	}
	// The .env is written first: the config references the variable, so a
	// rotated token must never be paired with a stale dotenv value.
	if target.EnvPath != "" {
		existingEnv, _ := os.ReadFile(target.EnvPath)
		env := mergeEnvFile(string(existingEnv), envLines)
		if err := backupAndWrite(target.EnvPath, []byte(env), logger); err != nil {
			return err
		}
	}
	if err := backupAndWrite(target.Path, out, logger); err != nil {
		return err
	}
	return saveManagedClientIDs(cfg, "hermes", []string{bridgeProviderName})
}
