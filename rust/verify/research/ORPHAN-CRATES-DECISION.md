# ORPHAN-CRATES-DECISION.md — wire / remove / leave for the five crates wired to nothing

**Status:** research only. No source file edited, no cargo run, no build, no network.
**Scope:** `omega-circuit`, `omega-metrics`, `omega-storage`, `omega-auth`,
`omega-mcp-feedclient`, plus the `omega-runtime` DEFECT R-05 check.
**Method:** read each crate's full public surface, read its would-be consumer in
`rust/crates/`, then read the Go counterpart in `omega/` to see who consumed the
package there. Symbols and behaviour are cited, not line numbers.

## Orphan status, verified first

Across all 40 workspace manifests and every `.rs` file: **no crate depends on any
of the five**, and no source file outside the five references `omega_circuit`,
`omega_metrics`, `omega_storage`, `omega_auth`, or `omega_mcp_feedclient`. They
compile into no shipped binary. `omega-runtime` is the exception — it is wired,
once, and that one call is the defect (see the last section).

The port plan (`RUST-PORT-PLAN.md` §12, M8 milestone) lists all five as
"remaining binaries + production surfaces" work, but the M8 acceptance text for
the `api` binary — "api/worker wire the pool, migrations, registry, orchestrator
and NVIDIA providers" — never names auth, metrics, breaker or storage wiring.
The orphans are what an acceptance criterion that stops at "it builds" produces.

## Decisions at a glance

| Crate | Decision | One-line reason |
|---|---|---|
| `omega-circuit` | **Remove** | The bridge and daemon implement verdict-driven benching that supersedes a generic failure-ratio breaker; wiring the breaker in would reintroduce the benching rules 41/42 forbid. Its only real Go consumer is behaviour the operator ruled out of scope. |
| `omega-metrics` | **Wire** | Go's feed command served `/metrics` and the port plan names it in the feed surface; the Rust feed serves `/health` but not `/metrics`. Wire the endpoint **and** the recording side — Go never built the recording side either. |
| `omega-storage` | **Remove** | No consumer in either language: Go's `internal/storage` had zero importers too, and media-mcp's asset model is filesystem paths plus a metadata row store, not object bytes. |
| `omega-auth` | **Wire** (auth surface into `omega-cmd-api`; prune its `env` module) | `omega-cmd-api` re-implements auth inline against the *wrong key material* — the daemon's own NVIDIA provider key pool — while the orphan holds the Go-faithful store/middleware. The duplicate is strictly worse; the `env` half is the reverse (agent-studio's copy is the superset). |
| `omega-mcp-feedclient` | **Remove** (record as out-of-scope-with-reason) | No consumer on either side of the port — Go's package had zero importers as well — and the only in-repo candidate (media-mcp) would get a half-loop: feed keys that the worker's generation path never consumes. |
| `omega-runtime` | **Fix R-05** (confirmed) | `apply_memory_limit` is a pure parse; `limits.rs` never compiles; the one caller discards the result. The fix is spelled out below, including the enforcement decision that must be made and recorded. |

---

## 1. `omega-circuit` — REMOVE

### Public surface

`Breaker` with `execute` (fail-fast when open, half-open probing, counters reset
per transition), `state`, `take_events`, `stats`; `State::Closed/Open/HalfOpen`
in the Go spelling; `Config` with the Go defaults (`max_failures` 5,
`reset_timeout` 30 s, `max_requests` 3, `failure_threshold` 0.5, `min_requests`
10); `Event` with log levels; `Registry::get_or_create_breaker` /
`get_all_stats` mirroring Go's `DefaultConfig`/`GetOrCreateBreaker`; the
Go-spelling aliases `NewBreaker`, `DefaultConfig`, `now_unix`. std-only, tested.
The crate is a faithful port of Go's `internal/circuit/breaker.go`.

### Would-be consumers, and why none of them wants it

**`omega-bridge` — already has the thing, and it is strictly richer.** The
bridge's wait-out (rules 41/42) is not a simplified copy of a circuit breaker;
it is a verdict-driven machine the generic breaker cannot express:

- `verdict.rs`'s `Clearer` enum is the axis everything turns on: `Time`-clearer
  failures (rate limits, busy queues) "rotate to the next account, bench the
  pair, wait it out"; `Operator`-clearer failures (spend caps, revoked keys)
  stand the account down until proven clear; `Caller`-clearer failures (bad
  base64, too many images) are **never benched** — "the account is NEVER benched
  for it (rule 14/41 extended)".
