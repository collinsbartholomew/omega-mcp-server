//! adapters.rs — the per-client declarative records.
//!
//! An adapter is data, not code (AGENTS.md rule 8/39: a client's config path is
//! resolved per platform, never hardcoded in a branch). It answers four
//! questions and no more: *where* the artifact lives, *what shape* it is, *whose
//! backups* exist, and *how loudly to shout*.
//!
//! The shape decides the verb's ceiling. A `json` artifact can be parsed,
//! validated and round-tripped. A `keychain-entry` or `secret-store` artifact
//! can only be checked for presence and reported. An `ide-property` can only be
//! reported, because writing it means guessing the host's serialisation. A
//! `gui-held` artifact can only be reported with the exact dialog to open.
//!
//! Contract: `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md` §2.

use crate::recovery::registry::FailureClass;

// One module per client, so fifteen agents writing adapters in parallel never
// touch the same file. A module that is declared but whose file is absent is a
// compile error, so each declaration lands together with its file.
pub mod aider;
pub mod amp;
pub mod avantenvim;
pub mod chatgpt_desktop;
pub mod codecompanionnvim;
pub mod codeium;
pub mod copilot_chat;
pub mod jetbrains_ai;
pub mod junie;
pub mod kiro;
pub mod librechat;
pub mod llm_vscode;
pub mod msty;
pub mod roo_code;
pub mod sourcegraph_cody;
pub mod trae;
pub mod void;
pub mod warp;
pub mod wave;
pub mod windsurf;

/// The infix every Chatbox backup name carries: `config-backup-<ISO>.json`.
///
/// It is the one name the client's own rotation rule and the tool's read-side
/// pattern check share, so a file that matches nothing is never a restore
/// source.
pub const BACKUP_PATTERN: &str = "config-backup-";

/// How a shrink of a parsed artifact decides whether it is whole, and what the
/// tool may do to it.
///
/// The shape decides the verb's ceiling (design §2). A `Json`/`Jsonc`/`Toml`/
/// `ShellRc` artifact can be parsed, validated and round-tripped. A `Sqlite`
/// artifact can be content-repaired row by row and never rebuilt. A `SecretStore`
/// or `KeychainEntry` artifact can only be checked for presence and reported. An
/// `IdeProperty` can only be reported, because writing it means guessing the
/// host's serialisation. A `GuiHeld` artifact can only be reported with the exact
/// dialog to open. An `Env` artifact is a variable and its effective value, so
/// there is no file to repair at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A JSON object. The tool parses it and checks the top level is an object,
    /// which is the semantic check Chatbox's own `checkConfigValid` lacks.
    Json,
    /// JSON with comments and trailing commas, which several clients accept.
    Jsonc,
    /// TOML, which codex, goose and copilot-cli's registrations use.
    Toml,
    /// A YAML document. Several clients configure in YAML — `continue_` writes
    /// `.continue/config.yaml` and `aider` reads its `.conf.yml` — and the shape
    /// has to say so, because YAML is not JSON: JSON is valid YAML and the
    /// reverse is not, so a detector reading one as the other either fails on a
    /// valid file or accepts bytes it cannot round-trip.
    ///
    /// This variant existed only as an absence. An adapter reached for
    /// `Shape::Yaml`, found no such variant, and would not compile; the client
    /// already in the registry that writes YAML declared it `Shape::Json`
    /// instead, which is what kept the gap invisible. Declaring a YAML file as
    /// JSON is not a harmless abbreviation — it asserts the tool can parse the
    /// bytes, and for most YAML it cannot.
    ///
    /// **Do not add a parse of this shape without reading the caveat below.**
    /// `serde_yaml` 0.9 is a dependency of this crate and parses YAML **1.2**,
    /// but aider accepts `~/.aider.conf.yml` on PyYAML, which is YAML **1.1**.
    /// A detector arm of a single `serde_yaml::from_str` cannot be the gate for
    /// a 1.1 client: read below what that arm does and does not accept, because
    /// the difference decides whether a YAML arm invents a client's tolerance.
    /// Any YAML arm has to be per documented path, and the `yes:`-key case is
    /// schema drift rather than corruption, because that is what the client's
    /// own behaviour says it is.
    ///
    /// A per-path arm is gated on [`Artifact::yaml_1_2`], which is the adapter's
    /// own record that the client reads YAML **1.2** — verified from the client's
    /// parser, not assumed from the file extension. `continue_` sets it: Continue
    /// parses `config.yaml` with the `yaml` npm package (`core/util/paths.ts:5`,
    /// `packages/config-yaml/src/load/unroll.ts:34`) at a default options set,
    /// which is YAML 1.2. `goose` does not, and neither do the other YAML
    /// clients today, so those artifacts stay declared-but-unparsed.
    ///
    /// What the 1.2 grammar actually rejects, read off serde_yaml 0.9's own
    /// resolver (`src/de.rs:925-975`, `src/de.rs:1120-1145`): a *tagged* scalar
    /// whose value does not match the tag, and nothing else. Every 1.1-only form
    /// — the boolean-ish `yes` / `no` / `on` / `off`, 1.1 sexagesimal `190:20:30`,
    /// PyYAML's `1_000`, `0o7` and `.5` — resolves to a **string** under 1.2,
    /// identically in serde_yaml and in eemeli's `yaml`, so a 1.2 reader accepts
    /// the file a 1.1 client runs. The hazard for a 1.1 client is therefore not a
    /// false corruption report: it is that the reader silently *reinterprets* a
    /// `yes:` key as the string `"yes"` where the client means `true`. That is
    /// schema drift, and drift is a finding to name, not bytes to rewrite.
    ///
    /// [`Artifact::yaml_1_2`] off means `is_whole` in `runner.rs` answers `true`
    /// for the shape, meaning "nothing to repair by parsing", which is the honest
    /// answer for a shape this registry cannot read.
    Yaml,
    /// A shell rc or an `.env` file of assignments.
    ShellRc,
    /// A SQLite session store: header, integrity and row content.
    Sqlite,
    /// An IDE property the host owns (codeium's `codeium.language_configuration`).
    IdeProperty,
    /// A secret store the tool may only check for presence.
    SecretStore,
    /// A keychain entry, presence-checked and never written.
    KeychainEntry,
    /// A GUI-held or encrypted artifact, reported with the exact dialog.
    GuiHeld,
    /// A variable and its effective value: no file to repair exists.
    Env,
}

/// Whether an adapter's shape is one the tool may parse and round-trip.
///
/// A repair never writes an artifact it has not first proven it can parse, so a
/// shape that is not text-shaped has no restore verb at all.
pub fn shape_is_parseable(shape: Shape) -> bool {
    matches!(
        shape,
        Shape::Json | Shape::Jsonc | Shape::Toml | Shape::Yaml | Shape::ShellRc
    )
}

/// Whether the bytes parse and their top level is the mapping a YAML config
/// needs.
///
/// The same semantic check [`crate::recovery::json_is_whole`] makes for JSON,
/// under the grammar the artifact's own client reads — which is why this is only
/// reached for an artifact that declares [`Artifact::yaml_1_2`]. Call it for a
/// YAML 1.1 client and it would silently reinterpret that client's booleans as
/// strings, which is a false all-clear dressed as a parse.
///
/// An empty or whitespace-only document is whole, not corrupt: Continue rewrites
/// an empty `config.yaml` from `defaultConfig` rather than failing
/// (`continue/behaviours.md:43`, `core/util/paths.ts` `getConfigYamlPath`).
/// A comment-only file is *not* whole — `YAML.parse` of it is null, the zod
/// schema refuses, and Continue calls that fatal (`messages.md:21`).
///
/// The top-level mapping requirement is the client's own, not this tool's
/// preference: Continue's `editConfigYaml` skips a non-object with
/// `config.yaml is not a valid object` (`core/util/paths.ts`), goose's strict
/// load surfaces a non-mapping root as an error
/// (`goose/behaviours.md:32`), and the report names the class either way.
pub fn yaml_is_whole(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return true;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    if text.trim().is_empty() {
        return true;
    }
    serde_yaml::from_str::<serde_yaml::Value>(text).is_ok_and(|document| document.is_mapping())
}

/// The client's own backup set, which decides who may prune it.
#[derive(Clone, Debug)]
pub struct Backups {
    /// The client keeps its own backup or quarantine files.
    pub owned: bool,
    /// The pattern its names follow, as a suffix or an infix marker.
    pub pattern: &'static str,
    /// The marker that separates a name from its timestamp.
    pub separator: char,
    /// The client's own rotation rule, when it documents one. A set without one
    /// (claude-code's `.corrupted.*`, zed's single generation) is reported and
    /// never pruned: "no rule" is not a licence.
    pub retention: Option<Retention>,
    /// Whether the set is a single generation a newer write may already have
    /// overwritten, which is the design's clause (b).
    pub single_generation: bool,
}

impl Backups {
    /// An empty set, the base every adapter's record builds on.
    pub fn bare() -> Self {
        Backups {
            owned: false,
            pattern: "",
            separator: '-',
            retention: None,
            single_generation: false,
        }
    }
}

/// The client's own rotation rule over its backup set.
///
/// Chatbox keeps the latest per hour today and yesterday, the latest per day for
/// 30 days, and deletes beyond (`chatbox/behaviours.md:23-24`, read from
/// `store-node.ts:159-238`). A prune that ignores the bucket boundaries deletes
/// the survivor the client would have kept, which is why the rule is data here
/// rather than an age test in the prune.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retention {
    /// Backups within this many days are kept at the latest per hour.
    pub hourly_days: u64,
    /// Then kept at the latest per day until this many days, and deleted beyond.
    pub daily_days: u64,
}

impl Retention {
    /// Chatbox's own rotation, the only one documented in the corpus.
    pub const CHATBOX: Retention = Retention {
        hourly_days: 2,
        daily_days: 30,
    };

