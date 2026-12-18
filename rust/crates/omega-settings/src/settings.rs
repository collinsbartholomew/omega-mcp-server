//! The whole configuration tree: 16 sections, one JSON file.
//!
//! Ported from `omega/internal/settings/settings.go`. Every section is
//! written out by `config init`, so a user sees the complete surface with
//! the defaults in place and only changes what they need.
//!
//! The struct shapes are 1:1 with the Go ones, including the JSON key names
//! and the `omitempty` behaviour that `Save`/`config show` reproduce (see
//! `to_json` and `to_string_array` below).

use std::collections::BTreeMap;

use crate::duration::{Duration, Size};
use crate::json::{self, Json};

/// Settings is the whole configuration tree.
///
/// Ported from `omega/internal/settings/settings.go` (`Settings`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub auto_services: AutoServices,
    pub media_fix: MediaFix,
    pub providers: Providers,
    pub feed: Feed,
    pub logging: Logging,
    pub server: Server,
    pub nvidia: NVIDIA,
    pub mcp: MCP,
    pub job: Job,
    pub update: Update,
    pub bridge: Bridge,
    pub limits: Limits,
    pub memory: Memory,
    pub clients: Clients,
    pub agents: Agents,
    /// Software is the researched inventory of every client the tool
    /// populates (AGENTS.md rule 44). One entry per software family, each
    /// carrying its per-platform config path, its MCP registration shape and
    /// its transport support, so a writer reads data instead of branching on
    /// a client name.
    pub software: Vec<SoftwareTarget>,
}

/// Agents selects the account and model the downstream coding agents default
/// to (Codex's `model_provider`/`model`, goose's `active_provider`/`model`,
/// and the model the Crush allowlist marks as its primary). Both fields are
/// optional: when empty the historical behaviour applies (the first account
/// by id and that account's family primary model).
///
/// Ported from `omega/internal/settings/settings.go` (`Agents`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agents {
    /// DefaultAccount is a discovered provider id (for example
    /// "tokenharbor5").
    pub default_account: String,
    /// DefaultModel is a bare model id without the `"<provider>/"` prefix
    /// (for example `"deepseek-v4.1-flash:free"`). It must appear in that
    /// account's allowlist. Empty falls back to the account's family
    /// primary model, then to the first allowlist entry.
    pub default_model: String,
    /// Persistent is the permanent roster of named agents the tool
    /// dispatches to. Each entry pins an account and a model, so a given
    /// piece of work always runs on the same key (and its quota) instead of
    /// whichever account the rotation happens to pick.
    pub persistent: Vec<PersistentAgent>,
}

/// PersistentAgent is one permanently registered agent identity.
///
/// Ported from `omega/internal/settings/settings.go` (`PersistentAgent`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PersistentAgent {
    /// Name is the handle used to dispatch to this agent.
    pub name: String,
    /// Purpose describes what the agent is for, for the roster listing.
    pub purpose: String,
    /// Account is a discovered provider id ("nvidia1", "hms3"). Empty means
    /// the rotation picks the account.
    pub account: String,
    /// Model is the model id the agent runs on, family-qualified for the
    /// family the account belongs to
    /// ("nvidia/thinkingmachines/inkling-2-small").
    pub model: String,
    /// Tier is "primary" (default) for the heavy models and "quick" for the
    /// fast cheap ones; it documents intent and gates the roster listing.
    pub tier: String,
}

/// Clients toggles the native config writers for external coding agents.
/// ClaudeTarget is Claude Code's `settings.json`, whose env block carries
/// `ANTHROPIC_BASE_URL` and `ANTHROPIC_AUTH_TOKEN` for a non-Anthropic
/// endpoint.
///
/// Ported from `omega/internal/settings/settings.go` (`Clients`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clients {
    pub crush: CrushTarget,
    pub codex: CodexTarget,
    pub hermes: HermesTarget,
    pub antigravity: AntigravityTarget,
    pub goose: GooseTarget,
    /// Claude is Claude Code's settings.json env block (its only supported
    /// non-Anthropic endpoint mechanism) plus an optional MCP registration.
    pub claude: ClaudeTarget,
    /// DeepAICode is the deepai-code app's embedded pi agent: Omega keeps
    /// `~/.pi/agent/models.json` (model metadata with `$VAR` key references)
    /// and `auth.json` (the literal credentials) in sync with the same
    /// catalog the Crush allowlists use. The app itself reads and rewrites
    /// these files, so the writer merges instead of replacing, and never
    /// writes a key into models.json.
    pub deepai_code: DeepAICodeTarget,
}

/// DeepAICodeTarget is the pi agent directory of the deepai-code app, which
/// loads `<agentDir>/models.json` and `<agentDir>/auth.json` at startup.
///
/// Ported from `omega/internal/settings/settings.go` (`DeepAICodeTarget`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeepAICodeTarget {
    pub enabled: bool,
    /// Path is the agent directory (`~/.pi/agent`).
    pub path: String,
    /// Rotation selects how credentials are used: "bridge" (default) points
    /// this client at the local bridge; "direct" registers one provider per
    /// account against the family's own endpoint.
    pub rotation: String,
}

/// ClaudeTarget is Claude Code's settings env block.
///
/// Ported from `omega/internal/settings/settings.go` (`ClaudeTarget`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClaudeTarget {
    pub enabled: bool,
    /// Path is `~/.claude/settings.json`.
    pub path: String,
    /// BaseURL overrides the bridge endpoint (empty = the local bridge).
    pub base_url: String,
    /// MCP registers the omega MCP server (bridge mcp) in the same file.
    pub mcp: bool,
    /// OnlyIfInstalled skips writing when the directory does not exist yet.
    pub only_if_installed: bool,
}

/// CrushTarget is the Crush rc file the daemon owns. RequestTimeout is the
/// per-request gateway timeout Crush applies to every provider.
///
/// Ported from `omega/internal/settings/settings.go` (`CrushTarget`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CrushTarget {
    pub enabled: bool,
    pub path: String,
    pub request_timeout: Duration,
    pub only_if_installed: bool,
    /// Rotation selects how credentials are used: "bridge" (default) points
    /// this client at the local bridge, which holds the keys and rotates
    /// them; "direct" points it at the family's own endpoint without
    /// rotation.
    pub rotation: String,
}

/// ClientTarget is the shared shape of the simple path clients.
///
/// Ported from `omega/internal/settings/settings.go` (`ClientTarget`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientTarget {
    pub enabled: bool,
    pub path: String,
    pub only_if_installed: bool,
}

