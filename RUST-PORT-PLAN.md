# Omega MCP Server — Go → pure-Rust port plan

Status: **planning / skeleton only**. No port logic has been written yet.
The `rust/` directory contains a compiling workspace skeleton (doc comment +
placeholder function per crate) so later waves have a stable target to fill in.

Source of truth for everything below is the Go tree in
`/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega` (module `omega`,
go 1.27.3, 30 330 lines of non-test Go across 30 internal packages and
8 commands) plus `omega/docs/IMPLEMENTATION-LOG.md` (21 phases; the decisions
recorded there are treated as binding requirements, not suggestions).

---

## 1. Goals and hard constraints

1. **Pure Rust only.** No C source compiled, no CGO, no `openssl-sys`,
   no `libsqlite3-sys` linked against a system SQLite. Every dependency must
   be pure Rust (see §3). The single tolerated exception is optional and
   feature-gated (§3, row 9).
2. **Behaviour parity, not improvement.** The Go implementation encodes many
   hard-won behaviours (4-provider-family key resolution, family-qualified
   model ids, bridge rotation, daemon lock semantics, atomic install). §6
   lists the ones that must be reproduced byte-for-byte and are the acceptance
   criteria for the corresponding milestones.
3. **One Rust crate per Go internal package**, plus one crate per Go
   `cmd/`. Same boundaries, same file→module mapping, so a Go file is ported
   into exactly one Rust module and nothing is reorganised during the port.
4. **Cross-compilation must stay free of toolchains.** The Go `Makefile`
   cross-builds 6 OS/arch pairs with CGO off; the Rust port must build all 6
   with `cargo build --target <triple>` and no C cross-compiler. Anything that
   breaks this goes behind a cargo feature that defaults on for host builds
   and off for cross builds.
5. **The Go code stays authoritative until the Rust code passes parity tests.**
   No deletions, no rewrites of `omega/` while porting.

## 2. Environment (verified on this machine)

| Item | Value |
|---|---|
| cargo | `/usr/bin/cargo` — **cargo 1.100.1** |
| rustc | `/usr/bin/rustc` — **rustc 1.100.1** |
| clippy | present — `clippy 0.1.100` |
| rustfmt | present — `rustfmt 1.11.0` |
| Installed toolchains | stable 1.100.1 (default), 1.94.0, 1.88.0 |
| Offline `cargo build --offline` | **works** for dependency-free crates (verified) |
| crates.io reachability | `https://index.crates.io/config.json` → 200 (dependencies will resolve) |

Consequences baked into the skeleton:

* **edition 2024 is used** (stabilised in Rust 1.85; the installed 1.88/1.94/
  1.100 all support it), so `resolver = "3"` and the 2024 idioms
  (`gen` blocks, `unsafe_op_in_unsafe_fn`, RPIT lifetime capture) are available.
  If any dependency in a later wave refuses edition 2024, that one crate drops
  to `edition = "2021"` — the workspace permits per-crate editions.
* **MSRV pinned at 1.88** (`rust-version`) — the lowest installed toolchain that
  supports edition 2024. CI should run `+1.88` and `stable`.
* Network is available, so waves 2+ can add dependencies; the skeleton itself
  has **zero dependencies** and builds offline.

## 3. Rust workspace layout

Workspace root: `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/rust/`

```
rust/
  Cargo.toml                 # [workspace] + [workspace.package]; the 39 members
  crates/
    # ---- shared primitives (no omega dependencies) ----
    omega-version/           # internal/version          (ldflags version identity)
    omega-runtime/           # internal/omega            (ApplyMemoryLimit guard)
    omega-fsx/               # internal/fsx              (atomic replace, Win fallback)
    omega-fslock/            # internal/fslock           (advisory file lock)
    omega-logging/           # internal/logging          (slog → tracing + redaction)
    omega-settings/          # internal/settings         (defaults/file/env + reload)
    # ---- configuration & server plumbing ----
    omega-config/            # internal/config           (api/worker/media-mcp config)
    omega-auth/              # internal/auth             (API-key store + middleware)
    omega-metrics/           # internal/metrics          (Prometheus exposition)
    omega-middleware/        # internal/middleware       (request id/log/rate/timeout/CORS)
    omega-health/            # internal/health           (dependency health registry)
    omega-circuit/           # internal/circuit          (breaker: closed/open/half-open)
    # ---- persistence & media generation ----
    omega-database/          # internal/database         (pgx pool + migrations)
    omega-storage/           # internal/storage          (S3/minio client)
    omega-continuity/        # internal/continuity       (character continuity rows)
    omega-jobs/              # internal/jobs             (orchestrator + workers)
    omega-quality/           # internal/quality          (rule controller)
    omega-production/        # internal/production       (ffmpeg timeline assembly)
    omega-providers-registry/    # internal/providers/registry
    omega-providers-adapters/    # internal/providers/adapters
    omega-provider-nvidia/       # internal/providers/nvidia
    # ---- the daemon and its surfaces ----
    omega-memory/            # internal/memory           (PROGRESS.md ledger + compaction)
    omega-mcp-feedclient/    # internal/mcp/feedclient   (model-feed HTTP client)
    omega-mcp/               # internal/mcp              (tool server + result sanitizer)
    omega-feed/              # internal/feed             (model feed + key pool + proxy)
    omega-bridge/            # internal/bridge           (OpenAI/Gemini/Anthropic bridge)
    omega-autosvc/           # internal/autosvc          (the 67-file daemon)
    omega-updater/           # internal/updater          (manifest, verify, apply, re-exec)
    omega-installer/         # internal/installer        (systemd/launchd/schtasks plans)
    omega-packaging/         # internal/packaging        (deb/rpm/homebrew/checksums)
    omega-setup/             # internal/setup            (Windows double-click installer)
    # ---- binaries (one per Go cmd/) ----
    omega-cmd-api/                 # cmd/api
    omega-cmd-auto-services/       # cmd/auto-services
    omega-cmd-media-mcp/           # cmd/media-mcp
    omega-cmd-worker/              # cmd/worker
    omega-cmd-verify-endpoints/    # cmd/verify-endpoints
    omega-cmd-release-manifest/    # cmd/release-manifest
    omega-cmd-packager/            # cmd/packager
    omega-cmd-setup/               # cmd/setup
```

Notes on the layout:

* Library crates keep the Go package name after the `omega-` prefix; nested Go
  packages are flattened with `-` (`internal/mcp/feedclient` → `omega-mcp-feedclient`,
  `internal/providers/nvidia` → `omega-provider-nvidia`).
* `internal/omega` is named `omega-runtime` to avoid the silly `omega-omega`.
* Binary crates are named `omega-cmd-<cmd>` so the library crate names stay
  free; each `[[bin]]` carries the **Go binary's name**
  (`name = "auto-services"`) so the release archives, the installer unit files
  and the `isBinaryName()` extractor all keep matching (`omega-auto-services`,
  `omega-media-mcp`, `omega-api`, `omega-worker`, `omega-setup.exe`).
* Empty Go directories are **not** ported: `internal/api`, `internal/generation/*`
  (assets3d/audio/images/videos), `internal/setup/assets`, `internal/providers`.
* Go build tags (`//go:build linux|darwin|windows`) become Rust
  `#[cfg(...)]` modules inside the same crate, e.g.
  `omega-autosvc/src/lock/unix.rs` + `lock/windows.rs` behind
  `#[cfg(unix)]`/`#[cfg(windows)]` in `lock/mod.rs` — the file split of the Go
  tree is preserved one-to-one wherever it is a platform split.
* Go's package-level mutable singletons (`metrics.Global`,
  `registry.GlobalRegistry`, `modelCooldowns sync.Map`, `sessionScans`,
  `crushDBCache`, `warmups`) become explicit types with `std::sync::OnceLock`
  (or `LazyLock`) inside the owning crate, or — preferred — constructor-injected
  dependencies so tests do not share global state.

## 4. Dependency decision table (pure Rust only)

"Pure" = no C/C++ compiled, no FFI to a system C library, no system package
required at build or run time. Where a crate is disqualified the reason is
stated.

