# AUDIT — Failure behaviour, whole Rust workspace

**Source:** read-only failure-behaviour audit of all 39 crates under `rust/crates/` *(the workspace holds 40 crates today — `omega-cmd-updater` landed after this audit)* (80,521 `.rs` lines; ~56.3k non-test / ~24.3k test by a string-and-comment-aware `#[cfg(test)]` mask).
**Date:** 2026-12-14. **Method:** source reading only; no builds, no tests (disk quota-capped). `ripgrep` + a Python mask that classifies every line PROD/TEST by brace-matching each `#[cfg(test)] … { }` region with comments/strings/char literals stripped; every count below is PROD-only.
**Context:** NEXT-BIG-THING.md part 1 (project-wide defect audit); AGENTS.md rule 25 (findings are fixed, not filed); the target pattern is `omega-bridge/src/server.rs:402-423` `read_guard`/`write_guard`/`mutex_guard` (`lock.read().unwrap_or_else(|poisoned| poisoned.into_inner())`).

**Note on line numbers:** the workspace was being edited by other agents during this audit, and line numbers moved mid-pass. Line numbers are a snapshot; the code text is included with each site so findings stay findable.

## Headline totals (non-test code)

| Pattern | Count | Where it concentrates |
|---|---|---|
| `.lock()/.read()/.write()` `.unwrap()` (direct poison panics) | **146** | autosvc 48, feed 38, jobs 12, registry 11, circuit 7, continuity 7, production 7, metrics 6, cmd-media-mcp 3, auth 2, health 2, settings 2, middleware 1 |
| other `.unwrap()` | 25 | listed in §6 |
| `.expect(` | 27 (8 are a parser helper named `expect` returning `Result`, not panics) | listed in §6 |
| `panic!` / `todo!` / `unimplemented!` / `transmute` | **0** | — |
| `unreachable!` | 3 | all contained (§6) |
| `assert!` in prod | 8 (+3 `debug_assert!`) | omega-runtime public test fn (5), omega-database (3) |
| `unsafe` | 40 | fsx 14, installer 9, fslock 6, autosvc 4, updater 3, cmd-api 2, cmd-media-mcp 2 |
| `#[allow(...)]` | 48 | 25 `dead_code`, 13 `non_snake_case`, rest clippy |
| `as` integer casts | 286 | only the omega-config ones truncate on real input (§4) |
| `#[ignore]` tests | **1** | reason still true (§5) |
| `std::mem::forget` | 1 | deliberate (§7) |

---

## 1. Top 20 failure-behaviour defects, ranked

Classes: **WEDGES** = poison/dead-channel, something stops working permanently · **CASCADES** = crash of a daemon that should have kept serving, or lost state · **REACHABLE-BY-INPUT** = a remote peer or a malformed file can trigger it.

**1. `omega-autosvc`'s probe semaphore can never recover — `service.rs:381, 389, 396, 412`** (`let mut taken = self.taken.lock().unwrap();` / `taken = self.freed.wait(taken).unwrap();` / `wait_timeout(taken, limit - now).unwrap()`; release path repeats at `:412`). One panic anywhere while the `SlotPool` guard is held poisons both the mutex and the condvar; every subsequent `acquire` panics. Class **WEDGES** — the daemon's whole probe/allowlist engine dies permanently while the process keeps running. Affected: every provider cycle, every model list, every client config. Fix: `let mut taken = mutex_guard(&self.taken);` and `.wait`/`.wait_timeout` errors via `unwrap_or_else(|p| p.into_inner())` — the bridge's pattern, four lines.

**2. A panicking provider's report is written to index 0 — `service.rs:2862-2884`** (`handles.push(scope.spawn(move || { let report = service.run_provider(...); (index, report) }));` then `handle.join().unwrap_or_else(|_| (0, ProviderReport{ id:"unknown", reason:"internal error", …}))` → `reports[index] = report;`). The panic happens *inside* the closure before `(index, report)` is built, so the join error loses the index and the "internal error" report overwrites provider 0's real report, which is then persisted as roster state. Class **CASCADES** (state loss + a lie in the cycle report). Fix: wrap `run_provider` in `catch_unwind` *inside* the spawned closure and return `(index, error_report)` so the index survives.

