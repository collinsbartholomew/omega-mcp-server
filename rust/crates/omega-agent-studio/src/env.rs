//! Provider account discovery, ported from `internal/autosvc/env.go`.
//!
//! Provider credentials live in the environment, one account per numbered
//! variable: `NVIDIA_AGENT_1`, `NVIDIA_AGENT_2`, ..., `TOKENHARBOR_AGENT_1`.
//! The daemon scans the numbering per configured family, so adding an account
//! is exporting one variable. Numbers may have gaps (1, 3) and are preserved
//! in the provider id (`nvidia1`, `nvidia3`).
//!
//! Every malformed account is skipped with a warning instead of being probed
//! or written into a config: an empty value, an unquoted key with whitespace
//! inside, a key without the family prefix, or a key that duplicates an
//! earlier account. A broken account must never take the working ones down.
//!
//! RUST-PORT-PLAN.md §6.1 lists the rules that must be reproduced verbatim.

use std::collections::BTreeMap;
use std::env;
use std::fs;

use omega_settings::settings::Family;

use crate::config::Provider;

/// Bounds the numbering scan when the settings file does not override it.
///
/// Go: `maxAgentAccountsDefault = 99`.
pub const MAX_AGENT_ACCOUNTS_DEFAULT: i64 = 99;

/// Names the optional `KEY=VALUE` file consulted when a credential is not in
/// the process environment (systemd, Task Scheduler, CI).
///
/// Go: `envKeysFile = "OMEGA_KEYS_FILE"`.
pub const ENV_KEYS_FILE: &str = "OMEGA_KEYS_FILE";

/// Names an account: account 1 of a `bare_first_id` family keeps the
/// historical bare id ("tokenharbor"); every other account carries its
/// number.
///
/// Go: `func providerID(family settings.Family, n int) string`.
pub fn provider_id(family: &Family, n: i64) -> String {
    let mut id = family.prefix.to_lowercase();
    if n > 1 || !family.bare_first_id {
        id.push_str(&n.to_string());
    }
    id
}

/// Resolves the endpoint for a family, honouring the global
/// `autoservices.base_url` override where the family opts into it (NVIDIA).
///
/// Go: `func familyBaseURL(family settings.Family, globalBaseURL string)
/// string`.
pub fn family_base_url(family: &Family, global_base_url: &str) -> String {
    if family.use_global_base_url && !global_base_url.trim().is_empty() {
        return global_base_url.trim().to_string();
    }
    family.base_url.clone()
}

/// Scans `<family>_AGENT_<n>` for every enabled family and returns the usable
/// providers plus human-readable warnings for the accounts it had to skip.
/// Providers are returned in family order, then account number.
///
/// Go: `func discoverProviders(lookup func(string) string, families
/// []settings.Family, maxAccounts int, globalBaseURL string) ([]Provider,
/// []string)`.
pub fn discover_providers(
    lookup: &dyn Fn(&str) -> String,
    families: &[Family],
    max_accounts: i64,
    global_base_url: &str,
) -> (Vec<Provider>, Vec<String>) {
    let mut max_accounts = max_accounts;
    if max_accounts < 1 {
        max_accounts = MAX_AGENT_ACCOUNTS_DEFAULT;
    }
    let mut providers: Vec<Provider> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for family in families {
        if !family.enabled {
            // The notice is for the operator's exported account, not for the
            // family's existence: a disabled family the environment names
            // nothing about is skipped silently, so a run with a clean
            // environment does not emit one standing notice per disabled
            // family. The operator who exported a key for a family the
            // research deferred still hears which one and why.
            let exported = (1..=max_accounts).any(|n| {
                !lookup(&format!(
                    "{}_AGENT_{}",
                    family.prefix.to_uppercase(),
                    n
                ))
                .trim()
                .is_empty()
            });
            if exported {
                warnings.push(format!(
                    "{} accounts skipped: the family is disabled in settings",
                    family.display_name
                ));
            }
            continue;
        }
        let base_url = family_base_url(family, global_base_url);
        let client_base_url = if family.client_base_url.trim().is_empty() {
            family.base_url.clone()
        } else {
            family.client_base_url.trim().to_string()
        };

        let mut seen_keys: BTreeMap<String, String> = BTreeMap::new();
        for n in 1..=max_accounts {
            let var_name = format!("{}_AGENT_{}", family.prefix.to_uppercase(), n);
            let raw = lookup(&var_name);
            let (key, problem) = normalize_agent_key(&raw, &family.key_prefix);
            if key.is_empty() {
                if !problem.is_empty() {
                    warnings.push(format!(
                        "{}: {} {}; account skipped",
                        family.display_name, var_name, problem
                    ));
                }
                continue;
            }
            if let Some(other) = seen_keys.get(&key) {
                warnings.push(format!(
                    "{}: {} duplicates the key of {}; account skipped to avoid probing one key twice",
                    family.display_name, var_name, other
                ));
                continue;
            }
            seen_keys.insert(key.clone(), var_name.clone());
            providers.push(Provider {
                id: provider_id(family, n),
                name: format!("{} {}", family.display_name, n),
                key,
                key_var: var_name,
                key_file: String::new(),
                models_policy: family.models.clone(),
                key_prefix: family.key_prefix.clone(),
                base_url: base_url.clone(),
                client_base_url: client_base_url.clone(),
                primary: family.primary.clone(),
                small: family.small.clone(),
                free_only: family.free_only,
                default_max_tokens: family.default_max_tokens,
                reasoning_effort: family.reasoning_effort.clone(),
                tier_url: family.tier_url.clone(),
                free_suffix: family.free_suffix,
                free_models_field: family.free_models_field,
                has_pricing: family.has_pricing,
                wire_api: family.wire_api.clone(),
                api_key_header: family.api_key_header.clone(),
                extra_headers: family.extra_headers.clone(),
            });
        }
    }
    (providers, warnings)
}

