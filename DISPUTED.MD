# DISPUTED.MD — the adversarial audit ledger

**Purpose:** the standing, continuously-running critique of this entire project.
Every implementation here is presumed flawed until evidence says otherwise. The
ledger is append-friendly and expandable without limit: new findings, new
disputes, and revised verdicts are added at any time, and the protocol itself
is revised when a better path appears (recorded in the file's change log at
the bottom).

**Origin:** operator instruction of 2026-12-16 (opencode session
`ses_d824627c8ffe76SSRL202Cq3EV`, prompt at record seq 4644): a continuous
analysis of the entire project for issues and improvements, reported to this
file; agents report completion and describe what they fixed and how; the
critic says what is wrong, why, and what to do next; tests must gate every
claim so nothing passes as perfect without proof.

**Standing orders of the critic (non-negotiable):**

1. **The default verdict on any completion claim is REJECT.** Compliance is
   reasoned toward, never granted: a claim closes only when it is the perfect
   path personified against all odds — the hardest reading of the evidence
   finds nothing left to object to. "Tests pass" is the floor, not the proof.
2. **Every claim carries executable evidence.** A command with its observed
   output, a `file:line` citation, or a test that fails without the fix and
   passes with it. "It should work", "this looks correct", and doc claims
   without a mechanism behind them are not evidence (AGENTS.md rules 24, 28).
3. **Every closure cites a test that must pass.** No entry closes on prose.
   Where the test does not exist yet, writing it is part of the fix (rule 28:
   the fix ships with the test that would have caught the defect).
4. **Nothing here is deployed, restarted, or swapped.** The operator's order
   of 2026-12-16 seq 4251 stands: *"for now dont deploy"*. Source fixes and
   tests only; deployment waits for the operator's word (rules 34/35).
5. **Resource caps are always on.** No gate run, build, probe or sweep starts
   while the host is under heavy load (rule 53). Load and memory are checked
   before and during any heavy command; a heavy command that pushes the host
   over the line is stopped.
6. **Collision avoidance is mandatory.** The operator's agent fleet works this
   tree concurrently (rule 31). Every entry names its lane; an agent never
   edits a file another active lane owns; exact-match edits and re-reads
   before every write.
7. **Docs are judged against code, code against rules.** A document claiming a
   mechanism the code lacks is a defect (rule 24); code violating an AGENTS.md
   rule is wrong even if its tests pass (preamble of AGENTS.md).

---

## How to interact with the critic (read this first)

This section is the operating manual for the orchestrator and for every agent
that touches the ledger. It is written so a reader who has never seen this
project can run the process correctly.

### The roles

| Role | Who | Duty |
|---|---|---|
| **Critic** | the session that owns this file | Audits, files findings, judges every closure claim, revises verdicts, keeps the verification log true. Never rubber-stamps. |
| **Orchestrator** | the operator's dispatcher | Routes entries to agents, keeps lanes non-overlapping, escalates disputes the critic cannot settle alone. |
| **Implementer agents** | the fleet (rule 29 roster) | Pick up entries, fix them in their lane, and record *what was done, how, and the evidence* in the entry's Fix Log. |
| **Operator** | the human | Rules on disputes with real tradeoffs (X-entries), lifts or holds the no-deploy order, adds standing instructions. |

### Life of a ledger entry

```
OPEN ──claim──> CLAIMED ──work──> IN-PROGRESS ──fix recorded──> FIX-PROPOSED
  ^                                                                     │
  │                                                        critic re-runs the named
  │                                                                     │ test + reads the diff
  └──────────────── REJECTED <────────────────────────── UNDER-VERIFICATION
                                                                   │ evidence survives
                                                                   v
                                                                CLOSED ──(new evidence)──> REOPENED
```

A separate status, **WATCH**, is for conditions that are real but not defects
(provider-side saturation, upstream outages): no fix exists in this repo; the
critic re-checks and records the state until it clears.

### What an implementer must write to claim an entry done

Append to the entry's **Fix Log**, in this exact shape — all five fields, no
exceptions:

```
[2026-12-16 HH:MM WAT] agent=<name> lane=<crates/files touched>
WHAT:  <the defect as found, in one sentence>
HOW:   <the change: files, functions, the reasoning that chose this fix over alternatives>
PROOF: <command(s) run + the observed output that proves it, or the test that
       fails before and passes after>
RULES: <which AGENTS.md rules the fix satisfies or corrects>
```

Then set status `FIX-PROPOSED`. The entry does not move until the critic has
verified it. An entry marked done without a Fix Log entry is REJECTED on
sight — the process treats an unrecorded fix as no fix.

### What the critic does on every claim

1. Re-reads the touched files at their current state (the tree moves; rule 31).
2. Re-runs the entry's named verification command/test, hermetically.
3. Reads the diff against the rules: does it fix the root cause or the symptom;
   does it hold on all three desktop platforms (rule 7); does it hardcode what
   must stay data (rules 8/39); does it ship end-to-end — CLI, settings,
   writers, tests, docs (rule 10).
4. Checks the blast radius: callers, other surfaces sharing the code path,
   tests that encoded the old behavior.
5. Writes the verdict in the entry's **Critic verdict** field: `CLOSED`,
   `REJECTED (reason)`, or `REOPENED (new evidence)`, with its own evidence.

### Evidence rules

- Commands are quoted exactly as run, with their output (truncated only where
  noted). A result the critic did not observe this session is marked
  *inherited* with its source (session record seq, log file, commit).
- `file:line` citations name the tree state they were read against (HEAD or
  dirty marker), because the tree is concurrently edited.
- Live-system observations name the timestamp and the process identity
  (PID/binary mtime), because a deployed binary drifts from the tree silently.

### Test rules

- Every OPEN entry names the **verification** that must pass to close it: a
  `cargo test` target, a gate script, or a live check with its exact command.
- A fix that breaks any other test does not close; the suite is whole or the
  entry is rejected (rule 27: both compile targets and the other GOOS values
  build on every commit).
- The critic may add entries for tests that are missing where a rule demands
  them (rule 28). A missing test for a fixed defect is itself a finding.

### Expanding and changing this file

- **New findings** append to the Ledger with the next `D-###` id; ids are
  never reused, even after REOPENED/CLOSED.
- **New design questions** append to the Disputes section as `X-###`. A
  dispute moves to the operator only when the tradeoffs are genuinely the
  operator's; the critic states a leaning and the decision test either way.
- **The protocol above may be rewritten** whenever a better path appears —
  questions and rules in this file change to fit the correct path, never to
  fit convenience. Every protocol change is recorded in the Change Log with
  its reason.
