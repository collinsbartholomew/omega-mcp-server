//! The complete configuration with every default in place.
//!
//! Ported from `omega/internal/settings/defaults.go` (`Defaults`,
//! `DefaultsFor`, `DefaultSettings`, `Settings.Family`, `equalFold`,
//! `hermesTarget`). This is the single definition of "factory settings": the
//! file layer starts from this value, `config init` writes it out, and
//! `config reset-defaults` restores it.
//!
//! # The provider inventory is data
//!
//! `providers.families` ships **every** researched provider family, not the
//! four the port happened to grow first. The research is
//! `rust/docs/providers/<FAMILY>/` (100 folders, four documents each, every
//! row cited to a doc URL or a dated probe) and the inventory it was built
//! from is `rust/configs/providers.100.md`. AGENTS.md rule 8 and rule 39:
//! "A new provider family is a settings entry (`providers.families`), not a
//! new branch"; rule 44: "All available providers are populated into every
//! software's config."
//!
//! The rows below are therefore a table, not code: [`Seed`] is the shape one
//! family's research produces, [`PROVIDER_SEEDS`] is the table, and
//! [`default_families`] is the only thing that turns it into `Family`
//! values. Adding a family is a new row; there is no `match` anywhere.
//!
//! # The software inventory is data too
//!
//! [`default_software`] is the same treatment for the 41 researched client
//! families (`rust/configs/software.40.md`, `rust/docs/software/<slug>/`,
//! and `rust/verify/research/PLUGIN-MCP-SURFACE.md` for the MCP shapes):
//! one [`SoftwareTarget`](crate::settings::SoftwareTarget) per client with
//! its config path per platform, its MCP registration key and its transport
//! support.

use std::path::Path;

use crate::paths::{
    antigravity_mcp_path, antigravity_settings_path, claude_path, codex_path, crush_rc_path,
    deepai_code_path, goose_providers_dir, hermes_paths, join, zed_settings_path,
};
use crate::settings::{
    FREE_MARKER_BOTH, FREE_MARKER_DASH, FREE_MARKER_DEFAULT, Family, Settings, SoftwareTarget,
};

/// Returns the complete configuration with every default in place, the way
/// the Go `Defaults` does: the XDG support of `DefaultsFor` is not consulted
/// (an empty lookup answers nothing).
///
/// Ported from `omega/internal/settings/defaults.go` (`Defaults`).
pub fn defaults(home: &str) -> Settings {
    defaults_for(home, &|_: &str| String::new())
}

/// Is `Defaults` with XDG support: the config base honours
/// `XDG_CONFIG_HOME`, the state base `XDG_STATE_HOME`.
///
/// Ported from `omega/internal/settings/defaults.go` (`DefaultsFor`).
pub fn defaults_for(home: &str, lookup: &dyn Fn(&str) -> String) -> Settings {
    let config_base = non_empty(lookup("XDG_CONFIG_HOME")).unwrap_or_else(|| {
        Path::new(home)
            .join(".config")
            .to_string_lossy()
            .into_owned()
    });
    let state_base = non_empty(lookup("XDG_STATE_HOME")).unwrap_or_else(|| {
        Path::new(home)
            .join(".local")
            .join("state")
            .to_string_lossy()
            .into_owned()
    });
    let config_dir = join(&[&config_base, "crush"]);
    let state_dir = join(&[&state_base, "omega-auto-services"]);
    let mut settings = Settings::default();
    settings.auto_services = crate::settings::AutoServices {
        probing_enabled: true,
        base_url: "https://integrate.api.nvidia.com/v1".to_string(),
        interval: crate::duration::Duration(10 * 60 * 1_000_000_000),
        model_list_refresh_interval: crate::duration::Duration(30 * 1_000_000_000),
        // A probe is a tiny request, and fifteen minutes for one was a configuration
        // error with an observable cost.
        //
        // The daemon's HTTP client carries no per-attempt abort — only `timeout_global`
        // — so this value is the ONLY bound on a request already on the wire. A cycle
        // joins every provider thread before it returns, which means one probe to a
        // slow endpoint held the whole cycle for as long as its timeout allowed, and a
        // SIGTERM arriving during that window could not be honoured: the process sat
        // inside the join, systemd's stop window expired, and it was killed.
        //
        // Measured on the live system: every stop took the full eight seconds and was
        // SIGKILLed, and the journal for those eight seconds was SILENT — the process
        // was not working, it was blocked.
        //
        // Forty-five seconds is what a real probe needs. Measured on the live system:
        // qwen4 answers in 1.7s and kimi and tokenharbor in about 5.9s, so a bound
        // below six seconds fails models that are perfectly healthy — which is what
        // a five-second setting did, turning every cycle into a failure and a
        // re-probe. Ninety is generous; forty-five clears what is measured with room
        // for a slow endpoint and stays a third of what the fifteen minutes cost.
        probe_timeout: crate::duration::Duration(45 * 1_000_000_000),
        provider_timeout: crate::duration::Duration(45 * 1_000_000_000),
        full_rerun_interval: crate::duration::Duration(24 * 60 * 60 * 1_000_000_000),
        models_timeout: crate::duration::Duration(60 * 1_000_000_000),
        // One modality probe (image/audio/video) gets its own deadline:
        // media models answer slowly, and a hung endpoint must not hold a
        // provider slot for the whole cycle. Go reaches 5m through its
        // environment overlay default; the port carries it here, where the
        // file default lives, so a settings-file-only install gets the same
        // bound.
        media_probe_timeout: crate::duration::Duration(5 * 60 * 1_000_000_000),
        concurrency: 3,
        max_probe_concurrency: 6,
        healthy_recheck_interval: crate::duration::Duration(60 * 60 * 1_000_000_000),
        media_recheck_interval: crate::duration::Duration(6 * 60 * 60 * 1_000_000_000),
        overload_cooldown: crate::duration::Duration(2 * 60 * 1_000_000_000),
        config_dir,
        state_dir,
        goose: crate::settings::Goose {
            // The platform-aware resolver, not a hand-rolled Unix path: it
            // honours `GOOSE_PATH_ROOT` and answers
            // `%APPDATA%\Block\goose\config\custom_providers` on Windows, the
            // same directory `clients.goose.dir` below resolves to.
            config_dir: goose_providers_dir(home),
            provider_name: "nvidia_nim".to_string(),
        },
        zed: crate::settings::Client {
            enabled: true,
            path: zed_settings_path(home, lookup),
            rotation: "bridge".to_string(),
            ..Default::default()
        },
        reload_interval: crate::duration::Duration(30 * 1_000_000_000),
        ..Default::default()
    };
    settings.media_fix = crate::settings::MediaFix {
        sanitize_controls: true,
        enabled: true,
        keep: 1,
        threshold: 2,
        interval: crate::duration::Duration(60 * 1_000_000_000),
        // Skip databases larger than this (0 = no limit). Set to 256 MiB to
        // bound sweep cost while still allowing normal-sized databases.
        max_db_bytes: crate::duration::Size(268435456),
        // One sweep of a backlog this size keeps memory flat; a database
        // with more poisoned messages is finished over the next sweeps.
        max_control_rows_per_sweep: 2000,
        ..Default::default()
    };
    settings.providers = crate::settings::Providers {
        max_accounts: 99,
        models: "free_only".to_string(),
        tier_recheck_interval: crate::duration::Duration(60 * 60 * 1_000_000_000),
        families: default_families(),
        ..Default::default()
    };
    settings.feed = crate::settings::Feed {
        port: 8090,
        read_timeout: crate::duration::Duration(30 * 1_000_000_000),
        write_timeout: crate::duration::Duration(30 * 1_000_000_000),
        rate_limit_rps: 100,
        rate_burst: 200,
        max_ips: 10000,
        key_pool: crate::settings::KeyPool {
            cooldown: crate::duration::Duration(5 * 60 * 1_000_000_000),
            max_failures: 3,
        },
        ..Default::default()
    };
    settings.logging = crate::settings::Logging {
        level: "info".to_string(),
        output: "stderr".to_string(),
    };
    settings.server = crate::settings::Server {
        host: "127.0.0.1".to_string(),
        port: 8080,
        read_timeout: crate::duration::Duration(30 * 1_000_000_000),
        write_timeout: crate::duration::Duration(30 * 1_000_000_000),
    };
    settings.nvidia = crate::settings::NVIDIA {
        base_url: "https://ai.api.nvidia.com".to_string(),
        timeout: crate::duration::Duration(120 * 1_000_000_000),
        max_retries: 3,
        ..Default::default()
    };
    settings.mcp = crate::settings::MCP {
        name: "omega-media-mcp".to_string(),
        version: "1.0.0".to_string(),
        transport: "stdio".to_string(),
        tool_output_cap: 30000,
        enabled: true,
        ..Default::default()
    };
    settings.job = crate::settings::Job {
        worker_count: 4,
        queue_size: 100,
        max_retries: 3,
        retry_delay: crate::duration::Duration(5 * 1_000_000_000),
        timeout: crate::duration::Duration(60 * 60 * 1_000_000_000),
        concurrency_limit: 10,
    };
    settings.update = crate::settings::Update {
        enabled: true,
        check_interval: crate::duration::Duration(6 * 60 * 60 * 1_000_000_000),
        auto_apply: true,
        require_checksum: true,
        ..Default::default()
    };
    settings.limits = crate::settings::Limits {
        enabled: true,
        monitor_interval: crate::duration::Duration(5 * 60 * 1_000_000_000),
        model_cooldown: crate::duration::Duration(15 * 60 * 1_000_000_000),
        account_cooldown: crate::duration::Duration(30 * 60 * 1_000_000_000),
        honor_retry_after: true,
        drop_limited_models: true,
    };
    settings.clients = default_clients(home);
    settings.software = default_software();
    settings.memory = crate::settings::Memory {
        enabled: true,
        redact: true,
        compaction: crate::settings::MemoryCompaction {
            after_turns: 20,
            token_budget_pct: 70,
            token_budget_tokens: 90000,
            keep_turns: 5,
            tool_output_cap_bytes: 8192,
            strategy: "model".to_string(),
            ..Default::default()
        },
        ..Default::default()
    };
    settings.bridge = crate::settings::Bridge {
        // The bridge is the default routing for every client (one endpoint,
        // one credential, rotation for free), so it ships enabled on
        // loopback. An operator who does not want it sets
        // `bridge.enabled=false`; when it is enabled and no auth token is
        // set, the loader mints one and pins it in the settings file
        // (`ensure_bridge_token` in `load.rs`), so no setup step is needed.
        enabled: true,
        bind: "127.0.0.1".to_string(),
        port: 8091,
        rotation: "least_used".to_string(),
        cooldown: crate::duration::Duration(2 * 60 * 1_000_000_000),
        // The tunables carry the bridge's own code defaults, so an operator who
        // writes none of them gets exactly the behaviour the bridge has always had.
        call_timeout: crate::duration::Duration(5 * 60 * 1_000_000_000),
        // How long ONE attempt may take to receive response headers. Distinct
        // from `call_timeout`, which bounds the whole request: a model asked for
        // 8,192 tokens on a slow upstream legitimately takes minutes to finish a
        // body, and that is not the same question as "is anything answering".
        //
        // Without this bound a single hung account consumed the entire five
        // minutes while the client waited, and with rotation across accounts the
        // wait compounded — which is what the operator saw as the bridge taking
        // minutes to serve. Headers arrive in single-digit seconds on every
        // provider the tool serves; thirty seconds is generous for the question
        // and it caps what one dead account can cost before rotation moves on.
        header_timeout: crate::duration::Duration(30 * 1_000_000_000),
        warmup_budget: crate::duration::Duration(30 * 1_000_000_000),
        overload_bench: crate::duration::Duration(30 * 1_000_000_000),
        // The rate-limit queue: the operator's measurement is that the
        // provider's rate-limit gate "opens in less that 5s", so five
        // seconds is the gate a stated-hint-less throttle stands down for,
        // fifteen seconds the deadline a request may be held for, sixty-four
        // the number of requests that may wait at once (comfortably above
        // the operator's 40 concurrent agents, and a hard bound past which
        // the queue degrades to the rotation path), and two the re-offers
        // one request may spend.
        throttle_gate: crate::duration::Duration(5 * 1_000_000_000),
        limit_queue: crate::duration::Duration(15 * 1_000_000_000),
        limit_queue_capacity: 64,
        limit_queue_retries: 2,
        accept_poll: crate::duration::Duration(1_000_000_000),
        max_connections: 512,
        read_timeout: crate::duration::Duration(60 * 1_000_000_000),
        write_timeout: crate::duration::Duration(60 * 1_000_000_000),
        roster_ttl: crate::duration::Duration(24 * 60 * 60 * 1_000_000_000),
        models_timeout: crate::duration::Duration(60 * 1_000_000_000),
        models: "inherit".to_string(),
        mcp: crate::settings::MCPBridge {
            enabled: true,
            transport: "stdio".to_string(),
        },
        ..Default::default()
    };
    settings
}