**3. `omega-feed`'s 38 poison panics sit behind a `0.0.0.0` bind** — `keypool.rs` (22 single-line: `:159, 172, 202, 211, 230, 284, 299, 318, 332, 346, 357, 366, 375` plus `entry.lock().unwrap()` filters; inner `:137, 142, 228, 229, 324` read, `:181, 384, 389` write), `server.rs:124-235` (9), `proxy.rs:212, 219, 235, 242` (4, two multi-line), `middleware.rs:92, 134` (2); bound at `feedcmd.rs:114` (`TcpListener::bind(("0.0.0.0", port))`). A per-entry `Mutex<KeyEntry>` design means one poisoned key entry kills every later request that touches that key; the per-connection `catch_unwind` (`feedcmd.rs:221-229`) contains the request but not the poison. Class **WEDGES**, **REACHABLE-BY-INPUT**. Fix: poison-recovering guards, or collapse the per-entry mutexes into the `PoolInner` pattern.

**4. `SseLines` reads an unbounded line from the upstream — `upstream.rs:385-397`** (`let mut line = String::new(); let read = self.reader.read_line(&mut line)?;` — no cap). A remote provider (or anyone who can answer on the upstream socket) that sends one unterminated `data:` line grows the String until the bridge daemon OOMs — a rule-37 violation. Class **REACHABLE-BY-INPUT**. Fix: `let mut lim = self.reader.by_ref().take(SSE_LINE_CAP); lim.read_line(&mut line)?;` with a cap like 1 MiB.

**5. The Responses surface silently drops multi-turn history — `responses_surface.rs:1048-1051`** (`if !parsed.previous_response_id.is_empty() { // The bridge is stateless; conversation history is replayed in input. }` — an empty block). A Codex client that sets `previous_response_id` gets an answer built from this turn alone, with no error and no warning: every prior turn is lost. Class **CASCADES**. Fix: either answer 400 naming the limitation while a store is absent, or keep a bounded conversation store keyed by response id.

**6. The Gemini surface bypasses `prepare_chat` — `gemini.rs:889-907` vs `server.rs:1093`.** The chat surface runs `prepare_chat` (`invalid_conversation` + `sanitize_tool_call_arguments` + body checks); the Gemini surface builds `ChatCall` by hand (`let call = ChatCall { body: chat_body.into_bytes(), … }`) and calls `forward_chat` directly. So a Gemini/`generateContent` body skips the pre-provider rejections (rule 16: a provider call is burned on a body the bridge could refuse) and skips tool-call sanitisation. Class **REACHABLE-BY-INPUT**. Fix: run the translated body through the two shared checks (or through `prepare_chat`) before `forward_chat`.

**7. `omega-config` narrows settings `i64`s blindly — `lib.rs:16, 26, 293-345`** (`.unwrap_or(8080) as u16`, `port: settings.server.port as u16`, `max_conns as i32`, `worker_count as i32`, `queue_size as i32`, `after_turns as i32`, … 15 fields). Settings values are operator-editable `i64`s; a `port: 70000` silently binds 4464, a `max_conns` above `i32::MAX` wraps negative. Class **REACHABLE-BY-INPUT**, currently *latent* — `from_settings` has no non-test caller (the two binaries use `omega_config::load`, env-only; the daemon has its own `config_from_settings` at `config.rs:477`, which keeps ports as `i64` and validates `1..=65535`). Fix: `u16::try_from(…).map_err(...)` / widen the struct fields.

