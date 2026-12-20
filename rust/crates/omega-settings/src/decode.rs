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
//!
//! # Type mismatches carry Go's exact wording
//!
//! A value that does not fit its field is reported the way Go's
//! `encoding/json` `UnmarshalTypeError` words it, because the callers
//! (`settings <path>: ...`, `settings overlay: ...`) and the exit code are
//! otherwise identical:
//!
//! ```text
//! json: cannot unmarshal <json kind> into Go struct field Settings.<json path> of type <go type>
//! json: cannot unmarshal <json kind> into Go value of type <go type>
//! ```
//!
//! The first form names the root struct (`Settings`) followed by the JSON
//! field names of every object on the way down — JSON names, never Go type
//! names: `Settings.feed.key_pool.max_failures`, not
//! `Settings.Feed.KeyPool.MaxFailures`. The second form is for a value with
//! no struct context at all (the document itself is not an object). Go
//! also drops the words "Go struct field " when the last path segment is a
//! number, because a number there is an array index or a numeric map key
//! rather than a field name.
//!
//! # Shape of the implementation
//!
//! Each decoder hands [`decode_section`] a [`Site`]: the JSON path from the
//! root `Settings` struct down to the struct it decodes, that struct's Go
//! type name, and the JSON keys it declares. The setters then take the
//! containing section's path and the JSON key of the field they fill, so
//! each call site names its field exactly once. The Go type name comes from
//! the setter itself (`string`, `bool`, `int`, `[]string`,
//! `map[string]string`, ...), except for the integer widths: Go spells
//! `int`, `int32` and `int64` differently in the message and accepts
//! different ranges, so those three have their own helpers.
//!
//! `Duration` and `Size` decode through Go's own unmarshallers, which
//! report `invalid duration ...` / `invalid size ...`; they keep their
//! bespoke messages.

use std::collections::BTreeMap;

use crate::duration::{Duration, Size};
use crate::json::Json;
use crate::settings::*;

/// The error text Go's decoder emits for an unknown field. The loader
/// prefixes it with the file path (`settings <path>: ...`), which the tests
/// assert on.
pub const UNKNOWN_FIELD_ERROR: &str = "json: unknown field";

/// The Go type name of the root `Settings` struct. Go's decoder names the
/// root struct's type in every type error, whatever depth the field sits at,
/// so every path is joined onto this.
const ROOT_STRUCT: &str = "Settings";

/// Where a struct sits in the Go settings tree, and what Go calls it.
///
/// `path` is the JSON field names from the root `Settings` struct down to
/// this struct (never the Go type names), `go_type` is the Go type name Go's
/// decoder reports for a value that does not fit it, and `fields` is the set
/// of JSON keys the struct declares, which is what `DisallowUnknownFields`
/// compares against.
struct Site<'a> {
    path: &'a str,
    go_type: &'a str,
    fields: &'a [&'a str],
}

/// Formats Go's `UnmarshalTypeError` message for a value described by
/// `value` (Go's spelling of the JSON value) that does not fit the Go type
/// `go_type` at `path`.
///
/// Go writes two shapes. With a field context the message is `json: cannot
/// unmarshal <value> into Go struct field Settings.<path> of type <go_type>`;
/// without one (the document itself is not an object) it is `json: cannot
/// unmarshal <value> into Go value of type <go_type>`. When the last path
/// segment is a number — an array index or a numeric map key — Go drops the
/// words "Go struct field ", because a number there is not a field name.
fn type_error(value: &str, go_type: &str, path: Option<&str>) -> String {
    match path {
        Some(path) => {
            let into = if last_segment_is_index(path) {
                ""
            } else {
                "Go struct field "
            };
            format!(
                "json: cannot unmarshal {value} into {into}{ROOT_STRUCT}.{path} of type {go_type}"
            )
        }
        None => format!("json: cannot unmarshal {value} into Go value of type {go_type}"),
    }
}

/// Builds the Go field path of `key` inside the struct at `path`.
fn field_path(path: &str, key: &str) -> String {
    format!("{path}.{key}")
}

/// Reports whether the last dot-separated segment of a field path is a
/// number, which Go reads as an array index or a numeric map key.
fn last_segment_is_index(path: &str) -> bool {
    let last = path.rsplit('.').next().unwrap_or(path);
    !last.is_empty() && last.bytes().all(|byte| byte.is_ascii_digit())
}

