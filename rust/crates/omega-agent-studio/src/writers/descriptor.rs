//! The descriptor: everything a writer needs about one client, read out of a
//! `settings.software` entry.
//!
//! # Why this exists
//!
//! [`crate::clients`] ships eight writers as eight closures, each one hand
//! resolving its own path and hand-rolling its own merge, while
//! `omega-settings` ships **42** researched entries in `defaults.rs::SEEDS`.
//! A client is a function there, so adding a client means adding a function,
//! and 42 researched entries cannot be served by 8 hardcoded ones. AGENTS.md
//! rule 50 — *"tools of the same kind must have the same topology"* — says that
//! is the defect.
//!
//! A [`Descriptor`] is the fix's data half: it turns one [`SoftwareTarget`]
//! into every question a writer asks, so the writer becomes one function
//! ([`crate::writers::write_client`]) and a new client is a settings entry.
//!
//! # What is data and what is not
//!
//! Every field below comes from the entry — the per-platform config path, the
//! wire format, the MCP registration key, the transports, the file-installable
//! flag, the project path, the rotation mode and the research notes. Nothing
//! branches on a client's *name*. The two places where the inventory does not
//! yet carry a field are named on the field itself and reported to the
//! operator rather than guessed:
//!
//! * `provider_key` / `model_key` — `SoftwareTarget` has `mcp_key` but no
//!   sibling naming the top-level section a provider or a model list lands
//!   under, so a caller supplies those through
//!   [`crate::writers::Desired::sections`]. See the field docs.
//! * Project-folder trust — no entry declares it, so the gate is the one
//!   universal rule ([`ProjectTrust::Required`]) rather than a per-client
//!   table. See [`Descriptor::project_trust`].
//!
//! # Refusal instead of a guess
//!
//! A client the inventory does not carry produces a descriptor whose
//! [`Descriptor::refusal`] is set, naming the reason. [`Descriptor::path`] is
//! empty on that descriptor, so there is no path for a writer to guess at, and
//! [`crate::writers::write_client`] reports the refusal instead of writing.
//! The inventory itself is explicit about why: a wrong path writes into a file
//! that is not read.

use serde_json::Value;

/// The three operating systems an entry carries a config path for, plus the
/// "anything else" arm so a fourth platform refuses honestly instead of
/// silently reading the Linux column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Darwin,
    Windows,
    Other,
}

impl Platform {
    /// The platform this process is running on.
    #[must_use]
    pub fn host() -> Platform {
        Platform::from_triple(std::env::consts::OS)
    }

    /// Maps a `std::env::consts::OS` string (or any Rust target-OS name) onto
    /// a platform. Unknown names are [`Platform::Other`], never Linux: rule 54
    /// forbids a `cfg` that quietly changes behaviour rather than selecting a
    /// platform primitive, and this is the one place a platform is *selected*.
    #[must_use]
    pub fn from_triple(os: &str) -> Platform {
        match os {
            "linux" => Platform::Linux,
            "macos" => Platform::Darwin,
            "windows" => Platform::Windows,
            _ => Platform::Other,
        }
    }

    /// The stable spelling used in reports and log attributes.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Linux => "linux",
            Platform::Darwin => "darwin",
            Platform::Windows => "windows",
            Platform::Other => "other",
        }
    }
}

/// The wire formats a writer can merge without destroying what is already
/// there.
///
/// The inventory names `json`, `jsonc`, `toml`, `yaml`, `lua`, `env`, `sqlite`
/// and `app-store`, and an empty string for the clients whose research named
/// no file at all. The first four plus [`ConfigFormat::ShellRc`] (the
/// comment-delimited shell block a crushrc carries) are implemented; the rest
/// resolve to [`ConfigFormat::Unsupported`], which makes the descriptor refuse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigFormat {
    /// A strict JSON document.
    Json,
    /// JSON with `//` and `/* */` comments, which must survive a merge.
    Jsonc,
    /// A YAML document (block style, `#` comments).
    Yaml,
    /// A TOML document (`[table]` headers, `#` comments).
    Toml,
    /// A shell rc file whose tool-owned region is a comment-delimited block.
    ShellRc,
    /// A format the writers do not implement. Carries the spelling the entry
    /// used so the refusal names it.
    Unsupported(String),
}

impl ConfigFormat {
    /// Maps the entry's `format` string onto a format. Unrecognised spellings
    /// — including the empty string the inventory uses for "no research" —
    /// become [`ConfigFormat::Unsupported`].
    #[must_use]
    pub fn parse(value: &str) -> ConfigFormat {
        match value.trim().to_ascii_lowercase().as_str() {
            "json" => ConfigFormat::Json,
            "jsonc" | "json5" | "json5c" => ConfigFormat::Jsonc,
            "yaml" | "yml" => ConfigFormat::Yaml,
            "toml" => ConfigFormat::Toml,
            "shellrc" | "shell" | "sh" | "rc" | "bash" | "zsh" => ConfigFormat::ShellRc,
            other => ConfigFormat::Unsupported(if other.is_empty() {
                "(none recorded)".to_string()
            } else {
                other.to_string()
            }),
        }
    }

    /// The stable spelling used in reports and log attributes.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            ConfigFormat::Json => "json",
            ConfigFormat::Jsonc => "jsonc",
            ConfigFormat::Yaml => "yaml",
            ConfigFormat::Toml => "toml",
            ConfigFormat::ShellRc => "shellrc",
            ConfigFormat::Unsupported(name) => name,
        }
    }

    /// Whether a writer can merge this format without rewriting the whole file.
    #[must_use]
    pub fn is_mergeable(&self) -> bool {
        !matches!(self, ConfigFormat::Unsupported(_))
    }

    /// Whether the format carries comments, which a merge must preserve.
    #[must_use]
    pub fn preserves_comments(&self) -> bool {
        matches!(
            self,
            ConfigFormat::Jsonc | ConfigFormat::Yaml | ConfigFormat::Toml | ConfigFormat::ShellRc
        )
    }
}