/// SoftwareTarget is one researched software family in `settings.software`:
/// a client the tool populates with every available provider (AGENTS.md rule
/// 44) and registers its one MCP server in.
///
/// The inventory is `rust/configs/software.40.md` (41 rows), the per-client
/// research is `rust/docs/software/<slug>/`, and the MCP registration shapes
/// are `rust/verify/research/PLUGIN-MCP-SURFACE.md`. Every field below is a
/// settings datum, never a branch in a writer (AGENTS.md rule 8, rule 39 and
/// rule 50: "tools of the same kind must have the same topology"), so adding
/// a 42nd client is a new entry here and not a new `match` arm somewhere.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoftwareTarget {
    /// Slug is the `rust/docs/software/<slug>/` folder name, which is also
    /// the stable identity of the entry. It never changes when the display
    /// name does.
    pub slug: String,
    /// Name is the client's own display name ("Claude Code", "avante.nvim").
    pub name: String,
    /// Enabled is the writer switch. A client whose config path is not
    /// established ships with this false rather than missing: rule 44 wants
    /// every client present, and an entry that says "not established" is
    /// honest where a missing entry is invisible.
    pub enabled: bool,
    /// ConfigPathLinux is the user-global config path on Linux. `~` is
    /// expanded by the writer against the running user's home, so no entry
    /// carries an absolute path from a developer machine (AGENTS.md rule
    /// 26 and rule 54).
    pub config_path_linux: String,
    /// ConfigPathDarwin is the same on macOS.
    pub config_path_darwin: String,
    /// ConfigPathWindows is the same on Windows; `%USERPROFILE%` and
    /// `%APPDATA%` are expanded by the writer.
    pub config_path_windows: String,
    /// Format is the file's wire format: `json`, `jsonc`, `toml`, `yaml`,
    /// `lua`, `env`, `sqlite` or `app-store`. A writer picks its renderer
    /// from this, not from the slug.
    pub format: String,
    /// McpKey is the key an MCP server registration lands under:
    /// `mcpServers` (the 21-member shared cluster), `context_servers` (Zed's
    /// only difference), `extensions` (goose), `mcp_servers` (Codex's TOML
    /// tables), `mcp` (Crush and Kilo Code), or empty for a client with no
    /// file-shaped MCP store.
    pub mcp_key: String,
    /// McpVerdict is the PLUGIN-MCP-SURFACE.md automation verdict: `FILE`
    /// (the tool can write it), `CLI` (a documented `… mcp add` channel),
    /// `MARKETPLACE-GUI` (an operator action, with the dialog named),
    /// `NONE` (established absence of an MCP surface) or `UNKNOWN` (nothing
    /// recorded, with what was checked named in the research).
    pub mcp_verdict: String,
    /// FileInstallable is true for the 25 FILE clients: the ones whose MCP
    /// registration is a file the tool can merge into without an operator.
    pub file_installable: bool,
    /// Transports are the MCP transports the client accepts: any of `stdio`,
    /// `sse`, `streamable_http`. Goose is the documented case that excludes
    /// `sse` ("migrate old SSE configurations to streamable_http").
    pub transports: Vec<String>,
    /// ProjectPath is the project-scoped config file where the client has
    /// one (`.mcp.json`, `.cursor/mcp.json`, `.trae/mcp.json`, …). Empty
    /// means user-global only. The writer defaults to the user-global file
    /// and touches a project file only when the operator asks, because
    /// several clients refuse a project file that chooses credentials.
    pub project_path: String,
    /// OnlyIfInstalled skips writing when the client is not present.
    pub only_if_installed: bool,
    /// Rotation selects how credentials are used: "bridge" (default) points
    /// this client at the local bridge, which holds the keys and rotates
    /// them; "direct" points it at the family's own endpoint without
    /// rotation.
    pub rotation: String,
    /// Notes carries the documented uniqueness case a client needs, cited to
    /// the research that establishes it (AGENTS.md rule 6: a branch that is
    /// genuinely unique must be documented where it is). Empty means the
    /// client follows the shared shape with no exception.
    pub notes: String,
}

/// CodexTarget is Codex's `config.toml` plus the ChatGPT-plan accounts. Those
/// accounts log in with OAuth (`codex login`) instead of carrying a
/// `<FAMILY>_AGENT_<N>` key, so the writer only emits their provider table
/// (`requires_openai_auth`) and a matching profile; the model list comes
/// from the same allowlist as every other account when one exists.
///
/// Ported from `omega/internal/settings/settings.go` (`CodexTarget`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CodexTarget {
    pub enabled: bool,
    pub path: String,
    pub chatgpt_accounts: Vec<String>,
    /// BaseURL overrides the endpoint Codex is pointed at. Empty means the
    /// Omega bridge on this host, which is what speaks the Responses API
    /// Codex requires. The bridge needs its own auth token, so it is
    /// exported here.
    pub base_url: String,
    /// ReasoningEffort is written as a top-level `model_reasoning_effort`
    /// when set (leaf effort, for example "high"); empty leaves Codex's
    /// default.
    pub reasoning_effort: String,
    /// Model overrides the top-level model line for this client only: a
    /// bare model id ("gpt-6-luna") or a family-qualified one
    /// ("coarena/gpt-6-luna"). Empty inherits the global agents setting.
    pub model: String,
    pub only_if_installed: bool,
    /// Rotation selects how credentials are used: "bridge" (default)
    /// rotates the account keys on limit reached; "direct" points this
    /// client at the family's own endpoint without rotation (only possible
    /// for families whose wire API the client speaks).
    pub rotation: String,
}

/// GooseTarget is goose's declarative custom-provider directory (one JSON
/// file per account under `~/.config/goose/custom_providers`).
///
/// Ported from `omega/internal/settings/settings.go` (`GooseTarget`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GooseTarget {
    pub enabled: bool,
    pub dir: String,
    pub only_if_installed: bool,
    /// Rotation selects how credentials are used: "bridge" (default) points
    /// this client at the local bridge; "direct" registers one provider per
    /// account against the family's own endpoint.
    pub rotation: String,
}

/// HermesTarget is hermes's `config.yaml` and its companion `.env`.
///
/// Ported from `omega/internal/settings/settings.go` (`HermesTarget`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HermesTarget {
    pub enabled: bool,
    pub path: String,
    pub env_path: String,
    /// Model overrides hermes's active model for this client only (bare or
    /// family-qualified); empty inherits the global agents setting.
    pub model: String,
    pub only_if_installed: bool,
    /// Rotation selects how credentials are used: "bridge" (default)
    /// rotates the account keys on limit reached; "direct" points this
    /// client at the family's own endpoint without rotation (only possible
    /// for families whose wire API the client speaks).
    pub rotation: String,
}

/// AntigravityTarget is the Antigravity (Gemini CLI) MCP config.
///
/// Ported from `omega/internal/settings/settings.go` (`AntigravityTarget`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AntigravityTarget {
    pub enabled: bool,
    pub path: String,
    /// GeminiBaseURL, when set, also configures the CLI's
    /// Gemini-compatible endpoint (customModelsConfig) to point at the
    /// Omega bridge.
    pub gemini_base_url: String,
    /// SettingsPath is the CLI's own settings.json. It is explicit because
    /// deriving it from the MCP config path breaks when the user overrides
    /// that path.
    pub settings_path: String,
    /// Model overrides the default model advertised to this client; empty
    /// inherits the global agents setting.
    pub model: String,
    pub only_if_installed: bool,
    /// Rotation selects how credentials are used: "bridge" (default)
    /// rotates the account keys on limit reached; "direct" points this
    /// client at the family's own endpoint without rotation (only possible
    /// for families whose wire API the client speaks).
    pub rotation: String,
}