    /// Whether an age in days falls outside the window the client keeps, so the
    /// file is condemned whatever its bucket is.
    pub fn condemns(&self, age_days: u64) -> bool {
        age_days > self.daily_days
    }

    /// Whether an age in days is inside the hourly window, where the client keeps
    /// the latest of each hour rather than of each day.
    pub fn keeps_hourly(&self, age_days: u64) -> bool {
        age_days < self.hourly_days
    }
}

/// What a `SCHEMA-DRIFT` check expects, per client.
///
/// The adapter carries the facts because the "current version" is a moving
/// target read from each client's schema, not from this module.
#[derive(Clone, Debug)]
pub struct SchemaFacts {
    /// The version-marker keys the client writes, in the order it reads them.
    pub version_keys: &'static [&'static str],
    /// The current version the client's own schema names.
    pub current_version: &'static str,
    /// The legacy key shapes a one-time migration removes.
    pub legacy_keys: &'static [&'static str],
    /// The one-time migration marker the client writes, relative to the
    /// artifact's own directory.
    pub migration_marker: Option<&'static str>,
    /// Whether the client always writes that marker before it can read the
    /// config, so an absent marker is itself a finding.
    pub marker_required: bool,
}

/// One env-only variable, with the coercion its client documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvRow {
    pub name: &'static str,
    pub kind: EnvKind,
}

impl EnvRow {
    /// An empty row, the base every adapter's record builds on.
    pub const fn bare() -> Self {
        EnvRow {
            name: "",
            kind: EnvKind::PositiveInteger,
        }
    }
}

/// The coercion a client applies to an env value, and the fallback it lands on.
///
/// Each variant is transcribed from the client's own parser: anythingllm's
/// `ANYTHINGLLM_FETCH_TIMEOUT … not a valid positive integer — using default
/// 600000ms`, open-webui's malformed JSON → `{}` and `AUDIT_LOG_LEVEL` → `NONE`,
/// and aider's missing-keys-are-warnings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvKind {
    /// A positive integer, coerced to a documented default when it will not parse.
    PositiveInteger,
    /// A JSON document, coerced to `{}` when it will not parse.
    Json,
    /// A log level, coerced to `NONE` when it is not one of the documented levels.
    LogLevel,
    /// A URL, which logs and runs unproxied when it will not parse.
    Url,
}

/// One artifact a repair may touch.
///
/// The first five fields are where, what shape and whose backups. Everything
/// after them is one class's evidence: a detector reads only its own fields, so
/// adding a class adds data and never rewrites another class's (design §2, "a
/// client never rewrites another").
#[derive(Clone, Debug)]
pub struct Artifact {
    pub id: &'static str,
    /// The resolved path, or a template with `{home}` in it.
    pub path: String,
    pub shape: Shape,
    /// Only touch the artifact when the client is installed.
    pub gate_installed: bool,
    pub backups: Option<Backups>,
    /// `SCHEMA-DRIFT`: what the client's own schema expects.
    pub schema: Option<SchemaFacts>,
    /// `STATE-LOSS`: the client's own retention window over this store, in days.
    pub retention_days: Option<u64>,
    /// `STATE-LOSS`: the setting that names that window, quoted in the report.
    pub retention_setting: Option<&'static str>,
    /// `STATE-LOSS`: a documented one-way state the tool never triggers a revert
    /// or restore on (cursor and windsurf's "currently irreversible" reverts).
    pub irreversible: bool,
    /// `SESSION-DB-CORRUPT`: the client's own data-inconsistency code, when its
    /// taxonomy names one (cherry-studio's `DATA_INCONSISTENT`).
    pub db_error_code: Option<&'static str>,
    /// `CREDENTIAL-INVALID`: the keys an empty value condemns, for a store the
    /// tool may only check for presence.
    pub credential_keys: &'static [&'static str],
    /// `TRUST-APPROVAL-LOSS`: the approval classes the client documents as not
    /// restored on resume.
    pub trust_classes: &'static [&'static str],
    /// `TRUST-APPROVAL-LOSS`: the key a trust store binds a transport
    /// fingerprint under.
    pub trust_fingerprint_key: Option<&'static str>,
    /// `TRUST-APPROVAL-LOSS`: the fingerprint the client would compute for the
    /// transport config today.
    pub transport_fingerprint: Option<&'static str>,
    /// `PLUGIN-MCP-BROKEN`: the client's own key for its MCP registration map.
    pub mcp_entry_key: Option<&'static str>,
    /// `ENV-CONFIG-INVALID`: the variable rows this artifact declares.
    pub env_rows: &'static [EnvRow],
    /// `PATH-RELOCATED`: the variables that relocate this client's whole tree.
    pub relocation_vars: &'static [&'static str],
    /// `PATH-RELOCATED`: the default roots the relocation shadows, named in the
    /// report so the operator sees what moved.
    pub default_roots: &'static [&'static str],
    /// `LOCK-HELD`: the client's own lock naming, when it documents one.
    pub lock_name: Option<&'static str>,
    /// Whether the client's own documented recovery resets this artifact to an
    /// empty document. Only qwen-code's workspace scope does, and only there is
    /// `Step::ResetToDefault` licensed. This is an artifact-level affirmative
    /// licence; the runner still refuses it for irreversible artifacts or
    /// unresearched clients and re-validates the bytes after writing.
    pub resets_to_empty: bool,
    /// Whether this artifact's client reads **YAML 1.2**, which is the grammar
    /// this registry's YAML reader speaks — so a parse of it is a semantic check
    /// rather than a guess.
    ///
    /// Deny-by-default, and deliberately per-artifact rather than per-shape: the
    /// file extension does not decide the grammar, the client's parser does.
    /// `continue_` sets it, because Continue parses `config.yaml` with the `yaml`
    /// npm package at its default options — YAML 1.2. `goose` leaves it off
    /// because goose's own loader is cited by the corpus
    /// (`goose/behaviours.md:32`, `crates/goose/src/config/base.rs`) but is not
    /// vendored on this disk, so the grammar is not established at the depth a
    /// parse needs; an unset flag keeps that artifact reported-but-unread, which
    /// is the honest state for a file the tool cannot prove it round-trips.
    ///
    /// Setting this for a YAML 1.1 client would be the mirror error to the one
    /// this field exists to prevent: the detector would misread that client's
    /// `yes:` as the string `"yes"` and call a working configuration whole.
    pub yaml_1_2: bool,
}

impl Artifact {
    /// An artifact that names nothing but where and what shape: the base every
    /// class's facts build on, so an adapter declares only the evidence it has.
    pub fn bare() -> Self {
        Artifact {
            id: "",
            path: String::new(),
            shape: Shape::Json,
            gate_installed: false,
            backups: None,
            schema: None,
            retention_days: None,
            retention_setting: None,
            irreversible: false,
            db_error_code: None,
            credential_keys: &[],
            trust_classes: &[],
            trust_fingerprint_key: None,
            transport_fingerprint: None,
            mcp_entry_key: None,
            env_rows: &[],
            relocation_vars: &[],
            default_roots: &[],
            lock_name: None,
            resets_to_empty: false,
            yaml_1_2: false,
        }
    }

    /// The artifact's own directory, which is where its siblings and its lock
    /// live.
    pub fn parent(&self) -> Option<&std::path::Path> {
        let parent = std::path::Path::new(&self.path).parent()?;
        if parent.as_os_str().is_empty() {
            return None;
        }
        Some(parent)
    }
}

/// One client, as a declarative record.
#[derive(Clone, Debug)]
pub struct Adapter {
    pub slug: &'static str,
    /// How a report names it.
    pub display: &'static str,
    pub artifacts: Vec<Artifact>,
    /// What the client does to itself when it is left alone.
    pub self_heals: Vec<FailureClass>,
    /// What the client hides: the tool is the only alarm these clients have.
    pub degrades_silently: Vec<FailureClass>,
    /// What stops the client outright.
    pub fatal: Vec<FailureClass>,
    /// A client whose behaviour was never documented. It loads, and it names
    /// nothing: a guess plus a write is data loss.
    pub unresearched: bool,
}

impl Adapter {
    /// The artifact this adapter names, if any.
    pub fn first_artifact(&self) -> Option<&Artifact> {
        self.artifacts.first()
    }

    /// Whether this client forbids an automatic repair of `class`.
    ///
    /// Automatic writes are deny-by-default: an unresearched client is never
    /// writable, and otherwise only a recovery the client itself performs is a
    /// licence. Deriving the prohibition from `self_heals` means a newly
    /// registered adapter cannot become writable by omitting a redundant flag.
    pub fn never_auto(&self, class: FailureClass) -> bool {
        self.unresearched || !self.self_heals.contains(&class)
    }

    /// The classes this client hides: it raises nothing itself, so the tool is
    /// the only alarm the class has (design §2, "the buckets decide the
    /// shouting"). Reading this is a *reporting* decision; it is never a write
    /// licence, which stays `self_heals` under [`Adapter::never_auto`].
    pub fn hides_silently(&self, class: FailureClass) -> bool {
        self.degrades_silently.contains(&class)
    }

    /// The classes that stop this client outright, so the operator meets the
    /// wall before the report if the tool is silent. Also a reporting decision,
    /// never a write licence.
    pub fn stops_outright(&self, class: FailureClass) -> bool {
        self.fatal.contains(&class)
    }

    /// Whether a report must raise `class` for this client as an alarm.
    ///
    /// Both buckets mean the same thing to a report — the client will not raise
    /// the class on its own — so they collapse to one answer that
    /// [`crate::recovery::report::Weight`] carries. They differ only in *why* the
    /// client will not speak up (it stops, versus it keeps running silently), and
    /// that reason stays in the adapter's own annotations. Collapsing is what
    /// lets a client that names one class in *both* buckets (librechat and
    /// roo-code name `ConfigCorrupt` as fatal in one artifact and silent in
    /// another) report it once, at one weight, instead of twice.
    pub fn alarms_on(&self, class: FailureClass) -> bool {
        self.hides_silently(class) || self.stops_outright(class)
    }
}