/// An MCP transport a client accepts, spelled as the inventory spells it.
///
/// `Default` is `Stdio` because that is what the inventory carries for every
/// client the research establishes, and `ServerSpec` derives `Default` so a
/// caller may build one without naming a transport. A transport the caller
/// means is always named explicitly; the default exists so the struct can be
/// built, not so a transport can be guessed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Transport {
    /// The transport every client the research establishes carries.
    #[default]
    Stdio,
    Sse,
    StreamableHttp,
}

impl Transport {
    /// Maps the inventory's spelling onto a transport.
    #[must_use]
    pub fn parse(value: &str) -> Option<Transport> {
        match value.trim().to_ascii_lowercase().as_str() {
            "stdio" | "stdin" => Some(Transport::Stdio),
            "sse" => Some(Transport::Sse),
            "streamable_http" | "streamable-http" | "http" | "streamablehttp" => {
                Some(Transport::StreamableHttp)
            }
            _ => None,
        }
    }

    /// The inventory's spelling of this transport.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Transport::Stdio => "stdio",
            Transport::Sse => "sse",
            Transport::StreamableHttp => "streamable_http",
        }
    }

    /// The wire spelling clients use inside a registration (`"stdio"`,
    /// `"sse"`, `"http"`). Crush's `MCPConfig` and the shared `mcpServers`
    /// cluster agree on this one; the divergence is on the *key*, not here.
    #[must_use]
    pub fn wire(self) -> &'static str {
        match self {
            Transport::Stdio => "stdio",
            Transport::Sse => "sse",
            Transport::StreamableHttp => "http",
        }
    }
}

/// The PLUGIN-MCP-SURFACE.md automation verdict for one client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum McpVerdict {
    /// The tool can write the registration into a file.
    File,
    /// There is a documented `… mcp add` channel; the tool shells out.
    Cli,
    /// An operator action, with the dialog named in the research.
    MarketplaceGui,
    /// An established absence of an MCP surface.
    None,
    /// Nothing recorded; what was checked is named in the research.
    Unknown,
}

impl McpVerdict {
    /// Maps the entry's `mcp_verdict` string onto a verdict.
    #[must_use]
    pub fn parse(value: &str) -> McpVerdict {
        match value.trim().to_ascii_uppercase().as_str() {
            "FILE" => McpVerdict::File,
            "CLI" => McpVerdict::Cli,
            "MARKETPLACE-GUI" => McpVerdict::MarketplaceGui,
            "NONE" => McpVerdict::None,
            _ => McpVerdict::Unknown,
        }
    }

    /// The inventory's spelling.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            McpVerdict::File => "FILE",
            McpVerdict::Cli => "CLI",
            McpVerdict::MarketplaceGui => "MARKETPLACE-GUI",
            McpVerdict::None => "NONE",
            McpVerdict::Unknown => "UNKNOWN",
        }
    }
}

/// Whether a project folder has to be trusted before a project-scoped file is
/// touched.
///
/// The inventory carries no trust field on [`SoftwareTarget`], so every entry
/// gets [`ProjectTrust::Required`] — the universal, conservative rule. That is
/// deliberate rather than lazy: several clients (Zed's project settings,
/// Gemini's workspace `settings.json`, Junie's project MCP file) load a
/// project file only once the operator has trusted the folder, and writing
/// into an untrusted folder's file is a write nobody reads. A per-client trust
/// table would be exactly the hardcoded branch rule 50 exists to prevent, so
/// when `omega-settings` grows a `project_trust_gated` field, this descriptor
/// is the only place that reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectTrust {
    /// The folder must be marked trusted before a project-scoped file is
    /// written. The default for every entry today.
    Required,
    /// An explicit caller override for a client whose research establishes the
    /// project file is read without a trust gate.
    NotRequired,
}

/// Why a descriptor cannot write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusalCode {
    /// The inventory carries no entry for this slug, so there is no researched
    /// path and none may be guessed.
    NotInInventory,
    /// The entry exists but ships disabled. `enabled` is the conjunction of
    /// two independent conditions — a config path on every platform and a
    /// FILE/CLI verdict (`omega-settings/src/defaults.rs:2086-2089`) — and the
    /// refusal names the one that actually failed: see [`Descriptor::resolve`].
    Disabled,
    /// The entry exists and is enabled but carries no path for this platform.
    NoPathOnPlatform,
    /// The entry says `only_if_installed` and the client is not present: neither
    /// its config file nor its config directory exists.
    NotInstalled,
    /// The entry's format has no writer ([`ConfigFormat::Unsupported`]).
    UnsupportedFormat,
    /// The research says this client's MCP surface is not a file the tool can
    /// merge ([`McpVerdict::MarketplaceGui`], [`McpVerdict::None`],
    /// [`McpVerdict::Cli`] or no `mcp_key`).
    NotFileInstallable,
    /// The entry carries no MCP key at all, so there is nowhere to register.
    NoMcpKey,
    /// A project-scoped write into an untrusted folder.
    UntrustedProject,
    /// The path expansion failed (no home could be resolved).
    UnresolvablePath,
}

impl RefusalCode {
    /// The stable spelling used in reports and log attributes.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            RefusalCode::NotInInventory => "not-in-inventory",
            RefusalCode::Disabled => "disabled",
            RefusalCode::NoPathOnPlatform => "no-path-on-platform",
            RefusalCode::NotInstalled => "not-installed",
            RefusalCode::UnsupportedFormat => "unsupported-format",
            RefusalCode::NotFileInstallable => "not-file-installable",
            RefusalCode::NoMcpKey => "no-mcp-key",
            RefusalCode::UntrustedProject => "untrusted-project",
            RefusalCode::UnresolvablePath => "unresolvable-path",
        }
    }
}

/// A refusal, carrying the reason a report and the MCP surface read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// Which refusal this is.
    pub code: RefusalCode,
    /// The human reason, naming the entry, the platform or the path involved.
    pub reason: String,
}

impl Refusal {
    pub fn new(code: RefusalCode, reason: impl Into<String>) -> Refusal {
        Refusal {
            code,
            reason: reason.into(),
        }
    }
}

/// Which file of a client a write targets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The user-global config file the entry names for this platform.
    User,
    /// The project-scoped file the entry names, joined to a project root.
    ///
    /// `trusted` is the operator's trust mark on that folder. It is read, not
    /// inferred: see [`ProjectTrust`].
    Project { root: String, trusted: bool },
}

