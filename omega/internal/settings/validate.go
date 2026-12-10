package settings

import (
	"fmt"
	"net/url"
	"strings"
)

// isLoopbackBind reports whether a bind address only accepts local traffic.
func isLoopbackBind(addr string) bool {
	switch strings.ToLower(strings.TrimSpace(addr)) {
	case "localhost", "127.0.0.1", "::1", "[::1]":
		return true
	}
	return false
}

func isFamilyPrefixRune(r rune) bool {
	return r == '_' || (r >= 'A' && r <= 'Z') || (r >= '0' && r <= '9')
}

// validateCodexChatGPTAccounts checks the OAuth account ids Codex gets a
// provider table for. They end up as TOML table keys and profile file names, so
// anything but a lowercase word would silently produce an unusable config; a
// duplicate silently drops one account, and the ids Codex reserves (plus the
// ids Omega derives from the environment, which follow the same <family><n>
// shape) would shadow a built-in or managed provider.
func validateCodexChatGPTAccounts(accounts []string, add func(field, reason string)) {
	field := "clients.codex.chatgpt_accounts"
	reserved := map[string]bool{
		"openai": true, "ollama": true, "lmstudio": true,
		"amazon-bedrock": true, "amazon-bedrock-runtime": true, "gcp": true,
		"chatgpt": true, "codex": true, "omega": true,
	}
	seen := make(map[string]bool, 8)
	for _, raw := range accounts {
		id := strings.TrimSpace(raw)
		if !validAccountID(id) {
			add(field, fmt.Sprintf("%q is not a valid account id (use lowercase letters, digits, '-' or '_', starting with a letter)", raw))
			continue
		}
		if reserved[id] {
			add(field, fmt.Sprintf("%q is reserved by Codex; choose another id", id))
			continue
		}
		if looksLikeEnvAccountID(id) {
			add(field, fmt.Sprintf("%q collides with the id Omega derives from %s; choose another id", id, strings.ToUpper(strings.TrimRight(id, "0123456789"))+"_AGENT_<N>"))
			continue
		}
		if seen[id] {
			add(field, fmt.Sprintf("%q is listed more than once", id))
			continue
		}
		seen[id] = true
	}
}

// validAccountID accepts the identifiers Codex and goose can use as a provider
// id or a file stem.
func validAccountID(id string) bool {
	if id == "" || len(id) > 64 {
		return false
	}
	for i, r := range id {
		switch {
		case r >= 'a' && r <= 'z':
		case r == '-':
		case r == '_':
		case r >= '0' && r <= '9' && i > 0:
		default:
			return false
		}
	}
	return true
}

// looksLikeEnvAccountID reports whether an id would collide with a provider id
// derived from a <FAMILY>_AGENT_<N> variable (nvidia1, nvidia12, tokenharbor2).
// The trailing digits alone are not enough: "2fa" is a fine id.
func looksLikeEnvAccountID(id string) bool {
	prefix := strings.TrimRight(id, "0123456789")
	return prefix != id && prefix != ""
}

