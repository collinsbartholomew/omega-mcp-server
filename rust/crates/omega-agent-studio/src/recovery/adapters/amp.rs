//! adapters/amp.rs — Amp's declarative recovery record.
//!
//! Amp is the client that sits on both sides of the two-vocabulary line, which
//! is why this file is careful about which side it is on.
//!
//! - **Provider (status codes).** `amp` is account-gated and Amp *serves* an
//!   HTTP API of its own, `https://ampcode.com/api/v2`, whose whole status
//!   table is first-party and unusually complete (`amp/status-codes.md`: the
//!   OpenAPI 3.0 document's per-operation descriptions). The 402 that means out
//!   of credits, the 401 that means the personal access token is expired or
//!   revoked, the 403 that names a missing scope, the 500/502 that are
//!   retryable and the 429 that clears itself in a minute are all **provider**
//!   answers. They are named with their destination in [`HARD_BLOCKS`] and are
//!   never reported as a client crash — and the 429 is deliberately *not* a
//!   hard block, because benching an account for a per-minute counter is
//!   benching it for a wait.
//! - **Software (runtime blocks, crashes, errors).** A `settings.json` that
//!   will not parse, a workspace key Amp silently drops, an MCP server that
//!   never got approved, a `${VAR}` that never resolved, an `AMP_API_KEY` the
//!   CLI rejects, a Linux runner desktop that will not start. These are this
//!   record's own.
//!
//! **A software crash is never a provider status.** Amp documents no
//! parse-failure behaviour at all — "Neither the settings page nor the schema
//! documents what happens when `settings.json` is invalid JSON, or when a JSONC
//! comment is malformed, or when a setting has the wrong type"
//! (`amp/behaviours.md`) — so a corrupt settings file has no status code, no
//! documented recovery and no backup set. Reporting it as though the operator
//! needed to buy credits would be the two vocabularies mixed.
//!
//! ## What Amp is
//!
//! Account-gated, closed-source, proprietary, with no repository and no local
//! provider file: "Amp IS account-gated — no provider config file of the
//! Zed/Aider kind exists" (`amp/behaviours.md`). A provider is configured
//! through five channels, **four of which are not files**: personal Model
//! Routing connections, workspace connections, the Workspace Model Provider
//! Keys REST API, and `amp config model-providers` on the CLI. Only
//! `amp.mcpServers` is a local file surface. "No file, no env var: Amp has no
//! `settings.json` key and no environment variable for a provider key"
//! (`amp/behaviours.md`) — so this adapter has no credential **file** to
//! presence-check: the only store Amp documents is its own secret storage, whose
//! location is unpublished, which is why the fourth artifact carries no path and
//! why the `CREDENTIAL-INVALID` evidence can only be a recorded 401. The 100+
//! provider families' status tables are read by the provider half of the
//! registry, not by this file.
//!
//! ## The artifacts, and why there are only four
//!
//! `~/.config/amp/settings.json`, `~/.config/amp/settings.jsonc`, the admin's
//! `managed-settings.json`, and Amp's own secret storage — whose location is
//! unpublished, which is why that fourth artifact carries no path. The same
//! settings path resolves on all three
//! platforms — Linux `~/.config/amp/`, macOS `~/.config/amp/`, Windows
//! `%USERPROFILE%\.config\amp\` (`amp/README.md`, `omega-settings`' seed row:
//! `linux`, `darwin` and `windows` all name `~/.config/amp/settings.json`) — so
//! the separator logic is [`home_path`]'s and there is no `cfg(windows)` branch
//! here, exactly as `adapters::chatbox_config_path` documents.
//!
//! What is deliberately absent, and why: no `Backups` (Amp documents no backup,
//! quarantine or rotation of its own, so `CONFIG-CORRUPT`'s restore verb has no
//! source and the class reports manual); no `Shape::Sqlite` artifact (Amp keeps
//! threads, usage, tool lists and provider keys server-side and publishes no
//! local database — the one cache the docs mention, "the shared settings cache"
//! behind tool-list caching, has no published path, so `SESSION-DB-CORRUPT`
//! has nothing to sweep); no `lock_name` (no lock is documented); no
//! `relocation_vars` (no variable relocates Amp's tree — `--settings-file` is a
//! per-invocation flag, not an environment relocation); and no `env_rows`
//! (Amp's variables are process environment, and today's `ENV-CONFIG-INVALID`
//! detector reads a `.env` file, so declaring rows would be data nothing
//! reads).
//!
//! ## Every other documented condition, and the decision each one gets
//!
//! The four documents describe dozens of ways an Amp run goes wrong that are
//! neither a corrupt artifact nor a class the registry can detect, because
//! their evidence is a wire event, a clock, or an account setting the tool
//! never sees. Enumerated rather than dropped, because a condition that is
//! documented and unreachable is an unfinished requirement (rule 51) and
//! because the operator asked for all of them, not the famous ones.
//!
//! | Condition | Why no detector | What the surface says |
//! |---|---|---|
//! | exit `1` — "Amp cannot be reached", the agent stopped after its automatic retries, a tool call needs approval, or SIGINT/SIGTERM | four causes share one code and Amp publishes no stderr text | read the final `result` message: `is_error`, `error`, `permission_denials` |
//! | exit `0` from `-ox` or `--executor runner:<id>` means the thread started, not the work finished | no local artifact records it | poll the thread, or wait for `--stream-json`'s `result` |
//! | Amp exits only after stdin closes under `--stream-json-input` | a harness behaviour, not a file | close stdin; the `result` message is the only end signal |
//! | a queued message's `user` line appears when the turn starts, not when sent | output ordering ≠ send ordering | correlate on the `user` line |
//! | a background subagent (`mode:"async"`) still running when the process exits; a `failed`/`cancelled` subagent does not fail the parent | the record lives in `init.subagents` and on the server | read `init.subagents` and each `subagent_finished` status |
//! | an elicitation unanswered after 10 minutes, or on restart, is cancelled | a timer on the remote server | keep the run attended; subagents cannot wait |
//! | a tool result wrapped in `Promise.all`/`.then` loses `.raw()`; a server error carries the full MCP response on `error.response` | plugin code, not a config | check `error.response` before retrying a side-effecting call |
//! | tool-list caches older than a day are refetched in the background when a thread loads; OAuth servers cache per member and are never shared | a server-side cache | reload the thread |
//! | Copilot model discovery is cached for five minutes during inference, and `Check Access` verifies discovery rather than inference | a server-side cache | wait five minutes; `Check Access` is not proof a model answers |
//! | a Cloud Platform connection (Bedrock, Google Cloud Agent Platform, Foundry) serves no models until you choose some | an account setting | choose models in Model Routing |
//! | a Bedrock wildcard is skipped when Amp does not know the model ID; an exact selection errors if the ID is unknown | a server-side catalog | pin `model -> bedrock-model-or-inference-profile-id` |
//! | a model matching no mapping line is not served; the last matching line wins; a leading `-` excludes | a server-side mapping | add the line, or empty the mapping for the type's default |
//! | a mapping warning is nonblocking: the connection saves and the model can still fail at call time | a server-side warning | read the warning in the connection form or `show` |
//! | a model with no known token limits is invisible to the agent | a server-side catalog (models.dev or the endpoint's `/models`) | set Model Metadata Overrides — which run the model at medium effort with a general system prompt |
//! | a remote-MCP ID collision silently re-routes tools; renaming keeps the ID and changing it breaks `code_exec` imports | account-side state | rename one; workspace and project override personal, project beats workspace |
//! | `amp.tools.disable` does not apply to remote definitions | a per-surface scope rule | set the per-tool policy on the remote definition |
//! | `Ask First` blocks unattended threads and cannot be turned off for a tool whose `_meta` requires user interaction | a policy rule | run attended, or accept the tool cannot run in a subagent |
//! | "Too many available tools can reduce model performance" | a model-behaviour fact | skills-bundled MCP, fewer high-level tools, `amp.tools.disable` |
//! | a multiplayer thread calls remote tools with the thread owner's credentials; a per-server "Use in Multiplayer Threads" gates it | an account policy | turn the per-server setting off, or end multiplayer |
//! | workspace settings changes reach a client within about ten minutes or at the next start; `amp.tools.disable`/`enable` within about a minute | a propagation delay | restart, or wait |
//! | `AMP_API_KEY` "takes precedence over saved accounts until you unset it" | a process variable | `unset AMP_API_KEY` |
//! | switching accounts does not affect a running process; removing the active account selects none; `logout` leaves browser and native-app sessions signed in | account semantics | `amp account list` / `amp account switch`, then restart |
//! | a runner installs CLI updates and restarts into them at most once every 12 hours, keeping its flags | a background update | `amp.updates.mode` or `AMP_SKIP_UPDATE_CHECK=1` |
//! | the Linux runner desktop stops after four failures in five minutes and stays unavailable until the runner restarts | a runner counter | restart the runner |
//! | a runner serving no directories does not register with Amp; discovery serves at most 500 checkouts, main before linked worktrees | runner state | `amp runner dirs add`, `--discover-exclude` |
//! | a private repository can fail to clone in an orb, because routing applies only after the orb starts and runners proxy public addresses only | a network path | `--share-network` / `amp net route on` |
//! | Amp adds `Amp-Thread-ID` and `Co-authored-by` trailers, and refuses a hand-written trailer while the setting is off | a documented refusal | remove the hand-written trailer |
//! | a request carries `x-amp-thread-id`, replacing a configured header of the same name | a fixed header | use the documented `{{amp.user.email}}`, `{{amp.user.id}}`, `{{amp.thread.id}}` templates for attribution |
//! | an IP allowlist that omits Amp's egress IPs rejects every request, though the same key works from the operator's machine | Amp sends from its own servers | allow ampcode.com/docs/egress-ips |
//! | a provider that answers an invalid key with an HTTP 200 body containing an error | a provider quirk | read the body; `Check Access` reports it as a failure |
//! | an `ngrok` connection sends the ngrok catalog ID | a gateway form | pin a provider with `-> anthropic:claude-opus-5-5` |
//! | fallback is ordered, not health-based: a dead connection is tried first every time | a routing rule | `amp config model-providers set-priority <id> 0` |
//! | an orb reads none of the local settings files | an execution mode | skills `mcp.json`, committed workspace config, or remote definitions |
//! | execute mode is auto-enabled when stdout is redirected; `--fast` is an alias for `--features fast` | CLI semantics | none needed |
//! | thread usage is recorded only for threads created on or after 2026-12-08 and is `null` for older ones | an account-side record | read `GET /api/v2/threads/{threadID}/usage` |
//! | an Enterprise Amp fee can apply to tokens your connections serve | billing, not a failure | read each connection's Billing detail |
//! | 413 `File exceeds 1 MiB`, 422 `A repository path exceeds the matching work limit`, 400 `Invalid form, or audio the model rejected` | payload limits on the API the tool does not call | the API's own remedy: fetch another way, narrow the query, fix the payload |
//!
//! ## The workspace half this record cannot name
//!
//! Amp reads `.amp/settings.json(.jsonc)` in "the nearest `.amp/settings.json` /
//! `.jsonc`, searched upward from the current working directory to the
//! repository root, or the current directory outside a Git repository"
//! (`amp/behaviours.md`). That is a repo-scoped artifact, and the registry's
//! `Artifact.path` resolves against the home the tool already has, so
//! [`amp`] cannot carry it. [`workspace_settings_path`] and
//! [`workspace_artifact`] implement the documented search in full; the missing
//! piece is one field on the shared `Artifact` (see the handoff note), not a
//! gap in the search itself.