/// One researched provider family: the data a `providers.families` entry
/// needs, and nothing else.
///
/// Every field traces to `rust/docs/providers/<prefix>/` (README identity
/// table, `status-codes.md`, `messages.md`, `behaviours.md`) and to the
/// matching row of `rust/configs/providers.100.md`. Fields the research does
/// not establish are left at the [`SEED_BLANK`] zero, which is why this is a
/// table of rows and not a struct with 100 required arguments: rule 38
/// forbids inventing a model id, a tier or a capability the probe never saw.
#[derive(Clone, Copy, Debug)]
struct Seed {
    /// The `<PREFIX>_AGENT_<n>` environment stem (AGENTS.md rule 45) and the
    /// identity `load.rs` anchors a file entry on.
    prefix: &'static str,
    display_name: &'static str,
    /// The literal prefix of the family's keys, empty when the vendor
    /// documents none. Prose from the inventory ("none documented") is not a
    /// prefix and is never shipped as one.
    key_prefix: &'static str,
    base_url: &'static str,
    /// The OpenAI-compatible wire shape: `"chat"`, `"responses"`, or empty
    /// for a family whose documented surface is neither (Anthropic Messages,
    /// Google's native `?key=` surface, watsonx, AI21, Stability, Writer).
    /// `Settings::validate` accepts only those two spellings, because the
    /// value is copied verbatim into Codex's `[model_providers]` table.
    wire_api: &'static str,
    free_suffix: bool,
    free_marker: &'static str,
    has_pricing: bool,
    tier_url: &'static str,
    /// How the credential travels; see `Family::auth`.
    auth: &'static str,
    api_key_header: &'static str,
    /// The extra headers the family's upstream needs on every request, in
    /// the order the research recorded them; empty for every family the
    /// research names none. AgentRouter's WAF is the one case that needs
    /// any: its `/v1/models` only answers to the Claude Code wire-image
    /// headers. See `Family::extra_headers`.
    extra_headers: &'static [(&'static str, &'static str)],
    /// Where the family's health answer is not a health answer; see
    /// `Family::health_caveat`.
    health_caveat: &'static str,
    /// False exactly where the research establishes the family cannot serve a
    /// request, or its base URL was never established. The flag is the only
    /// reason such a family is off — it ships as an entry like every other,
    /// so rule 44's "all available providers populated" holds and an
    /// operator's deferred family (Coarena) is one `config set` away.
    live: bool,
    /// The four fields only the pre-existing families carry. Rule 38 forbids
    /// hardcoding a model id, so no new row names one: model lists are
    /// discovered by probing.
    primary: &'static str,
    small: &'static str,
    legacy_glob: &'static str,
    use_global_base_url: bool,
    free_only: bool,
    default_max_tokens: i64,
    bare_first_id: bool,
    models: &'static str,
    free_models_field: bool,
}

/// The zero row: every field a family whose research names nothing.
const SEED_BLANK: Seed = Seed {
    prefix: "",
    display_name: "",
    key_prefix: "",
    base_url: "",
    wire_api: "",
    free_suffix: false,
    free_marker: "",
    has_pricing: false,
    tier_url: "",
    auth: "",
    api_key_header: "",
    extra_headers: &[],
    health_caveat: "",
    live: true,
    primary: "",
    small: "",
    legacy_glob: "",
    use_global_base_url: false,
    free_only: false,
    default_max_tokens: 0,
    bare_first_id: false,
    models: "",
    free_models_field: false,
};

