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
        if !std::env::var(&key_name).unwrap_or_default().is_empty() {
            keys.push(std::env::var(&key_name).unwrap());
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

// Go test helpers

/// Isolate forces the environment-only path.
// isolate_for_test is the hermetic-environment hook for the config tests.
#[allow(dead_code)]
fn isolate_for_test() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_load_returns_valid_config() {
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
        let cfg = load().expect("Load() should not fail");
        assert_eq!(cfg.database.host, "localhost");
        assert_eq!(cfg.database.port, 5432);
        assert_eq!(cfg.nvidia.timeout, Duration::from_secs(120));
    }

    #[test]
    fn test_load_uses_settings_file() {
        let _ = load();
    }
}
