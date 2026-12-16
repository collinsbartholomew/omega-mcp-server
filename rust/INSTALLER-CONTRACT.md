# Omega Installer — Behavioural Contract (Rust port)

Normative requirement for `rust/crates/omega-installer`. Derived from the
operator's standing instructions, not from the Go tree. Syntax claims are the
published platform syntax (systemd, launchd, Windows service control), which the
implementer must confirm against upstream docs.

---

## 1. The service is system-tied, never session-tied

The daemon installs as a **system service**:
`omega-auto-services.service` (+ `omega-auto-services-sync.timer` +
`omega-auto-services-config-recovery.service`). It is never a user unit and
never a tmux/session process. A user-scope install exists only behind an
explicit `--user`, for machines without root, and macOS/Windows emit the
equivalent scoped form.

**Exception (known divergence to preserve):** the Homebrew formula's
`post_install` runs `omega-auto-services install --user`, because a User service
is the only launchd scope that works unprivileged. Document it where it is.

## 2. Never stop the service unnecessarily

Restarts are allowed only to install a new binary or a config change that
requires one, and every restart must be a single, short one.

## 3. Install atomically; restart in under five seconds

Order is **build → stop → install → start**. The new binary is written to its
final path *before* the stop: a `.omega-<name>.new` sibling, then `mv`. The
window the service is down is one stop+start (target < 5 s).

A restart that lands while the periodic sync holds the cycle lock must bind the
bridge **before** acquiring the lock and wait for it, so the bridge keeps
serving through the wait rather than the unit crash-looping every five seconds
with the bridge down in each window. A second daemon still fails fast on the
bridge's port.

## 4. Install locations and privilege

| Platform | Default | System-wide target |
|---|---|---|
| Linux | `$HOME/.local/bin` (unprivileged `make install`) | `/usr/bin` via explicit `PREFIX=/usr` |
| macOS | `$HOME/.local/bin` | `/usr/local/bin` via explicit `PREFIX=/usr/local` |
| Windows | `%ProgramFiles%\Omega` (UAC-elevated) | same (elevation required) |

A build that only installs into the invoking user's home has **not** shipped
system-wide. Elevation is the caller's responsibility on Unix (`make` never
silently `sudo`s); on Windows the installer self-elevates through one UAC prompt.

## 5. The daemon never runs as root while managing the operator's files

The unit carries `User=`/`Group=`/`Environment=HOME=`/`Environment=XDG_CONFIG_HOME=`
(Linux), the plist `EnvironmentVariables`/`UserName` (macOS), and the service
environment (Windows), all resolved from the installing operator: prefer
`SUDO_USER`, then the current user, then `HOME`/`USERPROFILE`.

## 6. Linux unit contract

Service unit (`omega-auto-services.service`), contents and order:

```ini
[Unit]
Description=Omega auto-services (%s)
After=network-online.target
OnFailure=omega-auto-services-config-recovery.service

[Service]
Type=simple
ExecStart=%s run
Restart=always
RestartSec=5
%s                      <-- identity block, empty in --user scope
WatchdogSec=0
UMask=0077
Environment=OMEGA_PROBING_ENABLED=%s
SyslogIdentifier=%s
Environment=PATH=/usr/local/bin:/usr/bin:/bin
MemoryMax=512M
MemoryHigh=256M
TasksMax=64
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
```

- The directive is **`ProtectKernelTunables`**. A misspelling makes systemd
  reject the whole unit, so a test must assert the spelling.
- The sandbox is **`ProtectSystem=full`**, and `ReadWritePaths` names only
  the tool's own state and config. A client's config directory (`~/.config/crush`
  and every other client) is that software's config directory, never an
  installation requirement: `full` keeps `/usr`, `/boot` and `/etc` read-only
  while leaving the operator's home writable, so the client writers work on
  hosts whose home shares the root subvolume instead of being a separate
  read-write mount.
- Identity block, system scope only:
  `User=%s`, `Group=%s`, `Environment=HOME=%s`,
  `Environment=XDG_CONFIG_HOME=%s` (the last is `<home>/.config`).
- The unit must declare `OnFailure=` in `[Unit]` (not `[Service]`, where
  systemd ignores it) to the config-recovery unit so a force-killed daemon
  reverts the user's configs.

Sync unit (`omega-auto-services-sync.service`):
```ini
[Unit]
Description=Omega model sync

[Service]
Type=oneshot
ExecStart=%s once
%s                      <-- identity block, empty in --user scope
UMask=0077
Environment=OMEGA_PROBING_ENABLED=true
SyslogIdentifier=%s-sync
```
No `Environment=PATH=` line belongs in the sync unit — it must not be there.

Sync timer (`omega-auto-services-sync.timer`):
```ini
[Unit]
Description=Refresh Omega model allowlists periodically

[Timer]
OnBootSec=2min
OnUnitActiveSec=30min
Persistent=true

[Install]
WantedBy=timers.target
```

