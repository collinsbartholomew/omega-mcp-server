# AUDIT — Project-wide defects and better approaches

**Source:** cindy-project-defect-audit, read-only audit of all 39 crates under `rust/crates/` *(the workspace holds 40 crates today — `omega-cmd-updater` landed after this audit; see the doc-truth-audit re-verification note below)*.
**Date:** 2026-12-13. **Method:** source reading only; no builds or tests (disk quota-capped).
Commands run: `cargo fmt --all -- --check` (exit 0, clean).
**Context:** NEXT-BIG-THING.md part 1 — "check every single part of the project to know if anything is
wrong with them or where a better approach can be taken".

**Volume:** 72,516 lines of `.rs`. 1,161 panic-pattern hits in non-test code, of which **230 are
outside `#[cfg(test)]`**. By the operator's own rule — *a contained panic must not crash the daemon,
so unwrap on a lock guard is a defect, unwrap on a parse of a value the code itself constructed is
not* — the workspace has **143 `.lock()/.read()/.write()` `.unwrap()`s in production code**, and
they are near-uniformly the defect kind. **`omega-bridge` is the one crate that gets it right.**

---

## B. KILLED BY DESIGN — do NOT "fix" these

These look wrong and are deliberate. They are either named in `AGENTS.md` rules 34-50 or
`RUST-PORT-PLAN.md` §12, or the code says why.

1. **`omega-bridge`'s poison-recovering guards instead of `.unwrap()`** — `server.rs:381-392`
   `read_guard`/`write_guard`/`mutex_guard` recover `PoisonError::into_inner()`. This is the
   **target** pattern, modelled on Go's `sync.RWMutex` having no poison state. **Copy this; do not
   remove it.** Every other crate's `.lock().unwrap()` should be migrated to this or equivalent.
2. **`omega-updater/src/sign.rs:140` `.expect("the length was just checked")`** — the length is
   validated 8 lines above. A self-contained parse. Not a defect by the operator's rule.
3. **`omega-jobs`' lock-not-held-across-`recv()`** — `lib.rs:437-455`. The comment records the exact
   bug fixed ("a pool of N behaved exactly like a pool of 1").
4. **`omega-jobs`' `catch_unwind` per job and poisoned-worker exit** — `lib.rs:440-447, 470, 508-522`.
5. **`omega-bridge`'s per-connection `catch_unwind`** — `server.rs:1481-1490`. Go's `net/http`
   recovers per goroutine; the same boundary.
6. **`panic` strategy left at `unwind`** — `rust/Cargo.toml:31-34` says so explicitly, because
   `catch_unwind` is the daemon's per-provider panic isolation. **Do not set `panic = "abort"`.**
7. **`omega-feed/src/middleware.rs`'s capped client map** — `middleware.rs:93-100` sheds with 503 at
   `MAX_CLIENTS` rather than growing. Correct design (the uncapped cousin in
   `omega-middleware/rate.rs` is the defective one).
8. **`omega-database`'s hand-written SQLite format code** — §12 records rusqlite and PostgreSQL were
   both rejected deliberately; §10 and `lib.rs:20-28` enumerate what is not ported and why.
9. **`omega-storage`'s `LocalStorage` instead of S3** — `lib.rs:7-12` names it a documented seam with
   the reason (no SigV4 client in std-only).
10. **`omega-continuity`'s `StoreBackend` trait + `InMemoryStore`** — §5.5 and `lib.rs:12-21` name it
    as the seam. (The *stale doc claim* that `omega-database` is still a skeleton **is** a defect.)
11. **`omega-packaging`'s DEFLATE stored blocks** — `lib.rs:6-10`: "Minimal stored-block
    (uncompressed) encoding … produces larger files than compressed output but is valid … and
    avoids the need for external compression crates." Deliberate, documented, and every real consumer
    reads it.
12. **The hardcoded defaults in `omega-settings/src/defaults.rs`** (families, base URLs,
    `primary`/`small` model ids) — §12 and `NEXT-BIG-THING.md` name the defaults seed as the
    documented exception to rules 38/39. The COARENA `enabled: true` mismatch is **not** exempt.
