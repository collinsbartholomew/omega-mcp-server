//! warp.rs — Warp: an account-gated terminal whose four documents split cleanly
//! down the two-vocabulary line, and whose config surface is the channel-suffixed
//! app tree plus one cross-platform carve-out.
//!
//! ## What Warp is, and why that decides the shape of this record
//!
//! Warp is a closed product whose official documentation (docs.warp.dev, read
//! 2026-12-13) is the record; its client is open source under AGPL-3.0 at
//! github.com/warpdotdev/warp. It is **account-gated**: MCP servers "start once
//! logged in", `/usage` reports the "account/workspace plan, balances, billing
//! links", and the `oz` CLI prints `You are not logged in.` and exits when a
//! command needs auth (`warp/behaviours.md:43,47`, `warp/status-codes.md`). So
//! this file names both halves of the table the operator's standing distinction
//! draws, and never lets one wear the other's clothes:
//!
//! | vocabulary | here | reported as |
//! | --- | --- | --- |
//! | **Provider** (status codes, account) | the Warp session itself; a BYOK key that Warp rejects or rate-limits; the plan's Codebase Context file/codebase quotas; a model the plan or team gates; Warp inference credit consumed by fallback | the account: `/api-keys`, `/usage`, `/model`, `oz login`, the workspace's team-managed keys. Never a restart, never a reinstall, never a reparse of `settings.toml`. |
//! | **Software** (runtime) | a `settings.toml` that will not parse; an invalid value silently replaced by a default; a failed MCP row; a project MCP file the CLI cannot see; a channel-suffixed directory; a denylist entry that blocks a command | the client: the file, `/mcp`, `/theme`, the agent-profile settings, `brew upgrade --cask warp-agent-cli`. Never phrased as though the operator needed to change a plan. |
//!
//! The two families that look identical to a reader — "the request halted" from
//! an invalid BYOK key and "indexing failed" from an unreadable `.git` — have
//! opposite remedies, so the split is a field on every row of [`WARP_BLOCKS`]
//! and this module's tests enforce it.
//!
//! ## The artifacts, and why there are six
//!
//! Five files and one store, all documented:
//!
//! 1. the **app** `settings.toml` — macOS `~/.warp/settings.toml`, Windows
//!    `%LOCALAPPDATA%\warp\Warp\config\settings.toml`, Linux
//!    `${XDG_CONFIG_HOME:-~/.config}/warp-terminal/settings.toml`
//!    (`warp/behaviours.md:15`), [`Shape::Toml`] because that is what it is;
//! 2. the **CLI** `settings.toml` — a *separate* file, "CLI and app settings
//!    are independent; CLI settings are local-only, never cloud-synced"
//!    (`warp/behaviours.md:20`);
//! 3. the **app's** `~/.warp/.mcp.json`, in the home directory on every
//!    platform ("MCP config and skills paths are channel-independent",
//!    `:17`) — the cross-platform carve-out;
//! 4. the **CLI's** `~/.warp_cli/.mcp.json`, the only MCP surface the CLI reads
//!    (`:43`);
//! 5. `~/.warp/custom_model_routers/` — YAML routers that "appear in the
//!    `/model` picker; a router resolves each prompt to a model, then the
//!    user's keys apply" (`:30`);
//! 6. **Warp's own credential store** — BYOK keys live in "the device's secure
//!    storage", "CLI and app store keys separately", and Warp "does not retain
//!    personal keys on its servers" (`:25`). No path is published on any
//!    platform, so the artifact carries none: an unpublished location is not a
//!    target, which is [`runner::repair`]'s empty-path skip and amp's own
//!    precedent for a `Shape::KeychainEntry` row.
//!
//! ## What this adapter refuses to declare, and why
//!
//! Nine of the fourteen classes have no reachable evidence here, and declaring
//! them would be a claim the tool cannot honour (rule 51 cuts both ways: a
//! status the surface cannot reach is an unfinished requirement, so the
//! requirement is met by *naming* it, not by inventing a detector):
//!
//! - no `Backups`: Warp documents no backup, quarantine or rotation of its own
//!   on any surface, so `CONFIG-CORRUPT`'s restore verb has no source and the
//!   class reports manual — the `roo_code` precedent, not claude-code's.
//! - no `schema`: the settings schema is a bundled skill plus "a schema of
//!   every available setting" (`:22`), with no published version marker, no
//!   migration marker and no legacy-key list, so `SCHEMA-DRIFT` has nothing to
//!   read and is not declared. `~/.agents/AGENTS.md`-style rules and the
//!   `/modify-settings` skill are documented as *editable by the agent*, which
//!   is exactly the surface this class would want to police and cannot.
//! - no `retention_days`: the conversation store is named only through
//!   `/conversations` and the exit-time resume hint (`:53`), with no path and
//!   no window, so `STATE-LOSS` is a name, not a detector.
//! - no `Shape::Sqlite`: no local database is documented on any platform, so
//!   `SESSION-DB-CORRUPT` has nothing to sweep.
//! - no `trust_fingerprint_key`: MCP approval state lives in the client's own
//!   saved credentials ("credentials and OAuth state are never copied",
//!   `:44`), with no path, so `TRUST-APPROVAL-LOSS` is named in
//!   [`WARP_BLOCKS`] and never declared.
//! - no `lock_name`: no lock is documented.
//! - no `env_rows`: Warp's variables are process environment
//!   (`WARP_API_KEY`, `WARP_TUI_DISABLE_AUTOUPDATE`) and today's
//!   `ENV-CONFIG-INVALID` detector reads a `.env` file, so declaring rows would
//!   be data nothing reads — the same refusal amp makes.
//! - no `PROVIDER-ENDPOINT-DEAD`: the router YAML is the only place a Warp
//!   config names another provider, and `classify`'s base-URL arm reads a JSON
//!   document, so a YAML router is invisible to it. Naming the gap is the
//!   honest answer; guessing a path into a `base_url` search is not.
//!
//! `PATH-RELOCATED` **is** declared, and it is the one class this client
//! exhibits that most of the others cannot: `XDG_CONFIG_HOME` is documented as
//! the Linux root for `${XDG_CONFIG_HOME:-~/.config}/warp-terminal/settings.toml`
//! (`:15`), and on Windows `%LOCALAPPDATA%` does the same work. A channel
//! suffix (`~/.warp-preview/`, `~/.warp-oss/`) moves the tree with no variable
//! at all, which is the row [`WARP_BLOCKS`] carries and no detector can see.
//!
//! ## Everything else the four documents establish, and the decision each gets
//!
//! Enumerated rather than dropped, because "there are more" is the operator's
//! standing instruction. Each row of [`WARP_BLOCKS`] is one of these with its
//! exact action and destination; the ones that clear themselves say
//! `hard: false` so the tool does not bench or alarm them.