/// Decodes a JSON object into `settings`, rejecting unknown fields at every
/// level, exactly like a `json.Decoder` with `DisallowUnknownFields`.
///
/// Go decodes a JSON `null` into a struct by leaving it untouched; the same
/// applies to a document that is not an object at all when the caller
/// passed one that was.
pub fn decode_settings(settings: &mut Settings, document: &Json) -> Result<(), String> {
    let Some(entries) = document.as_object() else {
        // Go decodes a null document into the struct it already has
        // (untouched); anything else has no Go type to fit, which is an
        // error naming the root struct itself.
        return match document {
            Json::Null => Ok(()),
            other => Err(type_error(json_type(other), "settings.Settings", None)),
        };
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
    if let Some(value) = document.get("software") {
        decode_software(&mut settings.software, value)?;
    }
    Ok(())
}

/// Reports whether a top-level key is a section of the Go `Settings` struct.
///
/// `database` and `storage` stay listed after the port removed both
/// sections (this port opens no PostgreSQL and `omega-storage` has zero
/// dependents): an install's file from before the removal must still load,
/// so the keys are recognised and then simply ignored, never reported as
/// unknown fields.
pub fn known_root_field(key: &str) -> bool {
    matches!(
        key,
        "autoservices"
            | "media_fix"
            | "providers"
            | "feed"
            | "logging"
            | "server"
            // Recognised and ignored: the two sections this port removed.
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
            | "software"
    )
}

/// Decodes an object into a section, rejecting the keys it does not declare.
///
/// The field list is the exact set of JSON keys of the Go struct, which is
/// what `DisallowUnknownFields` compares against. `site.path` is handed to
/// the decoder so its setters can name the fields Go's message names.
fn decode_section<'a>(
    value: &Json,
    site: &'a Site<'a>,
    decode: impl FnOnce(&[(String, Json)], &'a str) -> Result<(), String>,
) -> Result<(), String> {
    match value {
        // A JSON null leaves a Go struct field at its current value.
        Json::Null => Ok(()),
        Json::Object(entries) => {
            for (key, _) in entries {
                // Go's `encoding/json` matches a field name case-insensitively, so
                // a hand-edited `"Enabled": false` is the `enabled` field and not an
                // unknown one. This check compared for exact equality, which made
                // `get`'s own case-insensitive fallback unreachable — it could never
                // fire, because the key was refused before any setter ran.
                //
                // A name that matches no field in any case is still unknown, which is
                // what `DisallowUnknownFields` is for.
                if !site
                    .fields
                    .iter()
                    .any(|field| field.eq_ignore_ascii_case(key.as_str()))
                {
                    return Err(format!("{} \"{}\"", UNKNOWN_FIELD_ERROR, key));
                }
            }
            decode(entries, site.path)
        }
        // Go reports the struct's own Go type when a section is not an
        // object at all.
        other => Err(type_error(json_type(other), site.go_type, Some(site.path))),
    }
}

/// Sets a string field from the `key` entry of `entries`.
fn set_string(
    field: &mut String,
    entries: &[(String, Json)],
    path: &str,
    key: &str,
) -> Result<(), String> {
    let Some(value) = get(entries, key) else {
        return Ok(());
    };
    // A JSON null leaves a Go string field at its current value.
    if let Json::Null = value {
        return Ok(());
    }
    let text = value
        .as_str()
        .ok_or_else(|| type_error(json_type(value), "string", Some(&field_path(path, key))))?;
    *field = text.to_string();
    Ok(())
}

/// Sets a bool field from the `key` entry of `entries`.
fn set_bool(
    field: &mut bool,
    entries: &[(String, Json)],
    path: &str,
    key: &str,
) -> Result<(), String> {
    let Some(value) = get(entries, key) else {
        return Ok(());
    };
    if let Json::Null = value {
        return Ok(());
    }
    let flag = value
        .as_bool()
        .ok_or_else(|| type_error(json_type(value), "bool", Some(&field_path(path, key))))?;
    *field = flag;
    Ok(())
}

/// Sets a Go `int` field from the `key` entry of `entries`.
fn set_int(
    field: &mut i64,
    entries: &[(String, Json)],
    path: &str,
    key: &str,
) -> Result<(), String> {
    set_int_as(field, entries, path, key, "int", i64::MIN, i64::MAX)
}

/// Sets a Go `int32` field. Go spells the type name differently in the
/// message and rejects values outside the 32-bit range, so the database's
/// connection counts cannot share `set_int`.
fn set_int32(
    field: &mut i64,
    entries: &[(String, Json)],
    path: &str,
    key: &str,
) -> Result<(), String> {
    set_int_as(
        field,
        entries,
        path,
        key,
        "int32",
        i32::MIN as i64,
        i32::MAX as i64,
    )
}

/// Sets a Go `int64` field, which behaves like an `int` on the 64-bit
/// platforms this port targets but is spelled differently in the message.
fn set_int64(
    field: &mut i64,
    entries: &[(String, Json)],
    path: &str,
    key: &str,
) -> Result<(), String> {
    set_int_as(field, entries, path, key, "int64", i64::MIN, i64::MAX)
}

/// Sets an integer field the way Go's decoder does: the number text must be
/// an integer that fits 64 bits (Go parses it as such before looking at the
/// destination) and then inside `minimum..=maximum`. Both failures carry the
/// literal text — "number 2.5", "number 2147483648" — so this setter builds
/// its message itself rather than naming the bare JSON kind.
fn set_int_as(
    field: &mut i64,
    entries: &[(String, Json)],
    path: &str,
    key: &str,
    go_type: &str,
    minimum: i64,
    maximum: i64,
) -> Result<(), String> {
    let Some(value) = get(entries, key) else {
        return Ok(());
    };
    if let Json::Null = value {
        return Ok(());
    }
    let at = field_path(path, key);
    let Some(number) = value.as_number() else {
        return Err(type_error(json_type(value), go_type, Some(&at)));
    };
    let parsed = number.parse::<i64>();
    if !matches!(parsed, Ok(parsed) if (minimum..=maximum).contains(&parsed)) {
        return Err(type_error(&format!("number {number}"), go_type, Some(&at)));
    }
    *field = parsed.expect("a parsed number satisfies the range above");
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

/// Sets a string-list field from the `key` entry of `entries`.
///
/// Go decodes an element that fails out of the array by naming the element's
/// index (`Settings.media_fix.db_roots.0`), and decodes a null element into
/// the zero value, which is the empty string.
fn set_string_vec(
    field: &mut Vec<String>,
    entries: &[(String, Json)],
    path: &str,
    key: &str,
) -> Result<(), String> {
    let Some(value) = get(entries, key) else {
        return Ok(());
    };
    match value {
        Json::Null => Ok(()),
        Json::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                match item {
                    // A null element leaves Go's string at its zero value.
                    Json::Null => out.push(String::new()),
                    other => {
                        let text = other.as_str().ok_or_else(|| {
                            type_error(
                                json_type(other),
                                "string",
                                Some(&format!("{path}.{key}.{index}")),
                            )
                        })?;
                        out.push(text.to_string());
                    }
                }
            }
            *field = out;
            Ok(())
        }
        other => Err(type_error(
            json_type(other),
            "[]string",
            Some(&field_path(path, key)),
        )),
    }
}

