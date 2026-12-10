//! Decodes a settings JSON document into a `Settings` value.
//!
//! Ported from `omega/internal/settings/load.go` (`json.NewDecoder(...);
//! decoder.DisallowUnknownFields(); decoder.Decode(&current)`) and
//! `omega/internal/settings/overlay.go` (the same decode for
//! `MergeOverlay`).
//!
//! The Go decoder starts from the value the caller already has (the defaults
//! in `Load`, the running settings in `MergeOverlay`) and only writes the
//! fields the document carries. This module mirrors that: every setter
//! leaves the field untouched when the key is absent, and a key the struct
//! does not declare is an error, which is what `DisallowUnknownFields`
//! buys.

use std::collections::BTreeMap;

use crate::duration::{Duration, Size};
use crate::json::Json;
use crate::settings::*;

/// The error text Go's decoder emits for an unknown field. The loader
/// prefixes it with the file path (`settings <path>: ...`), which the tests
/// assert on.
pub const UNKNOWN_FIELD_ERROR: &str = "json: unknown field";

/// Decodes a JSON object into `settings`, rejecting unknown fields at every
/// level, exactly like a `json.Decoder` with `DisallowUnknownFields`.
///
/// Go decodes a JSON `null` into a struct by leaving it untouched; the same
/// applies to a document that is not an object at all when the caller
/// passed one that was.
pub fn decode_settings(settings: &mut Settings, document: &Json) -> Result<(), String> {
    let Some(entries) = document.as_object() else {
        return Ok(());
    };
    let mut unknown: Vec<String> = Vec::new();
    for (key, _) in entries {
        if !known_root_field(key) {
            unknown.push(key.clone());
        }
    }
    if !unknown.is_empty() {
        return Err(format!("{} \"{}\"", UNKNOWN_FIELD_ERROR, unknown[0]));
    }
    if let Some(value) = document.get("autoservices") {
        decode_auto_services(&mut settings.auto_services, value)?;
    }
    if let Some(value) = document.get("media_fix") {
        decode_media_fix(&mut settings.media_fix, value)?;
    }
    if let Some(value) = document.get("providers") {
        decode_providers(&mut settings.providers, value)?;
    }
    if let Some(value) = document.get("feed") {
        decode_feed(&mut settings.feed, value)?;
    }
    if let Some(value) = document.get("logging") {
        decode_logging(&mut settings.logging, value)?;
    }
    if let Some(value) = document.get("server") {
        decode_server(&mut settings.server, value)?;
    }
    if let Some(value) = document.get("database") {
        decode_database(&mut settings.database, value)?;
    }
    if let Some(value) = document.get("storage") {
        decode_storage(&mut settings.storage, value)?;
    }
    if let Some(value) = document.get("nvidia") {
        decode_nvidia(&mut settings.nvidia, value)?;
    }
    if let Some(value) = document.get("mcp") {
        decode_mcp(&mut settings.mcp, value)?;
    }
    if let Some(value) = document.get("job") {
        decode_job(&mut settings.job, value)?;
    }
    if let Some(value) = document.get("update") {
        decode_update(&mut settings.update, value)?;
    }
    if let Some(value) = document.get("bridge") {
        decode_bridge(&mut settings.bridge, value)?;
    }
    if let Some(value) = document.get("limits") {
        decode_limits(&mut settings.limits, value)?;
    }
    if let Some(value) = document.get("memory") {
        decode_memory(&mut settings.memory, value)?;
    }
    if let Some(value) = document.get("clients") {
        decode_clients(&mut settings.clients, value)?;
    }
    if let Some(value) = document.get("agents") {
        decode_agents(&mut settings.agents, value)?;
    }
    Ok(())
}

/// Reports whether a top-level key is a section of the Go `Settings` struct.
pub fn known_root_field(key: &str) -> bool {
    matches!(
        key,
        "autoservices"
            | "media_fix"
            | "providers"
            | "feed"
            | "logging"
            | "server"
            | "database"
            | "storage"
            | "nvidia"
            | "mcp"
            | "job"
            | "update"
            | "bridge"
            | "limits"
            | "memory"
            | "clients"
            | "agents"
    )
}

/// Decodes an object into a section, rejecting the keys it does not declare.
///
/// The field list is the exact set of JSON keys of the Go struct, which is
/// what `DisallowUnknownFields` compares against.
fn decode_section(
    value: &Json,
    fields: &[&str],
    decode: impl FnOnce(&[(String, Json)]) -> Result<(), String>,
) -> Result<(), String> {
    let Some(entries) = value.as_object() else {
        return Ok(());
    };
    for (key, _) in entries {
        if !fields.contains(&key.as_str()) {
            return Err(format!("{} \"{}\"", UNKNOWN_FIELD_ERROR, key));
        }
    }
    decode(entries)
}