| # | Need | Chosen crate(s) | Why / notes |
|---|---|---|---|
| 1 | Async runtime | `tokio` (`rt-multi-thread`, `macros`, `sync`, `time`, `net`, `io-util`, `fs`, `process`, `signal`) | Replaces goroutines/`context`. Pure Rust. |
| 2 | HTTP server | `hyper` 1.x (`http1`, `server`) + `hyper-util` + `http-body-util` | Replaces `net/http.Server`. Route semantics of `http.ServeMux` (exact + longest-prefix, e.g. `/jobs/`, `/v1beta/models/`) are reimplemented in `omega-middleware/src/router.rs` — do **not** pull a framework that changes matching or error shapes. |
| 3 | HTTP client | `hyper` client (`hyper-util` client-legacy) for the bridge/feed/probe (Go hand-tunes the transport: `ResponseHeaderTimeout` 300s, `MaxIdleConnsPerHost` 50, `IdleConnTimeout` 90s, `ForceAttemptHTTP2`); `reqwest` (default-features off, features `rustls-tls`, `json`, `stream`) for the updater/feed-client convenience paths | Both fine; `reqwest` must never enable `native-tls`/`openssl-sys`. |
| 4 | TLS | `rustls` + `tokio-rustls` (`aws-lc-rs` **or** `ring` provider) | Pure Rust. Never `native-tls`. `ring` avoids the C-based aws-lc-rs; prefer `ring` unless FIPS is needed. |
| 5 | JSON | `serde` (derive) + `serde_json` | Byte-compatible with Go's `encoding/json` for the shapes we use; keep field order/`omitempty` semantics by hand on the wire types where clients are picky (Codex picks read exact keys). |
| 6 | TOML | `toml` (read) + `toml_edit` (merge-only writes) | Codex `config.toml`: Go (`pelletier/go-toml/v2`) round-trips; `toml_edit` preserves comments and unknown tables, matching "foreign keys survive". |
| 7 | YAML | `serde_yaml` (or the maintained fork `serde_yaml_ng`) | `configs/models.yaml`, Hermes `config.yaml`, goose `config.yaml`, verify-endpoints write-back. Both spellings of pricing/context fields decode through `serde_json::Value`-style untagged structs anyway. |
| 8 | Ed25519 signatures | `ed25519-dalek` 2.x (`std` only, `default-features = false`, **no `rand_core`** — keygen uses the `/dev/urandom`-style hand-rolled randomness) + `sha2` (`default-features = false`, `features = ["std"]`) + a hand-rolled base64 (no `base64` crate) | **Actual (as of 2026-12-10)** — the plan's `rand_core`+`base64` choice was abandoned because the hand-written Ed25519/SHA-256 both failed their known-answer tests against the Go implementation's real signatures (see §12 deviations). Port of `updater/sign.go`: detached text file, `omega release signature v1\n` prefix, `key: <b64 sha256(pub)[..8]>`, `sig: <b64 64 bytes>`, constant-time verify. |
| 9 | SQLite (Crush session DB) | **`rusqlite` 0.3x with feature `bundled`**, behind cargo feature `sqlite` (default on for host builds, off for cross builds) — accepts `libsqlite3-sys` with its *vendored* SQLite source, so no system libsqlite3 and no CGO; the C is compiled by `cc` from source shipped in the crate | Disqualified alternatives, with reasons: FFI to system `libsqlite3-sys` (violates "no system C lib"); `limbo` (pure Rust but **not** SQLite-file-format compatible → cannot read a live Crush DB); `sqlite-wasm`/`sqlite3-wasm` (WASM only); re-implementing SQLite in Rust (rejected outright). Trade-off: `cc` needs a C cross-compiler for the 6-target cross build, so `sqlite` is off for `--target` builds and the media fix logs "unavailable in this build" exactly like the Go code logs a failed open. All SQL lives behind a `SessionStore` trait so unit tests use an in-memory fake and no fixture DB is needed. Keep the DSN semantics of `sqliteDSN`: URI-escape `%`, `?`, `#`, then `? _pragma=busy_timeout(N)&_pragma=journal_mode(WAL)`. |
| 10 | zip / tar / gzip | `zip` (default features; deflate via `flate2` **`rust_backend`** = miniz_oxide) + `tar` + `flate2` | Pure Rust. Keep `bzip2`/`zstd`/`lzma` features **off**. Needed by `updater/apply.go` (tar.gz + zip extraction) and `packaging/deb.go`. |
| 11 | crc32 | `crc32fast` | Pure Rust, required by `zip`. |
| 12 | ar / .deb | **hand-written** (port of `deb.go`) | `!<arch>\n` + 60-byte space-padded headers, `` `\n `` magic, even-length padding; `debian-binary` / `control.tar.gz` / `data.tar.gz` members. No crate exists that matches this layout; a port is ~120 lines. |
| 13 | rpm | **delegate to `rpmbuild`** via `std::process::Command` (exactly like `packaging/rpm.go`) | Pure Rust is not required for a build-host tool that is already optional in Go ("rpm skipped: …" is an accepted outcome). A future pure-Rust cpio writer is out of scope for M7. |
| 14 | systemd / launchd / Task Scheduler units | **string templates** (`format!`), ported from `plan_linux.go`, `plan_darwin.go`, `plan_windows.go` and pinned to the fixtures in `omega/deploy/` | Verified by golden tests (§7). No crate. |
| 15 | Process exec / re-exec / elevation | `std::process::Command`; `windows` crate for `ShellExecuteW` (`runas`) | Unix re-exec = `execve` via `nix::unistd::execve` (keeps the PID); Windows = spawn child + `exit(0)` after 250 ms, as `reexec_windows.go` does. |
| 16 | Advisory file locks | Unix: `nix::fcntl::{flock, FlockArg::LockNonblock}` (or `rustix` if available on the target) — `flock(2)` semantics, released on process death. Windows: `windows-sys`/`windows` `LockFileEx`/`UnlockFileEx` with `LOCKFILE_EXCLUSIVE_LOCK|LOCKFILE_FAIL_IMMEDIATLY` on byte 0 | Both are FFI declarations to OS syscalls, no C code compiled. |
| 17 | Regex | `regex` | Needed by `logging` redaction (`secretKeyRe`, `nvapiPrefixRe`, `dsnRe`) and `updater`'s archive-name pattern. Pure Rust. |
| 18 | Semver compare | **hand-written** (port of `updater.CompareVersions`) | The Go implementation is bespoke (prerelease/`v`-prefix rules); a crate would change the answers. |
| 19 | UUID | `uuid` v4 | Job ids. |
| 20 | Postgres | `tokio-postgres` + `deadpool-postgres` | Replaces pgx/pgxpool. Migrations stay as plain `.sql` files (`omega/migrations/001_*.sql`, `002_*.sql`) applied in filename order by a hand-rolled runner, as `database/schema.go` does. No `sqlx` macros (they need a live DB or an offline cache). |
| 21 | S3 / MinIO | hand-rolled SigV4 over `reqwest` + `hmac` + `sha2` + `hex` in `omega-storage` | Avoids `minio-go`'s dependency tree; the Go surface used is small (`Upload/Download/Delete/GetURL/Exists/List`). |
| 22 | Structured logging | `tracing` + `tracing-subscriber` (json) + a custom redaction `Layer` | Replaces `log/slog` incl. `ReplaceAttr`: RFC3339Nano time, short source path, `***REDACTED***` for keys matching `(password|secret|api_key|token|authorization|nvapi)` and for `nvapi-…` / `password=…` inside string values. |
| 23 | Time & timestamps | `time` 0.3 (RFC3339 parse/format) + `tokio::time` | No `chrono`. |
| 24 | Errors | `thiserror` (libs) + `anyhow` (bins) | |
| 25 | Globbing | `glob` | Legacy key-file discovery (`nim*.env`, `tokenharbor*.env`). |
| 26 | URL handling | `url` | `resolveArtifactURL`, `requireHTTPS`, base-URL joins. |
| 27 | MCP protocol | `rmcp` (official Rust MCP SDK) if its API covers stdio + streamable-HTTP + sending middleware; **otherwise hand-rolled JSON-RPC 2.0 over stdio** in `omega-mcp` | The sanitize/cap middleware is a small wrapper either way; a hand-rolled transport is ~200 lines and removes an API-stability risk. Decision gate at M6. |
| 28 | CLI parsing | hand-rolled thin layer in `omega-autosvc/src/cli.rs` (+ `clap` only where it saves real work) | Go parses flags manually (`--provider=x` **and** `--provider x`, unknown-flag silence, exit codes 1/2/3/4/5). Reusing a framework would change error text and exit codes. |
| 29 | Test helpers | `tempfile` | §8. |
| 30 | Random | `rand` 0.9 (`rand_core` for keygen) | |

Explicitly rejected: `openssl-sys`, `native-tls`, `libsqlite3-sys` (linked
against a system library), `zstd-sys`, `bzip2-sys`, `flate2`'s `zlib`/`zlib-ng`
features, `rusqlite` without `bundled`, any crate that shells out to `go`.
---

## 5. Per-crate port notes

Convention: *Go file → Rust module*. Files that are pure unit tests
(`*_test.go`) are translated into `#[cfg(test)] mod tests` in the same module,
and the Go test names become Rust test names so a reviewer can map them 1:1.
"Tricky" is called out per crate; the porting rules that appear repeatedly are
in §6.

### 5.1 Shared primitives

**`omega-version`** ← `internal/version/version.go`
* `version.go` → `src/lib.rs`. `Version/Commit/BuildDate` are Go `ldflags`
  variables; in Rust use `option_env!("OMEGA_VERSION")` with `"devel"` fallback,
  or a `build.rs` that reads `VERSION`/`COMMIT`/`BUILD_DATE` env. Keep
  `String()` = `"{version} ({commit}, {date})"` and `IsRelease()`
  (`!= "devel"`).
* `Platform()` uses `runtime.GOOS-GOARCH`; Rust: `std::env::consts::OS` and
  `ARCH`, mapped to the Go spellings (`GOOS`/`GOARCH`: linux, darwin, windows,
  amd64, arm64). Note `std::env::consts::ARCH` reports `x86_64`/`aarch64` —
  translate explicitly.

**`omega-runtime`** ← `internal/omega/limits.go`
* `ApplyMemoryLimit("512")` → set the allocator's memory limit. `debug.SetMemoryLimit`
  is the Go GC soft limit; the Rust equivalent is an allocator wrapper
  (`#[global_allocator]` over `std::alloc::System`, e.g. a small struct that
  enforces a cap, or the `mimalloc`/`allocator-api2` route). The observable
  contract is only "the daemon stays under the unit's `MemoryMax=512M`"; a
  simple cap + `alloc::handle_alloc_error` is acceptable.
* Keep the default `512` and the "zero/garbage leaves the default" behaviour.

