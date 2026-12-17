//! The `register` command, ported from `internal/autosvc/register.go`.
//!
//! `register` is the one command that takes credentials for any number of
//! providers and lets the tool do the rest: the keys are stored in the
//! machine-local keys file the daemon already reads, the accounts are
//! discovered from them on the next load, and every client config, allowlist
//! and the bridge catalog are rewritten from there.
//!
//! ```text
//! omega-auto-services register 'provider("nvidia") key("nvapi-...")' \
//!   'provider("hms") key("hms-...")'
//! ```
//!
//! A provider given more than once fills the next account slot, so six
//! 100milionseek keys register as hms1..hms6 exactly as the
//! `<PROVIDER>_AGENT_<n>` convention (AGENTS.md rule 45) describes.
//!
//! ## Where the key lands
//!
//! The key is written into the managed keys file (`providers.keys_file`, or
//! `keys.env` next to the settings file when the setting is empty) through
//! [`crate::envrefresh::backup_and_write`] — the managed writer every client
//! writer already uses, so a register keeps the previous file as a `.bak` and
//! never loses the keys it already holds. `env refresh` reads the same file,
//! so the credential is exported into the operator's shell rc block without a
//! second step.
//!
//! ## One documented deviation from Go
//!
//! Go's `nextAccountVar` returns the first free slot and the caller
//! overwrites whatever that slot holds once all 99 are taken, and it treats a
//! key that is already registered as an informational log line. This port
//! refuses both instead, because overwriting the first slot would silently
//! destroy a credential and a duplicate key double-spends the same quota. The
//! refusal reuses the wording and exit code `providers add` answers a
//! duplicate prefix with (see [`duplicate_key_error`] and
//! [`crate::configcmd`]'s `duplicate_prefix_error`): a plain stderr message
//! and exit status 1.

use std::io::Write;

use omega_logging::{Attr, Logger};
use omega_settings::settings::Family;

use crate::config::Config;

/// The usage text Go's `registerUsage` carries.
pub const REGISTER_USAGE: &str = concat!(
    "usage: omega-auto-services register 'provider(\"nvidia\") key(\"nvapi-...\")' [...]\n",
    "       omega-auto-services register --list          # show what is registered (keys redacted)\n",
    "\n",
    "Each argument takes a provider name (display name, family prefix or family id)\n",
    "and the key for one account. A provider named more than once fills the next\n",
    "account slot, so the six 100milionseek keys become hms1..hms6. Keys are stored\n",
    "in the machine-local keys file and every client config is rewritten after.",
);

/// The highest account number a family can grow to, matching Go's
/// `maxAccountSlots` and the discovery scan's own bound.
pub const MAX_ACCOUNT_SLOTS: usize = 99;

/// One parsed provider/key pair.
///
/// Go: `type registerEntry struct`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisterEntry {
    /// The provider as the operator named it (display name, prefix or id).
    pub provider: String,
    /// The account key for that provider.
    pub key: String,
}

/// Parses `provider("name") key("value")`, tolerating the quoting and spacing
/// a shell leaves behind. It names the offending argument, because a mistyped
/// command that silently registers nothing is worse than a loud failure.
///
/// Go: `func parseRegisterEntry(arg string) (registerEntry, error)`.
///
/// # Errors
///
/// The error of a missing or unclosed `provider("...")`/`key("...")`, or of a
/// pair where one of them carries no value.
pub fn parse_register_entry(arg: &str) -> Result<RegisterEntry, String> {
    let provider = register_field(arg, "provider")?;
    let key = register_field(arg, "key")?;
    if provider.is_empty() || key.is_empty() {
        return Err(format!(
            "{:?}: both provider() and key() must carry a value",
            arg
        ));
    }
    Ok(RegisterEntry { provider, key })
}

/// Extracts the value of `name("value")` from one argument.
///
/// Go: `func registerField(arg, name string) (string, error)`. Like Go, the
/// search runs over the lowercased argument while the slice is taken from the
/// original, so the two agree for every name an operator types.
fn register_field(arg: &str, name: &str) -> Result<String, String> {
    let lower = arg.to_lowercase();
    let needle = format!("{}(", name);
    let Some(at) = lower.find(&needle) else {
        return Err(format!("{:?}: missing {}(\"...\")", arg, name));
    };
    let rest = &arg[at + needle.len()..];
    let Some((value, _)) = rest.split_once(')') else {
        return Err(format!("{:?}: {}(\"...\") is not closed", arg, name));
    };
    // A value may be wrapped in either quote style, with or without padding.
    let value = value.trim().trim_matches(|ch| ch == '"' || ch == '\'');
    Ok(value.to_string())
}

