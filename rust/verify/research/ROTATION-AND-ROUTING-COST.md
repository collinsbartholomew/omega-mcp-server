# ROTATION-AND-ROUTING-COST

Read-only measurement of the bridge's request path. No fixes proposed.

Defaults are the shipped ones: `BridgeTunables::defaults()` and `omega-settings/src/defaults.rs`. The daemon passes settings straight into `BridgeTunables`; the one place the two default sets disagree is `cooldown`: bridge `Config::default()` is 30s, the settings default is **120s**, and the daemon wires the settings value.

---

## 1. What a request waits on, in order (accept → first byte)

### Happy path

| # | Step | What it can wait on |
|---|------|--------------------|
| 1 | **Accept loop** | Nonblocking listener; when the accept queue is empty the loop `sleep(accept_poll)` = **1s** and **nothing wakes it when a connection arrives during the sleep**. A new TCP connection waits 0–1s (avg ~0.5s). Only *new* connections pay this. |
| 2 | In-flight bound | `in_flight >= max_connections` (512) → immediate 503, no thread. |
| 3 | Thread spawn | Scoped thread per connection; `active_streams` insert (brief). |
| 4 | Client read | First-byte wait polled in 250ms slices up to `read_timeout`=60s idle; head has its own 30s budget; body cap 128MB. No locks. |
| 5 | `route`/`authorized` | No locks. |
| 6 | `prepare_chat` | CPU only — see §5: the body is parsed **twice**, serialized once, scanned again, and the conversation walked three times. |
| 7 | **`rotation` mutex** | Held for resolve, index read, per-account bench reads, sort, atomic claim. **All in-memory; no I/O. Released before any network work — verified tight.** |
| 8 | `rewrite_model` | Body scan #3. |
| 9 | **`family_rules` RwLock read guard** | Acquired before the walk and **held until `forward_chat` returns** — across queue waits, every upstream call, and the full buffered response read. Shared read lock. |
| 10 | Walk, per account | `payload_policy` (read + clone), `credential_headers` (header-vec clone), then `upstream::post`. |
| 11 | **`upstream::post`** | Connect ≤ **10s**. Buffered: headers ≤ `min(30, left)`, whole call ≤ `min(300, left)`, next-chunk stall ≤ **90s**. Stream: headers ≤ `min(30, left)`, **no body or global bound**. |
| 12 | Fall-through re-selection | For every account after the first, the **`rotation` mutex is taken again**. Still in-memory. |
| 13 | Classify | Walks family rows. |
| 14 | 2xx success | `carries_completion` = **JSON parse of the response body**; `truncated_answer` = **a second full parse of the same body**. |
| 15 | `handle_chat` tail | `note_success` (brief write lock). `annotate_upstream_model` = **third JSON parse of the response**. **First byte** = after the entire upstream body is buffered, or after upstream headers. |

### Failure-path waits, in order

- **Transport failure per account**: claim popped, pair benched 30s, next account via the rotation mutex.
- **Pair-scoped 429**: benched `throttle_gate`=5s or the stated `Retry-After`; inserted into `queueable`; queue admission CAS; **`wait_for_gate` sleeps in 50ms slices** up to the remaining queue budget; then **a full re-walk**.
- **Queue given up**: every pair the queue held is re-benched to `config.cooldown` (**120s**).
- **No eligible account at selection**: `ineligible_reasons` calls `load_account_state` + `load_model_state` for every account *without* a bench → the **global `state` mutex** → `StateFileCache::load`, which does `fs::metadata` + `fs::read` **on every call even on a cache hit**. That is 2 syscalls + a full file read per account, serialized on one mutex, on the request thread.
- **Hard block**: `record` builds JSON under the `records` mutex, writes the file outside it — bounded, but a blocking write on the request thread.
- **Journal**: `eprintln!` on the request thread for every bench/queue/rotation/stream-failure event.
- **Shutdown**: aborts the pools, shuts every client socket.

---

## 2. Do the bounds compose or multiply?

**They compose against one absolute clock; they do not multiply — with two caveats.**

- `rotation_budget = min(call_timeout, ROTATION_BUDGET_SECS=20s)` = **20s**. `request_deadline` is an absolute `Instant`; every attempt takes `min(call_timeout, left)`. Attempts *share* the 20s. The old pathology — `call_timeout` per attempt, 8 accounts × 300s = 40 minutes — is gone.
- Consequence worth measuring: with default `call_timeout=300s`, **no buffered chat attempt can ever exceed 20s**. `call_timeout` is only binding when an operator lowers it below 20s. The "five-minute budget" language in the tunables' docs does not describe buffered chat behaviour anymore.
- **Streams are the exception**: the streaming branch sets only `timeout_recv_response` and no global/body bound. After headers, a stream runs unbounded. The 20s rotation budget never bounds a live stream.
- **The queue clock is separate but same-origin**: `limit_queue=15s` measured from `queued_at`, shrinking across waits, at most 2 waits. Worst case with defaults is **max(20s, 15s) ≈ 20s total**, not 20+15, not 300×N.
- **Yes — a request that hits a limited pair waits the queue deadline, then retries, and each retry costs a full walk**: `continue` re-enters with `first_attempt=false`, which re-selects, re-checks every bench, re-claims, and spends **fresh upstream calls**. Worst case per request: 3 walks × N accounts = **3N upstream calls** (24 for an 8-account family).
- **Caveat 1**: `wait_for_gate` knows only `budget_left` (the queue clock), never `request_deadline`. If an operator sets `limit_queue` above `rotation_budget`, a request can be held while the walk budget is dead on arrival. **The queue bound is not clamped by the rotation budget.**