use crate::recovery::adapters::{Adapter, Artifact, SchemaFacts, Shape, home_path};
use crate::recovery::registry::FailureClass;
use crate::writers::descriptor::Platform;

/// Which vocabulary a [`HardBlock`] row belongs to.
///
/// The tag is load-bearing, not decoration: it is what keeps a provider status
/// from being reported as a client crash, and a client crash from being
/// reported as though the operator needed to change a provider account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmpSurface {
    /// Amp's own runtime: blocks, crashes, errors. The software vocabulary.
    Client,
    /// A status Amp's own API answers. The provider vocabulary; the remedy is
    /// on the account, and the client's own config is not the defect.
    Provider,
}

/// One documented condition that will not clear on its own, with the route out.
///
/// Rule 51: a status that is documented but not reachable from that surface is
/// an unfinished requirement, so every row names the exact action and the exact
/// destination. `evidence` cites the doc line, or says `undocumented` plainly
/// when the condition follows from what the docs establish without being one of
/// their rows — never a borrowed citation.
#[derive(Clone, Debug)]
pub struct HardBlock {
    pub surface: AmpSurface,
    pub condition: &'static str,
    pub action: &'static str,
    pub destination: &'static str,
    pub evidence: &'static str,
}

impl HardBlock {
    /// Whether the row's action ends with the no-change sentence the §4
    /// template requires, so a report never reads as a bare failure.
    pub fn says_the_tool_changed_nothing(&self) -> bool {
        self.action.contains("No configuration change was made")
            || self.action.contains("The tool did not touch it")
    }
}

/// The inventory slug this module serves.
pub const SLUG: &str = "amp";

/// How a report names the client.
pub const DISPLAY: &str = "Amp";

/// The JSON Schema Amp's own settings page references.
///
/// "`https://ampcode.com/cli-settings.schema.json`, referenced as
/// `{"$schema": "…", "amp.showCosts": true}`. Schema declares 22 `amp.*`
/// properties with defaults, `patternProperties {"^amp\\.": true}` and
/// `additionalProperties: false`" (`amp/behaviours.md`).
pub const SETTINGS_SCHEMA: &str = "https://ampcode.com/cli-settings.schema.json";

/// The keys Amp **ignores** in workspace settings, dropping rather than
/// rejecting them.
///
/// "`amp.url`, `amp.proxy`, `amp.runner.env.enabled`, `amp.dangerouslyAllowAll`,
/// `amp.mcpPermissions`, `amp.mcpTrustedServers`, `amp.workspaces` — 'anyone
/// who can change a repository could otherwise choose them for you'. … The six
/// forbidden keys are *ignored* in workspace settings rather than erroring. A
/// repo can set them with no visible effect" (`amp/behaviours.md`).
///
/// The row names **seven** keys and then calls them six; both lists are
/// transcribed here rather than reconciled, because the operative rule ("a repo
/// can set them with no visible effect") applies to every one of them. The
/// same doc's managed-settings row names a *different* and shorter set —
/// `amp.url`, `amp.proxy`, `amp.mcpServers`, `amp.workspaces`,
/// `amp.mcpTrustedServers` — so the two tables do not agree on which keys are
/// workspace-forbidden, and that disagreement is part of the finding.
///
/// These are `SCHEMA-DRIFT` evidence on the **workspace** artifact only: in the
/// user file the same keys are perfectly legal, so declaring them there would
/// manufacture a finding out of a valid configuration.
pub const WORKSPACE_IGNORED_KEYS: &[&str] = &[
    "amp.url",
    "amp.proxy",
    "amp.runner.env.enabled",
    "amp.dangerouslyAllowAll",
    "amp.mcpPermissions",
    "amp.mcpTrustedServers",
    "amp.workspaces",
];

/// The key Amp's MCP registration map lives under in a settings document.
///
/// The settings document's top level carries dotted `amp.*` keys — the schema
/// is "referenced as `{"$schema": "…", "amp.showCosts": true}`"
/// (`amp/behaviours.md`) — and `patternProperties {"^amp\\.": true}` with
/// `additionalProperties: false` is only satisfiable by that shape, so the
/// registration map is the top-level key `amp.mcpServers`.
///
/// The contradiction this record takes a side on: `writers/amp.rs` reads and
/// writes the nested `{"amp": {"mcpServers": …}}`, which the same schema would
/// reject (a bare `amp` key does not match `^amp\.`). The flat spelling is what
/// the schema and the behaviours doc support, so it is what this record
/// declares; the nested reading would need a dotted-path resolver in the
/// classifier and is reported as such.
pub const MCP_ENTRY_KEY: &str = "amp.mcpServers";

/// The prefix an accepted `AMP_API_KEY` carries.
///
/// "`AMP_API_KEY` holds an **Amp access token** (starts with `sgamp_`), not a
/// provider key" (`amp/behaviours.md`).
pub const TOKEN_PREFIX: &str = "sgamp_";

/// The words `AMP_DESKTOP_WLR_RENDERER` accepts.
///
/// "`AMP_DESKTOP_WLR_RENDERER` chooses a wlroots renderer (`gles2`, `vulkan`)
/// for the Linux virtual desktop; experimental, and a failure to start means
/// the desktop fails rather than falling back. Amp ignores `WLR_RENDERER` from
/// your session" (`amp/behaviours.md`).
pub const RENDERERS: &[&str] = &["gles2", "vulkan"];

/// Amp's settings schema facts: the version marker the client's own schema
/// page references, and the legacy keys the caller names.
///
/// There is no migration marker: Amp documents no one-time migration of its
/// settings file, and `amp.admin.compatibilityDate` (`YYYY-MM-DD`) is a
/// *managed-settings* migration aid the docs describe without saying it is
/// required, so `marker_required` is false and an absent marker is never a
/// finding.
fn settings_schema(legacy_keys: &'static [&'static str]) -> SchemaFacts {
    SchemaFacts {
        version_keys: &["$schema"],
        current_version: SETTINGS_SCHEMA,
        legacy_keys,
        migration_marker: None,
        marker_required: false,
    }
}