- **Entries are never deleted.** A wrong entry is corrected in place with a
  strikethrough-free note and a new verdict; history is the audit trail
  (rule 22's spirit, applied to this file).

### Entry template

```
### D-### — <title>
- **Status:** OPEN | CLAIMED | IN-PROGRESS | FIX-PROPOSED | UNDER-VERIFICATION | CLOSED | REJECTED | REOPENED | WATCH
- **Severity:** live-blocking | defect | drift | hardening
- **Lane:** <crates/files; who owns it>
- **Finding:** <what is wrong or unproven>
- **Evidence:** <commands + observed output, file:line citations, timestamps>
- **Why it matters:** <rule references, operator impact>
- **Recommended next:** <the critic's recommended action, concretely>
- **Verification (required to close):** <exact test/command that must pass>
- **Fix Log:** <append-only, the five-field shape above>
- **Critic verdict:** <final judgment with its own evidence>
```

---

## Current-state snapshot (the grounding, verified 2026-12-16 ~13:05 WAT)

The critic re-derived this state directly from the live system and the tree;
it does not inherit it on faith.

**Live system**

- Daemon: `/usr/bin/omega-auto-services run`, PID 2184349, binary dated
  Dec 16 11:04 — the build carrying the two-pass `resolve` fix (deployed
  2026-12-16 under the then-standing deploy orders).
- HTTP bridge: LISTEN on `127.0.0.1:8091` (observed via `ss -ltn`).
- MCP: port 8092 **unbound** — no single instance is running; the next client
  to launch `bridge mcp` becomes the instance (and hits D-001).
- Units: installed as system services per rule 1 (not re-checked this turn;
  `systemctl` is blocked in the critic's current permission mode — noted, not
  assumed).

**Host (rule 53 constraint)**

- Load average 31.58 / 38.02 / 40.04 at observation time; ~8 concurrent
  `crush` agent sessions running (the fleet); 2008 MB available of 11835 MB.
- Consequence: the full acceptance gate (`rust/verify-port.sh`) is **not
  started** — it would violate the standing resource-cap instruction. It is
  queued as D-002 with its exact command.

**Tree**

- HEAD `6e18ddc` ("Bring the documentation and the Go tree's surface in line
  with the code"), 115 commits total. The six commits `92a1c7a..6e18ddc`
  landed the port source, contracts, audit corpus, prompt record and doc
  alignment *after* the interrupted session's last look (it saw `4d8b559`).
- Working tree is **not** clean, and it moved under the audit while this file
  was being written (the fleet is active — rule 31):
  - `M rust/crates/omega-autosvc/src/recovery/classify.rs` — a test's mtime
    call simplified to `.set_modified(old)`; also carries four
    `unused_variables` warnings in its tests (lines 278/298/309/324) —
    warnings only, fleet's lane.
  - `M rust/crates/omega-autosvc/src/clients.rs` (13:08), `config.rs`,
    `feedcmd.rs`, and `M rust/crates/omega-feed/src/middleware.rs` — fleet
    in-flight edits observed between 13:05 and 13:11. `clients.rs:2452`
    carries an E0308 (`u64` vs `usize`) but is under active fleet edit, so it
    is left to their lane, not fixed here.
  - `M rust/crates/omega-bridge/src/server.rs` (13:15:57) — the fleet is
    mid-refactor adding `Server::bench_key`; the call sites (1332/1346/1705/
    1763) exist but the method is not yet defined, so omega-bridge does not
    compile right now (E0599 ×3). **This is the fleet's lane — not touched —
    and it blocks `cargo check -p omega-autosvc`, which depends on
    omega-bridge.**
  - `?? rust/crates/omega-autosvc/src/writers/descriptor.rs` (touched 13:05)
    — 1017 lines, untracked, **not wired**: no `mod writers` in
    `omega-autosvc/src/lib.rs`; the directory holds only this file. It is the
    fleet's in-flight SoftwareTarget/writer-unification work (rule 50),
    mid-construction.
  - `M rust/crates/omega-autosvc/src/bridgemcp.rs` — **critic's fix, 13:12**:
    the committed file's test code did not compile (D-009); three mechanical
    fixes applied, rustc-frontend clean, cargo verification pending (D-009).

**Scale (measured this turn)**

- Rust port: 40 crates, 109,059 lines. Go tree: 50,069 lines.
- Research corpus: `rust/docs/providers` = 100 family directories (+README),
  `rust/docs/software` = 42 client directories (+README) — **matching
  AGENTS.md rule 51's claims exactly** (verified by directory count).
- AGENTS.md: 366 lines, well-formed (rules 55/56/57/58 present, renumber
  note intact — the duplicate-rule-55 corruption found in the prior session
  was repaired and is recorded as closed below).

**What the prior session established and this snapshot confirms still stands**

- The rule-13 two-pass `resolve` fix is in the tree
  (`rust/crates/omega-bridge/src/server.rs:1008`, test
  `resolve_accepts_the_served_id_and_the_upstream_provider_id` at line 3027)
  and was live-verified (Crush's `stepfun-ai/step-5-preview` went 404 → 200).
- Bridge-on-by-default + token minting (`ensure_bridge_token`), Crush dir out
  of the installer (`ProtectSystem=full`), SQLite `sqlite_schema` discovery,
  `OnFailure` in `[Unit]` — all deployed at 11:04 and live-verified then.
- Client configs carry the bridge endpoint + models for all six clients
  (Crush/Zed/Hermes 22 models each, Goose 4 families, Codex/Claude/DeepAI/
  Antigravity present), token consistent.

---

## Ledger

### D-001 — `bridge mcp` single instance never serves the launching client's stdio
- **Status:** FIX-PROPOSED (fix implemented 2026-12-16 ~15:40 under the X-001
  ruling — daemon-hosted surface + stdio-serving fallback; rustc-frontend clean
  modulo the known stale-analysis artifacts; authoritative `cargo` run deferred
  by host load, rule 53 — see D-002)
- **Severity:** live-blocking (every MCP-using client that lands as the first
  instance hangs; this is the failure the operator reported at seq 4547)
- **Lane:** `rust/crates/omega-autosvc/src/bridgemcp.rs` — owned by whichever
  agent the orchestrator assigns; the fleet's status-surface work also lives
  in this file (rule 51 names it), so the lane must be split explicitly
  (e.g. critic's fix confined to `serve_mcp`'s stdio arm, fleet keeps the
  status-surface code).
- **Finding:** `bridge mcp` binds `127.0.0.1:8092` (bridgemcp.rs:87, :169).
  The first launcher becomes "the single instance" and `serve_mcp`
  (bridgemcp.rs:2524) runs a **TCP-only accept loop** — the launching process's
  own stdin/stdout is never served. Later launchers hit `AddrInUse` and take
  the `join_instance` path (bridgemcp.rs:2647, stdio↔8092 proxy), which works.
  So the *first* agent to launch the MCP hangs on its very first call; the
  Go reference is a plain stdio MCP server (one per client, no port).
- **Evidence:**
  - Source: `serve_mcp` accepts only `listener.accept()` on TCP and hands
    streams to `serve_connection`; no stdio path exists on the instance arm
    (bridgemcp.rs:2532-2612).
  - Live reproduction (prior session, seq 4608-4620, inherited): launched the
    deployed binary's `bridge mcp`, sent an MCP `initialize` over stdin — it
    logged "starting the single instance", bound 8092, and returned **nothing**
    on stdout.
  - This turn: port 8092 unbound (`ss -ltn`), so the next launcher becomes
    the broken instance. The deployed 11:04 binary carries the same defect.
- **Why it matters:** rule 51 — the central MCP surface must tell the operator
  the truth and recover the agent; an MCP that silently swallows the first
  client's stdio is the opposite. Every client (Crush, Claude, Antigravity)
  launches it as a stdio MCP command. Rule 7: whatever the fix is, it holds on
  Linux/macOS/Windows.
- **Recommended next:** none beyond verification — the X-001 ruling (daemon-hosted)
  is implemented; the remaining step is D-002's gate run when the host load allows.
- **Verification (required to close):** `cargo test -p omega-autosvc --offline`
  compiles and passes. The fix ships two hermetic tests (rule 28):
  `the_launcher_frame_is_answered_with_the_server_identity` (the runtime answers
  the launcher's `initialize` frame with its identity — the behavior D-001 made
  unreachable) and `a_disabled_surface_starts_no_hosted_instance` (the daemon
  guard is idle when MCP is off). The originally-specified binary-level stdio
  test (spawn `bridge mcp`, talk over its stdin) is **rule-26-excluded** (it
  needs a prebuilt `bin/`); the stdio loop instead mirrors the proven
  `serve_connection`/`join_instance` frame loop exactly, and the dispatch tests
  cover the answer logic. Full `rust/verify-port.sh` per D-002.
- **Fix Log:**
  [2026-12-16 ~15:40 WAT] agent=critic (this session) lane=bridgemcp.rs + cli.rs
  WHAT: the single instance served TCP joiners but never the launching client's
  own stdio (D-001); X-001 ruled the topology daemon-hosted.
  HOW: (1) `serve_launcher_stdio(runtime)` — the same read-frame/dispatch/
  write-frame loop `serve_connection` runs, over the process's own
  stdin/stdout; spawned on its own thread in the single-instance arm of
  `run_bridge_mcp_command`, so the launcher is answered beside the TCP accept
  loop. (2) `start_mcp_surface(cfg, logger) -> StartedMcp` + the `StartedMcp`
  guard — the daemon binds 8092 and hosts the surface for its whole life, so
  clients join a long-lived instance instead of one that dies with its launcher;
  a taken port is not fought over (the daemon logs and runs on). (3) `cli.rs`
  starts the surface beside `start_bridge` in `run` mode and stops it after
  `run_daemon`. Mirrors `start_bridge`/`StartedBridge` exactly.
  PROOF: *interim* — rustc-frontend reports 0 errors for bridgemcp.rs/cli.rs
  (the `{unknown}` at 3552 and the `bench_key` E0599s are stale-analysis
  artifacts: `bench_key` is defined at server.rs:1864 in `impl Server`, and the
  tuple destructure at 3552 is the file's own established idiom). *authoritative*
  — `cargo test -p omega-autosvc` pending, deferred under rule 53 (load ~54,
  ~1.1 GB free, from other projects' builds on this host).
  RULES: 7 (cross-platform: TCP loopback + stdio only, no platform code), 28
  (tests shipped), 36 (the daemon bind is the first network touch), 51 (the
  central surface now answers every client); no deploy (standing order).
- **Critic verdict:** *(pending authoritative verification — per standing order
  1, not CLOSED on reasoning or interim evidence alone)*

### D-002 — no green acceptance gate on the current tree; heavy runs blocked by host load
- **Status:** OPEN
- **Severity:** defect (certification debt) — every completion claim made on
  this tree after ~11:00 is uncertified
- **Lane:** none (read-only verification); runs when the critic judges the
  host load acceptable (rule 53).
- **Finding:** the last recorded green gate (prior session, ~11:00, exit 0)
  predates six commits (`92a1c7a..6e18ddc`, including the full port source
  landing) and the current uncommitted WIP (D-003). The gate has also gained
  gate 6 since (cross-target checks for five platform-sensitive crates), so
  the old green says nothing about today's tree. **And the tree is provably
  red, not merely uncertified:** the committed `bridgemcp.rs` test code did
  not compile (D-009, found 13:11), and the fleet's in-flight `server.rs`
  (`bench_key`, 13:15) breaks omega-bridge on top of that. Right now the host
  is at load ~28-31 with ~2 GB available and ~8 fleet sessions running —
  starting a full `clippy + build + test + cross-checks` sweep would violate
  rule 53, and a `cargo check -p omega-autosvc` would fail on the fleet's
  omega-bridge before ever reaching the critic's fix.
- **Evidence:** this turn: `uptime` (load 28.25-31.58 across observations),
  `free -m` (~1950-2008 MB available), `ps` (8+ crush sessions); `git log`
  (HEAD `6e18ddc`); `rust/verify-port.sh` gates 1-7 read this turn; the
  rustc-frontend diagnostics logged in the Verification Log below.
- **Why it matters:** rules 27/33 — the port is judged by its gate; an
  uncertified tree cannot host a "done" claim, and this ledger's own standing
  order 1 defaults every claim to REJECT until proven.
- **Recommended next:** when load drops below the operator's comfort (the
  critic proposes load < 8 and > 6 GB available, revisable), run:
  `cd rust && ./verify-port.sh` (bounded jobs as the script sets), record the
  full output in the Verification Log below, and fix whatever is genuinely
  red before any other entry closes.
- **Verification (required to close):** `rust/verify-port.sh` exits 0 on the
  exact tree under audit, output logged below with timestamp.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(pending)*
  [2026-12-16 ~20:50 WAT, confirmation audit — note, verdict unchanged] The
  gate is still OPEN, and the "provably red" evidence is now concrete and
  compiler-verified: `cargo check -p omega-autosvc --offline --jobs 1` exits
  101 with 31 lib errors (D-011). The green side is also now concrete:
  omega-settings (the 23 E0609s fixed), omega-config, omega-cmd-api and
  omega-autosvc's entire dependency closure all exit 0. The full
  `verify-port.sh` remains barred while host load sits at 37-54 (rule 53),
  but the entry's substance no longer rests on load alone: the tree cannot
  pass the gate until D-011 is fixed.

### D-003 — uncommitted WIP: unwired `writers/descriptor.rs` + a loose classify.rs tweak
- **Status:** OPEN
- **Severity:** drift
- **Lane:** `rust/crates/omega-autosvc` — the fleet's SoftwareTarget lane
  (they own it; this entry exists so the work is tracked, not clobbered).
- **Finding:** two items sit uncommitted: (1) `recovery/classify.rs` — a test
  mtime call simplified (`.set_modified(FileTimes::new().set_modified(old))`
  → `.set_modified(old)`); (2) `writers/descriptor.rs` — 1017 lines of
  new-module code ("the descriptor: everything a writer needs about one
  client", targeting rule 50's writer-unification) with **no `mod writers`
  declaration** in `omega-autosvc/src/lib.rs` and nothing else in the
  directory — dead in the tree as it stands.
- **Evidence:** this turn: `git status --short` (both items), directory
  listing of `writers/` (only `descriptor.rs`), grep for `mod writers` in
  `lib.rs` (no match).
- **Why it matters:** rule 10 (ship end-to-end — a module that is not wired
  is not shipped), rule 31 (concurrent writes clobbered before the rule
  existed; untracked work is the most clobberable), and the ledger's own
  honesty rule: the tree is not clean and must not be described as such.
- **Recommended next:** the fleet's lane owner finishes or lands the module
  with its wiring and tests in one commit, or explicitly parks it; the
  classify.rs tweak rides along. The critic re-checks `git status` after.
- **Verification (required to close):** `git status --short` clean or naming
  only explicitly-parked items; if the module lands, `cargo test -p
  omega-autosvc` green with the module wired.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(pending)*
  [2026-12-16 ~20:50 WAT, confirmation audit — note, verdict unchanged,
  finding superseded in part] The unwired-`descriptor.rs` half of this
  finding no longer describes the tree: `writers/` now holds 30 files
  (13,041 lines), `pub mod writers;` is declared at lib.rs:78, and
  `descriptor.rs` is wired through `writers/mod.rs` — the module is no
  longer dead in the tree. But the replacement state is not green either:
  the whole `writers/` tree fails to compile with 27 of D-011's 31 errors,
  so "the module lands" is still false in the sense that matters (rule 10:
  shipped means it builds and its tests run). The `classify.rs` tweak half
  stands (still uncommitted per `git status`). Status stays OPEN; the entry
  now rides on D-011's fix.

### D-004 — the cross-check gate omits `omega-settings`, the crate with two Windows defects found this session
- **Status:** OPEN
- **Severity:** defect (gate blind spot)
- **Lane:** `rust/verify-port.sh` (gate 6's `CROSS_CRATES` list).
- **Finding:** gate 6 cross-checks five platform-sensitive crates
  (`omega-installer omega-fslock omega-fsx omega-cmd-setup omega-autosvc`)
  against windows-msvc/gnu and both darwin targets. `omega-settings` is not
  among them — yet it carries platform path logic (`APPDATA`/XDG resolution,
  `plan_*` consumers) and the prior session found **two genuine Windows
  compile defects in it** (the `default_goose_providers_dir` `getenv` bug,
  since fixed, and a `decode_software` breakage from the fleet's in-flight
  work). A crate that broke the Windows build once and is not cross-checked
  will break it again silently.
- **Evidence:** this turn: `rust/verify-port.sh` lines ~57-113 read
  (`CROSS_CRATES` quoted above); prior session seq 4312-4474 (the two Windows
  defects and the platform.rs fix).
- **Why it matters:** rule 7 (same feature on every platform) and the gate's
  own stated purpose ("claiming macOS and Windows support without ever
  compiling them is exactly the drift this gate exists to catch").
- **Recommended next:** add `omega-settings` to `CROSS_CRATES` **after** the
  fleet's `decode_software`/SoftwareTarget work lands in `omega-settings`
  (adding it now would fail the gate on their in-flight code — a coordination
  note for the orchestrator, not a reason to skip it). Then the gate proves
  it: the four cross-checks for the new crate must pass.
- **Verification (required to close):** `CROSS_CRATES` includes
  `omega-settings` and gate 6 passes `cross-check omega-settings
  <target>` for all four installed cross targets.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(pending)*

### D-005 — client configs carry 22 of the 34 served models; four hms accounts + tokenharbor pending
- **Status:** WATCH (provider-side condition, not a code defect)
- **Severity:** hardening
- **Lane:** none in this repo; observed at the next sync run.
- **Finding:** the deployed configs were written at 10:39-10:46 carrying the
  Coarena + Nvidia allowlists (22 models); the bridge serves 34. `hms4`
  landed at 10:46 but the configs predate it; `hms1/2/3/5/6` were
  provider-side `Overloaded` during sync and `tokenharbor` had no models due.
  The next sync run must fold the new allowlists into the client configs.
- **Evidence:** inherited from the prior session (seq 3546-3799: config
  contents verified per client; seq 3939: sync exit 1 = NVIDIA/hms overload,
  `hms4-models.rc` written); this turn: bridge still on 8091.
- **Why it matters:** rule 44 (all available providers populated into every
  software's config) — the configs are complete *for the providers that
  probed clean*; completeness must be re-proved after the next sync, not
  assumed.
- **Recommended next:** after the next successful sync, re-read the client
  configs and diff their model lists against the bridge's `/v1/models`
  roster; record the delta (expected: hms4 in, hms1/2/3/5/6 + tokenharbor
  in if their providers recovered).
- **Verification (required to close):** config model lists == bridge roster
  for every provider that probed clean in the latest sync; deltas named.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(pending)*

### D-006 — `nvidia/moonshotai/kimi-k3.1-pro` resolves and routes but hangs upstream
- **Status:** WATCH
- **Severity:** hardening (documented provider-side saturation)
- **Finding:** after the resolve fix the id resolves and routes (HTTP 000 on a
  12s hold, not 404), but the model is saturated at NVIDIA's router queue —
  omega's own AGENTS.md records it "cannot be rescued by switching keys".
  Bridge behavior is correct per rules 12/42 (bench, rotate, never propagate
  a hard failure).
- **Evidence:** inherited (prior session seq 4226-4238, live observation).
- **Recommended next:** none in code; the critic re-checks on the next sync
  cycle. If it is still saturated after a full day, the status corpus entry
  for nvidia must say so with a date (rule 24).
- **Verification (required to close):** n/a while WATCH; closes when the
  model serves or the corpus documents it as out.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(pending)*

### D-007 — Crush 404: single-pass `resolve` violated rule 13 (FIXED, deployed, verified)
- **Status:** CLOSED
- **Severity:** was live-blocking
- **Finding:** the Rust bridge's `resolve` ran only one of Go's two passes —
  it 404'd the upstream's full provider id (`stepfun-ai/step-5-preview`)
  that Crush sends. Fixed to both passes; collapsed last segments still 404
  per rule 13; the two tests that encoded the wrong behavior and
  `BRIDGE-CONTRACT.md` §5 were corrected with it.
- **Evidence:** tree: `server.rs:1008` (two-pass `resolve`), test
  `resolve_accepts_the_served_id_and_the_upstream_provider_id` at `server.rs:3027`
  (read this turn). Live (inherited, prior session seq 4214-4238): deployed
  11:04 build answers `stepfun-ai/step-5-preview` → 200, full served ids →
  200, collapsed ids → 404.
- **Why it matters:** rule 13 is normative; the stale "operator ruling
  (prompt 889)" that contradicted it was overridden and the override flagged
  to the operator at the time (seq 4238) — the operator's subsequent prompts
  did not reverse it.
- **Verification (required to close):** 159/159 omega-bridge tests green
  (inherited, seq 4011) **and** the live 404/200 matrix above. Residual: the
  current tree's gate must stay green (tracked by D-002, not re-proved here).
- **Fix Log:** *(inherited from prior session: resolver two-pass + 2 tests +
  contract §5; deployed 2026-12-16 ~11:04 under the then-standing orders)*
- **Critic verdict:** CLOSED. The fix survives in the current tree; the only
  outstanding certification is D-002's gate on today's HEAD.

### D-008 — AGENTS.md duplicate-rule-55 corruption (REPAIRED)
- **Status:** CLOSED
- **Severity:** was drift (a normative file with two rule 55s and an
  orphaned rule body — found mid-session at seq 4264)
- **Evidence:** this turn: the current AGENTS.md (366 lines) carries rules
  55 (bridge on by default), 56 (client config dir), 57 (operator
  instructions), 58 (renumber note from 29) — well-formed, no duplicates.
- **Critic verdict:** CLOSED. The repair is in the tree; rule 23/49 kept the
  record true.

### D-009 — committed `bridgemcp.rs` test code does not compile (critic fixed, cargo verification pending)
- **Status:** FIX-PROPOSED (fix applied 13:12; rustc-frontend clean; the
  authoritative `cargo` run is deferred by host load and by the fleet's
  in-flight `omega-bridge` breakage — see D-002)
- **Severity:** defect (the suite cannot run: `cargo test -p omega-autosvc`
  and gate 2 `clippy --all-targets` fail at HEAD on this file)
- **Lane:** `rust/crates/omega-autosvc/src/bridgemcp.rs` — critic's fix; the
  file was idle since 12:17 and clean against HEAD when the fix was applied
  (13:12), so no fleet collision.
- **Finding:** commit `92a1c7a` ("Commit the Rust port's source") landed test
  code that does not compile, in three classes:
  1. **E0505** (old line 3316): `scoped(&family_scope, Chat { scope:
     family_scope, .. })` borrows `family_scope` for the first argument and
     moves it for the second — move out of a borrowed value.
  2. **E0308** (old line 3351): `let (mut stream, _) =
     listener.incoming().next().expect("a connection");` — `.expect` on the
     `Option` yields `Result<(TcpStream, SocketAddr), Error>`, destructured
     as a tuple without unwrapping the `Result`.
  3. **E0277 ×8+** (lines 3581-3718): `{spec}` format captures in assertion
     messages, but `McpClientSpec` implements no `Display`.
  A fourth site, `clients.rs:2452` (E0308, `u64` vs `usize` in
  `read_deep_ai_merge_source`'s size guard), was observed at 13:11 — but that
  file was under active fleet edit (mtime 13:08), so it is left to the fleet's
  lane and re-checked at the next gate run, not fixed here.
- **Evidence:** rust-analyzer (rustc frontend) diagnostics at 13:11, quoted
  in the Verification Log; each error class confirmed by reading the source at
  the cited lines before editing; `git status` clean for `bridgemcp.rs` at fix
  time; file mtimes (`bridgemcp.rs` 12:17 vs `clients.rs` 13:08 vs
  `server.rs` 13:15) fixing the lane boundary.
- **Why it matters:** rule 27 (the suite builds and runs on every commit) and
  rule 28 (a defect ships with its test — here the defect *is* the test code).
  A committed tree whose test suite cannot compile certifies nothing, and the
  gate's "lints at zero" and "it works" gates fail at gate 2.
- **Recommended next:** none beyond verification — the fix is applied; the
  remaining step is D-002's gate run when the host load allows and the fleet's
  `omega-bridge` lands.
- **Verification (required to close):** `cargo test -p omega-autosvc
  --offline` compiles and passes the affected tests (the Display fix is
  exercised by every `{spec}` assertion; the two type fixes by the scope and
  upstream-forwarding tests), then the full `rust/verify-port.sh` per D-002.
  Interim evidence already held: after the fix, the rustc-frontend reports
  **0 errors** for `bridgemcp.rs` (the three classes are gone); the lone
  remaining `{unknown}` at line 3357 is a rust-analyzer-native inference
  artifact caused by the fleet's broken `omega-bridge` dependency leaving
  whole-crate inference incomplete, not a defect in the fixed code (the
  original rustc error at that exact line proved the type chain resolves to
  `Result<(TcpStream, SocketAddr)>`, which the second `.expect()` unwraps).
- **Fix Log:**
  [2026-12-16 13:12 WAT] agent=critic (this session) lane=bridgemcp.rs
  WHAT: committed test code in `bridgemcp.rs` failed to compile in three
  classes (E0505 borrow/move, E0308 unwrapped Result, E0277 missing Display).
  HOW: (1) `scope: family_scope.clone()` — `ModelScope` derives `Clone`;
  (2) chained `.expect("the connection was accepted")` to unwrap the accept
  `Result` before the tuple destructure; (3) `impl std::fmt::Display for
  McpClientSpec` printing `slug (name)`, which is what the `{spec}` assertion
  messages want. No behavior changed; test-only + one trivial impl.
  PROOF: *interim* — rustc-frontend reports 0 errors for the file post-fix
  (the three classes cleared). *authoritative* — `cargo test -p
  omega-autosvc` pending, deferred under rule 53 (load ~28, ~2 GB free) and
  blocked by the fleet's omega-bridge `bench_key` breakage.
  RULES: 27, 28; no rule conflicts (no deploy, no behavior change, hermetic).
- **Critic verdict:** *(pending authoritative verification — per standing
  order 1, the fix is not CLOSED on reasoning or interim evidence alone)*

### D-010 — the fleet's D-009 test restructure re-introduced a tuple-binding compile error (critic fixed)
- **Status:** FIX-PROPOSED (fix applied 2026-12-16 ~15:38; same cargo-verification
  deferral as D-009 — rule 53, host load)
- **Severity:** defect (compile error in committed test code; blocks
  `cargo test -p omega-autosvc`)
- **Lane:** `rust/crates/omega-autosvc/src/bridgemcp.rs` test module — the
  fleet's 14:29 edit; critic's fix ~15:38 (file idle since 14:29, exact-match
  edit fails safe).
- **Finding:** the fleet restructured D-009's third-error-class test (the
  upstream listener) from a chained `.expect()` into a `match`, but the arm
  `Some(Ok(connection)) => connection` bound the iterator's **whole tuple**
  `(TcpStream, SocketAddr)` to `stream`, and the code then calls
  `stream.set_read_timeout(...)` / `stream.read(...)` on that tuple → E0599.
  `TcpListener::incoming()` yields `Result<(TcpStream, SocketAddr)>`; the
  original code destructured with `let (mut stream, _) = ...`, which is the
  proof the item is a tuple.
- **Evidence:** source read at the fix site (bridgemcp.rs:3551-3560):
  `Some(Ok(connection)) => connection` followed by `stream.set_read_timeout(...)`.
  The original D-009 analysis (and the file's own history) destructures
  `(mut stream, _)`. rust-analyzer's `{unknown}` E0308 at 3552 is a
  stale-analysis artifact — the same pass reporting the already-fixed
  `bench_key` E0599s.
- **Why it matters:** rule 27 (the suite compiles). A *claimed fix* (the fleet's
  restructure) that introduces a new compile error is precisely what this ledger
  exists to catch — "flag all implementations that are not flawless even if
  claimed to be so."
- **Recommended next:** none beyond verification — the destructure fix is applied.
- **Verification (required to close):** `cargo test -p omega-autosvc --offline`
  compiles the test module (the E0599 on `stream.set_read_timeout`/`read` clears
  once `connection: TcpStream` is bound).
- **Fix Log:**
  [2026-12-16 ~15:38 WAT] agent=critic (this session) lane=bridgemcp.rs tests
  WHAT: the fleet's match arm bound the whole `(TcpStream, SocketAddr)` tuple to
  `stream`, then called TcpStream methods on it (E0599).
  HOW: destructure in the pattern — `Some(Ok((connection, _))) => connection` —
  binding `connection: TcpStream`. One line, unambiguous (the iterator yields a
  tuple; this is the file's own original idiom).
  PROOF: *interim* — type-correct by reasoning (`incoming()` yields
  `(TcpStream, SocketAddr)`; `(connection, _)` extracts the stream).
  *authoritative* — `cargo test -p omega-autosvc` pending (rule 53, load ~54).
  RULES: 27, 28; no deploy, no behavior change.
- **Critic verdict:** *(pending authoritative verification — standing order 1)*
  [2026-12-16 ~20:50 WAT, confirmation audit — correction note, entry kept as
  history] The tree's current form of this site is NOT the destructure the fix
  log above recorded (`Some(Ok((connection, _))) => connection`); it is now
  `Some(Ok(connection)) => connection` with a comment claiming `incoming()`
  yields `Result<TcpStream>` and no peer address. The confirmation audit
  verified that claim against the compiler, not by reasoning: two standalone
  rustc 1.100.1 probes (no project build) show `TcpListener::incoming().next()`
  yields `io::Result<TcpStream>` on this toolchain — `let _x: () = connection;`
  answers "expected `()`, found `TcpStream`" — and an exact mirror of the
  current test code (bind, match, `set_read_timeout`, `read`, `write_all`)
  compiles clean. The current code at bridgemcp.rs:3551-3578 is therefore
  correct, and this ledger's D-009/D-010 premise that the item is a
  `(TcpStream, SocketAddr)` tuple was wrong. The rust-analyzer E0308 at 3552
  ("expected TcpStream, found tuple") is a confirmed false diagnostic. Status
  stays FIX-PROPOSED/pending: `cargo test -p omega-autosvc` still cannot run
  because the crate's lib is red for unrelated reasons (D-011).

### D-011 — `omega-autosvc` does not compile: 31 compiler errors in `writers/` and `recovery/`; every completion claim made today on this crate is rejected
- **Status:** OPEN
- **Severity:** defect (gate-blocking). The crate that carries every claim of
  today (writer foundation, five-client slice, client writers, recovery
  registry, probe gate, MCP surface) has never passed a type-check, and now
  provably fails one.
- **Lane:** `rust/crates/omega-autosvc/src/writers/*` and
  `rust/crates/omega-autosvc/src/recovery/*` — the fleet's writer-unification
  and recovery lanes. This entry is the verifier's, not an implementer's.
- **Finding:** the first compiler-verified sweep of `omega-autosvc` on the
  current tree. `cargo check -p omega-autosvc --offline --jobs 1` exits 101
  with **31 lib-target errors**: 27 in `writers/`, 4 in `recovery/`. The
  crate's entire dependency closure compiled clean first — the red is wholly
  the crate's own new code. The test targets were never evaluated: they are
  blocked behind the failing lib, so every test in the crate (including the
  8-tool MCP registry tests, the slice tests, capability's 8 tests and the
  recovery module's 59) is unrunnable, not merely unrun.
  Error inventory (all `file:line` from the compiler output of 2026-12-16
  ~20:30 WAT, tree = HEAD `6e18ddc` + uncommitted WIP):
  - `writers/descriptor.rs:707` E0621 lifetime not tied to `entry` (config
    path getter returns `&entry.config_path_*` without the borrow bound).
  - `writers/render.rs` ×9: E0277 `:48` (`ServerSpec` derives `Default` but
    `Transport` implements no `Default`); E0308 `:300`; E0631 ×3 `:354/:394/:400`
    with matching E0599 ×3 (`.iter().map(Value::String)` over `&String` —
    `Value::String` takes `String` by value); E0507 `:480` (moves
    `descriptor.format`'s `Unsupported` payload out from behind a shared ref).
  - `writers/mod.rs` ×3 E0382: `:347` and `:374` (`original` moved by the
    first `map_or`, used by the second), `:367` (`path` moved into the struct
    field, then borrowed by `format!("{path}: …")`). These sit in
    `write_client_config` — the core write path every client and the
    five-client slice go through.
  - `writers/harness.rs` ×3: E0603 `:57` (private `Transport` import) +
    E0382 `:255/:262` (same move pattern as mod.rs).
  - `writers/merge.rs` ×4: E0382 `:186` (borrow of moved `text`); E0502 ×3
    `:519-523` (`members` borrowed mutable and immutable in one expression).
  - `writers/amp.rs:61`, `goose.rs:44`, `kilo_code.rs:43`, `librechat.rs:45`,
    `trae.rs:37` — E0603 ×5, one root cause: they import `Transport` via
    `crate::writers::render::{…}`, but render's `use` of it is private. The
    enum is `pub` in `descriptor.rs:166` and re-exported at
    `writers/mod.rs:104-107`; the import sites must name a public path.
  - `writers/cline.rs:136` E0716 (temporary dropped while borrowed);
    `writers/cursor.rs:199` E0425 (`desired` not in scope — a name that was
    never bound or was renamed).
  - `recovery/classify.rs:115` E0425 — `crate::recovery::runner::SessionHandle`
    does not exist (`runner.rs`'s only pub struct is `Outcome`);
    `recovery/classify.rs:767` E0593 — `find_map(json_string_field)` passes
    one argument to a two-argument function (`doc`, `key`);
    `recovery/adapters.rs:917` E0716 (`env_rows: &[EnvRow::bare()]`);
    `recovery/runner.rs:214` E0004 — `is_whole` matches `Shape` covering only
    `Json`; `Jsonc`, `Toml`, `ShellRc` and 6 more are uncovered.
- **Evidence:** `cd rust && TMPDIR=$PWD/target/tmpx cargo check --offline
  --jobs 1 -p omega-autosvc` → exit 101, "could not compile `omega-autosvc`
  (lib) due to 31 previous errors; 5 warnings emitted" (2026-12-16 ~20:30
  WAT; full output `/tmp/autosvc-check.txt`). `--all-targets` → same 31, no
  test-target evaluation (`/tmp/autosvc-alltargets.txt`). Dependency closure
  green in the same run: omega-settings, omega-bridge, omega-feed, omega-mcp,
  omega-memory, omega-database, omega-installer, omega-updater, omega-fsx,
  omega-fslock, omega-logging, omega-version. `cargo check -p omega-settings`
  exit 0 (7.35 s); `-p omega-config -p omega-cmd-api` exit 0 (7.28 s). Host
  load ~37-54 throughout; every command single-crate, `--jobs 1`, no
  workspace build (rule 53).
- **Why it matters:** standing orders 1-3 (default REJECT; executable
  evidence; closures cite a test that must pass). Rules 27/28. A completion
  claim on a crate that does not compile is rejected on sight: the 15,000
  lines written today on this crate have never met the compiler, and the
  "nine compile blockers cleared by reading" class of claim is exactly what
  this sweep exists to falsify.
- **Recommended next:** the fix lane owns the 31 errors, clustered as above —
  they are mechanical once the root causes are named (one private-import
  root cause ×6 sites; one missing `Default` on `Transport` ×1; three
  `&String`-vs-`String` maps ×3; two move-before-use patterns ×5 sites; two
  borrow conflicts ×4 sites; one lifetime; one name-not-bound; one missing
  type; one arity; one non-exhaustive match; one temporary lifetime). Fix in
  small steps, compile after each (rule 30). No deploy (standing order 4).
- **Verification (required to close):** `cargo check -p omega-autosvc
  --offline --jobs 1` exits 0, then `cargo check -p omega-autosvc
  --all-targets --offline --jobs 1` exits 0 (the test code — never yet
  evaluated — must compile too; D-009/D-010's history says it will not be
  clean on the first pass), then the affected suites pass and the full
  `rust/verify-port.sh` per D-002.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(pending — this entry is the rejection authority for
  today's claims; see D-012)*

### D-012 — Audit of the completion claims made 2026-12-16: nine audited, zero closed, nine rejected
- **Status:** OPEN (the audit verdict; it closes only when the claims are
  re-proved on a green crate)
- **Severity:** defect (process) — ~15,000 lines were claimed complete on a
  crate that has never been type-checked.
- **Lane:** verifier's lane (this entry); the claims' lanes are the fleet's.
- **Finding and per-claim verdicts** (standing order 1 applied to each;
  "rejected" = the claim as made does not survive; partial substance is
  recorded so the fix lane inherits it rather than restarting):
  1. **Writer foundation (~4,835 lines)** — REJECTED. The foundation does not
     compile: mod.rs ×3 E0382, harness.rs ×3, merge.rs ×4, render.rs ×9,
     descriptor.rs ×1 (D-011). The line count is also not reproducible: the
     current tree holds 6,045 foundation lines (mod 1,213 + descriptor 1,031 +
     harness 766 + merge 2,098 + render 937) and 13,041 across `writers/` —
     the tree moved under the claim; the number as claimed cites no tree
     state (ledger evidence rule).
  2. **Five-client proving slice** (claude-code, cline, cursor, windsurf,
     continue — `writers/mod.rs:464`) — REJECTED. The slice's core write path
     `write_client_config` carries 3 of the E0382s; its harness carries 3
     more; its own tests (`slice_tests`, mod.rs:1055+) exist but have never
     compiled. The slice's design artifacts (SLICE const, slice_server,
     slice_desired, the refusal discipline) are real and readable — the claim
     of a *working* slice is not.
  3. **18 remaining client writers** — REJECTED. 7 of the current 25 client
     writer files carry compile errors (amp, goose, kilo_code, librechat,
     trae — E0603; cline — E0716; cursor — E0425), and every client routes
     through the broken harness/render/merge/mod core. The count is stale:
     5 slice + 18 = 23, but the tree holds 25 client writer modules today.
     No `todo!`/`unimplemented!` stubs were found (rule 33 holds on that
     axis); the failure is compilation, not stubs.
  4. **Recovery registry** — REJECTED. 4 compile errors in the module
     (classify.rs E0425 `SessionHandle` — the type does not exist in
     runner.rs; classify.rs E0593 arity; adapters.rs E0716; runner.rs E0004
     non-exhaustive `is_whole`). The module is substantial — 14 documented
     FailureClasses, 47 artifact entries, 59 tests — but 4 of its files do
     not compile, so nothing in it has ever run.
  5. **MCP tool registry (8 tools)** — REJECTED as complete; mechanism
     verified. Exactly 8 `server.register` sites in `bridgemcp.rs`'s
     `mcp_runtime` (progress_read, progress_append, context_status,
     memory_search, recovery, list_models, chat, plugin_install), pinned by
     `EXPECTED_TOOLS: [&str; 8]` and `the_tool_list_contains_every_tool_the_
     surface_serves` (bridgemcp.rs:3221+). `bridgemcp.rs` and `cli.rs` carry
     ZERO of the 31 lib errors — the MCP surface itself compiles. But its 30
     tests cannot run (the crate's lib is red), so "the registry works" is
     unproven.
  6. **Probe gate** — REJECTED. See D-013: the module compiles and has 8
     tests, but `capability::gate` has zero callers; the registration path it
     claims to gate is untouched.
  7. **Daemon-hosted MCP topology (X-001 option c)** — REJECTED as complete;
     implementation verified present and compiling. `serve_launcher_stdio`
     (bridgemcp.rs:2670), `StartedMcp` (:2783), `start_mcp_surface` (:2813),
     the single-instance arm's stdio thread (:203), and the `cli.rs` wiring
     (:909/:918/:1003) all exist and carry zero compile errors. One of X-001's
     two decision tests exists (stdio-answered, :3177); the
     instance-survives-launcher-death test does not (D-015). Tests unrunnable
     until the lib is green.
  8. **100 provider families wired to the clients** — REJECTED as complete;
     the numeric core verified. `PROVIDER_SEEDS` (defaults.rs:331) holds
     exactly 100 `Seed` entries (counted), `default_families()` maps them,
     the count is pinned by a test at defaults.rs:2318-2326 ("the inventory
     is 100 families; shipping {} leaves researched providers unshipped"),
     and `clients.rs:5531` reads the inventory as data. omega-settings's lib
     compiles (exit 0). Unproven: the test target (never compiled), and
     "wired to the clients" end-to-end (the client writers that consume
     families are in the red crate).
  9. **Nine compile blockers cleared by reading** — REJECTED. No record of
     the nine blockers exists anywhere in the tree (searched: RUST-PORT-PLAN,
     PROMPT-BACKLOG, DEPLOY-READINESS, the research corpus, the compaction
     records — the only blocker list is DEPLOY-READINESS's B1-B8, deploy
     blockers from an earlier day). A claim of "cleared by reading" is the
     class this ledger's order 2 names: no executable evidence. The one
     verifiable adjacent fact is confirmed: omega-settings's 23 E0609s are
     fixed and compiler-verified (exit 0) — but the tree as a whole is red
     (D-011), so no reading-based clearance of "the compile blockers" stands.
- **Evidence:** every verdict above traces to a command run or a file:line
  read this session (2026-12-16 ~20:00-20:50 WAT), logged in the Verification
  Log below; the 31-error inventory is the compiler's own output.
- **Why it matters:** standing order 1 — "the default verdict on any
  completion claim is REJECT"; the operator's mandate is that nothing is
  confirmed done unless this audit says so. It says REJECT on all nine, with
  zero closures: not one test in `omega-autosvc` has ever executed on this
  tree, so no claim can cite a passing test (order 3).
- **Recommended next:** fix D-011's 31 errors (the single blocker gating
  claims 1-7 and 9), then re-run the audits' verification commands and
  re-adjudicate each claim here. Claims 5, 7, 8 are one green-crate run away
  from re-judgment; claims 1-4 need their code fixed first; claim 6 needs
  wiring (D-013); claim 9 needs a record of what the nine blockers were.
- **Verification (required to close):** every rejected claim re-proved: D-011
  green (lib + all-targets), then `cargo test -p omega-autosvc --offline`
  passing, then each claim's own named test cited in its re-adjudication.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(this entry IS the verdict: 0 CLOSED, 9 REJECTED. It
  closes when the claims are re-adjudicated after the crate goes green.)*

### D-013 — The probe gate is unwired: `capability::gate` has zero callers, and the module doc claims the gap is closed
- **Status:** FIX-PROPOSED
- **Severity:** defect (rules 24, 33, 10)
- **Lane:** `rust/crates/omega-autosvc/src/capability.rs` + the registration
  path (`service.rs` / `register.rs`) — the fleet's lane.
- **Finding:** `capability.rs` (374 lines, untracked) is a complete,
  self-contained probe-before-register gate: `Fact<T>` with provenance,
  `Capability`, `gate()` at :216 answering NotProbed / Inactive /
  ShapeUnknown / MayRegister, and 8 hermetic tests. Its header (:10-14) says
  "The gap this closes: `service.rs` already learns `context_windows`,
  `thinking` and `free` … but nothing gates registration on what was learned.
  A model was written into a client's config whether or not it was ever
  probed. The probe learned the things; nothing acted on them." But
  `capability::gate` is called from nowhere: the only references to the
  module crate-wide are the `pub mod capability;` declaration (lib.rs:55), a
  comment in config.rs:240, a comment in probeshape.rs:31, and the module
  itself. The registration path still writes models regardless of what was
  probed. A doc claiming a mechanism the code lacks is a defect (rule 24); a
  module not wired end-to-end is not shipped (rules 10, 33).
- **Evidence:** `grep -rn "capability::" rust/crates/ --include="*.rs"` →
  zero call sites outside capability.rs itself (read this session, 2026-12-16
  ~20:40 WAT); `gate` defined at capability.rs:216; the module compiles
  clean (it carries none of D-011's 31 errors) and its 8 tests exist but are
  unrunnable behind the red lib.
- **Why it matters:** rule 38 is the normative rule this module exists to
  enforce; shipping the gate without wiring it enforces nothing, and the
  header's "gap this closes" is exactly the kind of claim rule 24 makes a
  bug until the code matches.
- **Recommended next:** the owning lane wires `capability::gate` into the
  registration path (service.rs's model-registration step: build the
  Capability from what the probe learned, call `gate`, and refuse-or-register
  on its answer), with a test that fails without the wiring (rule 28) — e.g.
  an unprobed model is refused at the registration path, not written.
- **Verification (required to close):** a call site exists in the
  registration path; a test proves an unprobed model is refused there;
  `cargo test -p omega-autosvc --offline` passes after D-011 clears.
- **Fix Log:**
  [2026-12-17 ~13:15 WAT] agent=crush-context-window lane=
  omega-autosvc/src/{capability.rs,service.rs,probeshape.rs,config.rs,
  configcmd.rs} + omega-autosvc/provider-probes.json
  WHAT: `capability::gate` had zero callers — the registration path wrote
  models without consulting what was learned, and the module header claimed
  a mechanism the code lacked.
  HOW: The gate is now wired into the catalog registration path.
  `service.rs — capability_for_catalog_entry` builds one `Capability` per
  listed model (`active` from the provider's catalog answer;
  `context_window` as `Fact::from_provider` or `Fact::unknown`), and
  `gate_catalog` runs `capability::gate` per model. Both catalog paths
  (`run_provider`, `refresh_provider_model_list`) consume the verdict:
  `MayRegister` registers silently; `ShapeUnknown` registers as well — the
  daemon's contract has always been to serve what the provider lists, and a
  client config simply carries no window (what the writers do with a zero)
  — but the fact stays `Source::Unknown` and
  `report_context_discovery` logs the gap naming provider, count and a
  sample; refusals (`NotProbed`/`Inactive` — unreachable from a catalog
  fold, since a listed model has been answered about) are recorded as
  excluded with the gate's reason, so the vocabulary is kept rather than
  second-guessed. The module header now describes the wiring that exists.
  Discovery rides the same data rows: `probeshape::FamilyProbe` gained
  `context_fields`/`context_route`/`context_path` (rule 39: the endpoint
  shape is data, never a branch on the family), the catalog reader takes
  every spelling the corpus documents (`context_window`, `context_length`,
  `context_window.tokens`, `max_model_len`), and a family's documented
  secondary route fetches a missing window without any inference call
  (XINFERENCE `/v1/models/{id}/runtime` → `runtime_context_length`; HMS
  `/api/status` → `model.context_length`, attributed only while the
  family's list holds one model). A window is the provider's value or
  `Source::Unknown` — never a hand-written table (rule 38), never a request
  sized to learn a number (rule 16).
  PROOF: `OMEGA_BUILD_HOST=… ./rust/remote-test.sh test omega-autosvc
  --lib` on the build box: 794 passed, 3 failed — all three failures are
  `recovery::adapters::{avantenvim,codecompanionnvim}`, another lane's
  in-flight work, untouched here. The wiring tests:
  `the_registration_gate_reads_the_catalog_facts` (the gate's verdict is
  consumed; the unestablished fact is `Source::Unknown`),
  `an_unestablished_window_is_registered_and_reported_not_guessed`
  (end-to-end: the model registers, the log names the gap, the state keeps
  the window at zero), `an_established_window_is_registered_without_a_gap_
  report`, plus the discovery tests (`the_catalog_read_takes_every_
  documented_window_spelling`, `the_documented_model_detail_route_fills_a_
  missing_window`, `an_account_level_route_is_attributed_to_the_single_
  model`, `an_account_level_route_is_not_spread_across_a_list`,
  `a_family_with_no_row_costs_nothing`,
  `a_rows_field_list_replaces_the_read_policy`,
  `a_settings_row_carries_the_context_window_fields`). Note on the entry's
  own verification line: a catalog fold cannot produce `NotProbed` — a
  listed model has been answered about — so "an unprobed model is refused
  at the registration path" is proved at the gate (`capability.rs —
  a_model_never_probed_is_not_probed`) and the refusal branch is kept
  recorded-but-defensive at the call site.
  RULES: 38 (capability probed, never hardcoded), 39 (endpoint shape is
  data), 16 (no provider call burned on a catalog fact), 24 (the module doc
  matches the code), 28 (a test fails without the wiring), 43 (every gap
  and refusal names its cause).
- **Critic verdict:** *(pending)*

### D-014 — rust-analyzer false diagnostics verified against source and compiler: four confirmed false, filed nowhere as defects
- **Status:** CLOSED (the finding is the falsity itself; verified, recorded,
  no code action)
- **Severity:** hardening (process — these wasted four agents' attention and
  will waste the next agent's unless the record stands)
- **Lane:** none (verification record).
- **Finding:** four rust-analyzer diagnostic classes proved false on the
  current tree. Each was checked against the source at the cited line and,
  where decisive, against the compiler:
  1. `capability.rs:109/113/117/119/122` E0277 `Fact<T>: Default` not
     satisfied — FALSE. The blanket `impl<T> Default for Fact<T>` is at
     capability.rs:65-72 (it needs no bound; `Option<T>` is `None` for every
     T), `Capability`'s `#[derive(Default)]` at :115 is satisfied by it, and
     `cargo check` reports zero errors for the file. The diagnostic reports
     the bound *after* the impl landed — the exact staleness pattern the
     operator's mandate names.
  2. `bridgemcp.rs:3552` E0308 "expected TcpStream, found tuple" — FALSE.
     Current source at 3552 is `Some(Ok(connection)) => connection,`; two
     standalone rustc 1.100.1 probes prove `TcpListener::incoming()` yields
     `io::Result<TcpStream>` on this toolchain and that an exact mirror of
     the test code compiles clean (Verification Log, ~20:44). See the
     correction note on D-010.
  3. `recovery/registry.rs:351/420/421` E0599 `FailureClass::is_automatic`
     not found — FALSE. The current source calls the free function
     `is_automatic(...)` at all three sites (registry.rs:291 defines it as a
     module-level fn; the test module's `use super::*` brings it in). The
     lines' current contents do not match the diagnostic's claim of a
     `FailureClass::is_automatic(...)` method call.
  4. `omega-settings/src/env.rs:259` (inherited E0609 reports) — STALE. The
     cited region is now the comment block explaining the removed
     database/storage overrides, and `cargo check -p omega-settings` exits 0.
- **Evidence:** each verification is in the Verification Log below; the
  compiler probes are quoted with their exact rustc output.
- **Why it matters:** the operator's mandate: "Do not file one you have not
  confirmed." Four agents independently proved rust-analyzer unreliable on
  this tree; this entry fixes the record so the next agent does not re-chase
  these four, and so the real signal (D-011's compiler output) is not
  confused with phantom signal.
- **Recommended next:** none. Treat `cargo check` output as the only
  diagnostic source of truth on this tree until rust-analyzer's staleness is
  resolved; re-read the cited line before acting on any diagnostic.
- **Verification (required to close):** n/a — closed on the compiler
  evidence above (the finding is the falsity; it cannot be "fixed" in code).
- **Fix Log:** *(empty)*
- **Critic verdict:** CLOSED — four false diagnostic classes verified against
  source and compiler; no defect filed for any of them; the real errors are
  the compiler's own 31 in D-011.

### D-015 — X-001's second decision test (instance survives the launcher's death) does not exist
- **Status:** OPEN
- **Severity:** hardening (verification gap against a ruled dispute)
- **Lane:** `rust/crates/omega-autosvc/src/bridgemcp.rs` tests — the fleet's
  lane.
- **Finding:** X-001's decision test required the chosen topology to pass
  *both* "stdio-answered" *and* "a new test: instance survives the death of
  the client that created it, and a second client launched after gets
  served." The first exists
  (`the_launcher_frame_is_answered_with_the_server_identity`,
  bridgemcp.rs:3177); no test for the lifetime property exists (searched
  bridgemcp.rs for survives/lifetime/second_client/join — the only join test
  is the frame-reader unit at :2894). Under the daemon-hosted topology the
  property is arguably structural (the daemon outlives every client, rule 1)
  and a binary-level lifetime test is rule-26-excluded (it needs a prebuilt
  `bin/`) — but the ledger required the test, and an unrecorded waiver is not
  a closure.
- **Evidence:** grep of bridgemcp.rs test names this session (2026-12-16
  ~20:45 WAT): 30 `#[test]` fns, none asserting the lifetime property;
  X-001's decision-test text (this file, Disputes section).
- **Why it matters:** X-001 is RULED, and a ruling's decision test is the
  ruling's own verification (standing order 3). Closing X-001 on one of its
  two tests would be exactly the rubber-stamp the ledger exists to prevent.
- **Recommended next:** either (a) a hermetic test of the guard lifecycle —
  `start_mcp_surface`'s hosted handle keeps serving after the scope that
  started it is gone and a second client connects and is answered — or (b) an
  explicit rule-26 waiver recorded in X-001's decision-test field naming
  what the daemon-hosted structure substitutes for the test. The critic
  prefers (a) if a hermetic form exists; (b) is acceptable only if recorded.
- **Verification (required to close):** the named test exists and passes, or
  X-001 carries the recorded waiver; both before X-001 moves off RULED-toward-
  CLOSED.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(pending)*

### D-018 — the provider status audit: the corpus knows which statuses are hard blocks; the code does not — every documented block condition is treated as retryable, and the discriminators live on a path the classifier cannot read
- **Status:** OPEN
- **Severity:** defect. Rule 51's unfinished requirement on the provider
  surface, rule 43's misleading answers, and rule 16's burned provider calls,
  all in one class. The operator's stated priority — *"better info feeding and
  handling, so a blocked agent is told the truth instead of being dropped"* —
  is unmet for every documented provider hard block. Not live-blocking: the
  deployed binary predates this surface.
- **Lane:** the bridge classification surface — `limit_scope`,
  `is_provider_trouble`, `limit_scope_with_body`, `is_auth_failure`,
  `error_label`, `retry_after_from` in `omega-bridge/src/upstream.rs`, and the
  rotation's bench decision in `omega-bridge/src/server.rs` (`forward_chat`'s
  `scope` match and its `bench` computation) — the provider lane. The recovery
  lane's `detect_provider_quota_exhausted` in
  `omega-autosvc/src/recovery/classify.rs` is named below as the place the
  right vocabulary already exists, on the wrong side of the decision.
- **Finding — the audit's five questions, answered against the corpus:**

  **1. Does the code's treatment of each documented status match the doc? No
  — the divergences are systematic, not incidental.** The classification is
  status-shaped; the corpus is body-shaped. `limit_scope` decides 429 →
  `LimitScope::Model` from the bare status, and `limit_scope_with_body`
  returns that verdict *before* reading any body, so for every status the bare
  table resolves (0, 401-403 via `is_auth_failure`, 404, 410, 423, 429, ≥500)
  the body is never consulted at all. The corpus's discriminators — the very
  fields that separate a hard block from a rate limit — sit in bodies. Named
  divergences, hard blocks documented as retryable:

  | Family | Documented condition (corpus) | Code's treatment |
  |---|---|---|
  | ANTHROPIC | spend-cap `429`: `error.details.error_code` `enforced_spend_limit_reached`, **no** `retry-after` — "PERMANENT REJECTION until access resumes — the one 429 that is not overload", "**Do not bench the route**" | `limit_scope(429)` → Model bench, 30 s cooldown, rotation continues; body never read — and the discriminator nests under `error.details`, a path `error_label` does not traverse (it reads `error.code`/`error.type`/top-level `code`/`type`) |
  | OPENAI | every `429` billing/quota variant (`credit_balance_exhausted`, `organization_spend_limit_exceeded`, `project_spend_limit_exceeded`, `api_key_spend_limit_exceeded`, …) — "PERMANENT REJECTION until the account is fixed — Retrying billing, spend, or quota errors won't restore API access", "Do not bench the route; fix billing" | all identical: Model bench, retryable |
  | KIMICODING | "429 — Quota & Account Limits — the largest single class on this platform, **and the one that must be split**. Quota class (do not retry): 5-hour usage limit, weekly 7-day limit, monthly billing-cycle limit, insufficient credit balance… Transient class (retry): concurrent request limit…" | the split is never performed; every 429 identical |
  | ZHIPU / ZAI | `429` code `1314` "enterprise plan has expired" — PERMANENT, account-scope, "Contact the enterprise administrator"; `429` code `1315` key scoped to the enterprise coding plan — PERMANENT, key-scope, "Replace the API Key" | Model bench, retryable; the numeric code in the body is never read for a 429 |
  | COARENA | `429` `insufficient_quota` — "Today's free usage is used up", body carries `error.limit_increase.ask` (a named operator action), response adds **`x-should-retry: false`** — "the explicit do-not-retry marker", "not retryable today" | Model bench, 30 s, retry; the header is never read by the bridge (see Q4) |
  | HMS | `429` `daily_quota_exceeded` — body carries `reset_at` + `retry_after_s`, header `Retry-After: 30512` — "PERMANENT for a spent free grant" | bench = `cooldown` (30 s); the 8.5-hour hint is ignored by the bench computation → ≈1,000 burned provider calls per pair per day |
  | HELICONEGATEWAY | `429` = "Insufficient credits / No Helicone credits, no BYOK" — "PERMANENT REJECTION when it is the billing case" | the shape test `a_code_as_a_string_and_a_code_as_a_number_both_classify` itself feeds the credits body (`"code":429`) through and pins it as non-auth + `limit_scope(429)` = Model: the code reads the shape and classifies the hard block as a rate limit |
  | UPSTAGE / SARVAM / TOKENHARBOR / XIAOMIMIMO / CLOUDFLAREWORKERS / ARCEE / CEREBRAS / CHUTES / BEDROCK / FRIENDLI / LIGHTNINGAI / QIANFAN / OPENCODEZEN / ENVOYGATEWAY / FEATHERLESS / REQUESTY | quota ceilings and spend caps on the 429 (`usage_limit_exceeded`, `seat_budget_exhausted_error`, `spend_limit_exceeded`, Token-Plan exhaustion "PERMANENT until the window rolls", `429 3036` "needs a plan upgrade", quota ceilings, plan caps, `invite_quota_exceeded`, operator token budget "Do not retry immediately against the same route", two of Featherless's four codes are plan ceilings) | all identical: Model bench, retryable |
  | LITELLM / OPENROUTER / ANTHROPIC (org) | spend caps arriving as **422** `budget_exceeded` / **400** `token_limit_exceeded` / **400** "You have reached your specified API usage limits… raise or remove the spend limit" | `LimitScope::None` → relayed as a caller error; no escalation, and the classification files an account block under "the caller's to fix" |
  | every 401/402 family | dead, revoked, out-of-credit keys — "PERMANENT REJECTION (account-scope)" (ANTHROPIC, OLLAMA, STEPFUN, TOGETHER, VERCELAIGATEWAY, …) | Account bench, but the bench expires after `cooldown` (30 s) and the account re-enters rotation; nothing counts repeated auth/billing failures and nothing escalates to "the operator must replace the key / add credits". An agent on a dead-key family sees an endless 30 s cycle; the status surface never names it |

  Divergences in the other direction (the code over- or under-scopes a status
  the corpus splits):
  - OPENROUTER `402`: the corpus splits by `error.metadata.limit_source` —
    `openrouter_in_flight_budget` is TRANSIENT (carries `Retry-After`; "wait
    and retry") while `openrouter_credits`/`openrouter_key_limit` are
    PERMANENT. The code benches **every** 402 account-wide (`is_auth_failure`
    covers 401..=403, body never consulted) — the transient case is
    over-scoped, and the discriminator is not a path `error_label` reads.
  - CLOUDFLAREGATEWAY `429` `2018`: "gateway-scope, not model-scope — the
    limit is shared across all gateways in the account". The code scopes 429
    to the pair — under-scoped; the shared limit keeps biting every other
    model on the account.
  - IONOS `529`: "exactly the case the bridge's short overload stand-down is
    for" (platform capacity, not account quota). `is_provider_trouble` matches
    only 500/502/503/504, so 529 takes the full cooldown and its
    `Retry-After` is ignored by the bench computation — in tension with the
    corpus and with `limit_scope`'s own comment calling 529 "that model's
    queue depth". The scenario test
    `p19_529_and_429_bench_the_pair_but_only_a_provider_trouble_stands_down_short`
    pins the current reading deliberately — the fix lane must change the pin
    and the code together (the defect-gap convention).
  - Retry-After is ignored by the bench computation for every status that is
    not provider trouble: `bench = is_provider_trouble ? short_stand_down(after,
    overload_bench) : cooldown` — for 429/529/auth the `after` is never used.
    The corpus says honour it (ANTHROPIC "Wait at least the `retry-after`
    seconds", DIGITALOCEAN "prefer it", HMS 30512 s). Rule 16: after the first
    429 the bridge *knows* the pair cannot be served until the window rolls,
    and re-hits it every 30 s regardless.

  **2. Which documented conditions are hard blocks, and is the code treating
  one as retryable?** Every row of the table above: spend caps, subscription
  and plan ceilings, credit/balance exhaustion, quota windows that need an
  operator action, revoked/scoped keys, and enterprise-plan expiry. The code
  treats **all** of them as retryable rate limits (429/422/400 → bench or
  relay) or as transient-shaped account benches that expire in 30 s (401/402).
  There is no state in the bridge that says "this account cannot serve until
  the operator changes something outside the tool" — the concept does not
  exist in `LimitScope` (only None/Account/Model), in the bench map (expiry
  timestamps only), or in any failure counter.

  **3. Does `limit_scope_with_body` resolve ambiguity or guess?** It resolves
  exactly one documented ambiguity — AI21's missing-credential-arriving-as-400
  (pinned by `ai21_missing_credential_is_a_400_and_a_malformed_400_benches_nothing`)
  — and only for statuses the bare table calls `None`. It never fires for 429,
  so no 429 discriminator it could resolve is ever resolved: it does not
  guess, it stays silent. Its auth vocabulary is simultaneously too narrow for
  blocks (no `insufficient_quota`/`spend`/`plan`/`subscription`/`quota` terms)
  and too broad on the auth side — the pinned defect E3: the substring arms
  (`api_key`, `apikey`) catch a key-**format** error (`invalid_api_key_format`)
  and bench the whole account.

  **4. Is anything the corpus documents unreachable? Yes — rule 51 applies in
  full.** `x-should-retry: false` (ANTHROPIC, COARENA) is read by exactly one
  function in the tree — `detect_provider_quota_exhausted` in
  `omega-autosvc/src/recovery/classify.rs`, which turns it into
  `FailureClass::ProviderQuotaExhausted` — and that function runs on the
  artifact-sweep surface over *recorded* responses; the bridge's live rotation
  never consults it, so a live spend-capped 429 with the marker still benches
  and rotates. The recovery layer holds the right vocabulary (402; body codes
  `insufficient_quota`, `insufficient_credits`, `usage_limit_reached`,
  `budget_exceeded`, `monthlylimitreached`, `creditsexhausted`; 429 +
  `x-should-retry: false`; 429 bodies carrying `insufficient_quota`/
  `budget_exceeded`) — on the wrong side of the decision. Also never read by
  any code path: `error.details.error_code` (ANTHROPIC), `reset_at`/
  `retry_after_s` (HMS), `error.limit_increase.ask` (COARENA),
  `error.metadata.limit_source` (OPENROUTER), Hunyuan's ten billing-state
  codes (PRODUCTION-SCENARIOS §1.13: "a router that treats all of them as auth
  failure will send the operator to the wrong console page"), and every
  per-family 429 code set (Qianfan's eleven, Kimi Coding's nine messages,
  OpenAI's variants, Featherless's four). The corpus itself is referenced only
  from code comments — nothing parses `docs/providers/*/status-codes.md` or
  `configs/providers.100.md`; the only machine-readable provider data is
  `PROVIDER_SEEDS` in `omega-settings/src/defaults.rs` (prefix, base_url,
  key_prefix, free_only — no status semantics) and `provider-probes.json`,
  whose shipped rows number **three** (githubmodels, hyperbolic, qianfan —
  probe-liveness facts, not status semantics). The status corpus is knowledge
  the code's author consumed through comments; no runtime path can act on it.

  **5. Could any path crash or interrupt the calling agent's session?** No
  crash path was found in the classification/rotation core: the rotation is
  bounded (each account asked at most once per request, claims coordinated),
  buffered bodies are capped (`MAX_BUFFERED_BODY`), and header parsing is
  `.ok()`-guarded. One edge, source-verified and not exercised:
  `parse_http_date` casts `days_from_civil`'s `i64` result `as u64` (pre-1970
  dates wrap to ~2^64) and multiplies by 86,400 — a malformed or stale
  Retry-After HTTP-date overflows: panic in debug builds, a wrapped garbage
  value in release that is relayed to the client as an enormous Retry-After.
  The interruption class is not a crash: a hard-blocked account produces a
  bench → rotate → hit-the-wall cycle every 30 s forever, and the agent is
  served relayed provider errors that misdescribe the condition — "provider
  limit until X" for a dead key (rule 43: the key is not coming back *until*
  any time), a 429 that looks rate-limit-shaped for a spend cap. The MCP
  status surface never escalates any of them. Related, registered elsewhere:
  the pinned concurrency defects K3/K4/R2 (a stalled stream holds its thread,
  socket and in-flight slot forever) can interrupt sessions — recovery-lane
  items, noted for completeness, not this audit's.

  **A dead response path found on the way:** `ForwardError::Limited` — the
  designed "no eligible account for Ns" 429 envelope — is unreachable. The
  rotation's `limited` flag is set only in the same `scope =>` arm that stores
  the provider's own answer in `last`, and the relay branch
  (`if let Some(response) = last`) returns before the `Limited` branch. The
  all-accounts-auth-failed case is instead served the last account's raw
  401/402 relayed, which a client cannot distinguish from its own auth
  problem (rules 11/43: the bridge's answer should say what happened). Rule
  33 class: a response path that exists and can never run.
- **Evidence:** every row above cites a corpus file by family
  (`rust/docs/providers/<FAMILY>/status-codes.md`, read in full for ANTHROPIC,
  OPENAI, KIMICODING, ZHIPU, ZAI, OPENROUTER, COARENA, HMS, HELICONEGATEWAY,
  TOKENHARBOR, CLOUDFLAREWORKERS, IONOS, GEMINI — the spend-based Gemini 429
  was checked and is a rolling-window TRANSIENT, correctly NOT in the
  hard-block list) and a code symbol by name (citations are symbol+behaviour,
  per D-016's lesson, never line numbers). The characterization is the
  behaviour of a **green** tree, not a broken one: `OMEGA_BUILD_HOST=… ./rust/
  remote-test.sh test omega-bridge --lib` on the build box, 2026-12-17
  ~02:40 WAT — **182 passed, 0 failed, 65.30 s**, including
  `every_documented_provider_error_shape_is_read_and_classified`,
  `a_limit_status_scopes_the_bench_and_a_caller_error_benches_nothing`,
  `a_code_as_a_string_and_a_code_as_a_number_both_classify` and the whole
  scenario-test module (defect pins E3/E4b/R3/S1/B2, `p19_…`, the 402
  end-to-end). Nothing was built or tested on the workstation (the operator's
  2026-12-17 prohibition); the service was not touched. rust-analyzer's
  standing reports (`adapters.rs`, `classify.rs`, `runner.rs`, the writers)
  were disregarded per D-014/D-017 — the crate compiles and its suite ran.
- **Why it matters:** rule 51 — "A status that is documented but not
  reachable from that surface is an unfinished requirement" — the provider
  status corpus is documented and unreachable from the routing decision;
  rule 43 — the answers a blocked agent receives name a wait time, not the
  real cause or the operator action; rule 16 — every 30 s cycle burns a
  provider call the bridge can predict will be refused; the operator's stated
  priority is this exact class. The corpus is the project's hardest-won
  knowledge (100 families, cited evidence per row); the classification that
  consumes it is the thinnest surface in the port.
- **Recommended next:** the fix lane (bridge classification) adds a hard-block
  verdict to the classification surface — a fourth `LimitScope` (or a
  side-channel verdict on the existing one) decided by reading the body for
  the documented discriminators, with the vocabulary the recovery layer
  already proved (`insufficient_quota`, `spend_limit_exceeded`,
  `credit_balance_exhausted`, `enforced_spend_limit_reached`,
  `daily_quota_exceeded`, `budget_exceeded`, `usage_limit_exceeded`,
  `seat_budget_exhausted_error`, ZHIPU/ZAI `1314`/`1315`, `x-should-retry:
  false`, Kimi Coding's quota message set) — and the verdict must reach both
  the bench decision (the account stops re-entering rotation on a timer) and
  the client answer (the condition and the operator's named action, per rule
  51's "exact action and destination"). Per-family splits (OpenRouter's
  `limit_source`, Cloudflare's gateway-scope 2018, IONOS's 529) follow the
  same data shape the seeds and probe-shapes already use — data, not branches
  (rules 8/39). The unreachable `ForwardError::Limited` is either made
  reachable or removed in the same pass. The recovery lane's
  `detect_provider_quota_exhausted` vocabulary should be shared, not
  duplicated. No deploy (standing order 4).
- **Verification (required to close):** corpus-driven hermetic scenario tests
  (rule 26: loopback answering the documented verbatim body/headers, one per
  hard-block family — ANTHROPIC spend-cap 429 with `error.details.error_code`
  and no retry-after; COARENA `insufficient_quota` + `x-should-retry: false`;
  ZHIPU 429 code `1314`; HMS `daily_quota_exceeded` + `reset_at`; OPENAI
  `credit_balance_exhausted`; KIMICODING quota message; OPENROUTER transient
  402 as the negative control that must NOT account-bench; CLOUDFLAREGATEWAY
  2018 as the scope control) asserting: the account does not re-enter
  rotation on the 30 s timer, the client answer names the condition and the
  operator action, and the real-limit bench honours a Retry-After wider than
  the cooldown. The existing pins that encode the current behaviour
  (`p19_…`, the credits-body arm of
  `a_code_as_a_string_and_a_code_as_a_number_both_classify`, E3) are updated
  deliberately in the same commit — the defect-gap convention makes that
  visible. `./rust/remote-test.sh test omega-bridge --lib` green on the build
  box, result logged below.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(pending — this entry is the audit's finding; the
  current state is REJECT: the provider status corpus is documented and
  unreachable from the decision, and every documented hard block is treated
  as retryable on a tree whose suite is green — the behaviour is real, not a
  stale read)*

### D-019 — the payload-shape audit: the request's content, not its status, is what fails these calls — and the bridge validates nothing the corpus documents
- **Status:** OPEN
- **Severity:** defect. The operator's second provider axis, and the one his
  own examples are a floor for: *"having more images than allowed will cause
  the provider to error, so we're to implement handlers for all these edgecases
  but remember that these are the ones i myself know cuz im certain there are
  more."* The corpus documents payload-shape failures across the great majority
  of the 100 families (**66 document a 413, 58 a 422, 22 moderation/content-
  policy rejections, 22 model-not-activated/no-permission states, 11
  base64-specific failures** — counted by grep over `*/status-codes.md`). The
  code's payload validation is: messages-is-a-non-empty-array, role-names-are-
  valid, tool-call arguments become JSON object strings, body ≤ 32 MiB. Every
  other documented payload condition passes through to the provider, and the
  provider's raw answer goes back to the agent with nothing added.
- **Lane:** the bridge request path — `prepare_chat`, `invalid_conversation`,
  `sanitize_tool_call_arguments`, `relayable_body`, `carries_completion`,
  `note_success`, `MAX_REQUEST_BODY` in `omega-bridge`; the probe path —
  `probe_chat`, `max_tokens_complaint`, `bump_max_tokens` in
  `omega-autosvc/src/service.rs`; the one existing payload handler —
  `mediafix` (strip base64 images from Crush session DBs); and the orphaned
  `capability.rs` (D-013) that was to gate registration on probed payload
  facts. Provider lane, as D-018.
- **Finding — what the code does, verified by reading the current tree**
  (omega-bridge last edited 2026-12-16 20:56, before the 2026-12-17 02:40
  build-box run below, so the green run covers these sources):
  1. `prepare_chat` (the Rust `prepareChat`): JSON parses, `model` present,
     `invalid_conversation`, `sanitize_tool_call_arguments`, model resolution
     (503 known-but-gated / 404 unknown with closest served ids). That is the
     whole validation.
  2. `invalid_conversation` checks **only** that `messages` is a non-empty
     array and every `role` is one of system/user/assistant/tool/developer.
     Its own error text promises *"{role, content} objects"* — and `content`
     is never inspected: not its type, not its parts, not their image URLs,
     base64, sizes, or count. The message over-promises what the code checks
     (a small rule-24 shape inside the bridge's own answer).
  3. `sanitize_tool_call_arguments` rewrites tool-call `arguments` into JSON
     object strings (byte-preserving). It touches nothing else — no content
     parts, no per-model parameters, no sequence rules.
  4. `MAX_REQUEST_BODY` = 32 MiB, a module constant, enforced on every
     surface (http read layer → 413; Gemini surface → 413 RESOURCE_EXHAUSTED;
     Responses surface maps provider 413s to its envelope). Above it the
     bridge rejects before the provider; below it, everything goes.
  5. `relayable_body` substitutes **only** for an empty/whitespace body; a
     provider 400/413/422 body is relayed verbatim. Provider 4xx →
     `LimitScope::None` → relayed, nothing benched (per D-018's table, the
     scope is usually right for caller-shaped errors — the failure is what is
     *missing*, not the scope).
  6. `carries_completion` is deliberately narrow — any non-empty JSON object
     or SSE frame is a completion — and `note_success` fires on **any 2xx**.
     Consequence: a provider answering `200` with an error object (Gemini's
     generation errors arrive at *"any status, body code"*; some providers
     answer `200 {"error":…}`) is relayed **and counted as success, clearing
     the model's bench**. A persistently degraded account is never benched by
     its own error-shaped successes. The `carries_completion` doc defends the
     relay ("the provider's own answer about a model it serves") and never
     mentions the bookkeeping consequence.
  7. `finish_reason` is read only on the Gemini surface (enum mapping). The
     chat/responses surfaces relay truncated generations
     (`finish_reason: "length"`, BEDROCK's output-TPM cutoff "stops generation
     with a finish reason indicating cutoff") with **no annotation** — the
     operator's "200 with a partial answer" class passes through silently.
  8. The probe path: `probe_chat` sends a minimal text-only payload
     (`max_tokens:16`). `max_tokens_complaint` matches six loose lowercase
     substrings ("max_tokens", "max tokens", "minimum", "too low",
     "must be greater", "between 1 and") in the error body; on a match,
     `bump_max_tokens` rewrites `max_tokens` to a **hardcoded 1024** and the
     probe retries. This is the **only** payload-complaint handling in the
     tree — and it lives on the probe path, not the request path. The probe
     cannot learn image support, token ceilings, parameter constraints or
     moderation behaviour from a 16-token text ping, so the facts
     `capability.rs` was built to carry (`context_window`, `capabilities`,
     `effort_levels`) are facts no probe collects — D-013's orphanage, now
     with its full cause.
  9. `mediafix` — the tree's one real payload handler — strips base64 image
     blobs from Crush **session databases** at a threshold of 2+ images, to
     stay under NVIDIA NIM's screening 422s (the code's own comment:
     *"422 triggers ~10-15"*). It is wired to the DB-repair surface only. A
     client replaying an image-heavy session through the **bridge** gets the
     provider's 400/422 with nothing intervening.
  10. `CatalogEntry` carries `context`, `max_output` and `modalities` —
      ingested from provider model metadata at catalog refresh — and **no
      request-path code reads them**. The bridge knows each model's context
      window and input modalities at the moment a request arrives and uses
      that knowledge for nothing.
- **The class table — what over-limit/malformed payloads produce, per the
  corpus, and what the code does** (families cited by their status-codes.md;
  this is the evidence base, not an exhaustive per-family matrix — see
  *Doubts* for the scan's limits):

  | # | Class (operator's list first) | Documented outcome (family: status/body) | Code's treatment | Does the session survive? |
  |---|---|---|---|---|
  | 1 | **Too many images** | CEREBRAS `413 ContentTooLarge` "Number of image inputs exceeds maximum" (per-plan caps: Free 2 images/10 MiB, Developer 10); HUNYUAN `InvalidParameter.ImageCountLimitExceededError`; STEPFUN `400` (count); KILOCODE `413` (20 MB — "most commonly… many large inline images (base64 `image_url` parts)" in replayed history); REQUESTY `413` (50 MB chat — "drop older base64-image turns"); NANOGPT `413` (website host ~4.5 MB vs direct 32 MiB); IONOS `413 RESOURCE_LIMIT_ERROR`; ARK `429 ModelAccountIpmRateLimitExceeded` (images-per-minute — a **fifth** limit dimension) | relayed verbatim (None scope); the bridge's own 32 MiB cap pre-empts only bodies above it; no count check, no trim | Survives in the sense that nothing is benched — but the agent **cannot fix the cause**: it replays the same image-heavy session and hits the same wall forever. The corpus names the remedy ("drop older image turns"); the surface never says it |
  | 2 | **Image over the size cap / dimensions / format / base64** | DASHSCOPE+DASHSCOPEINTL `400` (`image_size_exceeded`, `image_file_size_exceeded`, `invalid_image_url`, `invalid_image_format`, `invalid_image_base64`, `image_token_mismatch`, `image_cache_id_mismatch`); OPENROUTER `400 image_too_large` ("maximum file size or pixel dimensions"); CEREBRAS `413` ("Image dimensions {w}x{h} exceed the 15000px per-side limit"); AIMLAPI `400 invalid_image` (refused **by the decision model** — "resize it on your side"); 11 families document base64 failures | relayed verbatim; no base64 validation on the request path (mediafix does it only on the DB-repair path) | Same as class 1 — relayed truth, no exit named |
  | 3 | **Prompt over the token ceiling / context overflow** | DASHSCOPE `400 context_length_exceeded` ("getInputTokenNum() must be smaller than max_model_seq_len_"); ARK `400 OutofContextError` ("Total tokens of image and text exceed max message tokens" — image+text **combined**); NANOGPT `400 context_length_exceeded`; KIMICODING `400` (single-request token limit; total message size over 2 MB); ANTHROPIC's 400 validation family | relayed verbatim; the bridge **knows** the model's context window (`CatalogEntry.context`) and checks nothing against it | The worst survivor of all: an overflowed session can **never** succeed as-is, the agent resends the same overflow, and no surface says "trim the conversation" |
  | 4 | **Unsupported parameter for a specific model / parameter ranges** | DASHSCOPE `400 invalid_sampling_config` (`max_new_tokens must be greater than 0`), `Temperature should be in [0.0, 2.0)`, `top_p (0.0, 1.0]`, `n [1, 4]`, `seed` range; NANOGPT `400 tool_choice_unsupported`; KIMICODING `400` (thinking explicitly disabled on K3.1 Pro; `reasoning_content` missing from an assistant tool-call message while thinking is on); GEMINI per-model generation constraints | relayed verbatim; no per-model parameter stripping or range checking | Relayed truth; the agent must know the model's parameter surface — which the tool never tells it |
  | 5 | **Wrong content type / endpoint shape** | NANOGPT `400 unsupported_batch_input`, per-endpoint multipart/file limits; Gemini surface answers its own 400 for non-JSON | relayed / bridge's own 400 | Survives; minor |
  | 6 | **Malformed base64 / media** | DASHSCOPE `400 invalid_image_base64`; KILOCODE `413` (base64 `image_url` parts); 11 families | relayed; mediafix handles base64 only inside crush.db repair | Survives via relay; the DB-side handler proves the fleet knew the class and never carried it to the request path |
  | 7 | **Model not enabled on the account** | DASHSCOPE `400` "The product is not activated, please confirm that you have activated products… activate the model in the Model Square first"; STEPFUN `400` "the model does not exist or there is no permission"; **22 families** document not-activated/no-permission states | 400 → relayed as a caller error; 403/404 variants → Account/Model bench per D-018 | The operator action ("activate in Model Square") is in the provider's wording, so the client can see it — but the tool's classification files an **operator action** under "the caller's to fix", and nothing on the status surface escalates it (rule 51) |
  | 8 | **Content-moderation rejections** | **22 families.** STABILITY `403` "flagged by content moderation" — "PERMANENT REJECTION of the content, **not a limit**… not the `429` rate-limit path"; NANOGPT `400 content_policy_violation` ("needs different content, not a wait"); ARK `400 OutputImageSensitiveContentDetected.DeepFake` (output moderation); AIMLAPI decision-model image refusal | **403 → `is_auth_failure` (401..=403) → Account bench 30 s** — a per-request content verdict benches the whole account as a "provider limit", and the client answer says "provider limit until X" (rule 43: the named cause is false); 400 variants relay | STABILITY-style accounts are benched for the agent's content; the agent retries the same content (corpus: "Do not retry the same content"); the bench misdescribes the cause |
  | 9 | **200 with a partial answer** | BEDROCK output-TPM quota "stops generation with a finish reason indicating the cutoff" (200, partial); GEMINI generation errors at *"any status, body code"* (`malformed_function_call`, `too_many_tool_calls`, `no_image`, `missing_thought_signature`, `unexpected_tool_call`); NANOGPT `200 empty_response` | any JSON object = completion = **success** (`note_success` on 2xx) → relayed, bench cleared, `finish_reason` unread on the chat surfaces | The agent receives a silently truncated answer or an error-shaped 200 relayed as a success; the degraded account's bench is cleared by its own failures |
  | 10 | **Tool-call shape / sequence** | DASHSCOPE `400` (`messages with role "tool" must be a response to a preceeding message with "tool_calls"`); KIMICODING `400` (duplicate function name); GEMINI `unexpected_tool_call` ("ensure tools are declared on every request — the API doesn't store tool declarations between requests") | the sanitizer fixes the arguments **string** only; layout/sequence/declaration rules unchecked → relayed | Relayed truth; a replayed session with a sequence violation fails identically every turn |
  | 11 | **Empty input** | DASHSCOPE `400` "Input token number is 0" / `BadRequest.EmptyInput`; NANOGPT `empty_response` | `invalid_conversation` rejects the empty messages array — **the one payload check that exists, and it is correct**; empty-but-present content is not checked | Survives |
  | 12 | **Thinking-mode × transport coupling** (unlisted — found) | DASHSCOPE `400` "`parameter.enable_thinking must be set to false for non-streaming calls`", "This model only support stream mode", "The value of the enable_thinking parameter is restricted to True"; KIMICODING K3.1 Pro thinking constraints | relayed; the bridge knows the request's `stream` flag and the model, and couples nothing | Relayed truth |
- **Unlisted classes the audit found** (the operator's floor; these are the
  "certain there are more" — each is a corpus fact no code path can act on):
  1. **Images-per-minute as a limit dimension** (ARK IPM 429) — the code has
     RPM/TPM/concurrency-shaped thinking at best; an IPM limit benches the
     pair on the 429 (which happens to work) but nothing can say *why*.
  2. **Image+text combined token counts** (ARK `OutofContextError`) — an
     image-only-looking request fails on total tokens; a pre-check that counts
     text tokens alone would miss it entirely.
  3. **Pixel-dimension limits** (CEREBRAS 15000 px per side) — neither count
     nor bytes catches these.
  4. **Decision-model image screening** (AIMLAPI `invalid_image` — "refused
     by the decision model"; mediafix exists precisely for NIM screening
     errors) — content-level image rejection, distinct from format/size.
  5. **Output-side moderation** (ARK DeepFake detection; GEMINI output
     defects) — rejections of the *answer*, arriving as 400 or as 200+error;
     class 9's success bookkeeping hides them.
  6. **Model output defects** (GEMINI `malformed_function_call`,
     `missing_thought_signature`) — "retry or fix the request's tools/schema;
     not a limit": a class where the *model* misbehaves and the fix is the
     request's tool declarations.
  7. **Stateless tool declarations** (GEMINI `unexpected_tool_call` — "the
     API doesn't store tool declarations between requests") — a client that
     declares tools once and replays will fail; nothing in the tool warns.
  8. **Model-activation state as a 400** (DASHSCOPE Model Square; 22
     families) — an operator action wearing a caller-error's clothes.
  9. **Host-specific body limits** (NANOGPT: website host ~4.5 MB vs direct
     32 MiB, "enforced on both compressed and decompressed bodies") — the
     same family has two limits by host; the bridge has one constant.
  10. **URL-fetchable image requirement** (STEPFUN "the image cannot be
      downloaded"; KIMICODING unsupported image URL) — the *provider* fetches
      the URL and fails; the bridge cannot pre-validate (nor should it), but
      no surface explains the class.
  11. **Audio/video/file input gates** (DASHSCOPE `InvalidFile.*`,
      `Audio.DurationLimitError`, `InvalidImage.NoHumanFace`, FacePose/FPS/
      Resolution checks) — vision-model input screening far beyond images.
  12. **The bridge's 32 MiB cap is stricter than documented provider
      limits** for large-body endpoints: ANTHROPIC Messages accepts 128 MB,
      REQUESTY chat accepts 50 MB — bodies the provider would take are
      refused by the bridge with its own 413. (The cap is the bridge's
      contract — rule 11 demands a 413 on oversized bodies — but the corpus's
      per-family caps are invisible to it, and the cap is a module constant
      while rule 46 says the user can turn every part of the tool off and
      tune it.)
  13. **Session replay amplification** — the dominant real-world failure mode
      per the corpus itself (KILOCODE: 413s "most commonly happen when a
      conversation history contains many large inline images"): agents replay
      growing histories, so payload limits are hit by *accumulation*, not by
      one bad request. Every class 1-3 verdict compounds per turn.
  14. **200-with-error-object clears the bench** (finding 6 above) — a
      degraded account that answers errors at 200 is recorded as healthy
      forever; the `carries_completion` doc never mentions the consequence.
- **Why the session-survival question matters here:** payload errors mostly
  classify as `None` (caller's to fix) → relayed → nothing benched → the
  family stays healthy. In that narrow sense the session "survives". But the
  agent's actual experience is a loop it cannot exit: the same payload fails
  identically every turn, the bridge's answer is the provider's raw wording
  with no named action, and the tool — which knows the context window, the
  modalities, its own cap, and (on the DB side) how to strip images — adds
  nothing. Two classes actively make things worse: moderation-403 benches a
  healthy account for a content verdict (rule 43's named cause is false), and
  200-with-error clears the bench on a degraded account. Rule 16 ("never burn
  a provider call on a request the bridge can reject itself") is half-honoured:
  the bridge rejects unparseable bodies and oversized bodies, and forwards
  every payload it could have judged with the knowledge it already holds.
- **Rules engaged:** 16 (reject what the bridge can judge), 43 (the
  moderation-403 answer names a false cause), 51 (the corpus names exact
  actions and destinations — "activate in the Model Square", "drop older
  base64-image turns", "raise or remove the spend limit" — and no surface
  reports them), 38 (capability is probed — the probe cannot learn payload
  facts from a 16-token text ping, and the gate that would carry them is
  orphaned), 33 (a complete module with no caller is not shipped:
  `capability.rs`; a handler wired to the wrong surface is not shipped:
  `mediafix`), 8/39 (the fix must be data — the caps are per family × per
  plan × per endpoint: 2 vs 10 images, 2 MB vs 20 MB vs 50 MB vs 128 MB; no
  branch-per-family may carry them), 46 (the 32 MiB cap is a module constant
  while "the user can turn every part of the tool off" is the rule).
- **Evidence:** corpus counts by grep over `rust/docs/providers/*/status-codes.md`
  (413: 66 families; 422: 58; moderation/content-policy/safety: 22;
  not-activated/no-permission: 22; base64: 11) — the scan is class-based, see
  *Doubts* for its limits. Code facts are symbol citations read against the
  current tree (omega-bridge sources last edited 2026-12-16 20:56). Behaviour
  under test is pinned by the green run logged for D-018 (build box,
  2026-12-17 02:40, `test omega-bridge --lib` 182/0 — which covers
  `carries_completion`'s narrowness, the relay-verbatim behaviour and the
  rotation scopes this entry reads). Nothing was built or tested on the
  workstation; the service was not touched.
- **Doubts, tangents and things set aside (the operator asked to hear them):**
  1. **The scan is grep-based.** I mined `status-codes.md` by class vocabulary
     and read ~25 families' files in full or part. `behaviours.md` and
     `messages.md` also carry payload facts (the image-limit grep hit
     ARK/CEREBRAS/GEMINI/HMS/MINIMAX behaviours) and are **not** fully mined;
     a family documenting its payload limits only there, or only in Chinese
     originals, could hide from this audit. The per-family matrix is the fix
     lane's working list; my class enumeration may under-count families.
  2. **The moderation-403 blast radius is narrower than the class suggests.**
     STABILITY is the confirmed 403-moderation family; ARK/NANOGPT moderate at
     400. The misclassification is real but I found one family, not ten.
  3. **The 32 MiB over-rejection is speculative in impact.** ANTHROPIC's 128 MB
     Messages limit and REQUESTY's 50 MB are documented, but I did not verify
     that any real client sends bodies in that range (Crush with images could;
     no live evidence this session). The divergence is corpus-vs-code, not
     observed-in-the-wild.
  4. **Heal vs reject is a genuine design question, not a free fix.** The
     corpus's remedies ("drop older image turns", "resize it on your side")
     are advice to the *caller*. If the bridge auto-trimmed images from a
     request it would be rewriting the user's conversation — rule 40 ("the
     tool never rewrites what it does not own") cuts against auto-heal. My
     recommendation (below) is pre-reject-with-named-action, not auto-heal;
     the operator may rule otherwise, and the mediafix precedent (the tool
     *does* strip images — from stored sessions, as repair) shows the project
     has already made this tradeoff once, in the other direction.
  5. **`max_tokens_complaint`'s markers are loose.** "minimum" and "too low"
     can match unrelated errors (a moderation message mentioning "minimum");
     each misfire costs one extra provider call (the bumped retry) on the
     probe path. Minor, probe-side, noted.
  6. **The probe creates the complaint it self-heals.** `probe_chat` sends
     `max_tokens:16`; providers with a higher minimum answer a complaint; the
     probe bumps to 1024. The 16 is Go's number (`bumpMaxTokens` parity) —
     carrying it forward keeps the self-heal exercised, which may be the
     point; flagged, not judged.
  7. **mediafix mutates user session history.** Stripping images at 2+ is
     repair semantics the Go original shares, but it is still the tool
     deleting the user's images from stored sessions — rule 40 tension
     recorded, not filed (the software lane owns crush.db behaviour).
  8. **The `invalid_conversation` error text over-promises** ("{role, content}
     objects" — content is never checked). A client reading that message
     believes content was validated. Small, but it is exactly the
     doc-claims-what-code-lacks shape rule 24 names, inside the bridge's own
     answer.
  9. **Whether `CatalogEntry.context` is trustworthy.** The bridge ingests it
     from provider metadata; if a provider publishes a wrong window, a
     pre-rejection built on it would refuse valid requests. Any pre-check must
     carry the source (the `capability.rs` `Fact` design — provenance per
     value — is the right shape; it is orphaned, not wrong).
  10. **I did not re-audit D-018's findings against this axis.** The two
      entries interact (a spend-cap 429 and an image-count 400 can arrive for
      the same request; the classification order decides which truth the agent
      sees). The fix lane must decide the interaction, not discover it.
- **Recommended next:** the fix lane adds a payload-judgement layer to
  `prepare_chat`/`forward_chat` as **data** (rules 8/39): per-family payload
  facts (image count/size/dimension caps, token ceilings, parameter ranges,
  moderation statuses, activation-state codes) in the seeds/probe-shapes
  shape — not branches. Minimum viable, highest-value first: (a) moderation-403
  stops benching the account (the corpus says it is "not a limit"); (b) the
  bridge's own answers name the corpus's actions when it can (context window
  known → "this conversation exceeds the model's N-token window; trim it";
  modality known → "this model accepts text only"); (c) `note_success` stops
  counting 200-with-error-object as a bench-clearing success; (d) the orphaned
  `capability.rs` gets wired (D-013) so probed facts can gate registration —
  models with known payload constraints stop landing in client configs
  unannounced; (e) the 32 MiB cap becomes a tunable or is justified against
  the documented caps. Auto-heal (trimming images) only on the operator's
  ruling, given rule 40. No deploy (standing order 4).
- **Verification (required to close):** hermetic tests per class, loopback
  answering the corpus's verbatim bodies (rule 26): a moderation-403 that does
  not bench the account and whose client answer names the content verdict; a
  200-with-error-object that does not clear the bench; an over-context request
  against a catalogued context window that is refused with the window named;
  an image-count request against a family with a documented cap refused with
  the cap named; the existing pins (`invalid_conversation`'s tests,
  `carries_completion`'s, the scenario module) updated deliberately in the
  same commit where behaviour changes. `./rust/remote-test.sh test
  omega-bridge --lib` green on the build box, logged below.
- **Fix Log:** *(empty)*
- **Critic verdict:** *(pending — this entry is the audit's finding; the
  current state is REJECT: the payload axis is documented across 66+ families
  and the code judges none of it beyond shape and a 32 MiB constant — on a
  tree whose suite is green, so the behaviour is real, not a stale read)*

---

## Disputes

### X-001 — MCP topology: threaded single instance vs process-per-client vs daemon-hosted
- **Status:** RULED (operator: "take the recommended path", 2026-12-16 ~15:20 —
  daemon-hosted, option (c); implemented source-only, see D-001 Fix Log)
- **Origin:** operator, seq 4644: *"we use multithread to handle jobs without
  conflicts but in this case would it be a better approach to have it on
  another process."* The question: the 8092 single-instance design serves many
  clients with threads inside one process (and D-001 shows where that broke).
  Is a separate process per client better?
- **The options, honestly:**
  - **(a) Fix the threaded single instance** — make the instance also serve
    its launcher's stdio. Minimal diff; keeps one shared catalog/roster/bench
    state. But: the instance's lifetime is still tied to whichever client
    launched it first — that client's death orphans every joiner; the
    stdio+TCP dual-serving path is new complexity; and the design remains an
    invention with no Go counterpart (rule 33's warning about undocumented
    seams applies to inventions that drop behavior).
  - **(b) Process-per-client (Go's model)** — every `bridge mcp` serves its
    own stdio directly; no port, no join. Pros: simplest, robust (client
    lifetime == process lifetime), matches the MCP ecosystem norm and the Go
    reference. Cons: N processes each build and refresh their own catalog
    (memory and provider load multiply by client count); shared bench/rotation
    state is lost per process; cold start re-probes.
  - **(c) Daemon-hosted MCP (the critic's leaning)** — the daemon (already a
    system-tied service, rule 1, already holding the bridge, catalog, roster
    and rotation state) grows an MCP listener (unix socket preferred: no port
    contention, file-permission access control). `bridge mcp` becomes a thin
    stdio↔socket proxy — **the `join_instance` machinery already exists and
    works**; the fix is pointing clients at a stable host instead of a
    client-launched instance. Pros: lifetime bound to the service (survives
    every client churn — the root defect class dies), one catalog, shared
    bench state, joiners work by construction. Cons: clients need the daemon
    running (it is the system service — rule 1 says it always is); one more
    listener to secure and test; a genuine departure from Go's topology that
    must be documented where it is (rule 6's uniqueness clause).
- **The critic's reasoning toward the leaning:** the D-001 defect is a
  *lifetime* defect — a process that is both instance and client dies with
  its client. Options (a) patches the symptom inside the same flawed lifetime
  model; (b) removes the sharing that motivated the invention; (c) keeps the
  sharing and moves the lifetime to the one process the operator already
  guarantees is up (rule 1). That is the closest thing to "the perfect path
  personified" available today — but it is a topology change, so per rule 57
  the collision with Go parity is surfaced, not resolved silently.
- **Decision test (whatever the operator rules):** the chosen topology must
  pass D-001's stdio test **and** a new lifetime test: instance survives the
  death of the client that created it, and a second client launched after
  gets served. Under (b) the lifetime test is vacuous (each process is its
  own) and the shared-state cost must be measured instead (cold-start time,
  provider request count per refresh).
- **Fix Log:**
  [2026-12-16 ~15:40 WAT] agent=critic (this session) lane=bridgemcp.rs + cli.rs
  RULING: operator "take the recommended path" — option (c), daemon-hosted.
  IMPLEMENTED (source-only, no deploy): `start_mcp_surface` + `StartedMcp` host
  the surface in the daemon's `run` path beside `start_bridge`; `serve_launcher_
  stdio` makes the client-launched fallback serve its own stdio (D-001); clients
  join the daemon's long-lived instance via the existing `join_instance` proxy.
  The lifetime defect class (instance dies with its launcher) is gone: the
  daemon outlives every client (rule 1). Decision test pending the gate run
  (D-002): stdio-answered + instance-survives-launcher-death.
- **Critic verdict:** RULED and implemented source-only (standing order 4: no
  deploy). Closure of the decision test waits on D-002's gate run.

---

## Verification Log

Append-only record of every gate/test run the critic orders, with the tree
state it ran against. Nothing closes on an unlogged run.

| When (WAT) | Tree | Command | Result |
|---|---|---|---|
| 2026-12-16 ~13:05 | HEAD `6e18ddc` + D-003 items | *(none run — host load 31-40 blocks heavy runs, rule 53; see D-002)* | deferred |
| 2026-12-16 ~13:11 | HEAD `6e18ddc` (pre-fix) | rust-analyzer / rustc-frontend diagnostics on `omega-autosvc` | **red**: `bridgemcp.rs` test code 3 error classes (E0505 @3316, E0308 @3351, E0277 ×8 @3581-3718 → D-009); `clients.rs:2452` E0308 (fleet lane); `classify.rs` 4 unused-var warnings |
| 2026-12-16 ~13:14 | HEAD `6e18ddc` + critic's D-009 fix | rust-analyzer / rustc-frontend re-check of `bridgemcp.rs` | **0 errors** on the file (all three classes cleared). Residual `{unknown}` @3357 is a native-inference artifact from the fleet's broken `omega-bridge` dep; `omega-bridge/server.rs` E0599 `bench_key` ×3 (fleet lane, 13:15) blocks a clean `cargo` run |
| 2026-12-16 ~15:40 | HEAD `6e18ddc` + D-001/D-010 fixes (daemon-hosted MCP, stdio arm, tuple destructure) | rust-analyzer / rustc-frontend re-check of `bridgemcp.rs` + `cli.rs` | **0 errors** on both files I edited. Residuals are stale-analysis artifacts only: `bench_key` E0599 ×3 (it is defined at server.rs:1864 in `impl Server` — the pass is out of sync) and `{unknown}` E0308 @3552 (native inference cannot resolve `incoming()`'s Item type while the dep analysis is stale; the destructure is the file's own original idiom). `cargo` still barred: host load ~54 on 4 cores, ~1.1 GB free (rule 53) |
| 2026-12-16 ~11:00 *(inherited)* | pre-commit tree | `rust/verify-port.sh` | green (exit 0) — predates HEAD, does not certify it |
| 2026-12-16 ~20:20 | HEAD `6e18ddc` + uncommitted WIP (confirmation audit) | `cd rust && TMPDIR=$PWD/target/tmpx cargo check --offline --jobs 1 -p omega-settings` | **green** — exit 0, 7.35 s, 1 warning (dead code `set_int32` at decode.rs:308 + 3 manifest-key warnings). The 23 E0609s are fixed and compiler-verified; the env.rs:259 region is now the removal comment |
| 2026-12-16 ~20:30 | same | `cd rust && TMPDIR=$PWD/target/tmpx cargo check --offline --jobs 1 -p omega-autosvc` | **red** — exit 101, **31 lib errors** (writers/ ×27, recovery/ ×4; inventory in D-011), 5 warnings. The crate's whole dependency closure compiled clean first. Output: `/tmp/autosvc-check.txt` |
| 2026-12-16 ~20:40 | same | `cd rust && TMPDIR=$PWD/target/tmpx cargo check --offline --jobs 1 -p omega-autosvc --all-targets` | **red** — same 31 lib errors; the test targets were never evaluated (blocked behind the failing lib). Output: `/tmp/autosvc-alltargets.txt` |
| 2026-12-16 ~20:45 | same | `cd rust && TMPDIR=$PWD/target/tmpx cargo check --offline --jobs 1 -p omega-config -p omega-cmd-api` | **green** — exit 0, 7.28 s |
| 2026-12-16 ~20:44 | standalone probes (no project build; rustc 1.100.1, Arch rust 1:1.100.1-1) | (1) `TcpListener::incoming().next()` bound to `Some(Ok(connection))` then typed against `()`; (2) exact mirror of bridgemcp.rs:3551-3578's test code (bind → match → `set_read_timeout` → `read` → `write_all`) | (1) rustc answered "expected `()`, found `TcpStream`" — `incoming()` yields `io::Result<TcpStream>` on this toolchain, NOT a tuple; (2) compiled clean, exit 0. Verdict: the current bridgemcp.rs:3552 code is correct and the rust-analyzer E0308 there is false (D-014) |
| 2026-12-17 ~02:40 | HEAD + uncommitted WIP (provider status audit, D-018) | `OMEGA_BUILD_HOST=… ./rust/remote-test.sh test omega-bridge --lib` — **build box**, not the workstation (the operator's 2026-12-17 prohibition) | **182 passed, 0 failed, 65.30 s** — the classification pins (`every_documented_provider_error_shape_is_read_and_classified`, `a_limit_status_scopes_the_bench_and_a_caller_error_benches_nothing`, `a_code_as_a_string_and_a_code_as_a_number_both_classify`), the whole scenario-test module (defect pins E3/E4b/R3/S1/B2, `p19_…`, the 402 end-to-end). D-018's divergences are therefore the behaviour of a green tree. Build-box target now 1.1 G, disk free 7.2 G (the script's own report; `reclaim` is a separate deliberate step, not run) |

---

## Change Log (for this file)

| When (WAT) | Change | Reason |
|---|---|---|
| 2026-12-16 ~13:10 | File created; protocol, snapshot, D-001..D-008, X-001, verification log seeded | Operator instruction seq 4644; resuming the interrupted session `ses_d824627c8ffe76SSRL202Cq3EV` at its stop point |
| 2026-12-16 ~13:16 | D-009 added (committed broken test code, fix applied, cargo verification pending); snapshot tree section, D-002, and the verification log updated with the 13:05-13:15 fleet activity and the red-then-clean rustc diagnostics | The audit found what it exists to find: HEAD's `bridgemcp.rs` test suite does not compile, and the fleet's `server.rs`/`clients.rs` edits are moving the tree under the audit |
| 2026-12-16 ~15:45 | X-001 RULED (operator: daemon-hosted) and implemented source-only (D-001 fix log); D-001 → FIX-PROPOSED with the stdio arm + `start_mcp_surface`/`StartedMcp` + `cli.rs` wiring and two hermetic tests; D-010 added (the fleet's 14:29 test restructure bound a tuple and broke compilation — critic fixed the destructure); verification log + change log updated | Operator "take the recommended path"; the implementation landed while the fleet's own restructure had re-introduced a compile error the audit caught and fixed |
| 2026-12-16 ~20:50 | Confirmation audit: **D-011** (omega-autosvc does not compile — 31 compiler errors, the crate's first-ever type-check), **D-012** (audit of the nine completion claims made 2026-12-16: 0 CLOSED, 9 REJECTED, each with its evidence and partial substance), **D-013** (probe gate unwired — `capability::gate` has zero callers; rule 24/33), **D-014** (four rust-analyzer diagnostic classes verified FALSE against source and compiler — CLOSED), **D-015** (X-001's lifetime decision test does not exist); correction note on D-010 (the tree's current non-destructure form is compiler-verified correct; the ledger's tuple premise was wrong); notes on D-002 (red state now concrete) and D-003 (descriptor.rs now wired but the tree is red); verification log gained five runs/probes | The operator's confirmation mandate: verify every completion claim against the tree and the compiler; the first cargo run on omega-autosvc in the project's history rejected all nine of today's claims at once |
| 2026-12-16 ~23:55 | **Two corrections, both against the audit's own findings.** (1) D-010's premise was that `TcpListener::incoming()` yields a tuple; std documents `impl Iterator for Incoming { type Item = io::Result<TcpStream>; }` and a rustc probe confirmed the bare form compiles while the tuple form produces exactly the diagnostic D-010 cites — so the ledger would have steered an agent into *introducing* the bug it describes. (2) **D-016**: the two "dead config paths" reported as verified-with-citations do not exist in either tree (below). **D-011 CLOSED** by `domina-compile-omega-autosvc`: `cargo check -p omega-autosvc` → 0 errors in 18.76 s, and `cargo test -p omega-autosvc --lib` → 569 run / 505 passed / 62 failed, the crate's first-ever test execution. The 62 are logged as **D-017** | The audit exists to catch this. Two of its own findings were wrong and are corrected here rather than left standing, because an agent acting on D-010 would have written a compile error and an agent acting on D-016 would have "fixed" code that was never broken |
| 2026-12-17 ~02:45 | **D-018 added** — the provider status audit (the operator's "verify the 100+ providers' implementations" mandate): the corpus's hard-block conditions (spend caps, plan/subscription ceilings, credit exhaustion, quota windows, revoked/scoped keys, enterprise-plan expiry) are all treated as retryable by the bridge classification; the discriminators (`error.details.error_code`, `x-should-retry`, `reset_at`, `limit_source`, per-family 429 code sets) are on a path the classifier cannot read — `limit_scope_with_body` never fires for a status the bare table resolves, and for 429 the bare table always resolves; the recovery layer holds the right vocabulary (`detect_provider_quota_exhausted`) on the artifact-sweep side of the decision; `ForwardError::Limited` found unreachable; one source-verified parse edge (`parse_http_date` pre-1970 dates). Evidence: build-box run `test omega-bridge --lib` → 182/0 green — the divergences are the behaviour of a green tree. Verification log updated | Rule 51's unfinished requirement on the provider surface, judged against the corpus the port's own research wave produced; citations are symbol+behaviour per D-016's lesson; nothing built or tested on the workstation per the operator's 2026-12-17 prohibition |
| 2026-12-17 ~03:05 | **D-019 added** — the payload-shape audit (the operator's second provider axis, his examples a floor): the bridge validates message shape and a 32 MiB constant and nothing else — no image counts/sizes/dimensions, no base64, no token ceilings (while `CatalogEntry` carries the context window unused), no per-model parameters, no moderation distinction (STABILITY's moderation-403 benches the whole account as a "provider limit" — rule 43's named cause is false), no partial-answer annotation (`finish_reason` unread on the chat surfaces; 200-with-error-object counts as success and clears the bench). 12 classes tabled with family citations; **14 unlisted classes found** (IPM limits, image+text combined tokens, pixel limits, decision-model screening, output moderation, model-output defects, stateless tool declarations, activation-state 400s, per-host body limits, URL-fetch requirements, audio/video gates, the 32 MiB cap stricter than ANTHROPIC's 128 MB/REQUESTY's 50 MB, session-replay amplification, bench-clearing successes); the tree's only payload handler (`mediafix`, strip base64 at 2+ images) is wired to the DB-repair surface, not the request path; `capability.rs` orphanage gets its full cause (the probe's 16-token text ping cannot learn payload facts). 10 doubts/tangents recorded for the operator to adjudicate, incl. the heal-vs-reject design question rule 40 raises | The operator: "implement handlers for all these edgecases… im certain there are more" — finding the unlisted ones is the mandate; corpus scan (66 families document 413, 58 document 422, 22 moderation, 22 activation, 11 base64); citations symbol+behaviour; evidence current (omega-bridge unedited since the 02:40 green run) |

## D-016 — the two "dead config paths" do not exist in either tree

**Reported:** two config paths the tool reads that no client ever reads — a `CRUSH_*` environment override for Crush and `KIRO_CONFIG_DIR` for Kiro — "confirmed against the clients' own source" with a citation to Go's `clients.go:297-306` and `clients.go:1519-1527`, plus "~11 places across three files" in the Rust tree that hardcode the wrong path.

**Verified false, in both trees:**

| Claim | What the tree actually holds |
| --- | --- |
| `CRUSH_*` env override at `clients.rs:89` | **No such override.** `grep -rn 'CRUSH_"'` over the whole crate finds only `CRUSH_BEGIN` / `CRUSH_END`, the managed-block markers at `clients.rs:33-34` — unrelated to path resolution. |
| `KIRO_CONFIG_DIR` | **Absent from both trees.** `grep -rn 'KIRO_CONFIG_DIR'` over `rust/crates/omega-autosvc/src` and `omega/internal/autosvc/*.go` returns nothing. |
| Go `clients.go:297-306` | Those lines are `ChatGPTAccounts` deduplication (`taken[provider.ID]`, `sort.Strings(ids)`), not a Crush override. The file is `omega/internal/autosvc/clients.go`, not `internal/clients/clients.go`. |
| "~11 places across three files" (`clients.rs:89, 743, 1461, 2190, 2472, 2686, 2992, 3220, 3428, 4039, 4081`) | **The cited file is a different file.** `writers/crush.rs:54` resolves the path with `Descriptor::resolve(entry, home, platform)` and then retargets only the *filename* to `crush.json` (`crush.rs:55-57`). The directory comes from the **settings entry**, which is what rule 39 requires. No environment override exists to be dead. |

**What is actually true:** `writers/crush.rs:72-88` carries the real and *correct* Crush hazard — a `crushrc` sibling in the same directory outranks the `crush.json` this module writes, and a project `.crushrc` outranks every global write. It is detected and logged at the moment of the write, citing `beh:crush:15-22`. That is a genuine documented hazard, correctly handled. It is not a dead path.

**Consequence:** no agent should "fix" these. Had one acted on D-016 it would have either invented an override mechanism the contract does not ask for, or removed working settings-entry resolution.

**The pattern worth naming:** this is the second time today an audit finding proved wrong on inspection, the first being D-010's `incoming()` premise. Both cited **line numbers**, and a line number is a claim about a file's history — the fleet edits these files continuously, so a citation that was true when written is stale by the time it is read. **Cite the symbol and the behaviour, not the line.**

## D-017 — the 62 failing tests, and what "compiles" does not mean

`omega-autosvc` compiles and its tests ran for the first time on 2026-12-16 ~23:50: **569 run, 505 passed, 62 failed, 2 ignored.** The 62 are not compile fallout — the agent that fixed the lib verified its own two `merge.rs` edits were behaviour-preserving before handing off.

They cluster in the **unfinished writer-unification refactor**: `writers::merge` (5, including a YAML writer emitting `model: gpt-6`, a **duplicate nested `mcpServers:`** on the second write, and a JSON merge producing text that **fails to re-parse**), `writers::render` (5), `clients` (4), `recovery` (3), `register`/`configcmd`/`env` (5), and the individual client writers, most reporting `the status reports instead of writing`.

The two most informative failures violate the merge discipline's own contract: a **second write must be a no-op**, and **written text must re-parse**. Both are rules `merge.rs` documents, and both are failing.

**The finding that outlives this entry:** `cargo check -p <crate>` green does **not** mean the crate's tests compile. `cargo test` builds `--cfg test`, which compiles the in-file `#[cfg(test)]` modules that `cargo check --lib` skips entirely — which is how **22 test errors hid behind a green `cargo check`** for this crate. Any status of the form "the lib compiles" is therefore incomplete: it says nothing about the test target. Report both, or report neither.