use crate::recovery::adapters::{Adapter, Artifact, Shape, home_path};
use crate::recovery::registry::FailureClass;

/// Warp — six artifacts, two of them report-only by shape, and a hard-block
/// table that spans both vocabularies.
///
/// The record is deliberately small and every path is on-disk truth: the tool
/// resolves a channel-suffixed or carve-out path per platform rather than
/// assuming the operator runs Stable on macOS, and the two `Shape::Toml`
/// artifacts bound the verb ceiling exactly as the design's section 2 says —
/// a `Toml` artifact is one the registry cannot parse, so `runner::is_whole`
/// answers "nothing to repair by parsing" for it and `detect_config_corrupt`'s
/// `Shape::Json` gate never fires. That is a real shape statement, not a gap
/// filled by a guess: the two TOML files are reported with the client's own
/// behaviour ("If the file can't be parsed at all, the CLI starts with default
/// settings") and never written.
pub fn warp(home: &str) -> Adapter {
    // Stable is the channel this record resolves; the other channels are the
    // `warp_app_settings_path` parameter form, which a test drives so a
    // Preview install is provable rather than guessed at.
    let app = warp_app_settings_path_here(home, WarpChannel::Stable);
    let cli = warp_cli_settings_path_here(home);
    Adapter {
        slug: "warp",
        display: "Warp",
        artifacts: vec![
            Artifact {
                // `~/.warp/settings.toml` (macOS), `%LOCALAPPDATA%\warp\Warp\
                // config\settings.toml` (Windows), `${XDG_CONFIG_HOME:-~/.config}
                // /warp-terminal/settings.toml` (Linux). `Shape::Toml` is the
                // truthful declaration and it bounds the verb: the registry
                // cannot round-trip TOML today, so this artifact is *reported*
                // with the client's own documented behaviour and never written.
                // `XDG_CONFIG_HOME` relocates it, which is the `PATH-RELOCATED`
                // row below — the effective root is reported, never followed.
                id: "app-settings",
                path: app.clone(),
                shape: Shape::Toml,
                gate_installed: true,
                relocation_vars: &["XDG_CONFIG_HOME"],
                default_roots: &["~/.config/warp-terminal"],
                ..Artifact::bare()
            },
            Artifact {
                // `~/.warp_cli/settings.toml` (macOS), `~/.config/warp-terminal/
                // cli/settings.toml` (Linux), `%LOCALAPPDATA%\warp\Warp\config\
                // cli/settings.toml` (Windows). Independent of the app's file:
                // "CLI and app settings are independent; CLI settings are
                // local-only, never cloud-synced" (`:20`), so an app-side edit
                // never repairs this one and a CLI edit never syncs anywhere.
                // The CLI hot-reloads most values on save (`:21`), which is why
                // the parse behaviour below is a *silent* loss rather than a
                // stop: the operator's next save succeeds and the wrong file is
                // the one that changed.
                id: "cli-settings",
                path: cli,
                shape: Shape::Toml,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // `~/.warp/.mcp.json` — the home directory on **every**
                // platform, "shared by Stable and Preview" (`:17`). The one
                // surface whose location is channel-independent, which is
                // exactly why a channel-blind sweeper finds it and nothing
                // else. Same `mcpServers` map the CLI reads.
                id: "mcp-app",
                path: home_path(home, ".warp/.mcp.json"),
                shape: Shape::Json,
                gate_installed: true,
                mcp_entry_key: Some("mcpServers"),
                ..Artifact::bare()
            },
            Artifact {
                // `~/.warp_cli/.mcp.json` (macOS documented) — "The CLI reads
                // MCP servers **only** from its global config file …; project
                // -scoped MCP files are not detected" (`:43`). The other
                // platforms' path for this file is the CLI's own settings
                // directory and is not written down in the corpus, so this row
                // resolves the documented macOS form and the report names the
                // gap rather than a second guess.
                id: "mcp-cli",
                path: home_path(home, ".warp_cli/.mcp.json"),
                shape: Shape::Json,
                gate_installed: true,
                mcp_entry_key: Some("mcpServers"),
                ..Artifact::bare()
            },
            Artifact {
                // `~/.warp/custom_model_routers/` — YAML routers that "appear
                // in the `/model` picker; a router resolves each prompt to a
                // model, then the user's keys apply" (`:30`). `Shape::Yaml` is
                // the truthful declaration: Warp's own YAML, not the corpus's
                // JSON-by-default, and the registry does not round-trip it.
                // This is also the only place a Warp config names another
                // provider, which is why `PROVIDER-ENDPOINT-DEAD` stays
                // undeclared: `classify`'s base-URL arm reads a JSON document.
                id: "custom-model-routers",
                path: home_path(home, ".warp/custom_model_routers"),
                shape: Shape::Yaml,
                gate_installed: true,
                ..Artifact::bare()
            },
            Artifact {
                // BYOK keys for OpenAI, Anthropic and Google "are stored in the
                // device's secure storage; masked input; Warp does not retain
                // personal keys on its servers; CLI and app store keys
                // separately" (`:25`). No path is published on any platform —
                // macOS Keychain / Windows Credential Manager / Linux Secret
                // Service are the host's stores, not Warp's files — so the
                // path is empty and the row exists to make the class
                // *reachable as a name*: the recorded 401/403 arm of
                // `CREDENTIAL-INVALID` runs before any shape gate, and the
                // Warp account session (browser flow, `WARP_API_KEY`,
                // `--api-key`) is the other half of the same credential.
                id: "credentials",
                path: String::new(),
                shape: Shape::KeychainEntry,
                gate_installed: false,
                ..Artifact::bare()
            },
        ],
        self_heals: vec![FailureClass::PluginMcpBroken],
        degrades_silently: vec![
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::PathRelocated,
        ],
        fatal: vec![
            FailureClass::CredentialInvalid,
            FailureClass::ProviderQuotaExhausted,
        ],
        unresearched: false,
    }
}

