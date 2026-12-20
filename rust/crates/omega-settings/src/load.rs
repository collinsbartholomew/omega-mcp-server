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

/// Mints a random bridge token and pins it in the settings file when the
/// bridge is enabled, no token is set and anonymous access is not allowed.
///
/// The bridge is the default routing for every client and ships enabled, but
/// its auth token fronts the paid provider keys, so it is never empty. Rather
/// than demand an operator-minted token, the command layer calls this before
/// loading the config for the commands that serve the bridge or write client
/// configs; [`load`] itself stays a pure read, so tests and read-only commands
/// never see a write. The first call mints a token and pins it (0600, beside
/// the settings), so every process — daemon, sync, writers, the bridge itself
/// — serves and joins the same bridge. A token set in the file or by the
/// environment always wins and is never overwritten.
pub fn ensure_bridge_token(lookup: &dyn Fn(&str) -> String) -> Result<(), String> {
    let path = crate::paths::settings_path(lookup);
    if path.is_empty() {
        // No home directory can be resolved, so there is no file to pin to.
        return Ok(());
    }
    // The decision is made on the loaded settings, because the environment always
    // wins: a token the operator supplied there is not overwritten by this.
    let settings = load(&path, lookup)?;
    if !settings.bridge.enabled
        || settings.bridge.allow_anonymous
        || !settings.bridge.auth_token.trim().is_empty()
    {
        return Ok(());
    }
    // The token is written into the FILE AS IT IS, not into the loaded tree.
    //
    // `load` applies the environment overlay and `normalize`'s clamps, so saving
    // that tree persisted everything the overlay had put there — including
    // `NVIDIA_API_KEY` and the feed's auth token, which the operator deliberately
    // kept in the environment only. A key the operator never wrote to disk was
    // written to disk as a side effect of running the bridge, and every clamped
    // default was expanded into a file that may have been kept minimal.
    //
    // Reading the file, setting one key and writing it back preserves all of it:
    // the operator's own keys stay in their environment, their minimal file stays
    // minimal, and the one value this function exists to pin is pinned.
    let token = generate_bridge_token()?;
    let existing = std::fs::read(&path).ok();
    let document = match &existing {
        Some(bytes) => crate::json::parse(bytes).ok(),
        None => None,
    };
    let out = match document {
        Some(crate::json::Json::Object(entries)) => {
            let mut patched: Vec<(String, crate::json::Json)> = Vec::with_capacity(entries.len() + 1);
            let mut seen = false;
            for (key, value) in entries {
                if key == "bridge" {
                    seen = true;
                    patched.push((key.clone(), set_bridge_token(value, &token)));
                } else {
                    patched.push((key, value));
                }
            }
            if !seen {
                patched.push((
                    "bridge".to_string(),
                    crate::json::object(vec![("auth_token".to_string(), crate::json::Json::String(token.clone()))]),
                ));
            }
            Some(crate::json::marshal_indent(&crate::json::object(patched)))
        }
        // A file that does not parse, or does not exist, gets the token written
        // through the loader — there is nothing to preserve in it.
        _ => None,
    };
    match out {
        Some(text) => write_file_atomic(&path, text.as_bytes()),
        None => {
            let mut settings = load(&path, lookup)?;
            settings.bridge.auth_token = token;
            save(&path, &settings)
        }
    }
    .map_err(|error| format!("pin the generated bridge token in {}: {}", path, error))
}

/// Sets `bridge.auth_token` inside a parsed `bridge` object, preserving every
/// other key in it.
fn set_bridge_token(value: crate::json::Json, token: &str) -> crate::json::Json {
    // A `bridge` value that is not an object starts empty rather than being merged
    // into: the two arms used to produce different types, and a non-object `bridge`
    // has no keys worth preserving.
    let entries: Vec<(String, crate::json::Json)> = match value {
        crate::json::Json::Object(entries) => entries,
        _ => Vec::new(),
    };
    let mut patched: Vec<(String, crate::json::Json)> =
        Vec::with_capacity(entries.len() + 1);
    let mut seen = false;
    for (key, entry) in entries {
        if key == "auth_token" {
            seen = true;
            patched.push((key, crate::json::Json::String(token.to_string())));
        } else {
            patched.push((key, entry));
        }
    }
    if !seen {
        patched.push(("auth_token".to_string(), crate::json::Json::String(token.to_string())));
    }
    crate::json::object(patched)
}