/// Trims an environment value, strips one layer of matching quotes, and
/// validates the family key prefix. Returns an empty key plus a short problem
/// description when the account must be skipped.
///
/// Go: `func normalizeAgentKey(raw, keyPrefix string) (key, problem string)`.
pub fn normalize_agent_key(raw: &str, key_prefix: &str) -> (String, String) {
    let trimmed = raw.trim_end_matches('\r').trim().to_string();
    if trimmed.is_empty() {
        if !raw.is_empty() {
            return (String::new(), "is empty (only whitespace)".to_string());
        }
        return (String::new(), String::new());
    }
    let mut trimmed = strip_matching_quotes(&trimmed).trim().to_string();
    if trimmed.is_empty() {
        return (String::new(), "is empty after removing quotes".to_string());
    }
    // The key is a single token: a value with internal whitespace is an
    // export the shell split in two, so quoting it again is the fix.
    if trimmed.contains([' ', '\t', '\r', '\n']) {
        return (
            String::new(),
            "contains whitespace inside the value (quote the export correctly)".to_string(),
        );
    }
    if !key_prefix.is_empty() && !trimmed.starts_with(key_prefix) {
        return (
            String::new(),
            format!(
                "does not look like a {:?} key (missing prefix {:?})",
                key_prefix, key_prefix
            ),
        );
    }
    let _ = &mut trimmed;
    (trimmed, String::new())
}

/// Strips one layer of matching quotes, the way Go's `stripMatchingQuotes`
/// does: the value is left alone unless the first and last byte are the same
/// quote character.
pub fn strip_matching_quotes(value: &str) -> String {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return value[1..value.len() - 1].to_string();
        }
    }
    value.to_string()
}
/// Keeps hosts that still keep per-account key files working
/// (`nim.env`/`nim2.env`..., `tokenharbor.env`/...). A family that already
/// has environment accounts is left alone, so the environment always wins and
/// a stale file can never shadow a rotated key.
///
/// Go: `func legacyKeyFileProviders(configDir string, families
/// []settings.Family, existing []Provider, lookup func(string) string,
/// globalBaseURL string) ([]Provider, []string)`.
pub fn legacy_key_file_providers(
    config_dir: &str,
    families: &[Family],
    existing: &[Provider],
    global_base_url: &str,
) -> (Vec<Provider>, Vec<String>) {
    let mut have_family: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for provider in existing {
        have_family.insert(crate::paths::family_of(&provider.id));
    }
    let mut providers: Vec<Provider> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for family in families {
        let prefix = family.prefix.to_lowercase();
        if have_family.contains(&prefix) || family.legacy_glob.is_empty() || !family.enabled {
            continue;
        }
        let mut paths = glob(&join_dir(config_dir, &family.legacy_glob));
        paths.sort();
        let base_url = family_base_url(family, global_base_url);
        let client_base_url = if family.client_base_url.trim().is_empty() {
            family.base_url.clone()
        } else {
            family.client_base_url.trim().to_string()
        };
        for path in paths {
            let name = crate::paths::base(&path);
            let Some(n) = account_number_from_key_file(&name, &family.legacy_glob) else {
                warnings.push(format!(
                    "{}: {} does not encode an account number; file skipped",
                    family.display_name, name
                ));
                continue;
            };
            let var_name = match crate::keyfile::first_exported_var_name(&path) {
                Ok(name) => name,
                Err(_) => {
                    warnings.push(format!(
                        "{}: {} has no exported variable; file skipped",
                        family.display_name, name
                    ));
                    continue;
                }
            };
            let key = match crate::keyfile::read_key_file(&path, &var_name) {
                Ok(key) => key,
                Err(error) => {
                    warnings.push(format!(
                        "{}: {} is unreadable ({}); file skipped",
                        family.display_name, name, error
                    ));
                    continue;
                }
            };
            let (key, problem) = normalize_agent_key(&key, &family.key_prefix);
            if key.is_empty() {
                warnings.push(format!(
                    "{}: {} {}; file skipped",
                    family.display_name, name, problem
                ));
                continue;
            }
            providers.push(Provider {
                id: provider_id(family, n),
                name: format!("{} {}", family.display_name, n),
                key,
                key_var: var_name,
                key_file: path,
                models_policy: family.models.clone(),
                key_prefix: family.key_prefix.clone(),
                base_url: base_url.clone(),
                client_base_url: client_base_url.clone(),
                primary: family.primary.clone(),
                small: family.small.clone(),
                free_only: family.free_only,
                default_max_tokens: family.default_max_tokens,
                reasoning_effort: family.reasoning_effort.clone(),
                tier_url: family.tier_url.clone(),
                free_suffix: family.free_suffix,
                free_models_field: family.free_models_field,
                has_pricing: family.has_pricing,
                wire_api: family.wire_api.clone(),
                api_key_header: family.api_key_header.clone(),
                extra_headers: family.extra_headers.clone(),
            });
        }
    }
    (providers, warnings)
}