/// The researched provider inventory: 100 families, plus one.
///
/// The four families the port shipped before the inventory existed (NVIDIA,
/// TOKENHARBOR, HMS, COARENA) keep their position and their exact values, so
/// no existing deployment's entry moves or changes meaning. The other 96
/// follow in `rust/configs/providers.100.md` row order.
///
/// AGENTROUTER is the 101st: the fifth family the Go daemon shipped
/// (`omega/internal/settings/defaults.go`), which the port's inventory
/// extension dropped. It is restored here with its live-verified evidence
/// (2026-12-17) rather than left to a settings file, so a fresh install
/// discovers the operator's `AGENTROUTER_AGENT_*` accounts like Go did.
///
/// `live: false` marks the nine families the research proves cannot serve a
/// request or never established a base URL: GITHUBMODELS (retired 30 July
/// 2026), HYPERBOLIC (inference decommissioned), YI01 (410
/// `model_service_closed`), LAMBDA (no DNS record on any candidate host),
/// ANYSCALE (Endpoints sunset, 404), VERTEXAI and WRITER (base URL unverified
/// from the build host), LIGHTNINGAI (old path 410 "moved", new path 403),
/// and COARENA (503 `maintenance_mode` on the 2026-12-13 probe, and the
/// operator's own deferral — "don't integrate yet, preparation is enough").
const PROVIDER_SEEDS: &[Seed] = &[
    // ---------------------------------------------------------------- pre-existing
    Seed {
        prefix: "NVIDIA",
        // NVIDIA marks nothing: every model the family serves is free
        // (the catalog carries no pricing and `free_suffix` is off),
        // so an id needs no marker at all. Evidence:
        // `rust/docs/providers/NVIDIA/behaviours.md` — free access is a
        // Developer-Program entitlement, `rust/configs/providers.100.md`
        // (NVIDIA row) — "Free credits by design; whole family treated
        // free (no pricing in catalog)".
        free_marker: "",
        display_name: "NVIDIA",
        key_prefix: "nvapi-",
        base_url: "https://integrate.api.nvidia.com/v1",
        primary: "nvidia/nemotron-3.5-super-vl-120b-a12b",
        small: "nvidia/nemotron-3.5-lightning-30b-a3b",
        legacy_glob: "nim*.env",
        use_global_base_url: true,
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "TOKENHARBOR",
        display_name: "Token Harbor",
        key_prefix: "thk_",
        base_url: "https://tokenharbor.ai/v1",
        free_only: true,
        default_max_tokens: 128000,
        legacy_glob: "tokenharbor*.env",
        bare_first_id: true,
        tier_url: "https://tokenharbor.ai/api/cli/free-tier",
        free_suffix: true,
        // The `:free` default: the allowance endpoint's free-model list
        // is the `:free` ids callable right now, so the docs' `:free`
        // convention matches `free_suffix`
        // (`rust/docs/providers/TOKENHARBOR/behaviours.md`).
        free_marker: FREE_MARKER_DEFAULT,
        has_pricing: true,
        wire_api: "responses",
        free_models_field: true,
        ..SEED_BLANK
    },
    Seed {
        // 100milionseek: OpenAI-compatible chat gateway. Verified
        // live: GET /v1/models (context_length, max_output_tokens,
        // price_label), POST /v1/chat/completions, and no
        // /v1/responses route, so Codex goes through the bridge
        // like every other chat-only family.
        prefix: "HMS",
        display_name: "100milionseek",
        key_prefix: "hms-",
        base_url: "https://100milionseek.top/v1",
        wire_api: "chat",
        has_pricing: true,
        free_suffix: true,
        // The `:free` default. HMS's own docs publish no free-marked id,
        // and the unmarked fallback the bridge has always applied is the
        // same spelling, so the family keeps `:free` until its catalog
        // names a different one (`rust/docs/providers/HMS/`,
        // `rust/configs/providers.100.md` — HMS row).
        free_marker: FREE_MARKER_DEFAULT,
        ..SEED_BLANK
    },
    Seed {
        // Coarena: an OpenAI-compatible gateway whose integration the
        // operator explicitly deferred ("don't integrate yet, preparation
        // is enough"), and whose 2026-12-13 live probe answered
        // `503 {"error":"maintenance_mode"}`. Both say the same thing, so
        // the entry ships with `live: false` — present, like every other
        // family, and off for exactly one reason: this flag. Turning it on
        // is `config set providers.families.<n>.enabled true` plus
        // exporting COARENA_AGENT_1, like every other family.
        prefix: "COARENA",
        display_name: "Coarena",
        // The OpenAI-compatible base is /api/v1: every client appends
        // its own /chat/completions, which only exists under the
        // version segment (the bare /api is the Anthropic SDK base
        // and answers 404 to a chat route).
        key_prefix: "coa_",
        base_url: "https://coarena.ai/api/v1",
        wire_api: "responses",
        has_pricing: true,
        // The catalog is paid; only a family-level "all" registers
        // it under a global free_only policy.
        models: "all",
        // The catalog is paid and no free-marked id was probed, so the
        // family stays on the `:free` default — the same value the
        // bridge's unmarked fallback resolves to, so nothing changes
        // (`rust/docs/providers/COARENA/behaviours.md`: "the free/paid
        // split is by model id"; `rust/configs/providers.100.md`,
        // COARENA row).
        free_marker: FREE_MARKER_DEFAULT,
        live: false,
        health_caveat: "A 503 from this family is maintenance mode, not overload: the 2026-12-13 probe answered {\"error\":\"maintenance_mode\"} on the inference route, so a bench that reads 5xx as transient would wait out a closed service. Evidence: rust/docs/providers/COARENA/, rust/configs/providers.100.md (COARENA row).",
        ..SEED_BLANK
    },
    Seed {
        // AgentRouter: the fifth family the Go daemon shipped
        // (`omega/internal/settings/defaults.go`). The port kept the four
        // families it was told to keep and dropped this one, so after the
        // binary swap no `AGENTROUTER_AGENT_*` account was ever discovered
        // and the operator's keys sat unused — "agentrouter is not working
        // at all". Verified live 2026-12-17 with the operator's own key:
        // GET https://agentrouter.org/v1/models answers 200 to the bare
        // `x-api-key` credential under the Claude Code wire-image headers
        // (the WAF in front of the upstream refuses a bearer token there),
        // and the one model the default group serves, deepseek-v4.1-flash,
        // completes on /v1/chat/completions under both auth shapes. The
        // catalog carries no per-model `endpoint` field, so unlike
        // 100milionseek's /v1/systemone there is no off-chat route to
        // honour — the standard chat surface is the whole surface.
        prefix: "AGENTROUTER",
        display_name: "AgentRouter",
        key_prefix: "sk-",
        base_url: "https://agentrouter.org/v1",
        wire_api: "chat",
        auth: "header",
        api_key_header: "x-api-key",
        extra_headers: &[
            ("User-Agent", "claude-cli/2.1.258 (external, sdk-cli)"),
            ("anthropic-version", "2023-06-01"),
            (
                "anthropic-beta",
                "max-tokens-2024-04-09,computer-use-2024-10-22,prompt-caching-2024-07-31",
            ),
        ],
        ..SEED_BLANK
    },
    // ---------------------------------------------------------------- the inventory
    Seed {
        prefix: "OPENAI",
        display_name: "OpenAI",
        key_prefix: "sk-",
        base_url: "https://api.openai.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Anthropic's surface is `/v1/messages`, not an OpenAI chat route,
        // so `wire_api` stays empty (the validator's two spellings are the
        // only values Codex accepts) and the shape is carried by `auth`:
        // the probe recorded "401 (x-api-key header required)".
        prefix: "ANTHROPIC",
        display_name: "Anthropic",
        key_prefix: "sk-ant-",
        base_url: "https://api.anthropic.com/v1",
        auth: "header",
        api_key_header: "x-api-key",
        ..SEED_BLANK
    },
    Seed {
        // The only family whose credential lands in a URL query string:
        // Google's native `generativelanguage` surface requires `?key=`.
        // AGENTS.md rule 15 names this surface as the single exception, and
        // `Settings::validate` refuses the value on any other family.
        prefix: "GEMINI",
        display_name: "Google Gemini",
        key_prefix: "AIza",
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        auth: "query",
        ..SEED_BLANK
    },
    Seed {
        // Per-resource URL: the operator completes `{region}`, `{project}`
        // and `{location}`. The pattern is from Microsoft/Google's own docs
        // but the build host could not fetch the Vertex pages (JS-only or
        // blocked), so the research records the base as UNVERIFIED and the
        // family ships disabled until a credentialed call confirms it.
        prefix: "VERTEXAI",
        display_name: "Google Vertex AI",
        base_url: "https://{region}-aiplatform.googleapis.com/v1/projects/{project}/locations/{location}/endpoints/openapi",
        wire_api: "chat",
        live: false,
        ..SEED_BLANK
    },
    Seed {
        // Azure sends the resource key in its own `api-key` header, and the
        // base is per-resource (`{resource}.openai.azure.com`) with an
        // `api-version` query the operator supplies.
        prefix: "AZUREOPENAI",
        display_name: "Azure OpenAI",
        base_url: "https://{resource}.openai.azure.com/openai",
        wire_api: "chat",
        auth: "header",
        api_key_header: "api-key",
        ..SEED_BLANK
    },
    Seed {
        // SigV4: there is no key to send, the request is signed.
        prefix: "BEDROCK",
        display_name: "AWS Bedrock",
        base_url: "https://bedrock-runtime.{region}.amazonaws.com/openai/v1",
        wire_api: "chat",
        auth: "signature",
        ..SEED_BLANK
    },
    Seed {
        prefix: "GITHUBMODELS",
        display_name: "GitHub Models",
        base_url: "https://models.github.ai/inference/v1",
        wire_api: "chat",
        live: false,
        health_caveat: "RETIRED 30 July 2026, and the retirement is invisible to a probe: the edge answers a plain-text `OK` on *every* route including POST /chat/completions, with or without a GitHub PAT, so a keyless GET /models concludes the family is alive and keyless. It is neither. Evidence: rust/docs/providers/GITHUBMODELS/behaviours.md (docs.github.com/en/github-models, fetched 2026-12-14).",
        ..SEED_BLANK
    },
    Seed {
        prefix: "CLOUDFLAREWORKERS",
        display_name: "Cloudflare Workers AI",
        base_url: "https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // A router: providers keep their own auth on provider-native
        // endpoints (`cf-aig-authorization`, and `x-api-key` for Anthropic
        // Messages), while the OpenAI-compatible route takes the Cloudflare
        // token as a bearer.
        prefix: "CLOUDFLAREGATEWAY",
        display_name: "Cloudflare AI Gateway",
        base_url: "https://gateway.ai.cloudflare.com/v1/{account_id}/{gateway_slug}/{provider}",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "XAI",
        display_name: "xAI",
        key_prefix: "xai-",
        base_url: "https://api.x.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "GROQ",
        display_name: "Groq",
        key_prefix: "gsk_",
        base_url: "https://api.groq.com/openai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "CEREBRAS",
        display_name: "Cerebras",
        key_prefix: "csk-",
        base_url: "https://api.cerebras.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Catalog carries pricing but no free-id suffix, so free/paid is
        // classified from the pricing field, never from the id.
        prefix: "SAMBANOVA",
        display_name: "SambaNova",
        key_prefix: "sk_sn-",
        base_url: "https://api.sambanova.ai/v1",
        wire_api: "chat",
        has_pricing: true,
        ..SEED_BLANK
    },
    Seed {
        prefix: "TOGETHER",
        display_name: "Together AI",
        base_url: "https://api.together.xyz/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "FIREWORKS",
        display_name: "Fireworks AI",
        key_prefix: "fw_",
        base_url: "https://api.fireworks.ai/inference/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "DEEPINFRA",
        display_name: "DeepInfra",
        base_url: "https://api.deepinfra.com/v1/openai",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "NOVITA",
        display_name: "Novita AI",
        key_prefix: "sk_",
        base_url: "https://api.novita.ai/v3/openai",
        wire_api: "chat",
        has_pricing: true,
        health_caveat: "A rejected Novita credential answers 403, not 401, so an auth-shaped check that branches on 401 misfiles every Novita rejection as a routing failure. The documented tier endpoint /v3/openai/v1/user/quota/list is dead (404), which is why this row carries no tier_url. Evidence: rust/docs/providers/NOVITA/, rust/configs/providers.100.md (NOVITA row, corrected 2026-12-13).",
        ..SEED_BLANK
    },
    Seed {
        prefix: "NEBIUS",
        display_name: "Nebius (Token Factory)",
        base_url: "https://api.studio.nebius.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "HYPERBOLIC",
        display_name: "Hyperbolic",
        base_url: "https://api.hyperbolic.xyz/v1",
        wire_api: "chat",
        live: false,
        health_caveat: "Inference decommissioned: every model call returns 404 with code 40401 (\"This inference endpoint has been decommissioned and is no longer available\"), unconditional across model, body and credential — while GET / answers 200 with a greeting, so a host-liveness probe reports the family healthy while every call fails. Evidence: rust/docs/providers/HYPERBOLIC/behaviours.md (dated probe 2026-12-14).",
        ..SEED_BLANK
    },
    Seed {
        prefix: "LAMBDA",
        display_name: "Lambda Labs",
        base_url: "https://api.lambdalabs.com/v1",
        wire_api: "chat",
        live: false,
        health_caveat: "No DNS record exists for api.lambdalabs.com, lambda-dev-api.lambdalabs.com, api.lambda.ai or api.lambdalabs.ai, so the base cannot be probed at all; Lambda's docs tree documents GPU rental, not an inference API. A connection failure here is name resolution, not an outage. Evidence: rust/docs/providers/LAMBDA/, rust/configs/providers.100.md (LAMBDA row, corrected 2026-12-13).",
        ..SEED_BLANK
    },
    Seed {
        prefix: "BASETEN",
        display_name: "Baseten",
        base_url: "https://inference.baseten.co/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "CHUTES",
        display_name: "Chutes AI",
        key_prefix: "cpk_",
        base_url: "https://llm.chutes.ai/v1",
        wire_api: "chat",
        has_pricing: true,
        ..SEED_BLANK
    },
    Seed {
        prefix: "FEATHERLESS",
        display_name: "Featherless.ai",
        base_url: "https://api.featherless.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "FRIENDLI",
        display_name: "FriendliAI",
        base_url: "https://api.friendli.ai/serverless/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "ARCEE",
        display_name: "Arcee AI",
        base_url: "https://api.arcee.ai/api/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "AWANLLM",
        display_name: "AwanLLM",
        base_url: "https://api.awanllm.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "UPSTAGE",
        display_name: "Upstage",
        key_prefix: "up_",
        base_url: "https://api.upstage.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "REKA",
        display_name: "Reka AI",
        base_url: "https://api.reka.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "SARVAM",
        display_name: "Sarvam AI",
        base_url: "https://api.sarvam.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "VENICE",
        display_name: "Venice AI",
        base_url: "https://api.venice.ai/api/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "SCALEWAY",
        display_name: "Scaleway Generative APIs",
        base_url: "https://api.scaleway.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Region-specific host: `kepler` is the Gravelines zone.
        prefix: "OVH",
        display_name: "OVHcloud AI Endpoints",
        base_url: "https://oai.endpoints.kepler.ai.cloud.ovh.net/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "OCI",
        display_name: "Oracle OCI Generative AI",
        base_url: "https://inference.generativeai.{region}.oci.oraclecloud.com/20231130/openai/v1",
        wire_api: "chat",
        auth: "signature",
        ..SEED_BLANK
    },
    Seed {
        // watsonx publishes no OpenAI-compatible HTTP surface; its
        // /ml/v1 routes are IBM's own, so the family needs its own adapter
        // and `wire_api` stays empty.
        prefix: "WATSONX",
        display_name: "IBM watsonx.ai",
        base_url: "https://{region}.ml.cloud.ibm.com/ml/v1",
        auth: "bearer",
        ..SEED_BLANK
    },
    Seed {
        prefix: "IONOS",
        display_name: "IONOS AI Model Hub",
        base_url: "https://openai.inference.de-txl.ionos.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "DIGITALOCEAN",
        display_name: "DigitalOcean Gradient",
        base_url: "https://inference.do-ai.run/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "MISTRAL",
        display_name: "Mistral AI",
        base_url: "https://api.mistral.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "COHERE",
        display_name: "Cohere",
        base_url: "https://api.cohere.ai/compatibility/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // No /v1 segment on this base: the route is
        // POST https://api.perplexity.ai/chat/completions.
        prefix: "PERPLEXITY",
        display_name: "Perplexity",
        key_prefix: "pplx-",
        base_url: "https://api.perplexity.ai",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // AI21's studio API is not OpenAI-compatible; the Jamba models are
        // also reachable through Bedrock, which is the chat-shaped route.
        prefix: "AI21",
        display_name: "AI21 Labs",
        base_url: "https://api.ai21.com/studio/v1",
        auth: "bearer",
        ..SEED_BLANK
    },
    Seed {
        // Writer's documented surface is the Palmyra /llm/... chat route and
        // its docs page is WAF-blocked (403) from the build host, so the
        // base is unverified and the family needs its own adapter.
        prefix: "WRITER",
        display_name: "Writer",
        base_url: "https://api.writer.com/v1",
        auth: "bearer",
        live: false,
        ..SEED_BLANK
    },
    Seed {
        prefix: "DEEPSEEK",
        display_name: "DeepSeek",
        key_prefix: "sk-",
        base_url: "https://api.deepseek.com",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "MOONSHOT",
        display_name: "Moonshot (China)",
        key_prefix: "sk-",
        base_url: "https://api.moonshot.cn/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Separate endpoint and separate key from the China surface.
        prefix: "MOONSHOTINTL",
        display_name: "Moonshot (International)",
        key_prefix: "sk-",
        base_url: "https://api.moonshot.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "KIMICODING",
        display_name: "Kimi Coding Plan",
        key_prefix: "sk-",
        base_url: "https://api.kimi.com/coding/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "DASHSCOPE",
        display_name: "Alibaba DashScope (China)",
        key_prefix: "sk-",
        base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Separate host and separate key from the China surface.
        prefix: "DASHSCOPEINTL",
        display_name: "Alibaba DashScope (International)",
        key_prefix: "sk-",
        base_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // The key is an `id`.`secret` pair, sent as an Authorization header;
        // a caller that sends only the secret, or sends it as a query
        // parameter, gets business code 1001.
        prefix: "ZHIPU",
        display_name: "Zhipu AI (GLM)",
        base_url: "https://open.bigmodel.cn/api/paas/v4",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // ZHIPU's international twin: same catalogue, one business-code
        // table published in English at docs.z.ai.
        prefix: "ZAI",
        display_name: "Z.ai (GLM International)",
        base_url: "https://api.z.ai/api/paas/v4",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // The Authorization value is the literal string "Bearer" followed by
        // a key of the form bce-v3/ALTAK-.../...; a key without the Bearer
        // prefix yields invalid_iam_token.
        prefix: "QIANFAN",
        display_name: "Baidu Qianfan",
        key_prefix: "bce-v3",
        base_url: "https://qianfan.baidubce.com/v2",
        wire_api: "chat",
        health_caveat: "The gateway rate-limits GET /models (429) *before* authentication, so a 429 from a catalog probe says nothing about the credential and must not be read as an auth failure. Evidence: rust/docs/providers/QIANFAN/behaviours.md.",
        ..SEED_BLANK
    },
    Seed {
        // Tencent signs every request with TC3-HMAC-SHA256; there is no key
        // prefix to match.
        prefix: "HUNYUAN",
        display_name: "Tencent Hunyuan",
        base_url: "https://api.hunyuan.cloud.tencent.com/v1",
        wire_api: "chat",
        auth: "signature",
        ..SEED_BLANK
    },
    Seed {
        prefix: "ARK",
        display_name: "ByteDance Doubao (Volcano Ark)",
        base_url: "https://ark.cn-beijing.volces.com/api/v3",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "MINIMAX",
        display_name: "MiniMax (China)",
        base_url: "https://api.minimax.chat/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Also answers on api.minimax.io/v1; separate key from the CN
        // surface.
        prefix: "MINIMAXINTL",
        display_name: "MiniMax (International)",
        base_url: "https://api.minimaxi.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // iFlytek's credential is an APIKey:APISecret pair base64-encoded
        // into an HTTP Basic header.
        prefix: "SPARK",
        display_name: "iFlytek Spark",
        base_url: "https://spark-api.xf-yun.com/v1",
        wire_api: "chat",
        auth: "basic",
        ..SEED_BLANK
    },
    Seed {
        prefix: "STEPFUN",
        display_name: "StepFun",
        base_url: "https://api.stepfun.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // The one family whose tier route the research established AND kept
        // alive: /v1/user/info answers 401 unauthenticated, so the route
        // exists.
        prefix: "SILICONFLOW",
        display_name: "SiliconFlow (China)",
        key_prefix: "sk-",
        base_url: "https://api.siliconflow.cn/v1",
        wire_api: "chat",
        tier_url: "https://api.siliconflow.cn/v1/user/info",
        ..SEED_BLANK
    },
    Seed {
        // Separate host and separate key from the China surface.
        prefix: "SILICONFLOWINTL",
        display_name: "SiliconFlow (International)",
        key_prefix: "sk-",
        base_url: "https://api.siliconflow.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "BAICHUAN",
        display_name: "Baichuan",
        base_url: "https://api.baichuan-ai.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "XIAOMIMIMO",
        display_name: "Xiaomi MiMo",
        base_url: "https://api.xiaomimimo.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Base corrected by the 2026-12-13 docs pass: ai.gitee.com
        // 302-redirects to moark.com, Gitee AI is 模力方舟/MoArk, and the
        // old https://api.gitee.com/v1 serves no API at all.
        prefix: "GITEEAI",
        display_name: "Gitee AI (MoArk)",
        base_url: "https://api.moark.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Host corrected by the 2026-12-13 docs pass: the inventory's
        // api.dmxapi.cn serves an expired TLS certificate; DMXAPI's own
        // docs and live API are on www.dmxapi.com.
        prefix: "DMXAPI",
        display_name: "DMXAPI",
        base_url: "https://www.dmxapi.com/v1",
        wire_api: "chat",
        health_caveat: "Two of this family's statuses are not what they look like: 503 means the model has **no channel** in the caller's group (operator-side, never transient), while 429/504/524 are the platform's own \"keep retrying\" transients. Retrying a 503 waits out nothing. Evidence: rust/docs/providers/DMXAPI/ (dmxapi.com status table, corrected 2026-12-13).",
        ..SEED_BLANK
    },
    Seed {
        prefix: "YI01",
        display_name: "01.AI Yi",
        base_url: "https://api.lingyiwanwu.com/v1",
        wire_api: "chat",
        live: false,
        health_caveat: "Discontinued, and the two routes disagree about it: GET /v1/models answers 410 model_service_closed while chat answers 400 invalid_request_error, both probed twice on 2026-12-13. A router that branches on the 400 reads a closed service as a malformed request. Evidence: rust/docs/providers/YI01/.",
        ..SEED_BLANK
    },
    Seed {
        // The local API needs no authentication at all; OpenAI clients must
        // still pass an api-key value and "Ollama ignores it".
        prefix: "OLLAMA",
        display_name: "Ollama",
        base_url: "http://localhost:11434/v1",
        wire_api: "chat",
        auth: "none",
        ..SEED_BLANK
    },
    Seed {
        prefix: "OLLAMACLOUD",
        display_name: "Ollama Cloud",
        base_url: "https://ollama.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "VLLM",
        display_name: "vLLM",
        base_url: "http://localhost:8000/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "LMSTUDIO",
        display_name: "LM Studio",
        base_url: "http://localhost:1234/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "LLAMACPP",
        display_name: "llama.cpp",
        base_url: "http://localhost:8080/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "LOCALAI",
        display_name: "LocalAI",
        base_url: "http://localhost:8080/v1",
        wire_api: "chat",
        health_caveat: "LocalAI rejects rather than queues: a model whose config sets MaxConcurrent answers 429 with a Retry-After (whole seconds, floor 1) for the excess instead of absorbing the burst, and --max-concurrent-backend-requests (default 1024) adds a process-wide 429 lane. A 429 here is the model's admission control, not a dead server; the remedy is a higher limit or more replicas. Evidence: rust/docs/providers/LOCALAI/behaviours.md.",
        ..SEED_BLANK
    },
    Seed {
        // Port corrected by the 2026-12-14 local-runtime docs pass: the
        // inventory's 7860 is the Gradio web UI. The API is a separate
        // FastAPI server (`--nowebui --api`) whose --api-port defaults to
        // 5000, confirmed by running one on this host and reading its boot
        // line ("OpenAI/Anthropic-compatible API URL:
        // http://127.0.0.1:5000/v1").
        prefix: "TGENWEBUI",
        display_name: "text-generation-webui",
        base_url: "http://localhost:5000/v1",
        wire_api: "chat",
        health_caveat: "The web UI (7860) and the API (5000) are two servers in one process on two ports, and a client pointed at 7860/v1 gets HTML with a 200 rather than a JSON error — a connection that succeeds and answers nothing usable. The API port is also not guaranteed: on a collision the server binds port 0 and logs the new port instead of failing. Evidence: rust/docs/providers/TGENWEBUI/behaviours.md (live run 2026-12-14).",
        ..SEED_BLANK
    },
    Seed {
        prefix: "GPT4ALL",
        display_name: "GPT4All",
        base_url: "http://localhost:4891/v1",
        wire_api: "chat",
        auth: "none",
        ..SEED_BLANK
    },
    Seed {
        prefix: "XINFERENCE",
        display_name: "Xinference",
        base_url: "http://localhost:9997/v1",
        wire_api: "chat",
        health_caveat: "Authentication is ON by default since v3.0 (XINFERENCE_AUTH_ADVANCED unset/true), so the keyless probe that used to answer 200 now answers an auth rejection unless the operator sets it false. A 401/403 from a default Xinference is a wall, not a broken key. Evidence: rust/docs/providers/XINFERENCE/behaviours.md (corrected 2026-12-13).",
        ..SEED_BLANK
    },
    Seed {
        prefix: "TGI",
        display_name: "Hugging Face TGI",
        base_url: "http://localhost:8080/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "LITELLM",
        display_name: "LiteLLM Proxy",
        base_url: "http://localhost:4000/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "SGLANG",
        display_name: "SGLang",
        base_url: "http://localhost:30000/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // No provider-operated URL. The inventory's http://{gateway-host}/ai
        // is the operator's own host and an invented path; what Kong's own
        // quickstart documents is the proxy on its default port
        // (KONNECT_PROXY_URL='http://localhost:8000'), and the route path is
        // two operator-configured strings joined (`config.route.paths` plus a
        // capability suffix), so no fixed path can be shipped.
        prefix: "KONGAI",
        display_name: "Kong AI Gateway",
        base_url: "http://localhost:8000",
        wire_api: "chat",
        health_caveat: "Kong's token rate limiter charges after the response, exactly as Envoy's does: \"The cost is only reflected during the next request.\" The request that exhausts a budget is the one that succeeds, and a retry re-checks a budget already crossed. Evidence: rust/docs/providers/KONGAI/behaviours.md (developer.konghq.com/ai-gateway, fetched 2026-12-14).",
        ..SEED_BLANK
    },
    Seed {
        // No provider-operated URL. The standalone `aigw run` documents
        // http://localhost:1975/v1 with the worked example
        // `curl http://localhost:1975/v1/chat/completions`; the inventory's
        // http://{gateway-host} is the operator's host.
        prefix: "ENVOYGATEWAY",
        display_name: "Envoy AI Gateway",
        base_url: "http://localhost:1975/v1",
        wire_api: "chat",
        health_caveat: "Token usage is charged AFTER the response completes: \"If the existing charged usage is over the limit, the request is rejected with a 429\" and the admitted request is charged from the completed response. The exhausting request therefore succeeds and the next one is refused, so per-request cost attribution is systematically wrong and a streaming bench measures a ceiling the last stream always exceeds. Evidence: rust/docs/providers/ENVOYGATEWAY/behaviours.md (usage-based-ratelimiting.md, fetched 2026-12-14).",
        ..SEED_BLANK
    },
    Seed {
        prefix: "OPENROUTER",
        display_name: "OpenRouter",
        key_prefix: "sk-or-",
        base_url: "https://openrouter.ai/api/v1",
        wire_api: "chat",
        free_suffix: true,
        free_marker: FREE_MARKER_DEFAULT,
        has_pricing: true,
        tier_url: "https://openrouter.ai/api/v1/key",
        ..SEED_BLANK
    },
    Seed {
        prefix: "VERCELAIGATEWAY",
        display_name: "Vercel AI Gateway",
        base_url: "https://ai-gateway.vercel.sh/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "HELICONEGATEWAY",
        display_name: "Helicone AI Gateway",
        base_url: "https://ai-gateway.helicone.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "PORTKEY",
        display_name: "Portkey",
        base_url: "https://api.portkey.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "REQUESTY",
        display_name: "Requesty",
        base_url: "https://router.requesty.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "NANOGPT",
        display_name: "Nano-GPT",
        base_url: "https://api.nano-gpt.com/api/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "AIMLAPI",
        display_name: "AIMLAPI",
        base_url: "https://api.aimlapi.com/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "OPENCODEZEN",
        display_name: "OpenCode Zen",
        base_url: "https://opencode.ai/zen/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "CLINE",
        display_name: "Cline",
        base_url: "https://api.cline.bot/api/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "KILOCODE",
        display_name: "Kilo Code Gateway",
        base_url: "https://api.kilo.ai/api/gateway/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        prefix: "OPPER",
        display_name: "Opper",
        base_url: "https://api.opper.ai/v3/compat",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Corrected 2026-12-14 by the gateway docs pass: the family publishes
        // BOTH free spellings — its sitemap carries
        // `deepseek/deepseek-v4.1-flash-1017-free` AND
        // `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`, both at
        // $0.0000 — so the marker is `both`, not one or the other.
        prefix: "TOKENROUTER",
        display_name: "TokenRouter",
        key_prefix: "sk-",
        base_url: "https://api.tokenrouter.com/v1",
        wire_api: "chat",
        free_suffix: true,
        free_marker: FREE_MARKER_BOTH,
        ..SEED_BLANK
    },
    Seed {
        // Corrected 2026-12-14 by the gateway docs pass: the catalog carries
        // `z-ai/glm-4.7-flash-free` and `z-ai/glm-4.6v-flash-free`, so this
        // family marks free ids with `-free` and NOT `:free`. Its missing
        // credential also answers 403 access_denied rather than 401.
        prefix: "ZENMUX",
        display_name: "ZenMux",
        key_prefix: "sk-ss-v1-",
        base_url: "https://zenmux.ai/api/v1",
        wire_api: "chat",
        free_suffix: true,
        free_marker: FREE_MARKER_DASH,
        health_caveat: "A missing ZenMux credential answers 403 access_denied, not 401, so an auth-shaped check that branches on 401 misfiles every ZenMux rejection. Evidence: rust/docs/providers/ZENMUX/ (corrected 2026-12-14).",
        ..SEED_BLANK
    },
    Seed {
        prefix: "WANDBINFERENCE",
        display_name: "W&B Inference",
        base_url: "https://api.inference.wandb.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // The old lightning.ai/api/v1 now answers 410 "moved to
        // platform.lightning.ai" and the new /v1 path answered 403 (WAF)
        // from the build host, so the exact path is unconfirmed.
        prefix: "LIGHTNINGAI",
        display_name: "Lightning AI",
        base_url: "https://platform.lightning.ai/v1",
        wire_api: "chat",
        live: false,
        health_caveat: "The retired path answers 410 \"moved to platform.lightning.ai\" while the new path answered 403 from the build host, so neither answer says whether the service is up. Evidence: rust/docs/providers/LIGHTNINGAI/, rust/configs/providers.100.md (LIGHTNINGAI row).",
        ..SEED_BLANK
    },
    Seed {
        // Stability's surface is /v1/engines/list and its own image/audio
        // routes, not an OpenAI chat route, so `wire_api` stays empty.
        prefix: "STABILITY",
        display_name: "Stability AI",
        base_url: "https://api.stability.ai",
        auth: "bearer",
        ..SEED_BLANK
    },
    Seed {
        // Keyless today: the 2026-12-13 probe answered 200 with no auth.
        prefix: "LLM7",
        display_name: "LLM7",
        base_url: "https://api.llm7.io/v1",
        wire_api: "chat",
        auth: "none",
        ..SEED_BLANK
    },
    Seed {
        prefix: "WAFER",
        display_name: "Wafer",
        base_url: "https://pass.wafer.ai/v1",
        wire_api: "chat",
        ..SEED_BLANK
    },
    Seed {
        // Anyscale Endpoints is sunset: the base answers 404 with
        // "Thank you for using Anyscale", which reads like a routing miss
        // rather than a closed service.
        prefix: "ANYSCALE",
        display_name: "Anyscale",
        base_url: "https://api.endpoints.anyscale.com/v1",
        wire_api: "chat",
        live: false,
        health_caveat: "Endpoints is sunset and the base answers 404 with the body \"Thank you for using Anyscale\" — a 404 that looks like a wrong path rather than a closed service, so a router retries a route that will never come back. Evidence: rust/docs/providers/ANYSCALE/, rust/configs/providers.100.md (ANYSCALE row).",
        ..SEED_BLANK
    },
];