/// Amp: the two settings documents, the admin layer above them, and every
/// failure the corpus documents for this client.
///
/// Nothing self-heals. "No documented parse-failure behaviour"
/// (`amp/behaviours.md`) and no backup, quarantine or rotation anywhere in the
/// four documents, so `CONFIG-CORRUPT`'s restore verb has no source and the
/// class reports the route out instead (`SOFTWARE-REPAIR-SURFACE.md`: "No —
/// undocumented failure mode; the approval state is intentionally user-gated").
/// The research corpus records Amp in CONFIG-CORRUPT's *degrades* column, not
/// its fatal or self-healing one (`RECOVERY-REGISTRY-DESIGN.md`: "degrades:
/// copilot-cli, wave, gemini-cli, **amp**, droid, windsurf"), and this record
/// follows that rather than inventing a stop.
pub fn amp(home: &str) -> Adapter {
    Adapter {
        slug: SLUG,
        display: DISPLAY,
        artifacts: vec![
            Artifact {
                id: "settings",
                path: user_settings_path(home, false),
                shape: Shape::Json,
                gate_installed: true,
                schema: Some(settings_schema(&[])),
                // The registration map, whose per-server shape is closed:
                // local stdio `{command (required), args[], env{}}`, remote
                // `{url (required), headers{}, transport ∈ http|sse|http-first}`,
                // `additionalProperties: false` per server, `${VAR_NAME}`
                // interpolation anywhere in the block (`amp/behaviours.md`).
                mcp_entry_key: Some(MCP_ENTRY_KEY),
                ..Artifact::bare()
            },
            Artifact {
                // The same document with `.jsonc`: "User settings path | macOS
                // `~/.config/amp/settings.json` or `.jsonc`; Linux the same;
                // Windows `%USERPROFILE%\.config\amp\settings.json(.jsonc)`"
                // (`amp/behaviours.md`), and `omega-settings`' seed row records
                // `format: "jsonc"`. The declared shape is the truthful one, and
                // it bounds the verb: the registry cannot parse a `Shape::Jsonc`
                // artifact today (`runner::is_whole` answers "nothing to repair
                // by parsing" for it, and `classify::detect_config_corrupt`
                // requires `Shape::Json`), so this half of the documented path is
                // *named* and not yet validated. The truncated-tail and debris
                // arms of `PARTIAL-WRITE` still run over it, because they read
                // bytes rather than a shape. The fix is one arm in each of those
                // two matches and is in the handoff note.
                id: "settings-jsonc",
                path: user_settings_path(home, true),
                shape: Shape::Jsonc,
                gate_installed: true,
                schema: Some(settings_schema(&[])),
                mcp_entry_key: Some(MCP_ENTRY_KEY),
                ..Artifact::bare()
            },
            Artifact {
                // The admin layer above the user: "Local file: macOS
                // `/Library/Application Support/ampcode/managed-settings.json`,
                // Linux `/etc/ampcode/managed-settings.json`, Windows
                // `%ProgramData%\ampcode\managed-settings.json`"
                // (`amp/behaviours.md`). "Managed-settings validation — docs
                // instruct you to validate the managed file against the schema
                // *before distributing it* — implying Amp does not reject a bad
                // managed file for you. An invalid managed file's effect is
                // undocumented." The tool reads and reports it and never writes
                // it: it is an administrator's document, and a bad one's effect
                // is unknown.
                id: "managed-settings",
                path: managed_settings_path_here(),
                shape: Shape::Json,
                gate_installed: true,
                schema: Some(settings_schema(&[])),
                ..Artifact::bare()
            },
            Artifact {
                // Amp's own secret storage — where "tokens in Amp's secret
                // storage and auto-refreshed" live for a local MCP server's OAuth,
                // and where a runner's own OAuth tokens stay
                // (`amp/behaviours.md`). Amp publishes **no path** for it, so the
                // path is empty: an unpublished location is not a target, which is
                // exactly what `runner::repair`'s empty-path skip means, and the
                // same convention `msty`'s app-held artifacts use.
                //
                // The shape is what makes the class reachable at all. Amp's
                // credential is an account token with no local file ("Amp has no
                // settings.json key and no environment variable for a provider
                // key"), so the only evidence `CREDENTIAL-INVALID` can have here
                // is the recorded response the sweep already holds: a 401 that
                // names an expired, revoked or disabled personal access token.
                // That arm is gated on a secret-store shape, so declaring it is
                // the difference between a documented status the surface can name
                // and one it cannot (rule 51).
                id: "credentials",
                path: String::new(),
                shape: Shape::KeychainEntry,
                gate_installed: false,
                ..Artifact::bare()
            },
        ],
        // Nothing heals: no documented recovery, no backup, no quarantine.
        self_heals: vec![],
        // What Amp hides. A malformed settings file has no documented effect, so
        // the operator cannot tell whether Amp fell back or dropped the file; a
        // key the schema does not declare is validated by an editor only, and
        // the six/seven workspace keys are dropped rather than rejected; an MCP
        // registration whose `${VAR}` never resolved parses perfectly; an
        // unapproved server is a status in `--stream-json`'s `init` and not a
        // stop; `amp.tools.disable` "does not apply to remote definitions", so a
        // disable can be a silent no-op; `AMP_API_KEY` "takes precedence over
        // saved accounts until you unset it", so a stale token shadows a healthy
        // account invisibly; and a 502 from a model provider is retried by Amp
        // rather than surfaced.
        degrades_silently: vec![
            FailureClass::ConfigCorrupt,
            FailureClass::SchemaDrift,
            FailureClass::PartialWrite,
            FailureClass::PluginMcpBroken,
            FailureClass::TrustApprovalLoss,
            FailureClass::CredentialInvalid,
            FailureClass::EnvConfigInvalid,
            FailureClass::ProviderEndpointDead,
        ],
        // What stops a run outright: the account is out of credits. "`The token
        // owner is out of credits` (thread endpoints) · `The user is out of
        // credits` (inference endpoints) … Top up; do not retry"
        // (`amp/status-codes.md`), which is the provider vocabulary's hard block
        // and never a client crash.
        fatal: vec![FailureClass::ProviderQuotaExhausted],
        unresearched: false,
    }
}

/// Amp's user settings file, on every platform.
///
/// The path is the same on all three — Linux `~/.config/amp/`, macOS
/// `~/.config/amp/`, Windows `%USERPROFILE%\.config\amp\` (`amp/README.md`) — so
/// there is no platform branch and no `cfg` here: the separator is
/// [`home_path`]'s, and the tool passes the platform's already-resolved home.
/// An empty home resolves to no path rather than to a relative path in the
/// working directory (rule 54).
///
/// `jsonc` selects the `.jsonc` spelling the same row documents. The docs do
/// not say which of the two Amp reads when both exist, so this record names
/// both as separate artifacts rather than guessing a precedence the vendor
/// never published.
pub fn user_settings_path(home: &str, jsonc: bool) -> String {
    home_path(
        home,
        if jsonc {
            ".config/amp/settings.jsonc"
        } else {
            ".config/amp/settings.json"
        },
    )
}

/// Amp's admin-managed settings file, per platform.
///
/// Linux `/etc/ampcode/managed-settings.json`, macOS
/// `/Library/Application Support/ampcode/managed-settings.json`, Windows
/// `%ProgramData%\ampcode\managed-settings.json` (`amp/behaviours.md`).
///
/// Windows is a **parameter** rather than a literal because `%ProgramData%` is
/// a relocatable system root and a hardcoded `C:\ProgramData` is exactly the
/// one-machine assumption rule 54 forbids. An empty root resolves to no path
/// rather than to a guess, which is the rule an empty home follows; and a
/// platform that is none of the three resolves to no path rather than silently
/// reading the Linux column.
pub fn managed_settings_path(program_data: &str, platform: Platform) -> String {
    let separator = std::path::MAIN_SEPARATOR;
    let root = match platform {
        Platform::Linux => format!("{separator}etc"),
        Platform::Darwin => format!("{separator}Library{separator}Application Support"),
        Platform::Windows => {
            let trimmed = program_data
                .trim()
                .trim_end_matches(|c| c == '/' || c == '\\');
            if trimmed.is_empty() {
                return String::new();
            }
            trimmed.to_string()
        }
        Platform::Other => return String::new(),
    };
    format!("{root}{separator}ampcode{separator}managed-settings.json")
}

/// The managed-settings path on the host this binary was built for.
///
/// A test drives the parameter form so every platform variant is provable on
/// whichever host compiles it, the same pair `adapters::chatbox_config_path`
/// and `chatbox_config_path_here` use.
pub fn managed_settings_path_here() -> String {
    managed_settings_path(&program_data_here(), Platform::host())
}

/// `%ProgramData%`, resolved through the crate's own environment seam — the same
/// one [`crate::recovery::home`] uses — and empty when the host does not set it.
fn program_data_here() -> String {
    crate::env::default_lookup()("ProgramData")
}

/// The repository root at or above `start`, or `None` outside a Git repository.
///
/// A `.git` entry is the marker. A linked worktree's `.git` *file* also counts,
/// because the docs bound the workspace search "upward from the current working
/// directory to the repository root" and a worktree is inside the repository.
pub fn repository_root(start: &str) -> Option<std::path::PathBuf> {
    if start.trim().is_empty() {
        return None;
    }
    let mut current = std::path::PathBuf::from(start);
    loop {
        if current.join(".git").exists() {
            return Some(current);
        }
        if !current.pop() {
            return None;
        }
    }
}

