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
				Enabled: true,
				Path:    DefaultZedSettingsPath(home, lookup),
			},
			ReloadInterval: Duration(30 * time.Second),
		},
		MediaFix: MediaFix{
			Enabled:          true,
			SanitizeControls: true,
			Keep:             1,
			Threshold:        2,
			Interval:         Duration(60 * time.Second),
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
		MCP: MCP{Name: "omega-media-mcp", Version: "1.0.0", Transport: "stdio", ToolOutputCap: 30000},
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
				Path:            filepath.Join(home, ".claude", "settings.json"),
				MCP:             true,
				OnlyIfInstalled: true,
			},
			Crush: CrushTarget{
				Enabled:         true,
				Path:            filepath.Join(home, ".config", "crush", "crushrc"),
				RequestTimeout:  Duration(1500 * time.Second),
				OnlyIfInstalled: true,
			},
			Codex: CodexTarget{Enabled: true, Path: filepath.Join(home, ".codex", "config.toml"), OnlyIfInstalled: true},
			Hermes: HermesTarget{
				Enabled: true, Path: filepath.Join(home, ".hermes", "config.yaml"),
				EnvPath: filepath.Join(home, ".hermes", ".env"), OnlyIfInstalled: true,
			},
			Antigravity: AntigravityTarget{
				Enabled:         true,
				Path:            filepath.Join(home, ".gemini", "config", "mcp_config.json"),
				SettingsPath:    filepath.Join(home, ".gemini", "antigravity-cli", "settings.json"),
				OnlyIfInstalled: true,
			},
			// goose keeps its config under ~/.config/goose and its declarative
			// providers in custom_providers/; on Windows that is
			// %APPDATA%\Block\goose\config\custom_providers.
			Goose: GooseTarget{
				Enabled:         true,
				Dir:             DefaultGooseProvidersDir(home),
				OnlyIfInstalled: true,
			},
			DeepAICode: DeepAICodeTarget{
				Enabled: true,
				Path:    filepath.Join(home, ".pi", "agent"),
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
