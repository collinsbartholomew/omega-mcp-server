# AUDIT — Bridge speed and parallelism

**Source:** candy-bridge-speed-audit, read-only audit of `rust/crates/omega-bridge` (8,990 LOC — the crate has since grown to 13,066 lines, measured 2026-12-16).
**Date:** 2026-12-13. **Method:** source reading only; no cargo builds (disk quota-capped).
**Context:** NEXT-BIG-THING.md part 2 — "a focus on the bridge is a high priority, the bridge must be
supper fast and parallel processing".

> **Re-verified 2026-12-16 (doc-truth audit), read-only.** State changes since
> this snapshot: **A2** — keep-alive has landed (`serve_keep_alive`,
> `server.rs:1076`; `write_to` vs `write_to_terminal`, `http.rs:522-533`), so
> the remaining open half is the keep-alive read-loop completeness, not the
> handshake cost. **A6** — still **OPEN and verified**: `warmup_within` has no
> production caller (grep 2026-12-16: reached only from tests); startup never
> warms accounts. **A10** — still OPEN, and now a documented decision:
> `http.rs:107` records that a chunked body is not accepted "no client the
> bridge serves" sends one (DOC-TRUTH-AUDIT CD-11). The other rows (A1, A3,
> A4, A5, A7, A8, A9) keep their recorded states; none was re-derived in full
> in this pass.

Nothing in this file is a claim about the Go tree. The Go reference under `omega/` was read for
intent only; it is not a reference implementation.

---

## B. What is already parallel — do NOT "fix" these into serial

These are the properties the speed work must preserve. Each was verified by reading the source.

1. **Connection isolation.** One scoped thread per connection with per-connection panic
   containment — `server.rs:1466-1485`. Work is never serialised behind the accept loop.
2. **No lock is held across any network call, anywhere.** The rotation loop
   (`server.rs:1266-1328`) runs with zero guards live: `eligible_accounts` releases its guard at
   `server.rs:1420`, and `upstream::post` is called at `:1276` with none held.
3. **Catalog refresh fans out** thread-per-account with joins and spawn-failure tolerance
   (`server.rs:578-632`), then a single cheap swap (`server.rs:520-541`). Readers never observe
   half a catalog and never block during the fetch phase.
4. **Warmup fans out** thread-per-account, bounded per account, joined (`server.rs:763-797`).
5. **Lock granularity is right.** `inner` is an `RwLock`; benches are per-account
   (`server.rs:138`); the usage counter is per-account (`server.rs:134`) — not one shared bench
   mutex or one shared counter.
6. **Streaming is relayed incrementally** per connection thread (`http.rs:363-378`,
   `gemini.rs:825-837`, `responses_surface.rs:982-995`) — no shared pump, no whole-body
   buffering, `VecDeque` (no quadratic drain).
7. **The shared `ureq::Agent`** (`upstream.rs:197-206`) is a connection *pool* shared across
   threads, the same pattern as Go's `http.Transport`. It is not an executor and must not be
   replaced by one.
8. **Stop is lock-free and prompt**: nonblocking accept + 1s poll re-checks an `AtomicBool`
   (`server.rs:1458`, `1467-1492`, `1509-1511`); in-flight requests are never aborted.

---

## A. The bottlenecks, ranked worst first

