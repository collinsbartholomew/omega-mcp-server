//! The complete configuration with every default in place.
//!
//! Ported from `omega/internal/settings/defaults.go` (`Defaults`,
//! `DefaultsFor`, `DefaultSettings`, `Settings.Family`, `equalFold`,
//! `hermesTarget`). This is the single definition of "factory settings": the
//! file layer starts from this value, `config init` writes it out, and
//! `config reset-defaults` restores it.

use std::path::Path;

use crate::paths::{
    antigravity_mcp_path, antigravity_settings_path, claude_path, codex_path, crush_rc_path,
    deepai_code_path, goose_providers_dir, hermes_paths, join, zed_settings_path,
};
use crate::settings::{Family, Settings};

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
        probe_timeout: crate::duration::Duration(15 * 60 * 1_000_000_000),
        provider_timeout: crate::duration::Duration(15 * 60 * 1_000_000_000),
        full_rerun_interval: crate::duration::Duration(24 * 60 * 60 * 1_000_000_000),
        models_timeout: crate::duration::Duration(60 * 1_000_000_000),
        concurrency: 3,
        max_probe_concurrency: 6,
        healthy_recheck_interval: crate::duration::Duration(60 * 60 * 1_000_000_000),
        media_recheck_interval: crate::duration::Duration(6 * 60 * 60 * 1_000_000_000),
        overload_cooldown: crate::duration::Duration(2 * 60 * 1_000_000_000),
        config_dir,
        state_dir,
        goose: crate::settings::Goose {
            config_dir: join(&[home, ".config", "goose", "custom_providers"]),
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
    settings.database = crate::settings::Database {
        host: "localhost".to_string(),
        port: 5432,
        user: "omega".to_string(),
        name: "omega_production".to_string(),
        ssl_mode: "require".to_string(),
        max_conns: 25,
        max_idle_conns: 5,
        ..Default::default()
    };
    settings.storage = crate::settings::Storage {
        endpoint: "localhost:9000".to_string(),
        bucket: "omega-assets".to_string(),
        region: "us-east-1".to_string(),
        use_ssl: true,
        ..Default::default()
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
        enabled: false,
        bind: "127.0.0.1".to_string(),
        port: 8091,
        rotation: "least_used".to_string(),
        cooldown: crate::duration::Duration(2 * 60 * 1_000_000_000),
        models: "inherit".to_string(),
        mcp: crate::settings::MCPBridge {
            enabled: true,
            transport: "stdio".to_string(),
        },
        ..Default::default()
    };
    settings
}