- `server.rs` carries `AccountState::model_benches` with the `ACCOUNT_WIDE_BENCH`
  wildcard key, per-model expiry stamps, `cooldown`, the rate-limit queue, and
  `short_stand_down` (a stated `Retry-After` shorter than the bench is honoured
  at its own span, because over-benching a 5-second gate for 30 seconds was the
  six-fold over-bench the operator measured in live logs).

A generic failure-ratio breaker counts *every* `Err` as a failure. Wired around
the bridge's upstream calls it would bench accounts on caller errors and
operator errors — exactly the benches the bridge's rules forbid — and it would
create two competing "provider is down" mechanisms, one of them rule-violating.
That is a semantic downgrade, not a dedup.

**The daemon (`omega-agent-studio`) — same story.** `service.rs` has its own
`Bench { until, reason }`, `bench_until`, `bench_reason` and
`pause_provider_for`, driven by the same verdict taxonomy, with the bench reason
beside the stamp so the operator's log line names the family's own datum. Go's
`RegisterCircuitBreakers` (the daemon-side consumer) had **zero callers even in
Go** — it was dead weight there too.

**`omega-jobs` — the only real Go consumer, and the wrong fit for this port.**
Go's `internal/jobs/job.go` `Orchestrator` held `breakers map[string]*circuit.Breaker`
and wrapped every `provider.Generate` in `breaker.Execute`. The Rust `omega-jobs`
port has no breaker and no per-provider execution path (it is `JobProcessor` +
catalogue; the worker binary calls model endpoints directly). Restoring the Go
breaker here would mean counting every generation error — 4xx caller errors
included — as a provider failure and tripping. Per the operator's ruling recorded
in `RUST-PORT-PLAN.md` §10 ("the Go binary is not a reference: it carries
implementations the operator has recorded as wrong"), that is precisely the
behaviour the port must not reproduce.

### What wiring buys / costs / is the duplicate worse

- **Buys:** generic fail-fast on repeated provider failures in a jobs path that
  does not exist in this shape. Nothing else.
- **Costs:** a second failure model contradicting the verdict rules, an audit
  surface for "why did the breaker bench this account" that has no verdict
  vocabulary, and parity with Go behaviour the port plan disowns.
- **Is the duplicate consumer worse than the orphan?** No. The bridge's and the
  daemon's benching is a superset: reason-carrying benches, per-(account, model)
  scope, `Retry-After` honouring, stand-down vs bench distinction. The orphan is
  not a weaker duplicate — it is a different, worse-fitting model.

### Decision

**Remove**, and record the deletion in `RUST-PORT-PLAN.md` as out-of-scope-with-
reason, which is what rule 33 allows: the verdict-driven benching in
`omega-bridge` and `omega-agent-studio` supersedes the generic breaker; the Go
consumers were either dead (`RegisterCircuitBreakers`, zero callers) or carried
behaviour the operator ruled wrong (the jobs breaker counting caller errors as
failures). If a failsafe around provider calls is ever wanted, it must be
verdict-driven, not ratio-driven.

---

## 2. `omega-metrics` — WIRE

### Public surface

`Metrics` (an instance type — deliberately not Go's `metrics.Global` singleton;
the port plan §9 prefers injection so tests can isolate) with `record_request`
(method/path/status/duration, 1000-sample duration window), `record_key_success`,
`record_key_failure`, `record_key_rate_limited`, `record_job`, and
`prometheus_exposition` — hand-written `text/plain; version=0.0.4` with Go's
float spelling (`2.0`, `500e-3`), zero-value series suppressed so an untouched
counter never pins a dashboard series. `NewMetrics` alias. std-only, no deps.

### Would-be consumer: the feed surface, where Go served it

Go's `runFeed` (`internal/autosvc/cli.go`) built one mux: feed routes + `/health`
(health registry) + **`/metrics` (`metrics.Global.PrometheusHandler()`)**. The
port plan §5.5 names the feed surface as "constant-time token auth, `/health`,
`/metrics`". The Rust port split that: `omega_feed::server::route` serves
`/health` and the `/v1/feed/*` routes, and `feedcmd.rs` adds the rate-limit and
CORS policy — but **no `/metrics`**. The plan's own surface is one route short,
and `omega-metrics` is the ready-made piece.

Secondary candidates: `/metrics` on the production API (`omega-cmd-api`), and
`record_job` from the jobs orchestrator's completion path.

### The honest caveat: Go never built the recording side either

In the Go tree, `RecordRequest`/`RecordKeySuccess`/`RecordKeyFailure`/
`RecordKeyRateLimited`/`RecordJob` had **zero production callers** — only
`internal/feed/production_test.go` ever fed them. Go's `/metrics` endpoint served
a collector that nothing recorded into. So wiring is not restoration of Go
behaviour; it is building the half Go never built. An endpoint alone would serve
an empty exposition — the current state wearing a route. The `record_key_*` trio
is shaped exactly for the feed's own rotation points (`omega-feed`'s `ReverseProxy`
and `KeyPool` health transitions: a key succeeds, fails, or gets rate-limited and
the proxy rotates), which is where the recording should land first.