**`omega-fsx`** ← `internal/fsx/fsx.go`, `replace_unix.go`, `replace_windows.go`
* **Unix**: `fs::rename(src, dst)` only — Go's Unix path is literally rename.
* **Windows**: 10 attempts, clear the read-only attribute on
  `ERROR_ACCESS_DENIED`, 20 ms sleep on `ERROR_SHARING_VIOLATION`, then
  `ReplaceFileW` (keeps ACLs), then last-resort `dst → dst.omega-replaced`,
  rename, and restore on failure. Mode of `src` is never changed.
* Golden tests: `replace_over_existing_file`, `replace_keeps_mode`,
  `replace_missing_destination`, plus the Windows-only read-only test.

**`omega-fslock`** ← `internal/fslock/lock.go`, `lock_unix.go`, `lock_windows.go`
* Same as the daemon lock below but a *general* library: `Acquire(path) ->
  Result<Lock, LockError>` with `ErrBusy` ("lock is held by another process"),
  0600 creation, `LOCK_EX|LOCK_NB`. Used by the memory session index.
* Rust trick: hold the `File` **and** the lock inside one struct; `Drop` must
  unlock+close (Go relies on process exit). Because `flock` is per-fd, never
  clone the fd.

**`omega-logging`** ← `internal/logging/logger.go`
* JSON handler to stderr, level from settings, RFC3339Nano time, shortened
  source path (last two segments), secret redaction, `WithRequestID`,
  `WithComponent`, `WithFields`, `RecoverWithStack`, `FromContext/ToContext`,
  `GenerateRequestID` (`req_<unixnano>`).
* Redaction is **behavioural**: the three regexes and the mask text
  (`nvapi-***REDACTED***`, `password=***REDACTED***`) must match, and the
  masked value must be applied to *values* of keys that merely look secret.
  In Rust this is a `tracing_subscriber` `Layer` with a `Visit` impl — note
  that `slog`'s `ReplaceAttr` also fires for the time/level/source keys, so
  keep the same ordering (format → redact).
* `RecoverWithStack` re-panics after logging; in Rust that is
  `std::panic::catch_unwind` + `set_hook` or a `tracing` panic hook. Keep the
  "log then re-panic" contract because `service.go`'s per-provider goroutine
  depends on it.

### 5.2 Settings and configuration

**`omega-settings`** ← `internal/settings/{settings,defaults,load,env,normalize,
validate,overlay,watch,paths,home,redact,zedpath_*,goosepath_*}.go`
This is the single biggest configuration surface (26 KB of structs) and the
one where subtle behaviour matters most:

* `Settings` struct: 18 sections; `Duration` (accepts `"10m"` **or** a bare
  number of seconds) and `Size` (accepts `512M`/`4G` or a plain number) are
  custom `serde` types with `Deserialize`/`Serialize` impls that reproduce the
  Go `UnmarshalJSON`/`MarshalJSON` exactly, including `""`/`null` → zero and
  `"0"` for `Size`.
* **Strict unknown-field rejection** (`DisallowUnknownFields`): use
  `#[serde(deny_unknown_fields)]`, and keep the *deprecated-section stripper*
  (`autoservices.deepai`, `clients.deepai`) because old files must still load.
* **`applyFamilyDefaults`** (defaults anchored by `prefix`, not by array index)
  and **`restoreFamilyIdentity`** in `overlay.go` — both must be ported
  literally; this is the bug class that "sent one family's keys to another
  family's host". Port the manual field-by-field overlay loop rather than
  relying on serde defaults.
* `normalize()` clamps (minima per field), `Validate()` is the aggregated
  validator returning *all* problems, `Redacted()` masks the seven secret
  kinds.
* `Watch.Run` = ticker polling on mtime+size, tolerant of a missing file,
  rejecting invalid edits with a log line. `settings.Path` honours
  `XDG_CONFIG_HOME`; `ResolveHome` = `HOME` → `USERPROFILE` → passwd entry
  (the `passwd` lookup matters: a system unit has no `HOME`).
* Per-client paths (`paths.go`) honour each client's own env override first
  (`CRUSH_GLOBAL_CONFIG`, `CODEX_HOME`, `CLAUDE_CONFIG_DIR`,
  `GOOSE_CONFIG_ROOT`, `APPDATA`, `LOCALAPPDATA`, `USERPROFILE`) then the
  platform default — port as `#[cfg(windows)]` / `#[cfg(unix)]` helpers.

**`omega-config`** ← `internal/config/config.go`
* Env-only fallback config when no settings file exists, plus
  `FromSettings`, `Validate` (first error only, with `ValidationError`
  carrying field/reason/got), `loadNVIDIAKeyPool` (`NVIDIA_API_KEY_1..3` then
  `NVIDIA_API_KEY`), and the duration/int/bool env parsers with defaults.
* `MCP.Enabled` default true, `ToolOutputCap` default 30000.

### 5.3 Server plumbing (api/worker/media-mcp)

**`omega-auth`** ← `internal/auth/auth.go` — in-memory `APIKey` store
(`Key`, `Name`, `Scopes`), `Middleware::RequireAPIKey` (public `/health` only),
**constant-time** key comparison.
**`omega-metrics`** ← `internal/metrics/metrics.go` — counters + duration
histograms, `PrometheusHandler` text exposition (hand-write the ~40 lines of
`text/plain; version=0.0.4` formatting; no crate needed).
**`omega-middleware`** ← `internal/middleware/middleware.go` — `RequestID`,
`Logger`, `RateLimiter` (token-bucket with a stop channel; Rust: a
`tokio::sync::Semaphore`-free mutex-protected bucket inside the handler, no
background task), `Timeout` (Go spawns a goroutine + `done` channel; Rust:
`hyper`'s per-request deadline or `tokio::time::timeout` around the service
future), `CORS` (explicit origins, no wildcard with credentials).
**`omega-health`** ← `internal/health/health.go` — registry of
`async fn -> Dependency`, `/health` JSON, latency measurement.
**`omega-circuit`** ← `internal/circuit/breaker.go` — closed/open/half-open
with failure-ratio and min-requests thresholds.

### 5.4 Persistence and generation (api/worker)

**`omega-database`** ← `internal/database/{pool,schema}.go` — `pgxpool`
wrapper, DSN assembly, `Migrate` (apply `migrations/*.sql` in filename order),
post-migration `required_tables` existence check.
**`omega-storage`** ← `internal/storage/storage.go` — S3 SigV4 client.
**`omega-continuity`** ← `internal/continuity/manager.go` — single-connection
pgx queries; port to `tokio-postgres` row mapping.
**`omega-jobs`** ← `internal/jobs/job.go` — the orchestrator: status machine
(pending→queued→running→completed/failed/cancelled), retry with
exponential backoff, worker fan-out over a bounded queue, in-memory and
DB-backed stores. **Goroutine → tokio tasks**: Go's `queue chan *Job` +
N workers becomes `tokio::sync::mpsc` + `JoinSet` (or N spawned tasks);
`select {}` on ctx.Done becomes `tokio::select!`.
**`omega-quality`**, **`omega-production`** ← rule controller and the
ffmpeg timeline assembler (shells out to `ffmpeg`; `tokio::process::Command`).
**`omega-providers-registry`** ← `internal/providers/registry/{types,loader}.go`
— `configs/models.yaml` model registry, categories/capabilities/access types,
and the `GlobalRegistry` singleton (`OnceLock<Registry>`).
**`omega-providers-adapters`** ← `internal/providers/adapters/interface.go` —
`Provider` trait + `GenerationRequest`/`GenerationResult`; the global
provider-registry map becomes a `&mut` injected map or a `OnceLock<Mutex<…>>`.
**`omega-provider-nvidia`** ← `internal/providers/nvidia/adapter.go` — NVIDIA
NIM adapters per model name/category with retry+timeout.

### 5.5 Memory, MCP, feed

**`omega-memory`** ← `internal/memory/memory.go`
* `.omega/` (0700) with `progress/PROGRESS-<session>.md` append-only ledger,
  stable ids (`D`/`F`/`Q`/`E`/`CP`), redaction, atomic writes, per-session
  locks via `omega-fslock`, checkpoints under `summaries/`, digest builder,
  turn/token/window-% triggers, search across ledger+checkpoints, and the
  "nothing supplied was lost" invariant check.
* Concurrency: `sync.Mutex` → `tokio::sync::Mutex` (or `std::sync::Mutex` held
  across awaits only if never held across one — the Go code is blocking, so a
  `std::sync::Mutex` inside `spawn_blocking`-free short critical sections is
  fine and avoids poisoning; prefer `parking_lot`-free `std::sync::Mutex` +
  `.lock().unwrap()` discipline documented in the module).

**`omega-mcp-feedclient`** ← `internal/mcp/feedclient/model_feed_client.go` —
plain HTTP client (`NewClient(baseURL, agentID)`), 30 s timeout, JSON DTOs.
Note `internal/mcp/model_feed_client.go` is an intentional empty placeholder —
do not port it.

**`omega-mcp`** ← `internal/mcp/{tools,memory_tools,sanitize}.go`
* Tool server: generation tools with the shared
  `validate_generation_input` limits (prompt ≤ 100 000, width/height ≤ 8192,
  duration ≤ 300).
* `sanitize.go` is a **hard requirement**: every outgoing tool result has C0
  control bytes stripped and is capped at `ToolOutputCap` characters (default
  30 000); the structured payload is cleaned first and the JSON text
  re-encoded from it. Port as a middleware over the MCP result.
