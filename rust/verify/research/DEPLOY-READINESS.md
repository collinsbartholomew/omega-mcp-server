# DEPLOY-READINESS — the install path, gated end to end

**Date:** 2026-12-16 · **Model:** stepfun-ai/step-5-preview · **Method:** read and grep only.
No cargo build, no service mutation: no stop, start, restart, enable, disable or install was run.
Live-service observation was `systemctl status` / `is-active` / `show` and file reads only.
This is the gate `AGENTS.md` rule 57 names ("the `DEPLOY-READINESS.md` gate that names every
blocker before any swap"). The operator's standing instruction for this pass: **"dont touch the
current service, just work."**

> **Re-check note (2026-12-16 ~11:55, doc-truth audit):** the rule numbers moved
> after this document was written — the operator-instructions rule is now
> **57** (it was the duplicate "55"), and the workspace holds rules 1-58 with
> every number unique. The G4 test counts in this document (1,198 total,
> omega-settings 64) were measured at 11:37; at 11:43 the tree held 1,242 /
> 83 — the fleet is adding tests live, so treat every count here as
> measurement-time-bound and re-run `grep -rho '#\[test\]' crates --include=*.rs | wc -l`
> before relying on it. Everything else in this document was re-checked and
> stands (see `rust/verify/audit/DOC-TRUTH-AUDIT.md`).

Sources read first, so the sequence below matches what exists: `omega/docs/RELEASE-PLAYBOOK.md`,
`rust/INSTALLER-CONTRACT.md`, the `omega/Makefile` `install`/`deploy` targets, `rust/verify-port.sh`,
`rust/parity-check.sh`, `AGENTS.md` rules 1–58 (as renumbered 2026-12-16), and the `omega-installer` plan code
(`rust/crates/omega-installer/src/lib.rs`) with its dispatch (`rust/crates/omega-autosvc/src/installcmd.rs`).

---

## 0. Verified live state (read-only, 2026-12-16 ~11:25 WAT)

These facts frame everything below; each was checked without mutating anything.

| Fact | Evidence |
|---|---|
| `omega-auto-services.service` is **active (running)**, MainPID 2039673, started 11:04:35, unit enabled from `/etc/systemd/system/omega-auto-services.service` | `systemctl status` / `is-active` |
| **The running daemon is the Rust release build**, not the Go one. `/usr/bin/omega-auto-services` is byte-identical to `rust/target/release/auto-services`: both md5 `cf93ffbbd50b698ee8238d685c2540a0`, both 5,703,440 bytes; the artifact was built 11:04:20, landed in `/usr/bin` 11:04:29, and the unit restarted 11:04:35. Corroborated by log level: the live `WARN` "skipping the session sweep: could not acquire the daemon lock" matches the Rust port's `logger.warn` (`rust/crates/omega-autosvc/src/cli.rs:365`); Go logs that same message at Error (`omega/internal/autosvc/cli.go:549`). The Go builds live on at `omega/bin/auto-services` (16 MB, md5 `4160b44c…`) | `md5sum`, `stat`, source grep |
| The live unit file already matches the contract's `SERVICE_UNIT` shape: identity block (`User=omega`, `Group=omega`, `Environment=HOME=`, `Environment=XDG_CONFIG_HOME=`), `ProtectSystem=full`, `OnFailure=omega-auto-services-config-recovery.service`, `ReadWritePaths` naming only the tool's own state and config, no client config dir | `/etc/systemd/system/omega-auto-services.service` vs `INSTALLER-CONTRACT.md` §6 |
| `omega-auto-services-sync.service` is **failed** (exit 1 at 11:22:42, triggered by the timer; provider model-list HTTP 503 `maintenance_mode`); the timer is active/waiting | `systemctl status` |
| `omega-auto-services-config-recovery.service` loaded, inactive/dead — correct, it is `OnFailure=`-triggered only | `systemctl list-units` |
| The **old** `omega-config-recovery.service` (pre-contract name) is **failed with start-limit-hit** (08:00:16, exit 2) — the OnFailure recovery chain demonstrably ran this morning and failed | `systemctl status` |
| Host manager caps every stop at **8 s**: `/etc/systemd/system.conf.d/boot.conf:3` sets `DefaultTimeoutStopSec=8s`; the unit carries no `TimeoutStopSec`, so `systemctl show omega-auto-services.service -p TimeoutStopUSec` → `8s` | file read + `systemctl show` |
| The bridge serves `127.0.0.1:8091`, `/healthz` → `{"status":"ok","models":34}`; default port 8091 in `omega-settings/src/defaults.rs:226` | read-only probe |
| Live settings carry exactly **4 provider families**: NVIDIA, TOKENHARBOR, HMS, COARENA (`/home/omega/.config/omega/settings.json`) | read-only |
| Four `crush.db` files on this host are 306 MB / 1.0 GB / 2.1 GB / 959 MB — all above `media_fix.max_db_bytes` (256 MB), so the sweep skips them today; the multi-gigabyte sweep case is nonetheless the recorded stop-timeout scenario (§2, step 9) | live journal lines in `systemctl status` |
| This shell (and therefore any agent session) exports `XDG_CONFIG_HOME=/home/omega/.config` and `XDG_STATE_HOME=/home/omega/.local/state` — the exact condition that made HOME-only isolation fail (§1, cold start) | `printenv` |

Because the live daemon is already the Rust build, this document governs (a) the **next** swap and
(b) any **fresh** install. Nothing here authorises touching the running unit before every gate in
Section 1 is green and every blocker in Section 3 is cleared (rules 34, 57).

---

## Section 1 — the gate

Every item that must be true before the install runs, the command that proves it, and its expected
output. Order follows `rust/verify-port.sh` (cheapest failure first). Items marked **OPEN** were not
runnable in this pass (no cargo allowed) or have no proof on record yet.

### G1 — Formatting

```
cd rust && cargo fmt --all -- --check
```

**Expected:** exit 0, no diff output. Last recorded green: `verify/audit/PROJECT-DEFECT-AUDIT.md`
(2026-12-13, "exit 0, clean") and `omega/docs/IMPLEMENTATION-LOG.md` (2026-12-11, "fmt clean").
**Status:** re-run required; not executed in this pass.

### G2 — Lints at zero

```
cd rust && cargo clippy --workspace --all-targets --offline
```

**Expected:** exit 0 with **zero** warnings — "at zero" is the gate's name in `verify-port.sh`
("Lints at zero"), not "exit 0 with warnings tolerated". Last recorded zero: 2026-12-11
("build/clippy zero warnings"). The workspace tree has moved since (test counts changed in
`omega-autosvc`, `omega-settings`, `omega-database` per §G4), so this must be re-run.
**Status: OPEN.** (Current rust-analyzer diagnostics show four candidate warnings in
`omega-autosvc` — unused import, two dead-code fields, one unused variable — but the cited lines no
longer match the current sources, so they are likely stale. Only a clippy run settles it.)

### G3 — It builds

```
cd rust && cargo build --workspace --offline
```

**Expected:** exit 0. Supporting evidence without a run: the debug tree was built 2026-12-16 10:59
and the release artifact 11:04 (`target/debug/auto-services`, `target/release/auto-services` both
present; the latter is what `/usr/bin` runs). **Status:** effectively proven today by the artifacts;
the fresh gate run is still owed.

### G4 — The per-crate suites pass

```
cd rust && cargo test --workspace --offline        # the whole suite, hermetic (rule 26)
```

**Expected:** every test passes. The suite is **1,198 top-level `#[test]` functions** measured by
grep today (same measurement method `COVERAGE-REPORT.md` uses); the 2026-12-15 report recorded
1,163 and "the workspace builds and its tests pass". Per-crate counts (grep, 2026-12-16):

| crate | tests | crate | tests | crate | tests |
|---|---:|---|---:|---|---:|
| omega-autosvc | 400 | omega-quality | 14 | omega-setup | 5 |
| omega-bridge | 161 | omega-cmd-worker | 13 | omega-metrics | 5 |
| omega-settings | 64 | omega-fslock | 11 | omega-cmd-setup | 5 |
| omega-mcp | 61 | omega-jobs | 10 | omega-cmd-auto-services | 4 |
| omega-updater | 52 | omega-circuit | 10 | omega-cmd-api | 4 |
| omega-production | 50 | omega-cmd-release-manifest | 8 | omega-version | 3 |
| omega-feed | 37 | omega-runtime | 7 | omega-storage | 3 |
| omega-auth | 33 | omega-health | 7 | omega-providers-adapters | **0** |
| omega-memory | 26 | omega-fsx | 7 | omega-cmd-updater | **0** |
| omega-providers-registry | 24 | omega-continuity | 7 | omega-cmd-packager | **0** |
| omega-database | 24 | omega-config | 7 | | |
| omega-installer | 23 | omega-mcp-feedclient | 6 | | |
| omega-cmd-verify-endpoints | 22 | | | | |
| omega-provider-nvidia | 20 | | | | |
| omega-logging | 19 | | | | |
| omega-packaging | 16 | | | | |
| omega-middleware | 15 | | | | |
| omega-cmd-media-mcp | 15 | | | | |

Three crates carry zero tests (`omega-providers-adapters`, `omega-cmd-updater`,
`omega-cmd-packager`); the install-path crates that matter are `omega-installer` (23),
`omega-autosvc` (400), `omega-settings` (64), `omega-bridge` (161). **Status: OPEN** (cargo not
runnable in this pass); the daemon-closure suites are the ones the swap depends on.

### G5 — Contract documents present

```
cd rust && test -f BRIDGE-CONTRACT.md && test -f INSTALLER-CONTRACT.md && echo present
```

**Expected:** `present`. **Status: GREEN** — both verified on disk (`BRIDGE-CONTRACT.md` 7,764 B,
`INSTALLER-CONTRACT.md` 10,207 B). Every invariant in them is asserted by a suite test
(`verify-port.sh` gate 5), so G4 is the contract's enforcement.

### G6 — The harness surfaces answer

All four must run against the binary being installed (`target/release/auto-services`):

1. **`version`** — `./target/release/auto-services version`
   **Expected:** `1.4.0 (<commit>, <build-date>) linux-amd64` — the stamp comes from
   `git describe --tags --abbrev=0` (tag `v1.4.0`, verified) with the `v` stripped
   (`omega-version/build.rs`), and the platform tail is Go's `GOOS-GOARCH` spelling. The commit
   tail differs per build, which is why `parity-check.sh` compares with it stripped.
2. **`install --dry-run`** — `./target/release/auto-services install --dry-run`
   **Expected:** the plan prints and **nothing is written and no command runs** (the privilege
   check is skipped in dry-run, `installcmd.rs:127`, so it works unprivileged). For the system
   scope with the timer (the default, `with_timer: true`), exactly eight steps:
   ```
   - systemd service definition
   - config-recovery unit definition
   - reload systemd
   - enable and start the daemon
   - model-sync service definition
   - model-sync timer definition
   - reload systemd
   - enable and start the sync timer
   [dry-run] systemd service definition
             write /etc/systemd/system/omega-auto-services.service (-rw-r--r--)
   [dry-run] config-recovery unit definition
             write /etc/systemd/system/omega-auto-services-config-recovery.service (-rw-r--r--)
   [dry-run] reload systemd
             run systemctl daemon-reload
   [dry-run] enable and start the daemon
             run systemctl enable --now omega-auto-services.service
   [dry-run] model-sync service definition
             write /etc/systemd/system/omega-auto-services-sync.service (-rw-r--r--)
   [dry-run] model-sync timer definition
             write /etc/systemd/system/omega-auto-services-sync.timer (-rw-r--r--)
   [dry-run] reload systemd
             run systemctl daemon-reload
   [dry-run] enable and start the sync timer
             run systemctl enable --now omega-auto-services-sync.timer
   ```
   (summary lines first, then one `[dry-run]` block per step; modes render in Go's symbolic form —
   `go_file_mode_string`). **Status: GREEN as a harness** (the plan code and its dry-run test
   `a_dry_run_prints_the_plan_without_writing` are in the tree); run it before the swap.
3. **`config show`** — `./target/release/auto-services config show`
   **Expected:** exit 0, the *effective* settings (defaults + file + environment) with secrets
   masked (`configcmd.rs`, test `show_prints_the_effective_settings_with_secrets_masked`).
   **Status: GREEN as a harness**; run it.
4. **`parity-check.sh`** — `GO_BIN=<real Go reference> RUST_BIN=rust/target/release/auto-services ./parity-check.sh`
   **Expected:** `parity harness: version, install plans, config show all match`, exit 0 — or a
   named divergence, each of which must be explained before release.
   **Status: OPEN — the harness default is compromised.** `parity-check.sh:7` defaults
   `GO_BIN=/usr/bin/omega-auto-services`, and that path is now the **deployed Rust binary**
   (md5 match, §0). Run with the default, it compares Rust against Rust and reports a false
   "no divergences". The real Go reference is `omega/bin/auto-services` (16 MB Go build); until
   `GO_BIN` is pointed there (or a fresh Go reference is built), the divergence report is
   meaningless. `verify-port.sh` gate 7 inherits this.

### G7 — Cross-targets are installed (not merely claimed)

```
rustup target list --installed
```

**Expected:** `verify-port.sh` gate 6 requires `x86_64-pc-windows-msvc`, `x86_64-apple-darwin`,
`aarch64-apple-darwin`. **Status: GREEN** — all three verified installed (plus
`x86_64-pc-windows-gnu`, `x86_64-unknown-linux-musl`, `aarch64`-class linux targets, wasm).
The cross-*build* itself is part of the gate only where a target is installed; run it before a
release, not before this swap.

### G8 — A clean cold start (the item that cost three verification cycles)

**What "proven" means, precisely.** The daemon resolves its config base as:
`OMEGA_SETTINGS_FILE` if set, else **`XDG_CONFIG_HOME` if set and non-empty, and only then
`$HOME/.config`**; its state base as `XDG_STATE_HOME` if set, else `$HOME/.local/state`. This
precedence is confirmed and **faithful to Go** (`omega/internal/settings/settings.go:615` and
`DefaultsFor` in `defaults.go`; the Rust port mirrors it in `omega-settings/src/paths.rs:282-290`
and `defaults.rs::defaults_for`). The Rust port's own test comment records the defect verbatim
(`paths.rs:296-300`): *"A cold start that sets only HOME silently keeps the operator's live XDG
base — which is how three verification cycles were lost reasoning that HOME was ignored."*

**Therefore an isolated cold start MUST set all three of `HOME`, `XDG_CONFIG_HOME` AND
`XDG_STATE_HOME` to isolated paths. Setting only `HOME` reads the operator's live config** — on
this host both XDG variables are exported in every session (verified: `XDG_CONFIG_HOME=/home/omega/.config`,
`XDG_STATE_HOME=/home/omega/.local/state`), so a HOME-only override still reads
`/home/omega/.config/omega/settings.json` and writes `/home/omega/.local/state/omega-auto-services`
— the live daemon's config and state. `verify/e2e.py:110-113` drops the XDG variables instead
(the other valid isolation), but the three-variable form below is the mandated one because it
works even when the invoker's environment is unknown.

**The recipe** (write, do not run until the gate is convened):

1. Hash the live tree first: `md5sum ~/.config/omega/settings.json` and a recursive hash of
   `~/.local/state/omega-auto-services` — the before/after comparison is the proof of isolation.
2. Seed an isolated settings file under the isolated `XDG_CONFIG_HOME` with
   `{"bridge":{"enabled":true,"bind":"127.0.0.1","port":<free port>},"autoservices":{"probing_enabled":false}}`
   — the port **must not be 8091**: the live daemon holds it, and a second daemon fails fast on
   the bridge's port (rule 3). `e2e.py` used 18091 for exactly this reason.
3. Run with a clean environment:
   ```
   env -i HOME=/tmp/omega-coldstart/home \
     XDG_CONFIG_HOME=/tmp/omega-coldstart/home/.config \
     XDG_STATE_HOME=/tmp/omega-coldstart/home/.local/state \
     OMEGA_PROBING_ENABLED=false \
     PATH=/usr/local/bin:/usr/bin:/bin \
     /usr/bin/omega-auto-services run
   ```
   `env -i` is the strongest form of the credential strip `e2e.py:114-121` performs by hand:
   the launching shell exports the operator's real `<FAMILY>_AGENT_<n>` keys (and the daemon also
   parses credential lines out of the shell rc files), and without the strip the daemon
   "legitimately serves the operator's real catalogue from the operator's real keys".