/// The family list the register command matches names against, in a stable
/// order.
///
/// Go: `func registerFamilies(s settings.Settings) []settings.Family`.
pub fn register_families(settings: &omega_settings::Settings) -> Vec<Family> {
    let mut families = settings.providers.families.clone();
    families.sort_by(|left, right| left.display_name.cmp(&right.display_name));
    families
}

/// The names a provider may be given as, for the "unknown provider" refusal.
///
/// Go: `func registerFamilyNames(families []settings.Family) []string`.
pub fn register_family_names(families: &[Family]) -> Vec<&str> {
    families
        .iter()
        .map(|family| family.display_name.as_str())
        .collect()
}

/// Resolves a user-provided provider name to a family. Display name and prefix
/// both work, case-insensitively, because an operator types "nvidia", "HMS" or
/// "100milionseek" interchangeably.
///
/// Go: `func registerFamily(families []settings.Family, name string)
/// (settings.Family, bool)`. Go's candidate list spells the prefix twice, which
/// matches nothing a second time; this port names each distinct spelling once.
pub fn register_family<'a>(families: &'a [Family], name: &str) -> Option<&'a Family> {
    let want = name.trim().to_lowercase();
    families.iter().find(|family| {
        [family.display_name.as_str(), family.prefix.as_str()]
            .iter()
            .any(|candidate| candidate.trim().to_lowercase() == want)
    })
}

/// Reports why a key does not fit its family, or an empty string when it does.
/// A mismatched key is a warning, not a refusal: the provider may accept a
/// format this tool has not seen, and refusing would block a working key.
///
/// Go: `func registerKeyProblem(key string, family settings.Family) string`.
pub fn register_key_problem(key: &str, family: &Family) -> String {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return "the key is empty".to_string();
    }
    let prefix = family.key_prefix.trim();
    if !prefix.is_empty() && !trimmed.starts_with(prefix) {
        return format!(
            "expected the {} prefix; the provider may answer 401",
            prefix
        );
    }
    if trimmed.contains([' ', '\t', '\r', '\n']) {
        return "the key contains whitespace".to_string();
    }
    String::new()
}

/// The refusal a provider name no family claims answers. Pure, so the
/// wording is a test rather than a log line nobody reads.
fn unknown_provider_error(provider: &str, families: &[Family]) -> String {
    format!(
        "unknown provider {:?}; known: {}",
        provider,
        register_family_names(families).join(", ")
    )
}

/// The refusal a key that is already registered answers. It reuses the shape
/// of `providers add`'s duplicate refusal — name what already holds the slot,
/// name the index, name what to do instead — because a silent second
/// registration of the same key double-spends one account's quota.
///
/// Pure, so the wording is a test rather than a log line nobody reads.
fn duplicate_key_error(provider: &str, var_name: &str, account: usize) -> String {
    format!(
        "provider family {} is already registered: {} already carries this key (account {}); remove it from the keys file, or register a different key",
        provider, var_name, account
    )
}

/// Picks the variable name a new account for this family takes: the first
/// `<PREFIX>_AGENT_<n>` slot that is neither in the keys file nor already in
/// the environment, so registering a second key never overwrites the first.
///
/// Go: `func nextAccountVar(path string, existing map[string]string, family
/// settings.Family) (string, string)`.
///
/// # Errors
///
/// The [`duplicate_key_error`] refusal when this family already carries the
/// key, or the "no free account slot" refusal once every slot is taken.
fn resolve_account_var(
    existing: &std::collections::BTreeMap<String, String>,
    family: &Family,
    key: &str,
    lookup: &dyn Fn(&str) -> String,
) -> Result<String, String> {
    let prefix = family.prefix.trim().to_uppercase();
    // A duplicate first: the same key may not occupy two slots of one family.
    for account in 1..=MAX_ACCOUNT_SLOTS {
        let var_name = format!("{}_AGENT_{}", prefix, account);
        if existing.get(&var_name).map(String::as_str) == Some(key) {
            return Err(duplicate_key_error(
                &family.display_name,
                &var_name,
                account,
            ));
        }
    }
    for account in 1..=MAX_ACCOUNT_SLOTS {
        let var_name = format!("{}_AGENT_{}", prefix, account);
        if existing.contains_key(&var_name) {
            continue;
        }
        if !lookup(&var_name).trim().is_empty() {
            continue;
        }
        return Ok(var_name);
    }
    Err(format!(
        "provider family {} has no free account slot: {}_AGENT_1 through {}_AGENT_{} are all registered",
        family.display_name, prefix, prefix, MAX_ACCOUNT_SLOTS
    ))
}

