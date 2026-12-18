//! Environment overrides on top of the loaded settings.
//!
//! Ported from `omega/internal/settings/env.go` (`applyEnv` and the four
//! `loose*` helpers).
//!
//! The daemon historically configured itself from `OMEGA_*` variables, so
//! every existing variable keeps its exact name and semantics; the
//! API/worker variables (`SERVER_*`, `DB_*`, ...) are honoured the same way.
//! Environment always wins over the file so a one-off override never
//! requires editing the config.
//!
//! Two families of setter exist, and the difference is deliberate: the
//! strict setters reject an unparseable value with an error, while the
//! `loose` helpers ignore it and keep the file/default value, which mirrors
//! the historic behaviour of `internal/config`.

use crate::duration::{Duration, parse_go_duration};
use crate::settings::Settings;

/// Applies the environment overlay to `settings`. An unparseable strict
/// variable is an error, exactly like the Go `applyEnv`.
///
/// Ported from `omega/internal/settings/env.go` (`applyEnv`).
pub fn apply_env(settings: &mut Settings, lookup: &dyn Fn(&str) -> String) -> Result<(), String> {
    set_bool(
        &mut settings.auto_services.probing_enabled,
        lookup,
        "OMEGA_PROBING_ENABLED",
    )?;
    set_str(
        &mut settings.auto_services.base_url,
        lookup,
        "OMEGA_BASE_URL",
    );
    set_seconds(
        &mut settings.auto_services.interval,
        lookup,
        "OMEGA_INTERVAL_SECONDS",
        30 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.auto_services.model_list_refresh_interval,
        lookup,
        "OMEGA_MODEL_LIST_REFRESH_SECONDS",
        5 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.auto_services.probe_timeout,
        lookup,
        "OMEGA_PROBE_TIMEOUT_SECONDS",
        30 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.auto_services.provider_timeout,
        lookup,
        "OMEGA_PROVIDER_TIMEOUT_SECONDS",
        30 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.auto_services.full_rerun_interval,
        lookup,
        "OMEGA_FULL_RERUN_INTERVAL_SECONDS",
        60 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.auto_services.models_timeout,
        lookup,
        "OMEGA_MODELS_TIMEOUT_SECONDS",
        5 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.auto_services.media_probe_timeout,
        lookup,
        "OMEGA_MEDIA_PROBE_TIMEOUT_SECONDS",
        5 * 60 * 1_000_000_000,
    )?;
    set_int(
        &mut settings.auto_services.concurrency,
        lookup,
        "OMEGA_CONCURRENCY",
        1,
    )?;
    set_int(
        &mut settings.auto_services.max_probe_concurrency,
        lookup,
        "OMEGA_MAX_PROBE_CONCURRENCY",
        0,
    )?;
    set_seconds(
        &mut settings.auto_services.healthy_recheck_interval,
        lookup,
        "OMEGA_HEALTHY_RECHECK_SECONDS",
        60 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.auto_services.media_recheck_interval,
        lookup,
        "OMEGA_MEDIA_RECHECK_SECONDS",
        60 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.auto_services.overload_cooldown,
        lookup,
        "OMEGA_OVERLOAD_COOLDOWN_SECONDS",
        0,
    )?;
    set_seconds(
        &mut settings.auto_services.reload_interval,
        lookup,
        "OMEGA_SETTINGS_RELOAD_SECONDS",
        0,
    )?;
    set_str(
        &mut settings.auto_services.config_dir,
        lookup,
        "OMEGA_CONFIG_DIR",
    );
    set_str(
        &mut settings.auto_services.state_dir,
        lookup,
        "OMEGA_STATE_DIR",
    );
    set_str(
        &mut settings.auto_services.goose.config_dir,
        lookup,
        "OMEGA_GOOSE_CONFIG_DIR",
    );
    set_str(
        &mut settings.auto_services.goose.provider_name,
        lookup,
        "OMEGA_GOOSE_PROVIDER_NAME",
    );
    set_bool(
        &mut settings.auto_services.zed.enabled,
        lookup,
        "OMEGA_ZED_ENABLED",
    )?;
    set_str(
        &mut settings.auto_services.zed.path,
        lookup,
        "OMEGA_ZED_SETTINGS_PATH",
    );

    // --- media fix ---
    set_bool(
        &mut settings.media_fix.enabled,
        lookup,
        "OMEGA_MEDIA_FIX_ENABLED",
    )?;
    set_int(
        &mut settings.media_fix.keep,
        lookup,
        "OMEGA_MEDIA_FIX_KEEP",
        0,
    )?;
    set_int(
        &mut settings.media_fix.threshold,
        lookup,
        "OMEGA_MEDIA_FIX_THRESHOLD",
        1,
    )?;
    set_int(
        &mut settings.media_fix.max_control_rows_per_sweep,
        lookup,
        "OMEGA_MEDIA_FIX_MAX_CONTROL_ROWS",
        1,
    )?;
    set_seconds(
        &mut settings.media_fix.interval,
        lookup,
        "OMEGA_MEDIA_FIX_INTERVAL",
        10 * 1_000_000_000,
    )?;
    if let Some(raw) = raw_value(lookup, "OMEGA_MEDIA_FIX_MAX_DB_BYTES") {
        match raw.parse::<i64>() {
            Ok(size) if size >= 0 => settings.media_fix.max_db_bytes = crate::duration::Size(size),
            _ => {
                return Err(format!(
                    "OMEGA_MEDIA_FIX_MAX_DB_BYTES must be a non-negative integer, got {:?}",
                    raw
                ));
            }
        }
    }

    // --- providers ---
    set_str(&mut settings.providers.keys_file, lookup, "OMEGA_KEYS_FILE");
    set_int(
        &mut settings.providers.max_accounts,
        lookup,
        "OMEGA_MAX_ACCOUNTS",
        1,
    )?;
    for family in &mut settings.providers.families {
        let name = format!("OMEGA_{}_ENABLED", family.prefix);
        set_bool(&mut family.enabled, lookup, &name)?;
    }

    // --- feed ---
    set_bool(
        &mut settings.feed.enabled,
        lookup,
        "OMEGA_MODEL_FEED_ENABLED",
    )?;
    set_int(&mut settings.feed.port, lookup, "OMEGA_MODEL_FEED_PORT", 1)?;
    set_str(
        &mut settings.feed.base_url,
        lookup,
        "OMEGA_MODEL_FEED_BASE_URL",
    );
    set_str(
        &mut settings.feed.auth_token,
        lookup,
        "OMEGA_MODEL_FEED_AUTH_TOKEN",
    );
    if let Some(raw) = raw_value(lookup, "OMEGA_MODEL_FEED_CORS_ORIGINS") {
        settings.feed.cors_origins = split_csv(&raw);
    }
    loose_duration(
        &mut settings.feed.read_timeout,
        lookup,
        "OMEGA_MODEL_FEED_READ_TIMEOUT",
    );
    loose_duration(
        &mut settings.feed.write_timeout,
        lookup,
        "OMEGA_MODEL_FEED_WRITE_TIMEOUT",
    );
    loose_duration(
        &mut settings.feed.key_pool.cooldown,
        lookup,
        "OMEGA_KEY_POOL_COOLDOWN",
    );
    loose_int(
        &mut settings.feed.key_pool.max_failures,
        lookup,
        "OMEGA_KEY_POOL_MAX_FAILURES",
    );

    // --- logging ---
    set_str(&mut settings.logging.level, lookup, "OMEGA_LOG_LEVEL");
    set_str(&mut settings.logging.output, lookup, "OMEGA_LOG_OUTPUT");

    // --- server ---
    set_str(&mut settings.server.host, lookup, "SERVER_HOST");
    loose_int(&mut settings.server.port, lookup, "SERVER_PORT");
    loose_duration(
        &mut settings.server.read_timeout,
        lookup,
        "SERVER_READ_TIMEOUT",
    );
    loose_duration(
        &mut settings.server.write_timeout,
        lookup,
        "SERVER_WRITE_TIMEOUT",
    );

    // The database and storage env overrides were removed with the sections
    // they fed: the port has no PostgreSQL and `omega-storage` has zero
    // dependents. An operator who still exports `DB_HOST` or `STORAGE_SECRET_KEY`
    // gets no error and no effect — the keys are simply not read, which is the
    // honest answer for a capability the port does not have. Keeping the reads
    // would mean keeping the fields, and keeping the fields would put an S3
    // secret key back on the `Debug` surface of `Settings`.

    // --- nvidia ---
    set_str(&mut settings.nvidia.api_key, lookup, "NVIDIA_API_KEY");
    set_str(&mut settings.nvidia.base_url, lookup, "NVIDIA_BASE_URL");
    loose_duration(&mut settings.nvidia.timeout, lookup, "NVIDIA_TIMEOUT");
    loose_int(
        &mut settings.nvidia.max_retries,
        lookup,
        "NVIDIA_MAX_RETRIES",
    );

    // --- mcp ---
    set_str(&mut settings.mcp.name, lookup, "MCP_SERVER_NAME");
    set_str(&mut settings.mcp.version, lookup, "MCP_SERVER_VERSION");
    set_str(&mut settings.mcp.transport, lookup, "MCP_TRANSPORT");

    // --- job ---
    loose_int(&mut settings.job.worker_count, lookup, "JOB_WORKER_COUNT");
    loose_int(&mut settings.job.queue_size, lookup, "JOB_QUEUE_SIZE");
    loose_int(&mut settings.job.max_retries, lookup, "JOB_MAX_RETRIES");
    loose_duration(&mut settings.job.retry_delay, lookup, "JOB_RETRY_DELAY");
    loose_duration(&mut settings.job.timeout, lookup, "JOB_TIMEOUT");
    loose_int(
        &mut settings.job.concurrency_limit,
        lookup,
        "JOB_CONCURRENCY_LIMIT",
    );
    apply_env_rest(settings, lookup)
}

