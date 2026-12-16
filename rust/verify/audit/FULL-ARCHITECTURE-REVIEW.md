# FULL-ARCHITECTURE-REVIEW — why this still looks like a novice project

Audited: 2026-12-16, workspace `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER`.
Scope: all 40 crates under `rust/crates/`, the 100 provider + 42 software doc
folders under `rust/docs/`, the three contracts, `AGENTS.md`, the CI/release
workflows, the verify scripts, and the Go tree at `omega/` strictly as a
statement of what must exist.

**Snapshot caveat.** The tree was being edited by concurrent agents *during*
this audit (load average 20+ throughout). Four findings were fixed by sibling
agents between first read and write-up and are recorded as fixed-mid-audit, not
filed: the stale "What is deliberately not here yet" section and the
mis-attached `recover` doc comment in `omega-autosvc/src/lib.rs`; the false
"there is no middleware module here" claim in `omega-auth/src/lib.rs`; the dead
`NOT_PORTED` constant in `omega-autosvc/src/cli.rs`; and the double-read env
`unwrap()` in `omega-config/src/lib.rs` (the fix comment at
`omega-config/src/lib.rs:151-152` now names the old bug). The
`.lock().unwrap()` sites in `omega-autosvc/src/service.rs` were mid-migration
to the poison-recovering `mutex_guard` helper during the audit; the migration
is treated as landed for service.rs and the remaining ~150 sites elsewhere are
filed as N7. Line numbers below were re-verified as of the write moment; files
under active edit (`bridgemcp.rs`, `server.rs`, `clients.rs`) may have drifted
by a few lines.

**Deferred verifications.** `cargo build` / `clippy` / `test` were NOT run: the
load check (`/proc/loadavg` = 20.17 at check time, threshold > 20; available
memory 2.6 GB) mandated source-only work under the task rules and AGENTS.md
rule 53. What stands in for a build: rust-analyzer reports **0 errors and 5
warnings** across the workspace at audit time (the 5 are filed as M21), a
prebuilt `rust/target/debug/auto-services` binary exists, and every finding
below is pinned to source text that was read directly.

---

## 1. Layering — what depends on what

The full intra-workspace graph (from `path = "../"` in every
`rust/crates/*/Cargo.toml`) is **acyclic**. That is genuinely good. But the
graph has three structural diseases.

### 1.1 Seven orphan crates: 5,807 lines wired into nothing

Dependents computed across all 40 manifests. These library crates have **zero
dependents** and are not binaries, so no shipped artifact contains them:

| Crate | Lines | Go counterpart | Go consumer that has no Rust equivalent |
|---|---|---|---|
| `omega-auth` | 1,447 | `internal/auth` | `omega/cmd/api/main.go` imports `omega/internal/auth` |
| `omega-providers-registry` | 1,357 | `internal/providers/registry` | same (`registry`) |
| `omega-provider-nvidia` | 1,263 | `internal/providers/nvidia` | same (`nvidiaadapter`) |
| `omega-storage` | 481 | `internal/storage` | `cmd/api` asset storage |
| `omega-circuit` | 426 | `internal/circuit` | breaker never consulted by any Rust caller |
| `omega-metrics` | 350 | `internal/metrics` | the daemon emits no metrics at all |
| `omega-mcp-feedclient` | 340 | `internal/mcp/feedclient` | nothing calls it |
| `omega-providers-adapters` | 143 | `internal/providers/adapters` | only `omega-provider-nvidia` depends on it — transitively orphaned |

