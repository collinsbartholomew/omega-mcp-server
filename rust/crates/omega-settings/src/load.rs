//! Builds the effective settings: defaults, then the file (when present),
//! then environment overrides, then normalization and validation.
//!
//! Ported from `omega/internal/settings/load.go` (`Load`, `rawFileMap`,
//! `deprecatedSections`, `stripDeprecatedSections`, `applyFamilyDefaults`,
//! `normalize`, `Save`, `WriteDefaults`).
//!
//! The decoder rejects unknown fields so a typo in the file fails loudly
//! instead of being silently ignored; see `decode.rs` for that behaviour.

use std::fs;
use std::path::Path;

use crate::decode::decode_settings;
use crate::defaults::{default_settings, defaults, defaults_for};
use crate::duration::Duration;
use crate::home::resolve_home;
use crate::json::{self, Json};
use crate::settings::{Family, Settings};

/// The error text the loader puts in front of a decode failure.
const LOAD_PREFIX: &str = "settings";

/// Loads the effective settings for a file path and an environment lookup.
///
/// Ported from `omega/internal/settings/load.go` (`Load`).
pub fn load(path: &str, lookup: &dyn Fn(&str) -> String) -> Result<Settings, String> {
    let home = resolve_home(lookup)?;
    let path = if path.is_empty() {
        crate::paths::settings_path(lookup)
    } else {
        path.to_string()
    };
    let mut current = defaults_for(&home, lookup);

    let data = match fs::read(&path) {
        Ok(data) => data,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(format!("read settings {}: {}", path, error)),
    };
    let data = strip_deprecated_sections(&data);
    if !data.is_empty() {
        let document =
            json::parse(&data).map_err(|error| format!("{} {}: {}", LOAD_PREFIX, path, error))?;
        decode_settings(&mut current, &document)
            .map_err(|error| format!("{} {}: {}", LOAD_PREFIX, path, error))?;
    }

    apply_family_defaults(&mut current, raw_file_map(&data));
    crate::env::apply_env(&mut current, lookup)?;
    normalize(&mut current);
    if let Some(problems) = current.validate() {
        return Err(problems);
    }
    Ok(current)
}

/// Parses the file as generic JSON so a family entry that omits a newer
/// capability key can be backfilled from defaults (arrays decode as a whole
/// unit, so absent fields would otherwise fall back to zero values).
///
/// Ported from `omega/internal/settings/load.go` (`rawFileMap`).
fn raw_file_map(data: &[u8]) -> Option<Json> {
    if data.is_empty() {
        return None;
    }
    json::parse(data).ok()
}

/// The sections removed from the schema. A settings file written before
/// their removal still loads: the key is dropped here instead of failing the
/// strict decode, because a daemon that cannot read its own settings file
/// cannot start at all.
///
/// Ported from `omega/internal/settings/load.go` (`deprecatedSections`).
const DEPRECATED_SECTIONS: &[(&str, &str)] = &[("autoservices", "deepai"), ("clients", "deepai")];

/// Removes the deprecated sections from a raw document, returning the
/// rewritten bytes. A document that does not parse is returned unchanged so
/// the strict decoder reports the real problem.
///
/// Ported from `omega/internal/settings/load.go` (`stripDeprecatedSections`).
fn strip_deprecated_sections(data: &[u8]) -> Vec<u8> {
    if data.is_empty() {
        return data.to_vec();
    }
    let Ok(mut document) = json::parse(data) else {
        return data.to_vec(); // the strict decoder reports the real problem
    };
    let mut changed = false;
    for (parent, key) in DEPRECATED_SECTIONS {
        let Json::Object(entries) = &mut document else {
            continue;
        };
        let Some(parent_value) = entries
            .iter_mut()
            .find(|(name, _)| name == parent)
            .map(|(_, value)| value)
        else {
            continue;
        };
        let Json::Object(parent_entries) = parent_value else {
            continue;
        };
        let had_key = parent_entries.iter().any(|(name, _)| name == key);
        if had_key {
            parent_entries.retain(|(name, _)| name != key);
            changed = true;
        }
    }
    if !changed {
        return data.to_vec();
    }
    // The re-marshal keeps the document valid for the strict decode below.
    json::marshal_compact(&document).into_bytes()
}