/// Chatbox: the only client whose documented recovery already implements the
/// whole loop, so the tool's answer can be diffed against Chatbox's own.
///
/// `electron-store` is built with `clearInvalidConfig: true`; on startup, if
/// `config.json` exists and `checkConfigValid` fails it logs
/// `config.json is invalid.` and walks the backups **newest-first**, copying
/// the first valid one over the broken file. `checkConfigValid` is JSON
/// parseability **only** — which is exactly the gap this adapter's
/// [`Shape::Json`] fills. Backups run every 10 minutes; rotation keeps the
/// latest per hour today and yesterday, the latest per day for 30 days, and
/// deletes beyond; deletion is skipped when the filename does not match the
/// pattern, the path is not the expected `userData` path, or the target is not
/// a regular file; and "a broken config is never backed up (no cascading
/// backup)" (`rust/docs/software/chatbox/behaviours.md:16-24`).
///
/// Two load-bearing details the earlier research pass got wrong, and that this
/// record carries: the file **does** hold credentials — `settings.providers` is
/// "a record with `apiKey` and `apiHost` per provider" and the MCP servers ride
/// in the same blob (`chatbox/behaviours.md:40`) — so a snapshot is 0600 with
/// the original mode preserved. And a restore must never turn reporting on:
/// the client's own rule is "do not infer telemetry consent from invalid
/// settings" (`chatbox/behaviours.md:25`).
pub fn chatbox(home: &str) -> Adapter {
    Adapter {
        slug: "chatbox",
        display: "Chatbox",
        artifacts: vec![Artifact {
            id: "config",
            path: chatbox_config_path_here(home),
            shape: Shape::Json,
            // Chatbox keeps a backups a broken config is never added to, so the
            // client owns the set and the tool may prune only what its own
            // retention condemns.
            gate_installed: true,
            backups: Some(Backups {
                owned: true,
                pattern: "config-backup-",
                separator: '-',
                retention: Some(Retention::CHATBOX),
                single_generation: false,
            }),
            ..Artifact::bare()
        }],
        self_heals: vec![FailureClass::ConfigCorrupt, FailureClass::StaleBackup],
        degrades_silently: vec![FailureClass::ProviderEndpointDead],
        fatal: vec![],
        unresearched: false,
    }
}

/// Chatbox's `userData/config.json`, per platform.
///
/// Linux `~/.config/xyz.chatboxapp.ce/`, macOS
/// `~/Library/Application Support/xyz.chatboxapp.ce/`, Windows
/// `%APPDATA%\xyz.chatboxapp.ce\`. The variant is chosen by the `{home}` the
/// caller supplies — the tool passes the platform's already-resolved home, so
/// there is no `cfg(windows)` branch here and the path logic stays one place.
pub fn chatbox_config_path(home: &str, macos: bool) -> String {
    if home.is_empty() {
        // An unconfigured home must not resolve to a relative path in the
        // working directory: a target with no home is not a target.
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR;
    let userdata = if cfg!(windows) {
        format!("{home}{separator}xyz.chatboxapp.ce")
    } else if macos {
        format!(
            "{home}{separator}Library{separator}Application Support{separator}xyz.chatboxapp.ce"
        )
    } else {
        format!("{home}{separator}.config{separator}xyz.chatboxapp.ce")
    };
    format!("{userdata}{separator}config.json")
}

/// The path on the host this binary was built for, which is what a real repair
/// runs against. A test drives the parameter form so every variant is provable
/// on whichever host compiles it.
pub fn chatbox_config_path_here(home: &str) -> String {
    chatbox_config_path(home, cfg!(target_os = "macos"))
}

/// The backup path a target's recovery reads, beside the artifact.
pub fn backup_of(path: &str) -> String {
    format!("{path}.bak")
}

/// Whether a filename matches the client's own backup pattern.
///
/// Chatbox's rotation names a backup `config-backup-<ISO>.json`, so the match
/// is the documented infix followed by something. A name that matches nothing
/// is never a restore source, which is the client's own deletion-safety first
/// rule applied to reads.
pub fn matches_backup_pattern(name: &str, pattern: &str) -> bool {
    !name.is_empty() && name.contains(pattern)
}

/// The client's own backup filename pattern, in full.
///
/// Chatbox names a backup `config-backup-<ISO>.json`, where the ISO colons are
/// rewritten to `_`: `configBackupFilenamePattern =
/// /^config-backup-\d{4}-\d{2}-\d{2}T\d{2}_\d{2}_\d{2}\.\d{3}Z\.json$/`
/// (`chatbox/behaviours.md:23`). A *delete* is checked against this whole shape,
/// not against the infix a read may match on: the deletion-safety trio's first
/// rule is the client's own regex, and a name that matches nothing is never
/// pruned however old it is.
pub fn matches_backup_name(name: &str) -> bool {
    backup_infix_days(name).is_some()
}

/// The timestamp a Chatbox backup name carries, parsed out of the name itself.
///
/// The infix is parsed rather than the file's mtime because the client's own
/// rotation buckets by the name it wrote, and because a mtime says nothing about
/// which hour the client would have kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackupInfix {
    /// Days since 1970-01-01, which is the day-bucket key.
    pub days: u64,
    pub hour: u64,
    pub minute: u64,
    pub second: u64,
    /// A comparable instant derived from the name, which is what "newest" means
    /// when two backups share an hour bucket.
    pub sort_key: u64,
}

impl BackupInfix {
    /// The hour bucket, so two backups written inside the same hour are the
    /// generation the client keeps one of.
    pub fn hour_key(&self) -> u64 {
        self.sort_key / 3_600
    }

    /// The day bucket, so two backups written on the same day are the generation
    /// the client keeps one of.
    pub fn day_key(&self) -> u64 {
        self.days
    }
}

/// What a backup's own name says about it, or `None` when the name does not
/// carry the documented infix at all.
pub fn backup_infix(name: &str) -> Option<BackupInfix> {
    let rest = name.strip_prefix("config-backup-")?;
    let rest = rest.strip_suffix(".json")?;
    // `2026-12-15T10_00_00.000Z` — a date, a `T`, then the clock.
    let (date, clock) = rest.split_once('T')?;
    let (year, rest) = date.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    if year.len() != 4 || month.len() != 2 || day.len() != 2 {
        return None;
    }
    // `10_00_00.000Z`, where the colons are rewritten to underscores.
    let clock = clock.strip_suffix('Z')?;
    let (hms, millis) = clock.split_once('.')?;
    let mut fields = hms.split('_');
    let hour = digits(fields.next()?)?;
    let minute = digits(fields.next()?)?;
    let second = digits(fields.next()?)?;
    if fields.next().is_some() || millis.len() != 3 || !millis.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let days = days_from_civil(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)?;
    let sort_key = days * 86_400 + hour * 3_600 + minute * 60 + second;
    Some(BackupInfix {
        days,
        hour,
        minute,
        second,
        sort_key,
    })
}

/// Two ASCII digits as a number, or `None`.
fn digits(text: &str) -> Option<u64> {
    if text.len() != 2 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// How old a backup name says it is, in days, or `None` when the name carries no
/// documented infix.
pub fn backup_infix_days(name: &str) -> Option<u64> {
    Some(today_days().saturating_sub(backup_infix(name)?.days))
}

/// Today, as days since the civil epoch, from the host's own clock.
pub fn today_days() -> u64 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    secs / 86_400
}

/// Days since 1970-01-01 for a civil date, by Howard Hinnant's algorithm.
///
/// Rolled out here rather than pulled from a date crate: the port is std-only
/// and offline, and this is the one arithmetic the rotation rule needs.
pub fn days_from_civil(year: u64, month: u64, day: u64) -> Option<u64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = year as i64;
    let month = month as i64;
    let day = day as i64;
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    if days < 0 { None } else { Some(days as u64) }
}

/// A path under the already-resolved home, on the host's own separator.
///
/// The variadic `format!`s every client needs would otherwise each carry their
/// own `cfg(windows)` branch; a target with no home resolves to nothing rather
/// than to a relative path in the working directory.
pub fn home_path(home: &str, relative: &str) -> String {
    if home.is_empty() {
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR;
    let mut out = String::with_capacity(home.len() + relative.len() + 1);
    out.push_str(home);
    // The join. This function used to push `home` and then the relative path
    // verbatim, so every one of its 57 call sites produced
    // `<home>.claude/settings.json` where the client's own directory is
    // `<home>/.claude/settings.json` — all 22 adapters pointing at directories
    // their clients do not use, and the registry's own test at
    // `an_empty_home_resolves_to_no_path` asserting the joined form and failing.
    //
    // The guard is for a caller that passes an absolute or already-separated
    // relative path, which would otherwise gain a doubled separator. No current
    // caller does; the check exists so the next one cannot be broken by it.
    let first = relative.chars().next();
    if first.is_some() && first != Some(separator) && first != Some('/') {
        out.push(separator);
    }
    for character in relative.chars() {
        out.push(if character == '/' {
            separator
        } else {
            character
        });
    }
    out
}

/// A base URL the offline dead-provider registry condemns, with the registry's
/// own words.
///
/// The set is a pure host→note map, newly derived from the five READMEs that
/// state it in prose. It is deliberately **not** a liveness probe: GITHUBMODELS
/// and HYPERBOLIC answer 200 on `GET /` while every model call fails, so a probe
/// would wrongly clear them — exactly the caveat `provider-probes.json` records.
#[derive(Clone, Copy, Debug)]
pub struct DeadProvider {
    pub host: &'static str,
    /// The README's own wording, quoted so the report is the registry's and not
    /// the tool's paraphrase.
    pub note: &'static str,
}

/// The offline dead-provider registry, per `rust/docs/providers/<FAMILY>/README.md`.
pub const DEAD_PROVIDER_HOSTS: &[DeadProvider] = &[
    DeadProvider {
        host: "api.endpoints.anyscale.com",
        note: "live probe returned 404 (\"Thank you for using Anyscale\") — \
               Anyscale Endpoints service is sunset",
    },
    DeadProvider {
        host: "api.hyperbolic.xyz",
        note: "this inference endpoint has been decommissioned and is no longer \
               available (every request 404s with code 40401, while GET / answers 200)",
    },
    DeadProvider {
        host: "models.github.ai",
        note: "Retired 30 July 2026 — playground, catalog, inference API and BYOK \
               are all gone (the 200 is a plain-text OK health answer on every route)",
    },
    DeadProvider {
        host: "api.lambdalabs.com",
        note: "No DNS record exists (nor for api.lambda.ai, api.lambdalabs.ai or \
               lambda-dev-api.lambdalabs.com)",
    },
    DeadProvider {
        host: "api.lingyiwanwu.com",
        note: "DISCONTINUED",
    },
];

/// The registry's own words for a host, or `None` when the host is not condemned.
pub fn dead_provider_note(host: &str) -> Option<&'static str> {
    let wanted = host.trim().to_ascii_lowercase();
    DEAD_PROVIDER_HOSTS
        .iter()
        .find(|entry| entry.host == wanted)
        .map(|entry| entry.note)
}