/// The machine-local keys file the tool owns: next to the settings file, so a
/// machine's credentials never travel with the repository.
///
/// Go: `func defaultKeysFilePath(cfg Config) string`.
fn default_keys_file_path(cfg: &Config) -> String {
    if !cfg.settings_path.trim().is_empty() {
        return crate::paths::join(&[&crate::paths::dir(&cfg.settings_path), "keys.env"]);
    }
    let lookup = crate::env::default_lookup();
    crate::paths::join(&[
        &crate::envrefresh::home_dir(&*lookup),
        ".config",
        "omega",
        "keys.env",
    ])
}

/// Writes the keys file in a stable order, 0600, with a backup, so a register
/// never loses the keys it already holds.
///
/// Go: `func writeRegisteredKeys(path string, keys map[string]string, logger
/// *slog.Logger) error`, which is [`crate::envrefresh::backup_and_write`] over
/// the whole rendered body — the same managed writer every client writer uses.
fn write_registered_keys(
    path: &str,
    keys: &std::collections::BTreeMap<String, String>,
    logger: &Logger,
) -> Result<(), String> {
    let mut body = String::new();
    body.push_str("# Managed by omega-auto-services. One <FAMILY>_AGENT_<N> key per line;\n");
    body.push_str("# the daemon reads this file after the environment, so a GUI-launched\n");
    body.push_str("# agent resolves the same credentials a shell does.\n");
    // BTreeMap iterates in sorted order, which is the stable order Go sorts for.
    for (name, value) in keys {
        body.push_str(&format!("{}={}\n", name, value));
    }
    let dir = crate::paths::dir(path);
    if !dir.is_empty() && dir != "." {
        std::fs::create_dir_all(&dir).map_err(|error| format!("create {}: {}", dir, error))?;
    }
    crate::envrefresh::backup_and_write(path, body.as_bytes(), logger)
}

/// Lists the registered accounts with their keys redacted.
///
/// Go: `func printRegisteredKeys(cfg Config) int`.
fn print_registered_keys(
    cfg: &Config,
    out: &mut dyn Write,
    lookup: &dyn Fn(&str) -> String,
) -> i32 {
    let settings = match omega_settings::load(&cfg.settings_path, lookup) {
        Ok(settings) => settings,
        Err(error) => {
            eprintln!("{}", error);
            return 1;
        }
    };
    let mut path = settings.providers.keys_file.trim().to_string();
    if path.is_empty() {
        path = default_keys_file_path(cfg);
    }
    let keys = match crate::envrefresh::read_registered_keys(&path) {
        Ok(keys) => keys,
        Err(error) => {
            eprintln!("{}", error);
            return 1;
        }
    };
    if keys.is_empty() && !std::path::Path::new(&path).exists() {
        let _ = writeln!(out, "no keys registered yet ({} does not exist)", path);
        return 0;
    }
    for (name, value) in &keys {
        let _ = writeln!(out, "{:<28} {}", name, redact_key(value));
    }
    0
}

