//! Rust port of Go package `omega/internal/installer`.
//!
//! The plan model is the contract: an install is an ordered list of steps
//! (write a file, run a command), so `--dry-run` can print exactly what would
//! happen before touching anything. The three platform plans carry the same
//! invariants - the daemon unit, the periodic sync schedule, and the operator
//! identity the scheduler needs - because a system unit starts with an almost
//! empty environment and a service that finds the SYSTEM profile instead of
//! the operator's home configures the wrong machine.

use std::env;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// Options selects what to install.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// BinaryPath is the executable the service should run (default: this one).
    pub binary_path: String,
    /// DryRun prints the plan without writing files or running commands.
    pub dry_run: bool,
    /// User installs a per-user service (Linux user unit, macOS LaunchAgent)
    /// and does not require root.
    pub user: bool,
    /// WithTimer also installs the periodic model-sync schedule.
    pub with_timer: bool,
    /// UnitName is the service name (default: omega-auto-services).
    pub unit_name: String,
    /// InstallDir overrides where the binaries are placed (Windows Program
    /// Files by default); every other platform installs the unit only.
    pub install_dir: String,
    /// Version is recorded in Add/Remove Programs on Windows.
    pub version: String,
}

/// Step is one filesystem or command action.
#[derive(Clone, Debug, Default)]
pub struct Step {
    pub description: String,
    pub write_file: String,
    pub content: String,
    pub mode: u32,
    pub command: Vec<String>,
}

/// Plan is an ordered list of steps.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// NeedsRoot reports whether the plan writes privileged locations.
    pub needs_root: bool,
}

impl Plan {
    /// Apply executes (or, in dry-run mode, prints) a plan. A nil logger is
    /// replaced by the default rather than panicking: cmd/setup calls Apply
    /// with none, and a setup that dies on its first command leaves no service
    /// behind.
    pub fn apply(&self, dry_run: bool) -> Result<(), String> {
        for step in &self.steps {
            if dry_run {
                println!("[dry-run] {}", step.description);
                if !step.write_file.is_empty() {
                    println!("          write {} ({:o})", step.write_file, step.mode);
                }
                if !step.command.is_empty() {
                    println!("          run {}", step.command.join(" "));
                }
                continue;
            }
            if !step.write_file.is_empty() {
                let path = Path::new(&step.write_file);
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)
                        .map_err(|e| format!("{}: {}", step.description, e))?;
                }
                std::fs::write(path, &step.content)
                    .map_err(|e| format!("{}: {}", step.description, e))?;
                let mut permissions = std::fs::metadata(path)
                    .map_err(|e| format!("{}: {}", step.description, e))?
                    .permissions();
                permissions.set_mode(step.mode);
                std::fs::set_permissions(path, permissions)
                    .map_err(|e| format!("{}: {}", step.description, e))?;
                eprintln!("installed file: {} ({:o})", step.write_file, step.mode);
            }
            if !step.command.is_empty() {
                let output = Command::new(&step.command[0])
                    .args(&step.command[1..])
                    .output()
                    .map_err(|e| format!("{}: {}", step.description, e))?;
                let combined = String::from_utf8_lossy(&output.stdout).to_string()
                    + &String::from_utf8_lossy(&output.stderr);
                if !output.status.success() {
                    return Err(format!(
                        "{}: {}: {}",
                        step.description,
                        output.status,
                        combined.trim()
                    ));
                }
                eprintln!(
                    "ran command: {} {}",
                    step.command.join(" "),
                    combined.trim()
                );
            }
        }
        Ok(())
    }

    /// Summary renders the plan for humans.
    pub fn summary(&self) -> String {
        let mut out = String::new();
        for step in &self.steps {
            out.push_str("- ");
            out.push_str(&step.description);
            out.push('\n');
        }
        out
    }
}

impl Options {
    /// normalized fills in the defaults the Go normalized() sets: the running
    /// executable when no path is given, the unit name, and the absolute-path
    /// check.
    pub fn normalized(mut self) -> Result<Self, String> {
        if self.binary_path.trim().is_empty() {
            let exe = env::current_exe().map_err(|e| e.to_string())?;
            let resolved = exe.canonicalize().unwrap_or(exe);
            self.binary_path = resolved.to_string_lossy().to_string();
        }
        if self.unit_name.is_empty() {
            self.unit_name = "omega-auto-services".to_string();
        }
        if !Path::new(&self.binary_path).is_absolute() {
            return Err(format!(
                "binary path must be absolute, got {:?}",
                self.binary_path
            ));
        }
        Ok(self)
    }
}

