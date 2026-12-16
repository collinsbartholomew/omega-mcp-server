//! Ported from `omega/internal/config/config.go` and `omega/internal/config/config_test.go`.

use std::time::Duration;

// Simplest possible env var access - just use std::env::var directly

// Go `Load()` reads config from env vars.
pub fn load() -> Result<Config, String> {
    let cfg = Config {
        // Server
        server: ServerConfig {
            host: std::env::var("SERVER_HOST").unwrap_or_else(|_| "0.0.0.0".into()),
            port: std::env::var("SERVER_PORT")
                .unwrap_or_else(|_| "8080".into())
                .parse()
                .unwrap_or(8080) as u16,
            read_timeout: Duration::from_secs(30),
            write_timeout: Duration::from_secs(30),
        },
        // Database
        database: DatabaseConfig {
            host: std::env::var("DB_HOST").unwrap_or_else(|_| "localhost".into()),
            port: std::env::var("DB_PORT")
                .unwrap_or_else(|_| "5432".into())
                .parse()
                .unwrap_or(5432) as u16,
            user: std::env::var("DB_USER").unwrap_or_else(|_| "omega".into()),
            password: std::env::var("DB_PASSWORD").unwrap_or_default(),
            db_name: std::env::var("DB_NAME").unwrap_or_else(|_| "omega_production".into()),
            ssl_mode: std::env::var("DB_SSL_MODE").unwrap_or_else(|_| "disable".into()),
            max_conns: std::env::var("DB_MAX_CONNS")
                .unwrap_or_else(|_| "25".into())
                .parse()
                .unwrap_or(25),
            max_idle_conns: std::env::var("DB_MAX_IDLE_CONNS")
                .unwrap_or_else(|_| "5".into())
                .parse()
                .unwrap_or(5),
        },
        // Storage
        storage: StorageConfig {
            endpoint: std::env::var("STORAGE_ENDPOINT").unwrap_or_else(|_| "localhost:9000".into()),
            access_key_id: std::env::var("STORAGE_ACCESS_KEY").unwrap_or_default(),
            secret_access_key: std::env::var("STORAGE_SECRET_KEY").unwrap_or_default(),
            bucket: std::env::var("STORAGE_BUCKET").unwrap_or_else(|_| "omega-assets".into()),
            region: std::env::var("STORAGE_REGION").unwrap_or_else(|_| "us-east-1".into()),
            use_ssl: std::env::var("STORAGE_USE_SSL")
                .unwrap_or_else(|_| "false".into())
                .parse()
                .unwrap_or(false),
        },
        // NVIDIA
        nvidia: NVIDIAConfig {
            api_key: std::env::var("NVIDIA_API_KEY").unwrap_or_default(),
            api_keys: load_nvidia_key_pool(),
            base_url: std::env::var("NVIDIA_BASE_URL")
                .unwrap_or_else(|_| "https://ai.api.nvidia.com".into()),
            timeout: Duration::from_secs(120),
            max_retries: std::env::var("NVIDIA_MAX_RETRIES")
                .unwrap_or_else(|_| "3".into())
                .parse()
                .unwrap_or(3),
        },
        // MCP
        mcp: MCPConfig {
            enabled: std::env::var("OMEGA_MCP_ENABLED")
                .unwrap_or_else(|_| "true".into())
                .parse()
                .unwrap_or(true),
            models: parse_str_slice("OMEGA_MCP_MODELS", vec![]),
            name: std::env::var("MCP_SERVER_NAME").unwrap_or_else(|_| "omega-media-mcp".into()),
            version: std::env::var("MCP_SERVER_VERSION").unwrap_or_else(|_| "1.0.0".into()),
            transport: std::env::var("MCP_TRANSPORT").unwrap_or_else(|_| "stdio".into()),
            tool_output_cap: std::env::var("OMEGA_MCP_TOOL_OUTPUT_CAP")
                .unwrap_or_else(|_| "30000".into())
                .parse()
                .unwrap_or(30000),
        },
        // Memory
        memory: MemoryConfig {
            enabled: std::env::var("OMEGA_MEMORY_ENABLED")
                .unwrap_or_else(|_| "true".into())
                .parse()
                .unwrap_or(true),
            dir: std::env::var("OMEGA_MEMORY_DIR").unwrap_or_default(),
            redact: true,
            after_turns: std::env::var("OMEGA_MEMORY_AFTER_TURNS")
                .unwrap_or_else(|_| "20".into())
                .parse()
                .unwrap_or(20),
            token_pct: std::env::var("OMEGA_MEMORY_TOKEN_PCT")
                .unwrap_or_else(|_| "70".into())
                .parse()
                .unwrap_or(70),
            token_limit: std::env::var("OMEGA_MEMORY_TOKEN_LIMIT")
                .unwrap_or_else(|_| "90000".into())
                .parse()
                .unwrap_or(90000),
            keep_turns: std::env::var("OMEGA_MEMORY_KEEP_TURNS")
                .unwrap_or_else(|_| "5".into())
                .parse()
                .unwrap_or(5),
            tool_cap: std::env::var("OMEGA_MEMORY_TOOL_CAP")
                .unwrap_or_else(|_| "8192".into())
                .parse()
                .unwrap_or(8192) as i64,
            strategy: std::env::var("OMEGA_MEMORY_STRATEGY").unwrap_or_else(|_| "model".into()),
            model: std::env::var("OMEGA_MEMORY_MODEL").unwrap_or_default(),
        },
        // Job
        job: JobConfig {
            worker_count: std::env::var("JOB_WORKER_COUNT")
                .unwrap_or_else(|_| "4".into())
                .parse()
                .unwrap_or(4),
            queue_size: std::env::var("JOB_QUEUE_SIZE")
                .unwrap_or_else(|_| "100".into())
                .parse()
                .unwrap_or(100),
            max_retries: std::env::var("JOB_MAX_RETRIES")
                .unwrap_or_else(|_| "3".into())
                .parse()
                .unwrap_or(3),
            retry_delay: Duration::from_secs(5),
            job_timeout: Duration::from_secs(3600),
            concurrency_limit: std::env::var("JOB_CONCURRENCY_LIMIT")
                .unwrap_or_else(|_| "10".into())
                .parse()
                .unwrap_or(10),
        },
    };

    cfg.validate()?;

    Ok(cfg)
}