/// The nearest `.amp/settings.json(.jsonc)` at or above `start`.
///
/// The documented search, in full: "The nearest `.amp/settings.json` /
/// `.jsonc`, searched **upward from the current working directory to the
/// repository root**, or the current directory outside a Git repository"
/// (`amp/behaviours.md`). So inside a repository the walk stops at the
/// repository root, and outside one only `start` itself is examined — an
/// unbounded upward walk would read a `.amp` directory belonging to some
/// unrelated ancestor and report a repo that is not the operator's.
///
/// `settings.json` is preferred when both spellings sit side by side, because
/// the docs do not state a precedence; that preference is named here rather
/// than hidden in the loop.
pub fn workspace_settings_path(start: &str) -> Option<String> {
    if start.trim().is_empty() {
        return None;
    }
    let root = repository_root(start);
    let mut current = std::path::PathBuf::from(start);
    loop {
        for name in ["settings.json", "settings.jsonc"] {
            let candidate = current.join(".amp").join(name);
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
        let Some(root) = root.as_ref() else {
            return None;
        };
        if &current == root {
            return None;
        }
        if !current.pop() {
            return None;
        }
    }
}

/// The workspace-scope artifact, when `start` sits in a repository that has one.
///
/// This is the piece [`amp`] cannot carry: `Artifact.path` resolves against the
/// home the tool already has and the workspace file is repo-scoped, so the
/// coordinator appends this artifact once discovery can name a starting
/// directory (the signature is in the handoff note).
///
/// The legacy-key evidence is Amp's own seven ignored keys, which is what makes
/// a repository that sets `amp.proxy` a finding rather than a valid
/// configuration. In the *user* file the same keys are legal, so this record
/// declares them here and nowhere else.
pub fn workspace_artifact(start: &str) -> Option<Artifact> {
    let path = workspace_settings_path(start)?;
    // The spelling is read **before** the path moves into the record: a `String`
    // is not `Copy`, so borrowing it after the move is a compile error rather
    // than a lifetime the compiler can extend.
    let jsonc = path.ends_with(".jsonc");
    Some(Artifact {
        id: "workspace-settings",
        path,
        shape: if jsonc { Shape::Jsonc } else { Shape::Json },
        gate_installed: true,
        schema: Some(settings_schema(WORKSPACE_IGNORED_KEYS)),
        mcp_entry_key: Some(MCP_ENTRY_KEY),
        ..Artifact::bare()
    })
}

/// The record [`amp`] returns, plus the workspace-scope artifact when `start`
/// sits inside a repository that carries one.
///
/// The home-resolved artifacts are unchanged; this only adds what the
/// documented upward search finds, so a repository that sets `amp.proxy` in its
/// `.amp/` is detected instead of being invisible to a home-scoped sweep.
pub fn amp_with_workspace(home: &str, start: &str) -> Adapter {
    let mut adapter = amp(home);
    if let Some(artifact) = workspace_artifact(start) {
        adapter.artifacts.push(artifact);
    }
    adapter
}

/// Every documented Amp condition that will not clear on its own, with the
/// operator's exact action and destination (rule 51).
///
/// Both vocabularies are here, tagged by [`AmpSurface`], because both are
/// documented and both need a route out: the provider rows are the Amp API's
/// own hard blocks, and the client rows are Amp's own runtime blocks. Neither
/// is ever reported as the other.
///
/// **Deliberately not in this table.** Amp's `429` — "`The token owner created
/// more than 100 threads in the current minute`" and "`…posted more than 100
/// messages in the current minute`", plus plain `Rate limited` on the inference
/// endpoints — is a per-token-owner per-minute counter whose documented remedy
/// is "Back off at least a minute" (`amp/status-codes.md`). It clears itself, so
/// benching it would bench an account for a wait, which is the mistake the two
/// vocabularies exist to prevent. `500 Internal server error` and `502 The
/// model provider failed` / `Repository pagination unavailable` are documented
/// as retryable, and a token-exchange failure for an ID token or a workload
/// identity is documented as retried by Amp ("Amp retries the connection"), so
/// none of them is a hard block either.
pub const HARD_BLOCKS: &[HardBlock] = &[
    HardBlock {
        surface: AmpSurface::Provider,
        condition: "The token owner is out of credits (402)",
        action: "Top up the credits for the token owner's account or workspace and \
                 do not retry until then: Amp's own remedy is \"Top up credits; do \
                 not retry\", and no wait, no account rotation and no configuration \
                 change clears an exhausted balance. No configuration change was \
                 made and none would help.",
        destination: "the credits/billing page for the token owner's account or \
                      workspace on ampcode.com",
        evidence: "amp/status-codes.md (402 row; OpenAPI 402 descriptions)",
    },
    HardBlock {
        surface: AmpSurface::Provider,
        condition: "The access token is expired, revoked or disabled (401)",
        action: "Re-issue the credential and check which auth scheme the operation \
                 accepts: the 401 strings name a bad, missing, expired, revoked or \
                 wrong-scheme credential, and \"an expired, revoked, or disabled \
                 personal access token returns 401\". No configuration change was \
                 made.",
        destination: "ampcode.com → Settings → API keys (a personal access token, \
                      which starts with `sgamp_`)",
        evidence: "amp/status-codes.md (401 row); amp/messages.md (401 strings)",
    },
    HardBlock {
        surface: AmpSurface::Provider,
        condition: "The token is missing a scope, or is scoped to another workspace (403)",
        action: "Grant the scope the string names, or re-scope the token. A \
                 workspace-scoped personal access token returns 404 for personal \
                 or other-workspace resources and 403 when the owner is no longer \
                 a member, so check the token's scoping before assuming the object \
                 is absent. No configuration change was made.",
        destination: "the token's scope list at ampcode.com → Settings → API keys; \
                      the workspace admin console for a workspace-scoped grant",
        evidence: "amp/status-codes.md (403 and 404 rows)",
    },
    HardBlock {
        surface: AmpSurface::Provider,
        condition: "The model is disabled by workspace policy, or the orb provider, orb type, Space or multiplayer setting is not allowed (403)",
        action: "The workspace admin changes the policy or the membership: the 403 \
                 string names the model-disabled-by-policy, orb-provider-or-type, \
                 Space and service-account-multiplayer causes. No configuration \
                 change was made.",
        destination: "ampcode.com → workspace Settings (policy) and the Space's \
                      settings",
        evidence: "amp/status-codes.md (403 row)",
    },
    HardBlock {
        surface: AmpSurface::Provider,
        condition: "Amp-billed inference is blocked for the workspace and no connection covers the request",
        action: "Add a connection whose model mapping covers the model, or unblock \
                 Amp-billed inference for the workspace: \"a request that no \
                 connection serves fails with a message that says the workspace \
                 requires a connection and where to add one\". No configuration \
                 change was made.",
        destination: "ampcode.com → Workspace Model Routing (add the connection; the \
                      Block Amp-Billed Inference switch is beside it)",
        evidence: "amp/behaviours.md (Block Amp-Billed Inference)",
    },
    HardBlock {
        surface: AmpSurface::Client,
        condition: "A workspace MCP server has not been approved",
        action: "Run `amp mcp approve <server>`; `amp mcp doctor` reports the server \
                 as `awaiting approval` and `--stream-json`'s `init` reports \
                 `awaiting-approval`. In an orb the dialog offers Allow Once / \
                 Always Allow for Me / Always Allow for Workspace, and a \
                 multiplayer thread offers only Allow Once. The tool never \
                 re-grants an approval: an auto-approve would be a silent policy \
                 change. No configuration change was made.",
        destination: "the CLI command `amp mcp approve <server>`, or the orb \
                      approval dialog",
        evidence: "amp/behaviours.md (Workspace MCP trust); amp/status-codes.md \
                   (awaiting-approval)",
    },
    HardBlock {
        surface: AmpSurface::Client,
        condition: "The enterprise MCP registry allowlist blocked the server (blocked-by-registry)",
        action: "Ask the workspace admin to allowlist the server: the block is \
                 server-side policy and there is no local file that clears it. No \
                 configuration change was made.",
        destination: "ampcode.com → Workspace Settings → MCP registry allowlist \
                      (enterprise)",
        evidence: "amp/behaviours.md (Enterprise allowlist); amp/status-codes.md \
                   (blocked-by-registry)",
    },
    HardBlock {
        surface: AmpSurface::Client,
        condition: "`${amp:id-token}` was used outside an orb, in a URL, or in a local server's command, args or env",
        action: "Move it to a header of an HTTPS server without OAuth config, inside \
                 an Amp orb: Amp mints it per origin, sends it only to that origin, \
                 rejects redirects and replaces it before expiry, and outside an \
                 orb the server fails with \"`${amp:id-token}` requires an Amp \
                 orb.\" No configuration change was made.",
        destination: "the `amp.mcpServers` block in `~/.config/amp/settings.json( \
                      .jsonc)`, with the thread started in an orb (`amp -ox` or \
                      `--executor orb`)",
        evidence: "amp/behaviours.md (Amp ID token); amp/messages.md (ID token \
                   misuse)",
    },
    HardBlock {
        surface: AmpSurface::Client,
        condition: "A server verifying the Amp ID token answers 401",
        action: "Fix the server's token verification and expect no retry from Amp: \
                 \"the connection fails and Amp does not retry it\" is documented \
                 for this case. The token's audience is the HTTPS origin, \
                 including a nondefault port and excluding path and query. The \
                 tool did not touch it.",
        destination: "the remote MCP server's own token-verification configuration",
        evidence: "amp/behaviours.md (Remote-MCP authentication failures)",
    },
    HardBlock {
        surface: AmpSurface::Client,
        condition: "`AMP_API_KEY` holds the short-lived session token `amp login` stores",
        action: "Unset it in that shell so the saved accounts apply, or export a \
                 personal access token instead: \"the CLI rejects the short-lived \
                 session token that `amp login` stores, because it expires within \
                 an hour and cannot be refreshed from an env var.\" The variable \
                 also \"remains active in that shell and takes precedence over \
                 saved accounts until you unset it\", so a stale token shadows a \
                 healthy account invisibly. No configuration change was made.",
        destination: "the shell that starts amp (`unset AMP_API_KEY`), and \
                      ampcode.com → Settings → API keys for a replacement token",
        evidence: "amp/behaviours.md (AMP_API_KEY); amp/messages.md (API error \
                   strings)",
    },
    HardBlock {
        surface: AmpSurface::Client,
        condition: "The Linux runner desktop will not start with AMP_DESKTOP_WLR_RENDERER set",
        action: "Unset the variable or set the other documented value and restart \
                 the runner: with it set, \"if the renderer cannot start the \
                 desktop fails to start instead of falling back to software\", and \
                 Amp ignores `WLR_RENDERER` from the session. No configuration \
                 change was made.",
        destination: "the runner's environment, and the user settings file for a \
                      project-level variable",
        evidence: "amp/behaviours.md (AMP_DESKTOP_WLR_RENDERER); \
                   amp/status-codes.md (runner desktop start failure)",
    },
    HardBlock {
        surface: AmpSurface::Client,
        condition: "A tool's policy is Ask First and the thread is unattended",
        action: "Set the policy to Allow for attended runs, or accept that the tool \
                 cannot run unattended: \"Ask First blocks unattended threads \
                 (subagents cannot wait, MCP Apps can)\", and a tool whose `_meta` \
                 carries `\"anthropic/requiresUserInteraction\": true` is treated \
                 as Ask First and cannot be allowed at all. `amp.tools.disable` \
                 does not apply to remote definitions, so a disable on a remote \
                 tool is a no-op. No configuration change was made.",
        destination: "the per-tool policy on the remote definition at ampcode.com",
        evidence: "amp/behaviours.md (Tool policies); amp/messages.md (tool policy \
                   names)",
    },
    HardBlock {
        surface: AmpSurface::Client,
        condition: "A remote definition the provider does not support",
        action: "Use a different auth type: `amp mcp remote add` \"prints the \
                 provider's notice and does not add the definition\", so the \
                 registration never exists locally to repair. No configuration \
                 change was made.",
        destination: "`amp mcp remote … --auth none|bearer|oauth|workload-identity`",
        evidence: "amp/behaviours.md (Remote MCP Definitions); amp/status-codes.md \
                   (server returns a provider-unsupported notice)",
    },
    HardBlock {
        surface: AmpSurface::Client,
        condition: "A capability the runner host cannot provide",
        action: "Use a host that can: `amp orb service` and `amp orb portal` stop \
                 with a message on Windows runners (portals unsupported), \
                 `--remote-control-terminal` needs tmux, and the macOS desktop \
                 needs macOS 15+ on Apple Silicon plus Screen Recording and \
                 Accessibility permissions. No configuration change was made.",
        destination: "the host running the runner (install tmux; grant the macOS \
                      permissions; use another OS for portals)",
        evidence: "amp/behaviours.md (Remote control / portals); \
                   amp/status-codes.md (Windows runner portals, runner missing \
                   tmux)",
    },
];

/// The `${VAR_NAME}` names a value carries, in the order they appear.
///
/// Amp interpolates them "in `amp.mcpServers`" — the documented examples are
/// `"url": "${SRC_ENDPOINT}/.api/mcp/v1"` and
/// `"headers": {"Authorization": "token ${SRC_ACCESS_TOKEN}"}`
/// (`amp/behaviours.md`) — so a registration whose variable is unset in the
/// shell that started Amp is **broken in a file that parses perfectly**. That
/// is the half of the hazard the shared `PLUGIN-MCP-BROKEN` detector cannot
/// see: `Probe::url_parses` catches a placeholder that ate the scheme, and
/// nothing catches one in a header, an argument or the path of a URL.
pub fn placeholder_names(value: &str) -> Vec<&str> {
    let mut names = Vec::new();
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            break;
        };
        let name = &after[..end];
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
        rest = &after[end + 1..];
    }
    names
}

