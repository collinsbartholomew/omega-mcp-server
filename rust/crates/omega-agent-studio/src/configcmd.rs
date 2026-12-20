//! The settings-editing command groups, ported from
//! `internal/autosvc/configcmd.go`.
//!
//! `config` inspects and edits the settings file without starting the daemon.
//! The whole command group is ported: `path`, `show [--raw]`, `get <key>`,
//! `validate`, `init` / `reset-defaults` (with `--force`/`-f`) and `set` /
//! `unset`, plus the usage surface and the exit codes.
//!
//! `providers add` is the port's own group, and it is here because it is the
//! same job over the same machinery: it edits the raw settings overlay and
//! writes it through [`omega_settings::write_overlay`]. It exists because
//! `config set` cannot create a provider family without corrupting one (see
//! [`providers_usage`] and the array branch of [`set_in_node`] for why).
//!
//! The settings tree itself is [`omega_settings`]' (`load`, `save`,
//! `defaults_for`, `settings_path`, `read_overlay`, `write_overlay`,
//! `Settings::redacted`, `Settings::to_json`, `Settings::merge_overlay`);
//! this module owns the command surface, the flag parsing, the document
//! walkers `get`/`set`/`unset` need and the exit codes.
//!
//! ## One documented deviation from Go
//!
//! `unsetInNode` (like `documentGet`) indexes a list without checking the
//! bound, so an `unset` aimed at an index that the schema allows but the file
//! has never filled — `config unset providers.families.3.enabled` on a
//! one-family file — panics in Go with a goroutine stack trace and exit status
//! 2. This port reports the element as not set, using the same wording the map
//! branch already uses, so the command fails cleanly and the file is untouched.
//!
//! ## A second deviation, in the same family: the shape is a schema
//!
//! Go's `shapeDocument` is the defaults document, so its `providers.families`
//! array is four *valued* entries — NVIDIA's `primary`, Token Harbor's
//! `tier_url` — and the walkers consult it for the length as readily as for
//! the keys. That conflates the schema (which keys a family may carry) with
//! one family's values, and it is why `config set providers.families.0.prefix
//! TESTFAM` rewrites NVIDIA's row instead of adding a family. This port's
//! shape names the family keys only (see [`family_shape`]), and the array
//! branch refuses an index the file does not have, pointing at
//! `providers add`.

use std::io::Write;

use omega_logging::Attr;
use omega_settings::json::{self, Json};
use omega_settings::settings::{Family, Settings};
use omega_settings::{defaults_for, load, read_overlay, save, settings_path, write_overlay};

/// The usage text, Go's `configUsage` line for line.
///
/// Go: `func configUsage()`.
pub fn config_usage() {
    let lines = [
        "usage: omega-auto-services config <path|show|init|get|set|unset|validate|reset-defaults>",
        "  path            print the settings file location",
        "  show [--raw]    print the effective settings (defaults + file + env); secrets are masked unless --raw",
        "  init [--force]  write a fresh settings file with every default",
        "  get <key>       print one effective value (dot path, e.g. autoservices.interval)",
        "  set <key> <v>   set one value in the file, then validate it",
        "  unset <key>     remove a key from the file so the default applies again",
        "  validate        validate the file without starting the daemon",
        "  reset-defaults  overwrite the file with the built-in defaults",
    ];
    for line in lines {
        eprintln!("{}", line);
    }
}

/// Implements the `config` command group. Returns the process exit code.
///
/// Go: `func runConfigCommand(args []string, logger *slog.Logger) int`.
pub fn run_config_command(args: &[String], logger: &omega_logging::Logger) -> i32 {
    // Go: `lookup := defaultLookup()`. The lookup reads the process
    // environment (and, for credential variables only, the keys file and the
    // user's shell rc), which is what makes an OMEGA_* override win over the
    // file.
    let lookup = crate::env::default_lookup();
    let mut out = std::io::stdout();
    run_config_command_with_lookup(args, logger, &mut out, &*lookup)
}

/// The body of the group with the environment and the output stream
/// injected, which is how the tests stay hermetic: a lookup table instead of
/// the process environment, a buffer instead of the real stdout.
///
/// Go: the body of `runConfigCommand`. Go writes to `os.Stdout`/`os.Stderr`
/// directly; the writer parameter is this port's seam.
fn run_config_command_with_lookup(
    args: &[String],
    logger: &omega_logging::Logger,
    out: &mut dyn Write,
    lookup: &dyn Fn(&str) -> String,
) -> i32 {
    if args.is_empty() {
        config_usage();
        return 2;
    }
    let path = settings_path(lookup);
    // Go: the flag loop over `args[1:]`, which accepts a flag wherever it
    // appears: `--force`/`-f` and `--raw` are set for every subcommand, and a
    // subcommand simply ignores the flag it does not read.
    let mut force = false;
    let mut raw = false;
    for arg in &args[1..] {
        match arg.as_str() {
            "--force" | "-f" => force = true,
            "--raw" => raw = true,
            _ => {}
        }
    }

    // Go: the `fail` closure, which logs the reason with the path and returns
    // the failure exit code.
    let fail = |what: &str, error: &str| -> i32 {
        logger.error(
            what,
            &[
                Attr::string("error", error),
                Attr::string("path", path.as_str()),
            ],
        );
        1
    };

    match args[0].as_str() {
        "path" => {
            let _ = writeln!(out, "{path}");
            0
        }
        "show" => {
            let loaded = match load(&path, lookup) {
                Ok(loaded) => loaded,
                Err(error) => return fail("settings are invalid", &error),
            };
            // Go: `loaded = loaded.Redacted()` unless `--raw`, then
            // `json.MarshalIndent(loaded, "", "  ")` and `fmt.Println`. The
            // marshaller cannot fail for this tree, so Go's "could not encode
            // settings" branch has no port.
            let document = if raw {
                loaded.to_json()
            } else {
                loaded.redacted().to_json()
            };
            let _ = writeln!(out, "{}", json::marshal_indent(&document));
            // Go: `config show` prints the document and stops there. The
            // port prints the advisory notes after it, so an operator
            // reading the effective values also learns which pairs work
            // against each other (the bridge's overload stand-down outlasting
            // its cooldown) without running `validate` as a second command.
            // They ride after the document so the first JSON value on
            // stdout is still the settings tree itself, the way Go's
            // `json.Unmarshal` of the same output reads it.
            for note in loaded.warnings() {
                let _ = writeln!(out, "warning: {note}");
            }
            0
        }
        "validate" => match load(&path, lookup) {
            Ok(loaded) => {
                let _ = writeln!(out, "ok");
                // Go: `fmt.Println("ok")` and nothing else. The port prints
                // the advisory notes under it: a note is a judgement call
                // the operator is allowed to make, so it never refuses the
                // file the way a problem does — which also means this is the
                // only place the operator ever hears about one.
                for note in loaded.warnings() {
                    let _ = writeln!(out, "warning: {note}");
                }
                0
            }
            Err(error) => fail("settings are invalid", &error),
        },
        // Go: `case "init", "reset-defaults"`. Both write the same complete
        // default document; the only difference is the operator's intent, so
        // the message on refusal differs by nothing and the flag decides.
        "init" | "reset-defaults" => {
            // Go: `os.Stat(path)` — the file exists (it may even be a
            // directory) and no `--force` was given, so the operator's own
            // file is left untouched.
            if !force && std::path::Path::new(&path).exists() {
                eprintln!("{path} already exists; pass --force to overwrite it");
                return 1;
            }
            // Go: the generated file must match the paths the daemon uses, so
            // the defaults are built with the same XDG-aware lookup.
            let defaults = defaults_for(&settings_home(lookup), lookup);
            if let Err(error) = save(&path, &defaults) {
                return fail("could not write defaults", &error);
            }
            let _ = writeln!(out, "{path}");
            0
        }
        "get" => {
            // Go: `if len(args) < 2 { configUsage(); return 2 }`.
            if args.len() < 2 {
                config_usage();
                return 2;
            }
            let loaded = match load(&path, lookup) {
                Ok(loaded) => loaded,
                Err(error) => return fail("settings are invalid", &error),
            };
            // Go: the value is read from the redacted copy unless `--raw`, so
            // a secret is masked one key at a time exactly as `show` masks it.
            let document = if raw {
                loaded.to_json()
            } else {
                loaded.redacted().to_json()
            };
            // Go: `toDocument` materialises the `omitempty` list settings, so
            // an empty list is a key that exists rather than a missing one.
            let document = to_document(&document);
            let Some(value) = document_get(&document, &args[1]) else {
                eprintln!("no such setting: {}", args[1]);
                return 1;
            };
            // Go: `json.Marshal(value)` on the generic document node, which
            // sorts the map keys and HTML-escapes, unlike the settings struct
            // marshalling `show` uses.
            let _ = writeln!(out, "{}", marshal_document(value));
            0
        }
        // Go: `case "help", "-h", "--help"`.
        "help" | "-h" | "--help" => {
            config_usage();
            0
        }
        "set" | "unset" => {
            // Go: `if len(args) < 2 || (args[0] == "set" && len(args) < 3)`.
            if args.len() < 2 || (args[0] == "set" && args.len() < 3) {
                config_usage();
                return 2;
            }
            // Go: the edits work on the raw file overlay, so the file keeps
            // exactly the keys the user wrote — `unset` can remove a key (the
            // default applies again) and `set` never materialises unrelated
            // defaults.
            let base = defaults_for(&settings_home(lookup), lookup);
            let mut overlay = match read_overlay(&path) {
                Ok(overlay) => overlay,
                Err(error) => return fail("could not read settings file", &error),
            };
            let shape = shape_document(&base.to_json());
            let edited = if args[0] == "set" {
                set_overlay_value(&mut overlay, &shape, &args[1], coerce_value(&args[2]))
            } else {
                unset_overlay_value(&mut overlay, &shape, &args[1])
            };
            if let Err(error) = edited {
                // Go: `fmt.Fprintln(os.Stderr, err)` — the bare error text.
                eprintln!("{}", error);
                return 1;
            }
            // Go: validation happens before the file is touched, so an invalid
            // edit never lands.
            if let Err(error) = base.merge_overlay(&overlay) {
                eprintln!("the change produces invalid settings: {}", error);
                return 1;
            }
            if let Err(error) = write_overlay(&path, &overlay) {
                return fail("could not write settings", &error);
            }
            let _ = writeln!(out, "{path}");
            0
        }
        // Go's default branch: `unknown config command %q`, then the usage,
        // then exit 2.
        _ => {
            eprintln!("unknown config command {:?}", args[0]);
            config_usage();
            2
        }
    }
}

/// The usage text of the `providers` group.
///
/// Go has no counterpart: its only path to a provider family is `config set
/// providers.families.<n>.<field>`, which edits an existing entry in place and
/// therefore cannot add one (see the array branch of [`set_in_node`]). This is
/// the command that adds one, and it takes the identity fields as flags because
/// a family without a prefix does not merge at all (the load resolves families
/// by prefix) and a family without a base URL sends that family's keys to
/// another host.
pub fn providers_usage() {
    let lines = [
        "usage: omega-auto-services providers add --prefix <PREFIX> --base-url <URL> --wire-api <chat|responses> [--key-prefix <P>] [--display-name <NAME>] [--enabled]",
        "  --prefix <PREFIX>     family identity; account keys are read from <PREFIX>_AGENT_<n>",
        "  --base-url <URL>      the provider's own base URL (https, or http on localhost)",
        "  --wire-api <API>      the API shape clients use: chat or responses",
        "  --key-prefix <P>      the prefix an account key must carry (optional)",
        "  --display-name <NAME> the name log lines and clients show (optional)",
        "  --enabled             let the daemon probe the family; without it the entry is written disabled",
    ];
    for line in lines {
        eprintln!("{}", line);
    }
}

/// Implements the `providers` command group. Returns the process exit code.
///
/// Go has no counterpart; see [`providers_usage`] for why the group exists.
pub fn run_providers_command(args: &[String], logger: &omega_logging::Logger) -> i32 {
    // The same lookup the `config` group uses: the process environment, the
    // keys file and the user's shell rc, which is what resolves the settings
    // path and loads the file the family is added to.
    let lookup = crate::env::default_lookup();
    let mut out = std::io::stdout();
    run_providers_command_with_lookup(args, logger, &mut out, &*lookup)
}

/// The body of the group with the environment and the output stream injected,
/// which is how the tests stay hermetic.
fn run_providers_command_with_lookup(
    args: &[String],
    logger: &omega_logging::Logger,
    out: &mut dyn Write,
    lookup: &dyn Fn(&str) -> String,
) -> i32 {
    if args.is_empty() {
        providers_usage();
        return 2;
    }
    match args[0].as_str() {
        "add" => add_family_command(args, logger, out, lookup),
        // The same help handling `config` has.
        "help" | "-h" | "--help" => {
            providers_usage();
            0
        }
        other => {
            eprintln!("unknown providers command {:?}", other);
            providers_usage();
            2
        }
    }
}

/// `providers add`: appends one family to the settings overlay.
///
/// The write goes through the same overlay machinery `config set` uses, so the
/// entry is visible to `config get`, to `config show` and to the load-time
/// family merge as soon as the command returns, and the same validation runs
/// before the file is touched.
fn add_family_command(
    args: &[String],
    logger: &omega_logging::Logger,
    out: &mut dyn Write,
    lookup: &dyn Fn(&str) -> String,
) -> i32 {
    let path = settings_path(lookup);
    let fail = |what: &str, error: &str| -> i32 {
        logger.error(
            what,
            &[
                Attr::string("error", error),
                Attr::string("path", path.as_str()),
            ],
        );
        1
    };
    let flags: Vec<&str> = args[1..].iter().map(String::as_str).collect();
    let request = match parse_add_family(&flags) {
        Ok(request) => request,
        Err(error) => {
            eprintln!("{}", error);
            providers_usage();
            return 2;
        }
    };
    // The stem of the credential variables is the prefix uppercased, so a
    // prefix that cannot name a shell variable names nothing at all.
    let prefix = match canonical_prefix(&request.prefix) {
        Ok(prefix) => prefix,
        Err(error) => {
            eprintln!("{}", error);
            return 1;
        }
    };
    let mut overlay = match read_overlay(&path) {
        Ok(overlay) => overlay,
        Err(error) => return fail("could not read settings file", &error),
    };
    let base = defaults_for(&settings_home(lookup), lookup);
    // The families the daemon actually has (defaults + file, resolved by
    // prefix): a prefix that already exists is edited, never re-created. A file
    // that does not load yet has no such list, so the file's own entries are the
    // best available answer — the write is validated below either way, so
    // nothing invalid lands. `config set` has the same property: it never
    // requires the file to load, which is what lets it repair one.
    let known = match load(&path, lookup) {
        Ok(loaded) => effective_families(&loaded),
        Err(error) => {
            eprintln!(
                "omega-auto-services: the settings file does not load yet ({}); the families are read from the file itself",
                error
            );
            file_families(&overlay)
        }
    };
    if let Some((index, entry)) = existing_family(&known, &prefix) {
        eprintln!(
            "{}",
            duplicate_prefix_error(
                &prefix,
                index,
                entry_field(entry, "prefix"),
                entry_field(entry, "display_name")
            )
        );
        return 1;
    }
    // The list the entry is appended to is the file's own when it has one. A
    // file with no families list — or an empty one — means "the shipped
    // defaults", and at load time the file's list *replaces* the defaults, so
    // they are materialised here: adding one family must not drop the families
    // the daemon already knows.
    let file_list = overlay
        .get("providers")
        .and_then(|providers| providers.get("families"));
    let mut families = match file_list {
        Some(Json::Array(items)) if !items.is_empty() => items.clone(),
        _ => effective_families(&base),
    };
    let index = families.len();
    families.push(family_entry(&prefix, &request));
    if let Err(error) = replace_families(&mut overlay, families) {
        return fail("could not edit the settings file", &error);
    }
    // The same validation `config set` runs, before the file is touched: an
    // entry that does not load is refused rather than written.
    if let Err(error) = base.merge_overlay(&overlay) {
        eprintln!("the change produces invalid settings: {}", error);
        return 1;
    }
    if let Err(error) = write_overlay(&path, &overlay) {
        return fail("could not write settings", &error);
    }
    let _ = writeln!(out, "{path}");
    // What the entry does not carry is stated, because an absent key is a value
    // (unspecified) and not a default the operator can see.
    if request.display_name.is_none() {
        eprintln!(
            "providers.families[{}].display_name is empty; set one with `omega-auto-services config set providers.families[{}].display_name <NAME>`",
            index, index
        );
    }
    if !request.enabled {
        eprintln!(
            "the family is written disabled; probe it with `omega-auto-services config set providers.families[{}].enabled true`",
            index
        );
    }
    0
}