13. **`omega-bridge`'s deliberate divergence from Go's `resolve`** — `server.rs:828-831` records it as
    the operator's final ruling (prompt 889). Keep. (The registry crate's *claim* that it is the one
    shared implementation is the defect.)

**Not killed by design, despite looking plausible:** `omega-bridge`'s `Connection: close`
(`http.rs:396`) is not documented anywhere as a decision, unlike everything above.

---

## C. TOP 15 DEFECTS, ranked

> **Re-verified 2026-12-16 (doc-truth audit), read-only.** State column
> updates below were checked against the current tree: #2, #3, #4, #5, #6,
> #7, #11 and #14 are closed; #10 is half closed (sanitised, still uncapped);
> #8, #9, #13 and #15 are verified still open. The per-crate notes below the
> table carry the same treatment (omega-cmd-worker and omega-database updated).

| # | Where | What breaks | Who is affected | Smallest fix | State |
|---|---|---|---|---|---|
| 1 | `omega-cmd-api/src/main.rs:288-305` | `AuthHandler` checks only `starts_with("Bearer ")` and **never compares the token**. Every protected route accepts any bearer string. No JWT exists despite the doc. | Every client of the `api` binary; the whole REST surface is unauthenticated | Compare against `api_keys` with a constant-time compare, reusing the bridge's pattern | **DONE** — `constant_time_eq` + `bearer_token` + `authorized` landed, case-insensitive scheme |
| 2 | `omega-cmd-verify-endpoints/src/main.rs:209` | `Arc::try_unwrap(run).unwrap()` runs while spawned probe threads still hold clones → **guaranteed panic**; report never written, all results lost | The endpoint-verification tool is non-functional | Collect the `JoinHandle`s in a `Vec` and `join()` each before `try_unwrap`; drop the `Arc` entirely | **DONE (2026-12-16)** — `try_unwrap` now runs in a `match` after the threads join (`main.rs:257`); the Err path exits 5 with a message |
| 3 | `omega-middleware/src/rate.rs:95` | The limiter's cleanup thread holds its own `Mutex` across the whole `recv_timeout(cleanup_interval)`; every request then blocks on that mutex for up to the interval (60 s default) | Every request through any `RateLimiter` — up to a minute of added latency | `let interval = { let g = state_clone.lock().unwrap_or_else(\|p\| p.into_inner()); g.cleanup_interval };` then `stop_rx.recv_timeout(interval)` | **DONE (2026-12-16)** — the interval is read under a short recovered guard before the wait (`rate.rs:103-117`); the request-path unwrap at `:159` remains (DOC-TRUTH-AUDIT CD-8) |
| 4 | `omega-cmd-media-mcp/src/main.rs:167` | `thread::sleep(40ms)` **after every JSON-RPC response** — a hard 25 responses/second ceiling on every tool call | Every MCP client; the whole agentic surface is throttled | Delete the sleep; check `SHUTDOWN_REQUESTED` at the top of the loop only | **DONE (2026-12-16)** — no sleep remains; the loop's pause comment records the removal (`main.rs:176`) |
| 5 | `omega-installer/src/lib.rs:1591-1599` | `ensure_elevated` is a `TODO` returning `(false, None)`, while the "real path" `RUST-PORT-PLAN.md` §12 describes (`is_elevated`, `elevated_probe`, `quote_arguments`) **does not exist**, and the `windows-sys` features that would implement it are declared but unused | Every Windows install | Port ~40 lines against the already-declared `Win32_Security`/`Win32_UI_Shell` features, or delete the plan paragraph and the dependency | **DONE (2026-12-16)** — `is_elevated` (:1633), `elevated_probe` (:1704), `ensure_elevated` (:1842) and `quote_arguments` (:1807) all exist; zero TODOs remain in the crate (grep) |
| 6 | `omega-autosvc/src/service.rs:2569-2585` + `:1710-1716` | `refresh_account_tier` is a stub fabricating tier state (ages the state out after 3 failures), and `set_now` discards its argument. Both hidden in the largest crate | Every account's tier decision; every test that thinks it injected a clock | Implement the `tier_url` GET (the `Prober::request` helper already exists 200 lines up); make `set_now` store the boxed clock | **DONE (2026-12-16)** — `refresh_account_tier` now calls `lookup_account_tier` through the prober with a real timeout, re-check interval and failure ageing (`service.rs:3220+`) |
| 7 | `omega-bridge/src/http.rs:396` | Every response carries `Connection: close`, so no client ever reuses a pooled TLS connection — the bridge cannot be "super fast" while paying a handshake per round trip. For a 20-turn tool-calling agent loop that is 20 handshakes | Every client, every request; the operator's #2 priority | Omit `Connection: close` by default; keep the stream open after `write_to` and loop on `read_request` for HTTP/1.1 keep-alive | **DONE (2026-12-16)** — keep-alive landed: `serve_keep_alive` (`server.rs:1076`), `write_to` vs `write_to_terminal` (`http.rs:522-533`); `close` is sent only when the connection ends |
| 8 | `omega-feed/src/server.rs:631-696` | `models_for_key` returns a **hand-written 12-model NVIDIA table** with fabricated `healthy: true`, and it is the only source of `/v1/feed/models` | Every consumer of the feed; AGENTS.md rules 38/39/6 | Read the registry data file (or the account's `/models` response) instead of the literal | **OPEN (verified 2026-12-16)** — the table is unchanged (`server.rs:631+`); DOC-TRUTH-AUDIT CD-1 |
| 9 | `omega-bridge/src/server.rs:1160-1161` vs `gemini.rs:901-907` | Doc claims "every surface" goes through `prepare_chat`; the Gemini surface builds `ChatCall` by hand, so it skips `invalid_conversation` (rule 16 — burns a provider call on a body the bridge could reject) and skips tool-call sanitisation | Gemini/`generateContent` clients; every wasted quota slot | Have `handle_gemini_model` call `self.prepare_chat` on the translated body, or fix the doc to say three of four surfaces | **OPEN (verified 2026-12-16)** — `gemini.rs:901` still hand-builds the `ChatCall`; the `prepare_chat` doc comment still claims "Every surface" (server.rs:1375); DOC-TRUTH-AUDIT CD-4 |
| 10 | `omega-mcp/src/server.rs:250-287` | `structuredContent` is emitted **uncapped and unsanitised-by-cap** alongside the capped `content[0].text`, so the "unbounded result" claim in the crate doc is false | Every MCP client receiving a large tool result | Apply the same `sanitize_text(…, cap)` to the value, or drop `structuredContent` from the response | **PARTIAL (verified 2026-12-16)** — the value is now sanitised (`sanitize_value`, `server.rs:256`) but still not capped; DOC-TRUTH-AUDIT CD-9 |
| 11 | `omega-autosvc/src/cli.rs:1094-1097` | `continue` on an in-flight media sweep skips the cycle block; `cycle_at` is never advanced so `deadline` becomes `ZERO` and the loop **busy-spins at 100% CPU** until the sweep ends (a sweep is bounded by `media_fix.interval`, default 60 s) | The daemon: a full core burned for up to 60 s on every sweep | Replace `continue` with nothing (fall through), or advance `cycle_at` before the `continue` | **DONE (2026-12-16)** — the deadline is bounded: `deadline = deadline.max(SHUTDOWN_POLL_INTERVAL)` (`cli.rs:1099`), 250 ms floor |
| 12 | `omega-cmd-auto-services/src/main.rs:20-27` | Claims seven client writers are "Stubbed (returns error message)"; `omega-autosvc/src/clients.rs:1566-1607` registers **eight real writers** and each is implemented | Anyone reading the binary's docs to decide what is done; rule 24 | Delete the "Stubbed" block from the doc comment | **DONE** — the false block is removed |
| 13 | `omega-config/src/lib.rs:7-134` | `load()` reads only the environment; `from_settings` has no non-test caller. `omega-cmd-api` and `omega-cmd-media-mcp` therefore ignore the entire settings file, and `SERVER_HOST` defaults to `0.0.0.0` while settings says `127.0.0.1` | Every `config set` the operator makes; the two binaries that need it | Have both binaries call `omega_settings::load` then `omega_config::from_settings`, matching `omega-cmd-auto-services` | **OPEN (verified 2026-12-16)** — `omega-cmd-api/src/main.rs:48` still calls env-only `omega_config::load()`; DOC-TRUTH-AUDIT CD-10 |
| 14 | `omega-autosvc/src/service.rs:2627-2632` | A panicking provider's report is written to index `0`, overwriting provider 0's real report | Anyone reading `CycleReport` after a contained provider panic | Capture `index` inside the spawned closure and use it in the `unwrap_or_else` | **DONE (2026-12-16)** — `collect_reports` files each report by the provider's own handle position and logs a warning when a worker vanished (`service.rs:3398-3420`) |
| 15 | `omega-packaging/src/rpm.rs:200-249` and `lib.rs:3-11` | `.rpm` is built by shelling out to `rpmbuild`/`which` (contradicting "pure Rust"), and `generate_rpm_spec` iterates `HashMap`s so **the archive is not byte-reproducible** | Release integrity (rule 18/21): the checksum manifest cannot be re-derived | Sort the `install` lines (or use `BTreeMap`); either implement the RPM writer or change `lib.rs` and §12 to say it delegates | **OPEN (verified 2026-12-16)** — `rpm.rs:239-249` still iterates the `HashMap`s unsorted; DOC-TRUTH-AUDIT CD-7 |

**Runners-up (16-20):** `omega-cmd-api/src/main.rs:130-141` (single 8 KiB `read`, body never read;
bodies over 8 KiB truncate the head mid-parse); `omega-cmd-media-mcp/src/http.rs:100-106`
(timing-unsafe bearer compare); `omega-cmd-verify-endpoints/src/main.rs:420-424` + `:596` (stub auth
preflight, fabricated cost); `omega-cmd-media-mcp/src/http.rs:20-28` (serial HTTP transport,
"streamable" is a lie); `omega-feed/src/proxy.rs:160-165` (fresh `ureq::Agent` per attempt).

---

## D. TOP 10 BETTER APPROACHES

| # | Where | What the current design costs | What the alternative gives |
|---|---|---|---|
| 1 | `omega-bridge` keep-alive — `http.rs:396` | A TCP+TLS handshake on every request; `ureq`'s connection pool is built and discarded. 20 handshakes per agent session | Parse a second request from the same `BufReader` when the client sends `Connection: keep-alive`, and only send `close` when closing |
| 2 | Three JSON round-trips per chat request — `server.rs:1173`, `sanitize.rs:26-30`, `server.rs:1838-1845` | `parse_json_value` ×3 + `to_json`/`json_write` ×2 on every body, each with `Vec<(String, Value)>` allocations. The bridge's dominant per-request CPU cost | One parse. Either sanitise and rewrite `model` in a single pass over one `JsonValue`, or keep the body as bytes and do a targeted byte-range rewrite of the `"model":"…"` field |
| 3 | `JsonValue::Object(Vec<(String, Value)>)` has no index — `catalog.rs:760`, `omega-settings/src/json.rs:35` | Every key lookup is a linear scan; `JsonValue::set` is another. Deep objects (long conversations, tool schemas) degrade quadratically | Add a side index built at parse time, or switch to `serde_json` (already in the lockfile). Turns every `get` O(1) and removes the duplicated hand-written parsers |
| 4 | One `ureq::Agent` per call — `upstream.rs:276-281` (`get`), `feed/proxy.rs:160-165`, `cmd-verify-endpoints/main.rs:547-552` | A new TLS config, connection pool and handshake per account per refresh; the doc at `upstream.rs:320-326` describes the pooled design only `warm_probe` uses | One `OnceLock<&'static ureq::Agent>` for buffered calls, one for streams, with the per-call deadline set through the request config — exactly what `warm_probe` already does |
| 5 | `KeyPool::get_healthy_key` locks every key twice per selection — `keypool.rs:154-206` | `entries()` twice (2 read locks + 2N `Arc` clones) + N mutex acquisitions in the recovery loop + N more in the `.filter`. O(N) mutex traffic to pick one key, on every request | Keep a single `Mutex<PoolInner>` holding the entries' hot fields (health, `rate_limit_until`, round-robin index) and return `Arc<KeyEntry>` for the cold/secret material. One lock, one scan-free round-robin cursor |
| 6 | `omega-providers-registry::resolve` re-normalises every entry per call — `served.rs:115-127` | `normalize_served_id` runs on all N entries twice per lookup, each doing a `format!` allocation inside the loop. **For a 100-provider inventory that is hundreds of heap allocations per model resolution, on a request path** | Normalise once at load time (store the normalised id in the entry) and build a `HashMap<(String, String), usize>` of `(served, upstream) → index`. Resolution becomes one hash lookup |
| 7 | 143 poisonable lock unwraps across 12 crates | One panic anywhere while a guard is held converts a contained failure into a crashed daemon or a permanently wedged mutex. This is the operator's stated failure mode | Promote `omega-bridge`'s `read_guard`/`write_guard`/`mutex_guard` (`server.rs:381-392`) into a shared primitive crate and re-export it. Mechanical change: `.lock().unwrap()` → `mutex_guard(&x)` |
| 8 | Three separate config systems — `omega-config::load` (env only), `omega-settings`, `omega-autosvc::config` | `cmd-api` and `cmd-media-mcp` bypass the settings file entirely, so rule 46 ("the user can turn every part of the tool off") does not hold for them; two contradictory defaults for `server.host` | Make `omega_settings::load` → `omega_config::from_settings` the single path (as `cmd-auto-services` already does at `main.rs:82-88`) and delete or thin `omega_config::load` |
| 9 | `omega-memory`'s context management is absent — `omega-memory/src/lib.rs:127-176` | `Store` creates directories and nothing else; `progress_append`/`progress_read`/`context_compact`/`memory_search` do not exist. The MCP surface's own `INSTRUCTIONS` promises them and the crate cannot honour one word of it | Implement `append(section, line)`, `read()` and `compact(checkpoint)` over the ledger file that already has a path function and an atomic-write helper — roughly 150 lines against the existing `Config` fields |
| 10 | `omega-feed`'s serial, uncapped server and never-run cleanup — `server.rs:293-310`, `middleware.rs:132`, `keypool.rs:372` | One connection at a time; an unbounded agent map with no reaper (`cleanup` and `cleanup_old_assignments` are test-only); and **the crate has no consumer at all** — 2,686 unreferenced lines | Either wire it into the daemon (spawn per connection, run the two cleanups on the daemon's ticker, cap the agent map) or delete it. Shipping unreferenced code is the rule-33 failure either way |