4. **Proven = all of:**
   - the daemon starts and binds the isolated bridge port (`/healthz` answers on it);
   - it mints and pins its bridge token in the **isolated** settings file (rule 55's
     `ensure_bridge_token` — first load on an empty config), and creates its state dir **inside**
     the isolated tree;
   - the live `~/.config/omega/settings.json` and `~/.local/state/omega-auto-services` are
     **byte-identical after** (hashes from step 1 unchanged) — this is the check that would have
     caught the three lost cycles;
   - SIGTERM produces a clean exit (the shutdown flag polls every 250 ms,
     `cli.rs::SHUTDOWN_POLL_INTERVAL`);
   - nothing was written under any client config dir (`~/.config/crush` et al.) — the daemon's
     writers are off in this configuration, and the installer must never require them
     (`INSTALLER-CONTRACT.md` §6).

**Status: OPEN — unproven.** No cold-start proof exists on record. What exists is adjacent but
not sufficient: `verify/e2e.py` proves the **bridge surface** against a stub provider (nine
routes, envelopes, auth, bench) — it runs `bridge`, not `run`, so the daemon path (lock, cycle,
sweep, writers) is not exercised; it isolates by dropping XDG rather than pinning all three; and
it has no live-tree-immutability check. The live daemon running since 11:04 proves `run` works
**under the live config** — which is the opposite of a cold start.