| # | Where | What it costs | Smallest change | State |
|---|---|---|---|---|
| A1 | `server.rs:1168`, `:1191` (→`sanitize.rs:27`), `:1253` (→`1670-1673`) | The chat body is **parsed three times and serialised twice** per request, with a hand-written char-based parser whose objects are `Vec<(String, JsonValue)>` — an allocation per key. Three full parses plus two full re-encodings on every chat/messages/responses/gemini request, including large `messages` arrays and tool calls. **The largest deterministic per-request CPU cost in the bridge.** | Parse once in `prepare_chat`, carry the `JsonValue` in `ChatCall` beside `body`, sanitise and rewrite in memory, serialise once at the end (or byte-splice the `"model":"…"` field instead of re-encoding the document). | **OPEN** |
| A2 | `server.rs:1466-1485` + `http.rs:357` | **Unbounded thread-per-connection, one request per connection, and `scope.spawn` panics** when the OS refuses a thread. A refused spawn unwinds `run()`, the port goes deaf, and `StartedBridge::stop` (`omega-autosvc/src/cli.rs:225-230`) merely joins the corpse while the daemon still believes the bridge is serving. A client that trickles bytes or never reads pins a thread for the 60s read timeout with no stream write timeout. | Add an in-flight counter and answer 503 above a cap; wrap the accept-loop body in `catch_unwind` so a refused spawn degrades like the accept-error path already does; add a keep-alive read loop in `handle`. | **PARTLY DONE** — the counter, the 503 cap, and the accept-loop `catch_unwind` are landed (`BridgeTunables::max_connections`, `InFlightGuard`, `thread::Builder::spawn_scoped`). Keep-alive is still open. |
| A3 | `server.rs:917` and `:489` via `catalog_for` `494-508` | `/healthz` and `/v1/models` **clone the entire catalog per request** just to take a length or filter it. O(models) String allocations per probe, and health probes are frequent — it scales with the operator's stated 100-provider goal. | `read_guard(&self.inner).catalog.len()` for health; have `catalog_for` build from a borrowed slice under the guard (or an `Arc<[CatalogEntry]>` snapshot), never cloning entries. | **PARTLY DONE** — health now calls `served_count()`. `catalog_for` still clones. |
| A4 | `server.rs:655-697` calls `account_mixed` (`810`), `load_account_state` (`656`), `load_model_state` twice per entry (`673`, `697`) | The refresh **merge is serial behind one global mutex with disk I/O**: `fs::metadata` + `fs::read` + two JSON parses + a full clone of the account's whole model map (`catalog.rs:290-310`) per lookup. With 100 accounts × N models that is 100 accounts' merges run serially, each doing 2N state lookups and O(N) full-map clones under one mutex — minutes of serialised stat+parse+clone work at startup, all while the port is closed (`omega-autosvc/src/cli.rs:264-290` binds only after). | Run the merge under `thread::scope` per account (the fetch is already parallel — the merge is the serial half); parse each state file once per refresh; return `Arc`/borrows instead of cloning the provider map per lookup; shard the cache mutex per path. | **OPEN** |
| A5 | `server.rs:1768-1789` (called `936`, `993`) and `:1794-1803` | 404s build O(models) payloads: `routes_json()` is rebuilt on every unknown path *and* every unknown-model 404 (9 `json_string` allocations + joins for a constant), and `unknown_model_message` joins **every** served id. A few hundred allocations per 404 plus an O(models) string that travels on every mistyped request. | `OnceLock<String>` for the route list; cap the served-ids sample and append `(+N more)`; drop the full catalog clone at `:1212`. | **PARTLY DONE** — `routes_json` is a `OnceLock` and `unknown_model_message` ranks + caps at 20 + appends `(+N more)`. The catalog clone at `:1212` remains. |
| A6 | `server.rs:774-781` with no production caller | Warmup is unwired **and can panic**. Cost today is zero because it never runs; the defect is that the operator-facing warmup path is both absent from startup and fragile (`scope.spawn` panics on refusal, unlike `refresh_catalog`'s `Builder` at `590-623`). | Call `warmup_within` right after bind in `start_bridge`, and switch to `thread::Builder` with the same failure handling `refresh_catalog` already has. | **OPEN** |
| A7 | `http.rs:371-375` | Streaming relays flush and `format!` per 16 KiB — 3-4 syscalls per chunk, throttling token throughput on a fast link. | `BufWriter` with a large buffer and an explicit flush when the reader momentarily has no data. | **OPEN** |
| A8 | `upstream.rs:152-168`, `server.rs:1271-1275` | Per-request header-set churn: `copy_client_headers` allocates a lowercased String per header name; `forward_chat` clones the filtered header Vec once per account attempt plus a `Bearer` `format!` per attempt. O(headers × accounts) Strings per request. | Compare names case-insensitively without allocating (`eq_ignore_ascii_case`); build the per-account header set by pushing the one credential header onto a reused template. | **OPEN** |
| A9 | `upstream.rs:276-281` | `get()` builds a **fresh `ureq::Agent` for every account on every catalog refresh** — a new TLS config and connection pool per account. `warm_probe` (`upstream.rs:334`) deliberately reuses `agent()` and says so; `get` does not. Same defect in `omega-feed/src/proxy.rs:160-165` and `omega-cmd-verify-endpoints/src/main.rs:547-552`. | One `OnceLock<&'static ureq::Agent>` for buffered calls, one for streams, and set the per-call deadline through the request config — exactly what `warm_probe` already does. Zero new connections per refresh. | **OPEN** |
| A10 | `http.rs:88-89`, `146-153` | **Chunked request bodies are unsupported.** Only `Content-Length` is read. Claude Code and Codex both send `Transfer-Encoding: chunked` on large/streaming POSTs, so such a request reads as an **empty body** and is forwarded as an empty POST. | Read a chunked body per RFC 7230 §4.1. | **OPEN** |

---

## C. Numbers, traced

A single streaming `/v1/chat/completions`, empty auth token, one family with **F=3** accounts, model
resolves, first account succeeds. Traced lock acquisitions: **7**.

| # | site | lock | held for |
|---|---|---|---|
| 1 | `server.rs:834` | read `inner` | `resolve` entry clone |
| 2 | `server.rs:1410` | read `account_index` | `eligible_accounts` filter+clone+sort (released `1420`) |
| 3-5 | `server.rs:155` ×3 | read `model_benches` (one per candidate) | two HashMap gets each |
| 6 | `server.rs:1116` | read `account_index` | `Arc` lookup, dropped immediately |
| 7 | `server.rs:1120` | write `model_benches` | `HashMap::remove` |

Generic: **4 + F acquisitions** (4 + accounts-in-family), of which exactly one is a write and it is on
the chosen account's own lock. **Zero span I/O; zero span the upstream call.** On the 429-rotation
path add 2 per benched account (`server.rs:1433`, `1435`).

Allocations for the same request with a ~1 KiB body: **≈150-250 heap allocations**, dominated by
the three JSON-tree parses, the two full re-serialisations (`server.rs:1672-1673` plus the
`String`/`Vec<u8>` copies at `sanitize.rs:22` and `server.rs:1218`), ~10 Strings for the request
head, ~20 for request headers, 3+ Vec header-clones across the rotation attempts, the 6-String
response header Vec, one heap `Box<dyn Read>`, and per response one status-line `String` +
`headers.clone()` + one `format!` per header line. Per 16 KiB streamed chunk: one `String` + 3
`write_all` + 1 `flush`.

---

## D. The test that proves the worst bottleneck

Target: A2 — the structural limit on "super fast and parallel", and the one failure that takes the
bridge offline rather than slowing it.

Phase 1 — proves parallelism exists today (must pass): a `Loopback` upstream whose
`/chat/completions` handler sleeps 2.0 s before answering. Four accounts of one family all pointing
at it. Fire **100 concurrent** streaming chat requests from 100 client threads. Assert all 100
complete within **2.5 s wall** (serial would be 200 s). This is the "already parallel" guard that
must never regress.

Phase 2 — proves the missing bound (failed before A2 was fixed): open **2000 connections** that each
send only `GET /healthz HTTP/1.1\r\nHost: x\r\n` with no terminating blank line and then stall. Read
`/proc/self/status`'s `Threads:`. Assert `threads ≤ max(64, 4 × available_parallelism)` — before the
fix it measured ≈2002, one OS thread per idle socket, each pinned for the 60s read timeout.

Phase 3 — proves the failure mode (failed before A2 was fixed): with those threads alive, spawn
until `pthread_create` fails (or set `RLIMIT_NPROC`), then open one more connection and complete a
request. Assert (a) the accept loop survives — wrap the `run()` thread in `catch_unwind` and assert
no panic payload — and (b) a fresh `/healthz` completes within 1 s. Before the fix, `scope.spawn`
(`server.rs:1471`) panicked with "failed to spawn thread", unwound `run()`, and the port went deaf
while `StartedBridge::stop` joined a dead handle.

Companion for A1: a counting `GlobalAlloc` wrapper (test-only, no new dependency) around one
`route()` call of a 64 KiB body with 500 `messages`; assert total allocations are within a small
constant of a single parse+serialise of the same body measured directly, and that
`parse_json_value` is entered once per body. "Fast" numerically: `route()` on a 64 KiB chat body
completes in ≤ 250 µs on the test machine.

These were not executed: no cargo runs were permitted in the audit.