/// Shows enough of a key to recognise it and nothing more.
///
/// Go: `func redactKey(key string) string`.
pub fn redact_key(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 8 {
        return "****".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{}...{}", head, tail)
}

/// Why a registration did not land: a refusal the operator must act on, or a
/// failure Go reports through the `register failed` log line.
pub enum RegisterError {
    /// A command the settings refuse (an unknown provider, a duplicate key, a
    /// full family). Delivered on stderr with exit status 1, exactly like
    /// `providers add` answers a duplicate prefix.
    Refusal(String),
    /// A read, write or client-config failure. Logged and exits 1.
    Failure(String),
}

/// Stores the keys and rewrites every client config from the resulting account
/// set.
///
/// Go: `func registerKeys(cfg Config, entries []registerEntry, logger
/// *slog.Logger) error`.
fn register_keys(
    cfg: &Config,
    entries: &[RegisterEntry],
    logger: &Logger,
    lookup: &dyn Fn(&str) -> String,
) -> Result<(), RegisterError> {
    let mut settings = omega_settings::load(&cfg.settings_path, lookup)
        .map_err(|error| RegisterError::Failure(format!("load settings: {}", error)))?;
    let mut path = settings.providers.keys_file.trim().to_string();
    if path.is_empty() {
        path = default_keys_file_path(cfg);
    }
    let mut existing =
        crate::envrefresh::read_registered_keys(&path).map_err(RegisterError::Failure)?;
    let families = register_families(&settings);
    let mut assigned: Vec<String> = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(family) = register_family(&families, &entry.provider) else {
            return Err(RegisterError::Refusal(unknown_provider_error(
                &entry.provider,
                &families,
            )));
        };
        let problem = register_key_problem(&entry.key, family);
        if !problem.is_empty() {
            logger.warn(
                "key does not match the provider's format",
                &[
                    Attr::string("provider", family.display_name.clone()),
                    Attr::string("problem", problem),
                ],
            );
        }
        let var_name = resolve_account_var(&existing, family, &entry.key, lookup)
            .map_err(RegisterError::Refusal)?;
        existing.insert(var_name.clone(), entry.key.clone());
        assigned.push(var_name);
    }
    if assigned.is_empty() {
        logger.info("nothing new to register", &[]);
        return Ok(());
    }
    write_registered_keys(&path, &existing, logger).map_err(RegisterError::Failure)?;
    // The daemon only reads a keys file the settings name, so a first register
    // points the setting at the file it just wrote; later registrations find
    // it already set and leave it alone.
    if settings.providers.keys_file.trim().is_empty() {
        settings.providers.keys_file = path.clone();
        omega_settings::save(&cfg.settings_path, &settings).map_err(|error| {
            RegisterError::Failure(format!("pointing the settings at {}: {}", path, error))
        })?;
        logger.info(
            "settings updated",
            &[Attr::string("providers.keys_file", path.clone())],
        );
    }
    logger.info(
        "keys stored",
        &[
            Attr::string("path", path.clone()),
            Attr::string("registered", assigned.len().to_string()),
        ],
    );
    // Reload the configuration the way the daemon does, then rewrite every
    // client config from the accounts these keys define.
    let reloaded_settings = omega_settings::load(&cfg.settings_path, lookup)
        .map_err(|error| RegisterError::Failure(format!("reload settings: {}", error)))?;
    let reloaded =
        crate::config::config_from_settings(reloaded_settings, lookup, &cfg.settings_path);
    for warning in &reloaded.warnings {
        logger.warn(
            "provider discovery",
            &[Attr::string("warning", warning.clone())],
        );
    }
    logger.info(
        "accounts discovered",
        &[Attr::string(
            "accounts",
            reloaded.providers.len().to_string(),
        )],
    );
    for var_name in &assigned {
        logger.info("registered", &[Attr::string("variable", var_name.clone())]);
    }
    crate::clients::client_writers()
        .write_all(&reloaded, logger)
        .map_err(RegisterError::Failure)
}

/// Implements the `register` command against the real environment. Returns the
/// process exit code.
///
/// Go: `func runRegisterCommand(args []string, logger *slog.Logger) int`.
pub fn run_register_command(args: &[String], logger: &Logger) -> i32 {
    let lookup = crate::env::default_lookup();
    let mut out = std::io::stdout();
    run_register_command_with_lookup(args, logger, &mut out, &*lookup)
}