### What wiring buys / costs / is the duplicate worse

- **Buys:** Go-plan parity for the feed surface; operator visibility into key
  rotation — today the bridge logs rotation switches to `eprintln!` only (audit
  finding M18), and the feed's `KeyPool`/`ReverseProxy` state is observable only
  through `/v1/feed/stats`. Metrics give the daemon's key handling a scrapeable
  surface.
- **Costs:** one new route in the std-only stack (cheap — the exposition is
  already a string; the crate's own doc puts the `text/plain` header on the
  caller); an `Arc<Metrics>` threaded into the feed server/proxy and (for
  `record_job`) the jobs orchestrator. The recording side is the real work, and
  it is net-new, not a port.
- **Is the duplicate consumer worse than the orphan?** There is no duplicate —
  nothing else in the workspace does metrics. This is a capability gap, not a
  dedup question.

### Decision

**Wire**, scoped to make the wiring real rather than ceremonial:

1. Serve `/metrics` from the feed command's mux (`feedcmd.rs`, where Go served
   it), with the `text/plain; version=0.0.4; charset=utf-8` header the crate's
   doc assigns to the caller.
2. Record at the feed's rotation points: `record_key_success` /
   `record_key_failure` / `record_key_rate_limited` where the proxy assigns,
   rotates, or stands a key down.
3. `record_job` from the jobs orchestrator's completion/failure transitions.

If the operator will not fund the recording side, **remove** instead — an
exposition nothing feeds is the defect being reported, not the fix for it.

---

## 3. `omega-storage` — REMOVE

### Public surface

`Storage` trait (`upload`/`download`/`delete`/`get_url`/`exists`/`list` over
bucket + object key), `ObjectInfo`, `StorageError`, `LocalStorage`
(filesystem-backed at `<root>/<bucket>/<object_key>`), the `AssetStorage`
path-wrapper (`assets/<type>/<id>`), and `content_type_for_extension`. std-only,
tested. The crate's seam doc is explicit: Go's `S3Storage` (minio-go) was
declared out of scope for std-only and `LocalStorage` stands in; the port plan
item 21 had planned a hand-rolled SigV4 client, so what shipped already deviates
from the plan.

### Would-be consumer: media-mcp — but it is a different layer, and used

`omega-cmd-media-mcp` answers its production tools from
`omega_production::InMemoryStore` — a **metadata row store**: `Asset` rows
(`id`, `type`, `mime_type`, `uri`, `size_bytes`, `duration_sec`, `approved`),
`Export` rows, `Timeline`s, behind the `StoreBackend` trait ("database-backed
implementations replace this trait without touching callers"). Asset *bytes* are
filesystem paths: `omega-production`'s `get_asset_path` resolves relative
references and refuses absolute paths and traversal. Nothing in media-mcp — and
nothing anywhere in the workspace — uploads, downloads, lists, or URL-signs
object bytes.

The decisive fact: **Go's `internal/storage` had zero importers too.** There is
no Go consumer that a Rust equivalent is missing. The architecture review's
suggestion ("storage from the api's asset path") has nothing to attach to — the
Rust `omega-cmd-api` serves `/health`, `/models` (a stub) and `/jobs`; it has no
asset path at all.

### What wiring buys / costs / is the duplicate worse

- **Buys:** nothing today. It would add a bucket/URL/expiry abstraction no
  component uses — and `LocalStorage::get_url` returns `"/bucket/key"`, a fake
  URL that would leak into any caller that believed it was an addressable
  object.
- **Costs:** a dependency edge, a maintenance surface, and the risk that someone
  wires the fake-URL backend into a real asset path.
- **Is the duplicate consumer worse than the orphan?** No — and "duplicate" is a
  misnomer. The two are different layers: `InMemoryStore` is the wired row/metadata
  store media-mcp actually answers from; `omega-storage` is an object-byte store
  with no consumer at either layer. There is no duplication to resolve.

### Decision

**Remove**, recorded as out-of-scope-with-reason per rule 33: object storage for
asset bytes is not in the port's asset model (filesystem paths through
`omega-production`, metadata rows through `StoreBackend`). If S3-backed assets
ever return as a feature, the `Storage` trait is the seam to reintroduce it
behind — but a feature is a plan item, not a wiring fix, and rule 33 is explicit
that a documented seam is not a completion.