/// Memory configures the MCP context-management store: the hidden
/// PROGRESS.md ledger and the compaction policy.
///
/// Ported from `omega/internal/settings/settings.go` (`Memory`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Memory {
    pub enabled: bool,
    pub dir: String,
    pub redact: bool,
    pub compaction: MemoryCompaction,
}

/// MemoryCompaction is the compaction policy of the memory store.
///
/// Ported from `omega/internal/settings/settings.go` (`MemoryCompaction`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryCompaction {
    pub after_turns: i64,
    pub token_budget_pct: i64,
    pub token_budget_tokens: i64,
    pub keep_turns: i64,
    pub tool_output_cap_bytes: i64,
    pub strategy: String,
    pub model: String,
}

/// Limits configures real-time limit tracking: the daemon notices when a
/// model or an account/key is rate-limited or out of quota, updates the
/// client configs accordingly, and keeps re-checking until the limit lifts.
/// The bridge consumes the same state to rotate keys.
///
/// Ported from `omega/internal/settings/settings.go` (`Limits`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limits {
    pub enabled: bool,
    /// MonitorInterval is the re-check cadence while at least one limit is
    /// active (a cheaper cadence than the full cycle).
    pub monitor_interval: Duration,
    /// ModelCooldown is the fallback pause for a model-level limit when the
    /// provider did not send Retry-After.
    pub model_cooldown: Duration,
    /// AccountCooldown is the fallback pause for an account-level limit.
    pub account_cooldown: Duration,
    /// HonorRetryAfter uses the provider's Retry-After header when present.
    pub honor_retry_after: bool,
    /// DropLimitedModels removes limited models from the client configs
    /// until the limit lifts (otherwise they stay listed and fail at call
    /// time).
    pub drop_limited_models: bool,
}

/// Bridge is the in-process provider bridge: an OpenAI-compatible and
/// Gemini-compatible HTTP surface plus an MCP server that lets any client
/// use the managed accounts, with per-model key rotation.
///
/// Ported from `omega/internal/settings/settings.go` (`Bridge`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bridge {
    pub enabled: bool,
    pub bind: String,
    pub port: i64,
    pub auth_token: String,
    /// AllowAnonymous lets the bridge start with an empty auth_token. It is
    /// off by default: a token is mandatory, fail closed.
    pub allow_anonymous: bool,
    /// Rotation is the account selection strategy: least_used, round_robin
    /// or sticky.
    pub rotation: String,
    /// Cooldown pauses an account after a 429/403 from that account.
    pub cooldown: Duration,
    /// CallTimeout bounds how long one non-streaming upstream call may take
    /// before it is abandoned.
    pub call_timeout: Duration,
    /// How long one attempt may take to receive response headers, bounded
    /// separately from `call_timeout` so a single hung account cannot consume
    /// the whole request budget.
    pub header_timeout: Duration,
    /// WarmupBudget bounds the per-account warmup: the connect plus one cheap
    /// answer the bridge spends to learn whether a key still works.
    pub warmup_budget: Duration,
    /// OverloadBench is the short stand-down after an overload (a busy queue)
    /// on one account.
    pub overload_bench: Duration,
    /// ThrottleGate is how long an (account, model) pair stands down after a
    /// rate-limit throttle that carries no `Retry-After`: the provider's own
    /// gate "opens in less that 5s" (the operator's measurement), which is
    /// also how long the rate-limit queue holds a request before offering the
    /// pair again. A provider that states its own wait has that honoured at
    /// face value instead.
    pub throttle_gate: Duration,
    /// LimitQueue is the rate-limit queue's deadline: the most one request
    /// may be held waiting for a throttled pair's gate to open before it
    /// takes the rotation path the bridge always took (relay the limit, or
    /// the bridge's own envelope).
    pub limit_queue: Duration,
    /// LimitQueueCapacity bounds how many requests may wait in the rate-limit
    /// queue at once, process-wide. Past it a request is not held at all — it
    /// takes the rotation path immediately, which is the behaviour the bridge
    /// always had. `0` turns the queue off.
    pub limit_queue_capacity: i64,
    /// LimitQueueRetries bounds how many times one request may be re-offered
    /// to a pair after a throttle, on top of the first attempt: a provider
    /// that answers 429 on every re-offer cannot make the bridge spend
    /// unbounded provider calls on one request (rule 16).
    pub limit_queue_retries: i64,
    /// AcceptPoll is how long an accept call waits for a connection before it
    /// returns so the loop can re-check the stop flag.
    pub accept_poll: Duration,
    /// MaxConnections bounds how many connections may be in flight at once;
    /// above it the bridge answers 503 with `Retry-After` instead of parking
    /// another thread.
    pub max_connections: i64,
    /// ReadTimeout bounds how long one connection may take to deliver its
    /// request.
    pub read_timeout: Duration,
    /// WriteTimeout bounds how long a buffered answer may take to reach the
    /// client.
    pub write_timeout: Duration,
    /// RosterTTL is how long a roster entry is remembered as "served before".
    pub roster_ttl: Duration,
    /// ModelsTimeout bounds one models-endpoint fetch during a catalog
    /// refresh.
    pub models_timeout: Duration,
    /// Models overrides providers.models for bridge catalog only: inherit,
    /// free_only or all.
    pub models: String,
    pub mcp: MCPBridge,
}

/// MCPBridge is the bridge's own MCP server configuration.
///
/// Ported from `omega/internal/settings/settings.go` (`MCPBridge`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MCPBridge {
    pub enabled: bool,
    /// Transport is "stdio" or "http".
    pub transport: String,
}

/// Update configures self-updating. The manifest URL points at a
/// `latest.json` release asset (or a GitHub releases API endpoint); an empty
/// URL disables checking even when Enabled is true.
///
/// Ported from `omega/internal/settings/settings.go` (`Update`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Update {
    pub enabled: bool,
    pub manifest_url: String,
    pub check_interval: Duration,
    pub auto_apply: bool,
    pub allow_prerelease: bool,
    pub require_checksum: bool,
    /// PublicKey pins the release signing key. When it is set, an update
    /// whose signature does not verify against it is refused before it is
    /// applied; when it is empty the checksum is the only verification and
    /// the update says so. `omega-auto-services update keygen` prints a
    /// keypair, and the public half belongs here.
    pub public_key: String,
}

