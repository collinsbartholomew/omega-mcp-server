package settings

import (
	"reflect"
	"strings"
	"testing"
	"time"
)

func TestBridgeAllowAnonymousEnvOverride(t *testing.T) {
	s := Defaults(t.TempDir())
	s.Bridge.Enabled = true
	if err := applyEnv(&s, func(key string) string {
		if key == "OMEGA_BRIDGE_ALLOW_ANONYMOUS" {
			return "true"
		}
		return ""
	}); err != nil {
		t.Fatalf("applyEnv: %v", err)
	}
	if !s.Bridge.AllowAnonymous {
		t.Fatal("OMEGA_BRIDGE_ALLOW_ANONYMOUS=true did not set bridge.allow_anonymous")
	}
}

func TestBridgeAllowAnonymousEnvWithPinnedTokenRejected(t *testing.T) {
	s := Defaults(t.TempDir())
	s.Bridge.Enabled = true
	s.Bridge.AuthToken = "tok"
	if err := applyEnv(&s, func(key string) string {
		if key == "OMEGA_BRIDGE_ALLOW_ANONYMOUS" {
			return "true"
		}
		return ""
	}); err != nil {
		t.Fatalf("applyEnv: %v", err)
	}
	if err := s.Validate(); err == nil {
		t.Fatal("allow_anonymous with a pinned auth token via env was accepted")
	} else if !strings.Contains(err.Error(), "bridge.allow_anonymous") {
		t.Errorf("validation error does not name allow_anonymous: %v", err)
	}
}