/// Sets a string field from its JSON value.
fn set_string(field: &mut String, value: Option<&Json>) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    // A JSON null leaves a Go string field at its current value.
    if let Json::Null = value {
        return Ok(());
    }
    let text = value
        .as_str()
        .ok_or_else(|| format!("cannot unmarshal {} into a string field", json_type(value)))?;
    *field = text.to_string();
    Ok(())
}

/// Sets a bool field from its JSON value.
fn set_bool(field: &mut bool, value: Option<&Json>) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    if let Json::Null = value {
        return Ok(());
    }
    let flag = value
        .as_bool()
        .ok_or_else(|| format!("cannot unmarshal {} into a bool field", json_type(value)))?;
    *field = flag;
    Ok(())
}

/// Sets an integer field from its JSON value.
fn set_int(field: &mut i64, value: Option<&Json>) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    if let Json::Null = value {
        return Ok(());
    }
    let number = value.as_number().ok_or_else(|| {
        format!(
            "cannot unmarshal {} into an integer field",
            json_type(value)
        )
    })?;
    let parsed: i64 = number
        .parse()
        .map_err(|_| format!("cannot unmarshal {} into an integer field", number))?;
    *field = parsed;
    Ok(())
}

/// Sets a `Duration` field from its JSON value (a quoted Go duration string
/// or a bare number of seconds).
fn set_duration(field: &mut Duration, value: Option<&Json>) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    match value {
        Json::Null => Ok(()),
        Json::String(text) => match crate::duration::parse_go_duration(text) {
            Ok(nanos) => {
                *field = Duration(nanos);
                Ok(())
            }
            Err(message) => Err(format!("invalid duration \"{}\": {}", text, message)),
        },
        Json::Number(number) => {
            let seconds: f64 = number
                .parse()
                .map_err(|_| format!("invalid duration \"{}\"", number))?;
            *field = Duration((seconds * 1_000_000_000.0) as i64);
            Ok(())
        }
        other => Err(format!(
            "cannot unmarshal {} into a duration field",
            json_type(other)
        )),
    }
}

/// Sets a `Size` field from its JSON value (a bare number or a suffixed
/// string).
fn set_size(field: &mut Size, value: Option<&Json>) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    match value {
        Json::Null => Ok(()),
        Json::String(text) => field.unmarshal_json(&format!("\"{}\"", escape_json_string(text))),
        Json::Number(number) => field.unmarshal_json(number),
        other => Err(format!(
            "cannot unmarshal {} into a size field",
            json_type(other)
        )),
    }
}

/// Sets a string-list field from its JSON value.
fn set_string_vec(field: &mut Vec<String>, value: Option<&Json>) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    match value {
        Json::Null => Ok(()),
        Json::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let text = item.as_str().ok_or_else(|| {
                    format!(
                        "cannot unmarshal {} into a string list element",
                        json_type(item)
                    )
                })?;
                out.push(text.to_string());
            }
            *field = out;
            Ok(())
        }
        other => Err(format!(
            "cannot unmarshal {} into a string list",
            json_type(other)
        )),
    }
}

/// Sets a string-map field from its JSON value.
fn set_string_map(
    field: &mut BTreeMap<String, String>,
    value: Option<&Json>,
) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    match value {
        Json::Null => Ok(()),
        Json::Object(entries) => {
            let mut out = BTreeMap::new();
            for (key, item) in entries {
                let text = item.as_str().ok_or_else(|| {
                    format!(
                        "cannot unmarshal {} into a string map value",
                        json_type(item)
                    )
                })?;
                out.insert(key.clone(), text.to_string());
            }
            *field = out;
            Ok(())
        }
        other => Err(format!(
            "cannot unmarshal {} into a string map",
            json_type(other)
        )),
    }
}

/// Sets the `families` array. Go decodes the array as a whole unit, so the
/// existing families are replaced and `applyFamilyDefaults` then backfills
/// the entries that carry no prefix (see load.rs).
fn set_families(field: &mut Vec<Family>, value: Option<&Json>) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    match value {
        Json::Null => Ok(()),
        Json::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let mut family = Family::default();
                decode_family(&mut family, item)?;
                out.push(family);
            }
            *field = out;
            Ok(())
        }
        other => Err(format!(
            "cannot unmarshal {} into the families array",
            json_type(other)
        )),
    }
}