/// Rebuilds every family in the file from the default for the SAME PREFIX,
/// not the same index. JSON decodes a file array into the defaults slice
/// positionally, so a reordered or partial list would inherit a different
/// family's base_url and silently send that family's API keys to a host they
/// were never configured for. Fields the file sets win, including explicit
/// false/0, and the file's ordering is preserved.
///
/// Ported from `omega/internal/settings/load.go` (`applyFamilyDefaults`).
fn apply_family_defaults(settings: &mut Settings, document: Option<Json>) {
    let Some(document) = document else {
        return;
    };
    let Some(providers) = document.get("providers") else {
        return;
    };
    let Some(families_raw) = providers.get("families").and_then(|value| match value {
        Json::Array(items) => Some(items),
        _ => None,
    }) else {
        return;
    };
    if families_raw.is_empty() {
        return;
    }
    let defaults = default_settings().unwrap_or_else(|_| defaults(""));
    let mut by_prefix: std::collections::BTreeMap<String, Family> =
        std::collections::BTreeMap::new();
    for family in &defaults.providers.families {
        by_prefix.insert(normalized_prefix(&family.prefix), family.clone());
    }
    let mut decoded_by_prefix: std::collections::BTreeMap<String, Family> =
        std::collections::BTreeMap::new();
    for family in &settings.providers.families {
        decoded_by_prefix.insert(normalized_prefix(&family.prefix), family.clone());
    }
    let mut resolved: Vec<Family> = Vec::with_capacity(families_raw.len());
    for entry in families_raw {
        let prefix = entry
            .get("prefix")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        let key = normalized_prefix(prefix);
        let Some(mut family) = by_prefix.get(&key).cloned() else {
            // A user-defined family keeps exactly what the strict decode read.
            if let Some(decoded) = decoded_by_prefix.get(&key) {
                resolved.push(decoded.clone());
            }
            continue;
        };
        let set_string = |field: &mut String, name: &str| {
            if let Some(value) = entry.get(name).and_then(|value| value.as_str()) {
                *field = value.to_string();
            }
        };
        let set_bool = |field: &mut bool, name: &str| {
            if let Some(value) = entry.get(name).and_then(|value| value.as_bool()) {
                *field = value;
            }
        };
        let set_int = |field: &mut i64, name: &str| {
            if let Some(value) = entry.get(name).and_then(|value| value.as_f64()) {
                *field = value as i64;
            }
        };
        set_string(&mut family.prefix, "prefix");
        set_string(&mut family.display_name, "display_name");
        set_string(&mut family.key_prefix, "key_prefix");
        set_string(&mut family.base_url, "base_url");
        set_string(&mut family.client_base_url, "client_base_url");
        set_string(&mut family.primary, "primary");
        set_string(&mut family.small, "small");
        set_string(&mut family.legacy_glob, "legacy_glob");
        set_string(&mut family.reasoning_effort, "reasoning_effort");
        set_string(&mut family.tier_url, "tier_url");
        set_string(&mut family.wire_api, "wire_api");
        set_bool(&mut family.free_only, "free_only");
        set_bool(&mut family.enabled, "enabled");
        set_bool(&mut family.bare_first_id, "bare_first_id");
        set_bool(&mut family.use_global_base_url, "use_global_base_url");
        set_bool(&mut family.free_suffix, "free_suffix");
        set_bool(&mut family.has_pricing, "has_pricing");
        set_bool(&mut family.free_models_field, "free_models_field");
        set_int(&mut family.default_max_tokens, "default_max_tokens");
        resolved.push(family);
    }
    if !resolved.is_empty() {
        settings.providers.families = resolved;
    }
}

/// Lowercases and trims a family prefix, which is the anchor key both
/// `applyFamilyDefaults` and `restoreFamilyIdentity` use.
///
/// Ported from `omega/internal/settings/load.go`
/// (`strings.ToLower(strings.TrimSpace(prefix))`).
pub fn normalized_prefix(prefix: &str) -> String {
    prefix.trim().to_lowercase()
}