/// The strict string setter: an empty (or whitespace-only) value leaves the
/// field untouched.
fn set_str(field: &mut String, lookup: &dyn Fn(&str) -> String, name: &str) {
    let raw = lookup(name);
    let value = raw.trim();
    if !value.is_empty() {
        *field = value.to_string();
    }
}

/// The strict seconds setter: the value must be a positive integer, and it
/// is raised to `minimum` when it is below it.
fn set_seconds(
    field: &mut Duration,
    lookup: &dyn Fn(&str) -> String,
    name: &str,
    minimum: i64,
) -> Result<(), String> {
    let Some(raw) = raw_value(lookup, name) else {
        return Ok(());
    };
    let seconds: i64 = raw
        .parse()
        .map_err(|_| format!("{} must be a positive integer, got {:?}", name, raw))?;
    if seconds <= 0 {
        return Err(format!(
            "{} must be a positive integer, got {:?}",
            name, raw
        ));
    }
    let mut value = seconds * 1_000_000_000;
    if minimum > 0 && value < minimum {
        value = minimum;
    }
    *field = Duration(value);
    Ok(())
}

/// The strict integer setter: the value must be an integer of at least
/// `minimum`.
fn set_int(
    field: &mut i64,
    lookup: &dyn Fn(&str) -> String,
    name: &str,
    minimum: i64,
) -> Result<(), String> {
    let Some(raw) = raw_value(lookup, name) else {
        return Ok(());
    };
    let value: i64 = raw
        .parse()
        .map_err(|_| format!("{} must be an integer >= {}, got {:?}", name, minimum, raw))?;
    if value < minimum {
        return Err(format!(
            "{} must be an integer >= {}, got {:?}",
            name, minimum, raw
        ));
    }
    *field = value;
    Ok(())
}

