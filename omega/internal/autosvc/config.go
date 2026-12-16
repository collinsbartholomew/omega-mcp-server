package autosvc

import (
	"fmt"
	"path/filepath"
	"strings"
	"time"

	"omega/internal/settings"
)

type Provider struct {
	ID      string
	Name    string
	Key     string // inline API key (from the environment or a key file)
	KeyFile string
	// KeyVar is the exported variable name that holds the key. For
	// environment accounts it is the <FAMILY>_AGENT_<N> variable, which the
	// pi writer keeps as a "$VAR" reference instead of embedding the secret.
	KeyVar string
	// ModelsPolicy is the family-level override of providers.models (empty =
	// inherit the global setting).
	ModelsPolicy string
	// KeyPrefix is the prefix every credential of this family must carry
	// (nvapi- for NVIDIA, thk_ for Token Harbor). Crush reads the environment
	// variable itself, so the generated rc file uses it to refuse a key that
	// belongs to a different family: NVIDIA answers a non-nvapi credential
	// with 401 "Invalid JWT serialization: Missing dot delimiter(s)".
	KeyPrefix string
	BaseURL   string
	// ClientBaseURL is the endpoint editors and pi should talk to directly.
	// The daemon may use a tunnel for BaseURL, but a client config must point
	// at the real provider unless the family itself is the endpoint.
	ClientBaseURL string
	Primary       string
	Small         string
	// FreeOnly keeps only free models from the provider's catalog: an entry is
	// free when its id ends in ":free" or every pricing field is zero. Paid
	// routes therefore never reach a Crush allowlist.
	FreeOnly bool
	// DefaultMaxTokens is emitted as --default-max-tokens for every chat model
	// when positive. Zero leaves the flag out (NVIDIA behaviour).
	DefaultMaxTokens int
	// ReasoningEffort is the value emitted as --reasoning-effort for chat
	// models without toggleable reasoning. Empty means "the historical
	// default": "max" for a normal provider, and no flag at all for a FreeOnly
	// provider so a model whose reasoning surface is unknown is never sent a
	// value the gateway might reject.
	ReasoningEffort string
	// TierURL reports the account plan/tier; empty means the family is free by
	// definition (NVIDIA).
	TierURL string
	// FreeSuffix marks free models with the :free suffix when the provider
	// mixes free and paid ids (Token Harbor).
	FreeSuffix bool
	// FreeModelsField means the tier endpoint lists the free model ids the key
	// may call right now (Token Harbor's allowance API).
	FreeModelsField bool
	// HasPricing means the catalog carries per-model pricing.
	HasPricing bool
	// WireAPI is the client API shape for this family (chat | responses).
	WireAPI string
	// APIKeyHeader is the header name used to send the API key during model
	// discovery. Defaults to "Authorization"; AgentRouter.org uses
	// "x-api-key" instead and additionally requires wire-image headers.
	APIKeyHeader string
	// ExtraHeaders are additional headers sent with every request the prober
	// makes. AgentRouter's /v1/models endpoint requires Claude Code wire-image
	// headers (User-Agent, anthropic-version, anthropic-beta) to pass its WAF.
	ExtraHeaders map[string]string
}

type ModelFeedConfig struct {
	Enabled         bool
	Port            int
	BaseURL         string
	AuthToken       string
	ReadTimeout     time.Duration
	WriteTimeout    time.Duration
	CORSOrigins     []string
	RateLimitRPS    int
	RateLimitBurst  int
	RateLimitMaxIPs int
}

type KeyPoolConfig struct {
	CooldownDuration time.Duration
	MaxFailures      int
}