impl Scope {
    /// Whether this scope may be written without an operator trust mark.
    #[must_use]
    pub fn trusted(&self) -> bool {
        match self {
            Scope::User => true,
            Scope::Project { trusted, .. } => *trusted,
        }
    }
}

/// One client, resolved for one platform out of its settings entry.
///
/// Build one with [`Descriptor::resolve`] (from an entry),
/// [`Descriptor::unknown`] (a slug the inventory does not carry) or
/// [`Descriptor::lookup`] (a slug searched through the inventory).
#[derive(Clone, Debug)]
pub struct Descriptor {
    /// The entry's slug, which is also the stable identity of the client.
    pub slug: String,
    /// The client's own display name.
    pub name: String,
    /// The entry's `enabled` switch.
    pub enabled: bool,
    /// The config path for this platform with `~`, `%USERPROFILE%`,
    /// `%APPDATA%` and `%LOCALAPPDATA%` expanded against `home`. Empty when
    /// the descriptor refuses, so a writer cannot guess at one.
    pub path: String,
    /// The path exactly as the entry spells it, before expansion. Reports name
    /// this when the expansion is the problem.
    pub raw_path: String,
    /// The wire format of the file.
    pub format: ConfigFormat,
    /// The key an MCP registration lands under (`mcpServers`,
    /// `context_servers`, `extensions`, `mcp_servers`, `mcp`), or empty.
    pub mcp_key: String,
    /// The MCP automation verdict.
    pub mcp_verdict: McpVerdict,
    /// Whether the MCP registration is a file the tool can merge into.
    pub file_installable: bool,
    /// The transports this client accepts.
    pub transports: Vec<Transport>,
    /// The project-scoped config file, relative to a project root. Empty means
    /// user-global only.
    pub project_path: String,
    /// The entry's `only_if_installed` switch.
    pub only_if_installed: bool,
    /// The credential rotation mode: `"bridge"` (default) or `"direct"`.
    pub rotation: String,
    /// The research note the inventory carries, verbatim. A writer surfaces it
    /// in a refusal rather than reading it as a rule.
    pub notes: String,
    /// Whether a project folder must be trusted before a project file is
    /// written. See [`ProjectTrust`].
    pub project_trust: ProjectTrust,
    /// The top-level section a provider lands under, when the caller has
    /// declared one.
    ///
    /// `SoftwareTarget` carries `mcp_key` but no sibling for this, so it stays
    /// empty and a caller supplies provider/model sections through
    /// [`crate::writers::Desired::sections`]. `omega-settings` would need a
    /// `provider_key` field to make it data; until then it is not invented
    /// here.
    pub provider_key: Option<String>,
    /// The top-level section a model list lands under. Same status as
    /// [`Descriptor::provider_key`].
    pub model_key: Option<String>,
    /// Why this descriptor cannot write, when it cannot. A descriptor that
    /// refuses has an empty [`Descriptor::path`] on purpose.
    pub refusal: Option<Refusal>,
}

impl Descriptor {
    /// Builds a descriptor from a `settings.software` entry.
    ///
    /// `home` is passed in rather than read from the environment so a test is
    /// hermetic (no operator HOME) and the daemon's own home resolution stays
    /// the single place that knows how to find one. The one environment value
    /// consulted is `XDG_CONFIG_HOME`, for the rows whose client documents it
    /// as relocating the config base (see [`XDG_RELOCATABLE`] and
    /// [`expand_row_path`]) — the same live read `paths::crush_rc_path` and
    /// its companions make, so the writer half and the inventory half agree.
    #[must_use]
    pub fn resolve(
        entry: &omega_settings::settings::SoftwareTarget,
        home: &str,
        platform: Platform,
    ) -> Descriptor {
        let raw_path = platform_path(entry, platform).to_string();
        let format = ConfigFormat::parse(&entry.format);
        let mcp_verdict = McpVerdict::parse(&entry.mcp_verdict);
        let transports = entry
            .transports
            .iter()
            .filter_map(|t| Transport::parse(t))
            .collect::<Vec<_>>();

        let mut refusal = None;
        let mut path = String::new();
        if !entry.enabled {
            // `enabled` is the conjunction of two independent conditions, computed
            // in `omega-settings/src/defaults.rs:2086-2089`: a config path on every
            // platform AND a FILE/CLI verdict. Rule 43 wants the refusal to name
            // the condition that actually failed, never the other one. The verdict
            // is examined first: when no writer can register through this client,
            // the entry ships no config path *by design*, so an empty path column
            // is the verdict's consequence and not unfinished research.
            refusal = Some(
                if matches!(mcp_verdict, McpVerdict::File | McpVerdict::Cli) {
                    // A verdict a writer could act on, so the failing condition is the
                    // path: the research did not resolve one.
                    let missing = missing_path_platforms(entry);
                    if missing.is_empty() {
                        Refusal::new(
                            RefusalCode::Disabled,
                            format!(
                                "{} ships disabled by its own entry (verdict {}): every platform column carries a config path and a writer could register through it, so the entry's own switch is the reason",
                                entry.name,
                                mcp_verdict.as_str()
                            ),
                        )
                    } else {
                        Refusal::new(
                            RefusalCode::Disabled,
                            format!(
                                "{} ships disabled: the research did not establish its config path on {}, and a wrong path writes into a file that is not read (verdict {}, PLUGIN-MCP-SURFACE.md)",
                                entry.name,
                                missing.join(", "),
                                mcp_verdict.as_str()
                            ),
                        )
                    }
                } else {
                    // No MCP registration for this tool to write, whatever the
                    // client's config is: there is nothing to register, and rule 40
                    // leaves the client's file alone rather than writing an entry
                    // the client does not read.
                    let config = if raw_path.trim().is_empty() {
                        String::new()
                    } else {
                        format!(" (its config is {raw_path})")
                    };
                    Refusal::new(
                        RefusalCode::Disabled,
                        format!(
                            "{} ships disabled{}: there is no MCP registration for this tool to write; verdict {} leaves the file alone (rule 40, PLUGIN-MCP-SURFACE.md)",
                            entry.name,
                            config,
                            mcp_verdict.as_str()
                        ),
                    )
                },
            );
        } else if raw_path.trim().is_empty() {
            refusal = Some(Refusal::new(
                RefusalCode::NoPathOnPlatform,
                format!(
                    "{} carries no user-global config path for {}",
                    entry.name,
                    platform.as_str()
                ),
            ));
        } else {
            match expand_row_path(&raw_path, home, &entry.slug, &xdg_config_home()) {
                Some(expanded) if !expanded.trim().is_empty() => path = expanded,
                _ => {
                    refusal = Some(Refusal::new(
                        RefusalCode::UnresolvablePath,
                        format!(
                            "{}'s config path {} could not be expanded: no home directory is known",
                            entry.name, raw_path
                        ),
                    ));
                }
            }
        }

        if refusal.is_none() && !format.is_mergeable() {
            refusal = Some(Refusal::new(
                RefusalCode::UnsupportedFormat,
                format!(
                    "{}'s config is {} and no writer implements that format; refusing rather than rewriting the whole file",
                    entry.name,
                    format.as_str()
                ),
            ));
            // A refusal carries no path to guess at, however the path
            // resolved: the reason names what is wrong, and a caller that
            // knows the file's real format sets it — and its path — on the
            // descriptor it owns from there.
            path = String::new();
        }

        Descriptor {
            slug: entry.slug.clone(),
            name: entry.name.clone(),
            enabled: entry.enabled,
            path,
            raw_path,
            format,
            mcp_key: entry.mcp_key.clone(),
            mcp_verdict,
            file_installable: entry.file_installable,
            transports,
            project_path: entry.project_path.clone(),
            only_if_installed: entry.only_if_installed,
            rotation: entry.rotation.clone(),
            notes: entry.notes.clone(),
            project_trust: ProjectTrust::Required,
            provider_key: None,
            model_key: None,
            refusal,
        }
    }

