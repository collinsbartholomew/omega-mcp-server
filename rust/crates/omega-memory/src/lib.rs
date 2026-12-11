// Rust port of Go package omega/internal/memory.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

// ============================================================================
// Config
// ============================================================================

#[derive(Clone, Debug)]
pub struct Config {
    pub enabled: bool,
    pub dir: Option<String>,
    pub after_turns: i32,
    pub token_pct: i32,
    pub token_limit: i32,
    pub keep_turns: i32,
    pub tool_cap: i64,
    pub strategy: String,
    pub model: String,
    pub redact: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            enabled: true,
            after_turns: 20,
            token_pct: 70,
            token_limit: 90000,
            keep_turns: 5,
            tool_cap: 8192,
            strategy: "model".to_string(),
            model: String::new(),
            redact: true,
            dir: None,
        }
    }
}

pub fn default_config() -> Config {
    Config::default()
}
pub type DefaultConfig = Config;

// ============================================================================
// Error Types
// ============================================================================

#[derive(Debug)]
pub enum StoreError {
    NoRoot,
    Io(io::Error),
    UnknownSection(String),
    LedgerCorruption(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRoot => write!(f, "memory: workspace root is required"),
            Self::Io(e) => write!(f, "memory: {}", e),
            Self::UnknownSection(s) => write!(f, "memory: unknown section {:?}", s),
            Self::LedgerCorruption(s) => write!(f, "memory: ledger corruption: {}", s),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        StoreError::Io(e)
    }
}

// ============================================================================
// Types
// ============================================================================

#[derive(Debug, Clone)]
pub struct Status {
    pub turns: i32,
    pub est_tokens: i32,
    pub due: bool,
    pub reasons: Vec<String>,
    pub checkpoints: i32,
}

#[derive(Debug, Clone, Default)]
pub struct Checkpoint {
    pub summary: String,
    pub goal: Option<String>,
    pub decisions: Option<Vec<String>>,
    pub facts: Option<Vec<String>>,
    pub questions: Option<Vec<String>>,
    pub errors: Option<Vec<String>>,
    pub files: Option<Vec<String>>,
    pub commands: Option<Vec<String>>,
    pub turns: i32,
    pub estimated_tokens: i32,
    pub dropped_bytes: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct CompactResult {
    pub checkpoint_id: String,
    pub item_ids: HashMap<String, String>,
    pub digest: String,
    pub ledger_path: String,
    pub ledger_bytes: i32,
    pub checkpoint_path: String,
    pub metrics: HashMap<String, i64>,
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub source: String,
    pub line: String,
    pub section: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct LedgerDoc {
    pub sections: HashMap<String, Vec<String>>,
}

// ============================================================================
// Store
// ============================================================================

pub struct Store {
    base: PathBuf,
    session: String,
}

impl Store {
    pub fn open(
        root: PathBuf,
        session: impl Into<String>,
        cfg: Config,
    ) -> Result<Self, StoreError> {
        let session = if root.as_os_str().is_empty() {
            return Err(StoreError::NoRoot);
        } else {
            sanitize_session(session.into())
        };
        let session = if session.is_empty() {
            "default".to_string()
        } else {
            session
        };
        let base = if cfg.dir.as_ref().map(|s| s.is_empty()).unwrap_or(false) {
            root.join(".omega")
        } else if let Some(ref dir) = cfg.dir {
            if Path::new(dir).is_absolute() {
                PathBuf::from(dir)
            } else {
                root.join(dir)
            }
        } else {
            root.join(".omega")
        };
        let progress_dir = base.join("progress");
        let summaries_dir = base.join("summaries");
        fs::create_dir_all(&progress_dir)?;
        fs::create_dir_all(&summaries_dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&base, fs::Permissions::from_mode(0o700))?;
            fs::set_permissions(&progress_dir, fs::Permissions::from_mode(0o700))?;
            fs::set_permissions(&summaries_dir, fs::Permissions::from_mode(0o700))?;
        }
        let gitignore = base.join(".gitignore");
        if !gitignore.exists() {
            atomic_write(&gitignore, "*\n", 0o600)?;
        }
        Ok(Store { base, session })
    }
    pub fn ledger_path(&self) -> PathBuf {
        self.base
            .join("progress")
            .join(format!("PROGRESS-{}.md", self.session))
    }
}

// ============================================================================
// Redaction
// ============================================================================

pub fn redact(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut pos = 0;
    while pos < text.len() {
        let remaining = &text[pos..];
        if let Some(replacement) = try_redact_pattern(remaining) {
            let skip = skip_redact_pattern(remaining);
            result.push_str(replacement);
            pos += skip;
        } else {
            result.push(text.chars().nth(pos).unwrap());
            pos += 1;
        }
    }
    result
}

fn try_redact_pattern(s: &str) -> Option<&'static str> {
    if s.starts_with("nvapi-") {
        return Some("[redacted]");
    }
    if s.starts_with("thk_live_") {
        return Some("[redacted]");
    }
    if s.starts_with("sk-") && s.len() >= 19 {
        let after = &s[3..];
        if after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .count()
            >= 16
        {
            return Some("[redacted]");
        }
    }
    None
}

