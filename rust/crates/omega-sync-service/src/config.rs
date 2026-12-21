//! Where everything lives and what the operator may turn on.
//!
//! Paths follow the operator's box exactly as the previous service did: the
//! canonical DB is `@OMEGA/.crush/crush.db`, state lives under
//! `~/.local/state/omega-sync-service`, and the log is `~/.omega-sync-service.log`.
//! Nothing here is machine-specific — every path is derived from `$HOME`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Role;

/// SSH port the Instabox gateway listens on.
pub const SSH_PORT: u16 = 2222;
/// The two Instabox machine names, as the API reports them.
pub const M1_NAME: &str = "instabox-machine-one";
pub const M5_NAME: &str = "instabox-machine-five";
/// Fallback gateway hosts; `INSTABOX_MACHINE_1` / `INSTABOX_MACHINE_5` in
/// `~/.zshrc` win when set.
pub const M1_HOST_DEFAULT: &str = "ibssh_vzx6zyzyfklawmhmkt2dqrjpeq@ssh.instabox.sh";
pub const M5_HOST_DEFAULT: &str = "ibssh_pjna5pbigjay3zueguirb4f5hi@ssh.instabox.sh";
/// The zellij session the workspace lives in.
pub const SESSION: &str = "omega-workspace";

/// Every path this service uses, derived from one home directory.
#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
    pub omega: PathBuf,
    /// The canonical database every node converges on.
    pub canon_db: PathBuf,
    /// The pre-migration canonical DB, used only to seed a fresh node.
    pub old_canon_db: PathBuf,
    /// The project directory that holds `.crush/crush.db` (workspace cwd).
    pub canon_dir: PathBuf,
    pub state_dir: PathBuf,
    pub log_file: PathBuf,
    pub lock_file: PathBuf,
    pub pid_file: PathBuf,
    pub tmp_dir: PathBuf,
    pub trash_dir: PathBuf,
    pub conflict_dir: PathBuf,
    pub config_file: PathBuf,
}

impl Paths {
    pub fn new(home: &Path) -> Self {
        let omega = home.join("@OMEGA");
        let canon_db = omega.join(".crush").join("crush.db");
        let canon_dir = canon_db.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_else(|| omega.clone());
        let state_dir = home.join(".local").join("state").join("omega-sync-service");
        Self {
            home: home.to_path_buf(),
            omega: omega.clone(),
            canon_db,
            old_canon_db: omega.join("crush-sessions").join(".crush").join("crush.db"),
            canon_dir,
            log_file: home.join(".omega-sync-service.log"),
            lock_file: state_dir.join("handover.lock"),
            pid_file: state_dir.join("daemon.pid"),
            tmp_dir: state_dir.join("tmp"),
            trash_dir: state_dir.join("trash"),
            conflict_dir: state_dir.join("conflicts"),
            state_dir,
            config_file: home.join(".config").join("omega").join("sync-service.json"),
        }
    }

    /// Resolve from the environment: `OMEGA_SYNC_HOME`, then `$HOME`, then
    /// `$USERPROFILE` (Windows), and finally the canonical DB override.
    pub fn from_env() -> Self {
        let home = std::env::var("OMEGA_SYNC_HOME")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var("HOME").ok().map(PathBuf::from))
            .or_else(|| std::env::var("USERPROFILE").ok().map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        let mut p = Self::new(&home);
        if let Ok(db) = std::env::var("OMEGA_CANON_DB") {
            if !db.trim().is_empty() {
                let db = PathBuf::from(db);
                p.canon_dir = db.parent().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_else(|| p.omega.clone());
                p.canon_db = db;
            }
        }
        p
    }

    /// Create every directory the service writes to.
    pub fn ensure_dirs(&self) {
        for d in [&self.state_dir, &self.tmp_dir, &self.trash_dir, &self.conflict_dir] {
            let _ = std::fs::create_dir_all(d);
        }
        if let Some(parent) = self.log_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
    }
}

