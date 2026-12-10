//! The whole configuration tree: 18 sections, one JSON file.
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
    pub database: Database,
    pub storage: Storage,
    pub nvidia: NVIDIA,
    pub mcp: MCP,
    pub job: Job,
    pub update: Update,
    pub bridge: Bridge,
    pub limits: Limits,
    pub memory: Memory,
    pub clients: Clients,
    pub agents: Agents,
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

/// Database is the Postgres connection configuration.
///
/// Ported from `omega/internal/settings/settings.go` (`Database`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Database {
    pub host: String,
    pub port: i64,
    pub user: String,
    pub password: String,
    pub name: String,
    pub ssl_mode: String,
    pub max_conns: i64,
    pub max_idle_conns: i64,
}

/// Storage is the S3-compatible object storage configuration.
///
/// Ported from `omega/internal/settings/settings.go` (`Storage`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Storage {
    pub endpoint: String,
    pub access_key: String,
    pub secret_key: String,
    pub bucket: String,
    pub region: String,
    pub use_ssl: bool,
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