### Gate summary

| # | Item | Status |
|---|---|---|
| G1 | `cargo fmt --all -- --check` | owed re-run (last green 2026-12-13) |
| G2 | clippy at zero | **OPEN** |
| G3 | workspace builds | artifacts prove it today (10:59 / 11:04); fresh run owed |
| G4 | suites pass (1,198 tests; installer 23, autosvc 400, bridge 161, settings 64) | **OPEN** |
| G5 | contract documents present | **GREEN** |
| G6 | `version` / `install --dry-run` / `config show` / `parity-check.sh` | harnesses green; **parity OPEN** (`GO_BIN` default is self-referential) |
| G7 | cross-targets installed | **GREEN** |
| G8 | clean cold start (HOME + XDG_CONFIG_HOME + XDG_STATE_HOME) | **OPEN — unproven** |

---

## Section 2 — the exact sequence

One atomic install, rule 3's ordering written literally:
**build → write the `.omega-<name>.new` sibling → `mv` → stop → start.**
Rule 3 (`AGENTS.md`) and `INSTALLER-CONTRACT.md` §3 put the binary write **before** the stop: the
new binary is staged as a `.omega-<name>.new` sibling and renamed into place while the old
process keeps running on its own inode (a rename never hits `ETXTBSY`; this is the `omega/Makefile`
`MKINSTALL`/`install`/`deploy` pattern, and `omega-installer`'s `Plan::apply` stages file writes
the same way). The down window is then one stop+start, target < 5 s (measured ~1–2 s on
2026-12-11; "bridge polled ready after 4 s").