/// The release channel, which "changes every path except the cross-platform
/// carve-out" (`warp/behaviours.md:16`).
///
/// Preview uses `~/.warp-preview/`, `WarpPreview`, or `warp-terminal-preview`;
/// other channels suffix too, and `~/.warp-oss/` is the documented example.
/// What the corpus does **not** record is the OSS channel's Windows and Linux
/// directory names, so [`WarpChannel::directory`] answers `None` there and the
/// path resolves to nothing. An unrecorded directory is not a licence to
/// guess one: rule 54 and the empty-path skip are the honest behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarpChannel {
    Stable,
    Preview,
    Oss,
}

impl WarpChannel {
    /// The channel's own directory segment on this platform, or `None` where
    /// the four documents record no name for it.
    fn directory(self, macos: bool) -> Option<&'static str> {
        if cfg!(windows) {
            match self {
                WarpChannel::Stable => Some("Warp"),
                WarpChannel::Preview => Some("WarpPreview"),
                WarpChannel::Oss => None,
            }
        } else if macos {
            match self {
                WarpChannel::Stable => Some(".warp"),
                WarpChannel::Preview => Some(".warp-preview"),
                WarpChannel::Oss => Some(".warp-oss"),
            }
        } else {
            match self {
                WarpChannel::Stable => Some("warp-terminal"),
                WarpChannel::Preview => Some("warp-terminal-preview"),
                WarpChannel::Oss => None,
            }
        }
    }
}