---

## Per-crate detail

Recorded so a later reader does not have to re-derive it. "Clean" means no defect found beyond the
noted panic patterns.

- **omega-bridge** (8,990 LOC) — the best-engineered crate in the workspace. Zero lock-guard
  unwraps; all four production panics are inside `if self.stream.is_some()` and unreachable.
  O(n) scans on the request path (`catalog.rs:760` `JsonValue::get`; `server.rs:1836`
  `unknown_model_message`; `:1364` `ineligible_reasons`; `:1390` `eligible_accounts`). No connection
  reuse. Fresh agent per call in `upstream.rs:276-281`. Lock held across blocking I/O at
  `server.rs:1140`/`1150` (refresh-time only today). `SseLines` (`upstream.rs:414`) has **no line
  cap**. `responses_surface.rs:1047-1049` has an **empty if-block**, so Codex multi-turn
  conversations silently lose every prior turn. `random_token` (`upstream.rs:412`) is documented
  "A random id fragment" but is `nanos ^ (pid << 64)` — a timestamp, not entropy. Doc/code
  contradictions at `server.rs:604-617` (says "cannot be threaded" then "now configurable"),
  `:629` (`let models_policy = "all"` behind a NAMED GAP comment — a hardcoded policy that silently
  changes which models are served), `:1160-1161`, `:828-831`. `upstream.rs:19` ends mid-clause.