/// The name Go's decoder reports for a JSON value in a type error.
fn json_type(value: &Json) -> &'static str {
    match value {
        Json::Null => "null",
        Json::Bool(_) => "bool",
        Json::Number(_) => "number",
        Json::String(_) => "string",
        Json::Array(_) => "array",
        Json::Object(_) => "object",
    }
}

/// Quotes a string for `Size`'s unmarshaller, which expects the raw JSON
/// text including its quotes.
fn escape_json_string(text: &str) -> String {
    let mut out = String::new();
    crate::json::write_string(text, &mut out);
    out.trim_matches('"').to_string()
}
/// Decodes the `autoservices` section.
///
/// The field list is the JSON tag set of the Go `AutoServices` struct.
fn decode_auto_services(section: &mut AutoServices, value: &Json) -> Result<(), String> {
    const FIELDS: &[&str] = &[
        "probing_enabled",
        "base_url",
        "interval",
        "model_list_refresh_interval",
        "probe_timeout",
        "provider_timeout",
        "full_rerun_interval",
        "models_timeout",
        "media_probe_timeout",
        "concurrency",
        "max_probe_concurrency",
        "healthy_recheck_interval",
        "media_recheck_interval",
        "overload_cooldown",
        "config_dir",
        "state_dir",
        "goose",
        "zed",
        "reload_interval",
    ];
    decode_section(value, FIELDS, |entries| {
        set_bool(
            &mut section.probing_enabled,
            get(entries, "probing_enabled"),
        )?;
        set_string(&mut section.base_url, get(entries, "base_url"))?;
        set_duration(&mut section.interval, get(entries, "interval"))?;
        set_duration(
            &mut section.model_list_refresh_interval,
            get(entries, "model_list_refresh_interval"),
        )?;
        set_duration(&mut section.probe_timeout, get(entries, "probe_timeout"))?;
        set_duration(
            &mut section.provider_timeout,
            get(entries, "provider_timeout"),
        )?;
        set_duration(
            &mut section.full_rerun_interval,
            get(entries, "full_rerun_interval"),
        )?;
        set_duration(&mut section.models_timeout, get(entries, "models_timeout"))?;
        set_duration(
            &mut section.media_probe_timeout,
            get(entries, "media_probe_timeout"),
        )?;
        set_int(&mut section.concurrency, get(entries, "concurrency"))?;
        set_int(
            &mut section.max_probe_concurrency,
            get(entries, "max_probe_concurrency"),
        )?;
        set_duration(
            &mut section.healthy_recheck_interval,
            get(entries, "healthy_recheck_interval"),
        )?;
        set_duration(
            &mut section.media_recheck_interval,
            get(entries, "media_recheck_interval"),
        )?;
        set_duration(
            &mut section.overload_cooldown,
            get(entries, "overload_cooldown"),
        )?;
        set_string(&mut section.config_dir, get(entries, "config_dir"))?;
        set_string(&mut section.state_dir, get(entries, "state_dir"))?;
        if let Some(value) = get(entries, "goose") {
            decode_goose(&mut section.goose, value)?;
        }
        if let Some(value) = get(entries, "zed") {
            decode_client(&mut section.zed, value)?;
        }
        set_duration(
            &mut section.reload_interval,
            get(entries, "reload_interval"),
        )?;
        Ok(())
    })
}

/// Decodes the `autoservices.goose` sub-section.
fn decode_goose(goose: &mut Goose, value: &Json) -> Result<(), String> {
    decode_section(value, &["config_dir", "provider_name"], |entries| {
        set_string(&mut goose.config_dir, get(entries, "config_dir"))?;
        set_string(&mut goose.provider_name, get(entries, "provider_name"))?;
        Ok(())
    })
}

/// Decodes the `autoservices.zed` sub-section (the `Client` struct).
fn decode_client(client: &mut Client, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &["enabled", "path", "base_url", "rotation"],
        |entries| {
            set_bool(&mut client.enabled, get(entries, "enabled"))?;
            set_string(&mut client.path, get(entries, "path"))?;
            set_string(&mut client.base_url, get(entries, "base_url"))?;
            set_string(&mut client.rotation, get(entries, "rotation"))?;
            Ok(())
        },
    )
}

