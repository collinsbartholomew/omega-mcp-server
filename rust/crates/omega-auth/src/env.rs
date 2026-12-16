//! Per-family provider key resolution.
//!
//! Port of `omega/internal/autosvc/env.go`: the daemon scans
//! `<FAMILY>_AGENT_<n>` variables per configured family, normalizes each
//! credential, skips malformed accounts with a warning, preserves account
//! numbering gaps, and falls back to the optional keys file and shell rc
//! files. Every malformed account is skipped with a warning instead of
//! taking the working ones down with it.

use std::collections::HashMap;
use std::path::Path;

use omega_settings::settings::Family;

/// One discovered provider account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub key: String,
    pub key_var: String,
    pub key_file: Option<String>,
    pub key_prefix: String,
    pub models_policy: String,
    pub base_url: String,
    pub client_base_url: String,
    pub primary: String,
    pub small: String,
    pub free_only: bool,
    pub default_max_tokens: i64,
    pub reasoning_effort: String,
    pub tier_url: String,
    pub free_suffix: bool,
    pub free_models_field: bool,
    pub has_pricing: bool,
    pub wire_api: String,
}

/// How many accounts to scan when the settings file does not override it.
const MAX_AGENT_ACCOUNTS_DEFAULT: i32 = 99;
const ENV_KEYS_FILE: &str = "OMEGA_KEYS_FILE";

/// Builds a provider id. Account 1 of a `BareFirstID` family keeps the
/// historical bare id ("tokenharbor"); every other account carries its number.
fn provider_id(family: &Family, n: i32) -> String {
    let mut id = family.prefix.to_ascii_lowercase();
    if n > 1 || !family.bare_first_id {
        id.push_str(&n.to_string());
    }
    id
}

/// Resolves the endpoint for a family, honouring the global
/// `autoservices.base_url` override where the family opts into it (NVIDIA).
fn family_base_url(family: &Family, global_base_url: &str) -> String {
    if family.use_global_base_url && !global_base_url.trim().is_empty() {
        return global_base_url.trim().to_string();
    }
    family.base_url.trim().to_string()
}