- **omega-autosvc** (18,779 LOC) — mostly true to its doc, with the largest stub in the workspace
  hidden inside it (`refresh_account_tier`). `set_now` is a no-op. `run_cycle` misfiles a panic to
  index `(0, …)`. `SlotPool` unwraps a poisonable mutex and condvar (`service.rs:356,364,371,387`) —
  one panic while holding `taken` kills the probe engine. **Daemon hot-spin at `cli.rs:1094-1097`.**
  `sync_project_configs` is an empty function (`cli.rs:1335`) called at `:869` with a doc claiming it
  synchronises per-project config. `spawn_media_fix` `.expect("spawn the media-fix thread")` panics
  the daemon. **48 lock-guard unwraps in production.** 26 `#[allow(dead_code)]` in `clients.rs`.
  Hardcoded: `CODEX_CHATGPT_BASE_URL`, `BRIDGE_PROVIDER_NAME`, `TOKEN_COMMAND_SELF`,
  `DEEP_AI_CODE_API`, `CLAUDE_MANAGED_ENV_KEYS`. `clients.rs:2378` re-parses a value it just built
  with an `unwrap`. Non-hermetic discovery at `mediafix.rs:2097` (`env::var("HOME")` first, injected
  lookup dead) and the test at `mediafix.rs:690-717` **walks the operator's real `$HOME` up to a 10 s
  budget** (rule 26).