// TestEveryEnvOverrideWins sets every documented override variable and asserts
// the value lands in the settings struct: environment always wins over the
// file and the defaults, so each row must be honored by name.
func TestEveryEnvOverrideWins(t *testing.T) {
	cases := []struct {
		env   string
		value string
		check func(t *testing.T, s Settings)
	}{
		// --- auto-services ---
		{"OMEGA_PROBING_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.AutoServices.ProbingEnabled {
				t.Error("probing_enabled did not take the env value")
			}
		}},
		{"OMEGA_BASE_URL", "https://custom.example/v1", func(t *testing.T, s Settings) {
			if s.AutoServices.BaseURL != "https://custom.example/v1" {
				t.Errorf("base_url = %q", s.AutoServices.BaseURL)
			}
		}},
		{"OMEGA_INTERVAL_SECONDS", "120", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.Interval) != 2*time.Minute {
				t.Errorf("interval = %v", time.Duration(s.AutoServices.Interval))
			}
		}},
		{"OMEGA_MODEL_LIST_REFRESH_SECONDS", "45", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.ModelListRefreshInterval) != 45*time.Second {
				t.Errorf("model_list_refresh_interval = %v", time.Duration(s.AutoServices.ModelListRefreshInterval))
			}
		}},
		{"OMEGA_PROBE_TIMEOUT_SECONDS", "60", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.ProbeTimeout) != time.Minute {
				t.Errorf("probe_timeout = %v", time.Duration(s.AutoServices.ProbeTimeout))
			}
		}},
		{"OMEGA_PROVIDER_TIMEOUT_SECONDS", "60", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.ProviderTimeout) != time.Minute {
				t.Errorf("provider_timeout = %v", time.Duration(s.AutoServices.ProviderTimeout))
			}
		}},
		{"OMEGA_FULL_RERUN_INTERVAL_SECONDS", "3600", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.FullRerunInterval) != time.Hour {
				t.Errorf("full_rerun_interval = %v", time.Duration(s.AutoServices.FullRerunInterval))
			}
		}},
		{"OMEGA_MODELS_TIMEOUT_SECONDS", "90", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.ModelsTimeout) != 90*time.Second {
				t.Errorf("models_timeout = %v", time.Duration(s.AutoServices.ModelsTimeout))
			}
		}},
		{"OMEGA_MEDIA_PROBE_TIMEOUT_SECONDS", "600", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.MediaProbeTimeout) != 10*time.Minute {
				t.Errorf("media_probe_timeout = %v", time.Duration(s.AutoServices.MediaProbeTimeout))
			}
		}},
		{"OMEGA_CONCURRENCY", "7", func(t *testing.T, s Settings) {
			if s.AutoServices.Concurrency != 7 {
				t.Errorf("concurrency = %d", s.AutoServices.Concurrency)
			}
		}},
		{"OMEGA_MAX_PROBE_CONCURRENCY", "2", func(t *testing.T, s Settings) {
			if s.AutoServices.MaxProbeConcurrency != 2 {
				t.Errorf("max_probe_concurrency = %d", s.AutoServices.MaxProbeConcurrency)
			}
		}},
		{"OMEGA_HEALTHY_RECHECK_SECONDS", "900", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.HealthyRecheckInterval) != 15*time.Minute {
				t.Errorf("healthy_recheck_interval = %v", time.Duration(s.AutoServices.HealthyRecheckInterval))
			}
		}},
		{"OMEGA_MEDIA_RECHECK_SECONDS", "300", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.MediaRecheckInterval) != 5*time.Minute {
				t.Errorf("media_recheck_interval = %v", time.Duration(s.AutoServices.MediaRecheckInterval))
			}
		}},
		{"OMEGA_OVERLOAD_COOLDOWN_SECONDS", "60", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.OverloadCooldown) != time.Minute {
				t.Errorf("overload_cooldown = %v", time.Duration(s.AutoServices.OverloadCooldown))
			}
		}},
		{"OMEGA_SETTINGS_RELOAD_SECONDS", "15", func(t *testing.T, s Settings) {
			if time.Duration(s.AutoServices.ReloadInterval) != 15*time.Second {
				t.Errorf("reload_interval = %v", time.Duration(s.AutoServices.ReloadInterval))
			}
		}},
		{"OMEGA_CONFIG_DIR", "/cfg", func(t *testing.T, s Settings) {
			if s.AutoServices.ConfigDir != "/cfg" {
				t.Errorf("config_dir = %q", s.AutoServices.ConfigDir)
			}
		}},
		{"OMEGA_STATE_DIR", "/state", func(t *testing.T, s Settings) {
			if s.AutoServices.StateDir != "/state" {
				t.Errorf("state_dir = %q", s.AutoServices.StateDir)
			}
		}},
		{"OMEGA_GOOSE_CONFIG_DIR", "/goose/cfg", func(t *testing.T, s Settings) {
			if s.AutoServices.Goose.ConfigDir != "/goose/cfg" {
				t.Errorf("goose.config_dir = %q", s.AutoServices.Goose.ConfigDir)
			}
		}},
		{"OMEGA_GOOSE_PROVIDER_NAME", "goose_provider", func(t *testing.T, s Settings) {
			if s.AutoServices.Goose.ProviderName != "goose_provider" {
				t.Errorf("goose.provider_name = %q", s.AutoServices.Goose.ProviderName)
			}
		}},
		{"OMEGA_ZED_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.AutoServices.Zed.Enabled {
				t.Error("zed.enabled did not take the env value")
			}
		}},
		{"OMEGA_ZED_SETTINGS_PATH", "/zed.json", func(t *testing.T, s Settings) {
			if s.AutoServices.Zed.Path != "/zed.json" {
				t.Errorf("zed.path = %q", s.AutoServices.Zed.Path)
			}
		}},

		// --- media fix ---
		{"OMEGA_MEDIA_FIX_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.MediaFix.Enabled {
				t.Error("media_fix.enabled did not take the env value")
			}
		}},
		{"OMEGA_MEDIA_FIX_KEEP", "3", func(t *testing.T, s Settings) {
			if s.MediaFix.Keep != 3 {
				t.Errorf("media_fix.keep = %d", s.MediaFix.Keep)
			}
		}},
		{"OMEGA_MEDIA_FIX_THRESHOLD", "4", func(t *testing.T, s Settings) {
			if s.MediaFix.Threshold != 4 {
				t.Errorf("media_fix.threshold = %d", s.MediaFix.Threshold)
			}
		}},
		{"OMEGA_MEDIA_FIX_MAX_CONTROL_ROWS", "500", func(t *testing.T, s Settings) {
			if s.MediaFix.MaxControlRowsPerSweep != 500 {
				t.Errorf("media_fix.max_control_rows_per_sweep = %d", s.MediaFix.MaxControlRowsPerSweep)
			}
		}},
		{"OMEGA_MEDIA_FIX_INTERVAL", "90", func(t *testing.T, s Settings) {
			if time.Duration(s.MediaFix.Interval) != 90*time.Second {
				t.Errorf("media_fix.interval = %v", time.Duration(s.MediaFix.Interval))
			}
		}},
		{"OMEGA_MEDIA_FIX_MAX_DB_BYTES", "1048576", func(t *testing.T, s Settings) {
			if int64(s.MediaFix.MaxDBBytes) != 1048576 {
				t.Errorf("media_fix.max_db_bytes = %d", int64(s.MediaFix.MaxDBBytes))
			}
		}},

		// --- providers ---
		{"OMEGA_KEYS_FILE", "/keys", func(t *testing.T, s Settings) {
			if s.Providers.KeysFile != "/keys" {
				t.Errorf("providers.keys_file = %q", s.Providers.KeysFile)
			}
		}},
		{"OMEGA_MAX_ACCOUNTS", "10", func(t *testing.T, s Settings) {
			if s.Providers.MaxAccounts != 10 {
				t.Errorf("providers.max_accounts = %d", s.Providers.MaxAccounts)
			}
		}},
		{"OMEGA_NVIDIA_ENABLED", "false", func(t *testing.T, s Settings) {
			if len(s.Providers.Families) == 0 || s.Providers.Families[0].Enabled {
				t.Error("family enabled did not take the env value")
			}
		}},

		// --- feed ---
		{"OMEGA_MODEL_FEED_ENABLED", "true", func(t *testing.T, s Settings) {
			if !s.Feed.Enabled {
				t.Error("feed.enabled did not take the env value")
			}
		}},
		{"OMEGA_MODEL_FEED_PORT", "8091", func(t *testing.T, s Settings) {
			if s.Feed.Port != 8091 {
				t.Errorf("feed.port = %d", s.Feed.Port)
			}
		}},
		{"OMEGA_MODEL_FEED_BASE_URL", "http://feed.example", func(t *testing.T, s Settings) {
			if s.Feed.BaseURL != "http://feed.example" {
				t.Errorf("feed.base_url = %q", s.Feed.BaseURL)
			}
		}},
		{"OMEGA_MODEL_FEED_AUTH_TOKEN", "tok", func(t *testing.T, s Settings) {
			if s.Feed.AuthToken != "tok" {
				t.Errorf("feed.auth_token = %q", s.Feed.AuthToken)
			}
		}},
		{"OMEGA_MODEL_FEED_CORS_ORIGINS", "http://a, http://b", func(t *testing.T, s Settings) {
			if want := []string{"http://a", "http://b"}; !reflect.DeepEqual(s.Feed.CORSOrigins, want) {
				t.Errorf("feed.cors_origins = %v", s.Feed.CORSOrigins)
			}
		}},
		{"OMEGA_MODEL_FEED_READ_TIMEOUT", "15s", func(t *testing.T, s Settings) {
			if time.Duration(s.Feed.ReadTimeout) != 15*time.Second {
				t.Errorf("feed.read_timeout = %v", time.Duration(s.Feed.ReadTimeout))
			}
		}},
		{"OMEGA_MODEL_FEED_WRITE_TIMEOUT", "10s", func(t *testing.T, s Settings) {
			if time.Duration(s.Feed.WriteTimeout) != 10*time.Second {
				t.Errorf("feed.write_timeout = %v", time.Duration(s.Feed.WriteTimeout))
			}
		}},
		{"OMEGA_KEY_POOL_COOLDOWN", "1m", func(t *testing.T, s Settings) {
			if time.Duration(s.Feed.KeyPool.Cooldown) != time.Minute {
				t.Errorf("feed.key_pool.cooldown = %v", time.Duration(s.Feed.KeyPool.Cooldown))
			}
		}},
		{"OMEGA_KEY_POOL_MAX_FAILURES", "5", func(t *testing.T, s Settings) {
			if s.Feed.KeyPool.MaxFailures != 5 {
				t.Errorf("feed.key_pool.max_failures = %d", s.Feed.KeyPool.MaxFailures)
			}
		}},

		// --- logging ---
		{"OMEGA_LOG_LEVEL", "debug", func(t *testing.T, s Settings) {
			if s.Logging.Level != "debug" {
				t.Errorf("logging.level = %q", s.Logging.Level)
			}
		}},
		{"OMEGA_LOG_OUTPUT", "stdout", func(t *testing.T, s Settings) {
			if s.Logging.Output != "stdout" {
				t.Errorf("logging.output = %q", s.Logging.Output)
			}
		}},

		// --- server ---
		{"SERVER_HOST", "127.0.0.9", func(t *testing.T, s Settings) {
			if s.Server.Host != "127.0.0.9" {
				t.Errorf("server.host = %q", s.Server.Host)
			}
		}},
		{"SERVER_PORT", "9090", func(t *testing.T, s Settings) {
			if s.Server.Port != 9090 {
				t.Errorf("server.port = %d", s.Server.Port)
			}
		}},
		{"SERVER_READ_TIMEOUT", "10s", func(t *testing.T, s Settings) {
			if time.Duration(s.Server.ReadTimeout) != 10*time.Second {
				t.Errorf("server.read_timeout = %v", time.Duration(s.Server.ReadTimeout))
			}
		}},
		{"SERVER_WRITE_TIMEOUT", "20s", func(t *testing.T, s Settings) {
			if time.Duration(s.Server.WriteTimeout) != 20*time.Second {
				t.Errorf("server.write_timeout = %v", time.Duration(s.Server.WriteTimeout))
			}
		}},

		// --- database ---
		{"DB_HOST", "db.example", func(t *testing.T, s Settings) {
			if s.Database.Host != "db.example" {
				t.Errorf("database.host = %q", s.Database.Host)
			}
		}},
		{"DB_PORT", "5433", func(t *testing.T, s Settings) {
			if s.Database.Port != 5433 {
				t.Errorf("database.port = %d", s.Database.Port)
			}
		}},
		{"DB_USER", "u", func(t *testing.T, s Settings) {
			if s.Database.User != "u" {
				t.Errorf("database.user = %q", s.Database.User)
			}
		}},
		{"DB_PASSWORD", "p", func(t *testing.T, s Settings) {
			if s.Database.Password != "p" {
				t.Errorf("database.password = %q", s.Database.Password)
			}
		}},
		{"DB_NAME", "n", func(t *testing.T, s Settings) {
			if s.Database.Name != "n" {
				t.Errorf("database.name = %q", s.Database.Name)
			}
		}},
		{"DB_SSL_MODE", "disable", func(t *testing.T, s Settings) {
			if s.Database.SSLMode != "disable" {
				t.Errorf("database.ssl_mode = %q", s.Database.SSLMode)
			}
		}},
		{"DB_MAX_CONNS", "10", func(t *testing.T, s Settings) {
			if s.Database.MaxConns != 10 {
				t.Errorf("database.max_conns = %d", s.Database.MaxConns)
			}
		}},
		{"DB_MAX_IDLE_CONNS", "2", func(t *testing.T, s Settings) {
			if s.Database.MaxIdleConns != 2 {
				t.Errorf("database.max_idle_conns = %d", s.Database.MaxIdleConns)
			}
		}},

		// --- storage ---
		{"STORAGE_ENDPOINT", "s3.example:9000", func(t *testing.T, s Settings) {
			if s.Storage.Endpoint != "s3.example:9000" {
				t.Errorf("storage.endpoint = %q", s.Storage.Endpoint)
			}
		}},
		{"STORAGE_ACCESS_KEY", "key", func(t *testing.T, s Settings) {
			if s.Storage.AccessKey != "key" {
				t.Errorf("storage.access_key = %q", s.Storage.AccessKey)
			}
		}},
		{"STORAGE_SECRET_KEY", "secret", func(t *testing.T, s Settings) {
			if s.Storage.SecretKey != "secret" {
				t.Errorf("storage.secret_key = %q", s.Storage.SecretKey)
			}
		}},
		{"STORAGE_BUCKET", "b", func(t *testing.T, s Settings) {
			if s.Storage.Bucket != "b" {
				t.Errorf("storage.bucket = %q", s.Storage.Bucket)
			}
		}},
		{"STORAGE_REGION", "eu", func(t *testing.T, s Settings) {
			if s.Storage.Region != "eu" {
				t.Errorf("storage.region = %q", s.Storage.Region)
			}
		}},
		{"STORAGE_USE_SSL", "false", func(t *testing.T, s Settings) {
			if s.Storage.UseSSL {
				t.Error("storage.use_ssl did not take the env value")
			}
		}},

		// --- nvidia ---
		{"NVIDIA_API_KEY", "key", func(t *testing.T, s Settings) {
			if s.NVIDIA.APIKey != "key" {
				t.Errorf("nvidia.api_key = %q", s.NVIDIA.APIKey)
			}
		}},
		{"NVIDIA_BASE_URL", "https://n.example", func(t *testing.T, s Settings) {
			if s.NVIDIA.BaseURL != "https://n.example" {
				t.Errorf("nvidia.base_url = %q", s.NVIDIA.BaseURL)
			}
		}},
		{"NVIDIA_TIMEOUT", "60s", func(t *testing.T, s Settings) {
			if time.Duration(s.NVIDIA.Timeout) != time.Minute {
				t.Errorf("nvidia.timeout = %v", time.Duration(s.NVIDIA.Timeout))
			}
		}},
		{"NVIDIA_MAX_RETRIES", "5", func(t *testing.T, s Settings) {
			if s.NVIDIA.MaxRetries != 5 {
				t.Errorf("nvidia.max_retries = %d", s.NVIDIA.MaxRetries)
			}
		}},

		// --- mcp ---
		{"MCP_SERVER_NAME", "n", func(t *testing.T, s Settings) {
			if s.MCP.Name != "n" {
				t.Errorf("mcp.name = %q", s.MCP.Name)
			}
		}},
		{"MCP_SERVER_VERSION", "v", func(t *testing.T, s Settings) {
			if s.MCP.Version != "v" {
				t.Errorf("mcp.version = %q", s.MCP.Version)
			}
		}},
		{"MCP_TRANSPORT", "http", func(t *testing.T, s Settings) {
			if s.MCP.Transport != "http" {
				t.Errorf("mcp.transport = %q", s.MCP.Transport)
			}
		}},

		// --- job ---
		{"JOB_WORKER_COUNT", "7", func(t *testing.T, s Settings) {
			if s.Job.WorkerCount != 7 {
				t.Errorf("job.worker_count = %d", s.Job.WorkerCount)
			}
		}},
		{"JOB_QUEUE_SIZE", "50", func(t *testing.T, s Settings) {
			if s.Job.QueueSize != 50 {
				t.Errorf("job.queue_size = %d", s.Job.QueueSize)
			}
		}},
		{"JOB_MAX_RETRIES", "7", func(t *testing.T, s Settings) {
			if s.Job.MaxRetries != 7 {
				t.Errorf("job.max_retries = %d", s.Job.MaxRetries)
			}
		}},
		{"JOB_RETRY_DELAY", "10s", func(t *testing.T, s Settings) {
			if time.Duration(s.Job.RetryDelay) != 10*time.Second {
				t.Errorf("job.retry_delay = %v", time.Duration(s.Job.RetryDelay))
			}
		}},
		{"JOB_TIMEOUT", "2h", func(t *testing.T, s Settings) {
			if time.Duration(s.Job.Timeout) != 2*time.Hour {
				t.Errorf("job.timeout = %v", time.Duration(s.Job.Timeout))
			}
		}},
		{"JOB_CONCURRENCY_LIMIT", "7", func(t *testing.T, s Settings) {
			if s.Job.ConcurrencyLimit != 7 {
				t.Errorf("job.concurrency_limit = %d", s.Job.ConcurrencyLimit)
			}
		}},

		// --- self update ---
		{"OMEGA_UPDATE_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.Update.Enabled {
				t.Error("update.enabled did not take the env value")
			}
		}},
		{"OMEGA_UPDATE_MANIFEST_URL", "https://m.example/latest.json", func(t *testing.T, s Settings) {
			if s.Update.ManifestURL != "https://m.example/latest.json" {
				t.Errorf("update.manifest_url = %q", s.Update.ManifestURL)
			}
		}},
		{"OMEGA_UPDATE_CHECK_INTERVAL_SECONDS", "120", func(t *testing.T, s Settings) {
			if time.Duration(s.Update.CheckInterval) != 2*time.Minute {
				t.Errorf("update.check_interval = %v", time.Duration(s.Update.CheckInterval))
			}
		}},
		{"OMEGA_UPDATE_AUTO_APPLY", "false", func(t *testing.T, s Settings) {
			if s.Update.AutoApply {
				t.Error("update.auto_apply did not take the env value")
			}
		}},
		{"OMEGA_UPDATE_ALLOW_PRERELEASE", "true", func(t *testing.T, s Settings) {
			if !s.Update.AllowPrerelease {
				t.Error("update.allow_prerelease did not take the env value")
			}
		}},
		{"OMEGA_UPDATE_REQUIRE_CHECKSUM", "false", func(t *testing.T, s Settings) {
			if s.Update.RequireChecksum {
				t.Error("update.require_checksum did not take the env value")
			}
		}},

		// --- clients ---
		{"OMEGA_CRUSH_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.Clients.Crush.Enabled {
				t.Error("clients.crush.enabled did not take the env value")
			}
		}},
		{"OMEGA_CRUSH_PATH", "/crush", func(t *testing.T, s Settings) {
			if s.Clients.Crush.Path != "/crush" {
				t.Errorf("clients.crush.path = %q", s.Clients.Crush.Path)
			}
		}},
		{"OMEGA_CRUSH_REQUEST_TIMEOUT", "25m", func(t *testing.T, s Settings) {
			if time.Duration(s.Clients.Crush.RequestTimeout) != 25*time.Minute {
				t.Errorf("clients.crush.request_timeout = %v", time.Duration(s.Clients.Crush.RequestTimeout))
			}
		}},
		{"OMEGA_CODEX_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.Clients.Codex.Enabled {
				t.Error("clients.codex.enabled did not take the env value")
			}
		}},
		{"OMEGA_CODEX_PATH", "/codex", func(t *testing.T, s Settings) {
			if s.Clients.Codex.Path != "/codex" {
				t.Errorf("clients.codex.path = %q", s.Clients.Codex.Path)
			}
		}},
		{"OMEGA_CODEX_CHATGPT_ACCOUNTS", "work,home", func(t *testing.T, s Settings) {
			if want := []string{"work", "home"}; !reflect.DeepEqual(s.Clients.Codex.ChatGPTAccounts, want) {
				t.Errorf("clients.codex.chatgpt_accounts = %v", s.Clients.Codex.ChatGPTAccounts)
			}
		}},
		{"OMEGA_HERMES_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.Clients.Hermes.Enabled {
				t.Error("clients.hermes.enabled did not take the env value")
			}
		}},
		{"OMEGA_HERMES_PATH", "/hermes", func(t *testing.T, s Settings) {
			if s.Clients.Hermes.Path != "/hermes" {
				t.Errorf("clients.hermes.path = %q", s.Clients.Hermes.Path)
			}
		}},
		{"OMEGA_HERMES_ENV_PATH", "/hermes.env", func(t *testing.T, s Settings) {
			if s.Clients.Hermes.EnvPath != "/hermes.env" {
				t.Errorf("clients.hermes.env_path = %q", s.Clients.Hermes.EnvPath)
			}
		}},
		{"OMEGA_ANTIGRAVITY_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.Clients.Antigravity.Enabled {
				t.Error("clients.antigravity.enabled did not take the env value")
			}
		}},
		{"OMEGA_ANTIGRAVITY_PATH", "/anti", func(t *testing.T, s Settings) {
			if s.Clients.Antigravity.Path != "/anti" {
				t.Errorf("clients.antigravity.path = %q", s.Clients.Antigravity.Path)
			}
		}},
		{"OMEGA_ANTIGRAVITY_SETTINGS_PATH", "/anti/settings", func(t *testing.T, s Settings) {
			if s.Clients.Antigravity.SettingsPath != "/anti/settings" {
				t.Errorf("clients.antigravity.settings_path = %q", s.Clients.Antigravity.SettingsPath)
			}
		}},
		{"OMEGA_ANTIGRAVITY_GEMINI_BASE_URL", "https://gemini.example", func(t *testing.T, s Settings) {
			if s.Clients.Antigravity.GeminiBaseURL != "https://gemini.example" {
				t.Errorf("clients.antigravity.gemini_base_url = %q", s.Clients.Antigravity.GeminiBaseURL)
			}
		}},
		{"OMEGA_GOOSE_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.Clients.Goose.Enabled {
				t.Error("clients.goose.enabled did not take the env value")
			}
		}},
		{"OMEGA_AGENTS_DEFAULT_ACCOUNT", "acct1", func(t *testing.T, s Settings) {
			if s.Agents.DefaultAccount != "acct1" {
				t.Errorf("agents.default_account = %q", s.Agents.DefaultAccount)
			}
		}},
		{"OMEGA_AGENTS_DEFAULT_MODEL", "model1", func(t *testing.T, s Settings) {
			if s.Agents.DefaultModel != "model1" {
				t.Errorf("agents.default_model = %q", s.Agents.DefaultModel)
			}
		}},
		{"OMEGA_GOOSE_DIR", "/goose/dir", func(t *testing.T, s Settings) {
			if s.Clients.Goose.Dir != "/goose/dir" {
				t.Errorf("clients.goose.dir = %q", s.Clients.Goose.Dir)
			}
		}},
		{"OMEGA_CLAUDE_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.Clients.Claude.Enabled {
				t.Error("clients.claude.enabled did not take the env value")
			}
		}},
		{"OMEGA_CLAUDE_PATH", "/claude", func(t *testing.T, s Settings) {
			if s.Clients.Claude.Path != "/claude" {
				t.Errorf("clients.claude.path = %q", s.Clients.Claude.Path)
			}
		}},
		{"OMEGA_CLAUDE_BASE_URL", "https://claude.example", func(t *testing.T, s Settings) {
			if s.Clients.Claude.BaseURL != "https://claude.example" {
				t.Errorf("clients.claude.base_url = %q", s.Clients.Claude.BaseURL)
			}
		}},
		{"OMEGA_CLAUDE_MCP", "true", func(t *testing.T, s Settings) {
			if !s.Clients.Claude.MCP {
				t.Error("clients.claude.mcp did not take the env value")
			}
		}},
		{"OMEGA_DEEPAI_CODE_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.Clients.DeepAICode.Enabled {
				t.Error("clients.deepai_code.enabled did not take the env value")
			}
		}},
		{"OMEGA_DEEPAI_CODE_AGENT_DIR", "/pi/agent", func(t *testing.T, s Settings) {
			if s.Clients.DeepAICode.Path != "/pi/agent" {
				t.Errorf("clients.deepai_code.path = %q", s.Clients.DeepAICode.Path)
			}
		}},

		// --- memory ---
		{"OMEGA_MEMORY_ENABLED", "false", func(t *testing.T, s Settings) {
			if s.Memory.Enabled {
				t.Error("memory.enabled did not take the env value")
			}
		}},
		{"OMEGA_MEMORY_DIR", "/mem", func(t *testing.T, s Settings) {
			if s.Memory.Dir != "/mem" {
				t.Errorf("memory.dir = %q", s.Memory.Dir)
			}
		}},
		{"OMEGA_MEMORY_REDACT", "false", func(t *testing.T, s Settings) {
			if s.Memory.Redact {
				t.Error("memory.redact did not take the env value")
			}
		}},
		{"OMEGA_MEMORY_COMPACT_AFTER_TURNS", "5", func(t *testing.T, s Settings) {
			if s.Memory.Compaction.AfterTurns != 5 {
				t.Errorf("memory.compaction.after_turns = %d", s.Memory.Compaction.AfterTurns)
			}
		}},
		{"OMEGA_MEMORY_COMPACT_PCT", "50", func(t *testing.T, s Settings) {
			if s.Memory.Compaction.TokenBudgetPct != 50 {
				t.Errorf("memory.compaction.token_budget_pct = %d", s.Memory.Compaction.TokenBudgetPct)
			}
		}},
		{"OMEGA_MEMORY_COMPACT_TOKENS", "4096", func(t *testing.T, s Settings) {
			if s.Memory.Compaction.TokenBudget != 4096 {
				t.Errorf("memory.compaction.token_budget = %d", s.Memory.Compaction.TokenBudget)
			}
		}},
		{"OMEGA_MEMORY_KEEP_TURNS", "2", func(t *testing.T, s Settings) {
			if s.Memory.Compaction.KeepTurns != 2 {
				t.Errorf("memory.compaction.keep_turns = %d", s.Memory.Compaction.KeepTurns)
			}
		}},
		{"OMEGA_MEMORY_TOOL_CAP", "8192", func(t *testing.T, s Settings) {
			if s.Memory.Compaction.ToolOutputCap != 8192 {
				t.Errorf("memory.compaction.tool_output_cap = %d", s.Memory.Compaction.ToolOutputCap)
			}
		}},
		{"OMEGA_MEMORY_STRATEGY", "summarize", func(t *testing.T, s Settings) {
			if s.Memory.Compaction.Strategy != "summarize" {
				t.Errorf("memory.compaction.strategy = %q", s.Memory.Compaction.Strategy)
			}
		}},
		{"OMEGA_MEMORY_MODEL", "m1", func(t *testing.T, s Settings) {
			if s.Memory.Compaction.Model != "m1" {
				t.Errorf("memory.compaction.model = %q", s.Memory.Compaction.Model)
			}
		}},

		// --- bridge ---
		{"OMEGA_BRIDGE_ENABLED", "true", func(t *testing.T, s Settings) {
			if !s.Bridge.Enabled {
				t.Error("bridge.enabled did not take the env value")
			}
		}},
		{"OMEGA_BRIDGE_BIND", "0.0.0.0", func(t *testing.T, s Settings) {
			if s.Bridge.Bind != "0.0.0.0" {
				t.Errorf("bridge.bind = %q", s.Bridge.Bind)
			}
		}},
		{"OMEGA_BRIDGE_PORT", "18080", func(t *testing.T, s Settings) {
			if s.Bridge.Port != 18080 {
				t.Errorf("bridge.port = %d", s.Bridge.Port)
			}
		}},
		{"OMEGA_BRIDGE_AUTH_TOKEN", "tok", func(t *testing.T, s Settings) {
			if s.Bridge.AuthToken != "tok" {
				t.Errorf("bridge.auth_token = %q", s.Bridge.AuthToken)
			}
		}},
		{"OMEGA_BRIDGE_ALLOW_ANONYMOUS", "true", func(t *testing.T, s Settings) {
			if !s.Bridge.AllowAnonymous {
				t.Error("bridge.allow_anonymous did not take the env value")
			}
		}},
		{"OMEGA_BRIDGE_ROTATION", "sticky", func(t *testing.T, s Settings) {
			if s.Bridge.Rotation != "sticky" {
				t.Errorf("bridge.rotation = %q", s.Bridge.Rotation)
			}
		}},
		{"OMEGA_BRIDGE_MODELS", "all", func(t *testing.T, s Settings) {
			if s.Bridge.Models != "all" {
				t.Errorf("bridge.models = %q", s.Bridge.Models)
			}
		}},
		{"OMEGA_BRIDGE_COOLDOWN_SECONDS", "45", func(t *testing.T, s Settings) {
			if time.Duration(s.Bridge.Cooldown) != 45*time.Second {
				t.Errorf("bridge.cooldown = %v", time.Duration(s.Bridge.Cooldown))
			}
		}},
		{"OMEGA_BRIDGE_MCP_ENABLED", "true", func(t *testing.T, s Settings) {
			if !s.Bridge.MCP.Enabled {
				t.Error("bridge.mcp.enabled did not take the env value")
			}
		}},
		{"OMEGA_BRIDGE_MCP_TRANSPORT", "http", func(t *testing.T, s Settings) {
			if s.Bridge.MCP.Transport != "http" {
				t.Errorf("bridge.mcp.transport = %q", s.Bridge.MCP.Transport)
			}
		}},

		// --- limits ---
		{"OMEGA_LIMITS_ENABLED", "true", func(t *testing.T, s Settings) {
			if !s.Limits.Enabled {
				t.Error("limits.enabled did not take the env value")
			}
		}},
		{"OMEGA_LIMITS_MONITOR_SECONDS", "45", func(t *testing.T, s Settings) {
			if time.Duration(s.Limits.MonitorInterval) != 45*time.Second {
				t.Errorf("limits.monitor_interval = %v", time.Duration(s.Limits.MonitorInterval))
			}
		}},
		{"OMEGA_LIMITS_MODEL_COOLDOWN_SECONDS", "20", func(t *testing.T, s Settings) {
			if time.Duration(s.Limits.ModelCooldown) != 20*time.Second {
				t.Errorf("limits.model_cooldown = %v", time.Duration(s.Limits.ModelCooldown))
			}
		}},
		{"OMEGA_LIMITS_ACCOUNT_COOLDOWN_SECONDS", "30", func(t *testing.T, s Settings) {
			if time.Duration(s.Limits.AccountCooldown) != 30*time.Second {
				t.Errorf("limits.account_cooldown = %v", time.Duration(s.Limits.AccountCooldown))
			}
		}},
		{"OMEGA_LIMITS_HONOR_RETRY_AFTER", "true", func(t *testing.T, s Settings) {
			if !s.Limits.HonorRetryAfter {
				t.Error("limits.honor_retry_after did not take the env value")
			}
		}},
		{"OMEGA_LIMITS_DROP_LIMITED_MODELS", "true", func(t *testing.T, s Settings) {
			if !s.Limits.DropLimitedModels {
				t.Error("limits.drop_limited_models did not take the env value")
			}
		}},

		// --- provider tiering ---
		{"OMEGA_PROVIDERS_MODELS", "all", func(t *testing.T, s Settings) {
			if s.Providers.Models != "all" {
				t.Errorf("providers.models = %q", s.Providers.Models)
			}
		}},
		{"OMEGA_TIER_RECHECK_SECONDS", "900", func(t *testing.T, s Settings) {
			if time.Duration(s.Providers.TierRecheckInterval) != 15*time.Minute {
				t.Errorf("providers.tier_recheck_interval = %v", time.Duration(s.Providers.TierRecheckInterval))
			}
		}},
	}

	for _, tc := range cases {
		t.Run(tc.env, func(t *testing.T) {
			s := Defaults(t.TempDir())
			if err := applyEnv(&s, func(key string) string {
				if key == tc.env {
					return tc.value
				}
				return ""
			}); err != nil {
				t.Fatalf("applyEnv(%s=%q): %v", tc.env, tc.value, err)
			}
			tc.check(t, s)
		})
	}
}