// Helper: parse comma-separated string slice
fn parse_str_slice(name: &str, default: Vec<String>) -> Vec<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
        .unwrap_or(default)
}

// Helper: load NVIDIA key pool from env vars NVIDIA_API_KEY_1, NVIDIA_API_KEY_2, NVIDIA_API_KEY_3.
fn load_nvidia_key_pool() -> Vec<String> {
    let mut keys = Vec::new();
    for i in 1..=3 {
        let key_name = format!("NVIDIA_API_KEY_{}", i);
        // One read per name: checking for the variable and then reading it
        // again is a double fetch whose second half needed an `unwrap()`.
        if let Ok(value) = std::env::var(&key_name)
            && !value.is_empty()
        {
            keys.push(value);
        }
    }
    if keys.is_empty() {
        let fallback = std::env::var("NVIDIA_API_KEY").unwrap_or_default();
        if !fallback.is_empty() {
            keys.push(fallback);
        }
    }
    keys
}

// Config structs

#[derive(Clone, Debug, Default)]
pub struct Config {
    pub server: ServerConfig,
    pub database: DatabaseConfig,
    pub storage: StorageConfig,
    pub nvidia: NVIDIAConfig,
    pub mcp: MCPConfig,
    pub job: JobConfig,
    pub memory: MemoryConfig,
}

#[derive(Clone, Debug, Default)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub read_timeout: Duration,
    pub write_timeout: Duration,
}

#[derive(Clone, Debug, Default)]
pub struct DatabaseConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub db_name: String,
    pub ssl_mode: String,
    pub max_conns: i32,
    pub max_idle_conns: i32,
}

#[derive(Clone, Debug, Default)]
pub struct StorageConfig {
    pub endpoint: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub bucket: String,
    pub region: String,
    pub use_ssl: bool,
}

#[derive(Clone, Debug, Default)]
pub struct NVIDIAConfig {
    pub api_key: String,
    pub api_keys: Vec<String>,
    pub base_url: String,
    pub timeout: Duration,
    pub max_retries: i32,
}