type Config struct {
	BaseURL                  string
	Interval                 time.Duration
	ModelListRefreshInterval time.Duration
	ProbeTimeout             time.Duration
	ProviderTimeout          time.Duration
	FullRerunInterval        time.Duration
	ModelsTimeout            time.Duration
	MediaProbeTimeout        time.Duration
	Concurrency              int
	MaxProbeConcurrency      int
	HealthyRecheckInterval   time.Duration
	MediaRecheckInterval     time.Duration
	OverloadCooldown         time.Duration
	// ProbingEnabled controls whether the daemon talks to the provider
	// endpoints at all. When it is off the daemon only maintains the session
	// media fix, so it cannot interfere with how Crush connects to a provider
	// or rewrite the model allowlists Crush reads.
	ProbingEnabled    bool
	ConfigDir         string
	StateDir          string
	ProviderDir       string
	LockFile          string
	StatusFile        string
	GooseConfigDir    string
	GooseProviderName string
	ZedEnabled        bool
	// ZedRotation selects bridge (the default) or direct routing for Zed.
	ZedRotation     string
	ZedSettingsPath string
	// ReloadInterval is how often the running daemon re-reads the settings
	// file. Zero disables live reload.
	ReloadInterval time.Duration
	// SettingsPath is the file the live settings came from.
	SettingsPath string
	// ModelsPolicy is "free_only" (default) or "all": whether paid models may
	// be registered when an account is on a paid plan.
	ModelsPolicy string
	// TierRecheckInterval controls how often account plans are refreshed.
	TierRecheckInterval time.Duration
	// Live limit tracking (settings.limits).
	LimitsEnabled        bool
	LimitMonitorInterval time.Duration
	LimitModelCooldown   time.Duration
	LimitAccountCooldown time.Duration
	HonorRetryAfter      bool
	DropLimitedModels    bool
	// Bridge (in-process OpenAI/Gemini-compatible provider bridge + MCP).
	BridgeEnabled        bool
	BridgeBind           string
	BridgePort           int
	BridgeToken          string
	BridgeAllowAnonymous bool
	BridgeRotation       string
	BridgeCooldown       time.Duration
	BridgeModelsPolicy   string
	// Memory is the MCP context-management policy.
	Memory settings.Memory
	// Clients holds the per-client writer targets.
	Clients settings.Clients
	// Agents selects the account and model the downstream coding agents
	// default to (settings.agents).
	Agents settings.Agents
	// Self-update policy (internal/updater).
	UpdateEnabled         bool
	UpdateManifestURL     string
	UpdateCheckInterval   time.Duration
	UpdateAutoApply       bool
	UpdateAllowPrerelease bool
	UpdateRequireChecksum bool
	// UpdatePublicKey is the pinned release signing key (base64). Empty means
	// the checksum is the only verification available.
	UpdatePublicKey []byte
	Providers       []Provider
	// Warnings collects provider-discovery problems (a broken or duplicate
	// key, a malformed legacy key file). They are logged and surfaced in the
	// status file instead of failing the whole run.
	Warnings  []string
	ModelFeed ModelFeedConfig
	KeyPool   KeyPoolConfig
	Logging   LoggingConfig
	MediaFix  MediaFixConfig
	// MCPEnabled is the global MCP switch (settings.mcp.enabled).
	MCPEnabled bool
	// MCPModels scopes which models the MCP surfaces expose (empty = all).
	MCPModels []string
	// MCPToolOutputCap bounds every MCP tool result in characters.
	MCPToolOutputCap int
}

type LoggingConfig struct {
	Level  string
	Output string // "stderr", "stdout", or file path
}

func DefaultConfig() (Config, error) {
	return loadConfig(defaultLookup())
}

// isSecureBaseURL reports whether a base URL is safe to send an API key to:
// https anywhere, http only for loopback (local dev).
func isSecureBaseURL(raw string) bool {
	if strings.HasPrefix(raw, "https://") {
		return true
	}
	for _, prefix := range []string{"http://localhost", "http://127.0.0.1", "http://[::1]"} {
		if strings.HasPrefix(raw, prefix) {
			return true
		}
	}
	return false
}

// Validate checks the configuration for required values and returns an error if invalid.
func (c *Config) Validate() error {
	if c.BaseURL == "" {
		return fmt.Errorf("base URL is required")
	}
	if !isSecureBaseURL(c.BaseURL) {
		return fmt.Errorf("base URL must use https:// (http:// allowed only for localhost)")
	}
	if c.Interval <= 0 {
		return fmt.Errorf("interval must be positive")
	}
	if c.ModelListRefreshInterval <= 0 {
		return fmt.Errorf("model list refresh interval must be positive")
	}
	if c.ModelListRefreshInterval > c.Interval {
		// Fast refresh must not be slower than the full cycle
		c.ModelListRefreshInterval = c.Interval
	}
	if c.ProbeTimeout <= 0 {
		return fmt.Errorf("probe timeout must be positive")
	}
	if c.Concurrency < 1 || c.Concurrency > 64 {
		return fmt.Errorf("concurrency must be between 1 and 64")
	}
	if c.MaxProbeConcurrency < 1 || c.MaxProbeConcurrency > 64 {
		return fmt.Errorf("max probe concurrency must be between 1 and 64")
	}
	if c.HealthyRecheckInterval <= 0 {
		return fmt.Errorf("healthy recheck interval must be positive")
	}
	if c.MediaRecheckInterval <= 0 {
		return fmt.Errorf("media recheck interval must be positive")
	}
	if c.OverloadCooldown < 0 {
		return fmt.Errorf("overload cooldown must not be negative")
	}
	if c.ConfigDir == "" {
		return fmt.Errorf("config directory is required")
	}
	if c.StateDir == "" {
		return fmt.Errorf("state directory is required")
	}

	// Every provider must point at an endpoint that is safe to send a
	// credential to, and probing needs at least one usable account. A
	// media-fix-only daemon (probing disabled) may run without any key.
	for _, p := range c.Providers {
		if p.BaseURL != "" && !isSecureBaseURL(p.BaseURL) {
			return fmt.Errorf("provider %s: base URL must use https:// (http:// allowed only for localhost)", p.ID)
		}
	}
	if c.ProbingEnabled && len(c.Providers) == 0 {
		return fmt.Errorf("no provider credentials found; export NVIDIA_AGENT_1 / TOKENHARBOR_AGENT_1 (or set providers.keys_file in the settings file)")
	}

	if c.ModelFeed.Enabled {
		if c.ModelFeed.AuthToken == "" {
			return fmt.Errorf("feed auth token is required when the model feed is enabled")
		}
		if c.ModelFeed.Port < 1 || c.ModelFeed.Port > 65535 {
			return fmt.Errorf("model feed port must be between 1 and 65535")
		}
		if c.ModelFeed.ReadTimeout <= 0 {
			return fmt.Errorf("model feed read timeout must be positive")
		}
		if c.ModelFeed.WriteTimeout <= 0 {
			return fmt.Errorf("model feed write timeout must be positive")
		}
	}

	return nil
}