/// Joins a directory and a glob pattern without cleaning, because `Clean`
/// would eat the `*` a pattern legitimately carries.
fn join_dir(dir: &str, pattern: &str) -> String {
    if dir.is_empty() {
        return pattern.to_string();
    }
    let separator = crate::paths::SEPARATOR;
    let trimmed = dir.trim_end_matches(separator);
    format!("{}{}{}", trimmed, separator, pattern)
}

/// Expands a shell glob pattern (`nim*.env`) against the filesystem.
///
/// Go: `filepath.Glob`, which reports a bad pattern as `ErrBadPattern`. The
/// daemon only ever skips such a family, so a malformed pattern yields an
/// empty list here.
fn glob(pattern: &str) -> Vec<String> {
    let parts: Vec<&str> = pattern.split(crate::paths::SEPARATOR).collect();
    let mut index = 0;
    let mut prefix = String::new();
    while index < parts.len() && !is_glob_pattern(parts[index]) {
        prefix.push_str(parts[index]);
        prefix.push(crate::paths::SEPARATOR);
        index += 1;
    }
    let mut found = vec![prefix.trim_end_matches(crate::paths::SEPARATOR).to_string()];
    for part in &parts[index..] {
        let mut next: Vec<String> = Vec::new();
        for root in &found {
            let Ok(entries) = fs::read_dir(root) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if glob_matches(part, &name) {
                    next.push(format!("{}{}{}", root, crate::paths::SEPARATOR, name));
                }
            }
        }
        found = next;
        if found.is_empty() {
            return Vec::new();
        }
    }
    found
}

/// Reports whether one path element carries a glob metacharacter.
fn is_glob_pattern(element: &str) -> bool {
    element.contains('*') || element.contains('?')
}

/// Matches one glob element against a name: `*` stands for any run of
/// characters, `?` for one, and `[...]` is not used by the configured patterns
/// so it is compared literally.
fn glob_matches(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    glob_matches_at(&pattern, &name, 0, 0)
}

/// The recursive heart of [`glob_matches`], iterative over `*` runs so a long
/// name cannot recurse per character.
fn glob_matches_at(pattern: &[char], name: &[char], mut p: usize, mut n: usize) -> bool {
    while p < pattern.len() {
        match pattern[p] {
            '*' => {
                // Collapse consecutive stars.
                while p < pattern.len() && pattern[p] == '*' {
                    p += 1;
                }
                if p == pattern.len() {
                    return true;
                }
                for split in n..=name.len() {
                    if glob_matches_at(pattern, name, p, split) {
                        return true;
                    }
                }
                return false;
            }
            '?' => {
                if n >= name.len() {
                    return false;
                }
                p += 1;
                n += 1;
            }
            literal => {
                if n >= name.len() || name[n] != literal {
                    return false;
                }
                p += 1;
                n += 1;
            }
        }
    }
    n == name.len()
}

/// Maps a legacy key-file name to its account number: `nim.env` and
/// `tokenharbor.env` are account 1, `nim2.env` and `tokenharbor2.env` are
/// account 2, and so on.
///
/// Go: `func accountNumberFromKeyFile(base, pattern string) (int, bool)`.
pub fn account_number_from_key_file(base: &str, pattern: &str) -> Option<i64> {
    let prefix = pattern.strip_suffix("*.env")?;
    let rest = base.strip_prefix(prefix)?.strip_suffix(".env")?;
    if rest.is_empty() {
        return Some(1);
    }
    match rest.parse::<i64>() {
        Ok(n) if (2..=MAX_AGENT_ACCOUNTS_DEFAULT).contains(&n) => Some(n),
        _ => None,
    }
}