/// A random 192-bit bridge token: 24 bytes from the operating system's
/// generator, in lowercase hex at a fixed 48 characters.
///
/// The token fronts every paid provider key the bridge rotates, so it is
/// never derived from a clock or a pid — a token whose inputs an attacker can
/// guess is a way into those keys even on a loopback listener. A platform
/// with no generator is an error the caller reports, not a weaker token.
fn generate_bridge_token() -> Result<String, String> {
    let mut bytes = [0u8; 24];
    fill_random(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Fills `buf` from the operating system's generator: `/dev/urandom` on Unix
/// and `RtlGenRandom` (the system RNG in advapi32) on Windows. Both are the
/// platform's own, so the crate stays dependency-free — the same shape
/// `omega-updater`'s signature uses for its checksums.
fn fill_random(buf: &mut [u8]) -> Result<(), String> {
    // Each platform block ends in `return`: the sibling cfg blocks make a
    // shared tail expression impossible.
    #[allow(clippy::needless_return)]
    #[cfg(unix)]
    {
        use std::io::Read;
        let mut file =
            fs::File::open("/dev/urandom").map_err(|error| format!("/dev/urandom: {error}"))?;
        file.read_exact(buf)
            .map_err(|error| format!("read /dev/urandom: {error}"))?;
        return Ok(());
    }
    #[cfg(windows)]
    {
        extern "system" {
            fn RtlGenRandom(handle: *mut std::ffi::c_void, len: u32) -> u8;
        }
        let ok = unsafe { RtlGenRandom(buf.as_mut_ptr().cast(), buf.len() as u32) };
        if ok == 0 {
            return Err("the operating system refused to produce random bytes".to_string());
        }
        return Ok(());
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = buf;
        return Err("no operating-system random source on this platform".to_string());
    }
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
        // A string-map field, replaced when the entry carries an object:
        // the file's headers win over the default family's, and an absent
        // key leaves the default's map alone the way the scalars do.
        let set_map = |field: &mut std::collections::BTreeMap<String, String>, name: &str| {
            if let Some(Json::Object(headers)) = entry.get(name) {
                let mut out = std::collections::BTreeMap::new();
                for (header, value) in headers {
                    out.insert(
                        header.clone(),
                        value.as_str().map(str::to_string).unwrap_or_default(),
                    );
                }
                *field = out;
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
        set_string(&mut family.free_marker, "free_marker");
        set_bool(&mut family.free_only, "free_only");
        set_bool(&mut family.enabled, "enabled");
        set_bool(&mut family.bare_first_id, "bare_first_id");
        set_bool(&mut family.use_global_base_url, "use_global_base_url");
        set_bool(&mut family.free_suffix, "free_suffix");
        set_bool(&mut family.has_pricing, "has_pricing");
        set_bool(&mut family.free_models_field, "free_models_field");
        set_string(&mut family.api_key_header, "api_key_header");
        set_map(&mut family.extra_headers, "extra_headers");
        set_string(&mut family.auth, "auth");
        set_string(&mut family.health_caveat, "health_caveat");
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
    // The duration twin of `clamp_range`: a window, where `clamp_interval`
    // only has a floor. Both ends matter for a polling interval, which has
    // a too-fast failure mode (a busy loop) as well as a too-slow one.
    let clamp_duration_range = |field: &mut Duration, minimum: i64, maximum: i64| {
        if field.0 < minimum {
            *field = Duration(minimum);
        }
        if field.0 > maximum {
            *field = Duration(maximum);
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
    // The three limit windows clamp at the values `defaults` ships, so the
    // factory settings survive the clamp untouched: a floor above the default
    // makes `config show` print one cadence while the daemon runs another,
    // and `monitor_interval` is documented as cheaper than the full cycle, so
    // stretching it to an hour defeats the setting it is supposed to be.
    clamp_interval(
        &mut settings.limits.monitor_interval,
        5 * 60 * 1_000_000_000,
    );
    clamp_interval(&mut settings.limits.model_cooldown, 15 * 60 * 1_000_000_000);
    clamp_interval(
        &mut settings.limits.account_cooldown,
        30 * 60 * 1_000_000_000,
    );
    clamp_interval(&mut settings.feed.read_timeout, 5 * 1_000_000_000);
    clamp_interval(&mut settings.feed.write_timeout, 5 * 1_000_000_000);
    clamp_interval(&mut settings.media_fix.interval, 10 * 1_000_000_000);
    clamp_interval(&mut settings.update.check_interval, 10 * 60 * 1_000_000_000);
    clamp_interval(&mut settings.bridge.cooldown, 1_000_000_000);
    // The nine bridge tunables, each held at the point below which it stops
    // bounding anything: a zero timeout abandons every call, a zero poll
    // spins, a zero ceiling refuses every connection. Two of them need more
    // than a floor and get it below.
    clamp_interval(&mut settings.bridge.call_timeout, 1_000_000_000);
    // Clamped into the same second-granularity floor, and capped below
    // `call_timeout`: a header bound longer than the whole call would let one
    // attempt consume the request, which is the defect this bound exists to
    // remove.
    clamp_interval(&mut settings.bridge.header_timeout, 1_000_000_000);
    if settings.bridge.header_timeout.0 > settings.bridge.call_timeout.0 {
        settings.bridge.header_timeout = settings.bridge.call_timeout;
    }
    clamp_interval(&mut settings.bridge.warmup_budget, 1_000_000_000);
    clamp_interval(&mut settings.bridge.overload_bench, 1_000_000_000);
    clamp_interval(&mut settings.bridge.models_timeout, 1_000_000_000);
    // The rate-limit queue: the gate and the deadline are held at one second
    // (a zero gate re-offers before the provider's window opens, a zero
    // deadline turns the queue into a relay). The capacity and the retries
    // are held at ZERO because zero is a setting there — no queue, no
    // re-offers, exactly today's rotation path — and not a broken value.
    clamp_interval(&mut settings.bridge.throttle_gate, 1_000_000_000);
    clamp_interval(&mut settings.bridge.limit_queue, 1_000_000_000);
    clamp_range(&mut settings.bridge.limit_queue_capacity, 0, i64::MAX);
    clamp_range(&mut settings.bridge.limit_queue_retries, 0, i64::MAX);
    clamp_interval(&mut settings.bridge.read_timeout, 1_000_000_000);
    clamp_interval(&mut settings.bridge.write_timeout, 1_000_000_000);
    // A roster entry forgotten the moment it is written would be re-served
    // as new on the next pass, so the floor is a minute rather than a
    // nanosecond.
    clamp_interval(&mut settings.bridge.roster_ttl, 60 * 1_000_000_000);
    // The accept poll spins in the accept loop: zero is a busy loop and a
    // huge value delays shutdown, so it gets a window instead of a floor.
    clamp_duration_range(
        &mut settings.bridge.accept_poll,
        100_000_000,
        10 * 1_000_000_000,
    );
    // No ceiling: above the limit the bridge answers 503 with `Retry-After`
    // instead of parking another thread, so a large count is the operator's
    // choice and only zero (which would refuse every connection) is refused.
    clamp_range(&mut settings.bridge.max_connections, 1, i64::MAX);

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
        // A fresh config is the whole researched inventory, not a subset:
        // rule 46 ("a fresh config can always be generated from the
        // defaults"), and the file-missing path must not trim what the
        // defaults seed. The comparison is against the pure defaults, so a
        // loader that filtered families away would disagree with itself.
        let expected = defaults_for(dir.to_str().expect("utf8 home"), &home_lookup(&dir));
        assert_eq!(
            loaded.providers.families.len(),
            expected.providers.families.len()
        );
        // The deferred family is present as an entry even though the
        // research proves it cannot serve: it is off by its flag alone,
        // and an operator turns it on with one `config set`.
        assert!(
            loaded.family("COARENA").is_some(),
            "the deferred family ships as a complete entry"
        );
        assert_eq!(loaded.media_fix.threshold, 2);
        assert!(loaded.media_fix.enabled);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_bridge_token_mints_and_pins_when_enabled_with_no_token() {
        let dir = temp_dir("bridge-token-mint");
        let lookup = home_lookup(&dir);
        let path = crate::paths::settings_path(&lookup);
        // No settings file yet: the bridge is enabled by default with no token,
        // so the first ensure mints one and pins it in a new file.
        ensure_bridge_token(&lookup).expect("mint");
        let loaded = load(&path, &lookup).expect("load");
        assert!(loaded.bridge.enabled);
        assert!(
            !loaded.bridge.auth_token.trim().is_empty(),
            "an enabled bridge with no token must have one minted"
        );
        // The pinned token is stable: a second call does not change it.
        let pinned = loaded.bridge.auth_token.clone();
        ensure_bridge_token(&lookup).expect("mint again");
        let again = load(&path, &lookup).expect("load");
        assert_eq!(
            again.bridge.auth_token, pinned,
            "the pinned token must be stable across calls"
        );
        // 192 bits at a fixed width: two hex digits per byte, always 48.
        assert_eq!(pinned.len(), 48, "the token must be 48 hex digits");
        assert!(
            pinned
                .chars()
                .all(|digit| digit.is_ascii_digit() || matches!(digit, 'a'..='f')),
            "the token must be lowercase hex: {pinned}"
        );
        // A second home mints a different token, which is what an operating
        // system generator gives and a clock/pid mixture cannot promise.
        let other = temp_dir("bridge-token-second");
        let other_lookup = home_lookup(&other);
        let other_path = crate::paths::settings_path(&other_lookup);
        ensure_bridge_token(&other_lookup).expect("mint elsewhere");
        let elsewhere = load(&other_path, &other_lookup).expect("load");
        assert_ne!(
            elsewhere.bridge.auth_token, pinned,
            "two mints must not repeat"
        );
        let _ = std::fs::remove_dir_all(&other);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_bridge_token_keeps_an_existing_token() {
        let dir = temp_dir("bridge-token-keep");
        let lookup = home_lookup(&dir);
        let path = crate::paths::settings_path(&lookup);
        std::fs::create_dir_all(
            std::path::Path::new(&path)
                .parent()
                .expect("settings parent"),
        )
        .expect("mkdir settings parent");
        std::fs::write(
            &path,
            r#"{"bridge":{"enabled":true,"auth_token":"operator-token"}}"#,
        )
        .expect("write");
        ensure_bridge_token(&lookup).expect("ensure");
        let loaded = load(&path, &lookup).expect("load");
        assert_eq!(
            loaded.bridge.auth_token, "operator-token",
            "an existing token must never be overwritten"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ensure_bridge_token_is_a_noop_when_disabled_or_anonymous() {
        let dir = temp_dir("bridge-token-noop");
        let lookup = home_lookup(&dir);
        let path = crate::paths::settings_path(&lookup);
        std::fs::create_dir_all(
            std::path::Path::new(&path)
                .parent()
                .expect("settings parent"),
        )
        .expect("mkdir settings parent");

        // A disabled bridge mints no token.
        std::fs::write(&path, r#"{"bridge":{"enabled":false}}"#).expect("write");
        ensure_bridge_token(&lookup).expect("ensure");
        let loaded = load(&path, &lookup).expect("load");
        assert!(
            loaded.bridge.auth_token.is_empty(),
            "a disabled bridge must not mint a token"
        );

        // An anonymous bridge mints no token.
        std::fs::write(
            &path,
            r#"{"bridge":{"enabled":true,"allow_anonymous":true}}"#,
        )
        .expect("write");
        ensure_bridge_token(&lookup).expect("ensure");
        let loaded = load(&path, &lookup).expect("load");
        assert!(
            loaded.bridge.auth_token.is_empty(),
            "an anonymous bridge must not mint a token"
        );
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
        // The backfill covers the marker too: a file written before the
        // field existed keeps the value defaults.rs pins.
        assert_eq!(nvidia.free_marker, "");
        let tokenharbor = family("TOKENHARBOR");
        assert_eq!(tokenharbor.wire_api, "responses");
        assert!(tokenharbor.has_pricing);
        assert!(!tokenharbor.tier_url.is_empty());
        assert!(tokenharbor.free_suffix);
        assert!(tokenharbor.free_models_field);
        assert_eq!(tokenharbor.free_marker, ":free");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The marker is a settings field, so a file can set it and the written
    // document carries it back: a load/save round trip must not drop it.
    #[test]
    fn free_marker_survives_a_load_and_save_round_trip() {
        let dir = temp_dir("load-free-marker");
        let loaded = load_with_file(
            &dir,
            r#"{"providers":{"families":[{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-","free_marker":"-free"}]}}"#,
        )
        .expect("load");
        let nvidia = loaded
            .providers
            .families
            .iter()
            .find(|family| family.prefix == "NVIDIA")
            .expect("nvidia family");
        assert_eq!(nvidia.free_marker, "-free");

        let saved = dir.join("saved.json");
        save(saved.to_str().expect("path"), &loaded).expect("save");
        let reloaded = load(saved.to_str().expect("path"), &home_lookup(&dir)).expect("reload");
        let nvidia = reloaded
            .providers
            .families
            .iter()
            .find(|family| family.prefix == "NVIDIA")
            .expect("nvidia family");
        assert_eq!(nvidia.free_marker, "-free");

        // A value outside the accepted set is refused on load, naming the
        // spellings the field takes.
        let error = load_with_file(
            &dir,
            r#"{"providers":{"families":[{"prefix":"NVIDIA","free_marker":"colon"}]}}"#,
        )
        .expect_err("an unknown spelling must be refused");
        assert!(error.contains("free_marker"), "{error}");
        assert!(error.contains(":free"), "{error}");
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

    // The agentrouter.org family the Go daemon writes into the operator's
    // settings file: Anthropic-shaped auth (`api_key_header` `x-api-key`,
    // so no `Authorization: Bearer`) plus the Claude Code wire-image headers
    // its WAF requires. Both fields must load from a file and survive the
    // save, which is what lets the Rust port be pointed at the running
    // configuration at all.
    #[test]
    fn agentrouter_family_survives_a_load_and_save_round_trip() {
        let dir = temp_dir("load-agentrouter");
        let loaded = load_with_file(
            &dir,
            r#"{"providers":{"families":[
            {"prefix":"AGENTROUTER","display_name":"AgentRouter","key_prefix":"sk-",
             "base_url":"https://agentrouter.org/v1","client_base_url":"https://agentrouter.org/v1",
             "wire_api":"chat","enabled":true,
             "api_key_header":"x-api-key",
             "extra_headers":{
                "User-Agent":"claude-cli/2.1.258 (external, sdk-cli)",
                "anthropic-beta":"max-tokens-2024-04-09,computer-use-2024-10-22,prompt-caching-2024-07-31",
                "anthropic-version":"2023-06-01"}}]}}"#,
        )
        .expect("load");
        let agentrouter = loaded
            .providers
            .families
            .iter()
            .find(|family| family.prefix == "AGENTROUTER")
            .expect("agentrouter family present");
        assert_eq!(agentrouter.api_key_header, "x-api-key");
        assert_eq!(agentrouter.extra_headers.len(), 3);
        assert_eq!(
            agentrouter.extra_headers["User-Agent"],
            "claude-cli/2.1.258 (external, sdk-cli)"
        );
        assert_eq!(agentrouter.extra_headers["anthropic-version"], "2023-06-01");
        assert_eq!(
            agentrouter.extra_headers["anthropic-beta"],
            "max-tokens-2024-04-09,computer-use-2024-10-22,prompt-caching-2024-07-31"
        );

        let saved = dir.join("saved.json");
        save(saved.to_str().expect("path"), &loaded).expect("save");
        let written = std::fs::read_to_string(&saved).expect("read saved file");
        assert!(
            written.contains("\"api_key_header\": \"x-api-key\""),
            "{written}"
        );
        assert!(
            written.contains("\"anthropic-beta\": \"max-tokens-2024-04-09"),
            "{written}"
        );

        let reloaded = load(saved.to_str().expect("path"), &home_lookup(&dir)).expect("reload");
        let agentrouter = reloaded
            .providers
            .families
            .iter()
            .find(|family| family.prefix == "AGENTROUTER")
            .expect("agentrouter family present");
        assert_eq!(agentrouter.api_key_header, "x-api-key");
        assert_eq!(
            agentrouter.extra_headers,
            loaded.providers.families[0].extra_headers
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // An empty `api_key_header` means the default `Authorization: Bearer`
    // auth, and an empty `extra_headers` means "no extra headers": neither
    // may appear in the written document, because Go's `omitempty` leaves
    // them out and a key written as `""` reads back as a family that opted
    // into something it never asked for.
    #[test]
    fn an_empty_key_header_means_the_default_and_writes_nothing() {
        let dir = temp_dir("load-bearer-default");
        let loaded = load_with_file(
            &dir,
            r#"{"providers":{"families":[{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-","api_key_header":"","extra_headers":{}}]}}"#,
        )
        .expect("load");
        let nvidia = &loaded.providers.families[0];
        assert!(nvidia.api_key_header.is_empty());
        assert!(nvidia.extra_headers.is_empty());

        let saved = dir.join("saved.json");
        save(saved.to_str().expect("path"), &loaded).expect("save");
        let written = std::fs::read_to_string(&saved).expect("read saved file");
        assert!(!written.contains("api_key_header"), "{written}");
        assert!(!written.contains("extra_headers"), "{written}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A header name the HTTP stack cannot carry is refused on load, naming
    // the offending header: a family configured with one would send every
    // request anonymous and fail on every call.
    #[test]
    fn a_malformed_header_name_is_refused_by_name() {
        let dir = temp_dir("load-bad-header");
        let error = load_with_file(
            &dir,
            r#"{"providers":{"families":[{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-","api_key_header":"x api key"}]}}"#,
        )
        .expect_err("a header name with spaces must be refused");
        assert!(error.contains("api_key_header"), "{error}");
        assert!(error.contains("x api key"), "{error}");

        let error = load_with_file(
            &dir,
            r#"{"providers":{"families":[{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-","extra_headers":{"bad header":"v"}}]}}"#,
        )
        .expect_err("an extra header name with spaces must be refused");
        assert!(error.contains("extra_headers"), "{error}");
        assert!(error.contains("bad header"), "{error}");

        let error = load_with_file(
            &dir,
            r#"{"providers":{"families":[{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-","api_key_header":"Authorization:"}]}}"#,
        )
        .expect_err("a header name with a colon must be refused");
        assert!(error.contains("api_key_header"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A family that carries only `extra_headers` (the default Bearer auth,
    // plus headers) loads, validates and round-trips: the two fields are
    // independent, so one never requires the other.
    #[test]
    fn a_family_with_only_extra_headers_still_works() {
        let dir = temp_dir("load-headers-only");
        let loaded = load_with_file(
            &dir,
            r#"{"providers":{"families":[{"prefix":"NVIDIA","display_name":"NVIDIA","key_prefix":"nvapi-","extra_headers":{"User-Agent":"claude-cli/2.1.258 (external, sdk-cli)"}}]}}"#,
        )
        .expect("load");
        let nvidia = &loaded.providers.families[0];
        assert!(
            nvidia.api_key_header.is_empty(),
            "an absent key header means the default Bearer auth"
        );
        assert_eq!(
            nvidia.extra_headers["User-Agent"],
            "claude-cli/2.1.258 (external, sdk-cli)"
        );

        let saved = dir.join("saved.json");
        save(saved.to_str().expect("path"), &loaded).expect("save");
        let reloaded = load(saved.to_str().expect("path"), &home_lookup(&dir)).expect("reload");
        let nvidia = reloaded
            .providers
            .families
            .iter()
            .find(|family| family.prefix == "NVIDIA")
            .expect("nvidia family present");
        assert_eq!(
            nvidia.extra_headers["User-Agent"],
            "claude-cli/2.1.258 (external, sdk-cli)"
        );
        assert!(nvidia.api_key_header.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The nine bridge tunables load from the file, are visible to
    // `config show` (which prints exactly this document), and survive a save
    // and reload. The bridge is switched on in the file so the same document
    // proves an operator's real configuration works: the keys below are the
    // ones `omega-bridge/src/server.rs` used to keep as code constants.
    #[test]
    fn bridge_tunables_load_from_the_file_and_show() {
        let dir = temp_dir("load-bridge-tunables");
        let loaded = load_with_file(
            &dir,
            r#"{"bridge":{"enabled":true,"auth_token":"bridge-tok",
              "call_timeout":"90s","warmup_budget":"45s","overload_bench":"15s",
              "throttle_gate":"6s","limit_queue":"20s","limit_queue_capacity":32,
              "limit_queue_retries":3,
              "accept_poll":"250ms","max_connections":64,
              "read_timeout":"20s","write_timeout":"25s",
              "roster_ttl":"2h","models_timeout":"15s"}}"#,
        )
        .expect("load");
        let second = 1_000_000_000;
        assert_eq!(loaded.bridge.call_timeout, Duration(90 * second));
        assert_eq!(loaded.bridge.warmup_budget, Duration(45 * second));
        assert_eq!(loaded.bridge.overload_bench, Duration(15 * second));
        // The rate-limit queue's four knobs load and show under their own
        // names, the way the nine do.
        assert_eq!(loaded.bridge.throttle_gate, Duration(6 * second));
        assert_eq!(loaded.bridge.limit_queue, Duration(20 * second));
        assert_eq!(loaded.bridge.limit_queue_capacity, 32);
        assert_eq!(loaded.bridge.limit_queue_retries, 3);
        assert_eq!(loaded.bridge.accept_poll, Duration(250_000_000));
        assert_eq!(loaded.bridge.max_connections, 64);
        assert_eq!(loaded.bridge.read_timeout, Duration(20 * second));
        assert_eq!(loaded.bridge.write_timeout, Duration(25 * second));
        assert_eq!(loaded.bridge.roster_ttl, Duration(2 * 60 * 60 * second));
        assert_eq!(loaded.bridge.models_timeout, Duration(15 * second));

        // `config show` prints this document, so the keys an operator set
        // must appear under their settings names with the Go duration
        // spellings the file accepts back.
        let shown = crate::json::marshal_indent(&loaded.to_json());
        for want in [
            "\"call_timeout\": \"1m30s\"",
            "\"warmup_budget\": \"45s\"",
            "\"overload_bench\": \"15s\"",
            "\"throttle_gate\": \"6s\"",
            "\"limit_queue\": \"20s\"",
            "\"limit_queue_capacity\": 32",
            "\"limit_queue_retries\": 3",
            "\"accept_poll\": \"250ms\"",
            "\"max_connections\": 64",
            "\"read_timeout\": \"20s\"",
            "\"write_timeout\": \"25s\"",
            "\"roster_ttl\": \"2h0m0s\"",
            "\"models_timeout\": \"15s\"",
        ] {
            assert!(
                shown.contains(want),
                "config show must carry {want}: {shown}"
            );
        }

        let saved = dir.join("saved.json");
        save(saved.to_str().expect("path"), &loaded).expect("save");
        let reloaded = load(saved.to_str().expect("path"), &home_lookup(&dir)).expect("reload");
        assert_eq!(reloaded.bridge, loaded.bridge);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The bridge section still refuses a key it does not know: the strict
    // decoder is the only thing standing between a typo and a tunable that
    // silently keeps its default, so the rejection list has to grow with the
    // struct and no further.
    #[test]
    fn an_unknown_bridge_key_is_still_refused() {
        let dir = temp_dir("load-bridge-typo");
        for typo in [
            "call_timeoutt",
            "warmupbudget",
            "overload-bench",
            "maxconnection",
            "roster_ttl_s",
        ] {
            let error = load_with_file(&dir, &format!("{{\"bridge\":{{\"{typo}\":\"5s\"}}}}"))
                .expect_err("a typo must be refused");
            assert!(
                error.contains(crate::decode::UNKNOWN_FIELD_ERROR),
                "{error}"
            );
            assert!(error.contains(typo), "the error must name the key: {error}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Each tunable is clamped at the floor below which it stops bounding
    // anything. A loader that left the zero in place would abandon every
    // call, spin the accept loop, or forget a roster entry the moment it
    // wrote it, so the clamp — not a validation error — is the answer.
    #[test]
    fn bridge_tunables_clamp_at_their_floors() {
        let dir = temp_dir("load-bridge-clamp");
        let loaded = load_with_file(
            &dir,
            r#"{"bridge":{"call_timeout":0,"warmup_budget":"-5s","overload_bench":"0s",
              "throttle_gate":"0s","limit_queue":"0s","limit_queue_capacity":0,"limit_queue_retries":0,
              "models_timeout":0,"read_timeout":0,"write_timeout":0,
              "roster_ttl":"1s","accept_poll":"1ms","max_connections":0}}"#,
        )
        .expect("load");
        let second = 1_000_000_000;
        assert_eq!(loaded.bridge.call_timeout, Duration(second));
        assert_eq!(loaded.bridge.warmup_budget, Duration(second));
        assert_eq!(loaded.bridge.overload_bench, Duration(second));
        // The gate and the deadline clamp at one second; the capacity and
        // the retries hold ZERO, because zero is a setting there (no queue,
        // no re-offers) and not a broken value.
        assert_eq!(loaded.bridge.throttle_gate, Duration(second));
        assert_eq!(loaded.bridge.limit_queue, Duration(second));
        assert_eq!(loaded.bridge.limit_queue_capacity, 0);
        assert_eq!(loaded.bridge.limit_queue_retries, 0);
        assert_eq!(loaded.bridge.models_timeout, Duration(second));
        assert_eq!(loaded.bridge.read_timeout, Duration(second));
        assert_eq!(loaded.bridge.write_timeout, Duration(second));
        assert_eq!(loaded.bridge.roster_ttl, Duration(60 * second));
        // The accept poll has a window rather than a floor: 1ms is a busy
        // loop, and the other end matters just as much.
        assert_eq!(loaded.bridge.accept_poll, Duration(100_000_000));
        assert_eq!(loaded.bridge.max_connections, 1);

        let loaded = load_with_file(&dir, r#"{"bridge":{"accept_poll":"1m"}}"#).expect("load");
        assert_eq!(loaded.bridge.accept_poll, Duration(10 * second));

        // A value inside every window is left exactly as written.
        let loaded = load_with_file(
            &dir,
            r#"{"bridge":{"roster_ttl":"30m","accept_poll":"2s","max_connections":4096}}"#,
        )
        .expect("load");
        assert_eq!(loaded.bridge.roster_ttl, Duration(30 * 60 * second));
        assert_eq!(loaded.bridge.accept_poll, Duration(2 * second));
        assert_eq!(loaded.bridge.max_connections, 4096);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The three limit windows clamp at the values `defaults` ships, so the
    /// clamp cannot rewrite them: `config show` must print the cadence the
    /// daemon runs, and the monitor cadence — cheaper than a full cycle by
    /// its own documentation — must not be stretched into one.
    #[test]
    fn the_limit_windows_hold_the_shipped_defaults() {
        let minute = 60 * 1_000_000_000;
        let dir = temp_dir("load-limits");
        let loaded = load_with_file(&dir, "{}").expect("load");
        assert_eq!(
            loaded.limits.monitor_interval,
            Duration(5 * minute),
            "the shipped monitor cadence must survive normalize"
        );
        assert_eq!(loaded.limits.model_cooldown, Duration(15 * minute));
        assert_eq!(loaded.limits.account_cooldown, Duration(30 * minute));

        // A zero still stops working; it lands on the same factory value.
        let loaded = load_with_file(
            &dir,
            r#"{"limits":{"monitor_interval":"0s","model_cooldown":"0s","account_cooldown":"0s"}}"#,
        )
        .expect("load");
        assert_eq!(loaded.limits.monitor_interval, Duration(5 * minute));
        assert_eq!(loaded.limits.model_cooldown, Duration(15 * minute));
        assert_eq!(loaded.limits.account_cooldown, Duration(30 * minute));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The power-loss scenario: a settings file truncated mid-write. The
    /// bytes that survived are valid JSON up to the cut, so a reader that
    /// trusts a prefix would silently load a config the operator no longer
    /// has — the minted bridge token and every family entry go with the
    /// lost tail, and every client suddenly points at a bridge nothing can
    /// join. The loader must fail loudly instead, naming the file and the
    /// cause, so the daemon refuses to run on a config it cannot read and
    /// the operator's repair commands (dispatched before the config load)
    /// stay reachable.
    #[test]
    fn a_file_truncated_mid_write_is_reported_not_loaded_as_defaults() {
        let dir = temp_dir("load-truncated");
        let whole = r#"{"bridge":{"auth_token":"abcdef0123456789abcdef0123456789abcdef01"},"logging":{"level":"info"}}"#;
        // Every cut inside the document is refused: inside the first key,
        // inside the token value, one byte before the close.
        for cut in [10usize, 40, whole.len() - 5, whole.len() - 1] {
            let truncated: String = whole.chars().take(cut).collect();
            let path = write_file(&dir, "settings.json", &truncated);
            let error =
                load(&path, &home_lookup(&dir)).expect_err("a truncated file must not load");
            assert!(error.contains("settings"), "names the loader: {error}");
            assert!(error.contains("settings.json"), "names the file: {error}");
        }
        // The boundary the truncation reaches: a file cut to nothing is
        // indistinguishable from a missing one, and a missing file is the
        // documented fresh-install state — defaults, not an error.
        let path = write_file(&dir, "settings.json", "");
        let loaded = load(&path, &home_lookup(&dir)).expect("an empty file is a fresh install");
        assert!(
            loaded.bridge.enabled,
            "the fresh-install default is the enabled bridge"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