---

## 4. `omega-auth` — WIRE the auth surface into `omega-cmd-api`; prune the `env` module

### Public surface — three Go origins in one crate

1. **`internal/auth` proper:** `store.rs` (`APIKey`, the `Store` trait,
   `MemoryStore` keyed by SHA-256 hex digest so the raw secret never sits in the
   map, `AuthError::InvalidKey/InactiveKey/MissingKey`), `middleware.rs`
   (`api_key_from_context` reading `Authorization: Bearer`, `X-API-Key`,
   `x-api-key`, `x-goog-api-key`; `AuthMiddleware` answering 401 missing, 401
   invalid, 403 inactive; `require_scope`), and the Go-spelling constructors
   `NewMemoryStore`/`NewMiddleware`/`APIKeyFromContext`/`RequireScope`.
2. **The bridge's auth path:** `digest.rs` (hand-written `sha256`/`sha256_hex`),
   `compare.rs` (`constant_time_compare`), `credentials.rs`
   (`candidate_credentials`: Bearer, `x-goog-api-key`, `x-api-key`, and `?key=`
   on the Gemini surface only; `request_authorized` comparing SHA-256 digests in
   constant time so token length is never leaked).
3. **`internal/autosvc/env.go`:** `env.rs` — the per-family key resolution
   (`discover_providers` scanning `<FAMILY>_AGENT_<n>`, `normalize_agent_key`,
   `default_lookup` with env → `OMEGA_KEYS_FILE` → shell-rc precedence,
   `parse_env_assignments` that never executes anything,
   `account_number_from_key_file`).

Depends only on `omega-middleware` and `omega-settings`.

### Would-be consumer: `omega-cmd-api` — and the inline duplicate is worse in kind

Go's `cmd/api/main.go` wired the package: `store := auth.NewMemoryStore()`, keys
from the **`OMEGA_API_KEYS`** environment variable (comma-split, scopes
`read`/`write`), `authMw.RequireAPIKey(protected)` over everything but
`/health`.

The Rust port inlines instead: `AuthHandler` + `constant_time_eq` +
`bearer_token` + `authorized` against **`cfg.nvidia.api_keys`** — the daemon's
own NVIDIA *provider key pool* (`omega-config`'s `load_nvidia_key_pool` /
`nvidia.api_key`). This is the audit's C2 split-brain, and it is not a style
issue:

- **Wrong key material.** The API's auth credential *is* the provider upstream
  credential. Anyone holding an `nvapi-` key — which the daemon itself writes
  into client configs — can authenticate to the production API; rotating or
  revoking an NVIDIA key silently changes API authentication. Go's design had a
  dedicated API-key namespace.
- **Weaker credential surface.** Bearer only, vs Go's Bearer + `X-API-Key` +
  `?api_key=`, and vs the orphan's four-source `candidate_credentials`.
- **No store semantics.** Plaintext comparison against a key list instead of a
  digest-keyed store; no scopes (`require_scope` exists in the orphan, ready for
  per-endpoint gating); no active/inactive distinction.
- **False doc claim.** The file header still says "JWT auth middleware"; no JWT
  exists anywhere in the crate (audit C2, doc-corpus section).

The wiring is near-drop-in: `AuthMiddleware<H: Handler>` runs on the same
`omega_middleware::http` types `omega-cmd-api` already builds its stack from
(`RequestIdHandler → AuthHandler → ApiRoutes`), so `AuthHandler` is replaced 1:1.
`omega-cmd-api` already depends on `omega-middleware`; adding `omega-auth` pulls
`omega-settings`, already in the graph.

### Costs and divergences to record while wiring