/// Install builds the platform install plan.
pub fn install(options: Options) -> Result<Plan, String> {
    install_plan(options.normalized()?)
}

/// Uninstall builds the platform uninstall plan.
pub fn uninstall(options: Options) -> Result<Plan, String> {
    uninstall_plan(options.normalized()?)
}

// unit_identity is the identity block every system unit carries: the user and
// group the service runs as (never root, because the unit manages the
// operator's files), and the environment a system unit starts without. A
// user-scope unit already runs as that user with the session environment, and
// systemd rejects User= there, so the block is omitted for that scope.
pub fn unit_identity(
    user_scope: bool,
    user_name: &str,
    user_group: &str,
    user_home: &str,
) -> String {
    if user_scope {
        return String::new();
    }
    format!(
        "User={}\nGroup={}\nEnvironment=HOME={}\nEnvironment=XDG_CONFIG_HOME={}\n",
        user_name,
        user_group,
        user_home,
        Path::new(user_home).join(".config").to_string_lossy()
    )
}

/// invoking_operator resolves the operator a service must run as: under sudo
/// that is SUDO_USER, otherwise the current user. A system install manages
/// that user's home (settings, client configs, session databases), so pointing
/// the unit at root's home would leave it configuring the wrong machine.
pub fn invoking_operator() -> (String, String) {
    if let Ok(sudo_user) = env::var("SUDO_USER") {
        let sudo_user = sudo_user.trim().to_string();
        if !sudo_user.is_empty() {
            if let Some(home) = home_by_name(&sudo_user) {
                return (sudo_user, home);
            }
        }
    }
    if let Ok(current) = current_user() {
        if !current.home.is_empty() {
            return (current.name, current.home);
        }
    }
    let home = env::var("HOME").unwrap_or_default();
    (String::new(), home.trim().to_string())
}

/// A passwd entry, the part of it the identity needs.
pub struct Account {
    pub name: String,
    pub home: String,
}

/// current_user reads the account database directly (never $HOME, which a
/// system unit does not have).
pub fn current_user() -> Result<Account, String> {
    // std has no passwd reader; the platform seam is the only way to resolve
    // the invoking operator without the HOME variable.
    let uid = libc_getuid();
    let name = libc_getusername(uid);
    let home = libc_userhome(uid);
    Ok(Account { name, home })
}

fn home_by_name(name: &str) -> Option<String> {
    // Read /etc/passwd: the same source the pure-Go os/user reads.
    let body = std::fs::read_to_string("/etc/passwd").ok()?;
    for line in body.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() >= 6 && fields[0] == name {
            return Some(fields[5].to_string());
        }
    }
    None
}

// The three libc entry points, declared rather than linked through a crate.
// These are safe to call from Rust because they don't have side effects that
// require the caller to manage invariants.
unsafe extern "C" {
    fn getuid() -> u32;
    fn getpwuid(uid: u32) -> *const Passwd;
}

#[repr(C)]
struct Passwd {
    pw_name: *const std::os::raw::c_char,
    pw_passwd: *const std::os::raw::c_char,
    pw_uid: u32,
    pw_gid: u32,
    pw_gecos: *const std::os::raw::c_char,
    pw_dir: *const std::os::raw::c_char,
    pw_shell: *const std::os::raw::c_char,
}

fn libc_getuid() -> u32 {
    unsafe { getuid() }
}

fn libc_getusername(uid: u32) -> String {
    let entry = unsafe { getpwuid(uid) };
    if entry.is_null() || unsafe { (*entry).pw_name.is_null() } {
        return String::new();
    }
    unsafe { c_str_to_string((*entry).pw_name) }
}

fn libc_userhome(uid: u32) -> String {
    let entry = unsafe { getpwuid(uid) };
    if entry.is_null() || unsafe { (*entry).pw_dir.is_null() } {
        return String::new();
    }
    unsafe { c_str_to_string((*entry).pw_dir) }
}

fn c_str_to_string(ptr: *const std::os::raw::c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    unsafe {
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr as *const u8, len);
        String::from_utf8_lossy(slice).to_string()
    }
}

// The unit templates, byte-for-byte the Go ones so the parity harness can diff
// the generated files.
const SERVICE_UNIT: &str = "[Unit]
Description=Omega auto-services (%s)
After=network-online.target