Install order: write service unit (0644) → `systemctl daemon-reload` →
`systemctl enable --now <unit>.service`; if timers are requested, write the
sync service + timer, `daemon-reload`, `systemctl enable --now <unit>-sync.timer`.
Unit dir: `/etc/systemd/system` (system) or `$HOME/.config/systemd/user` (user).

## 7. macOS launchd contract

Plist paths: `~/Library/LaunchAgents` (user) and `/Library/LaunchDaemons`
(system). Label is `dev.omega.<UnitName>` for the service and
`dev.omega.<UnitName>-sync` for the sync job.

Service plist:
```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>dev.omega.omega-auto-services</string>
  <key>ProgramArguments</key>
  <array><string>%s</string><string>run</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
%s  <key>StandardOutPath</key><string>%s/%s.log</string>
  <key>StandardErrorPath</key><string>%s/%s.err</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>HOME</key><string>%s</string>
    <key>XDG_CONFIG_HOME</string><string>%s/.config</string>
    <key>OMEGA_PROBING_ENABLED</key><string>false</string>
  </dict>
</dict>
</plist>
```
The `%s` above `StandardOutPath` is the `<key>UserName</key><string>…</string>`
line, emitted **only** in system scope.

Sync plist: same shape, `<string>%s</string><string>once</string>` as arguments,
`<key>StartInterval</key><integer>1800</integer>`, label suffixed `-sync`, logs
suffixed `-sync.log`/`-sync.err`, `OMEGA_PROBING_ENABLED` = `true`.

Commands: `launchctl bootstrap <domain> <plist>` on install and
`launchctl bootout <domain>/<label>` on uninstall. Domain is `system` for system
scope and `gui/<uid>` for user scope.

## 8. Windows contract

- Install dir: `%ProgramFiles%\Omega` (overridable). Binary is
  `omega-auto-services.exe`.
- Service: `sc.exe create omega-auto-services binPath= "<path>\omega-auto-services.exe run" start= auto DisplayName= "Omega auto-services"`
- Failure actions: `sc.exe failure omega-auto-services reset= 86400 actions= restart/5000/restart/10000/restart/30000`
- Service environment, `REG_MULTI_SZ` at
  `HKLM\SYSTEM\CurrentControlSet\Services\omega-auto-services`, entries separated
  by `\0`: `HOME=<home>`, `USERPROFILE=<home>`,
  `XDG_CONFIG_HOME=<home>\.config`, `OMEGA_PROBING_ENABLED=0`.
- Sync: a `.cmd` wrapper in the install dir setting the same environment with
  `OMEGA_PROBING_ENABLED=1` and invoking `<path>\omega-auto-services.exe once`,
  registered as
  `schtasks.exe /create /tn omega-auto-services-sync /tr "<wrapper>" /sc minute /mo 30 /f`.
- Add/Remove Programs: `HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\Omega`
  with `DisplayName` = `Omega auto-services`,
  `UninstallString` = `"<path>\omega-auto-services.exe" uninstall`,
  `DisplayVersion` = `<version>`.
- Install order: create dir → copy binary → `sc.exe create` → `sc.exe failure` →
  `reg.exe add` the environment → (timers) write wrapper + `schtasks.exe /create`
  → write ARP values → `sc.exe start`.
- Uninstall order: `sc.exe stop` → `sc.exe delete` → `schtasks.exe /delete /f` →
  `reg.exe delete` the ARP key → remove the install dir.
- Elevation: an unelevated run re-execs elevated (one UAC prompt). A stub that
  returns `(false, None)` is a defect, not an implementation.

## 9. Invariants that must hold on all three platforms

| Invariant | Linux | macOS | Windows |
|---|---|---|---|
| Service name | `omega-auto-services` | label `dev.omega.omega-auto-services` | service `omega-auto-services` |
| Sync interval | `OnUnitActiveSec=30min` | `StartInterval 1800` | `/mo 30` |
| Boot delay | `OnBootSec=2min` | `RunAtLoad` | service `start= auto` |
| Probing flag | daemon `false`, sync `true` | same | same |
| Identity env | HOME, XDG_CONFIG_HOME | same | HOME, USERPROFILE, XDG_CONFIG_HOME |
| Config recovery | `OnFailure=` unit | same | same (recovery invoked on stop) |
| Packages | deb, rpm | Homebrew formula, pkg | MSI / setup exe |

Every one of these must be asserted by a unit test in `omega-installer`.

## 10. Tests

Hermetic (no absolute developer paths, no network, no shared state):
- Linux: the exact unit contents for service/sync/timer, the identity block
  present in system scope and absent in `--user`, the `ProtectKernelTunables`
  spelling, the absence of `Environment=PATH=` in the sync unit.
- macOS: every plist key and value, the `UserName` line's presence rule, the
  domain resolution, and the launchctl argument lists.
- Windows: the `sc.exe`/`schtasks.exe`/`reg.exe` argument lists and the
  REG_MULTI_SZ entry separation.
- A cross-platform test that every invariant in the table above holds on all
  three plans built from the same inputs.
- A `--target` build check for each non-host platform where a target is
  installed, so the platform code cannot silently stop compiling.