#[derive(Clone, Debug, Default)]
pub struct MCPConfig {
    pub enabled: bool,
    pub models: Vec<String>,
    pub name: String,
    pub version: String,
    pub transport: String,
    pub tool_output_cap: i32,
}

#[derive(Clone, Debug, Default)]
pub struct JobConfig {
    pub worker_count: i32,
    pub queue_size: i32,
    pub max_retries: i32,
    pub retry_delay: Duration,
    pub job_timeout: Duration,
    pub concurrency_limit: i32,
}

#[derive(Clone, Debug, Default)]
pub struct MemoryConfig {
    pub enabled: bool,
    pub dir: String,
    pub redact: bool,
    pub after_turns: i32,
    pub token_pct: i32,
    pub token_limit: i32,
    pub keep_turns: i32,
    pub tool_cap: i64,
    pub strategy: String,
    pub model: String,
}

impl Config {
    pub fn validate(&self) -> Result<(), String> {
        if self.server.host.is_empty() {
            return Err("server.host must not be empty".into());
        }
        if self.server.port == 0 {
            return Err("server.port must be positive".into());
        }
        if self.database.host.is_empty() {
            return Err("database.host must not be empty".into());
        }
        if self.database.port == 0 {
            return Err("database.port must be positive".into());
        }
        if self.nvidia.base_url.is_empty() {
            return Err("nvidia.base_url must not be empty".into());
        }
        Ok(())
    }
}

/// `Load` is the Go-spelling alias of [`load`]: it builds the config from the
/// process environment, with every value holding its default unless an
/// environment variable changes it.
///
/// The Go spelling is intentional (`omega/internal/config/config.go` exports
/// `Load`), so the snake_case rule is waived for this function only.
#[allow(non_snake_case)]
pub fn Load() -> Result<Config, String> {
    load()
}

/// Builds a [`Config`] from a fully resolved [`omega_settings::Settings`]
/// tree, so the daemon's single JSON settings file can feed the config layer
/// without re-reading the environment.
///
/// Port of `omega/internal/config/config.go` (`FromSettings`).
pub fn from_settings(settings: &omega_settings::Settings) -> Config {
    let nanos =
        |field: &omega_settings::Duration| std::time::Duration::from_nanos(field.0.max(0) as u64);
    Config {
        server: ServerConfig {
            host: settings.server.host.clone(),
            port: settings.server.port as u16,
            read_timeout: nanos(&settings.server.read_timeout),
            write_timeout: nanos(&settings.server.write_timeout),
        },
        database: DatabaseConfig {
            host: settings.database.host.clone(),
            port: settings.database.port as u16,
            user: settings.database.user.clone(),
            password: settings.database.password.clone(),
            db_name: settings.database.name.clone(),
            ssl_mode: settings.database.ssl_mode.clone(),
            max_conns: settings.database.max_conns as i32,
            max_idle_conns: settings.database.max_idle_conns as i32,
        },
        storage: StorageConfig {
            endpoint: settings.storage.endpoint.clone(),
            access_key_id: settings.storage.access_key.clone(),
            secret_access_key: settings.storage.secret_key.clone(),
            bucket: settings.storage.bucket.clone(),
            region: settings.storage.region.clone(),
            use_ssl: settings.storage.use_ssl,
        },
        nvidia: NVIDIAConfig {
            api_key: settings.nvidia.api_key.clone(),
            api_keys: api_keys(&settings.nvidia.api_key),
            base_url: settings.nvidia.base_url.clone(),
            timeout: nanos(&settings.nvidia.timeout),
            max_retries: settings.nvidia.max_retries as i32,
        },
        mcp: MCPConfig {
            enabled: settings.mcp.enabled,
            models: Vec::new(),
            name: settings.mcp.name.clone(),
            version: settings.mcp.version.clone(),
            transport: settings.mcp.transport.clone(),
            tool_output_cap: settings.mcp.tool_output_cap as i32,
        },
        job: JobConfig {
            worker_count: settings.job.worker_count as i32,
            queue_size: settings.job.queue_size as i32,
            max_retries: settings.job.max_retries as i32,
            retry_delay: nanos(&settings.job.retry_delay),
            job_timeout: nanos(&settings.job.timeout),
            concurrency_limit: settings.job.concurrency_limit as i32,
        },
        memory: MemoryConfig {
            enabled: settings.memory.enabled,
            dir: settings.memory.dir.clone(),
            redact: settings.memory.redact,
            after_turns: settings.memory.compaction.after_turns as i32,
            token_pct: settings.memory.compaction.token_budget_pct as i32,
            token_limit: settings.memory.compaction.token_budget_tokens as i32,
            keep_turns: settings.memory.compaction.keep_turns as i32,
            tool_cap: settings.memory.compaction.tool_output_cap_bytes,
            strategy: settings.memory.compaction.strategy.clone(),
            model: settings.memory.compaction.model.clone(),
        },
    }
}