/// What `providers add` was asked for. `None` means the operator did not supply
/// the field, so the entry does not carry the key at all: an absent key falls
/// back to the field's zero value, never to another family's value.
#[derive(Debug, Default, PartialEq)]
struct AddFamilyRequest {
    prefix: String,
    base_url: String,
    wire_api: String,
    key_prefix: Option<String>,
    display_name: Option<String>,
    /// Whether the daemon should probe the family. The entry carries the key
    /// only when it is true, so a family is written disabled unless asked.
    enabled: bool,
}

/// Parses the `providers add` flags. A required field that is missing (or
/// blank) is an error, so a half-formed entry is never built.
///
/// Go has no counterpart to parse; the flag style is `installcmd`'s, where a
/// flag takes the next argument.
fn parse_add_family(args: &[&str]) -> Result<AddFamilyRequest, String> {
    let mut request = AddFamilyRequest::default();
    let mut index = 0;
    while index < args.len() {
        let flag = args[index];
        // A closure over `index` so the flag loop and the value it consumes
        // advance together.
        let mut value_of = |name: &str| -> Result<String, String> {
            match args.get(index + 1) {
                Some(value) => {
                    index += 1;
                    Ok(value.trim().to_string())
                }
                None => Err(format!("{} requires a value", name)),
            }
        };
        match flag {
            "--prefix" => request.prefix = value_of(flag)?,
            "--base-url" => request.base_url = value_of(flag)?,
            "--wire-api" => request.wire_api = value_of(flag)?,
            "--key-prefix" => request.key_prefix = Some(value_of(flag)?),
            "--display-name" => request.display_name = Some(value_of(flag)?),
            "--enabled" => request.enabled = true,
            _ => {
                return Err(format!(
                    "unknown flag {:?}; see `omega-auto-services providers add --help`",
                    flag
                ));
            }
        }
        index += 1;
    }
    let mut missing: Vec<&str> = Vec::new();
    if request.prefix.is_empty() {
        missing.push("--prefix");
    }
    if request.base_url.is_empty() {
        missing.push("--base-url");
    }
    if request.wire_api.is_empty() {
        missing.push("--wire-api");
    }
    if !missing.is_empty() {
        return Err(format!("providers add requires {}", missing.join(", ")));
    }
    Ok(request)
}

/// Canonicalises the prefix the operator typed and refuses one that cannot name
/// a credential variable.
///
/// AGENTS.md rule 45: the keys live in the shell environment as
/// `<PROVIDER>_AGENT_<n>`, and the stem is the prefix uppercased
/// (`<PREFIX>_AGENT_<n>` is built from `family.prefix.to_uppercase()` in the
/// discovery path). A prefix carrying a character that cannot appear in an
/// environment variable name therefore binds a key the tool can never read, so
/// it is refused with the reason rather than written and ignored later.
fn canonical_prefix(prefix: &str) -> Result<String, String> {
    let stem = prefix.trim().to_uppercase();
    if crate::env::is_env_name(&stem) {
        return Ok(stem);
    }
    Err(format!(
        "prefix {:?} cannot be an environment variable stem: account keys are read from <PREFIX>_AGENT_<n>, so a prefix may contain letters, digits and underscore and may not start with a digit",
        prefix.trim()
    ))
}

/// The refusal a prefix the settings already carry answers. It names the family
/// that holds the prefix, because "already exists" tells the operator nothing
/// about which row they are about to overwrite, and it points at the two
/// commands that act on an existing family instead.
///
/// Pure, so the wording is a test rather than a log line nobody reads.
fn duplicate_prefix_error(
    prefix: &str,
    index: usize,
    existing_prefix: &str,
    display_name: &str,
) -> String {
    format!(
        "provider family {} is already configured: providers.families[{}] has the prefix {:?} (display name {:?}); edit it with `omega-auto-services config set providers.families[{}].<field> <value>`, or remove it with `omega-auto-services config unset providers.families.{}`",
        prefix, index, existing_prefix, display_name, index, index
    )
}

/// A string field of one family entry as the file spells it.
fn entry_field<'a>(entry: &'a Json, key: &str) -> &'a str {
    entry
        .get(key)
        .and_then(|value| value.as_str())
        .unwrap_or_default()
}

/// Returns the entry whose prefix matches, case-insensitively, with its index.
///
/// The comparison is the same one the load uses to resolve a family, so a
/// family the operator adds under a different spelling of an existing prefix is
/// refused rather than merged into a duplicate.
fn existing_family<'a>(entries: &'a [Json], prefix: &str) -> Option<(usize, &'a Json)> {
    let key = omega_settings::load::normalized_prefix(prefix);
    entries.iter().enumerate().find(|(_, entry)| {
        omega_settings::load::normalized_prefix(entry_field(entry, "prefix")) == key
    })
}

/// The families the settings file itself lists, for the state where the file
/// does not load yet: there is no resolved list to ask, so the file's own
/// entries are the best available answer. A malformed list is read as empty,
/// which is what the write path treats it as.
fn file_families(overlay: &Json) -> Vec<Json> {
    match overlay
        .get("providers")
        .and_then(|providers| providers.get("families"))
    {
        Some(Json::Array(items)) => items.clone(),
        _ => Vec::new(),
    }
}

/// Builds the family entry with only the fields the operator supplied: a new
/// family never inherits another family's `primary`, `small`, `legacy_glob`,
/// `client_base_url` or `use_global_base_url`, because those keys are not
/// written at all.
fn family_entry(prefix: &str, request: &AddFamilyRequest) -> Json {
    let mut entry: Vec<(String, Json)> = vec![
        ("prefix".to_string(), Json::String(prefix.to_string())),
        (
            "base_url".to_string(),
            Json::String(request.base_url.trim().to_string()),
        ),
        (
            "wire_api".to_string(),
            Json::String(request.wire_api.trim().to_string()),
        ),
    ];
    if let Some(key_prefix) = &request.key_prefix {
        entry.push(("key_prefix".to_string(), Json::String(key_prefix.clone())));
    }
    if let Some(display_name) = &request.display_name {
        entry.push((
            "display_name".to_string(),
            Json::String(display_name.clone()),
        ));
    }
    if request.enabled {
        entry.push(("enabled".to_string(), Json::Bool(true)));
    }
    Json::Object(entry)
}

/// The effective family list as a JSON array, the way `config show` prints it.
fn effective_families(settings: &Settings) -> Vec<Json> {
    match settings
        .to_json()
        .get("providers")
        .and_then(|providers| providers.get("families"))
    {
        Some(Json::Array(items)) => items.clone(),
        _ => Vec::new(),
    }
}

/// Puts the families list into the overlay, creating the `providers` section
/// when the file does not have one.
///
/// `config set` cannot do this: its array branch refuses an index the file does
/// not have, and that refusal is the point — inventing an entry is what
/// `providers add` is for.
fn replace_families(overlay: &mut Json, families: Vec<Json>) -> Result<(), String> {
    let Json::Object(sections) = overlay else {
        return Err(format!("{} is not a JSON object", FAMILIES_PATH));
    };
    let providers = match sections.iter_mut().find(|(key, _)| key == "providers") {
        Some((_, Json::Object(entries))) => entries,
        Some((_, _)) => {
            return Err("providers is not a JSON object in the settings file".to_string());
        }
        None => {
            sections.push(("providers".to_string(), Json::Object(Vec::new())));
            let Some((_, Json::Object(entries))) =
                sections.iter_mut().find(|(key, _)| key == "providers")
            else {
                return Err("could not create the providers section".to_string());
            };
            entries
        }
    };
    set_key(providers, "families", Json::Array(families));
    Ok(())
}

/// Resolves `HOME` for the defaults base.
///
/// Go: `func settingsHome(lookup func(string) string) string`. Note this is
/// deliberately *not* `settings.ResolveHome`: Go falls back to
/// `os.UserHomeDir()`, which reads `$HOME` (or `%USERPROFILE%` on Windows) and
/// reports an error when it is unset — the error is discarded, so a machine
/// with no `HOME` gets the empty string and the XDG bases decide. The passwd
/// database is not consulted here, unlike `settings.Path`'s resolution.
fn settings_home(lookup: &dyn Fn(&str) -> String) -> String {
    if let Some(home) = non_empty(lookup("HOME")) {
        return home;
    }
    user_home_dir()
}

/// Returns the trimmed value when it is not empty, or `None`.
fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Go: `os.UserHomeDir()`, whose error is discarded by [`settings_home`].
#[cfg(windows)]
fn user_home_dir() -> String {
    non_empty(std::env::var("USERPROFILE").unwrap_or_default()).unwrap_or_default()
}

/// Go: `os.UserHomeDir()` on unix, which is `$HOME` and nothing else.
#[cfg(not(windows))]
fn user_home_dir() -> String {
    non_empty(std::env::var("HOME").unwrap_or_default()).unwrap_or_default()
}

/// Builds the generic document `get` walks: the encoded settings with the
/// `omitempty` list settings materialised.
///
/// Go: `func toDocument(s settings.Settings) (map[string]any, error)`.
fn to_document(settings: &Json) -> Json {
    let mut document = settings.clone();
    // Go: "JSON drops a nil slice entirely, which would hide every list
    // setting (mcp.models, chatgpt_accounts) from the schema; an empty list
    // states 'this key exists'." `mcp.models` carries no `omitempty`, so this
    // port's encoder always writes it (as `null`, the nil case) and the
    // fix-up is a no-op for it; `chatgpt_accounts` is the key it matters for.
    materialise_empty_list(&mut document, &["mcp", "models"]);
    materialise_empty_list(&mut document, &["clients", "codex", "chatgpt_accounts"]);
    document
}

/// Writes an empty list at `path` when the section exists and the key is
/// absent, the way Go's `toDocument` does.
///
/// Go guards each section with a type assertion that yields nil when the
/// section is missing, so a section that is not there is left alone rather
/// than created.
fn materialise_empty_list(document: &mut Json, path: &[&str]) {
    let (last, parents) = path.split_last().expect("a non-empty path");
    let mut node = document;
    for key in parents {
        // Go: `parent, _ := doc[key].(map[string]any)` — nil when absent or not
        // an object, and the nil guard skips the fix-up entirely.
        let Json::Object(entries) = node else {
            return;
        };
        let Some(slot) = entries.iter_mut().find(|(existing, _)| existing == key) else {
            return;
        };
        node = &mut slot.1;
    }
    let Json::Object(entries) = node else {
        return;
    };
    if !entries.iter().any(|(key, _)| key == last) {
        entries.push(((*last).to_string(), Json::Array(Vec::new())));
    }
}

/// The one free-form section of the settings: the providers account map is
/// keyed by credential variable name (NVIDIA_AGENT_1, TOKENHARBOR_AGENT_2, ...),
/// so its keys cannot be checked against a fixed schema.
///
/// Go: `const accountsPath = "providers.accounts"`.
const ACCOUNTS_PATH: &str = "providers.accounts";

/// The one list of objects in the settings tree: the provider families. Every
/// element is one family, and an index in the *file* addresses an existing
/// family, never a new one.
///
/// Go has no such constant because Go's walkers pad the list with nils instead
/// of refusing; see the array branch of [`set_in_node`].
const FAMILIES_PATH: &str = "providers.families";

/// The list settings the schema materialises as empty lists, because a JSON
/// document cannot express "this list exists but is empty".
///
/// Go: `shapeDocument`'s `listPaths`.
const SHAPE_LIST_PATHS: &str =
    r#"{"clients":{"codex":{"chatgpt_accounts":[]},"mcp":{"models":[]}}}"#;

/// The `omitempty` string settings the schema materialises empty, because they
/// drop out of the defaults document and `config set` would report them as
/// unknown — exactly backwards for a key the operator must set once, like the
/// pinned release signing key or the account and model a default session runs.
///
/// Go: `shapeDocument`'s `emptyStringPaths`.
const SHAPE_EMPTY_STRING_PATHS: &str =
    r#"{"update":{"public_key":""},"agents":{"default_account":"","default_model":""}}"#;

/// The error Go's walkers return for an empty setting path.
const EMPTY_SETTING_PATH: &str = "empty setting path";

/// Builds the schema of the settings: the defaults encoded as a generic
/// document, which tells `set` and `unset` which key paths exist so a typo
/// fails loudly instead of writing a key nothing reads.
///
/// Go: `func shapeDocument(base settings.Settings) (map[string]any, error)`.
fn shape_document(base: &Json) -> Json {
    let mut document = to_document(base);
    let lists: Json = json::parse(SHAPE_LIST_PATHS.as_bytes()).expect("the shape's list paths");
    merge_shape_lists(&mut document, &lists);
    let empties: Json =
        json::parse(SHAPE_EMPTY_STRING_PATHS.as_bytes()).expect("the shape's empty string paths");
    merge_shape_lists(&mut document, &empties);
    // The account map is free-form: its keys are credential variable names.
    let Json::Object(sections) = &mut document else {
        return document;
    };
    let providers = match sections.iter_mut().find(|(key, _)| key == "providers") {
        // Go: `providers, _ := doc["providers"].(map[string]any)` — a missing
        // or non-object section is replaced by an empty map.
        Some((_, Json::Object(entries))) => entries,
        _ => {
            sections.push(("providers".to_string(), Json::Object(Vec::new())));
            let Some((_, Json::Object(entries))) =
                sections.iter_mut().find(|(key, _)| key == "providers")
            else {
                return document;
            };
            entries
        }
    };
    if !providers.iter().any(|(key, _)| key == "accounts") {
        providers.push(("accounts".to_string(), Json::Object(Vec::new())));
    }
    // The families list is the one array of objects in the tree, so it is the
    // one place the defaults document would put *values* where the walkers
    // need a schema: four entries carrying NVIDIA's `primary`, Token Harbor's
    // `tier_url` and so on, whose length also looks like "the number of
    // families there may be". Replace it with the family keys alone.
    set_key(providers, "families", Json::Array(vec![family_shape()]));
    document
}

/// The schema of one provider family: every key a family entry may carry, in
/// the shape the encoder writes them, with values that mean nothing.
///
/// The values are placeholders because the shape is only ever asked *which
/// keys exist* — no walker copies a value out of it — and the placeholders are
/// what makes every `omitempty` key appear at all. The entry is encoded from
/// the `Family` type itself, so a field added to the struct is a key the shape
/// names without a second edit here.
///
/// This is the deviation from Go's `shapeDocument`, which hands the walkers the
/// defaults document: a family is data (a settings entry), not a schema value,
/// and conflating the two is what let `config set` rewrite NVIDIA's row as if
/// it were adding a family.
fn family_shape() -> Json {
    let family = Family {
        prefix: FAMILY_SHAPE_MARK.to_string(),
        display_name: FAMILY_SHAPE_MARK.to_string(),
        key_prefix: FAMILY_SHAPE_MARK.to_string(),
        base_url: FAMILY_SHAPE_MARK.to_string(),
        client_base_url: FAMILY_SHAPE_MARK.to_string(),
        free_only: true,
        default_max_tokens: 1,
        primary: FAMILY_SHAPE_MARK.to_string(),
        small: FAMILY_SHAPE_MARK.to_string(),
        enabled: true,
        legacy_glob: FAMILY_SHAPE_MARK.to_string(),
        bare_first_id: true,
        use_global_base_url: true,
        reasoning_effort: FAMILY_SHAPE_MARK.to_string(),
        tier_url: FAMILY_SHAPE_MARK.to_string(),
        free_suffix: true,
        has_pricing: true,
        wire_api: FAMILY_SHAPE_MARK.to_string(),
        models: FAMILY_SHAPE_MARK.to_string(),
        free_models_field: true,
        free_marker: FAMILY_SHAPE_MARK.to_string(),
        // A header name carries the shape mark so the key is named, and the
        // map carries one entry whose key and value are both the mark, because
        // omitempty drops an empty map and would leave the key unnamed. The
        // shape's own test checks every value is the mark, so the entry has to
        // be the mark at both ends rather than an invented EXAMPLE header.
        api_key_header: FAMILY_SHAPE_MARK.to_string(),
        extra_headers: [(FAMILY_SHAPE_MARK.to_string(), FAMILY_SHAPE_MARK.to_string())]
            .into_iter()
            .collect(),
        // The two fields the inventory added. Both carry the mark rather than
        // `..Default::default()`: an empty string is dropped by `to_json`'s
        // omitempty, so a default here would make `config set
        // providers.families.<prefix>.auth` stop finding the key at all.
        auth: FAMILY_SHAPE_MARK.to_string(),
        health_caveat: FAMILY_SHAPE_MARK.to_string(),
    };
    let mut settings = omega_settings::Settings::default();
    settings.providers.families = vec![family];
    match settings
        .to_json()
        .get("providers")
        .and_then(|providers| providers.get("families"))
    {
        Some(Json::Array(families)) => families
            .first()
            .cloned()
            .unwrap_or(Json::Object(Vec::new())),
        _ => Json::Object(Vec::new()),
    }
}