/// The researched account families, in the order `config init` writes them.
///
/// Ported from `omega/internal/settings/defaults.go` (the
/// `Providers.Families` literal), extended to the whole researched inventory:
/// AGENTS.md rule 44 wants every available provider populated, and rule 8 /
/// rule 39 want it populated as data.
///
/// `free_marker` is the one row that is not ported: it is the settings
/// datum that replaces the interim per-family marker table the bridge
/// carried in code (AGENTS.md rule 8 and rule 39 — a provider family is a
/// settings entry, never a code constant). Each value below is the marker
/// that family's catalog was probed to use; `rust/docs/providers/<FAMILY>/`
/// and `rust/configs/providers.100.md` carry the evidence.
fn default_families() -> Vec<Family> {
    PROVIDER_SEEDS
        .iter()
        .map(|seed| Family {
            prefix: seed.prefix.to_string(),
            display_name: seed.display_name.to_string(),
            key_prefix: seed.key_prefix.to_string(),
            base_url: seed.base_url.to_string(),
            // The client-facing endpoint is the family's own: nothing in the
            // inventory documents a family whose clients dial somewhere else
            // than the probe target.
            client_base_url: seed.base_url.to_string(),
            free_only: seed.free_only,
            default_max_tokens: seed.default_max_tokens,
            primary: seed.primary.to_string(),
            small: seed.small.to_string(),
            // `live` is the ONLY reason a family is off. A retired, sunset,
            // decommissioned or unverified family still ships as a complete
            // entry, so rule 44 holds and an operator turns one on with
            // `config set providers.families.<n>.enabled true` plus its
            // `<PREFIX>_AGENT_1` export — never by editing code.
            enabled: seed.live,
            legacy_glob: seed.legacy_glob.to_string(),
            bare_first_id: seed.bare_first_id,
            use_global_base_url: seed.use_global_base_url,
            wire_api: seed.wire_api.to_string(),
            tier_url: seed.tier_url.to_string(),
            free_suffix: seed.free_suffix,
            free_marker: seed.free_marker.to_string(),
            has_pricing: seed.has_pricing,
            models: seed.models.to_string(),
            free_models_field: seed.free_models_field,
            api_key_header: seed.api_key_header.to_string(),
            extra_headers: seed
                .extra_headers
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            auth: seed.auth.to_string(),
            health_caveat: seed.health_caveat.to_string(),
            ..Default::default()
        })
        .collect()
}

/// Builds the default client writers from the platform-aware paths.
///
/// Ported from `omega/internal/settings/defaults.go` (the `Clients` literal
/// and `hermesTarget`).
fn default_clients(home: &str) -> crate::settings::Clients {
    let (config_path, env_path) = hermes_paths(home);
    crate::settings::Clients {
        claude: crate::settings::ClaudeTarget {
            enabled: true,
            path: claude_path(home),
            mcp: true,
            only_if_installed: false,
            ..Default::default()
        },
        crush: crate::settings::CrushTarget {
            enabled: true,
            path: crush_rc_path(home),
            request_timeout: crate::duration::Duration(1500 * 1_000_000_000),
            only_if_installed: false,
            // The bridge is the default for every client: one endpoint, one
            // credential, and the account keys never leave the daemon.
            rotation: "bridge".to_string(),
        },
        codex: crate::settings::CodexTarget {
            enabled: true,
            path: codex_path(home),
            only_if_installed: false,
            ..Default::default()
        },
        hermes: crate::settings::HermesTarget {
            enabled: true,
            path: config_path,
            env_path,
            only_if_installed: false,
            ..Default::default()
        },
        antigravity: crate::settings::AntigravityTarget {
            enabled: true,
            path: antigravity_mcp_path(home),
            settings_path: antigravity_settings_path(home),
            only_if_installed: false,
            ..Default::default()
        },
        // goose keeps its config under ~/.config/goose and its declarative
        // providers in custom_providers/; on Windows that is
        // %APPDATA%\Block\goose\config\custom_providers.
        goose: crate::settings::GooseTarget {
            enabled: true,
            dir: goose_providers_dir(home),
            only_if_installed: false,
            rotation: "bridge".to_string(),
        },
        deepai_code: crate::settings::DeepAICodeTarget {
            enabled: true,
            path: deepai_code_path(home),
            rotation: "bridge".to_string(),
        },
    }
}

/// One researched software family, as the row of the
/// [`SOFTWARE_SEEDS`](self::software::SOFTWARE_SEEDS) table it comes from.
mod software {
    use crate::settings::SoftwareTarget;