/// AutoServices configures the probing daemon and the config writers.
///
/// Ported from `omega/internal/settings/settings.go` (`AutoServices`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutoServices {
    /// ProbingEnabled=false makes the daemon media-fix only: no provider
    /// requests, no allowlist rewrites.
    pub probing_enabled: bool,
    pub base_url: String,
    pub interval: Duration,
    pub model_list_refresh_interval: Duration,
    pub probe_timeout: Duration,
    pub provider_timeout: Duration,
    pub full_rerun_interval: Duration,
    pub models_timeout: Duration,
    pub media_probe_timeout: Duration,
    pub concurrency: i64,
    pub max_probe_concurrency: i64,
    pub healthy_recheck_interval: Duration,
    pub media_recheck_interval: Duration,
    pub overload_cooldown: Duration,
    pub config_dir: String,
    pub state_dir: String,
    pub goose: Goose,
    pub zed: Client,
    /// ReloadInterval is how often the running daemon checks the settings
    /// file for changes. Zero disables live reload.
    pub reload_interval: Duration,
}

/// Client is a downstream consumer of the model lists (Zed).
///
/// Ported from `omega/internal/settings/settings.go` (`Client`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Client {
    pub enabled: bool,
    /// Path is the Zed settings file.
    pub path: String,
    /// BaseURL is kept for compatibility with settings files written when
    /// the pi/deepai-code writer used this struct; it is ignored now.
    pub base_url: String,
    /// Rotation selects how credentials are used: "bridge" (default) points
    /// this client at the local bridge; "direct" registers one provider per
    /// account against the family's own endpoint.
    pub rotation: String,
}

/// Goose is the goose client configuration of the daemon.
///
/// Ported from `omega/internal/settings/settings.go` (`Goose`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Goose {
    pub config_dir: String,
    pub provider_name: String,
}

/// MediaFix controls the session image fixer.
///
/// Ported from `omega/internal/settings/settings.go` (`MediaFix`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaFix {
    /// SanitizeControls removes NUL/C0 control bytes from stored messages.
    pub sanitize_controls: bool,
    pub enabled: bool,
    pub keep: i64,
    pub threshold: i64,
    pub interval: Duration,
    pub max_db_bytes: Size,
    /// MaxControlRowsPerSweep caps the control-byte scan at this many
    /// messages per database per sweep. A cleaned message stops matching
    /// the scan predicate, so successive sweeps walk forward through the
    /// backlog instead of holding every poisoned message of a large
    /// database in memory at once.
    pub max_control_rows_per_sweep: i64,
    pub db_roots: Vec<String>,
}

/// Providers describes the account families and where credentials come from.
///
/// Ported from `omega/internal/settings/settings.go` (`Providers`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Providers {
    /// KeysFile is an optional KEY=VALUE file consulted after the
    /// environment.
    pub keys_file: String,
    /// MaxAccounts bounds the `<FAMILY>_AGENT_<N>` scan.
    pub max_accounts: i64,
    /// Models is the registration policy: free_only (default) keeps only
    /// free models on free accounts, all also registers paid models on paid
    /// accounts.
    pub models: String,
    /// TierRecheckInterval controls how often account tiers are refreshed.
    pub tier_recheck_interval: Duration,
    /// Accounts lets a user keep keys in the settings file itself, keyed by
    /// variable name (NVIDIA_AGENT_1, TOKENHARBOR_AGENT_2, ...). The process
    /// environment always wins over this map.
    pub accounts: BTreeMap<String, String>,
    pub families: Vec<Family>,
}

/// The free-id marker a family carries when nothing in `defaults.rs` says
/// otherwise: the `:free` spelling, which is what every family whose
/// `free_suffix` is true does today, so pinning the marker as a settings
/// datum changes no shipped family's behaviour.
///
/// The empty string and "none" are the "this family marks nothing" values
/// (NVIDIA serves every model free, so an id needs no marker); "-free" and
/// "both" are the other conventions a probed catalog has been seen to use.
pub const FREE_MARKER_DEFAULT: &str = ":free";

/// The `-free` spelling: a family whose probed catalog marks free ids with a
/// dash and never a colon. ZenMux is the shipped case — its catalog carries
/// `z-ai/glm-4.7-flash-free` and `z-ai/glm-4.6v-flash-free`
/// (`rust/docs/providers/ZENMUX/`, corrected 2026-12-14).
pub const FREE_MARKER_DASH: &str = "-free";

/// The "both spellings" value: a family whose catalog publishes the `-free`
/// and `:free` markers side by side, so a consumer must accept either.
/// TokenRouter is the shipped case — its sitemap carries
/// `deepseek/deepseek-v4.1-flash-1017-free` AND
/// `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`, both at $0.0000
/// (`rust/docs/providers/TOKENROUTER/`, corrected 2026-12-14).
pub const FREE_MARKER_BOTH: &str = "both";