**8. The client-config writers panic on valid-but-wrong operator files — `clients.rs:2825, 2829` and `clients.rs:1808-1818`.** In the goose writer, `root.entry("providers").or_insert_with(|| Mapping::new())` leaves an existing scalar/sequence in place, then `providers.as_mapping_mut().unwrap()` panics; the same shape at `:2829` for the account entry. In the zed writer, `root.get_mut("language_models").unwrap()` then `.as_object_mut().unwrap()` panics when the operator's `settings.json` carries a non-object `language_models`/`openai_compatible`. The goose writer already shows the right pattern 12 lines up (`clients.rs:2811-2818`, an `ok_or_else` with a warning). Class **REACHABLE-BY-INPUT** (panic inside the daemon's config-write pass, which runs during cycles and shutdown). Fix: replace each `unwrap()` with the `ok_or_else` error path already used for the root.

**9. The MCP readers are unbounded — `omega-mcp/src/server.rs:300` and `omega-cmd-media-mcp/src/main.rs:151`** (`match stdin.lock().read_line(&mut line)`). One client sending a huge line with no newline OOMs the MCP server. Class **REACHABLE-BY-INPUT**. Fix: `let mut lim = stdin.lock().take(MAX_FRAME); lim.read_line(&mut line)` and treat an over-long frame as a protocol error.

**10. `omega-autosvc`'s 48 poison panics sit in the daemon — `service.rs` (18), `mediafix.rs` (18), `mediafix_store.rs` (9), `cli.rs` (3)** (all `.lock().unwrap()`, several multi-line: `mediafix.rs:1160, 1171, 1224, 1304`, `service.rs:903`). These guard the probe engine, the media-fix database handle, and the daemon loop's sweep slot. Class **WEDGES**. Fix: the same mechanical migration as the bridge; the sweep-slot guards at `cli.rs:355, 368, 376` are the cheapest first win.

**11. `omega-installer`'s `unsafe` has no safety argument, and one loop is unbounded — `lib.rs:483-497`** (`while *ptr.add(len) != 0 { len += 1 }` inside `c_str_to_string`, called at `:466-470` and `:475-479` on `getpwuid`'s `pw_name`/`pw_dir`), plus `lib.rs:461` (`unsafe { getuid() }`). The null checks are present, but (a) no `# Safety` is written next to any of the blocks; (b) the loop is unbounded and relies on `getpwuid`'s static buffer being NUL-terminated; (c) `getpwuid` is not thread-safe. Class: safety gap with a contained-today blast radius. Fix: write the SAFETY argument at each block, bound the loop.

**12. `omega-updater`'s `execve` has no safety argument — `reexec.rs:59`** (`let status = unsafe { execve(path.as_ptr(), argv.as_ptr(), envp.as_ptr()) };`). The invariants hold (NUL-terminated `CString`s, null-terminated vectors), but nothing says so at the call, unlike its two sibling signal sites which do carry SAFETY comments. Fix: add the four-line SAFETY comment naming the NUL-termination invariant.

**13. `RtlGenRandom`'s length narrows — `sign.rs:243`** (`unsafe { RtlGenRandom(buf.as_mut_ptr().cast(), buf.len() as u32) }`): a general-purpose helper taking `&mut [u8]` truncates a `usize` into the Win32 `u32`; over 4 GiB the call writes fewer bytes than the caller asked for. Unreachable today (callers pass 32 bytes) but it is the wrong shape for a shared helper. Fix: `u32::try_from(buf.len())?` plus a SAFETY comment.

**14. `omega-cmd-api` is the one signal site without a SAFETY comment — `main.rs:40`** (`unsafe { signal(SIGINT, Some(handle_signal)); signal(SIGTERM, …); }`). Its two siblings (`omega-autosvc/src/cli.rs:1356` and `omega-cmd-media-mcp/src/main.rs:57`) both carry "SAFETY: `signal` is libc's, which `std` already links on unix; the handler is a plain function that performs one atomic store". Class: inconsistency in the one audit class where the workspace otherwise documents itself. Fix: copy the comment.