- **omega-cmd-auto-services** (167 LOC) — the doc was flatly false about all seven writers; now
  corrected. `feed`, `project`, `register`, `recover`, `agents` still have no dispatch arm.
- **omega-cmd-worker** (59 LOC) — an admitted stub violating rule 33 and contradicted by
  `RUST-PORT-PLAN.md` §12, which lists it as "Done & green … all seven compile and run". Registers a
  fake processor returning a synthetic `s3://bucket/{id}.png`. *(2026-12-16 update: stale — the
  crate is now 1,555 lines with 13 tests and a real processor path; the synthetic `s3://` strings
  survive only inside tests.)*
- **omega-cmd-api** (454 LOC) — auth now fixed. Still: no request logging, no rate limiting,
  hardcoded bind at `:83` ignoring `cfg.server.host`, single 8 KiB `read` at `:130-141` that never
  reads the request body, unbounded `thread::spawn` at `:105`. The `unsafe extern "C" signal` FFI is
  safe in practice and correctly commented.
- **omega-cmd-media-mcp** (2,307 LOC) — the 40 ms sleep, the timing-unsafe bearer compare at
  `http.rs:100-106`, the serial HTTP transport at `http.rs:20-28`, hardcoded CORS defaults at
  `:83`, hardcoded bind at `main.rs:126`, hardcoded `configs/models.json` at `main.rs:174`.
