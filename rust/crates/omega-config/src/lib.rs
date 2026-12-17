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

/// The runtime configuration of the production binaries (`omega-cmd-api`,
/// `omega-cmd-media-mcp`, `omega-cmd-worker`).
///
/// Ported from `omega/internal/config/config.go` (`Config`) minus the two
/// sections the port never built:
///
/// - **`database` is gone.** The Go tree pointed at PostgreSQL
///   (`internal/database`, `dbConn.Pool`). This port's `omega-database` is a
///   file-backed store opened from its own paths and takes no host, port,
///   user, password, database name, SSL mode or pool size, so a
///   `DatabaseConfig` here described a server nothing in the workspace could
///   reach. Worse than inert: [`Config::validate`] used to *fail* on an empty
///   `database.host`, so an install that never set `DB_HOST` could be refused
///   by a binary that never opens a database.
/// - **`storage` is gone.** The Go tree pointed at S3. `omega-storage` has
///   zero dependents in this workspace — no binary imports it — so an
///   endpoint, bucket, region, access key and secret key here were a
///   credential-shaped advertisement for a capability that does not exist.
///
/// Both sections still load: a settings file carrying `database` or `storage`
/// is accepted and simply not mapped, so an existing file does not break.
#[derive(Clone, Debug, Default)]
pub struct Config {
    pub server: ServerConfig,
    pub nvidia: NVIDIAConfig,
    pub mcp: MCPConfig,
    pub job: JobConfig,
    pub memory: MemoryConfig,
}

#[derive(Clone, Debug, Default)]
pub struct ServerConfig {
    /// The address the server binds.
    ///
    /// **Unread by the port, deliberately.** Every binary that serves binds
    /// `127.0.0.1` by name: the production API carries provider credentials and
    /// the MCP server carries the operator's media, and neither should become
    /// reachable off-host because an environment variable said so. The Go tree
    /// bound `cfg.Server.Host`, whose default is `0.0.0.0`; the port narrowed
    /// that on purpose rather than honouring it. Setting `SERVER_HOST` changes
    /// nothing — only [`ServerConfig::port`] is read.
    pub host: String,
    pub port: u16,
    /// How long a request may take to arrive.
    ///
    /// Read by `omega-cmd-api`, which puts it on every accepted connection as a
    /// socket read deadline; zero means "no deadline", the pre-wiring behaviour.
    /// `omega-cmd-media-mcp`'s HTTP transport is built inside `omega-mcp`,
    /// which takes no timeout argument, so that binary does not read it yet.
    pub read_timeout: Duration,
    /// How long a response may take to be written. Same reader and same
    /// zero-means-no-deadline rule as [`ServerConfig::read_timeout`].
    pub write_timeout: Duration,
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
    pub name: String,
    pub version: String,
    pub transport: String,
    pub tool_output_cap: i32,
}