/// Sets a string-map field from the `key` entry of `entries`.
///
/// Go decodes a value that fails out of a map entry by naming the entry's
/// key (`Settings.providers.accounts.A`), and decodes a null value into the
/// zero value.
fn set_string_map(
    field: &mut BTreeMap<String, String>,
    entries: &[(String, Json)],
    path: &str,
    key: &str,
) -> Result<(), String> {
    let Some(value) = get(entries, key) else {
        return Ok(());
    };
    match value {
        Json::Null => Ok(()),
        Json::Object(map) => {
            let mut out = BTreeMap::new();
            for (name, item) in map {
                match item {
                    // A null value leaves Go's string at its zero value.
                    Json::Null => {
                        out.insert(name.clone(), String::new());
                    }
                    other => {
                        let text = other.as_str().ok_or_else(|| {
                            type_error(
                                json_type(other),
                                "string",
                                Some(&format!("{path}.{key}.{name}")),
                            )
                        })?;
                        out.insert(name.clone(), text.to_string());
                    }
                }
            }
            *field = out;
            Ok(())
        }
        other => Err(type_error(
            json_type(other),
            "map[string]string",
            Some(&field_path(path, key)),
        )),
    }
}

/// Sets the `families` array. Go decodes the array as a whole unit, so the
/// existing families are replaced and `applyFamilyDefaults` then backfills
/// the entries that carry no prefix (see load.rs).
///
/// Every entry starts from a zero `Family` on purpose: the backfill anchors
/// on the entry's own prefix, so an entry that carries one must not inherit
/// the fields of whatever family happened to sit at the same index
/// (`merge_overlay_restores_family_identity` pins that invariant).
fn set_families(
    field: &mut Vec<Family>,
    entries: &[(String, Json)],
    path: &str,
    key: &str,
) -> Result<(), String> {
    let Some(value) = get(entries, key) else {
        return Ok(());
    };
    match value {
        Json::Null => Ok(()),
        Json::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let mut family = Family::default();
                decode_family(&mut family, item, &format!("{path}.{key}.{index}"))?;
                out.push(family);
            }
            *field = out;
            Ok(())
        }
        other => Err(type_error(
            json_type(other),
            "[]settings.Family",
            Some(&field_path(path, key)),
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
    decode_section(
        value,
        &Site {
            path: "autoservices",
            go_type: "settings.AutoServices",
            fields: &[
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
            ],
        },
        |entries, path| {
            set_bool(
                &mut section.probing_enabled,
                entries,
                path,
                "probing_enabled",
            )?;
            set_string(&mut section.base_url, entries, path, "base_url")?;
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
            set_int(&mut section.concurrency, entries, path, "concurrency")?;
            set_int(
                &mut section.max_probe_concurrency,
                entries,
                path,
                "max_probe_concurrency",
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
            set_string(&mut section.config_dir, entries, path, "config_dir")?;
            set_string(&mut section.state_dir, entries, path, "state_dir")?;
            if let Some(value) = get(entries, "goose") {
                decode_goose(&mut section.goose, value, &field_path(path, "goose"))?;
            }
            if let Some(value) = get(entries, "zed") {
                decode_client(&mut section.zed, value, &field_path(path, "zed"))?;
            }
            set_duration(
                &mut section.reload_interval,
                get(entries, "reload_interval"),
            )?;
            Ok(())
        },
    )
}

/// Decodes the `autoservices.goose` sub-section.
fn decode_goose(goose: &mut Goose, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.Goose",
            fields: &["config_dir", "provider_name"],
        },
        |entries, path| {
            set_string(&mut goose.config_dir, entries, path, "config_dir")?;
            set_string(&mut goose.provider_name, entries, path, "provider_name")?;
            Ok(())
        },
    )
}

/// Decodes the `autoservices.zed` sub-section (the `Client` struct).
fn decode_client(client: &mut Client, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.Client",
            fields: &["enabled", "path", "base_url", "rotation"],
        },
        |entries, path| {
            set_bool(&mut client.enabled, entries, path, "enabled")?;
            set_string(&mut client.path, entries, path, "path")?;
            set_string(&mut client.base_url, entries, path, "base_url")?;
            set_string(&mut client.rotation, entries, path, "rotation")?;
            Ok(())
        },
    )
}

/// Decodes the `media_fix` section.
fn decode_media_fix(section: &mut MediaFix, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "media_fix",
            go_type: "settings.MediaFix",
            fields: &[
                "sanitize_controls",
                "enabled",
                "keep",
                "threshold",
                "interval",
                "max_db_bytes",
                "max_control_rows_per_sweep",
                "db_roots",
            ],
        },
        |entries, path| {
            set_bool(
                &mut section.sanitize_controls,
                entries,
                path,
                "sanitize_controls",
            )?;
            set_bool(&mut section.enabled, entries, path, "enabled")?;
            set_int(&mut section.keep, entries, path, "keep")?;
            set_int(&mut section.threshold, entries, path, "threshold")?;
            set_duration(&mut section.interval, get(entries, "interval"))?;
            set_size(&mut section.max_db_bytes, get(entries, "max_db_bytes"))?;
            set_int(
                &mut section.max_control_rows_per_sweep,
                entries,
                path,
                "max_control_rows_per_sweep",
            )?;
            set_string_vec(&mut section.db_roots, entries, path, "db_roots")?;
            Ok(())
        },
    )
}