    /// A descriptor for a slug the inventory does not carry.
    ///
    /// It refuses, and it refuses *with a path of `""`*: a client the research
    /// never established has no config path, so writing one would be a guess,
    /// and a guess lands in a file the client does not read.
    #[must_use]
    pub fn unknown(slug: &str) -> Descriptor {
        Descriptor {
            slug: slug.to_string(),
            name: if slug.is_empty() {
                "(unnamed)".to_string()
            } else {
                slug.to_string()
            },
            enabled: false,
            path: String::new(),
            raw_path: String::new(),
            format: ConfigFormat::Unsupported(String::new()),
            mcp_key: String::new(),
            mcp_verdict: McpVerdict::Unknown,
            file_installable: false,
            transports: Vec::new(),
            project_path: String::new(),
            only_if_installed: false,
            rotation: String::new(),
            notes: String::new(),
            project_trust: ProjectTrust::Required,
            provider_key: None,
            model_key: None,
            refusal: Some(Refusal::new(
                RefusalCode::NotInInventory,
                if slug.is_empty() {
                    "no client was named, so there is no researched config path to write"
                        .to_string()
                } else {
                    format!(
                        "settings.software carries no entry for {slug:?}, so there is no researched config path; refusing rather than writing to a guessed one"
                    )
                },
            )),
        }
    }

    /// Finds the entry for `slug` in the inventory and resolves it.
    ///
    /// The match is on the entry's own `slug` field — the stable identity the
    /// inventory documents — falling back to a case-and-separator-insensitive
    /// comparison against `name` so an operator who types `Claude Code` gets
    /// the same descriptor as one who types `claude-code`. Nothing matches on
    /// a *behaviour*: the fallback picks which entry, not what to do with it.
    #[must_use]
    pub fn lookup(
        inventory: &[omega_settings::settings::SoftwareTarget],
        slug: &str,
        home: &str,
        platform: Platform,
    ) -> Descriptor {
        let wanted = slug.trim();
        if wanted.is_empty() {
            return Descriptor::unknown("");
        }
        let found = inventory
            .iter()
            .find(|entry| entry.slug == wanted)
            .or_else(|| {
                let folded = fold(wanted);
                inventory
                    .iter()
                    .find(|entry| fold(&entry.slug) == folded || fold(&entry.name) == folded)
            });
        match found {
            Some(entry) => Descriptor::resolve(entry, home, platform),
            None => Descriptor::unknown(wanted),
        }
    }

    /// Resolves every entry of the inventory, for the report surface that
    /// lists all of them.
    #[must_use]
    pub fn resolve_all(
        inventory: &[omega_settings::settings::SoftwareTarget],
        home: &str,
        platform: Platform,
    ) -> Vec<Descriptor> {
        inventory
            .iter()
            .map(|entry| Descriptor::resolve(entry, home, platform))
            .collect()
    }

    /// Overrides the project-trust rule. Only an explicit caller may do this;
    /// see [`ProjectTrust`].
    #[must_use]
    pub fn with_project_trust(mut self, trust: ProjectTrust) -> Descriptor {
        self.project_trust = trust;
        self
    }

    /// Overrides the format. Used by a writer that knows its file is a
    /// comment-delimited shell block; see the `shellrc` note in [`ConfigFormat`].
    ///
    /// Only an [`RefusalCode::UnsupportedFormat`] refusal is cleared: an entry
    /// that ships disabled, or that carries no path for this platform, stays
    /// refused however the format is spelled. The path a format refusal was
    /// resolved with is blanked by that refusal, so a caller curing one sets
    /// the path it means to write alongside the format.
    #[must_use]
    pub fn with_format(mut self, format: ConfigFormat) -> Descriptor {
        let clears = matches!(
            self.refusal.as_ref().map(|r| r.code),
            Some(RefusalCode::UnsupportedFormat)
        );
        self.format = format;
        if clears {
            self.refusal = None;
        }
        self
    }

    /// Whether this descriptor may write at all.
    #[must_use]
    pub fn writable(&self) -> bool {
        self.refusal.is_none() && !self.path.is_empty()
    }

    /// Whether this client accepts `transport`.
    #[must_use]
    pub fn accepts(&self, transport: Transport) -> bool {
        self.transports.contains(&transport)
    }