* Memory tools (`memory_instructions`, `progress_read`, `progress_append`,
  `progress_set_goal`, `context_compact`, `memory_search`, `context_status`)
  registered only when `enabled`.
* Transport decision (§4 row 27) is made here.

**`omega-feed`** ← `internal/feed/{server,keypool,proxy}.go`
* Model-feed HTTP server: agent registration, key/model assignment failover,
  constant-time token auth, `/health`, `/metrics`.
* `KeyPool`: health states (`healthy|degraded|rate_limited|auth_failed|dead`),
  cooldown, max failures, `GetHealthyCount`.
* `ReverseProxy`: per-agent key injection, forwards to the family endpoint.
* `shutdown` goroutine + release-all-agents on shutdown → tokio graceful
  shutdown in `runFeed`.

### 5.6 The bridge (`omega-bridge`)

Go files → modules:

| Go | Rust module | Notes |
|---|---|---|
| `bridge.go` | `src/lib.rs`, `src/server.rs`, `src/rotate.rs`, `src/auth.rs`, `src/openai_chat.rs`, `src/models.rs`, `src/limits.rs`, `src/errors.rs` | server struct, handler mount, rotation, auth, `/v1/models`, `/v1/chat/completions`, `/v1/limits`, `/healthz` |
| `catalog.go` | `src/catalog.rs` | upstream `/v1/models` fetch, free/paid detection, tier eligibility, roster merge, catalog refresher task |
| `responses.go` | `src/responses.rs` | OpenAI Responses surface (incl. the unprefixed `/responses` route) |
| `anthropic.go` | `src/anthropic.rs` | Anthropic Messages surface + SSE translation |
| `gemini.go` | `srcGemini.rs` | `/v1beta/models`, `:generateContent`, `:streamGenerateContent` |
| `warmup.go` | `src/warmup.rs` | parallel per-account connection warmup, `X-Omega-Warmup` |
| `mcp.go` | `src/mcp.rs` | `list_models`, `chat`, `limits_status` + memory tools |

Tricky bits:

* **State access.** `cfg.StateDir` holds `<account>.account.json` and
  `<account>.state.json` written by the daemon; the bridge only *reads* them.
  In Go these reads are `os.ReadFile` + `json.Unmarshal` on every eligibility
  decision (no cache). Keep that (a cache would change observable latency and
  the failure mode when a file is briefly mid-write); guard with a
  `std::sync::RwLock<HashMap<…>>` only if profiling demands it, and never
  cache across a write boundary.
* **Package-level `sync.Map`s become `OnceLock<Mutex<HashMap<…>>>`**:
  `modelCooldowns`, `warmups`, `warmupSpend`. Keys are
  `"<account>|<model>"`.
* **`s.accounts` is `family -> Vec<accountState>`** with
  `usage: AtomicI64` + `cooldownUntil: AtomicI64` (unix nanos). Rust:
  `Arc<AccountState>` with `AtomicI64`/`AtomicU64` and `RwLock` on the
  `accounts` map.
* `forward()` is the heart: see §6.3.
* `Run()` refuses an unauthenticated bridge unless `AllowAnonymous`;
  graceful shutdown is a 10 s `Shutdown` after `ctx.Done()`.
* Streaming responses: Go uses `http.Flusher`; Rust needs a
  `hyper::body::Frame`-based body with explicit flush per SSE chunk.
  Non-streaming upstream calls get a 300 s deadline; streaming calls inherit
  the caller's context (`upstream_context`).
* Body caps: request bodies 32 MiB (`errBodyTooLarge`), 1 MiB drain on close.

### 5.7 The daemon (`omega-autosvc`) — 40 Go files

| Go file | Rust module | Notes |
|---|---|---|
| `cli.go` | `src/cli.rs` | entry, usage, command dispatch, the daemon `select` loop, live reload, `runFeed` |
| `config.go` | `src/config.rs` | `Provider`, `MediaFixConfig`, `Config` (the 60-field runtime config), `DefaultConfig`, `Validate` |
| `env.go` | `src/env.rs` | **§6.1** — the 4-family key resolution |
| `keyfile.go` | `src/keyfile.rs` | legacy `*.env` parsing, permission warning |
| `files.go` | `src/files.rs` | `ensureStateDirs`, `atomicWrite`, `readLimited`, `acquireLockWait`, `releaseAndReacquire` |
| `lock_unix.go`/`lock_windows.go` | `src/lock/{unix,windows}.rs` | **§6.4** |
| `replace_unix.go`/`replace_windows.go` | delegate to `omega-fsx` | |
| `service.go` | `src/service.rs` | `RunCycle` (per-provider tokio tasks + panic isolation), `RunModelListRefresh`, `runProvider`, `RunLimitRecheck`, media slot |
| `probe.go` | `src/probe.rs` | prober: worker pool (chan + WaitGroup → `mpsc` + `JoinSet`), chat/embedding/rerank/genAi probes, limit recording, per-model backoff |
| `plan.go` | `src/plan.rs` | scheduling/backoff math (5 min base, 60 min cap) |
| `tier.go` | `src/tier.rs` | `GET /api/cli/free-tier` probe + `<provider>.account.json` |
| `state.go` | `src/state.rs` | `ProviderState`, allowlist builders, legacy TSV/rc loaders, media support maps, context windows |
| `status.go` | `src/status.rs` | `status.json` writer/pretty-printer |
| `modeltype.go` | `src/modeltype.rs` | chat/embedding/rerank/image/video/audio/3d route classification |
| `clients.go`, `crushrc.go`, `zed.go`, `goose.go`, `claude.go`, `providerjson.go`, `deepai.go` | `src/clients/{codex,crush,zed,goose,claude,hermes,antigravity,pi}.rs` | the client writers (merge-only, backups, idempotent) |
| `bridgeroute.go`, `bridgecmd.go` | `src/bridge.rs`, `src/bridgecmd.rs` | bridge/direct routing decision, family-qualified ids, `startBridge` |
| `agents.go` | `src/agents.rs` | persistent agent roster + one turn |
| `configcmd.go` | `src/configcmd.rs` | `config path/show/init/get/set/unset/validate/reset-defaults` |
| `updatecmd.go` | `src/updatecmd.rs` | `update check/apply/status/keygen` + daemon-side check |
| `register.go` | `src/register.rs` | `register provider("…") key("…")` |
| `recover.go` | `src/recover.rs` | revert managed client configs, MCP off |
| `projectconfig.go`, `projectcli.go` | `src/project.rs` | per-project `.omega/project.json` (0600 + `.bak`) |
| `envrefresh_windows.go` | `src/envrefresh.rs` (`#[cfg(windows)]`) | per-user environment writes |
| `token.go` | `src/token.rs` | prints one credential for a client config |

Tricky bits:

* **The daemon `select` loop** (`cli.go` lines ~490-660) is the trickiest
  control flow in the port: 6 inputs (reload, limit, update, refresh,
  mediaFix, cycle) over `tokio::select!`, with *nil-channel* gating when
  probing is disabled (Rust: `Option<Receiver<T>>` selected via
  `if let Some(rx) = &mut rx`), ticker `Reset` on reload, a per-pass lock
  acquire/release (`daemonPass`), the media fix spawned on its own task with
  the sweep slot, and provider-signature change detection that rewrites every
  client config.
* **Panic isolation** in `RunCycle`: a Go goroutine `recover()` turns a panic
  into a `ProviderReport` error. Rust: `tokio::spawn` + `AssertUnwindSafe`
  + `catch_unwind` per provider, or run each provider in a task whose
  `JoinError` is mapped to the same "internal error: …" report.
* Bounded concurrency: `probeSlots: make(chan struct{}, N)` →
  `tokio::sync::Semaphore`.
* `mediafix.go` (1172 lines) — see §6.5.
* Write-once semantics: the writers back up to `<file>.bak`, refuse to touch a
  non-object section, delete only omega-owned entries, and are idempotent.
  Golden-file tests against the Go output are the only safe way to port these.

### 5.8 Updater, installer, packaging, setup

**`omega-updater`** ← `internal/updater/{manifest,verify,sign,apply,platform,
replace_*,reexec_*}.go`

| Go | Rust | Notes |
|---|---|---|
| `manifest.go` | `src/manifest.rs` | own manifest shape **and** GitHub-API shape; `archivePattern` (`_(linux|darwin|windows)_(amd64|arm64)\.(tar\.gz|zip)$`) → `regex`; `CompareVersions`; `requireHTTPS`; loopback allowance |
| `verify.go` | `src/verify.rs` | fetch + size + sha256 + optional signature |
| `sign.go` | `src/sign.rs` | Ed25519 generate/sign/verify, `keyID` = first 8 bytes of sha256(pub), key normalisation (raw 32 bytes or base64 text, trimmed) |
| `apply.go` | `src/apply.rs` | download → verify → `extractBinary` → temp 0755 → `snapshot` (`.previous`) → `replaceFile` → `restorePrevious` on failure |
| `reexec_unix.go` | `src/reexec.rs` (`#[cfg(unix)]`) | `execve` in place, same PID/argv/env |
| `reexec_windows.go` | `src/reexec.rs` (`#[cfg(windows)]`) | spawn child, sleep 250 ms, `exit(0)` |
| `replace_*.go` | `src/replace.rs` | Windows: rename running image to `.stale`, replace, remove stale |

Tricky: the whole update path is security-critical — *mandatory* checksum when
`require_checksum`, HTTPS-only artifact/signature URLs, `Content-Length` vs
manifest size cross-check, 512 MiB read cap, signature file fetched from the
same directory as the artifact. Port assert-for-assert; do not "improve".