/// Decodes the `providers` section.
fn decode_providers(section: &mut Providers, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "providers",
            go_type: "settings.Providers",
            fields: &[
                "keys_file",
                "max_accounts",
                "models",
                "tier_recheck_interval",
                "accounts",
                "families",
            ],
        },
        |entries, path| {
            set_string(&mut section.keys_file, entries, path, "keys_file")?;
            set_int(&mut section.max_accounts, entries, path, "max_accounts")?;
            set_string(&mut section.models, entries, path, "models")?;
            set_duration(
                &mut section.tier_recheck_interval,
                get(entries, "tier_recheck_interval"),
            )?;
            set_string_map(&mut section.accounts, entries, path, "accounts")?;
            set_families(&mut section.families, entries, path, "families")?;
            Ok(())
        },
    )
}

/// Decodes one `providers.families` entry.
fn decode_family(family: &mut Family, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.Family",
            fields: &[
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
                "free_marker",
                "has_pricing",
                "wire_api",
                "models",
                "free_models_field",
                "api_key_header",
                "extra_headers",
                "auth",
                "health_caveat",
            ],
        },
        |entries, path| {
            set_string(&mut family.prefix, entries, path, "prefix")?;
            set_string(&mut family.display_name, entries, path, "display_name")?;
            set_string(&mut family.key_prefix, entries, path, "key_prefix")?;
            set_string(&mut family.base_url, entries, path, "base_url")?;
            set_string(
                &mut family.client_base_url,
                entries,
                path,
                "client_base_url",
            )?;
            set_bool(&mut family.free_only, entries, path, "free_only")?;
            set_int(
                &mut family.default_max_tokens,
                entries,
                path,
                "default_max_tokens",
            )?;
            set_string(&mut family.primary, entries, path, "primary")?;
            set_string(&mut family.small, entries, path, "small")?;
            set_bool(&mut family.enabled, entries, path, "enabled")?;
            set_string(&mut family.legacy_glob, entries, path, "legacy_glob")?;
            set_bool(&mut family.bare_first_id, entries, path, "bare_first_id")?;
            set_bool(
                &mut family.use_global_base_url,
                entries,
                path,
                "use_global_base_url",
            )?;
            set_string(
                &mut family.reasoning_effort,
                entries,
                path,
                "reasoning_effort",
            )?;
            set_string(&mut family.tier_url, entries, path, "tier_url")?;
            set_bool(&mut family.free_suffix, entries, path, "free_suffix")?;
            set_string(&mut family.free_marker, entries, path, "free_marker")?;
            set_bool(&mut family.has_pricing, entries, path, "has_pricing")?;
            set_string(&mut family.wire_api, entries, path, "wire_api")?;
            set_string(&mut family.models, entries, path, "models")?;
            set_bool(
                &mut family.free_models_field,
                entries,
                path,
                "free_models_field",
            )?;
            set_string(&mut family.api_key_header, entries, path, "api_key_header")?;
            set_string_map(&mut family.extra_headers, entries, path, "extra_headers")?;
            set_string(&mut family.auth, entries, path, "auth")?;
            set_string(&mut family.health_caveat, entries, path, "health_caveat")?;
            Ok(())
        },
    )
}

/// Decodes the `feed` section.
fn decode_feed(section: &mut Feed, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "feed",
            go_type: "settings.Feed",
            fields: &[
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
            ],
        },
        |entries, path| {
            set_bool(&mut section.enabled, entries, path, "enabled")?;
            set_int(&mut section.port, entries, path, "port")?;
            set_string(&mut section.base_url, entries, path, "base_url")?;
            set_string(&mut section.auth_token, entries, path, "auth_token")?;
            set_duration(&mut section.read_timeout, get(entries, "read_timeout"))?;
            set_duration(&mut section.write_timeout, get(entries, "write_timeout"))?;
            set_string_vec(&mut section.cors_origins, entries, path, "cors_origins")?;
            set_int(&mut section.rate_limit_rps, entries, path, "rate_limit_rps")?;
            set_int(&mut section.rate_burst, entries, path, "rate_limit_burst")?;
            set_int(&mut section.max_ips, entries, path, "rate_limit_max_ips")?;
            if let Some(value) = get(entries, "key_pool") {
                decode_key_pool(&mut section.key_pool, value, &field_path(path, "key_pool"))?;
            }
            Ok(())
        },
    )
}

/// Decodes the `feed.key_pool` sub-section.
fn decode_key_pool(pool: &mut KeyPool, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.KeyPool",
            fields: &["cooldown", "max_failures"],
        },
        |entries, path| {
            set_duration(&mut pool.cooldown, get(entries, "cooldown"))?;
            set_int(&mut pool.max_failures, entries, path, "max_failures")?;
            Ok(())
        },
    )
}

/// Decodes the `logging` section.
fn decode_logging(section: &mut Logging, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "logging",
            go_type: "settings.Logging",
            fields: &["level", "output"],
        },
        |entries, path| {
            set_string(&mut section.level, entries, path, "level")?;
            set_string(&mut section.output, entries, path, "output")?;
            Ok(())
        },
    )
}