/// The Go-spelling alias of [`from_settings`] (`FromSettings` in the Go
/// source).
#[allow(non_snake_case)]
pub fn FromSettings(settings: &omega_settings::Settings) -> Config {
    from_settings(settings)
}

/// One API key as a one-entry pool, or empty when there is none.
fn api_keys(key: &str) -> Vec<String> {
    if key.is_empty() {
        Vec::new()
    } else {
        vec![key.to_string()]
    }
}

// Environment-only path: the Go test for the settings file is not ported
// (the Rust `Load` reads the process environment, which is what the Go
// `isolate()` helper does too). These tests clear every variable the crate
// reads so a developer's shell cannot change the outcome.

#[cfg(test)]
mod tests {
    use super::*;

    /// Every environment variable the `load` path reads, so the tests can
    /// isolate themselves from a developer's shell while keeping the
    /// process's environment intact (the guard restores it on drop).
    const KNOWN_ENV: &[&str] = &[
        "SERVER_HOST",
        "SERVER_PORT",
        "DB_HOST",
        "DB_PORT",
        "DB_USER",
        "DB_PASSWORD",
        "DB_NAME",
        "DB_SSL_MODE",
        "DB_MAX_CONNS",
        "DB_MAX_IDLE_CONNS",
        "STORAGE_ENDPOINT",
        "STORAGE_ACCESS_KEY",
        "STORAGE_SECRET_KEY",
        "STORAGE_BUCKET",
        "STORAGE_REGION",
        "STORAGE_USE_SSL",
        "NVIDIA_API_KEY",
        "NVIDIA_API_KEY_1",
        "NVIDIA_API_KEY_2",
        "NVIDIA_API_KEY_3",
        "NVIDIA_BASE_URL",
        "NVIDIA_MAX_RETRIES",
        "MCP_SERVER_NAME",
        "MCP_SERVER_VERSION",
        "MCP_TRANSPORT",
        "OMEGA_MCP_ENABLED",
        "OMEGA_MCP_MODELS",
        "OMEGA_MCP_TOOL_OUTPUT_CAP",
        "OMEGA_MEMORY_ENABLED",
        "OMEGA_MEMORY_DIR",
        "OMEGA_MEMORY_AFTER_TURNS",
        "OMEGA_MEMORY_TOKEN_PCT",
        "OMEGA_MEMORY_TOKEN_LIMIT",
        "OMEGA_MEMORY_KEEP_TURNS",
        "OMEGA_MEMORY_TOOL_CAP",
        "OMEGA_MEMORY_STRATEGY",
        "OMEGA_MEMORY_MODEL",
        "JOB_WORKER_COUNT",
        "JOB_QUEUE_SIZE",
        "JOB_MAX_RETRIES",
        "JOB_CONCURRENCY_LIMIT",
    ];

    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Restores every known variable on drop. Serialized with a lock so two
    /// tests cannot undo each other's isolation.
    struct EnvGuard {
        _lock: std::sync::MutexGuard<'static, ()>,
        saved: Vec<(&'static str, Option<String>)>,
    }

    impl EnvGuard {
        fn clear() -> Self {
            let lock = ENV_LOCK.lock().unwrap();
            let saved = KNOWN_ENV
                .iter()
                .map(|&name| {
                    let value = std::env::var(name).ok();
                    if value.is_some() {
                        unsafe { std::env::remove_var(name) };
                    }
                    (name, value)
                })
                .collect();
            Self { _lock: lock, saved }
        }