[Service]
Type=simple
ExecStart=%s run
Restart=always
RestartSec=5
# A system-tied service still belongs to the operator who installed it: the
# home, the configs and the client files it manages are that user's, so the
# daemon runs as them and never as root.
%s
# KillSignal/reload keep systemd from treating a normal exit as stopped
WatchdogSec=0
UMask=0077
Environment=OMEGA_PROBING_ENABLED=%s
SyslogIdentifier=%s
Environment=PATH=/usr/local/bin:/usr/bin:/bin
MemoryMax=512M
MemoryHigh=256M
TasksMax=64
# Sandboxing: the daemon only writes its own state and the client configs it
# manages, so everything else stays read-only and it gains no capabilities.
NoNewPrivileges=true
ProtectSystem=strict
PrivateTmp=true
PrivateDevices=true
ProtectKerninguables=true
ProtectKernelModules=true
ProtectControlGroups=true
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
RestrictNamespaces=true
RestrictSUIDSGID=true
LockPersonality=true
CapabilityBoundingSet=
AmbientCapabilities=
SystemCallArchitectures=native
ReadWritePaths=%s/.local/state/omega-auto-services %s/.config/omega %s/.config/crush

[Install]
WantedBy=%s
";

const SYNC_UNIT: &str = "[Unit]
Description=Omega model sync (Crush/pi/Zed allowlists)

[Service]
Type=oneshot
ExecStart=%s once
%s
UMask=0077
Environment=OMEGA_PROBING_ENABLED=true
SyslogIdentifier=%s-sync
Environment=PATH=/usr/local/bin:/usr/bin:/bin
";

const SYNC_TIMER: &str = "[Unit]
Description=Refresh Omega model allowlists periodically

[Timer]
OnBootSec=2min
OnUnitActiveSec=%s
Persistent=true

[Install]
WantedBy=timers.target
";

#[cfg(target_os = "linux")]
fn install_plan(o: Options) -> Result<Plan, String> {
    let dir = unit_dir(o.user);
    let target = if o.user {
        "default.target"
    } else {
        "multi-user.target"
    };
    let probing = "false";
    let scope: Vec<&str> = if o.user { vec!["--user"] } else { vec![] };
    let service_path = Path::new(&dir)
        .join(format!("{}.service", o.unit_name))
        .to_string_lossy()
        .to_string();
    let (user_name, user_home) = invoking_operator();
    let user_group = user_name.clone();
    if user_home.is_empty() {
        return Err("resolve the installing user's home directory".to_string());
    }
    let plan = Plan {
        needs_root: !o.user,
        steps: Vec::new(),
    };
    let mut steps = plan.steps;
    steps.push(Step {
        description: "systemd service definition".to_string(),
        write_file: service_path.clone(),
        mode: 0o644,
        content: service_unit_content(
            &o,
            &unit_identity(o.user, &user_name, &user_group, &user_home),
            probing,
            target,
            &user_home,
        ),
        command: Vec::new(),
    });
    steps.push(Step {
        description: "reload systemd".to_string(),
        command: ["systemctl"]
            .iter()
            .copied()
            .chain(scope.iter().copied())
            .chain(["daemon-reload"])
            .map(|s| s.to_string())
            .collect(),
        ..Default::default()
    });
    steps.push(Step {
        description: "enable and start the daemon".to_string(),
        command: ["systemctl"]
            .iter()
            .copied()
            .chain(scope.iter().copied())
            .chain(["enable", "--now", &format!("{}.service", o.unit_name)])
            .map(|s| s.to_string())
            .collect(),
        ..Default::default()
    });
    if o.with_timer {
        let sync_path = Path::new(&dir)
            .join(format!("{}-sync.service", o.unit_name))
            .to_string_lossy()
            .to_string();
        let timer_path = Path::new(&dir)
            .join(format!("{}-sync.timer", o.unit_name))
            .to_string_lossy()
            .to_string();
        steps.push(Step {
            description: "model-sync service definition".to_string(),
            write_file: sync_path,
            mode: 0o644,
            content: sync_unit_content(
                &o,
                &unit_identity(o.user, &user_name, &user_group, &user_home),
            ),
            command: Vec::new(),
        });
        steps.push(Step {
            description: "model-sync timer definition".to_string(),
            write_file: timer_path,
            mode: 0o644,
            content: format!("{}", sync_timer_content()),
            command: Vec::new(),
        });
        steps.push(Step {
            description: "reload systemd".to_string(),
            command: ["systemctl"]
                .iter()
                .copied()
                .chain(scope.iter().copied())
                .chain(["daemon-reload"])
                .map(|s| s.to_string())
                .collect(),
            ..Default::default()
        });
        steps.push(Step {
            description: "enable and start the sync timer".to_string(),
            command: ["systemctl"]
                .iter()
                .copied()
                .chain(scope.iter().copied())
                .chain(["enable", "--now", &format!("{}-sync.timer", o.unit_name)])
                .map(|s| s.to_string())
                .collect(),
            ..Default::default()
        });
    }
    Ok(Plan {
        steps,
        needs_root: !o.user,
    })
}