**Units the install creates** (system scope, `/etc/systemd/system`, each 0644):

1. `omega-auto-services.service` — the daemon (`ExecStart=<bin> run`, `Restart=always`,
   `RestartSec=5`, identity block, sandbox, `OnFailure=` pointing at the recovery unit)
2. `omega-auto-services-config-recovery.service` — `ExecStart=<bin> recover`, oneshot, no
   `[Install]`: it fires **only** through the daemon's `OnFailure=`, never enabled on its own
3. `omega-auto-services-sync.service` — `ExecStart=<bin> once`, oneshot (timer requested by
   default; `--no-timer` skips steps 3–4)
4. `omega-auto-services-sync.timer` — `OnBootSec=2min`, `OnUnitActiveSec=30min`, `Persistent=true`

### The ordered commands

**Phase 0 — snapshot (no service impact)**

1. Record the rollback sources and the live state (read-only except the snapshots themselves):
   ```
   systemctl is-active omega-auto-services                      # expect: active
   sudo cp -p /usr/bin/omega-auto-services /usr/bin/.omega-auto-services.prev   # binary rollback
   sudo mkdir -p /root/omega-unit-backup-$(date +%s)
   sudo cp -p /etc/systemd/system/omega-auto-services*.service \
              /etc/systemd/system/omega-auto-services*.timer \
              /root/omega-unit-backup-*/                        # unit rollback
   md5sum /usr/bin/omega-auto-services                          # record the outgoing image
   ```
   *Rollback:* none needed — nothing was touched. `.omega-auto-services.prev` follows the Go
   updater's `<binary>.previous` snapshot convention.