        fn set(&mut self, name: &'static str, value: &str) {
            unsafe { std::env::set_var(name, value) };
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for (name, value) in &self.saved {
                unsafe {
                    match value {
                        Some(value) => std::env::set_var(name, value),
                        None => std::env::remove_var(name),
                    }
                }
            }
        }
    }

    #[test]
    fn test_load_returns_valid_config() {
        let _guard = EnvGuard::clear();
        let cfg = load().expect("Load() should not fail");
        assert!(
            !cfg.server.host.is_empty(),
            "Server.Host should not be empty"
        );
        assert!(cfg.server.port > 0, "Server.Port should be positive");
        assert!(
            !cfg.nvidia.base_url.is_empty(),
            "NVIDIA.BaseURL should not be empty"
        );
    }

    #[test]
    fn test_load_defaults() {
        let _guard = EnvGuard::clear();
        let cfg = load().expect("Load() should not fail");
        assert_eq!(cfg.database.host, "localhost");
        assert_eq!(cfg.database.port, 5432);
        assert_eq!(cfg.nvidia.timeout, Duration::from_secs(120));
        assert_eq!(cfg.job.worker_count, 4);
    }

    #[test]
    fn test_environment_wins_over_defaults() {
        let mut guard = EnvGuard::clear();
        guard.set("JOB_WORKER_COUNT", "11");
        guard.set("SERVER_PORT", "9123");
        let cfg = load().expect("Load() should not fail");
        assert_eq!(cfg.job.worker_count, 11);
        assert_eq!(cfg.server.port, 9123);
    }

    #[test]
    fn test_load_alias_calls_load() {
        let _guard = EnvGuard::clear();
        let cfg = Load().expect("Load() should not fail");
        assert_eq!(cfg.database.host, "localhost");
        assert_eq!(cfg.server.port, 8080);
    }

    #[test]
    fn test_from_settings_maps_every_section() {
        let _guard = EnvGuard::clear();
        let mut settings = omega_settings::defaults("/home/test");
        settings.server.host = "10.0.0.1".to_string();
        settings.server.port = 9123;
        settings.database.host = "db.example".to_string();
        settings.database.port = 5433;
        settings.nvidia.api_key = "nvapi-secret".to_string();
        settings.nvidia.base_url = "https://nvidia.example/v1".to_string();
        settings.mcp.enabled = false;
        settings.mcp.name = "mcp".to_string();
        settings.job.worker_count = 7;
        settings.memory.enabled = false;
        settings.memory.dir = "/mem".to_string();

        let cfg = from_settings(&settings);
        assert_eq!(cfg.server.host, "10.0.0.1");
        assert_eq!(cfg.server.port, 9123);
        assert_eq!(cfg.database.host, "db.example");
        assert_eq!(cfg.database.port, 5433);
        assert_eq!(cfg.nvidia.api_key, "nvapi-secret");
        assert_eq!(cfg.nvidia.api_keys, vec!["nvapi-secret"]);
        assert_eq!(cfg.nvidia.base_url, "https://nvidia.example/v1");
        assert!(!cfg.mcp.enabled);
        assert_eq!(cfg.mcp.name, "mcp");
        assert_eq!(cfg.job.worker_count, 7);
        assert!(!cfg.memory.enabled);
        assert_eq!(cfg.memory.dir, "/mem");
    }

    #[test]
    fn from_settings_with_no_nvidia_key_has_empty_pool() {
        let _guard = EnvGuard::clear();
        let mut settings = omega_settings::defaults("/home/test");
        settings.nvidia.api_key = String::new();
        let cfg = from_settings(&settings);
        assert!(cfg.nvidia.api_keys.is_empty());
    }

    #[test]
    fn from_settings_go_spelling_alias_matches_from_settings() {
        let _guard = EnvGuard::clear();
        let mut settings = omega_settings::defaults("/home/test");
        settings.server.host = "10.0.0.1".to_string();
        settings.server.port = 9123;
        settings.nvidia.api_key = "nvapi-secret".to_string();
        let expected = from_settings(&settings);
        let actual = FromSettings(&settings);
        assert_eq!(actual.server.host, expected.server.host);
        assert_eq!(actual.server.port, expected.server.port);
        assert_eq!(actual.nvidia.api_key, expected.nvidia.api_key);
        assert_eq!(actual.nvidia.api_keys, expected.nvidia.api_keys);
    }
}