/// Decodes the `media_fix` section.
fn decode_media_fix(section: &mut MediaFix, value: &Json) -> Result<(), String> {
    const FIELDS: &[&str] = &[
        "sanitize_controls",
        "enabled",
        "keep",
        "threshold",
        "interval",
        "max_db_bytes",
        "max_control_rows_per_sweep",
        "db_roots",
    ];
    decode_section(value, FIELDS, |entries| {
        set_bool(
            &mut section.sanitize_controls,
            get(entries, "sanitize_controls"),
        )?;
        set_bool(&mut section.enabled, get(entries, "enabled"))?;
        set_int(&mut section.keep, get(entries, "keep"))?;
        set_int(&mut section.threshold, get(entries, "threshold"))?;
        set_duration(&mut section.interval, get(entries, "interval"))?;
        set_size(&mut section.max_db_bytes, get(entries, "max_db_bytes"))?;
        set_int(
            &mut section.max_control_rows_per_sweep,
            get(entries, "max_control_rows_per_sweep"),
        )?;
        set_string_vec(&mut section.db_roots, get(entries, "db_roots"))?;
        Ok(())
    })
}

/// Decodes the `providers` section.
fn decode_providers(section: &mut Providers, value: &Json) -> Result<(), String> {
    const FIELDS: &[&str] = &[
        "keys_file",
        "max_accounts",
        "models",
        "tier_recheck_interval",
        "accounts",
        "families",
    ];
    decode_section(value, FIELDS, |entries| {
        set_string(&mut section.keys_file, get(entries, "keys_file"))?;
        set_int(&mut section.max_accounts, get(entries, "max_accounts"))?;
        set_string(&mut section.models, get(entries, "models"))?;
        set_duration(
            &mut section.tier_recheck_interval,
            get(entries, "tier_recheck_interval"),
        )?;
        set_string_map(&mut section.accounts, get(entries, "accounts"))?;
        set_families(&mut section.families, get(entries, "families"))?;
        Ok(())
    })
}

/// Decodes one `providers.families` entry.
fn decode_family(family: &mut Family, value: &Json) -> Result<(), String> {
    const FIELDS: &[&str] = &[
        "prefix",
        "display_name",
        "key_prefix",
        "base_url",
        "client_base_url",
        "free_only",
        "default_max_tokens",
        "primary",
        "small",
        "enabled",
        "legacy_glob",
        "bare_first_id",
        "use_global_base_url",
        "reasoning_effort",
        "tier_url",
        "free_suffix",
        "has_pricing",
        "wire_api",
        "models",
        "free_models_field",
    ];
    decode_section(value, FIELDS, |entries| {
        set_string(&mut family.prefix, get(entries, "prefix"))?;
        set_string(&mut family.display_name, get(entries, "display_name"))?;
        set_string(&mut family.key_prefix, get(entries, "key_prefix"))?;
        set_string(&mut family.base_url, get(entries, "base_url"))?;
        set_string(&mut family.client_base_url, get(entries, "client_base_url"))?;
        set_bool(&mut family.free_only, get(entries, "free_only"))?;
        set_int(
            &mut family.default_max_tokens,
            get(entries, "default_max_tokens"),
        )?;
        set_string(&mut family.primary, get(entries, "primary"))?;
        set_string(&mut family.small, get(entries, "small"))?;
        set_bool(&mut family.enabled, get(entries, "enabled"))?;
        set_string(&mut family.legacy_glob, get(entries, "legacy_glob"))?;
        set_bool(&mut family.bare_first_id, get(entries, "bare_first_id"))?;
        set_bool(
            &mut family.use_global_base_url,
            get(entries, "use_global_base_url"),
        )?;
        set_string(
            &mut family.reasoning_effort,
            get(entries, "reasoning_effort"),
        )?;
        set_string(&mut family.tier_url, get(entries, "tier_url"))?;
        set_bool(&mut family.free_suffix, get(entries, "free_suffix"))?;
        set_bool(&mut family.has_pricing, get(entries, "has_pricing"))?;
        set_string(&mut family.wire_api, get(entries, "wire_api"))?;
        set_string(&mut family.models, get(entries, "models"))?;
        set_bool(
            &mut family.free_models_field,
            get(entries, "free_models_field"),
        )?;
        Ok(())
    })
}

