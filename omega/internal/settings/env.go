package settings

import (
	"fmt"
	"strconv"
	"strings"
	"time"
)

// applyEnv overlays environment variables on the loaded settings. The daemon
// historically configured itself from OMEGA_* variables, so every existing
// variable keeps its exact name and semantics; the API/worker variables
// (SERVER_*, DB_*, ...) are honoured the same way. Environment always wins over
// the file so a one-off override never requires editing config.
func applyEnv(s *Settings, lookup func(string) string) error {
	var err error
	setStr := func(dst *string, env string) {
		if value := strings.TrimSpace(lookup(env)); value != "" {
			*dst = value
		}
	}
	setSeconds := func(dst *Duration, env string, minimum time.Duration) error {
		raw := strings.TrimSpace(lookup(env))
		if raw == "" {
			return nil
		}
		seconds, convErr := strconv.Atoi(raw)
		if convErr != nil || seconds <= 0 {
			return fmt.Errorf("%s must be a positive integer, got %q", env, raw)
		}
		value := time.Duration(seconds) * time.Second
		if minimum > 0 && value < minimum {
			value = minimum
		}
		*dst = Duration(value)
		return nil
	}
	setInt := func(dst *int, env string, minimum int) error {
		raw := strings.TrimSpace(lookup(env))
		if raw == "" {
			return nil
		}
		value, convErr := strconv.Atoi(raw)
		if convErr != nil || value < minimum {
			return fmt.Errorf("%s must be an integer >= %d, got %q", env, minimum, raw)
		}
		*dst = value
		return nil
	}
	setBool := func(dst *bool, env string) error {
		raw := strings.TrimSpace(lookup(env))
		if raw == "" {
			return nil
		}
		value, convErr := strconv.ParseBool(raw)
		if convErr != nil {
			return fmt.Errorf("%s must be true or false, got %q", env, raw)
		}
		*dst = value
		return nil
	}
	// setCSV replaces a list from a comma-separated variable; an empty value
	// (or one holding only separators) means "no entries".
	setCSV := func(dst *[]string, env string) {
		raw := strings.TrimSpace(lookup(env))
		if raw == "" {
			return
		}
		var values []string
		for _, part := range strings.Split(raw, ",") {
			if value := strings.TrimSpace(part); value != "" {
				values = append(values, value)
			}
		}
		*dst = values
	}

	// --- auto-services ---
	if err = setBool(&s.AutoServices.ProbingEnabled, "OMEGA_PROBING_ENABLED"); err != nil {
		return err
	}
	setStr(&s.AutoServices.BaseURL, "OMEGA_BASE_URL")
	if err = setSeconds(&s.AutoServices.Interval, "OMEGA_INTERVAL_SECONDS", 30*time.Second); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.ModelListRefreshInterval, "OMEGA_MODEL_LIST_REFRESH_SECONDS", 5*time.Second); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.ProbeTimeout, "OMEGA_PROBE_TIMEOUT_SECONDS", 30*time.Second); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.ProviderTimeout, "OMEGA_PROVIDER_TIMEOUT_SECONDS", 30*time.Second); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.FullRerunInterval, "OMEGA_FULL_RERUN_INTERVAL_SECONDS", time.Minute); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.ModelsTimeout, "OMEGA_MODELS_TIMEOUT_SECONDS", 5*time.Second); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.MediaProbeTimeout, "OMEGA_MEDIA_PROBE_TIMEOUT_SECONDS", 5*time.Minute); err != nil {
		return err
	}
	if err = setInt(&s.AutoServices.Concurrency, "OMEGA_CONCURRENCY", 1); err != nil {
		return err
	}
	if err = setInt(&s.AutoServices.MaxProbeConcurrency, "OMEGA_MAX_PROBE_CONCURRENCY", 0); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.HealthyRecheckInterval, "OMEGA_HEALTHY_RECHECK_SECONDS", time.Minute); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.MediaRecheckInterval, "OMEGA_MEDIA_RECHECK_SECONDS", time.Minute); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.OverloadCooldown, "OMEGA_OVERLOAD_COOLDOWN_SECONDS", 0); err != nil {
		return err
	}
	if err = setSeconds(&s.AutoServices.ReloadInterval, "OMEGA_SETTINGS_RELOAD_SECONDS", 0); err != nil {
		return err
	}
	setStr(&s.AutoServices.ConfigDir, "OMEGA_CONFIG_DIR")
	setStr(&s.AutoServices.StateDir, "OMEGA_STATE_DIR")
	setStr(&s.AutoServices.Goose.ConfigDir, "OMEGA_GOOSE_CONFIG_DIR")
	setStr(&s.AutoServices.Goose.ProviderName, "OMEGA_GOOSE_PROVIDER_NAME")
	if err = setBool(&s.AutoServices.Zed.Enabled, "OMEGA_ZED_ENABLED"); err != nil {
		return err
	}
	setStr(&s.AutoServices.Zed.Path, "OMEGA_ZED_SETTINGS_PATH")

	// --- media fix ---
	if err = setBool(&s.MediaFix.Enabled, "OMEGA_MEDIA_FIX_ENABLED"); err != nil {
		return err
	}
	if err = setInt(&s.MediaFix.Keep, "OMEGA_MEDIA_FIX_KEEP", 0); err != nil {
		return err
	}
	if err = setInt(&s.MediaFix.Threshold, "OMEGA_MEDIA_FIX_THRESHOLD", 1); err != nil {
		return err
	}
	if err = setInt(&s.MediaFix.MaxControlRowsPerSweep, "OMEGA_MEDIA_FIX_MAX_CONTROL_ROWS", 1); err != nil {
		return err
	}
	if err = setSeconds(&s.MediaFix.Interval, "OMEGA_MEDIA_FIX_INTERVAL", 10*time.Second); err != nil {
		return err
	}
	if raw := strings.TrimSpace(lookup("OMEGA_MEDIA_FIX_MAX_DB_BYTES")); raw != "" {
		size, convErr := strconv.ParseInt(raw, 10, 64)
		if convErr != nil || size < 0 {
			return fmt.Errorf("OMEGA_MEDIA_FIX_MAX_DB_BYTES must be a non-negative integer, got %q", raw)
		}
		s.MediaFix.MaxDBBytes = Size(size)
	}

	// --- providers ---
	setStr(&s.Providers.KeysFile, "OMEGA_KEYS_FILE")
	if err = setInt(&s.Providers.MaxAccounts, "OMEGA_MAX_ACCOUNTS", 1); err != nil {
		return err
	}
	for i := range s.Providers.Families {
		var enabled bool
		env := "OMEGA_" + s.Providers.Families[i].Prefix + "_ENABLED"
		target := &enabled
		*target = s.Providers.Families[i].Enabled
		if err = setBool(target, env); err != nil {
			return err
		}
		s.Providers.Families[i].Enabled = enabled
	}

	// --- feed ---
	if err = setBool(&s.Feed.Enabled, "OMEGA_MODEL_FEED_ENABLED"); err != nil {
		return err
	}
	if err = setInt(&s.Feed.Port, "OMEGA_MODEL_FEED_PORT", 1); err != nil {
		return err
	}
	setStr(&s.Feed.BaseURL, "OMEGA_MODEL_FEED_BASE_URL")
	setStr(&s.Feed.AuthToken, "OMEGA_MODEL_FEED_AUTH_TOKEN")
	if raw := strings.TrimSpace(lookup("OMEGA_MODEL_FEED_CORS_ORIGINS")); raw != "" {
		var origins []string
		for _, part := range strings.Split(raw, ",") {
			if origin := strings.TrimSpace(part); origin != "" {
				origins = append(origins, origin)
			}
		}
		s.Feed.CORSOrigins = origins
	}
	looseDuration(&s.Feed.ReadTimeout, lookup, "OMEGA_MODEL_FEED_READ_TIMEOUT")
	looseDuration(&s.Feed.WriteTimeout, lookup, "OMEGA_MODEL_FEED_WRITE_TIMEOUT")
	looseDuration(&s.Feed.KeyPool.Cooldown, lookup, "OMEGA_KEY_POOL_COOLDOWN")
	looseInt(&s.Feed.KeyPool.MaxFailures, lookup, "OMEGA_KEY_POOL_MAX_FAILURES")

	// --- logging ---
	setStr(&s.Logging.Level, "OMEGA_LOG_LEVEL")
	setStr(&s.Logging.Output, "OMEGA_LOG_OUTPUT")

	// --- server / database / storage / nvidia / mcp / job ---
	setStr(&s.Server.Host, "SERVER_HOST")
	looseInt(&s.Server.Port, lookup, "SERVER_PORT")
	looseDuration(&s.Server.ReadTimeout, lookup, "SERVER_READ_TIMEOUT")
	looseDuration(&s.Server.WriteTimeout, lookup, "SERVER_WRITE_TIMEOUT")

	setStr(&s.Database.Host, "DB_HOST")
	looseInt(&s.Database.Port, lookup, "DB_PORT")
	setStr(&s.Database.User, "DB_USER")
	setStr(&s.Database.Password, "DB_PASSWORD")
	setStr(&s.Database.Name, "DB_NAME")
	setStr(&s.Database.SSLMode, "DB_SSL_MODE")
	looseInt32(&s.Database.MaxConns, lookup, "DB_MAX_CONNS")
	looseInt32(&s.Database.MaxIdleConns, lookup, "DB_MAX_IDLE_CONNS")

	setStr(&s.Storage.Endpoint, "STORAGE_ENDPOINT")
	setStr(&s.Storage.AccessKey, "STORAGE_ACCESS_KEY")
	setStr(&s.Storage.SecretKey, "STORAGE_SECRET_KEY")
	setStr(&s.Storage.Bucket, "STORAGE_BUCKET")
	setStr(&s.Storage.Region, "STORAGE_REGION")
	looseBool(&s.Storage.UseSSL, lookup, "STORAGE_USE_SSL")

	setStr(&s.NVIDIA.APIKey, "NVIDIA_API_KEY")
	setStr(&s.NVIDIA.BaseURL, "NVIDIA_BASE_URL")
	looseDuration(&s.NVIDIA.Timeout, lookup, "NVIDIA_TIMEOUT")
	looseInt(&s.NVIDIA.MaxRetries, lookup, "NVIDIA_MAX_RETRIES")

	setStr(&s.MCP.Name, "MCP_SERVER_NAME")
	setStr(&s.MCP.Version, "MCP_SERVER_VERSION")
	setStr(&s.MCP.Transport, "MCP_TRANSPORT")

	looseInt(&s.Job.WorkerCount, lookup, "JOB_WORKER_COUNT")
	looseInt(&s.Job.QueueSize, lookup, "JOB_QUEUE_SIZE")
	looseInt(&s.Job.MaxRetries, lookup, "JOB_MAX_RETRIES")
	looseDuration(&s.Job.RetryDelay, lookup, "JOB_RETRY_DELAY")
	looseDuration(&s.Job.Timeout, lookup, "JOB_TIMEOUT")
	looseInt(&s.Job.ConcurrencyLimit, lookup, "JOB_CONCURRENCY_LIMIT")

	// --- self update ---
	if err = setBool(&s.Update.Enabled, "OMEGA_UPDATE_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Update.ManifestURL, "OMEGA_UPDATE_MANIFEST_URL")
	if err = setSeconds(&s.Update.CheckInterval, "OMEGA_UPDATE_CHECK_INTERVAL_SECONDS", 60*time.Second); err != nil {
		return err
	}
	if err = setBool(&s.Update.AutoApply, "OMEGA_UPDATE_AUTO_APPLY"); err != nil {
		return err
	}
	if err = setBool(&s.Update.AllowPrerelease, "OMEGA_UPDATE_ALLOW_PRERELEASE"); err != nil {
		return err
	}
	if err = setBool(&s.Update.RequireChecksum, "OMEGA_UPDATE_REQUIRE_CHECKSUM"); err != nil {
		return err
	}

	// --- clients ---
	if err = setBool(&s.Clients.Crush.Enabled, "OMEGA_CRUSH_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Clients.Crush.Path, "OMEGA_CRUSH_PATH")
	looseDuration(&s.Clients.Crush.RequestTimeout, lookup, "OMEGA_CRUSH_REQUEST_TIMEOUT")
	if err = setBool(&s.Clients.Codex.Enabled, "OMEGA_CODEX_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Clients.Codex.Path, "OMEGA_CODEX_PATH")
	setCSV(&s.Clients.Codex.ChatGPTAccounts, "OMEGA_CODEX_CHATGPT_ACCOUNTS")
	if err = setBool(&s.Clients.Hermes.Enabled, "OMEGA_HERMES_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Clients.Hermes.Path, "OMEGA_HERMES_PATH")
	setStr(&s.Clients.Hermes.EnvPath, "OMEGA_HERMES_ENV_PATH")
	if err = setBool(&s.Clients.Antigravity.Enabled, "OMEGA_ANTIGRAVITY_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Clients.Antigravity.Path, "OMEGA_ANTIGRAVITY_PATH")
	setStr(&s.Clients.Antigravity.SettingsPath, "OMEGA_ANTIGRAVITY_SETTINGS_PATH")
	setStr(&s.Clients.Antigravity.GeminiBaseURL, "OMEGA_ANTIGRAVITY_GEMINI_BASE_URL")
	if err = setBool(&s.Clients.Goose.Enabled, "OMEGA_GOOSE_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Agents.DefaultAccount, "OMEGA_AGENTS_DEFAULT_ACCOUNT")
	setStr(&s.Agents.DefaultModel, "OMEGA_AGENTS_DEFAULT_MODEL")
	setStr(&s.Clients.Goose.Dir, "OMEGA_GOOSE_DIR")
	if err = setBool(&s.Clients.Claude.Enabled, "OMEGA_CLAUDE_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Clients.Claude.Path, "OMEGA_CLAUDE_PATH")
	setStr(&s.Clients.Claude.BaseURL, "OMEGA_CLAUDE_BASE_URL")
	if err = setBool(&s.Clients.Claude.MCP, "OMEGA_CLAUDE_MCP"); err != nil {
		return err
	}
	if err = setBool(&s.Clients.DeepAICode.Enabled, "OMEGA_DEEPAI_CODE_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Clients.DeepAICode.Path, "OMEGA_DEEPAI_CODE_AGENT_DIR")

	// --- memory ---
	if err = setBool(&s.Memory.Enabled, "OMEGA_MEMORY_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Memory.Dir, "OMEGA_MEMORY_DIR")
	if err = setBool(&s.Memory.Redact, "OMEGA_MEMORY_REDACT"); err != nil {
		return err
	}
	if err = setInt(&s.Memory.Compaction.AfterTurns, "OMEGA_MEMORY_COMPACT_AFTER_TURNS", 1); err != nil {
		return err
	}
	if err = setInt(&s.Memory.Compaction.TokenBudgetPct, "OMEGA_MEMORY_COMPACT_PCT", 1); err != nil {
		return err
	}
	if err = setInt(&s.Memory.Compaction.TokenBudget, "OMEGA_MEMORY_COMPACT_TOKENS", 1); err != nil {
		return err
	}
	if err = setInt(&s.Memory.Compaction.KeepTurns, "OMEGA_MEMORY_KEEP_TURNS", 1); err != nil {
		return err
	}
	if raw := strings.TrimSpace(lookup("OMEGA_MEMORY_TOOL_CAP")); raw != "" {
		value, convErr := strconv.ParseInt(raw, 10, 64)
		if convErr != nil || value < 1 {
			return fmt.Errorf("OMEGA_MEMORY_TOOL_CAP must be a positive integer, got %q", raw)
		}
		s.Memory.Compaction.ToolOutputCap = value
	}
	setStr(&s.Memory.Compaction.Strategy, "OMEGA_MEMORY_STRATEGY")
	setStr(&s.Memory.Compaction.Model, "OMEGA_MEMORY_MODEL")

	// --- bridge ---
	if err = setBool(&s.Bridge.Enabled, "OMEGA_BRIDGE_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Bridge.Bind, "OMEGA_BRIDGE_BIND")
	if err = setInt(&s.Bridge.Port, "OMEGA_BRIDGE_PORT", 1); err != nil {
		return err
	}
	setStr(&s.Bridge.AuthToken, "OMEGA_BRIDGE_AUTH_TOKEN")
	if err = setBool(&s.Bridge.AllowAnonymous, "OMEGA_BRIDGE_ALLOW_ANONYMOUS"); err != nil {
		return err
	}
	setStr(&s.Bridge.Rotation, "OMEGA_BRIDGE_ROTATION")
	setStr(&s.Bridge.Models, "OMEGA_BRIDGE_MODELS")
	if err = setSeconds(&s.Bridge.Cooldown, "OMEGA_BRIDGE_COOLDOWN_SECONDS", 0); err != nil {
		return err
	}
	if err = setBool(&s.Bridge.MCP.Enabled, "OMEGA_BRIDGE_MCP_ENABLED"); err != nil {
		return err
	}
	setStr(&s.Bridge.MCP.Transport, "OMEGA_BRIDGE_MCP_TRANSPORT")

	// --- limits ---
	if err = setBool(&s.Limits.Enabled, "OMEGA_LIMITS_ENABLED"); err != nil {
		return err
	}
	if err = setSeconds(&s.Limits.MonitorInterval, "OMEGA_LIMITS_MONITOR_SECONDS", 30*time.Second); err != nil {
		return err
	}
	if err = setSeconds(&s.Limits.ModelCooldown, "OMEGA_LIMITS_MODEL_COOLDOWN_SECONDS", time.Second); err != nil {
		return err
	}
	if err = setSeconds(&s.Limits.AccountCooldown, "OMEGA_LIMITS_ACCOUNT_COOLDOWN_SECONDS", time.Second); err != nil {
		return err
	}
	if err = setBool(&s.Limits.HonorRetryAfter, "OMEGA_LIMITS_HONOR_RETRY_AFTER"); err != nil {
		return err
	}
	if err = setBool(&s.Limits.DropLimitedModels, "OMEGA_LIMITS_DROP_LIMITED_MODELS"); err != nil {
		return err
	}

	// --- provider tiering ---
	setStr(&s.Providers.Models, "OMEGA_PROVIDERS_MODELS")
	if err = setSeconds(&s.Providers.TierRecheckInterval, "OMEGA_TIER_RECHECK_SECONDS", time.Minute); err != nil {
		return err
	}

	return nil
}

// The loose helpers mirror internal/config's historic behaviour: a value that
// cannot be parsed is ignored and the file/default value is kept.
func looseInt(dst *int, lookup func(string) string, env string) {
	if raw := strings.TrimSpace(lookup(env)); raw != "" {
		if value, err := strconv.Atoi(raw); err == nil {
			*dst = value
		}
	}
}

func looseInt32(dst *int32, lookup func(string) string, env string) {
	if raw := strings.TrimSpace(lookup(env)); raw != "" {
		if value, err := strconv.Atoi(raw); err == nil {
			*dst = int32(value)
		}
	}
}

func looseBool(dst *bool, lookup func(string) string, env string) {
	if raw := strings.TrimSpace(lookup(env)); raw != "" {
		if value, err := strconv.ParseBool(raw); err == nil {
			*dst = value
		}
	}
}

func looseDuration(dst *Duration, lookup func(string) string, env string) {
	if raw := strings.TrimSpace(lookup(env)); raw != "" {
		if value, err := time.ParseDuration(raw); err == nil {
			*dst = Duration(value)
		} else if seconds, convErr := strconv.Atoi(raw); convErr == nil {
			*dst = Duration(time.Duration(seconds) * time.Second)
		}
	}
}