/// Decodes the `server` section.
fn decode_server(section: &mut Server, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "server",
            go_type: "settings.Server",
            fields: &["host", "port", "read_timeout", "write_timeout"],
        },
        |entries, path| {
            set_string(&mut section.host, entries, path, "host")?;
            set_int(&mut section.port, entries, path, "port")?;
            set_duration(&mut section.read_timeout, get(entries, "read_timeout"))?;
            set_duration(&mut section.write_timeout, get(entries, "write_timeout"))?;
            Ok(())
        },
    )
}

/// Decodes the `nvidia` section.
fn decode_nvidia(section: &mut NVIDIA, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "nvidia",
            go_type: "settings.NVIDIA",
            fields: &["api_key", "base_url", "timeout", "max_retries"],
        },
        |entries, path| {
            set_string(&mut section.api_key, entries, path, "api_key")?;
            set_string(&mut section.base_url, entries, path, "base_url")?;
            set_duration(&mut section.timeout, get(entries, "timeout"))?;
            set_int(&mut section.max_retries, entries, path, "max_retries")?;
            Ok(())
        },
    )
}

/// Decodes the `mcp` section.
fn decode_mcp(section: &mut MCP, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "mcp",
            go_type: "settings.MCP",
            fields: &[
                "name",
                "version",
                "transport",
                "enabled",
                "tool_output_cap",
                "models",
            ],
        },
        |entries, path| {
            set_string(&mut section.name, entries, path, "name")?;
            set_string(&mut section.version, entries, path, "version")?;
            set_string(&mut section.transport, entries, path, "transport")?;
            set_bool(&mut section.enabled, entries, path, "enabled")?;
            set_int(
                &mut section.tool_output_cap,
                entries,
                path,
                "tool_output_cap",
            )?;
            set_string_vec(&mut section.models, entries, path, "models")?;
            Ok(())
        },
    )
}

/// Decodes the `job` section.
fn decode_job(section: &mut Job, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "job",
            go_type: "settings.Job",
            fields: &[
                "worker_count",
                "queue_size",
                "max_retries",
                "retry_delay",
                "timeout",
                "concurrency_limit",
            ],
        },
        |entries, path| {
            set_int(&mut section.worker_count, entries, path, "worker_count")?;
            set_int(&mut section.queue_size, entries, path, "queue_size")?;
            set_int(&mut section.max_retries, entries, path, "max_retries")?;
            set_duration(&mut section.retry_delay, get(entries, "retry_delay"))?;
            set_duration(&mut section.timeout, get(entries, "timeout"))?;
            set_int(
                &mut section.concurrency_limit,
                entries,
                path,
                "concurrency_limit",
            )?;
            Ok(())
        },
    )
}

/// Decodes the `update` section.
fn decode_update(section: &mut Update, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "update",
            go_type: "settings.Update",
            fields: &[
                "enabled",
                "manifest_url",
                "check_interval",
                "auto_apply",
                "allow_prerelease",
                "require_checksum",
                "public_key",
            ],
        },
        |entries, path| {
            set_bool(&mut section.enabled, entries, path, "enabled")?;
            set_string(&mut section.manifest_url, entries, path, "manifest_url")?;
            set_duration(&mut section.check_interval, get(entries, "check_interval"))?;
            set_bool(&mut section.auto_apply, entries, path, "auto_apply")?;
            set_bool(
                &mut section.allow_prerelease,
                entries,
                path,
                "allow_prerelease",
            )?;
            set_bool(
                &mut section.require_checksum,
                entries,
                path,
                "require_checksum",
            )?;
            set_string(&mut section.public_key, entries, path, "public_key")?;
            Ok(())
        },
    )
}

/// Decodes the `bridge` section.
fn decode_bridge(section: &mut Bridge, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "bridge",
            go_type: "settings.Bridge",
            fields: &[
                "enabled",
                "bind",
                "port",
                "auth_token",
                "allow_anonymous",
                "rotation",
                "cooldown",
                "call_timeout",
                "header_timeout",
                "warmup_budget",
                "overload_bench",
                "throttle_gate",
                "limit_queue",
                "limit_queue_capacity",
                "limit_queue_retries",
                "accept_poll",
                "max_connections",
                "read_timeout",
                "write_timeout",
                "roster_ttl",
                "models_timeout",
                "models",
                "mcp",
            ],
        },
        |entries, path| {
            set_bool(&mut section.enabled, entries, path, "enabled")?;
            set_string(&mut section.bind, entries, path, "bind")?;
            set_int(&mut section.port, entries, path, "port")?;
            set_string(&mut section.auth_token, entries, path, "auth_token")?;
            set_bool(
                &mut section.allow_anonymous,
                entries,
                path,
                "allow_anonymous",
            )?;
            set_string(&mut section.rotation, entries, path, "rotation")?;
            set_duration(&mut section.cooldown, get(entries, "cooldown"))?;
            set_duration(&mut section.call_timeout, get(entries, "call_timeout"))?;
            set_duration(&mut section.header_timeout, get(entries, "header_timeout"))?;
            set_duration(&mut section.warmup_budget, get(entries, "warmup_budget"))?;
            set_duration(&mut section.overload_bench, get(entries, "overload_bench"))?;
            set_duration(&mut section.throttle_gate, get(entries, "throttle_gate"))?;
            set_duration(&mut section.limit_queue, get(entries, "limit_queue"))?;
            set_int(
                &mut section.limit_queue_capacity,
                entries,
                path,
                "limit_queue_capacity",
            )?;
            set_int(
                &mut section.limit_queue_retries,
                entries,
                path,
                "limit_queue_retries",
            )?;
            set_duration(&mut section.accept_poll, get(entries, "accept_poll"))?;
            set_int(
                &mut section.max_connections,
                entries,
                path,
                "max_connections",
            )?;
            set_duration(&mut section.read_timeout, get(entries, "read_timeout"))?;
            set_duration(&mut section.write_timeout, get(entries, "write_timeout"))?;
            set_duration(&mut section.roster_ttl, get(entries, "roster_ttl"))?;
            set_duration(&mut section.models_timeout, get(entries, "models_timeout"))?;
            set_string(&mut section.models, entries, path, "models")?;
            if let Some(value) = get(entries, "mcp") {
                decode_mcp_bridge(&mut section.mcp, value, &field_path(path, "mcp"))?;
            }
            Ok(())
        },
    )
}

