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

/// Renders a file mode the way Go's `os.FileMode.String()` does.
///
/// The dry-run plan prints `write <path> (<mode>)` for every file step and the
/// Go installer prints the symbolic form (`-rw-r--r--`), never the octal one,
/// so the parity harness compares against Go's ten characters: the type bit,
/// then `rwxrwxrwx` masked by the nine permission bits, with the setuid,
/// setgid and sticky bits overwriting the matching execute position. The type
/// bits are Go's `os` constants (`ModeDir` is 1<<31 and its neighbours sit
/// just below it), which is what keeps a mode the Go installer stamps on the
/// same characters Go would print.
fn go_file_mode_string(mode: u32) -> String {
    const MODE_DIR: u32 = 1 << 31;
    const MODE_SYMLINK: u32 = 1 << 27;
    const MODE_DEVICE: u32 = 1 << 26;
    const MODE_NAMED_PIPE: u32 = 1 << 25;
    const MODE_SOCKET: u32 = 1 << 24;
    const MODE_SETUID: u32 = 1 << 23;
    const MODE_SETGID: u32 = 1 << 22;
    const MODE_CHAR_DEVICE: u32 = 1 << 21;
    const MODE_STICKY: u32 = 1 << 20;
    const MODE_IRREGULAR: u32 = 1 << 19;

    let mut characters: Vec<u8> = Vec::with_capacity(10);
    characters.push(b'-');
    if mode & MODE_DIR != 0 {
        characters[0] = b'd';
    }
    if mode & MODE_SYMLINK != 0 {
        characters[0] = b'L';
    }
    if mode & MODE_NAMED_PIPE != 0 {
        characters[0] = b'p';
    }
    if mode & MODE_SOCKET != 0 {
        characters[0] = b'S';
    }
    if mode & MODE_DEVICE != 0 {
        characters[0] = if mode & MODE_CHAR_DEVICE != 0 {
            b'c'
        } else {
            b'D'
        };
    }
    if mode & MODE_IRREGULAR != 0 {
        characters[0] = b'?';
    }
    for (index, bit) in "rwxrwxrwx".bytes().enumerate() {
        characters.push(if mode & (1 << (8 - index)) != 0 {
            bit
        } else {
            b'-'
        });
    }
    if mode & MODE_SETUID != 0 {
        characters[3] = if characters[3] == b'x' { b's' } else { b'S' };
    }
    if mode & MODE_SETGID != 0 {
        characters[6] = if characters[6] == b'x' { b's' } else { b'S' };
    }
    if mode & MODE_STICKY != 0 {
        characters[9] = if characters[9] == b'x' { b't' } else { b'T' };
    }
    String::from_utf8(characters).expect("the mode characters are ascii")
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
                    println!(
                        "          write {} ({})",
                        step.write_file,
                        go_file_mode_string(step.mode)
                    );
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
                // The binary lands on disk before anything stops: write a
                // `.omega-<name>.new` sibling and rename it over the target so
                // a reader never sees a half-written file and a crash leaves
                // the previous binary intact. The sibling is on the same
                // filesystem, so the rename is atomic on Unix; on Windows the
                // rename falls back to remove+rename, which is the best the
                // std API offers there.
                let file_name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or_else(|| format!("{}: write path has no file name", step.description))?;
                let tmp_path = path.with_file_name(format!(".omega-{file_name}.new"));
                let write_result = (|| -> Result<(), String> {
                    std::fs::write(&tmp_path, &step.content)
                        .map_err(|e| format!("{}: {}", step.description, e))?;
                    #[cfg(unix)]
                    {
                        let mut permissions = std::fs::metadata(&tmp_path)
                            .map_err(|e| format!("{}: {}", step.description, e))?
                            .permissions();
                        permissions.set_mode(step.mode);
                        std::fs::set_permissions(&tmp_path, permissions)
                            .map_err(|e| format!("{}: {}", step.description, e))?;
                    }
                    if let Err(rename_error) = std::fs::rename(&tmp_path, path) {
                        // Windows cannot rename over an existing file; drop the
                        // old binary and retry the rename.
                        #[cfg(windows)]
                        {
                            std::fs::remove_file(path)
                                .map_err(|e| format!("{}: {}", step.description, e))?;
                            return std::fs::rename(&tmp_path, path).map_err(|e| {
                                format!("{}: {} (after {})", step.description, e, rename_error)
                            });
                        }
                        #[cfg(not(windows))]
                        return Err(format!("{}: {}", step.description, rename_error));
                    }
                    Ok(())
                })();
                if let Err(error) = write_result {
                    // A failed install must not leave the sibling behind.
                    let _ = std::fs::remove_file(&tmp_path);
                    return Err(error);
                }
                #[cfg(unix)]
                {
                    let directory = std::fs::File::open(path.parent().unwrap_or(Path::new(".")))
                        .map_err(|e| format!("{}: {}", step.description, e))?;
                    directory
                        .sync_all()
                        .map_err(|e| format!("{}: {}", step.description, e))?;
                }
                eprintln!(
                    "installed file: {} ({})",
                    step.write_file,
                    go_file_mode_string(step.mode)
                );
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
pub fn invoking_operator() -> (String, String, String) {
    if let Ok(sudo_user) = env::var("SUDO_USER") {
        let sudo_user = sudo_user.trim().to_string();
        let sudo_home = home_by_name(&sudo_user);
        if !sudo_user.is_empty()
            && let Some(home) = sudo_home
        {
            let group = group_by_name(&sudo_user);
            return (sudo_user, home, group);
        }
    }
    if let Ok(current) = current_user()
        && !current.home.is_empty()
    {
        return (
            current.name.clone(),
            current.home.clone(),
            group_by_name(&current.name),
        );
    }
    let home = env::var("HOME").unwrap_or_default();
    (
        "omega".to_string(),
        home.trim().to_string(),
        group_by_name(""),
    )
}

/// group_by_name resolves a user's primary group name: the gid from the
/// passwd entry, then the group entry for that gid. Mirrors Go's
/// userGroupByName (plan_linux.go:208-219). Falls back to the user name, or
/// "omega" when the name itself is empty, when either file is missing or the
/// entry cannot be found.
fn group_by_name(name: &str) -> String {
    let effective = if name.is_empty() { "omega" } else { name };
    let gid = std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|body| {
            body.lines().find_map(|line| {
                let fields: Vec<&str> = line.split(':').collect();
                if fields.len() >= 4 && fields[0] == effective {
                    Some(fields[3].to_string())
                } else {
                    None
                }
            })
        });
    let Some(gid) = gid else {
        return effective.to_string();
    };
    std::fs::read_to_string("/etc/group")
        .ok()
        .and_then(|body| {
            body.lines().find_map(|line| {
                let fields: Vec<&str> = line.split(':').collect();
                if fields.len() >= 4 && fields[2] == gid {
                    Some(fields[0].to_string())
                } else {
                    None
                }
            })
        })
        .unwrap_or_else(|| effective.to_string())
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

// The Linux units, byte-for-byte the bodies in INSTALLER-CONTRACT.md section 6.
// The identity block is the one variable part: it is present in system scope
// and empty in --user scope, where systemd rejects User=/Group=.
const SERVICE_UNIT: &str = "[Unit]
Description=Omega auto-services (%s)
After=network-online.target %s.socket
Requires=%s.socket
OnFailure=omega-auto-services-config-recovery.service

[Service]
Type=simple
ExecStart=%s run
Restart=always
RestartSec=5
%sWatchdogSec=0
UMask=0077
SyslogIdentifier=%s
Environment=PATH=/usr/local/bin:/usr/bin:/bin
MemoryMax=2G
MemoryHigh=1G
TasksMax=2048
NoNewPrivileges=true
ProtectSystem=full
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
ReadWritePaths=%s/.local/state/omega-auto-services %s/.config/omega

[Install]
WantedBy=%s
";

// SOCKET_UNIT owns the bridge's listening port so that restarting the service
// does not close it.
//
// A process that binds its own port closes it when it stops, and every client is
// refused from that instant until the next process binds. systemd gives the daemon
// eight seconds to leave a probe cycle that can run for minutes, so a restart
// landing mid-cycle was a real outage — the operator's agents saw
// `connection refused` and four catalogue agents died mid-run on it.
//
// With systemd holding the socket the descriptor outlives the service: connections
// queue in the kernel while the new process starts, and nothing is ever refused.
// `Accept=no` rather than `Accept=yes` because one long-lived process serves the
// bridge; `Accept=yes` would hand systemd's per-connection model to an accept loop
// that is written for a socket of its own.
//
// The port matches `bridge.port`'s default. The daemon checks the activated
// address against its own configuration and binds its own when they disagree, so a
// later change to `bridge.port` degrades to today's behaviour with a logged notice
// rather than silently serving the wrong port — reinstalling aligns the two.
const SOCKET_UNIT: &str = "[Unit]
Description=Omega bridge socket (%s)

[Socket]
ListenStream=127.0.0.1:%s
NoDelay=true
Backlog=512
SocketMode=0600
Service=%s.service

[Install]
WantedBy=sockets.target
";

// CONFIG_RECOVERY_UNIT reverts the user's managed configs to their backups
// when the daemon dies mid-write. The daemon service names it in OnFailure=,
// so a force-killed daemon gets its configs rolled back instead of leaving
// the operator with torn files. It is never enabled on its own; systemd
// activates it only through the OnFailure= trigger, which is why it carries
// no [Install] section. It runs `recover`, the same subcommand an operator
// runs by hand.
const CONFIG_RECOVERY_UNIT: &str = "[Unit]
Description=Omega auto-services config recovery (%s)

[Service]
Type=oneshot
ExecStart=%s recover
%sUMask=0077
Environment=OMEGA_PROBING_ENABLED=false
SyslogIdentifier=%s-config-recovery
NoNewPrivileges=true
ProtectSystem=full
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
ReadWritePaths=%s/.local/state/omega-auto-services %s/.config/omega
";

const SYNC_UNIT: &str = "[Unit]
Description=Omega model sync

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
    let scope: Vec<&str> = if o.user { vec!["--user"] } else { vec![] };
    let service_path = Path::new(&dir)
        .join(format!("{}.service", o.unit_name))
        .to_string_lossy()
        .to_string();
    let (user_name, user_home, user_group) = invoking_operator();
    if user_home.is_empty() {
        return Err("resolve the installing user's home directory".to_string());
    }
    let recovery_path = Path::new(&dir)
        .join(format!("{}-config-recovery.service", o.unit_name))
        .to_string_lossy()
        .to_string();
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
            target,
            &user_home,
        ),
        command: Vec::new(),
    });
    // The socket unit the service REQUIRES must be written before the reload, or
    // the service cannot start at all.
    //
    // `SERVICE_UNIT` carries `Requires=<unit>.socket` and
    // `After=network-online.target <unit>.socket`, and the template for that file
    // (`SOCKET_UNIT`, `socket_unit_content`) existed — but no plan step ever wrote
    // it. So systemd resolved a dependency against a file that was not on disk and
    // every `systemctl start` failed. The operator hit this on two machines and had
    // to remove the dependency by hand to get the daemon running at all.
    //
    // Writing it is the right repair rather than dropping the dependency: socket
    // activation is what lets connections queue in the kernel across a restart
    // instead of being refused, which is the whole reason the unit asks for it.
    let socket_path = Path::new(&dir)
        .join(format!("{}.socket", o.unit_name))
        .to_string_lossy()
        .to_string();
    steps.push(Step {
        description: "bridge socket definition".to_string(),
        write_file: socket_path,
        mode: 0o644,
        content: socket_unit_content(&o, BRIDGE_PORT_DEFAULT),
        command: Vec::new(),
    });
    // The recovery unit goes in before the daemon-reload so OnFailure=
    // always resolves against a file that exists on disk.
    steps.push(Step {
        description: "config-recovery unit definition".to_string(),
        write_file: recovery_path,
        mode: 0o644,
        content: config_recovery_unit_content(
            &o,
            &unit_identity(o.user, &user_name, &user_group, &user_home),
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
        // The socket first: it owns the port the service binds, so stopping the
        // service while the socket is still listening leaves a listener nobody
        // serves.
        format!("{}.socket", o.unit_name),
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
                .join(format!("{}-config-recovery.service", o.unit_name))
                .to_string_lossy()
                .to_string(),
            Path::new(&dir)
                .join(format!("{}-sync.timer", o.unit_name))
                .to_string_lossy()
                .to_string(),
            Path::new(&dir)
                .join(format!("{}-sync.service", o.unit_name))
                .to_string_lossy()
                .to_string(),
            Path::new(&dir)
                .join(format!("{}.socket", o.unit_name))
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

fn service_unit_content(o: &Options, identity: &str, target: &str, home: &str) -> String {
    SERVICE_UNIT
        .replacen("%s", &o.unit_name, 1)
        // The unit section names the socket the service requires, so the two
        // `%s` after the description are the unit name the socket carries.
        .replacen("%s", &o.unit_name, 1)
        .replacen("%s", &o.unit_name, 1)
        .replacen("%s", &o.binary_path, 1)
        .replacen("%s", identity, 1)
        .replacen("%s", &o.unit_name, 1)
        .replacen("%s", home, 1)
        .replacen("%s", home, 1)
        .replacen("%s", target, 1)
}

/// `bridge.port`'s default, which is the address the installed socket owns.
///
/// The installer writes it rather than reading it from the settings because an
/// install must not depend on a config file existing — the daemon has not loaded
/// anything yet at that point. The daemon checks the activated address against its
/// own configuration and binds its own when they disagree, so a later change to the
/// port degrades to the previous behaviour with a logged notice rather than serving
/// the wrong address silently.
const BRIDGE_PORT_DEFAULT: u16 = 8091;

/// The socket unit's content: the unit name it belongs to and the port it owns.
///
/// The port is `bridge.port`'s default, written here rather than read from the
/// settings because the installer runs before the daemon has loaded them and an
/// install must not depend on a config file existing. The daemon checks the
/// activated address against its own configuration and binds its own when they
/// disagree, so a later change to the port degrades to the previous behaviour
/// with a logged notice rather than serving the wrong address silently.
fn socket_unit_content(o: &Options, port: u16) -> String {
    SOCKET_UNIT
        .replacen("%s", &o.unit_name, 1)
        .replacen("%s", &port.to_string(), 1)
        .replacen("%s", &o.unit_name, 1)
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

fn config_recovery_unit_content(o: &Options, identity: &str, home: &str) -> String {
    CONFIG_RECOVERY_UNIT
        .replacen("%s", &o.unit_name, 1)
        .replacen("%s", &o.binary_path, 1)
        .replacen("%s", identity, 1)
        .replacen("%s", &o.unit_name, 1)
        .replacen("%s", home, 1)
        .replacen("%s", home, 1)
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

// launchd has no OnFailure= equivalent, so the recovery job cannot be wired
// to fire on the daemon's failure the way systemd does it. It is installed
// with RunAtLoad=false and loaded into the same domain, ready for an
// operator (or a future failure hook) to `launchctl kickstart <domain>/<label>`;
// it never runs on its own, so a healthy install never reverts configs.
const RECOVERY_PLIST: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
  <key>Label</key><string>%s</string>
  <key>ProgramArguments</key>
  <array><string>%s</string><string>recover</string></array>
  <key>RunAtLoad</key><false/>
%s  <key>StandardOutPath</key><string>%s/%s-config-recovery.log</string>
  <key>StandardErrorPath</key><string>%s/%s-config-recovery.err</string>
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

fn recovery_plist_content(
    recovery_label: &str,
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
        recovery_label,
        &xml_escape(binary),
        user_name_line,
        logs,
        unit_name,
        logs,
        unit_name,
        &xml_escape(home),
        &xml_escape(&config),
    ];
    format_percents(RECOVERY_PLIST, &args)
}

fn darwin_install_plan(o: Options) -> Result<Plan, String> {
    let (user_name, user_home, _) = invoking_operator();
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
                domain.clone(),
                sync_path,
            ],
            ..Default::default()
        });
    }
    // Recovery job: launchd cannot fire a second job when the daemon dies,
    // so this job is loaded but inert (RunAtLoad=false) until an operator
    // or a future failure hook kickstarts it.
    let recovery_label = format!("{label}-config-recovery");
    let recovery_path = Path::new(&dir)
        .join(format!("{recovery_label}.plist"))
        .to_string_lossy()
        .to_string();
    plan.steps.push(Step {
        description: "config-recovery launchd definition".to_string(),
        write_file: recovery_path.clone(),
        mode: 0o644,
        content: recovery_plist_content(
            &recovery_label,
            &o.binary_path,
            &user_name_line,
            &logs,
            &o.unit_name,
            user_home,
        ),
        command: Vec::new(),
    });
    plan.steps.push(Step {
        description: "load the config-recovery job".to_string(),
        command: vec![
            "launchctl".to_string(),
            "bootstrap".to_string(),
            domain,
            recovery_path,
        ],
        ..Default::default()
    });
    Ok(plan)
}