/// Family is one account family (NVIDIA, Token Harbor, ...).
///
/// Ported from `omega/internal/settings/settings.go` (`Family`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Family {
    pub prefix: String,
    pub display_name: String,
    pub key_prefix: String,
    pub base_url: String,
    pub client_base_url: String,
    pub free_only: bool,
    pub default_max_tokens: i64,
    pub primary: String,
    pub small: String,
    pub enabled: bool,
    pub legacy_glob: String,
    /// BareFirstID keeps the historical account-1 id without the number
    /// (tokenharbor, not tokenharbor1).
    pub bare_first_id: bool,
    /// UseGlobalBaseURL lets autoservices.base_url (a tunnel, for example)
    /// override this family's endpoint for probing; clients use BaseURL.
    pub use_global_base_url: bool,
    /// ReasoningEffort is emitted as `--reasoning-effort` for chat models
    /// without a toggleable reasoning surface. Empty means "max" unless
    /// FreeOnly.
    pub reasoning_effort: String,
    /// TierURL reports the account plan/tier (empty when the family is free
    /// by definition, such as NVIDIA).
    pub tier_url: String,
    /// FreeSuffix marks free models with the `:free` suffix when the
    /// provider mixes free and paid ids (Token Harbor).
    pub free_suffix: bool,
    /// FreeMarker is how this family's ids spell a free model: `""` or
    /// "none" mark nothing, `":free"`, `"-free"` and `"both" are the
    /// conventions a catalog has been probed to use.
    ///
    /// The marker is a settings datum, never a code constant (AGENTS.md
    /// rule 8 and rule 39: a provider family is a settings entry). The
    /// consumer that builds and recognises a free id is the bridge
    /// catalog's `FREE_MARKERS` table (`omega-bridge/src/catalog.rs`): it
    /// keeps a per-family row because omega-bridge deliberately imports no
    /// settings crate, so no binary reads this row today and that table is
    /// the interim source of truth (`FreeMarker::from_name` there takes a
    /// settings row unchanged). The value every family that keeps the
    /// default carries is [`FREE_MARKER_DEFAULT`], which is the spelling
    /// `free_suffix` has always meant; see `defaults.rs` for the value
    /// each shipped family carries and the probe evidence behind it.
    pub free_marker: String,
    /// HasPricing means the catalog carries per-model pricing, so free/paid
    /// can be classified from it. Without it (NVIDIA) the whole family is
    /// free.
    pub has_pricing: bool,
    /// WireAPI is the API shape clients should use for this family
    /// (chat | responses). Token Harbor exposes Responses; NVIDIA NIM does
    /// not.
    pub wire_api: String,
    /// Models overrides the global providers.models policy for this family
    /// (empty = inherit). A paid family (Coarena) needs "all", because a
    /// global free_only policy would otherwise filter its whole catalog.
    pub models: String,
    /// FreeModelsField means the tier endpoint lists the free model ids the
    /// key may call right now (Token Harbor's allowance API).
    pub free_models_field: bool,
    /// APIKeyHeader is the header name that carries the API key. Empty means
    /// the default `Authorization: Bearer`; a family whose upstream
    /// authenticates Anthropic-style (AgentRouter.org) names `x-api-key`
    /// instead, and the key is then sent as that header's bare value rather
    /// than a bearer token.
    pub api_key_header: String,
    /// ExtraHeaders are additional headers sent with every request the
    /// family's upstream needs on top of the key header. AgentRouter's
    /// /v1/models route only answers to the Claude Code wire-image headers
    /// (User-Agent, anthropic-version, anthropic-beta), so they ride along
    /// as settings data rather than a table in a consumer's source.
    pub extra_headers: BTreeMap<String, String>,
    /// Auth is how this family's credential travels, which is the datum
    /// AGENTS.md rule 15 turns on: "the auth token never travels in a URL
    /// query string except on the Gemini surface".
    ///
    /// The accepted spellings, and what each means:
    ///
    /// - `""` or `"bearer"` — `Authorization: Bearer <key>`, the default
    ///   every OpenAI-compatible surface uses;
    /// - `"header"` — the family's own header, named in [`Family::api_key_header`],
    ///   carrying the bare key with no `Bearer ` prefix (Anthropic's
    ///   `x-api-key`, Cloudflare's `cf-aig-authorization`);
    /// - `"query"` — the credential lands in a URL query string (`?key=`).
    ///   Exactly one shipped family may carry this value: GEMINI, whose
    ///   `generativelanguage.googleapis.com` contract requires it. Every
    ///   other family with this value is a rule-15 violation and
    ///   `Settings::validate` refuses it;
    /// - `"signature"` — a signed request rather than a key (AWS SigV4 on
    ///   Bedrock and OCI, Tencent's TC3-HMAC-SHA256 on Hunyuan);
    /// - `"basic"` — an HTTP Basic credential built from two secrets
    ///   (iFlytek Spark's base64 `APIKey:APISecret`);
    /// - `"none"` — the family needs no credential at all (a local runtime
    ///   on loopback, or a keyless public endpoint).
    ///
    /// Like every other field here this is a settings datum, never a branch
    /// in a consumer (AGENTS.md rule 8 and rule 39).
    pub auth: String,
    /// HealthCaveat records the case where a family's health answer is not a
    /// health answer, so a discovery step that trusts a status code reaches
    /// the wrong conclusion. It is prose, carried for the operator and for
    /// the probe, and every value traces to a dated row in
    /// `rust/docs/providers/<FAMILY>/behaviours.md`.
    ///
    /// The shapes the research found:
    ///
    /// - a retired service whose edge answers a plain-text `OK` on *every*
    ///   route (GITHUBMODELS);
    /// - a decommissioned inference API whose root still answers `200` while
    ///   every model call returns `404 40401` (HYPERBOLIC);
    /// - a gateway that charges its budget *after* the response completes, so
    ///   the request that exhausts a limit is the one that succeeds
    ///   (ENVOYGATEWAY), and a runtime that answers `429` rather than
    ///   queueing (LOCALAI).
    ///
    /// Empty means the family's health answer is a health answer.
    pub health_caveat: String,
}

/// Feed configures the model feed HTTP server and its key pool.
///
/// Ported from `omega/internal/settings/settings.go` (`Feed`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Feed {
    pub enabled: bool,
    pub port: i64,
    pub base_url: String,
    pub auth_token: String,
    pub read_timeout: Duration,
    pub write_timeout: Duration,
    pub cors_origins: Vec<String>,
    pub rate_limit_rps: i64,
    pub rate_burst: i64,
    pub max_ips: i64,
    pub key_pool: KeyPool,
}

/// KeyPool is the feed's key health pool.
///
/// Ported from `omega/internal/settings/settings.go` (`KeyPool`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyPool {
    pub cooldown: Duration,
    pub max_failures: i64,
}

/// Logging configures the log sink.
///
/// Ported from `omega/internal/settings/settings.go` (`Logging`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Logging {
    pub level: String,
    pub output: String,
}

/// Server is the HTTP server configuration.
///
/// Ported from `omega/internal/settings/settings.go` (`Server`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Server {
    pub host: String,
    pub port: i64,
    pub read_timeout: Duration,
    pub write_timeout: Duration,
}

/// NVIDIA is the NVIDIA NIM provider configuration.
///
/// Ported from `omega/internal/settings/settings.go` (`NVIDIA`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NVIDIA {
    pub api_key: String,
    pub base_url: String,
    pub timeout: Duration,
    pub max_retries: i64,
}

/// MCP is the media-mcp server configuration.
///
/// Ported from `omega/internal/settings/settings.go` (`MCP`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MCP {
    pub name: String,
    pub version: String,
    pub transport: String,
    /// Enabled is the global MCP switch. Off means no client writer
    /// registers an omega MCP server, the bridge's `mcp` command refuses to
    /// start, and the tools are only used for their side effect on the
    /// client's own model list: a config-population-only install.
    pub enabled: bool,
    /// ToolOutputCap is the per-tool-result character budget. Results larger
    /// than this are truncated with a marker, and every result has its
    /// control bytes stripped, so the server can never hand a client content
    /// that poisons its session (a single NUL makes the provider reject the
    /// whole request with 422).
    pub tool_output_cap: i64,
    /// Models scopes which models the MCP surfaces expose: a list of
    /// family-qualified ids (empty = every available model). A `"family/*"`
    /// entry admits that whole family.
    pub models: Vec<String>,
}

/// Job is the job orchestrator configuration.
///
/// Ported from `omega/internal/settings/settings.go` (`Job`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Job {
    pub worker_count: i64,
    pub queue_size: i64,
    pub max_retries: i64,
    pub retry_delay: Duration,
    pub timeout: Duration,
    pub concurrency_limit: i64,
}