/// Decodes the `bridge.mcp` sub-section.
fn decode_mcp_bridge(bridge: &mut MCPBridge, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.MCPBridge",
            fields: &["enabled", "transport"],
        },
        |entries, path| {
            set_bool(&mut bridge.enabled, entries, path, "enabled")?;
            set_string(&mut bridge.transport, entries, path, "transport")?;
            Ok(())
        },
    )
}

/// Decodes the `limits` section.
fn decode_limits(section: &mut Limits, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "limits",
            go_type: "settings.Limits",
            fields: &[
                "enabled",
                "monitor_interval",
                "model_cooldown",
                "account_cooldown",
                "honor_retry_after",
                "drop_limited_models",
            ],
        },
        |entries, path| {
            set_bool(&mut section.enabled, entries, path, "enabled")?;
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
                entries,
                path,
                "honor_retry_after",
            )?;
            set_bool(
                &mut section.drop_limited_models,
                entries,
                path,
                "drop_limited_models",
            )?;
            Ok(())
        },
    )
}

/// Decodes the `memory` section.
fn decode_memory(section: &mut Memory, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "memory",
            go_type: "settings.Memory",
            fields: &["enabled", "dir", "redact", "compaction"],
        },
        |entries, path| {
            set_bool(&mut section.enabled, entries, path, "enabled")?;
            set_string(&mut section.dir, entries, path, "dir")?;
            set_bool(&mut section.redact, entries, path, "redact")?;
            if let Some(value) = get(entries, "compaction") {
                decode_memory_compaction(
                    &mut section.compaction,
                    value,
                    &field_path(path, "compaction"),
                )?;
            }
            Ok(())
        },
    )
}

/// Decodes the `memory.compaction` sub-section.
fn decode_memory_compaction(
    compaction: &mut MemoryCompaction,
    value: &Json,
    path: &str,
) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.MemoryCompaction",
            fields: &[
                "after_turns",
                "token_budget_pct",
                "token_budget_tokens",
                "keep_turns",
                "tool_output_cap_bytes",
                "strategy",
                "model",
            ],
        },
        |entries, path| {
            set_int(&mut compaction.after_turns, entries, path, "after_turns")?;
            set_int(
                &mut compaction.token_budget_pct,
                entries,
                path,
                "token_budget_pct",
            )?;
            set_int(
                &mut compaction.token_budget_tokens,
                entries,
                path,
                "token_budget_tokens",
            )?;
            set_int(&mut compaction.keep_turns, entries, path, "keep_turns")?;
            set_int64(
                &mut compaction.tool_output_cap_bytes,
                entries,
                path,
                "tool_output_cap_bytes",
            )?;
            set_string(&mut compaction.strategy, entries, path, "strategy")?;
            set_string(&mut compaction.model, entries, path, "model")?;
            Ok(())
        },
    )
}

/// Decodes the `clients` section.
fn decode_clients(section: &mut Clients, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "clients",
            go_type: "settings.Clients",
            fields: &[
                "crush",
                "codex",
                "hermes",
                "antigravity",
                "goose",
                "claude",
                "deepai_code",
            ],
        },
        |entries, path| {
            if let Some(value) = get(entries, "crush") {
                decode_crush_target(&mut section.crush, value, &field_path(path, "crush"))?;
            }
            if let Some(value) = get(entries, "codex") {
                decode_codex_target(&mut section.codex, value, &field_path(path, "codex"))?;
            }
            if let Some(value) = get(entries, "hermes") {
                decode_hermes_target(&mut section.hermes, value, &field_path(path, "hermes"))?;
            }
            if let Some(value) = get(entries, "antigravity") {
                decode_antigravity_target(
                    &mut section.antigravity,
                    value,
                    &field_path(path, "antigravity"),
                )?;
            }
            if let Some(value) = get(entries, "goose") {
                decode_goose_target(&mut section.goose, value, &field_path(path, "goose"))?;
            }
            if let Some(value) = get(entries, "claude") {
                decode_claude_target(&mut section.claude, value, &field_path(path, "claude"))?;
            }
            if let Some(value) = get(entries, "deepai_code") {
                decode_deepai_code_target(
                    &mut section.deepai_code,
                    value,
                    &field_path(path, "deepai_code"),
                )?;
            }
            Ok(())
        },
    )
}