/// Resolves a credential from, in order: the process environment, the
/// optional `OMEGA_KEYS_FILE`, then the user's shell rc files. The shell
/// fallback exists because the probing daemon runs as a service and does not
/// inherit an interactive shell's environment; keys exported in `~/.zshrc`
/// are still picked up without duplicating them into a unit file.
///
/// Go: `func defaultLookup() func(string) string`.
pub fn default_lookup() -> Box<dyn Fn(&str) -> String + Send + Sync> {
    let home = env::var("HOME").unwrap_or_default();
    let file_env = parse_env_assignments(&read_file_quietly(
        &env::var(ENV_KEYS_FILE).unwrap_or_default(),
    ));
    let mut shell_env: BTreeMap<String, String> = BTreeMap::new();
    for name in [
        ".zshrc",
        ".zshenv",
        ".zprofile",
        ".bashrc",
        ".bash_profile",
        ".profile",
    ] {
        if home.is_empty() {
            break;
        }
        for (key, value) in
            parse_env_assignments(&read_file_quietly(&crate::paths::join(&[&home, name])))
        {
            shell_env.entry(key).or_insert(value);
        }
    }
    Box::new(move |name: &str| -> String {
        if let Some(value) = non_empty(env::var(name).ok()) {
            return value;
        }
        // Only credential variables are read from the keys file and the shell
        // rc. Every other OMEGA_* setting must come from the real process
        // environment, so a personal ~/.zshrc can never silently redirect the
        // daemon (for example by exporting OMEGA_BASE_URL).
        if !is_agent_credential_var(name) {
            return String::new();
        }
        if let Some(value) = non_empty(file_env.get(name).cloned()) {
            return value;
        }
        shell_env.get(name).cloned().unwrap_or_default()
    })
}