impl Bridge {
    /// Resolves the bridge policy: "inherit" falls back to the provider
    /// registration policy.
    ///
    /// Ported from `omega/internal/settings/settings.go`
    /// (`Bridge.ModelPolicyEffective`).
    pub fn model_policy_effective(&self, providers: &str) -> String {
        let trimmed = self.models.trim();
        if trimmed.eq_ignore_ascii_case("inherit") || trimmed.is_empty() {
            return providers.to_string();
        }
        self.models.clone()
    }
}
/// Builds the JSON document of a settings value, field for field, in the
/// Go declaration order.
///
/// Ported from `omega/internal/settings/settings.go` (the struct tags) and
/// `omega/internal/settings/load.go` (`Save`), where `json.MarshalIndent(doc,
/// "", "  ")` writes that order with the `omitempty` rules applied.
impl Settings {
    /// Returns the JSON document for these settings.
    pub fn to_json(&self) -> Json {
        json::object(vec![
            ("autoservices".into(), self.auto_services.to_json()),
            ("media_fix".into(), self.media_fix.to_json()),
            ("providers".into(), self.providers.to_json()),
            ("feed".into(), self.feed.to_json()),
            ("logging".into(), self.logging.to_json()),
            ("server".into(), self.server.to_json()),
            ("nvidia".into(), self.nvidia.to_json()),
            ("mcp".into(), self.mcp.to_json()),
            ("job".into(), self.job.to_json()),
            ("update".into(), self.update.to_json()),
            ("bridge".into(), self.bridge.to_json()),
            ("limits".into(), self.limits.to_json()),
            ("memory".into(), self.memory.to_json()),
            ("clients".into(), self.clients.to_json()),
            ("agents".into(), self.agents.to_json()),
            (
                "software".into(),
                Json::Array(self.software.iter().map(SettingsJson::to_json).collect()),
            ),
        ])
    }
}

/// Builds the JSON document for a value, honouring the `omitempty` rules
/// the Go struct tags declare.
trait SettingsJson {
    /// Returns the JSON object for this section.
    fn to_json(&self) -> Json;
}

/// A string field: always present unless the tag says `omitempty`.
fn str_field(key: &str, value: &str, omitempty: bool) -> Option<(String, Json)> {
    if omitempty && value.is_empty() {
        return None;
    }
    Some((key.to_string(), Json::String(value.to_string())))
}

/// An integer field: always present unless the tag says `omitempty`.
fn int_field(key: &str, value: i64, omitempty: bool) -> Option<(String, Json)> {
    if omitempty && value == 0 {
        return None;
    }
    Some((key.to_string(), Json::Number(value.to_string())))
}

/// A bool field: always present unless the tag says `omitempty`.
fn bool_field(key: &str, value: bool, omitempty: bool) -> Option<(String, Json)> {
    if omitempty && !value {
        return None;
    }
    Some((key.to_string(), Json::Bool(value)))
}

/// A string-list field: always present unless the tag says `omitempty`.
///
/// Go's `encoding/json` marshals a nil slice as `null`, and the one slice in
/// this tree that is neither `omitempty` nor always populated (`mcp.models`) is
/// nil after a load that did not set it — which is what `config show` and the
/// written settings file must carry. A Rust `Vec` cannot tell "never set" from
/// "explicitly set to the empty list", so the empty case is written as `null`:
/// the nil case is the one the settings files and the parity harness use.
///
/// The trade-off is deliberate and observable in exactly one direction: a
/// hand-written file that sets the key to an explicit `[]` makes Go print `[]`
/// where this port prints `null`. Closing that gap would mean an
/// `Option<Vec<String>>` through the whole `MCP` section, and the nil case is
/// the one the generated files and the parity harness both use.
fn vec_field(key: &str, value: &[String], omitempty: bool) -> Option<(String, Json)> {
    if omitempty && value.is_empty() {
        return None;
    }
    if value.is_empty() {
        return Some((key.to_string(), Json::Null));
    }
    Some((
        key.to_string(),
        Json::Array(value.iter().map(|v| Json::String(v.clone())).collect()),
    ))
}

/// A nested section, always present (structs are not `omitempty` in the Go
/// tags of this package).
fn sub_field(key: &str, value: &impl SettingsJson) -> Option<(String, Json)> {
    Some((key.to_string(), value.to_json()))
}

/// A `Duration` field, marshalled as a quoted Go duration string.
fn duration_field(key: &str, value: Duration) -> Option<(String, Json)> {
    Some((key.to_string(), Json::String(value.to_string())))
}

/// A `Size` field, marshalled as a bare integer (`"0"` for zero).
fn size_field(key: &str, value: Size) -> Option<(String, Json)> {
    Some((key.to_string(), Json::Number(value.marshal_json())))
}

/// A `map[string]string` field. Go's `encoding/json` omits a map whose tag
/// says `omitempty` when it has no entries, and writes the surviving
/// entries with their keys sorted, which is what a `BTreeMap` iteration
/// already gives.
fn map_field(key: &str, value: &BTreeMap<String, String>) -> Option<(String, Json)> {
    if value.is_empty() {
        return None;
    }
    Some((key.to_string(), json::object_from_map(value)))
}

/// The string-map field of the providers section.
fn accounts_field(accounts: &BTreeMap<String, String>) -> Option<(String, Json)> {
    map_field("accounts", accounts)
}

impl SettingsJson for Agents {
    fn to_json(&self) -> Json {
        let mut entries: Vec<(String, Json)> = Vec::new();
        if let Some(entry) = str_field("default_account", &self.default_account, true) {
            entries.push(entry);
        }
        if let Some(entry) = str_field("default_model", &self.default_model, true) {
            entries.push(entry);
        }
        if !self.persistent.is_empty() {
            entries.push((
                "persistent".to_string(),
                Json::Array(self.persistent.iter().map(SettingsJson::to_json).collect()),
            ));
        }
        json::object(entries)
    }
}