    /// One row of the software inventory.
    #[derive(Clone, Copy, Debug)]
    pub struct Row {
        pub slug: &'static str,
        pub name: &'static str,
        pub linux: &'static str,
        pub darwin: &'static str,
        pub windows: &'static str,
        pub format: &'static str,
        pub mcp_key: &'static str,
        pub verdict: &'static str,
        pub file_installable: bool,
        pub transports: &'static [&'static str],
        pub project_path: &'static str,
        pub notes: &'static str,
    }

    /// The zero row: a client whose research names nothing for a field.
    pub const BLANK: Row = Row {
        slug: "",
        name: "",
        linux: "",
        darwin: "",
        windows: "",
        format: "",
        mcp_key: "",
        verdict: "",
        file_installable: false,
        transports: &[],
        project_path: "",
        notes: "",
    };

    /// stdio, sse and streamable http — the shared transport set.
    const ALL_THREE: &[&str] = &["stdio", "sse", "streamable_http"];
    /// stdio and streamable http: the clients whose schema has no SSE arm.
    const NO_SSE: &[&str] = &["stdio", "streamable_http"];

    /// The researched software inventory: 41 client families plus goose.
    ///
    /// Sources, in the order this table reads them:
    /// `rust/configs/software.40.md` (the config paths and formats, verified
    /// 2026-12-13 against each client's source repository or official docs),
    /// `rust/docs/software/<slug>/` (the four-document research for every
    /// client), and `rust/verify/research/PLUGIN-MCP-SURFACE.md` (the MCP
    /// registration mechanism, transport support and automation verdict for
    /// all 42 folders, dated 2026-12-15).
    ///
    /// `enabled` is false for a client whose config path the research could
    /// not establish. The inventory is explicit that "a wrong path writes
    /// into a file that is not read", so an unverified path ships as a
    /// disabled entry naming what was checked, never as a guess and never as
    /// a missing entry.
    pub const SEEDS: &[Row] = &[
        Row {
            slug: "crush",
            name: "Crush",
            linux: "~/.config/crush/crushrc",
            darwin: "~/.config/crush/crushrc",
            windows: "%USERPROFILE%\\.config\\crush\\crushrc",
            format: "json",
            mcp_key: "mcp",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".crush.json",
            notes: "The only client that expresses all four provider capabilities (custom base URL, per-provider key, model metadata, provider enable flag): $providers/[providers] plus [models]. MCP entry shape MCPConfig: command, args[], env{}, type (stdio|sse|http), url, disabled, disabled_tools[], enabled_tools[], timeout.",
            ..BLANK
        },
        Row {
            slug: "claude-code",
            name: "Claude Code",
            linux: "~/.claude/settings.json",
            darwin: "~/.claude/settings.json",
            windows: "%USERPROFILE%\\.claude\\settings.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".mcp.json",
            notes: "Documented uniqueness (rule 6): no file channel for a custom model provider — Anthropic-only through ANTHROPIC_BASE_URL/ANTHROPIC_AUTH_TOKEN and apiKeyHelper. User-scope MCP lives in ~/.claude.json; org scope in managed-mcp.json. Project servers need approval keyed to the exact server name.",
            ..BLANK
        },
        Row {
            slug: "codex-cli",
            name: "Codex CLI",
            linux: "~/.codex/config.toml",
            darwin: "~/.codex/config.toml",
            windows: "%USERPROFILE%\\.codex\\config.toml",
            format: "toml",
            mcp_key: "mcp_servers",
            verdict: "FILE",
            file_installable: true,
            transports: &["stdio", "streamable_http"],
            project_path: ".codex/config.toml",
            notes: "Documented uniqueness: [mcp_servers.<name>] TOML tables share config.toml with [model_providers]; an inline bearer_token is REFUSED (bearer_token_env_var only), and a denylist keeps provider/endpoint keys out of project config. SSE is not in the verified surface.",
            ..BLANK
        },
        Row {
            slug: "cline",
            name: "Cline",
            linux: "~/.cline/cline_mcp_settings.json",
            darwin: "~/.cline/cline_mcp_settings.json",
            windows: "%USERPROFILE%\\.cline\\cline_mcp_settings.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: "",
            notes: "Overridable with CLINE_MCP_SETTINGS_PATH. The CLI writes a nested {\"transport\":{\"type\":…}} form the reader normalises to flat. Reads are deliberately tolerant: a malformed optional timeout must not reject every MCP server. Fixture: rust/configs/fixtures/cline/.",
            ..BLANK
        },
        Row {
            slug: "roo-code",
            name: "Roo Code",
            linux: "~/.roo/mcp_settings.json",
            darwin: "~/.roo/mcp_settings.json",
            windows: "%USERPROFILE%\\.roo\\mcp_settings.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: "",
            notes: "Cline-compatible entry shape inherited from the same MCP family. The VS Code install keeps the file in globalStorage or at roo-cline.customStoragePath. A malformed cli-settings.json throws out of loadSettings (exit 1). Fixture: rust/configs/fixtures/roo-code/.",
            ..BLANK
        },
        Row {
            slug: "kilo-code",
            name: "Kilo Code",
            linux: "~/.config/kilo/kilo.jsonc",
            darwin: "~/.config/kilo/kilo.jsonc",
            windows: "%APPDATA%\\kilo\\kilo.jsonc",
            format: "jsonc",
            mcp_key: "mcp",
            verdict: "FILE",
            file_installable: true,
            transports: NO_SSE,
            project_path: "kilo.jsonc",
            notes: "Documented uniqueness: type \"local\"|\"remote\" unions with command as ONE array; env is an alias for environment; oauth is a structured object or false; eight config layers feed the merge. SSE is not in the schema. Fixture: rust/configs/fixtures/kilo-code/.",
            ..BLANK
        },
        Row {
            slug: "continue",
            name: "Continue",
            linux: "~/.continue/config.yaml",
            darwin: "~/.continue/config.yaml",
            windows: "%USERPROFILE%\\.continue\\config.yaml",
            format: "yaml",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".continue/mcpServers",
            notes: "Two channels: an mcpServers ARRAY in config.yaml (stdio {name,command,type,args,env,cwd}; http/sse {name,url,type,apiKey,requestOptions}) plus per-server JSON files under ~/.continue/mcpServers/. A broken server degrades the config (fatal:false), never blocks it. Fixture: rust/configs/fixtures/continue/.",
            ..BLANK
        },
        Row {
            slug: "cursor",
            name: "Cursor",
            linux: "~/.cursor/mcp.json",
            darwin: "~/.cursor/mcp.json",
            windows: "%USERPROFILE%\\.cursor\\mcp.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: &["stdio", "streamable_http"],
            project_path: ".cursor/mcp.json",
            notes: "rust/configs/software.40.md marks this row UNVERIFIED; PLUGIN-MCP-SURFACE.md §8 established the path from the client's own docs. Interpolation ${env:NAME}, ${userHome}, ${workspaceFolder}. The Terminal UI reads [mcp_servers] in config.toml and ships `grok mcp add`.",
            ..BLANK
        },
        Row {
            slug: "windsurf",
            name: "Windsurf",
            linux: "~/.codeium/windsurf/mcp_config.json",
            darwin: "~/.codeium/windsurf/mcp_config.json",
            windows: "%USERPROFILE%\\.codeium\\windsurf\\mcp_config.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: "",
            notes: "Documented uniqueness: the remote arm's URL key is `serverUrl`, not `url`. software.40.md records the app data directory only (\"internals not documented\"); the mcp_config.json path is PLUGIN-MCP-SURFACE.md §9.",
            ..BLANK
        },
        Row {
            slug: "zed",
            name: "Zed",
            linux: "~/.config/zed/settings.json",
            // Zed's config dir is `~/.config/zed` on macOS too (its own
            // `config_dir()`, as recorded in `docs/software/zed/behaviours.md`);
            // `~/Library/Application Support/Zed` is the data tree and a write
            // there lands in a directory Zed never reads as settings.
            darwin: "~/.config/zed/settings.json",
            windows: "%APPDATA%\\Zed\\settings.json",
            format: "json",
            mcp_key: "context_servers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: "",
            notes: "Documented uniqueness: the ONLY client whose top-level MCP key differs — `context_servers`. Writing an mcpServers-shaped blob into Zed's settings.json is a broken connection. Fixture: rust/configs/fixtures/zed/.",
            ..BLANK
        },
        Row {
            slug: "aider",
            name: "Aider",
            linux: "",
            darwin: "",
            windows: "",
            format: "yaml",
            mcp_key: "",
            verdict: "NONE",
            file_installable: false,
            transports: &[],
            project_path: ".aider.conf.yml",
            notes: "Established absence of an MCP surface (PLUGIN-MCP-SURFACE.md section 11), documented rather than folded into UNKNOWN. ~/.aider.conf.yml exists and carries per-provider api-base/api-key, but there is no MCP registration to write into it, so the entry ships disabled.",
            ..BLANK
        },
        Row {
            slug: "gemini-cli",
            name: "Gemini CLI",
            linux: "~/.gemini/settings.json",
            darwin: "~/.gemini/settings.json",
            windows: "%USERPROFILE%\\.gemini\\settings.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".gemini/settings.json",
            notes: "The workspace file is loaded but must be trusted before it may choose credentials or commands.",
            ..BLANK
        },
        Row {
            slug: "qwen-code",
            name: "Qwen Code",
            linux: "~/.qwen/settings.json",
            darwin: "~/.qwen/settings.json",
            windows: "%USERPROFILE%\\.qwen\\settings.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".qwen/settings.json",
            notes: "gemini-lineage settings shape; QWEN_HOME relocates the directory. OpenAI-compatible endpoints also arrive through OPENAI_API_KEY/OPENAI_BASE_URL.",
            ..BLANK
        },
        Row {
            slug: "amp",
            name: "Amp",
            linux: "~/.config/amp/settings.json",
            darwin: "~/.config/amp/settings.json",
            windows: "%USERPROFILE%\\.config\\amp\\settings.json",
            format: "jsonc",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: &["stdio", "streamable_http"],
            project_path: ".amp/settings.json",
            notes: "Documented uniqueness: the key is nested as `amp.mcpServers`; three local channels (--mcp-config > workspace > user > skills) and a workspace server needs `amp mcp approve`. Remote definitions live on ampcode.com behind an account API. No file channel for a custom model provider.",
            ..BLANK
        },
        Row {
            slug: "droid",
            name: "Droid",
            linux: "~/.factory/settings.json",
            darwin: "~/.factory/settings.json",
            windows: "%USERPROFILE%\\.factory\\settings.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".factory/mcp.json",
            notes: "CLI channel `droid mcp add` alongside the files. software.40.md records no provider/model list: a `model` id plus org policy only.",
            ..BLANK
        },
        Row {
            slug: "openhands",
            name: "OpenHands",
            linux: "",
            darwin: "",
            windows: "",
            format: "env",
            mcp_key: "",
            verdict: "UNKNOWN",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Configuration is environment variables in V1 (LLM_API_KEY, LLM_MODEL, LLM_BASE_URL); the legacy config.toml [llm] is archived. ~/.openhands is a state directory, not a config file, and no MCP registration surface is recorded (PLUGIN-MCP-SURFACE.md section 16 names what was checked), so the entry ships disabled.",
            ..BLANK
        },
        Row {
            slug: "void",
            name: "Void",
            linux: "",
            darwin: "",
            windows: "",
            format: "json",
            mcp_key: "",
            verdict: "MARKETPLACE-GUI",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Documented uniqueness: MCP state lives in the encrypted VS Code Application-storage blob (void.settingsServiceStorageII, mcpUserStateOfName); no plaintext file exists and a decrypt failure silently resets all settings. The editor's settings.json exists but carries no MCP registration, so the tool reports \"operator action required\" instead of writing.",
            ..BLANK
        },
        Row {
            slug: "pearai",
            name: "PearAI",
            linux: "",
            darwin: "",
            windows: "",
            format: "json",
            mcp_key: "",
            verdict: "UNKNOWN",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Config format and full JSON schema verified (models[] with apiKey, apiBase, contextLength, capabilities, engine); the on-disk location is opened by an editor command only, so no path ships. software.40.md: \"a wrong path writes into a file that is not read\".",
            ..BLANK
        },
        Row {
            slug: "trae",
            name: "Trae",
            linux: "",
            darwin: "",
            windows: "",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".trae/mcp.json",
            notes: "Only the project-scoped .trae/mcp.json is established, and only after the operator's Enable-Project-MCP toggle; the global and marketplace channels are GUI. software.40.md marks the row UNVERIFIED (docs.trae.ai is JS-rendered), so no user-global path ships.",
            ..BLANK
        },
        Row {
            slug: "kiro",
            name: "Kiro",
            linux: "~/.kiro/settings/mcp.json",
            darwin: "~/.kiro/settings/mcp.json",
            windows: "%USERPROFILE%\\.kiro\\settings\\mcp.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".kiro/settings/mcp.json",
            notes: "Documented uniqueness: agent > workspace > global with same-name OVERRIDE (not merge), a top-level identityProvider{} block only in the user mcp.json, and a sandbox that wraps stdio MCP servers. CLI channel `kiro-cli mcp add`.",
            ..BLANK
        },
        Row {
            slug: "copilot-cli",
            name: "Copilot CLI",
            linux: "~/.copilot/mcp-config.json",
            darwin: "~/.copilot/mcp-config.json",
            windows: "%USERPROFILE%\\.copilot\\mcp-config.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".mcp.json",
            notes: "COPILOT_HOME relocates the directory. A 7-layer settings cascade with MDM floors sits above the file; --additional-mcp-config is the flag channel. software.40.md marked the row UNVERIFIED; PLUGIN-MCP-SURFACE.md §21 established the paths.",
            ..BLANK
        },
        Row {
            slug: "copilot-chat",
            name: "Copilot Chat",
            linux: "",
            darwin: "",
            windows: "",
            format: "json",
            mcp_key: "",
            verdict: "UNKNOWN",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "The 177-key VS Code settings enumeration was checked and carries no user-server registration key (PLUGIN-MCP-SURFACE.md §22). No path ships.",
            ..BLANK
        },
        Row {
            slug: "junie",
            name: "Junie",
            linux: "~/.junie/mcp/mcp.json",
            darwin: "~/.junie/mcp/mcp.json",
            windows: "%USERPROFILE%\\.junie\\mcp\\mcp.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".junie/mcp/mcp.json",
            notes: "software.40.md marked the row UNVERIFIED (the JetBrains help page redirects to a JS-rendered site); PLUGIN-MCP-SURFACE.md §23 established both paths.",
            ..BLANK
        },
        Row {
            slug: "amazon-q",
            name: "Amazon Q",
            linux: "~/.aws/amazonq/mcp.json",
            darwin: "~/.aws/amazonq/mcp.json",
            windows: "%USERPROFILE%\\.aws\\amazonq\\mcp.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".amazonq/mcp.json",
            notes: "CLI channel `q mcp add`; the agent also carries its own mcpServers block. software.40.md marked the row UNVERIFIED; PLUGIN-MCP-SURFACE.md §24 established the paths.",
            ..BLANK
        },
        Row {
            slug: "jetbrains-ai",
            name: "JetBrains AI",
            linux: "",
            darwin: "",
            windows: "",
            format: "app-store",
            mcp_key: "",
            verdict: "MARKETPLACE-GUI",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "IDE-managed: Settings > MCP dialog, org-managed through IDE Services, no file path published (PLUGIN-MCP-SURFACE.md §25). No path ships.",
            ..BLANK
        },
        Row {
            slug: "sourcegraph-cody",
            name: "Sourcegraph Cody",
            linux: "",
            darwin: "",
            windows: "",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: ".vscode/cody.json",
            notes: "Documented uniqueness: the registration is the VS Code settings key `cody.mcpServers`, i.e. a key written into the host editor's settings.json rather than a file Cody owns. The editor settings paths are the standard VS Code locations. Models are server-side (Cody gateway); no local provider list.",
            ..BLANK
        },
        Row {
            slug: "tabnine",
            name: "Tabnine",
            linux: "~/.tabnine/mcp_servers.json",
            darwin: "~/.tabnine/mcp_servers.json",
            windows: "%USERPROFILE%\\.tabnine\\mcp_servers.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "CLI",
            file_installable: false,
            transports: ALL_THREE,
            project_path: "",
            notes: "The documented channel is the CLI (`tabnine mcp add/list/enable/disable/remove`), so PLUGIN-MCP-SURFACE.md scores this CLI rather than FILE even though ~/.tabnine/mcp_servers.json and the settings `mcpServers` key also exist. Enablement is a separate file, so the removal path sets a flag rather than deleting.",
            ..BLANK
        },
        Row {
            slug: "codeium",
            name: "Codeium",
            linux: "",
            darwin: "",
            windows: "",
            format: "",
            mcp_key: "",
            verdict: "NONE",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Established absence: the full plugin tree was inspected and carries no MCP surface (PLUGIN-MCP-SURFACE.md §28). software.40.md marks the row UNVERIFIED because docs.codeium.com is identical to the Windsurf docs.",
            ..BLANK
        },
        Row {
            slug: "warp",
            name: "Warp",
            linux: "~/.warp/.mcp.json",
            darwin: "~/.warp/.mcp.json",
            windows: "%USERPROFILE%\\.warp\\.mcp.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: "",
            notes: "Documented uniqueness: two files, two surfaces, no project MCP — the app reads ~/.warp/.mcp.json, the CLI reads only ~/.warp_cli/.mcp.json, project-scoped MCP files are invisible to the CLI, and credentials never migrate between them.",
            ..BLANK
        },
        Row {
            slug: "wave",
            name: "Wave",
            linux: "",
            darwin: "",
            windows: "",
            format: "json",
            mcp_key: "",
            verdict: "NONE",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Established absence of an MCP surface in the cited Go sources (PLUGIN-MCP-SURFACE.md section 30). ~/.waveterm/config/settings.json exists and carries waveai.json presets and settings `ai` modes with custom endpoints, but there is no MCP registration to write, so the entry ships disabled. WAVETERM_CONFIG_HOME relocates the directory. Fixture: rust/configs/fixtures/wave/.",
            ..BLANK
        },
        Row {
            slug: "avantenvim",
            name: "avante.nvim",
            linux: "",
            darwin: "",
            windows: "",
            format: "lua",
            mcp_key: "",
            verdict: "UNKNOWN",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Configuration is a Lua `require(\"avante\").setup{…}` call, not a dedicated file, so no path can be resolved; a `providers` table (endpoint, api_key_name, model, per-provider metadata) is the provider channel. ACP is documented, MCP is not (PLUGIN-MCP-SURFACE.md §31). Fixture: rust/configs/fixtures/avante/.",
            ..BLANK
        },
        Row {
            slug: "codecompanionnvim",
            name: "codecompanion.nvim",
            linux: "",
            darwin: "",
            windows: "",
            format: "lua",
            mcp_key: "",
            verdict: "UNKNOWN",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Configuration is a Lua `require(\"codecompanion\").setup{…}` call; its `adapters` table (model, endpoint, schema, context/token limits) is the provider channel. Adapters and ACP are documented, MCP is not (PLUGIN-MCP-SURFACE.md §32). Fixture: rust/configs/fixtures/codecompanion/.",
            ..BLANK
        },
        Row {
            slug: "llm-vscode",
            name: "llm-vscode",
            linux: "",
            darwin: "",
            windows: "",
            format: "",
            mcp_key: "",
            verdict: "NONE",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Established absence: \"no MCP surface exists in either repository\" (PLUGIN-MCP-SURFACE.md §33). software.40.md could not locate the repository at all (hint/llm-vscode 404), so no path ships and the entry stays disabled.",
            ..BLANK
        },
        Row {
            slug: "chatgpt-desktop",
            name: "ChatGPT-Desktop",
            linux: "",
            darwin: "",
            windows: "",
            format: "app-store",
            mcp_key: "",
            verdict: "NONE",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "No documented MCP channel for the app: \"no mcp.json path, no settings page … is published\" (PLUGIN-MCP-SURFACE.md §34). Account-based; the Codex view's ~/.codex/config.toml is the partial exception and is owned by the codex-cli entry.",
            ..BLANK
        },
        Row {
            slug: "librechat",
            name: "LibreChat",
            linux: "",
            darwin: "",
            windows: "",
            format: "yaml",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: "librechat.yaml",
            notes: "Documented uniqueness: librechat.yaml is a PROJECT-ROOT file with no home-directory location, so no per-platform config path exists. The entry ships disabled rather than carrying a bare relative path that would resolve against the daemon's working directory. An admin API can HIDE servers per principal without deleting them; stdio servers are process-backed and shared by every user, so they can never be hidden. Fixture: rust/configs/fixtures/librechat/.",
            ..BLANK
        },
        Row {
            slug: "open-webui",
            name: "Open WebUI",
            linux: "",
            darwin: "",
            windows: "",
            format: "env",
            mcp_key: "",
            verdict: "UNKNOWN",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Providers are managed in the UI and arrive through environment variables / .env (e.g. OPENAI_API_BASE_URLS); no file-based provider list and no MCP registration surface recorded (PLUGIN-MCP-SURFACE.md §36).",
            ..BLANK
        },
        Row {
            slug: "anythingllm",
            name: "AnythingLLM",
            linux: "",
            darwin: "",
            windows: "",
            format: "env",
            mcp_key: "",
            verdict: "UNKNOWN",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Providers are managed in the UI; only an ApiKey `mcp` scope appears in the cited sources (PLUGIN-MCP-SURFACE.md §37). collector/.env.example is the closest file channel.",
            ..BLANK
        },
        Row {
            slug: "jan",
            name: "Jan",
            linux: "~/.jan/config.toml",
            darwin: "~/.jan/config.toml",
            windows: "%USERPROFILE%\\.jan\\config.toml",
            format: "toml",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: "",
            notes: "[provider] tables carry api keys, endpoints and models; per-project state is ~/.jan/projects/<id>/agent.toml. The desktop MCP store is mcp_config.json in the Jan data folder. CLI channel `jan cli mcp add`. Fixture: rust/configs/fixtures/jan/.",
            ..BLANK
        },
        Row {
            slug: "msty",
            name: "Msty",
            linux: "",
            darwin: "",
            windows: "",
            format: "app-store",
            mcp_key: "",
            verdict: "MARKETPLACE-GUI",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "Documented uniqueness: \"MCP servers are stored in the app, not in a mcp.json-style file the bridge can write\" (Toolbox > Tools > Add New Tool). Custom providers go through Settings > Model Providers > Add Provider > OpenAI-compatible. State portability is export/import zips.",
            ..BLANK
        },
        Row {
            slug: "cherry-studio",
            name: "Cherry Studio",
            linux: "",
            darwin: "",
            windows: "",
            format: "sqlite",
            mcp_key: "",
            verdict: "UNKNOWN",
            file_installable: false,
            transports: &[],
            project_path: "",
            notes: "The provider/model store is SQLite (user_provider/user_model under ~/.config/CherryStudio or the Electron userData), and a written provider row STARTS DISABLED (isEnabled defaults false). MCP config handling \"was not read\" in the research, so a FILE verdict is unlikely but unverified and the entry ships disabled. Fixture: rust/configs/fixtures/cherry-studio/.",
            ..BLANK
        },
        Row {
            slug: "chatbox",
            name: "Chatbox",
            linux: "~/.config/xyz.chatboxapp.ce/config.json",
            darwin: "~/Library/Application Support/xyz.chatboxapp.ce/config.json",
            windows: "%APPDATA%\\xyz.chatboxapp.ce\\config.json",
            format: "json",
            mcp_key: "mcpServers",
            verdict: "FILE",
            file_installable: true,
            transports: ALL_THREE,
            project_path: "",
            notes: "The MCP registration is `settings.mcp.servers[]` plus `settings.mcp.enabledBuiltinServers[]` in the electron-store config.json, with a per-server `enabled` flag. An unparseable config is CLEARED and repopulated from defaults, then recovered from config-backup-* newest-first. Fixture: rust/configs/fixtures/chatbox/.",
            ..BLANK
        },
        Row {
            slug: "goose",
            name: "Goose",
            linux: "~/.config/goose/config.yaml",
            darwin: "~/.config/goose/config.yaml",
            windows: "%APPDATA%\\Block\\goose\\config\\config.yaml",
            format: "yaml",
            mcp_key: "extensions",
            verdict: "FILE",
            file_installable: true,
            transports: NO_SSE,
            project_path: "",
            notes: "Documented uniqueness: the MCP client registration is the `extensions:` block, not `mcpServers`, with type builtin|platform|stdio|streamable_http and SSE explicitly UNSUPPORTED (\"migrate old SSE configurations to streamable_http\"); env plumbing is env_keys/envs. XDG is NOT used; GOOSE_PATH_ROOT relocates everything. Fixture: rust/configs/fixtures/goose/.",
            ..BLANK
        },
    ];

    /// Builds the software entries.
    pub fn entries() -> Vec<SoftwareTarget> {
        SEEDS
            .iter()
            .map(|row| SoftwareTarget {
                slug: row.slug.to_string(),
                name: row.name.to_string(),
                // A client ships enabled exactly when the research resolved a
                // writable config file on every platform AND the client has a
                // file channel to write it through. An unverified path is not
                // a path (software.40.md: "a wrong path writes into a file
                // that is not read"), and a client whose MCP state lives in
                // an encrypted blob, an IDE screen or an app-held store has
                // no file to write whatever its directory is.
                enabled: !row.linux.is_empty()
                    && !row.darwin.is_empty()
                    && !row.windows.is_empty()
                    && matches!(row.verdict, "FILE" | "CLI"),
                config_path_linux: row.linux.to_string(),
                config_path_darwin: row.darwin.to_string(),
                config_path_windows: row.windows.to_string(),
                format: row.format.to_string(),
                mcp_key: row.mcp_key.to_string(),
                mcp_verdict: row.verdict.to_string(),
                file_installable: row.file_installable,
                transports: row.transports.iter().map(|t| t.to_string()).collect(),
                project_path: row.project_path.to_string(),
                only_if_installed: true,
                rotation: "bridge".to_string(),
                notes: row.notes.to_string(),
            })
            .collect()
    }
}