/// The placeholder every field of [`family_shape`] carries. It is never written
/// to the settings file: the shape is read for its keys, never for its values,
/// so the mark only has to be unlike any value an operator would write.
const FAMILY_SHAPE_MARK: &str = "?";

/// Copies empty lists and empty strings from `source` into `destination` where
/// the destination lacks the key or holds a JSON null (a nil slice marshals as
/// null, which is not a list the walker can enter).
///
/// Go: `func mergeShapeLists(dst, src map[string]any)`.
fn merge_shape_lists(destination: &mut Json, source: &Json) {
    let Json::Object(source_entries) = source else {
        return;
    };
    let Json::Object(destination_entries) = destination else {
        return;
    };
    for (key, value) in source_entries {
        match destination_entries
            .iter_mut()
            .find(|(existing, _)| existing == key)
        {
            None => destination_entries.push((key.clone(), value.clone())),
            Some((_, target)) => {
                if matches!(target, Json::Null) {
                    *target = value.clone();
                } else if matches!(target, Json::Object(_)) && matches!(value, Json::Object(_)) {
                    merge_shape_lists(target, value);
                }
            }
        }
    }
}

/// Sets one key in the raw file overlay.
///
/// The overlay and the schema are walked in parallel: the overlay holds the
/// file's own values, the schema knows which key paths exist. Intermediate
/// objects are created on demand, so only the edited path is written and the
/// defaults are never materialized into the file.
///
/// Go: `func setOverlayValue(overlay, shape map[string]any, path string, value any) (map[string]any, error)`.
fn set_overlay_value(
    overlay: &mut Json,
    shape: &Json,
    path: &str,
    value: Json,
) -> Result<(), String> {
    let parts: Vec<&str> = path.split('.').collect();
    if parts.is_empty() || parts[0].is_empty() {
        return Err(EMPTY_SETTING_PATH.to_string());
    }
    set_in_node(overlay, shape, &parts, "", value)?;
    if !matches!(overlay, Json::Object(_)) {
        return Err(format!("no such setting: {}", path));
    }
    Ok(())
}

/// Walks one level of the overlay for `set`.
///
/// Go: `func setInNode(node, shape any, parts []string, prefix string, value any) (any, error)`.
fn set_in_node(
    node: &mut Json,
    shape: &Json,
    parts: &[&str],
    prefix: &str,
    value: Json,
) -> Result<(), String> {
    let Some((part, rest)) = parts.split_first() else {
        return Err(EMPTY_SETTING_PATH.to_string());
    };
    let part = *part;
    let last = rest.is_empty();
    let freeform = is_freeform_path(prefix);

    match node {
        Json::Object(entries) => {
            let shape_entries = shape.as_object();
            if last {
                // The account map is the one place a key is not in the schema.
                if !freeform && !shape_entries.is_some_and(|map| has_key(map, part)) {
                    return Err(no_such_setting(prefix, part));
                }
                set_key(entries, part, value);
                return Ok(());
            }
            // A key the schema does not know is a typo, unless it sits under the
            // free-form account map — and Go refuses that too, because the
            // account map holds plain strings and there is nothing below it.
            if !shape_entries.is_some_and(|map| has_key(map, part)) || freeform {
                return Err(no_such_setting(prefix, part));
            }
            let mut child_shape: Option<Json> =
                shape_entries.and_then(|map| get_key(map, part)).cloned();
            // A JSON null (a list setting that was never filled) is an empty
            // container, not an unknown key; the next path element decides
            // whether it is a list or a map when the schema's own value is null
            // too.
            if matches!(get_key(entries, part), None | Some(Json::Null)) {
                // The schema's own value decides first: a list of objects keeps
                // its element schema, so the array branch below still knows
                // which keys an element may carry. Substituting an empty list
                // for it would tell the array branch the list has no elements,
                // which is a fact about the file and not about the schema.
                if is_index_like(peek_next_part(parts))
                    && !matches!(child_shape, Some(Json::Array(_)))
                {
                    child_shape = Some(Json::Array(Vec::new()));
                } else if matches!(child_shape, Some(Json::Null)) {
                    child_shape = Some(Json::Object(Vec::new()));
                }
                match child_shape {
                    Some(Json::Object(_)) => set_key(entries, part, Json::Object(Vec::new())),
                    Some(Json::Array(_)) => set_key(entries, part, Json::Array(Vec::new())),
                    _ => return Err(no_such_setting(prefix, part)),
                }
            }
            let child = get_key_mut(entries, part).expect("the key was just created or found");
            let shape_child = child_shape.unwrap_or(Json::Null);
            set_in_node(child, &shape_child, rest, &join_path(prefix, part), value)
        }
        Json::Array(items) => {
            let index = parse_index(part)?;
            let mut shape_items: Vec<Json> = match shape {
                Json::Array(items) => items.clone(),
                _ => Vec::new(),
            };
            // An index the file does not have is a new entry, not an edit. For
            // a list of objects — the families — that is exactly the write that
            // produces a contradictory row, so it is refused here and the
            // operator is sent to the command that adds one. The flat lists
            // keep the padding Go does: their elements are values, and the
            // validation after the edit catches a list a value cannot make
            // consistent.
            if index >= items.len() && element_is_an_object(&shape_items) {
                return Err(no_such_list_element(prefix, part, items.len()));
            }
            // The file's list can be shorter than the element being written (the
            // settings were just introduced), so the list grows to the index and
            // the elements in between stay nil (the CLI fills them).
            while items.len() <= index {
                items.push(Json::Null);
            }
            // The element schema repeats: every element of a list of objects
            // has the same keys, however many entries the file carries, so the
            // shape never limits which index is addressable and never hands one
            // entry another entry's values.
            while shape_items.len() <= index {
                let element = shape_items.last().cloned().unwrap_or(Json::Null);
                shape_items.push(element);
            }
            if last {
                items[index] = value;
                return Ok(());
            }
            set_in_node(
                &mut items[index],
                &shape_items[index],
                rest,
                &join_path(prefix, part),
                value,
            )
        }
        _ => Err(no_such_setting(prefix, part)),
    }
}

/// Reports whether the elements this list's schema describes are objects, which
/// is what makes a padded (nil) element unusable: a nil scalar slot can be
/// written directly, a nil object cannot carry a key.
///
/// The families list's schema is one object (see [`family_shape`]) that the
/// array branch repeats, so a schema of any length answers the same way.
fn element_is_an_object(shape_items: &[Json]) -> bool {
    shape_items
        .last()
        .is_some_and(|element| matches!(element, Json::Object(_)))
}

/// The error an index beyond the file's list answers, instead of Go's
/// "no such setting": the operator asked for an entry that is not there, so the
/// answer names the indexes that are and the command that adds one.
fn no_such_list_element(prefix: &str, part: &str, existing: usize) -> String {
    let path = join_path(prefix, part);
    let range = match existing {
        0 => "the settings file has no entries in this list".to_string(),
        1 => "the settings file has index 0".to_string(),
        count => format!("the settings file has indexes 0 to {}", count - 1),
    };
    if prefix == FAMILIES_PATH {
        return format!(
            "no such family: {} ({range}); add a provider family with \
             `omega-auto-services providers add --prefix <PREFIX> --base-url <URL> --wire-api <chat|responses>`",
            path
        );
    }
    format!("no such setting: {} ({})", path, range)
}

/// Removes one key from the raw file overlay, so the default applies again. A
/// key that is not in the file is an error: the caller asked to remove
/// something that was never set.
///
/// Go: `func unsetOverlayValue(overlay, shape map[string]any, path string) (map[string]any, error)`.
fn unset_overlay_value(overlay: &mut Json, shape: &Json, path: &str) -> Result<(), String> {
    let parts: Vec<&str> = path.split('.').collect();
    if parts.is_empty() || parts[0].is_empty() {
        return Err(EMPTY_SETTING_PATH.to_string());
    }
    unset_in_node(overlay, shape, &parts, "")?;
    if !matches!(overlay, Json::Object(_)) {
        return Err(format!("no such setting: {}", path));
    }
    Ok(())
}

/// Walks one level of the overlay for `unset`.
///
/// Go: `func unsetInNode(node, shape any, parts []string, prefix string) (any, error)`.
fn unset_in_node(
    node: &mut Json,
    shape: &Json,
    parts: &[&str],
    prefix: &str,
) -> Result<(), String> {
    let Some((part, rest)) = parts.split_first() else {
        return Err(EMPTY_SETTING_PATH.to_string());
    };
    let part = *part;
    let last = rest.is_empty();

    match node {
        Json::Object(entries) => {
            if get_key(entries, part).is_none() {
                return Err(format!(
                    "{} is not set in the settings file",
                    join_path(prefix, part)
                ));
            }
            if last {
                entries.retain(|(key, _)| key != part);
                return Ok(());
            }
            let child_shape = shape
                .as_object()
                .and_then(|map| get_key(map, part))
                .cloned()
                .ok_or_else(|| no_such_setting(prefix, part))?;
            let child = get_key_mut(entries, part).expect("the key is present");
            unset_in_node(child, &child_shape, rest, &join_path(prefix, part))
        }
        Json::Array(items) => {
            let index = parse_index(part)?;
            if last {
                // Removing a list element shifts the following indexes; the
                // validation after the edit rejects an inconsistent list. Go
                // slices without a bound check here; see the module doc.
                if index >= items.len() {
                    return Err(format!(
                        "{} is not set in the settings file",
                        join_path(prefix, part)
                    ));
                }
                items.remove(index);
                return Ok(());
            }
            let mut shape_items: Vec<Json> = match shape {
                Json::Array(items) => items.clone(),
                _ => Vec::new(),
            };
            // The element schema repeats, exactly as `set` does: a family
            // `providers add` created beyond the shipped four is as editable
            // and as unsettable as one of them.
            while shape_items.len() <= index {
                let element = shape_items.last().cloned().unwrap_or(Json::Null);
                shape_items.push(element);
            }
            if index >= shape_items.len() {
                return Err(no_such_setting(prefix, part));
            }
            // Go indexes the file's list without a bound check, so an element
            // the schema allows but the file never filled panics there; see the
            // module doc.
            let Some(child) = items.get_mut(index) else {
                return Err(format!(
                    "{} is not set in the settings file",
                    join_path(prefix, part)
                ));
            };
            unset_in_node(child, &shape_items[index], rest, &join_path(prefix, part))
        }
        _ => Err(no_such_setting(prefix, part)),
    }
}

/// Reports whether the keys below the given path are free-form (the providers
/// account map is keyed by credential variable name).
///
/// Go: `func isFreeformPath(prefix string) bool`.
fn is_freeform_path(prefix: &str) -> bool {
    prefix == ACCOUNTS_PATH
}

/// Joins a walked path with the element being visited.
///
/// Go: `func joinPath(prefix, part string) string`.
fn join_path(prefix: &str, part: &str) -> String {
    if prefix.is_empty() {
        return part.to_string();
    }
    format!("{}.{}", prefix, part)
}

/// Go's `no such setting: <path>` error text.
fn no_such_setting(prefix: &str, part: &str) -> String {
    format!("no such setting: {}", join_path(prefix, part))
}

/// Looks a key up in an object's entries.
fn has_key(entries: &[(String, Json)], key: &str) -> bool {
    entries.iter().any(|(existing, _)| existing == key)
}

/// Looks a key up in an object's entries, returning the value.
fn get_key<'a>(entries: &'a [(String, Json)], key: &str) -> Option<&'a Json> {
    entries
        .iter()
        .find(|(existing, _)| existing == key)
        .map(|(_, value)| value)
}

/// Looks a key up in an object's entries, returning the value for mutation.
fn get_key_mut<'a>(entries: &'a mut [(String, Json)], key: &str) -> Option<&'a mut Json> {
    entries
        .iter_mut()
        .find(|(existing, _)| existing == key)
        .map(|(_, value)| value)
}

/// Writes a key into an object's entries, replacing an existing key in place.
fn set_key(entries: &mut Vec<(String, Json)>, key: &str, value: Json) {
    if let Some(slot) = entries.iter_mut().find(|(existing, _)| existing == key) {
        slot.1 = value;
    } else {
        entries.push((key.to_string(), value));
    }
}

/// Reports whether a path element addresses a list element.
///
/// Go: `func isIndexLike(part string) bool`.
fn is_index_like(part: &str) -> bool {
    !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())
}

/// Returns the element after the one being walked.
///
/// Go: `func peekNextPart(parts []string) string`.
fn peek_next_part<'a>(parts: &[&'a str]) -> &'a str {
    if parts.len() < 2 {
        return "";
    }
    parts[1]
}

/// Converts a command-line value to the JSON type the field has: booleans,
/// numbers, arrays/objects (JSON), otherwise a plain string.
///
/// Go: `func coerceValue(raw string) any`. The boolean test uses the trimmed,
/// lower-cased text; the JSON test uses the raw text, exactly like Go, because
/// the two `strings` calls in Go look at different values.
fn coerce_value(raw: &str) -> Json {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" => return Json::Bool(true),
        "false" => return Json::Bool(false),
        _ => {}
    }
    if (raw.starts_with('[') || raw.starts_with('{') || raw.starts_with('"'))
        && let Ok(decoded) = json::parse(raw.as_bytes())
    {
        return decoded;
    }
    // `json.Unmarshal` rejects trailing data, unlike a streaming decoder, so
    // "5m" stays a duration string instead of being read as the number 5.
    if let Ok(decoded) = json::parse(raw.as_bytes())
        && matches!(decoded, Json::Number(_))
    {
        return decoded;
    }
    Json::String(raw.to_string())
}

/// Walks a dot path ("providers.families.0.enabled") through a generic
/// document.
///
/// Go: `func documentGet(doc map[string]any, path string) (any, bool)`.
///
/// The one deviation from Go: Go indexes a list without checking the bound, so
/// an out-of-range index panics with a goroutine stack trace and exit status
/// 2. This port reports the key as absent instead, so `config get` fails
/// cleanly with the same "no such setting" message the other miss uses.
fn document_get<'a>(document: &'a Json, path: &str) -> Option<&'a Json> {
    let mut current = document;
    for part in path.split('.') {
        match current {
            Json::Object(entries) => {
                current = entries
                    .iter()
                    .find(|(key, _)| key == part)
                    .map(|(_, value)| value)?;
            }
            Json::Array(items) => {
                let index = parse_index(part).ok()?;
                current = items.get(index)?;
            }
            _ => return None,
        }
    }
    Some(current)
}

/// Validates the numeric form of a list index.
///
/// Go: `func parseIndex(part string) (int, error)`, built on
/// `fmt.Sscanf(part, "%d", &index)`: an optional sign and the digits that
/// follow, stopping at the first character that cannot be part of the number,
/// then a range check (`0 <= index <= 1024`). The bound on the list itself is
/// the caller's.
fn parse_index(part: &str) -> Result<usize, String> {
    // Go's `%d` skips leading whitespace before the number.
    let text = part.trim_start();
    let bytes = text.as_bytes();
    let signed = bytes.first() == Some(&b'+') || bytes.first() == Some(&b'-');
    let start = usize::from(signed);
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    let negative = bytes.first() == Some(&b'-');
    let digits = text.get(start..end).unwrap_or_default();
    if digits.is_empty() {
        return Err(format!("invalid list index {:?}", part));
    }
    // A number that does not fit is an error in Go's scan too.
    let Ok(number) = digits.parse::<i64>() else {
        return Err(format!("invalid list index {:?}", part));
    };
    let signed = if negative { -number } else { number };
    let Ok(index) = usize::try_from(signed) else {
        return Err(format!("invalid list index {:?}", part));
    };
    if index > 1024 {
        return Err(format!("invalid list index {:?}", part));
    }
    Ok(index)
}

/// Writes a document value the way Go's `json.Marshal` does for a generic
/// node: compact, with every object's keys sorted and Go's HTML-safe escaping.
///
/// `show` marshals the settings *struct*, whose field order is the Go
/// declaration order; a `get` value comes from a `map[string]any`, and Go sorts
/// those keys. That is why the two commands use different encoders.
fn marshal_document(value: &Json) -> String {
    json::marshal_compact(&sorted_document(value))
}