**Phase 1 — build (no service impact)**

2. Build **the affected crates only** — never `--workspace` under the memory constraint
   (rules 37/53; rule 53 also requires a load/memory check before starting it):
   ```
   cd rust && cargo build --release -p omega-cmd-auto-services --offline
   ```
   *Rollback:* none — a failed build touches nothing.

3. Verify the artifact before it goes anywhere near the service path:
   ```
   md5sum target/release/auto-services
   ./target/release/auto-services version        # expect: 1.4.0 (<commit>, <date>) linux-amd64
   ```
   *Rollback:* if the artifact is wrong, stop here; the live binary and unit are untouched.

**Phase 2 — stage and rename the binary (still no service impact; rule 3: written before the stop)**

4. Write the `.omega-<name>.new` sibling beside the final path:
   ```
   sudo cp rust/target/release/auto-services /usr/bin/.omega-auto-services.new
   ```
5. Set the mode:
   ```
   sudo chmod 0755 /usr/bin/.omega-auto-services.new
   ```
   *Rollback for 4–5:* `sudo rm -f /usr/bin/.omega-auto-services.new` — the final path is
   untouched, the running daemon is unaffected.

6. Rename atomically over the final path:
   ```
   sudo mv -f /usr/bin/.omega-auto-services.new /usr/bin/omega-auto-services
   ```
   **Rule satisfied: rule 3** (atomic install; the binary lands before the stop; same-filesystem
   rename, so a reader never sees a half-written file and a crash leaves the previous binary
   intact). The running process keeps executing the old inode — **this step does not disturb the
   service**, which is exactly why rule 3 allows the write before the stop.
   *Rollback:* `sudo mv -f /usr/bin/.omega-auto-services.prev /usr/bin/omega-auto-services`
   (the old image is still on disk from step 1; no restart needed until the next stop).

**Phase 3 — install the units (no restart of the running daemon)**

7. Print the plan first — it writes nothing and runs nothing, and it is the operator's read of
   what step 8 will do:
   ```
   sudo /usr/bin/omega-auto-services install --dry-run
   ```
   Run the **installed** binary (or pass `--bin /usr/bin/omega-auto-services`): `Options::binary_path`
   defaults to the *running executable* (`normalized()` → `current_exe`), and `ExecStart` is
   stamped from it — invoking the installer from the build tree would bake a build-tree path into
   every unit.
   *Rollback:* none — dry-run writes nothing (test: `a_dry_run_prints_the_plan_without_writing`).

8. Install for real:
   ```
   sudo /usr/bin/omega-auto-services install
   ```
   This writes the four unit files above (0644, staged through `.omega-<name>.new` siblings by
   `Plan::apply`), runs `systemctl daemon-reload` (twice — once after the daemon+recovery units so
   `OnFailure=` resolves against a file on disk, once after the sync pair), then
   `systemctl enable --now omega-auto-services.service` and
   `systemctl enable --now omega-auto-services-sync.timer`.

   **`systemctl enable --now` does NOT restart an already-active unit — it enables the unit and
   starts it only if it is not running.** The daemon is active, so after step 8 the running daemon
   is still the old process. The unit swap alone changes nothing that is running.

   **Rules satisfied:** **rule 5** — the identity block is resolved from the installing operator
   (`SUDO_USER` preferred): `User=`, `Group=`, `Environment=HOME=`, `Environment=XDG_CONFIG_HOME=`
   so the daemon never runs as root while managing the operator's files; root is used only by the
   installer to write `/etc/systemd/system` (`needs_root`, with the explicit refusal message
   otherwise). **Rule 2** — the install stops nothing.
   *Rollback:* restore the step-1 unit backups, `sudo systemctl daemon-reload`. The service keeps
   running on the old process throughout; no restart is required to roll the units back.

**Phase 4 — replace the running daemon (the only phase that touches the service)**