**`omega-installer`** ← `internal/installer/{installer,plan_linux,plan_darwin,
plan_windows,plan_other,elevate_*,privilege_*}.go`
* `Plan` = ordered `Vec<Step>` where `Step` is `WriteFile(path, content, mode)`
  or `Command(argv)`. `Apply(dry_run)` prints `"[dry-run] …"` /
  `"          write …"` / `"          run …"` — **keep that exact text**,
  operators and docs quote it.
* Linux: unit templates with `unitIdentity(userScope, …)` (system scope emits
  `User=/Group=/Environment=HOME=/Environment=XDG_CONFIG_HOME=`; user scope
  emits nothing), `ReadWritePaths`, `ProtectSystem=strict`, **no**
  `ProtectHome=read-only`, `Restart=always`, `RestartSec=5`, `MemoryMax=512M`.
  `invokingUser()` resolves `SUDO_USER` (not `$HOME` under sudo) via passwd.
* macOS: launchd plists with `HOME`, `KeepAlive`, `StartInterval 1800`,
  `xmlEscape`, `launchctl bootstrap/bootout`, `gui/<uid>` domain.
* Windows: `sc.exe create/failure/start`, `schtasks /create /sc minute /mo 30`,
  `reg.exe add` for Add/Remove Programs, `cmd /c copy`, `ShellExecuteW runas`
  elevation, `IsPrivileged()`.
* Other OS: `ErrUnsupported`.

**`omega-packaging`** ← `internal/packaging/{build,deb,rpm,sha256}.go`
* `BuildDeb`: hand-written `ar` + two gzipped tars, control metadata,
  `postinst`/`prerm` that enable/disable units. Preserve the exact member
  order and the `%-16s%-12s%-6s%-6s%-8s%-10s` + `` `\n `` header layout.
* `BuildRpm`: delegate to `rpmbuild`, tolerate its absence ("rpm skipped: …").
* `Build`: per-arch `.deb`/`.rpm` + `omega.rb` Homebrew formula +
  `packages.sha256`. `PackageVersion` strips everything but leading digits and
  dots, falling back to `0.0.0`.
* `FileSHA256`, `FindUnit` (stable order of `.service`/`.timer` files).

**`omega-setup`** ← `internal/setup/setup.go`
* Windows-only installer entry: embedded binaries (Go `//go:embed assets/*`).
  Rust equivalent: `include_bytes!`/`include_dir!`-style build-script embed or
  `include_bytes!` of the four `.exe` files with a sibling-directory fallback
  when the embed is empty. Keep `Binaries` order, `Plan(dir)`, `WriteBinaries`
  (0755, replace-in-place) and `CopyReader` as a test seam.

### 5.9 Binaries

| Crate | Go | Notes |
|---|---|---|
| `omega-cmd-api` | `cmd/api/main.go` | pgx pool + schema + registry + orchestrator + NVIDIA registration + auth middleware; **hard-fails** if the registry cannot load |
| `omega-cmd-worker` | `cmd/worker/main.go` | same wiring, waits for SIGINT/SIGTERM, no HTTP server |
| `omega-cmd-media-mcp` | `cmd/media-mcp/main.go` | MCP over stdio (default) or streamable HTTP on `127.0.0.1:<port>` behind `/mcp` with `requireAPIKey` + `originValidation`; `mcp.enabled=false` → refuse to start; `sanitizeDSNErr`; provider registration with the integrate/genai host switch |
| `omega-cmd-auto-services` | `cmd/auto-services/main.go` | `ApplyMemoryLimit` then `autosvc.Main(os.Args)` |
| `omega-cmd-verify-endpoints` | `cmd/verify-endpoints/main.go` | YAML registry probe: auth preflight on `integrate.api.nvidia.com/v1/models`, per-model probes, envelope classification, NVCF 202 polling with 2 s→30 s backoff, cost-abort threshold, markdown report, exit codes 0/1/2/4/5, `writeBackConfig` re-marshal |
| `omega-cmd-release-manifest` | `cmd/release-manifest/main.go` | builds `latest.json` + per-artifact `.sha256` |
| `omega-cmd-packager` | `cmd/packager/main.go` | parses `name=path@arch` (last `@` only when the suffix is a known arch — the repo path contains `@`), calls `omega-packaging` |
| `omega-cmd-setup` | `cmd/setup/main.go` | elevate → plan → write binaries → apply installer plan |

---

## 6. Behaviour that must be preserved exactly

These five are the acceptance criteria of the respective milestones. Each is
a regression suite in the Rust tree.

### 6.1 The four-provider-family key resolution (`autosvc/env.go` + `settings/defaults.go`)

Families (default, in order): **NVIDIA** (`nvapi-`, integrate host, global
base URL, `wire_api=chat`, legacy glob `nim*.env`), **Token Harbor**
(`thk_`, `free_only`, `tier_url`, `free_suffix`, `has_pricing`,
`free_models_field`, `wire_api=responses`, `bare_first_id`), **100milionseek**
(`hms-`, has_pricing, free_suffix, `wire_api=chat`, `-free` id spelling) and
**Coarena** (`coa_`, `/api/v1` base, paid-only, `models: "all"`).

Rules to reproduce verbatim:

1. Scan `<PREFIX>_AGENT_<n>` for `n = 1..=max_accounts` (default 99); **gaps
   are preserved** in the id (`nvidia1`, `nvidia3`).
2. `providerID`: lowercase prefix; account 1 of a `bare_first_id` family keeps
   the bare id (`tokenharbor`), every other account is suffixed.
3. `normalizeAgentKey`: trim → strip one layer of matching quotes → trim;
   reject empty-after-whitespace (`"is empty (only whitespace)"`), internal
   whitespace, and a missing family `key_prefix`. Returns `("", "")` for a
   truly unset variable (no warning) vs `("", problem)` for a broken one
   (warning).
4. Duplicate keys within a family are skipped with a warning naming the earlier
   variable.
5. `familyBaseURL`: honour `autoservices.base_url` only when the family sets
   `use_global_base_url`.
6. `legacyKeyFileProviders` runs **only for families with no env account**:
   glob `configDir/<legacy_glob>`, derive the account number from the file
   name (`nim.env`→1, `nim2.env`→2), read `firstExportedVarName`, parse with
   `readKeyFile` (quote + trailing-comment handling), skip with a warning on
   any problem.
7. `defaultLookup` precedence: process env (trimmed) → `OMEGA_KEYS_FILE` →
   shell rc (`.zshrc`, `.zshenv`, `.zprofile`, `.bashrc`, `.bash_profile`,
   `.profile`, first assignment wins) — and **only** for names matching
   `<FAMILY>_AGENT_<N>`; every other `OMEGA_*` setting must come from the real
   environment so a personal `~/.zshrc` cannot redirect the daemon.
8. `parseEnvAssignments` never executes anything: it ignores lines with
   backticks or `$(`, unterminated quotes, non-identifier names, empty values;
   it strips `export `/`declare -x `, handles both quote characters and
   trailing ` #`/`\t#` comments.
9. Warnings are collected (never fatal) and surface in the log and in
   `status.json`'s `warnings` array.

### 6.2 Model-id prefixing (`autosvc/bridgeroute.go`, `agents.go`)

* `qualifyModel(family, model)`: `model = trim_prefix(model, "<family>/")`,
  then `if model.is_empty() { "<family>/" } else { format!("{family}/{model}") }`.
  This exists because NVIDIA ids already carry an org segment — a naive prefix
  produced `nvidia/nvidia/...`.
* Family = `lower(trim_suffix(id, trailing_digits))`.
* `bridgeProviderName = "omega"` — one provider entry per bridge-pointed client.
* `bridgeBaseURL`: bind default `127.0.0.1`, port default `8091`, wildcard
  (`0.0.0.0`, `::`, `[::]`) → `127.0.0.1`, always with `/v1`.
* `bridgeModelIDs`: per family, dedup, `sort()`.
* `bridgeTokenReference` = `"${OMEGA_BRIDGE_AUTH_TOKEN:-$(" + <abs exe> + " token --bridge)}"`.
* `bridgeTokenCommand` uses `os.Executable()` when resolvable, else the literal
  `omega-auto-services`.
* Agents: `bareModelID` strips `<account>/` then `<family>/`; a run prefixes
  `agent.Account + "/"` when missing; `agentFamily` = trailing digits trimmed
  (empty when the account has no digits).
* Client config model ids are family-qualified for the bridge and bare for
  direct routing; the Antigravity `modelName` is
  `gemini-api://<base>/models/<family-qualified id>`.

### 6.3 The bridge rotation (`bridge/bridge.go`, `catalog.go`, `warmup.go`)

* **Auth**: `sha256(token)` on both sides, `subtle.ConstantTimeCompare`, over
  every candidate credential (`Authorization: Bearer`, `x-goog-api-key`,
  `x-api-key`, and `?key=` **only** on Gemini paths). An empty
  `AuthToken` is refused at startup unless `AllowAnonymous`. Header set order
  matters: first-source-wins over duplicate credentials.
* **Credential isolation**: `Authorization`, `x-goog-api-key`, `x-api-key`,
  `api-key`, `Host`, `Content-Length` are stripped from client headers before
  the account key is applied. Response headers forwarded back exclude
  `Content-Length`, `Transfer-Encoding`, `Connection`.