/// The host of a base URL, or `None` when there is no host to name.
///
/// Hand-rolled because the port is std-only: `scheme://user@host:port/path` is
/// the whole shape a provider entry carries.
pub fn host_of(base_url: &str) -> Option<String> {
    let trimmed = base_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let without_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(trimmed);
    let authority = without_scheme.split('/').next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let host = authority.split(':').next().unwrap_or("");
    if host.is_empty() {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

/// Every adapter the registry carries, in a stable order.
///
/// The list is data, and adding a client never rewrites another (design §2).
/// `pearai` loads with `artifacts: []` rather than blocking the walk.
pub fn all(home: &str) -> Vec<Adapter> {
    vec![
        chatbox(home),
        claude_code(home),
        continue_(home),
        kilo_code(home),
        goose(home),
        qwen_code(home),
        codex_cli(home),
        gemini_cli(home),
        jan(home),
        tabnine(home),
        cherry_studio(home),
        copilot_cli(home),
        crush(home),
        cline(home),
        zed(home),
        openhands(home),
        open_webui(home),
        anythingllm(home),
        cursor(home),
        amazon_q(home),
        droid(home),
        pearai(home),
        // The adapter-wave clients. Each was declared `pub mod` by its agent
        // but the `all()` entry only landed for three of them, which left the
        // other fourteen compiling and unreachable: `by_slug` walks `all()`, so
        // `--client <slug>` and the MCP `client` input returned nothing and no
        // sweep ever ran their detectors. Rule 51 — a documented status that no
        // surface can reach is an unfinished requirement.
        aider::aider(home),
        amp::amp(home),
        chatgpt_desktop::chatgpt_desktop(home),
        codeium::codeium(home),
        copilot_chat::copilot_chat(home),
        jetbrains_ai::jetbrains_ai(home),
        junie::junie(home),
        kiro::kiro(home),
        llm_vscode::llm_vscode(home),
        msty::msty(home),
        roo_code::roo_code(home),
        sourcegraph_cody::sourcegraph_cody(home),
        trae::trae(home),
        void::void(home),
        warp::warp(home),
        wave::wave(home),
        windsurf::windsurf(home),
        librechat::librechat(home),
        avantenvim::avantenvim(home),
        codecompanionnvim::codecompanionnvim(home),
    ]
}

/// One adapter by its slug, which is what a `--client` filter and an MCP
/// `client` input both name.
pub fn by_slug(home: &str, slug: &str) -> Option<Adapter> {
    all(home).into_iter().find(|adapter| {
        adapter.slug == slug || crate::recovery::adapters::display_slug(adapter) == slug
    })
}

/// The slug a display name maps back to, so a filter can name either form.
pub fn display_slug(adapter: &Adapter) -> String {
    adapter.slug.to_string()
}

// ---------------------------------------------------------- the other clients

/// Claude Code — `CLAUDE_CONFIG_DIR` (or `$HOME/.claude`) relocates settings,
/// session history and plugins, so every artifact below follows it.
///
/// Its `cleanupPeriodDays` (default 30) is the retention window that names
/// `STATE-LOSS`, its `.claude.json.corrupted.<timestamp>` quarantine copies
/// accumulate with no documented pruning (the `STALE-BACKUP` report-only arm),
/// and `apiKeyHelper` is the re-entry path for a `CREDENTIAL-INVALID` finding.
/// (`claude-code/behaviours.md:41,71`; `RECOVERY-REGISTRY-DESIGN.md` §1.)
pub fn claude_code(home: &str) -> Adapter {
    let config_dir = home_path(home, ".claude");
    Adapter {
        slug: "claude-code",
        display: "Claude Code",
        artifacts: vec![
            Artifact {
                id: "settings",
                path: home_path(home, ".claude/settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                retention_days: Some(30),
                retention_setting: Some("cleanupPeriodDays"),
                schema: Some(SchemaFacts {
                    version_keys: &["$schema"],
                    current_version: "https://claude.ai/schemas/settings.json",
                    legacy_keys: &["apiKeyHelper"],
                    migration_marker: None,
                    marker_required: false,
                }),
                ..Artifact::bare()
            },
            Artifact {
                id: "backups",
                path: home_path(&config_dir, "backups/.claude.json.corrupted.1"),
                shape: Shape::Json,
                gate_installed: true,
                // No rule prunes these: they are the evidence of the failure that
                // made them, so the class is detect-and-report here.
                backups: Some(Backups {
                    owned: true,
                    pattern: ".claude.json.corrupted.",
                    separator: '.',
                    retention: None,
                    single_generation: true,
                }),
                ..Artifact::bare()
            },
            Artifact {
                id: "credentials",
                path: home_path(&config_dir, ".credentials.json"),
                shape: Shape::SecretStore,
                gate_installed: true,
                credential_keys: &["apiKeyHelper"],
                ..Artifact::bare()
            },
            Artifact {
                id: "relocation",
                path: home_path(&config_dir, "settings.json"),
                shape: Shape::Json,
                gate_installed: false,
                relocation_vars: &["CLAUDE_CONFIG_DIR"],
                default_roots: &[".claude"],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::ConfigCorrupt],
        degrades_silently: vec![FailureClass::StateLoss, FailureClass::StaleBackup],
        fatal: vec![],
        unresearched: false,
    }
}

/// Continue — the migration marker that never reruns, and the four index files.
///
/// A `.migrations/<id>` marker is written *before* the callback runs, so a
/// failed migration never reruns: the marker means the migration must be applied
/// by hand or the marker removed. Its index files are `SESSION-DB-CORRUPT`'s
/// report-only arm. (`continue_/behaviours.md`, `RECOVERY-REGISTRY-DESIGN.md` §1.)
pub fn continue_(home: &str) -> Adapter {
    Adapter {
        slug: "continue",
        display: "Continue",
        artifacts: vec![
            Artifact {
                id: "config",
                path: home_path(home, ".continue/config.yaml"),
                // `config.yaml` is YAML, and it is the file `getPrimaryConfigFilePath`
                // returns ahead of the legacy `config.json` — declaring it `Shape::Json`
                // asserted the tool could parse bytes a JSON reader rejects, which
                // is both a false corruption report on ordinary YAML and a
                // round-trip claim the registry cannot keep. (`continue/behaviours.md:20`.)
                shape: Shape::Yaml,
                // Continue is the one client whose YAML *grammar* is established
                // from its own parser rather than inferred from the extension: it
                // reads this file with the `yaml` npm package at default options
                // (`core/package.json:125` `"yaml": "^2.4.2"`,
                // `core/util/paths.ts:5,268` and
                // `packages/config-yaml/src/load/unroll.ts:34` `YAML.parse`), and
                // that package parses YAML **1.2** — the same grammar
                // `serde_yaml` 0.9 reads. So a parse here is a semantic check
                // under the client's own grammar, and the 1.1 footgun that keeps
                // `Shape::Yaml` unparsed elsewhere does not apply.
                yaml_1_2: true,
                gate_installed: true,
                schema: Some(SchemaFacts {
                    version_keys: &[],
                    current_version: "",
                    legacy_keys: &[],
                    migration_marker: Some("migrations"),
                    marker_required: true,
                }),
                ..Artifact::bare()
            },
            Artifact {
                id: "index",
                path: home_path(home, ".continue/index/index.sqlite"),
                shape: Shape::Sqlite,
                gate_installed: true,
                db_error_code: Some("DATA_INCONSISTENT"),
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::SchemaDrift],
        degrades_silently: vec![FailureClass::SessionDbCorrupt],
        fatal: vec![],
        unresearched: false,
    }
}

/// Kilo Code — the file lock keyed `config:global:<resolved path>`, the
/// one-time `.bash-permission-migrated` marker and `kilo.db`.
///
/// Its own stale-lock recovery text is `Database is busy. Please try again in a
/// moment.` (`kilo-code/messages.md`), which is the operator-action string for a
/// `LOCK-HELD` finding here. (`kilo-code/behaviours.md:24,26,50`.)
pub fn kilo_code(home: &str) -> Adapter {
    Adapter {
        slug: "kilo-code",
        display: "Kilo Code",
        artifacts: vec![
            Artifact {
                id: "config",
                path: home_path(home, ".config/kilo/kilo.jsonc"),
                shape: Shape::Jsonc,
                gate_installed: true,
                lock_name: Some("config:global"),
                schema: Some(SchemaFacts {
                    version_keys: &["$schema"],
                    current_version: "https://app.kilo.ai/config.json",
                    legacy_keys: &[],
                    migration_marker: Some(".bash-permission-migrated"),
                    marker_required: true,
                }),
                ..Artifact::bare()
            },
            Artifact {
                id: "sessions",
                path: home_path(home, ".local/share/kilo/kilo.db"),
                shape: Shape::Sqlite,
                gate_installed: true,
                db_error_code: Some("Database is busy"),
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::SchemaDrift],
        degrades_silently: vec![FailureClass::LockHeld, FailureClass::SessionDbCorrupt],
        fatal: vec![],
        unresearched: false,
    }
}

/// Goose — `GOOSE_PATH_ROOT` moves the whole config/data/state/plugins tree, and
/// its migrations run on load *and* write.
///
/// A sandboxed goose reads none of the default paths, which is why
/// `PATH-RELOCATED` is reported and never followed to write.
/// (`goose/behaviours.md:24,30,104`.)
pub fn goose(home: &str) -> Adapter {
    let config = home_path(home, ".config/goose");
    Adapter {
        slug: "goose",
        display: "Goose",
        artifacts: vec![
            Artifact {
                id: "config",
                path: home_path(&config, "config.yaml"),
                // The same misdeclaration `continue_` carried: `config.yaml` is
                // YAML, so `Shape::Json` asserted a JSON reading of bytes a JSON
                // reader rejects. (`goose/behaviours.md:21,84,100`.)
                shape: Shape::Yaml,
                // `yaml_1_2` stays off. Goose's loader is cited by the corpus
                // (`base.rs:215-219` `load_strict`) but `crates/goose` is not
                // vendored on this disk, so the grammar is a Rust inference
                // rather than a verified fact, and a 1.2 reading of it would be
                // a guess. The artifact is reported and never parsed, which is
                // the honest state until the loader is read. The `yaml_1_2`
                // field's own doc names what would close it.
                gate_installed: true,
                schema: Some(SchemaFacts {
                    version_keys: &[],
                    current_version: "",
                    legacy_keys: &[],
                    migration_marker: Some("migrations"),
                    marker_required: true,
                }),
                ..Artifact::bare()
            },
            Artifact {
                id: "providers",
                path: home_path(&config, "custom_providers/example.json"),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "relocation",
                path: home_path(&config, "config.yaml"),
                // The same file as `config`, reached through the relocation
                // detector: `GOOSE_PATH_ROOT` moves the whole tree.
                // (`goose/behaviours.md:24,30,104`.)
                shape: Shape::Yaml,
                gate_installed: false,
                relocation_vars: &["GOOSE_PATH_ROOT"],
                default_roots: &[".config/goose"],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![
            FailureClass::ConfigCorrupt,
            FailureClass::ProviderEndpointDead,
        ],
        degrades_silently: vec![FailureClass::PathRelocated],
        fatal: vec![],
        unresearched: false,
    }
}

/// Qwen Code — the workspace `.corrupted` preservation, the V1→V2 legacy keys and
/// `QWEN_HOME`.
///
/// A workspace-scope parse failure is preserved to `<path>.corrupted` (a copy of
/// the original bytes, same mode) and the live file is rewritten to `{}`, so the
/// `.corrupted` sibling is the `PARTIAL-WRITE` debris marker and is preserved,
/// never consumed. (`qwen-code/behaviours.md:14-17,20`.)
pub fn qwen_code(home: &str) -> Adapter {
    Adapter {
        slug: "qwen-code",
        display: "Qwen Code",
        artifacts: vec![
            Artifact {
                id: "settings",
                path: home_path(home, ".qwen/settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                schema: Some(SchemaFacts {
                    version_keys: &["settingsVersion"],
                    current_version: "2",
                    legacy_keys: &[],
                    migration_marker: None,
                    marker_required: false,
                }),
                ..Artifact::bare()
            },
            Artifact {
                id: "relocation",
                path: home_path(home, ".qwen/settings.json"),
                shape: Shape::Json,
                gate_installed: false,
                relocation_vars: &["QWEN_HOME"],
                default_roots: &[".qwen"],
                ..Artifact::bare()
            },
            Artifact {
                id: "env",
                path: home_path(home, ".qwen/.env"),
                // The env adapter carries no env rows: a client whose configuration is
                // env-only has no file artifact to name, so the detector reports the variable
                // and its coerced value rather than reading a list. An empty slice literal is
                // promoted to a `'static` borrow, so the field holds nothing temporary.
                shape: Shape::Env,
                gate_installed: false,
                env_rows: &[],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::PartialWrite],
        degrades_silently: vec![FailureClass::PathRelocated, FailureClass::SchemaDrift],
        fatal: vec![],
        unresearched: false,
    }
}

/// Codex CLI — `[model_providers.<id>]` base URLs and `~/.codex/.credentials.json`.
///
/// A runtime-auth denial is terminal and "not repairable by retrying or by
/// refreshing", so this client's `CREDENTIAL-INVALID` arm names the re-entry
/// path and never writes. (`codex-cli/behaviours.md`, `RECOVERY-REGISTRY-DESIGN.md` §1.)
pub fn codex_cli(home: &str) -> Adapter {
    let codex = home_path(home, ".codex");
    Adapter {
        slug: "codex-cli",
        display: "Codex CLI",
        artifacts: vec![
            Artifact {
                id: "config",
                path: home_path(&codex, "config.toml"),
                shape: Shape::Toml,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "credentials",
                path: home_path(&codex, ".credentials.json"),
                shape: Shape::SecretStore,
                gate_installed: true,
                credential_keys: &["OPENAI_API_KEY"],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::ProviderEndpointDead],
        degrades_silently: vec![FailureClass::CredentialInvalid],
        fatal: vec![FailureClass::ConfigCorrupt],
        unresearched: false,
    }
}

/// Gemini CLI — `general.sessionRetention` (default on, `maxAge "30d"`) and the
/// `gemini-cli-api-key` keychain entry.
///
/// The setting that names the window is what a `STATE-LOSS` report quotes, so the
/// operator sees the effective value rather than the tool's guess.
/// (`gemini-cli/behaviours.md:15,45`.)
pub fn gemini_cli(home: &str) -> Adapter {
    Adapter {
        slug: "gemini-cli",
        display: "Gemini CLI",
        artifacts: vec![
            Artifact {
                id: "settings",
                path: home_path(home, ".gemini/settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                retention_days: Some(30),
                retention_setting: Some("general.sessionRetention.maxAge"),
                ..Artifact::bare()
            },
            Artifact {
                id: "credentials",
                path: home_path(home, ".gemini/settings.json"),
                shape: Shape::KeychainEntry,
                gate_installed: true,
                credential_keys: &["gemini-cli-api-key"],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::StateLoss],
        degrades_silently: vec![FailureClass::CredentialInvalid],
        fatal: vec![],
        unresearched: false,
    }
}

/// Jan — `prune_threads` deletes at TUI start, and its secrets are file-backed.
///
/// `JAN_DATA_FILES` is `mcp_config.json`, `settings.json` and
/// `provider_secrets.enc` (0600); the secrets file is a presence-only check the
/// tool never writes. (`jan/behaviours.md:35,38-39`.)
pub fn jan(home: &str) -> Adapter {
    let data = home_path(home, ".jan");
    Adapter {
        slug: "jan",
        display: "Jan",
        artifacts: vec![
            Artifact {
                id: "threads",
                path: home_path(&data, "threads"),
                shape: Shape::Json,
                gate_installed: true,
                retention_days: Some(30),
                retention_setting: Some("prune_threads"),
                ..Artifact::bare()
            },
            Artifact {
                id: "credentials",
                path: home_path(&data, "provider_secrets.enc"),
                shape: Shape::SecretStore,
                gate_installed: true,
                credential_keys: &["provider_secrets"],
                ..Artifact::bare()
            },
            Artifact {
                id: "providers",
                path: home_path(&data, "config.toml"),
                shape: Shape::Toml,
                gate_installed: true,
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::StateLoss, FailureClass::ProviderEndpointDead],
        degrades_silently: vec![FailureClass::CredentialInvalid],
        fatal: vec![FailureClass::ConfigCorrupt],
        unresearched: false,
    }
}

/// Tabnine — `general.sessionRetention.*` and the MCP enablement file.
///
/// The enablement file is a trust artifact: `tabnine mcp enable <name>` is the
/// client's own re-grant path, and the tool never re-grants.
/// (`tabnine/behaviours.md:33-34,45,74,81`.)
pub fn tabnine(home: &str) -> Adapter {
    let agent = home_path(home, ".tabnine/agent");
    Adapter {
        slug: "tabnine",
        display: "Tabnine",
        artifacts: vec![
            Artifact {
                id: "settings",
                path: home_path(&agent, "settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                retention_days: Some(30),
                retention_setting: Some("general.sessionRetention.maxAge"),
                ..Artifact::bare()
            },
            Artifact {
                id: "trust",
                path: home_path(&agent, "mcp-server-enablement.json"),
                shape: Shape::Json,
                gate_installed: true,
                trust_classes: &["server enablement"],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::StateLoss],
        degrades_silently: vec![FailureClass::TrustApprovalLoss],
        fatal: vec![],
        unresearched: false,
    }
}

/// Cherry Studio — `CHERRY_HOME` relocates the tree and its SQLite sits under it.
///
/// `DATA_INCONSISTENT` "requires investigation or data repair" and is not
/// retryable, which is why this `SESSION-DB-CORRUPT` arm is report-only.
/// (`cherry-studio/behaviours.md:30`.)
pub fn cherry_studio(home: &str) -> Adapter {
    let root = home_path(home, ".cherrystudio");
    Adapter {
        slug: "cherry-studio",
        display: "Cherry Studio",
        artifacts: vec![
            Artifact {
                id: "sessions",
                path: home_path(&root, "Data/User Data/Default/CherryStudio.sqlite"),
                shape: Shape::Sqlite,
                gate_installed: true,
                db_error_code: Some("DATA_INCONSISTENT"),
                ..Artifact::bare()
            },
            Artifact {
                id: "relocation",
                path: home_path(&root, "boot-config.json"),
                shape: Shape::Json,
                gate_installed: false,
                relocation_vars: &["CHERRY_HOME", "CS_DEV_USER_DATA_SUFFIX"],
                default_roots: &[".cherrystudio"],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::PathRelocated],
        degrades_silently: vec![FailureClass::SessionDbCorrupt],
        fatal: vec![],
        unresearched: false,
    }
}

/// Copilot CLI — `COPILOT_HOME` replaces the whole path, its approval classes are
/// not restored on resume, and its `session-store.db` has no documented recovery.
///
/// Directory approvals and safety-review/policy-granted approvals are **not**
/// restored, which is the `TRUST-APPROVAL-LOSS` arm; a stale permission entry is
/// never removed the way the client auto-removes them.
/// (`copilot-cli/behaviours.md:25,131`.)
pub fn copilot_cli(home: &str) -> Adapter {
    let root = home_path(home, ".copilot");
    Adapter {
        slug: "copilot-cli",
        display: "Copilot CLI",
        artifacts: vec![
            Artifact {
                id: "trust",
                path: home_path(&root, "permissions-config.json"),
                shape: Shape::Json,
                gate_installed: true,
                trust_classes: &[
                    "directory approval",
                    "safety-review approval",
                    "policy-granted approval",
                ],
                ..Artifact::bare()
            },
            Artifact {
                id: "sessions",
                path: home_path(&root, "session-store.db"),
                shape: Shape::Sqlite,
                gate_installed: true,
                db_error_code: None,
                ..Artifact::bare()
            },
            Artifact {
                id: "relocation",
                path: home_path(&root, "settings.json"),
                shape: Shape::Json,
                gate_installed: false,
                relocation_vars: &["COPILOT_HOME"],
                default_roots: &[".copilot"],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::ConfigCorrupt, FailureClass::PathRelocated],
        degrades_silently: vec![
            FailureClass::TrustApprovalLoss,
            FailureClass::SessionDbCorrupt,
        ],
        fatal: vec![],
        unresearched: false,
    }
}

/// Crush — the host client. `crush.db` carries the third automatic licence.
///
/// A file lock "prevents concurrent access by another `crush` process" with no
/// documented behaviour when the first process dies holding it, and
/// `--data-dir`/`CRUSH_DATA_DIR` relocates `.crush/`. The one licensed data-plane
/// repair is the compare-and-swap row UPDATE `mediafix.rs` already uses — a live
/// session's newer write always wins. (`crush/behaviours.md:21`;
/// `mediafix.rs:17-18,1199-1201`.)
pub fn crush(home: &str) -> Adapter {
    let root = home_path(home, ".crush");
    Adapter {
        slug: "crush",
        display: "Crush",
        artifacts: vec![
            Artifact {
                id: "crush-db",
                path: home_path(&root, "crush.db"),
                shape: Shape::Sqlite,
                gate_installed: true,
                lock_name: Some("crush.db"),
                ..Artifact::bare()
            },
            Artifact {
                id: "config",
                path: home_path(&root, "crush.json"),
                shape: Shape::Json,
                gate_installed: true,
                mcp_entry_key: Some("mcp"),
                ..Artifact::bare()
            },
            Artifact {
                id: "relocation",
                path: home_path(&root, "crush.json"),
                shape: Shape::Json,
                gate_installed: false,
                relocation_vars: &["CRUSH_DATA_DIR"],
                default_roots: &[".crush"],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::SessionDbCorrupt],
        degrades_silently: vec![FailureClass::LockHeld, FailureClass::PathRelocated],
        fatal: vec![FailureClass::ConfigCorrupt],
        unresearched: false,
    }
}

/// Cline — pid-unique staging temps beside its stores, and `sessions.db`.
///
/// The writer "stages to a **pid-unique temp file** then `renameSync`, then
/// `chmod 0o600`", so a leftover temp is debris and never a restore source;
/// `sessions.db` has no documented recovery and is report-only.
/// (`cline/behaviours.md:28-29,38,42,106`.)
pub fn cline(home: &str) -> Adapter {
    let data = home_path(home, ".cline");
    Adapter {
        slug: "cline",
        display: "Cline",
        artifacts: vec![
            Artifact {
                id: "providers",
                path: home_path(&data, "settings/providers.json"),
                shape: Shape::Json,
                gate_installed: true,
                credential_keys: &["providers"],
                ..Artifact::bare()
            },
            Artifact {
                id: "sessions",
                path: home_path(&data, "db/sessions.db"),
                shape: Shape::Sqlite,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                id: "relocation",
                path: home_path(&data, "settings/providers.json"),
                shape: Shape::Json,
                gate_installed: false,
                relocation_vars: &["CLINE_DB_DATA_DIR", "CLINE_DIR"],
                default_roots: &[".cline"],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::PartialWrite, FailureClass::PathRelocated],
        degrades_silently: vec![
            FailureClass::SessionDbCorrupt,
            FailureClass::CredentialInvalid,
        ],
        fatal: vec![],
        unresearched: false,
    }
}

/// Zed — a single-generation backup set and a proxy URL that degrades silently.
///
/// `settings_backup.json`/`keymap_backup.json` are one generation, overwritten on
/// every write, so the tool never reads them as current and never prunes them; a
/// bad proxy URL logs and the client runs unproxied.
/// (`zed/behaviours.md:20,78`.)
pub fn zed(home: &str) -> Adapter {
    let config = home_path(home, ".config/zed");
    Adapter {
        slug: "zed",
        display: "Zed",
        artifacts: vec![
            Artifact {
                id: "settings",
                path: home_path(&config, "settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                backups: Some(Backups {
                    owned: true,
                    pattern: "settings_backup.json",
                    separator: '.',
                    retention: None,
                    single_generation: true,
                }),
                ..Artifact::bare()
            },
            Artifact {
                id: "proxy",
                path: home_path(&config, "settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                env_rows: &[EnvRow {
                    name: "proxy",
                    kind: EnvKind::Url,
                }],
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::ConfigCorrupt],
        degrades_silently: vec![FailureClass::StaleBackup, FailureClass::EnvConfigInvalid],
        fatal: vec![],
        unresearched: false,
    }
}

/// Openhands — `OH_PERSISTENCE_DIR`, where a relative value is honoured but
/// anchored to the import-time CWD.
///
/// That anchoring is why the report names the *effective* root rather than the
/// raw string: the operator cannot see the CWD case from the variable alone.
/// (`openhands/behaviours.md:62-63`.)
pub fn openhands(home: &str) -> Adapter {
    Adapter {
        slug: "openhands",
        display: "OpenHands",
        artifacts: vec![Artifact {
            id: "relocation",
            path: home_path(home, ".openhands"),
            shape: Shape::Json,
            gate_installed: false,
            relocation_vars: &["OH_PERSISTENCE_DIR"],
            default_roots: &[".openhands"],
            ..Artifact::bare()
        }],
        self_heals: vec![FailureClass::PathRelocated],
        degrades_silently: vec![FailureClass::PathRelocated],
        fatal: vec![],
        unresearched: false,
    }
}

/// Open WebUI — `.env` only, where a malformed JSON value becomes `{}` and a bad
/// `AUDIT_LOG_LEVEL` becomes `NONE`.
///
/// The fallback value is the whole finding: "a typo silently disables audit
/// logging". (`open-webui/behaviours.md:15,24,51`.)
pub fn open_webui(home: &str) -> Adapter {
    Adapter {
        slug: "open-webui",
        display: "Open WebUI",
        artifacts: vec![Artifact {
            id: "env",
            path: home_path(home, ".env"),
            shape: Shape::Env,
            gate_installed: true,
            env_rows: &[
                EnvRow {
                    name: "AUDIT_LOG_LEVEL",
                    kind: EnvKind::LogLevel,
                },
                EnvRow {
                    name: "OPENAI_API_CONFIGS",
                    kind: EnvKind::Json,
                },
            ],
            ..Artifact::bare()
        }],
        self_heals: vec![],
        degrades_silently: vec![FailureClass::EnvConfigInvalid],
        fatal: vec![],
        unresearched: false,
    }
}

/// AnythingLLM — `server/.env`, where a non-integer
/// `ANYTHINGLLM_FETCH_TIMEOUT` keeps the 600000 ms default.
///
/// The raw string and the effective default are both named, because reporting
/// only the effective value hides what the operator typed.
/// (`anythingllm/behaviours.md:20-21`.)
pub fn anythingllm(home: &str) -> Adapter {
    Adapter {
        slug: "anythingllm",
        display: "AnythingLLM",
        artifacts: vec![Artifact {
            id: "env",
            path: home_path(home, "anythingllm/server/.env"),
            shape: Shape::Env,
            gate_installed: true,
            env_rows: &[EnvRow {
                name: "ANYTHINGLLM_FETCH_TIMEOUT",
                kind: EnvKind::PositiveInteger,
            }],
            ..Artifact::bare()
        }],
        self_heals: vec![],
        degrades_silently: vec![FailureClass::EnvConfigInvalid],
        fatal: vec![],
        unresearched: false,
    }
}

/// Cursor — the irreversible set.
///
/// "Reverts are currently irreversible" and are the only copy of the undo state,
/// so the store is reported and the tool never deletes or restores it.
/// (`cursor/behaviours.md:70`.)
pub fn cursor(home: &str) -> Adapter {
    Adapter {
        slug: "cursor",
        display: "Cursor",
        artifacts: vec![Artifact {
            id: "reverts",
            path: home_path(home, ".cursor/reverts"),
            shape: Shape::Json,
            gate_installed: true,
            retention_days: Some(30),
            retention_setting: Some("checkpoint retention"),
            irreversible: true,
            ..Artifact::bare()
        }],
        self_heals: vec![FailureClass::StateLoss],
        degrades_silently: vec![FailureClass::StateLoss],
        fatal: vec![],
        unresearched: false,
    }
}

/// Amazon Q — `MonthlyLimitReached`, with the reset date, `/subscribe` and a
/// two-option text.
///
/// This is the operator's named manual case: the class is decided from the
/// recorded class alone, and the tool never places a call to test a quota.
/// (`amazon-q/status-codes.md:50,72`.)
pub fn amazon_q(home: &str) -> Adapter {
    Adapter {
        slug: "amazon-q",
        display: "Amazon Q",
        artifacts: vec![Artifact {
            id: "settings",
            path: home_path(home, ".aws/amazonq/settings.json"),
            shape: Shape::Json,
            gate_installed: true,
            ..Artifact::bare()
        }],
        self_heals: vec![],
        degrades_silently: vec![FailureClass::ProviderQuotaExhausted],
        fatal: vec![],
        unresearched: false,
    }
}

/// Droid — approvals bound to a stable fingerprint of the transport config.
///
/// Re-pointing a trusted name re-prompts, which is the client being correct; an
/// auto re-grant would be a silent policy change.
/// (`droid/behaviours.md:25,90`.)
pub fn droid(home: &str) -> Adapter {
    let factory = home_path(home, ".factory");
    Adapter {
        slug: "droid",
        display: "Droid",
        artifacts: vec![
            Artifact {
                id: "settings",
                path: home_path(&factory, "settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                trust_classes: &["workspace approval"],
                trust_fingerprint_key: Some("transportFingerprint"),
                transport_fingerprint: Some("sha256:transport-config"),
                ..Artifact::bare()
            },
            Artifact {
                id: "providers",
                path: home_path(&factory, "settings.json"),
                shape: Shape::Json,
                gate_installed: true,
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::ProviderEndpointDead],
        degrades_silently: vec![FailureClass::TrustApprovalLoss],
        fatal: vec![],
        unresearched: false,
    }
}

/// PearAI — unresearched. It loads, and it names nothing: a guess plus a write is
/// data loss. (`pearai/behaviours.md:1-11`.)
pub fn pearai(home: &str) -> Adapter {
    let _ = home;
    Adapter {
        slug: "pearai",
        display: "PearAI",
        artifacts: vec![],
        self_heals: vec![],
        degrades_silently: vec![],
        fatal: vec![],
        unresearched: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The three platform variants, from the one home the tool resolves.
    #[test]
    fn the_chatbox_config_resolves_per_platform() {
        let linux = chatbox_config_path("/home/omega", false);
        assert!(
            linux.ends_with(".config/xyz.chatboxapp.ce/config.json"),
            "the linux variant: {linux}"
        );
        let macos = chatbox_config_path("/Users/omega", true);
        assert!(
            macos.contains("Library/Application Support/xyz.chatboxapp.ce/config.json")
                || macos.contains("Library\\Application Support\\xyz.chatboxapp.ce\\config.json"),
            "the macOS variant: {macos}"
        );
        let empty = chatbox_config_path("", false);
        assert!(
            empty.is_empty(),
            "no home is no target, not a relative path"
        );
    }

    /// The backup path sits beside the artifact the way every writer leaves it.
    #[test]
    fn the_backup_sits_beside_the_artifact() {
        assert_eq!(backup_of("/tmp/x/config.json"), "/tmp/x/config.json.bak");
    }

    /// A name that matches the documented pattern is a candidate; anything else
    /// is not, which is the client's own safety rule applied to reads.
    #[test]
    fn only_the_clients_own_pattern_matches() {
        let pattern = "config-backup-";
        assert!(matches_backup_pattern(
            "config-backup-2026-12-15T10:00:00.000Z.json",
            pattern
        ));
        assert!(!matches_backup_pattern("config.json", pattern));
        assert!(!matches_backup_pattern("some-other-file.json", pattern));
        assert!(!matches_backup_pattern("", pattern));
    }

    /// The adapter is additive: an unresearched client loads and names nothing
    /// rather than blocking the registry.
    #[test]
    fn an_adapter_loads_with_no_artifacts() {
        let bare = Adapter {
            slug: "pearai",
            display: "PearAI",
            artifacts: vec![],
            self_heals: vec![],
            degrades_silently: vec![],
            fatal: vec![],
            unresearched: true,
        };
        assert!(bare.unresearched, "it says it was never documented");
        assert!(bare.first_artifact().is_none(), "it names nothing to touch");
    }

    /// Chatbox's own recovery is what licenses the automatic restore.
    #[test]
    fn chatbox_self_heals_the_class_we_implement() {
        let adapter = chatbox("/home/omega");
        assert_eq!(adapter.slug, "chatbox");
        assert_eq!(
            adapter.self_heals,
            vec![FailureClass::ConfigCorrupt, FailureClass::StaleBackup],
            "the licence for the automatic subset: the client's own restore and \
             the client's own rotation"
        );
        assert!(
            !adapter.unresearched,
            "its behaviour is documented, so it is not an unresearched stub"
        );
        let artifact = adapter.first_artifact().expect("one artifact");
        assert_eq!(artifact.shape, Shape::Json);
        assert!(artifact.gate_installed);
        assert!(
            artifact
                .backups
                .as_ref()
                .is_some_and(|b| b.owned && b.retention.is_some()),
            "Chatbox owns its backup set and documents its rotation, so the tool \
             may prune what its own rule condemns"
        );
    }

    /// The prune's pattern check is the client's whole regex, not the infix a
    /// read may match on. This is the difference between a delete that is always
    /// safe and one that deletes a neighbour whose name happens to contain the
    /// infix.
    #[test]
    fn the_delete_pattern_is_the_clients_whole_regex() {
        assert!(
            matches_backup_name("config-backup-2026-12-15T10_00_00.000Z.json"),
            "the documented shape"
        );
        // The colon form is what a naive writer leaves; Chatbox rewrites the
        // colons to `_`, so a colon name is not the client's own backup.
        assert!(
            !matches_backup_name("config-backup-2026-12-15T10:00:00.000Z.json"),
            "a colon timestamp is not the client's own name"
        );
        assert!(
            !matches_backup_name("config-backup-notes.json"),
            "no ISO infix is not a client backup"
        );
        assert!(
            !matches_backup_name("keep-me-config-backup-2020-01-01T00_00_00.000Z.json"),
            "a neighbour that merely contains the infix is not a client backup"
        );
        assert!(
            !matches_backup_name("config-backup-2026-12-15T10_00_00.000Z.json.bak"),
            "an extra suffix is not the client's own name"
        );
        assert!(!matches_backup_name("config.json"), "not a backup at all");
        // The loose infix check still matches, because a *read* is allowed to
        // look at a name the client did not write and reject it by parsing it.
        assert!(matches_backup_pattern(
            "config-backup-2026-12-15T10:00:00.000Z.json",
            "config-backup-"
        ));
    }

    /// A backup's own name says how old it is, which is what the rotation
    /// buckets on. A mtime says nothing about which hour the client kept.
    #[test]
    fn a_backup_name_carries_its_own_age() {
        let infix = backup_infix("config-backup-2026-12-15T10_00_00.000Z.json").expect("parses");
        assert_eq!(infix.hour, 10, "the hour of the day the client wrote");
        assert!(
            backup_infix_days("config-backup-2026-12-15T10_00_00.000Z.json").is_some(),
            "and it yields an age in days"
        );
        assert!(backup_infix("config-backup-nope.json").is_none());
        assert!(backup_infix("config-backup-2026-13-01T00_00_00.000Z.json").is_none());
        // The epoch day the algorithm yields for a known date, so a silent
        // off-by-one in the bucket arithmetic cannot pass unnoticed.
        assert_eq!(days_from_civil(1970, 1, 1), Some(0));
        assert_eq!(days_from_civil(2026, 12, 15), Some(20_802));
    }

    /// The week the client keeps is derived from the name, not from the clock:
    /// today's own backup is zero days old, and one from a year ago is not.
    #[test]
    fn the_retention_rule_names_the_window_the_client_keeps() {
        let rule = Retention::CHATBOX;
        assert!(rule.keeps_hourly(0), "today is the hourly window");
        assert!(!rule.keeps_hourly(5), "five days old is the daily window");
        assert!(!rule.condemns(30), "thirty days is still inside the window");
        assert!(rule.condemns(31), "thirty-one days is deleted");
    }

    /// The dead-provider registry is a pure host map: a host that answers 200 on
    /// `GET /` is still condemned, because every model call from it fails.
    #[test]
    fn the_dead_registry_is_a_host_map_not_a_probe() {
        assert!(
            dead_provider_note("models.github.ai").is_some(),
            "GITHUBMODELS answers 200 on GET / and is still retired"
        );
        assert!(dead_provider_note("api.hyperbolic.xyz").is_some());
        assert!(dead_provider_note("api.lambdalabs.com").is_some());
        assert!(dead_provider_note("api.lingyiwanwu.com").is_some());
        assert!(dead_provider_note("api.endpoints.anyscale.com").is_some());
        assert!(
            dead_provider_note("api.openai.com").is_none(),
            "a live host is never condemned by this registry"
        );
    }

    /// A host is read out of a base URL without a URL crate, and a value with
    /// no host yields none rather than a guess.
    #[test]
    fn a_base_url_names_its_host() {
        assert_eq!(
            host_of("https://models.github.ai/inference/v1").as_deref(),
            Some("models.github.ai")
        );
        assert_eq!(
            host_of("https://User@API.LambdaLabs.com:443/v1").as_deref(),
            Some("api.lambdalabs.com")
        );
        assert_eq!(
            host_of("api.lambdalabs.com/v1").as_deref(),
            Some("api.lambdalabs.com")
        );
        assert_eq!(host_of("   "), None, "an empty value has no host");
        assert_eq!(
            host_of("https://"),
            None,
            "an authority with no host has none"
        );
    }

    /// A home with no value resolves to nothing rather than to a relative path
    /// in the working directory.
    #[test]
    fn an_empty_home_resolves_to_no_path() {
        assert!(home_path("", ".claude/settings.json").is_empty());
        assert_eq!(
            home_path("/home/omega", ".claude/settings.json"),
            "/home/omega/.claude/settings.json"
        );
    }

    /// The registry is data: adding a client never rewrites another, and an
    /// unresearched client loads and names nothing.
    #[test]
    fn the_registry_loads_every_client_additively() {
        let adapters = all("/home/omega");
        assert!(adapters.len() >= 20, "the corpus the docs describe");
        assert!(
            adapters.iter().any(|adapter| adapter.slug == "chatbox"),
            "the first slice is still first"
        );
        let pearai = by_slug("/home/omega", "pearai").expect("the unresearched client loads");
        assert!(pearai.unresearched && pearai.artifacts.is_empty());
        assert!(by_slug("/home/omega", "no-such-client").is_none());
        // Every adapter names at least one class it exhibits, so a detector has
        // something to run against.
        for adapter in &adapters {
            if adapter.unresearched {
                continue;
            }
            assert!(
                !adapter.artifacts.is_empty(),
                "{} names at least one artifact",
                adapter.slug
            );
        }
    }

    /// A relocation variable is declared once and never edited: the class's verb
    /// is a report, and the detector reads the variable from the adapter.
    #[test]
    fn a_relocation_variable_is_declared_per_client() {
        let crush_adapter = by_slug("/home/omega", "crush").expect("crush");
        let artifact = crush_adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.relocation_vars.contains(&"CRUSH_DATA_DIR"))
            .expect("the relocation variable");
        assert_eq!(artifact.default_roots, [".crush"], "what it shadows");
        assert!(
            !artifact.gate_installed,
            "discovery follows the relocated root; a repair never writes under it"
        );
    }

    /// One vendored client-config fixture, read as text, the same way the
    /// integration suite reads them.
    fn config_fixture(client: &str, file: &str) -> String {
        let mut dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        loop {
            let candidate = dir.join("configs").join("fixtures").join(client);
            if candidate.join(file).is_file() {
                return std::fs::read_to_string(candidate.join(file)).unwrap_or_else(|error| {
                    panic!(
                        "cannot read fixture {}/{file}: {error}",
                        candidate.display()
                    )
                });
            }
            assert!(dir.pop(), "no fixture dir above the crate root");
        }
    }

    /// **The defect this file carries, fixed.** `continue_`'s `config.yaml` was
    /// declared `Shape::Json`, which made a working YAML config a corruption
    /// report. The shape, the path and the grammar now agree with the client.
    #[test]
    fn continue_declares_the_yaml_its_own_loader_reads() {
        let adapter = by_slug("/home/omega", "continue").expect("the continue adapter");
        let config = adapter
            .artifacts
            .iter()
            .find(|artifact| artifact.id == "config")
            .expect("the config artifact");
        assert!(
            config.path.ends_with(".continue/config.yaml"),
            "the documented path: {}",
            config.path
        );
        assert_eq!(
            config.shape,
            Shape::Yaml,
            "a YAML file is not a JSON file, whatever JSON is a subset of"
        );
        assert!(
            config.yaml_1_2,
            "Continue's `yaml` package parses 1.2, so this artifact is the one \
             the registry's reader may parse"
        );
    }

    /// The sweep that keeps this class of defect out of the registry for good:
    /// every artifact named by a `.yaml` or `.yml` path declares the YAML shape.
    /// A misdeclaration here is silent — the detector reads the artifact under
    /// the wrong grammar, so a valid file is a report and a broken one is not.
    #[test]
    fn no_yaml_path_is_declared_as_another_shape() {
        let mut offenders = Vec::new();
        for adapter in all("/home/omega") {
            for artifact in &adapter.artifacts {
                let is_yaml = [".yaml", ".yml"]
                    .iter()
                    .any(|extension| artifact.path.ends_with(extension));
                if is_yaml && artifact.shape != Shape::Yaml {
                    offenders.push(format!(
                        "{} {}/{} declares {:?}",
                        adapter.slug, artifact.id, artifact.path, artifact.shape
                    ));
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "declared as something other than YAML: {offenders:?}"
        );
    }

    /// **The false-positive test the task demands.** The vendored valid Continue
    /// config is whole under the registry's YAML reader, so a valid config is
    /// never reported corrupt. The vendored *invalid* fixture is also whole,
    /// because it is schema-invalid, not YAML-invalid: Continue refuses it in
    /// its zod layer with a `fatal: true` validation error, which is a different
    /// class from a document that will not parse. Conflating the two would make
    /// the detector invent a tolerance the client does not have.
    #[test]
    fn a_valid_continue_config_is_not_reported_corrupt() {
        for name in ["valid.config.yaml", "invalid.config.yaml"] {
            let text = config_fixture("continue", name);
            assert!(
                yaml_is_whole(text.as_bytes()),
                "{name} is a well-formed YAML mapping, so a parse of it is no \
                 finding: the config-yaml package refuses it (or not) in its \
                 schema layer, which is not this arm's question"
            );
        }
    }

    /// The full documented surface in one file: `models[]`, the `mcpServers`
    /// **array**, the `${{ inputs.* }}` template placeholders Continue leaves
    /// unresolved in the raw text, and the anchors a hand-written config uses.
    /// All of it is YAML 1.2, so all of it is whole.
    #[test]
    fn the_documented_continue_surface_is_whole() {
        let config = "\
name: Omega bridge config
version: \"1.0.0\"
schema: v1
models:
  - title: Omega bridge
    provider: openai
    model: nvidia/z-ai/glm-5.3-flash
    apiBase: http://127.0.0.1:8091/v1
    apiKey: ${OMEGA_BRIDGE_AUTH_TOKEN}
    contextLength: 1048576
    capabilities:
      tools: true
      uploadImage: true
mcpServers:
  - name: SQLite MCP
    command: npx
    args:
      - \"-y\"
      - \"mcp-sqlite\"
      - \"/path/to/your/database.db\"
";
        assert!(
            yaml_is_whole(config.as_bytes()),
            "the documented config.yaml is whole: {config}"
        );

        // A template variable is a plain scalar to a 1.2 parser, so an
        // unresolved `${{ inputs.* }}` is not a parse error.
        let templated = "apiKey: ${{ inputs.apiKey }}\n";
        assert!(yaml_is_whole(templated.as_bytes()), "{templated}");
    }

    /// The YAML 1.1 forms a 1.2 reader must **not** condemn. It reads them as
    /// strings, which is what Continue's own 1.2 parser does, so none of them
    /// is a corruption report — and the test names them so a future change to
    /// the reader cannot quietly start rejecting a working config.
    #[test]
    fn yaml_1_1_forms_are_strings_to_a_1_2_reader_not_corruption() {
        let config = "\
enable_it: yes
disable_it: no
switch_on: on
switch_off: off
underscored: 1_000
leading_dot: .5
sexagesimal: 190:20:30
octal: 0o7
";
        assert!(
            yaml_is_whole(config.as_bytes()),
            "a 1.1-shaped config is well-formed YAML and must be whole: {config}"
        );
        let document = serde_yaml::from_str::<serde_yaml::Value>(config)
            .expect("the same bytes under serde_yaml");
        for (key, value) in [
            ("enable_it", "yes"),
            ("disable_it", "no"),
            ("switch_on", "on"),
            ("switch_off", "off"),
            ("underscored", "1_000"),
            ("sexagesimal", "190:20:30"),
        ] {
            assert_eq!(
                document[key],
                serde_yaml::Value::String(value.to_string()),
                "{key} resolves to a string under YAML 1.2"
            );
        }
    }

    /// The negative side of the same arm: a document that will not parse, and a
    /// document whose top level is not a mapping, are not whole. The latter is
    /// the client's own rule and not this tool's preference — Continue's
    /// `editConfigYaml` skips a non-object with `config.yaml is not a valid
    /// object` and its schema load calls it fatal, and goose's strict load
    /// surfaces the same root as an error.
    #[test]
    fn broken_or_non_mapping_yaml_is_not_whole() {
        // An unterminated flow sequence: the file stops inside `[`.
        assert!(!yaml_is_whole(b"models: [\n"));
        // An unterminated quoted scalar.
        assert!(!yaml_is_whole(b"name: \"unterminated\n"));
        // A mapping continued at a deeper indent with no key of its own.
        assert!(!yaml_is_whole(b"name: omega\n  bridge: true\n"));
        // A list at the root: parses, but there is no mapping to read.
        assert!(!yaml_is_whole(b"- omega\n- bridge\n"));
        // Two documents in one file.
        assert!(!yaml_is_whole(b"name: a\n---\nname: b\n"));
    }

    /// An empty or whitespace-only document is the client's "nothing configured
    /// yet", which Continue rewrites from `defaultConfig` rather than failing.
    /// A comment-only file is **not**: `YAML.parse` of it is null, the schema
    /// refuses null, and the load is interrupted — so it is a finding.
    #[test]
    fn an_empty_yaml_is_whole_and_a_comment_only_one_is_not() {
        assert!(
            yaml_is_whole(b""),
            "an absent body is nothing configured yet"
        );
        assert!(
            yaml_is_whole(b"\n  \n\t\n"),
            "whitespace-only is the same state"
        );
        assert!(
            !yaml_is_whole(b"# nothing configured yet\n"),
            "null is not a mapping, and Continue's schema refuses null"
        );
        assert!(
            !yaml_is_whole(b"\xff\xfe not utf-8\n"),
            "bytes are not text"
        );
    }

    /// Goose's `config.yaml` carries the same misdeclaration, and the 1.2 flag
    /// stays off for it: the loader is cited but not vendored on this disk, so
    /// the grammar is an inference and the artifact is reported but not read.
    #[test]
    fn goose_config_yaml_is_declared_and_leaves_the_parse_unset() {
        let adapter = by_slug("/home/omega", "goose").expect("the goose adapter");
        for artifact in &adapter.artifacts {
            if artifact.path.ends_with("config.yaml") {
                assert_eq!(artifact.shape, Shape::Yaml, "{} is YAML", artifact.id);
                assert!(
                    !artifact.yaml_1_2,
                    "{} keeps the parse off until goose's own loader is read",
                    artifact.id
                );
            }
        }
    }
}