// Validate reports every invalid value at once, so a user fixes the file in one
// pass instead of one error per run.
func (s Settings) Validate() error {
	var problems []string
	add := func(field, reason string) {
		problems = append(problems, field+": "+reason)
	}
	secure := func(field, raw string) {
		if strings.TrimSpace(raw) == "" {
			add(field, "must not be empty")
			return
		}
		parsed, err := url.Parse(raw)
		if err != nil || parsed.Host == "" {
			add(field, fmt.Sprintf("%q is not a valid URL", raw))
			return
		}
		if parsed.Scheme != "https" && parsed.Hostname() != "localhost" && parsed.Hostname() != "127.0.0.1" && parsed.Hostname() != "::1" {
			add(field, "must use https:// (http:// is allowed only for localhost)")
		}
	}

	secure("autoservices.base_url", s.AutoServices.BaseURL)
	if s.AutoServices.ConfigDir == "" {
		add("autoservices.config_dir", "must not be empty")
	}
	if s.AutoServices.StateDir == "" {
		add("autoservices.state_dir", "must not be empty")
	}
	if s.AutoServices.Zed.Enabled && s.AutoServices.Zed.Path == "" {
		add("autoservices.zed.path", "must not be empty when zed is enabled")
	}

	if s.MediaFix.Threshold < 1 {
		add("media_fix.threshold", "must be >= 1")
	}
	if len(s.Providers.Families) == 0 {
		add("providers.families", "at least one family is required")
	}
	seen := map[string]bool{}
	for i, family := range s.Providers.Families {
		field := fmt.Sprintf("providers.families[%d]", i)
		prefix := strings.ToUpper(strings.TrimSpace(family.Prefix))
		if prefix == "" {
			add(field+".prefix", "must not be empty")
			continue
		}
		for _, r := range prefix {
			if !isFamilyPrefixRune(r) {
				add(field+".prefix", "must contain only A-Z, 0-9 and _")
				break
			}
		}
		if seen[prefix] {
			add(field+".prefix", "duplicate family prefix")
		}
		seen[prefix] = true
		secure(field+".base_url", family.BaseURL)
		if family.ClientBaseURL != "" {
			secure(field+".client_base_url", family.ClientBaseURL)
		}
		if family.TierURL != "" {
			secure(field+".tier_url", family.TierURL)
		}
		switch family.WireAPI {
		case "", "chat", "responses":
		default:
			add(field+".wire_api", `must be "chat" or "responses"`)
		}
	}

	if s.Feed.Enabled && s.Feed.AuthToken == "" {
		add("feed.auth_token", "required when the feed server is enabled")
	}
	if s.Feed.Port < 1 || s.Feed.Port > 65535 {
		add("feed.port", "must be between 1 and 65535")
	}

	switch strings.ToLower(strings.TrimSpace(s.Logging.Level)) {
	case "debug", "info", "warn", "warning", "error":
	default:
		add("logging.level", `must be one of debug, info, warn, error`)
	}

	if s.Server.Port < 1 || s.Server.Port > 65535 {
		add("server.port", "must be between 1 and 65535")
	}
	if s.Database.Host == "" {
		add("database.host", "must not be empty")
	}
	if s.Database.User == "" {
		add("database.user", "must not be empty")
	}
	if s.Database.Name == "" {
		add("database.name", "must not be empty")
	}
	switch s.Database.SSLMode {
	case "disable", "require", "verify-ca", "verify-full":
	default:
		add("database.ssl_mode", `must be one of disable, require, verify-ca, verify-full`)
	}
	if s.NVIDIA.Timeout <= 0 {
		add("nvidia.timeout", "must be positive")
	}
	switch s.MCP.Transport {
	case "stdio", "http":
	default:
		add("mcp.transport", `must be "stdio" or "http"`)
	}
	if s.Job.WorkerCount < 1 {
		add("job.worker_count", "must be >= 1")
	}
	if s.Job.QueueSize < 1 {
		add("job.queue_size", "must be >= 1")
	}
	if s.Job.Timeout <= 0 {
		add("job.timeout", "must be positive")
	}
	if s.Update.Enabled && strings.TrimSpace(s.Update.ManifestURL) != "" {
		secure("update.manifest_url", s.Update.ManifestURL)
	}
	if s.Update.CheckInterval <= 0 {
		add("update.check_interval", "must be positive")
	}
	switch strings.ToLower(strings.TrimSpace(s.Providers.Models)) {
	case "free_only", "all":
	default:
		add("providers.models", `must be "free_only" or "all"`)
	}
	if s.Providers.TierRecheckInterval <= 0 {
		add("providers.tier_recheck_interval", "must be positive")
	}
	if s.Limits.MonitorInterval <= 0 {
		add("limits.monitor_interval", "must be positive")
	}
	if s.Limits.ModelCooldown <= 0 {
		add("limits.model_cooldown", "must be positive")
	}
	if s.Limits.AccountCooldown <= 0 {
		add("limits.account_cooldown", "must be positive")
	}
	if s.Clients.Codex.Enabled && s.Clients.Codex.Path == "" {
		add("clients.codex.path", "must not be empty when enabled")
	}
	if s.Clients.Hermes.Enabled && (s.Clients.Hermes.Path == "" || s.Clients.Hermes.EnvPath == "") {
		add("clients.hermes.path/env_path", "must not be empty when enabled")
	}
	if s.Clients.Antigravity.Enabled && s.Clients.Antigravity.Path == "" {
		add("clients.antigravity.path", "must not be empty when enabled")
	}
	if s.Clients.Antigravity.GeminiBaseURL != "" {
		secure("clients.antigravity.gemini_base_url", s.Clients.Antigravity.GeminiBaseURL)
	}
	validateCodexChatGPTAccounts(s.Clients.Codex.ChatGPTAccounts, add)
	if s.Clients.Goose.Enabled && strings.TrimSpace(s.Clients.Goose.Dir) == "" {
		add("clients.goose.dir", "must not be empty when goose is enabled")
	}
	account := strings.TrimSpace(s.Agents.DefaultAccount)
	model := strings.TrimSpace(s.Agents.DefaultModel)
	if account != "" && model == "" {
		add("agents.default_model", "required when agents.default_account is set")
	}
	if model != "" && account == "" {
		add("agents.default_account", "required when agents.default_model is set")
	}
	if s.Memory.Enabled {
		switch strings.ToLower(strings.TrimSpace(s.Memory.Compaction.Strategy)) {
		case "model", "deterministic":
		default:
			add("memory.compaction.strategy", `must be "model" or "deterministic"`)
		}
		if s.Memory.Compaction.AfterTurns < 1 {
			add("memory.compaction.after_turns", "must be >= 1")
		}
		if s.Memory.Compaction.TokenBudgetPct < 1 || s.Memory.Compaction.TokenBudgetPct > 100 {
			add("memory.compaction.token_budget_pct", "must be between 1 and 100")
		}
		if s.Memory.Compaction.TokenBudget < 1 {
			add("memory.compaction.token_budget_tokens", "must be >= 1")
		}
		if s.Memory.Compaction.KeepTurns < 1 {
			add("memory.compaction.keep_turns", "must be >= 1")
		}
		if s.Memory.Compaction.ToolOutputCap < 1 {
			add("memory.compaction.tool_output_cap_bytes", "must be >= 1")
		}
	}
	if s.Bridge.Enabled {
		if s.Bridge.Bind == "" {
			add("bridge.bind", "must not be empty")
		}
		if s.Bridge.Port < 1 || s.Bridge.Port > 65535 {
			add("bridge.port", "must be between 1 and 65535")
		}
		if strings.TrimSpace(s.Bridge.AuthToken) == "" && !s.Bridge.AllowAnonymous {
			add("bridge.auth_token", "required when the bridge is enabled (it fronts paid keys); set bridge.allow_anonymous=true to front it with no token")
		}
		// Anything other than loopback without a token is an open proxy to the
		// configured provider keys.
		if s.Bridge.AllowAnonymous && !isLoopbackBind(s.Bridge.Bind) {
			add("bridge.allow_anonymous", "only permitted with a loopback bind address")
		}
		// allow_anonymous with a pinned token is contradictory: the operator
		// either opens the bridge or pins a token, not both.
		if s.Bridge.AllowAnonymous && strings.TrimSpace(s.Bridge.AuthToken) != "" {
			add("bridge.allow_anonymous", "must not be set together with bridge.auth_token; either pin a token or open the bridge, not both")
		}
		switch strings.ToLower(strings.TrimSpace(s.Bridge.Rotation)) {
		case "least_used", "round_robin", "sticky":
		default:
			add("bridge.rotation", `must be "least_used", "round_robin" or "sticky"`)
		}
		switch strings.ToLower(strings.TrimSpace(s.Bridge.Models)) {
		case "inherit", "free_only", "all":
		default:
			add("bridge.models", `must be "inherit", "free_only" or "all"`)
		}
		if s.Bridge.MCP.Enabled {
			switch strings.ToLower(strings.TrimSpace(s.Bridge.MCP.Transport)) {
			case "stdio", "http":
			default:
				add("bridge.mcp.transport", `must be "stdio" or "http"`)
			}
		}
	}

	if len(problems) > 0 {
		return fmt.Errorf("settings invalid: %s", strings.Join(problems, "; "))
	}
	return nil
}