// loadConfig builds the runtime configuration from the settings system:
// defaults, then the settings file, then environment overrides.
func loadConfig(lookup func(string) string) (Config, error) {
	// A system unit starts with no HOME, and os.UserHomeDir only reads HOME
	// back, so the passwd database is what lets the daemon find its settings
	// under a bare environment.
	home, err := settings.ResolveHome(lookup)
	if err != nil {
		return Config{}, err
	}
	if !filepath.IsAbs(home) {
		return Config{}, fmt.Errorf("HOME must be an absolute path, got %q", home)
	}

	path := settings.Path(lookup)
	loaded, err := settings.Load(path, lookup)
	if err != nil {
		return Config{}, err
	}
	return configFromSettings(loaded, lookup, path), nil
}

// configFromSettings maps the shared settings tree onto the daemon runtime
// view and resolves the provider accounts.
func configFromSettings(s settings.Settings, lookup func(string) string, path string) Config {
	keysFileEnv := parseEnvAssignments(readFileQuietly(s.Providers.KeysFile))
	agentLookup := func(name string) string {
		if value := strings.TrimSpace(lookup(name)); value != "" {
			return value
		}
		if !isAgentCredentialVar(name) {
			return ""
		}
		if value := strings.TrimSpace(s.Providers.Accounts[name]); value != "" {
			return value
		}
		return keysFileEnv[name]
	}

	providers, warnings := discoverProviders(agentLookup, s.Providers.Families, s.Providers.MaxAccounts, s.AutoServices.BaseURL)
	legacy, legacyWarnings := legacyKeyFileProviders(s.AutoServices.ConfigDir, s.Providers.Families, providers, agentLookup, s.AutoServices.BaseURL)

	feedPort := s.Feed.Port
	feedBaseURL := strings.TrimSpace(s.Feed.BaseURL)
	if feedBaseURL == "" {
		feedBaseURL = fmt.Sprintf("http://localhost:%d", feedPort)
	}

	cfg := Config{
		BaseURL:                  s.AutoServices.BaseURL,
		Interval:                 time.Duration(s.AutoServices.Interval),
		ModelListRefreshInterval: time.Duration(s.AutoServices.ModelListRefreshInterval),
		ProbeTimeout:             time.Duration(s.AutoServices.ProbeTimeout),
		ProviderTimeout:          time.Duration(s.AutoServices.ProviderTimeout),
		FullRerunInterval:        time.Duration(s.AutoServices.FullRerunInterval),
		ModelsTimeout:            time.Duration(s.AutoServices.ModelsTimeout),
		MediaProbeTimeout:        time.Duration(s.AutoServices.MediaProbeTimeout),
		Concurrency:              s.AutoServices.Concurrency,
		MaxProbeConcurrency:      s.AutoServices.MaxProbeConcurrency,
		HealthyRecheckInterval:   time.Duration(s.AutoServices.HealthyRecheckInterval),
		MediaRecheckInterval:     time.Duration(s.AutoServices.MediaRecheckInterval),
		OverloadCooldown:         time.Duration(s.AutoServices.OverloadCooldown),
		ProbingEnabled:           s.AutoServices.ProbingEnabled,
		ConfigDir:                filepath.Clean(s.AutoServices.ConfigDir),
		StateDir:                 filepath.Clean(s.AutoServices.StateDir),
		GooseConfigDir:           s.AutoServices.Goose.ConfigDir,
		GooseProviderName:        s.AutoServices.Goose.ProviderName,
		ZedEnabled:               s.AutoServices.Zed.Enabled,
		ZedSettingsPath:          filepath.Clean(s.AutoServices.Zed.Path),
		ZedRotation:              s.AutoServices.Zed.Rotation,
		ReloadInterval:           time.Duration(s.AutoServices.ReloadInterval),
		SettingsPath:             path,
		ModelsPolicy:             s.Providers.Models,
		TierRecheckInterval:      time.Duration(s.Providers.TierRecheckInterval),
		LimitsEnabled:            s.Limits.Enabled,
		LimitMonitorInterval:     time.Duration(s.Limits.MonitorInterval),
		LimitModelCooldown:       time.Duration(s.Limits.ModelCooldown),
		LimitAccountCooldown:     time.Duration(s.Limits.AccountCooldown),
		HonorRetryAfter:          s.Limits.HonorRetryAfter,
		DropLimitedModels:        s.Limits.DropLimitedModels,
		BridgeEnabled:            s.Bridge.Enabled,
		BridgeBind:               s.Bridge.Bind,
		BridgePort:               s.Bridge.Port,
		BridgeToken:              s.Bridge.AuthToken,
		BridgeAllowAnonymous:     s.Bridge.AllowAnonymous,
		BridgeRotation:           s.Bridge.Rotation,
		BridgeCooldown:           time.Duration(s.Bridge.Cooldown),
		BridgeModelsPolicy:       s.Bridge.ModelPolicyEffective(s.Providers.Models),
		Memory:                   s.Memory,
		Clients:                  s.Clients,
		Agents:                   s.Agents,
		UpdateEnabled:            s.Update.Enabled,
		UpdateManifestURL:        s.Update.ManifestURL,
		UpdateCheckInterval:      time.Duration(s.Update.CheckInterval),
		UpdateAutoApply:          s.Update.AutoApply,
		UpdateAllowPrerelease:    s.Update.AllowPrerelease,
		UpdateRequireChecksum:    s.Update.RequireChecksum,
		UpdatePublicKey:          decodeSigningKey(s.Update.PublicKey),
		Providers:                append(providers, legacy...),
		Warnings:                 append(warnings, legacyWarnings...),
		ModelFeed: ModelFeedConfig{
			Enabled:         s.Feed.Enabled,
			Port:            feedPort,
			BaseURL:         feedBaseURL,
			AuthToken:       s.Feed.AuthToken,
			ReadTimeout:     time.Duration(s.Feed.ReadTimeout),
			WriteTimeout:    time.Duration(s.Feed.WriteTimeout),
			CORSOrigins:     s.Feed.CORSOrigins,
			RateLimitRPS:    s.Feed.RateLimitRPS,
			RateLimitBurst:  s.Feed.RateBurst,
			RateLimitMaxIPs: s.Feed.MaxIPs,
		},
		KeyPool: KeyPoolConfig{
			CooldownDuration: time.Duration(s.Feed.KeyPool.Cooldown),
			MaxFailures:      s.Feed.KeyPool.MaxFailures,
		},
		Logging: LoggingConfig{
			Level:  s.Logging.Level,
			Output: s.Logging.Output,
		},
		MCPToolOutputCap: s.MCP.ToolOutputCap,
		MCPEnabled:       s.MCP.Enabled,
		MCPModels:        append([]string(nil), s.MCP.Models...),
		MediaFix: MediaFixConfig{
			Enabled:          s.MediaFix.Enabled,
			Keep:             s.MediaFix.Keep,
			Threshold:        s.MediaFix.Threshold,
			Interval:         time.Duration(s.MediaFix.Interval),
			DBRoots:          s.MediaFix.DBRoots,
			MaxDBBytes:       int64(s.MediaFix.MaxDBBytes),
			SanitizeControls: s.MediaFix.SanitizeControls,

			MaxControlRowsPerSweep: s.MediaFix.MaxControlRowsPerSweep,
		},
	}
	cfg.ProviderDir = filepath.Join(cfg.StateDir, "providers")
	cfg.LockFile = filepath.Join(cfg.StateDir, "lock")
	cfg.StatusFile = filepath.Join(cfg.StateDir, "status.json")
	applyAgentDefaults(&cfg)
	return cfg
}

// applyAgentDefaults makes the configured default account's primary model the
// one every client picks. It only rewrites the in-memory provider so the Crush
// allowlist (model large), zed and the Codex model selection agree; a model
// that is not in the account's allowlist is ignored at write time.
func applyAgentDefaults(cfg *Config) {
	account := strings.TrimSpace(cfg.Agents.DefaultAccount)
	model := strings.TrimSpace(cfg.Agents.DefaultModel)
	if account == "" || model == "" {
		return
	}
	for i := range cfg.Providers {
		if cfg.Providers[i].ID == account {
			cfg.Providers[i].Primary = model
		}
	}
}