**Why it is wrong.** The port plan (`rust/Cargo.toml:3-5`) says one crate per
Go internal package, and the crates were built — but AGENTS.md rule 10
("Ship end-to-end… wire the CLI, the settings, the writers, the tests, and the
docs") and rule 33 ("a binary either runs its commands or it is not claimed
ported") were never applied to the `api` binary's provider stack. The result is
a workspace where a third of the libraries are decoration: they compile, they
have tests, and no binary on any platform contains a byte of them.

**Smallest fix.** Wire `omega-cmd-api` to the crates it exists to use: replace
the inline `AuthHandler` (`omega-cmd-api/src/main.rs:271`) with
`omega_auth`'s `AuthMiddleware`/`MemoryStore`, and route the api's provider
calls through `omega-providers-registry`/`omega-providers-adapters`/
`omega-provider-nvidia` the way `omega/cmd/api/main.go` routes them through
`internal/auth`, `internal/providers/*`. For `omega-circuit`,
`omega-metrics`, `omega-storage`, `omega-mcp-feedclient`: either give each a
real caller (metrics from the daemon cycle, circuit around upstream calls in
`omega-bridge`, storage from the api's asset path, feedclient from
`omega-feed`) or delete the crate and record the deletion in
`RUST-PORT-PLAN.md` as out-of-scope-with-reason, which is what rule 33 allows.

### 1.2 The god-module: `omega-autosvc` (30,412+ lines and growing)

`omega-autosvc` is 12 dependencies wide and contains the daemon's entire brain
in five files over 2,800 lines each (see §2). The single worst concentration is
`src/service.rs` (5,884 lines), which mixes **six unrelated concerns**:

1. Civil-date arithmetic and Go-duration formatting — `Stamp`,
   `days_from_civil` (`service.rs:293`), `go_duration_string`
   (`service.rs:308`).
2. A concurrency primitive — `SlotPool` + `mutex_guard` (`service.rs:355-448`).
3. Model capability classification by name-guessing — `ModelType`,
   `classify_model` (`service.rs:450-537`; see §4, rule 38).
4. The HTTP probe engine — `Prober`, `ProbeResult`, `ProbeLimit`,
   `ModelListFailure`, `new_http_client`, `fetch_model_catalog`
   (`service.rs:593-1740`), plus account-tier lookup (`service.rs:2886-3340`).
5. Persisted state — `ModelState`/`ProviderState`/`AccountState`/`Bench`,
   `sanitize_state`, `save_provider_state`, `load_account_state`, the limit
   maps (`service.rs:1754-2570`).
6. The daemon cycle itself — `Service`, `run_cycle`, `run_provider`
   (`service.rs:1937-2146, 3430-4576`) and the `DaemonService` impl
   (`service.rs:4458`).

**What should have been factored out:** `stamp.rs` (1), `pool.rs` (2),
`classify.rs` (3), `prober.rs` + `tier.rs` (4), `state.rs` (5). The split is
**worth doing now**: service.rs is the file every behavioural fix lands in, it
already has two separate `impl Service` blocks 1,300 lines apart
(`service.rs:1959` and `service.rs:3430`), and its largest functions
(`run_provider`, 347 lines at `service.rs:3482`; `compute_plan_timed_with_errors`,
338 lines at `service.rs:2580`) are untestable in isolation because their
concerns are interleaved in one module.

### 1.3 A leaf imported by a leaf: `omega-feed` → `omega-bridge` for an HTTP parser

`omega-feed` depends on `omega-bridge` solely to reuse its HTTP/1.1 reader:
`omega-feed/src/middleware.rs:13` and `omega-feed/src/server.rs:12` import
`omega_bridge::http::{Request, Response}`, and `omega-feed/src/server.rs:296`
calls `omega_bridge::http::read_request`. To parse one request, the feed crate
compiles in the entire 13,066-line bridge crate (catalog, Gemini surface,
Responses surface, upstream client, server).

**Why it is wrong.** A shared wire-protocol primitive is buried inside a
domain crate, so every consumer of the primitive drags in the domain. This is
the "leaf imported by a leaf" inversion: the bridge is a leaf of the graph, yet
it is a *library* other crates must reach into. It is also the root cause of
two other findings (M1, M18): because `omega-bridge` is kept dependency-free
("the upstream client is ureq… the only non-std dependency",
`omega-bridge/src/lib.rs:6-7`), it cannot read `omega-settings` (so provider
family data is hardcoded in `catalog.rs:209`) and cannot use `omega-logging`
(so every operational event goes to `eprintln!`).

**Smallest fix.** Extract `omega-bridge/src/http.rs` (and `sha256.rs`,
`sanitize.rs` if shared) into a new primitive crate `omega-http` with no
domain dependencies; have `omega-bridge` and `omega-feed` both depend on it.
That also gives `omega-bridge` a legitimate place to hang a logging seam
(a `LogSink` trait in `omega-http`, implemented by `omega-logging` in the cmd
crate) without the bridge importing the daemon's stack.

### 1.4 Two config systems that disagree

- `omega-settings` — YAML file + env overlay, hermetic (injected lookup,
  `omega-settings/src/lib.rs:54-56`), consumed by the daemon and 6 other crates.
- `omega-config` — pure `std::env::var` (`omega-config/src/lib.rs:6` "Simplest
  possible env var access"), consumed by `cmd-api`, `cmd-media-mcp`,
  `cmd-worker`.

The same operator-facing knob exists in both, under different names:
`OMEGA_MCP_TOOL_OUTPUT_CAP` (env, `omega-config/src/lib.rs:74`) vs
`mcp.tool_output_cap` (YAML, assigned to the dead `Config.mcp_tool_output_cap`
at `omega-autosvc/src/config.rs:893`) vs the compiled constant `TOOL_OUTPUT_CAP`
(`omega-autosvc/src/bridgemcp.rs:91`) that the daemon's MCP surface actually
uses. NVIDIA keys have three conventions: `NVIDIA_API_KEY_1..3` hardcoded in
`omega-config/src/lib.rs:147-155`, the `<PROVIDER>_AGENT_<n>` convention of
rule 45 in `omega-autosvc/src/env.rs`, and the keyfile in `keyfile.rs`.

`omega-config`'s dependency on `omega-settings` exists only for
`from_settings`/`FromSettings` (`omega-config/src/lib.rs:287, 356`) — both
have **zero callers**, and `from_settings` even drops the settings' MCP model
list (`models: Vec::new()`, `omega-config/src/lib.rs:325`), reproducing the
`mcp_models` defect inside a dead function.

**Smallest fix.** Delete `from_settings`/`FromSettings` and the
`omega-settings` dependency from `omega-config` (or give them a caller). Pick
one name for the MCP output cap and read it in both binaries; document in
`AGENTS.md` which system owns which binary.

---

## 2. The four ex-stub modules — current state

All four were stubs at some point in the port; all four are now implemented.
The maintainability question is what they became.

| Module | Lines now | Was | Verdict |
|---|---|---|---|
| `omega-autosvc/src/recovery/` | 2,439 (6 modules: mod 154→, adapters, registry 294→, runner 835→, report 254→, mcp 304→) | stub dir | **No longer a god-file** — it is already split by concern (registry/adapters/runner/report/mcp), implements rule 52's evidence invariant correctly (snapshot-first at `recovery/runner.rs:98-113`), and its MCP tool is read-only by design (`recovery/mcp.rs:1-13`). Leave it. |
| `omega-autosvc/src/bridgemcp.rs` | 2,545 (grew from 1,134 during this audit) | stub | Implemented: 5 tools registered (`progress_read`, `progress_append`, `context_status`, `memory_search`, `recovery`) at `bridgemcp.rs:390-457`, runtime built from `cfg` at `bridgemcp.rs:360`. The one thing to fix is the hardcoded `TOOL_OUTPUT_CAP` (M2). Splitting is not urgent; the tool handlers are small and uniform. |
| `omega-autosvc/src/clients.rs` | 3,853 (3,367 code + ~490 tests) | stub | **God-file, split worth doing now.** 121 functions: eight client writers (`write_crushrc`, `write_zed_settings_from` + bridge variant, `write_goose`, `write_claude`, `write_deepai`, `write_antigravity`, `write_hermes`, codex TOML cluster) plus four hand-rolled serializer dialects (YAML emit `clients.rs:67-333`, TOML quoting, dotenv merge `clients.rs:1114`, shell quoting `clients.rs:335`). Largest functions: `write_antigravity` 195 lines, `write_crushrc` 130, `write_deepai` 118, `write_claude` 112 — the writers are *not* the same shape (rule 50 tension). Smallest useful split: `clients/writers/{crush,codex,zed,goose,claude,deepai,hermes,antigravity}.rs` + `clients/yaml.rs`, `clients/shell.rs`; the `backup_and_write` primitive (`clients.rs:292`) stays shared. Worth it now because every new client touches this file and the serializer dialects are independently testable. |
| `omega-autosvc/src/service.rs` | 5,884 (4,580 code + ~1,304 tests) | stub | **The god-module** — see §1.2. Largest type: `Service` (struct + two impl blocks ≈ 1,100 lines, `service.rs:1937-2146, 3430-4329, 4458-4576`); largest concept: `Prober` (impl spans ~790 lines, `service.rs:892-1681`). Split into `stamp.rs`/`pool.rs`/`classify.rs`/`prober.rs`/`tier.rs`/`state.rs`/`service.rs`. Worth doing now: yes — it is the single highest-churn file in the port and the six concerns have independent failure modes. |

Also god-scale but tested and coherent: `omega-bridge/src/server.rs` 4,886
lines (grew during audit), `omega-autosvc/src/configcmd.rs` 3,214 (57% tests),
`omega-autosvc/src/mediafix.rs` 2,808, `omega-installer/src/lib.rs` 2,418.

---

## 3. Panic sites on machine-reachable paths

Method: every `.unwrap()`, `.expect(`, `panic!`, `unreachable!` in
`rust/crates/*/src/` outside `mod tests`/`tests.rs` (182 sites; boundaries
re-checked against `mod tests` declarations, not first `#[cfg(test)]`).
Classification:

**(a) Unreachable by construction — fine.** The large majority:
`clients.rs:140` `_ => unreachable!()` in `render_yaml_scalar_node` (both
callers, `clients.rs:98` and `:116`, match `Str|Bool|Num` only);
`clients.rs:174` `chars().next().unwrap()` (guarded by the `is_empty` check two
lines above); `clients.rs:709`-area `seen.get_mut(&family).unwrap()` (guarded by
the `contains_key` insert above); `omega-bridge/src/http.rs:589`
`stream.take().expect("stream present")` (call discipline: one write per
response; and contained by the per-connection `catch_unwind` at
`server.rs:1806`); `omega-updater/src/apply.rs:186` `expect("checked above")`;
`omega-installer/src/lib.rs:118` `expect("the mode characters are ascii")`;
`service.rs` `into_inner().unwrap()` after catch_unwind-protected joins;
all test-helper `expect("bind")`/`expect("accept")` in loopback fixtures.

**(b) Poison-class `.lock().unwrap()` — ~150 sites, filed as N7.**
`omega-feed/src/keypool.rs` (22), `omega-continuity/src/manager.rs` (13),
`omega-jobs/src/lib.rs` (12), `omega-autosvc/src/mediafix_store.rs` (9),
`omega-production/src/store.rs` (7), `omega-circuit/src/lib.rs` (7),
`omega-metrics/src/lib.rs` (6), `omega-providers-registry/src/types.rs` (11),
`omega-settings/src/watch.rs` (2, test-only), and the rest. Unreachable unless
a thread panics while holding the lock — but when it happens, one contained
panic poisons every later acquire. `service.rs` now recovers via `mutex_guard`
(`service.rs:361-369`, whose own doc explains exactly this daemon-death
scenario); the other eight files have not adopted the pattern.

**(c) Panics on malformed input — DEFECTS.**

- **M6** `omega-autosvc/src/clients.rs:1815-1829` (Zed writer):
  `root.get_mut("language_models").unwrap().as_object_mut().unwrap()` and the
  same pair for `openai_compatible`. An operator whose Zed `settings.json`
  carries `"language_models": "…"` (a string) or a non-object
  `openai_compatible` crashes the writer thread instead of getting the
  `Err("existing zed settings are not valid JSON: …")` the line above proves
  the function knows how to return. Smallest fix: replace both
  `.as_object_mut().unwrap()` chains with
  `.and_then(|v| v.as_object_mut()).ok_or_else(|| format!(...))?`.
- **M7** `omega-autosvc/src/clients.rs:1525-1532` (crushrc writer) and
  `clients.rs:3012-3016` (goose writer): the title-case idiom
  `family.chars().next().unwrap().to_uppercase().collect::<String>() + &family[1..]`
  panics twice over — `unwrap` on an empty family, and `&family[1..]` is a
  *byte* slice that panics when the first character is multi-byte UTF-8. The
  goose copy softens the empty case (`.map(...).unwrap_or_default()`) but keeps
  the byte-slice bug; the two copies of one idiom disagree (rule 50). Smallest
  fix: one shared `title_case_family(family: &str) -> String` using
  `chars().next()` + `skip(1).collect()`, used by both writers.

**(d) Panics on resource failure — DEFECT (edge).**

- **N6** `omega-packaging/src/build.rs:178` `rpm_path.to_str().unwrap()` —
  panics if the output directory path is not valid UTF-8, in the one place the
  contract (`PACKAGING-CONTRACT.md:97-98`) says the build must instead "print
  a clear message" and continue. Smallest fix: `match rpm_path.to_str() { … }`
  with the skip message.
- The env double-read unwrap in `omega-config` was fixed mid-audit (see header).

---

## 4. AGENTS.md's rules against the code

First, the file itself is defective (**M10**, **M11**):

- **Numbering is broken.** There are **57 numbered entries with 56 distinct
  numbers**: rule 29 appears twice with different content
  (`AGENTS.md:150` "Nothing is committed that is less than the prompt asked
  for" and `AGENTS.md:154` "Every task goes to an agent"), and rules 51-53 sit
  *after* 54-56 (`AGENTS.md:276, 285, 296` then `:308, 323, 334`). The
  operator's brief calls this "54 rules"; the file supports no single count.
  "Rule 29" is ambiguous — a normative file that cannot be cited is a defect
  in the file, not in the code.
- **Rules 9 and 32 are verbatim duplicates** ("Write files with the editor
  tools, not shell heredocs", `AGENTS.md:62` and `:169`; 32 even says
  "Restated from the prompt history"). Rule 39's enforcement note ends with a
  stray asterisk (`AGENTS.md:225` "repeatedly.*").
- **Phantom enforcement citations.** Rule 51 (`AGENTS.md:330`) is
  "*Enforced by:* `rust/verify/research/ACTIONABLE-STATUS-TABLE.md`" — the file
  does not exist (the directory holds PLUGIN-MCP-SURFACE.md,
  RECOVERY-REGISTRY-DESIGN.md, RECOVERY-REMAINING-CLASSES.md,
  SOFTWARE-REPAIR-SURFACE.md). The deploy rule cites a `DEPLOY-READINESS.md`
  gate (`AGENTS.md:306`) — no such file anywhere in the repo. A rule whose
  named enforcement artifact is missing is unenforceable by construction
  (rule 24 violation inside the normative file).

Spot-checks of the requested rules:

- **Rule 6 (universality) / rule 39 (no hardcoded provider entries) — VIOLATED,
  twice, and the code knows it.**
  (i) `omega-bridge/src/catalog.rs:209-227`: the `FREE_MARKERS` const table
  hardcodes six families (`openrouter`, `tokenharbor`, `hms`, `tokenrouter`,
  `zenmux`, `nvidia`) with comments like "11 of 466 probed catalog ids carry
  `:free`". The doc comment at `catalog.rs:200-208` admits: "The real home for
  this table is a settings datum (`Family.free_marker`), which the bridge
  cannot read today… so this is the interim source of truth" — a documented
  seam, which rule 33 ("'Documented seam' is not a completion") forbids.
  Worse, the settings side *exists and is complete*: `Family.free_marker`
  (`omega-settings/src/settings.rs:630`) is parsed (`load.rs:264`,
  `decode.rs:827`), validated (`validate.rs:271`), overlaid
  (`overlay.rs:138`), defaulted (`defaults.rs:246, 276, 303, 334`) and
  round-tripped (`settings.rs:1432`) — and its own doc comment claims "the
  consumer reads the row instead of a table in its own source"
  (`settings.rs:626-629`). **No consumer reads it.** The daemon's `Provider`
  struct has no `free_marker` field, `bridge_account()`
  (`omega-cmd-auto-services/src/main.rs:172-183`) passes only `free_suffix`,
  and the bridge reads the const table. An operator who sets
  `providers.families.<x>.free_marker` gets a file that saves the value and
  changes nothing. This is the `mcp_models` defect, alive and with a doc
  comment that claims the opposite (filed as **M1**).
  (ii) `omega-bridge/src/server.rs:803-808`: `let models_policy = "all";`
  under a "NAMED GAP: wire Config.models_policy through when the cmd crates add
  it" comment. The excuse is false — the daemon's `Config.models_policy`
  exists (`omega-autosvc/src/config.rs:458`, default `"free_only"` via
  `defaults.rs:119`), is read five times by the daemon, and is simply not
  passed: `omega_bridge::Config` has no such field and
  `bridge_runtime()` (`omega-cmd-auto-services/src/main.rs:205-217`) builds it
  without one. Meanwhile `settings.bridge.models` is validated
  (`validate.rs:676-683`, accepts `inherit|free_only|all`) and assigned to the
  dead `Config.bridge_models_policy` (`config.rs:491, 858`). **Default
  behaviour consequence:** a zero-config daemon registers allowlists under
  `free_only` but the bridge serves every tier-eligible model including paid
  ones — the operator's paid accounts can be burned on models their own policy
  excludes (filed as **C4**). Rule 39: a config entry as a literal in code.
- **Rule 8 (providers and models are data) — VIOLATED** by both of the above
  and by **rule 38** below.
- **Rule 38 (capability is probed, never hardcoded) — VIOLATED.**
  `omega-autosvc/src/service.rs:483-537` `classify_model` is a hardcoded
  substring table of model names ("trellis", "cosmos", "whisper", "canary",
  "flux", "sd3", "dall", "imagen", "parakeet"…) that decides which endpoint
  each model is probed on (`service.rs:1192`
  `probe_typed(model_id, classify_model(model_id), deadline)`) and whose
  verdict is persisted as the model's type (`service.rs:2227, 2687-2779`).
  Rule 38: "A hand-written table of model names, categories or capabilities is
  a bug, not a shortcut." The doc comment freezes the bug in place ("the list
  is deliberately not 'improved'"). Concrete misfires: Google's `canary`
  reasoning/chat family contains "canary" and classifies as **Audio**;
  three-letter substrings like "svd" and "dall" match inside unrelated ids.
  The rule is right; the code is the defect. Smallest correct fix: probe the
  chat surface first (every provider has one), derive the type from the
  answer's modality/metadata, and demote the substring table to a labelled
  last-resort fallback that is never persisted as capability. (Filed as **M5**.)
- **Rule 9 / 32 (editor tools, not heredocs) — process rule; the repo
  complies in spirit** (no heredoc-writing scripts found in `rust/verify/`),
  but the duplicate numbering (M10) makes "rule 9" and "rule 32" ambiguous
  citations. No code defect beyond the file itself.
- **Rule 33 (no stub implementations) — VIOLATED in four places:** the
  `FREE_MARKERS` interim table (catalog.rs:200-227), the `models_policy`
  NAMED GAP (server.rs:803-808), `omega-cmd-verify-endpoints`'
  `#![allow(dead_code)] // the verify CLI surface: the probe transport lands
  with the provider crates` (`main.rs:17` — and the provider crates have
  landed, as orphans, see §1.1), and the seven orphan crates whose ports
  "land" as libraries nothing calls (§1.1). The rule's own enforcement clause
  names `rust/verify-port.sh` — which is itself uncommitted (C1) and whose
  clippy gate does not enforce "clippy at zero" (C5).
- **Rule 40 (never rewrite what it does not own) — HELD.** Writers go through
  `backup_and_write` (`clients.rs:292`, used at `:1334, :1347, :2084, :2111`),
  the Zed writer merges into existing JSON rather than replacing, and the
  installer sandbox whitelists only the tool's own paths (rule 56 below).
- **Rule 41 (limits per model, rotation per family) — HELD in the bridge.**
  Per-(account, model) benches: `AccountState.model_benches`
  (`server.rs:166`), eligibility check (`server.rs:178-190`), bench scope
  decided per failure (`server.rs:1618-1635`), and the 503 message names the
  pair and the until-time: `"{} until {} (provider limit)"` /
  `"{} until {} (model limit)"` (`server.rs:1703, 1713`) — exactly the
  contract's §4 shape. Rule 43 (errors name the real cause) is likewise held
  on the bridge's refusal paths.
- **Rule 43 — HELD in the daemon's bridge paths, PARTIALLY violated in
  `omega-config`:** 18 `.parse().unwrap_or(default)` coercions
  (`omega-config/src/lib.rs`) turn `SERVER_PORT=abc` into a silent 8080,
  `DB_MAX_CONNS=many` into 25, etc. — the operator's typo is never named
  (filed as **M9**).
- **Rule 46 (every part can be turned off) — MOSTLY HELD, one gap.** Every
  subsystem has an `enabled` flag (21 of them in `settings.rs`: mcp, probing,
  each client target, bridge, update, media_fix, feed, memory…). **Key
  rotation has no off switch**: `rotation` fields are routing vocabularies
  ("bridge"/"direct", or "least_used"/"round_robin"/"sticky"), not
  enable/disable. Filed as **N8** (minor — the bridge itself can be disabled,
  which is the practical off switch).
- **Rule 50 (same topology) — VIOLATED in three concrete pairs:** the two
  title-case-family idioms with different panic behaviour (M7); the eight
  client writers with divergent shapes (`write_antigravity` 195 lines vs
  `write_zed`'s merge-based approach vs the codex TOML cluster); and the MCP
  output cap in three places with three different owners (§1.4).
- **Rule 52 (repair never consumes the evidence) — HELD.**
  `recovery/runner.rs:1-14` states the invariant, `:98-113` snapshots before
  any write into the tool's own quarantine, and the MCP surface is read-only
  by construction (`recovery/mcp.rs:1-13`) with the CLI as the acting surface.
  The rule's cited contract (`RECOVERY-REGISTRY-DESIGN.md`) exists.
- **Rule 53 (resources capped at every turn) — HELD by the audit process,
  UNENFORCED by code.** No build/probe/sweep path in the crates checks host
  load; the rule binds the agents, and this audit obeyed it (builds deferred
  at load 20.17). The daemon's own unit carries `MemoryMax=512M`,
  `MemoryHigh=256M`, `TasksMax=64` (`omega-installer/src/lib.rs:515-517`),
  satisfying rule 37's unit-file clause.

---

## 5. The novice-project complaint, in evidence

Not style opinions — each item below is a marker a maintainer can trip on,
with its file.

### 5.1 Dead code (verified, current)

- **rust-analyzer, today:** `omega-autosvc/src/agents.rs:20` unused import
  `self`; `agents.rs:225-227` `ServedRow.family` never read;
  `projectcmd.rs:327` unused variable `lookup`; `recover.rs:30-31` `name`
  field never read. (M21)
- `omega-config/src/lib.rs:287, 356` — `from_settings` + the
  Go-spelling `FromSettings` alias: zero callers; the alias exists only to
  mirror a Go export name. (`omega-auth/src/lib.rs:31-45` does the same with
  `NewMemoryStore`/`NewMiddleware`/`APIKeyFromContext`/`RequireScope` — four
  `#[allow(non_snake_case)]` wrappers with zero callers, in a crate with zero
  dependents.) (M22)
- `omega-runtime/src/lib.rs:17` — `pub fn test_apply_memory_limit()`: a public
  library function whose body is asserts and whose name is a Go test name; no
  `#[test]` calls it (the five real `#[test]` fns at `:66-91` each re-test a
  case). The whole crate is a vestigial organ: `apply_memory_limit` (`:8-14`)
  only parses an integer — its doc claims it "sets Go's soft memory limit so
  the GC starts working", a mechanism a Rust binary does not have — and the
  sole caller discards the result: `let _ = apply_memory_limit(...)`
  (`omega-cmd-auto-services/src/main.rs:47`). (M8)
- `omega-autosvc/src/cli.rs:157` — `ClientWriters::empty()` documented
  "until a later milestone fills it in"; the milestone filled
  `client_writers()` (`clients.rs:1576`, wired at
  `omega-cmd-auto-services/src/main.rs:133`); `empty()` has zero callers.
  `cli.rs:71-74` still documents `ProviderReport`'s producer as "a later
  milestone". `mediafix.rs:28` likewise. (M23)
- `omega-cmd-setup/Cargo.toml:18-20` — `testing = ["tempfile"]` feature: no
  `cfg(feature = "testing")` exists anywhere in the crate, no gate enables it,
  and the optional dependency is dead weight. A feature flag nothing sets.
  (M15)
- `omega-autosvc/src/service.rs:308` `go_duration_string` and the civil-date
  helpers exist to format Go-style output in a Rust daemon — port artifacts
  kept for parity with a tree that "is not a reference" (rule 33's own words).

### 5.2 Config parsed and never read (the `mcp_models` class — five more found)

| Setting | Parsed/validated at | Assigned to | Read by |
|---|---|---|---|
| `providers.families.<n>.free_marker` | `settings.rs:630`, `validate.rs:271`, `load.rs:264` | (family row) | **nothing** — bridge uses `catalog.rs:209` const table (M1) |
| `mcp.tool_output_cap` | `settings.rs:682`, `validate.rs` | `config.rs:523, 893` | **nothing** in the daemon — `bridgemcp.rs:91` const (M2); only `cmd-media-mcp` reads its own copy via `omega-config` |
| `bridge.rotation` | `settings.rs:439`, `validate.rs:668-674` | `config.rs:474, 847` | **nothing** — the bridge always rotates (M3) |
| `bridge.models` (policy) | `settings.rs`, `validate.rs:676-683` | `config.rs:491, 858` | **nothing** — `server.rs:808` hardcodes `"all"` (C4) |
| `auto_services.goose.config_dir` / `.provider_name` | `settings.rs:442-446` | `config.rs:445-446, 827-828` | **nothing** — the goose writer uses `clients.goose` (`GooseTarget`, `clients.rs:3012` area); the schema carries **two** goose sections and one is dead (M4) |
| `limits.monitor_interval` | `settings.rs:298` | `config.rs:463, 837` | read via `limits_enabled()`/`limit_interval_or()` helpers — **but the helpers' only callers are in `cli.rs:1039-1286`, which is live**; this one is OK (checked and cleared) |

The pattern: the settings layer is built to a higher standard than the
consumers. Validation, defaults, overlays, round-trip tests — all present —
while the last link of the chain (code reading the value) is missing, and the
doc comments claim the link exists. That is why the project "looks novice":
the scaffolding outperforms the plumbing.

### 5.3 Repo hygiene (what `git status` says about the maintainer)

- **The committed repository does not contain the product.** HEAD
  (`4d8b559 Resolve the parity harness against its own directory`) has an
  `omega-autosvc` whose `lib.rs` declares 12 modules; the working tree declares
  24. Untracked: `service.rs`, `clients.rs`, `configcmd.rs`, `bridgemcp.rs`,
  `recovery/`, `register.rs`, `agents.rs`, `projectcmd.rs`, `recover.rs`,
  `feedcmd.rs`, `probeshape.rs`, `mediafix_store.rs` (~20k lines), the three
  contract documents, `verify-port.sh`, `verify/`, `docs/`, `configs/` — plus
  105 modified-but-uncommitted tracked files. The previous commit is titled
  "Record the port's clean-gate milestone"; the gate it records is itself
  untracked. (C1)
- `rust/test-layout.db` — a 20 KB SQLite file **committed** to the repo with
  zero references from any code, script, or document. (M13)
- `rust/rust/target/verify/e2e/home/.config/omega/settings.json` — a stale
  nested artifact directory (a mis-resolved run of `verify/e2e.py`), untracked
  and not ignored; `.gitignore` covers only `rust/target/`.
- Per-crate build dirs outside the workspace target: `rust/crates/omega-bridge/target/`,
  `rust/crates/omega-packaging/target/`, top-level `target/` — none ignored.
- `omega/auto-services` — a compiled Go binary at the repo root; `.gitignore`
  lists `omega/omega-auto-services` and `omega/media-mcp` but not this one.
- `repos-src/` — full clones of the roo-code and kilo-code repositories inside
  the project, untracked and unignored.
- `rust/target/` (11 GB) contains `omega-auto-services.go-backup` and
  `flycheck0` — editor and backup artifacts parked in the build dir.
- `NEXT-BIG-THING.TXT` and `NEXT-BIG-THING.md` — the same scratch document in
  two extensions, both untracked, both at the repo root. (M13)

### 5.4 Docs that describe mechanisms the code does not have

- `omega-cmd-api/src/main.rs:3`: "HTTP API server with **JWT auth
  middleware**" — the file implements a static API-key check against
  `cfg.nvidia.api_keys` (`main.rs:58-60, 271`); the string "jwt" appears
  nowhere else in the crate. (C2)
- `omega-settings/src/settings.rs:626-629`: "the consumer reads the row
  instead of a table in its own source" — no consumer reads the row (M1).
- `omega-runtime/src/lib.rs:5-7`: "sets Go's soft memory limit so the GC starts
  working" — the function parses an integer and the caller drops it (M8).
- `omega-autosvc/src/lib.rs` (pre-audit): "What is deliberately not here yet"
  listed `clients`, `bridgemcp`, `configcmd`, `register`, `recover`, `agents`,
  `token` as future milestones — all present. **Fixed mid-audit by a sibling
  agent**; recorded here because it is the canonical instance of the class.
- `omega-cmd-verify-endpoints/src/main.rs:245-247`: the same comment line
  duplicated verbatim ("Every probe thread is joined before the results are
  read. Unwrapping the" appears twice, the first a dangling fragment), under a
  crate-level `#![allow(dead_code)]` whose excuse ("the probe transport lands
  with the provider crates") is overtaken by events — the provider crates
  landed, as orphans. (M14)

### 5.5 Doc-corpus integrity

- `rust/docs/software/goose/` (4 documents) exists on disk but is linked by
  neither the index (`docs/software/README.md` links 41 folders; 42 exist) nor
  the inventory (`rust/configs/software.40.md` covers 41 clients and says so
  in its header). `rust/verify/build-doc-folders.py:243-268` regenerates the
  index from the inventory, so the next regeneration silently drops goose from
  the index while its folder persists — and goose is a *managed client*
  (`write_goose` exists). The corpus and its generator disagree. (M12)
- `rust/docs/software/copilot_extra.md` — a stray appendix file at the corpus
  root, not a folder, not indexed.
- The inventory file is named `software.40.md`, holds 41 rows, and the folder
  tree holds 42 — three numbers for one corpus. The header honestly records
  the 40-vs-41 discrepancy; nobody recorded 41-vs-42. (M12)
- Provider side is clean: 100 folders × exactly 4 documents each, index links
  all 100.

---

## 6. The five things a maintainer hits first

1. **Opening the daemon to fix anything.** `cargo doc` or a grep lands on
   `omega-autosvc/src/service.rs` — 5,884 lines mixing date math, a semaphore,
   name-based capability guessing, an HTTP prober, persisted state, and the
   cycle. *Smallest fix:* the §1.2 split; start by moving `Stamp`,
   `days_from_civil`, `go_duration_string` (`service.rs:293-353`) into
   `stamp.rs` — a zero-risk extraction that immediately shrinks the file by
   ~250 lines and gives the date logic its own tests.
2. **Trying to change behaviour through the settings file.** The operator sets
   `free_marker`, `mcp.tool_output_cap`, `bridge.rotation`, `bridge.models`,
   or `auto_services.goose.*`; the file validates, saves, and changes nothing
   (§5.2 table). *Smallest fix:* for `free_marker`, add the field to
   `omega_bridge::Account`, populate it in `bridge_account()`
   (`main.rs:172`), and have `free_marker()` read it with `FREE_MARKERS` as
   fallback; for the cap, pass `cfg.mcp_tool_output_cap` to
   `McpServer::new` (`bridgemcp.rs:388-391`); for `bridge.models`, add the
   field to `omega_bridge::Config` and delete the `"all"` literal at
   `server.rs:808`.
3. **Trusting the rules.** Every "Enforced by:" citation in AGENTS.md was
   checked: two name files that do not exist (`AGENTS.md:330`, `:306`), one
   names a gate that does not enforce (cross-target NOTE at
   `verify-port.sh:65`), one names "clippy at zero" while the gate omits
   `-D warnings` (`verify-port.sh:37`), and the numbering itself is broken
   (two rule 29s). *Smallest fix:* add `-D warnings` to the clippy gate, make
   the cross-target check fail (or actually cross-compile), and either create
   `ACTIONABLE-STATUS-TABLE.md` / `DEPLOY-READINESS.md` or strike the
   citations; renumber AGENTS.md once, mechanically.
4. **Looking for the tests in CI.** `.github/workflows/ci.yml` is seven Go
   jobs; not one step runs `cargo fmt`, `clippy`, `build`, or `test`, and
   `release.yml` likewise. The 40-crate Rust workspace — the thing the whole
   repo is becoming — has zero CI coverage, and the local gate that should
   cover it (`rust/verify-port.sh`) is uncommitted. *Smallest fix:* one CI job
   running `rust/verify-port.sh` with `-D warnings` and real cross-target
   builds; commit the script.
5. **Reading the git history to know what is real.** HEAD lacks the daemon
   core, the contracts, the gate, and the doc corpus; ~20k lines live only as
   untracked working-tree state next to a committed orphan database
   (`rust/test-layout.db`), a nested `rust/rust/target/`, and three unignored
   per-crate `target/` dirs. *Smallest fix:* delete `rust/test-layout.db`,
   add `rust/crates/*/target/`, `/target`, `repos-src/`, `omega/auto-services`,
   `rust/rust/` to `.gitignore`, and commit the tree in reviewed slices
   (contracts + gate first, then the daemon core) so history matches claims.

---

## 7. The honest scoreboard

What is genuinely good, with the same precision:

1. **The bridge honours its contract to the letter.** `omega-bridge/src/server.rs`
   contains **zero** `.lock().unwrap()` (poison-tolerant `read_guard`/
   `write_guard` throughout), per-connection `catch_unwind` (`server.rs:1757,
   1806`), the exact 404-envelope-before-auth, 405+`Allow`, 413-at-32-MiB
   shapes (`http.rs:1523-1524`, `server.rs:1084, 2081-2096`), per-(account,
   model) benching (`server.rs:166, 178-190`), and 503/404 messages that name
   account, model, until-time and cause (`server.rs:1419, 1703, 1713,
   2254+`). Rules 11, 12, 14, 41, 43 hold in the one crate whose behaviour
   clients see directly. The contract file is test-asserted, not decorative.
2. **The dependency graph is acyclic** across 40 crates, with `omega-settings`
   a true leaf consumed by seven crates and the injected-lookup design
   (`omega-settings/src/lib.rs:54-56`) making the settings layer hermetic by
   construction — the opposite of `omega-config`'s global-env reads, and the
   difference is visible in how each crate's tests are written.
3. **The recovery subsystem is the best-architected part of the port.**
   Six modules by concern, the evidence invariant operationalised as
   snapshot-first (`recovery/runner.rs:98-113`), rollback-from-snapshot on
   failure, and a deliberately read-only MCP surface with the CLI as the acting
   surface (`recovery/mcp.rs:1-13`). Rule 52 is not just followed, it is
   explained in the code.
4. **The installer carries the safety rules as tested bytes.**
   `ProtectSystem=full` + scoped `ReadWritePaths`
   (`omega-installer/src/lib.rs:519, 532, 555, 568`), `MemoryMax=512M` /
   `MemoryHigh=256M` / `TasksMax=64` (`:515-517`), unit-content tests that
   assert `OnFailure` lives in `[Unit]` not `[Service]` and that no client
   config dir is whitelisted (`:1930-1960`) — rules 1, 5, 37, 56 enforced by
   tests that would fail on regression.
5. **Rule 55 is real:** `ensure_bridge_token` exists and is wired into load
   (`omega-settings/src/load.rs:70`), and validation catches genuine conflicts
   like `allow_anonymous` + `auth_token` together (`validate.rs:660-667`).
6. **The doc corpus is structurally consistent:** 100 provider folders and 42
   software folders, each with exactly the same four documents, generated from
   inventoried configs, with verification dates, source citations, and honest
   discrepancy notes (`configs/software.40.md` header). The knowledge base
   exists; it is only its index and its goose row that are out of sync.
7. **Error messages in the daemon are specific.** No generic
   `Err("failed")`/`Err("invalid …")` literals were found in sampled
   autosvc/feed/mcp/updater paths; failures carry provider, path, and cause
   (e.g. `clients.rs:1813` "existing zed settings are not valid JSON: {e}",
   `server.rs:1623-1635` rotation switches name account, model, until-time,
   HTTP status and scope).
8. **Test discipline is real where it exists:** hermetic fixtures use
   `/home/hermetic` rather than a developer's home (`configcmd.rs:2442` etc.),
   `omega-config`'s tests serialise env mutation behind a guard that restores
   (`omega-config/src/lib.rs:424-470`), and rust-analyzer reports **0 errors /
   5 warnings** across the whole workspace at audit time.
9. **Probe data ships with the binary:** `include_str!("../provider-probes.json")`
   (`probeshape.rs:81`) — the probe-shape floor has no runtime path dependency.
10. **The port resists cargo-cult parity where it matters:** the crate header
    of `verify-port.sh` states plainly that the Go binary is not a reference
    and that divergence must be explained — the right stance, even though the
    gate itself needs the teeth described in C5.

---

## 8. Severity scoreboard

| Severity | Count | IDs |
|---|---|---|
| **Critical** — product wrong, unsafe, or unshipped | **6** | C1 uncommitted product (HEAD lacks daemon core, contracts, gate, docs); C2 api auth split-brain + false JWT claim + orphaned `omega-auth`; C3 seven orphan crates / 5,807 lines; C4 bridge hardcodes `models_policy="all"` against `free_only` default (cost impact); C5 CI has zero Rust coverage and the gate's own teeth are missing (`-D warnings`, cross-target, contract-presence-only); C6 15 s contract bench vs 30 s default with a test enshrining 30 |
| **Major** — a maintainer is actively harmed | **24** | M1 `free_marker` dead setting vs `FREE_MARKERS` table; M2 `mcp_tool_output_cap` dead vs const; M3 `bridge.rotation` dead + validated-but-unconsumed vocabulary; M4 `bridge.models` dead + two goose sections; M5 `classify_model` hardcoded capability table (rule 38); M6 Zed writer panics on malformed user settings; M7 title-case-family double panic idiom, two divergent copies; M8 `omega-runtime` vestigial no-op + dead `test_*` fn; M9 `omega-config` silent coercions + hardcoded `NVIDIA_API_KEY_1..3` + `0.0.0.0` default; M10 AGENTS.md numbering (two 29s, 51-53 out of order, duplicate 9/32); M11 phantom enforcement citations (×2); M12 goose folder orphaned from index+inventory, stray `copilot_extra.md`, 40/41/42 count drift; M13 repo hygiene (committed orphan db, nested targets, unignored binaries/clones, 11 GB target with foreign artifacts); M14 verify-endpoints dead-code allow + missing default config + duplicated comment; M15 dead `testing` feature flag; M16 Windows graceful-shutdown no-op (rules 7/54); M17 feed drags the 13k-line bridge crate for an HTTP parser; M18 bridge logs to `eprintln!` only — rotation switches never reach the structured log (rule 14); M19 two config systems, cap in three places, dead `from_settings`/`FromSettings`; M20 stringly-typed enums ×9 rotation fields with two vocabularies + `policy_for(&str,&str)->String`; M21 current dead-code/unused warnings (4 sites); M22 Go-spelling alias cargo-cult; M23 stale "later milestone" docs (3 sites); M24 e2e hardcoded ports + work dir under `target/`, verify-port writes to cgroup-capped `/tmp` |
| **Minor** | **8** | N1 `unreachable!()` pattern (guarded, fragile); N2 `into_inner().unwrap()` after catch_unwind (guarded); N3 `stream.take().expect` (guarded, contained); N4 `apply.rs:186` expect (guarded); N5 installer ascii expect (guarded); N6 `rpm_path.to_str().unwrap()` (non-UTF8 edge); N7 ~150 poison-class `.lock().unwrap()` sites outside service.rs; N8 no off switch for key rotation (rule 46 gap) |
| **Fixed mid-audit by sibling agents** (recorded, not filed) | 4 | autosvc lib.rs stale section + misplaced doc; omega-auth lib.rs false middleware claim; `NOT_PORTED` dead const; omega-config env double-read unwrap |

**Total filed: 38** (6 critical, 24 major, 8 minor).

The operator's complaint is accurate, and the reason is not style. The
scaffolding — contracts, settings validation, doc corpora, rule books — is
built to a professional standard, but the last link of every chain is missing:
settings values nobody reads, crates nothing compiles in, rules citing
enforcement that does not exist, a gate that does not enforce, CI that ignores
the language the project is being ported to, and a commit history that does
not contain the product. A codebase looks novice when its documentation
outperforms its plumbing; this one's plumbing is good in the bridge and the
recovery subsystem, and missing in the seams between everything else.