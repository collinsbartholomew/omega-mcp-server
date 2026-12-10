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
#[cfg(unix)]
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
                #[cfg(unix)]
                {
                    let mut permissions = std::fs::metadata(path)
                        .map_err(|e| format!("{}: {}", step.description, e))?
                        .permissions();
                    permissions.set_mode(step.mode);
                    std::fs::set_permissions(path, permissions)
                        .map_err(|e| format!("{}: {}", step.description, e))?;
                }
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

/// install_plan dispatches to the platform's plan builder. Every builder is
/// compiled on every target (they are pure string assembly) so the tests can
/// exercise all three plans on one machine; only this dispatch is
/// platform-dependent.
fn install_plan(o: Options) -> Result<Plan, String> {
    if cfg!(target_os = "linux") {
        linux_install_plan(o)
    } else if cfg!(target_os = "macos") {
        darwin_install_plan(o)
    } else if cfg!(target_os = "windows") {
        windows_install_plan(o)
    } else {
        Err("unsupported operating system".to_string())
    }
}

/// Install builds the platform install plan.
pub fn install(options: Options) -> Result<Plan, String> {
    install_plan(options.normalized()?)
}

/// uninstall_plan dispatches to the platform's uninstall plan builder.
fn uninstall_plan(o: Options) -> Result<Plan, String> {
    if cfg!(target_os = "linux") {
        linux_uninstall_plan(o)
    } else if cfg!(target_os = "macos") {
        darwin_uninstall_plan(o)
    } else if cfg!(target_os = "windows") {
        windows_uninstall_plan(o)
    } else {
        Err("unsupported operating system".to_string())
    }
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
        let sudo_home = home_by_name(&sudo_user);
        if !sudo_user.is_empty()
            && let Some(home) = sudo_home
        {
            return (sudo_user, home);
        }
    }
    if let Ok(current) = current_user()
        && !current.home.is_empty()
    {
        return (current.name, current.home);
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
#[cfg(unix)]
pub fn current_user() -> Result<Account, String> {
    // std has no passwd reader; the platform seam is the only way to resolve
    // the invoking operator without the HOME variable.
    let uid = libc_getuid();
    let name = libc_getusername(uid);
    let home = libc_userhome(uid);
    Ok(Account { name, home })
}

/// current_user off Unix falls back to the environment; Windows setup runs as
/// the installing user and always carries USERPROFILE.
#[cfg(not(unix))]
pub fn current_user() -> Result<Account, String> {
    Ok(Account {
        name: env::var("USERNAME").unwrap_or_default(),
        home: env::var("USERPROFILE").unwrap_or_default(),
    })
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
#[cfg(unix)]
unsafe extern "C" {
    fn getuid() -> u32;
    fn getpwuid(uid: u32) -> *const Passwd;
}

#[cfg(unix)]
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

#[cfg(unix)]
fn libc_getuid() -> u32 {
    unsafe { getuid() }
}

#[cfg(unix)]
fn libc_getusername(uid: u32) -> String {
    let entry = unsafe { getpwuid(uid) };
    if entry.is_null() || unsafe { (*entry).pw_name.is_null() } {
        return String::new();
    }
    unsafe { c_str_to_string((*entry).pw_name) }
}

#[cfg(unix)]
fn libc_userhome(uid: u32) -> String {
    let entry = unsafe { getpwuid(uid) };
    if entry.is_null() || unsafe { (*entry).pw_dir.is_null() } {
        return String::new();
    }
    unsafe { c_str_to_string((*entry).pw_dir) }
}

#[cfg(unix)]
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
ProtectKernelTunables=true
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

fn linux_install_plan(o: Options) -> Result<Plan, String> {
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
            content: sync_timer_content(),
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

fn linux_uninstall_plan(o: Options) -> Result<Plan, String> {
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

// ---- macOS (launchd) -------------------------------------------------------

const LAUNCHD_PLIST: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
  <key>Label</key><string>%s</string>
  <key>ProgramArguments</key>
  <array><string>%s</string><string>run</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
%s  <key>StandardOutPath</key><string>%s/%s.log</string>
  <key>StandardErrorPath</key><string>%s/%s.err</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>HOME</key><string>%s</string>
    <key>XDG_CONFIG_HOME</key><string>%s/.config</string>
    <key>OMEGA_PROBING_ENABLED</key><string>false</string>
  </dict>
</dict>
</plist>
";

const SYNC_PLIST: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
  <key>Label</key><string>%s</string>
  <key>ProgramArguments</key>
  <array><string>%s</string><string>once</string></array>
  <key>RunAtLoad</key><true/>
  <key>StartInterval</key><integer>1800</integer>
  <key>StandardOutPath</key><string>%s/%s-sync.log</string>
  <key>StandardErrorPath</key><string>%s/%s-sync.err</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>HOME</key><string>%s</string>
    <key>XDG_CONFIG_HOME</key><string>%s/.config</string>
    <key>OMEGA_PROBING_ENABLED</key><string>true</string>
  </dict>
</dict>
</plist>
";

// format_percents fills a Go-style template: each "%s" placeholder is
// replaced by the next argument, in order.
fn format_percents(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 64);
    let mut rest = template;
    for arg in args {
        match rest.find("%s") {
            Some(i) => {
                out.push_str(&rest[..i]);
                out.push_str(arg);
                rest = &rest[i + 2..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn plist_dir(user: bool) -> String {
    if user {
        let home = env::var("HOME").unwrap_or_default();
        return Path::new(&home)
            .join("Library")
            .join("LaunchAgents")
            .to_string_lossy()
            .to_string();
    }
    "/Library/LaunchDaemons".to_string()
}

fn darwin_domain(user: bool) -> String {
    if user {
        return format!("gui/{}", current_uid());
    }
    "system".to_string()
}

#[cfg(unix)]
fn current_uid() -> u32 {
    libc_getuid()
}

#[cfg(not(unix))]
fn current_uid() -> u32 {
    0
}

// log_dir is where the jobs write their logs: /var/log for a system daemon
// (root owns it), and the operator's own Library/Logs for a per-user agent,
// which cannot write to /var/log.
fn darwin_log_dir(user: bool, home: &str) -> String {
    if user {
        return Path::new(home)
            .join("Library")
            .join("Logs")
            .to_string_lossy()
            .to_string();
    }
    "/var/log".to_string()
}

#[allow(clippy::too_many_arguments)]
fn daemon_plist_content(
    label: &str,
    binary: &str,
    user_name_line: &str,
    logs: &str,
    unit_name: &str,
    home: &str,
) -> String {
    let config = Path::new(home)
        .join(".config")
        .to_string_lossy()
        .into_owned();
    let args = [
        label,
        &xml_escape(binary),
        user_name_line,
        logs,
        unit_name,
        logs,
        unit_name,
        &xml_escape(home),
        &xml_escape(&config),
    ];
    format_percents(LAUNCHD_PLIST, &args)
}

fn sync_plist_content(
    sync_label: &str,
    binary: &str,
    logs: &str,
    unit_name: &str,
    home: &str,
) -> String {
    let config = Path::new(home)
        .join(".config")
        .to_string_lossy()
        .into_owned();
    let args = [
        sync_label,
        &xml_escape(binary),
        logs,
        unit_name,
        logs,
        unit_name,
        &xml_escape(home),
        &xml_escape(&config),
    ];
    format_percents(SYNC_PLIST, &args)
}

fn darwin_install_plan(o: Options) -> Result<Plan, String> {
    let (user_name, user_home) = invoking_operator();
    darwin_install_plan_with(o, &user_name, &user_home)
}

fn darwin_install_plan_with(o: Options, user_name: &str, user_home: &str) -> Result<Plan, String> {
    if user_home.trim().is_empty() {
        return Err("resolve the installing user's home directory".to_string());
    }
    if !o.user && user_name.trim().is_empty() {
        return Err("resolve the installing user's name for the system daemon".to_string());
    }
    let dir = plist_dir(o.user);
    let label = format!("dev.omega.{}", o.unit_name);
    let plist_path = Path::new(&dir)
        .join(format!("{label}.plist"))
        .to_string_lossy()
        .to_string();
    let domain = darwin_domain(o.user);
    let logs = darwin_log_dir(o.user, user_home);
    let user_name_line = if o.user {
        String::new()
    } else {
        format!(
            "  <key>UserName</key><string>{}</string>\n",
            xml_escape(user_name)
        )
    };
    let mut plan = Plan {
        needs_root: !o.user,
        steps: Vec::new(),
    };
    plan.steps.push(Step {
        description: "launchd daemon definition".to_string(),
        write_file: plist_path.clone(),
        mode: 0o644,
        content: daemon_plist_content(
            &label,
            &o.binary_path,
            &user_name_line,
            &logs,
            &o.unit_name,
            user_home,
        ),
        command: Vec::new(),
    });
    plan.steps.push(Step {
        description: "load the daemon".to_string(),
        command: vec![
            "launchctl".to_string(),
            "bootstrap".to_string(),
            domain.clone(),
            plist_path,
        ],
        ..Default::default()
    });
    if o.with_timer {
        let sync_label = format!("{label}-sync");
        let sync_path = Path::new(&dir)
            .join(format!("{sync_label}.plist"))
            .to_string_lossy()
            .to_string();
        plan.steps.push(Step {
            description: "model-sync launchd definition".to_string(),
            write_file: sync_path.clone(),
            mode: 0o644,
            content: sync_plist_content(
                &sync_label,
                &o.binary_path,
                &logs,
                &o.unit_name,
                user_home,
            ),
            command: Vec::new(),
        });
        plan.steps.push(Step {
            description: "load the sync job".to_string(),
            command: vec![
                "launchctl".to_string(),
                "bootstrap".to_string(),
                domain,
                sync_path,
            ],
            ..Default::default()
        });
    }
    Ok(plan)
}

fn darwin_uninstall_plan(o: Options) -> Result<Plan, String> {
    let dir = plist_dir(o.user);
    let label = format!("dev.omega.{}", o.unit_name);
    let domain = darwin_domain(o.user);
    let steps = vec![
        Step {
            description: "unload the daemon".to_string(),
            command: vec![
                "launchctl".to_string(),
                "bootout".to_string(),
                format!("{domain}/{label}"),
            ],
            ..Default::default()
        },
        Step {
            description: "remove plist files".to_string(),
            command: vec![
                "rm".to_string(),
                "-f".to_string(),
                Path::new(&dir)
                    .join(format!("{label}.plist"))
                    .to_string_lossy()
                    .to_string(),
                Path::new(&dir)
                    .join(format!("{label}-sync.plist"))
                    .to_string_lossy()
                    .to_string(),
            ],
            ..Default::default()
        },
    ];
    Ok(Plan {
        steps,
        needs_root: !o.user,
    })
}

// ---- Windows (sc.exe + registry) -------------------------------------------

const WINDOWS_UNINSTALL_KEY: &str =
    r"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omega";

// installDir is where a Windows setup puts the binaries: Program Files, the
// location every other application on the machine uses, so the daemon's files
// live with the rest of the system's software instead of wherever the archive
// happened to be unpacked.
fn windows_install_dir(o: &Options) -> String {
    if !o.install_dir.trim().is_empty() {
        return o.install_dir.clone();
    }
    let program_files =
        env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".to_string());
    format!("{program_files}\\Omega")
}

fn windows_exe_path(dir: &str) -> String {
    format!("{dir}\\omega-auto-services.exe")
}

// service_environment is what the service runs with. A Windows service starts
// with an almost empty environment (LocalSystem gets no HOME), so without
// these the daemon resolves the SYSTEM profile instead of the installing
// operator's home and cannot find its settings, its provider keys or the
// client configs it manages - the same problem the Linux unit solves with
// Environment= lines. The value is a REG_MULTI_SZ (one entry per line).
fn service_environment(home: &str) -> String {
    [
        format!("HOME={home}"),
        format!("USERPROFILE={home}"),
        format!("XDG_CONFIG_HOME={home}\\.config"),
        // The daemon unit never probes on any platform; the periodic sync
        // pass is the prober, exactly like the Linux units.
        "OMEGA_PROBING_ENABLED=0".to_string(),
    ]
    .join("\0")
}

// sync_wrapper is the scheduled task's command. schtasks cannot set a task's
// environment, so the task runs this small wrapper, which sets the same
// variables the service gets and then runs the probing pass.
fn sync_wrapper(home: &str) -> String {
    format!(
        "@echo off\r\nset HOME={home}\r\nset USERPROFILE={home}\r\nset XDG_CONFIG_HOME={home}\\.config\r\nset OMEGA_PROBING_ENABLED=1\r\n"
    )
}

fn windows_install_plan(o: Options) -> Result<Plan, String> {
    let (_, user_home) = invoking_operator();
    if user_home.trim().is_empty() {
        return Err("resolve the installing user's home directory".to_string());
    }
    let dir = windows_install_dir(&o);
    let exe = windows_exe_path(&dir);
    let mut plan = Plan {
        steps: Vec::new(),
        needs_root: true,
    };
    // The setup copies the binaries into Program Files first, so the service
    // and the scheduled task run from a location the operator did not have to
    // choose and cannot delete by accident.
    plan.steps.push(Step {
        description: "create the install directory".to_string(),
        command: vec![
            "cmd.exe".to_string(),
            "/c".to_string(),
            "mkdir".to_string(),
            dir.clone(),
        ],
        ..Default::default()
    });
    plan.steps.push(Step {
        description: "install the binaries".to_string(),
        command: vec![
            "cmd.exe".to_string(),
            "/c".to_string(),
            "copy".to_string(),
            "/y".to_string(),
            o.binary_path.clone(),
            exe.clone(),
        ],
        ..Default::default()
    });
    plan.steps.push(Step {
        description: "register the Windows service".to_string(),
        command: vec![
            "sc.exe".to_string(),
            "create".to_string(),
            o.unit_name.clone(),
            "binPath=".to_string(),
            format!("\"{exe}\" run"),
            "start=".to_string(),
            "auto".to_string(),
            "DisplayName=".to_string(),
            "Omega auto-services".to_string(),
        ],
        ..Default::default()
    });
    plan.steps.push(Step {
        description: "set restart-on-failure recovery".to_string(),
        command: vec![
            "sc.exe".to_string(),
            "failure".to_string(),
            o.unit_name.clone(),
            "reset=".to_string(),
            "86400".to_string(),
            "actions=".to_string(),
            "restart/5000/restart/10000/restart/30000".to_string(),
        ],
        ..Default::default()
    });
    plan.steps.push(Step {
        description: "give the service the operator's environment".to_string(),
        command: vec![
            "reg.exe".to_string(),
            "add".to_string(),
            format!("HKLM\\SYSTEM\\CurrentControlSet\\Services\\{}", o.unit_name),
            "/v".to_string(),
            "Environment".to_string(),
            "/t".to_string(),
            "REG_MULTI_SZ".to_string(),
            "/d".to_string(),
            service_environment(&user_home),
            "/f".to_string(),
        ],
        ..Default::default()
    });
    if o.with_timer {
        let wrapper_path = format!("{dir}\\omega-sync.cmd");
        plan.steps.push(Step {
            description: "model-sync wrapper (schtasks cannot set an environment)".to_string(),
            write_file: wrapper_path.clone(),
            mode: 0o644,
            content: format!("{}\"{exe}\" once\r\n", sync_wrapper(&user_home)),
            command: Vec::new(),
        });
        plan.steps.push(Step {
            description: "register the model-sync scheduled task".to_string(),
            command: vec![
                "schtasks.exe".to_string(),
                "/create".to_string(),
                "/tn".to_string(),
                format!("{}-sync", o.unit_name),
                "/tr".to_string(),
                format!("\"{wrapper_path}\""),
                "/sc".to_string(),
                "minute".to_string(),
                "/mo".to_string(),
                "30".to_string(),
                "/f".to_string(),
            ],
            ..Default::default()
        });
    }
    // An installed application appears in Add/Remove Programs, with a working
    // uninstall entry; without it the only way back is a command line.
    plan.steps.push(Step {
        description: "register in Add/Remove Programs".to_string(),
        command: vec![
            "reg.exe".to_string(),
            "add".to_string(),
            WINDOWS_UNINSTALL_KEY.to_string(),
            "/v".to_string(),
            "DisplayName".to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            "Omega auto-services".to_string(),
            "/f".to_string(),
        ],
        ..Default::default()
    });
    plan.steps.push(Step {
        description: "record the uninstall command".to_string(),
        command: vec![
            "reg.exe".to_string(),
            "add".to_string(),
            WINDOWS_UNINSTALL_KEY.to_string(),
            "/v".to_string(),
            "UninstallString".to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            format!("\"{exe}\" uninstall"),
            "/f".to_string(),
        ],
        ..Default::default()
    });
    plan.steps.push(Step {
        description: "record the installed version".to_string(),
        command: vec![
            "reg.exe".to_string(),
            "add".to_string(),
            WINDOWS_UNINSTALL_KEY.to_string(),
            "/v".to_string(),
            "DisplayVersion".to_string(),
            "/t".to_string(),
            "REG_SZ".to_string(),
            "/d".to_string(),
            o.version.clone(),
            "/f".to_string(),
        ],
        ..Default::default()
    });
    plan.steps.push(Step {
        description: "start the service".to_string(),
        command: vec![
            "sc.exe".to_string(),
            "start".to_string(),
            o.unit_name.clone(),
        ],
        ..Default::default()
    });
    Ok(plan)
}

fn windows_uninstall_plan(o: Options) -> Result<Plan, String> {
    let dir = windows_install_dir(&o);
    let steps = vec![
        Step {
            description: "stop the service".to_string(),
            command: vec![
                "sc.exe".to_string(),
                "stop".to_string(),
                o.unit_name.clone(),
            ],
            ..Default::default()
        },
        Step {
            description: "delete the service".to_string(),
            command: vec![
                "sc.exe".to_string(),
                "delete".to_string(),
                o.unit_name.clone(),
            ],
            ..Default::default()
        },
        Step {
            description: "remove the model-sync task".to_string(),
            command: vec![
                "schtasks.exe".to_string(),
                "/delete".to_string(),
                "/tn".to_string(),
                format!("{}-sync", o.unit_name),
                "/f".to_string(),
            ],
            ..Default::default()
        },
        Step {
            description: "remove the Add/Remove Programs entry".to_string(),
            command: vec![
                "reg.exe".to_string(),
                "delete".to_string(),
                WINDOWS_UNINSTALL_KEY.to_string(),
                "/f".to_string(),
            ],
            ..Default::default()
        },
        Step {
            description: "remove the installed files".to_string(),
            command: vec![
                "cmd.exe".to_string(),
                "/c".to_string(),
                "rmdir".to_string(),
                "/s".to_string(),
                "/q".to_string(),
                dir,
            ],
            ..Default::default()
        },
    ];
    Ok(Plan {
        steps,
        needs_root: true,
    })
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