* **Eligibility** (`eligible`): skip when `cooldownUntil > now`, when the
  per-(account,model) cooldown is live, and per persisted state: free →
  `FreeExhausted`, `ModelsEnabledKnown && !ModelsEnabled`, or a non-empty
  `free_models` that does not contain the id (`containsModel` also matches
  `<id>:free` and the bare form); paid → `!OnPlan || PlanExhausted`; plus
  account-level and model-level `limit_kind` + `limit_until`.
  `ineligibleReasons` must produce the same human strings
  (`"<id> until 15:04:05 (provider limit)"`, `"<id> for this model until …"`,
  `"<id> free tier exhausted"`, `"<id> not on a plan"`, `"no accounts for this
  family"`, `"no eligible account for <model>"`).
* **Order** (`order`): `round_robin` rotates from a single `rrIndex[""]`;
  `sticky` returns as-is; default `least_used` is a **stable** sort by
  usage count.
* **Rotation** (`forward`): two "busy rounds"; per attempt set
  `Authorization: Bearer <key>`, `Content-Type: application/json`, copy safe
  client headers; on success `markWarm(account, model)`; classification via
  `limitScopeFor` — `limitNone` (2xx) return; `limitModel` (404/410) bench
  **that model on that account only** and keep the provider's own response to
  relay if nothing else can serve it; `limitAccount` (401/403/402/429/5xx and
  transport failures) bench the account and track the widest `Retry-After`.
  Overload (502/503/504) benches for `overloadBench = 15s` capped by
  `Retry-After`; a real limit benches for `Retry-After` or `cfg.Cooldown`.
  When every account is busy-only, wait `min(5s, widest Retry-After)` and
  retry the whole rotation once. Final failure relays the provider's own
  status/body (with the widest `Retry-After` merged in) or returns
  `LimitExhausted{RetryAfter}`.
* **Warmup** (`warmAccounts`): one minimal request per account **in parallel**
  for every account that can serve the model, on its own budget
  (`context.WithoutCancel` + `warmupWait`/`warmupBudget`) so a cancelled turn
  cannot kill it; a real turn marks the account warm so the warmup is paid once
  per model; a family with no warmup route is marked unwarmable; the warmup
  request carries `X-Omega-Warmup`.
* **Catalog**: free detection = `:free` or `-free` id suffix **or** every price
  in the pricing block zero (prices may be numbers or quoted strings; an
  unparseable price is "unknown", **not** zero); a model with a non-chat
  `endpoint` is excluded; ids colliding across accounts collapse (first
  family wins); a failed per-account fetch keeps that account's previously
  served models; the roster ages entries out after 24 h; the refresher runs
  every minute in a spawned task and fetches all accounts in parallel.
* **Caps/limits surfaces**: `context_window` **and** `context_length`, plus
  `max_output_tokens`, borrowing the daemon's probe caps when the provider's
  catalog omits them.

### 6.4 The daemon lock semantics (`autosvc/lock_*.go`, `files.go`, `cli.go`)

* `acquireLock` = `flock(LOCK_EX|LOCK_NB)` on a 0600 file; busy →
  `ErrLockBusy` with the exact message **"another cycle is already running"**.
  On Windows, `LockFileEx` on byte 0 with `LOCKFILE_FAIL_IMMEDIATELY`, and
  `ERROR_LOCK_VIOLATION` maps to the same error.
* The lock is *advisory and crash-safe*: the kernel drops it when the process
  dies, so a killed cycle can never wedge the daemon.
* `acquireLockWait` retries every **250 ms** until a deadline: `once` mode
  waits **5 minutes**, every daemon pass and the media fix wait **30 s**.
* **`releaseAndReacquire`** must store the new lock back into the caller's
  variable (Go's `Unlock` closes the old file object, so a dropped
  replacement is collected and the daemon runs unlocked — the bug the tests
  pin). In Rust this is a `&mut Option<Lock>`; never return a lock the caller
  discards.
* Sweep ownership: `AcquireMediaFix`/`ReleaseMediaFix` guard the media-fix
  slot; only the owner touches the daemon lock. A pass that waited for a
  previous sweep must **not** unlock a lock it never held.
* The running daemon deliberately does **not** hold the lock while idle so the
  periodic `once` sync can take it; each pass acquires, writes, releases.
* `atomicWrite`: temp file in the same directory, `chmod(perm)`, write, `fsync`,
  close, `fsx.Replace`, clear the temp name, then `fsync` the directory.

### 6.5 Media fix over SQLite (`autosvc/mediafix.go`)

* DSN: URI-escape `%`→`%25`, `?`→`%3F`, `#`→`%23`, then
  `file:<escaped>?_pragma=busy_timeout(<ms>)&_pragma=journal_mode(WAL)`.
* Candidate predicate is the literal 12-clause `mediaCandidatePredicate`
  (both `"MIMEType":"image/"` and `"data":"iVBOR…"` spellings); the control
  predicate is `parts LIKE '%\u00%' OR parts LIKE '%'||char(127)||'%' OR
  parts LIKE '%'||char(27)||'%'`.
* `planSessionImages` streams one row at a time (bounded by largest message,
  not session size); `applySessionPlan` blanks everything except the newest
  `keep` blobs and uses a **compare-and-swap UPDATE**
  (`WHERE id = ? AND parts = ?`) so a live session is never reverted; a
  message that changed underneath is skipped for the next sweep; afterwards
  `countMediaBlobs` verifies the strip landed (error if more than 1 remains).
* The control sweep streams with a per-sweep row cap
  (`max_control_rows_per_sweep`, default 2000), writes the batch in **one
  transaction**, and drains the backlog over successive sweeps because a
  cleaned row stops matching the predicate.
* Discovery: well-known locations checked directly, home walk budgeted at
  **10 s** and rotating across top-level entries, `skipDirs`, results merged
  and remembered across sweeps; databases larger than `max_db_bytes`
  (256 MiB) are skipped with a warning.
* `sessionScans` cache (20 000 entries, evict 2 500 at a time) keyed by
  `dbPath + "\0" + sessionID` holding `COUNT(*)`/`MAX(rowid)` so an unchanged
  session is not re-scanned.
* Also port `trimSessionToSize` (oldest-first batching) and
  `FixSessionByID`.

---

## 7. Test strategy

Four layers, all runnable with `cargo` alone (`cargo test --workspace`), no
Go, no network, no systemd.

**Layer 1 — unit tests per crate (`cargo test -p <crate>`).**
Every Go `*_test.go` becomes a `#[cfg(test)]` module in the module it tests,
with the same test names and the same assertions. Crates whose Go tests use
`t.TempDir()` use the `tempfile` crate; crates whose Go tests use an
`httptest` server use a `tokio::test` with `hyper` on `127.0.0.1:0` and the
real client — no mocking of the transport.

**Layer 2 — golden/parity tests for the writers and templates.**
`omega-autosvc` client writers, `omega-installer` unit/plist/schtasks
templates, `omega-packaging` control metadata and `omega-bridge` wire shapes
are asserted against **golden files generated by the Go implementation** at
M0 (see below). This is what makes "behaviour preserved exactly" checkable
without reading the code.

**Layer 3 — raw integration tests (`rust/crates/*/tests/*.rs`).**
Each binary crate gets a `tests/` directory that:

* builds the binary once with `cargo build --workspace` (or
  `env!("CARGO_BIN_EXE_<name>")`, available since Rust 1.43),
* spawns it as a child process with `tokio::process::Command`,
* sets `HOME=<tempdir>`, `XDG_CONFIG_HOME=<tempdir>/.config`,
  `XDG_STATE_HOME=<tempdir>/.state`, `OMEGA_KEYS_FILE`, `OMEGA_PROBING_ENABLED`
  so every run is hermetic and never touches the operator's real
  `~/.config/omega/settings.json` or `~/.zshrc`,
* asserts on stdout/exit codes (the Go code's exit codes are part of the
  contract: 0/1/2/3/4/5),
* kills the child with `SIGKILL` and re-checks state to prove lock
  crash-safety.

**Layer 4 — bridge-on-loopback integration tests.**
A `tests/bridge_e2e.rs` that spawns `omega-auto-services bridge run` with a
stub upstream (`hyper` fixture server on `127.0.0.1:0` that answers
`/v1/models`, `/v1/chat/completions`, Gemini and Anthropic shapes with
programmable status codes) and then:

* drives `GET /healthz`, `/v1/models`, `/v1/chat/completions`,
  `/v1/responses`, `/v1/messages`, `/v1beta/models/...`, `/v1/limits`,
* checks the 401 bodies differ per surface (`{"error":"unauthorized"}` vs the
  Responses envelope),
* exercises the rotation: two accounts, first answers 429 → second serves;
  both answer 503 → the provider's own status is relayed with the widest
  `Retry-After`; 404 benches only that model on that account,
* verifies no client credential is forwarded upstream (the stub asserts the
  absence of `Authorization`/`x-api-key` from the client and the presence of
  the account key),
* verifies `X-Omega-Warmup` appears on warmup requests and not on real turns.

**Layer 5 — conformance harness** (port of `omega/tests/clientconf/`):
vendored client config files (Crush `schema.json`, Codex
`config.schema.json`, goose's declarative provider sources, the Gemini CLI
settings schema) plus a `tests/clientconf/` tree in the Rust workspace. The
generated Crush rc is parsed by a tiny in-Rust *bash-subset* evaluator for the
managed block; where the Go harness used the real `crush`/`goose` binaries the
Rust harness shells out to them too when they are on `PATH` (test marked
`#[ignore]` otherwise, exactly like the Go gating).