/// Decodes the `feed` section.
fn decode_feed(section: &mut Feed, value: &Json) -> Result<(), String> {
    const FIELDS: &[&str] = &[
        "enabled",
        "port",
        "base_url",
        "auth_token",
        "read_timeout",
        "write_timeout",
        "cors_origins",
        "rate_limit_rps",
        "rate_limit_burst",
        "rate_limit_max_ips",
        "key_pool",
    ];
    decode_section(value, FIELDS, |entries| {
        set_bool(&mut section.enabled, get(entries, "enabled"))?;
        set_int(&mut section.port, get(entries, "port"))?;
        set_string(&mut section.base_url, get(entries, "base_url"))?;
        set_string(&mut section.auth_token, get(entries, "auth_token"))?;
        set_duration(&mut section.read_timeout, get(entries, "read_timeout"))?;
        set_duration(&mut section.write_timeout, get(entries, "write_timeout"))?;
        set_string_vec(&mut section.cors_origins, get(entries, "cors_origins"))?;
        set_int(&mut section.rate_limit_rps, get(entries, "rate_limit_rps"))?;
        set_int(&mut section.rate_burst, get(entries, "rate_limit_burst"))?;
        set_int(&mut section.max_ips, get(entries, "rate_limit_max_ips"))?;
        if let Some(value) = get(entries, "key_pool") {
            decode_key_pool(&mut section.key_pool, value)?;
        }
        Ok(())
    })
}

/// Decodes the `feed.key_pool` sub-section.
fn decode_key_pool(pool: &mut KeyPool, value: &Json) -> Result<(), String> {
    decode_section(value, &["cooldown", "max_failures"], |entries| {
        set_duration(&mut pool.cooldown, get(entries, "cooldown"))?;
        set_int(&mut pool.max_failures, get(entries, "max_failures"))?;
        Ok(())
    })
}

/// Decodes the `logging` section.
fn decode_logging(section: &mut Logging, value: &Json) -> Result<(), String> {
    decode_section(value, &["level", "output"], |entries| {
        set_string(&mut section.level, get(entries, "level"))?;
        set_string(&mut section.output, get(entries, "output"))?;
        Ok(())
    })
}

/// Decodes the `server` section.
fn decode_server(section: &mut Server, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &["host", "port", "read_timeout", "write_timeout"],
        |entries| {
            set_string(&mut section.host, get(entries, "host"))?;
            set_int(&mut section.port, get(entries, "port"))?;
            set_duration(&mut section.read_timeout, get(entries, "read_timeout"))?;
            set_duration(&mut section.write_timeout, get(entries, "write_timeout"))?;
            Ok(())
        },
    )
}

/// Decodes the `database` section.
fn decode_database(section: &mut Database, value: &Json) -> Result<(), String> {
    const FIELDS: &[&str] = &[
        "host",
        "port",
        "user",
        "password",
        "name",
        "ssl_mode",
        "max_conns",
        "max_idle_conns",
    ];
    decode_section(value, FIELDS, |entries| {
        set_string(&mut section.host, get(entries, "host"))?;
        set_int(&mut section.port, get(entries, "port"))?;
        set_string(&mut section.user, get(entries, "user"))?;
        set_string(&mut section.password, get(entries, "password"))?;
        set_string(&mut section.name, get(entries, "name"))?;
        set_string(&mut section.ssl_mode, get(entries, "ssl_mode"))?;
        set_int(&mut section.max_conns, get(entries, "max_conns"))?;
        set_int(&mut section.max_idle_conns, get(entries, "max_idle_conns"))?;
        Ok(())
    })
}

/// Decodes the `storage` section.
fn decode_storage(section: &mut Storage, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "endpoint",
            "access_key",
            "secret_key",
            "bucket",
            "region",
            "use_ssl",
        ],
        |entries| {
            set_string(&mut section.endpoint, get(entries, "endpoint"))?;
            set_string(&mut section.access_key, get(entries, "access_key"))?;
            set_string(&mut section.secret_key, get(entries, "secret_key"))?;
            set_string(&mut section.bucket, get(entries, "bucket"))?;
            set_string(&mut section.region, get(entries, "region"))?;
            set_bool(&mut section.use_ssl, get(entries, "use_ssl"))?;
            Ok(())
        },
    )
}

/// Decodes the `nvidia` section.
fn decode_nvidia(section: &mut NVIDIA, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &["api_key", "base_url", "timeout", "max_retries"],
        |entries| {
            set_string(&mut section.api_key, get(entries, "api_key"))?;
            set_string(&mut section.base_url, get(entries, "base_url"))?;
            set_duration(&mut section.timeout, get(entries, "timeout"))?;
            set_int(&mut section.max_retries, get(entries, "max_retries"))?;
            Ok(())
        },
    )
}

/// Decodes the `mcp` section.
fn decode_mcp(section: &mut MCP, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "name",
            "version",
            "transport",
            "enabled",
            "tool_output_cap",
            "models",
        ],
        |entries| {
            set_string(&mut section.name, get(entries, "name"))?;
            set_string(&mut section.version, get(entries, "version"))?;
            set_string(&mut section.transport, get(entries, "transport"))?;
            set_bool(&mut section.enabled, get(entries, "enabled"))?;
            set_int(
                &mut section.tool_output_cap,
                get(entries, "tool_output_cap"),
            )?;
            set_string_vec(&mut section.models, get(entries, "models"))?;
            Ok(())
        },
    )
}