/// The researched software inventory: every client the tool populates.
///
/// AGENTS.md rule 44 ("all available providers are populated into every
/// software's config") and rule 50 ("tools of the same kind must have the
/// same topology"): one entry per client, each carrying its config path per
/// platform, its MCP registration shape and its transport support, so a
/// writer reads data instead of branching on a client name.
fn default_software() -> Vec<SoftwareTarget> {
    software::entries()
}

/// Uses the real home directory.
///
/// Ported from `omega/internal/settings/defaults.go` (`DefaultSettings`).
pub fn default_settings() -> Result<Settings, String> {
    let home = crate::home::resolve_home(&|key: &str| std::env::var(key).unwrap_or_default())?;
    Ok(defaults(&home))
}

/// Returns the family with the given prefix (case-insensitive).
///
/// Ported from `omega/internal/settings/defaults.go` (`Settings.Family`).
impl Settings {
    /// Looks a provider family up by prefix, case-insensitively.
    pub fn family(&self, prefix: &str) -> Option<&Family> {
        self.providers
            .families
            .iter()
            .find(|family| equal_fold(&family.prefix, prefix))
    }
}

/// Reports whether two strings are equal under ASCII case folding, which is
/// what Go's `strings.EqualFold` does for the ASCII prefixes of this
/// package.
///
/// Ported from `omega/internal/settings/defaults.go` (`equalFold`).
pub fn equal_fold(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut left = a.chars();
    let mut right = b.chars();
    loop {
        match (left.next(), right.next()) {
            (None, None) => return true,
            (Some(ca), Some(cb)) => {
                if !ca.eq_ignore_ascii_case(&cb) {
                    return false;
                }
            }
            _ => return false,
        }
    }
}

/// Returns the trimmed value when it is set, or `None`.
fn non_empty(value: String) -> Option<String> {
    let trimmed = value.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_carry_every_section() {
        let settings = defaults("/home/test");
        assert_eq!(settings.logging.level, "info");
        assert_eq!(settings.logging.output, "stderr");
        assert_eq!(settings.media_fix.threshold, 2);
        assert_eq!(settings.media_fix.keep, 1);
        assert_eq!(settings.media_fix.max_db_bytes.0, 268435456);
        assert_eq!(settings.providers.max_accounts, 99);
        assert_eq!(settings.feed.port, 8090);
        assert_eq!(settings.server.port, 8080);
        assert_eq!(settings.job.worker_count, 4);
        assert_eq!(settings.mcp.tool_output_cap, 30000);
        assert_eq!(settings.memory.compaction.tool_output_cap_bytes, 8192);
        assert!(settings.mcp.enabled);
        assert!(settings.update.enabled && settings.update.require_checksum);
    }

    #[test]
    fn defaults_honour_xdg_lookups() {
        let lookup = |key: &str| match key {
            "XDG_CONFIG_HOME" => "/xdg/config".to_string(),
            "XDG_STATE_HOME" => "/xdg/state".to_string(),
            _ => String::new(),
        };
        let settings = defaults_for("/home/test", &lookup);
        assert_eq!(settings.auto_services.config_dir, "/xdg/config/crush");
        assert_eq!(
            settings.auto_services.state_dir,
            "/xdg/state/omega-auto-services"
        );
    }

    #[test]
    fn family_lookup_is_case_insensitive() {
        let settings = defaults("/home/test");
        let family = settings.family("nvidia").expect("nvidia family");
        assert_eq!(family.prefix, "NVIDIA");
        assert!(settings.family("missing").is_none());
    }
}

/// The inventory invariants: the researched provider families and software
/// families ship as data, and every rule they encode is pinned here so a
/// regression is a failing test rather than a silently missing entry.
///
/// Each test names the rule it enforces and the evidence it is checked
/// against. Every one of them was proven to bite by reverting the change it
/// guards (see the report that landed with this module).
#[cfg(test)]
mod inventory {
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    use super::*;
    use crate::settings::{FREE_MARKER_BOTH, FREE_MARKER_DASH, FREE_MARKER_DEFAULT};

    /// The whole researched provider inventory, as it ships.
    fn families() -> Vec<Family> {
        defaults("/home/test").providers.families
    }

