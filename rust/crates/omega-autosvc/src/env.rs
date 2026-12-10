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

use omega_settings::Family;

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
            warnings.push(format!(
                "{} accounts skipped: the family is disabled in settings",
                family.display_name
            ));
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