---

## 3. Is anything held across an upstream call?

1. **`family_rules` RwLock read guard — yes, held across everything.** From before the walk until `forward_chat` returns: across queue waits, every upstream call, and the full buffered response read. The comment says this is deliberate. It is a *shared* read guard, so concurrent requests never block each other. **No production writer exists** — `set_family_rules` has no callers outside tests, and the daemon rebuilds the whole `Server` on reload. So today it is uncontended, but structurally it is the one lock held across blocking network I/O: if a writer appeared, std's futex-based `RwLock` blocks new readers while a writer waits.
2. **`rotation` mutex — verified still tight.** Taken at selection and at each fall-through. Inside: resolve, index read, bench reads, sort, atomic claim. No upstream call, no file I/O, no sleep. Held for microseconds.
3. **`state` mutex (StateFileCache) — held across disk I/O.** Not across upstream calls, but the codebase's only lock held across syscalls: every load takes the global mutex and `StateFileCache::load` performs `fs::metadata` + `fs::read` unconditionally, **cache hit or not**. The failure path does this per non-benched account. Note the short-circuit: accounts with an *active bench* return from memory before any disk read, so a pure bench-storm does not hit disk; a family ineligible for *tier* reasons does.
4. **`records` mutex — brief.** Serializes under the lock, writes the file outside it.
5. **`UsageClaim` — not a lock, but note its lifetime.** Claims drop when `forward_chat` returns. For a **stream at upstream headers rather than stream end**, a multi-minute stream releases the account's in-use count immediately, so subsequent requests sort it as free and pile onto a key still streaming. A load-balancing distortion: "least busy" stops being true for the duration of streams.

---

## 4. What does a queued request actually wait for?

- **The wait is per-request and per-gate**: `ready_at` is the earliest gate-open instant among *this request's own* `queueable` pairs, and `wait_for_gate` sleeps until that instant in 50ms slices. **A request for model A is never held waiting on model B's gate clock.**
- **Admission, however, is process-wide**: one `queue_depth` counter per `Server`, capacity 64. No per-model buckets. If 64 requests for model B are waiting, a 429'd request for model A is **refused a slot** and takes the rotation path immediately — so model A is not held behind model B's gate, but it *loses the queue's benefit* because of model B's waiters. The coupling runs both ways.
- Each waiter holds its slot for the whole wait (up to 15s), so wait time converts directly into capacity consumption.
- After the wait, the re-walk re-offers against *current* benches, so the wait does not guarantee the same pair serves it.

---

## 5. Repeated work that could be done once

**Per request (already hoisted incorrectly):**

- The **body is parsed twice** (`parse_json_value`, then `sanitize_tool_call_arguments` re-parses the same bytes), **serialized once**, and **scanned again** by `rewrite_model`. The conversation is walked **three** separate times. For a multi-megabyte body this is the dominant CPU of preflight.
- `resolve()` runs ~3× per request. Cheap for a served id (HashMap), but the **miss path is a full linear catalog scan with string comparisons**.
- `handle_models` clones the entire catalog per `/v1/models` request and builds one giant string. Agents poll `/v1/models`.

**Per attempt (per account in the walk):**

- `bench_scope_until` **recomputes `bench_key`→`resolve` on every bench write** even though the walk already holds `served_model`.
- `payload_policy`: RwLock read + clone per account.
- `credential_headers`: full clone of the header vector per account, plus linear scans.

**Per response:**

- **Every successful buffered completion is JSON-parsed twice inside the walk** and **a third time** in `annotate_upstream_model`, before being relayed.
- Every non-2xx record parses the body **twice**.
- **Streams**: `StreamTap` JSON-parses *every* SSE frame as it passes through the client-facing read loop — per-frame CPU on the relay path for the life of every stream.
- `eprintln!` journal writes on request threads during bench storms.

---

## Summary — what costs time, with mechanism

1. **The accept loop's 1s sleep**: up to ~1s added latency per *new* connection whenever the listener is momentarily empty; **no wakeup on arrival**. The only unconditional wait on the accept path, and it scales with client count for non-keep-alive agents.
2. **Queue holds**: up to 2 waits of ≤5s inside a 15s deadline, each followed by a **full re-walk with fresh upstream calls** — worst case 3N provider calls and ~20s wall. Admission is process-wide, so one model's throttle storm denies another model's queue benefit.
3. **Dead-account walking**: each unresponsive account costs up to `min(30s, remaining)` to headers; **the first dead account can consume the entire 20s rotation budget** before the walk reaches account two.
4. **Failure-path disk I/O under a global mutex**: `ineligible_reasons` → `StateFileCache` re-reads (stat + full read, no cache bypass) 2 files per non-benched account, serialized on `state`.
5. **Triple JSON parsing of every request body and every response body**, plus per-frame JSON parsing on streams.
6. **stderr journal writes on request threads** during bench storms.
7. **Config reload = full bridge rebuild**: a new `Server`, in-memory benches/records/queue state lost. Every reload discards all rotation learning.
8. Non-latency distortion found along the way: stream claims release at headers, not stream end, so `usage`-based sorting undercounts busy keys during streams.