**15. `omega-database` asserts on page shape where a return would do — `btree.rs:262, 287, 298`** (`assert!(children.len() >= 2, "an interior page needs >= 2 children")`), plus `pager.rs:168` (`assert_eq!(data.len(), PAGE_SIZE)`) and the debug-only `btree.rs:204, 205, 248`. The database reads Crush SQLite files from the operator's real `$HOME` (the media-fix sweeps), so a corrupt or foreign file reaches these assertions and panics the writer mid-run. Class **REACHABLE-BY-INPUT** (malformed file). Fix: return `Err` on the page-shape checks; keep `debug_assert!` for the rest.

**16. `omega-packaging` unwraps operator-supplied paths — `build.rs:151, 178, 266, 279`** (`deb_path.to_str().unwrap()`, `rpm_path.to_str().unwrap()`, `dir.to_str().unwrap()`, `artifact.to_str().unwrap()`). A non-UTF-8 output path panics the release build *after* artifacts exist — the release then has no checksums/signature. Class **REACHABLE-BY-INPUT** (CLI argument). Fix: `to_str().ok_or_else(|| … "not UTF-8")?`.

**17. The memory ledger can lose a line — `omega-memory/src/lib.rs:831`** (`let tmp_name = format!(".omega-mem-{}", std::process::id());` with `create_new(true)`). Two writers in one process collide on the same temp path, and two processes race read-modify-write on the ledger file with no file lock, so one append can be silently lost. Class **WEDGES-lite** (the ledger's contract is "never drop decisions"). Fix: unique temp name (`{pid}-{counter}-{nanos}`) and an `omega-fslock` lock around append/compact.

**18. The rate limiter's request-path lock unwraps — `omega-middleware/src/rate.rs:159`** (`let mut guard = self.state.lock().unwrap();` — the only one left here; the cleanup thread was already fixed to recover poison and read the interval before waiting, `:103-117`), and the feed's copies at `omega-feed/src/middleware.rs:92, 134`. Class **WEDGES**-on-poison: one poison and every subsequent request through any limiter panics. Fix: `unwrap_or_else(|p| p.into_inner())`.

**19. `omega-jobs` picks processors in hash order — `lib.rs:369-377`** (`for (prefix, processor) in inner.processors.iter() { if model_id.starts_with(prefix) { return Some(processor.clone()); } }` — `HashMap` iteration). When two registered prefixes both match a job's model, which processor runs depends on the hash seed, so the pool mis-routes jobs nondeterministically and the behaviour is untestable. Class: wrong-answer (not a crash). Fix: longest-prefix match with a deterministic tiebreak, or a `BTreeMap`.

**20. The feed's agent map is unbounded and never reaped — `omega-feed/src/server.rs:75, 162-235`** (`agents: Mutex<HashMap<String, AgentInfo>>`; `release_agent` runs only on an explicit release and at shutdown; `RateLimiter::cleanup` at `middleware.rs:132` has no caller in the serve loop). On the `0.0.0.0` bind, every registering agent that disconnects without release leaks an entry and its key assignment forever. Class: slow **WEDGES** (memory + key exhaustion). Fix: wire a reaper on the accept poll.

**Honourable mentions (fixed or bounded since the 2026-12-13 project audit, recorded so nobody re-fixes them):** the `Arc::try_unwrap(run).unwrap()` guaranteed panic (`omega-cmd-verify-endpoints/src/main.rs:238-246`) is fixed — threads join first, `Err` exits 5 with a message, poison recovered; the rate-limiter lock-across-`recv_timeout` is fixed (`omega-middleware/src/rate.rs:103-117`); the media-mcp 40 ms sleep is gone (`omega-cmd-media-mcp/src/main.rs:163`); the daemon busy-spin is bounded by `deadline.max(SHUTDOWN_POLL_INTERVAL)` (`omega-autosvc/src/cli.rs:1045`, 250 ms); the bridge now pools its ureq agents (`omega-bridge/src/upstream.rs:215-236`); metrics' duration vector is capped at 1000 (`omega-metrics/src/lib.rs:63-66`); MCP `structuredContent` is sanitised (still uncapped, `omega-mcp/src/server.rs:252-258`); `omega-memory` now implements append/read/compact/search (`lib.rs:200, 225, 314, 367`).

---

## 2. Per-crate table — `.lock().unwrap()` and `.read()/.write() .unwrap()` in non-test code

Migration plan: promote `server.rs:402-423` into a shared crate and go crate-at-a-crate in the order of the "Total" column.

| Crate | `.lock().unwrap()` | `.read().unwrap()` | `.write().unwrap()` | Total | Hot spots (file:count) |
|---|---|---|---|---|---|
| omega-autosvc | 48 | 0 | 0 | **48** | mediafix.rs 18 (incl. 4 multi-line), service.rs 18 (incl. 1), mediafix_store.rs 9, cli.rs 3 |
| omega-feed | 30 | 5 | 3 | **38** | keypool.rs 22, server.rs 10 (incl. 1 multi-line), proxy.rs 4 (incl. 1), middleware.rs 2 |
| omega-jobs | 12 | 0 | 0 | **12** | lib.rs 12 (incl. 1 multi-line) — guarded bodies, but one poison wedges the orchestrator |
| omega-providers-registry | 0 | 10 | 1 | **11** | types.rs 11 (3 read unwraps multi-line) — **no consumers today** |
| omega-circuit | 7 | 0 | 0 | **7** | lib.rs:150, 179, 218, 223, 228, 263, 274 — **no consumers today** |
| omega-continuity | 7 | 0 | 0 | **7** | manager.rs 37, 54, 69, 83, 101, 168, 183 — media-mcp's continuity surface |
| omega-production | 7 | 0 | 0 | **7** | store.rs 129, 134, 147, 185(multi), 192, 203, 211 — media-mcp's asset store |
| omega-metrics | 0 | 1 | 5 | **6** | lib.rs 58, 72, 78, 84, 90, 104 — **no consumers today** |
| omega-cmd-media-mcp | 3 | 0 | 0 | **3** | backends.rs 143, 151, 163 (all multi-line) — the tool-call hot path |
| omega-auth | 0 | 1 | 1 | **2** | store.rs 60, 67 — **no consumers today** |
| omega-health | 0 | 1 | 1 | **2** | lib.rs 75, 80 — used by cmd-api |
| omega-settings | 2 | 0 | 0 | **2** | watch.rs 250/251, 257/258 (multi-line) — `RecordingLogger::info/warn` panic on poison while `lines()` silently empties (`:241-243`) |
| omega-middleware | 1 | 0 | 0 | **1** | rate.rs 159 — the request path |
| **Total** | **117** | **18** | **11** | **146** | `omega-bridge`: **0** (the target) |

Variants checked and found absent: `.lock().expect(`, `.read()/...expect(`, `.lock().map(`, `.lock().ok()`, `.try_lock().unwrap()` — zero occurrences in non-test code.

---

## 3. `unsafe` blocks whose safety argument is not written next to them

Clear gaps (no SAFETY argument anywhere near the block):

1. `omega-updater/src/reexec.rs:59` — `execve` call; invariants hold but unwritten.
2. `omega-updater/src/sign.rs:243` — `RtlGenRandom` call; no argument, and the length narrows (defect 13).
3. `omega-cmd-api/src/main.rs:40` — `signal` call; its two sibling copies carry the SAFETY comment, this one does not.
4. `omega-installer/src/lib.rs:461, 466, 470, 475, 479` and the loop at `483-497` — `getuid`/`getpwuid`/`c_str_to_string`; only a generic "no side effects" comment on the extern block (`:437-439`); the unbounded scan loop has no bound argument.

Partial documentation (callee carries a `# Safety` section, call sites rely on it): `omega-fsx/src/replace_windows.rs` — `replace_file_w` (`:136`), `move_file_ex` (`:162`), `rename_ex` (`:185`) each carry `# Safety`; the call sites (`:60, 66, 93, 103, 115, 118, 119, 137, 163, 188`) do not repeat it. Acceptable, but the audit asks for the argument *next to* the block, so the ten call sites are worth one line each.

Correctly documented (no action): `omega-autosvc/src/cli.rs:1356`, `omega-autosvc/src/installcmd.rs:41` (both extern and call), `omega-cmd-media-mcp/src/main.rs:57`, `omega-fslock/src/lock_unix.rs:52, 75` and `lock_windows.rs:93, 125`.

## 4. Narrowing casts that can truncate on a real input

- **The only real-input truncations: `omega-config/src/lib.rs:16, 26, 293-345`** — 15 settings `i64 → u16/i32` casts on operator-editable values (defect 7). Currently latent (`from_settings` has no non-test caller); the daemon's own path keeps `i64` and validates, so it is correct.
- `omega-updater/src/sign.rs:243` — `buf.len() as u32` into a shared helper (defect 13).
- Truncation only above thresholds the tool's own inputs cannot reach today (theoretical, named for completeness): `omega-packaging/src/deb.rs:156, 209` (ar/tar size fields; >4 GiB member), `omega-updater/src/zip.rs:234-269`, `omega-database/src/format.rs:472`, `:604` (`left_child as u32`, >2³² pages), `omega-memory/src/lib.rs:272` (`(bytes / 4) as i32` token estimate), `omega-jobs/src/lib.rs:570, 591, 593`, `omega-production/src/mediaspec.rs:66` / `store.rs:170`.
- Widening or char-domain casts (benign): the `c as u32 < 0x20` escape checks in the JSON writers, `(byte >> 4) as usize` digests, `u16::try_from`-guarded binds.

## 5. `#[ignore]` tests

There is exactly **one** in the workspace: `omega-autosvc/src/service.rs`, `#[ignore = "fake TCP server + ureq request/response timing is race-prone (fixed 50ms startup sleep is unreliable on slow CI); enable once a ready-probe or proper mock HTTP is used"]` on `fn test_happy_path_with_fake_server` (line moved 3775 → 3790 → 4167 during this audit; search the attribute text). **The reason is still true:** its `FakeServer` (`service.rs`, ~`:4003-4030` in the current file) binds an ephemeral port with no readiness probe and the test still does `std::thread::sleep(Duration::from_millis(50))` before its first request. Verdict against the operator's rule: named-out-of-scope with an accurate reason — keep, or fix by adding a connect-retry loop to `FakeServer::start` and deleting the sleep. Every other test in the workspace runs.

## 6. Inventory of the remaining panic-family sites in non-test code

**Contained `.expect(`s with a named guard above:** `omega-settings/src/decode.rs:359`; `omega-autosvc/src/configcmd.rs:710` (callers pass non-empty const path slices), `:772, :775` (parse of compile-time constants), `:977, :1108`; `omega-continuity/src/manager.rs:55, 72, 84, 102, 169, 186` (`self.ready()?` runs first); `omega-production/src/assembly.rs:671`; `omega-installer/src/lib.rs:118`; `omega-updater/src/sign.rs:140` (length validated 8 lines up). **False positives:** `omega-settings/src/json.rs:203, 224, 238, 285` and `omega-bridge/src/catalog.rs:1466, 1477, 1491, 1511` are `self.expect(…)` — a parser helper returning `Result`, not a panic. **One real risk:** `omega-autosvc/src/cli.rs:1313` `.expect("spawn the media-fix thread")` — a failed `thread::Builder::spawn` panics the daemon at startup; fix by logging and disabling the sweep. **Test-shaped code in prod:** `omega-settings/src/testutil.rs:39` and `omega-runtime/src/lib.rs:17-41` (`pub fn test_apply_memory_limit()` with five `assert_eq!`s compiled into the library's public API; `omega-runtime/src/limits.rs` is not declared by `lib.rs` at all and is dead).

**Non-lock `.unwrap()`s (25), all reviewed:** internal-invariant unwraps guarded on the same or preceding lines — `omega-database/src/btree.rs:150-154`; `omega-autosvc/src/clients.rs:176`, `:211-215`; `omega-config/src/lib.rs:152` (env read twice in-process — harmless, bind the first `Ok`); `omega-packaging/src/sha256.rs:86` (`hex_decode`, `#[allow(dead_code)]`, no callers — delete it rather than keep a panicking dead helper). The two config-writer unwraps and the four `to_str()` unwraps are defects 8 and 16.

**`unreachable!()`s (3), all contained:** `omega-database/src/format.rs:379, 429`; `omega-autosvc/src/clients.rs:142` (both call sites are inside match arms already restricted to `Str|Bool|Num`).

---

## 7. Killed by design — do NOT fix these

1. **`omega-bridge`'s poison-recovering guards** (`server.rs:402-423`, in use at `:168, 596, 601, 634, …`) — the target pattern; an "unlock the unwrap" change here would be a regression.
2. **`panic = "unwind"`** (`rust/Cargo.toml:71-76`) — the daemon's per-provider panic isolation depends on it.
3. **Per-connection and per-accept `catch_unwind`** (`omega-bridge/src/server.rs:1653, 1696-1705`; `omega-autosvc/src/feedcmd.rs:221-229`) — Go's per-goroutine recover boundary; removing it turns one request panic into a dead listener.
4. **`omega-jobs`' poison-aware worker exit** (`lib.rs:443-450`) and **per-job `catch_unwind`** (`lib.rs:473-515`) — a panicking processor fails the job instead of shrinking the pool.
5. **`omega-cmd-verify-endpoints`' joined-then-`try_unwrap` shape** (`main.rs:226-246`) — the Err path now exits 5 with a message rather than panicking.
6. **`omega-middleware/src/rate.rs:103-117`** — reading `cleanup_interval` under a short-lived recovered guard *before* `recv_timeout`; the previous lock-across-wait is the defect this replaced.
7. **`omega-middleware/src/timeout.rs:98` `std::mem::forget(worker)`** — documented detach of an over-time handler that owns its own buffer; no leak or double-free.
8. **`omega-updater/src/reexec.rs:95` `#[allow(unreachable_code)]`** — the block after `std::process::exit(0)` exists to type-check the `Err` path.
9. **`omega-bridge/src/upstream.rs:215-236` pooled `OnceLock` agents** — the fix for fresh-agent-per-call, not a defect.
10. **`omega-autosvc/src/cli.rs:1131` `continue` with `deadline.max(SHUTDOWN_POLL_INTERVAL)` (`:1045`)** — bounded at 250 ms; the earlier busy-spin analysis is obsolete.
11. **The contained expects/unwraps listed in §6** — each names its guard; converting them to `?` would change signatures for no behavioural gain.
12. **`omega-autosvc/src/service.rs`'s `probe_slot_limit`'s `configured as usize`** — guarded by the `< 1 → 6` branch above it.
13. **`omega-bridge/src/http.rs:374` `self.stream.take().expect("stream present")`** — the `is_none()` early return proves it, and the per-connection catch_unwind backstops it.
14. **`omega-packaging`'s DEFLATE stored blocks** — documented as the no-external-compression tradeoff; every real consumer reads them.
15. **`omega-middleware/src/cors.rs` and other `non_snake_case` allows** — deliberate Go-spelling constructors, matching the port's parity surface.

**Not killed by design, despite looking plausible:** `omega-bridge/src/http.rs`'s unconditional `Connection: close` (the keep-alive blocker — a response-system defect against the operator's "super fast bridge" priority; `upstream.rs`'s pooled agents cannot pay off while every response closes the socket), and `omega-settings/src/watch.rs:241-243`'s `lines()` swallowing a poisoned lock by returning an empty Vec.

**Could not determine without building:** whether `omega-updater/src/apply.rs:186`'s `copied.expect("checked above")` compiles at all — it reads as a use-after-move of an `io::Result<u64>`; compile-check it before touching it (carried over from the prior audit, still unverified).