- **omega-cmd-verify-endpoints** (914 LOC) — the guaranteed panic at `:209`, `-c/--concurrency`
  parsed and ignored, `auth_preflight` a stub returning `true` at `:420-424`, the cost guard
  fabricated at `:596`, `build_report` writes the literal `"Generated: placeholder"` at `:625`.
  Hardcoded NVIDIA-specific defaults and NVIDIA-specific help text (rule 6). `RUST-PORT-PLAN.md` §12
  saying "the probe transport is still a stub" is **stale** — `probe_endpoint` (`:532-614`) is real.
- **omega-memory** (681 LOC) — **no doc comment at all**, and a directory-creating stub: `Store::open`
  creates `.omega/progress` and `.omega/summaries`, writes a `.gitignore`, chmods 0700, and returns.
  No append/read/compact/search. `fs::set_permissions` on directories the user may own on every
  open (`lib.rs:158-166`, rule 40). `atomic_write` uses a fixed temp name `.omega-mem-{pid}` — two
  threads collide. The doc test at `:410-427` admits it. `redact` is correct.
- **omega-mcp** (1,830 LOC) — the `structuredContent` cap bypass. Unbounded `read_line` at
  `server.rs:304` and `cmd-media-mcp/src/main.rs:152` (one huge line is an OOM). No panics in
  production. `Json::get` is a linear scan.
- **omega-feed** (2,686 LOC) — **nothing depends on it** (`rg omega_feed` returns zero hits outside
  the crate); the hardcoded 12-model table; O(N) with 2N mutex acquisitions per request;
  serial uncapped server binding `0.0.0.0` hardcoded; **an unbounded never-expiring agent map with no
  reaper wired** (`cleanup_old_assignments` and `RateLimitMiddleware::cleanup` are test-only);
  unbounded upstream read at `proxy.rs:203-205`; 36 lock-guard unwraps. Composition is sound — the
  pool takes `entry.lock()` then `inner.read()` separately, so there is no deadlock.