    /// The file this scope targets.
    ///
    /// `Scope::User` is [`Descriptor::path`]. `Scope::Project` joins the
    /// entry's `project_path` to the project root; an entry with no project
    /// path yields `None`, because "user-global only" is a fact about the
    /// client and must not be turned into a write to the user-global file by
    /// accident.
    #[must_use]
    pub fn target(&self, scope: &Scope) -> Option<String> {
        match scope {
            Scope::User if !self.path.is_empty() => Some(self.path.clone()),
            Scope::User => None,
            Scope::Project { root, .. } => {
                if self.project_path.trim().is_empty() {
                    None
                } else {
                    Some(join_relative(root, &self.project_path))
                }
            }
        }
    }

    /// Whether this scope may be written, and why not when it may not.
    ///
    /// This is the gate the test *"a project-scope file is only written when
    /// the folder is trusted"* bites on.
    #[must_use]
    pub fn can_write(&self, scope: &Scope) -> Result<String, Refusal> {
        if let Some(refusal) = &self.refusal {
            return Err(refusal.clone());
        }
        let path = match self.target(scope) {
            Some(path) => path,
            None => {
                return Err(Refusal::new(
                    RefusalCode::NoPathOnPlatform,
                    match scope {
                        Scope::User => format!(
                            "{} carries no user-global config path on this platform",
                            self.name
                        ),
                        Scope::Project { .. } => format!(
                            "{} has no project-scoped config file; it is user-global only",
                            self.name
                        ),
                    },
                ));
            }
        };
        match scope {
            Scope::User => Ok(path),
            Scope::Project { trusted, .. } => match self.project_trust {
                ProjectTrust::Required if !*trusted => Err(Refusal::new(
                    RefusalCode::UntrustedProject,
                    format!(
                        "{}'s project file {path} was not written: the folder is not marked trusted, and {} refuses a project config it has not trusted",
                        self.name, self.name
                    ),
                )),
                _ => Ok(path),
            },
        }
    }
}

/// The entry's config path column for `platform`.
fn platform_path(entry: &omega_settings::settings::SoftwareTarget, platform: Platform) -> &str {
    match platform {
        Platform::Linux => &entry.config_path_linux,
        Platform::Darwin => &entry.config_path_darwin,
        Platform::Windows => &entry.config_path_windows,
        // A fourth platform reads no column rather than silently borrowing
        // the Linux one (rule 54).
        Platform::Other => "",
    }
}

/// The platforms whose config-path column the entry leaves empty, named so a
/// refusal can say *which* research gap it is (rule 43) instead of gesturing
/// at one. Empty means every column carries a path.
fn missing_path_platforms(entry: &omega_settings::settings::SoftwareTarget) -> Vec<&'static str> {
    [
        ("linux", &entry.config_path_linux),
        ("darwin", &entry.config_path_darwin),
        ("windows", &entry.config_path_windows),
    ]
    .into_iter()
    .filter(|(_, path)| path.trim().is_empty())
    .map(|(platform, _)| platform)
    .collect()
}

/// Expands `~`, `%USERPROFILE%`, `%APPDATA%` and `%LOCALAPPDATA%` against
/// `home`.
///
/// The inventory never carries an absolute path from a developer's machine
/// (rule 26), so the expansion is part of the descriptor rather than of each
/// writer. `None` means no home is known, which is a refusal, not an empty
/// path: writing to `~/.codex/config.toml` literally would create a folder
/// named `~` in the working directory.
#[must_use]
pub fn expand_path(path: &str, home: &str) -> Option<String> {
    let path = path.trim();
    if path.is_empty() {
        return Some(String::new());
    }
    let home = home.trim();
    if home.is_empty() {
        return None;
    }
    let home = home.trim_end_matches(['/', '\\']);

    if let Some(rest) = path.strip_prefix('~') {
        // A leading `~user` is not supported and must not be silently
        // swallowed into the operator's own home.
        return Some(join_with_entry_separator(home, rest));
    }
    for (variable, suffix) in [
        ("%USERPROFILE%", ""),
        ("%APPDATA%", "AppData/Roaming"),
        ("%LOCALAPPDATA%", "AppData/Local"),
    ] {
        if starts_with_fold(path, variable) {
            let rest = &path[variable.len()..];
            let base = match suffix {
                "" => home.to_string(),
                other => join_with_entry_separator(home, other),
            };
            return Some(join_with_entry_separator(&base, rest));
        }
    }
    Some(path.to_string())
}

/// The slugs whose client documents `XDG_CONFIG_HOME` as relocating its
/// config base, so a `~/.config` (or `%USERPROFILE%\.config`) column on their
/// inventory row expands under `$XDG_CONFIG_HOME` when the variable is set.
/// Each entry is cited from `rust/docs/software/<slug>/behaviours.md`:
///
/// - **crush** — `home.Config()` is `$XDG_CONFIG_HOME` or `~/.config`
///   (`internal/home/home.go:47-52`); the port's own `paths::crush_rc_path`
///   honours it, and the writer half and the inventory half must agree.
/// - **zed** — the user settings are `$XDG_CONFIG_HOME/zed/settings.json`
///   (Zed's `config_dir()`); `paths::zed_settings_path` honours it too.
/// - **kilo-code** — `Global.Path.config` = `path.join(xdgConfig, "kilo")`.
///
/// The set is closed on documentary evidence: goose documents that it does
/// NOT read `XDG_CONFIG_HOME` at all ("XDG is not used", goose's
/// behaviours.md), so its row keeps the literal base even when the variable
/// is set — and a row whose client has no established XDG support (amp,
/// chatbox) keeps its researched literal rather than guessing.
const XDG_RELOCATABLE: &[&str] = &["crush", "kilo-code", "zed"];

/// The operator's `XDG_CONFIG_HOME`, trimmed, empty when unset.
///
/// Read from the live environment the way `paths::crush_rc_path` and the
/// other per-client resolvers read theirs; the fixture suite redirects it
/// under its global env lock.
fn xdg_config_home() -> String {
    std::env::var("XDG_CONFIG_HOME")
        .map(|value| value.trim().to_string())
        .unwrap_or_default()
}