/// The app's `settings.toml`, per platform and per channel.
///
/// macOS `~/.warp/settings.toml`; Windows
/// `%LOCALAPPDATA%\warp\Warp\config\settings.toml`; Linux
/// `${XDG_CONFIG_HOME:-~/.config}/warp-terminal/settings.toml`
/// (`warp/behaviours.md:15`). The XDG default is resolved from the home the
/// caller already resolved, because the relocation itself is the
/// `PATH-RELOCATED` finding rather than a root this helper follows to write.
/// An empty home resolves to nothing, never to a relative path (rule 54).
pub fn warp_app_settings_path(home: &str, macos: bool, channel: WarpChannel) -> String {
    if home.is_empty() {
        return String::new();
    }
    let Some(directory) = channel.directory(macos) else {
        return String::new();
    };
    let separator = std::path::MAIN_SEPARATOR;
    if cfg!(windows) {
        format!(
            "{home}{separator}AppData{separator}Local{separator}warp{separator}{directory}\
             {separator}config{separator}settings.toml"
        )
    } else if macos {
        format!("{home}{separator}{directory}{separator}settings.toml")
    } else {
        format!("{home}{separator}.config{separator}{directory}{separator}settings.toml")
    }
}

/// The app settings path on the host this binary was built for.
pub fn warp_app_settings_path_here(home: &str, channel: WarpChannel) -> String {
    warp_app_settings_path(home, cfg!(target_os = "macos"), channel)
}

/// The CLI's own `settings.toml`, per platform — a **different** file from the
/// app's, "local-only, never cloud-synced" (`warp/behaviours.md:20`).
///
/// macOS `~/.warp_cli/settings.toml`; Linux
/// `~/.config/warp-terminal/cli/settings.toml`; Windows
/// `%LOCALAPPDATA%\warp\Warp\config\cli\settings.toml`. The corpus writes the
/// CLI rows without a channel suffix, so this helper takes none rather than
/// inventing one.
pub fn warp_cli_settings_path(home: &str, macos: bool) -> String {
    if home.is_empty() {
        return String::new();
    }
    let separator = std::path::MAIN_SEPARATOR;
    if cfg!(windows) {
        format!(
            "{home}{separator}AppData{separator}Local{separator}warp{separator}Warp\
             {separator}config{separator}cli{separator}settings.toml"
        )
    } else if macos {
        format!("{home}{separator}.warp_cli{separator}settings.toml")
    } else {
        format!(
            "{home}{separator}.config{separator}warp-terminal{separator}cli\
             {separator}settings.toml"
        )
    }
}

/// The CLI settings path on the host this binary was built for.
pub fn warp_cli_settings_path_here(home: &str) -> String {
    warp_cli_settings_path(home, cfg!(target_os = "macos"))
}