/// Clamps values a healthy daemon needs. It never fails: an operator who
/// writes a silly value gets a working daemon with the closest sane value,
/// and `validate` rejects the values that must be errors instead.
///
/// Ported from `omega/internal/settings/load.go` (`normalize`).
pub fn normalize(settings: &mut Settings) {
    let clamp_interval = |field: &mut Duration, minimum: i64| {
        if field.0 < minimum {
            *field = Duration(minimum);
        }
    };
    let clamp_range = |field: &mut i64, minimum: i64, maximum: i64| {
        if *field < minimum {
            *field = minimum;
        }
        if *field > maximum {
            *field = maximum;
        }
    };
    clamp_interval(&mut settings.auto_services.interval, 30 * 1_000_000_000);
    clamp_interval(
        &mut settings.auto_services.model_list_refresh_interval,
        10 * 1_000_000_000,
    );
    clamp_interval(
        &mut settings.auto_services.probe_timeout,
        30 * 1_000_000_000,
    );
    clamp_interval(
        &mut settings.auto_services.provider_timeout,
        30 * 1_000_000_000,
    );
    clamp_interval(
        &mut settings.auto_services.full_rerun_interval,
        60 * 60 * 1_000_000_000,
    );
    clamp_interval(
        &mut settings.auto_services.models_timeout,
        5 * 1_000_000_000,
    );
    clamp_interval(
        &mut settings.auto_services.healthy_recheck_interval,
        60 * 1_000_000_000,
    );
    clamp_interval(
        &mut settings.auto_services.media_recheck_interval,
        10 * 60 * 1_000_000_000,
    );
    clamp_interval(&mut settings.auto_services.overload_cooldown, 0);
    clamp_interval(
        &mut settings.providers.tier_recheck_interval,
        60 * 1_000_000_000,
    );
    clamp_interval(&mut settings.limits.monitor_interval, 60 * 1_000_000_000);
    clamp_interval(&mut settings.limits.model_cooldown, 60 * 1_000_000_000);
    clamp_interval(&mut settings.limits.account_cooldown, 60 * 1_000_000_000);
    clamp_interval(&mut settings.feed.read_timeout, 5 * 1_000_000_000);
    clamp_interval(&mut settings.feed.write_timeout, 5 * 1_000_000_000);
    clamp_interval(&mut settings.media_fix.interval, 10 * 1_000_000_000);
    clamp_interval(&mut settings.update.check_interval, 10 * 60 * 1_000_000_000);
    clamp_interval(&mut settings.bridge.cooldown, 1_000_000_000);

    clamp_range(&mut settings.auto_services.concurrency, 1, 64);
    clamp_range(&mut settings.auto_services.max_probe_concurrency, 1, 64);
    clamp_range(&mut settings.feed.rate_limit_rps, 1, 100000);
    if settings.media_fix.keep < 0 {
        settings.media_fix.keep = 0;
    }
    if settings.media_fix.threshold < 1 {
        settings.media_fix.threshold = 1;
    }
}

/// Writes a settings document to disk with 0600 permissions, creating the
/// parent directory (0700) when needed. `omega-auto-services config init`
/// uses it to materialise a complete, editable settings file.
///
/// Ported from `omega/internal/settings/load.go` (`Save`).
pub fn save(path: &str, document: &Settings) -> Result<(), String> {
    let parent = Path::new(path)
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default();
    fs::create_dir_all(&parent).map_err(|error| format!("{}: {}", parent, error))?;
    let mut data = json::marshal_indent(&document.to_json()).into_bytes();
    data.push(b'\n');
    write_file_atomic(path, &data)?;
    set_mode(path, 0o600)
}

/// Writes the complete default document, the way `config init` and
/// `config reset-defaults` do.
///
/// Ported from `omega/internal/settings/load.go` (`WriteDefaults`).
pub fn write_defaults(path: &str) -> Result<(), String> {
    let home = resolve_home(&|key: &str| std::env::var(key).unwrap_or_default())?;
    save(
        path,
        &defaults_for(&home, &|key: &str| std::env::var(key).unwrap_or_default()),
    )
}

/// Writes data to path through a temporary file in the same directory and
/// replaces the destination atomically.
///
/// Ported from `omega/internal/settings/overlay.go` (`writeFileAtomic`).
pub fn write_file_atomic(path: &str, data: &[u8]) -> Result<(), String> {
    let parent = Path::new(path)
        .parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default();
    fs::create_dir_all(&parent).map_err(|error| format!("{}: {}", parent, error))?;
    let temporary = temporary_path(&parent);
    if let Err(error) = fs::write(&temporary, data) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("{temporary}: {error}"));
    }
    set_mode(&temporary, 0o600)?;
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(format!("{path}: {error}"));
    }
    let _ = fs::remove_file(&temporary);
    Ok(())
}