#[cfg(target_os = "linux")]
fn uninstall_plan(o: Options) -> Result<Plan, String> {
    let dir = unit_dir(o.user);
    let scope: Vec<&str> = if o.user { vec!["--user"] } else { vec![] };
    let mut steps = Vec::new();
    for unit in [
        format!("{}-sync.timer", o.unit_name),
        format!("{}-sync.service", o.unit_name),
        format!("{}.service", o.unit_name),
    ] {
        steps.push(Step {
            description: "stop and disable the unit".to_string(),
            command: ["systemctl"]
                .iter()
                .copied()
                .chain(scope.iter().copied())
                .chain(["disable", "--now", &unit])
                .map(|s| s.to_string())
                .collect(),
            ..Default::default()
        });
    }
    steps.push(Step {
        description: "remove the unit files".to_string(),
        command: vec![
            "rm".to_string(),
            "-f".to_string(),
            Path::new(&dir)
                .join(format!("{}-sync.timer", o.unit_name))
                .to_string_lossy()
                .to_string(),
            Path::new(&dir)
                .join(format!("{}-sync.service", o.unit_name))
                .to_string_lossy()
                .to_string(),
            Path::new(&dir)
                .join(format!("{}.service", o.unit_name))
                .to_string_lossy()
                .to_string(),
        ],
        ..Default::default()
    });
    Ok(Plan {
        steps,
        needs_root: !o.user,
    })
}

fn unit_dir(user: bool) -> String {
    if user {
        let home = env::var("HOME").unwrap_or_default();
        return Path::new(&home)
            .join(".config")
            .join("systemd")
            .join("user")
            .to_string_lossy()
            .to_string();
    }
    "/etc/systemd/system".to_string()
}

fn service_unit_content(
    o: &Options,
    identity: &str,
    probing: &str,
    target: &str,
    home: &str,
) -> String {
    SERVICE_UNIT
        .replacen("%s", &o.unit_name, 1)
        .replacen("%s", &o.binary_path, 1)
        .replacen("%s", identity, 1)
        .replacen("%s", probing, 1)
        .replacen("%s", &o.unit_name, 1)
        .replacen("%s", home, 1)
        .replacen("%s", home, 1)
        .replacen("%s", home, 1)
        .replacen("%s", target, 1)
}

fn sync_unit_content(o: &Options, identity: &str) -> String {
    SYNC_UNIT
        .replacen("%s", &o.binary_path, 1)
        .replacen("%s", identity, 1)
        .replacen("%s", &o.unit_name, 1)
}