impl SettingsJson for PersistentAgent {
    fn to_json(&self) -> Json {
        json::object(
            [
                str_field("name", &self.name, false),
                str_field("purpose", &self.purpose, true),
                str_field("account", &self.account, true),
                str_field("model", &self.model, false),
                str_field("tier", &self.tier, true),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Clients {
    fn to_json(&self) -> Json {
        json::object(
            [
                sub_field("crush", &self.crush),
                sub_field("codex", &self.codex),
                sub_field("hermes", &self.hermes),
                sub_field("antigravity", &self.antigravity),
                sub_field("goose", &self.goose),
                sub_field("claude", &self.claude),
                sub_field("deepai_code", &self.deepai_code),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for ClaudeTarget {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("path", &self.path, false),
                str_field("base_url", &self.base_url, false),
                bool_field("mcp", self.mcp, false),
                bool_field("only_if_installed", self.only_if_installed, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for DeepAICodeTarget {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("path", &self.path, false),
                str_field("rotation", &self.rotation, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for CrushTarget {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("path", &self.path, false),
                duration_field("request_timeout", self.request_timeout),
                bool_field("only_if_installed", self.only_if_installed, false),
                str_field("rotation", &self.rotation, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for CodexTarget {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("path", &self.path, false),
                vec_field("chatgpt_accounts", &self.chatgpt_accounts, true),
                str_field("base_url", &self.base_url, true),
                str_field("reasoning_effort", &self.reasoning_effort, true),
                str_field("model", &self.model, false),
                bool_field("only_if_installed", self.only_if_installed, false),
                str_field("rotation", &self.rotation, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for GooseTarget {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("dir", &self.dir, false),
                bool_field("only_if_installed", self.only_if_installed, false),
                str_field("rotation", &self.rotation, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for HermesTarget {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("path", &self.path, false),
                str_field("env_path", &self.env_path, false),
                str_field("model", &self.model, false),
                bool_field("only_if_installed", self.only_if_installed, false),
                str_field("rotation", &self.rotation, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for AntigravityTarget {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("path", &self.path, false),
                str_field("gemini_base_url", &self.gemini_base_url, true),
                str_field("settings_path", &self.settings_path, true),
                str_field("model", &self.model, false),
                bool_field("only_if_installed", self.only_if_installed, false),
                str_field("rotation", &self.rotation, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for ClientTarget {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("path", &self.path, false),
                bool_field("only_if_installed", self.only_if_installed, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for SoftwareTarget {
    fn to_json(&self) -> Json {
        json::object(
            [
                str_field("slug", &self.slug, false),
                str_field("name", &self.name, false),
                bool_field("enabled", self.enabled, false),
                str_field("config_path_linux", &self.config_path_linux, false),
                str_field("config_path_darwin", &self.config_path_darwin, false),
                str_field("config_path_windows", &self.config_path_windows, false),
                str_field("format", &self.format, false),
                str_field("mcp_key", &self.mcp_key, true),
                str_field("mcp_verdict", &self.mcp_verdict, false),
                bool_field("file_installable", self.file_installable, false),
                vec_field("transports", &self.transports, true),
                str_field("project_path", &self.project_path, true),
                bool_field("only_if_installed", self.only_if_installed, false),
                str_field("rotation", &self.rotation, false),
                str_field("notes", &self.notes, true),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Memory {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("dir", &self.dir, true),
                bool_field("redact", self.redact, false),
                sub_field("compaction", &self.compaction),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for MemoryCompaction {
    fn to_json(&self) -> Json {
        json::object(
            [
                int_field("after_turns", self.after_turns, false),
                int_field("token_budget_pct", self.token_budget_pct, false),
                int_field("token_budget_tokens", self.token_budget_tokens, false),
                int_field("keep_turns", self.keep_turns, false),
                int_field("tool_output_cap_bytes", self.tool_output_cap_bytes, false),
                str_field("strategy", &self.strategy, false),
                str_field("model", &self.model, true),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Limits {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                duration_field("monitor_interval", self.monitor_interval),
                duration_field("model_cooldown", self.model_cooldown),
                duration_field("account_cooldown", self.account_cooldown),
                bool_field("honor_retry_after", self.honor_retry_after, false),
                bool_field("drop_limited_models", self.drop_limited_models, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Bridge {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("bind", &self.bind, false),
                int_field("port", self.port, false),
                str_field("auth_token", &self.auth_token, false),
                bool_field("allow_anonymous", self.allow_anonymous, false),
                str_field("rotation", &self.rotation, false),
                duration_field("cooldown", self.cooldown),
                duration_field("call_timeout", self.call_timeout),
                duration_field("header_timeout", self.header_timeout),
                duration_field("warmup_budget", self.warmup_budget),
                duration_field("overload_bench", self.overload_bench),
                duration_field("throttle_gate", self.throttle_gate),
                duration_field("limit_queue", self.limit_queue),
                int_field("limit_queue_capacity", self.limit_queue_capacity, false),
                int_field("limit_queue_retries", self.limit_queue_retries, false),
                duration_field("accept_poll", self.accept_poll),
                int_field("max_connections", self.max_connections, false),
                duration_field("read_timeout", self.read_timeout),
                duration_field("write_timeout", self.write_timeout),
                duration_field("roster_ttl", self.roster_ttl),
                duration_field("models_timeout", self.models_timeout),
                str_field("models", &self.models, false),
                sub_field("mcp", &self.mcp),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for MCPBridge {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("transport", &self.transport, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Update {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("manifest_url", &self.manifest_url, false),
                duration_field("check_interval", self.check_interval),
                bool_field("auto_apply", self.auto_apply, false),
                bool_field("allow_prerelease", self.allow_prerelease, false),
                bool_field("require_checksum", self.require_checksum, false),
                str_field("public_key", &self.public_key, true),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for AutoServices {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("probing_enabled", self.probing_enabled, false),
                str_field("base_url", &self.base_url, false),
                duration_field("interval", self.interval),
                duration_field(
                    "model_list_refresh_interval",
                    self.model_list_refresh_interval,
                ),
                duration_field("probe_timeout", self.probe_timeout),
                duration_field("provider_timeout", self.provider_timeout),
                duration_field("full_rerun_interval", self.full_rerun_interval),
                duration_field("models_timeout", self.models_timeout),
                duration_field("media_probe_timeout", self.media_probe_timeout),
                int_field("concurrency", self.concurrency, false),
                int_field("max_probe_concurrency", self.max_probe_concurrency, false),
                duration_field("healthy_recheck_interval", self.healthy_recheck_interval),
                duration_field("media_recheck_interval", self.media_recheck_interval),
                duration_field("overload_cooldown", self.overload_cooldown),
                str_field("config_dir", &self.config_dir, false),
                str_field("state_dir", &self.state_dir, false),
                sub_field("goose", &self.goose),
                sub_field("zed", &self.zed),
                duration_field("reload_interval", self.reload_interval),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Client {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                str_field("path", &self.path, false),
                str_field("base_url", &self.base_url, true),
                str_field("rotation", &self.rotation, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Goose {
    fn to_json(&self) -> Json {
        json::object(
            [
                str_field("config_dir", &self.config_dir, false),
                str_field("provider_name", &self.provider_name, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for MediaFix {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("sanitize_controls", self.sanitize_controls, false),
                bool_field("enabled", self.enabled, false),
                int_field("keep", self.keep, false),
                int_field("threshold", self.threshold, false),
                duration_field("interval", self.interval),
                size_field("max_db_bytes", self.max_db_bytes),
                int_field(
                    "max_control_rows_per_sweep",
                    self.max_control_rows_per_sweep,
                    true,
                ),
                vec_field("db_roots", &self.db_roots, true),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Providers {
    fn to_json(&self) -> Json {
        json::object(
            [
                str_field("keys_file", &self.keys_file, false),
                int_field("max_accounts", self.max_accounts, false),
                str_field("models", &self.models, false),
                duration_field("tier_recheck_interval", self.tier_recheck_interval),
                accounts_field(&self.accounts),
                Some((
                    "families".to_string(),
                    Json::Array(self.families.iter().map(SettingsJson::to_json).collect()),
                )),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Family {
    fn to_json(&self) -> Json {
        json::object(
            [
                str_field("prefix", &self.prefix, false),
                str_field("display_name", &self.display_name, false),
                str_field("key_prefix", &self.key_prefix, false),
                str_field("base_url", &self.base_url, false),
                str_field("client_base_url", &self.client_base_url, false),
                bool_field("free_only", self.free_only, false),
                int_field("default_max_tokens", self.default_max_tokens, false),
                str_field("primary", &self.primary, true),
                str_field("small", &self.small, true),
                bool_field("enabled", self.enabled, false),
                str_field("legacy_glob", &self.legacy_glob, true),
                bool_field("bare_first_id", self.bare_first_id, true),
                bool_field("use_global_base_url", self.use_global_base_url, true),
                str_field("reasoning_effort", &self.reasoning_effort, true),
                str_field("tier_url", &self.tier_url, true),
                bool_field("free_suffix", self.free_suffix, true),
                str_field("free_marker", &self.free_marker, true),
                bool_field("has_pricing", self.has_pricing, true),
                str_field("wire_api", &self.wire_api, true),
                str_field("models", &self.models, true),
                bool_field("free_models_field", self.free_models_field, true),
                str_field("api_key_header", &self.api_key_header, true),
                map_field("extra_headers", &self.extra_headers),
                str_field("auth", &self.auth, true),
                str_field("health_caveat", &self.health_caveat, true),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Feed {
    fn to_json(&self) -> Json {
        json::object(
            [
                bool_field("enabled", self.enabled, false),
                int_field("port", self.port, false),
                str_field("base_url", &self.base_url, false),
                str_field("auth_token", &self.auth_token, false),
                duration_field("read_timeout", self.read_timeout),
                duration_field("write_timeout", self.write_timeout),
                vec_field("cors_origins", &self.cors_origins, true),
                int_field("rate_limit_rps", self.rate_limit_rps, false),
                int_field("rate_limit_burst", self.rate_burst, false),
                int_field("rate_limit_max_ips", self.max_ips, false),
                sub_field("key_pool", &self.key_pool),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for KeyPool {
    fn to_json(&self) -> Json {
        json::object(
            [
                duration_field("cooldown", self.cooldown),
                int_field("max_failures", self.max_failures, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Logging {
    fn to_json(&self) -> Json {
        json::object(
            [
                str_field("level", &self.level, false),
                str_field("output", &self.output, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Server {
    fn to_json(&self) -> Json {
        json::object(
            [
                str_field("host", &self.host, false),
                int_field("port", self.port, false),
                duration_field("read_timeout", self.read_timeout),
                duration_field("write_timeout", self.write_timeout),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for NVIDIA {
    fn to_json(&self) -> Json {
        json::object(
            [
                str_field("api_key", &self.api_key, false),
                str_field("base_url", &self.base_url, false),
                duration_field("timeout", self.timeout),
                int_field("max_retries", self.max_retries, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for MCP {
    fn to_json(&self) -> Json {
        json::object(
            [
                str_field("name", &self.name, false),
                str_field("version", &self.version, false),
                str_field("transport", &self.transport, false),
                bool_field("enabled", self.enabled, false),
                int_field("tool_output_cap", self.tool_output_cap, false),
                vec_field("models", &self.models, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

impl SettingsJson for Job {
    fn to_json(&self) -> Json {
        json::object(
            [
                int_field("worker_count", self.worker_count, false),
                int_field("queue_size", self.queue_size, false),
                int_field("max_retries", self.max_retries, false),
                duration_field("retry_delay", self.retry_delay),
                duration_field("timeout", self.timeout),
                int_field("concurrency_limit", self.concurrency_limit, false),
            ]
            .into_iter()
            .flatten()
            .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::defaults::defaults;

    /// The rendered document — what `config show` prints and what
    /// `config init` writes — carries the sections the port reads and none
    /// it does not. `database` and `storage` are gone with the sections
    /// themselves: a binary that never opens a PostgreSQL, in a port where
    /// `omega-storage` has zero dependents, must not print a section nobody
    /// reads (nor the S3 secret key inside it). Restoring either entry in
    /// `to_json` fails this test.
    #[test]
    fn the_rendered_document_has_no_removed_section() {
        let document = json::marshal_indent(&defaults("/home/test").to_json());
        for removed in ["\"database\"", "\"storage\""] {
            assert!(
                !document.contains(removed),
                "the rendered document still carries {removed}"
            );
        }

        // Every section that remains is still rendered, in the Go
        // declaration order: the removal took two sections, not the
        // renderer.
        let expected = [
            "autoservices",
            "media_fix",
            "providers",
            "feed",
            "logging",
            "server",
            "nvidia",
            "mcp",
            "job",
            "update",
            "bridge",
            "limits",
            "memory",
            "clients",
            "agents",
            "software",
        ];
        let rendered = Settings::default().to_json();
        let entries = rendered.as_object().expect("the document is an object");
        let keys: Vec<&str> = entries.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(
            keys, expected,
            "the rendered sections or their order changed"
        );
        for section in expected {
            assert!(
                document.contains(&format!("\"{section}\"")),
                "the rendered document lost the {section} section"
            );
        }
    }

    /// The `free_marker` doc comment must name the consumer that actually
    /// reads the datum. The only consumer that builds or recognises a free
    /// id is the bridge catalog's `FREE_MARKERS` table
    /// (`omega-bridge/src/catalog.rs`), which keeps its own per-family
    /// rows because omega-bridge deliberately imports no settings crate;
    /// the old sentence — "the consumer reads the row instead of a table in
    /// its own source" — described a consumer that does not exist
    /// (AGENTS.md rule 24: a document claiming a mechanism the code lacks
    /// is a defect). Restoring that sentence fails this test.
    #[test]
    fn the_free_marker_doc_comment_names_the_real_consumer() {
        let source = include_str!("settings.rs");
        let field = source
            .find("pub free_marker: String")
            .expect("the Family::free_marker field");
        let mut lines: Vec<&str> = source[..field].lines().collect();
        while lines.last().is_some_and(|line| line.trim().is_empty()) {
            lines.pop();
        }
        let mut doc: Vec<&str> = Vec::new();
        while let Some(line) = lines.last() {
            let Some(text) = line.trim_start().strip_prefix("///") else {
                break;
            };
            doc.push(text.trim());
            lines.pop();
        }
        doc.reverse();
        let comment = doc.join("\n");
        assert!(
            comment.contains("omega-bridge/src/catalog.rs"),
            "the comment must name where the consumer lives: {comment}"
        );
        assert!(
            comment.contains("FREE_MARKERS"),
            "the comment must name the consumer's table: {comment}"
        );
        assert!(
            !comment.contains("reads the row instead of a table"),
            "the removed sentence claimed a consumer that reads this row; none does: {comment}"
        );
    }
}