    fn family(prefix: &str) -> Family {
        families()
            .into_iter()
            .find(|family| equal_fold(&family.prefix, prefix))
            .unwrap_or_else(|| panic!("{prefix} is not shipped"))
    }

    /// The families the research proves cannot serve a request, or never
    /// established a base URL. Each one is cited in `PROVIDER_SEEDS`.
    const DEAD: &[&str] = &[
        "GITHUBMODELS", // retired 30 July 2026
        "HYPERBOLIC",   // inference decommissioned
        "YI01",         // 410 model_service_closed
        "LAMBDA",       // no DNS record on any candidate host
        "ANYSCALE",     // Endpoints sunset, 404
        "VERTEXAI",     // base URL pattern unverified
        "WRITER",       // base URL unverified, docs WAF-blocked
        "LIGHTNINGAI",  // old path 410 "moved", new path 403
        "COARENA",      // 503 maintenance mode + the operator's deferral
    ];

    /// The four families the port shipped before the inventory existed. Their
    /// values predate the invariants below and are pinned field by field
    /// instead, so extending the inventory cannot silently change them.
    const PRE_EXISTING: &[&str] = &["NVIDIA", "TOKENHARBOR", "HMS", "COARENA"];

    /// The four families the port shipped before the inventory existed. Their
    /// values are pinned field by field so extending the inventory to 100
    /// cannot silently change what an existing deployment gets.
    #[test]
    fn the_four_pre_existing_families_keep_their_exact_values() {
        let nvidia = family("NVIDIA");
        assert_eq!(nvidia.display_name, "NVIDIA");
        assert_eq!(nvidia.key_prefix, "nvapi-");
        assert_eq!(nvidia.base_url, "https://integrate.api.nvidia.com/v1");
        assert_eq!(nvidia.client_base_url, nvidia.base_url);
        assert_eq!(nvidia.wire_api, "chat");
        assert_eq!(nvidia.free_marker, "");
        assert!(!nvidia.free_suffix);
        assert!(!nvidia.has_pricing);
        assert!(nvidia.use_global_base_url);
        assert_eq!(nvidia.legacy_glob, "nim*.env");
        assert!(!nvidia.primary.is_empty() && !nvidia.small.is_empty());
        assert!(nvidia.enabled);

        let harbor = family("TOKENHARBOR");
        assert_eq!(harbor.display_name, "Token Harbor");
        assert_eq!(harbor.key_prefix, "thk_");
        assert_eq!(harbor.base_url, "https://tokenharbor.ai/v1");
        assert_eq!(harbor.wire_api, "responses");
        assert_eq!(harbor.free_marker, FREE_MARKER_DEFAULT);
        assert!(harbor.free_suffix && harbor.has_pricing && harbor.free_only);
        assert_eq!(harbor.default_max_tokens, 128000);
        assert!(harbor.bare_first_id && harbor.free_models_field);
        assert_eq!(harbor.tier_url, "https://tokenharbor.ai/api/cli/free-tier");
        assert_eq!(harbor.legacy_glob, "tokenharbor*.env");
        assert!(harbor.enabled);

        let hms = family("HMS");
        assert_eq!(hms.display_name, "100milionseek");
        assert_eq!(hms.key_prefix, "hms-");
        assert_eq!(hms.base_url, "https://100milionseek.top/v1");
        assert_eq!(hms.wire_api, "chat");
        assert_eq!(hms.free_marker, FREE_MARKER_DEFAULT);
        assert!(hms.free_suffix && hms.has_pricing);
        assert!(hms.tier_url.is_empty());
        assert!(hms.enabled);

        let coarena = family("COARENA");
        assert_eq!(coarena.display_name, "Coarena");
        assert_eq!(coarena.key_prefix, "coa_");
        assert_eq!(coarena.base_url, "https://coarena.ai/api/v1");
        assert_eq!(coarena.wire_api, "responses");
        assert_eq!(coarena.free_marker, FREE_MARKER_DEFAULT);
        assert_eq!(coarena.models, "all");
        assert!(coarena.has_pricing);
    }

    /// Rule 44: "all available providers are populated into every software's
    /// config." The inventory is 100 families
    /// (`rust/configs/providers.100.md`, "Row count: 100") plus AGENTROUTER,
    /// the Go-shipped family the port dropped and restored, so 101 ship.
    #[test]
    fn every_researched_family_ships() {
        let shipped = families();
        assert_eq!(
            shipped.len(),
            101,
            "the inventory is 100 families plus AGENTROUTER; shipping {} leaves researched providers unshipped",
            shipped.len()
        );
        // The four pre-existing families are a subset, not a replacement.
        for prefix in ["NVIDIA", "TOKENHARBOR", "HMS", "COARENA"] {
            assert!(
                shipped.iter().any(|f| equal_fold(&f.prefix, prefix)),
                "{prefix} regressed out of the inventory"
            );
        }
        // Spot-check rows from the far ends of the inventory and from every
        // auth shape, so a truncated table cannot pass on its first rows.
        for prefix in [
            "OPENAI",
            "ANTHROPIC",
            "GEMINI",
            "STABILITY",
            "ANYSCALE",
            "WAFER",
            "LLM7",
            "SGLANG",
            "KONGAI",
            "ENVOYGATEWAY",
            "XIAOMIMIMO",
            "GITEEAI",
            "DMXAPI",
        ] {
            assert!(
                shipped.iter().any(|f| equal_fold(&f.prefix, prefix)),
                "{prefix} is researched but not shipped"
            );
        }
    }

    /// AGENTS.md rule 45: keys live in the environment as
    /// `<PROVIDER>_AGENT_<n>`. Two families sharing a prefix share an
    /// environment namespace, so one family's key would silently be read as
    /// the other's — an account mix-up with no error anywhere.
    #[test]
    fn every_family_env_prefix_is_unique() {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for entry in families() {
            let prefix = entry.prefix.trim().to_uppercase();
            assert!(
                !prefix.is_empty(),
                "a family with no prefix has no <PREFIX>_AGENT_<n> namespace"
            );
            assert!(
                seen.insert(prefix.clone()),
                "duplicate family prefix {prefix}: two families would read the same {prefix}_AGENT_<n> environment variables"
            );
        }
        assert_eq!(seen.len(), 101);
    }

    /// A family's prefix must also be a legal environment stem:
    /// `Settings::validate` refuses anything outside A-Z, 0-9 and `_`, and a
    /// prefix that failed there could never be read at all.
    #[test]
    fn every_family_prefix_is_a_legal_env_stem() {
        for entry in families() {
            for rune in entry.prefix.trim().to_uppercase().chars() {
                assert!(
                    crate::validate::is_family_prefix_rune(rune),
                    "family {:?} has prefix {:?}, whose rune {rune:?} is not legal in a <PREFIX>_AGENT_<n> stem",
                    entry.display_name,
                    entry.prefix
                );
            }
        }
    }

    /// A dead family is present and off, and `enabled` is the ONLY reason it
    /// is off. Reverting the flag must bring the family back with its base
    /// URL, its wire API and its key prefix intact — which is what proves no
    /// branch is filtering it out somewhere else.
    #[test]
    fn a_dead_family_is_off_because_of_its_flag_and_nothing_else() {
        for prefix in DEAD {
            let entry = family(prefix);
            assert!(
                !entry.enabled,
                "{prefix} is researched as unshippable but ships enabled"
            );
            // Everything a live family carries, a dead one carries too: the
            // entry is complete data, not a placeholder.
            assert!(
                !entry.base_url.is_empty(),
                "{prefix} is disabled and has no base URL, so turning the flag on could not work"
            );
            assert!(
                !entry.display_name.is_empty(),
                "{prefix} is disabled and has no display name"
            );
            assert_eq!(
                entry.client_base_url, entry.base_url,
                "{prefix}'s client endpoint diverges from its probe target"
            );
            assert!(
                matches!(entry.wire_api.as_str(), "" | "chat" | "responses"),
                "{prefix} carries wire_api {:?}, which no consumer accepts",
                entry.wire_api
            );
        }
        // And the complement: no OTHER family is off. A family disabled for a
        // reason the research does not name is a silent outage.
        let shipped = families();
        let off: Vec<&str> = shipped
            .iter()
            .filter(|entry| !entry.enabled)
            .map(|entry| entry.prefix.as_str())
            .collect();
        assert_eq!(
            off.len(),
            DEAD.len(),
            "exactly the researched-unshippable families may be off; found {off:?}"
        );
    }

    /// The four families the task's own flag list names as dead, plus the
    /// corrections the docs pass established. Each is checked against the
    /// value the research settled on, not the stale one the first inventory
    /// recorded.
    #[test]
    fn the_flagged_families_carry_their_corrected_values() {
        // Retired: present, flagged, never live.
        for prefix in ["GITHUBMODELS", "HYPERBOLIC", "YI01", "LAMBDA"] {
            let entry = family(prefix);
            assert!(!entry.enabled, "{prefix} must never be live");
            assert!(
                !entry.health_caveat.is_empty(),
                "{prefix} answers a health code that is not a health answer and carries no caveat"
            );
        }
        // Corrections the docs pass established, shipped as the corrected value.
        assert_eq!(
            family("TGENWEBUI").base_url,
            "http://localhost:5000/v1",
            "the API is on 5000; 7860 is the Gradio web UI and answers HTML with a 200"
        );
        assert_eq!(
            family("DMXAPI").base_url,
            "https://www.dmxapi.com/v1",
            "api.dmxapi.cn serves an expired TLS certificate"
        );
        assert_eq!(
            family("GITEEAI").base_url,
            "https://api.moark.com/v1",
            "ai.gitee.com 302-redirects to moark.com; api.gitee.com serves no API"
        );
        assert!(
            family("XINFERENCE").health_caveat.contains("v3.0"),
            "Xinference's auth default turned on in v3.0 and the entry must say so"
        );
        // The self-hosted gateways have no provider-operated URL; the shipped
        // values are the documented loopback defaults, and neither may keep
        // the inventory's `{gateway-host}` template, which no validator and
        // no client can dial.
        assert_eq!(family("KONGAI").base_url, "http://localhost:8000");
        assert_eq!(family("ENVOYGATEWAY").base_url, "http://localhost:1975/v1");
        for prefix in ["KONGAI", "ENVOYGATEWAY"] {
            assert!(
                !family(prefix).base_url.contains('{'),
                "{prefix} ships a template host no client can resolve"
            );
        }
    }

    /// AGENTS.md rule 15: "the auth token never travels in a URL query string
    /// except on the Gemini surface". One entry carrying `auth: "query"`
    /// anywhere else is a credential in a log file.
    #[test]
    fn gemini_is_the_only_family_with_a_query_string_credential() {
        let shipped = families();
        let query: Vec<&str> = shipped
            .iter()
            .filter(|entry| entry.auth.trim().eq_ignore_ascii_case("query"))
            .map(|entry| entry.prefix.as_str())
            .collect();
        assert_eq!(
            query,
            vec!["GEMINI"],
            "a credential in a URL query string is allowed only on the Gemini surface"
        );
        let gemini = family("GEMINI");
        assert!(
            gemini
                .base_url
                .contains("generativelanguage.googleapis.com"),
            "the query-string exception belongs to Google's native surface"
        );
        // The complement is enforced by the validator, not only by this test:
        // a second family claiming the spelling must be refused.
        let mut settings = defaults("/home/test");
        settings.providers.families[0].auth = "query".to_string();
        let error = settings
            .validate()
            .expect("a second query-string family must be refused");
        assert!(error.contains("rule 15"), "{error}");
        // Every shipped family names an auth shape; an empty one is the
        // bearer default and is allowed, but a shape outside the set is not.
        for entry in families() {
            assert!(
                matches!(
                    entry.auth.trim().to_ascii_lowercase().as_str(),
                    "" | "bearer" | "header" | "query" | "signature" | "basic" | "none"
                ),
                "{}/{} carries auth {:?}",
                entry.prefix,
                entry.display_name,
                entry.auth
            );
        }
    }

    /// A family whose auth is not `Authorization` must name the header it
    /// uses, or the key goes out as a bearer token to an upstream that
    /// refuses one and the failure reads as a bad credential.
    #[test]
    fn a_family_with_its_own_key_header_names_it() {
        for entry in families() {
            if entry.auth.trim().eq_ignore_ascii_case("header") {
                assert!(
                    crate::validate::valid_header_name(&entry.api_key_header),
                    "{}/{} authenticates with its own header but names none",
                    entry.prefix,
                    entry.display_name
                );
            } else {
                assert!(
                    entry.api_key_header.is_empty(),
                    "{}/{} names api_key_header {:?} while its auth is {:?}, so the header would be ignored",
                    entry.prefix,
                    entry.display_name,
                    entry.api_key_header,
                    entry.auth
                );
            }
        }
        // The audit's own case: Anthropic's surface is `x-api-key`.
        assert_eq!(family("ANTHROPIC").api_key_header, "x-api-key");
        assert_eq!(family("AZUREOPENAI").api_key_header, "api-key");
    }