/// Strips a leading `~/.config` or `%USERPROFILE%\.config` from an inventory
/// row's raw path, returning what is left (with its leading separator) when
/// the row names the relocatable config base, and `None` otherwise. `.config`
/// must be the whole component — `~/.configd` is not the XDG base.
fn strip_config_base(path: &str) -> Option<&str> {
    let rest = if let Some(rest) = path.strip_prefix('~') {
        rest
    } else if starts_with_fold(path, "%USERPROFILE%") {
        &path["%USERPROFILE%".len()..]
    } else {
        return None;
    };
    let (_, rest) = split_leading_separator(rest);
    let rest = rest.strip_prefix(".config")?;
    match rest.chars().next() {
        None | Some('/') | Some('\\') => Some(rest),
        _ => None,
    }
}

/// [`expand_path`] with the inventory's XDG arm: a row whose client documents
/// `XDG_CONFIG_HOME` ([`XDG_RELOCATABLE`]) resolves its `~/.config` base under
/// the variable when set — the way the client itself does and the way the
/// per-client resolvers in `omega_settings::paths` already do. Every other
/// row keeps the literal `~/.config` expansion, goose's included.
fn expand_row_path(raw_path: &str, home: &str, slug: &str, xdg: &str) -> Option<String> {
    let xdg = xdg.trim();
    if !xdg.is_empty() && XDG_RELOCATABLE.iter().any(|s| *s == slug) {
        if let Some(rest) = strip_config_base(raw_path) {
            return Some(join_with_entry_separator(xdg, rest));
        }
    }
    expand_path(raw_path, home)
}

/// Splits a path remainder into its leading separator and what is left of it.
///
/// The separator is whatever the entry itself spells, so a Windows entry stays
/// Windows-shaped and a POSIX entry stays POSIX-shaped instead of one
/// silently rewriting the other.
fn split_leading_separator(rest: &str) -> (Option<char>, &str) {
    let mut chars = rest.chars();
    match chars.next() {
        Some('/') => (Some('/'), &rest[1..]),
        Some('\\') => (Some('\\'), &rest[1..]),
        _ => (None, rest),
    }
}

/// Joins `base` and `rest` with the separator `rest` spells, defaulting to `/`
/// when it spells none.
fn join_with_entry_separator(base: &str, rest: &str) -> String {
    let (sep, rest) = split_leading_separator(rest);
    let rest = rest.trim_start_matches(['/', '\\']);
    let base = base.trim_end_matches(['/', '\\']);
    if base.is_empty() {
        return rest.to_string();
    }
    if rest.is_empty() {
        return base.to_string();
    }
    format!("{base}{}{rest}", sep.unwrap_or('/'))
}

/// Joins a project root to a project-relative config path.
fn join_relative(root: &str, relative: &str) -> String {
    let root = root.trim_end_matches(['/', '\\']);
    let relative = relative.trim_start_matches(['/', '\\']);
    if root.is_empty() {
        return relative.to_string();
    }
    let sep = if root.contains('\\') { '\\' } else { '/' };
    format!("{root}{sep}{relative}")
}

