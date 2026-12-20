# CATALOGUE-FROM-CODE — what the 40 crates actually are

**Read-only survey of `rust/crates/`, 2026-12-20.** Symbols and behaviour cited, no line
numbers. Every entry below is **prompt-claimed: unknown** — this reads code, not the
prompt record; the parent reconciles.

---

## 1. The six unexplained binaries

### `omega-cmd-media-mcp` → binary `media-mcp`
MCP server (stdio default, or streamable HTTP on `127.0.0.1:<port>/mcp` with bearer +
CORS from `OMEGA_API_KEYS`/`OMEGA_CORS_ORIGINS`). Refuses to start when
`mcp.enabled=false`.

Serves **21 tools**: `list_models`, `generate_image`, `generate_video`,
`generate_speech`, `generate_sound_effect`, `generate_3d_asset`, `edit_image`,
`animate_image`, `transcribe_audio`, `submit_generation_job`, `get_job_status`,
`cancel_job`, `retry_failed_job`, `get_job_result`, `register_asset`, `approve_asset`,
`get_character_reference`, `get_scene_specification`, `check_continuity`,
`assemble_timeline`, `export_video`.

(`generate_video` is registered twice — once in the five-tool loop, once standalone with
a `duration` schema; the second insert wins in `McpServer`'s name-keyed maps.)

**Capability served: the serving surface of `omega-media-generation` + `omega-media-assembly` + production continuity.** Every result passes `omega_mcp::sanitize`.

### `omega-cmd-api` → binary `api`
HTTP REST on `127.0.0.1:<server.port>`: `/health` (**hardcoded JSON** — it does not read
the health registry it builds), `/models` (**stub**: `{"models":[],"source":"registry"}`),
`GET /jobs`, `/jobs/{id}`.

- The module header claims "JWT auth middleware" — **the implementation is API-key bearer; there is no JWT anywhere in the file.**
- Runs `WorkerPool::start(2, orchestrator)` but **registers no processors and exposes no submit route** — the pool and orchestrator are decorative; `/jobs` can only ever be empty.
- The health registry's `database`/`storage` stubs always report `Status::Healthy` and the route never reads them.

### `omega-cmd-worker` → binary `worker`
The generation daemon. Loads config and the model catalogue, registers **one
`JobProcessor` per callable entry only when `NVIDIA_API_KEY` is set** (zero processors
in the keyless state), runs `WorkerPool::start`, and serves job intake over an NDJSON
loopback socket (`OMEGA_WORKER_ADDR`, default `127.0.0.1:8090`).

Its header states `omega-provider-nvidia` is unwired because "its model registry is a
private `OnceLock` with no public initializer … and its transport is explicitly pending".
**Both clauses are stale:** that crate now has `pub fn register_model` and a real `ureq`
transport. The worker still does not depend on it — so the fact holds, the reason does not.

### `omega-cmd-packager` → binary `packager`
Builds OS packages from release binaries. `.deb` and `.rpm` per arch, a Homebrew formula,
a checksum manifest. **Capability served: `omega-delivery` → `package`.**

### `omega-cmd-release-manifest` → binary `release-manifest`
Builds `latest.json` — the document the self-updater reads. Writes a `.sha256` sidecar
and a manifest entry per archive, keyed by platform, in sorted `BTreeMap` order so two
builds are byte-identical. **Capability served: `omega-delivery` → `update`.**

### `omega-cmd-verify-endpoints` → binary `verify-endpoints`
The NVIDIA endpoint verification runner. Auth-preflights the models endpoint (401 → exit
2 before spending a probe), probes each model concurrently, classifies
`OK`/`DENIED`/`FAIL`, applies a cost guard (default $0.50 → exit 4), and writes
`docs/research/endpoint-probe-results.md`.

**Capability served: `omega-provider` → `probe`/`status` — the tooling behind rule 38
("capability is probed, never hardcoded").**

Its `#![allow(dead_code)]` comment says "the probe transport lands with the provider
crates" — **the transport is in fact implemented here**; the comment is stale.

---

## 2. The fifteen unestablished crates

| Crate | What it is | Status |
| --- | --- | --- |
| `omega-continuity` | `Manager` over a `StoreBackend` trait: character references, scene specs, `check_continuity` between shots. `InMemoryStore`; **std-only** — the Go SQL survives as doc comments, no pgx in the Rust tree. | **Built and used** by `media-mcp`. Production continuity — characters/scenes/shots — *not* chat-session continuity. |
| `omega-jobs` | Job state machine, `JobStore` trait + `InMemoryJobStore`, `InMemoryOrchestrator`, `WorkerPool`, `JobProcessor`, `Reaper`. DB-backed orchestrator is a **documented seam**, not built. | **Built and used.** `Reaper` has **zero callers**. There is **no `JobManager` type in this crate** — it is a trait in `omega-cmd-media-mcp/deps.rs`. |
| `omega-circuit` | Three-state breaker, `Config`, `Breaker::execute`, `Registry`, transition events. | **Orphan — zero dependents.** The bridge's rule-42 wait-out lives in `omega-bridge`, not here. |
| `omega-quality` | Deliverability gates: minimums, `Controller`, `default_*_rules`, `validate_asset`, `is_production_ready`. | **Built; one dependent.** Note `img_no_blur` **always passes** — "pixel analysis is out of scope for metadata checks" — a rule that exists and does nothing, honestly labelled. |
| `omega-production` | `Assembler` (`assemble_timeline`, `mix_audio` with ducking, `export_video`, `extract_frames`), `Timeline`/`Clip`; `ffprobe.rs` under deadlines; `media_spec_from_probe`. | **Built; one dependent** (`media-mcp`). |
| `omega-metrics` | Hand-written Prometheus text exposition: `requests_total`, `request_duration`, `key_successes`/`failures`/`rate_limited`, job counters. | **Orphan — zero dependents.** Nothing records into it; nothing serves it. |
| `omega-fslock` | Cross-process advisory locks: `flock` on unix, `LockFileEx` on Windows; released on process death. | **Built and used** by the daemon cycle lock. Note: `omega-memory`'s `Cargo.toml` carries a comment promising an fslock dependency **but no dependency line exists** — the memory ledger is unlocked. |
| `omega-fsx` | One atomic-replace technique shared by settings writer, self-updater and client writers. | **Built and used.** |
| `omega-runtime` | `apply_memory_limit` — **a pure parse that enforces nothing.** | **Built but inert** (self-documented **DEFECT R-05**): the compiled version "parses the MiB value and returns it; sets no GC limit, no cgroup ceiling, nothing", and the only caller discards the result. `limits.rs` — which carries `memory_limit_bytes()` — **is not declared as a module and never compiles.** `apply_cpu_set` always returns `true`. |
| `omega-version` | `BuildIdentity` from `option_env!` at rustc time, plus Go-spelling mappings for the release pipeline. | **Built and used.** |
| `omega-database` | Hand-rolled pure-Rust SQLite reader/writer for the Crush session DB: varints, header, b-tree pages, records; plus a migration runner. Explicitly **not** pgx, **not** full SQL. | **Built and used** by the media fixer. |
| `omega-storage` | `Storage` trait, `LocalStorage`, `AssetStorage`, `content_type_for_extension`. Go's S3/minio is a documented seam. | **Orphan — zero dependents.** The catalogue never mentions it. |
| `omega-auth` | Hand-written SHA-256, constant-time compare, credential extraction (bearer, `x-goog-api-key`, `x-api-key`, Gemini `?key=`), `MemoryStore`/`APIKey`, request middleware, and the **nine per-family key-resolution rules** (a port of `autosvc/env.go`). | **Orphan — zero dependents.** `omega-cmd-api` re-implements auth inline instead. The catalogue never mentions it. |
| `omega-middleware` | Dependency-free HTTP handler stand-in plus the chain: requestid, logger, client IP, rate limiter, timeout, CORS. | **Built; two dependents** — `omega-auth` (itself orphan) and `omega-cmd-api`. |
| `omega-mcp-feedclient` | The client side of `omega-feed`: `get_models`, `get_key`, `register_agent`, `heartbeat`, `release_agent`, stats, health. | **Orphan — zero dependents.** The feed *server* is wired; this client is nothing's client. |

---

## 3. Corrections to `OMEGA-CATALOGUE.md`

1. **§7 "three workspace-member crates that nothing imports" — inaccurate.** `omega-providers-adapters` **is** imported by `omega-provider-nvidia`. The trio is imported by no *binary*, but "nothing imports" is wrong. `omega-provider-nvidia` is no longer transport-less either.
2. **§7 "flux, TRELLIS, Cosmos, TTS, ASR" — ASR does not exist.** The crate carries eleven models (flux ×4, stable-diffusion ×2, trellis, cosmos3-nano, stable-video-diffusion, magpie-tts-zeroshot, nemotron-voicechat). **No ASR/whisper/parakeet model anywhere.** `media-mcp` exposes `transcribe_audio`, but nothing is registered to dispatch to.
3. **§10 `omega-continuity` "a `Querier` over `pgx`/`pgxpool`" — wrong for the Rust port.** The crate is std-only with `InMemoryStore`; the description names the Go original.
4. **§10 `omega-jobs` "JobStatus, JobManager — DB-backed or in-memory" — two symbol errors.** No `JobManager` type here, and "DB-backed" is a seam, not built.
5. **§5 "`mcp.enabled` is `false` here" — the code says the opposite.** Both config systems default `true`.
6. **§5 conflates two config crates.** The 16-section JSON file is **`omega-settings`**. **`omega-config` is separate**: an env-driven `Config` with **5 sections**, consumed only by the three production binaries. Its `from_settings()` bridge has **zero callers** — a dead bridge. The daemon does not depend on `omega-config` at all.
7. **§11 observability — orphan status missing.** `omega-metrics` and `omega-circuit` are both **fully orphaned**; the catalogue lists them as built without flagging it. `omega-health`'s `check_all` zero-callers claim is **correct**, and sharpenable: `cmd-api` builds a health registry whose `/health` route never reads.
8. **§12 memory — "(none)" entries are right about behaviour but miss unwired machinery.** `Store::compact()` **exists** with zero callers; the `INSTRUCTIONS` constant **exists** but is never served; `redact()` and `Config.redact` (default `true`) **exist and are tested** but `Store::append` never calls them and `Store` does not even hold a `Config`. The catalogue should distinguish **absent** from **built but unwired**.
9. **§7 "NVIDIAAdapter — flux, TRELLIS, Cosmos, TTS, ASR"** — see correction 2.
10. **Writers — "the writers' orphan" is half right.** `ClientWriters::write_all` (the eight CLI writers) **has production callers**. The **25-module per-client registry** (`writers::write_by_slug`) is called **only from the test harness** — *that* registry is the orphan.

---

## 4. Open question 1, answered: the surfaces ship, the pipeline does not connect

`omega_setup::BINARIES` ships all four programs — `omega-auto-services`, `media-mcp`,
`api`, `worker`. But the three production binaries each run their **own**
`InMemoryOrchestrator` in their **own** process with **no shared queue**:

- `media-mcp` submits jobs to a queue **it never drains** — no `WorkerPool`, no `register_processor`
- `api` starts a pool but registers no processors and has no submit route
- `worker` registers processors and runs a pool, fed by its own intake socket — **which nothing in the workspace connects to**

The DB-backed orchestrator (Go's PostgreSQL `generation_jobs` queue) is the documented
seam that would join them, and it is **not built**.

**The generation pipeline is three disconnected islands.**

---

## 5. Capabilities the code reveals that the catalogue does not name

All **prompt-claimed: unknown**.

- **`omega-credential`** — extraction, store, middleware, family-resolution. A complete, unwired auth surface that `cmd-api` bypasses by re-implementing auth inline.
- **`omega-transport`** — handler chain, rate limit, CORS, timeout, request id. The HTTP plumbing under `cmd-api` and the orphan `omega-auth`.
- **`omega-media-asset-storage`** — object store, asset paths. Orphan; belongs with `omega-media-assembly`, unwired.
- **`omega-feed` → `client`** — a missing category, not a new capability. Orphan.
- **`omega-provider` → `probe-tooling`** — the `verify-endpoints` runner behind rule 38.
- **`omega-delivery` → `release-tooling`** — the `packager` and `release-manifest` binaries.
- **`omega-agent-studio`'s agents roster** — `PersistentAgent{name, purpose, account, model, tier}`, CLI `agents list|run`.
- **Shared primitives the catalogue never places:** `omega-fslock`, `omega-fsx`, `omega-version`, `omega-database`, `omega-runtime`. These are primitives rather than domains.

---

## 6. Verified counts

- **40 crates** — confirmed.
- **16 settings sections** — confirmed. `OMEGA-TAXONOMY.md`'s enumerated list is **wrong**: it names `database`/`storage`, which do not exist as sections, and omits `software`.
- **8 MCP tools** — confirmed for the **daemon** surface only. **`media-mcp` is a second MCP surface with 21 tools** that neither the catalogue nor the "8" counts.
- **"15 CLI commands" — does not match the code.** `cli::usage()` advertises **25**; the dispatcher additionally accepts `write-claude`, and `repair`/`register`/`help` are wired but unadvertised. I could not reconcile "15" with any natural grouping.

---

## 7. What could not be determined

- The provenance of the catalogue's "mcp.enabled is false" claim — no code path supports it.
- Whether the **Go original** intended ASR (both trees lack any ASR model).
- The **intent** behind `omega-runtime`'s `apply_cpu_set` stub.
- The 30 `writers/` modules, the 20 `recovery/adapters/`, and the Go tree were not audited — the survey was scoped to crate headers, public surfaces, dependency graph, and the named binaries.