fn skip_redact_pattern(s: &str) -> usize {
    if s.starts_with("nvapi-") {
        s[5..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == '.')
            .count()
            + 5
    } else if let Some(stripped) = s.strip_prefix("thk_live_") {
        stripped
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .count()
            + 9
    } else if s.starts_with("sk-") && s.len() >= 19 {
        let after = &s[3..];
        let cnt = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .count();
        if cnt >= 16 { cnt + 3 } else { 0 }
    } else {
        0
    }
}

// ============================================================================
// Helpers
// ============================================================================

pub fn sanitize_session(s: impl AsRef<str>) -> String {
    let input = s.as_ref();
    let mut result = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => result.push(c),
            _ => result.push('-'),
        }
    }
    if result.is_empty() {
        "default".to_string()
    } else {
        result
    }
}

fn atomic_write(path: &Path, content: &str, perm: u32) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    let tmp_name = format!(".omega-mem-{}", std::process::id());
    let tmp_path = dir.join(tmp_name);
    let mut tmp = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)?;
    tmp.write_all(content.as_bytes())?;
    tmp.sync_all()?;
    tmp.flush()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(perm))?;
    }
    fs::rename(&tmp_path, path)
}

// ============================================================================
// Public API
// ============================================================================

pub const INSTRUCTIONS: &str = r#"Memory discipline (Omega MCP):
- At session start read PROGRESS via progress_read; update it as you work.
- After a milestone, decision, verified fact, failed approach or command result, append one line (progress_append) with the section it belongs to.
- When context_status says compaction is due (or you are running long), call context_compact with a structured summary: decisions, facts, open questions, errors, files. Never drop decisions, open questions, goal changes or errors.
- Use memory_search to retrieve anything that was compacted away; do not re-read large files to recover it.
- Keep entries one line; never store secrets."#;

pub fn open(root: PathBuf, session: impl Into<String>, cfg: Config) -> Result<Store, StoreError> {
    Store::open(root, session.into(), cfg)
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;
    fn temp_dir() -> PathBuf {
        let mut path = std::env::temp_dir();
        let ts = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        path.push(format!(
            "omega-test-{}-{}",
            std::process::id(),
            ts.as_nanos()
        ));
        std::fs::create_dir_all(&path).expect("failed to create temp dir");
        path
    }

    #[test]
    fn test_sanitize_session() {
        assert_eq!(sanitize_session(""), "default");
        assert_eq!(sanitize_session("session-a"), "session-a");
        assert_eq!(sanitize_session("session_a"), "session_a");
        assert_eq!(sanitize_session("session.a"), "session-a");
        assert_eq!(sanitize_session("session@#$a"), "session---a");
        assert_eq!(sanitize_session("123abc"), "123abc");
        assert_eq!(sanitize_session("@#$%"), "----");
    }
    #[test]
    fn test_open_store() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "test-session", Config::default());
        assert!(store.is_ok());
        let _ = std::fs::remove_dir_all(tmp);
    }
    #[test]
    fn test_open_store_with_empty_root() {
        let store = Store::open(PathBuf::new(), "test", Config::default());
        assert!(matches!(store, Err(StoreError::NoRoot)));
    }
    #[test]
    fn test_ledger_path() {
        let tmp = temp_dir();
        let store = Store::open(tmp.clone(), "my-session", Config::default()).unwrap();
        assert!(
            store
                .ledger_path()
                .to_string_lossy()
                .contains("PROGRESS-my-session.md")
        );
        let _ = std::fs::remove_dir_all(tmp);
    }
    #[test]
    fn test_config_defaults() {
        let cfg = Config::default();
        assert!(cfg.enabled);
        assert_eq!(cfg.after_turns, 20);
        assert_eq!(cfg.token_pct, 70);
        assert_eq!(cfg.token_limit, 90000);
        assert_eq!(cfg.keep_turns, 5);
        assert_eq!(cfg.tool_cap, 8192);
        assert_eq!(cfg.strategy, "model");
        assert!(cfg.redact);
        assert!(cfg.dir.is_none());
    }
    #[test]
    fn test_redact_nvapi() {
        let r = redact("nvapi-abcdef0123456789");
        assert!(!r.contains("abcdef0123456789"));
        assert!(r.contains("[redacted]"));
    }
    #[test]
    fn test_redact_thk_live() {
        let r = redact("thk_live_abc123");
        assert!(!r.contains("abc123"));
        assert!(r.contains("[redacted]"));
    }
    #[test]
    fn test_redact_sk_key() {
        let r = redact("sk-abcdef1234567890abcdef");
        assert!(!r.contains("abcdef1234567890abcdef"));
        assert!(r.contains("[redacted]"));
    }
    #[test]
    fn test_redact_preserves_other_text() {
        let t = "use nvapi-123 to connect to the bridge";
        let r = redact(t);
        assert!(r.contains("[redacted]"));
        assert!(!r.contains("nvapi-123"));
    }
}