- **omega-jobs** (841 LOC) — the previously-fixed defects stay fixed. New: an **unbounded queue**
  (`settings.job.queue_size = 100` is never wired anywhere), and `find_processor`
  (`lib.rs:369-378`) iterates a `HashMap` holding the lock and returns the first prefix match in
  hash order, so **which processor a job gets depends on the hash seed**. 11 lock-guard unwraps.
- **omega-settings** (8,280 LOC) — honest and well-documented; the system around it is not. **The
  COARENA defaults-seed comment says "Shipped disabled … so turning it on is `config set`" and the
  struct literal on the very next lines sets `enabled: true`** — rule 24, and it means a provider the
  operator explicitly deferred is live on a fresh `config init`. Hardcoded model names in the
  defaults seed (documented exception). `Json::get` is a linear scan. **Surrogate pairs ARE handled
  correctly** (`json.rs:311-328`) — `omega-settings` gets this right and `omega-bridge`'s parser does
  not: two hand-written JSON parsers with different correctness in one workspace. `watch.rs`'s
  `content_stamp` does a full `fs::read` on every poll even when mtime+size match.
  `RecordingLogger::lines().lock().unwrap()` vs `lock().map(…)` in the same type.
- **omega-installer** (1,755 LOC) — the TODO stub, the false plan claim, the declared-but-unused
  `windows-sys` features. `c_str_to_string` (`:481-497`) is an unbounded `unsafe` loop, safe only
  because `getpwuid` returns NUL-terminated data; `getpwuid` is also not thread-safe. Otherwise
  clean (5 panic hits).
- **omega-config** (565 LOC) — a second, contradictory config system that the binaries use instead
  of the settings one. Contradictory `server.host` default (`0.0.0.0` vs settings `127.0.0.1`) and
  the one that wins binds to all interfaces. TOCTOU `unwrap` at `:152`. NVIDIA key pool hardcoded to
  three keys and one provider prefix at `:148`. 20+ hardcoded values.
- **omega-metrics** (350 LOC) — **client-controlled, unescaped label values** at `:117-124` and
  `:135+`: a request path containing `"`, `{`, `}` or `\` produces malformed Prometheus output and
  lets a remote client inject arbitrary label text into the operator's metrics endpoint. Unbounded
  cardinality (rule 37). `prometheus_exposition` clones every duration vector under the read lock.
  6 lock-guard unwraps in the hot `record_*` path.
- **omega-middleware** (1,232 LOC) — the rate-limiter lock across `recv_timeout`. No `Drop` for
  `RateLimiter` — a caller that forgets `stop(self)` leaks the cleanup thread forever.
  `timeout.rs:98` `std::mem::forget(worker)` is deliberate and I could not find a leak or
  double-free around it.
- **omega-health** (290 LOC) — accurate to its doc; 2 lock-guard unwraps. `fn() -> Dependency`
  checkers are plain function pointers so a checker cannot capture state, matching Go's shape.
- **omega-circuit** (426 LOC) — accurate; 11 panics, all lock-guard unwraps or tests. One mutex per
  breaker family, so no cross-lock ordering.
- **omega-database** (3,925 LOC) — honest and unusually well-documented; documents what is *not*
  ported. **Tests require the `sqlite3` CLI** (`lib.rs:59-63`) and the doc never mentions it; rule 26
  says tests are hermetic, and if `sqlite3` is absent the whole `mod tests` fails, not skips.
  *(2026-12-16 update: fixed — the tests now gate on `sqlite3_available()` and skip with a recorded
  reason when the CLI is absent (`lib.rs:43-60`), which is exactly the rule-26 behaviour.)*
  `format.rs:379`/`:429` `unreachable!()` reachable only if `int_byte_size` returns a value outside
  its own match arms — contained, but it *is* a panic in a storage writer.
- **omega-storage** (481 LOC) — accurate. `collect_objects` (`:224-247`) is an unbounded recursive
  walk. `list` does stat calls plus a full walk then a sort. `:266` allocates to call a pure function.
- **omega-quality / omega-continuity / omega-production** — quality accurate, zero panics outside
  tests. Continuity's `lib.rs:14-21` says `omega-database` is "still a placeholder skeleton" — **stale
  and false**, and the `#[allow(dead_code)]` at `:45` cites that false premise; 7 lock-guard unwraps
  in `manager.rs`. Production accurate; 6 lock-guard unwraps in `store.rs` on three separate maps.