/// Decodes the `clients.crush` sub-section.
fn decode_crush_target(target: &mut CrushTarget, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.CrushTarget",
            fields: &[
                "enabled",
                "path",
                "request_timeout",
                "only_if_installed",
                "rotation",
            ],
        },
        |entries, path| {
            set_bool(&mut target.enabled, entries, path, "enabled")?;
            set_string(&mut target.path, entries, path, "path")?;
            set_duration(&mut target.request_timeout, get(entries, "request_timeout"))?;
            set_bool(
                &mut target.only_if_installed,
                entries,
                path,
                "only_if_installed",
            )?;
            set_string(&mut target.rotation, entries, path, "rotation")?;
            Ok(())
        },
    )
}

/// Decodes the `clients.codex` sub-section.
fn decode_codex_target(target: &mut CodexTarget, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.CodexTarget",
            fields: &[
                "enabled",
                "path",
                "chatgpt_accounts",
                "base_url",
                "reasoning_effort",
                "model",
                "only_if_installed",
                "rotation",
            ],
        },
        |entries, path| {
            set_bool(&mut target.enabled, entries, path, "enabled")?;
            set_string(&mut target.path, entries, path, "path")?;
            set_string_vec(
                &mut target.chatgpt_accounts,
                entries,
                path,
                "chatgpt_accounts",
            )?;
            set_string(&mut target.base_url, entries, path, "base_url")?;
            set_string(
                &mut target.reasoning_effort,
                entries,
                path,
                "reasoning_effort",
            )?;
            set_string(&mut target.model, entries, path, "model")?;
            set_bool(
                &mut target.only_if_installed,
                entries,
                path,
                "only_if_installed",
            )?;
            set_string(&mut target.rotation, entries, path, "rotation")?;
            Ok(())
        },
    )
}

/// Decodes the `clients.hermes` sub-section.
fn decode_hermes_target(target: &mut HermesTarget, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.HermesTarget",
            fields: &[
                "enabled",
                "path",
                "env_path",
                "model",
                "only_if_installed",
                "rotation",
            ],
        },
        |entries, path| {
            set_bool(&mut target.enabled, entries, path, "enabled")?;
            set_string(&mut target.path, entries, path, "path")?;
            set_string(&mut target.env_path, entries, path, "env_path")?;
            set_string(&mut target.model, entries, path, "model")?;
            set_bool(
                &mut target.only_if_installed,
                entries,
                path,
                "only_if_installed",
            )?;
            set_string(&mut target.rotation, entries, path, "rotation")?;
            Ok(())
        },
    )
}

/// Decodes the `clients.antigravity` sub-section.
fn decode_antigravity_target(
    target: &mut AntigravityTarget,
    value: &Json,
    path: &str,
) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.AntigravityTarget",
            fields: &[
                "enabled",
                "path",
                "gemini_base_url",
                "settings_path",
                "model",
                "only_if_installed",
                "rotation",
            ],
        },
        |entries, path| {
            set_bool(&mut target.enabled, entries, path, "enabled")?;
            set_string(&mut target.path, entries, path, "path")?;
            set_string(
                &mut target.gemini_base_url,
                entries,
                path,
                "gemini_base_url",
            )?;
            set_string(&mut target.settings_path, entries, path, "settings_path")?;
            set_string(&mut target.model, entries, path, "model")?;
            set_bool(
                &mut target.only_if_installed,
                entries,
                path,
                "only_if_installed",
            )?;
            set_string(&mut target.rotation, entries, path, "rotation")?;
            Ok(())
        },
    )
}

/// Decodes the `clients.goose` sub-section.
fn decode_goose_target(target: &mut GooseTarget, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.GooseTarget",
            fields: &["enabled", "dir", "only_if_installed", "rotation"],
        },
        |entries, path| {
            set_bool(&mut target.enabled, entries, path, "enabled")?;
            set_string(&mut target.dir, entries, path, "dir")?;
            set_bool(
                &mut target.only_if_installed,
                entries,
                path,
                "only_if_installed",
            )?;
            set_string(&mut target.rotation, entries, path, "rotation")?;
            Ok(())
        },
    )
}

/// Decodes the `clients.claude` sub-section.
fn decode_claude_target(target: &mut ClaudeTarget, value: &Json, path: &str) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.ClaudeTarget",
            fields: &["enabled", "path", "base_url", "mcp", "only_if_installed"],
        },
        |entries, path| {
            set_bool(&mut target.enabled, entries, path, "enabled")?;
            set_string(&mut target.path, entries, path, "path")?;
            set_string(&mut target.base_url, entries, path, "base_url")?;
            set_bool(&mut target.mcp, entries, path, "mcp")?;
            set_bool(
                &mut target.only_if_installed,
                entries,
                path,
                "only_if_installed",
            )?;
            Ok(())
        },
    )
}

/// Decodes the `clients.deepai_code` sub-section.
fn decode_deepai_code_target(
    target: &mut DeepAICodeTarget,
    value: &Json,
    path: &str,
) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.DeepAICodeTarget",
            fields: &["enabled", "path", "rotation"],
        },
        |entries, path| {
            set_bool(&mut target.enabled, entries, path, "enabled")?;
            set_string(&mut target.path, entries, path, "path")?;
            set_string(&mut target.rotation, entries, path, "rotation")?;
            Ok(())
        },
    )
}