- **Key source must change.** `cfg.nvidia.api_keys` goes away; the dedicated
  source comes back. Go used `OMEGA_API_KEYS` — and `omega-cmd-media-mcp`
  already reads exactly that variable for its own bearer check, so the
  convention exists in the workspace.
- **Query parsing.** Go's `extractAPIKey` honours `?api_key=`. `omega-cmd-api`'s
  `parse_request` does not parse query strings at all (it keeps `?status=...`
  inside the path and hands the middleware an empty `Query`). Either accept the
  divergence (headers-only, like the orphan's middleware) or add query parsing.
- **Inactive-key status.** Go answered 401 for *every* store error including
  inactive; the orphan's middleware answers 403 for inactive. The orphan is not
  byte-identical to Go — pick one and record the choice (403 is the better
  answer; Go's blanket 401 is one of the things the divergence report exists for).

### The `env` module is the reverse case: the consumer is ahead of the orphan

`omega-auth`'s `env.rs` is a second, **weaker** copy of `omega-agent-studio`'s
`crate::env` — the daemon's own, wired, and a superset: agent-studio carries
`legacy_key_file_providers` (the `*.env` key-file → account path, which
omega-auth's version lacks entirely — its `Provider.key_file` is always `None`),
the `key_file` field on its `Provider`, and precedence tests for
`default_lookup`. The daemon must **not** be rewired onto the weaker copy.
Dedup the other way: drop `env.rs` from `omega-auth` and record that
`internal/autosvc/env.go` is owned by `omega-agent-studio` (the smaller,
lower-risk move), or port agent-studio's superset into `omega-auth` and flip
agent-studio's import — the latter touches 124 tests' crate and is not worth it
for dedup alone.

### What wiring buys / costs / is the duplicate worse

- **Buys:** Go-faithful API auth — dedicated keys, digest-keyed store, scopes
  ready, inactive-key handling, constant-time comparison — and the removal of
  the provider-credential/API-credential split-brain.
- **Costs:** one dependency edge, the key-source change above, and the two
  recorded divergences (query credential, inactive status code).
- **Is the duplicate consumer worse than the orphan?** For `omega-cmd-api`, yes
  — not close: wrong key material is a security defect, not a duplication.
  For the daemon's env discovery, no — `omega-agent-studio`'s `env.rs` is ahead
  of the orphan; that half of `omega-auth` is the weaker duplicate.

### Decision

**Wire** the auth surface (`store` + `middleware` + `compare`, with `digest`/
`credentials` available if cmd-api adopts digest-based checks) into
`omega-cmd-api`, replacing `AuthHandler` and the `nvidia.api_keys` source with a
dedicated `OMEGA_API_KEYS`-style store per Go. **Prune `env.rs`** from the crate
(agent-studio owns `internal/autosvc/env.go`). `omega-cmd-media-mcp`'s inline
bearer check (single token, plain `==`, not constant-time) is the secondary
candidate for the same crate and can follow — it would gain constant-time and
multi-key support — but it is a separate binary surface, not part of this fix.

---

## 5. `omega-mcp-feedclient` — REMOVE (out-of-scope-with-reason)

### Public surface

`Client::new(base_url, agent_id)` + `with_retry`; `get_models`, `get_key`,
`register_agent`, `heartbeat`, `release_agent`, `get_stats`, `get_key_stats`,
`health`; DTOs (`ModelInfo`, `KeyInfo`, `ModelsResponse`, `KeyStatsResponse`,
`StatsResponse`, `KeyStat`) that mirror `omega-feed::server`'s wire shapes
(`agent_id`/`models`/`count`, `keys`/`healthy`/`total`, the `KeyInfo` field set);
a shared `ureq` agent (30 s global timeout, `http_status_as_error(false)`);
retry with linear backoff on transport failures and 5xx only — a 4xx is "a real
answer" and is returned as-is. An `INSTRUCTIONS` constant advertising the client
lifecycle ("Register with feed server at startup … Health checks before critical
operations"). The only orphan carrying third-party dependencies (`ureq`,
`serde`) — its manifest says a stub transport would itself be a rule-33 defect.

### Would-be consumer: none — on either side of the port

The feed **server** is wired: the daemon's `feed` command (`feedcmd.rs` →
`omega_feed::server`) serves registration, key assignment, heartbeat, stats and
the reverse proxy. The client has no caller anywhere: no workspace crate
references the `/v1/feed` endpoints outside the server's own tests; media-mcp
has no feed reference at all.

And in Go it was the same: `internal/mcp/feedclient` had **zero importers**.
`internal/mcp/model_feed_client.go` is an intentional empty placeholder ("moved
to `internal/mcp/feedclient/` to avoid package conflicts"), and the port plan
§5.5 says to port the client but names no consumer for it. The Go doc comment
gives the intended consumer: "the Omega Production MCP server" — a process that
does not exist in either tree.

### Why the obvious wiring (media-mcp) would be a half-loop

media-mcp is the workspace's MCP server, and the natural first client. But its
generation tools submit jobs to an in-process `omega-jobs` `InMemoryOrchestrator`;
the generation arm is `omega-cmd-worker`, a separate binary that takes its
credential from `omega-config`, not from the feed. A feedclient inside media-mcp
would register, heartbeat, and fetch keys **that nothing downstream consumes** —
while adding a runtime coupling (media-mcp now needs the daemon's feed up, or a
fallback path) and an agent lifecycle inside an MCP server process. That is a
feature spanning two binaries (the worker's generation path would have to
consume feed-issued keys), and no milestone schedules it.

### What wiring buys / costs / is the duplicate worse

- **Buys:** a closed loop (daemon serves the feed → a Rust binary consumes it)
  and a reference client for external agents. External agents do not need the
  crate to consume the feed — the server's HTTP API and wire format are already
  documented and served.
- **Costs:** the daemon-availability coupling above, agent lifecycle management,
  and still no end-to-end generation path.
- **Is the duplicate consumer worse than the orphan?** There is no duplicate —
  nothing else does feed-client. The question reduces to consumer-existence, and
  none exists.

### Decision

**Remove**, recorded as out-of-scope-with-reason per rule 33: the Go package
itself had no importers; its intended consumer would require the worker's
generation path to consume feed-issued keys, which no plan milestone schedules;
the feed remains fully usable by external agents over its HTTP API today. The
client's DTOs already match `omega-feed`'s server shapes, so revisiting costs
nothing but a re-port when — and only when — a binary is planned to source keys
from the feed end-to-end.

*Alternative considered and rejected:* leave it as an external SDK. Rule 33
allows neither state — a feature is either end-to-end or named out-of-scope with
a reason — and an SDK no binary builds, whose `INSTRUCTIONS` advertise a
lifecycle no shipped process implements, is the worst of both.

---

## 6. `omega-runtime` — DEFECT R-05: CONFIRMED, all three legs

**Leg 1 — `apply_memory_limit` is a pure parse that enforces nothing.** The
compiled function in `omega-runtime/src/lib.rs` trims `OMEGA_MEMORY_LIMIT_MIB`,
parses `i64` (default 512), maps `<= 0` to 512, and returns the MiB value as
`u64`. No GC knob (Rust std has no equivalent of Go's `debug.SetMemoryLimit`),
no cgroup write, no global state — the crate exposes no function that reports an
applied ceiling. The crate's own test
`defect_r05_the_memory_ceiling_is_a_pure_parse_that_applies_nothing` pins this
as a deliberate gap assertion, with a comment recording that the daemon's
MemoryMax still kills it with no soft ceiling in between.

**Leg 2 — `limits.rs` is never compiled.** `src/limits.rs` exists and is a
better port: `apply_memory_limit` returning `i64`, publishing the byte limit
through an `AtomicI64` (`wrapping_shl(20)`, matching Go's wrap), the
`ApplyMemoryLimit` Go-spelling alias, `memory_limit_bytes()`,
`DEFAULT_MEMORY_LIMIT_MIB`, and a test that the applied limit is published. But
`lib.rs` declares no module — its only `mod` is the `#[cfg(test)]` tests module,
and there is no `#[path]` attribute anywhere in the crate. `limits.rs` is dead
on arrival; not one of its functions or tests ever runs.

**Leg 3 — the one caller discards the result.** `omega-cmd-auto-services`'s
`main.rs` does `let _ = apply_memory_limit(&std::env::var("OMEGA_MEMORY_LIMIT_MIB")
.unwrap_or_default());` as its first statement. It is also the *only* consumer
of `omega-runtime` in the workspace — contrary to `limits.rs`'s own doc comment,
which claims "every entry point (`cmd/auto-services`, `cmd/media-mcp`) calls"
it at startup; media-mcp never calls it.

**Confirmed doc defects around the function** (audit M8 / C2 class): the
`lib.rs` doc comment claims the function "sets Go's soft memory limit so the GC
starts working before the systemd unit's MemoryMax kills the daemon" — a
mechanism that does not exist. `limits.rs`'s doc promises the limit is
"published through `memory_limit_bytes` for the process's allocator/entry point
to honour" — and nothing reads `memory_limit_bytes` outside `limits.rs`'s own
tests. Also dead in the same crate: `apply_cpu_set` always returns `true`
(no `sched_setaffinity`), and `test_apply_memory_limit` is a `pub fn` — a
dead public test-shaped function.

### The fix

1. **Make one function, not two.** Declare `pub mod limits;` (or fold its
   contents into `lib.rs`) and delete `lib.rs`'s parse-only version — the two
   share a name with different signatures (`u64` vs `i64`) and different overflow
   edges (`limits.rs` returns 0 on `wrapping_shl` overflow without storing;
   `lib.rs` returns the parsed value as-is). Keep one Go-contract implementation
   (empty/nonsense/0/negative → 512; otherwise the value in MiB) plus the byte
   publication.
2. **Stop discarding.** The daemon's call site should use the returned value —
   at minimum log the applied ceiling at startup, which is today the daemon's
   only operator surface.
3. **Make and record the enforcement decision.** The parse was never the
   defect; the missing enforcement is, and Rust std gives no free answer. Pick
   one:
   - **Advisory ceiling (recommended):** `memory_limit_bytes()` becomes the
     value the daemon's own budgets consult — sweep sizes, probe slot counts,
     cache caps — so the process honours its ceiling itself. This is what
     `limits.rs`'s doc already promises, needs no OS primitive, and is
     cross-platform.
   - **OS enforcement (Linux-only):** write the ceiling into the process's own
     cgroup v2 (`memory.high`/`memory.max`) discovered via `/proc/self/cgroup` —
     platform-specific, needs cgroup delegation, and duplicates what the
     systemd unit's `MemoryHigh` already does.
   - **Documented delegation:** state plainly that the soft ceiling is enforced
     by the systemd unit's `MemoryHigh`/`MemoryMax` and `OMEGA_MEMORY_LIMIT_MIB`
     is parsed for reporting only.
   Whichever is chosen, the `lib.rs` doc comment must stop claiming GC
   enforcement, and the R-05 test must be updated — it is explicitly a record
   of *non-enforcement* and must not survive the fix unchanged.
4. **Clean the crate while in it** (rule 33: "a function either does what its
   Go counterpart does or it is not written"): implement or delete
   `apply_cpu_set`, and remove the dead `pub test_apply_memory_limit`.
5. **Fix the entry-point claim** — either media-mcp calls the function too, or
   `limits.rs`'s doc stops claiming it does.

---

## Cross-cutting notes

- **Crypto duplication:** two hand-written SHA-256 implementations
  (`omega-auth::digest` and `omega-bridge::sha256`) and three constant-time
  comparisons (`omega_auth::compare::constant_time_compare`,
  `omega-bridge`'s `server.rs::constant_time_eq`, `omega-cmd-api`'s
  `constant_time_eq`). Wiring `omega-auth` into cmd-api removes one copy; the
  bridge keeps its own (std-only hot path, single-token auth — a deliberate
  divergence worth recording, or a follow-up).
- **The orphan pattern is an acceptance-criterion artefact.** Every one of the
  five was listed in the plan's M8 milestone, and M8's acceptance text for the
  binaries never named the wiring. The audit's own minimal fix
  (`FULL-ARCHITECTURE-REVIEW.md` §1.1) agrees on auth and offers
  wire-or-remove for the rest; this document adds the Go-side evidence that
  settles each: `RegisterCircuitBreakers` had zero callers, `internal/storage`
  and `internal/mcp/feedclient` had zero importers, and metrics' `record_*`
  methods had zero production callers — in a tree the port plan itself rules
  "frozen history and a divergence report, never the acceptance criterion".
- **Rule 33 is the decision frame throughout:** a feature is either end-to-end
  or named out-of-scope-with-reason. Two of the five (circuit, storage) and the
  feedclient have no end-to-end path and no planned consumer — remove and
  record. Two (metrics, auth) have a named Go consumer with a concrete Rust
  attach point — wire, and build whatever the Go original never built (the
  metrics recording side; the dedicated API-key source) rather than shipping
  the orphan's shape as-is.
