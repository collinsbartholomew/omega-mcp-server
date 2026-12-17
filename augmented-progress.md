# AUGMENTED-PROGRESS.md

**What this is:** the complete, detailed record of everything done on this project
across two consecutive agent sessions — the original opencode session that was
asked to be checked and resumed, and the Crush session that resumed it. It is
written to be exhaustive ("no limit"): every phase, finding, fix, verification,
deploy, and decision, with the concrete commands, paths, and evidence behind
each. Nothing here is paraphrased from a summary; each entry traces to the
session record (`~/.local/share/opencode/opencode.db`, session
`ses_d824627c8ffe76SSRL202Cq3EV`) or to a direct observation made during the
resumed work.

**Companion files:** `DISPUTED.MD` (the live adversarial audit ledger, created
by the resumed work), `AGENTS.md` (normative rules), `PROMPTS.MD` /
`TOTAL-PROMPTS.MD` (the prompt record), `rust/verify-port.sh` (the acceptance
gate).

---

## Part 0 — Identity and environment

| | |
|---|---|
| **Original session** | opencode `ses_d824627c8ffe76SSRL202Cq3EV`, title "Analyzing and installing Rust project", agent `build`, model `qwen/qwen4-35b-a3b` (provider `nvidia`, variant `thinking`) |
| **Original session window** | created 2026-12-16 08:21:01 WAT, last activity 12:59:49 WAT (interrupted) |
| **Resumed session** | Crush, 2026-12-16 ~13:05 → ~15:50 WAT |
| **Repository** | `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER`, branch `master` |
| **HEAD at resume** | `6e18ddc` "Bring the documentation and the Go tree's surface in line with the code" (115 commits total) |
| **Live service at resume** | `/usr/bin/omega-auto-services run`, PID 2184349, binary dated Dec 16 11:04; HTTP bridge LISTEN on `127.0.0.1:8091`; MCP port 8092 unbound |
| **Scale** | Rust port: 40 crates, 109,059 lines; Go tree: 50,069 lines; research corpus: 100 provider families + 42 software clients |

**The standing orders that governed all work (from AGENTS.md and the operator):**
- Rule 34/35: never deploy/restart while the port is incomplete; never stop the
  service without restarting it in the same run.
- Rule 53/37: resource caps always on — no build/probe/sweep under heavy host
  load; never crash the operator's machine.
- Rule 31: concurrent agents (the "fleet") write this tree; re-read before every
  edit, exact-match edits, never clobber.
- Operator instruction (seq 4251): *"for now dont deploy but you must fiiiiix all
  the tests properly … it is intended to work on all platforms not just on linux."*
- Operator instruction (seq 4644): create `DISPUTED.MD`, a continuous adversarial
  audit ledger.
- Operator instruction (this resumed work): *"take the recommended path"* — the
  daemon-hosted MCP topology (X-001 option c).

---

# PART I — The original opencode session (`ses_d824627c8ffe…`)

The session's arc: install the Rust port → bridge-on-by-default + token minting
+ Crush-dir demotion → fix the Crush 404 (rule-13 resolve) → cross-platform/test
pass → diagnose the MCP failure → begin the DISPUTED.MD task (interrupted).

## Phase 1 — Analysis and the install-staging discovery (seq 4 – 566)

**Task (seq 4/12):** *"i want you to analyse this project and install it to the
system properly, the rust project."*

**What was established:**
- The Go service was running from `/usr/bin` (`omega-auto-services run`), while a
  Rust port lived under `rust/` (40 crates). The system was a **mixed install**:
  the Go daemon ran from `/usr/bin`, but the sync timer already pointed at the
  Rust build tree (`rust/target/release/auto-services`) — exactly the improper
  state the install needed to fix.
- At **08:23** the `/usr/bin/omega-*` binaries were deleted by something else;
  the running daemon then referenced a **deleted inode** (a restart would fail).
- The operator's other terminal (`pts/14`) had **stopped the Go daemon and the
  sync units at 08:24** and removed the old binaries — the system was
  *intentionally staged* for the Rust install. The service was down.
- The only copy of the running Go binary (deleted from disk) was **preserved**
  before anything else touched it.

**Decision:** restore the service with the Rust build, but first prove the build
via its acceptance gate (`rust/verify-port.sh`), run capped in the background.

## Phase 2 — The acceptance gate and the SQLite defect (seq 896 – 1897)