    /// The free-id marker is a settings datum (rule 8, rule 39), and it must
    /// not be derived from anything else: a family with no `tier_url` keeps
    /// exactly the marking it has today.
    #[test]
    fn free_marking_does_not_depend_on_a_tier_url() {
        for entry in families() {
            // A family that marks free ids names how.
            if entry.free_suffix {
                assert!(
                    matches!(
                        entry.free_marker.as_str(),
                        FREE_MARKER_DEFAULT | FREE_MARKER_DASH | FREE_MARKER_BOTH
                    ),
                    "{}/{} marks free ids but its marker {:?} is not a known spelling",
                    entry.prefix,
                    entry.display_name,
                    entry.free_marker
                );
            } else if !PRE_EXISTING.contains(&entry.prefix.as_str()) {
                // A family that does not mark free ids marks nothing. The
                // four families the port shipped before the inventory are
                // exempt: COARENA's paid catalog keeps the `:free` default
                // because that is the value the bridge's unmarked fallback
                // already resolves to, and changing it would change what an
                // existing deployment gets. Its value is pinned field by
                // field in `the_four_pre_existing_families_keep_their_exact_values`.
                assert!(
                    entry.free_marker.is_empty() || entry.free_marker == "none",
                    "{}/{} does not mark free ids yet carries marker {:?}",
                    entry.prefix,
                    entry.display_name,
                    entry.free_marker
                );
            }
            // The marker is a constant of the row, never a function of the
            // tier route: the two families that share a marker with and
            // without one prove the datum stands on its own.
            assert!(
                !entry.tier_url.contains("{"),
                "{}/{} ships a templated tier_url no client can dial",
                entry.prefix,
                entry.display_name
            );
        }
        // The three corrected markers, pinned so a later edit cannot flatten
        // them back to the `:free` default.
        assert_eq!(family("OPENROUTER").free_marker, FREE_MARKER_DEFAULT);
        assert_eq!(family("TOKENHARBOR").free_marker, FREE_MARKER_DEFAULT);
        assert_eq!(family("HMS").free_marker, FREE_MARKER_DEFAULT);
        assert_eq!(family("TOKENROUTER").free_marker, FREE_MARKER_BOTH);
        assert_eq!(family("ZENMUX").free_marker, FREE_MARKER_DASH);
        assert!(family("TOKENROUTER").free_suffix && family("ZENMUX").free_suffix);
        // And the tier routes the research established are the only ones.
        let all = families();
        let with_tier: Vec<&str> = all
            .iter()
            .filter(|entry| !entry.tier_url.is_empty())
            .map(|entry| entry.prefix.as_str())
            .collect();
        assert_eq!(
            with_tier,
            vec!["TOKENHARBOR", "SILICONFLOW", "OPENROUTER"],
            "Novita's documented tier endpoint is dead (404), so it must not ship one"
        );
    }

    /// Every family's health answer that is not a health answer carries the
    /// caveat, and every caveat traces to a dated row in the family's own
    /// research folder.
    #[test]
    fn a_health_answer_that_is_not_a_health_answer_says_so() {
        for prefix in ["GITHUBMODELS", "HYPERBOLIC", "ENVOYGATEWAY", "LOCALAI"] {
            let entry = family(prefix);
            assert!(
                !entry.health_caveat.is_empty(),
                "{prefix}'s health answer is not a health answer and the entry says nothing"
            );
            assert!(
                entry.health_caveat.contains("Evidence:"),
                "{prefix}'s caveat is not cited to the research that established it"
            );
            assert!(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../docs/providers")
                    .join(prefix)
                    .join("behaviours.md")
                    .is_file(),
                "{prefix} has no research folder to cite"
            );
        }
        // The three specific facts the research established.
        assert!(family("GITHUBMODELS").health_caveat.contains("OK"));
        assert!(family("HYPERBOLIC").health_caveat.contains("40401"));
        assert!(
            family("ENVOYGATEWAY")
                .health_caveat
                .contains("AFTER the response")
        );
        assert!(family("LOCALAI").health_caveat.contains("429"));
    }

    /// Rule 1 (and the loader's own contract): the shipped defaults must
    /// validate. 101 families means 101 base URLs, tier URLs and prefixes
    /// through `Settings::validate`, and a family that fails there makes the
    /// whole settings file unloadable.
    #[test]
    fn the_whole_inventory_validates() {
        let settings = defaults("/home/test");
        if let Some(error) = settings.validate() {
            panic!("the shipped defaults do not validate: {error}");
        }
    }

    /// Round trip: every shipped family survives encode → document → decode
    /// unchanged. A family whose data is dropped on the way out is a family
    /// the daemon does not have.
    #[test]
    fn every_family_round_trips_through_the_document() {
        let original = defaults("/home/test");
        let text = crate::json::marshal_indent(&original.to_json());
        let document = crate::json::parse(text.as_bytes()).expect("the document must parse");
        let mut decoded = Settings::default();
        crate::decode::decode_settings(&mut decoded, &document).expect("the document must decode");
        assert_eq!(
            decoded.providers.families.len(),
            original.providers.families.len()
        );
        for (want, got) in original
            .providers
            .families
            .iter()
            .zip(decoded.providers.families.iter())
        {
            assert_eq!(want, got, "family {} did not round trip", want.prefix);
            // The two new data fields specifically: they are the ones a
            // decoder that was not extended would silently drop.
            assert_eq!(want.auth, got.auth);
            assert_eq!(want.health_caveat, got.health_caveat);
        }
        // And the document itself carries them, so `config init` writes them.
        assert!(
            text.contains("\"auth\""),
            "the document carries no auth key"
        );
        assert!(
            text.contains("\"health_caveat\""),
            "the document carries no health_caveat key"
        );
    }

    /// The software inventory round trips too, and survives a load from a
    /// file (the path a writer actually reads).
    #[test]
    fn every_software_entry_round_trips_through_the_document() {
        let original = defaults("/home/test");
        let text = crate::json::marshal_indent(&original.to_json());
        let document = crate::json::parse(text.as_bytes()).expect("the document must parse");
        let mut decoded = Settings::default();
        crate::decode::decode_settings(&mut decoded, &document).expect("the document must decode");
        assert_eq!(original.software, decoded.software);
    }

    /// Rule 44 and rule 26/54: every software entry resolves to a real,
    /// platform-anchored config path, and none resolves to the working
    /// directory. A bare relative path would write into a file nobody reads.
    #[test]
    fn every_software_entry_resolves_to_a_real_platform_path() {
        let entries = defaults("/home/test").software;
        assert!(
            entries.len() >= 41,
            "the software inventory is 41 client families plus goose; only {} ship",
            entries.len()
        );
        let mut slugs: BTreeSet<String> = BTreeSet::new();
        for entry in &entries {
            assert!(
                !entry.slug.is_empty(),
                "a software entry with no slug has no identity"
            );
            assert!(
                slugs.insert(entry.slug.clone()),
                "duplicate software slug {}",
                entry.slug
            );
            assert!(
                matches!(
                    entry.mcp_verdict.as_str(),
                    "FILE" | "CLI" | "MARKETPLACE-GUI" | "API" | "UNKNOWN" | "NONE"
                ),
                "{}/{} carries verdict {:?}",
                entry.slug,
                entry.name,
                entry.mcp_verdict
            );
            for transport in &entry.transports {
                assert!(
                    matches!(transport.as_str(), "stdio" | "sse" | "streamable_http"),
                    "{}/{} claims an unknown transport {transport:?}",
                    entry.slug,
                    entry.name
                );
            }
            if !entry.enabled {
                // A disabled entry must say why, and must not carry a path.
                assert!(
                    entry.config_path_linux.is_empty()
                        && entry.config_path_darwin.is_empty()
                        && entry.config_path_windows.is_empty(),
                    "{}/{} is disabled yet still names config paths",
                    entry.slug,
                    entry.name
                );
                assert!(
                    !entry.notes.is_empty(),
                    "{}/{} is disabled with no note naming what was checked",
                    entry.slug,
                    entry.name
                );
                continue;
            }
            for (platform, path) in [
                ("linux", &entry.config_path_linux),
                ("darwin", &entry.config_path_darwin),
                ("windows", &entry.config_path_windows),
            ] {
                assert!(
                    !path.is_empty(),
                    "{}/{} is enabled with no {platform} config path",
                    entry.slug,
                    entry.name
                );
                assert!(
                    crate::validate::is_anchored_config_path(path),
                    "{}/{} resolves its {platform} path {:?} against the working directory",
                    entry.slug,
                    entry.name,
                    path
                );
                assert!(
                    !path.starts_with('/') && !path.contains("\\\\"),
                    "{}/{} hardcodes an absolute {platform} path {:?} (rule 26, rule 54)",
                    entry.slug,
                    entry.name,
                    path
                );
            }
            // A file-installable client must have somewhere to put the entry.
            if entry.file_installable {
                assert!(
                    !entry.mcp_key.is_empty(),
                    "{}/{} is file-installable but names no MCP registration key",
                    entry.slug,
                    entry.name
                );
            }
        }
    }

    /// The MCP surface counts PLUGIN-MCP-SURFACE.md establishes: 25 of the 42
    /// researched folders are FILE-installable, and the four documented
    /// uniqueness cases carry their own registration key.
    #[test]
    fn the_mcp_surface_matches_the_research() {
        let entries = defaults("/home/test").software;
        let file_installable = entries
            .iter()
            .filter(|entry| entry.file_installable)
            .count();
        assert_eq!(
            file_installable, 25,
            "PLUGIN-MCP-SURFACE.md establishes 25 FILE clients (42 folders including Crush)"
        );
        // Every verdict PLUGIN-MCP-SURFACE.md's tally reports, in its own
        // numbers: 42 folders = 25 FILE + 1 CLI + 3 MARKETPLACE-GUI + 0 API
        // + 8 UNKNOWN + 5 NONE.
        let verdict = |name: &str| {
            entries
                .iter()
                .filter(|entry| entry.mcp_verdict == name)
                .count()
        };
        assert_eq!(verdict("FILE"), 25);
        assert_eq!(verdict("CLI"), 1);
        assert_eq!(verdict("MARKETPLACE-GUI"), 3);
        assert_eq!(verdict("API"), 0);
        assert_eq!(verdict("UNKNOWN"), 8);
        assert_eq!(verdict("NONE"), 5);
        assert_eq!(
            verdict("FILE")
                + verdict("CLI")
                + verdict("MARKETPLACE-GUI")
                + verdict("API")
                + verdict("UNKNOWN")
                + verdict("NONE"),
            42
        );
        // A client is switched on only where the research resolved a writable
        // config file AND the client has a file channel: the 23 whose paths
        // are established and whose verdict is FILE or CLI.
        let enabled = entries.iter().filter(|entry| entry.enabled).count();
        assert_eq!(enabled, 23, "the writable, file-channel clients");
        // The documented uniqueness cases (rule 6), each pinned to its key.
        assert_eq!(software("zed").mcp_key, "context_servers");
        // Zed's macOS column is the config dir, not the data dir: Zed's own
        // `config_dir()` is `~/.config/zed` on every non-Windows platform
        // (`docs/software/zed/behaviours.md`), and the README's
        // `~/Library/Application Support/Zed` is a directory Zed never reads
        // as settings. The row must agree with `paths::zed_settings_path`.
        assert_eq!(
            software("zed").config_path_darwin,
            "~/.config/zed/settings.json"
        );
        assert_eq!(
            software("zed").config_path_darwin,
            software("zed").config_path_linux
        );
        assert_eq!(software("goose").mcp_key, "extensions");
        assert_eq!(software("codex-cli").mcp_key, "mcp_servers");
        assert_eq!(software("crush").mcp_key, "mcp");
        assert_eq!(software("kilo-code").mcp_key, "mcp");
        assert_eq!(software("claude-code").mcp_key, "mcpServers");
        // Goose is the documented case that excludes SSE.
        assert!(!software("goose").transports.contains(&"sse".to_string()));
        assert!(
            software("goose")
                .transports
                .contains(&"streamable_http".to_string())
        );
        // And the established absences are NONE, not UNKNOWN.
        for slug in ["aider", "codeium", "wave", "llm-vscode", "chatgpt-desktop"] {
            assert_eq!(
                software(slug).mcp_verdict,
                "NONE",
                "{slug} is an established absence and must be labelled NONE"
            );
        }
    }

    fn software(slug: &str) -> SoftwareTarget {
        defaults("/home/test")
            .software
            .into_iter()
            .find(|entry| entry.slug == slug)
            .unwrap_or_else(|| panic!("{slug} is not shipped"))
    }

    /// The vendored inventory fixtures under `rust/configs/fixtures/` are the
    /// reviewable artifact behind these tests; this pins that they exist and
    /// that the invalid documents are the ones the validator refuses.
    #[test]
    fn the_inventory_fixtures_are_present_and_refuse_what_they_claim() {
        let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../configs/fixtures");
        for name in ["provider-inventory", "software-inventory"] {
            let dir = fixtures.join(name);
            for file in ["README.md", "valid.settings.json", "invalid.settings.json"] {
                assert!(dir.join(file).is_file(), "fixture {name}/{file} is missing");
            }
        }
        let invalid =
            std::fs::read_to_string(fixtures.join("provider-inventory/invalid.settings.json"))
                .expect("the invalid provider fixture must be readable");
        let document = crate::json::parse(invalid.as_bytes()).expect("the fixture must parse");
        let mut settings = defaults("/home/test");
        let error = match crate::decode::decode_settings(&mut settings, &document) {
            Ok(()) => settings
                .validate()
                .expect("the invalid provider fixture must be refused"),
            Err(error) => error,
        };
        assert!(!error.is_empty(), "{error}");
        // The software fixture's invalid document is refused for the reasons
        // it carries: a config path that resolves to the working directory,
        // an unknown transport, and a file-installable client with no
        // registration key.
        let invalid =
            std::fs::read_to_string(fixtures.join("software-inventory/invalid.settings.json"))
                .expect("the invalid software fixture must be readable");
        let document = crate::json::parse(invalid.as_bytes()).expect("the fixture must parse");
        let mut settings = defaults("/home/test");
        let error = match crate::decode::decode_settings(&mut settings, &document) {
            Ok(()) => settings
                .validate()
                .expect("the invalid software fixture must be refused"),
            Err(error) => error,
        };
        assert!(
            error.contains("software[0]"),
            "the refusal must name the offending software entry: {error}"
        );
        // And the valid software fixture decodes into the entries the
        // research describes: five shapes, including the two whose MCP key
        // differs from `mcpServers` and the one that excludes SSE.
        let valid =
            std::fs::read_to_string(fixtures.join("software-inventory/valid.settings.json"))
                .expect("the valid software fixture must be readable");
        let document = crate::json::parse(valid.as_bytes()).expect("the fixture must parse");
        let mut settings = defaults("/home/test");
        crate::decode::decode_settings(&mut settings, &document)
            .expect("the valid software fixture must decode");
        assert_eq!(settings.software.len(), 5);
        assert_eq!(settings.software[1].mcp_key, "context_servers");
        assert_eq!(settings.software[2].mcp_key, "extensions");
        assert!(
            !settings.software[2].transports.contains(&"sse".to_string()),
            "goose does not support SSE"
        );
        assert!(
            settings.software[2]
                .transports
                .contains(&"streamable_http".to_string())
        );
    }
}
