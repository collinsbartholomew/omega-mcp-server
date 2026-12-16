# CROSS-PLATFORM VERIFICATION — the Rust port on Linux, macOS and Windows

**Operator's instruction, verbatim:** "everything we program is intended for all platforms not just
linux or my machine, so everything must be cross platform compatible and not target a particula
machine."

**Method:** source audit of all 40 crates plus executed `cargo check` / `cargo test` on this host,
one crate at a time, `--jobs 1`, `TMPDIR=<workspace>/rust/target/tmpx`, load/memory gate checked
before every cargo invocation (load > 20 or available < 2 GB ⇒ source-only work, deferral recorded).
**Date:** 2026-12-16. **Host:** x86_64-unknown-linux-gnu (Arch), rustup `stable` = rustc 1.94.0.

**Environment changes made (reported, per the task's allowance):**
`rustup target add x86_64-apple-darwin aarch64-apple-darwin x86_64-pc-windows-msvc` — the three
targets the gate names were not installed; they are now (rust-std for the `stable` toolchain).
`x86_64-pc-windows-gnu` was already installed and is included as a second, independent Windows ABI.

**Toolchain caveat found during verification (matters for the gate):** this host has two Rust
installations. Bare `cargo`/`rustc` on PATH is Arch's 1.100.1 (host target only, sysroot `/usr`, not
a rustup shim); rustup's `stable` (1.94.0, sysroot `~/.rustup/toolchains/stable-…`) is the
installation that owns the per-target std libs. Two traps follow, both hit during this audit:

1. A cross-target check run with bare cargo fails with `E0463: can't find crate for std` / "target
   may not be installed" even when `rustup target list --installed` shows the target — because the
   cargo doing the check is Arch's and its rustc has no cross std.
2. The subtler one: **`rustup run stable cargo check --target X` also fails the same way.** `rustup
   run` sets the toolchain for *cargo*, but cargo resolves a bare `rustc` from PATH, which is still
   Arch's `/usr/bin/rustc` (host-only sysroot). The rustup-shim cargo (`~/.cargo/bin/cargo`) hits it
   too, because `/usr/bin` precedes the toolchain bin in PATH. The only reliable fix is to pin
   `RUSTC="$(rustup which --toolchain stable rustc)"`. With that pin the same check passes (proved:
   `omega-fsx` for `x86_64-apple-darwin`, 9.9 s). `verify-port.sh` step 6 was upgraded to do exactly
   this (see §7); without the pin the gate would false-FAIL every cross cell.

This is an environment defect, not a port defect — but it is precisely the "silently pass, or
silently fail, without ever compiling the platform" failure mode the gate exists to catch, so it is
recorded here and fixed in the gate.

---

## Verdict

The port's **cross-platform architecture is real and mostly correct**: the cfg census (120 branch
sites across `crates/*/src/`) found the right pattern nearly everywhere — `cfg(unix)`/`cfg(windows)`
select a *different primitive for the same job* (flock vs LockFileEx, rename vs MoveFileEx,
USERPROFILE vs HOME), never a behaviour switch. The three install plans carry the same declared
invariants and most field-by-field comparisons hold.

**Compile evidence (executed this session, §1): 20 of 25 crate×target cells are green.** The four
crates that carry the platform primitives and all three install plans — `omega-fsx`, `omega-fslock`,
`omega-installer`, `omega-cmd-setup` — compile clean for Linux, both Windows ABIs (gnu + msvc) and
both macOS architectures. The fifth, `omega-autosvc`, is blocked on every target by an unrelated
in-progress edit by a concurrent agent (a `Family` struct mid-change) plus a missing C
cross-toolchain for its TLS dependency — neither a port defect (§1 details).

But the verification does **not** come back clean. The defects cluster on Windows, exactly where
nothing has ever been executed:

| # | Severity | Defect | Where |
|---|----------|--------|-------|
| D1 | **high** | The Windows plan registers a plain console executable with `sc.exe`; no binary in the workspace implements the Service Control protocol (`StartServiceCtrlDispatcher` — zero grep hits). SCM cannot start/stop it; `sc.exe start` ends in the classic 1053 timeout, and the recovery trigger (SCM 7036 event) depends on state transitions that never happen. The whole Windows service lifecycle is broken at the root. | `crates/omega-installer/src/lib.rs:1350-1370` (contract §8 fixes the same command, so this is contract-inherited) |
| D2 | **high** | The Windows config-recovery scheduled task runs as **SYSTEM** with **no operator environment**: `<UserId>SYSTEM</UserId>`, action `<Command>{exe}</Command><Arguments>recover</Arguments>`, no wrapper. `recover` resolves its targets from settings, and settings/home resolution reads `HOME`/`USERPROFILE` — both absent in a SYSTEM task context — so recovery finds no settings and reverts nothing. Linux's recovery unit carries `User=<operator>` + `Environment=HOME=`; macOS's recovery plist carries `UserName` + `HOME`. Windows' is inert. The codebase already has the fix pattern (the sync wrapper exists because "schtasks cannot set a task's environment") but the recovery task does not use it. | `crates/omega-installer/src/lib.rs:1271-1311` (`recovery_task_xml`), consumed at `:1424-1448` |
| D3 | **medium** | Chatbox recovery artifact path on Windows is `{HOME}\xyz.chatboxapp.ce\config.json`; the documented location (its own design doc, `docs/software/chatbox/README.md:12`, and the adapter's own doc comment) is `%APPDATA%\xyz.chatboxapp.ce\config.json` = `{HOME}\AppData\Roaming\xyz.chatboxapp.ce\...`. The `AppData\Roaming` segment is missing. The rest of the codebase resolves Windows client paths through `app_data()` (`crates/omega-settings/src/paths.rs:43-58`); this adapter bypasses it. | `crates/omega-autosvc/src/recovery/adapters.rs:135-152` |
| D4 | **medium** | Daemon logs vanish on Windows. The logger's sink is stderr by default (`crates/omega-logging/src/logger.rs:115-117`); a file sink exists but is config-driven (`logging.output`, `crates/omega-autosvc/src/cli.rs:489-505`). Linux captures stderr into journald (`SyslogIdentifier=`), macOS redirects to `/var/log/*.log|err` or `~/Library/Logs`, the Windows plan does neither and sets no `logging.output` — a SCM service has no console, so every log line is discarded. INSTALLER-CONTRACT.md §9's invariant table has no log row at all: the gap is undocumented. | `crates/omega-installer/src/lib.rs` windows plan; `INSTALLER-CONTRACT.md:222-229` |
| D5 | **medium** | The Windows model-sync task is registered with bare `schtasks /create` (no `/ru`): a task created that way runs as the invoking account with interactive-token semantics — it does not reliably run when the operator is not logged on, on a machine whose entire point is running unattended. The recovery task in the same plan explicitly chooses `SYSTEM`/`ServiceAccount`; the two Windows tasks disagree about who runs them. Contract §8 fixes the same bare command, so this is contract-inherited; verify on real Windows. | `crates/omega-installer/src/lib.rs:1398-1420`; `INSTALLER-CONTRACT.md:203-207` |
| D6 | **medium** | `--user` scope is silently ignored on Windows: `windows_install_plan` never reads `o.user`, always `needs_root=true`, always Program Files + `sc.exe`. Contract §1 says user-scope installs exist behind `--user` and "macOS/Windows emit the equivalent scoped form"; `Options.user`'s own doc names only "Linux user unit, macOS LaunchAgent". At minimum an explicit refusal ("Windows has no per-user install") is required; silent ignore is the defect. | `crates/omega-installer/src/lib.rs:16-19, 1305-1330` |
| D7 | **low** | Linux `OnFailure=` is hardcoded to `omega-auto-services-config-recovery.service` while the recovery unit file is written as `<unit_name>-config-recovery.service`. With any non-default `--unit-name`, the daemon's failure hook dangles. Contract §6 hardcodes the same string, so contract-inherited — but the option exists and the coupling is untested. | `crates/omega-installer/src/lib.rs:503` vs `:617-620` |
| D8 | **low** | macOS uninstall never `bootout`s the sync job: it boots out the daemon and the recovery job, then `rm -f`s all three plists — the loaded sync job survives until reboot, now pointing at a deleted plist. | `crates/omega-installer/src/lib.rs:1163-1210` |
| D9 | **low** | Reinstall idempotency differs: Linux (`daemon-reload` + `enable --now`) is idempotent; macOS `launchctl bootstrap` fails on an already-loaded job (no bootout-first step); Windows `sc.exe create` fails with 1073 on an existing service and `copy /y` cannot overwrite a running binary. None of the three plans handles "install over an existing install" on mac/Windows. | plans above |
| D10 | **low** | `ensure_bridge_credential_export` writes `.zshrc`/`.bashrc`/`.profile` blocks on **every** platform — on Windows that is a Unix-primitive job (the right primitive is the user environment store), and with `HOME` unset (the normal Windows shell) it fails outright with "no home directory to export the bridge credential into". Not cfg-gated anywhere: the job's *identity* differs per platform and no branch acknowledges it (rule-6 shape, see §3). | `crates/omega-autosvc/src/clients.rs:2910-2940` |
| D11 | **low** | `omega-cmd-setup` is documented "the Windows installer" but has no platform guard: on Unix it writes `*.exe`-named binaries into `~/.local/share/Omega`, then builds a binary path with backslashes and `.exe` (`setup_binary_path`), which `normalized()` rejects — it half-runs and fails loudly. Its `uninstall_cmd` uses default `Options`, so a custom install dir is uninstalled from the wrong path. | `crates/omega-cmd-setup/src/main.rs:49-52, 95-103` |
| D12 | **test** | The `config show` golden tests (`SHOW_REDACTED`) embed Unix paths and `/` separators and are **not** platform-gated: on a Windows host the real output (APPDATA-based goose/zed paths, `\` separators) cannot match the golden, so the suite goes red on Windows — tests that pass only on the author's machine, rule 26. | `crates/omega-autosvc/src/configcmd.rs:1430-1660, 1786-1805` |
| D13 | **test** | The client-config fixture suite asserts the documented **Linux** path per client (`the_documented_linux_path_*` tests) and checks the inventory's darwin/windows cells only for non-emptiness (`cross_checks.rs:86-110`). Nothing ties any code path to the inventory's Windows cell — D3-class drift is invisible to the suite by construction. | `crates/omega-autosvc/tests/client_config_fixtures/` |
| D14 | **note** | `omega-settings/src/platform.rs` — the cfg-split Zed/goose resolvers with correct Windows APPDATA handling and per-platform tests — has **zero production callers**. The live resolvers are `paths.rs` (correct: `app_data()`-aware) and `defaults.rs` (correct for the live fields). `platform.rs` is dead, tested code; the dead `auto_services.goose.config_dir` field (`defaults.rs:91`, hardcoded `<home>/.config/goose/...`, zero consumers) is its near-miss twin. Harmless today; a trap for the next editor. | `crates/omega-settings/src/platform.rs`, `crates/omega-settings/src/defaults.rs:90-93`, `crates/omega-autosvc/src/config.rs:445,827` |
| D15 | **note** | Bridge-token fallback: `/dev/urandom` on unix, `nanos ^ pid` elsewhere — on Windows the token is weak by construction. Documented in-code ("documented rather than silently weak"), but it is a real security asymmetry between platforms. | `crates/omega-settings/src/load.rs:96-112` |
| D16 | **note** | Contract §10 requires "a cross-platform test that every invariant in the table above holds on all three plans built from the same inputs". No such test exists: the Linux plan test is `#[cfg(target_os = "linux")]` and goes through `install_plan` (host-dispatched), while the darwin/windows tests call their builders directly. On a mac/Windows host the Linux plan's invariants are never exercised, and the §9 table is never asserted across all three plans at once. | `crates/omega-installer/src/lib.rs:2008-2030` |

**Items verified NOT defective** (checked, clean): quarantine root (artifact-parent-relative,
platform-neutral — `recovery/mod.rs:93-100`); state dir (`XDG_STATE_HOME` → `<home>/.local/state`,
created on demand on all platforms); unit names (`omega-auto-services` service on Linux+Windows,
`dev.omega.*` labels on macOS, `-sync`/`-config-recovery` suffixes consistent); probing flag values
(`false`/`true` vs Windows `0`/`1` — `parse_bool` accepts both, `env.rs:424-430`); sync interval
(30 min on all three plans); restart policies (`Restart=always`/5s vs `KeepAlive` vs
`restart/5000/10000/30000` — all within contract §3's five-second window); client config paths for
crush/claude/codex/zed/goose against `docs/software/<slug>/README.md` tables (all match, including
the Windows `%USERPROFILE%\.config\crush\crushrc`, `%APPDATA%\Zed\settings.json`,
`%APPDATA%\Block\goose\config\custom_providers` rows); `omega-fsx`/`omega-fslock`/`omega-updater`
platform seams (pure primitive selection, `#[cfg(not(any(unix, windows)))]` fallback in fsx).

---

## 1. Crate × target matrix

Crates checked: the five platform-sensitive ones named by the task — `omega-installer`,
`omega-fslock`, `omega-fsx`, `omega-cmd-setup`, `omega-autosvc`. Targets: host
(`x86_64-unknown-linux-gnu`), `x86_64-pc-windows-gnu`, `x86_64-pc-windows-msvc`,
`x86_64-apple-darwin`, `aarch64-apple-darwin`. Command per cell:
`RUSTC="$(rustup which --toolchain stable rustc)" rustup run stable cargo check -p <crate>
--offline --target <target> --jobs 1` with `TMPDIR=<workspace>/rust/target/tmpx`. The `RUSTC` pin is
mandatory on this host (header caveat #2): without it cargo drives Arch's host-only rustc and every
cross cell false-fails E0463.

**Result — 20 of 25 cells compiled clean; the platform-sensitive code is proven cross-platform:**

| crate | linux-gnu | windows-gnu | windows-msvc | apple-darwin (x86_64) | apple-darwin (aarch64) |
|---|---|---|---|---|---|
| omega-fsx | ✅ | ✅ | ✅ | ✅ | ✅ |
| omega-fslock | ✅ | ✅ | ✅ | ✅ | ✅ |
| omega-installer | ✅ | ✅ | ✅ | ✅ | ✅ |
| omega-cmd-setup | ✅ | ✅ | ✅ | ✅ | ✅ |
| omega-autosvc | ⚠️ blocked | ⚠️ blocked | ⚠️ blocked | ⚠️ blocked | ⚠️ blocked |

These four are the crates that carry the platform primitives (`flock`/`LockFileEx`,
`rename`/`MoveFileEx`), all three install plans (systemd units, launchd plists, `sc.exe`+registry+
`omega-sync.cmd`), the Windows-sys elevation FFI, and the `cfg(unix)`/`cfg(windows)` bodies. Every
one of them — including `omega-installer`'s `#[cfg(windows)]` windows-sys path and its unix
`getpwuid`/`signal` paths — compiles for Linux, both Windows ABIs, and both macOS architectures.
That is the compile-level answer to "does the port work on all three platforms": **yes for the
platform-bearing code.** 20 of 25 cells green; the five `omega-autosvc` cells are blocked for two
reasons that are *not* cross-platform defects:

1. **A transient, concurrent-agent compile break (host cell, and any cell until it is fixed).**
   `omega-autosvc` fails to compile on **every** target — host included — with
   `error[E0063]: missing fields 'auth' and 'health_caveat' in initializer of 'Family'` at
   `crates/omega-autosvc/src/configcmd.rs:840`. The `Family` struct lives in
   `omega-settings/src/settings.rs:605`, and `git diff` shows a concurrent agent is mid-edit adding
   `pub auth: String` and `pub health_caveat: String` to it (the workspace carries 128 modified +
   39 untracked files right now); the `configcmd.rs` initializer has not been updated to match. This
   is platform-independent (it would fail identically on Linux, macOS and Windows), it is not in any
   `cfg` branch, and it is in a module body this audit may not edit. It is in-progress-edit noise,
   not a verdict on the port. The host run compiled `omega-autosvc`'s entire dependency tree —
   including `aws-lc-sys` — successfully and reached the crate's own code, so E0063 is the *only*
   host blocker.
2. **A C cross-toolchain limitation (the cross cells, even once #1 is fixed).** `omega-autosvc`
   depends on `ureq` (default TLS) → rustls → **aws-lc-sys**, whose build script compiles C with
   cmake. Cross-compiling that C for darwin/Windows needs osxcross / mingw-w64, which this Linux host
   does not have, so the four cross cells cannot be completed here regardless of #1. `omega-autosvc`'s
   *own* platform-sensitive code (the `cfg(unix)` signal handlers, `user_home_dir`, `set_mode`, the
   recovery adapters) is std-only and was verified statically in §3; none of it touches the TLS tree.

**Net:** the cross-platform compile claim is proven for the four crates that contain the platform
code. `omega-autosvc`'s platform code is std-only and statically sound, but its full cross-compile
cannot be executed on this host right now — blocked by an unrelated in-progress edit and by a missing
C cross-toolchain, neither of which is a port defect. Re-run the five autosvc cells (gate step 6 now
does this automatically) once the `Family` edit lands and, for the cross cells, on a host with
osxcross/mingw-w64 or in CI.

---

## 2. Path resolution audit (task item 2)

`grep -rn 'path = "~\|\.config/\|AppData\|Library/' crates/` → 53 hits, each classified:

**Client config paths — verified against `docs/software/<slug>/README.md` per-platform tables:**

| Client | Documented Windows | Code resolves | Verdict |
|---|---|---|---|
| crush | `%USERPROFILE%\.config\crush\crushrc` | `paths.rs::crush_rc_path` — USERPROFILE-then-home + `.config\crush\crushrc`, `CRUSH_GLOBAL_CONFIG` override first | ✓ |
| claude-code | `%USERPROFILE%\.claude\settings.json` | `claude_path` — home + `.claude/settings.json`, `CLAUDE_CONFIG_DIR` override | ✓ |
| codex-cli | `%USERPROFILE%\.codex\config.toml` | `codex_path` — home + `.codex/config.toml`, `CODEX_HOME` override | ✓ |
| zed | `%APPDATA%\Zed\settings.json` | `zed_settings_path` → `app_data()` on Windows, home fallback; `defaults.rs:96` uses it | ✓ |
| goose | `%APPDATA%\Block\goose\config\custom_providers\` | `goose_providers_dir` → `app_data()` on Windows; `defaults.rs:1386` (`clients.goose.dir`) uses it — this is the field the writer reads (`clients.rs:3090`) | ✓ |
| chatbox (recovery) | `%APPDATA%\xyz.chatboxapp.ce\config.json` | `recovery/adapters.rs::chatbox_config_path` — `{home}\xyz.chatboxapp.ce\config.json` | ✗ **D3** |

The daemon's live client-write path is settings-driven (`cfg.clients.*` ← `defaults_for` ← the
`paths.rs` resolvers), and every resolver that feeds it is Windows-aware. The one Windows-wrong path
is the recovery adapter's chatbox artifact (D3). `defaults.rs:91`'s hardcoded
`auto_services.goose.config_dir` is the same shape but has zero consumers (D14).

**State dirs:** `defaults_for` — `XDG_STATE_HOME` → `<home>/.local/state` → `+ /omega-auto-services`;
`XDG_CONFIG_HOME` → `<home>/.config` → `+ /crush` (the crush *client's* dir) / `+ /omega` (the
tool's own, matching the units' `ReadWritePaths=%s/.local/state/omega-auto-services
%s/.config/omega`). On Windows the XDG bases are unset, so state/config land under
`%USERPROFILE%\.local\state\...` and `%USERPROFILE%\.config\...` — Unix conventions, but real
directories created on demand, and the Windows service environment sets `HOME`/`XDG_CONFIG_HOME`
consistently. Works; noted as convention asymmetry, not defect.

**Quarantine root:** `recovery::quarantine_root` = artifact's parent + `.omega-recovery` —
platform-neutral by construction ✓.

**Log locations:** Linux → journald (`SyslogIdentifier=`; the unit's `Environment=PATH=` and stderr
capture do the rest); macOS → `/var/log/<unit>.{log,err}` (system scope) or `<home>/Library/Logs/`
(user scope — a LaunchAgent cannot write /var/log; the test asserts both); Windows → **nothing**
(D4). The daemon's file-sink option (`logging.output`) is never set by any plan.

**Service unit names:** Linux `omega-auto-services{,-sync,-config-recovery}.service|timer` in
`/etc/systemd/system` (system) or `~/.config/systemd/user` (user); macOS `dev.omega.<unit>` labels,
`/Library/LaunchDaemons` (system) or `~/Library/LaunchAgents` (user); Windows service
`omega-auto-services`, tasks `omega-auto-services-sync` and `omega-auto-services-config-recovery`,
ARP key `...\Uninstall\Omega`. Consistent with contract §9's table. The one name-coupling defect is
D7 (hardcoded `OnFailure=`).

---

## 3. cfg census — primitive vs behaviour switch (task item 3)

120 branch sites from the task's grep, plus 27 `cfg(not(...))` counterparts; every site inspected.

**Primitive selections (correct — same job, different platform mechanism):**

- `omega-fslock`: `flock(LOCK_EX|LOCK_NB)` vs `LockFileEx` on byte 0 (`lock.rs:90-136`,
  `lib.rs:19-21`); `lock_unix.rs`/`lock_windows.rs` modules.
- `omega-fsx`: `rename` vs `MoveFileEx`/read-only-clearing retry with move-aside fallback
  (`replace.rs:27-38`), plus a `#[cfg(not(any(unix, windows)))]` std-rename fallback.
- `omega-installer`: `current_user` via `getpwuid` vs `USERNAME`/`USERPROFILE` (`lib.rs:406-430`);
  `current_uid` via `getuid` vs 0; `is_elevated`/`elevated_probe`/`ensure_elevated` via Win32 token
  + `ShellExecuteW` vs documented no-ops (`lib.rs:1596-1740`); `Plan::apply` unix chmod+dir-fsync vs
  Windows remove-then-rename retry (`lib.rs:163-198`); the three plan bodies themselves.
- `omega-autosvc`: `SEPARATOR`/`LIST_SEPARATOR`/`is_abs` (`paths.rs:12-95`); `user_home_dir`
  USERPROFILE-vs-HOME (`configcmd.rs:695-704`); `set_mode`/`set_mode_path` chmod-vs-no-op
  (`files.rs:268-360`); `is_privileged` geteuid-vs-installer's-own-query (`installcmd.rs:31-50`);
  `check_key_permissions` unix-only warning (Windows has no mode bits — documented); SIGINT/SIGTERM
  handlers vs documented no-op (`cli.rs:1372-1418`); `set_mode` in `recovery/runner.rs:357-370`.
- `omega-cmd-api`/`omega-cmd-media-mcp`/`omega-cmd-worker`: signal externs + handlers unix-only,
  `SHUTDOWN_REQUESTED` flag common (`main.rs:23-81` each).
- `omega-memory`: 0700 chmod unix-only, skipped elsewhere (`lib.rs:176, 840`).
- `omega-production`: `is_executable` mode-bits vs always-true (no exec bit on Windows);
  `private_directory` chmod vs no-op (`ffprobe.rs:392-412`, `lib.rs:39-48`).
- `omega-settings`: Zed/goose resolvers (`platform.rs:19-63`); `set_mode` (`load.rs:96-108`);
  `/dev/urandom` vs time/pid token fallback (`load.rs:96-112` — see D15); per-platform test modules.
- `omega-setup`: `install_dir` ProgramFiles-vs-home (`lib.rs:170-196`); `write_binaries` chmod
  unix-only.
- `omega-updater`: `set_mode`/`file_mode` chmod-vs-read-only-attribute (`apply.rs:284-317`).

**Behaviour switches (the task's rule-6 question) — found:**

1. **`install_plan`/`uninstall_plan`'s `cfg!(target_os = ...)` dispatch**
   (`omega-installer/src/lib.rs:268-295`) is the only `target_os`-string cfg in the tree. It is a
   *platform implementation selector*, not a behaviour switch: the job ("install the service") is
   identical, each branch builds that platform's primitive set (systemd units / launchd plists /
   `sc.exe`+registry), and — deliberately — all three builders compile on every target so the tests
   exercise all three plans on one machine. The invariants the dispatch must keep equal are exactly
   what §4 compares; where they differ (D1, D2, D4-D6), the diff is the defect, not the dispatch.
2. **`ensure_bridge_credential_export`** (`omega-autosvc/src/clients.rs:2932-2955`) — the second
   kind, and it is not cfg-gated at all: the job "export the credential into the user's shell
   environment" is implemented as "write `.zshrc`/`.bashrc`/`.profile`" on every platform. On
   Windows that changes what the job *is* (D10). A `cfg(windows)` branch selecting the user
   environment store (or an explicit refusal) is the rule-6 shape; today neither exists.
3. Everything else that *looks* like a behaviour switch on first read is a documented platform
   difference: the macOS recovery plist's `RunAtLoad=false` (launchd has no `OnFailure=`, comment
   at `lib.rs:848-853` says so), Windows' `OMEGA_PROBING_ENABLED=0/1` vs `false/true` (both parse —
   `env.rs:424-430`), and the Linux sync unit's missing hardening block (contract §6's own template
   omits it; daemon and recovery units carry the full block).

**Coverage gap inside the correct pattern:** `omega-fslock/tests/release_on_kill.rs` is entirely
`#![cfg(unix)]` (kill-a-holder and re-acquire — a Unix primitive) with no Windows counterpart, and
`omega-installer`'s Linux-plan test is `#[cfg(target_os = "linux")]` while it could call
`linux_install_plan` directly like the darwin test calls `darwin_install_plan_with` (D16).

---

## 4. The three install plans, field by field (task item 4)

Sources: `crates/omega-installer/src/lib.rs` (linux `:591-717`, darwin `:800-1200`, windows
`:1210-1590`) against `INSTALLER-CONTRACT.md` §5-§9.

| Invariant (contract §9) | Linux (systemd) | macOS (launchd) | Windows (SCM) | Verdict |
|---|---|---|---|---|
| System-tied | `/etc/systemd/system`, `multi-user.target` | `/Library/LaunchDaemons`, `system` domain | HKLM service, Program Files | ✓ all three |
| Runs as operator, not root | `User=`/`Group=` identity block (system scope) | `UserName` key (system scope) | **no account set → LocalSystem**; operator identity rides only in the `Environment` REG_MULTI_SZ | ✗ asymmetry A1 (contract-shaped, see below) |
| Environment for the unit | `Environment=HOME=`, `XDG_CONFIG_HOME=` | `EnvironmentVariables` HOME + XDG_CONFIG_HOME | `HOME`, `USERPROFILE`, `XDG_CONFIG_HOME` via registry | ✓ (values differ per platform API, as §9's table prescribes) |
| Probing flag | daemon `false`, sync `true` | same | `0` / `1` (parse-equivalent) | ✓ |
| Sync schedule | `OnUnitActiveSec=30min`, `OnBootSec=2min`, `Persistent=true` | `StartInterval 1800`, `RunAtLoad` | `/sc minute /mo 30` | ✓ interval; boot behaviour per §9's mapping, but see D5 (task logon semantics) |
| Config recovery | `OnFailure=` unit, operator identity + HOME, full hardening block | recovery plist, `UserName` + HOME, `RunAtLoad=false` (inert; launchd has no failure hook — documented) | SCM-7036 event task, **SYSTEM, no environment** → reverts nothing | ✗ **D2** (the only plan whose recovery cannot do its job) |
| ProtectSystem-equivalent hardening | daemon + recovery units: `ProtectSystem=full`, `PrivateTmp`, `NoNewPrivileges`, seccomp-adjacent restricts, empty `CapabilityBoundingSet` | none (launchd has no equivalent primitive; nothing sandboxed) | none (no service-account scoping possible without a password; LocalSystem is *more* privileged than the operator, not less) | asymmetry A2: hardening exists only where the primitive exists — acceptable for launchd, but on Windows the daemon runs as the most privileged account on the box while *managing the operator's files*, the exact shape §5 forbids in spirit; the contract's answer (env registry key) mitigates the wrong-home failure but not the privilege |
| Restart policy | `Restart=always`, `RestartSec=5` | `KeepAlive=true` | `sc.exe failure ... restart/5000/restart/10000/restart/30000 reset=86400` | ✓ all within §3's window; Windows values contract-pinned |
| Uninstall | disable+rm all four units | bootout daemon+recovery, rm three plists — **sync job left loaded** (D8) | stop/delete service, delete both tasks, rm ARP key, rmdir | ✗ D8 |
| User scope (`--user`) | user units, no root | LaunchAgent, `gui/<uid>` domain | **silently ignored** (D6) | ✗ D6 |
| Reinstall over existing | idempotent | `bootstrap` fails if loaded (D9) | `sc create` 1073 + locked-binary copy failure (D9) | ✗ D9 |
| Binary placement | unit only (binary pre-placed; §4 table) | unit only | plan copies into `%ProgramFiles%\Omega` | ✓ documented platform difference (§4, `Options.install_dir` doc) |

**A1 (Windows service account) in full:** `sc.exe create` without `obj=` registers the service to run
as LocalSystem. Contract §5's Windows column is "the service environment … resolved from the
installing operator" — it mandates the environment, not the account, so the implementation matches
the contract as written; but the contract's own headline invariant ("the daemon never runs as root
while managing the operator's files") is met on Windows only in the environment sense, and LocalSystem
can write anywhere — including over the operator's files with SYSTEM-owned ACLs. A real fix needs
either `obj=<operator>` with credentials (sc.exe requires a password) or a documented acceptance of
LocalSystem + the env key. **This asymmetry is contract-level: fixing the code without fixing
INSTALLER-CONTRACT.md §5/§8 would break the gate's own contract.**

**The recovery asymmetry (D2) is not a documented platform difference.** Linux and macOS recovery
both run as the operator with the operator's HOME; the Windows one runs as SYSTEM without any
environment and therefore reverts nothing — while the plan's own comment acknowledges the SYSTEM
choice (`lib.rs:1420-1423`) and the same file contains the wrapper pattern that would fix the
environment half (`sync_wrapper`, `lib.rs:1257-1262`). The contract's §9 row says "same (recovery
invoked on stop)" — "same" is not satisfied.

---

## 5. Test hermeticity (task item 5)

`grep -rn 'std::env::var("HOME")\|/home/\|/tmp/\|C:\\\\' crates/*/src/ crates/*/tests/` → 164 hits,
classified file by file:

**Hermetic (verified, no action):** the large majority are (a) pure string assertions on path
helpers (`join`/`clean`/`is_abs` golden strings — no FS), (b) fake homes passed as arguments
(`defaults("/home/test")`, `darwin_install_plan_with(..., "/home/omega")`,
`chatbox("/home/omega")` in string-only assertions), (c) `tempfile::TempDir`-based FS tests, or
(d) fixture-inventory tests that expand a documented `~/...` against a fake home
(`expand_home(&path, "/home/operator")` — string math). The configcmd golden harness injects
HOME/XDG through a lookup closure over a temp dir. The installer's darwin/windows plan tests build
plans from injected inputs and assert on strings — they run on every host, which is the design the
`install_plan` dispatch comment describes.

**Defects:**

1. **D12 — the `SHOW_REDACTED` golden tests are Unix-only in fact, ungated in code.** The golden
   embeds `{home}/.config/goose/custom_providers`, `{home}/.config/zed/settings.json` and `/`
   separators; on Windows the real `config show` output carries APPDATA paths and `\`.
   `show_prints_the_effective_settings_with_secrets_masked` and `show_raw_prints_the_real_values`
   (`configcmd.rs:1786-1805`) fail on any Windows host. Rule 26: gate them (`#[cfg(unix)]`) or
   platformise the golden. (The init/reset tests compare *actual* output against
   `defaults_for`-computed expectations, so they are symmetric and pass anywhere — though they are
   not perfectly hermetic: `goose_providers_dir`/`app_data()` read the *real* `APPDATA` process
   env, not the injected lookup, so a Windows runner's APPDATA leaks into both sides equally.)
2. **D13 — the fixture suite enforces Linux only.** Per-client tests assert
   `the_documented_linux_path_*`; `cross_checks.rs:86-110` checks darwin/windows inventory cells
   for non-emptiness and nothing else. No test ties a code-resolved Windows path to the inventory —
   which is structurally why D3 survived.
3. **`omega-database/src/migration.rs:437`** — hardcoded `/tmp/nonexistent-migrations-dir-xyz` in a
   test. On Windows `/tmp/...` resolves drive-relative (`\tmp\...`); the test asserts emptiness for
   a missing dir, so it passes in practice, but it is a hardcoded absolute path where
   `tempfile::tempdir` belongs (rule 26 hygiene; would break on a machine that actually has
   `\tmp\nonexistent-migrations-dir-xyz`).
4. **`omega-installer` dry-run test** (`lib.rs:2001-2015`) writes nothing but references
   `/tmp/omega-installer-test.service` and asserts `!exists()` — on Windows that checks
   `\tmp\...` on the current drive. Passes in practice; same hygiene note as (3).
5. **`omega-cmd-setup`'s `test_setup_binary_path_unix`** asserts the `.exe`+backslash spelling for a
   Unix input — it pins the D11 behaviour rather than testing a contract. Left as-is: the function
   body is off-limits for this audit, and the test honestly documents current behaviour.
6. **Production-code raw-`HOME` readers** (not test bugs, code defects — recorded here because the
   grep surfaced them): `omega-auth/src/env.rs:215`, `omega-autosvc/src/env.rs:419`,
   `omega-autosvc/src/clients.rs:2939`, `recovery/mod.rs:27` (`home()` = `$HOME`) all read `HOME`
   directly instead of `omega_settings::home::resolve_home` (HOME → USERPROFILE → passwd). Under
   the installed services this is masked — every plan sets `HOME` in the unit environment — but in
   any bare Windows shell context (the recovery task, D2; an interactive `repair` run) the
   resolution degrades to empty exactly where `resolve_home` would have found `USERPROFILE`. The
   recovery task (D2) is the case where this masking fails in production.

**Test counts per platform.** These are *static* counts — `#[test]` functions present in each crate's
`src/` and `tests/` trees, distributed across platforms by their `cfg` gates. **They were not
executed in this session:** the host is Linux only (no macOS/Windows runner exists here), and the
Linux run is deferred because the workspace is mid-edit by a concurrent agent (`omega-autosvc` does
not currently compile — §1) and sustained load > 20 kept the resource gate shut. `cargo check`
(compile) was executed and is in §1; `cargo test` (run) was not.

| Crate | total tests | on Linux | on macOS | on Windows | platform-gated |
|---|---|---|---|---|---|
| omega-installer | 23 | 23 | 22 | 21 | 1× `cfg(target_os="linux")`; 1× `cfg(not(windows))` (runs on lin+mac) |
| omega-fslock | 14 (11 src + 3 integration) | 14 | 14 | 10 | 4 src + 3 integration `cfg(unix)` |
| omega-fsx | 7 | 6 | 6 | 3 | 4× `cfg(unix)`, 1× `cfg(windows)` |
| omega-cmd-setup | 5 | 5 | 5 | 5 | none |
| omega-autosvc | 485 (400 src + 85 integration) | 485 | 485 | 485 compile, **≥2 fail on Windows (D12)** | 3 src mode-assertion gates (unix) |
| omega-settings (platform.rs) | 4 | 2 | 2 | 2 | 2× `cfg(all(test,unix))`, 2× `cfg(all(test,windows))` |

Every column is a compiled-count from cfg gating. The Windows column's "≥2 fail" is the D12 finding:
the `config show` golden tests are ungated and embed Unix paths, so the suite as written cannot go
green on a Windows host. No macOS or Windows host exists here to confirm any of this by execution —
that is the single biggest gap in this verification (§6).

---

## 6. What this host cannot verify (stated, not glossed)

- **Runtime behaviour on macOS/Windows** — every launchd/SCM/schtasks claim above is source +
  platform-docs reasoning, not execution. D1/D2/D5 carry "verify on real Windows" notes; macOS's
  `/var/log` log writes for a `UserName=` daemon rely on launchd (root) opening the log files before
  the privilege drop — believed correct, unverified here.
- **Linking** — `cargo check` is metadata-only. A real Windows build additionally needs the
  `windows_x86_64_msvc`/`gnu` import libs (present in the registry cache: 0.52.6 for both) and a
  linker for the gnu target (not installed here; the msvc target needs no cross-linker for `check`).
- **The macOS/Windows test execution** counted in §5 is static.

## 7. Gate change made (`verify-port.sh` step 6)

Step 6 previously only checked that the targets were *installed* — it would have passed on a tree
whose Windows code had not compiled in months. It now, per installed target
(`x86_64-pc-windows-msvc`, `x86_64-pc-windows-gnu` added, `x86_64-apple-darwin`,
`aarch64-apple-darwin`): runs `cargo check -p <crate> --offline --target <target> --jobs 1` for the
five platform-sensitive crates, PASS/FAIL per cell, FAIL exits the gate. A missing target stays a
non-blocking NOTE with the `rustup target add` command. The checks run through
`rustup run <active-toolchain> cargo` when rustup is present, because that is the installation that
owns the per-target std libs (the host distro cargo sees only its own host target — the exact
trap that made the old step 6 misleading on this machine). **And `RUSTC` is pinned to
`rustup which --toolchain <tc> rustc`**, because `rustup run` alone leaves cargo resolving a bare
`rustc` from PATH — on this host that is Arch's `/usr/bin/rustc` (host-only sysroot), so without the
pin every cross cell false-FAILs with E0463 even though the target is installed (the trap detailed
in the header caveat; fixing it is what turned the matrix from "all cross cells fail" to "host cells
pass, cross cells pass once pinned"). `TMPDIR=<workspace>/rust/target/tmpx` is set for the
cross-checks. `sh -n` clean; toolchain + RUSTC resolution verified (`stable-x86_64-unknown-linux-gnu`
→ rustc 1.94.0).

## 8. Recommended order of repair (not executed — module bodies are off-limits for this audit)

1. **D2** — wrap the recovery task's action in the existing `sync_wrapper` pattern (a
   `omega-recover.cmd` setting HOME/USERPROFILE/XDG_CONFIG_HOME, or a task principal of the
   operator via `/ru`+`/rp`); cheapest high-severity fix, the pattern is already in the file.
2. **D1 + D5 + A1** — one contract change plus one implementation: either implement the SCM service
   protocol in `omega-cmd-auto-services` on Windows (a `cfg(windows)` body calling
   `StartServiceCtrlDispatcher`, mapping control codes to `SHUTDOWN_REQUESTED`), or document
   Windows as "scheduled-task-hosted daemon" and re-point the plan at tasks; both D1 and D5 and the
   §5-account question resolve together. INSTALLER-CONTRACT.md §5/§8 must move with the code.
3. **D3** — one-line fix: `chatbox_config_path` Windows branch should take the app-data base
   (`omega_settings::paths::app_data()` or the `home` the caller resolved through it) and append
   `xyz.chatboxapp.ce`; add the inventory-driven test D13 asks for so it cannot regress.
4. **D4** — set `logging.output` to a file under the state dir in the Windows plan (or add the log
   row to §9's table with the journald/launchd/none mapping and accept it deliberately).
5. **D6, D7, D8, D10, D11** — small, independent; D6 wants an explicit refusal or a scoped form,
   D7 wants `OnFailure=<unit_name>-config-recovery.service`, D8 wants the sync bootout, D10 wants a
   `cfg(windows)` branch or refusal, D11 wants a platform guard in `omega-cmd-setup::main`.
6. **D12, D13, D16** — test-side: gate or platformise the goldens; add the cross-plan invariant
   test contract §10 already requires; drop the Linux-plan test's `cfg(target_os)` in favour of
   calling `linux_install_plan` directly.
7. **D14, D15** — delete or wire `platform.rs` and the dead `goose_config_dir` field; accept D15
   with a doc note or source Windows randomness from `BCryptGenRandom`.