/// The body of the command with the output stream and the environment lookup
/// injected, which is how the tests stay hermetic.
pub fn run_register_command_with_lookup(
    args: &[String],
    logger: &Logger,
    out: &mut dyn Write,
    lookup: &dyn Fn(&str) -> String,
) -> i32 {
    let cfg = match crate::config::load_config(lookup) {
        Ok(cfg) => cfg,
        Err(error) => {
            logger.error("configuration error", &[Attr::string("error", error)]);
            return 2;
        }
    };
    if args.len() == 1 && (args[0] == "--list" || args[0] == "list") {
        return print_registered_keys(&cfg, out, lookup);
    }
    if args.is_empty() {
        eprintln!("{}", REGISTER_USAGE);
        return 2;
    }
    let mut entries = Vec::with_capacity(args.len());
    for arg in args {
        match parse_register_entry(arg) {
            Ok(entry) => entries.push(entry),
            Err(error) => {
                eprintln!("{}", error);
                return 2;
            }
        }
    }
    match register_keys(&cfg, &entries, logger, lookup) {
        Ok(()) => 0,
        Err(RegisterError::Refusal(message)) => {
            // The `providers add` duplicate's channel: a plain stderr message
            // and exit status 1, not a structured log line.
            eprintln!("{}", message);
            1
        }
        Err(RegisterError::Failure(error)) => {
            logger.error("register failed", &[Attr::string("error", error)]);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use omega_logging::Level;

    /// The four shipped families, which is what a settings file that names no
    /// families of its own resolves to.
    fn families() -> Vec<Family> {
        register_families(&omega_settings::defaults("/home/test"))
    }

    fn entry(provider: &str, key: &str) -> RegisterEntry {
        RegisterEntry {
            provider: provider.to_string(),
            key: key.to_string(),
        }
    }

    fn keys(entries: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        entries
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    /// A lookup that answers only the values it is given, so a slot is "in the
    /// environment" only when the test says so.
    fn lookup_of<'a>(values: &'a [(&str, &str)]) -> impl Fn(&str) -> String + 'a {
        move |key: &str| {
            values
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.to_string())
                .unwrap_or_default()
        }
    }

    #[test]
    fn parses_every_shell_spelling_of_a_pair() {
        let expected = entry("nvidia", "nvapi-one");
        assert_eq!(
            parse_register_entry(r#"provider("nvidia") key("nvapi-one")"#),
            Ok(expected.clone())
        );
        assert_eq!(
            parse_register_entry(r#"provider( "nvidia" ) key( 'nvapi-one' )"#),
            Ok(expected.clone())
        );
        // The quoting a doubled shell leaves behind.
        assert_eq!(
            parse_register_entry("'provider(\"nvidia\") key(\"nvapi-one\")'"),
            Ok(expected)
        );
    }

    #[test]
    fn a_malformed_pair_names_the_offending_argument() {
        // Each case pairs the argument with the reason it is refused. The
        // argument is named in the message, quoted the way Go's `%q` quotes it,
        // so the inner quotes are escaped in the text.
        let cases = [
            ("nvidia nvapi-one", "missing provider"),
            (r#"provider("nvidia")"#, "missing key"),
            (r#"key("nvapi-one")"#, "missing provider"),
            (r#"provider("nvidia") key("nvapi-one""#, "not closed"),
            (r#"provider("nvidia") key("")"#, "must carry a value"),
        ];
        for (arg, reason) in cases {
            let error = parse_register_entry(arg).expect_err(arg);
            assert!(
                error.contains(reason),
                "{error} must name {reason} for {arg}"
            );
            // The message opens with the argument quoted the way Go's `%q`
            // quotes it, so an offending argument is always the first thing
            // the operator reads.
            assert!(
                error.starts_with(&format!("{:?}:", arg)),
                "{error} must name {arg}"
            );
        }
    }

    #[test]
    fn a_provider_resolves_by_display_name_or_prefix() {
        let families = families();
        for name in ["nvidia", "NVIDIA", "100milionseek", "hms", "HMS"] {
            assert!(
                register_family(&families, name).is_some(),
                "{name} must resolve to a family"
            );
        }
        // A name that resolves to nothing is one the settings do not carry:
        // the inventory now ships an OpenAI family, so "openai" resolves
        // and this one is absent from every row.
        assert!(register_family(&families, "not-a-provider").is_none());
    }

    #[test]
    fn a_key_problem_is_a_warning_not_a_refusal() {
        let families = families();
        let nvidia = register_family(&families, "nvidia").expect("nvidia");
        assert!(register_key_problem("nvapi-one", nvidia).is_empty());
        assert!(register_key_problem("", nvidia).contains("empty"));
        assert!(register_key_problem("thk-one", nvidia).contains("nvapi-"));
        assert!(register_key_problem("nvapi- one", nvidia).contains("whitespace"));
    }

    #[test]
    fn the_next_slot_skips_the_keys_file_and_the_environment() {
        let families = families();
        let nvidia = register_family(&families, "nvidia").expect("nvidia");
        let existing = keys(&[
            ("NVIDIA_AGENT_1", "nvapi-one"),
            ("NVIDIA_AGENT_2", "nvapi-two"),
        ]);
        // AGENT_3 is exported in the environment, so the next free slot is 4.
        let lookup = lookup_of(&[("NVIDIA_AGENT_3", "nvapi-env")]);
        assert_eq!(
            resolve_account_var(&existing, nvidia, "nvapi-three", &lookup),
            Ok("NVIDIA_AGENT_4".to_string())
        );
        // Without the environment entry the third slot is the free one.
        let bare = lookup_of(&[]);
        assert_eq!(
            resolve_account_var(&existing, nvidia, "nvapi-three", &bare),
            Ok("NVIDIA_AGENT_3".to_string())
        );
    }

    /// The duplicate refusal, in the shape `providers add` answers a duplicate
    /// prefix with: the existing name, the index it holds, and what to do.
    #[test]
    fn a_duplicate_key_is_refused_naming_the_existing_name_and_index() {
        let families = families();
        let nvidia = register_family(&families, "nvidia").expect("nvidia");
        let existing = keys(&[("NVIDIA_AGENT_1", "nvapi-one")]);
        let error = resolve_account_var(&existing, nvidia, "nvapi-one", &lookup_of(&[]))
            .expect_err("a registered key must be refused");
        assert!(error.contains("NVIDIA"), "{error} must name the family");
        assert!(
            error.contains("NVIDIA_AGENT_1"),
            "{error} must name the existing variable"
        );
        assert!(
            error.contains("account 1"),
            "{error} must name the account index"
        );
        assert!(error.contains("already"), "{error} must read as a refusal");
        assert_eq!(error, duplicate_key_error("NVIDIA", "NVIDIA_AGENT_1", 1));
    }

    #[test]
    fn a_full_family_is_refused_rather_than_overwriting_the_first_slot() {
        let families = families();
        let hms = register_family(&families, "hms").expect("hms");
        let mut full: Vec<(String, String)> = (1..=MAX_ACCOUNT_SLOTS)
            .map(|n| (format!("HMS_AGENT_{}", n), format!("hms-{n}")))
            .collect();
        let existing: std::collections::BTreeMap<String, String> = full.drain(..).collect();
        let error = resolve_account_var(&existing, hms, "hms-new", &lookup_of(&[]))
            .expect_err("a full family must be refused");
        assert!(error.contains("no free account slot"), "{error}");
        assert!(error.contains("HMS_AGENT_99"), "{error}");
    }

    /// One hermetic run of the command: a temporary home, a temporary settings
    /// file, and a lookup that answers from that directory and nothing else.
    ///
    /// `log` carries the structured logger output. The refusal channel is the
    /// process's own stderr (the `providers add` duplicate's channel), which an
    /// in-process test cannot capture; those messages are asserted through the
    /// pure wording tests below and the exit codes here, exactly like
    /// `configcmd`'s duplicate-prefix tests do.
    struct Run {
        code: i32,
        stdout: String,
        log: String,
    }

    /// A settings body with every client writer disabled. Register's own
    /// contract is the keys file, the settings pointer and the client-config
    /// rewrite; the rewrite is the shared [`crate::clients`] registry the
    /// `write-*` commands and the daemon use, covered by its own tests, and it
    /// reads the per-account allowlist files a probing cycle writes — files a
    /// hermetic register has never produced. Disabling the writers keeps this
    /// suite about what register owns.
    const NO_CLIENTS: &str = r#"{
  "clients": {
    "crush": {"enabled": false},
    "codex": {"enabled": false},
    "claude": {"enabled": false},
    "hermes": {"enabled": false},
    "antigravity": {"enabled": false},
    "goose": {"enabled": false},
    "deepai_code": {"enabled": false}
  },
  "autoservices": {"zed": {"enabled": false}}
}
"#;

    /// The world one test's runs share: a temporary home, one settings file,
    /// and the environment every run of that test answers from. Two runs in the
    /// same world see each other's registrations, which is what a duplicate
    /// refusal needs.
    struct World {
        environment: Vec<(String, String)>,
        /// Keeps the temporary directory alive for the whole test.
        _directory: tempfile::TempDir,
    }

    impl World {
        fn new(body: &str) -> Self {
            let directory = tempfile::tempdir().expect("temporary directory");
            let home = directory.path().join("home");
            std::fs::create_dir_all(&home).expect("temporary home");
            let settings = directory.path().join("settings.json");
            std::fs::write(&settings, body).expect("settings file");
            let environment = vec![
                ("HOME".to_string(), home.to_string_lossy().into_owned()),
                (
                    "OMEGA_SETTINGS_FILE".to_string(),
                    settings.to_string_lossy().into_owned(),
                ),
            ];
            Self {
                environment,
                _directory: directory,
            }
        }

        fn value(&self, key: &str) -> String {
            self.environment
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        }

        /// The keys file, which lands next to the settings file.
        fn keys_path(&self) -> String {
            std::path::Path::new(&self.value("OMEGA_SETTINGS_FILE"))
                .parent()
                .expect("a settings file has a parent")
                .join("keys.env")
                .to_string_lossy()
                .into_owned()
        }

        fn run(&self, args: &[&str]) -> Run {
            let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
            let mut stdout = Vec::new();
            let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let code = {
                // The logger owns one Arc clone, so the buffer is read after the
                // logger drops rather than through a unique-ownership unwrap.
                let sink = std::sync::Arc::clone(&log);
                let logger = Logger::new(Level::Info, move |line: &str| {
                    if let Ok(mut handle) = sink.lock() {
                        handle.extend_from_slice(line.as_bytes());
                    }
                });
                let environment = &self.environment;
                run_register_command_with_lookup(&owned, &logger, &mut stdout, &|key: &str| {
                    environment
                        .iter()
                        .find(|(name, _)| name == key)
                        .map(|(_, value)| value.clone())
                        .unwrap_or_default()
                })
            };
            let log = String::from_utf8(log.lock().expect("an unlocked log buffer").clone())
                .expect("utf8 log");
            Run {
                code,
                stdout: String::from_utf8(stdout).expect("utf8 stdout"),
                log,
            }
        }
    }

    /// A single hermetic world with every client writer disabled, for the tests
    /// whose outcome needs no earlier run to be visible.
    fn run(args: &[&str]) -> Run {
        World::new(NO_CLIENTS).run(args)
    }

    /// The end-to-end path Go's `registerKeys` walks: the key lands in the
    /// managed keys file, the settings name it, and `env refresh` exports it
    /// into the operator's rc block without a second step.
    #[test]
    fn a_registered_key_reaches_the_managed_environment() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let home = directory.path().join("home");
        let config = directory.path().join("xdg-config");
        for dir in [&home, &config] {
            std::fs::create_dir_all(dir).expect("temporary directory");
        }
        let settings = directory.path().join("settings.json");
        // Every writer off: the rewrite step is shared machinery (see
        // [`NO_CLIENTS`]), and this test owns the credential's path.
        std::fs::write(&settings, NO_CLIENTS).expect("settings file");
        let rc = home.join(".zshrc");
        std::fs::write(&rc, b"export EDITOR=vim\n").expect("rc file");
        let environment: Vec<(String, String)> = [
            ("HOME", home.to_string_lossy().into_owned()),
            (
                "OMEGA_SETTINGS_FILE",
                settings.to_string_lossy().into_owned(),
            ),
            ("XDG_CONFIG_HOME", config.to_string_lossy().into_owned()),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
        let lookup = |key: &str| -> String {
            environment
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        let keys_file = directory.path().join("keys.env");

        let logger = Logger::new(Level::Info, |_line: &str| {});
        let args = [r#"provider("nvidia") key("nvapi-one")"#.to_string()];
        let mut stdout = Vec::new();
        let code = run_register_command_with_lookup(&args, &logger, &mut stdout, &lookup);
        assert_eq!(code, 0, "register must succeed");

        // The key is in the managed file, and the settings name that file so
        // the daemon reads it after the environment.
        let written = std::fs::read_to_string(&keys_file).expect("the keys file");
        assert!(
            written.contains("NVIDIA_AGENT_1=nvapi-one"),
            "{written} must carry the registered key"
        );
        let settings_text = std::fs::read_to_string(&settings).expect("the settings file");
        assert!(
            settings_text.contains(&*keys_file.to_string_lossy()),
            "{settings_text} must name the keys file"
        );

        // `env refresh` picks the credential up from that same file.
        let cfg = crate::config::load_config(&lookup).expect("the reloaded configuration");
        crate::envrefresh::refresh_managed_credentials(&cfg, &logger, &lookup)
            .expect("env refresh");
        let exported = std::fs::read_to_string(&rc).expect("the rc file");
        assert!(
            exported.contains("export EDITOR=vim"),
            "the operator's content was lost"
        );
        assert!(
            exported.contains("export NVIDIA_AGENT_1='nvapi-one'"),
            "{exported} must carry the managed credential"
        );
    }

    /// A provider named twice fills the next slot, exactly as the
    /// `<PROVIDER>_AGENT_<n>` convention describes.
    #[test]
    fn one_provider_named_twice_fills_the_next_slot() {
        let world = World::new(NO_CLIENTS);
        let run = world.run(&[
            r#"provider("hms") key("hms-one")"#,
            r#"provider("hms") key("hms-two")"#,
        ]);
        assert_eq!(run.code, 0);
        let written = std::fs::read_to_string(world.keys_path()).expect("the keys file");
        assert!(written.contains("HMS_AGENT_1=hms-one"), "{written}");
        assert!(written.contains("HMS_AGENT_2=hms-two"), "{written}");
    }

    /// The refusal: a key that is already registered is refused with the
    /// existing name and index, with `providers add`'s exit status and without
    /// disturbing the first registration.
    #[test]
    fn a_duplicate_key_is_refused_with_exit_one() {
        let world = World::new(NO_CLIENTS);
        let first = world.run(&[r#"provider("nvidia") key("nvapi-one")"#]);
        assert_eq!(first.code, 0);
        let before = std::fs::read(world.keys_path()).expect("the keys file");
        let second = world.run(&[r#"provider("nvidia") key("nvapi-one")"#]);
        assert_eq!(second.code, 1, "a duplicate must be refused");
        assert!(
            second.stdout.is_empty(),
            "a refusal belongs on stderr: {}",
            second.stdout
        );
        // The first registration survives the refused one, byte for byte.
        assert_eq!(
            std::fs::read(world.keys_path()).expect("the keys file"),
            before
        );
    }

    #[test]
    fn the_unknown_provider_refusal_names_the_known_families() {
        let families = families();
        // A name the settings do not carry at all: the inventory now ships
        // an OpenAI family, so "openai" resolves and this one does not.
        let error = unknown_provider_error("not-a-provider", &families);
        assert!(error.starts_with("unknown provider"), "{error}");
        for name in register_family_names(&families) {
            assert!(error.contains(name), "{error} must name {name}");
        }
    }

    #[test]
    fn an_unknown_provider_names_the_known_families() {
        let run = run(&[r#"provider("not-a-provider") key("sk-one")"#]);
        assert_eq!(run.code, 1);
    }

    /// A key that does not carry the family prefix is a warning, not a
    /// refusal: the provider may accept a format this tool has not seen.
    #[test]
    fn a_prefix_mismatch_warns_and_still_registers() {
        let world = World::new(NO_CLIENTS);
        let run = world.run(&[r#"provider("nvidia") key("thk-one")"#]);
        assert_eq!(run.code, 0);
        assert!(
            run.log.contains("key does not match the provider's format")
                && run.log.contains("nvapi-"),
            "the mismatch must be warned about: {}",
            run.log
        );
        let written = std::fs::read_to_string(world.keys_path()).expect("the keys file");
        assert!(written.contains("NVIDIA_AGENT_1=thk-one"), "{written}");
    }

    #[test]
    fn a_malformed_pair_exits_two_without_touching_the_file() {
        let world = World::new(NO_CLIENTS);
        let run = world.run(&["provider(\"nvidia\")"]);
        assert_eq!(run.code, 2);
        assert!(
            !std::path::Path::new(&world.keys_path()).exists(),
            "a refused command must not write"
        );
    }

    #[test]
    fn no_arguments_print_the_usage() {
        let run = run(&[]);
        assert_eq!(run.code, 2);
    }

    /// `--list` shows the roster with the keys redacted, and reports an empty
    /// file rather than failing.
    #[test]
    fn list_redacts_the_keys() {
        let world = World::new(NO_CLIENTS);
        let missing = world.run(&["--list"]);
        assert_eq!(missing.code, 0);
        assert!(
            missing.stdout.contains("no keys registered yet"),
            "{}",
            missing.stdout
        );
        let registered = world.run(&[r#"provider("nvidia") key("nvapi-one")"#]);
        assert_eq!(registered.code, 0);
        let listed = world.run(&["--list"]);
        assert_eq!(listed.code, 0);
        assert!(
            listed.stdout.contains("NVIDIA_AGENT_1"),
            "{}",
            listed.stdout
        );
        assert!(
            listed.stdout.contains("nvap...") && !listed.stdout.contains("nvapi-one"),
            "the key must be redacted: {}",
            listed.stdout
        );
    }

    #[test]
    fn redaction_shows_nothing_of_a_short_key() {
        assert_eq!(redact_key("short"), "****");
        assert_eq!(redact_key("nvapi-one"), "nvap...-one");
    }
}