/// The job orchestrator's configuration.
///
/// Only [`JobConfig::worker_count`] is read: `omega-cmd-worker` sizes its pool
/// with it and nothing else in the workspace reads this section. The other four
/// fields are recorded here because the settings tree carries them and
/// `config show` renders them, and each names the mechanism the port does not
/// have, so a reader can see why setting one changes nothing:
///
/// - `queue_size` — the pool's queue is an unbounded `mpsc::channel`
///   (`omega_jobs::WorkerPool`); there is no bound to set, and no back-pressure
///   to configure.
/// - `max_retries` — `omega_jobs::Job` does carry a `max_retries`, but the only
///   reader is `InMemoryOrchestrator::retry`, which no production path calls:
///   a failed job is requeued by the caller, not by a scheduler. Wiring the
///   setting would move the dead read, not remove it.
/// - `retry_delay` — there is no retry scheduler to space a retry out.
/// - `job_timeout` — no job is ever timed out; a running job runs until its
///   processor returns.
/// - `concurrency_limit` — `WorkerPool::start(workers)` is the only
///   concurrency control, and it is `worker_count`. A second, independent limit
///   would need a semaphore the pool does not have.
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
        nvidia: NVIDIAConfig {
            api_key: settings.nvidia.api_key.clone(),
            api_keys: api_keys(&settings.nvidia.api_key),
            base_url: settings.nvidia.base_url.clone(),
            timeout: nanos(&settings.nvidia.timeout),
            max_retries: settings.nvidia.max_retries as i32,
        },
        mcp: MCPConfig {
            enabled: settings.mcp.enabled,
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
        assert_eq!(cfg.server.port, 8080);
    }

    #[test]
    fn test_from_settings_maps_every_section() {
        let _guard = EnvGuard::clear();
        let mut settings = omega_settings::defaults("/home/test");
        settings.server.host = "10.0.0.1".to_string();
        settings.server.port = 9123;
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

    /// The removed `database` section no longer carries a password into the
    /// runtime config. `Config` derives `Debug`, so before the removal every
    /// `dbg!`/error log of a config printed the database password and the S3
    /// secret key; after it, neither string appears anywhere in the value.
    /// Restoring `Config::database`/`Config::storage` (and their `from_settings`
    /// mapping) makes this test fail.
    #[test]
    fn the_removed_sections_carry_no_credentials_into_the_runtime_config() {
        let _guard = EnvGuard::clear();
        // The legacy sections are built as a DOCUMENT, not as struct fields:
        // the fields are gone, so a test that sets them cannot compile — and the
        // case worth proving is the one an operator actually has, a file from
        // before the removal. `omega-settings` recognises both keys and ignores
        // them, so the document loads and carries nothing.
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{"database":{"host":"db.example","password":"OMEGA-DB-PASSWORD-MUST-NOT-TRAVEL","user":"OMEGA-DB-USER-MUST-NOT-TRAVEL"},"storage":{"endpoint":"s3.example","access_key":"OMEGA-S3-ACCESS-MUST-NOT-TRAVEL","secret_key":"OMEGA-S3-SECRET-MUST-NOT-TRAVEL"}}"#,
        )
        .expect("write the legacy document");
        let lookup = |key: &str| -> String {
            if key == "HOME" {
                return "/home/test".to_string();
            }
            std::env::var(key).unwrap_or_default()
        };
        // `omega_settings::load` takes the path as `&str` (load.rs); the temp
        // path is always UTF-8, and the sibling test below converts the same
        // way. Passing `&PathBuf` here was a type error the missing `tempfile`
        // dev-dependency had been masking (E0433 stopped type-checking here).
        let settings = omega_settings::load(
            path.to_str().expect("the temp path is UTF-8"),
            &lookup,
        )
        .expect("a file carrying the removed sections must still load");
        let cfg = from_settings(&settings);
        let rendered = format!("{cfg:?}");
        for secret in [
            "OMEGA-DB-PASSWORD-MUST-NOT-TRAVEL",
            "OMEGA-DB-USER-MUST-NOT-TRAVEL",
            "OMEGA-S3-ACCESS-MUST-NOT-TRAVEL",
            "OMEGA-S3-SECRET-MUST-NOT-TRAVEL",
        ] {
            assert!(
                !rendered.contains(secret),
                "the runtime config still carries {secret}"
            );
        }
    }

    /// The false fatal is gone: `validate` used to refuse a config whose
    /// `database.host` was empty, so a binary that never opens a database could
    /// be killed at startup over a variable nobody set. With the `database`
    /// section removed there is no `database.host` for `validate` to refuse, so
    /// a config that opens no database validates — and the port's own
    /// requirements (a bind host, a positive port, a provider base URL) still
    /// fire.
    ///
    /// The config is built with those requirements satisfied rather than using
    /// `Config::default()`: the derived default leaves `server.host` and
    /// `nvidia.base_url` empty and `server.port` zero, which the server and
    /// nvidia checks still refuse, so the default is not a config that can pass
    /// `validate()` — asserting `is_ok()` on it tested the wrong thing.
    #[test]
    fn validate_no_longer_refuses_a_database_this_port_does_not_open() {
        let mut cfg = Config::default();
        cfg.server.host = "127.0.0.1".to_string();
        cfg.server.port = 8080;
        cfg.nvidia.base_url = "https://ai.api.nvidia.com".to_string();
        assert!(
            cfg.validate().is_ok(),
            "a config that opens no database must validate: {:?}",
            cfg.validate()
        );

        // The port's own requirements still fire: a zero port is refused.
        cfg.server.port = 0;
        assert_eq!(
            cfg.validate(),
            Err("server.port must be positive".to_string()),
            "the checks that remain must still fire"
        );
    }

    /// A settings file that still carries `database` and `storage` loads without
    /// error: a removed knob must not break an existing file. The sections are
    /// decoded by `omega-settings` and simply not mapped into [`Config`].
    #[test]
    fn a_file_still_carrying_the_removed_sections_loads_without_error() {
        let _guard = EnvGuard::clear();
        let dir = std::env::temp_dir().join(format!(
            "omega-config-removed-sections-{}-{}",
            std::process::id(),
            line!()
        ));
        std::fs::create_dir_all(&dir).expect("the temp dir must be creatable");
        let path = dir.join("settings.json");
        let path = path.to_string_lossy().into_owned();

        // Write the legacy document by hand, the way an operator's file from
        // before the removal would look. The sections are recognised and
        // ignored rather than decoded, so there is nothing to assert they
        // carry — the assertion is that the file LOADS and the runtime view
        // built from it validates.
        std::fs::write(
            &path,
            r#"{"database":{"host":"db.example","password":"legacy-password"},"storage":{"bucket":"legacy-bucket"}}"#,
        )
        .expect("the legacy document must be written");

        let lookup = |key: &str| -> String {
            if key == "HOME" {
                return "/home/test".to_string();
            }
            std::env::var(key).unwrap_or_default()
        };
        let loaded = omega_settings::load(&path, &lookup)
            .expect("a file carrying database and storage must still load");
        // The shipped defaults survived the removal untouched: recognising and
        // ignoring two sections must not disturb the other sixteen.
        assert!(
            loaded.validate().is_none(),
            "the shipped defaults must still validate after ignoring two sections"
        );

        // And the config layer built from it validates: the sections are gone
        // from the runtime view, not turned into a refusal.
        let cfg = from_settings(&loaded);
        assert!(cfg.validate().is_ok(), "{:?}", cfg.validate());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