/// Decodes the `job` section.
fn decode_job(section: &mut Job, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "worker_count",
            "queue_size",
            "max_retries",
            "retry_delay",
            "timeout",
            "concurrency_limit",
        ],
        |entries| {
            set_int(&mut section.worker_count, get(entries, "worker_count"))?;
            set_int(&mut section.queue_size, get(entries, "queue_size"))?;
            set_int(&mut section.max_retries, get(entries, "max_retries"))?;
            set_duration(&mut section.retry_delay, get(entries, "retry_delay"))?;
            set_duration(&mut section.timeout, get(entries, "timeout"))?;
            set_int(
                &mut section.concurrency_limit,
                get(entries, "concurrency_limit"),
            )?;
            Ok(())
        },
    )
}

/// Decodes the `update` section.
fn decode_update(section: &mut Update, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "enabled",
            "manifest_url",
            "check_interval",
            "auto_apply",
            "allow_prerelease",
            "require_checksum",
            "public_key",
        ],
        |entries| {
            set_bool(&mut section.enabled, get(entries, "enabled"))?;
            set_string(&mut section.manifest_url, get(entries, "manifest_url"))?;
            set_duration(&mut section.check_interval, get(entries, "check_interval"))?;
            set_bool(&mut section.auto_apply, get(entries, "auto_apply"))?;
            set_bool(
                &mut section.allow_prerelease,
                get(entries, "allow_prerelease"),
            )?;
            set_bool(
                &mut section.require_checksum,
                get(entries, "require_checksum"),
            )?;
            set_string(&mut section.public_key, get(entries, "public_key"))?;
            Ok(())
        },
    )
}

/// Decodes the `bridge` section.
fn decode_bridge(section: &mut Bridge, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "enabled",
            "bind",
            "port",
            "auth_token",
            "allow_anonymous",
            "rotation",
            "cooldown",
            "models",
            "mcp",
        ],
        |entries| {
            set_bool(&mut section.enabled, get(entries, "enabled"))?;
            set_string(&mut section.bind, get(entries, "bind"))?;
            set_int(&mut section.port, get(entries, "port"))?;
            set_string(&mut section.auth_token, get(entries, "auth_token"))?;
            set_bool(
                &mut section.allow_anonymous,
                get(entries, "allow_anonymous"),
            )?;
            set_string(&mut section.rotation, get(entries, "rotation"))?;
            set_duration(&mut section.cooldown, get(entries, "cooldown"))?;
            set_string(&mut section.models, get(entries, "models"))?;
            if let Some(value) = get(entries, "mcp") {
                decode_mcp_bridge(&mut section.mcp, value)?;
            }
            Ok(())
        },
    )
}

/// Decodes the `bridge.mcp` sub-section.
fn decode_mcp_bridge(bridge: &mut MCPBridge, value: &Json) -> Result<(), String> {
    decode_section(value, &["enabled", "transport"], |entries| {
        set_bool(&mut bridge.enabled, get(entries, "enabled"))?;
        set_string(&mut bridge.transport, get(entries, "transport"))?;
        Ok(())
    })
}

/// Decodes the `limits` section.
fn decode_limits(section: &mut Limits, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "enabled",
            "monitor_interval",
            "model_cooldown",
            "account_cooldown",
            "honor_retry_after",
            "drop_limited_models",
        ],
        |entries| {
            set_bool(&mut section.enabled, get(entries, "enabled"))?;
            set_duration(
                &mut section.monitor_interval,
                get(entries, "monitor_interval"),
            )?;
            set_duration(&mut section.model_cooldown, get(entries, "model_cooldown"))?;
            set_duration(
                &mut section.account_cooldown,
                get(entries, "account_cooldown"),
            )?;
            set_bool(
                &mut section.honor_retry_after,
                get(entries, "honor_retry_after"),
            )?;
            set_bool(
                &mut section.drop_limited_models,
                get(entries, "drop_limited_models"),
            )?;
            Ok(())
        },
    )
}

/// Decodes the `memory` section.
fn decode_memory(section: &mut Memory, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &["enabled", "dir", "redact", "compaction"],
        |entries| {
            set_bool(&mut section.enabled, get(entries, "enabled"))?;
            set_string(&mut section.dir, get(entries, "dir"))?;
            set_bool(&mut section.redact, get(entries, "redact"))?;
            if let Some(value) = get(entries, "compaction") {
                decode_memory_compaction(&mut section.compaction, value)?;
            }
            Ok(())
        },
    )
}