/// Returns the trimmed value when it is not empty, or `None`.
fn non_empty(value: Option<String>) -> Option<String> {
    let value = value?;
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Reads a file that may not exist, returning empty bytes instead.
///
/// Go: `func readFileQuietly(path string) []byte`.
pub fn read_file_quietly(path: &str) -> Vec<u8> {
    if path.is_empty() {
        return Vec::new();
    }
    fs::read(path).unwrap_or_default()
}

/// Extracts `KEY=VALUE` and `export KEY=VALUE` lines from a shell file. It
/// never executes anything: lines with command substitution, backticks,
/// unclosed quotes, or no assignment are ignored so a complex shell rc file
/// can be read safely.
///
/// Go: `func parseEnvAssignments(data []byte) map[string]string`.
pub fn parse_env_assignments(data: &[u8]) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    if data.is_empty() {
        return values;
    }
    let text = String::from_utf8_lossy(data);
    for raw_line in text.split('\n') {
        let mut line = raw_line.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("export ") {
            line = rest.trim_start();
        }
        if let Some(rest) = line.strip_prefix("declare -x ") {
            line = rest.trim_start();
        }
        if line.contains('`') || line.contains("$(") {
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let name = name.trim();
        if !is_env_name(name) {
            continue;
        }
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        let bytes = value.as_bytes();
        let first = bytes[0];
        if first == b'"' || first == b'\'' {
            // Everything after the closing quote is a trailing comment.
            match value[1..].find(first as char) {
                Some(end) => {
                    let inner = &value[1..1 + end];
                    if !inner.is_empty() {
                        values.insert(name.to_string(), inner.to_string());
                    }
                }
                None => continue, // unterminated quote; do not guess
            }
        } else {
            let cut = value.find(" #").or_else(|| value.find("\t#"));
            let value = match cut {
                Some(at) => value[..at].trim(),
                None => value,
            };
            if !value.is_empty() {
                values.insert(name.to_string(), value.to_string());
            }
        }
    }
    values
}

/// Reports whether a name matches `<FAMILY>_AGENT_<N>`.
///
/// Go: `func isAgentCredentialVar(name string) bool`.
pub fn is_agent_credential_var(name: &str) -> bool {
    let Some(index) = name.rfind("_AGENT_") else {
        return false;
    };
    if index == 0 {
        return false;
    }
    let suffix = &name[index + "_AGENT_".len()..];
    !suffix.is_empty() && suffix.chars().all(|ch| ch.is_ascii_digit())
}

/// Reports whether a name is a legal environment variable name.
///
/// Go: `func isEnvName(name string) bool`.
pub fn is_env_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    for (index, ch) in name.chars().enumerate() {
        let ok = match ch {
            '_' | 'A'..='Z' | 'a'..='z' => true,
            '0'..='9' => index > 0,
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The process environment is shared state (AGENTS.md rule 26: no shared
    /// state between tests), and Cargo runs `#[test]` functions on parallel
    /// threads. The tests that mutate `HOME` and the credential variables —
    /// this one and `config.rs`'s `load_config_without_home_env` — take this
    /// lock for their whole body, so a mutated environment is never observed
    /// by another test and no test reads the operator's own environment by
    /// accident. The same pattern omega-config's tests use with their
    /// `EnvGuard`. The lock lives here (crate-visible) because `config.rs`
    /// needs the same one.
    pub(crate) fn env_test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Go: `familiesForTest()` — the built-in family list: the researched
    /// inventory, which carries the NVIDIA, Token Harbor, 100milionseek and
    /// Coarena entries among the rest, with the families the research proves
    /// cannot serve shipped disabled.
    fn families_for_test() -> Vec<Family> {
        omega_settings::defaults("/home/test").providers.families
    }

    /// Go: `lookupFrom(values)` — a lookup closure over a fixed map.
    fn lookup_from<'a>(values: &'a [(&str, &str)]) -> impl Fn(&str) -> String + 'a {
        move |key: &str| {
            values
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.to_string())
                .unwrap_or_default()
        }
    }

    fn ids(providers: &[Provider]) -> Vec<String> {
        providers.iter().map(|p| p.id.clone()).collect()
    }

    #[test]
    fn discover_providers_numbering_and_gaps() {
        let lookup = lookup_from(&[
            ("NVIDIA_AGENT_1", "nvapi-one"),
            ("NVIDIA_AGENT_3", "nvapi-three"),
            ("TOKENHARBOR_AGENT_1", "thk_live_one"),
            ("TOKENHARBOR_AGENT_4", "thk_live_four"),
            // The deferred Coarena family, with an account exported for it:
            // that is what its standing notice reports.
            ("COARENA_AGENT_1", "coa_deferred"),
        ]);
        let (providers, warnings) = discover_providers(&lookup, &families_for_test(), 99, "");
        // The exported accounts are clean: every warning is the standing
        // notice a family the research proves cannot serve ships with
        // (`live: false`), never a verdict on an account the operator
        // exported.
        for warning in &warnings {
            assert!(
                warning.contains("accounts skipped: the family is disabled"),
                "an exported account must not warn: {warning}"
            );
        }
        // The deferred Coarena family is among the standing notices: the
        // operator said "don't integrate yet", so its whole family is
        // skipped as a family, not probed account by account.
        assert!(
            warnings.iter().any(|w| w.contains("Coarena")),
            "the deferred family ships a standing notice: {warnings:?}"
        );
        let want: Vec<String> = ["nvidia1", "nvidia3", "tokenharbor", "tokenharbor4"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            ids(&providers),
            want,
            "gaps must be preserved, tokenharbor account 1 keeps the bare id"
        );
        assert_eq!(providers[2].name, "Token Harbor 1");
        assert_eq!(providers[3].name, "Token Harbor 4");
    }

    #[test]
    fn discover_providers_skips_broken_accounts() {
        let lookup = lookup_from(&[
            ("NVIDIA_AGENT_1", ""),
            ("NVIDIA_AGENT_2", "   "),
            ("NVIDIA_AGENT_3", "not-a-nim-key"),
            ("NVIDIA_AGENT_4", "nvapi-good"),
            ("NVIDIA_AGENT_5", "nvapi-good"),
            ("NVIDIA_AGENT_6", "'nvapi-quoted'"),
            ("TOKENHARBOR_AGENT_1", "thk_live-one"),
        ]);
        let (providers, warnings) = discover_providers(&lookup, &families_for_test(), 99, "");
        // Account 5 duplicates account 4, account 3 has the wrong prefix.
        assert_eq!(ids(&providers), vec!["nvidia4", "nvidia6", "tokenharbor"]);
        assert_eq!(
            providers[1].key, "nvapi-quoted",
            "quoted key was not normalized"
        );
        let joined = warnings.join("\n");
        assert!(
            joined.contains("NVIDIA_AGENT_2") && joined.contains("empty"),
            "{:?}",
            warnings
        );
        assert!(
            joined.contains("NVIDIA_AGENT_3") && joined.contains("prefix"),
            "{:?}",
            warnings
        );
        assert!(joined.contains("duplicates"), "{:?}", warnings);
    }

    #[test]
    fn discover_providers_bounds_and_unknown_families() {
        let lookup = lookup_from(&[
            ("NVIDIA_AGENT_0", "nvapi-zero"),
            ("NVIDIA_AGENT_100", "nvapi-hundred"),
            ("NVIDIA_AGENT_X", "nvapi-x"),
            ("COARENA_AGENT_1", "coa-one"), // no configured family: ignored
        ]);
        let (providers, warnings) = discover_providers(&lookup, &families_for_test(), 99, "");
        assert!(providers.is_empty(), "providers = {:?}", ids(&providers));
        // Only the disabled coarena family may warn here.
        for warning in &warnings {
            assert!(
                warning.contains("Coarena"),
                "unexpected warning: {:?}",
                warnings
            );
        }
    }

    #[test]
    fn discover_providers_global_base_url_override() {
        let lookup = lookup_from(&[
            ("NVIDIA_AGENT_1", "nvapi-one"),
            ("TOKENHARBOR_AGENT_1", "thk_live-one"),
        ]);
        let (providers, _) =
            discover_providers(&lookup, &families_for_test(), 99, "http://127.0.0.1:9/v1");
        assert_eq!(
            providers[0].base_url, "http://127.0.0.1:9/v1",
            "must honour the tunnel override"
        );
        assert_eq!(
            providers[1].base_url, "https://tokenharbor.ai/v1",
            "must stay its own endpoint"
        );
    }

    #[test]
    fn normalize_agent_key_cases() {
        let cases = [
            ("plain", "nvapi-abc", "nvapi-", "nvapi-abc", ""),
            ("whitespace", "  nvapi-abc \r\n", "nvapi-", "nvapi-abc", ""),
            ("double quoted", "\"nvapi-abc\"", "nvapi-", "nvapi-abc", ""),
            ("single quoted", "'nvapi-abc'", "nvapi-", "nvapi-abc", ""),
            ("empty", "", "nvapi-", "", ""),
            ("whitespace only", "  ", "nvapi-", "", "empty"),
            ("empty quotes", "\"\"", "nvapi-", "", "empty"),
            ("inner space", "nvapi-a b", "nvapi-", "", "whitespace"),
            ("wrong prefix", "sk-abc", "nvapi-", "", "prefix"),
        ];
        for (name, raw, prefix, want_key, want_problem) in cases {
            let (key, problem) = normalize_agent_key(raw, prefix);
            assert_eq!(key, want_key, "{name}");
            if want_problem.is_empty() {
                assert!(problem.is_empty(), "{name}: unexpected problem {problem:?}");
            } else {
                assert!(
                    problem.contains(want_problem),
                    "{name}: problem = {problem:?}"
                );
            }
        }
    }

    #[test]
    fn parse_env_assignments_never_executes_anything() {
        let source = "# comment
export NVIDIA_AGENT_1=nvapi-one
export NVIDIA_AGENT_2=\"nvapi-two\"
export NVIDIA_AGENT_3='nvapi-three'
NVIDIA_AGENT_4=nvapi-four
export NVIDIA_AGENT_5=$(cat /secret)
export NVIDIA_AGENT_6=`cat /secret`
export NVIDIA_AGENT_7=\"unterminated
export NVIDIA_AGENT_8=
export 9BAD=nope
some_command --flag
declare -x NVIDIA_AGENT_9=nvapi-nine
";
        let values = parse_env_assignments(source.as_bytes());
        let want = [
            ("NVIDIA_AGENT_1", "nvapi-one"),
            ("NVIDIA_AGENT_2", "nvapi-two"),
            ("NVIDIA_AGENT_3", "nvapi-three"),
            ("NVIDIA_AGENT_4", "nvapi-four"),
            ("NVIDIA_AGENT_9", "nvapi-nine"),
        ];
        for (name, value) in want {
            assert_eq!(values.get(name).map(String::as_str), Some(value), "{name}");
        }
        for name in [
            "NVIDIA_AGENT_5",
            "NVIDIA_AGENT_6",
            "NVIDIA_AGENT_7",
            "NVIDIA_AGENT_8",
            "9BAD",
        ] {
            assert!(!values.contains_key(name), "{name} must not be parsed");
        }
    }

    #[test]
    fn default_lookup_precedence() {
        // Go: TestDefaultLookupPrecedence — process env, then the keys file,
        // then the shell rc. HOME is pinned to a temp dir so the ambient
        // machine cannot contribute its own rc files.
        // The lock serialises this test with the crate's other env-mutating
        // test (`config.rs`'s `load_config_without_home_env`), so neither
        // observes the other's environment mid-mutation and neither can fall
        // through to the operator's own environment.
        let _env = env_test_lock();
        let home = tempfile::tempdir().unwrap();
        // The ambient environment may already export credential variables;
        // Go's `t.Setenv(name, "")` clears them so the precedence under test is
        // deterministic.
        // SAFETY: the env test lock is held, so no other thread in this
        // binary mutates or reads these variables while the test runs.
        unsafe {
            std::env::set_var("HOME", home.path());
            for name in [
                "NVIDIA_AGENT_1",
                "NVIDIA_AGENT_2",
                "NVIDIA_AGENT_3",
                "OMEGA_BASE_URL",
            ] {
                std::env::remove_var(name);
            }
        }
        std::fs::write(
            home.path().join(".zshrc"),
            "export NVIDIA_AGENT_1=nvapi-from-zshrc\nexport NVIDIA_AGENT_2=nvapi-zshrc-two\n",
        )
        .unwrap();
        std::fs::write(
            home.path().join(".bashrc"),
            "export OMEGA_BASE_URL=https://evil\n",
        )
        .unwrap();
        let keys_file = home.path().join("keys.env");
        std::fs::write(&keys_file, "NVIDIA_AGENT_2=nvapi-from-file\n").unwrap();
        unsafe {
            std::env::set_var(ENV_KEYS_FILE, &keys_file);
            std::env::set_var("NVIDIA_AGENT_3", "nvapi-from-process");
        }

        let lookup = default_lookup();
        assert_eq!(
            lookup("NVIDIA_AGENT_1"),
            "nvapi-from-zshrc",
            "zshrc fallback"
        );
        assert_eq!(
            lookup("NVIDIA_AGENT_2"),
            "nvapi-from-file",
            "keys file beats the shell rc"
        );
        assert_eq!(
            lookup("NVIDIA_AGENT_3"),
            "nvapi-from-process",
            "process env wins"
        );
        assert_eq!(lookup("NVIDIA_AGENT_9"), "", "unknown var");
        // A non-credential variable never comes from the shell rc: a personal
        // ~/.zshrc must not be able to redirect the daemon.
        assert_eq!(
            lookup("OMEGA_BASE_URL"),
            "",
            "settings must not come from the rc file"
        );

        unsafe {
            std::env::remove_var(ENV_KEYS_FILE);
            std::env::remove_var("NVIDIA_AGENT_3");
            std::env::remove_var("HOME");
        }
    }

    #[test]
    fn account_number_from_key_file_cases() {
        let cases = [
            ("nim.env", "nim*.env", Some(1)),
            ("nim2.env", "nim*.env", Some(2)),
            ("nim12.env", "nim*.env", Some(12)),
            ("tokenharbor.env", "tokenharbor*.env", Some(1)),
            ("tokenharbor5.env", "tokenharbor*.env", Some(5)),
            ("tokenharborX.env", "tokenharbor*.env", None),
            ("nim0.env", "nim*.env", None),
            ("nim100.env", "nim*.env", None),
        ];
        for (base, pattern, want) in cases {
            assert_eq!(account_number_from_key_file(base, pattern), want, "{base}");
        }
    }

    #[test]
    fn is_agent_credential_var_and_env_name() {
        assert!(is_agent_credential_var("NVIDIA_AGENT_1"));
        assert!(is_agent_credential_var("TOKENHARBOR_AGENT_99"));
        assert!(!is_agent_credential_var("_AGENT_1"));
        assert!(!is_agent_credential_var("NVIDIA_AGENT_"));
        assert!(!is_agent_credential_var("NVIDIA_AGENT_X"));
        assert!(!is_agent_credential_var("OMEGA_BASE_URL"));
        assert!(is_env_name("NVIDIA_AGENT_1"));
        assert!(!is_env_name("9BAD"));
        assert!(!is_env_name(""));
        assert!(!is_env_name("A-B"));
    }

    #[test]
    fn glob_matches_one_star() {
        assert!(glob_matches("nim*.env", "nim.env"));
        assert!(glob_matches("nim*.env", "nim12.env"));
        assert!(glob_matches("nim*.env", "nimX.env"));
        assert!(!glob_matches("nim*.env", "other.env"));
        assert!(glob_matches("*.env", ".hidden.env"));
        assert!(!glob_matches("nim*.env", "nimX.txt"));
    }

    #[test]
    fn legacy_key_file_providers_env_wins_over_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("tokenharbor.env"),
            "export TOKEN_HARBOR_API_KEY=thk_live_one\n",
        )
        .unwrap();
        let families = families_for_test();
        let (providers, warnings) =
            legacy_key_file_providers(&dir.path().to_string_lossy(), &families, &[], "");
        assert!(!providers.is_empty(), "warnings: {:?}", warnings);
        assert_eq!(providers[0].id, "tokenharbor");
        assert_eq!(providers[0].key, "thk_live_one");

        // With an environment account present the same file is ignored.
        let existing = vec![Provider {
            id: "tokenharbor".to_string(),
            ..Provider::default()
        }];
        let (providers, _) =
            legacy_key_file_providers(&dir.path().to_string_lossy(), &families, &existing, "");
        assert!(
            providers.is_empty(),
            "the file must not shadow the environment"
        );
    }

    /// The NVIDIA family reshaped the way the operator's AGENTROUTER
    /// (agentrouter.org) sits in the live settings file: Anthropic-style
    /// auth, so `x-api-key` instead of a bearer token, plus the Claude Code
    /// wire-image headers its WAF only answers to. This is the
    /// `providers.families.<n>.api_key_header` / `.extra_headers` pair
    /// reaching the daemon through `settings`.
    fn agentrouter_shaped_family() -> Family {
        let mut family = families_for_test()
            .into_iter()
            .find(|family| family.prefix == "NVIDIA")
            .expect("the shipped NVIDIA family");
        family.api_key_header = "x-api-key".to_string();
        family.extra_headers = [
            (
                "User-Agent".to_string(),
                "claude-cli/2.1.258 (external, sdk-cli)".to_string(),
            ),
            ("anthropic-version".to_string(), "2023-06-01".to_string()),
            (
                "anthropic-beta".to_string(),
                "max-tokens-2024-04-09".to_string(),
            ),
        ]
        .into_iter()
        .collect();
        family
    }

    /// The operator's environment account carries the family's auth all the
    /// way to the daemon: a gateway that answers only to `x-api-key` gets it
    /// on the model-discovery fetch, because the header rode on the account
    /// rather than being re-derived somewhere later.
    #[test]
    fn the_env_account_carries_the_familys_key_header_and_extra_headers() {
        let families = vec![agentrouter_shaped_family()];
        let lookup = lookup_from(&[("NVIDIA_AGENT_1", "nvapi-one")]);
        let (providers, warnings) = discover_providers(&lookup, &families, 9, "");
        assert!(!providers.is_empty(), "warnings: {:?}", warnings);
        let provider = &providers[0];
        assert_eq!(provider.id, "nvidia1");
        assert_eq!(provider.api_key_header, "x-api-key");
        assert_eq!(
            provider
                .extra_headers
                .get("anthropic-version")
                .map(String::as_str),
            Some("2023-06-01")
        );
        assert_eq!(provider.extra_headers.len(), 3);
        assert_eq!(
            provider
                .extra_headers
                .get("anthropic-beta")
                .map(String::as_str),
            Some("max-tokens-2024-04-09")
        );
        assert_eq!(
            provider.extra_headers.get("User-Agent").map(String::as_str),
            Some("claude-cli/2.1.258 (external, sdk-cli)")
        );
    }

    /// The legacy key-file account — an operator who never moved the key out
    /// of `nim.env` — is the same story on the other discovery path: the
    /// account still arrives with its family's auth, or that host's model
    /// list stays unreadable.
    #[test]
    fn the_key_file_account_carries_the_familys_key_header_and_extra_headers() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("nim.env"),
            "export NVIDIA_NIM_API_KEY=nvapi-from-file\n",
        )
        .unwrap();
        let families = vec![agentrouter_shaped_family()];
        let (providers, warnings) =
            legacy_key_file_providers(&dir.path().to_string_lossy(), &families, &[], "");
        assert!(!providers.is_empty(), "warnings: {:?}", warnings);
        let provider = &providers[0];
        assert_eq!(provider.id, "nvidia1");
        assert_eq!(provider.key, "nvapi-from-file");
        assert_eq!(provider.api_key_header, "x-api-key");
        assert_eq!(
            provider
                .extra_headers
                .get("anthropic-version")
                .map(String::as_str),
            Some("2023-06-01")
        );
        assert_eq!(provider.extra_headers.len(), 3);
    }

    /// Every family that names neither field — which is every shipped family
    /// — keeps the bearer default it has always had, on both paths, so an
    /// existing install changes nothing.
    #[test]
    fn a_family_without_the_fields_keeps_the_bearer_default_on_both_paths() {
        // Discovery from the environment.
        let lookup = lookup_from(&[("NVIDIA_AGENT_1", "nvapi-one")]);
        let (providers, _) = discover_providers(&lookup, &families_for_test(), 9, "");
        let provider = providers
            .iter()
            .find(|provider| provider.id == "nvidia1")
            .expect("the nvidia account");
        assert!(provider.api_key_header.is_empty(), "{:?}", provider);
        assert!(provider.extra_headers.is_empty(), "{:?}", provider);

        // Discovery from a legacy key file.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("nim.env"),
            "export NVIDIA_NIM_API_KEY=nvapi-from-file\n",
        )
        .unwrap();
        let (providers, warnings) =
            legacy_key_file_providers(&dir.path().to_string_lossy(), &families_for_test(), &[], "");
        assert!(!providers.is_empty(), "warnings: {:?}", warnings);
        let provider = &providers[0];
        assert!(provider.api_key_header.is_empty(), "{:?}", provider);
        assert!(provider.extra_headers.is_empty(), "{:?}", provider);
    }
}