/// Scans `<FAMILY>_AGENT_<n>` for every enabled family and returns the usable
/// providers plus human-readable warnings for the accounts it had to skip.
/// Providers are returned in family order, then account number.
pub fn discover_providers(
    lookup: &dyn Fn(&str) -> String,
    families: &[Family],
    max_accounts: i32,
    global_base_url: &str,
) -> (Vec<Provider>, Vec<String>) {
    let max_accounts = if max_accounts < 1 {
        MAX_AGENT_ACCOUNTS_DEFAULT
    } else {
        max_accounts
    };
    let mut providers = Vec::new();
    let mut warnings = Vec::new();
    for family in families {
        if !family.enabled {
            warnings.push(format!(
                "{} accounts skipped: the family is disabled in settings",
                family.display_name
            ));
            continue;
        }
        let base_url = family_base_url(family, global_base_url);
        let mut client_base_url = family.client_base_url.trim().to_string();
        if client_base_url.is_empty() {
            client_base_url = family.base_url.trim().to_string();
        }

        let mut seen_keys: HashMap<String, String> = HashMap::with_capacity(8);
        for n in 1..=max_accounts {
            let var_name = format!("{}_AGENT_{}", family.prefix.to_ascii_uppercase(), n);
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
                key_file: None,
                key_prefix: family.key_prefix.clone(),
                models_policy: family.models.clone(),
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
pub fn normalize_agent_key(raw: &str, key_prefix: &str) -> (String, String) {
    let mut trimmed = raw.trim_end_matches('\r').trim().to_string();
    if trimmed.is_empty() {
        if !raw.is_empty() {
            return (String::new(), "is empty (only whitespace)".to_string());
        }
        return (String::new(), String::new());
    }
    trimmed = strip_matching_quotes(&trimmed);
    trimmed = trimmed.trim().to_string();
    if trimmed.is_empty() {
        return (String::new(), "is empty after removing quotes".to_string());
    }
    if trimmed.contains(' ')
        || trimmed.contains('\t')
        || trimmed.contains('\r')
        || trimmed.contains('\n')
    {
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
    (trimmed, String::new())
}

fn strip_matching_quotes(value: &str) -> String {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return value[1..bytes.len() - 1].to_string();
        }
    }
    value.to_string()
}

/// Maps a legacy key file name to its account number:
/// `nim.env` and `tokenharbor.env` are account 1, `nim2.env` and
/// `tokenharbor2.env` are account 2, and so on.
pub fn account_number_from_key_file(base: &str, pattern: &str) -> (i32, bool) {
    let prefix = pattern.strip_suffix("*.env").unwrap_or(pattern);
    let rest = base
        .strip_prefix(prefix)
        .and_then(|r| r.strip_suffix(".env"))
        .unwrap_or(base);
    if rest.is_empty() {
        return (1, true);
    }
    let n: i32 = match rest.parse() {
        Ok(n) => n,
        Err(_) => return (0, false),
    };
    if !(2..=MAX_AGENT_ACCOUNTS_DEFAULT).contains(&n) {
        return (0, false);
    }
    (n, true)
}

/// Resolves a credential from, in order: the process environment, the
/// optional `OMEGA_KEYS_FILE`, then the user's shell rc files.
pub fn default_lookup() -> Box<dyn Fn(&str) -> String + Send + Sync> {
    let home = std::env::var("HOME").unwrap_or_default();
    let file_env = parse_env_assignments(&read_file_quietly(
        std::env::var(ENV_KEYS_FILE).ok().as_deref().unwrap_or(""),
    ));
    let mut shell_env: HashMap<String, String> = HashMap::new();
    if !home.is_empty() {
        for name in [
            ".zshrc",
            ".zshenv",
            ".zprofile",
            ".bashrc",
            ".bash_profile",
            ".profile",
        ] {
            if let Ok(data) = std::fs::read(Path::new(&home).join(name)) {
                for (key, value) in parse_env_assignments(&data) {
                    shell_env.entry(key).or_insert(value);
                }
            }
        }
    }
    let is_agent = move |name: &str| is_agent_credential_var(name);
    Box::new(move |name: &str| -> String {
        if let Ok(value) = std::env::var(name)
            && !value.trim().is_empty()
        {
            return value.trim().to_string();
        }
        // Only credential variables are read from the keys file and the shell
        // rc. Every other OMEGA_* setting must come from the real process
        // environment.
        if !is_agent(name) {
            return String::new();
        }
        if let Some(value) = file_env.get(name)
            && !value.trim().is_empty()
        {
            return value.trim().to_string();
        }
        shell_env.get(name).cloned().unwrap_or_default()
    })
}

fn read_file_quietly(path: &str) -> Vec<u8> {
    if path.is_empty() {
        return Vec::new();
    }
    std::fs::read(path).unwrap_or_default()
}

/// Parses `KEY=VALUE` and `export KEY=VALUE` lines from a shell file. It never
/// executes anything: lines with command substitution, backticks, unclosed
/// quotes, or no assignment are ignored.
pub fn parse_env_assignments(data: &[u8]) -> HashMap<String, String> {
    let mut values: HashMap<String, String> = HashMap::new();
    if data.is_empty() {
        return values;
    }
    let text = String::from_utf8_lossy(data);
    for raw_line in text.split('\n') {
        let mut line = raw_line.trim_end_matches('\r').trim().to_string();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        line = line.strip_prefix("export ").unwrap_or(&line).to_string();
        line = line
            .strip_prefix("declare -x ")
            .unwrap_or(&line)
            .to_string();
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
        let mut value = value.trim().to_string();
        if value.is_empty() {
            continue;
        }
        if let Some(quote) = value.chars().next() {
            if quote == '"' || quote == '\'' {
                let end = value[1..].find(quote);
                match end {
                    Some(end) => value = value[1..=end].to_string(),
                    None => continue, // unterminated quote; do not guess
                }
            } else if let Some(cut) = value.find(" #") {
                value = value[..cut].trim().to_string();
            } else if let Some(cut) = value.find("\t#") {
                value = value[..cut].trim().to_string();
            }
        }
        if value.is_empty() {
            continue;
        }
        values.insert(name.to_string(), value);
    }
    values
}

/// Reports whether a name matches `<FAMILY>_AGENT_<N>`.
pub fn is_agent_credential_var(name: &str) -> bool {
    let Some(idx) = name.rfind("_AGENT_") else {
        return false;
    };
    if idx == 0 {
        return false;
    }
    let suffix = &name[idx + "_AGENT_".len()..];
    if suffix.is_empty() {
        return false;
    }
    suffix.bytes().all(|b: u8| b.is_ascii_digit())
}

fn is_env_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    for (i, c) in name.chars().enumerate() {
        match c {
            '_' | 'A'..='Z' | 'a'..='z' => {}
            '0'..='9' if i > 0 => {}
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn families_for_test() -> Vec<Family> {
        // Mirror of Go `familiesForTest`: `settings.Defaults(...).Providers.Families`.
        omega_settings::defaults("/home/test").providers.families
    }

    fn lookup_from(map: HashMap<String, String>) -> Box<dyn Fn(&str) -> String> {
        Box::new(move |name: &str| map.get(name).cloned().unwrap_or_default())
    }

    #[test]
    fn discover_providers_numbering_and_gaps() {
        let lookup = lookup_from(HashMap::from([
            ("NVIDIA_AGENT_1".to_string(), "nvapi-one".to_string()),
            ("NVIDIA_AGENT_3".to_string(), "nvapi-three".to_string()),
            (
                "TOKENHARBOR_AGENT_1".to_string(),
                "thk_live_one".to_string(),
            ),
            (
                "TOKENHARBOR_AGENT_4".to_string(),
                "thk_live_four".to_string(),
            ),
        ]));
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
        let ids: Vec<String> = providers.iter().map(|p| p.id.clone()).collect();
        assert_eq!(
            ids,
            vec!["nvidia1", "nvidia3", "tokenharbor", "tokenharbor4"],
            "gaps must be preserved, tokenharbor account 1 keeps the bare id"
        );
        assert_eq!(providers[2].name, "Token Harbor 1");
        assert_eq!(providers[3].name, "Token Harbor 4");
    }

    #[test]
    fn discover_providers_skips_broken_accounts() {
        let lookup = lookup_from(HashMap::from([
            ("NVIDIA_AGENT_1".to_string(), "".to_string()),
            ("NVIDIA_AGENT_2".to_string(), "   ".to_string()),
            ("NVIDIA_AGENT_3".to_string(), "not-a-nim-key".to_string()),
            ("NVIDIA_AGENT_4".to_string(), "nvapi-good".to_string()),
            ("NVIDIA_AGENT_5".to_string(), "nvapi-good".to_string()),
            ("NVIDIA_AGENT_6".to_string(), "'nvapi-quoted'".to_string()),
            (
                "TOKENHARBOR_AGENT_1".to_string(),
                "thk_live-one".to_string(),
            ),
        ]));
        let (providers, warnings) = discover_providers(&lookup, &families_for_test(), 99, "");
        let ids: Vec<String> = providers.iter().map(|p| p.id.clone()).collect();
        assert_eq!(ids, vec!["nvidia4", "nvidia6", "tokenharbor"]);
        assert_eq!(providers[1].key, "nvapi-quoted");
        let joined = warnings.join("\n");
        assert!(joined.contains("NVIDIA_AGENT_2") && joined.contains("empty"));
        assert!(joined.contains("NVIDIA_AGENT_3") && joined.contains("prefix"));
        assert!(joined.contains("duplicates"));
    }

    /// The scenario an operator hits when a stale shell export outlives the
    /// family it belonged to: account numbers outside the bound, a
    /// non-numbered spelling, and a key whose family prefix the inventory
    /// does not carry at all. None of them may produce a provider, and the
    /// only warnings are the standing disabled-family notices — an unknown
    /// family is not scanned, so its key is neither probed nor condemned.
    #[test]
    fn discover_providers_bounds_and_unknown_families() {
        let lookup = lookup_from(HashMap::from([
            ("NVIDIA_AGENT_0".to_string(), "nvapi-zero".to_string()),
            ("NVIDIA_AGENT_100".to_string(), "nvapi-hundred".to_string()),
            ("NVIDIA_AGENT_X".to_string(), "nvapi-x".to_string()),
            // A family the inventory does not carry. (Coarena is NOT the
            // unknown family: it ships as a complete entry with
            // `live: false`, so its accounts are skipped as a family and
            // noticed as one — the standing-notice case asserted above.)
            ("NOTAFAMILY_AGENT_1".to_string(), "coa-one".to_string()),
        ]));
        let (providers, warnings) = discover_providers(&lookup, &families_for_test(), 99, "");
        assert!(providers.is_empty(), "providers = {:?}", providers);
        for warning in &warnings {
            assert!(
                warning.contains("accounts skipped: the family is disabled"),
                "only the standing disabled-family notices are allowed: {warning}"
            );
        }
    }

    #[test]
    fn discover_providers_global_base_url_override() {
        let lookup = lookup_from(HashMap::from([
            ("NVIDIA_AGENT_1".to_string(), "nvapi-one".to_string()),
            (
                "TOKENHARBOR_AGENT_1".to_string(),
                "thk_live-one".to_string(),
            ),
        ]));
        let (providers, _) =
            discover_providers(&lookup, &families_for_test(), 99, "http://127.0.0.1:9/v1");
        assert_eq!(providers[0].base_url, "http://127.0.0.1:9/v1");
        assert_eq!(
            providers[1].base_url, "https://tokenharbor.ai/v1",
            "tokenharbor base URL must stay its own endpoint"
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
            assert_eq!(key, want_key, "case {name}: key");
            if want_problem.is_empty() {
                assert!(
                    problem.is_empty(),
                    "case {name}: unexpected problem {problem:?}"
                );
            } else {
                assert!(
                    problem.contains(want_problem),
                    "case {name}: problem {problem:?} does not mention {want_problem:?}"
                );
            }
        }
    }

    #[test]
    fn parse_env_assignments_cases() {
        let source = r#"# comment
export NVIDIA_AGENT_1=nvapi-one
export NVIDIA_AGENT_2="nvapi-two"
export NVIDIA_AGENT_3='nvapi-three'
NVIDIA_AGENT_4=nvapi-four
export NVIDIA_AGENT_5=$(cat /secret)
export NVIDIA_AGENT_6=`cat /secret`
export NVIDIA_AGENT_7="unterminated
export NVIDIA_AGENT_8=
export 9BAD=nope
some_command --flag
declare -x NVIDIA_AGENT_9=nvapi-nine
"#;
        let values = parse_env_assignments(source.as_bytes());
        let want = HashMap::from([
            ("NVIDIA_AGENT_1".to_string(), "nvapi-one".to_string()),
            ("NVIDIA_AGENT_2".to_string(), "nvapi-two".to_string()),
            ("NVIDIA_AGENT_3".to_string(), "nvapi-three".to_string()),
            ("NVIDIA_AGENT_4".to_string(), "nvapi-four".to_string()),
            ("NVIDIA_AGENT_9".to_string(), "nvapi-nine".to_string()),
        ]);
        for (name, value) in &want {
            assert_eq!(
                values.get(name).map(String::as_str),
                Some(value.as_str()),
                "{name}"
            );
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
    fn account_number_from_key_file_cases() {
        let cases = [
            ("nim.env", "nim*.env", 1, true),
            ("nim2.env", "nim*.env", 2, true),
            ("nim12.env", "nim*.env", 12, true),
            ("tokenharbor.env", "tokenharbor*.env", 1, true),
            ("tokenharbor5.env", "tokenharbor*.env", 5, true),
            ("tokenharborX.env", "tokenharbor*.env", 0, false),
            ("nim0.env", "nim*.env", 0, false),
            ("nim100.env", "nim*.env", 0, false),
        ];
        for (base, pattern, want, want_ok) in cases {
            let (got, ok) = account_number_from_key_file(base, pattern);
            assert_eq!(
                (got, ok),
                (want, want_ok),
                "{base} -> {got},{ok} want {want},{want_ok}"
            );
        }
    }
}