9. The explicit restart that actually replaces the running daemon:
   ```
   sudo systemctl restart omega-auto-services.service
   ```
   This is rule 3's **stop → start** pair executed as one command. **Rule 35** forbids ever
   issuing a bare `systemctl stop` — a stop not followed by a start in the same run takes the
   operator's session offline; `restart` makes the pair atomic, and a failed start still leaves
   `Restart=always`/`RestartSec=5` to bring the unit back. **Rule 3**: one restart, window < 5 s.

   **Precondition — the stop timeout.** The unit carries **no `TimeoutStopSec=`**, and this host
   caps every stop at **8 s** (`DefaultTimeoutStopSec=8s`, `/etc/systemd/system.conf.d/boot.conf:3`;
   `systemctl show omega-auto-services.service -p TimeoutStopUSec` → `8s`). A mid-sweep stop needs
   more than that: the Go daemon's graceful path waits for in-flight work, and the recorded case is
   explicit (`omega/docs/IMPLEMENTATION-LOG.md`, Phase 23): a shutdown held by a live stream
   "held the whole **ten-second budget** and the daemon's stop ended only when systemd's timeout
   escalated" — i.e. the stop needed ≥ 10 s and got SIGKILLed at 8. The same shape is recorded in
   rule 57: an install run that "stopped the live service, **timed out on the stop**, and left the
   unit crash-looping while an orphaned process held the port". Mid-sweep over a multi-gigabyte
   `crush.db` (this host has 306 MB–2.1 GB files; the sweep checkpoints between sessions and
   between 2,000-row batches, and its discovery walk alone budgets 10 s — `crushDBWalkBudget`,
   `mediafix.go:496`), the daemon must be given an explicit **`TimeoutStopSec=` of at least 15 s
   (30 s recommended margin) on the unit before step 9**, or the restart must be gated on the sweep
   being idle. Do not restart into the 8 s cap.

   **Lock interaction (rule 3's invariant):** if the restart lands while the periodic sync holds
   the cycle lock, the new daemon binds the bridge **before** acquiring the lock and waits for it
   (up to 5 min, `ONCE_LOCK_WAIT`), so the bridge keeps serving through the wait instead of
   crash-looping every 5 s with the port down in each window; a second daemon still fails fast on
   the bridge's port.

   *Rollback (the new daemon fails to answer or crash-loops):*
   ```
   sudo mv -f /usr/bin/.omega-auto-services.prev /usr/bin/omega-auto-services
   sudo systemctl restart omega-auto-services.service     # single short restart — rule 35
   ```
   If only the units changed in step 8, also restore the unit backups + `daemon-reload`. If the
   daemon was force-killed mid-write, `OnFailure=omega-auto-services-config-recovery.service`
   reverts the managed client configs to their backups (that chain is itself unproven on this
   host — blocker B7).

**Phase 5 — readiness and proof (read-only)**

10. Poll readiness once a second (the `omega/Makefile` `deploy` pattern; the bridge binds before
    it builds its catalog, so the window is the process's own lifetime — last deploy was ready
    after 4 s):
    ```
    for i in $(seq 1 20); do
      curl -fsS --max-time 2 -o /dev/null http://127.0.0.1:8091/healthz && break
      sleep 1
    done
    ```
11. Prove the swap:
    ```
    systemctl is-active omega-auto-services                      # expect: active
    md5sum /usr/bin/omega-auto-services                          # expect: the step-3 artifact md5
    /usr/bin/omega-auto-services version
    /usr/bin/omega-auto-services config show                     # exits 0, loads the live config
    ```
12. Sync-unit check (`RELEASE-PLAYBOOK.md` post-release verification §4):
    ```
    systemctl start omega-auto-services-sync.service
    systemctl show omega-auto-services-sync.service -p Result -p ActiveState
    # expect: Result=success, SubState=dead
    ```
    **This check currently fails on this host** — the sync unit exited 1 at 11:22:42 on provider
    HTTP 503s (blocker B6). It is part of the sequence because the playbook requires it, and it
    must not be skipped or softened.

### Step count

**12 numbered steps in 5 phases; exactly one step (9) touches the running daemon**, one command,
one stop+start pair, window < 5 s (rule 3), ready in ~4 s on the last recorded deploy.

---

## Section 3 — the blockers

Every reason the install must not run yet, with the evidence. None of these is softened by the
operator's speed instruction (rule 57: an instruction is not a licence to leave the running
service in a worse state; rule 34: the live service is replaced only when the work is proven).