/// Decodes the `memory.compaction` sub-section.
fn decode_memory_compaction(compaction: &mut MemoryCompaction, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "after_turns",
            "token_budget_pct",
            "token_budget_tokens",
            "keep_turns",
            "tool_output_cap_bytes",
            "strategy",
            "model",
        ],
        |entries| {
            set_int(&mut compaction.after_turns, get(entries, "after_turns"))?;
            set_int(
                &mut compaction.token_budget_pct,
                get(entries, "token_budget_pct"),
            )?;
            set_int(
                &mut compaction.token_budget_tokens,
                get(entries, "token_budget_tokens"),
            )?;
            set_int(&mut compaction.keep_turns, get(entries, "keep_turns"))?;
            set_int(
                &mut compaction.tool_output_cap_bytes,
                get(entries, "tool_output_cap_bytes"),
            )?;
            set_string(&mut compaction.strategy, get(entries, "strategy"))?;
            set_string(&mut compaction.model, get(entries, "model"))?;
            Ok(())
        },
    )
}

/// Decodes the `clients` section.
fn decode_clients(section: &mut Clients, value: &Json) -> Result<(), String> {
    const FIELDS: &[&str] = &[
        "crush",
        "codex",
        "hermes",
        "antigravity",
        "goose",
        "claude",
        "deepai_code",
    ];
    decode_section(value, FIELDS, |entries| {
        if let Some(value) = get(entries, "crush") {
            decode_crush_target(&mut section.crush, value)?;
        }
        if let Some(value) = get(entries, "codex") {
            decode_codex_target(&mut section.codex, value)?;
        }
        if let Some(value) = get(entries, "hermes") {
            decode_hermes_target(&mut section.hermes, value)?;
        }
        if let Some(value) = get(entries, "antigravity") {
            decode_antigravity_target(&mut section.antigravity, value)?;
        }
        if let Some(value) = get(entries, "goose") {
            decode_goose_target(&mut section.goose, value)?;
        }
        if let Some(value) = get(entries, "claude") {
            decode_claude_target(&mut section.claude, value)?;
        }
        if let Some(value) = get(entries, "deepai_code") {
            decode_deepai_code_target(&mut section.deepai_code, value)?;
        }
        Ok(())
    })
}

/// Decodes the `clients.crush` sub-section.
fn decode_crush_target(target: &mut CrushTarget, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "enabled",
            "path",
            "request_timeout",
            "only_if_installed",
            "rotation",
        ],
        |entries| {
            set_bool(&mut target.enabled, get(entries, "enabled"))?;
            set_string(&mut target.path, get(entries, "path"))?;
            set_duration(&mut target.request_timeout, get(entries, "request_timeout"))?;
            set_bool(
                &mut target.only_if_installed,
                get(entries, "only_if_installed"),
            )?;
            set_string(&mut target.rotation, get(entries, "rotation"))?;
            Ok(())
        },
    )
}

/// Decodes the `clients.codex` sub-section.
fn decode_codex_target(target: &mut CodexTarget, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "enabled",
            "path",
            "chatgpt_accounts",
            "base_url",
            "reasoning_effort",
            "model",
            "only_if_installed",
            "rotation",
        ],
        |entries| {
            set_bool(&mut target.enabled, get(entries, "enabled"))?;
            set_string(&mut target.path, get(entries, "path"))?;
            set_string_vec(
                &mut target.chatgpt_accounts,
                get(entries, "chatgpt_accounts"),
            )?;
            set_string(&mut target.base_url, get(entries, "base_url"))?;
            set_string(
                &mut target.reasoning_effort,
                get(entries, "reasoning_effort"),
            )?;
            set_string(&mut target.model, get(entries, "model"))?;
            set_bool(
                &mut target.only_if_installed,
                get(entries, "only_if_installed"),
            )?;
            set_string(&mut target.rotation, get(entries, "rotation"))?;
            Ok(())
        },
    )
}

/// Decodes the `clients.hermes` sub-section.
fn decode_hermes_target(target: &mut HermesTarget, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "enabled",
            "path",
            "env_path",
            "model",
            "only_if_installed",
            "rotation",
        ],
        |entries| {
            set_bool(&mut target.enabled, get(entries, "enabled"))?;
            set_string(&mut target.path, get(entries, "path"))?;
            set_string(&mut target.env_path, get(entries, "env_path"))?;
            set_string(&mut target.model, get(entries, "model"))?;
            set_bool(
                &mut target.only_if_installed,
                get(entries, "only_if_installed"),
            )?;
            set_string(&mut target.rotation, get(entries, "rotation"))?;
            Ok(())
        },
    )
}