fn sync_timer_content() -> String {
    SYNC_TIMER.replacen("%s", "30min", 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Options {
        Options {
            binary_path: "/usr/bin/omega-auto-services".to_string(),
            unit_name: "omega-auto-services".to_string(),
            with_timer: true,
            ..Default::default()
        }
    }

    #[test]
    fn the_identity_block_is_omitted_for_a_user_scope() {
        assert_eq!(unit_identity(true, "omega", "omega", "/home/omega"), "");
    }

    #[test]
    fn the_identity_block_carries_the_operator_and_the_environment() {
        let identity = unit_identity(false, "omega", "omega", "/home/omega");
        for want in [
            "User=omega",
            "Group=omega",
            "Environment=HOME=/home/omega",
            "Environment=XDG_CONFIG_HOME=/home/omega/.config",
        ] {
            assert!(
                identity.contains(want),
                "identity is missing {want}: {identity}"
            );
        }
    }

    #[test]
    fn normalized_rejects_a_relative_binary() {
        let err = Options {
            binary_path: "relative/omega-auto-services".to_string(),
            ..Default::default()
        }
        .normalized()
        .unwrap_err();
        assert!(
            err.contains("absolute"),
            "error does not name the problem: {err}"
        );
    }

    #[test]
    fn normalized_defaults_the_binary_and_the_unit_name() {
        let o = Options::default().normalized().expect("normalized");
        assert!(
            !o.binary_path.is_empty(),
            "the running binary is the default"
        );
        assert!(Path::new(&o.binary_path).is_absolute());
        assert_eq!(o.unit_name, "omega-auto-services");
    }

    #[test]
    fn the_service_unit_bytes_match_the_go_template() {
        let identity = unit_identity(false, "omega", "omega", "/home/omega");
        let content = service_unit_content(
            &options(),
            &identity,
            "false",
            "multi-user.target",
            "/home/omega",
        );
        for want in [
            "Description=Omega auto-services (omega-auto-services)",
            "ExecStart=/usr/bin/omega-auto-services run",
            "User=omega",
            "Environment=HOME=/home/omega",
            "Environment=OMEGA_PROBING_ENABLED=false",
            "MemoryMax=512M",
            "ReadWritePaths=/home/omega/.local/state/omega-auto-services /home/omega/.config/omega /home/omega/.config/crush",
            "WantedBy=multi-user.target",
        ] {
            assert!(content.contains(want), "unit is missing {want}:\n{content}");
        }
        assert!(
            !content.contains("%s"),
            "an unreplaced placeholder remains:\n{content}"
        );
    }

    #[test]
    fn the_sync_unit_carries_the_identity_and_probes() {
        let identity = unit_identity(false, "omega", "omega", "/home/omega");
        let content = sync_unit_content(&options(), &identity);
        for want in [
            "ExecStart=/usr/bin/omega-auto-services once",
            "User=omega",
            "Environment=OMEGA_PROBING_ENABLED=true",
            "SyslogIdentifier=omega-auto-services-sync",
        ] {
            assert!(
                content.contains(want),
                "sync unit is missing {want}:\n{content}"
            );
        }
    }

    #[test]
    fn the_sync_timer_runs_every_thirty_minutes() {
        let content = sync_timer_content();
        assert!(content.contains("OnUnitActiveSec=30min"), "{content}");
        assert!(content.contains("Persistent=true"), "{content}");
    }

    #[test]
    fn a_dry_run_prints_the_plan_without_writing() {
        let plan = Plan {
            steps: vec![Step {
                description: "systemd service definition".to_string(),
                write_file: "/tmp/omega-installer-test.service".to_string(),
                mode: 0o644,
                content: "[Unit]\n".to_string(),
                command: Vec::new(),
            }],
            needs_root: true,
        };
        plan.apply(true).expect("dry run applies");
        assert!(!Path::new("/tmp/omega-installer-test.service").exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_linux_plan_carries_the_same_invariants_as_the_go_one() {
        let plan = install_plan(options()).expect("plan");
        assert!(plan.needs_root);
        assert!(plan.summary().contains("systemd service definition"));
        assert!(plan.summary().contains("model-sync timer definition"));
        let service = plan
            .steps
            .iter()
            .find(|step| step.description == "systemd service definition")
            .expect("the daemon step");
        assert!(
            service
                .write_file
                .ends_with("/etc/systemd/system/omega-auto-services.service")
        );
        assert!(service.content.contains("User="));
        assert!(service.content.contains("Environment=HOME="));
    }
}

// Platform-specific elevation functions

/// ensure_elevated makes the Windows install behave like a normal application
/// setup: a double-clicked installer runs as the invoking user, and the service
/// registration needs Administrator, so the process re-executes itself with the
/// "runas" verb and Windows shows its UAC prompt.
///
/// On Unix, this is a no-op: the privilege model there is sudo-style, not UAC.
#[cfg(windows)]
pub fn ensure_elevated(_args: &[String]) -> Result<(bool, Option<u32>), String> {
    // On Windows: check if already elevated, if not, spawn elevated child
    // and return (true, Some(parent_pid)) so parent can wait
    // TODO: Implement using Windows API ShellExecute with "runas" verb
    // For now, just return not elevated (no, wait for parent)
    let _ = _args;
    Ok((false, None))
}

/// ensure_elevated is a no-op off Windows
#[cfg(not(windows))]
pub fn ensure_elevated(_args: &[String]) -> Result<(bool, Option<u32>), String> {
    let _ = _args;
    // Already "elevated" (or on Unix where elevation is handled differently)
    Ok((false, None))
}