/// Decodes the `agents` section.
fn decode_agents(section: &mut Agents, value: &Json) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path: "agents",
            go_type: "settings.Agents",
            fields: &["default_account", "default_model", "persistent"],
        },
        |entries, path| {
            set_string(
                &mut section.default_account,
                entries,
                path,
                "default_account",
            )?;
            set_string(&mut section.default_model, entries, path, "default_model")?;
            if let Some(value) = get(entries, "persistent") {
                match value {
                    Json::Null => {}
                    Json::Array(items) => {
                        let mut agents = Vec::with_capacity(items.len());
                        for (index, item) in items.iter().enumerate() {
                            // Go decodes each element onto the slice it
                            // already has, so a null element keeps the agent
                            // that is already there.
                            let mut agent =
                                section.persistent.get(index).cloned().unwrap_or_default();
                            decode_persistent_agent(
                                &mut agent,
                                item,
                                &format!("{path}.persistent.{index}"),
                            )?;
                            agents.push(agent);
                        }
                        section.persistent = agents;
                    }
                    other => {
                        return Err(type_error(
                            json_type(other),
                            "[]settings.PersistentAgent",
                            Some(&field_path(path, "persistent")),
                        ));
                    }
                }
            }
            Ok(())
        },
    )
}

/// Decodes one `agents.persistent` entry.
fn decode_persistent_agent(
    agent: &mut PersistentAgent,
    value: &Json,
    path: &str,
) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.PersistentAgent",
            fields: &["name", "purpose", "account", "model", "tier"],
        },
        |entries, path| {
            set_string(&mut agent.name, entries, path, "name")?;
            set_string(&mut agent.purpose, entries, path, "purpose")?;
            set_string(&mut agent.account, entries, path, "account")?;
            set_string(&mut agent.model, entries, path, "model")?;
            set_string(&mut agent.tier, entries, path, "tier")?;
            Ok(())
        },
    )
}

/// Sets the `software` array: the researched software inventory the client
/// writers read (AGENTS.md rule 44 and rule 50).
///
/// Like `providers.families` this is data, so a new client is a new entry
/// and never a new decode arm. Every entry starts from a zero
/// `SoftwareTarget`: an entry that carries no `slug` must not inherit the
/// fields of whatever entry happened to sit at the same index.
fn decode_software(field: &mut Vec<SoftwareTarget>, value: &Json) -> Result<(), String> {
    match value {
        Json::Null => Ok(()),
        Json::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                let mut target = SoftwareTarget::default();
                decode_software_target(&mut target, item, &format!("software.{index}"))?;
                out.push(target);
            }
            *field = out;
            Ok(())
        }
        other => Err(type_error(
            json_type(other),
            "[]settings.SoftwareTarget",
            Some("software"),
        )),
    }
}

/// Decodes one `software` entry.
fn decode_software_target(
    target: &mut SoftwareTarget,
    value: &Json,
    path: &str,
) -> Result<(), String> {
    decode_section(
        value,
        &Site {
            path,
            go_type: "settings.SoftwareTarget",
            fields: &[
                "slug",
                "name",
                "enabled",
                "config_path_linux",
                "config_path_darwin",
                "config_path_windows",
                "format",
                "mcp_key",
                "mcp_verdict",
                "file_installable",
                "transports",
                "project_path",
                "only_if_installed",
                "rotation",
                "notes",
            ],
        },
        |entries, path| {
            set_string(&mut target.slug, entries, path, "slug")?;
            set_string(&mut target.name, entries, path, "name")?;
            set_bool(&mut target.enabled, entries, path, "enabled")?;
            set_string(
                &mut target.config_path_linux,
                entries,
                path,
                "config_path_linux",
            )?;
            set_string(
                &mut target.config_path_darwin,
                entries,
                path,
                "config_path_darwin",
            )?;
            set_string(
                &mut target.config_path_windows,
                entries,
                path,
                "config_path_windows",
            )?;
            set_string(&mut target.format, entries, path, "format")?;
            set_string(&mut target.mcp_key, entries, path, "mcp_key")?;
            set_string(&mut target.mcp_verdict, entries, path, "mcp_verdict")?;
            set_bool(
                &mut target.file_installable,
                entries,
                path,
                "file_installable",
            )?;
            set_string_vec(&mut target.transports, entries, path, "transports")?;
            set_string(&mut target.project_path, entries, path, "project_path")?;
            set_bool(
                &mut target.only_if_installed,
                entries,
                path,
                "only_if_installed",
            )?;
            set_string(&mut target.rotation, entries, path, "rotation")?;
            set_string(&mut target.notes, entries, path, "notes")?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::defaults;
    use crate::json;

    /// A settings file that still carries the `database` and `storage`
    /// sections loads without error: removing a section must not break an
    /// existing file. The sections are recognised — they stay in
    /// `known_root_field` — and then ignored, never decoded. The key
    /// `driver` is the proof of "ignored": it was never a key of either Go
    /// struct, so a decoder that still walked the section would refuse the
    /// file with `json: unknown field "driver"`, and the `ssl_mode` the old
    /// Go tree carried would still be type-checked. Restoring
    /// `decode_database`/`decode_storage` (and their call sites) fails
    /// this test.
    #[test]
    fn a_file_carrying_the_removed_sections_loads_and_ignores_them() {
        let document = json::parse(
            br#"{
              "database": {"driver": "postgres", "host": "db.example"},
              "storage": {"secret_key": "s3-secret"}
            }"#,
        )
        .expect("the document must parse");

        let expected = defaults("/home/test");
        let mut settings = defaults("/home/test");
        decode_settings(&mut settings, &document)
            .expect("a file carrying the removed sections must still load");

        // Ignored, not decoded: the tree is exactly the defaults.
        assert_eq!(settings, expected);
        // The keys stay recognised, so no loader reports an unknown field.
        assert!(known_root_field("database"));
        assert!(known_root_field("storage"));
    }
}