/// Decodes the `clients.antigravity` sub-section.
fn decode_antigravity_target(target: &mut AntigravityTarget, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &[
            "enabled",
            "path",
            "gemini_base_url",
            "settings_path",
            "model",
            "only_if_installed",
            "rotation",
        ],
        |entries| {
            set_bool(&mut target.enabled, get(entries, "enabled"))?;
            set_string(&mut target.path, get(entries, "path"))?;
            set_string(&mut target.gemini_base_url, get(entries, "gemini_base_url"))?;
            set_string(&mut target.settings_path, get(entries, "settings_path"))?;
            set_string(&mut target.model, get(entries, "model"))?;
            set_bool(
                &mut target.only_if_installed,
                get(entries, "only_if_installed"),
            )?;
            set_string(&mut target.rotation, get(entries, "rotation"))?;
            Ok(())
        },
    )
}

/// Decodes the `clients.goose` sub-section.
fn decode_goose_target(target: &mut GooseTarget, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &["enabled", "dir", "only_if_installed", "rotation"],
        |entries| {
            set_bool(&mut target.enabled, get(entries, "enabled"))?;
            set_string(&mut target.dir, get(entries, "dir"))?;
            set_bool(
                &mut target.only_if_installed,
                get(entries, "only_if_installed"),
            )?;
            set_string(&mut target.rotation, get(entries, "rotation"))?;
            Ok(())
        },
    )
}

/// Decodes the `clients.claude` sub-section.
fn decode_claude_target(target: &mut ClaudeTarget, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &["enabled", "path", "base_url", "mcp", "only_if_installed"],
        |entries| {
            set_bool(&mut target.enabled, get(entries, "enabled"))?;
            set_string(&mut target.path, get(entries, "path"))?;
            set_string(&mut target.base_url, get(entries, "base_url"))?;
            set_bool(&mut target.mcp, get(entries, "mcp"))?;
            set_bool(
                &mut target.only_if_installed,
                get(entries, "only_if_installed"),
            )?;
            Ok(())
        },
    )
}

/// Decodes the `clients.deepai_code` sub-section.
fn decode_deepai_code_target(target: &mut DeepAICodeTarget, value: &Json) -> Result<(), String> {
    decode_section(value, &["enabled", "path", "rotation"], |entries| {
        set_bool(&mut target.enabled, get(entries, "enabled"))?;
        set_string(&mut target.path, get(entries, "path"))?;
        set_string(&mut target.rotation, get(entries, "rotation"))?;
        Ok(())
    })
}

/// Decodes the `agents` section.
fn decode_agents(section: &mut Agents, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &["default_account", "default_model", "persistent"],
        |entries| {
            set_string(
                &mut section.default_account,
                get(entries, "default_account"),
            )?;
            set_string(&mut section.default_model, get(entries, "default_model"))?;
            if let Some(value) = get(entries, "persistent") {
                match value {
                    Json::Null => {}
                    Json::Array(items) => {
                        let mut agents = Vec::with_capacity(items.len());
                        for item in items {
                            let mut agent = PersistentAgent::default();
                            decode_persistent_agent(&mut agent, item)?;
                            agents.push(agent);
                        }
                        section.persistent = agents;
                    }
                    other => {
                        return Err(format!(
                            "cannot unmarshal {} into the persistent agent list",
                            json_type(other)
                        ));
                    }
                }
            }
            Ok(())
        },
    )
}

/// Decodes one `agents.persistent` entry.
fn decode_persistent_agent(agent: &mut PersistentAgent, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &["name", "purpose", "account", "model", "tier"],
        |entries| {
            set_string(&mut agent.name, get(entries, "name"))?;
            set_string(&mut agent.purpose, get(entries, "purpose"))?;
            set_string(&mut agent.account, get(entries, "account"))?;
            set_string(&mut agent.model, get(entries, "model"))?;
            set_string(&mut agent.tier, get(entries, "tier"))?;
            Ok(())
        },
    )
}

/// Looks a key up in an object's entries, exact name first. Go's decoder
/// matches the JSON key against the struct tag case-sensitively first and
/// falls back to a case-insensitive match, so `"Interval"` also fills
/// `interval`.
fn get<'a>(entries: &'a [(String, Json)], key: &str) -> Option<&'a Json> {
    if let Some((_, value)) = entries.iter().find(|(name, _)| name == key) {
        return Some(value);
    }
    entries
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(key))
        .map(|(_, value)| value)
}