fn darwin_uninstall_plan(o: Options) -> Result<Plan, String> {
    let dir = plist_dir(o.user);
    let label = format!("dev.omega.{}", o.unit_name);
    let recovery_label = format!("{label}-config-recovery");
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
            description: "unload the config-recovery job".to_string(),
            command: vec![
                "launchctl".to_string(),
                "bootout".to_string(),
                format!("{domain}/{recovery_label}"),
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
                Path::new(&dir)
                    .join(format!("{recovery_label}.plist"))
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

// recovery_task_xml builds the Task Scheduler document for the config-recovery
// job. Windows has no service-failure hook that runs a command without also
// taking over the restart actions (which INSTALLER-CONTRACT fixes as
// restart/5000/restart/10000/restart/30000), so recovery is wired to the
// Service Control Manager's 7036 event: "the <name> service entered the
// stopped state". The event's EventData carries param1 (service name) and
// param2 (new state); the XPath filter keeps the task silent for every
// other service and for start events.
fn recovery_task_xml(unit_name: &str, exe: &str) -> String {
    let query = format!(
        "<QueryList><Query Id=\"0\" Path=\"System\"><Select Path=\"System\">*[System[Provider[@Name='Service Control Manager'] and (EventID=7036)]] and *[EventData[Data[@Name='param1']='{unit}' and Data[@Name='param2']='stopped']]</Select></Query></QueryList>",
        unit = xml_escape(unit_name),
    );
    let query = xml_escape(&query);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
         \x20 <RegistrationInfo>\n\
         \x20   <Description>Revert managed client configs when the Omega auto-services service stops.</Description>\n\
         \x20 </RegistrationInfo>\n\
         \x20 <Triggers>\n\
         \x20   <EventTrigger>\n\
         \x20     <Subscription>{query}</Subscription>\n\
         \x20   </EventTrigger>\n\
         \x20 </Triggers>\n\
         \x20 <Principals>\n\
         \x20   <Principal id=\"Author\">\n\
         \x20     <UserId>SYSTEM</UserId>\n\
         \x20     <LogonType>ServiceAccount</LogonType>\n\
         \x20     <RunLevel>HighestAvailable</RunLevel>\n\
         \x20   </Principal>\n\
         \x20 </Principals>\n\
         \x20 <Settings>\n\
         \x20   <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n\
         \x20   <StartWhenAvailable>true</StartWhenAvailable>\n\
         \x20   <AllowStartOnDemand>true</AllowStartOnDemand>\n\
         \x20   <Enabled>true</Enabled>\n\
         \x20 </Settings>\n\
         \x20 <Actions Context=\"Author\">\n\
         \x20   <Exec>\n\
         \x20     <Command>{exe}</Command>\n\
         \x20     <Arguments>recover</Arguments>\n\
         \x20   </Exec>\n\
         \x20 </Actions>\n\
         </Task>\n",
        query = query,
        exe = xml_escape(exe),
    )
}

fn windows_install_plan(o: Options) -> Result<Plan, String> {
    let (_, user_home, _) = invoking_operator();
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
    // Config recovery: schtasks has no "run on service stop" trigger, so the
    // task subscribes to the SCM's 7036 event (the <unit> service entered the
    // stopped state) and runs `omega-auto-services recover` as SYSTEM. The
    // file-based task definition is required for event triggers.
    let recovery_task = format!("{}-config-recovery", o.unit_name);
    let recovery_xml_path = format!("{dir}\\{recovery_task}.xml");
    plan.steps.push(Step {
        description: "config-recovery task definition".to_string(),
        write_file: recovery_xml_path.clone(),
        mode: 0o644,
        content: recovery_task_xml(&o.unit_name, &exe),
        command: Vec::new(),
    });
    plan.steps.push(Step {
        description: "register the config-recovery task".to_string(),
        command: vec![
            "schtasks.exe".to_string(),
            "/create".to_string(),
            "/tn".to_string(),
            recovery_task,
            "/xml".to_string(),
            recovery_xml_path,
            "/f".to_string(),
        ],
        ..Default::default()
    });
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
            description: "remove the config-recovery task".to_string(),
            command: vec![
                "schtasks.exe".to_string(),
                "/delete".to_string(),
                "/tn".to_string(),
                format!("{}-config-recovery", o.unit_name),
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

// ---------------------------------------------------------------------------
// Windows elevation
//
// The Windows install is the one path that cannot be reached without raising
// the process: a double-clicked setup runs as the invoking operator, while the
// install itself writes into Program Files and registers a service, which needs
// Administrator (AGENTS.md rule 4: the tool lives system-wide). The seam is the
// shape every other platform in this crate uses - a Windows body and a
// non-Windows no-op - so the cross-compiled targets keep compiling and the
// Linux suite keeps passing unchanged.
//
// The shell and token entry points come from windows-sys, whose import
// libraries are the OS's own; no C is compiled and no build script is needed.
// ERROR_CANCELLED is spelled out as a constant below instead of imported so
// the refusal mapping stays a pure function the Linux suite can exercise.
// ---------------------------------------------------------------------------
#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, HINSTANCE};
#[cfg(windows)]
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
#[cfg(windows)]
use windows_sys::Win32::UI::Shell::ShellExecuteW;
#[cfg(windows)]
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

/// ShellExecuteW reports failure by returning a small integer rather than a
/// negative one, so a result above this bound is an instance handle and a
/// result at or below it is an error code.
const SHELL_EXECUTE_SUCCEEDED_ABOVE: isize = 32;

/// ERROR_CANCELLED, the value the shell leaves in GetLastError when the
/// operator dismisses the elevation prompt. It means "declined", which is an
/// ordinary refusal, not a defect worth a stack trace.
const CANCELLED_BY_OPERATOR: u32 = 1223;

/// is_elevated reports whether this process holds a full (elevated)
/// Administrator token.
///
/// The token is the only question the UAC prompt turns on: a filtered token
/// reports false even when its user is a member of Administrators, so reading
/// group membership instead of `TokenIsElevation` would answer the wrong
/// question and launch a second copy of the installer for nothing.
///
/// Off Windows there is no elevation token to read and nothing in this crate
/// asks the question, so the no-op answers false. The Unix form of the same
/// question - "may I write /usr/local/bin?" - is an euid question and is
/// answered by the caller (`omega_agent_studio::installcmd::is_privileged`), not
/// here.
#[cfg(windows)]
pub fn is_elevated() -> bool {
    // SAFETY: every call below is handed either a handle this function owns or
    // a pointer into its own frame, each one is checked before the value it
    // wrote is read, and the token handle is closed on every path, so nothing
    // outlives the call and no failure is ignored.
    unsafe {
        let mut token: HANDLE = 0;
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        // TOKEN_ELEVATION is a single word of plain data, so zeroing it is a
        // valid starting value and the read either fills it or fails cleanly.
        let mut elevation: TOKEN_ELEVATION = std::mem::zeroed();
        let mut returned: u32 = 0;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevation).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        CloseHandle(token);
        read != 0 && elevation.TokenIsElevated != 0
    }
}

/// is_elevated is the no-op off Windows; see the Windows body for why.
#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    false
}

/// elevation_refusal names why the shell would not re-execute this process, or
/// returns None when it accepted the request.
///
/// It is kept free of the call itself so the mapping - including the cancelled
/// prompt, which must read as a refusal rather than a crash - is testable on a
/// host with no desktop and no UAC dialog.
// Kept on the Linux build for the tests: only the Windows body calls it.
#[cfg_attr(not(windows), allow(dead_code))]
fn elevation_refusal(instance: isize, last_error: u32) -> Option<String> {
    if instance > SHELL_EXECUTE_SUCCEEDED_ABOVE {
        return None;
    }
    if last_error == CANCELLED_BY_OPERATOR {
        return Some(
            "the administrator prompt was dismissed, so the install did not run".to_string(),
        );
    }
    Some(format!(
        "the shell refused the administrator request (shell error {instance}, system error {last_error})"
    ))
}

/// elevated_probe asks Windows to re-execute this process elevated, so the
/// operator sees the UAC prompt a normal application setup shows and the
/// elevated copy - not this one - carries out the privileged steps.
///
/// NOT TESTABLE HERE, and why: this host is Linux, so there is no shell to
/// raise, no UAC dialog to accept or dismiss, and no Administrator token to
/// hold or lack; the call either launches a real elevated process or fails for
/// reasons that have nothing to do with the code. Everything the function
/// depends on that *can* be decided without Windows is decided outside it - the
/// quoting (`quote_arguments`) and the refusal mapping (`elevation_refusal`)
/// are pure and are tested below.
///
/// The arguments are quoted per the Windows command-line convention rather than
/// joined with a space, which is what the Go installer does and which splits
/// any path containing one: `ShellExecuteW` hands the receiving process a
/// single command line, so the quoting has to survive the round trip.
#[cfg(windows)]
pub fn elevated_probe(args: &[String]) -> Result<(), String> {
    let executable =
        env::current_exe().map_err(|e| format!("could not locate the running executable: {e}"))?;
    let file = wide_from_os(executable.as_os_str());
    let parameters = quote_arguments(args);
    let verb = wide("runas");
    // SAFETY: the three buffers above outlive the call and the shell copies
    // what it needs from them; the zero window handle and the null working
    // directory tell the shell to use the ones this process already has.
    let instance: HINSTANCE = unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            std::ptr::null(),
            SW_HIDE,
        )
    };
    // SAFETY: reading the thread's last error has no preconditions.
    let last_error = unsafe { GetLastError() };
    match elevation_refusal(instance, last_error) {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

/// elevated_probe is the no-op off Windows: nothing needs asking for.
#[cfg(not(windows))]
pub fn elevated_probe(_args: &[String]) -> Result<(), String> {
    Ok(())
}

/// wide renders a string as the NUL-terminated UTF-16 the shell takes.
#[cfg(windows)]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// wide_from_os renders a path as NUL-terminated UTF-16, which is exact for
/// Windows paths: the OS hands them to the process as UTF-16 already, so this
/// is the one place a lossy conversion would corrupt the executable name.
#[cfg(windows)]
fn wide_from_os(value: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.encode_wide().chain(std::iter::once(0)).collect()
}

/// quote_argument quotes one argument for the command line the elevated
/// process parses back, following the rules `CommandLineToArgvW` applies: an
/// argument holding whitespace or a double quote is wrapped in quotes, every
/// double quote inside it is escaped with a backslash, and every backslash that
/// runs into that escaped quote - or into the closing quote - is doubled so the
/// parser reads it back as one backslash.
///
/// An empty argument is quoted too, so the re-exec receives an empty parameter
/// rather than dropping the argument out of the vector entirely.
fn quote_argument(argument: &str) -> String {
    if argument.is_empty() {
        return "\"\"".to_string();
    }
    let needs_quotes = argument.chars().any(|c| c.is_whitespace() || c == '"');
    let mut quoted = String::with_capacity(argument.len() + 2);
    if needs_quotes {
        quoted.push('"');
    }
    let mut pending_backslashes = 0usize;
    for character in argument.chars() {
        match character {
            '"' => {
                // 2n backslashes before the escaped quote: the parser splits the
                // pairs and is left with one literal backslash each.
                quoted.extend(std::iter::repeat_n('\\', pending_backslashes * 2));
                quoted.push_str("\\\"");
                pending_backslashes = 0;
            }
            '\\' => pending_backslashes += 1,
            _ => {
                quoted.extend(std::iter::repeat_n('\\', pending_backslashes));
                pending_backslashes = 0;
                quoted.push(character);
            }
        }
    }
    if needs_quotes {
        // The closing quote is a quote too, so the run of backslashes ends
        // where this one does and has to be doubled against it.
        quoted.extend(std::iter::repeat_n('\\', pending_backslashes * 2));
        quoted.push('"');
    } else {
        // Unquoted, the backslashes meet no quote and stay literal.
        quoted.extend(std::iter::repeat_n('\\', pending_backslashes));
    }
    quoted
}

/// quote_arguments renders the argument vector as the NUL-terminated UTF-16
/// command line `ShellExecuteW` passes to the re-executed process: one quoted
/// argument per input, separated by a single space.
///
/// The quoting is the deliberate correction of the Go installer's
/// `strings.Join(args, " ")`, which hands the elevated copy a line no argument
/// containing a space survives.
pub fn quote_arguments(args: &[String]) -> Vec<u16> {
    let mut command_line = String::new();
    for (index, argument) in args.iter().enumerate() {
        if index > 0 {
            command_line.push(' ');
        }
        command_line.push_str(&quote_argument(argument));
    }
    command_line
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

/// ensure_elevated makes the Windows install behave like a normal application
/// setup: a double-clicked installer runs as the invoking user, and the service
/// registration needs Administrator, so the process re-executes itself with the
/// "runas" verb and Windows shows its UAC prompt.
///
/// The verdict is `Ok((true, None))` when an elevated copy has been launched and
/// the caller should stop: that copy carries out the plan and this process
/// returns to the operator, which is what Go's `WaitForElevated` - an empty
/// function - amounts to as well. `ShellExecuteW` hands back no process handle,
/// so there is no pid to wait on and the caller's exit is the wait.
///
/// `Err` is a refusal the caller logs, never a panic: Windows sets
/// ERROR_CANCELLED when the prompt is dismissed.
///
/// NOT TESTABLE HERE: raising a real UAC prompt needs a Windows desktop, an
/// interactive operator and an Administrator token. The crate's part of that
/// path - the quoting and the refusal mapping - is tested below; the shell call
/// itself is not, on this host or on any CI runner without a desktop.
///
/// On Unix, this is a no-op: the privilege model there is sudo-style, not UAC.
#[cfg(windows)]
pub fn ensure_elevated(args: &[String]) -> Result<(bool, Option<u32>), String> {
    // Already elevated: the plan runs in this process, and prompting again
    // would be a second copy of the installer for nothing.
    if is_elevated() {
        return Ok((false, None));
    }
    match elevated_probe(args) {
        Ok(()) => Ok((true, None)),
        Err(refusal) => Err(refusal),
    }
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
    /// The service requires the socket that owns the bridge's port.
    ///
    /// Without the socket the daemon binds its own port and closes it when it
    /// stops, which is an outage on every restart: systemd gives eight seconds to
    /// leave a probe cycle that can run for minutes. With it, the descriptor
    /// outlives the service and connections queue in the kernel while the new
    /// process starts.
    #[test]
    fn the_service_requires_the_socket_that_owns_its_port() {
        let o = Options {
            unit_name: "omega-auto-services".to_string(),
            binary_path: "/usr/bin/omega-auto-services".to_string(),
            ..Default::default()
        };
        let content = service_unit_content(&o, "", "/home/omega", "/home/omega");
        assert!(
            content.contains("Requires=omega-auto-services.socket"),
            "the service must not start before the socket exists:\n{content}"
        );
        assert!(
            content.contains("After=network-online.target omega-auto-services.socket"),
            "and it must order after it:\n{content}"
        );

        let socket = socket_unit_content(&o, BRIDGE_PORT_DEFAULT);
        assert!(
            socket.contains("ListenStream=127.0.0.1:8091"),
            "the socket names the address:\n{socket}"
        );
        assert!(
            socket.contains("Service=omega-auto-services.service"),
            "systemd activates the service unit that serves it (a bare name \
             without `.service` is rejected by systemd):\n{socket}"
        );
        assert!(
            !socket.contains("ReusePort=true"),
            "the socket owns the port alone; SO_REUSEPORT would let a second \
             daemon bind beside it instead of failing fast on the port:\n{socket}"
        );
        assert!(
            socket.contains("Accept=") == false,
            "Accept= must be absent — `Accept=yes` would hand systemd's per-connection \
             model to an accept loop written for a socket of its own:\n{socket}"
        );
        assert!(
            socket.contains("WantedBy=sockets.target"),
            "and it is enabled with the sockets target, not the service's own:\n{socket}"
        );
    }

    fn the_service_unit_bytes_match_the_go_template() {
        let identity = unit_identity(false, "omega", "omega", "/home/omega");
        let content =
            service_unit_content(&options(), &identity, "multi-user.target", "/home/omega");
        for want in [
            "Description=Omega auto-services (omega-auto-services)",
            "ExecStart=/usr/bin/omega-auto-services run",
            "User=omega",
            "Environment=HOME=/home/omega",
            "MemoryMax=2G",
            // The task ceiling has to clear what the daemon legitimately needs:
            // the bridge alone is configured for `max_connections: 512`, and a
            // cycle probes 32 providers with up to six probe workers each. At 64
            // the OS refused threads with EAGAIN during ordinary operation, and
            // the daemon's own `thread::scope` panics rather than degrading — so a
            // cap below the workload turned a restart into an outage. The host
            // carries forty-seven thousand tasks for this user, so 2048 is a real
            // ceiling rather than the constraint it was.
            "TasksMax=2048",
            "ReadWritePaths=/home/omega/.local/state/omega-auto-services /home/omega/.config/omega",
            "OnFailure=omega-auto-services-config-recovery.service",
            "WantedBy=multi-user.target",
        ] {
            assert!(content.contains(want), "unit is missing {want}:\n{content}");
        }
        let unit_section = content.split("[Service]").next().unwrap_or_default();
        assert!(
            unit_section.contains("OnFailure=omega-auto-services-config-recovery.service"),
            "OnFailure= belongs in [Unit]; systemd ignores it in [Service]:\n{content}"
        );
        // A client's config directory is that software's config directory,
        // never an installation requirement: the sandbox whitelists only the
        // tool's own state and config, and ProtectSystem=full keeps the
        // system directories protected while leaving the operator's home
        // writable for the client writers on every host.
        assert!(
            content.contains("ProtectSystem=full"),
            "the daemon sandbox must be ProtectSystem=full so the client writers \
             work on hosts whose home shares the root subvolume:\n{content}"
        );
        assert!(
            !content.contains(".config/crush"),
            "a client config directory must never be part of the installation:\n{content}"
        );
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

    /// The service REQUIRES a socket unit, so the plan must write that file.
    ///
    /// This is the defect the operator hit on two machines: the service unit carried
    /// `Requires=omega-auto-services.socket`, the template for the file existed, and
    /// no plan step ever wrote it — so systemd resolved a dependency against a file
    /// that was not on disk and every `systemctl start` failed. The dependency and
    /// the file have to be installed together, and this test is the only thing that
    /// says so.
    #[test]
    fn the_plan_writes_the_socket_unit_the_service_requires() {
        let plan = install_plan(options()).expect("plan");
        let socket = plan
            .steps
            .iter()
            .find(|step| step.description == "bridge socket definition")
            .expect("the plan must write the socket unit the service requires");
        assert!(
            socket
                .write_file
                .ends_with("/etc/systemd/system/omega-auto-services.socket"),
            "the socket file belongs beside the service: {}",
            socket.write_file
        );
        assert!(
            socket.content.contains("ListenStream=127.0.0.1:8091"),
            "the socket owns the bridge port: {}",
            socket.content
        );
        assert!(
            socket.content.contains("Service=omega-auto-services.service"),
            "and hands the connection to the daemon: {}",
            socket.content
        );

        // And it is written BEFORE the reload, or systemd still resolves the
        // dependency against a file that is not there yet.
        let socket_at = plan
            .steps
            .iter()
            .position(|step| step.description == "bridge socket definition")
            .expect("the socket step");
        let reload_at = plan
            .steps
            .iter()
            .position(|step| step.description == "reload systemd")
            .expect("the reload step");
        assert!(
            socket_at < reload_at,
            "the socket must exist before the reload: socket at {socket_at}, reload at {reload_at}"
        );
    }

    /// Uninstall takes the socket down with the service, and takes it FIRST.
    ///
    /// The install plan now writes this unit, so the uninstall plan has to remove
    /// it — leaving it behind would keep a listener bound to the bridge port with
    /// nothing serving it, and a later install would find the port occupied.
    ///
    /// The order matters as much as the presence: the socket owns the port the
    /// service binds, so stopping the service while the socket is still listening
    /// leaves a listener nobody serves. The socket is disabled before the service.
    ///
    /// Nothing tested this before. Deleting the socket from the uninstall plan
    /// failed no test, which is how a half-finished fix stays half-finished.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_uninstall_plan_takes_the_socket_down_before_the_service() {
        let plan = uninstall_plan(options()).expect("plan");
        // Asserted against the commands, not the summary: every step in the disable
        // loop shares one description, so the summary cannot tell them apart.
        let socket_at = plan
            .steps
            .iter()
            .position(|step| {
                step.command
                    .iter()
                    .any(|a| a == "omega-auto-services.socket")
            })
            .expect("the plan must stop the socket unit");
        let service_at = plan
            .steps
            .iter()
            .position(|step| {
                step.command
                    .iter()
                    .any(|a| a == "omega-auto-services.service")
            })
            .expect("the plan must stop the service unit");
        assert!(
            socket_at < service_at,
            "the socket owns the port, so it goes down first: socket at {socket_at}, service at {service_at}"
        );

        let removal = plan
            .steps
            .iter()
            .find(|step| step.command.first().map(String::as_str) == Some("rm"))
            .expect("the plan must remove the unit files");
        assert!(
            removal
                .command
                .iter()
                .any(|a| a.ends_with("omega-auto-services.socket")),
            "the socket file must be removed: {:?}",
            removal.command
        );
    }

    // ---- the darwin and windows plans -------------------------------------
    //
    // Both builders are pure string assembly and compile on every target, the
    // way the dispatch comment on install_plan says, so their invariants are
    // decided here on one machine: no launchd, no Service Control Manager, no
    // plist on disk, no elevation prompt. The plan is read back the way an
    // operator reads a --dry-run print.

    #[test]
    fn the_darwin_plan_carries_the_environment_and_the_right_logs() {
        // System scope: the daemon logs to /var/log and runs as the installing
        // operator, never as root.
        let system = darwin_install_plan_with(
            Options {
                user: false,
                ..options()
            },
            "omega",
            "/home/omega",
        )
        .expect("the system plan");
        assert!(
            system.needs_root,
            "a system daemon writes /Library/LaunchDaemons"
        );
        let daemon = system
            .steps
            .iter()
            .find(|step| step.description == "launchd daemon definition")
            .expect("the daemon step");
        for want in [
            "<key>EnvironmentVariables</key>",
            "<key>HOME</key><string>/home/omega</string>",
            "<key>OMEGA_PROBING_ENABLED</key><string>false</string>",
            // A system daemon starts with an almost empty environment, so the
            // operator's identity rides in the plist.
            "<key>UserName</key><string>omega</string>",
            "/var/log/omega-auto-services.log",
        ] {
            assert!(
                daemon.content.contains(want),
                "the plist is missing {want}:\n{}",
                daemon.content
            );
        }
        assert!(
            daemon
                .write_file
                .ends_with("/Library/LaunchDaemons/dev.omega.omega-auto-services.plist"),
            "the system plist does not live in /Library/LaunchDaemons: {}",
            daemon.write_file
        );

        // User scope: the agent runs as the operator already, so no UserName,
        // and it logs to the operator's own Library/Logs because a LaunchAgent
        // cannot write /var/log.
        let agent = darwin_install_plan_with(
            Options {
                user: true,
                ..options()
            },
            "omega",
            "/home/omega",
        )
        .expect("the user plan");
        assert!(!agent.needs_root, "a LaunchAgent needs no root");
        let agent_daemon = agent
            .steps
            .iter()
            .find(|step| step.description == "launchd daemon definition")
            .expect("the daemon step");
        assert!(
            agent_daemon
                .content
                .contains("<key>EnvironmentVariables</key>"),
            "the agent plist must carry the environment:\n{}",
            agent_daemon.content
        );
        assert!(
            agent_daemon
                .content
                .contains("/home/omega/Library/Logs/omega-auto-services.log"),
            "the agent must log to the operator's Library/Logs:\n{}",
            agent_daemon.content
        );
        for unwanted in ["/var/log", "UserName"] {
            assert!(
                !agent_daemon.content.contains(unwanted),
                "the agent plist must not carry {unwanted}:\n{}",
                agent_daemon.content
            );
        }
    }

    #[test]
    fn the_windows_plan_registers_the_service_its_environment_and_the_sync_wrapper() {
        let plan = windows_install_plan(options()).expect("the windows plan");
        assert!(
            plan.needs_root,
            "a service install writes privileged locations"
        );

        // sc.exe creates the service, arms the restart-on-failure recovery and
        // starts it; without all three the daemon is installed but inert.
        for verb in ["create", "failure", "start"] {
            assert!(
                plan.steps.iter().any(|step| {
                    step.command.first().map(String::as_str) == Some("sc.exe")
                        && step.command.get(1).map(String::as_str) == Some(verb)
                }),
                "sc.exe is never invoked with {verb}: {:#?}",
                plan.steps
                    .iter()
                    .map(|step| step.command.join(" "))
                    .collect::<Vec<_>>()
            );
        }
        let create = plan
            .steps
            .iter()
            .find(|step| {
                step.command.first().map(String::as_str) == Some("sc.exe")
                    && step.command.get(1).map(String::as_str) == Some("create")
            })
            .expect("the service registration");
        for want in ["omega-auto-services", "binPath=", "start=", "auto"] {
            assert!(
                create.command.iter().any(|arg| arg == want),
                "the registration is missing {want}: {:?}",
                create.command
            );
        }

        // A Windows service starts with an almost empty environment, so the
        // operator's rides in the registry.
        let environment = plan
            .steps
            .iter()
            .find(|step| step.description == "give the service the operator's environment")
            .expect("the environment step");
        for want in ["Environment", "REG_MULTI_SZ"] {
            assert!(
                environment.command.iter().any(|arg| arg == want),
                "the registry step is missing {want}: {:?}",
                environment.command
            );
        }
        let entries = environment
            .command
            .iter()
            .find(|arg| arg.starts_with("HOME="))
            .expect("the environment value");
        for want in [
            "HOME=",
            "USERPROFILE=",
            "XDG_CONFIG_HOME=",
            "OMEGA_PROBING_ENABLED=0",
        ] {
            assert!(
                entries.contains(want),
                "the environment is missing {want}: {entries}"
            );
        }

        // schtasks cannot set a task's environment, so the model-sync schedule
        // runs a wrapper that sets the same variables and then probes.
        let wrapper = plan
            .steps
            .iter()
            .find(|step| step.write_file.ends_with("omega-sync.cmd"))
            .expect("the model-sync wrapper");
        for want in [
            "set HOME=",
            "set OMEGA_PROBING_ENABLED=1",
            "omega-auto-services.exe\" once",
        ] {
            assert!(
                wrapper.content.contains(want),
                "the wrapper is missing {want}:\n{}",
                wrapper.content
            );
        }
        let schedule = plan
            .steps
            .iter()
            .find(|step| step.description == "register the model-sync scheduled task")
            .expect("the schedule step");
        assert!(
            schedule
                .command
                .contains(&format!("\"{}\"", wrapper.write_file)),
            "the schedule must run the wrapper: {:?}",
            schedule.command
        );
    }

    // ---- Windows elevation -------------------------------------------------
    //
    // The elevation path itself needs a desktop and a UAC prompt, so it cannot
    // be exercised here (see the note on elevated_probe). What is decidable
    // without Windows is decided here: whether the re-executed process receives
    // the arguments it was given, how a refusal reads, and what the no-op every
    // non-Windows target compiles to.

    /// The command line `quote_arguments` builds, as Rust owns it.
    fn command_line_of(args: &[&str]) -> String {
        let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let line = quote_arguments(&owned);
        String::from_utf16(&line[..line.len() - 1]).expect("the quoted line is utf-16")
    }

    /// The parse half of the Windows command-line convention, the rules
    /// `CommandLineToArgvW` applies. Written from the documented rules rather
    /// than from the quoting above, so one bug cannot hide on both sides.
    fn parse_command_line(line: &[u16]) -> Vec<String> {
        let text = String::from_utf16(&line[..line.len() - 1]).expect("the quoted line is utf-16");
        let mut arguments: Vec<String> = Vec::new();
        let mut current = String::new();
        let mut in_quotes = false;
        let mut started = false;
        let mut backslashes = 0usize;
        for character in text.chars() {
            match character {
                '\\' => backslashes += 1,
                '"' => {
                    // 2n backslashes leave n literal ones; an odd remainder
                    // escapes the quote itself instead of opening or closing.
                    current.extend(std::iter::repeat_n('\\', backslashes / 2));
                    if backslashes % 2 == 1 {
                        current.push('"');
                    } else {
                        in_quotes = !in_quotes;
                    }
                    backslashes = 0;
                    started = true;
                }
                ' ' | '\t' if !in_quotes => {
                    // A backslash run that meets a delimiter rather than a
                    // quote stays literal, exactly as it was written.
                    current.extend(std::iter::repeat_n('\\', backslashes));
                    backslashes = 0;
                    if started {
                        arguments.push(std::mem::take(&mut current));
                    }
                    started = false;
                }
                _ => {
                    current.extend(std::iter::repeat_n('\\', backslashes));
                    backslashes = 0;
                    current.push(character);
                    started = true;
                }
            }
        }
        current.extend(std::iter::repeat_n('\\', backslashes));
        if started {
            arguments.push(current);
        }
        arguments
    }

    /// The round trip the elevated copy performs: quote, then parse back.
    fn round_trip(args: &[&str]) -> Vec<String> {
        let owned: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        parse_command_line(&quote_arguments(&owned))
    }

    #[test]
    fn quoting_one_argument_leaves_it_bare() {
        assert_eq!(command_line_of(&["--dry-run"]), "--dry-run");
        assert!(
            !command_line_of(&["--dry-run"]).contains('"'),
            "an argument that needs no quoting must not be quoted"
        );
    }

    #[test]
    fn quoting_a_pair_separates_the_two_arguments() {
        // The install directory is the case that matters: one argument, and
        // the Go installer's space join split it in two.
        assert_eq!(
            command_line_of(&["uninstall", "C:\\Program Files\\Omega"]),
            "uninstall \"C:\\Program Files\\Omega\""
        );
        assert_eq!(
            round_trip(&["uninstall", "C:\\Program Files\\Omega"]),
            vec!["uninstall", "C:\\Program Files\\Omega"]
        );
    }

    #[test]
    fn a_double_quote_inside_an_argument_survives() {
        assert_eq!(command_line_of(&["a\"b"]), "\"a\\\"b\"");
        assert_eq!(round_trip(&["a\"b"]), vec!["a\"b"]);
    }

    #[test]
    fn an_empty_argument_survives() {
        assert_eq!(command_line_of(&[""]), "\"\"");
        assert_eq!(round_trip(&[""]), vec![""]);
    }

    #[test]
    fn backslashes_around_a_closing_quote_stay_backslashes() {
        assert_eq!(
            round_trip(&["C:\\Program Files\\"]),
            vec!["C:\\Program Files\\"]
        );
        assert_eq!(round_trip(&["a\\"]), vec!["a\\"]);
        assert_eq!(round_trip(&["a\\\\", "b\"c"]), vec!["a\\\\", "b\"c"]);
    }

    #[test]
    fn the_command_line_is_nul_terminated() {
        let line = quote_arguments(&["a".to_string(), "b".to_string()]);
        assert_eq!(line.last(), Some(&0), "the shell needs a terminator");
        assert_eq!(line.len() - 1, "a b".encode_utf16().count());
    }

    #[test]
    fn no_arguments_quote_to_an_empty_line() {
        assert_eq!(quote_arguments(&[]), vec![0]);
        assert_eq!(round_trip(&[]), Vec::<String>::new());
    }

    #[test]
    fn whitespace_other_than_a_space_is_quoted_too() {
        // The receiving parser splits on space and tab; anything else has to be
        // wrapped so it cannot become a delimiter on the other side.
        assert_eq!(round_trip(&["a\tb"]), vec!["a\tb"]);
        assert_eq!(round_trip(&["a\nb"]), vec!["a\nb"]);
    }

    #[test]
    fn a_dismissed_prompt_is_a_refusal_not_a_crash() {
        let refusal =
            elevation_refusal(5, CANCELLED_BY_OPERATOR).expect("a dismissal must be reported");
        assert!(
            refusal.contains("dismissed"),
            "the refusal does not name the dismissal: {refusal}"
        );
    }

    #[test]
    fn a_shell_failure_names_itself() {
        let refusal = elevation_refusal(2, 0).expect("a failed shell request must be reported");
        assert!(
            refusal.contains("shell error 2") && refusal.contains("system error 0"),
            "the refusal does not name the codes: {refusal}"
        );
        assert!(
            elevation_refusal(33, 0).is_none(),
            "a result above the error bound is an instance handle, not a failure"
        );
    }

    #[test]
    fn is_elevated_answers_without_panicking() {
        // On this host the answer is the documented no-op. On Windows it is
        // whatever the token says, which an unelevated runner concludes is false
        // and an elevated one cannot, so only the answering is asserted.
        #[cfg(not(windows))]
        assert!(!is_elevated(), "the non-Windows no-op must answer false");
        let _ = is_elevated();
    }

    #[cfg(not(windows))]
    #[test]
    fn every_non_windows_entry_point_is_a_no_op() {
        // The prompt, the probe and the verdict: off Windows nothing is asked
        // of the shell, so the caller reads "carry on in this process".
        let no_arguments: Vec<String> = Vec::new();
        let one_argument = vec!["install".to_string()];
        let an_empty_argument = vec!["".to_string()];
        for args in [&no_arguments, &one_argument, &an_empty_argument] {
            assert_eq!(
                ensure_elevated(args),
                Ok((false, None)),
                "the no-op changed for {args:?}"
            );
            assert_eq!(
                elevated_probe(args),
                Ok(()),
                "the no-op changed for {args:?}"
            );
        }
        assert!(!is_elevated());
    }
}