/// What the operator may turn off. Defaults stay in force until changed, and a
/// fresh config can always be regenerated from these (AGENTS.md rule 46).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub enabled: bool,
    pub sync_files: bool,
    pub sync_db: bool,
    pub handover: bool,
    pub workspace: bool,
    pub auto_start_machine: bool,
    pub daemon_tick_ms: u64,
    pub db_interval_ms: u64,
    pub file_interval_ms: u64,
    pub master_interval_ms: u64,
    pub handover_buffer_seconds: u64,
    /// Extra path globs treated as machine-unique (never synced).
    pub unique_globs: Vec<String>,
    pub quiet: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            sync_files: true,
            sync_db: true,
            handover: true,
            workspace: true,
            auto_start_machine: true,
            daemon_tick_ms: 15_000,
            db_interval_ms: 30_000,
            file_interval_ms: 90_000,
            master_interval_ms: 30_000,
            handover_buffer_seconds: 600,
            unique_globs: Vec::new(),
            quiet: false,
        }
    }
}

impl Config {
    /// Load the operator's config, falling back to the defaults for anything
    /// absent. Unknown keys are ignored on purpose: the file outlives this
    /// service's own field set, and refusing to start over a stale key would
    /// take the running system down for no reason.
    pub fn load(paths: &Paths) -> Self {
        let mut cfg = Self::default();
        if let Ok(text) = std::fs::read_to_string(&paths.config_file) {
            if let Ok(parsed) = serde_json::from_str::<Self>(&text) {
                cfg = parsed;
            }
        }
        if std::env::var("OMEGA_SYNC_QUIET").map(|v| v == "1").unwrap_or(false) {
            cfg.quiet = true;
        }
        cfg
    }
}