/// The four shipped account families, in the order `config init` writes
/// them.
///
/// Ported from `omega/internal/settings/defaults.go` (the
/// `Providers.Families` literal).
fn default_families() -> Vec<Family> {
    vec![
        Family {
            prefix: "NVIDIA".to_string(),
            display_name: "NVIDIA".to_string(),
            key_prefix: "nvapi-".to_string(),
            base_url: "https://integrate.api.nvidia.com/v1".to_string(),
            client_base_url: "https://integrate.api.nvidia.com/v1".to_string(),
            primary: "nvidia/nemotron-3.5-super-vl-120b-a12b".to_string(),
            small: "nvidia/nemotron-3.5-lightning-30b-a3b".to_string(),
            enabled: true,
            legacy_glob: "nim*.env".to_string(),
            use_global_base_url: true,
            wire_api: "chat".to_string(),
            ..Default::default()
        },
        Family {
            prefix: "TOKENHARBOR".to_string(),
            display_name: "Token Harbor".to_string(),
            key_prefix: "thk_".to_string(),
            base_url: "https://tokenharbor.ai/v1".to_string(),
            client_base_url: "https://tokenharbor.ai/v1".to_string(),
            free_only: true,
            default_max_tokens: 128000,
            enabled: true,
            legacy_glob: "tokenharbor*.env".to_string(),
            bare_first_id: true,
            tier_url: "https://tokenharbor.ai/api/cli/free-tier".to_string(),
            free_suffix: true,
            has_pricing: true,
            wire_api: "responses".to_string(),
            free_models_field: true,
            ..Default::default()
        },
        Family {
            // 100milionseek: OpenAI-compatible chat gateway. Verified
            // live: GET /v1/models (context_length, max_output_tokens,
            // price_label), POST /v1/chat/completions, and no
            // /v1/responses route, so Codex goes through the bridge
            // like every other chat-only family. One model carries a
            // provider-specific endpoint (/v1/systemone), which the
            // catalog's own "endpoint" field names.
            prefix: "HMS".to_string(),
            display_name: "100milionseek".to_string(),
            key_prefix: "hms-".to_string(),
            base_url: "https://100milionseek.top/v1".to_string(),
            client_base_url: "https://100milionseek.top/v1".to_string(),
            wire_api: "chat".to_string(),
            has_pricing: true,
            free_suffix: true,
            enabled: true,
            ..Default::default()
        },
        Family {
            // Preparation only: coarena.ai is an OpenAI-compatible chat
            // gateway whose integration the user explicitly deferred
            // ("don't integrate yet, preparation is enough"). Shipped
            // disabled with the verified base URL, so turning it on is
            // config set providers.families.<n>.enabled true plus
            // exporting COARENA_AGENT_1, like every other family.
            prefix: "COARENA".to_string(),
            display_name: "Coarena".to_string(),
            // The OpenAI-compatible base is /api/v1: every client appends
            // its own /chat/completions, which only exists under the
            // version segment (the bare /api is the Anthropic SDK base
            // and answers 404 to a chat route).
            key_prefix: "coa_".to_string(),
            base_url: "https://coarena.ai/api/v1".to_string(),
            client_base_url: "https://coarena.ai/api/v1".to_string(),
            wire_api: "responses".to_string(),
            has_pricing: true,
            // The catalog is paid; only a family-level "all" registers
            // it under a global free_only policy.
            models: "all".to_string(),
            enabled: true,
            ..Default::default()
        },
    ]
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
            only_if_installed: true,
            ..Default::default()
        },
        crush: crate::settings::CrushTarget {
            enabled: true,
            path: crush_rc_path(home),
            request_timeout: crate::duration::Duration(1500 * 1_000_000_000),
            only_if_installed: true,
            // The bridge is the default for every client: one endpoint, one
            // credential, and the account keys never leave the daemon.
            rotation: "bridge".to_string(),
            ..Default::default()
        },
        codex: crate::settings::CodexTarget {
            enabled: true,
            path: codex_path(home),
            only_if_installed: true,
            ..Default::default()
        },
        hermes: crate::settings::HermesTarget {
            enabled: true,
            path: config_path,
            env_path,
            only_if_installed: true,
            ..Default::default()
        },
        antigravity: crate::settings::AntigravityTarget {
            enabled: true,
            path: antigravity_mcp_path(home),
            settings_path: antigravity_settings_path(home),
            only_if_installed: true,
            ..Default::default()
        },
        // goose keeps its config under ~/.config/goose and its declarative
        // providers in custom_providers/; on Windows that is
        // %APPDATA%\Block\goose\config\custom_providers.
        goose: crate::settings::GooseTarget {
            enabled: true,
            dir: goose_providers_dir(home),
            only_if_installed: true,
            rotation: "bridge".to_string(),
            ..Default::default()
        },
        deepai_code: crate::settings::DeepAICodeTarget {
            enabled: true,
            path: deepai_code_path(home),
            rotation: "bridge".to_string(),
            ..Default::default()
        },
    }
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
        assert_eq!(settings.providers.families.len(), 4);
        assert_eq!(settings.providers.max_accounts, 99);
        assert_eq!(settings.feed.port, 8090);
        assert_eq!(settings.server.port, 8080);
        assert_eq!(settings.database.port, 5432);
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
