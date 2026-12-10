# Desktop-Platform Parity Audit — Omega MCP Server

**Standard applied:** the operator's rule — *"we're not only building for linux
but all desktop platforms, so what you do on one you must do on all."*

## 1. Parity matrix

Evidence paths are under `omega/`. ✅ present · ⚠️ partial · ❌ absent

| # | Feature | Linux | macOS | Windows |
|---|---|---|---|---|
| 1 | Daemon service registration | ✅ systemd | ✅ launchd | ✅ sc.exe |
| 2 | Periodic model-sync schedule | ✅ timer | ✅ launchd job | ✅ schtasks |
| 3 | Sync interval = 30 min | ✅ | ✅ | ✅ |
| 4 | Daemon identity in scheduler | ✅ User/HOME/XDG | ✅ env (+ UserName) | ✅ service Environment (fixed) |
| 5 | Sync-job identity | ✅ (fixed) | ✅ EnvironmentVariables (fixed) | ✅ wrapper cmd (fixed) |
| 6 | Shipped static units carry identity | ⚠️ fixed for daemon/sync | ⚠️ | n/a |
| 7 | Daemon disables probing | ✅ | ✅ | ✅ (fixed) |
| 8 | Restart policy | ✅ | ✅ | ✅ |
| 9 | Sandboxing | ✅ systemd sandbox | ❌ | ❌ |
| 10 | Resource limits | ✅ | ❌ | ❌ |
| 11 | Crash config-recovery hook | ✅ OnFailure | ❌ | ❌ |
| 12 | Per-user unprivileged install | ✅ | ✅ | ❌ flag ignored |
| 13 | Elevated re-exec | n/a | n/a | ⚠️ async, no verdict |
| 14 | Uninstall removes everything | ✅ | ✅ | ✅ |
| 15 | Version recorded in OS integration point | ✅ | ❌ | ✅ |
| 16 | Native OS package | ✅ deb+rpm | ⚠️ Homebrew only | ❌ (setup.exe is the package) |
| 17 | Double-click setup entry point | n/a | n/a | ❌ ships the daemon binary |
| 18 | Release archive format | ✅ tar.gz | ✅ tar.gz | ✅ zip |
| 19 | Home/settings resolution | ✅ HOME→passwd | ✅ same | ✅ HOME→USERPROFILE→passwd |
| 20 | Client-config paths per OS | ✅ | ✅ | ✅ |
| 21 | Credential persistence per OS | ✅ rc | ✅ rc | ✅ HKCU + broadcast |
| 22 | Atomic replace / locks / re-exec | ✅ | ✅ | ✅ |
| 23 | Compile all GOOS | ✅ | ✅ | ✅ |
| 24 | Test all GOOS | ✅ | ✅ | ✅ (CI matrix) |
| 25 | Installer tests per OS | ✅ | ✅ (added) | ✅ |

## 2. Findings and their fate

### Fixed in this cycle

- **F1 Windows service identity.** `sc.exe create` set no environment, so the
  service ran as LocalSystem with no HOME and resolved the SYSTEM profile
  instead of the operator's settings, keys and client configs. The plan now
  writes `HOME`, `USERPROFILE`, `XDG_CONFIG_HOME` and
  `OMEGA_PROBING_ENABLED=0` into the service's registry `Environment`
  (`internal/installer/plan_windows.go`), asserted in `plan_windows_test.go`.
- **F2 macOS sync-job identity.** The sync plist had no
  `EnvironmentVariables`, so the only prober could not find its settings and
  exited - the exact freeze the Linux sync unit suffered. Both plists now
  carry HOME/XDG_CONFIG_HOME, the daemon plist carries `UserName` (a
  LaunchAgent must not), logs go to `~/Library/Logs` in user scope, and
  `plan_darwin_test.go` asserts the invariants.
- **F3 Windows probing flag.** The daemon unit disables probing on every
  platform; Windows now gets it through the service environment, and the sync
  task runs a small wrapper that sets it, because schtasks cannot set a
  task's environment.
- **P0-4 deb maintainer scripts.** They were written into `data.tar.gz`,
  where dpkg extracts them to `/postinst` and `/prerm` and never runs them.
  They now live in `control.tar.gz` and enable the units the package ships.
- **P0-2 release token scoping.** The GitHub token is only sent to GitHub's
  hosts; any other host a manifest names gets the request bare.
- **P0-1 setup nil logger.** `Plan.Apply` substitutes the default logger
  instead of panicking, so the Windows setup survives its first command.

### Remaining gaps (tracked, with the reason)

- **F13/F14 sandboxing and crash-recovery are Linux-only.** macOS has no
  Seatbelt profile around the daemon and no `OnFailure` equivalent; Windows
  has neither a restricted token nor a recovery action beyond restart. The
  write-set is the same on all three, so the macOS fix is a `sandbox-exec`
  wrapper with that write-set; the crash-recovery parity fix is a periodic
  task running `omega-auto-services recover` behind its own guard.
- **F5/F6 `cmd/setup` has no argument dispatch and the elevated re-exec
  never waits.** `uninstall` and `--dry-run` must route like the daemon's,
  and the Windows elevation must wait on the child's process handle and
  return its exit code.
- **F4 the released Windows setup entry point is the daemon binary.** The
  dist stage must copy the real `cmd/setup` build.
- **F11 macOS packaging.** Homebrew is emitted with an empty url/sha256 and
  installs two of four binaries; the release workflow must wire `make
  packages` in and the formula must carry the real release URL and checksum.
- **F12 static unit naming and F15 interval duplication** - the 30-minute
  value lives in three literals and the shipped units need the same identity
  block the installer now writes.
- **F16 `--user` is silently ignored on Windows** - it must fail loudly.
- **F19 `make packages` binary selection** - omega-api is excluded on the
  normal host and omega-worker is never packaged.

## 3. Already at parity (do not touch)

The updater (zip and tar.gz, .exe-aware members, platform re-exec, atomic
replace with sharing-violation retry), the locks (flock vs LockFileEx),
credential persistence (rc block vs HKCU+broadcast), the client-config path
resolvers (every one has a Windows branch with the env override first), the
build/test matrix (all three GOOS in CI), and the settings home resolution
(`HOME → USERPROFILE → passwd` on every platform).