**B1 — The `$HOME`/XDG precedence: now understood, NOT a defect (mandatory item, resolved).**
The daemon reads `XDG_CONFIG_HOME` if set and only then `HOME` — confirmed faithful to Go
(`settings.go:615`, `DefaultsFor`) and mirrored in the port (`paths.rs:282-290`). It is listed as
a blocker *item* because it was the root cause of three lost verification cycles
(`paths.rs:296-300` records exactly this: a cold start that sets only HOME silently keeps the
operator's live XDG base). It is not a code defect; it is converted into gate requirement **G8**
(set `HOME` + `XDG_CONFIG_HOME` + `XDG_STATE_HOME`; prove the live tree byte-identical after).

**B2 — The cold start is still unproven (mandatory item). OPEN.**
No isolated cold-start proof exists (G8 above). The adjacent evidence is insufficient: `e2e.py`
covers the `bridge` surface only (not `run`'s lock/cycle/sweep/writer path), drops rather than
pins the XDG variables, and has no live-tree-immutability check. The live daemon (up since 11:04,
34 models served) proves `run` under the *live* config — the opposite of a cold start. Until G8
passes with the three-variable isolation and the before/after hashes, an install run has no proof
that a first-boot daemon cannot touch the operator's live tree.

**B3 — 13 recovery classes have no verbs (mandatory item). OPEN.**
The failure registry declares 14 classes; **only `CONFIG-CORRUPT` carries a verb**
(`omega-autosvc/src/recovery/registry.rs:93-96` — `has_verb` matches `ConfigCorrupt` only), and
the runner hardcodes it (`runner.rs:78-81`, single inlined `is_whole` detection). The remaining
13 — `STALE-BACKUP`, `PLUGIN-MCP-BROKEN`, `PARTIAL-WRITE`, `LOCK-HELD`, `PROVIDER-ENDPOINT-DEAD`,
`ENV-CONFIG-INVALID`, `PROVIDER-QUOTA-EXHAUSTED`, `PATH-RELOCATED`, `CREDENTIAL-INVALID`,
`TRUST-APPROVAL-LOSS`, `SESSION-DB-CORRUPT`, `STATE-LOSS`, `SCHEMA-DRIFT` — are a
**research-only design** (`verify/research/RECOVERY-REMAINING-CLASSES.md`, 2026-12-16: "No code
changed, no cargo run"). The `OnFailure` recovery unit runs `recover` (wired at `cli.rs:644`),
which reverts managed client configs — but the class-by-class repair surface the registry promises
is 1 of 14 implemented. Installing now ships a recovery story the corpus documents but the binary
does not deliver.

**B4 — 96 provider families researched and shipped nowhere (mandatory item). OPEN.**
The inventory (`rust/configs/providers.100.md`, verified 2026-12-13 against first-party docs and
live probes) carries **100 families**; `omega-settings/src/defaults.rs` ships **4**
(NVIDIA, TOKENHARBOR, HMS, COARENA — `default_families()`, lines 237/259/282/307); the live
host's settings carry exactly those 4. **96 researched families exist in
`rust/docs/providers/` (100 folders) and nowhere else** — not in defaults, not in the live config,
not in any shipped writer path. Rule 8 makes families settings entries (so each is
`providers add`-able, not a code change), but the research→ship gap is 96 families wide and the
operator's instruction set names it: the corpus exists to serve the operator, and 96 of 100
catalogued families are not reachable from the tool today.

**B5 — The parity harness's reference is self-referential. OPEN.**
`parity-check.sh:7` defaults `GO_BIN=/usr/bin/omega-auto-services`; that path is now the deployed
**Rust** release binary (md5 `cf93ffbb…` identical to `rust/target/release/auto-services`, §0).
Run with defaults, `version`, the install plans and `config show` are compared Rust-vs-Rust and
report a false "no divergences" — `verify-port.sh` gate 7's divergence report, which "must be read
before a release", is currently meaningless. Fix: point `GO_BIN` at a real Go reference
(`omega/bin/auto-services`, md5 `4160b44c…`, or a fresh `make build`) for every gate run until the
Rust binary is the only thing in `/usr/bin` — and then record that the comparison no longer has a
Go side at all.

**B6 — The live sync unit is failing; the playbook's post-release check does not pass. OPEN.**
`omega-auto-services-sync.service` exited 1 at 11:22:42 today (timer-triggered; provider model
lists answering HTTP 503 `maintenance_mode`, e.g. coarena2/coarena3). `RELEASE-PLAYBOOK.md`
post-release verification §4 requires `Result=success` from the sync unit. Whatever the upstream
cause, the sequence's step 12 cannot pass on this host today, and a deploy whose own verification
step fails is a deploy that has not proven itself (rule 29: nothing is pushed that was not
verified running).

**B7 — The recovery chain has never been proven on this host, and its old form demonstrably
breaks. OPEN.**
The pre-contract `omega-config-recovery.service` hit **start-limit-hit at 08:00:16 today**
(exit 2 — a usage error from the `recover` verb against whatever binary was in place that
morning); the contract-shaped `omega-auto-services-config-recovery.service` exists and the Rust
CLI wires `recover` (`cli.rs:644`), but it has **never fired**: no daemon failure since the
contract units landed. The `OnFailure=` chain — the mechanism that reverts client configs after a
force-killed daemon — is therefore untested end-to-end on this host, and the sequence's step-9
rollback leans on it. It must be exercised in isolation (a deliberately failed daemon under the
isolated cold-start tree, never on the live service) before the gate is green.

**B8 — The unit has no `TimeoutStopSec`, and the host's 8 s cap is below the stop budget a
mid-sweep restart needs. OPEN.**
`/etc/systemd/system.conf.d/boot.conf:3` sets `DefaultTimeoutStopSec=8s` host-wide; the unit
inherits it (`TimeoutStopUSec=8s`, verified). The recorded evidence is that a stop landing on
in-flight work needs more: Phase 23's "held the whole ten-second budget … ended only when
systemd's timeout escalated" (`IMPLEMENTATION-LOG.md:708-712`) and rule 57's install run that
"timed out on the stop, and left the unit crash-looping while an orphaned process held the port".
Mid-sweep over the multi-gigabyte `crush.db` files this host carries (306 MB–2.1 GB), the graceful
path (bridge drain — 2 s post-Phase-23 fix, but the sweep's own session/batch checkpoints and the
10 s discovery-walk budget sit on top) can exceed 8 s. **Before step 9, the unit must carry an
explicit `TimeoutStopSec=` (≥ 15 s, 30 s recommended) or the restart must be gated on a verified
idle sweep.** Restarting into the 8 s cap re-arms the exact failure rule 57 exists for.

**Blocker count: 8 items — 7 hard blockers (B2–B8) plus B1, which is resolved as an understood
mechanism and converted into gate G8.** The install must not run while any of B2–B8 stands.

---

## Section 4 — the fast path

If the blockers clear, the gate runs as follows.

**Runs in parallel (no build dependency, seconds each):** G1 `cargo fmt --all -- --check`,
the G5 contract-document check, the G7 `rustup target list --installed` check, the step-1 state
snapshot, and the read-only halves of G6 (`version`, `install --dry-run`, `config show` against
the already-built artifact). Rule 53's load/memory check precedes all of them.

**Runs serially (build-bound; one rustc chain at a time).** Cargo serialises builds on a shared
target directory, and rules 37/53 cap memory, so parallel cargo invocations buy nothing here —
they only contend on the package lock. Order (cheapest first, per `verify-port.sh`):

1. `cargo clippy --workspace --all-targets --offline` (G2) — zero warnings.
2. `cargo test --workspace --offline` (G4) — the 1,198-test suite; or, when only the daemon moved,
   the affected-crate closure: `cargo test -p omega-cmd-auto-services -p omega-autosvc
   -p omega-bridge -p omega-settings -p omega-installer --offline` (~1,160 of the tests).
3. `cargo build --release -p omega-cmd-auto-services --offline` (sequence step 2) — **affected
   crates only, never `--workspace`** under the memory constraint; the other four cmd binaries and
   the verify/packager/manifest tools are not rebuilt.
4. The cold start (G8) — after the release artifact exists, in the isolated three-variable tree.
5. `parity-check.sh` with `GO_BIN` pointed at the real Go reference (B5 fixed).

**Minimum wall-clock** (estimates from the recorded build/deploy behaviour — cargo was not run in
this pass; the tree is demonstrably warm: debug artifacts 10:59, release artifact 11:04 today):

| Phase | Estimate |
|---|---|
| Parallel non-build gates + snapshot | ~5 s |
| Clippy, affected closure (warm check profile) | ~2–3 min |
| Tests, affected closure (warm dev profile, ~1.1k tests) | ~2–4 min |
| Release build, affected crates (warm, mostly relink) | ~1–2 min |
| Cold start proof (G8) | ~30 s |
| Sequence steps 4–6 (stage + chmod + mv) | ~1–2 s |
| Sequence steps 7–9 (dry-run + install + **one** restart) | ~3–5 s (down window < 5 s, rule 3; measured 1–2 s) |
| Sequence steps 10–12 (readiness poll + proofs + sync check) | ~10 s (ready after ~4 s on the last deploy) |

**Minimum wall-clock for the whole sequence: ≈ 6–9 minutes**, floor ≈ 5 minutes on a fully warm
tree where only link-level work remains. The service is down for **one short restart, < 5 s**
(rule 3), ready in ~4 s, and the single restart satisfies rule 35 (stop+start in one command) and
rule 2 (no other stop anywhere in the sequence).

---

## Report summary

- **Gate items:** 8 (G1–G8). Green now: G5 (contracts present), G7 (cross-targets installed).
  Owed re-runs: G1, G3. **Open: G2 (clippy at zero), G4 (suites), G6's parity leg
  (`GO_BIN` self-referential), G8 (cold start unproven).**
- **Sequence step count:** 12 steps in 5 phases; exactly one touches the running daemon (the
  explicit `systemctl restart`, with the `TimeoutStopSec` precondition); units created: 4
  (`omega-auto-services.service`, `-config-recovery.service`, `-sync.service`, `-sync.timer`);
  every step has a named rollback.
- **Blocker count:** 8 (7 hard: cold start, 13 verbless recovery classes, 96 unshipped provider
  families, self-referential parity reference, failing sync unit, unproven recovery chain,
  missing `TimeoutStopSec`; plus the understood-not-defect XDG precedence converted into gate G8).
- **Minimum wall-clock:** ≈ 6–9 min for the whole sequence (floor ≈ 5 min warm), with a single
  restart and a < 5 s down window.