/// Builds the name of the temporary file next to the destination, using the
/// `.settings-` prefix the Go implementation uses.
fn temporary_path(parent: &str) -> String {
    let unique = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    crate::paths::join(&[parent, &format!(".settings-{}-{}", unique, nanos)])
}

/// Applies a file mode, ignoring the platforms that do not support it.
fn set_mode(path: &str, mode: u32) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let permissions = fs::Permissions::from_mode(mode);
        fs::set_permissions(path, permissions).map_err(|error| format!("{}: {}", path, error))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::duration::{Duration, Size};
    use crate::testutil::{lookup_from, temp_dir};

    fn home_lookup(home: &std::path::Path) -> impl Fn(&str) -> String {
        let home = home.to_str().expect("utf8 home").to_string();
        lookup_from(&[("HOME", home.as_str())])
    }

    fn write_file(dir: &std::path::Path, name: &str, body: &str) -> String {
        let path = dir.join(name);
        std::fs::write(&path, body).expect("write settings file");
        path.to_str().expect("utf8 path").to_string()
    }

    fn load_with_file(dir: &std::path::Path, body: &str) -> Result<Settings, String> {
        let path = write_file(dir, "settings.json", body);
        load(&path, &home_lookup(dir))
    }

    #[test]
    fn load_uses_defaults_when_file_missing() {
        let dir = temp_dir("load-defaults");
        let lookup = home_lookup(&dir);
        let path = dir
            .join("does-not-exist.json")
            .to_str()
            .expect("path")
            .to_string();
        let loaded = load(&path, &lookup).expect("load");
        assert_eq!(
            loaded.auto_services.interval,
            Duration(10 * 60 * 1_000_000_000)
        );
        assert_eq!(loaded.auto_services.concurrency, 3);
        assert!(loaded.auto_services.probing_enabled);
        assert_eq!(loaded.providers.families.len(), 4);
        assert_eq!(loaded.media_fix.threshold, 2);
        assert!(loaded.media_fix.enabled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_overrides_defaults_and_rejects_unknown_fields() {
        let dir = temp_dir("load-override");
        let loaded = load_with_file(
            &dir,
            r#"{"autoservices":{"interval":"5m","concurrency":8},"media_fix":{"threshold":5}}"#,
        )
        .expect("load");
        assert_eq!(
            loaded.auto_services.interval,
            Duration(5 * 60 * 1_000_000_000)
        );
        assert_eq!(loaded.auto_services.concurrency, 8);
        assert_eq!(loaded.media_fix.threshold, 5);
        assert_eq!(loaded.media_fix.keep, 1);

        let path = write_file(
            &dir,
            "settings.json",
            r#"{"autoservices":{"intervall":"5m"}}"#,
        );
        let error = load(&path, &home_lookup(&dir)).expect_err("typo must be rejected");
        assert!(error.contains("unknown field"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duration_and_size_json() {
        let dir = temp_dir("load-duration-json");
        let loaded = load_with_file(
            &dir,
            r#"{"nvidia":{"timeout":"1h30m"},"media_fix":{"max_db_bytes":"512M"}}"#,
        )
        .expect("load");
        assert_eq!(loaded.nvidia.timeout, Duration(90 * 60 * 1_000_000_000));
        assert_eq!(loaded.media_fix.max_db_bytes, Size(512 << 20));

        // A bare number means seconds for a duration...
        let loaded = load_with_file(&dir, r#"{"nvidia":{"timeout":600}}"#).expect("load");
        assert_eq!(loaded.nvidia.timeout, Duration(10 * 60 * 1_000_000_000));
        // ...and bytes for a size, pinned so the asymmetry stays intentional.
        let loaded = load_with_file(&dir, r#"{"media_fix":{"max_db_bytes":30}}"#).expect("load");
        assert_eq!(loaded.media_fix.max_db_bytes, Size(30));

        // The Go duration string round-trips through the writer unchanged.
        let mut settings = crate::defaults::defaults("/home/test");
        settings.job.retry_delay = Duration(45 * 60 * 1_000_000_000);
        let text = crate::json::marshal_indent(&settings.to_json());
        assert!(text.contains("\"retry_delay\": \"45m0s\""), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bare_number_is_seconds_for_duration_bytes_for_size() {
        let dir = temp_dir("load-bare-number");
        let loaded = load_with_file(
            &dir,
            r#"{"nvidia":{"timeout":30},"media_fix":{"max_db_bytes":30}}"#,
        )
        .expect("load");
        assert_eq!(loaded.nvidia.timeout, Duration(30 * 1_000_000_000));
        assert_eq!(loaded.media_fix.max_db_bytes, Size(30));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_backfills_family_capabilities() {
        let dir = temp_dir("load-backfill");
        // A file written before the capability fields existed.
        let legacy = r#"{"providers":{"families":[{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-","base_url":"https://integrate.api.nvidia.com/v1"},
        {"prefix":"TOKENHARBOR","display_name":"Token Harbor","key_prefix":"thk_","base_url":"https://tokenharbor.ai/v1"}]}}"#;
        let loaded = load_with_file(&dir, legacy).expect("load");
        let family = |prefix: &str| {
            loaded
                .providers
                .families
                .iter()
                .find(|family| family.prefix == prefix)
                .unwrap_or_else(|| panic!("{prefix} family present"))
        };
        let nvidia = family("NVIDIA");
        assert_eq!(nvidia.wire_api, "chat");
        assert!(!nvidia.has_pricing);
        let tokenharbor = family("TOKENHARBOR");
        assert_eq!(tokenharbor.wire_api, "responses");
        assert!(tokenharbor.has_pricing);
        assert!(!tokenharbor.tier_url.is_empty());
        assert!(tokenharbor.free_suffix);
        assert!(tokenharbor.free_models_field);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A settings file written before the DeepAI removal still loads: the
    // deprecated key is dropped, not rejected.
    #[test]
    fn load_drops_deprecated_deepai_sections() {
        let dir = temp_dir("load-deepai");
        let file = r#"{"autoservices":{"deepai":{"enabled":true,"path":"/tmp/pi"}},"clients":{"deepai":{"enabled":true,"path":"/tmp/pi2"}},"logging":{"level":"info"}}"#;
        let loaded = load_with_file(&dir, file).expect("load");
        assert!(loaded.auto_services.zed.enabled);
        assert_eq!(loaded.logging.level, "info");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A settings file that reorders or lists a subset of the families must
    // resolve each entry against its own prefix, not the position it lands
    // on in the defaults array: otherwise a family inherits another family's
    // base_url and the daemon sends that family's API key to a host it was
    // never configured for.
    #[test]
    fn families_resolve_by_identity_not_index() {
        let dir = temp_dir("load-identity");
        // Token Harbor first, NVIDIA second: the reverse of the defaults order.
        let reordered = r#"{"providers":{"families":[{"prefix":"TOKENHARBOR","display_name":"Token Harbor","key_prefix":"thk_"},{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-"}]}}"#;
        let loaded = load_with_file(&dir, reordered).expect("load reordered");
        assert_eq!(loaded.providers.families.len(), 2);
        assert_eq!(
            loaded.providers.families[0].base_url,
            "https://tokenharbor.ai/v1"
        );
        assert_eq!(
            loaded.providers.families[1].base_url,
            "https://integrate.api.nvidia.com/v1"
        );
        assert!(loaded.providers.families[0].has_pricing);
        assert!(!loaded.providers.families[1].has_pricing);
        assert_eq!(loaded.providers.families[0].wire_api, "responses");
        assert_eq!(loaded.providers.families[1].wire_api, "chat");

        // A single-entry file keeps only that family, with its own defaults.
        let single = r#"{"providers":{"families":[{"prefix":"TOKENHARBOR","key_prefix":"thk_"}]}}"#;
        let loaded = load_with_file(&dir, single).expect("load single");
        assert_eq!(loaded.providers.families.len(), 1);
        assert_eq!(
            loaded.providers.families[0].base_url,
            "https://tokenharbor.ai/v1"
        );

        // An unknown family keeps exactly what the file said.
        let custom = r#"{"providers":{"families":[{"prefix":"MYLAB","display_name":"My Lab","key_prefix":"ml_","base_url":"https://api.mylab.example/v1"}]}}"#;
        let loaded = load_with_file(&dir, custom).expect("load custom");
        assert_eq!(loaded.providers.families.len(), 1);
        assert_eq!(
            loaded.providers.families[0].base_url,
            "https://api.mylab.example/v1"
        );
        assert_eq!(loaded.providers.families[0].key_prefix, "ml_");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