/// The strict bool setter, which accepts Go's `strconv.ParseBool` spellings.
fn set_bool(field: &mut bool, lookup: &dyn Fn(&str) -> String, name: &str) -> Result<(), String> {
    let Some(raw) = raw_value(lookup, name) else {
        return Ok(());
    };
    match parse_bool(&raw) {
        Some(value) => {
            *field = value;
            Ok(())
        }
        None => Err(format!("{} must be true or false, got {:?}", name, raw)),
    }
}

/// Replaces a list from a comma-separated variable; an empty value (or one
/// holding only separators) means "no entries".
fn set_csv(field: &mut Vec<String>, lookup: &dyn Fn(&str) -> String, name: &str) {
    if let Some(raw) = raw_value(lookup, name) {
        *field = split_csv(&raw);
    }
}

/// Reads the trimmed value of a variable, or `None` when it is empty.
fn raw_value(lookup: &dyn Fn(&str) -> String, name: &str) -> Option<String> {
    let raw = lookup(name);
    let trimmed = raw.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Splits a comma-separated list, dropping empty entries. This is the Go
/// `strings.Split` + `TrimSpace` + skip-empty loop of `applyEnv`.
pub fn split_csv(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

/// Parses a bool the way Go's `strconv.ParseBool` does: `1`, `t`, `T`,
/// `TRUE`, `true`, `True`, `0`, `f`, `F`, `FALSE`, `false`, `False`.
pub fn parse_bool(raw: &str) -> Option<bool> {
    match raw {
        "1" | "t" | "T" | "TRUE" | "true" | "True" => Some(true),
        "0" | "f" | "F" | "FALSE" | "false" | "False" => Some(false),
        _ => None,
    }
}
/// The second half of the overlay: self-update, clients, memory, bridge,
/// limits and provider tiering.
///
/// Ported from `omega/internal/settings/env.go` (the tail of `applyEnv`).
fn apply_env_rest(settings: &mut Settings, lookup: &dyn Fn(&str) -> String) -> Result<(), String> {
    // --- self update ---
    set_bool(&mut settings.update.enabled, lookup, "OMEGA_UPDATE_ENABLED")?;
    set_str(
        &mut settings.update.manifest_url,
        lookup,
        "OMEGA_UPDATE_MANIFEST_URL",
    );
    set_seconds(
        &mut settings.update.check_interval,
        lookup,
        "OMEGA_UPDATE_CHECK_INTERVAL_SECONDS",
        60 * 1_000_000_000,
    )?;
    set_bool(
        &mut settings.update.auto_apply,
        lookup,
        "OMEGA_UPDATE_AUTO_APPLY",
    )?;
    set_bool(
        &mut settings.update.allow_prerelease,
        lookup,
        "OMEGA_UPDATE_ALLOW_PRERELEASE",
    )?;
    set_bool(
        &mut settings.update.require_checksum,
        lookup,
        "OMEGA_UPDATE_REQUIRE_CHECKSUM",
    )?;

    // --- clients ---
    set_bool(
        &mut settings.clients.crush.enabled,
        lookup,
        "OMEGA_CRUSH_ENABLED",
    )?;
    set_str(&mut settings.clients.crush.path, lookup, "OMEGA_CRUSH_PATH");
    loose_duration(
        &mut settings.clients.crush.request_timeout,
        lookup,
        "OMEGA_CRUSH_REQUEST_TIMEOUT",
    );
    set_bool(
        &mut settings.clients.codex.enabled,
        lookup,
        "OMEGA_CODEX_ENABLED",
    )?;
    set_str(&mut settings.clients.codex.path, lookup, "OMEGA_CODEX_PATH");
    set_csv(
        &mut settings.clients.codex.chatgpt_accounts,
        lookup,
        "OMEGA_CODEX_CHATGPT_ACCOUNTS",
    );
    set_bool(
        &mut settings.clients.hermes.enabled,
        lookup,
        "OMEGA_HERMES_ENABLED",
    )?;
    set_str(
        &mut settings.clients.hermes.path,
        lookup,
        "OMEGA_HERMES_PATH",
    );
    set_str(
        &mut settings.clients.hermes.env_path,
        lookup,
        "OMEGA_HERMES_ENV_PATH",
    );
    set_bool(
        &mut settings.clients.antigravity.enabled,
        lookup,
        "OMEGA_ANTIGRAVITY_ENABLED",
    )?;
    set_str(
        &mut settings.clients.antigravity.path,
        lookup,
        "OMEGA_ANTIGRAVITY_PATH",
    );
    set_str(
        &mut settings.clients.antigravity.settings_path,
        lookup,
        "OMEGA_ANTIGRAVITY_SETTINGS_PATH",
    );
    set_str(
        &mut settings.clients.antigravity.gemini_base_url,
        lookup,
        "OMEGA_ANTIGRAVITY_GEMINI_BASE_URL",
    );
    set_bool(
        &mut settings.clients.goose.enabled,
        lookup,
        "OMEGA_GOOSE_ENABLED",
    )?;
    set_str(
        &mut settings.agents.default_account,
        lookup,
        "OMEGA_AGENTS_DEFAULT_ACCOUNT",
    );
    set_str(
        &mut settings.agents.default_model,
        lookup,
        "OMEGA_AGENTS_DEFAULT_MODEL",
    );
    set_str(&mut settings.clients.goose.dir, lookup, "OMEGA_GOOSE_DIR");
    set_bool(
        &mut settings.clients.claude.enabled,
        lookup,
        "OMEGA_CLAUDE_ENABLED",
    )?;
    set_str(
        &mut settings.clients.claude.path,
        lookup,
        "OMEGA_CLAUDE_PATH",
    );
    set_str(
        &mut settings.clients.claude.base_url,
        lookup,
        "OMEGA_CLAUDE_BASE_URL",
    );
    set_bool(&mut settings.clients.claude.mcp, lookup, "OMEGA_CLAUDE_MCP")?;
    set_bool(
        &mut settings.clients.deepai_code.enabled,
        lookup,
        "OMEGA_DEEPAI_CODE_ENABLED",
    )?;
    set_str(
        &mut settings.clients.deepai_code.path,
        lookup,
        "OMEGA_DEEPAI_CODE_AGENT_DIR",
    );

    // --- memory ---
    set_bool(&mut settings.memory.enabled, lookup, "OMEGA_MEMORY_ENABLED")?;
    set_str(&mut settings.memory.dir, lookup, "OMEGA_MEMORY_DIR");
    set_bool(&mut settings.memory.redact, lookup, "OMEGA_MEMORY_REDACT")?;
    set_int(
        &mut settings.memory.compaction.after_turns,
        lookup,
        "OMEGA_MEMORY_COMPACT_AFTER_TURNS",
        1,
    )?;
    set_int(
        &mut settings.memory.compaction.token_budget_pct,
        lookup,
        "OMEGA_MEMORY_COMPACT_PCT",
        1,
    )?;
    set_int(
        &mut settings.memory.compaction.token_budget_tokens,
        lookup,
        "OMEGA_MEMORY_COMPACT_TOKENS",
        1,
    )?;
    set_int(
        &mut settings.memory.compaction.keep_turns,
        lookup,
        "OMEGA_MEMORY_KEEP_TURNS",
        1,
    )?;
    if let Some(raw) = raw_value(lookup, "OMEGA_MEMORY_TOOL_CAP") {
        match raw.parse::<i64>() {
            Ok(value) if value >= 1 => settings.memory.compaction.tool_output_cap_bytes = value,
            _ => {
                return Err(format!(
                    "OMEGA_MEMORY_TOOL_CAP must be a positive integer, got {:?}",
                    raw
                ));
            }
        }
    }
    set_str(
        &mut settings.memory.compaction.strategy,
        lookup,
        "OMEGA_MEMORY_STRATEGY",
    );
    set_str(
        &mut settings.memory.compaction.model,
        lookup,
        "OMEGA_MEMORY_MODEL",
    );

    // --- bridge ---
    set_bool(&mut settings.bridge.enabled, lookup, "OMEGA_BRIDGE_ENABLED")?;
    set_str(&mut settings.bridge.bind, lookup, "OMEGA_BRIDGE_BIND");
    set_int(&mut settings.bridge.port, lookup, "OMEGA_BRIDGE_PORT", 1)?;
    set_str(
        &mut settings.bridge.auth_token,
        lookup,
        "OMEGA_BRIDGE_AUTH_TOKEN",
    );
    set_str(
        &mut settings.bridge.rotation,
        lookup,
        "OMEGA_BRIDGE_ROTATION",
    );
    set_str(&mut settings.bridge.models, lookup, "OMEGA_BRIDGE_MODELS");
    set_seconds(
        &mut settings.bridge.cooldown,
        lookup,
        "OMEGA_BRIDGE_COOLDOWN_SECONDS",
        0,
    )?;
    // The nine bridge tunables. The floors are the ones `normalize` clamps
    // to, so an override that arrives on its own still lands sane; the accept
    // poll passes no floor because its window (100ms..10s) is two-sided and
    // an integer number of seconds always sits inside it.
    set_seconds(
        &mut settings.bridge.call_timeout,
        lookup,
        "OMEGA_BRIDGE_CALL_TIMEOUT_SECONDS",
        1_000_000_000,
    )?;
    set_seconds(
        &mut settings.bridge.header_timeout,
        lookup,
        "OMEGA_BRIDGE_HEADER_TIMEOUT_SECONDS",
        1_000_000_000,
    )?;
    set_seconds(
        &mut settings.bridge.warmup_budget,
        lookup,
        "OMEGA_BRIDGE_WARMUP_BUDGET_SECONDS",
        1_000_000_000,
    )?;
    set_seconds(
        &mut settings.bridge.overload_bench,
        lookup,
        "OMEGA_BRIDGE_OVERLOAD_BENCH_SECONDS",
        1_000_000_000,
    )?;
    // The rate-limit queue's four knobs, each with the floor below which it
    // stops bounding anything: a gate of a second would re-offer before the
    // provider's own window opens, and a capacity or retry count of zero
    // turns the queue off (which is a setting, so the floor is zero and the
    // bridge reads it as "no queue").
    set_seconds(
        &mut settings.bridge.throttle_gate,
        lookup,
        "OMEGA_BRIDGE_THROTTLE_GATE_SECONDS",
        1_000_000_000,
    )?;
    set_seconds(
        &mut settings.bridge.limit_queue,
        lookup,
        "OMEGA_BRIDGE_LIMIT_QUEUE_SECONDS",
        1_000_000_000,
    )?;
    set_int(
        &mut settings.bridge.limit_queue_capacity,
        lookup,
        "OMEGA_BRIDGE_LIMIT_QUEUE_CAPACITY",
        0,
    )?;
    set_int(
        &mut settings.bridge.limit_queue_retries,
        lookup,
        "OMEGA_BRIDGE_LIMIT_QUEUE_RETRIES",
        0,
    )?;
    set_seconds(
        &mut settings.bridge.accept_poll,
        lookup,
        "OMEGA_BRIDGE_ACCEPT_POLL_SECONDS",
        0,
    )?;
    set_int(
        &mut settings.bridge.max_connections,
        lookup,
        "OMEGA_BRIDGE_MAX_CONNECTIONS",
        1,
    )?;
    set_seconds(
        &mut settings.bridge.read_timeout,
        lookup,
        "OMEGA_BRIDGE_READ_TIMEOUT_SECONDS",
        1_000_000_000,
    )?;
    set_seconds(
        &mut settings.bridge.write_timeout,
        lookup,
        "OMEGA_BRIDGE_WRITE_TIMEOUT_SECONDS",
        1_000_000_000,
    )?;
    set_seconds(
        &mut settings.bridge.roster_ttl,
        lookup,
        "OMEGA_BRIDGE_ROSTER_TTL_SECONDS",
        60 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.bridge.models_timeout,
        lookup,
        "OMEGA_BRIDGE_MODELS_TIMEOUT_SECONDS",
        1_000_000_000,
    )?;
    set_bool(
        &mut settings.bridge.mcp.enabled,
        lookup,
        "OMEGA_BRIDGE_MCP_ENABLED",
    )?;
    set_str(
        &mut settings.bridge.mcp.transport,
        lookup,
        "OMEGA_BRIDGE_MCP_TRANSPORT",
    );

    // --- limits ---
    set_bool(&mut settings.limits.enabled, lookup, "OMEGA_LIMITS_ENABLED")?;
    set_seconds(
        &mut settings.limits.monitor_interval,
        lookup,
        "OMEGA_LIMITS_MONITOR_SECONDS",
        30 * 1_000_000_000,
    )?;
    set_seconds(
        &mut settings.limits.model_cooldown,
        lookup,
        "OMEGA_LIMITS_MODEL_COOLDOWN_SECONDS",
        1_000_000_000,
    )?;
    set_seconds(
        &mut settings.limits.account_cooldown,
        lookup,
        "OMEGA_LIMITS_ACCOUNT_COOLDOWN_SECONDS",
        1_000_000_000,
    )?;
    set_bool(
        &mut settings.limits.honor_retry_after,
        lookup,
        "OMEGA_LIMITS_HONOR_RETRY_AFTER",
    )?;
    set_bool(
        &mut settings.limits.drop_limited_models,
        lookup,
        "OMEGA_LIMITS_DROP_LIMITED_MODELS",
    )?;

    // --- provider tiering ---
    set_str(
        &mut settings.providers.models,
        lookup,
        "OMEGA_PROVIDERS_MODELS",
    );
    set_seconds(
        &mut settings.providers.tier_recheck_interval,
        lookup,
        "OMEGA_TIER_RECHECK_SECONDS",
        60 * 1_000_000_000,
    )?;
    Ok(())
}

/// The loose integer setter: a value that cannot be parsed is ignored and
/// the file/default value is kept.
///
/// Ported from `omega/internal/settings/env.go` (`looseInt`).
pub fn loose_int(field: &mut i64, lookup: &dyn Fn(&str) -> String, name: &str) {
    if let Some(raw) = raw_value(lookup, name)
        && let Ok(value) = raw.parse::<i64>()
    {
        *field = value;
    }
}

/// The loose 32-bit integer setter.
///
/// Ported from `omega/internal/settings/env.go` (`looseInt32`).
pub fn loose_int32(field: &mut i64, lookup: &dyn Fn(&str) -> String, name: &str) {
    if let Some(raw) = raw_value(lookup, name)
        && let Ok(value) = raw.parse::<i64>()
    {
        *field = value;
    }
}

/// The loose bool setter.
///
/// Ported from `omega/internal/settings/env.go` (`looseBool`).
pub fn loose_bool(field: &mut bool, lookup: &dyn Fn(&str) -> String, name: &str) {
    if let Some(raw) = raw_value(lookup, name)
        && let Some(value) = parse_bool(&raw)
    {
        *field = value;
    }
}

/// The loose duration setter: a Go duration string or a bare number of
/// seconds, and an unparseable value is ignored.
///
/// Ported from `omega/internal/settings/env.go` (`looseDuration`).
pub fn loose_duration(field: &mut Duration, lookup: &dyn Fn(&str) -> String, name: &str) {
    if let Some(raw) = raw_value(lookup, name) {
        if let Ok(nanos) = parse_go_duration(&raw) {
            *field = Duration(nanos);
        } else if let Ok(seconds) = raw.parse::<i64>() {
            *field = Duration(seconds * 1_000_000_000);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::defaults;
    use crate::load::load;
    use std::fs;

    fn lookup_from<'a>(pairs: &'a [(&str, &str)]) -> impl Fn(&str) -> String + 'a {
        move |key: &str| {
            pairs
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.to_string())
                .unwrap_or_default()
        }
    }

    #[test]
    fn env_wins_over_file_and_clamps() {
        let mut settings = defaults("/home/test");
        settings.auto_services.interval = crate::duration::Duration(5 * 60 * 1_000_000_000);
        apply_env(
            &mut settings,
            &lookup_from(&[("OMEGA_INTERVAL_SECONDS", "120")]),
        )
        .expect("apply");
        assert_eq!(settings.auto_services.interval.0, 2 * 60 * 1_000_000_000);

        let mut settings = defaults("/home/test");
        settings.auto_services.interval = crate::duration::Duration(5 * 60 * 1_000_000_000);
        apply_env(
            &mut settings,
            &lookup_from(&[
                ("OMEGA_INTERVAL_SECONDS", "1"),
                ("OMEGA_CONCURRENCY", "1000"),
            ]),
        )
        .expect("apply");
        assert_eq!(settings.auto_services.interval.0, 30 * 1_000_000_000);
        assert_eq!(settings.auto_services.concurrency, 1000);
    }

    #[test]
    fn invalid_env_rejected() {
        for (name, value) in [
            ("OMEGA_INTERVAL_SECONDS", "soon"),
            ("OMEGA_INTERVAL_SECONDS", "0"),
            ("OMEGA_CONCURRENCY", "many"),
            ("OMEGA_PROBING_ENABLED", "sometimes"),
        ] {
            let mut settings = defaults("/home/test");
            let error = apply_env(&mut settings, &lookup_from(&[(name, value)]));
            assert!(error.is_err(), "{name}={value} must be rejected");
        }
    }

    #[test]
    fn update_env_overrides_apply() {
        let mut settings = defaults("/home/test");
        apply_env(
            &mut settings,
            &lookup_from(&[
                (
                    "OMEGA_UPDATE_MANIFEST_URL",
                    "https://example.com/latest.json",
                ),
                ("OMEGA_UPDATE_AUTO_APPLY", "false"),
            ]),
        )
        .expect("apply");
        assert_eq!(
            settings.update.manifest_url,
            "https://example.com/latest.json"
        );
        assert!(!settings.update.auto_apply);
    }

    #[test]
    fn csv_and_loose_setters() {
        let mut settings = defaults("/home/test");
        apply_env(
            &mut settings,
            &lookup_from(&[("OMEGA_CODEX_CHATGPT_ACCOUNTS", " work , personal ,, ")]),
        )
        .expect("apply");
        assert_eq!(
            settings.clients.codex.chatgpt_accounts,
            vec!["work", "personal"]
        );

        let mut settings = defaults("/home/test");
        apply_env(
            &mut settings,
            &lookup_from(&[("SERVER_PORT", "not-a-number"), ("NVIDIA_TIMEOUT", "45s")]),
        )
        .expect("apply");
        // The loose setter keeps the previous value on a parse failure.
        assert_eq!(settings.server.port, 8080);
        assert_eq!(settings.nvidia.timeout.0, 45 * 1_000_000_000);
    }

    #[test]
    fn env_wins_over_the_file_through_load() {
        let dir = crate::testutil::temp_dir("env-precedence");
        let home = dir.join("home");
        fs::create_dir_all(&home).expect("create home");
        let path = dir.join("settings.json");
        fs::write(
            &path,
            b"{\"autoservices\":{\"interval\":\"5m\",\"concurrency\":8}}",
        )
        .expect("write seed");
        let home_text = home.to_str().expect("utf8 home").to_string();
        let lookup = move |key: &str| {
            if key == "HOME" {
                home_text.clone()
            } else if key == "OMEGA_INTERVAL_SECONDS" {
                "120".to_string()
            } else {
                String::new()
            }
        };
        let loaded = load(path.to_str().expect("utf8 path"), &lookup).expect("load");
        // Environment wins over the file.
        assert_eq!(loaded.auto_services.interval, Duration(120 * 1_000_000_000));
        // The file value stands where the environment is silent.
        assert_eq!(loaded.auto_services.concurrency, 8);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The nine bridge tunables read from `OMEGA_BRIDGE_*` variables named
    /// after their settings keys, so a one-off override never requires
    /// editing the file. The floors match the ones `normalize` applies, which
    /// is what keeps an override that arrives on its own sane.
    #[test]
    fn bridge_tunables_read_from_the_environment() {
        let mut settings = defaults("/home/test");
        apply_env(
            &mut settings,
            &lookup_from(&[
                ("OMEGA_BRIDGE_CALL_TIMEOUT_SECONDS", "600"),
                ("OMEGA_BRIDGE_WARMUP_BUDGET_SECONDS", "45"),
                ("OMEGA_BRIDGE_OVERLOAD_BENCH_SECONDS", "15"),
                // The rate-limit queue's four knobs, the same one-off
                // channel. Zero is a setting for the capacity and the
                // retries (no queue, no re-offers) and is held.
                ("OMEGA_BRIDGE_THROTTLE_GATE_SECONDS", "7"),
                ("OMEGA_BRIDGE_LIMIT_QUEUE_SECONDS", "25"),
                ("OMEGA_BRIDGE_LIMIT_QUEUE_CAPACITY", "16"),
                ("OMEGA_BRIDGE_LIMIT_QUEUE_RETRIES", "1"),
                ("OMEGA_BRIDGE_ACCEPT_POLL_SECONDS", "2"),
                ("OMEGA_BRIDGE_MAX_CONNECTIONS", "128"),
                ("OMEGA_BRIDGE_READ_TIMEOUT_SECONDS", "30"),
                ("OMEGA_BRIDGE_WRITE_TIMEOUT_SECONDS", "30"),
                ("OMEGA_BRIDGE_ROSTER_TTL_SECONDS", "3600"),
                ("OMEGA_BRIDGE_MODELS_TIMEOUT_SECONDS", "20"),
            ]),
        )
        .expect("apply");
        let second = 1_000_000_000;
        assert_eq!(settings.bridge.call_timeout.0, 600 * second);
        assert_eq!(settings.bridge.warmup_budget.0, 45 * second);
        assert_eq!(settings.bridge.overload_bench.0, 15 * second);
        assert_eq!(settings.bridge.throttle_gate.0, 7 * second);
        assert_eq!(settings.bridge.limit_queue.0, 25 * second);
        assert_eq!(settings.bridge.limit_queue_capacity, 16);
        assert_eq!(settings.bridge.limit_queue_retries, 1);
        assert_eq!(settings.bridge.accept_poll.0, 2 * second);
        assert_eq!(settings.bridge.max_connections, 128);
        assert_eq!(settings.bridge.read_timeout.0, 30 * second);
        assert_eq!(settings.bridge.write_timeout.0, 30 * second);
        assert_eq!(settings.bridge.roster_ttl.0, 3600 * second);
        assert_eq!(settings.bridge.models_timeout.0, 20 * second);

        // A value below a floor is raised, exactly as `normalize` would.
        let mut settings = defaults("/home/test");
        apply_env(
            &mut settings,
            &lookup_from(&[("OMEGA_BRIDGE_ROSTER_TTL_SECONDS", "5")]),
        )
        .expect("apply");
        assert_eq!(settings.bridge.roster_ttl.0, 60 * second);

        // A connection count of zero would refuse every connection, so it is
        // refused here rather than silently raised.
        let mut settings = defaults("/home/test");
        let error = apply_env(
            &mut settings,
            &lookup_from(&[("OMEGA_BRIDGE_MAX_CONNECTIONS", "0")]),
        );
        assert!(error.is_err(), "a zero ceiling must be refused");
    }
}