/// The `${VAR}` names in `value` that `env` does not set.
///
/// `env` is the `NAME=value` pair list a [`crate::recovery::classify::Probe`]
/// already carries, so a detector arm reads the shell's own state rather than a
/// file's. An empty value counts as unset, which is the rule
/// `Probe::env_value` documents for most clients.
pub fn unresolved_placeholders<'a>(value: &'a str, env: &[(String, String)]) -> Vec<&'a str> {
    placeholder_names(value)
        .into_iter()
        .filter(|name| {
            !env.iter()
                .any(|(key, value)| key.as_str() == *name && !value.trim().is_empty())
        })
        .collect()
}

/// Whether an `amp.mcpPermissions` rule's `matches` value is the shape Amp
/// accepts.
///
/// "Each rule's `matches` must be an object such as `{"command":"*"}`, not a
/// string; the workspace settings editor rejects invalid MCP permissions
/// without changing the saved policy" (`amp/behaviours.md`) — so the client
/// refuses the save and the operator's edit silently does not land. The
/// companion hazard is the one no check can make for the operator: "First
/// matching rule wins; no match ⇒ the server is allowed", so a rule that
/// matches nothing **fails open**. A predicate can validate the shape; it cannot
/// decide whether a glob matches, and this record says so rather than inventing
/// a matcher.
pub fn permission_matches_is_valid(value: &serde_json::Value) -> bool {
    value.is_object()
}

/// Whether an `AMP_API_KEY` value is a form Amp accepts.
///
/// "`AMP_API_KEY` holds an **Amp access token** (starts with `sgamp_`), not a
/// provider key" and "the CLI rejects the short-lived session token that
/// `amp login` stores" (`amp/behaviours.md`). An empty value is the unset case,
/// which is the client's own default and never a finding — the same rule
/// `classify::coercion_is_valid` follows for every other `EnvKind`.
pub fn access_token_is_accepted(value: &str) -> bool {
    let value = value.trim();
    value.is_empty() || value.starts_with(TOKEN_PREFIX)
}

/// Whether an `AMP_DESKTOP_WLR_RENDERER` value is one Amp accepts.
///
/// "chooses a wlroots renderer (`gles2`, `vulkan`) for the Linux virtual
/// desktop" (`amp/behaviours.md`). Empty is the unset case, never a finding.
pub fn renderer_is_accepted(value: &str) -> bool {
    let value = value.trim();
    value.is_empty() || RENDERERS.contains(&value)
}

/// Whether an MCP registration's `transport` value is one Amp names.
///
/// "Local stdio: `command` (required), `args[]`, `env{}`. Remote: `url`
/// (required), `headers{}`, `transport` ∈ `http`, `sse`, `http-first`. Schema
/// allows nothing else (`additionalProperties: false` per server)"
/// (`amp/behaviours.md`). A hand-edited `transport` of `streamable-http`,
/// `stdio` or `sse-only` is a registration the client will not load, and the
/// writer already filters to this vocabulary — this is the read side's matching
/// check.
pub fn transport_is_accepted(value: &str) -> bool {
    let value = value.trim();
    value.is_empty() || matches!(value, "http" | "sse" | "http-first")
}

/// The operator-action text a finding on one of this adapter's named artifacts
/// reports.
///
/// The class-level template lives in `mcp::operator_action`; this is the
/// per-client destination the design asks each adapter to supply ("each below
/// names the per-client destination the docs give, to replace the generic
/// tail", `RECOVERY-REMAINING-CLASSES.md` §1). The coordinator wires it behind
/// a client-and-artifact-scoped override — the signature is in the handoff note
/// — so an Amp finding is never answered with the generic sentence when the
/// client's own route out is documented. An id this adapter does not own answers
/// `None`: the caller keeps the class-level text rather than inventing one.
///
/// Every string ends with the no-change sentence, because a bare failure is a
/// defect (rule 51) and because for Amp it is also true: nothing here has a
/// verb, so the tool has changed nothing.
pub fn amp_operator_action(artifact_id: &str) -> Option<&'static str> {
    match artifact_id {
        "settings" => Some(
            "Operator action required — Amp: `~/.config/amp/settings.json` does not \
             parse. Amp documents no parse-failure behaviour at all (\"neither the \
             settings page nor the schema documents what happens when \
             settings.json is invalid JSON\"), so the tool will not write a file \
             whose client it cannot predict, and Amp keeps no backup of its own to \
             restore from. Open the file Amp itself opens — `amp config edit` for \
             the user file, `amp config edit --workspace` for the repo's \
             `.amp/settings.json` — and repair the JSON. Delete nothing: the file \
             holds `amp.mcpServers` and every `amp.*` setting, and Amp documents \
             no default-on-delete behaviour. A workspace change reaches a running \
             client within about ten minutes or at the next start, so re-test \
             after a restart rather than immediately. No configuration change was \
             made.",
        ),
        "settings-jsonc" => Some(
            "Operator action required — Amp: `~/.config/amp/settings.jsonc` is the \
             JSONC half of the documented user settings path (`~/.config/amp/ \
             settings.json` or `.jsonc`, on all three platforms). A truncated tail \
             in it is `PARTIAL-WRITE` and is reported; a document that will not \
             parse under the registry's JSON reader is reported here rather than \
             repaired, because a `Shape::Jsonc` artifact has no verb until the \
             registry reads comments (the shared-code change is in the handoff \
             note). Check it with `amp config edit`, which opens the file Amp \
             actually reads. No configuration change was made.",
        ),
        "managed-settings" => Some(
            "Operator action required — Amp: the admin-managed settings file \
             (`/etc/ampcode/managed-settings.json` on Linux, `/Library/ \
             Application Support/ampcode/managed-settings.json` on macOS, \
             `%ProgramData%\\ampcode\\managed-settings.json` on Windows) does not \
             parse. Amp documents no runtime validation of it — the docs tell you \
             to validate the managed file against the schema *before distributing \
             it*, which is what \"implying Amp does not reject a bad managed file \
             for you\" means — so its effect on the client is unknown. Validate it \
             against https://ampcode.com/cli-settings.schema.json and redistribute \
             it; the tool does not rewrite an administrator's document. On a \
             workspace it is the revisioned Managed Settings document, not this \
             file. `settings: show managed` in the command palette lists each \
             managed key and whether it replaces or merges with a local value, and \
             `amp.admin.compatibilityDate` (`YYYY-MM-DD`) is the documented \
             backward-compatibility migration aid. No configuration change was \
             made.",
        ),
        "workspace-settings" => Some(
            "Operator action required — Amp: the repository's `.amp/settings.json( \
             .jsonc)` is broken, or sets a key Amp ignores there. The ignored keys \
             are `amp.url`, `amp.proxy`, `amp.runner.env.enabled`, \
             `amp.dangerouslyAllowAll`, `amp.mcpPermissions`, \
             `amp.mcpTrustedServers` and `amp.workspaces` — Amp drops them rather \
             than erroring, because \"anyone who can change a repository could \
             otherwise choose them for you\", so a repo can set one with no visible \
             effect. Repair the file by hand, or move the key to the user file \
             (`amp config edit`, not `--workspace`) or to Managed Settings on \
             ampcode.com. Workspace settings override user settings, and an MCP \
             server declared here additionally needs `amp mcp approve <server>` \
             before it runs. No configuration change was made.",
        ),
        // The credential route is class-scoped, because the artifact has no path
        // to name: Amp's secret storage is unpublished, and the evidence is the
        // recorded 401 rather than a file.
        "credentials" => amp_class_action(FailureClass::CredentialInvalid),
        _ => None,
    }
}