- **omega-packaging** (2,092 LOC) — the `.rpm` claim is false (shells out to `rpmbuild`/`which`) and
  the archive is not byte-reproducible (iterates `HashMap`s). `hex_decode` has two copies each with an
  unguarded `from_str_radix(...).unwrap`. `build.rs:151,178` `to_str().unwrap()` panics on a
  non-UTF-8 output path, and `cmd-packager` passes operator-supplied paths. The `.deb` writer is
  clean.
- **omega-updater** (3,534 LOC) — the security-critical parts are genuinely good.
  `sign.rs:243` `buf.len() as u32` is a narrowing cast on a general-purpose helper (unreachable
  today because callers pass 32 bytes). `reexec.rs:59` `unsafe execve` with a 250 ms sleep.
  `apply.rs:182-187` reads as a use-after-move — **flagged, NOT fixed: compile before changing it**.
  ~95% of panics are in tests.
- **omega-runtime** (168 LOC) — **`src/limits.rs` is not compiled** (`lib.rs` never declares
  `mod limits;`), so `memory_limit_bytes()` and its 2 tests are dead, **and the compiled
  `apply_memory_limit` parses the limit and throws it away** — the caller at
  `omega-cmd-auto-services/src/main.rs:47` does `let _ = apply_memory_limit(...)`. The daemon's soft
  memory ceiling is a no-op, so `RUST-PORT-PLAN.md` §12's claim that the "orphaned body" bug was
  fixed is wrong: there are still two implementations. `apply_cpu_set` is an admitted stub returning
  `true` (rule 33). `omega-cmd-api`, `-worker` and `-media-mcp` never apply the limit at all.
- **omega-version** (373 LOC) — accurate and clean. No panics, no unsafe.
- **omega-fsx / omega-fslock / omega-logging** — clean. `omega-fsx`'s 12 `unsafe` blocks over
  `MoveFileExW`/`ReplaceFileW` all have null-checks and restore the original on failure. `omega-logging`'s
  `redact.rs` documents each of Go's three regexes and reproduces the left-to-right longest-match
  scan order — genuinely careful.
- **omega-providers-registry / -adapters / -provider-nvidia** — the registry's `lib.rs:3-11` claims
  it is "the one implementation of served-id resolution the bridge and every config writer share",
  and **nothing depends on it** (`rg omega_providers_registry` returns nothing outside the crate).
  `served.rs:115-127` re-normalises every entry twice per call. 8 lock-guard unwraps in `types.rs`.
  `omega-provider-nvidia`'s `#![allow(dead_code)]` admits an unwired transport in a crate nothing
  depends on.
- **omega-cmd-setup / -packager / -release-manifest / -updater** — setup calls the elevation stub, so
  on Windows an unelevated run does the thing the stub was written to avoid; hardcoded
  `omega-auto-services.exe` with a comment recording a fixed porting typo; `omega-setup`'s `BINARIES`
  hardcodes four `.exe` names. packager thin and correct. release-manifest fine (two narrowing casts).
  updater a thin driver, honest about being an extra binary.

---

## Could not determine without building

- **`omega-updater/src/apply.rs:182-187`** reads as a use-after-move (`if let Err(err) = copied`
  then `copied.expect(...)` on an `io::Result<u64>`). No `cargo check` was run, so it is unknown
  whether rustc rejects it outright or the move analysis is being misread. **Compile before changing.**
  *(2026-12-16 update: moot — `omega-updater` compiles and its 52-test suite is recorded green
  (COVERAGE-REPORT), so the code as written builds; the reading was a misread of the move.)*
- **`RUST-PORT-PLAN.md` §12's gate claims** (build/clippy/test green, "754 passing") are dated
  2026-12-12 and the crate files carry later mtimes. Every "still green" claim in that document should
  be re-measured before it is relied on — several defects above are already contradicted by it.
  *(2026-12-16 update: the plan's §12 now carries the re-measured counts and the concurrent-edit
  caveat; `rust/verify-port.sh` remains the gate that produces results on any given host.)*