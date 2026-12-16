package settings

import (
	"os"
	"path/filepath"
	"strings"
	"time"
)

// Defaults returns the complete configuration with every default in place.
// It is the single definition of "factory settings": the file layer starts
// from this value, `config init` writes it out, and `config reset-defaults`
// restores it.
func Defaults(home string) Settings {
	return DefaultsFor(home, func(string) string { return "" })
}

// DefaultsFor is Defaults with XDG support: the config base honours
// XDG_CONFIG_HOME, the state base XDG_STATE_HOME.
func DefaultsFor(home string, lookup func(string) string) Settings {
	configBase := strings.TrimSpace(lookup("XDG_CONFIG_HOME"))
	if configBase == "" {
		configBase = filepath.Join(home, ".config")
	}
	stateBase := strings.TrimSpace(lookup("XDG_STATE_HOME"))
	if stateBase == "" {
		stateBase = filepath.Join(home, ".local", "state")
	}
	configDir := filepath.Join(configBase, "crush")
	stateDir := filepath.Join(stateBase, "omega-auto-services")
	return Settings{
		AutoServices: AutoServices{
			ProbingEnabled:           true,
			BaseURL:                  "https://integrate.api.nvidia.com/v1",
			Interval:                 Duration(10 * time.Minute),
			ModelListRefreshInterval: Duration(30 * time.Second),
			ProbeTimeout:             Duration(15 * time.Minute),
			ProviderTimeout:          Duration(15 * time.Minute),
			FullRerunInterval:        Duration(24 * time.Hour),
			ModelsTimeout:            Duration(time.Minute),
			Concurrency:              3,
			MaxProbeConcurrency:      6,
			HealthyRecheckInterval:   Duration(time.Hour),
			MediaRecheckInterval:     Duration(6 * time.Hour),
			OverloadCooldown:         Duration(2 * time.Minute),
			ConfigDir:                configDir,
			StateDir:                 stateDir,
			Goose: Goose{
				ConfigDir:    filepath.Join(home, ".config", "goose", "custom_providers"),
				ProviderName: "nvidia_nim",
			},
			// DeepAI is fully removed: the loader strips the deprecated key from
			// settings files written before the removal.
			Zed: Client{
				Enabled:  true,
				Path:     ZedSettingsPath(home, lookup),
				Rotation: "bridge",
			},
			ReloadInterval: Duration(30 * time.Second),
		},
		MediaFix: MediaFix{
			Enabled:          true,
			SanitizeControls: true,
			Keep:             1,
			Threshold:        2,
			Interval:         Duration(60 * time.Second),
			// Skip databases larger than this (0 = no limit). Set to 256 MiB to
			// bound sweep cost while still allowing normal-sized databases.
			MaxDBBytes: Size(268435456),
			// One sweep of a backlog this size keeps memory flat; a database
			// with more poisoned messages is finished over the next sweeps.
			MaxControlRowsPerSweep: 2000,
		},
		Providers: Providers{
			MaxAccounts:         99,
			Models:              "free_only",
			TierRecheckInterval: Duration(time.Hour),
			Families: []Family{
				{
					Prefix:           "NVIDIA",
					DisplayName:      "NVIDIA",
					KeyPrefix:        "nvapi-",
					BaseURL:          "https://integrate.api.nvidia.com/v1",
					ClientBaseURL:    "https://integrate.api.nvidia.com/v1",
					Primary:          "nvidia/nemotron-3.5-super-vl-120b-a12b",
					Small:            "nvidia/nemotron-3.5-lightning-30b-a3b",
					Enabled:          true,
					LegacyGlob:       "nim*.env",
					UseGlobalBaseURL: true,
					WireAPI:          "chat",
				},
				{
					Prefix:           "TOKENHARBOR",
					DisplayName:      "Token Harbor",
					KeyPrefix:        "thk_",
					BaseURL:          "https://tokenharbor.ai/v1",
					ClientBaseURL:    "https://tokenharbor.ai/v1",
					FreeOnly:         true,
					DefaultMaxTokens: 128000,
					Enabled:          true,
					LegacyGlob:       "tokenharbor*.env",
					BareFirstID:      true,
					TierURL:          "https://tokenharbor.ai/api/cli/free-tier",
					FreeSuffix:       true,
					HasPricing:       true,
					WireAPI:          "responses",
					FreeModelsField:  true,
				},
				{
					// 100milionseek: OpenAI-compatible chat gateway. Verified
					// live: GET /v1/models (context_length, max_output_tokens,
					// price_label), POST /v1/chat/completions, and no
					// /v1/responses route, so Codex goes through the bridge
					// like every other chat-only family. One model carries a
					// provider-specific endpoint (/v1/systemone), which the
					// catalog's own "endpoint" field names.
					Prefix:        "HMS",
					DisplayName:   "100milionseek",
					KeyPrefix:     "hms-",
					BaseURL:       "https://100milionseek.top/v1",
					ClientBaseURL: "https://100milionseek.top/v1",
					WireAPI:       "chat",
					HasPricing:    true,
					FreeSuffix:    true,
					Enabled:       true,
				},
				{
					// Preparation only: coarena.ai is an OpenAI-compatible chat
					// gateway whose integration the user explicitly deferred
					// ("don't integrate yet, preparation is enough"). Shipped
					// disabled with the verified base URL, so turning it on is
					// config set providers.families.<n>.enabled true plus
					// exporting COARENA_AGENT_1, like every other family.
					Prefix:      "COARENA",
					DisplayName: "Coarena",
					// The OpenAI-compatible base is /api/v1: every client appends
					// its own /chat/completions, which only exists under the
					// version segment (the bare /api is the Anthropic SDK base
					// and answers 404 to a chat route).
					KeyPrefix:     "coa_",
					BaseURL:       "https://coarena.ai/api/v1",
					ClientBaseURL: "https://coarena.ai/api/v1",
					WireAPI:       "responses",
					HasPricing:    true,
					// The catalog is paid; only a family-level "all" registers
					// it under a global free_only policy.
					Models:  "all",
					Enabled: true,
				},
				{
					// AgentRouter: an OpenAI-compatible chat gateway at agentrouter.org.
					// /v1/models requires x-api-key auth plus Claude Code wire-image
					// headers to pass its WAF; chat completions use standard Bearer auth.
					// Only deepseek-v4.1-flash is available in the default group.
					Prefix:        "AGENTROUTER",
					DisplayName:   "AgentRouter",
					KeyPrefix:     "sk-",
					BaseURL:       "https://agentrouter.org/v1",
					ClientBaseURL: "https://agentrouter.org/v1",
					APIKeyHeader:  "x-api-key",
					ExtraHeaders: map[string]string{
						"User-Agent":        "claude-cli/2.1.258 (external, sdk-cli)",
						"anthropic-version": "2023-06-01",
						"anthropic-beta":  "max-tokens-2024-04-09,computer-use-2024-10-22,prompt-caching-2024-07-31",
					},
					Enabled: true,
				},
			},
		},
		Feed: Feed{
			Port:         8090,
			ReadTimeout:  Duration(30 * time.Second),
			WriteTimeout: Duration(30 * time.Second),
			RateLimitRPS: 100,
			RateBurst:    200,
			MaxIPs:       10000,
			KeyPool: KeyPool{
				Cooldown:    Duration(5 * time.Minute),
				MaxFailures: 3,
			},
		},
		Logging: Logging{Level: "info", Output: "stderr"},
		Server: Server{
			Host:         "127.0.0.1",
			Port:         8080,
			ReadTimeout:  Duration(30 * time.Second),
			WriteTimeout: Duration(30 * time.Second),
		},
		Database: Database{
			Host:         "localhost",
			Port:         5432,
			User:         "omega",
			Name:         "omega_production",
			SSLMode:      "require",
			MaxConns:     25,
			MaxIdleConns: 5,
		},
		Storage: Storage{
			Endpoint: "localhost:9000",
			Bucket:   "omega-assets",
			Region:   "us-east-1",
			UseSSL:   true,
		},
		NVIDIA: NVIDIA{
			BaseURL:    "https://ai.api.nvidia.com",
			Timeout:    Duration(120 * time.Second),
			MaxRetries: 3,
		},
		MCP: MCP{Name: "omega-media-mcp", Version: "1.0.0", Transport: "stdio", ToolOutputCap: 30000, Enabled: true},
		Job: Job{
			WorkerCount:      4,
			QueueSize:        100,
			MaxRetries:       3,
			RetryDelay:       Duration(5 * time.Second),
			Timeout:          Duration(time.Hour),
			ConcurrencyLimit: 10,
		},
		Update: Update{
			Enabled:         true,
			CheckInterval:   Duration(6 * time.Hour),
			AutoApply:       true,
			RequireChecksum: true,
		},
		Limits: Limits{
			Enabled:           true,
			MonitorInterval:   Duration(5 * time.Minute),
			ModelCooldown:     Duration(15 * time.Minute),
			AccountCooldown:   Duration(30 * time.Minute),
			HonorRetryAfter:   true,
			DropLimitedModels: true,
		},
		Clients: Clients{
			Claude: ClaudeTarget{
				Enabled:         true,
				Path:            ClaudePath(home),
				MCP:             true,
				OnlyIfInstalled: false,
			},
			Crush: CrushTarget{
				Enabled:         true,
				Path:            CrushRcPath(home),
				RequestTimeout:  Duration(1500 * time.Second),
				OnlyIfInstalled: false,
				// The bridge is the default for every client: one endpoint, one
				// credential, and the account keys never leave the daemon.
				Rotation: "bridge",
			},
			Codex:  CodexTarget{Enabled: true, Path: CodexPath(home), OnlyIfInstalled: false},
			Hermes: hermesTarget(home),
			Antigravity: AntigravityTarget{
				Enabled:         true,
				Path:            AntigravityMCPPath(home),
				SettingsPath:    AntigravitySettingsPath(home),
				OnlyIfInstalled: false,
			},
			// goose keeps its config under ~/.config/goose and its declarative
			// providers in custom_providers/; on Windows that is
			// %APPDATA%\Block\goose\config\custom_providers.
			Goose: GooseTarget{
				Enabled:         true,
				Dir:             GooseProvidersDir(home),
				OnlyIfInstalled: false,
				Rotation:        "bridge",
			},
			DeepAICode: DeepAICodeTarget{
				Enabled:  true,
				Path:     DeepAICodePath(home),
				Rotation: "bridge",
			},
		},
		Memory: Memory{
			Enabled: true,
			Redact:  true,
			Compaction: MemoryCompaction{
				AfterTurns:     20,
				TokenBudgetPct: 70,
				TokenBudget:    90000,
				KeepTurns:      5,
				ToolOutputCap:  8192,
				Strategy:       "model",
			},
		},
		Bridge: Bridge{
			Enabled:  false,
			Bind:     "127.0.0.1",
			Port:     8091,
			Rotation: "least_used",
			Cooldown: Duration(2 * time.Minute),
			Models:   "inherit",
			MCP:      MCPBridge{Enabled: true, Transport: "stdio"},
		},
	}
}

// DefaultSettings uses the real home directory.
func DefaultSettings() Settings {
	home, _ := os.UserHomeDir()
	return Defaults(home)
}

// Family returns the family with the given prefix (case-insensitive).
func (s Settings) Family(prefix string) (Family, bool) {
	for _, family := range s.Providers.Families {
		if equalFold(family.Prefix, prefix) {
			return family, true
		}
	}
	return Family{}, false
}

func equalFold(a, b string) bool {
	if len(a) != len(b) {
		return false
	}
	for i := 0; i < len(a); i++ {
		ca, cb := a[i], b[i]
		if 'A' <= ca && ca <= 'Z' {
			ca += 'a' - 'A'
		}
		if 'A' <= cb && cb <= 'Z' {
			cb += 'a' - 'A'
		}
		if ca != cb {
			return false
		}
	}
	return true
}

// hermesTarget builds the hermes target from the platform-aware paths.
func hermesTarget(home string) HermesTarget {
	configPath, envPath := HermesPaths(home)
	return HermesTarget{Enabled: true, Path: configPath, EnvPath: envPath, OnlyIfInstalled: false}
}