/// The operator-action text for a class this client exhibits, when the class's
/// route out is not one artifact's but Amp's own.
///
/// The artifact-scoped half is [`amp_operator_action`]; this is the class-scoped
/// half, for the classes whose evidence is a recorded provider response, an
/// environment variable or a store Amp does not publish locally. Same rule:
/// every string names the exact action and destination and ends with the
/// no-change sentence (rule 51).
pub fn amp_class_action(class: FailureClass) -> Option<&'static str> {
    match class {
        FailureClass::ConfigCorrupt | FailureClass::PartialWrite => amp_operator_action("settings"),
        FailureClass::SchemaDrift => Some(
            "Operator action required — Amp: a key in a settings document is not one \
             Amp's schema declares. The schema is `additionalProperties: false` with \
             `patternProperties {\"^amp\\.\": true}` over 22 declared `amp.*` \
             properties, so an unknown non-`amp.` key is schema-invalid and an \
             unknown `amp.*` key passes the pattern without being in the schema — \
             and validation is opt-in (\"the JSON Schema is only applied by \
             editors that honour `$schema`; Amp's own runtime validation surface \
             is not documented\"), so the setting can be in force for your editor \
             and nowhere else. Compare the key against \
             https://ampcode.com/cli-settings.schema.json and fix or remove it in \
             the file `amp config edit` opens; a workspace change reaches a running \
             client within about ten minutes or at the next start. No \
             configuration change was made.",
        ),
        FailureClass::PluginMcpBroken => Some(
            "Operator action required — Amp: an MCP registration points at \
             something absent — a stdio `command` that does not resolve on PATH, a \
             remote `url` that does not parse, a `transport` outside `http`/`sse`/ \
             `http-first`, or a `${VAR_NAME}` that is unset in the shell that \
             started Amp (Amp interpolates it into the block, so a registration \
             can look whole and still fail). Run `amp mcp doctor`; `--stream-json`'s \
             `init` reports each server's status (`failed`, `denied`, \
             `awaiting-approval`, `blocked-by-registry`). Fix the entry in the file \
             that owns it — the workspace `.amp/settings.json`, the user \
             `~/.config/amp/settings.json(.jsonc)`, the `--mcp-config '<json>'` \
             passed to `-x`, or a skill's `mcp.json` — because local precedence is \
             `--mcp-config` > workspace > user > skills and the file you edit may \
             not be the one being read. A remote definition is account-side \
             (`amp mcp remote …`) and an ID collision silently re-routes tools: \
             workspace and project servers override a personal server with the same \
             ID, and on a project/workspace conflict the project server wins. No \
             configuration change was made.",
        ),
        FailureClass::TrustApprovalLoss => Some(
            "Operator action required — Amp: an approval Amp requires is missing. \
             Run `amp mcp approve <server>` for a workspace server; in an orb the \
             dialog offers Allow Once / Always Allow for Me / Always Allow for \
             Workspace, and a multiplayer thread offers only Allow Once. `denied` \
             means approve it or remove the registration, and \
             `blocked-by-registry` means only a workspace admin can allowlist it \
             (ampcode.com → Workspace Settings → MCP registry allowlist). The tool \
             never re-grants and never copies a trust marker between scopes: an \
             auto-approve would be a silent policy change. No configuration change \
             was made.",
        ),
        FailureClass::CredentialInvalid => Some(
            "Operator action required — Amp: the access token is rejected. Amp's \
             credential is an account token, not a file — \"Amp has no \
             settings.json key and no environment variable for a provider key\" — \
             so there is no local store for the tool to presence-check. \
             `AMP_API_KEY` must be a personal access token starting `sgamp_`, and \
             \"the CLI rejects the short-lived session token that `amp login` \
             stores, because it expires within an hour and cannot be refreshed \
             from an env var\"; it also \"remains active in that shell and takes \
             precedence over saved accounts until you unset it\", so a stale token \
             shadows a healthy account. Either `unset AMP_API_KEY` in that shell, \
             or mint a token at ampcode.com → Settings → API keys. A 401 from the \
             Amp API means the token is expired, revoked or disabled — re-issue it \
             there; a 403 names the missing scope, which the workspace admin \
             grants. `amp account list` and `amp account switch <email-or-user-id>` \
             are the client's own account commands, and switching does not affect a \
             running process. The tool never writes, copies or blanks a credential. \
             No configuration change was made.",
        ),
        FailureClass::ProviderQuotaExhausted => Some(
            "Operator action required — Amp: the account is out of credits. \
             Documented remedy: \"Top up credits; do not retry\" (`The token owner \
             is out of credits` on the thread endpoints, `The user is out of \
             credits` on the inference endpoints). No wait, no account rotation and \
             no configuration change clears an exhausted balance, so the tool will \
             not bench an account for it. No configuration change was made and \
             none would help.",
        ),
        FailureClass::ProviderEndpointDead => Some(
            "Operator action required — Amp: a base URL in this client's config \
             names an endpoint the offline dead-provider registry condemns, quoted \
             in the registry's own words (\"live probe returned 404 … service is \
             sunset\", \"decommissioned\", \"Retired 30 July 2026\", \"No DNS record \
             exists\"). Amp has no local base URL for its model connections — they \
             are connections on the account, set in Model Routing on ampcode.com or \
             through `amp config model-providers` — so repoint or remove the \
             connection there; `amp config model-providers test <id>` and \
             `check-access --provider-model <provider/model>` are the client's own \
             checks, and the tool never rewrites a correct config because the \
             endpoint behind it died. Two caveats the docs give: a provider that \
             answers an invalid key with an HTTP 200 body containing an error is \
             reported as a failure, and Amp sends requests from its own servers, so \
             an IP allowlist must include Amp's egress IPs \
             (ampcode.com/docs/egress-ips). No configuration change was made and \
             none would help.",
        ),
        FailureClass::EnvConfigInvalid => Some(
            "Operator action required — Amp: an environment value Amp reads is \
             malformed for its documented type. `AMP_DESKTOP_WLR_RENDERER` is \
             `gles2` or `vulkan`, and a renderer that cannot start fails the Linux \
             virtual desktop instead of falling back to software (Amp ignores \
             `WLR_RENDERER` from your session) — unset it or set the other \
             documented value and restart the runner. `HTTPS_PROXY`, `HTTP_PROXY` \
             and `NODE_EXTRA_CA_CERTS` are the documented corporate-network \
             channel. A runner's Secrets & Env Vars precedence is personal → \
             project → workspace → the runner process environment, and a project \
             variable replaces the runner process's value, so an exported variable \
             can be silently shadowed in a thread — inspect it at ampcode.com → \
             Settings → Secrets & Env Vars; `amp.runner.env.enabled` is off by \
             default, so a new variable does not reach the machine until it is on. \
             No configuration change was made.",
        ),
        // The five classes Amp documents no local store for. Naming them is the
        // honest answer and it is also the required one (rule 51): a report that
        // said only "nothing found" would leave the operator with a class name
        // and no statement about why.
        FailureClass::StateLoss
        | FailureClass::SessionDbCorrupt
        | FailureClass::StaleBackup
        | FailureClass::LockHeld
        | FailureClass::PathRelocated => Some(
            "Operator action required — Amp: this client documents no local store \
             of this kind, so there is nothing to find and nothing to repair. Amp \
             keeps threads, usage, tool lists and provider keys server-side (\"Amp \
             sends model requests from its own servers\"; \"Amp has no \
             settings.json key and no environment variable for a provider key\"), \
             publishes no session database, no backup rotation, no file lock and \
             no relocation variable, and the one local cache the docs mention — \
             \"the shared settings cache\" behind tool-list caching — has no \
             published path. The only local state is `settings.json(.jsonc)`, the \
             repository's `.amp/settings.json(.jsonc)`, the managed-settings file, \
             and the OAuth tokens in Amp's own secret storage, whose location is \
             not published. No configuration change was made.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recovery::classify::{Probe, classify};
    use std::fs;
    use std::path::Path;

    /// A synthetic home in a fresh temporary directory.
    ///
    /// Rule 26 forbids a test that only passes on its author's machine, so the
    /// home is never the operator's: a literal `/home/omega` in a test is a
    /// machine-specific path, which rule 54 names as a defect.
    fn temp_home() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().expect("temp dir");
        let home = dir.path().to_string_lossy().into_owned();
        (dir, home)
    }

    /// The artifact this adapter names by id, with its path retargeted at a
    /// fixture the test has just written.
    fn artifact_at(home: &str, id: &str, path: &Path) -> Artifact {
        let mut artifact = amp(home)
            .artifacts
            .into_iter()
            .find(|candidate| candidate.id == id)
            .unwrap_or_else(|| panic!("amp names an artifact {id}"));
        artifact.path = path.to_string_lossy().into_owned();
        artifact
    }

    /// Amp's user settings document, written into a fresh home.
    fn settings_at(home: &str, id: &str, name: &str, body: &[u8]) -> Artifact {
        let path = Path::new(home).join(".config").join("amp").join(name);
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(&path, body).expect("write settings");
        artifact_at(home, id, &path)
    }

    /// The adapter names Amp, and it names exactly the four artifacts the four
    /// documents publish. This is the test that fails if the adapter is removed:
    /// with no record the sweep cannot see this client at all.
    #[test]
    fn the_adapter_names_amp_and_its_documented_artifacts() {
        let (_dir, home) = temp_home();
        let adapter = amp(&home);
        assert_eq!(adapter.slug, "amp");
        assert_eq!(adapter.display, "Amp");
        assert!(!adapter.unresearched, "its behaviour is documented");
        let ids: Vec<&str> = adapter
            .artifacts
            .iter()
            .map(|artifact| artifact.id)
            .collect();
        assert_eq!(
            ids,
            [
                "settings",
                "settings-jsonc",
                "managed-settings",
                "credentials",
            ],
            "the user file, its JSONC spelling, and the admin layer above them"
        );
        // The registration map is the nested key the contract names, and no
        // artifact claims a backup set Amp does not document.
        for artifact in &adapter.artifacts[..2] {
            assert_eq!(artifact.mcp_entry_key, Some(MCP_ENTRY_KEY));
            assert!(artifact.backups.is_none(), "Amp documents no backup");
        }
    }

    /// The path is one path on all three platforms, so an empty home is the only
    /// case that resolves to nothing — and the managed path's Windows root is a
    /// parameter, never a machine's drive letter (rule 54).
    #[test]
    fn the_paths_resolve_per_platform_and_never_from_one_machine() {
        let (_dir, home) = temp_home();
        let separator = std::path::MAIN_SEPARATOR;
        assert_eq!(
            user_settings_path(&home, false),
            format!("{home}{separator}.config{separator}amp{separator}settings.json"),
            "the one path all three platforms resolve, off the home the caller has"
        );
        assert_eq!(
            user_settings_path(&home, true),
            format!("{home}{separator}.config{separator}amp{separator}settings.jsonc")
        );
        assert!(
            user_settings_path("", false).is_empty(),
            "no home is no target"
        );
        assert!(
            user_settings_path("", true).is_empty(),
            "and not a relative path in the working directory"
        );

        // The canonical spelling, in whichever separator the compiling host
        // uses — the same tolerance `adapters::chatbox_config_path`'s test
        // carries, so every variant is provable on whichever host builds it.
        let canonical = |path: &str| path.replace('/', &separator.to_string());
        assert_eq!(
            managed_settings_path("", Platform::Linux),
            canonical("/etc/ampcode/managed-settings.json"),
            "the Linux root the docs name"
        );
        assert_eq!(
            managed_settings_path("", Platform::Darwin),
            canonical("/Library/Application Support/ampcode/managed-settings.json"),
            "the macOS root the docs name"
        );
        assert_eq!(
            managed_settings_path("D:/ProgramData", Platform::Windows),
            canonical("D:/ProgramData/ampcode/managed-settings.json"),
            "a relocatable Windows root is the caller's to supply"
        );
        assert!(
            managed_settings_path("", Platform::Windows).is_empty(),
            "an empty root resolves to no path rather than to a guess"
        );
        assert!(
            managed_settings_path("", Platform::Other).is_empty(),
            "a fourth platform never silently reads the Linux column"
        );
    }

    /// The workspace search is the documented one: upward to the repository
    /// root, nearest first.
    #[test]
    fn the_workspace_file_is_searched_upward_to_the_repository_root() {
        let repo = tempfile::tempdir().expect("temp dir");
        let root = repo.path();
        fs::create_dir_all(root.join(".git")).expect("git");
        fs::create_dir_all(root.join(".amp")).expect("amp dir");
        fs::write(root.join(".amp/settings.json"), b"{}").expect("workspace file");
        let nested = root.join("src").join("deep");
        fs::create_dir_all(&nested).expect("nested dir");

        assert_eq!(
            workspace_settings_path(&nested.to_string_lossy()),
            Some(
                root.join(".amp/settings.json")
                    .to_string_lossy()
                    .into_owned()
            ),
            "the nearest workspace file, found from a subdirectory"
        );

        // A nearer workspace file wins over the repository root's, which is what
        // "the nearest" means.
        fs::create_dir_all(nested.join(".amp")).expect("nearer dir");
        fs::write(nested.join(".amp/settings.jsonc"), b"{}").expect("nearer file");
        assert_eq!(
            workspace_settings_path(&nested.to_string_lossy()),
            Some(
                nested
                    .join(".amp/settings.jsonc")
                    .to_string_lossy()
                    .into_owned()
            )
        );
        assert!(
            workspace_settings_path("").is_none(),
            "no start directory is no target"
        );
    }

    /// Outside a Git repository the documented search is the current directory
    /// only, so an unrelated ancestor's `.amp` is never read.
    #[test]
    fn outside_a_repository_only_the_current_directory_is_searched() {
        let tree = tempfile::tempdir().expect("temp dir");
        let ancestor = tree.path().join("ancestor");
        let here = ancestor.join("here");
        fs::create_dir_all(&here).expect("here");
        fs::create_dir_all(ancestor.join(".amp")).expect("ancestor amp");
        fs::write(ancestor.join(".amp/settings.json"), b"{}").expect("ancestor file");
        assert_eq!(repository_root(&here.to_string_lossy()), None);
        assert_eq!(workspace_settings_path(&here.to_string_lossy()), None);

        fs::create_dir_all(here.join(".amp")).expect("here amp");
        fs::write(here.join(".amp/settings.json"), b"{}").expect("here file");
        assert_eq!(
            workspace_settings_path(&here.to_string_lossy()),
            Some(
                here.join(".amp/settings.json")
                    .to_string_lossy()
                    .into_owned()
            )
        );
    }

    /// The workspace artifact carries Amp's own ignored keys as schema-drift
    /// evidence, and the workspace variant of the record is additive.
    #[test]
    fn the_workspace_artifact_carries_the_ignored_keys() {
        let repo = tempfile::tempdir().expect("temp dir");
        let root = repo.path();
        fs::create_dir_all(root.join(".git")).expect("git");
        fs::create_dir_all(root.join(".amp")).expect("amp dir");
        fs::write(
            root.join(".amp/settings.json"),
            br#"{"amp.proxy": "http://proxy:8080"}"#,
        )
        .expect("workspace file");

        let artifact =
            workspace_artifact(&root.to_string_lossy()).expect("a repo with a workspace file");
        assert_eq!(artifact.id, "workspace-settings");
        assert_eq!(artifact.shape, Shape::Json);
        assert_eq!(
            artifact
                .schema
                .as_ref()
                .and_then(|facts| facts.legacy_keys.first()),
            Some(&"amp.url"),
            "the ignored keys are the drift evidence"
        );

        let (_home_dir, home) = temp_home();
        let with_workspace = amp_with_workspace(&home, &root.to_string_lossy());
        assert_eq!(with_workspace.artifacts.len(), 5, "the home four plus one");
        assert_eq!(with_workspace.slug, "amp");
    }

    /// The row names seven keys and then calls them six; both are transcribed,
    /// and the operative rule applies to every one of them.
    #[test]
    fn the_documented_ignored_keys_are_seven_names_the_docs_call_six() {
        assert_eq!(WORKSPACE_IGNORED_KEYS.len(), 7, "the row lists seven names");
        assert_eq!(
            WORKSPACE_IGNORED_KEYS,
            [
                "amp.url",
                "amp.proxy",
                "amp.runner.env.enabled",
                "amp.dangerouslyAllowAll",
                "amp.mcpPermissions",
                "amp.mcpTrustedServers",
                "amp.workspaces",
            ]
        );
    }

    /// Rule 51: every hard block names its exact action and its exact
    /// destination, and says the tool changed nothing.
    #[test]
    fn every_hard_block_names_its_action_and_destination() {
        assert!(!HARD_BLOCKS.is_empty(), "the table is the surface");
        for block in HARD_BLOCKS {
            assert!(
                !block.condition.trim().is_empty(),
                "{:?} names the condition",
                block.surface
            );
            assert!(
                block.action.contains("No configuration change was made")
                    || block.action.contains("The tool did not touch it"),
                "{} says the tool changed nothing",
                block.condition
            );
            assert!(
                block.says_the_tool_changed_nothing(),
                "{}: the predicate agrees with the text",
                block.condition
            );
            assert!(
                !block.destination.trim().is_empty(),
                "{} names a destination, not a failure with no route out",
                block.condition
            );
            assert!(
                !block.evidence.trim().is_empty(),
                "{} cites its evidence",
                block.condition
            );
        }
        // Both vocabularies are present, and neither is reported as the other.
        assert!(
            HARD_BLOCKS
                .iter()
                .any(|block| block.surface == AmpSurface::Provider),
            "Amp serves an API, so its provider hard blocks are named"
        );
        assert!(
            HARD_BLOCKS
                .iter()
                .any(|block| block.surface == AmpSurface::Client),
            "and so are its own runtime blocks"
        );
    }

    /// The per-minute 429 clears itself, so it is not a hard block: benching an
    /// account for a wait is the mistake the two vocabularies exist to prevent.
    #[test]
    fn the_per_minute_throttle_is_not_a_hard_block() {
        for block in HARD_BLOCKS {
            assert!(
                !block.condition.contains("429"),
                "{} must not bench an account for a per-minute counter",
                block.condition
            );
            assert!(
                !block.condition.contains("500") && !block.condition.contains("502"),
                "{} must not treat a documented retryable as a rejection",
                block.condition
            );
        }
    }

    /// Every failure class has a route out, whether the class has an artifact,
    /// a recorded response or an honest "this client publishes no such store".
    #[test]
    fn every_failure_class_names_a_route_out() {
        let all = [
            FailureClass::ConfigCorrupt,
            FailureClass::PartialWrite,
            FailureClass::SchemaDrift,
            FailureClass::StateLoss,
            FailureClass::SessionDbCorrupt,
            FailureClass::CredentialInvalid,
            FailureClass::StaleBackup,
            FailureClass::PluginMcpBroken,
            FailureClass::LockHeld,
            FailureClass::TrustApprovalLoss,
            FailureClass::ProviderEndpointDead,
            FailureClass::EnvConfigInvalid,
            FailureClass::ProviderQuotaExhausted,
            FailureClass::PathRelocated,
        ];
        assert_eq!(all.len(), 14, "the design's fourteen classes");
        for class in all {
            let action = amp_class_action(class)
                .unwrap_or_else(|| panic!("{class} must name its exact action and destination"));
            assert!(
                action.contains("No configuration change was made")
                    || action.contains("The tool did not touch it"),
                "{class} says the tool changed nothing"
            );
        }
        // The artifact-scoped half covers the ids this adapter owns, and answers
        // `None` outside them so the class-level text survives.
        for id in [
            "settings",
            "settings-jsonc",
            "managed-settings",
            "workspace-settings",
            "credentials",
        ] {
            assert!(
                amp_operator_action(id).is_some(),
                "{id} has its own route out"
            );
        }
        assert!(
            amp_operator_action("not-an-amp-artifact").is_none(),
            "an id this adapter does not own keeps the generic text"
        );
    }

    // ------------------------------------------------- the shared detectors,
    // proved against this client's own artifacts. A test that calls
    // `classify` over an artifact this adapter built is the test that fails if
    // the adapter is removed, because the artifact stops existing.

    /// A whole settings file is not a finding: the classifier's negative case is
    /// what keeps a healthy install silent.
    #[test]
    fn a_whole_settings_file_is_not_a_finding() {
        let (_dir, home) = temp_home();
        let artifact = settings_at(
            &home,
            "settings",
            "settings.json",
            format!(r#"{{"$schema": "{SETTINGS_SCHEMA}", "amp.showCosts": true}}"#).as_bytes(),
        );
        assert_eq!(classify(&artifact, &home), None);
    }

    /// A document whose top level is an array parses, and is not the shape.
    #[test]
    fn an_array_top_level_is_config_corrupt_even_though_it_parses() {
        let (_dir, home) = temp_home();
        let artifact = settings_at(
            &home,
            "settings",
            "settings.json",
            b"[{\"amp.showCosts\":true}]",
        );
        assert_eq!(
            classify(&artifact, &home),
            Some(FailureClass::ConfigCorrupt)
        );
    }

    /// A truncated tail is PARTIAL-WRITE, not CONFIG-CORRUPT — the ordering the
    /// design forces, and the reason the two classes never share a verb.
    #[test]
    fn a_truncated_settings_file_is_partial_write_not_config_corrupt() {
        let (_dir, home) = temp_home();
        let artifact = settings_at(&home, "settings", "settings.json", b"{\"amp.showCosts\":");
        assert_eq!(classify(&artifact, &home), Some(FailureClass::PartialWrite));
    }

    /// A stale `$schema` is SCHEMA-DRIFT: it parses, so the class is semantic,
    /// and the effect is editor-only because "schema validation is opt-in".
    #[test]
    fn a_stale_schema_marker_is_schema_drift() {
        let (_dir, home) = temp_home();
        let artifact = settings_at(
            &home,
            "settings",
            "settings.json",
            br#"{"$schema": "https://example.com/old-settings-schema.json", "amp.showCosts": true}"#,
        );
        assert_eq!(classify(&artifact, &home), Some(FailureClass::SchemaDrift));
    }

    /// The seven ignored keys are drift evidence on the **workspace** artifact,
    /// which is the whole point of declaring them there and only there.
    #[test]
    fn a_workspace_file_setting_an_ignored_key_is_schema_drift() {
        let repo = tempfile::tempdir().expect("temp dir");
        let root = repo.path();
        fs::create_dir_all(root.join(".git")).expect("git");
        fs::create_dir_all(root.join(".amp")).expect("amp dir");
        fs::write(
            root.join(".amp/settings.json"),
            br#"{"amp.proxy": "http://proxy:8080"}"#,
        )
        .expect("workspace file");
        let artifact = workspace_artifact(&root.to_string_lossy()).expect("a workspace artifact");
        assert_eq!(
            classify(&artifact, &root.to_string_lossy()),
            Some(FailureClass::SchemaDrift),
            "a repo can set the key, and Amp drops it rather than erroring"
        );
    }

    /// The same key in the **user** file is legal, so the user artifact must not
    /// flag it: this is the negative that keeps the drift arm honest.
    #[test]
    fn the_same_key_in_the_user_file_is_not_a_finding() {
        let (_dir, home) = temp_home();
        let artifact = settings_at(
            &home,
            "settings",
            "settings.json",
            br#"{"amp.proxy": "http://proxy:8080"}"#,
        );
        assert_eq!(classify(&artifact, &home), None);
    }

    /// A workspace file with only legal keys is not a finding either.
    #[test]
    fn a_workspace_file_with_only_legal_keys_is_not_a_finding() {
        let repo = tempfile::tempdir().expect("temp dir");
        let root = repo.path();
        fs::create_dir_all(root.join(".git")).expect("git");
        fs::create_dir_all(root.join(".amp")).expect("amp dir");
        fs::write(
            root.join(".amp/settings.json"),
            br#"{"amp.showCosts": false}"#,
        )
        .expect("workspace file");
        let artifact = workspace_artifact(&root.to_string_lossy()).expect("a workspace artifact");
        assert_eq!(classify(&artifact, &root.to_string_lossy()), None);
    }

    /// A stdio registration whose command resolves is not a finding, and one
    /// whose command does not is PLUGIN-MCP-BROKEN. The positive control uses
    /// this test binary rather than a PATH entry, so the test is hermetic
    /// (rule 26) instead of depending on the host's `PATH`.
    #[test]
    fn an_mcp_command_that_does_not_resolve_is_broken() {
        let (_dir, home) = temp_home();
        let exe = std::env::current_exe()
            .expect("the test binary")
            .to_string_lossy()
            .into_owned()
            // A Windows path in a JSON string literal needs its separators
            // escaped, or the document the test writes will not parse and the
            // positive control would pass for the wrong reason.
            .replace('\\', "\\\\");
        let resolvable = settings_at(
            &home,
            "settings",
            "settings.json",
            format!(r#"{{"amp.mcpServers": {{"self": {{"command": "{exe}"}}}}}}"#).as_bytes(),
        );
        assert_eq!(
            classify(&resolvable, &home),
            None,
            "a registration whose command resolves is healthy"
        );

        let broken = settings_at(
            &home,
            "settings",
            "settings.json",
            br#"{"amp.mcpServers": {"ghost": {"command": "amp-mcp-ghost-server-binary"}}}"#,
        );
        assert_eq!(
            classify(&broken, &home),
            Some(FailureClass::PluginMcpBroken),
            "a command that resolves nowhere is the client's own failure"
        );
    }

    /// A truncated `.jsonc` is still PARTIAL-WRITE, because that detector reads
    /// bytes rather than a shape — the half of the JSONC path that works today.
    /// And a commented `.jsonc` is **not** a finding, which is the whole reason
    /// the shape is declared truthfully: a `Shape::Json` declaration would flag
    /// every commented config as corrupt.
    #[test]
    fn a_jsonc_file_is_named_with_the_shape_that_has_no_verb() {
        let (_dir, home) = temp_home();
        let truncated = settings_at(
            &home,
            "settings-jsonc",
            "settings.jsonc",
            b"{\"amp.showCosts\":",
        );
        assert_eq!(
            classify(&truncated, &home),
            Some(FailureClass::PartialWrite),
            "the truncated-tail arm reads bytes, so it still runs"
        );
        let commented = settings_at(
            &home,
            "settings-jsonc",
            "settings.jsonc",
            b"// amp settings\n{\"amp.showCosts\": true} // and its costs\n",
        );
        assert_eq!(
            classify(&commented, &home),
            None,
            "a comment is not corruption, and the JSONC shape says so"
        );
    }

    /// The gap this record names rather than papers over: a `${VAR}` in a
    /// header, an argument or a URL's path parses in the file and resolves as a
    /// URL, so no shared detector sees it. The predicate does, and the test pins
    /// both halves — the predicate's answer, and the classifier's silence.
    #[test]
    fn an_unresolved_header_placeholder_is_the_named_gap() {
        let url = "https://gateway.example.com/${SRC_PATH_PREFIX}/mcp";
        let header = "Authorization: token ${SRC_ACCESS_TOKEN}";
        let empty: Vec<(String, String)> = Vec::new();
        assert!(
            Probe::url_parses(url),
            "the URL parses, which is why it is invisible"
        );
        assert_eq!(placeholder_names(url), ["SRC_PATH_PREFIX"]);
        assert_eq!(placeholder_names(header), ["SRC_ACCESS_TOKEN"]);
        assert_eq!(unresolved_placeholders(url, &empty), ["SRC_PATH_PREFIX"]);
        assert_eq!(
            unresolved_placeholders(header, &empty),
            ["SRC_ACCESS_TOKEN"]
        );
        let set = vec![("SRC_ACCESS_TOKEN".to_string(), "token-value".to_string())];
        assert!(
            unresolved_placeholders(header, &set).is_empty(),
            "a variable the shell sets is not a broken registration"
        );
        // A `${VAR}` that ate the scheme is the half the shared detector *does*
        // catch, so the two arms together cover the documented shape.
        assert!(!Probe::url_parses("${SRC_ENDPOINT}/.api/mcp/v1"));

        // And the classifier's silence over the path-position case, named.
        let (_dir, home) = temp_home();
        let artifact = settings_at(
            &home,
            "settings",
            "settings.json",
            br#"{"amp.mcpServers": {"gw": {"url": "https://gateway.example.com/${SRC_PATH_PREFIX}/mcp"}}}"#,
        );
        assert_eq!(
            classify(&artifact, &home),
            None,
            "no detector reads the shell's state yet — the reported gap"
        );
    }

    /// The two environment values Amp documents are predicates, not guesses.
    #[test]
    fn the_documented_environment_values_have_their_own_coercions() {
        assert!(access_token_is_accepted("sgamp_01a1863c-2d4b"));
        assert!(
            !access_token_is_accepted("sess_01a1863c"),
            "the short-lived session token `amp login` stores is rejected"
        );
        assert!(
            access_token_is_accepted(""),
            "unset is the client's own default"
        );
        assert!(access_token_is_accepted("  "));

        assert!(renderer_is_accepted("gles2"));
        assert!(renderer_is_accepted("vulkan"));
        assert!(
            renderer_is_accepted(" vulkan "),
            "a padded value is the value"
        );
        assert!(
            !renderer_is_accepted("gl"),
            "a renderer Amp does not name fails the desktop instead of falling back"
        );
        assert!(renderer_is_accepted(""));

        assert!(permission_matches_is_valid(
            &serde_json::json!({"command": "*"})
        ));
        assert!(
            !permission_matches_is_valid(&serde_json::json!("*")),
            "a string `matches` is refused by the editor without saving"
        );

        for value in ["http", "sse", "http-first"] {
            assert!(transport_is_accepted(value), "{value} is in the vocabulary");
        }
        for value in ["streamable-http", "stdio", "sse-only", "websocket"] {
            assert!(
                !transport_is_accepted(value),
                "{value} is a transport Amp does not name"
            );
        }
    }
}