/// The home directory, honouring the same overrides [`Paths::from_env`] uses.
pub fn home_dir() -> PathBuf {
    std::env::var("OMEGA_SYNC_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var("HOME").ok().map(PathBuf::from))
        .or_else(|| std::env::var("USERPROFILE").ok().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Read one `export NAME=value` (or bare `NAME=value`) line out of `~/.zshrc`.
///
/// The keys live in the operator's shell environment as a convention this tool
/// reads, never invents (AGENTS.md rule 45), so the shell rc is the source.
pub fn read_zsh_value(home: &Path, name: &str) -> String {
    let Ok(text) = std::fs::read_to_string(home.join(".zshrc")) else {
        return String::new();
    };
    for line in text.lines() {
        let line = line.trim_start();
        let line = line.strip_prefix("export ").unwrap_or(line);
        if let Some((key, value)) = line.split_once('=') {
            if key.trim() != name {
                continue;
            }
            let value = value.trim();
            let quoted = (value.starts_with('"') && value.ends_with('"') && value.len() >= 2)
                || (value.starts_with('\'') && value.ends_with('\'') && value.len() >= 2);
            if quoted {
                return value[1..value.len() - 1].to_string();
            }
            return value.split_whitespace().next().unwrap_or("").to_string();
        }
    }
    String::new()
}

/// The gateway host for a machine role, from the environment or the default.
pub fn ssh_host_for(role: Role, home: &Path) -> String {
    let env_name = match role {
        Role::M1 => "INSTABOX_MACHINE_1",
        Role::M5 => "INSTABOX_MACHINE_5",
        Role::Local => return String::new(),
    };
    let raw = read_zsh_value(home, env_name);
    let raw = if raw.is_empty() {
        match role {
            Role::M1 => M1_HOST_DEFAULT,
            Role::M5 => M5_HOST_DEFAULT,
            Role::Local => return String::new(),
        }
    } else {
        raw.as_str()
    };
    // A value may carry a leading `-p <port>`; the host is the first token.
    raw.split_whitespace()
        .filter(|t| *t != "-p" && !t.chars().all(|c| c.is_ascii_digit()))
        .next()
        .unwrap_or("")
        .to_string()
}

/// The API key for a machine, falling back to the shared key on its own box.
pub fn api_key_for(role: Role, home: &Path) -> String {
    let label = match role {
        Role::M1 => "M1",
        Role::M5 => "M5",
        Role::Local => return String::new(),
    };
    let key = read_zsh_value(home, &format!("INSTABOX_API_KEY_{label}"));
    if !key.is_empty() {
        return key;
    }
    if role.is_machine() {
        read_zsh_value(home, "INSTABOX_API_KEY")
    } else {
        String::new()
    }
}

/// Locate the `instabox` CLI: the operator's volta install first, then the
/// system paths.
pub fn instabox_bin(home: &Path) -> PathBuf {
    let candidates = [
        home.join(".volta").join("bin").join("instabox"),
        PathBuf::from("/usr/bin/instabox"),
        PathBuf::from("/usr/local/bin/instabox"),
    ];
    for p in candidates {
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("instabox")
}

/// The machine name for a role, or `None` when the role is not a machine.
pub fn name_for_role(role: Role) -> Option<&'static str> {
    match role {
        Role::M1 => Some(M1_NAME),
        Role::M5 => Some(M5_NAME),
        Role::Local => None,
    }
}

/// The role for a machine name reported by the API.
pub fn role_for_name(name: &str) -> Option<Role> {
    if name == M1_NAME {
        Some(Role::M1)
    } else if name == M5_NAME {
        Some(Role::M5)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_come_from_home_not_from_a_dev_machine() {
        let p = Paths::new(Path::new("/tmp/does-not-matter"));
        assert!(p.canon_db.ends_with("@OMEGA/.crush/crush.db"));
        assert!(p.canon_dir.ends_with("@OMEGA"));
        assert!(p.log_file.ends_with(".omega-sync-service.log"));
        assert!(p.state_dir.ends_with(".local/state/omega-sync-service"));
    }

    #[test]
    fn canon_dir_is_the_project_dir_above_the_db() {
        let p = Paths::new(Path::new("/home/someone"));
        assert_eq!(p.canon_dir, Path::new("/home/someone/@OMEGA"));
    }

    #[test]
    fn defaults_survive_an_empty_config_file() {
        let tmp = tempfile::tempdir().unwrap();
        let p = Paths::new(tmp.path());
        let cfg = Config::load(&p);
        assert!(cfg.enabled);
        assert!(cfg.sync_files);
        assert_eq!(cfg.handover_buffer_seconds, 600);
    }

    #[test]
    fn a_partial_config_keeps_the_other_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let p = Paths::new(tmp.path());
        std::fs::create_dir_all(p.config_file.parent().unwrap()).unwrap();
        std::fs::write(&p.config_file, r#"{"syncDb":false,"handoverBufferSeconds":900}"#).unwrap();
        let cfg = Config::load(&p);
        assert!(!cfg.sync_db);
        assert_eq!(cfg.handover_buffer_seconds, 900);
        assert!(cfg.sync_files, "untouched keys keep their default");
    }

    #[test]
    fn unknown_keys_do_not_stop_the_service_from_starting() {
        let tmp = tempfile::tempdir().unwrap();
        let p = Paths::new(tmp.path());
        std::fs::create_dir_all(p.config_file.parent().unwrap()).unwrap();
        std::fs::write(&p.config_file, r#"{"syncFiles":false,"someFutureKey":{"a":1}}"#).unwrap();
        let cfg = Config::load(&p);
        assert!(!cfg.sync_files);
    }

    #[test]
    fn zsh_values_are_read_in_every_supported_form() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join(".zshrc"),
            "export A=\"double\"\nexport B='single'\nC=bare extra\nexport  D = spaced\n",
        )
        .unwrap();
        assert_eq!(read_zsh_value(tmp.path(), "A"), "double");
        assert_eq!(read_zsh_value(tmp.path(), "B"), "single");
        assert_eq!(read_zsh_value(tmp.path(), "C"), "bare");
        assert_eq!(read_zsh_value(tmp.path(), "MISSING"), "");
    }

    #[test]
    fn host_env_wins_over_the_default_and_leads_with_port_stripped() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join(".zshrc"),
            "export INSTABOX_MACHINE_1=\"-p 2222 ibssh_example@ssh.instabox.sh\"\n",
        )
        .unwrap();
        assert_eq!(ssh_host_for(Role::M1, tmp.path()), "ibssh_example@ssh.instabox.sh");
        // Without the env the documented default is used.
        assert_eq!(ssh_host_for(Role::M5, tmp.path()), M5_HOST_DEFAULT);
    }

    #[test]
    fn names_and_roles_round_trip() {
        assert_eq!(role_for_name(M1_NAME), Some(Role::M1));
        assert_eq!(role_for_name(M5_NAME), Some(Role::M5));
        assert_eq!(role_for_name("something-else"), None);
        assert_eq!(name_for_role(Role::M1), Some(M1_NAME));
        assert_eq!(name_for_role(Role::Local), None);
    }
}