**Systemd-less/daemon-less unit tests.** No test starts `systemd`, `launchd`
or `sc.exe`. `omega-installer` tests build the plan and assert the *string
content* of the generated units against golden files, and run `Apply(true)`
(dry-run) asserting its printed output. `omega-updater` tests run against a
local HTTP server (`hyper` on loopback) serving a real tar.gz/zip with a
correct sha256 and a real Ed25519 signature, plus negative cases (wrong key,
truncated body, `Content-Length` mismatch, `http://` URL rejection).
`omega-autosvc` media-fix tests create a real SQLite DB with `rusqlite`
(dev-dependency, `bundled` always available for tests) and assert the CAS
behaviour, the row cap, and the streaming property.

**Cross-compilation gate** (new, no Go equivalent): a CI job that runs
`cargo build --target x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu
x86_64-pc-windows-msvc x86_64-apple-darwin aarch64-apple-darwin
aarch64-pc-windows-msvc` with `--no-default-features` (i.e. `sqlite` off),
proving no C toolchain is needed for cross builds.

**Lint/format gates:** `cargo fmt --check`, `cargo clippy --workspace
--all-targets -- -D warnings`, on both `+1.88` and stable.

---

## 8. Milestones M1..M8

Each milestone ends with `cargo build --workspace && cargo test --workspace &&
cargo clippy --workspace --all-targets -- -D warnings && cargo fmt --check`
green, and only the crates named in that milestone contain port logic.

| # | Milestone | Crates | Acceptance criteria |
|---|---|---|---|
| **M0** | Skeleton + parity capture *(done as part of this plan, no logic)* | all | Workspace compiles with no dependencies; `cargo tree` is empty; a Go-side script emits golden files for every writer/template so M4-M7 have a target. |
| **M1** | Core primitives | `omega-version`, `omega-runtime`, `omega-fsx`, `omega-fslock`, `omega-logging` | `fsx::replace` unit tests pass on Unix (existing, over-existing, keeps-mode, missing-destination). `fslock::acquire` proves: a second acquire in the same process/library fails with `Busy`; lock is released on process kill (integration test with a child process). `version` round-trips ldflags values. Logger emits JSON with redacted `nvapi-…` and `password=…` and a RFC3339Nano time. |
| **M2** | Settings system | `omega-settings`, `omega-config` | `Defaults()` output is byte-identical (modulo key order) to Go's `config init` for the same home; strict unknown-field rejection; deprecated `deepai` sections stripped; prefix-anchored family defaults survive a reordered/partial family array; `Duration`/`Size` accept both spellings; env overrides win over file; `normalize` clamps; `Validate` reports every error; `Save`/`WriteOverlay` are atomic and 0600; `Watcher` reloads on mtime+size change and rejects invalid edits without crashing. `omega-config::Load` prefers the settings file when present. |
| **M3** | Daemon skeleton: locks, files, key resolution, CLI frame | `omega-autosvc` (env, keyfile, files, lock, config, status, cli, token, configcmd) | The 4-family resolution rules of §6.1 all pass (gaps, bare-first-id, warnings, duplicates, legacy globs, shell-rc parsing, credential-only gating). `acquireLockWait`/`releaseAndReacquire` pass the crash-safety tests of §6.4 (including "the reacquired lock is stored"). `atomicWrite` leaves no temp files and fsyncs. CLI exit codes 0/1/2 match Go for `config`, `status`, `version`, `token`. |
| **M4** | Prober, cycle, state, tier, allowlist | `omega-autosvc` (probe, plan, tier, state, service, modeltype), `omega-providers-*` | A full `once` cycle against a stub provider produces the same `status.json` and the same `-models.rc` allowlist bytes as Go for the same fixture (golden). Limit recording (429/402/503 + `Retry-After`), per-model backoff, overload cooldown, deferred-vs-failed accounting, tier JSON shape. `mediaCheck` gating and the "no verdict → re-probe" rule. |
| **M5** | Client writers, project configs, register/recover | `omega-autosvc` (clients, crushrc, zed, goose, claude, providerjson, deepai, bridge route, project*, register, recover) | Each writer's output matches the Go golden byte-for-byte; merge-only semantics (foreign keys survive, non-object sections untouched, only omega-owned entries deleted), `.bak` backups, idempotency on a second run, and the fallback-to-direct path when the bridge credential is missing. `bridgeModelIDs`/`qualifyModel` match §6.2. |
| **M6** | Bridge + memory + MCP | `omega-bridge`, `omega-memory`, `omega-mcp`, `omega-mcp-feedclient`, `omega-cmd-auto-services` (bridge subcommands) | Layer-4 loopback tests pass: all seven surfaces, per-surface 401 bodies, the full rotation matrix of §6.3, credential isolation, warmup marking, catalog free/paid detection, 24 h roster aging, and the `unknown model` message with close matches. `bridge mcp` serves `list_models`/`chat`/`limits_status` over stdio and refuses to start when `mcp.enabled=false`. All `internal/memory` tests (ids, redaction, atomicity, loss invariant, search-after-compaction, concurrent appends) pass under `cargo test`. |
| **M7** | Self-update, installer, packaging | `omega-updater`, `omega-installer`, `omega-packaging`, `omega-setup`, `omega-cmd-release-manifest`, `omega-cmd-packager`, `omega-cmd-setup` | E2E update from a local release server: manifest fetch, checksum + Ed25519 verify (incl. wrong-key and truncation), extraction of `.tar.gz`/`.zip`, `.previous` snapshot, atomic replace, restore on failure, in-place re-exec keeping the PID. `.deb` opens with `ar`/`dpkg-deb` and its members match Go's byte layout; `rpmbuild` delegation degrades gracefully when absent; Homebrew formula matches. Generated systemd/launchd/schtasks units match the Go golden **and** the files in `omega/deploy/`, with no `ProtectHome=read-only`. Windows-only paths compile under `--target x86_64-pc-windows-msvc`. |
| **M8** | Remaining binaries + production surfaces | `omega-database`, `omega-storage`, `omega-jobs`, `omega-auth`, `omega-metrics`, `omega-middleware`, `omega-health`, `omega-circuit`, `omega-continuity`, `omega-quality`, `omega-production`, `omega-feed`, `omega-cmd-api`, `omega-cmd-worker`, `omega-cmd-media-mcp`, `omega-cmd-verify-endpoints` | `media-mcp` refuses to start when `mcp.enabled=false` and serves stdio or HTTP; every tool result is sanitised and capped. `api`/`worker` wire the pool, migrations, registry, orchestrator and NVIDIA providers, with the same warnings-not-fatal database behaviour. `verify-endpoints` reproduces the verdicts and exit codes 0/1/2/4/5 against a stub NVIDIA. Cross-compile gate for all 6 targets passes with `--no-default-features`. Docs updated: `docs/` gets a `RUST-*` set mirroring `docs/user/01..09`. |

Rough sizing: M1-M3 ≈ 2 500 lines of Rust; M4-M5 ≈ 4 000; M6 ≈ 5 000
(the bridge alone is ~4 000 Go lines); M7 ≈ 2 000; M8 ≈ 4 000.

---

## 9. Risks and open questions

1. **`rusqlite`/`bundled` and cross-compilation** — the only place a C file is
   compiled. Mitigation: feature-gate it (§4 row 9) and prove M8's cross gate
   with it off. If the media fix must cross-compile too, the fallback is
   shipping a prebuilt `libsqlite3.a` per target as a build-script download
   (still no C *compilation* on the build host).
2. **`rmcp` API stability** — decided at M6 with a hand-rolled JSON-RPC
   fallback that has no dependency risk.
3. **Go `encoding/json` vs `serde_json`** differences — Go decodes numbers as
   `float64` when the target is `any`, accepts duplicate keys (last wins) and
   is case-insensitive for field matching; `serde_json` is stricter and
   case-sensitive. The settings loader and every provider catalog decoder must
   use explicit structs with the Go field names (and `#[serde(alias)]` where a
   provider spells a key two ways) to avoid silently dropping a field.
4. **String/byte duality** — Go's `[]byte`/`string` conversions appear
   everywhere (base64 payloads, hashing, sqlite text). Rust must pick `String`
   or `Vec<u8>` per function and convert at the edges; the media fix and the
   bridge hot paths are the places where a wrong choice costs performance.
5. **`sync.Map` and package globals** — the Go code relies on process-global
   state (`metrics.Global`, `registry.GlobalRegistry`, the cooldown maps).
   Tests in Rust must be able to isolate it; prefer injection and use
   `OnceLock` only where the Go behaviour genuinely is global.
6. **`go test -race`** has no direct cargo equivalent. `cargo test` catches
   logic races only via tests; add `--features tokio/taskdump` in CI and run
   the concurrent tests (memory appends, catalog refresh, rotation) under
   `LOOM`-style stress or with many iterations.

## 10. What this plan deliberately leaves alone

* No port logic in the skeleton: every `lib.rs`/`main.rs` is a doc comment
  plus a placeholder function so the workspace compiles standalone.
