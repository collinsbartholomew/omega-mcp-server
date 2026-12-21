//! Periodic sync, canonical-DB delta exchange, master tracking, verified
//! handover and the zellij workspace for the local box and the Instabox
//! machines.
//!
//! This crate replaces the single-file Node service that ran before it. The
//! operator's direction that produced this design:
//!
//! - **rsync, not git.** No `pull`, no `push`, no auto-commit. The working
//!   trees (and their `.git` directories, guarded — see [`file_sync`]) are
//!   mirrored between all three nodes, bidirectionally, excluding everything
//!   the repository's own `.gitignore` excludes.
//! - **Rust, not Node.** The Node service needed a runtime on every box and
//!   idled at ~100 MB RSS; this binary is a few MB and starts instantly.
//!
//! Roles are detected from the hostname (`OMEGA_SYNC_ROLE=local|M1|M5`
//! overrides). `local` is the operator's own box; `M1`/`M5` are the two
//! Instabox machines, of which exactly one is the running master at a time.

pub mod clock;
pub mod config;
pub mod file_sync;
pub mod log;
pub mod master;
pub mod shell;
pub mod sqlite_delta;
pub mod workspace;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The role this process is running as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Local,
    M1,
    M5,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Local => "local",
            Role::M1 => "M1",
            Role::M5 => "M5",
        }
    }

    /// Whether this role is one of the Instabox machines (as opposed to the
    /// operator's own box).
    pub fn is_machine(self) -> bool {
        !matches!(self, Role::Local)
    }

    /// The machine this role hands over to, or `None` when it is not a machine.
    pub fn peer(self) -> Option<Role> {
        match self {
            Role::M1 => Some(Role::M5),
            Role::M5 => Some(Role::M1),
            Role::Local => None,
        }
    }
}

impl std::fmt::Display for Role {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Detect the role: an explicit `OMEGA_SYNC_ROLE` wins, otherwise the hostname
/// decides, and anything unrecognised is the local box.
pub fn detect_role() -> Role {
    if let Ok(v) = std::env::var("OMEGA_SYNC_ROLE") {
        match v.trim().to_ascii_lowercase().as_str() {
            "m1" => return Role::M1,
            "m5" => return Role::M5,
            _ => return Role::Local,
        }
    }
    let host = std::fs::read_to_string("/proc/sys/kernel/hostname")
        .or_else(|_| std::fs::read_to_string("/etc/hostname"))
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if host.contains("machine-one") {
        Role::M1
    } else if host.contains("machine-five") {
        Role::M5
    } else {
        Role::Local
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_is_the_other_machine() {
        assert_eq!(Role::M1.peer(), Some(Role::M5));
        assert_eq!(Role::M5.peer(), Some(Role::M1));
        assert_eq!(Role::Local.peer(), None);
    }

    #[test]
    fn only_machines_are_machines() {
        assert!(Role::M1.is_machine());
        assert!(Role::M5.is_machine());
        assert!(!Role::Local.is_machine());
    }

    #[test]
    fn role_strings_are_stable() {
        assert_eq!(Role::Local.as_str(), "local");
        assert_eq!(Role::M1.as_str(), "M1");
        assert_eq!(Role::M5.as_str(), "M5");
    }
}