/// ASCII case folding plus `-`/`_`/space insensitivity, for the `name`-or-
/// `slug` lookup fallback.
fn fold(value: &str) -> String {
    value
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | ' ' | '.'))
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Case-insensitive prefix test.
fn starts_with_fold(value: &str, prefix: &str) -> bool {
    value.len() >= prefix.len() && value[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// A provider the caller wants a client configured with.
///
/// The writers do not decide *which* providers to send — that is
/// [`crate::clients`]' job — they render whatever they are given. `extra`
/// carries the keys a client's own schema names that the shared shape does
/// not, so "any kind of settings" does not need a new struct per client.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProviderSpec {
    /// The provider's id as it lands in the client's config.
    pub name: String,
    /// The endpoint the client talks to.
    pub base_url: String,
    /// A literal API key. `None` means the client reads it from its own
    /// environment variable, which is what Codex's schema requires
    /// (`bearer_token_env_var` only — an inline token there is refused).
    pub api_key: Option<String>,
    /// The environment variable the key is read from.
    pub api_key_var: Option<String>,
    /// The models this provider serves.
    pub models: Vec<ModelSpec>,
    /// Every other key the client's schema accepts, verbatim.
    pub extra: Vec<(String, Value)>,
}

/// A model the caller wants a client to know about.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelSpec {
    /// The model id.
    pub name: String,
    /// The context window, when the client's schema names one.
    pub context_window: Option<i64>,
    /// The output cap, when the client's schema names one.
    pub max_output_tokens: Option<i64>,
    /// Every other key the client's schema accepts, verbatim.
    pub extra: Vec<(String, Value)>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use omega_settings::settings::SoftwareTarget;

    fn entry(slug: &str, format: &str, path: &str, mcp_key: &str) -> SoftwareTarget {
        SoftwareTarget {
            slug: slug.to_string(),
            name: slug.to_string(),
            enabled: true,
            config_path_linux: path.to_string(),
            config_path_darwin: path.to_string(),
            config_path_windows: path.to_string(),
            format: format.to_string(),
            mcp_key: mcp_key.to_string(),
            mcp_verdict: "FILE".to_string(),
            file_installable: true,
            transports: vec!["stdio".to_string(), "streamable_http".to_string()],
            project_path: String::new(),
            only_if_installed: false,
            rotation: "bridge".to_string(),
            notes: String::new(),
        }
    }

    #[test]
    fn the_platform_column_is_selected_not_borrowed() {
        let mut e = entry("x", "json", "~/.config/x/config.json", "mcpServers");
        e.config_path_windows = "%USERPROFILE%\\.config\\x\\config.json".to_string();
        e.config_path_darwin = String::new();

        let linux = Descriptor::resolve(&e, "/home/op", Platform::Linux);
        assert_eq!(linux.path, "/home/op/.config/x/config.json");
        assert!(linux.refusal.is_none());

        let windows = Descriptor::resolve(&e, "/Users/op", Platform::Windows);
        assert_eq!(windows.path, "/Users/op\\.config\\x\\config.json");

        // An empty Darwin column refuses instead of reading the Linux one.
        let darwin = Descriptor::resolve(&e, "/Users/op", Platform::Darwin);
        assert_eq!(
            darwin.refusal.map(|r| r.code),
            Some(RefusalCode::NoPathOnPlatform)
        );
        assert!(darwin.path.is_empty());

        // A fourth platform reads no column at all.
        let other = Descriptor::resolve(&e, "/home/op", Platform::Other);
        assert_eq!(
            other.refusal.map(|r| r.code),
            Some(RefusalCode::NoPathOnPlatform)
        );
    }

    #[test]
    fn a_disabled_entry_refuses_and_a_missing_home_refuses() {
        let mut e = entry("x", "json", "~/.config/x/config.json", "mcpServers");
        e.enabled = false;
        let disabled = Descriptor::resolve(&e, "/home/op", Platform::Linux);
        assert_eq!(
            disabled.refusal.map(|r| r.code),
            Some(RefusalCode::Disabled)
        );
        assert!(
            disabled.path.is_empty(),
            "a refusal carries no path to guess at"
        );

        let no_home = Descriptor::resolve(
            &entry("x", "json", "~/.config/x/config.json", "mcpServers"),
            "",
            Platform::Linux,
        );
        assert_eq!(
            no_home.refusal.map(|r| r.code),
            Some(RefusalCode::UnresolvablePath)
        );
    }

    /// Rule 43 on the disabled refusal. `enabled` is the conjunction of a
    /// config path on every platform AND a FILE/CLI verdict, so the reason
    /// names the condition that actually failed: a client whose verdict
    /// leaves the tool no MCP registration to write is not told "the research
    /// did not establish its config path" when the research did establish one.
    #[test]
    fn a_disabled_entry_names_the_condition_that_failed() {
        // The verdict is the cause: an established path, no MCP surface.
        let mut e = entry(
            "llm-vscode",
            "json",
            "~/.config/Code/User/settings.json",
            "",
        );
        e.mcp_verdict = "NONE".to_string();
        e.enabled = false;
        let d = Descriptor::resolve(&e, "/home/op", Platform::Linux);
        let reason = d
            .refusal
            .as_ref()
            .map(|r| r.reason.clone())
            .unwrap_or_default();
        assert!(
            reason.contains("~/.config/Code/User/settings.json"),
            "{reason}"
        );
        assert!(reason.contains("there is no MCP registration"), "{reason}");
        assert!(reason.contains("verdict NONE"), "{reason}");
        assert!(reason.contains("rule 40"), "{reason}");
        assert!(reason.contains("PLUGIN-MCP-SURFACE.md"), "{reason}");
        assert!(
            !reason.contains("the research did not establish"),
            "{reason}"
        );

        // The path is the cause, and the message names which column is empty.
        let mut e = entry("trae", "json", "~/.trae/mcp.json", "mcpServers");
        e.config_path_darwin = String::new();
        e.enabled = false;
        let d = Descriptor::resolve(&e, "/home/op", Platform::Linux);
        let reason = d
            .refusal
            .as_ref()
            .map(|r| r.reason.clone())
            .unwrap_or_default();
        assert!(
            reason.contains("the research did not establish its config path on darwin"),
            "{reason}"
        );
        assert!(!reason.contains("on linux"), "{reason}");
        assert!(reason.contains("verdict FILE"), "{reason}");
        assert!(reason.contains("PLUGIN-MCP-SURFACE.md"), "{reason}");

        // Every column carries a path and the verdict is writable, yet the
        // entry ships disabled: the entry's own switch is the reason.
        let mut e = entry("switched-off", "json", "~/.x/config.json", "mcpServers");
        e.enabled = false;
        let d = Descriptor::resolve(&e, "/home/op", Platform::Linux);
        let reason = d
            .refusal
            .as_ref()
            .map(|r| r.reason.clone())
            .unwrap_or_default();
        assert!(
            reason.contains("ships disabled by its own entry"),
            "{reason}"
        );
        assert!(reason.contains("verdict FILE"), "{reason}");
        assert!(
            !reason.contains("the research did not establish"),
            "{reason}"
        );
    }

    #[test]
    fn an_unimplemented_format_refuses_with_the_spelling() {
        for format in ["lua", "env", "sqlite", "app-store", ""] {
            let d = Descriptor::resolve(
                &entry("x", format, "~/.x", "mcpServers"),
                "/h",
                Platform::Linux,
            );
            assert_eq!(
                d.refusal.map(|r| r.code),
                Some(RefusalCode::UnsupportedFormat),
                "{format}"
            );
        }
        // The four the inventory names, plus shell rc, are mergeable.
        for (format, expected) in [
            ("json", ConfigFormat::Json),
            ("jsonc", ConfigFormat::Jsonc),
            ("yaml", ConfigFormat::Yaml),
            ("toml", ConfigFormat::Toml),
            ("shellrc", ConfigFormat::ShellRc),
        ] {
            let d = Descriptor::resolve(
                &entry("x", format, "~/.x", "mcpServers"),
                "/h",
                Platform::Linux,
            );
            assert_eq!(d.format, expected, "{format}");
            assert!(d.refusal.is_none(), "{format}");
        }
    }

    #[test]
    fn a_slug_the_inventory_does_not_carry_refuses() {
        let inventory = vec![entry(
            "claude-code",
            "json",
            "~/.claude/settings.json",
            "mcpServers",
        )];

        let known = Descriptor::lookup(&inventory, "claude-code", "/home/op", Platform::Linux);
        assert!(known.writable());

        // By display name, case and separator insensitively.
        let by_name = Descriptor::lookup(&inventory, "Claude Code", "/home/op", Platform::Linux);
        assert_eq!(by_name.slug, "claude-code");

        let unknown = Descriptor::lookup(
            &inventory,
            "totally-new-editor",
            "/home/op",
            Platform::Linux,
        );
        assert!(!unknown.writable());
        assert_eq!(
            unknown.refusal.as_ref().map(|r| r.code),
            Some(RefusalCode::NotInInventory)
        );
        assert!(unknown.path.is_empty());
        assert!(
            unknown
                .refusal
                .unwrap()
                .reason
                .contains("totally-new-editor")
        );

        let blank = Descriptor::lookup(&inventory, "  ", "/home/op", Platform::Linux);
        assert_eq!(
            blank.refusal.map(|r| r.code),
            Some(RefusalCode::NotInInventory)
        );
    }

    #[test]
    fn the_environment_variables_the_inventory_spells_are_expanded() {
        assert_eq!(
            expand_path("~/.codex/config.toml", "/home/op").as_deref(),
            Some("/home/op/.codex/config.toml")
        );
        assert_eq!(
            expand_path("%USERPROFILE%\\.codex\\config.toml", "/home/op").as_deref(),
            Some("/home/op\\.codex\\config.toml")
        );
        assert_eq!(
            expand_path("%APPDATA%/Code/User/settings.json", "/home/op").as_deref(),
            Some("/home/op/AppData/Roaming/Code/User/settings.json")
        );
        assert_eq!(
            expand_path("%LOCALAPPDATA%/Jan/jan.json", "/home/op").as_deref(),
            Some("/home/op/AppData/Local/Jan/jan.json")
        );
        // An absolute path passes through untouched.
        assert_eq!(
            expand_path("/etc/omega/x.json", "/home/op").as_deref(),
            Some("/etc/omega/x.json")
        );
        // No home is a refusal, never a literal `~` in the working directory.
        assert_eq!(expand_path("~/.codex/config.toml", ""), None);
    }

    #[test]
    fn the_inventory_rows_whose_client_documents_xdg_honour_it() {
        // crush: `home.Config()` = `$XDG_CONFIG_HOME` or `~/.config`
        // (crush/behaviours.md). The writer half (`paths::crush_rc_path`)
        // honours the variable, so the inventory half must agree with it.
        assert_eq!(
            expand_row_path("~/.config/crush/crushrc", "/home/op", "crush", "/xdg/config")
                .as_deref(),
            Some("/xdg/config/crush/crushrc")
        );
        // Unset (or blank): the researched literal stands.
        assert_eq!(
            expand_row_path("~/.config/crush/crushrc", "/home/op", "crush", "").as_deref(),
            Some("/home/op/.config/crush/crushrc")
        );
        assert_eq!(
            expand_row_path("~/.config/crush/crushrc", "/home/op", "crush", "   ").as_deref(),
            Some("/home/op/.config/crush/crushrc")
        );
        // zed and kilo-code carry the same documentary evidence.
        assert_eq!(
            expand_row_path("~/.config/zed/settings.json", "/home/op", "zed", "/xdg/config")
                .as_deref(),
            Some("/xdg/config/zed/settings.json")
        );
        assert_eq!(
            expand_row_path("~/.config/kilo/kilo.jsonc", "/home/op", "kilo-code", "/xdg/config")
                .as_deref(),
            Some("/xdg/config/kilo/kilo.jsonc")
        );
        // The Windows column keeps the entry's own separator.
        assert_eq!(
            expand_row_path(
                "%USERPROFILE%\\.config\\crush\\crushrc",
                "/home/op",
                "crush",
                "C:\\xdg"
            )
            .as_deref(),
            Some("C:\\xdg\\crush\\crushrc")
        );
        // goose documents that it does NOT read XDG ("XDG is not used"), so
        // its row keeps the literal base even with the variable set.
        assert_eq!(
            expand_row_path(
                "~/.config/goose/config.yaml",
                "/home/op",
                "goose",
                "/xdg/config"
            )
            .as_deref(),
            Some("/home/op/.config/goose/config.yaml")
        );
        // A row whose client has no established XDG support keeps its
        // literal too (amp, chatbox).
        assert_eq!(
            expand_row_path("~/.config/amp/settings.json", "/home/op", "amp", "/xdg/config")
                .as_deref(),
            Some("/home/op/.config/amp/settings.json")
        );
        // `.config` must be the whole component: `~/.configd` is not the base.
        assert_eq!(
            expand_row_path("~/.configd/thing.json", "/home/op", "crush", "/xdg/config")
                .as_deref(),
            Some("/home/op/.configd/thing.json")
        );
        // A row that does not name the config base at all is untouched.
        assert_eq!(
            expand_row_path("~/.codex/config.toml", "/home/op", "crush", "/xdg/config")
                .as_deref(),
            Some("/home/op/.codex/config.toml")
        );
    }

    #[test]
    fn a_project_file_is_only_written_when_the_folder_is_trusted() {
        let mut e = entry(
            "claude-code",
            "json",
            "~/.claude/settings.json",
            "mcpServers",
        );
        e.project_path = ".mcp.json".to_string();
        let d = Descriptor::resolve(&e, "/home/op", Platform::Linux);

        let untrusted = Scope::Project {
            root: "/work/repo".to_string(),
            trusted: false,
        };
        let refusal = d.can_write(&untrusted).unwrap_err();
        assert_eq!(refusal.code, RefusalCode::UntrustedProject);
        assert!(refusal.reason.contains("/work/repo/.mcp.json"));

        let trusted = Scope::Project {
            root: "/work/repo".to_string(),
            trusted: true,
        };
        assert_eq!(d.can_write(&trusted).unwrap(), "/work/repo/.mcp.json");

        // A client with no project path is not quietly redirected to its
        // user-global file.
        let global_only = Descriptor::resolve(
            &entry(
                "cline",
                "json",
                "~/.cline/cline_mcp_settings.json",
                "mcpServers",
            ),
            "/home/op",
            Platform::Linux,
        );
        let refusal = global_only.can_write(&trusted).unwrap_err();
        assert_eq!(refusal.code, RefusalCode::NoPathOnPlatform);
        assert!(global_only.can_write(&Scope::User).is_ok());
    }

    #[test]
    fn transports_are_read_from_the_entry_and_gated_per_client() {
        let mut e = entry("goose", "yaml", "~/.config/goose/config.yaml", "extensions");
        e.transports = vec!["stdio".to_string(), "streamable_http".to_string()];
        let d = Descriptor::resolve(&e, "/home/op", Platform::Linux);
        assert!(d.accepts(Transport::Stdio));
        assert!(d.accepts(Transport::StreamableHttp));
        assert!(!d.accepts(Transport::Sse), "goose documents no SSE arm");
        assert_eq!(d.mcp_key, "extensions");
        assert_eq!(d.format, ConfigFormat::Yaml);
    }
}