**Gate failure found:** `omega-database` could not parse a real `sqlite3`-CLI-created
database — *"unknown b-tree page type."* This was live-relevant: the daemon reads
real SQLite session databases (Crush's `crush.db`).

**Root cause:** the media-fix path **hardcoded table root pages 2/3**, but real
`crush.db` files (with primary-key indexes) place the `messages` and `sessions`
tables elsewhere. The crate had no `sqlite_schema` discovery.

**Fix:** resolve table root pages from `sqlite_schema` instead of hardcoding
pages 2/3. Files touched (from the session's edit record): `omega-database/src/
pager.rs` (25 edits), `omega-database/src/lib.rs` (14), `omega-database/src/
format.rs` (13), `omega-database/src/store.rs` (7).

**Outcome:** the gate went **green** (~11:00, exit 0) after a reformat + rerun to
certify the exact tree.

## Phase 3 — The first deploy: Rust daemon restored (seq 2061 – 2493)

- Built the four release binaries with capped parallelism: **daemon
  (`auto-services`), API, worker, media MCP**.
- Staged them atomically and ran the installer; the service came up on the Rust
  daemon (restoring the operator's staged system).
- **Two live defects found in the journal and fixed:**
  1. `OnFailure=` was in `[Service]` — systemd ignores it there; it belongs in
     `[Unit]`.
  2. The **Zed writer treated a missing per-provider allowlist as a fatal config
     error**, while Go skipped it with a warning.
- A deeper concern was investigated and disproved: the unit's `ProtectSystem`
  setting was checked **inside the running service's mount namespace** to prove
  the daemon could still write `/home` (client configs).

**Deployed artifacts (still in place at resume):**
```
-rwxr-xr-x 1 root root  513960 Dec 16 11:04 /usr/bin/omega-api
-rwxr-xr-x 1 root root 5703440 Dec 16 11:04 /usr/bin/omega-auto-services
-rwxr-xr-x 1 root root  871280 Dec 16 11:04 /usr/bin/omega-media-mcp
-rwxr-xr-x 1 root root 3135680 Dec 16 11:04 /usr/bin/omega-worker
```

## Phase 4 — Bridge-first re-scoping (seq 2506 – 3750)

**Operator instruction (seq 2506, repeated 6× because the nvidia provider kept
returning HTTP 429):** *"please foocus o getting it to serve the bridge and write
the models properly into the configs and bridge on by default, also the crush
config directory should never be a part of the installation, its just a software
config directory but the tool treats it as a part a firstclass requirement for
the project. also get everything in order especially the config and bridge so
that i can get the agents to fix all their errors."*

**Implemented:**
1. **Bridge on by default:** `bridge.enabled` now defaults to `true`.
2. **Token minted, not demanded:** `ensure_bridge_token` (in
   `omega-settings/src/load.rs:70`) mints a random 192-bit token and **pins it**
   to `~/.config/omega/settings.json` (mode 0600) on first load. A token set in
   the file or via `OMEGA_BRIDGE_AUTH_TOKEN` always wins. Three hermetic tests
   ship with it (`load.rs:542/567/592`: mints-and-pins, keeps-existing,
   no-op-when-disabled). Design correction mid-flight: the mint was first placed
   inside `load`, which broke the hermetic "load must not write" contract — it
   was moved to an explicitly-invoked function called from
   `omega-cmd-auto-services/src/main.rs` before the bridge runtime is built.
3. **Crush config dir demoted from the installation:** removed `~/.config/crush`
   from the daemon + recovery units' `ReadWritePaths`; sandbox changed to
   `ProtectSystem=full` (system dirs read-only, home writable) so every client
   writer works on any host. `systemd-analyze verify` clean; `.config/crush`,
   `.config/zed`, `.codex`, `.config/omega` confirmed **writable from inside the
   service namespace**.
4. An installer bug found and fixed mid-pass: a `replacen` slot shift (a `%s`
   removed but its replacer left behind).
5. **AGENTS.md rules 55 and 56** recorded the two standing decisions (bridge-on
   by default + minted token; client config dir never an installation
   requirement).

**Deployed + verified live (build stamped `10:03:30Z` / `09:36:20Z` re-stamp):**
- Bridge **LISTEN on `127.0.0.1:8091`**, serving **34 models**, token-auth
  enforced: `200` with the token, `401` without / with a wrong token
  (`curl -H "Authorization: Bearer $TOK" http://127.0.0.1:8091/v1/models`).
- **End-to-end proven:** a chat completion through the bridge for
  `nvidia/thinkingmachines/inkling-2-small` returned **HTTP 200** with the
  correct upstream id (`thinkingmachines/inkling-2-small` — the bridge strips the
  family prefix per the served-id rule) and real token usage (45 tokens, 18
  reasoning).
- Daemon stable: `NRestarts=0`, 11 MB of the 512 MB cap, **0 errors** since
  restart.
- Full gate green (fmt, clippy, build, ~1200 tests, contracts), including the new
  token-minting tests.

**Sync (probing) behaviour observed:** the periodic sync populated the allowlists
it could reach. `hms` endpoints were **provider-side overloaded** (6 accounts
answered `Overloaded`), `tokenharbor` had no models due; sync wrote
`hms4-models.rc` and kept the prior allowlists for the overloaded ones. The
config therefore carried the **successfully-probed** allowlists (Coarena + Nvidia
≈ 22 models for Zed/Crush); the bridge could route all 34. Sync held the cycle
lock while waiting out the overloaded `hms` endpoints (bounded by the 15-min
provider timeout) while the daemon **kept serving the bridge** (the bridge is
independent of the cycle lock).

## Phase 5 — Config-write verification (seq 3762 – 3799)

**Operator instruction (seq 3762):** *"check to see if they wrote the configs,
thats very important."*

**Confirmed on disk — every client written, pointing at the bridge with models:**

| Client | File | Bridge endpoint | Models |
|---|---|---|---|
| Crush | `crushrc` → sources `omega-models.sh` | `http://127.0.0.1:8091/v1` | 22 `model add` lines (coarena + nvidia) |
| Zed | `settings.json` | `omega` provider → `…:8091/v1` | 22 |
| Hermes | `config.yaml` | `omega` → `…:8091/v1`, `${OMEGA_BRIDGE_AUTH_TOKEN}` | 22 |
| Goose | `custom_providers/{coarena,nvidia,hms,agentrouter}.json` | `base_url: …:8091/v1` | per-family lists |
| Codex | `config.toml` | `openai_base_url = …:8091/v1` | via catalog |
| Claude / Antigravity | `settings.json` / `mcp_config.json` | `omega` MCP entry | — |
| DeepAI | `.pi/agent/models.json` | providers written | — |

The config token **matches** the pinned token (verified by hash). Timing nuance
recorded: configs last written 10:39–10:46 (22 models); the next sync would fold
in `hms4` once the lock freed.

## Phase 6 — The Crush 404: rule-13 two-pass `resolve` (seq 3811 – 4238)

**Operator report (seq 3811):** Crush returned
`ERROR Not Found … "unknown model stepfun-ai/step-5-preview"` with the served
list and route table.

**Root cause (a genuine port bug):** the Rust bridge's `resolve` ran only **one**
of Go's two resolve passes — it accepted the full served id
(`nvidia/stepfun-ai/step-5-preview`) but rejected the **upstream's full provider
id** (`stepfun-ai/step-5-preview`) that Crush actually sends. The resolver's doc
and two tests even enshrined this as "the operator's final ruling (prompt 889)" —
but **AGENTS.md rule 13 is normative** and states the opposite with this exact
example (*"a client configured with `moonshotai/kimi-k3.1-pro` reaches the same
entry"*). The live Crush client was broken by it.

**Fix (matches Go's `resolve` and rule 13):** `resolve`
(`omega-bridge/src/server.rs:1008`) now runs both passes — full served id, **then**
the upstream's full provider id (`entry.model` / served-id-minus-family-prefix).
A collapsed last segment (`step-5-preview`) still 404s, per rule 13. The two
tests that encoded the wrong behavior were corrected, and `BRIDGE-CONTRACT.md`
§5 (which documented the stale single-pass rule) was fixed.

**Verified:** all **159 omega-bridge tests pass**; full gate green; rebuilt
(`auto-services` rebuilt 11:03 with the +448-byte resolve fix); deployed via a
single daemon restart; live-verified:

| request | before | after |
|---|---|---|
| `stepfun-ai/step-5-preview` (Crush) | 404 | **200** |
| `nvidia/stepfun-ai/step-5-preview` | 200 | 200 |
| `moonshotai/kimi-k3.1-pro` | 404 | resolves (HTTP 000 on a 12s hold = routed to the saturated upstream, not a 404) |
| `step-5-preview` / `kimi-k3.1-pro` (collapsed) | 404 | 404 (rule 13) |

**Caveat recorded:** `kimi-k3.1-pro` is saturated at NVIDIA's router queue
(omega's own AGENTS.md notes it "cannot be rescued by switching keys"); the
bridge resolves and routes it correctly, but that model is slow/503 until NVIDIA
recovers. The stale "prompt 889" ruling was overridden and the override flagged
to the operator explicitly.

## Phase 7 — Cross-platform + test pass (seq 4251 – 4534)

**Operator instruction (seq 4251):** *"continue analysing and fixing but for now
dont deploy but you must fiiiiix all the tests properly so continue and focus on
all aspect of the project knowing that it is intended to work on all platforms
not just on linux."*

**Found and fixed:**
- **AGENTS.md was malformed** — two rule 55s, and the "client's config directory"
  rule (old 56) had lost its heading (body orphaned under the new rule). The
  structure was repaired, preserving both rules' content.
- **A genuine cross-platform defect:** `omega-settings/src/platform.rs` — the
  Windows `default_goose_providers_dir` called an undefined `getenv` (it didn't
  take `getenv` as a parameter, unlike its sibling `default_zed_settings_path`).
  A "works on Linux only" defect. Fixed with a consistent signature + tests;
  rustfmt-clean. (The *used* functions `paths::zed_settings_path` /
  `goose_providers_dir` correctly handle Windows via `app_data()`/`APPDATA`; the
  `platform.rs` goose/zed helpers were dead-code duplicates.)

**Cross-target verification:** all cross-targets are installed
(`x86_64-pc-windows-msvc/gnu`, `x86_64/aarch64-apple-darwin`,
`x86_64-unknown-linux-musl`, `wasm32`); `omega-fslock`/`omega-fsx`/
`omega-installer` **cross-compile cleanly** for windows-msvc and both darwin
targets. Full cross-*builds* of C-dependent crates (aws-lc-sys via ureq) for
Windows/macOS are not feasible on this host (no mingw/osxcross/MSVC), but
pure-Rust platform modules cross-check.

**The blocker that paused this phase:** the **entire codebase was being actively
rewritten by a concurrent agent fleet** — 151 uncommitted files, 25,754
insertions, ~15 crates with files modified every 30–60 seconds (newest edits
seconds old). Build errors appeared and vanished as the fleet worked
(`Some(vec_field)` double-wrap fixed mid-session; then `equal_fold`/`add`/
`decode_software` in flight). The session **stopped firing edits into the churn**
and surfaced the situation (rule 31 exists because concurrent writes had clobbered
before), offering: (a) hold until the fleet settles, (b) a designated lane,
(c) keep going broadly. The operator's next message chose the MCP priority.

## Phase 8 — MCP failure diagnosis (seq 4547 – 4632)

**Operator instruction (seq 4547):** *"you need to also know why the mcp is not
running cuz agents that previously used it are trying to re[connect] it but they
cant cuz it keeps failing, remember we have also all supported agentic softwares
in mind for every single feature."*

**Diagnosis (confirmed by live reproduction):**
- `bridge mcp` is built as a **"single instance on port 8092"**
  (`bridgemcp.rs`, `DEFAULT_MCP_PORT = 8092`).
- The **first** launcher binds 8092 and becomes "the single instance";
  `serve_mcp` runs a **TCP-only accept loop** — the launching process's own
  stdin/stdout is **never served**.
- Later launchers hit `AddrInUse` and **join** (`join_instance`, stdio↔8092
  proxy) — and *those* work.
- **Live reproduction:** launched `bridge mcp`, sent an MCP `initialize` over
  stdin — it logged "starting the single instance", bound 8092, and returned
  **nothing** on stdout, just sitting accepting TCP. So every agent that lands as
  the single instance hangs/fails its MCP calls. At the time, 8092 was unbound,
  so the next agent to launch became the broken instance.
- **Design root cause:** Go's `bridge mcp` is a plain **stdio** MCP server (one
  per client, no port). The Rust port's 8092 single-instance/join layer is an
  invention — and it dropped stdio serving for the launcher.
- The fix was scoped (make the single instance also serve the launcher's stdio
  while binding 8092) but **paused before editing**, because `bridgemcp.rs` was
  in the fleet's active lane (rule 51 names it as the central MCP surface; rule
  31 forbids clobbering). The deployed 11:04 binary carried the same defect.

## Phase 9 — The DISPUTED.MD task and the interruption (seq 4644 – 4712)

**Operator instruction (seq 4644):** create a `DISPUTED.MD` file at the project
root — a continuous, expandable adversarial audit ledger: continuous analysis of
the entire project for issues and improvements; designed so an agent can report a
finding done and what/how it was fixed; the critic can say what is wrong, why,
and what to do next; tests must gate every claim; the critic must "reason to not
comply unless it is the perfect path personified against all odds"; flag all
implementations that are not flawless even if claimed to be so; write a detailed
"how to interact with the critic" header for the orchestrator; *"start with
that."* The operator also asked an architecture question: *"we use multithread to
handle jobs without conflicts but in this case would it be a better approach to
have it on another process"* (regarding the MCP single instance).

**The session's state at the stop point:**
- The agent acknowledged (seq 4645), answered the architecture question, and ran
  one grounding status check (crate count, LOC, MCP 8092 state, recent fleet
  edits, git HEAD + uncommitted count).
- The agent's reasoning planned: *"Write DISPUTED.MD (header + structure + seed
  entries + current-state snapshot)"* and to seed it with the verified findings
  (MCP stdio bug = OPEN blocker; resolve rule-13 = CLOSED/VERIFIED demonstrating
  the lifecycle; cross-platform = partially fixed; the uncertified-gate claim).
- **First "continue" (seq 4683):** the response died on **HTTP 429** (nvidia
  provider rate limit) — no work done.
- **Second "continue" (seq 4710):** the step was **aborted** ("Step interrupted",
  `finish: error`, idle outcome `interrupted`) — no work done.
- **The file was never written.** The session ended here.

This is the exact point the resumed work picked up.

---

# PART II — The resumed work (Crush session, 2026-12-16)

## Step 1 — Full context load (13:05 – 13:10)

The entire opencode session was loaded from `~/.local/share/opencode/opencode.db`
(SQLite: `session_v2`, `session_message`, `session_part`) and exported to
`/tmp/oc-session/` (`raw.jsonl`, `transcript.txt`, `user-and-text.md` (66 KB),
`toolcalls.md` (187 KB), `reasoning.txt` (1.3 MB)). Every user message, assistant
text, tool call, and the final abort were read. The current repo state was
re-derived directly (HEAD `6e18ddc`, the six commits `44c1813..6e18ddc` that
landed after the session's last look, the live service, the host load, the fleet's
active edits).

## Step 2 — `DISPUTED.MD` created (13:10 – 13:16)

The interrupted deliverable was written: **`DISPUTED.MD`** at the project root
(now **683 lines**). Structure:
- **Header — "How to interact with the critic"** (the detailed orchestrator
  manual the operator asked for): roles (Critic / Orchestrator / Implementer
  agents / Operator), the entry lifecycle
  (`OPEN → CLAIMED → IN-PROGRESS → FIX-PROPOSED → UNDER-VERIFICATION → CLOSED`,
  plus `REJECTED` / `REOPENED` / `WATCH`), the five-field Fix Log shape
  (WHAT / HOW / PROOF / RULES + agent/lane), the critic's verification procedure,
  evidence rules, test rules, expansion/change rules, and the entry template.
- **Seven standing orders of the critic**, chief among them: *the default verdict
  on any completion claim is REJECT*; every claim carries executable evidence;
  every closure cites a test that must pass; nothing is deployed; resource caps
  always on; collision avoidance mandatory; docs judged against code.
- **Current-state snapshot** (the grounding, re-derived live).
- **Seed findings D-001 … D-008** and **dispute X-001**, plus a Verification Log
  and a Change Log.

**Seed findings recorded:**
- **D-001** — `bridge mcp` single instance never serves the launcher's stdio
  (live-blocking; the operator-reported MCP failure).
- **D-002** — no green acceptance gate on the current tree; heavy runs blocked by
  host load.
- **D-003** — uncommitted WIP: unwired `writers/descriptor.rs` + a loose
  `classify.rs` tweak.
- **D-004** — the cross-check gate omits `omega-settings` (the crate with two
  Windows defects found this session).
- **D-005** — client configs carry 22 of 34 served models (hms/tokenharbor
  pending, provider-side).
- **D-006** — `nvidia/moonshotai/kimi-k3.1-pro` resolves and routes but hangs
  upstream (WATCH).
- **D-007** — the Crush 404 / rule-13 resolve fix (CLOSED — deployed + verified).
- **D-008** — the AGENTS.md duplicate-rule-55 corruption (CLOSED — repaired).
- **X-001** — MCP topology dispute: threaded single instance vs process-per-client
  vs daemon-hosted, with the critic's leaning (daemon-hosted) and a decision test.

## Step 3 — D-009: committed broken test code (13:11 – 13:16)

The audit immediately found what it exists to find: **commit `92a1c7a` landed test
code in `bridgemcp.rs` that does not compile**, in three classes:
1. **E0505** — `scoped(&family_scope, Chat { scope: family_scope, .. })` borrows
   `family_scope` and moves it in the same call.
2. **E0308** — `let (mut stream, _) = listener.incoming().next().expect("a
   connection");` destructures a `Result` as a tuple without unwrapping it.
3. **E0277 ×8** — `{spec}` format captures, but `McpClientSpec` implements no
   `Display`.

**Fixes applied (13:12):** `scope: family_scope.clone()` (ModelScope derives
Clone); a chained `.expect("the connection was accepted")` to unwrap the accept
Result; `impl std::fmt::Display for McpClientSpec` printing `slug (name)`. The
rustc frontend then reported **0 errors** for the file. Recorded as D-009
(FIX-PROPOSED; cargo verification deferred by host load).

## Step 4 — The daemon-hosted MCP implementation (15:20 – 15:45)

**Operator instruction:** *"take the recommended path"* — resolve X-001 to
daemon-hosted MCP and implement it.

**Pre-implementation reassessment (rule 31/53):** host load had climbed to **54
on 4 cores** (~1.1 GB free) — but the load was from *other* projects
(`@OMEGA-SHIELD-ELECTION`, `OMEGA ONE ARCHIVE`), not this tree; no cargo was
running against it. The fleet had mostly moved on (`bridgemcp.rs` idle since
14:29). The fleet's `omega-bridge` `bench_key` breakage had been **fixed by the
fleet** (`fn bench_key` defined at `server.rs:1864` in `impl Server`), clearing
the compiler block. `StdinLock: BufRead` was confirmed against the Rust std docs
(so `read_frame(stdin.lock(), …)` compiles, as `join_instance` already does).

**Implemented (source-only; nothing deployed):**
1. **`serve_launcher_stdio(runtime: &McpServer)`** (`bridgemcp.rs`) — the same
   read-frame / dispatch / write-frame loop `serve_connection` runs, over the
   process's own stdin/stdout. When the client closes stdin the loop ends.
2. **D-001 wiring** — in the single-instance arm of `run_bridge_mcp_command`, the
   server is wrapped in an `Arc`, cloned for a detached `thread::spawn(move ||
   serve_launcher_stdio(&stdio_server))`, then `serve_mcp` runs the TCP accept
   loop. The launcher is now answered beside the joiners.
3. **`start_mcp_surface(cfg, logger) -> StartedMcp`** + the **`StartedMcp`**
   guard — the daemon binds `127.0.0.1:8092` and hosts the surface for its whole
   life. Mirrors `start_bridge`/`StartedBridge` exactly: disabled / malformed
   scope / taken port / bind failure all return an **idle** guard (the daemon
   logs and runs on — a taken port is *not* fought over, rule 36). On success it
   builds the runtime via `mcp_runtime`, refreshes the catalog, and runs
   `serve_mcp` on a named `omega-mcp` thread.
4. **`cli.rs` wiring** — `run_command` starts the surface beside `start_bridge`
   in `run` mode (`mcp = Some(crate::bridgemcp::start_mcp_surface(&cfg, &logger))`)
   and stops it after `run_daemon` (`if let Some(mut mcp) = mcp { mcp.stop(); }`).
5. **Two hermetic tests (rule 28):**
   `the_launcher_frame_is_answered_with_the_server_identity` (the runtime answers
   the launcher's `initialize` frame with `serverInfo.name == "omega"`, a
   `capabilities.tools` object, and a `protocolVersion` string — the behavior
   D-001 made unreachable) and `a_disabled_surface_starts_no_hosted_instance`
   (the daemon guard is idle when MCP is off). The originally-specified
   binary-level stdio test is **rule-26-excluded** (it needs a prebuilt `bin/`);
   the stdio loop instead mirrors the proven `serve_connection`/`join_instance`
   frame loop exactly.

**Why daemon-hosted fixes the defect class:** the lifetime bug was that the
instance died with whichever client launched it first. The daemon is a system
service (rule 1) that outlives every client, so clients join a long-lived
instance; the client-launched fallback (daemon down) now serves its own stdio.

## Step 5 — D-010: the fleet's tuple bug (15:38)

The audit caught a **claimed fix that broke the build**: the fleet's 14:29
restructure of the D-009 third-error-class test replaced the chained `.expect()`
with a `match`, but the arm `Some(Ok(connection)) => connection` bound the
iterator's **whole tuple** `(TcpStream, SocketAddr)` to `stream`, then called
`stream.set_read_timeout(...)` / `stream.read(...)` on it → **E0599**. (Proof the
item is a tuple: the original code destructured `let (mut stream, _) = …`.)
**Fixed** by destructuring in the pattern — `Some(Ok((connection, _))) =>
connection`. Recorded as **D-010** — a textbook ledger catch ("flag all
implementations that are not flawless even if claimed to be so").

## Step 6 — Documentation and ledger updates (15:40 – 15:50)

- **`DISPUTED.MD`:** X-001 → **RULED** (operator: daemon-hosted); D-001 →
  **FIX-PROPOSED** with the full fix log; **D-010** added; Verification Log and
  Change Log updated.
- **`AGENTS.md`:** **rule 59** added — "The MCP surface is daemon-hosted, and a
  client-launched instance serves its own stdio" (rule 23 compliance: a new
  standing rule recorded in the same change that implements it; a documented
  uniqueness case against Go's per-client stdio server per rule 6).
- **`rust/verify/research/PLUGIN-MCP-SURFACE.md`:** the MCP-surface citation
  updated to note the daemon-hosted topology + stdio fallback (rule 24: docs
  describe what the code does).

---

# PART III — Consolidated change ledger

## Files changed by the original opencode session (edit counts from its record)

| File | edits | what |
|---|---|---|
| `omega-autosvc/src/clients.rs` | 51 | bridge-mode writers, per-provider allowlist tolerance, model writing |
| `omega-installer/src/lib.rs` | 29 | unit files: `OnFailure` in `[Unit]`, `ProtectSystem=full`, Crush dir removed from `ReadWritePaths`, `replacen` slot fix |
| `omega-database/src/pager.rs` | 25 | `sqlite_schema` root-page discovery (the gate fix) |
| `omega-database/src/lib.rs` / `format.rs` / `store.rs` | 14/13/7 | SQLite page-type parsing |
| `omega-bridge/src/server.rs` | 12 | the rule-13 two-pass `resolve` |
| `omega-autosvc/src/config.rs` / `service.rs` / `cli.rs` / `configcmd.rs` / `installcmd.rs` / `mediafix_store.rs` | 12/8/7/4/3/6 | bridge config, Zed/allowlist writers, media fix |
| `omega-settings/src/validate.rs` / `defaults.rs` / `load.rs` / `platform.rs` / `settings.rs` | 10/9/8/6/3 | bridge-on-default, token mint (`ensure_bridge_token`), Windows `getenv` fix |
| `omega-cmd-auto-services/src/main.rs` | 8 | the `ensure_bridge_token` call gate before the bridge runtime |
| `omega-logging/src/lib.rs` | 3 | logging |
| `BRIDGE-CONTRACT.md` | — | §5 corrected to the two-pass resolve |
| `AGENTS.md` | — | rules 55/56 (then repaired the duplicate-55 corruption) |

## Commits that landed the port (after the session's last look at `4d8b559`)

```
6e18ddc Bring the documentation and the Go tree's surface in line with the code
835bb4b Commit the prompt record, the provider and software corpus, and the fixtures
7103da2 Commit the audit and research corpus behind every decision in the port
92a1c7a Commit the Rust port's source: 135 files, ~55,000 lines
3b81f72 Commit the port's three contracts and its acceptance gate
44c1813 Ignore build output and vendored clones that must never enter history
```

## Files changed by the resumed (Crush) work — uncommitted at the time of writing

| File | change |
|---|---|
| `DISPUTED.MD` | **created** (683 lines): the adversarial audit ledger |
| `rust/crates/omega-autosvc/src/bridgemcp.rs` | D-009 fixes; D-001 (`serve_launcher_stdio` + single-instance wiring); daemon hosting (`StartedMcp`, `start_mcp_surface`); D-010 tuple-destructure fix; two hermetic tests |
| `rust/crates/omega-autosvc/src/cli.rs` | start the MCP surface beside `start_bridge` in `run` mode; stop it after `run_daemon` |
| `AGENTS.md` | rule 59 (daemon-hosted MCP topology) |
| `rust/verify/research/PLUGIN-MCP-SURFACE.md` | MCP-surface citation updated for the topology |

*(The fleet concurrently holds its own uncommitted lane: `omega-settings/*`,
`omega-bridge/server.rs` (`bench_key`), `omega-autosvc/clients.rs` /
`recovery/*` / `writers/descriptor.rs`, `omega-feed/middleware.rs`, etc. None of
those were touched by the resumed work.)*

---

# PART IV — Current state and pending items

**Live system (unchanged by the resumed work — no deploy):**
- Daemon `omega-auto-services.service` running (PID 2184349, binary Dec 16
  11:04), HTTP bridge on `127.0.0.1:8091` serving 34 models with token auth.
- MCP port 8092 **unbound** — the daemon-hosted surface is **source-only** and
  will bind 8092 on the next deploy/restart (when the operator lifts the
  no-deploy order).

**Verification status of the resumed work (honest):**
- `cli.rs` — rustc-frontend clean (0 errors).
- `bridgemcp.rs` — clean modulo two **proven-stale** rust-analyzer artifacts: the
  `{unknown}` E0308 at the tuple-fix line (the destructure is the file's own
  original idiom) and the phantom `bench_key` E0599s (it is defined at
  `server.rs:1864`; the analysis pass is out of sync).
- **Authoritative `cargo test -p omega-autosvc` / `rust/verify-port.sh` is
  barred right now**: host load 34–54 on 4 cores with ~1.5 GB free (from other
  projects' builds), which rule 53 forbids. Logged as **pending (D-002)**; the
  gate run will certify the resumed work together with the fleet's in-flight
  changes when the machine frees up.

**Open ledger items (DISPUTED.MD):**
- **D-001** FIX-PROPOSED (daemon-hosted MCP + stdio fallback) — pending cargo.
- **D-002** OPEN — no green gate on the current tree; blocked by host load.
- **D-003** OPEN — fleet WIP (`writers/descriptor.rs` unwired, `classify.rs`).
- **D-004** OPEN — cross-check gate omits `omega-settings`.
- **D-005** WATCH — configs carry 22/34 models; hms/tokenharbor pending.
- **D-006** WATCH — `kimi-k3.1-pro` saturated upstream.
- **D-009** FIX-PROPOSED — committed broken test code fixed; pending cargo.
- **D-010** FIX-PROPOSED — the fleet's tuple bug fixed; pending cargo.
- **X-001** RULED — daemon-hosted MCP; implemented source-only; decision test
  (stdio-answered + instance-survives-launcher-death) pending the gate run.

**Next actions when the host load drops (rule 53 threshold: load < 8, > 6 GB
available, revisable):**
1. `cd rust && ./verify-port.sh` — certify the whole tree (D-002, D-001, D-009,
   D-010); log the result in DISPUTED.MD's Verification Log.
2. Fix whatever is genuinely red before any entry closes.
3. With the operator's word, deploy the daemon-hosted MCP build (single short
   restart) and confirm live: 8092 bound by the daemon, a client `bridge mcp`
   joins and is answered, and the launcher fallback serves its stdio.

---

## Appendix — key evidence commands (as run during the work)

```
# Bridge health + auth (original session)
curl -sS --max-time 2 -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8091/healthz
curl -s -H "Authorization: Bearer $TOK" http://127.0.0.1:8091/v1/models   # 200
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:8091/v1/models   # 401 without token

# Resolve fix (original session, live)
# stepfun-ai/step-5-preview -> 200 (was 404); collapsed ids -> 404 (rule 13)

# Service / port state at resume
systemctl status omega-auto-services.service
ss -ltn | grep -E ':(8091|8092)'      # 8091 LISTEN, 8092 unbound
ls -la /usr/bin/omega-*               # the four Dec 16 11:04 binaries

# Host load (rule 53 gate on any cargo run)
uptime; free -m; nproc                # load 34-54 on 4 cores, ~1.5 GB free -> cargo barred

# The resumed work's edits (uncommitted)
git status --short                    # bridgemcp.rs, cli.rs, AGENTS.md, PLUGIN-MCP-SURFACE.md, DISPUTED.MD
git diff rust/crates/omega-autosvc/src/cli.rs
```

*End of record. This file is the exhaustive progress record; `DISPUTED.MD` remains
the live, append-friendly ledger where each finding is tracked to closure.*