/// Rebuilds the value with every object's keys in sorted order, which is what
/// Go's `encoding/json` does when it marshals a `map[string]any`.
fn sorted_document(value: &Json) -> Json {
    match value {
        Json::Object(entries) => {
            let mut entries = entries.clone();
            entries.sort_by(|(left, _), (right, _)| left.cmp(right));
            Json::Object(
                entries
                    .into_iter()
                    .map(|(key, value)| (key, sorted_document(&value)))
                    .collect(),
            )
        }
        Json::Array(items) => Json::Array(items.iter().map(sorted_document).collect()),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The settings file the parity harness writes (rust/parity-check.sh step
    /// 3), byte for byte.
    const HARNESS_SETTINGS: &str = r#"{"bridge":{"enabled":true,"auth_token":"tok"},"autoservices":{"interval":"10m"},"providers":{"families":[{"prefix":"NVIDIA","base_url":"https://integrate.api.nvidia.com/v1","key_prefix":"nvapi-","display_name":"NVIDIA","enabled":true}]}}"#;

    /// Go's `config show` for that file, captured from the deployed binary
    /// (omega-auto-services 1.4.0) with `HOME`, `OMEGA_SETTINGS_FILE`,
    /// `XDG_CONFIG_HOME` and `XDG_STATE_HOME` pointed at empty temporary
    /// directories and no ambient `OMEGA_*` credential variables in the
    /// environment. The three machine-specific paths are placeholders —
    /// `{home}`, `{config_dir}` and `{state_dir}` — which each test fills with
    /// its own temporary paths, so the golden carries no absolute path.
    ///
    /// ## The software inventory
    ///
    /// The document's tail is the `software` section: the 42-entry researched
    /// client inventory that omega-settings ships as settings data
    /// (AGENTS.md rule 44 — the writers read it instead of branching on a
    /// client name). Go 1.4.0's document carries no such section, so the tail
    /// postdates the capture above; it was re-captured from the port's own
    /// rendering on the build box, byte for byte, not composed by hand. The
    /// section is static seed data — every `config_path_*` is a `~/…` or
    /// `%USERPROFILE%…` literal — so it carries no machine-specific path and
    /// takes no placeholder.
    ///
    /// ## The `probes` section
    ///
    /// The complete document also names the per-family probe shapes as
    /// settings — `probes.<family>.<field>`, keyed by the family prefix, with
    /// `liveness_route`, `liveness_is_health_answer`, `rate_limit_before_auth`,
    /// `context_fields`, `context_route`, `context_path` and `note`. That is
    /// the operator's `config set` path for what one family's liveness answer
    /// means and where its models' context windows are read from.
    ///
    /// It is an empty map here for the same reason `agents` is: a row is
    /// operator data, never a literal in the document. The shipped rows live
    /// in `provider-probes.json` beside this crate's manifest and are the
    /// floor, so a family with no row keeps the status-only classification and
    /// a row the operator writes replaces that family's row wholesale — the
    /// semantics `probeshape::ProbeShapes::load` already gives an operator
    /// file of their own.
    ///
    /// It is named rather than left out because `config init` writes a
    /// complete document: an operator who never sees the section cannot
    /// discover it. It is forward-looking for exactly one reason — the
    /// settings loader (`omega_settings::decode_settings`) refuses a root
    /// section it does not declare, so the section becomes loadable, and this
    /// document's output gains it, only once `omega-settings` declares
    /// `probes`. See
    /// [`the_probe_shapes_section_is_refused_until_the_settings_loader_declares_it`]
    /// for the tripwire that says so. Until that lands the document above
    /// carries no `probes` key at all, and this note is the map for finding
    /// it when it appears.
    ///
    /// ## The bridge's nine tunables
    ///
    /// The `bridge` section also carries `call_timeout`, `warmup_budget`,
    /// `overload_bench`, `accept_poll`, `max_connections`, `read_timeout`,
    /// `write_timeout`, `roster_ttl` and `models_timeout`. Go 1.4.0's
    /// document has none of them: its bridge reads its own constants, so the
    /// section ends at `cooldown`. The port moved those constants into
    /// settings (each clamped on load to the point below which it stops
    /// bounding anything), so they print here at the values the bridge
    /// defaults to, and the daemon threads them into
    /// `omega_bridge::BridgeTunables` — the last mile
    /// `omega-cmd-auto-services/src/main.rs` closes.
    const SHOW_REDACTED: &str = r#"{
  "autoservices": {
    "probing_enabled": true,
    "base_url": "https://integrate.api.nvidia.com/v1",
    "interval": "10m0s",
    "model_list_refresh_interval": "30s",
    "probe_timeout": "45s",
    "provider_timeout": "45s",
    "full_rerun_interval": "24h0m0s",
    "models_timeout": "1m0s",
    "media_probe_timeout": "5m0s",
    "concurrency": 3,
    "max_probe_concurrency": 6,
    "healthy_recheck_interval": "1h0m0s",
    "media_recheck_interval": "6h0m0s",
    "overload_cooldown": "2m0s",
    "config_dir": "{config_dir}",
    "state_dir": "{state_dir}",
    "goose": {
      "config_dir": "{home}/.config/goose/custom_providers",
      "provider_name": "nvidia_nim"
    },
    "zed": {
      "enabled": true,
      "path": "{xdg_config_home}/zed/settings.json",
      "rotation": "bridge"
    },
    "reload_interval": "30s"
  },
  "media_fix": {
    "sanitize_controls": true,
    "enabled": true,
    "keep": 1,
    "threshold": 2,
    "interval": "1m0s",
    "max_db_bytes": 268435456,
    "max_control_rows_per_sweep": 2000
  },
  "providers": {
    "keys_file": "",
    "max_accounts": 99,
    "models": "free_only",
    "tier_recheck_interval": "1h0m0s",
    "families": [
      {
        "prefix": "NVIDIA",
        "display_name": "NVIDIA",
        "key_prefix": "nvapi-",
        "base_url": "https://integrate.api.nvidia.com/v1",
        "client_base_url": "https://integrate.api.nvidia.com/v1",
        "free_only": false,
        "default_max_tokens": 0,
        "primary": "nvidia/nemotron-3.5-super-vl-120b-a12b",
        "small": "nvidia/nemotron-3.5-lightning-30b-a3b",
        "enabled": true,
        "legacy_glob": "nim*.env",
        "use_global_base_url": true,
        "wire_api": "chat"
      }
    ]
  },
  "feed": {
    "enabled": false,
    "port": 8090,
    "base_url": "",
    "auth_token": "",
    "read_timeout": "30s",
    "write_timeout": "30s",
    "rate_limit_rps": 100,
    "rate_limit_burst": 200,
    "rate_limit_max_ips": 10000,
    "key_pool": {
      "cooldown": "5m0s",
      "max_failures": 3
    }
  },
  "logging": {
    "level": "info",
    "output": "stderr"
  },
  "server": {
    "host": "127.0.0.1",
    "port": 8080,
    "read_timeout": "30s",
    "write_timeout": "30s"
  },
  "nvidia": {
    "api_key": "",
    "base_url": "https://ai.api.nvidia.com",
    "timeout": "2m0s",
    "max_retries": 3
  },
  "mcp": {
    "name": "omega-media-mcp",
    "version": "1.0.0",
    "transport": "stdio",
    "enabled": true,
    "tool_output_cap": 30000,
    "models": null
  },
  "job": {
    "worker_count": 4,
    "queue_size": 100,
    "max_retries": 3,
    "retry_delay": "5s",
    "timeout": "1h0m0s",
    "concurrency_limit": 10
  },
  "update": {
    "enabled": true,
    "manifest_url": "",
    "check_interval": "6h0m0s",
    "auto_apply": true,
    "allow_prerelease": false,
    "require_checksum": true
  },
  "bridge": {
    "enabled": true,
    "bind": "127.0.0.1",
    "port": 8091,
    "auth_token": "***REDACTED***",
    "allow_anonymous": false,
    "rotation": "least_used",
    "cooldown": "2m0s",
    "call_timeout": "5m0s",
    "header_timeout": "30s",
    "warmup_budget": "30s",
    "overload_bench": "30s",
    "throttle_gate": "5s",
    "limit_queue": "15s",
    "limit_queue_capacity": 64,
    "limit_queue_retries": 2,
    "accept_poll": "1s",
    "max_connections": 512,
    "read_timeout": "1m0s",
    "write_timeout": "1m0s",
    "roster_ttl": "24h0m0s",
    "models_timeout": "1m0s",
    "models": "inherit",
    "mcp": {
      "enabled": true,
      "transport": "stdio"
    }
  },
  "limits": {
    "enabled": true,
    "monitor_interval": "5m0s",
    "model_cooldown": "15m0s",
    "account_cooldown": "30m0s",
    "honor_retry_after": true,
    "drop_limited_models": true
  },
  "memory": {
    "enabled": true,
    "redact": true,
    "compaction": {
      "after_turns": 20,
      "token_budget_pct": 70,
      "token_budget_tokens": 90000,
      "keep_turns": 5,
      "tool_output_cap_bytes": 8192,
      "strategy": "model"
    }
  },
  "clients": {
    "crush": {
      "enabled": true,
      "path": "{home}/.config/crush/crushrc",
      "request_timeout": "25m0s",
      "only_if_installed": false,
      "rotation": "bridge"
    },
    "codex": {
      "enabled": true,
      "path": "{home}/.codex/config.toml",
      "model": "",
      "only_if_installed": false,
      "rotation": ""
    },
    "hermes": {
      "enabled": true,
      "path": "{home}/.hermes/config.yaml",
      "env_path": "{home}/.hermes/.env",
      "model": "",
      "only_if_installed": false,
      "rotation": ""
    },
    "antigravity": {
      "enabled": true,
      "path": "{home}/.gemini/config/mcp_config.json",
      "settings_path": "{home}/.gemini/antigravity-cli/settings.json",
      "model": "",
      "only_if_installed": false,
      "rotation": ""
    },
    "goose": {
      "enabled": true,
      "dir": "{home}/.config/goose/custom_providers",
      "only_if_installed": false,
      "rotation": "bridge"
    },
    "claude": {
      "enabled": true,
      "path": "{home}/.claude/settings.json",
      "base_url": "",
      "mcp": true,
      "only_if_installed": false
    },
    "deepai_code": {
      "enabled": true,
      "path": "{home}/.pi/agent",
      "rotation": "bridge"
    }
  },
  "agents": {},
  "software": [
    {
      "slug": "crush",
      "name": "Crush",
      "enabled": true,
      "config_path_linux": "~/.config/crush/crushrc",
      "config_path_darwin": "~/.config/crush/crushrc",
      "config_path_windows": "%USERPROFILE%\\.config\\crush\\crushrc",
      "format": "json",
      "mcp_key": "mcp",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".crush.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "The only client that expresses all four provider capabilities (custom base URL, per-provider key, model metadata, provider enable flag): $providers/[providers] plus [models]. MCP entry shape MCPConfig: command, args[], env{}, type (stdio|sse|http), url, disabled, disabled_tools[], enabled_tools[], timeout."
    },
    {
      "slug": "claude-code",
      "name": "Claude Code",
      "enabled": true,
      "config_path_linux": "~/.claude/settings.json",
      "config_path_darwin": "~/.claude/settings.json",
      "config_path_windows": "%USERPROFILE%\\.claude\\settings.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".mcp.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness (rule 6): no file channel for a custom model provider — Anthropic-only through ANTHROPIC_BASE_URL/ANTHROPIC_AUTH_TOKEN and apiKeyHelper. User-scope MCP lives in ~/.claude.json; org scope in managed-mcp.json. Project servers need approval keyed to the exact server name."
    },
    {
      "slug": "codex-cli",
      "name": "Codex CLI",
      "enabled": true,
      "config_path_linux": "~/.codex/config.toml",
      "config_path_darwin": "~/.codex/config.toml",
      "config_path_windows": "%USERPROFILE%\\.codex\\config.toml",
      "format": "toml",
      "mcp_key": "mcp_servers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "streamable_http"
      ],
      "project_path": ".codex/config.toml",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: [mcp_servers.\u003cname\u003e] TOML tables share config.toml with [model_providers]; an inline bearer_token is REFUSED (bearer_token_env_var only), and a denylist keeps provider/endpoint keys out of project config. SSE is not in the verified surface."
    },
    {
      "slug": "cline",
      "name": "Cline",
      "enabled": true,
      "config_path_linux": "~/.cline/cline_mcp_settings.json",
      "config_path_darwin": "~/.cline/cline_mcp_settings.json",
      "config_path_windows": "%USERPROFILE%\\.cline\\cline_mcp_settings.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Overridable with CLINE_MCP_SETTINGS_PATH. The CLI writes a nested {\"transport\":{\"type\":…}} form the reader normalises to flat. Reads are deliberately tolerant: a malformed optional timeout must not reject every MCP server. Fixture: rust/configs/fixtures/cline/."
    },
    {
      "slug": "roo-code",
      "name": "Roo Code",
      "enabled": true,
      "config_path_linux": "~/.roo/mcp_settings.json",
      "config_path_darwin": "~/.roo/mcp_settings.json",
      "config_path_windows": "%USERPROFILE%\\.roo\\mcp_settings.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Cline-compatible entry shape inherited from the same MCP family. The VS Code install keeps the file in globalStorage or at roo-cline.customStoragePath. A malformed cli-settings.json throws out of loadSettings (exit 1). Fixture: rust/configs/fixtures/roo-code/."
    },
    {
      "slug": "kilo-code",
      "name": "Kilo Code",
      "enabled": true,
      "config_path_linux": "~/.config/kilo/kilo.jsonc",
      "config_path_darwin": "~/.config/kilo/kilo.jsonc",
      "config_path_windows": "%APPDATA%\\kilo\\kilo.jsonc",
      "format": "jsonc",
      "mcp_key": "mcp",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "streamable_http"
      ],
      "project_path": "kilo.jsonc",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: type \"local\"|\"remote\" unions with command as ONE array; env is an alias for environment; oauth is a structured object or false; eight config layers feed the merge. SSE is not in the schema. Fixture: rust/configs/fixtures/kilo-code/."
    },
    {
      "slug": "continue",
      "name": "Continue",
      "enabled": true,
      "config_path_linux": "~/.continue/config.yaml",
      "config_path_darwin": "~/.continue/config.yaml",
      "config_path_windows": "%USERPROFILE%\\.continue\\config.yaml",
      "format": "yaml",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".continue/mcpServers",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Two channels: an mcpServers ARRAY in config.yaml (stdio {name,command,type,args,env,cwd}; http/sse {name,url,type,apiKey,requestOptions}) plus per-server JSON files under ~/.continue/mcpServers/. A broken server degrades the config (fatal:false), never blocks it. Fixture: rust/configs/fixtures/continue/."
    },
    {
      "slug": "cursor",
      "name": "Cursor",
      "enabled": true,
      "config_path_linux": "~/.cursor/mcp.json",
      "config_path_darwin": "~/.cursor/mcp.json",
      "config_path_windows": "%USERPROFILE%\\.cursor\\mcp.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "streamable_http"
      ],
      "project_path": ".cursor/mcp.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "rust/configs/software.40.md marks this row UNVERIFIED; PLUGIN-MCP-SURFACE.md §8 established the path from the client's own docs. Interpolation ${env:NAME}, ${userHome}, ${workspaceFolder}. The Terminal UI reads [mcp_servers] in config.toml and ships `grok mcp add`."
    },
    {
      "slug": "windsurf",
      "name": "Windsurf",
      "enabled": true,
      "config_path_linux": "~/.codeium/windsurf/mcp_config.json",
      "config_path_darwin": "~/.codeium/windsurf/mcp_config.json",
      "config_path_windows": "%USERPROFILE%\\.codeium\\windsurf\\mcp_config.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: the remote arm's URL key is `serverUrl`, not `url`. software.40.md records the app data directory only (\"internals not documented\"); the mcp_config.json path is PLUGIN-MCP-SURFACE.md §9."
    },
    {
      "slug": "zed",
      "name": "Zed",
      "enabled": true,
      "config_path_linux": "~/.config/zed/settings.json",
      "config_path_darwin": "~/.config/zed/settings.json",
      "config_path_windows": "%APPDATA%\\Zed\\settings.json",
      "format": "json",
      "mcp_key": "context_servers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: the ONLY client whose top-level MCP key differs — `context_servers`. Writing an mcpServers-shaped blob into Zed's settings.json is a broken connection. Fixture: rust/configs/fixtures/zed/."
    },
    {
      "slug": "aider",
      "name": "Aider",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "yaml",
      "mcp_verdict": "NONE",
      "file_installable": false,
      "project_path": ".aider.conf.yml",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Established absence of an MCP surface (PLUGIN-MCP-SURFACE.md section 11), documented rather than folded into UNKNOWN. ~/.aider.conf.yml exists and carries per-provider api-base/api-key, but there is no MCP registration to write into it, so the entry ships disabled."
    },
    {
      "slug": "gemini-cli",
      "name": "Gemini CLI",
      "enabled": true,
      "config_path_linux": "~/.gemini/settings.json",
      "config_path_darwin": "~/.gemini/settings.json",
      "config_path_windows": "%USERPROFILE%\\.gemini\\settings.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".gemini/settings.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "The workspace file is loaded but must be trusted before it may choose credentials or commands."
    },
    {
      "slug": "qwen-code",
      "name": "Qwen Code",
      "enabled": true,
      "config_path_linux": "~/.qwen/settings.json",
      "config_path_darwin": "~/.qwen/settings.json",
      "config_path_windows": "%USERPROFILE%\\.qwen\\settings.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".qwen/settings.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "gemini-lineage settings shape; QWEN_HOME relocates the directory. OpenAI-compatible endpoints also arrive through OPENAI_API_KEY/OPENAI_BASE_URL."
    },
    {
      "slug": "amp",
      "name": "Amp",
      "enabled": true,
      "config_path_linux": "~/.config/amp/settings.json",
      "config_path_darwin": "~/.config/amp/settings.json",
      "config_path_windows": "%USERPROFILE%\\.config\\amp\\settings.json",
      "format": "jsonc",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "streamable_http"
      ],
      "project_path": ".amp/settings.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: the key is nested as `amp.mcpServers`; three local channels (--mcp-config \u003e workspace \u003e user \u003e skills) and a workspace server needs `amp mcp approve`. Remote definitions live on ampcode.com behind an account API. No file channel for a custom model provider."
    },
    {
      "slug": "droid",
      "name": "Droid",
      "enabled": true,
      "config_path_linux": "~/.factory/settings.json",
      "config_path_darwin": "~/.factory/settings.json",
      "config_path_windows": "%USERPROFILE%\\.factory\\settings.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".factory/mcp.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "CLI channel `droid mcp add` alongside the files. software.40.md records no provider/model list: a `model` id plus org policy only."
    },
    {
      "slug": "openhands",
      "name": "OpenHands",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "env",
      "mcp_verdict": "UNKNOWN",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Configuration is environment variables in V1 (LLM_API_KEY, LLM_MODEL, LLM_BASE_URL); the legacy config.toml [llm] is archived. ~/.openhands is a state directory, not a config file, and no MCP registration surface is recorded (PLUGIN-MCP-SURFACE.md section 16 names what was checked), so the entry ships disabled."
    },
    {
      "slug": "void",
      "name": "Void",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "json",
      "mcp_verdict": "MARKETPLACE-GUI",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: MCP state lives in the encrypted VS Code Application-storage blob (void.settingsServiceStorageII, mcpUserStateOfName); no plaintext file exists and a decrypt failure silently resets all settings. The editor's settings.json exists but carries no MCP registration, so the tool reports \"operator action required\" instead of writing."
    },
    {
      "slug": "pearai",
      "name": "PearAI",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "json",
      "mcp_verdict": "UNKNOWN",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Config format and full JSON schema verified (models[] with apiKey, apiBase, contextLength, capabilities, engine); the on-disk location is opened by an editor command only, so no path ships. software.40.md: \"a wrong path writes into a file that is not read\"."
    },
    {
      "slug": "trae",
      "name": "Trae",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".trae/mcp.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Only the project-scoped .trae/mcp.json is established, and only after the operator's Enable-Project-MCP toggle; the global and marketplace channels are GUI. software.40.md marks the row UNVERIFIED (docs.trae.ai is JS-rendered), so no user-global path ships."
    },
    {
      "slug": "kiro",
      "name": "Kiro",
      "enabled": true,
      "config_path_linux": "~/.kiro/settings/mcp.json",
      "config_path_darwin": "~/.kiro/settings/mcp.json",
      "config_path_windows": "%USERPROFILE%\\.kiro\\settings\\mcp.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".kiro/settings/mcp.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: agent \u003e workspace \u003e global with same-name OVERRIDE (not merge), a top-level identityProvider{} block only in the user mcp.json, and a sandbox that wraps stdio MCP servers. CLI channel `kiro-cli mcp add`."
    },
    {
      "slug": "copilot-cli",
      "name": "Copilot CLI",
      "enabled": true,
      "config_path_linux": "~/.copilot/mcp-config.json",
      "config_path_darwin": "~/.copilot/mcp-config.json",
      "config_path_windows": "%USERPROFILE%\\.copilot\\mcp-config.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".mcp.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "COPILOT_HOME relocates the directory. A 7-layer settings cascade with MDM floors sits above the file; --additional-mcp-config is the flag channel. software.40.md marked the row UNVERIFIED; PLUGIN-MCP-SURFACE.md §21 established the paths."
    },
    {
      "slug": "copilot-chat",
      "name": "Copilot Chat",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "json",
      "mcp_verdict": "UNKNOWN",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "The 177-key VS Code settings enumeration was checked and carries no user-server registration key (PLUGIN-MCP-SURFACE.md §22). No path ships."
    },
    {
      "slug": "junie",
      "name": "Junie",
      "enabled": true,
      "config_path_linux": "~/.junie/mcp/mcp.json",
      "config_path_darwin": "~/.junie/mcp/mcp.json",
      "config_path_windows": "%USERPROFILE%\\.junie\\mcp\\mcp.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".junie/mcp/mcp.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "software.40.md marked the row UNVERIFIED (the JetBrains help page redirects to a JS-rendered site); PLUGIN-MCP-SURFACE.md §23 established both paths."
    },
    {
      "slug": "amazon-q",
      "name": "Amazon Q",
      "enabled": true,
      "config_path_linux": "~/.aws/amazonq/mcp.json",
      "config_path_darwin": "~/.aws/amazonq/mcp.json",
      "config_path_windows": "%USERPROFILE%\\.aws\\amazonq\\mcp.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".amazonq/mcp.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "CLI channel `q mcp add`; the agent also carries its own mcpServers block. software.40.md marked the row UNVERIFIED; PLUGIN-MCP-SURFACE.md §24 established the paths."
    },
    {
      "slug": "jetbrains-ai",
      "name": "JetBrains AI",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "app-store",
      "mcp_verdict": "MARKETPLACE-GUI",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "IDE-managed: Settings \u003e MCP dialog, org-managed through IDE Services, no file path published (PLUGIN-MCP-SURFACE.md §25). No path ships."
    },
    {
      "slug": "sourcegraph-cody",
      "name": "Sourcegraph Cody",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": ".vscode/cody.json",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: the registration is the VS Code settings key `cody.mcpServers`, i.e. a key written into the host editor's settings.json rather than a file Cody owns. The editor settings paths are the standard VS Code locations. Models are server-side (Cody gateway); no local provider list."
    },
    {
      "slug": "tabnine",
      "name": "Tabnine",
      "enabled": true,
      "config_path_linux": "~/.tabnine/mcp_servers.json",
      "config_path_darwin": "~/.tabnine/mcp_servers.json",
      "config_path_windows": "%USERPROFILE%\\.tabnine\\mcp_servers.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "CLI",
      "file_installable": false,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "The documented channel is the CLI (`tabnine mcp add/list/enable/disable/remove`), so PLUGIN-MCP-SURFACE.md scores this CLI rather than FILE even though ~/.tabnine/mcp_servers.json and the settings `mcpServers` key also exist. Enablement is a separate file, so the removal path sets a flag rather than deleting."
    },
    {
      "slug": "codeium",
      "name": "Codeium",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "",
      "mcp_verdict": "NONE",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Established absence: the full plugin tree was inspected and carries no MCP surface (PLUGIN-MCP-SURFACE.md §28). software.40.md marks the row UNVERIFIED because docs.codeium.com is identical to the Windsurf docs."
    },
    {
      "slug": "warp",
      "name": "Warp",
      "enabled": true,
      "config_path_linux": "~/.warp/.mcp.json",
      "config_path_darwin": "~/.warp/.mcp.json",
      "config_path_windows": "%USERPROFILE%\\.warp\\.mcp.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: two files, two surfaces, no project MCP — the app reads ~/.warp/.mcp.json, the CLI reads only ~/.warp_cli/.mcp.json, project-scoped MCP files are invisible to the CLI, and credentials never migrate between them."
    },
    {
      "slug": "wave",
      "name": "Wave",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "json",
      "mcp_verdict": "NONE",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Established absence of an MCP surface in the cited Go sources (PLUGIN-MCP-SURFACE.md section 30). ~/.waveterm/config/settings.json exists and carries waveai.json presets and settings `ai` modes with custom endpoints, but there is no MCP registration to write, so the entry ships disabled. WAVETERM_CONFIG_HOME relocates the directory. Fixture: rust/configs/fixtures/wave/."
    },
    {
      "slug": "avantenvim",
      "name": "avante.nvim",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "lua",
      "mcp_verdict": "UNKNOWN",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Configuration is a Lua `require(\"avante\").setup{…}` call, not a dedicated file, so no path can be resolved; a `providers` table (endpoint, api_key_name, model, per-provider metadata) is the provider channel. ACP is documented, MCP is not (PLUGIN-MCP-SURFACE.md §31). Fixture: rust/configs/fixtures/avante/."
    },
    {
      "slug": "codecompanionnvim",
      "name": "codecompanion.nvim",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "lua",
      "mcp_verdict": "UNKNOWN",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Configuration is a Lua `require(\"codecompanion\").setup{…}` call; its `adapters` table (model, endpoint, schema, context/token limits) is the provider channel. Adapters and ACP are documented, MCP is not (PLUGIN-MCP-SURFACE.md §32). Fixture: rust/configs/fixtures/codecompanion/."
    },
    {
      "slug": "llm-vscode",
      "name": "llm-vscode",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "",
      "mcp_verdict": "NONE",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Established absence: \"no MCP surface exists in either repository\" (PLUGIN-MCP-SURFACE.md §33). software.40.md could not locate the repository at all (hint/llm-vscode 404), so no path ships and the entry stays disabled."
    },
    {
      "slug": "chatgpt-desktop",
      "name": "ChatGPT-Desktop",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "app-store",
      "mcp_verdict": "NONE",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "No documented MCP channel for the app: \"no mcp.json path, no settings page … is published\" (PLUGIN-MCP-SURFACE.md §34). Account-based; the Codex view's ~/.codex/config.toml is the partial exception and is owned by the codex-cli entry."
    },
    {
      "slug": "librechat",
      "name": "LibreChat",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "yaml",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "project_path": "librechat.yaml",
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: librechat.yaml is a PROJECT-ROOT file with no home-directory location, so no per-platform config path exists. The entry ships disabled rather than carrying a bare relative path that would resolve against the daemon's working directory. An admin API can HIDE servers per principal without deleting them; stdio servers are process-backed and shared by every user, so they can never be hidden. Fixture: rust/configs/fixtures/librechat/."
    },
    {
      "slug": "open-webui",
      "name": "Open WebUI",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "env",
      "mcp_verdict": "UNKNOWN",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Providers are managed in the UI and arrive through environment variables / .env (e.g. OPENAI_API_BASE_URLS); no file-based provider list and no MCP registration surface recorded (PLUGIN-MCP-SURFACE.md §36)."
    },
    {
      "slug": "anythingllm",
      "name": "AnythingLLM",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "env",
      "mcp_verdict": "UNKNOWN",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Providers are managed in the UI; only an ApiKey `mcp` scope appears in the cited sources (PLUGIN-MCP-SURFACE.md §37). collector/.env.example is the closest file channel."
    },
    {
      "slug": "jan",
      "name": "Jan",
      "enabled": true,
      "config_path_linux": "~/.jan/config.toml",
      "config_path_darwin": "~/.jan/config.toml",
      "config_path_windows": "%USERPROFILE%\\.jan\\config.toml",
      "format": "toml",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "[provider] tables carry api keys, endpoints and models; per-project state is ~/.jan/projects/\u003cid\u003e/agent.toml. The desktop MCP store is mcp_config.json in the Jan data folder. CLI channel `jan cli mcp add`. Fixture: rust/configs/fixtures/jan/."
    },
    {
      "slug": "msty",
      "name": "Msty",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "app-store",
      "mcp_verdict": "MARKETPLACE-GUI",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: \"MCP servers are stored in the app, not in a mcp.json-style file the bridge can write\" (Toolbox \u003e Tools \u003e Add New Tool). Custom providers go through Settings \u003e Model Providers \u003e Add Provider \u003e OpenAI-compatible. State portability is export/import zips."
    },
    {
      "slug": "cherry-studio",
      "name": "Cherry Studio",
      "enabled": false,
      "config_path_linux": "",
      "config_path_darwin": "",
      "config_path_windows": "",
      "format": "sqlite",
      "mcp_verdict": "UNKNOWN",
      "file_installable": false,
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "The provider/model store is SQLite (user_provider/user_model under ~/.config/CherryStudio or the Electron userData), and a written provider row STARTS DISABLED (isEnabled defaults false). MCP config handling \"was not read\" in the research, so a FILE verdict is unlikely but unverified and the entry ships disabled. Fixture: rust/configs/fixtures/cherry-studio/."
    },
    {
      "slug": "chatbox",
      "name": "Chatbox",
      "enabled": true,
      "config_path_linux": "~/.config/xyz.chatboxapp.ce/config.json",
      "config_path_darwin": "~/Library/Application Support/xyz.chatboxapp.ce/config.json",
      "config_path_windows": "%APPDATA%\\xyz.chatboxapp.ce\\config.json",
      "format": "json",
      "mcp_key": "mcpServers",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "sse",
        "streamable_http"
      ],
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "The MCP registration is `settings.mcp.servers[]` plus `settings.mcp.enabledBuiltinServers[]` in the electron-store config.json, with a per-server `enabled` flag. An unparseable config is CLEARED and repopulated from defaults, then recovered from config-backup-* newest-first. Fixture: rust/configs/fixtures/chatbox/."
    },
    {
      "slug": "goose",
      "name": "Goose",
      "enabled": true,
      "config_path_linux": "~/.config/goose/config.yaml",
      "config_path_darwin": "~/.config/goose/config.yaml",
      "config_path_windows": "%APPDATA%\\Block\\goose\\config\\config.yaml",
      "format": "yaml",
      "mcp_key": "extensions",
      "mcp_verdict": "FILE",
      "file_installable": true,
      "transports": [
        "stdio",
        "streamable_http"
      ],
      "only_if_installed": true,
      "rotation": "bridge",
      "notes": "Documented uniqueness: the MCP client registration is the `extensions:` block, not `mcpServers`, with type builtin|platform|stdio|streamable_http and SSE explicitly UNSUPPORTED (\"migrate old SSE configurations to streamable_http\"); env plumbing is env_keys/envs. XDG is NOT used; GOOSE_PATH_ROOT relocates everything. Fixture: rust/configs/fixtures/goose/."
    }
  ]
}
"#;

    /// One hermetic run of the group: a temporary settings file, a lookup that
    /// answers from that directory and nothing else, and the command's
    /// captured stdout.
    struct Run {
        output: String,
        code: i32,
        /// The values the lookup answered with, which is what fills the
        /// golden's placeholders.
        environment: Vec<(String, String)>,
        /// Keeps the temporary directory alive for the whole test.
        _directory: tempfile::TempDir,
    }

    /// One of the module's two command groups, as the injected entry point the
    /// tests drive: both groups take the arguments, the logger, the output
    /// stream and the environment lookup.
    type CommandFn =
        fn(&[String], &omega_logging::Logger, &mut dyn Write, &dyn Fn(&str) -> String) -> i32;

    /// One hermetic run of one of the groups, optionally with a settings file in
    /// place. `None` is the "no file yet" state `config init` writes into.
    fn run_with(args: &[&str], body: Option<&str>) -> Run {
        run_command_with(args, body, run_config_command_with_lookup)
    }

    /// The same hermetic run over the `providers` group.
    fn run_providers(args: &[&str], body: Option<&str>) -> Run {
        run_command_with(args, body, run_providers_command_with_lookup)
    }

    fn run_command_with(args: &[&str], body: Option<&str>, command: CommandFn) -> Run {
        let directory = tempfile::tempdir().expect("temporary directory");
        let home = directory.path().join("home");
        let config = directory.path().join("xdg-config");
        let state = directory.path().join("xdg-state");
        let settings = directory.path().join("settings.json");
        for directory in [&home, &config, &state] {
            std::fs::create_dir_all(directory).expect("temporary directory");
        }
        if let Some(body) = body {
            std::fs::write(&settings, body).expect("settings file");
        }
        let environment: Vec<(String, String)> = [
            ("HOME", home.to_string_lossy().into_owned()),
            (
                "OMEGA_SETTINGS_FILE",
                settings.to_string_lossy().into_owned(),
            ),
            ("XDG_CONFIG_HOME", config.to_string_lossy().into_owned()),
            ("XDG_STATE_HOME", state.to_string_lossy().into_owned()),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        let mut output = Vec::new();
        let logger = omega_logging::Logger::default_logger();
        let code = command(&owned, &logger, &mut output, &|key: &str| {
            environment
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        });
        Run {
            output: String::from_utf8(output).expect("utf8 output"),
            code,
            environment,
            _directory: directory,
        }
    }

    fn run(args: &[&str], body: &str) -> Run {
        run_with(args, Some(body))
    }

    /// A run with no settings file at all, which is what `config init` writes
    /// into and what `config set` starts from.
    fn run_absent(args: &[&str]) -> Run {
        run_with(args, None)
    }

    impl Run {
        /// One of the run's own environment values.
        fn value(&self, key: &str) -> String {
            self.environment
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        }

        /// The settings file the lookup points at.
        fn file_path(&self) -> String {
            self.value("OMEGA_SETTINGS_FILE")
        }

        /// A lookup over the run's own environment, so a test can rebuild the
        /// document a command should have written.
        fn lookup(&self) -> impl Fn(&str) -> String + '_ {
            |key: &str| self.value(key)
        }

        /// Fills the golden's placeholders with this run's paths.
        fn expected(&self, golden: &str) -> String {
            let joined = |base: &str, leaf: &str| {
                std::path::Path::new(base)
                    .join(leaf)
                    .to_string_lossy()
                    .into_owned()
            };
            golden
                .replace("{home}", &self.value("HOME"))
                .replace(
                    "{xdg_config_home}",
                    &self.value("XDG_CONFIG_HOME"),
                )
                .replace(
                    "{config_dir}",
                    &joined(&self.value("XDG_CONFIG_HOME"), "crush"),
                )
                .replace(
                    "{state_dir}",
                    &joined(&self.value("XDG_STATE_HOME"), "omega-auto-services"),
                )
        }
    }

    #[test]
    fn show_prints_the_effective_settings_with_secrets_masked() {
        let run = run(&["show"], HARNESS_SETTINGS);
        assert_eq!(run.code, 0, "show must succeed on a valid file");
        assert_eq!(run.output, run.expected(SHOW_REDACTED));
    }

    /// Go's `--raw` capture differs from the redacted one on exactly one
    /// line: the bridge token the settings file sets. Everything else — the
    /// key order, the durations, the XDG-resolved paths — is byte-identical,
    /// which is the point of the pair of golden tests.
    #[test]
    fn show_raw_prints_the_real_values() {
        let run = run(&["show", "--raw"], HARNESS_SETTINGS);
        assert_eq!(run.code, 0, "show --raw must succeed on a valid file");
        let raw = SHOW_REDACTED.replace(
            "\"auth_token\": \"***REDACTED***\"",
            "\"auth_token\": \"tok\"",
        );
        assert_eq!(run.output, run.expected(&raw));
    }

    #[test]
    fn path_prints_the_settings_file_location() {
        let run = run(&["path"], HARNESS_SETTINGS);
        assert_eq!(run.code, 0);
        assert_eq!(
            run.output,
            format!("{}\n", run.value("OMEGA_SETTINGS_FILE"))
        );
    }

    #[test]
    fn validate_accepts_a_valid_file() {
        let run = run(&["validate"], HARNESS_SETTINGS);
        assert_eq!(run.code, 0);
        // Go: `ok` and nothing else. The defaults agree with each other, so
        // the advisory channel has nothing to add and stdout is exactly Go's.
        assert_eq!(run.output, "ok\n");
    }

    /// Go's `config validate` prints `ok` and stops: its settings tree
    /// carries no bridge tunables, so it has no pair that can disagree. The
    /// port prints the advisory under the `ok` — a judgement call the
    /// operator is allowed to make, so it is a note on stdout with exit 0
    /// rather than a refusal.
    #[test]
    fn validate_prints_the_overload_bench_advisory() {
        let run = run(&["validate"], r#"{"bridge":{"overload_bench":"10m"}}"#);
        assert_eq!(run.code, 0, "an advisory never refuses the file");
        assert_eq!(
            run.output,
            "ok\nwarning: bridge.overload_bench: 10m0s is longer than bridge.cooldown \
             (2m0s); an account stands down for longer after an overload than it would \
             after a limit\n"
        );
    }

    /// A stand-down that does not outlast the cooldown is the operator's
    /// intent, not a mistake, so nothing is printed for it.
    #[test]
    fn validate_is_silent_when_the_bench_does_not_outlast_the_cooldown() {
        let run = run(
            &["validate"],
            r#"{"bridge":{"overload_bench":"1m","cooldown":"1m"}}"#,
        );
        assert_eq!(run.code, 0);
        assert_eq!(run.output, "ok\n");
    }

    /// The same advisory rides `config show` after the document, so an
    /// operator reading the effective values does not have to run `validate`
    /// as a second command to learn about it.
    #[test]
    fn show_prints_the_advisory_after_the_document() {
        let run = run(&["show"], r#"{"bridge":{"overload_bench":"10m"}}"#);
        assert_eq!(run.code, 0);
        assert!(
            run.output.starts_with('{'),
            "the document still leads: {}",
            &run.output[..run.output.len().min(40)]
        );
        assert!(
            run.output.ends_with(
                "warning: bridge.overload_bench: 10m0s is longer than bridge.cooldown \
                 (2m0s); an account stands down for longer after an overload than it would \
                 after a limit\n"
            ),
            "{}",
            &run.output[run.output.len().saturating_sub(120)..]
        );
    }

    #[test]
    fn no_arguments_prints_the_usage_and_exits_two() {
        let run = run(&[], HARNESS_SETTINGS);
        // Go: `configUsage()` goes to stderr and returns 2, so stdout stays
        // empty.
        assert_eq!(run.code, 2);
        assert!(run.output.is_empty(), "the usage belongs on stderr");
    }

    #[test]
    fn help_is_not_an_error() {
        let run = run(&["help"], HARNESS_SETTINGS);
        assert_eq!(run.code, 0);
        assert!(run.output.is_empty(), "the usage belongs on stderr");
    }

    /// The editing subcommands are not dispatched yet, so an unknown one is
    /// refused with Go's exit code and writes nothing to stdout.
    #[test]
    fn an_unknown_subcommand_is_refused() {
        let run = run(&["nope"], HARNESS_SETTINGS);
        assert_eq!(run.code, 2);
        assert!(run.output.is_empty());
    }

    /// A file the loader rejects is reported through Go's failure path: exit
    /// 1, nothing on stdout.
    #[test]
    fn an_invalid_file_fails_without_output() {
        let run = run(&["show"], "{\"autoservices\":{\"intervall\":\"5m\"}}");
        assert_eq!(run.code, 1, "a typo in the file must fail the command");
        assert!(run.output.is_empty());
    }

    /// Go prints a `get` value as JSON, so a duration key is a quoted Go
    /// duration string.
    #[test]
    fn get_prints_one_value_as_json() {
        let run = run(&["get", "autoservices.interval"], HARNESS_SETTINGS);
        assert_eq!(run.code, 0);
        assert_eq!(run.output, "\"10m0s\"\n");
    }

    /// The dot path walks a list index, so one family's field is reachable.
    #[test]
    fn get_walks_a_list_index() {
        let run = run(&["get", "providers.families.0.base_url"], HARNESS_SETTINGS);
        assert_eq!(run.code, 0);
        assert_eq!(run.output, "\"https://integrate.api.nvidia.com/v1\"\n");
    }

    /// A secret is masked one key at a time exactly as `show` masks it, unless
    /// `--raw` is given.
    #[test]
    fn get_masks_a_secret_unless_raw() {
        let redacted = run(&["get", "bridge.auth_token"], HARNESS_SETTINGS);
        assert_eq!(redacted.code, 0);
        assert_eq!(redacted.output, "\"***REDACTED***\"\n");

        let raw = run(&["get", "bridge.auth_token", "--raw"], HARNESS_SETTINGS);
        assert_eq!(raw.code, 0);
        assert_eq!(raw.output, "\"tok\"\n");
    }

    /// A section is a `map[string]any` node, so Go's encoder sorts its keys —
    /// the opposite of the declaration order `show` writes.
    #[test]
    fn get_prints_a_section_with_sorted_keys() {
        let run = run(&["get", "nvidia"], HARNESS_SETTINGS);
        assert_eq!(run.code, 0);
        assert_eq!(
            run.output,
            "{\"api_key\":\"\",\"base_url\":\"https://ai.api.nvidia.com\",\"max_retries\":3,\"timeout\":\"2m0s\"}\n"
        );
    }

    /// An `omitempty` list setting is materialised as an empty list, so the key
    /// exists rather than being reported absent.
    #[test]
    fn get_sees_an_empty_list_key() {
        let run = run(&["get", "clients.codex.chatgpt_accounts"], HARNESS_SETTINGS);
        assert_eq!(run.code, 0);
        assert_eq!(run.output, "[]\n");
    }

    /// A missing key is an error on stderr and exit 1, with nothing on stdout.
    #[test]
    fn get_reports_an_unknown_key() {
        let run = run(&["get", "nope.nope"], HARNESS_SETTINGS);
        assert_eq!(run.code, 1);
        assert!(run.output.is_empty());
    }

    /// Go: `if len(args) < 2 { configUsage(); return 2 }`.
    #[test]
    fn get_without_a_key_prints_the_usage() {
        let run = run(&["get"], HARNESS_SETTINGS);
        assert_eq!(run.code, 2);
        assert!(run.output.is_empty(), "the usage belongs on stderr");
    }

    /// `init` on a fresh path writes the complete default document and prints
    /// the path. The expected bytes are rebuilt from the same defaults and the
    /// same lookup, which is what pins the file to the daemon's own paths.
    #[test]
    fn init_writes_the_complete_defaults() {
        let run = run_absent(&["init"]);
        assert_eq!(run.code, 0);
        assert_eq!(run.output, format!("{}\n", run.file_path()));

        let lookup = run.lookup();
        let expected = json::marshal_indent(&defaults_for(&run.value("HOME"), &lookup).to_json());
        let written = std::fs::read_to_string(run.file_path()).expect("the settings file");
        assert_eq!(written, format!("{expected}\n"));
        assert!(
            written.contains("\"interval\": \"10m0s\""),
            "the defaults must be complete: {written}"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(run.file_path())
                .expect("the settings file")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "the settings file must be owner-only");
        }
    }

    /// Go refuses to overwrite an existing file without `--force`, on stderr
    /// and exit 1, and leaves the file untouched.
    #[test]
    fn init_refuses_to_overwrite_without_force() {
        let run = run(&["init"], HARNESS_SETTINGS);
        assert_eq!(run.code, 1);
        assert!(run.output.is_empty(), "the refusal belongs on stderr");
        let written = std::fs::read_to_string(run.file_path()).expect("the settings file");
        assert_eq!(
            written, HARNESS_SETTINGS,
            "an existing file must be left alone"
        );
    }

    /// `--force` overwrites, and `-f` is accepted as the same flag wherever it
    /// appears, exactly like Go's flag loop.
    #[test]
    fn init_force_overwrites_the_file() {
        for flag in ["--force", "-f"] {
            let run = run(&["init", flag], HARNESS_SETTINGS);
            assert_eq!(run.code, 0, "{flag} must overwrite");
            let written = std::fs::read_to_string(run.file_path()).expect("the settings file");
            assert_ne!(written, HARNESS_SETTINGS, "{flag} must replace the file");
            assert!(written.contains("\"interval\": \"10m0s\""));
        }
    }

    /// `reset-defaults` is the same write with a different name, and it needs
    /// the same `--force`.
    #[test]
    fn reset_defaults_matches_init() {
        let without = run(&["reset-defaults"], HARNESS_SETTINGS);
        assert_eq!(without.code, 1, "reset-defaults refuses without --force");
        assert_eq!(
            std::fs::read_to_string(without.file_path()).expect("the settings file"),
            HARNESS_SETTINGS
        );

        let forced = run(&["reset-defaults", "--force"], HARNESS_SETTINGS);
        assert_eq!(forced.code, 0);
        let written = std::fs::read_to_string(forced.file_path()).expect("the settings file");
        assert_ne!(written, HARNESS_SETTINGS);
        assert!(written.contains("\"probing_enabled\": true"));
    }

    /// The complete default document names the per-family probe shapes, so an
    /// operator reading `config init`'s output sees the section that
    /// `config set probes.<family>.<field>` writes into.
    ///
    /// The section is an empty map, not a list of the shipped rows: a row is
    /// operator data, and the document must never carry a literal provider
    /// value (AGENTS.md rules 8, 38 and 39). The shipped rows are the floor
    /// that lives in the data file, which is why an empty map here is not a
    /// contradiction — it says "no operator row of your own yet".
    ///
    /// Ignored while `omega-settings` declares no `probes` root section: the
    /// document above then carries no such key, and asserting one here would
    /// be asserting the golden against itself rather than against what the
    /// settings tree writes. The golden gains the key — and this assertion
    /// with it — the day the loader accepts the section, which
    /// [`the_probe_shapes_section_is_refused_until_the_settings_loader_declares_it`]
    /// is the tripwire for.
    #[ignore = "omega-settings declares no probes root section yet, so the document above carries no probes key; the tripwire test says when to flip this"]
    #[test]
    fn the_default_document_names_the_probe_shapes_section() {
        let document = json::parse(SHOW_REDACTED.as_bytes()).expect("the default document");
        let sections: Vec<&str> = document
            .as_object()
            .expect("an object")
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        let probes = document.get("probes").unwrap_or_else(|| {
            panic!("the document must name the probe-shapes section: {sections:?}")
        });
        assert_eq!(
            probes,
            &Json::Object(Vec::new()),
            "the section carries no row of its own, so no provider value leaks \
             into the document: {probes:?}"
        );
        // The section sits where the settings tree carries it: right after the
        // provider families it governs, so `providers` and `probes` read
        // together.
        let providers = sections
            .iter()
            .position(|key| *key == "providers")
            .expect("providers");
        let probes_at = sections
            .iter()
            .position(|key| *key == "probes")
            .expect("probes");
        assert_eq!(
            probes_at,
            providers + 1,
            "the probe-shapes section follows providers: {sections:?}"
        );
    }

    /// `config init` writes the complete default document and nothing else, so
    /// the file it produces is one the loader accepts: an operator runs
    /// `config init` and then `config validate` over their own file, which is
    /// the round trip this pins.
    #[test]
    fn the_document_config_init_writes_loads_back() {
        let initialised = run_absent(&["init"]);
        assert_eq!(initialised.code, 0);
        let body = std::fs::read_to_string(initialised.file_path()).expect("the settings file");
        let validate = run(&["validate"], &body);
        assert_eq!(
            validate.code, 0,
            "the document config init writes must load back, without an unknown-field refusal"
        );
    }

    /// The tripwire for the section above: the settings loader refuses a root
    /// section it does not declare, so a document that names `probes` is not
    /// loadable yet — and `config init` therefore cannot write one into the
    /// settings file yet either.
    ///
    /// This is the one thing the document change needs from `omega-settings`
    /// (which this crate does not own): a `probes` root section declared in
    /// `Settings`, `Settings::to_json`, `decode_settings` and its
    /// `known_root_field` list, with `config::ProbesShapesConfig` filling it
    /// from `settings.probes`. When it lands, this test fails — the refusal is
    /// gone — which is the signal to flip this module's golden over and let
    /// `config init` write the section for real.
    #[test]
    fn the_probe_shapes_section_is_refused_until_the_settings_loader_declares_it() {
        // A known section still loads, so the refusal below is about the
        // section and not about the document.
        let known = run(&["validate"], r#"{"autoservices":{"interval":"5m"}}"#);
        assert_eq!(known.code, 0, "a known section must load");
        let probes = run(&["validate"], r#"{"probes":{}}"#);
        assert_eq!(
            probes.code, 1,
            "the loader refuses an undeclared section rather than ignoring it"
        );
        assert!(probes.output.is_empty(), "the refusal belongs on stderr");
    }

    /// Reads the settings file back as a document.
    fn written(run: &Run) -> Json {
        json::parse(
            std::fs::read(run.file_path())
                .expect("the settings file")
                .as_slice(),
        )
        .expect("the written settings file is JSON")
    }

    /// The array items of a JSON value, for readable assertions.
    fn items(value: &Json) -> &[Json] {
        match value {
            Json::Array(items) => items,
            _ => &[],
        }
    }

    /// `set` writes one key into the file overlay — and nothing else, so the
    /// defaults are never materialised into the file.
    #[test]
    fn set_writes_one_key_into_the_overlay() {
        let edited = run(&["set", "autoservices.interval", "5m"], HARNESS_SETTINGS);
        assert_eq!(edited.code, 0);
        assert_eq!(edited.output, format!("{}\n", edited.file_path()));
        let document = written(&edited);
        let autoservices = document.get("autoservices").and_then(Json::as_object);
        assert_eq!(
            autoservices.and_then(|entries| get_key(entries, "interval")),
            Some(&Json::String("5m".to_string())),
            "the edited key must carry the coerced value"
        );
        // The rest of the file is untouched: `set` is not `init`.
        assert_eq!(
            document
                .get("bridge")
                .and_then(|bridge| bridge.get("auth_token")),
            Some(&Json::String("tok".to_string()))
        );
    }

    /// Go's `coerceValue` typing: a bare number is a JSON number, `true`/`false`
    /// (any case, any surrounding space) are booleans, and everything else is a
    /// string. The number case is what keeps a duration from being read as the
    /// number 5.
    #[test]
    fn set_coerces_the_value_to_the_json_type() {
        let number = run(&["set", "autoservices.concurrency", "9"], HARNESS_SETTINGS);
        assert_eq!(number.code, 0);
        assert_eq!(
            written(&number)
                .get("autoservices")
                .and_then(|section| section.get("concurrency")),
            Some(&Json::Number("9".to_string()))
        );

        let flag = run(
            &["set", "autoservices.probing_enabled", "FALSE"],
            HARNESS_SETTINGS,
        );
        assert_eq!(flag.code, 0);
        assert_eq!(
            written(&flag)
                .get("autoservices")
                .and_then(|a| a.get("probing_enabled")),
            Some(&Json::Bool(false))
        );

        // A duration stays a string, exactly as Go's comment on `coerceValue`
        // explains: `json.Unmarshal` rejects trailing data.
        let duration = run(&["set", "autoservices.interval", "5m"], HARNESS_SETTINGS);
        assert_eq!(duration.code, 0);
        assert_eq!(
            written(&duration)
                .get("autoservices")
                .and_then(|section| section.get("interval")),
            Some(&Json::String("5m".to_string()))
        );
    }

    /// An intermediate section is created on demand, and a list index is
    /// addressable, so one family's field can be edited in place.
    #[test]
    fn set_creates_the_path_and_addresses_a_list_index() {
        let nested = run(
            &["set", "autoservices.goose.provider_name", "other"],
            HARNESS_SETTINGS,
        );
        assert_eq!(nested.code, 0);
        let document = written(&nested);
        assert_eq!(
            document
                .get("autoservices")
                .and_then(|section| section.get("goose"))
                .and_then(|goose| goose.get("provider_name")),
            Some(&Json::String("other".to_string()))
        );
        // The sibling key was not materialised.
        assert_eq!(
            document
                .get("autoservices")
                .and_then(|section| section.get("goose"))
                .and_then(|goose| goose.get("config_dir")),
            None
        );

        let family = run(
            &["set", "providers.families.0.enabled", "false"],
            HARNESS_SETTINGS,
        );
        assert_eq!(family.code, 0);
        let document = written(&family);
        let families = document
            .get("providers")
            .and_then(|providers| providers.get("families"));
        let first = items(families.expect("the families list")).first();
        assert_eq!(
            first.and_then(|family| family.get("enabled")),
            Some(&Json::Bool(false))
        );
    }

    /// The providers account map is the one free-form section: its keys are
    /// credential variable names, so `set` accepts a name the schema has never
    /// heard of.
    #[test]
    fn set_accepts_a_freeform_account_key() {
        let freeform = run(
            &["set", "providers.accounts.NVIDIA_AGENT_1", "nvapi-x"],
            HARNESS_SETTINGS,
        );
        assert_eq!(freeform.code, 0);
        assert_eq!(
            written(&freeform)
                .get("providers")
                .and_then(|providers| providers.get("accounts"))
                .and_then(|accounts| accounts.get("NVIDIA_AGENT_1")),
            Some(&Json::String("nvapi-x".to_string()))
        );
    }

    /// An invalid value is rejected before the file is touched: the exact Go
    /// failure text, exit 1, and the original bytes still on disk.
    #[test]
    fn a_rejected_change_never_reaches_the_file() {
        let rejected = run(
            &["set", "autoservices.interval", "not-a-duration"],
            HARNESS_SETTINGS,
        );
        assert_eq!(rejected.code, 1);
        assert!(rejected.output.is_empty(), "the refusal belongs on stderr");
        let written = std::fs::read_to_string(rejected.file_path()).expect("the settings file");
        assert_eq!(
            written, HARNESS_SETTINGS,
            "an invalid edit rewrote the file"
        );
    }

    /// A key the schema does not know is a typo, and Go says so with the dotted
    /// path. `set` reports it through the bare-error branch (exit 1).
    #[test]
    fn set_refuses_an_unknown_key() {
        let unknown = run(&["set", "autoservices.nope", "1"], HARNESS_SETTINGS);
        assert_eq!(unknown.code, 1);
        assert_eq!(
            std::fs::read_to_string(unknown.file_path()).expect("the settings file"),
            HARNESS_SETTINGS
        );
    }

    /// `unset` removes the key from the file, so the default applies again, and
    /// leaves every unrelated key alone.
    #[test]
    fn unset_removes_the_key_from_the_overlay() {
        let removed = run(&["unset", "autoservices.interval"], HARNESS_SETTINGS);
        assert_eq!(removed.code, 0);
        let document = written(&removed);
        let autoservices = document
            .get("autoservices")
            .and_then(Json::as_object)
            .expect("the autoservices section");
        assert!(
            !autoservices.iter().any(|(key, _)| key == "interval"),
            "the key must be gone: {autoservices:?}"
        );
        assert_eq!(
            document
                .get("bridge")
                .and_then(|bridge| bridge.get("auth_token")),
            Some(&Json::String("tok".to_string())),
            "an unrelated key was lost"
        );
    }

    /// A key the schema allows but the file never set is an error, in Go's
    /// wording, and the file is left alone.
    #[test]
    fn unset_refuses_a_key_that_is_absent() {
        let absent = run(&["unset", "autoservices.concurrency"], HARNESS_SETTINGS);
        assert_eq!(absent.code, 1);
        assert_eq!(
            std::fs::read_to_string(absent.file_path()).expect("the settings file"),
            HARNESS_SETTINGS
        );
    }

    /// A list element can be removed, and the removal shifts the following
    /// indexes — the validation after the edit rejects an inconsistent list,
    /// which is why the settings must still be a complete family.
    #[test]
    fn unset_removes_a_list_index() {
        let body = r#"{"providers":{"families":[{"prefix":"NVIDIA","enabled":true},{"prefix":"TOKENHARBOR","enabled":true}]}}"#;
        let removed = run(&["unset", "providers.families.0.enabled"], body);
        assert_eq!(removed.code, 0);
        let document = written(&removed);
        let families = document
            .get("providers")
            .and_then(|providers| providers.get("families"))
            .expect("the families list");
        let families = items(families);
        assert_eq!(families.len(), 2, "the element is removed, not nulled");
        assert_eq!(
            families[0].get("enabled"),
            None,
            "the removed element's key must be gone"
        );
        assert_eq!(families[1].get("enabled"), Some(&Json::Bool(true)));
    }

    /// The free-form account map is walked by `unset` too, so a stored
    /// credential can be removed again.
    #[test]
    fn unset_removes_a_freeform_account_key() {
        let body = r#"{"providers":{"accounts":{"NVIDIA_AGENT_1":"k"}}}"#;
        let removed = run(&["unset", "providers.accounts.NVIDIA_AGENT_1"], body);
        assert_eq!(removed.code, 0);
        assert_eq!(
            written(&removed)
                .get("providers")
                .and_then(|providers| providers.get("accounts"))
                .and_then(|accounts| accounts.get("NVIDIA_AGENT_1")),
            None
        );
    }

    /// Go: `if len(args) < 2 || (args[0] == "set" && len(args) < 3)` — a
    /// missing value or key is a usage error on stderr and exit 2.
    #[test]
    fn set_and_unset_require_their_arguments() {
        for args in [
            vec!["set"],
            vec!["set", "autoservices.interval"],
            vec!["unset"],
        ] {
            let missing = run(&args, HARNESS_SETTINGS);
            assert_eq!(
                missing.code,
                2,
                "config {} must print the usage",
                args.join(" ")
            );
            assert!(missing.output.is_empty(), "the usage belongs on stderr");
            assert_eq!(
                std::fs::read_to_string(missing.file_path()).expect("the settings file"),
                HARNESS_SETTINGS,
                "a usage error must not touch the file"
            );
        }
    }

    /// The overlay round-trips: after `set` and `unset`, `show` prints the
    /// effective settings the merged file produces.
    #[test]
    fn the_edited_file_still_loads() {
        let set = run(&["set", "autoservices.concurrency", "9"], HARNESS_SETTINGS);
        assert_eq!(set.code, 0);
        // The edit lands in the file, so the next command runs over it.
        let after_set = std::fs::read_to_string(set.file_path()).expect("the settings file");
        let unset = run(&["unset", "autoservices.interval"], &after_set);
        assert_eq!(unset.code, 0);
        let after_unset = std::fs::read_to_string(unset.file_path()).expect("the settings file");
        let validate = run(&["validate"], &after_unset);
        assert_eq!(validate.code, 0, "the edited file must still be loadable");
        let shown = run(&["get", "autoservices.concurrency"], &after_unset);
        assert_eq!(shown.code, 0);
        assert_eq!(shown.output, "9\n");
    }

    /// A settings file that carries the shipped families, which is what
    /// `config init` writes and where an operator starts. It is built from the
    /// same defaults the command writes, so no provider's values are spelled
    /// out here (rule 39: providers are data, never literals in code).
    fn initialised() -> String {
        let settings = defaults_for("/home/hermetic", &|_: &str| String::new());
        format!("{}\n", json::marshal_indent(&settings.to_json()))
    }

    /// One field of a family as text, so the assertions read as the settings do.
    fn field(family: &Json, key: &str) -> String {
        match family.get(key) {
            Some(Json::String(value)) => value.clone(),
            Some(Json::Bool(value)) => value.to_string(),
            Some(Json::Number(value)) => value.clone(),
            _ => String::new(),
        }
    }

    /// One boolean field of a family, read the way the loader reads it: an
    /// absent key is false.
    fn flag(family: &Json, key: &str) -> bool {
        matches!(family.get(key), Some(Json::Bool(true)))
    }

    /// The families of one loaded document, with the prefix of each one, for
    /// readable assertions about which family an index is.
    fn families(document: &str) -> Vec<Json> {
        let document = json::parse(document.as_bytes()).expect("the settings document");
        match document
            .get("providers")
            .and_then(|providers| providers.get("families"))
        {
            Some(Json::Array(families)) => families.clone(),
            other => panic!("no families list: {other:?}"),
        }
    }

    /// The shape of one family is a schema: it names every key a family may
    /// carry, and it carries no value an operator could mistake for a default.
    /// That separation is what keeps a new entry from inheriting NVIDIA's
    /// `primary` or Token Harbor's `tier_url`.
    #[test]
    fn the_family_shape_names_every_key_and_carries_no_values() {
        let shape = family_shape();
        let entries = shape.as_object().expect("an object");
        for key in [
            "prefix",
            "display_name",
            "key_prefix",
            "base_url",
            "client_base_url",
            "primary",
            "small",
            "legacy_glob",
            "wire_api",
            "models",
            "tier_url",
            "reasoning_effort",
            "bare_first_id",
            "use_global_base_url",
            "free_suffix",
            "has_pricing",
            "free_models_field",
        ] {
            assert!(
                entries.iter().any(|(name, _)| name == key),
                "the shape must name {key}: {shape:?}"
            );
        }
        for (key, value) in entries {
            match value {
                Json::String(text) => assert_eq!(
                    text, FAMILY_SHAPE_MARK,
                    "{key} must carry the shape mark, never a family's value"
                ),
                Json::Bool(flag) => assert!(*flag, "{key} must be present, not omitted"),
                Json::Number(number) => assert_ne!(number, "0", "{key} must be present"),
                // A map is how a key whose value is itself a map is named:
                // an empty map is dropped by omitempty, so the shape carries
                // one entry, and that entry is the mark at both ends so no
                // family's value leaks into a schema.
                Json::Object(mapped) => {
                    assert!(!mapped.is_empty(), "{key} must be present in the shape");
                    for (inner_key, inner) in mapped {
                        let Json::String(text) = inner else {
                            panic!("{key}.{inner_key} must carry the shape mark");
                        };
                        assert_eq!(
                            text, FAMILY_SHAPE_MARK,
                            "{key}.{inner_key} must carry the shape mark"
                        );
                    }
                }
                other => panic!("{key} carries {other:?}"),
            }
        }
    }

    /// `providers add` is the command-driven way to add a provider family: the
    /// entry is appended and it carries only the fields the operator supplied,
    /// so it never inherits another family's `primary`, `small`, `legacy_glob`,
    /// `client_base_url` or `use_global_base_url`.
    #[test]
    fn providers_add_writes_only_the_supplied_fields() {
        let added = run_providers(
            &[
                "add",
                "--prefix",
                "TESTFAM",
                "--base-url",
                "https://example.invalid/v1",
                "--wire-api",
                "chat",
                "--key-prefix",
                "test-",
                "--display-name",
                "Test Family",
                "--enabled",
            ],
            Some(&initialised()),
        );
        assert_eq!(added.code, 0);
        assert_eq!(added.output, format!("{}\n", added.file_path()));
        let document = std::fs::read_to_string(added.file_path()).expect("the settings file");
        let families = families(&document);
        let shipped = defaults_for("/home/hermetic", &|_: &str| String::new());
        assert_eq!(
            families.len(),
            shipped.providers.families.len() + 1,
            "the family is appended, not replaced"
        );
        let entry = families.last().expect("the appended family");
        let mut keys: Vec<&str> = entry
            .as_object()
            .expect("an object entry")
            .iter()
            .map(|(key, _)| key.as_str())
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "base_url",
                "display_name",
                "enabled",
                "key_prefix",
                "prefix",
                "wire_api"
            ],
            "only the supplied fields may be written"
        );
        for key in [
            "primary",
            "small",
            "legacy_glob",
            "client_base_url",
            "use_global_base_url",
            "tier_url",
            "models",
        ] {
            assert!(
                entry.get(key).is_none(),
                "the new family must not carry {key}: {entry:?}"
            );
        }
        assert_eq!(field(entry, "prefix"), "TESTFAM");
        assert_eq!(field(entry, "base_url"), "https://example.invalid/v1");
        assert_eq!(field(entry, "wire_api"), "chat");
        assert_eq!(field(entry, "display_name"), "Test Family");
        assert_eq!(field(entry, "enabled"), "true");
    }

    /// Without `--enabled` the entry carries no `enabled` key at all, which the
    /// load reads as "off" — an operator who wants the family probed says so.
    #[test]
    fn providers_add_writes_a_disabled_family_when_not_asked_to_enable_it() {
        let added = run_providers(
            &[
                "add",
                "--prefix",
                "TESTFAM",
                "--base-url",
                "https://example.invalid/v1",
                "--wire-api",
                "chat",
            ],
            Some(&initialised()),
        );
        assert_eq!(added.code, 0);
        let document = std::fs::read_to_string(added.file_path()).expect("the settings file");
        let entry = families(&document)
            .last()
            .expect("the appended family")
            .clone();
        assert!(
            entry.get("enabled").is_none(),
            "an absent flag must not write the key: {entry:?}"
        );
        assert!(entry.get("display_name").is_none());
        assert!(entry.get("key_prefix").is_none());
    }

    /// A prefix that already names a family is refused, naming the family, and
    /// the existing row is left byte for byte as it was — the failure that made
    /// adding a provider destructive.
    #[test]
    fn providers_add_refuses_a_prefix_that_already_exists() {
        let body = initialised();
        let first = run_providers(
            &[
                "add",
                "--prefix",
                "TESTFAM",
                "--base-url",
                "https://example.invalid/v1",
                "--wire-api",
                "chat",
            ],
            Some(&body),
        );
        assert_eq!(first.code, 0);
        let after = std::fs::read_to_string(first.file_path()).expect("the settings file");

        // A different spelling of the same prefix is the same family: the load
        // resolves families by prefix, case-insensitively.
        for prefix in ["TESTFAM", "testfam", "TestFam"] {
            let duplicate = run_providers(
                &[
                    "add",
                    "--prefix",
                    prefix,
                    "--base-url",
                    "https://other.invalid/v1",
                    "--wire-api",
                    "chat",
                ],
                Some(&after),
            );
            assert_eq!(duplicate.code, 1, "{prefix} must be refused");
            assert!(duplicate.output.is_empty(), "a refusal belongs on stderr");
            assert_eq!(
                std::fs::read_to_string(duplicate.file_path()).expect("the settings file"),
                after,
                "the existing family must be left untouched"
            );
        }

        // And one of the shipped families is refused by its own name.
        let shipped = run_providers(
            &[
                "add",
                "--prefix",
                "nvidia",
                "--base-url",
                "https://other.invalid/v1",
                "--wire-api",
                "chat",
            ],
            Some(&after),
        );
        assert_eq!(shipped.code, 1);
        assert_eq!(
            std::fs::read_to_string(shipped.file_path()).expect("the settings file"),
            after,
            "the shipped family must be left untouched"
        );
    }

    /// The refusal a duplicate prefix answers names the family that already
    /// holds the prefix and how to edit it instead. Pure, so the wording is a
    /// test rather than a log line nobody reads.
    #[test]
    fn a_duplicate_prefix_names_the_existing_family() {
        let shipped = defaults_for("/home/hermetic", &|_: &str| String::new());
        let entry = effective_families(&shipped)
            .first()
            .expect("a shipped family")
            .clone();
        let error = duplicate_prefix_error(
            "TESTFAM",
            0,
            entry_field(&entry, "prefix"),
            entry_field(&entry, "display_name"),
        );
        assert!(error.contains("TESTFAM"), "{error}");
        assert!(error.contains("providers.families[0]"), "{error}");
        assert!(
            error.contains(entry_field(&entry, "display_name")),
            "{error}"
        );
        assert!(
            error.contains("config set providers.families[0]"),
            "{error}"
        );
    }

    /// A required identity field that is missing is refused before anything is
    /// built, so a half-formed entry is never written.
    #[test]
    fn providers_add_refuses_a_missing_required_field() {
        let body = initialised();
        let cases: [&[&str]; 3] = [
            &[
                "add",
                "--base-url",
                "https://example.invalid/v1",
                "--wire-api",
                "chat",
            ],
            &["add", "--prefix", "TESTFAM", "--wire-api", "chat"],
            &[
                "add",
                "--prefix",
                "TESTFAM",
                "--base-url",
                "https://example.invalid/v1",
            ],
        ];
        for args in cases {
            let refused = run_providers(args, Some(&body));
            assert_eq!(
                refused.code,
                2,
                "providers {} must be refused",
                args.join(" ")
            );
            assert!(refused.output.is_empty(), "the usage belongs on stderr");
            assert_eq!(
                std::fs::read_to_string(refused.file_path()).expect("the settings file"),
                body,
                "nothing may be written"
            );
        }
    }

    /// A prefix that cannot name a credential variable is refused with the
    /// reason: the keys live in the shell environment as `<PREFIX>_AGENT_<n>`
    /// and the stem is the prefix uppercased (AGENTS.md rule 45).
    #[test]
    fn providers_add_refuses_a_prefix_that_cannot_name_a_credential_variable() {
        for prefix in ["MY-FAM", "9FAM", "my.family", "two words", "släsh"] {
            let error = canonical_prefix(prefix).expect_err(&format!("{prefix} must be refused"));
            assert!(error.contains(prefix), "{error}");
            assert!(
                error.contains("<PREFIX>_AGENT_<n>"),
                "the reason must name the convention: {error}"
            );
        }
        // The canonical spelling is the stem itself.
        assert_eq!(
            canonical_prefix(" testfam ").expect("a usable prefix"),
            "TESTFAM"
        );
        assert_eq!(canonical_prefix("FAM_2").expect("a usable prefix"), "FAM_2");

        let body = initialised();
        let refused = run_providers(
            &[
                "add",
                "--prefix",
                "MY-FAM",
                "--base-url",
                "https://example.invalid/v1",
                "--wire-api",
                "chat",
            ],
            Some(&body),
        );
        assert_eq!(refused.code, 1);
        assert!(refused.output.is_empty());
        assert_eq!(
            std::fs::read_to_string(refused.file_path()).expect("the settings file"),
            body,
            "nothing may be written"
        );
    }

    /// An entry that does not load is refused before the file is touched: the
    /// same validation `config set` runs.
    #[test]
    fn providers_add_refuses_an_entry_that_does_not_load() {
        let body = initialised();
        for (flag, value) in [
            ("--wire-api", "bogus"),
            ("--base-url", "http://example.invalid/v1"),
            ("--base-url", "not a url"),
        ] {
            let refused = run_providers(
                &[
                    "add",
                    "--prefix",
                    "TESTFAM",
                    "--base-url",
                    "https://example.invalid/v1",
                    "--wire-api",
                    "chat",
                    flag,
                    value,
                ],
                Some(&body),
            );
            assert_eq!(refused.code, 1, "{flag} {value} must be refused");
            assert!(refused.output.is_empty());
            assert_eq!(
                std::fs::read_to_string(refused.file_path()).expect("the settings file"),
                body,
                "nothing may be written"
            );
        }
    }

    /// The `providers` group's own usage surface: no subcommand, an unknown one
    /// and an unknown flag are all usage errors, and the file is untouched.
    #[test]
    fn the_providers_group_usage_errors() {
        let body = initialised();
        let cases: [&[&str]; 4] = [
            &[],
            &["nope"],
            &["add", "--prefix", "TESTFAM", "--wat"],
            &["add"],
        ];
        for args in cases {
            let refused = run_providers(args, Some(&body));
            assert_eq!(
                refused.code,
                2,
                "providers {} must print the usage",
                args.join(" ")
            );
            assert!(refused.output.is_empty(), "the usage belongs on stderr");
            assert_eq!(
                std::fs::read_to_string(refused.file_path()).expect("the settings file"),
                body,
                "a usage error must not touch the file"
            );
        }
        // `help` is not an error and needs no settings file.
        let help = run_providers(&["help"], None);
        assert_eq!(help.code, 0);
        // A value-taking flag with no value is a usage error, not a panic.
        let dangling = run_providers(&["add", "--prefix", "TESTFAM", "--base-url"], Some(&body));
        assert_eq!(dangling.code, 2);
    }

    /// After the add, `config get` and the effective settings see the new family
    /// with its own prefix and base URL, and no residue of any other family:
    /// the shipped rows keep their own values.
    #[test]
    fn the_added_family_is_visible_to_config_get_and_the_effective_settings() {
        let added = run_providers(
            &[
                "add",
                "--prefix",
                "TESTFAM",
                "--base-url",
                "https://example.invalid/v1",
                "--wire-api",
                "chat",
                "--display-name",
                "Test Family",
                "--enabled",
            ],
            Some(&initialised()),
        );
        assert_eq!(added.code, 0);
        let body = std::fs::read_to_string(added.file_path()).expect("the settings file");
        let index = families(&body).len() - 1;

        // `config get` reaches the new family's own fields by index.
        let base_url = run(
            &["get", &format!("providers.families.{index}.base_url")],
            &body,
        );
        assert_eq!(base_url.code, 0);
        assert_eq!(base_url.output, "\"https://example.invalid/v1\"\n");
        let prefix = run(
            &["get", &format!("providers.families.{index}.prefix")],
            &body,
        );
        assert_eq!(prefix.code, 0);
        assert_eq!(prefix.output, "\"TESTFAM\"\n");

        // The effective settings carry it, with no other family's values.
        let shown = run(&["show", "--raw"], &body);
        assert_eq!(shown.code, 0, "the written file must still load");
        let loaded = families(&shown.output);
        let added_family = loaded
            .iter()
            .find(|family| field(family, "prefix") == "TESTFAM")
            .expect("the new family in the effective settings")
            .clone();
        assert_eq!(
            field(&added_family, "base_url"),
            "https://example.invalid/v1"
        );
        assert_eq!(field(&added_family, "display_name"), "Test Family");
        assert_eq!(field(&added_family, "wire_api"), "chat");
        for key in [
            "primary",
            "small",
            "legacy_glob",
            "client_base_url",
            "tier_url",
            "use_global_base_url",
        ] {
            assert!(
                field(&added_family, key).is_empty(),
                "no residue of another family in {key}: {added_family:?}"
            );
        }

        // Every shipped family keeps its own values, the defaults are the truth.
        let shipped = defaults_for("/home/hermetic", &|_: &str| String::new());
        for family in shipped.providers.families {
            let after = loaded
                .iter()
                .find(|loaded| field(loaded, "prefix") == family.prefix)
                .expect("a shipped family in the effective settings")
                .clone();
            assert_eq!(
                field(&after, "display_name"),
                family.display_name,
                "{}",
                family.prefix
            );
            assert_eq!(
                field(&after, "primary"),
                family.primary,
                "{}",
                family.prefix
            );
            assert_eq!(
                field(&after, "base_url"),
                family.base_url,
                "{}",
                family.prefix
            );
            assert_eq!(
                field(&after, "legacy_glob"),
                family.legacy_glob,
                "{}",
                family.prefix
            );
            assert_eq!(
                flag(&after, "use_global_base_url"),
                family.use_global_base_url,
                "{}",
                family.prefix
            );
        }
    }

    /// The family the command created is editable and unsettable by index, like
    /// any other: the shape is a schema, so an index beyond the shipped four is
    /// as addressable as one of them.
    #[test]
    fn the_added_family_is_editable_and_unsettable() {
        let added = run_providers(
            &[
                "add",
                "--prefix",
                "TESTFAM",
                "--base-url",
                "https://example.invalid/v1",
                "--wire-api",
                "chat",
            ],
            Some(&initialised()),
        );
        assert_eq!(added.code, 0);
        let mut body = std::fs::read_to_string(added.file_path()).expect("the settings file");
        let index = families(&body).len() - 1;

        let edited = run(
            &[
                "set",
                &format!("providers.families.{index}.legacy_glob"),
                "test*.env",
            ],
            &body,
        );
        assert_eq!(edited.code, 0, "the new family must be editable");
        let read = run(
            &["get", &format!("providers.families.{index}.legacy_glob")],
            &std::fs::read_to_string(edited.file_path()).expect("the settings file"),
        );
        assert_eq!(read.code, 0);
        assert_eq!(read.output, "\"test*.env\"\n");
        body = std::fs::read_to_string(edited.file_path()).expect("the settings file");

        let removed = run(&["unset", &format!("providers.families.{index}")], &body);
        assert_eq!(removed.code, 0, "the whole family must be unsettable");
        let document = std::fs::read_to_string(removed.file_path()).expect("the settings file");
        assert_eq!(families(&document).len(), index, "the family must be gone");
    }

    /// A file that does not load yet is not a dead end: the command reads the
    /// families the file itself lists, adds the family, and refuses the write only
    /// if the result does not load. `config set` has the same property, which is
    /// what lets a command repair a settings file by hand-free edit.
    #[test]
    fn providers_add_repairs_a_file_that_does_not_load_yet() {
        // An empty families list is a file the loader refuses
        // (`at least one family is required`) and the command must be able to fix.
        let added = run_providers(
            &[
                "add",
                "--prefix",
                "TESTFAM",
                "--base-url",
                "https://example.invalid/v1",
                "--wire-api",
                "chat",
                "--enabled",
            ],
            Some(r#"{"providers":{"families":[]}}"#),
        );
        assert_eq!(added.code, 0, "an empty list must be repairable");
        let document = std::fs::read_to_string(added.file_path()).expect("the settings file");
        assert!(families(&document).len() > 1, "{document}");
        let validate = run(&["validate"], &document);
        assert_eq!(validate.code, 0, "the file must load now");

        // A file that is broken somewhere else is still refused, with the cause, and
        // nothing is written.
        let broken = r#"{"logging":{"level":"loud"}}"#;
        let refused = run_providers(
            &[
                "add",
                "--prefix",
                "TESTFAM",
                "--base-url",
                "https://example.invalid/v1",
                "--wire-api",
                "chat",
            ],
            Some(broken),
        );
        assert_eq!(refused.code, 1);
        assert!(refused.output.is_empty());
        assert_eq!(
            std::fs::read_to_string(refused.file_path()).expect("the settings file"),
            broken,
            "an unwritable result must leave the file alone"
        );
    }

    /// A file with no families list means "the shipped defaults", and at load
    /// time the file's list replaces the defaults, so adding a family to such a
    /// file materialises the families the daemon already knows instead of
    /// dropping them. The empty list is the same state.
    #[test]
    fn providers_add_keeps_the_families_a_family_less_file_inherits() {
        let shipped = defaults_for("/home/hermetic", &|_: &str| String::new());
        let wanted = shipped.providers.families.len() + 1;
        for body in [
            r#"{"autoservices":{"interval":"5m"}}"#,
            r#"{"providers":{"families":[]}}"#,
        ] {
            let added = run_providers(
                &[
                    "add",
                    "--prefix",
                    "TESTFAM",
                    "--base-url",
                    "https://example.invalid/v1",
                    "--wire-api",
                    "chat",
                    "--enabled",
                ],
                Some(body),
            );
            assert_eq!(added.code, 0, "{body}");
            let document = std::fs::read_to_string(added.file_path()).expect("the settings file");
            let loaded = families(&document);
            assert_eq!(
                loaded.len(),
                wanted,
                "the defaults must survive the add: {loaded:?}"
            );
            assert!(
                loaded
                    .iter()
                    .any(|family| field(family, "prefix") == "TESTFAM"),
                "{loaded:?}"
            );
            let shown = run(&["validate"], &document);
            assert_eq!(shown.code, 0, "the file must load");
        }
    }

    /// An index the file does not have is refused, and the answer names the
    /// indexes that exist and the command that adds one — instead of Go's
    /// "no such setting", which sent the operator to a family they had not
    /// asked for (or away entirely).
    #[test]
    fn config_set_refuses_an_index_the_file_does_not_have() {
        let body = initialised();
        let shipped = defaults_for("/home/hermetic", &|_: &str| String::new());
        let count = shipped.providers.families.len();
        for index in [count, count + 5, 1024] {
            let refused = run(
                &[
                    "set",
                    &format!("providers.families.{index}.prefix"),
                    "TESTFAM",
                ],
                &body,
            );
            assert_eq!(refused.code, 1, "index {index} must be refused");
            assert!(refused.output.is_empty(), "the refusal belongs on stderr");
            assert_eq!(
                std::fs::read_to_string(refused.file_path()).expect("the settings file"),
                body,
                "the file must be untouched"
            );
        }
        // A file with no families list at all says so.
        let empty = run(
            &["set", "providers.families.0.prefix", "TESTFAM"],
            r#"{"autoservices":{"interval":"5m"}}"#,
        );
        assert_eq!(empty.code, 1);
    }

    /// The wording of that refusal: the existing indexes, then the command.
    #[test]
    fn an_out_of_range_family_index_names_the_command_that_adds_one() {
        let error = no_such_list_element(FAMILIES_PATH, "4", 4);
        assert!(error.contains("no such family"), "{error}");
        assert!(error.contains("providers.families.4"), "{error}");
        assert!(error.contains("indexes 0 to 3"), "{error}");
        assert!(error.contains("providers add"), "{error}");
        assert!(error.contains("--prefix"), "{error}");

        let empty = no_such_list_element(FAMILIES_PATH, "0", 0);
        assert!(empty.contains("no entries in this list"), "{empty}");

        // Any other list keeps the plain answer: the add command is for
        // families, and saying otherwise would be a lie.
        let other = no_such_list_element("clients.codex.chatgpt_accounts", "2", 1);
        assert!(
            other.starts_with("no such setting: clients.codex.chatgpt_accounts.2"),
            "{other}"
        );
        assert!(!other.contains("providers add"), "{other}");
    }

    /// Setting one field of an existing family is unchanged: it edits the row
    /// the operator named and leaves every other key in it alone.
    #[test]
    fn config_set_still_edits_an_existing_family() {
        let body = initialised();
        let edited = run(
            &["set", "providers.families.0.display_name", "Renamed"],
            &body,
        );
        assert_eq!(edited.code, 0);
        let document = std::fs::read_to_string(edited.file_path()).expect("the settings file");
        let families = families(&document);
        assert_eq!(field(&families[0], "display_name"), "Renamed");
        let shipped = defaults_for("/home/hermetic", &|_: &str| String::new());
        let first = shipped
            .providers
            .families
            .first()
            .expect("a shipped family");
        assert_eq!(
            field(&families[0], "base_url"),
            first.base_url,
            "the untouched keys must keep their values"
        );
        assert_eq!(field(&families[0], "primary"), first.primary);
        assert_eq!(families.len(), shipped.providers.families.len());
    }
}