* No `Cargo.lock` is committed by hand; it is generated on the first build
  that actually has dependencies (M1's `tempfile`/`tracing` additions).
* `omega/` (the Go tree) is untouched and remains the reference until M8's
  parity tests pass.

## 11. Skeleton status (historical, 2026-12-10 — largely superseded)

This section originally documented the skeleton workspace (a doc comment +
`placeholder()` per crate, zero dependencies). That skeleton is long gone:
the workspace is now **39 crates — 31 libraries mirroring `omega/internal/*`
and 8 binaries mirroring `omega/cmd/*`** — and most of the crates carry real
port logic, several carry tests, and a handful declare third-party
dependencies (§12 deviations).

Kept only as a record of the state this plan was written against. The
current truth is §12; if this section and §12 disagree, §12 wins.

## 12. Port status (updated 2026-12-10, ~20:15 WAT)

**The workspace does not compile right now.** `cargo build --workspace --offline`
fails in `omega-production` (lib: `run_capture`/`SLEEP_PROBE_ARG` call-shape
drift), `omega-updater` (lib: unwired `crate::http` / `crate::zip` /
`artifact_signature_name` / `replace_file` / `omega_fsx` imports),
`omega-bridge` (lib: `responses_error` and `handle_responses`/
`handle_gemini_*` are referenced but not yet defined), `omega-installer` (lib:
`darwin_*`/`windows_*` plan functions are referenced but not yet defined — only
the linux plan exists), `omega-autosvc` (35+ lib errors mid-rewrite) and
`omega-providers-adapters` (`serde_json` declared with `default-features = false`
and no `std`/`alloc`, so it cannot compile). `omega-cmd-setup` and
`omega-cmd-api` inherit these failures. `omega-config`, `omega-auth` and
`omega-settings` are green again as of this update. The tree is being actively
rewritten — treat every number below as a snapshot, not a steady state, and
re-run before relying on it.

### Milestone states

| Milestone | Crates | State |
|---|---|---|
| M1 primitives (version, logging, fsx, fslock, settings, config, runtime) | omega-version, omega-logging, omega-fsx, omega-fslock, omega-settings, omega-config, omega-runtime | **Ported and green.** At the last clean snapshot the crates passed ~66 tests together (logging 19, settings 28, fslock 11, config 3, runtime 5, fsx 5, version 3): the slog-JSON shape with RFC3339Nano and redaction, the settings paths/home resolution (HOME then the account database), the duration parsing, the overlay used by `config set/unset`, the environment overrides, the validation, the watcher (content hash for same-size edits, per-test directories), the flock contract with the process-kill test. `omega-settings` (28 tests) and `omega-runtime` (5 tests) are green as of this update. |
| M2 signing & packaging (updater sign/verify/manifest/apply, packaging, packager, release-manifest) | omega-updater, omega-packaging, omega-cmd-packager, omega-cmd-release-manifest | **Partially green.** `omega-packaging` is green (13 tests): the deb structure, the rpm spec/invocation, the checksum manifest, PackageVersion, the formula and unit-name derivation with the CLI (`omega-cmd-packager`, 0 tests). `omega-cmd-release-manifest` is green (4 tests). `omega-updater` is **not green**: `sign.rs` compiles clean (the known-answer fix landed), but `apply.rs`/`manifest.rs`/`verify.rs` carry in-flight errors and the `http`/`zip` modules are unwired; `apply`'s HTTP download/extraction is unfinished. |
| M3+ (bridge, autosvc, providers, MCP, memory, feed, binaries, cross gate) | the remaining crates | **Not started, with significant in-flight progress.** Already ported with passing tests (last clean snapshot): omega-auth (27), omega-middleware (12), omega-circuit (7), omega-health (7), omega-jobs (8), omega-mcp (26), omega-continuity (5), omega-database (14), omega-quality (14), omega-setup (3), omega-storage (2), omega-production (7 — mid-edit now), omega-bridge (30 — mid-edit), omega-installer (9 — mid-edit), omega-bridge (30). Not started / skeleton: omega-memory, omega-metrics (has code, 0 tests), omega-feed, omega-mcp-feedclient, omega-providers-registry, omega-provider-nvidia, omega-providers-adapters (deterministic fail: `serde_json` declared with `default-features = false` and no `std`/`alloc`, so it cannot compile), omega-autosvc (mid-edit), omega-cmd-api, omega-cmd-auto-services, omega-cmd-verify-endpoints (stubs / minimal implementations). The bridge design decision (std-only hand-rolled HTTP, no hyper/tokio) was made at M6 time and is what the crates actually do. |

### The std-only rule and the deviations (unchanged reasons, kept verbatim)

Two deviations from the std-only rule, both because a hand-written
implementation failed its known-answer test:

- **Ed25519** was written from RFC 8032 first. It did not verify a signature
  the shipped Go binary produced (the 51-bit limb packing read 6-byte limbs,
  the subtraction ran off the end of the array, and the multiply's borrow
  handling was guesswork). It is now `ed25519-dalek` (features `std` only,
  no `rand_core`), pure Rust with no C, and the known-answer test against the
  Go implementation's real signature is permanent.
- **SHA-256** had the same story: infinite loop on an empty input and a wrong
  multi-block digest. It is now the `sha2` crate (`sha2 = "0.10"`,
  `default-features = false`, `features = ["std"]`) with the streaming call
  shape preserved.

Beyond those two (all documented in the crates' lib.rs):

- `omega-updater` no longer uses the planned `reqwest`/`zip`+`tar` for downloads:
  it now declares `ureq` (synchronous, rustls/aws-lc-rs — a C-backed
  dependency the plan dismissed), `flate2` (miniz_oxide) and `tar`, plus
  `serde_json`; its `http`/`zip` modules are in flight and unwired. The
  `zip` crate itself is not yet used — the Windows archive path is unfinished.
- `omega-database` is **not** a rusqlite port: it is std-only, with
  hand-written SQLite file-format code (varints, headers, b-tree pages,
  records) and a query layer for the shapes the media fixer actually runs.
  PostgreSQL/pgx and the `sqlite`-feature gating in §4 row 9 were abandoned.
- `omega-logging` is **not** a tracing/tracing-subscriber port: it is a
  std-only hand-written JSON handler (RFC3339Nano, short source path, the
  three redaction regexes, `***REDACTED***`). The planned `tracing` crate
  was not adopted.
- `omega-bridge` is **not** a hyper/tokio port: it is a std-only, hand-rolled
  HTTP/1.1 server with the rotation/catalog/warmup logic — no `hyper`, no
  `tokio`, no `reqwest`.
- `omega-storage` is a **LocalStorage** (filesystem) port, not the planned
  hand-rolled SigV4/S3 client; the `Storage` trait is the seam for the S3
  backend later.
- `omega-packaging` hand-writes CRC32 (IEEE poly), tar, ar, gzip (stored
  DEFLATE blocks) and digests for the checksums via `sha2` — not
  `crc32fast`/`flate2`/`zip`.
- `omega-mcp` hand-rolled JSON-RPC, not `rmcp` (the plan's fallback, taken).
- `omega-runtime` and `omega-fsx`/`omega-fslock` are std-only by design.
- `omega-auth` bundles, in addition to the key store and middleware, the
  SHA-256 digest/constant-time-compare/credentials from `internal/bridge/bridge.go`
  and a port of `internal/autosvc/env.go` (per-family key resolution) in its
  `env` module; no `middleware` module or `RequireAPIKey`/`RequireScope`
  handlers exist yet — those land with the server plumbing milestone.

### What was verified green at the last clean snapshot (~19:00 WAT 2026-12-10)

Per-crate `cargo test -p <crate> --offline` results (total ~250 passing):

| Crate | Tests | Crate | Tests |
|---|---|---|---|
| omega-auth | 27 | omega-jobs | 8 |
| omega-bridge | 30 | omega-logging | 19 |
| omega-circuit | 7 | omega-mcp | 26 |
| omega-cmd-media-mcp | 1 | omega-middleware | 12 |
| omega-config | 3 | omega-packaging | 13 |
| omega-continuity | 5 | omega-quality | 14 |
| omega-database | 14 | omega-runtime | 5 |
| omega-fslock | 11 | omega-settings | 26 |
| omega-fsx | 4 | omega-setup | 3 |
| omega-health | 7 | omega-storage | 2 |
| omega-installer | 9 | omega-version | 3 |
| omega-cmd-release-manifest | 4 | omega-production | 7 |

Crates with 0 tests: omega-feed, omega-mcp-feedclient, omega-memory,
omega-metrics, omega-provider-nvidia, omega-providers-registry,
omega-cmd-api, omega-cmd-auto-services, omega-cmd-packager,
omega-cmd-setup, omega-cmd-verify-endpoints, omega-cmd-worker.

**Not green / failing at snapshot time:** `omega-production` (2 lib errors),
`omega-updater` (9 lib errors — unwired `http`/`zip`/`replace` modules plus
`omega_fsx` import and a `&PathBuf`-vs-`&str` mismatch in `apply.rs`),
`omega-providers-adapters` (`serde_json` cannot compile — no `std`/`alloc`
feature), `omega-autosvc` (35+ lib errors mid-rewrite), plus `omega-settings`,
`omega-bridge`, `omega-installer`, `omega-cmd-setup`, `omega-auth` and
`omega-config` which carry transient mid-edit errors.

`cargo fmt --check` is **not** clean (the working tree carries formatting
drift), and `cargo clippy --workspace --all-targets -- -D warnings` is not
clean: live `omega-packaging` (9), `omega-jobs` (6) and `omega-providers-adapters`
(1) warnings remain, plus a `dead_code`/`unused_mut`/`unused import` trail in
several crates — so the previous "fmt and clippy clean" claim is false.

Next steps before the workspace can be called green: finish the in-flight
`omega-updater`/`omega-autosvc`/`omega-settings`/`omega-bridge`/`omega-installer`
rewrites (including wiring `http`/`zip`/`replace` and adding the missing
`omega_fsx` dependency), fix `omega-providers-adapters`' serde_json features,
then re-run the build/tests and update this table.
