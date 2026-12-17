# Omega Agent Studio — Go → pure-Rust port plan

Status: **port landed; gates green as of the last recorded verification**
(§12 and the 2026-12-12 rework section; `rust/verify-port.sh` is the gate that
proves it on any given host — re-run it rather than trusting this line). The
`rust/` workspace holds 40 crates with real port logic in all of them; the
former stubs are closed (§12 "Stubs: none remaining"). See §11 (history) and
§12 (current, measured state).

The requirement documents are the source of truth for the port:
`rust/BRIDGE-CONTRACT.md`, `rust/INSTALLER-CONTRACT.md`,
`rust/PACKAGING-CONTRACT.md`, `PROMPT-INSTRUCTION-MATRIX.md` and the AGENTS.md
rules. **The Go tree in `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/omega`
(module `omega`, go 1.27.3, 33 132 lines of non-test Go across 30 internal
packages and 8 commands, measured 2026-12-16) is frozen and is NOT the
reference**: it carries implementations the operator recorded as wrong
(AGENTS.md rule 33), so comparisons against it are divergence reports to be
explained, not parity gates. `omega/docs/IMPLEMENTATION-LOG.md` (21 phases)
records the decisions the Go build made; where a decision conflicts with a
contract document or a rule, the contract and the rules win and the conflict
is recorded.

---

## 1. Goals and hard constraints

1. **Pure Rust only.** No C source compiled, no CGO, no `openssl-sys`,
   no `libsqlite3-sys` linked against a system SQLite. Every dependency must
   be pure Rust (see §3). The single tolerated exception is optional and
   feature-gated (§3, row 9).
2. **Contract behaviour, not byte-parity with Go.** (Corrected 2026-12-16 by
   the doc-truth audit; this row originally said "Behaviour parity, not
   improvement" and made Go's implementation the acceptance criterion.) The
   acceptance criteria are the contract documents (`rust/BRIDGE-CONTRACT.md`,
   `rust/INSTALLER-CONTRACT.md`, `rust/PACKAGING-CONTRACT.md`) and the
   AGENTS.md rules. The Go implementation encodes many hard-won behaviours
   (4-provider-family key resolution, family-qualified model ids, bridge
   rotation, daemon lock semantics, atomic install) and those are reproduced —
   but Go is not the reference: it carries implementations the operator
   recorded as wrong (rule 33), so every Go↔Rust difference is a divergence
   report that must be explained, never a pass/fail gate.
3. **One Rust crate per Go internal package**, plus one crate per Go
   `cmd/`. Same boundaries, same file→module mapping, so a Go file is ported
   into exactly one Rust module and nothing is reorganised during the port.
4. **Cross-compilation must stay free of toolchains.** The Go `Makefile`
   cross-builds 6 OS/arch pairs with CGO off; the Rust port must build all 6
   with `cargo build --target <triple>` and no C cross-compiler. Anything that
   breaks this goes behind a cargo feature that defaults on for host builds
   and off for cross builds.
5. **The Go code stays untouched while porting — it is not authoritative.**
   (Corrected 2026-12-16; this row originally said "The Go code stays
   authoritative until the Rust code passes parity tests.") No deletions, no
   rewrites of `omega/` while porting. The authority is the contract
   documents and the AGENTS.md rules; the 2026-12-12 rework section below
   records the operator's ruling that ended Go-as-reference.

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
  Cargo.toml                 # [workspace] + [workspace.package]; the 40 members (31 libraries + 9 binaries)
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
    omega-agent-studio/      # internal/autosvc          (the 68-file daemon: 36 non-test Go files, measured 2026-12-16)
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
    omega-cmd-updater/             # cmd/auto-services `update` command group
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
  `omega-agent-studio/src/lock/unix.rs` + `lock/windows.rs` behind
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
| 28 | CLI parsing | hand-rolled thin layer in `omega-agent-studio/src/cli.rs` (+ `clap` only where it saves real work) | Go parses flags manually (`--provider=x` **and** `--provider x`, unknown-flag silence, exit codes 1/2/3/4/5). Reusing a framework would change error text and exit codes. |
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
| `bridge.go` | `src/lib.rs`, `src/server.rs`, `src/rotate.rs`, `src/auth.rs`, `src/openai_chat.rs`, `src/models.rs`, `src/limits.rs`, `src/errors.rs` | server struct, handler mount, rotation, auth, `/v1/models`, `/v1/chat/completions`, `/v1/limits`, `/healthz`. *(2026-12-16 audit note: the `/v1/limits` HTTP surface was removed from the Go bridge in commit d746a77 and never ported — the Rust bridge has no `limits.rs`; limits reach clients through the `bridge limits` CLI and `status.json`.)* |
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

### 5.7 The daemon (`omega-agent-studio`) — 36 non-test Go files (68 with tests; measured 2026-12-16)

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
`omega-agent-studio` client writers, `omega-installer` unit/plist/schtasks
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
  `/v1/responses`, `/v1/messages`, `/v1beta/models/...` *(the `/v1/limits`
  drive-list entry this row originally carried names a surface that no longer
  exists in either tree — removed from the Go bridge in d746a77, never ported)*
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
`omega-agent-studio` media-fix tests create a real SQLite DB with `rusqlite`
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
| **M3** | Daemon skeleton: locks, files, key resolution, CLI frame | `omega-agent-studio` (env, keyfile, files, lock, config, status, cli, token, configcmd) | The 4-family resolution rules of §6.1 all pass (gaps, bare-first-id, warnings, duplicates, legacy globs, shell-rc parsing, credential-only gating). `acquireLockWait`/`releaseAndReacquire` pass the crash-safety tests of §6.4 (including "the reacquired lock is stored"). `atomicWrite` leaves no temp files and fsyncs. CLI exit codes 0/1/2 match Go for `config`, `status`, `version`, `token`. |
| **M4** | Prober, cycle, state, tier, allowlist | `omega-agent-studio` (probe, plan, tier, state, service, modeltype), `omega-providers-*` | A full `once` cycle against a stub provider produces the same `status.json` and the same `-models.rc` allowlist bytes as Go for the same fixture (golden). Limit recording (429/402/503 + `Retry-After`), per-model backoff, overload cooldown, deferred-vs-failed accounting, tier JSON shape. `mediaCheck` gating and the "no verdict → re-probe" rule. |
| **M5** | Client writers, project configs, register/recover | `omega-agent-studio` (clients, crushrc, zed, goose, claude, providerjson, deepai, bridge route, project*, register, recover) | Each writer's output matches the Go golden byte-for-byte; merge-only semantics (foreign keys survive, non-object sections untouched, only omega-owned entries deleted), `.bak` backups, idempotency on a second run, and the fallback-to-direct path when the bridge credential is missing. `bridgeModelIDs`/`qualifyModel` match §6.2. |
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
* `omega/` (the Go tree) is untouched. It was planned as the reference until
  M8's parity tests; the 2026-12-12 rework section below records the operator's
  ruling that ended that: the Go tree is frozen history and a divergence
  report, never the acceptance criterion.

## 11. Skeleton status (historical, 2026-12-10 — largely superseded)

This section originally documented the skeleton workspace (a doc comment +
`placeholder()` per crate, zero dependencies). That skeleton is long gone:
the workspace is now **40 crates — 31 libraries mirroring `omega/internal/*`
and 9 binaries mirroring `omega/cmd/*`** — and most of the crates carry real
port logic, several carry tests, and a handful declare third-party
dependencies (§12 deviations and the §12 dependency audit). Five crates still
carry a `placeholder()` function: `omega-auth` and `omega-middleware` (kept
as a public-surface stub alongside real ports), `omega-providers-registry`
(partial port: `types.rs` only), and `omega-feed` / `omega-cmd-auto-services`
(true stubs — no port logic). The §3 tree originally omitted
`omega-cmd-updater`; it is now listed.

Kept only as a record of the state this plan was written against. The
current truth is §12; if this section and §12 disagree, §12 wins.


---

## 12. Port status (measured 2026-12-11; last full verification ~17:45 WAT)

Supersedes the 2026-12-10 snapshot entirely. Numbers below carry timestamps;
the tree is still under concurrent edits, so re-measure before relying on them.

### Headline

**All gates are clean as of ~12:00 WAT on 2026-12-11** (verified this machine):
`cargo build --workspace --offline` exit 0 with **zero** errors and **zero**
warnings; `cargo clippy --workspace --all-targets --offline` exit 0 with **zero**
warnings; `cargo fmt --check` clean (0 diffs); `cargo test --workspace
--offline --no-fail-fast` — **73 test targets, 580 passed / 0 failed**;
`grep -r 'pub fn placeholder' crates/` returns nothing — **zero placeholders**.
The last red crates (omega-memory ×3 redact tests, omega-packaging
`test_write_checksums`) were fixed by cleo/madeline and are green; omega-feed
and omega-cmd-auto-services are real ports, not stubs.

Reference points, for the record: ~05:02 the build failed (omega-bridge E0425 ×6);
~05:13 it built, ~05:15 bridge was 63/63, ~08:40 tests were 73 targets / 532
passed / 0 failed but fmt still showed 24 blocks (all in omega-memory/src/lib.rs).

**Re-verified ~17:45 WAT the same day, after the parity work landed:** every
gate clean — `cargo build --workspace --offline` zero warnings, `cargo clippy
--workspace --all-targets --offline` zero warnings, `cargo fmt --check` clean,
`cargo test --workspace --offline` **73 targets, 612 passed / 0 failed**, and the
Go↔Rust parity harness green (below).

### Parity gate (green as of ~17:45 WAT)

`rust/parity-check.sh` passes end to end against the deployed Go binary
(`/usr/bin/omega-auto-services`): **"parity harness: version, install plans,
config show all match"**, exit 0. The version string, both install-plan scopes
(`--system` and `--user`) and `config show` match byte for byte.

Superseded divergences, for the record: the Rust version string read `devel`
while the Go binary reported `1.4.0` (~12:05) — fixed by
`crates/omega-version/build.rs`, which stamps `OMEGA_VERSION` from the release
tag (`git describe --tags --abbrev=0`, leading `v` stripped, with
`CARGO_PKG_VERSION` and `unknown` fallbacks), `OMEGA_COMMIT` and
`OMEGA_BUILD_DATE`, tolerating a missing git. The installer's dry-run then
diverged on file-mode rendering (octal `644` against Go's symbolic
`-rw-r--r--`) — fixed by porting Go's `os.FileMode.String()` in
`omega-installer`. `config show` was an unported command — fixed by porting the
whole `config` group (`internal/autosvc/configcmd.go` →
`crates/omega-agent-studio/src/configcmd.rs`: path, show [--raw], validate, init
[--force], get, set, unset, reset-defaults). The settings decoder's
type-mismatch wording now matches Go's `encoding/json` `UnmarshalTypeError`
text, verified byte-identical on 13 cases.

Two named deviations remain, both deliberate and documented in the code:

1. Go's `documentGet`/`unsetInNode` index a list without a bounds check and
   panic (goroutine dump, exit 2) on an out-of-range index; the port answers
   not-found / "is not set in the settings file" with exit 1 rather than
   reproducing the panic.
2. A hand-written settings file carrying an explicitly empty list
   (`"mcp":{"models":[]}`) prints `[]` in Go and `null` in the port; the
   nil-slice direction Go's generated files and the parity harness both use is
   pinned, and closing the inverse would need `Option<Vec<String>>` through the
   whole `MCP` section.

### Test results (`cargo test --workspace --offline`)

**73 targets, 612 passed / 0 failed** (exit 0), re-measured ~17:45 WAT
2026-12-11 (was 73 targets / 580 passed / 0 failed at ~12:00 WAT,
`--no-fail-fast`; the +32 are the tests landed with the parity work — the config
group, the installer mode rendering and the decoder messages). After that
measure the porting campaign landed the probing service (omega-agent-studio 124)
and the per-(account, model) bridge bench (omega-bridge 64), with the client
writers in flight. Formerly failing
targets now green:

omego-memory (`tests::test_redact_nvapi`, `test_redact_sk_key`,
`test_redact_thk_live` — hand-rolled redact vs Go redaction) — **fixed by
cleo**. omega-packaging (`build::tests::test_write_checksums`, 3 vs 2 checksum
lines) — **fixed by madeline**. Both were reported to cleo and madeline at
~05:40 (message landed in their session ec3d2432 at 05:51). Reference points:
bridge 63/63, media-mcp 1/1, other 38 targets ≈ 464 passed as of ~04:10–05:50;
~08:40 re-measure was 73 targets / 532 passed / 0 failed.

### Lint & format

- `cargo clippy --workspace --all-targets --offline`: **clean** — exit 0, zero
  warnings, measured ~12:00 WAT 2026-12-11 (earlier in the day: ~12 unique
  warnings plus `collapsible_if` lints in omega-bridge, and a full run that was
  truncated mid-lint by concurrent edits; an operator-reported full-run count
  of 38 warnings). All fixed or restructured since.
- `cargo fmt --check`: **clean** — 0 diff blocks, exit 0, measured ~12:00 WAT
  (was 24 blocks, all in omega-memory/src/lib.rs, at ~08:35; 84 at ~05:10).

### Per-crate state (40 crates; LOC via `find crates -name '*.rs' | xargs cat | wc -l`)

| State | Crates |
|---|---|
| Done & green | omega-version (3t), omega-runtime (5), omega-fsx (6), omega-fslock (8+3), omega-logging (19), omega-settings (42), omega-config (3), omega-auth (27), omega-middleware (12), omega-health (7), omega-circuit (7), omega-jobs (8), omega-continuity (5), omega-database (14), omega-storage (2), omega-quality (14), omega-production (45), omega-mcp (48), omega-mcp-feedclient (6), omega-updater (42+10), omega-installer (10), omega-setup (3), omega-cmd-setup (3), omega-cmd-packager (0 tests, real), omega-cmd-release-manifest (4), omega-cmd-updater (0 tests, real), omega-cmd-verify-endpoints (0 tests, real), omega-metrics (real, 0 tests), omega-cmd-api / omega-cmd-worker (minimal, not full ports), omega-cmd-media-mcp (1 test; 6 unused declared deps), omega-provider-nvidia (adapter ported, 0 tests), omega-providers-adapters (interface ported, 0 tests), omega-agent-studio (124 tests, real; the config group AND the probing service are ported; the client writers are in flight), omega-bridge (64 tests green; the rotation benches per (account, model), one family's limit never darkens the other models) |
| In progress | **omega-bridge** (hot; 63/63 green, mid-rewrite), **omega-providers-registry** (partial: `types.rs` ported, `loader.go` not; 4 tests pass). omega-memory and omega-packaging: **green as of ~08:40** (cleo / madeline fixes) |
| Stubs | **none remaining** — omega-feed and omega-cmd-auto-services are real ports as of ~12:00 (feed: keypool/proxy/server/middleware modules; auto-services: wired CLI whose documented gaps are now the probing service and the client writers — the config group landed ~17:45) |
| Placeholder kept alongside real code | **none** — zero `pub fn placeholder` in the tree (verified ~12:00) |

### Deviations from the plan (carried forward + new)

Kept (rationale unchanged): ed25519-dalek (pure Rust, std-only, no rand_core —
hand-rolled Ed25519 failed KAT), sha2 (hand-rolled SHA-256 failed KAT),
omega-database (std-only hand-written SQLite format code, not rusqlite;
PostgreSQL abandoned), omega-logging (hand-written, not tracing), omega-bridge
(std-only hand-rolled HTTP/1.1 server — no hyper/tokio/reqwest), omega-storage
(LocalStorage filesystem, not S3/SigV4), omega-packaging (hand-written
CRC32/tar/ar/gzip-stored + sha2), omega-mcp (hand-rolled JSON-RPC, not rmcp),
omega-auth (carries the env.go per-family key-resolution port plus bridge
SHA-256/compare; `RequireAPIKey`/`RequireScope` handlers still not ported),
omega-cmd-updater (extra binary beyond the original 8-binary plan).

New / corrected:

- **ureq is the HTTP client** for omega-bridge (upstream provider calls) and
  omega-updater (downloads) — not the planned hyper/reqwest. Its default
  features pull rustls → aws-lc-rs → **aws-lc-sys, which compiles C via
  cc + cmake**. This violates §1 constraint 1 (pure Rust / no C) and the §1.4
  cross-compile story. Fact-check: the `omega-updater/Cargo.toml` comment
  claiming ureq's default is "pure Rust with no C linkage" is **false**.
- **tar's default `xattr` feature** pulls `xattr` 1.6.1 — no C compiled
  (raw syscalls; libc only on BSD targets) but an unnecessary FFI dependency;
  drop it with `default-features = false`.
- **Cargo.lock carries stale entries**: `ring 0.17.14` and `zlib-rs 0.6.9`
  — `cargo tree --target all -i` shows nothing depends on either.
- omega-providers-adapters' `serde_json` no-`default-features` breakage is
  fixed (`serde_json = "1"`); it compiles and is no longer a blocker.

### Dependency audit (2026-12-15, re-measured)

Direct non-path dependencies (9): anyhow, ed25519-dalek, flate2 (rust_backend/
miniz_oxide), serde, serde_json, sha2, tar, tempfile (dev-only), ureq. Separately
and conditionally, `omega-installer` declares `windows-sys = "0.52"` under
`[target.'cfg(windows)'.dependencies]`, which is target-gated rather than a tenth
unconditional dependency.
Transitive lock (re-measured 2026-12-15): **143 packages** in `Cargo.lock`, of
which **40 are workspace members** and **103 are third-party**. The previous
row's "136 lock packages / 96 third-party" was measured on 2026-12-11 and is stale.

C-compiling (flag, with decision needed):

| Crate | Path in tree | Why it matters | Decision needed |
|---|---|---|---|
| `aws-lc-sys` 0.47.0 (+ `aws-lc-rs` 1.19.0) | ureq → rustls (default `aws_lc_rs`) | Compiles AWS-LC C via cc + cmake; needs a C toolchain/cmake for all 6 cross targets; defeats §1 | (a) accept and document; (b) `ureq` with `rustls-no-provider` + explicit `rustls` with the `ring` feature (ring 0.17.14 **is** in the offline cache; still C/asm but no cmake — smaller, well-trodden); (c) drop ureq for hyper+rustls+ring (same issue). No pure-Rust rustls provider (rustls-rustcrypto) exists in the offline cargo cache, so (a) or (b) are the realistic options |
| `cc`, `cmake`, `find-msvc-tools` | build-deps of aws-lc-sys | build-time toolchain | same as above |
| `xattr` 1.6.1 | tar default feature | no C (raw syscalls; libc only on BSD) | drop via `tar = { default-features = false }` |
| `ring` 0.17.14, `zlib-rs` 0.6.9 | — | in lock, nothing depends on them | prune with `cargo update`/re-resolve |
| `libc`, `linux-raw-sys`, `windows-sys`, `wasi` | platform shims | FFI declarations, no C compiled | none |

Pure Rust confirmed: serde/serde_json/serde_derive, sha2, ed25519-dalek →
curve25519-dalek/fiat-crypto, flate2 → miniz_oxide → adler2/simd-adler32,
tar, tempfile, anyhow.

### Not verified / known-unknowns

- ~~Clippy total~~ and ~~fmt drift~~ — both measured clean at ~12:00 WAT; gates
  must be re-checked after any further edits (tree still moving).
- omega-cmd-media-mcp's 6 declared-but-unused dependencies.
- Whether `ring`-based rustls passes the same BYO-certificate tests the Go
  client passes (no rustls test exists yet).
- The parity gate's coverage of surfaces beyond the version string (in flight;
  tracked with athena).

---

## 2026-12-12 — Operator-driven rework (all three sessions, 939 prompts)

The operator's full instruction history was recovered from three Crush sessions
(`TOTAL-PROMPTS.MD`, 939 unique prompts) and re-driven against the Rust port
only, with the Go tree explicitly ruled out as a reference: it carries
implementations the operator recorded as wrong, so byte-parity with it is not
a gate and the Go comparison is a divergence report that must be explained
(`rust/verify-port.sh`, AGENTS.md rule 33).

Requirement documents written as the single source of truth:
`rust/BRIDGE-CONTRACT.md`, `rust/INSTALLER-CONTRACT.md`,
`PROMPT-INSTRUCTION-MATRIX.md` (every instruction, its prompt numbers, and its
state), `rust/PACKAGING-CONTRACT.md`, and AGENTS.md rules 34-50.

### What closed

| Area | Defect closed | Proof |
|---|---|---|
| Bridge surfaces | 404 lists all nine routes before auth; 405 + `Allow: POST` on every surface; 413 above 32 MiB on every surface; health carries `models`; `?key` only on Gemini; a stale `Authorization` no longer short-circuits the other credential sources | omega-bridge 104 tests |
| Bridge transport | There was no upstream transport at all (every request 503). Real HTTPS through ureq + rustls, status/headers/body relayed, per-(account, model) bench scope, 15 s short stand-down that never doubles, the fully-benched message names the account and the until-time, parallel warmup, roster TTL aging, `omega_upstream_model` annotation | omega-bridge 104 tests |
| Database | `panic!` on leaf overflow → returned error; `u8` cell count → `u16`; `flush()` only → fsync + parent-dir fsync + atomic rename commit; overflow decision documented with evidence | omega-database 20 tests |
| Job pool | The lock was held across a blocking `recv` (a pool of N behaved like 1); workers died silently on a panic leaving the job stuck in Running. Lock released before processing, `catch_unwind` per job, panicking job marked Failed | omega-jobs 10 tests |
| Settings watcher | A shared `static LAST_STAMP` made two watchers see each other's baseline (one never reloaded) and `.unwrap()`ed a poisonable mutex. Per-watcher state | omega-agent-studio 149 tests |
| Media crates | `set_asset_approved` was a no-op; `Asset` had no `approved` field | omega-production 50, quality 14, continuity 37, storage 3, feed 37 |
| Config surface | 8 crates of missing Go functions ported; `omega-runtime`'s `apply_memory_limit` had an orphaned body with the real code duplicated outside any function; `omega-circuit` had real compile errors | 111 tests, clippy clean |
| Registry | `load_from_file` was an error stub; no served-id resolution; no duplicate/name normalisation; `ModelEntry` did not implement `ServedEntry` so `Registry::resolve` could not compile | omega-providers-registry 24 tests |
| Binaries | `api` had no server, `media-mcp` was "not ported", `worker`/`setup` incomplete | all seven compile and run |
| Packaging | A real `.deb` parse-back test caught a genuine writer bug: a zero-length tar body was padded with 512 extra zeros, so an all-zero block followed the first directory entry and every real tar reader (dpkg included) stopped there — the package installed nothing | omega-packaging 16, updater 42 |

### State

`cargo build --workspace --offline` green. Test-function count re-measured
2026-12-16 11:39 WAT by grep: **1234 `#[test]`** across `rust/crates` (the
tree was under concurrent edit that morning — the count moved 1204 → 1234
within twenty minutes — so re-measure before relying on it), plus four
integration test files. The previous figures, kept in order: "754 passing"
(measured 2026-12-12), "1163 `#[test]`" (2026-12-15), "1198" (DEPLOY-READINESS,
2026-12-16 11:37). The distinction these rows keep deliberately: a test
*count* is a grep, while "passing" is a *result*. The gate that produces
results is `rust/verify-port.sh`, which runs each crate's suite and prints its
counts; the per-crate table is in `rust/COVERAGE-REPORT.md`. The EDQUOT note
below still applies and is why tests must be run with `TMPDIR` pointed at disk.

The host's `/tmp` is a cgroup-capped tmpfs, so `std::env::temp_dir()` fails with
EDQUOT — an environment limit, not a test.

### Still open (closed since 2026-12-12, recorded rather than deleted)

- ~~`omega-installer`: the elevation stub, the config-recovery unit, the atomic
  install and the macOS/Windows plans are being redone.~~ **CLOSED** — elevation is
  fully implemented (`is_elevated`, `elevated_probe`, `ensure_elevated` at
  `omega-installer/src/lib.rs:1635`, `:1706`, `:1844`, 23 tests incl. the darwin and
  windows plan invariants), and the last `TODO` in the tree is gone.
- ~~`omega-mcp`: the sanitizer middleware, `sanitize_value`, and the PROGRESS.MD
  context management.~~ **CLOSED** — the sanitizer is wired, and the ledger's four
  tools are registered and proven over a live socket.
- ~~`omega-cmd-verify-endpoints`: the probe transport is still a stub.~~ **CLOSED** —
  the auth preflight and the YAML registry loader are implemented (22 tests).
- ~~The bridge's runtime constants are hardcoded rather than settings-expressible.~~
  **CLOSED** — all nine are `settings.bridge` values with clamps and env keys.

### Stubs (2026-12-15, re-measured)

**None remaining.** Verified by grep: zero `TODO` and zero `todo!`/`unimplemented!`
in `rust/crates`, no `placeholder-job-id`, no `embedded() == None`, no
`Generated: placeholder`. The four rule-33 placeholder bodies the second audit
pass named — the NVIDIA adapter's HTTP half, `omega-setup`'s embed,
`verify-endpoints`' auth preflight and stamp, and a dead crushrc writer — are all
closed, each with its tests; the NVIDIA adapter went from 0 tests to 20.

### Windows elevation (2026-12-12, with its verification gap)

`omega-installer`'s `ensure_elevated` was a `TODO` returning `(false, None)`, so
an unelevated Windows install silently did nothing. It is now the real path:
`is_elevated` reads the process token's `TokenIsElevated` flag (not group
membership, because a filtered-token Administrator is *not* elevated and would
fail the service registration with access denied), and `elevated_probe` calls
`ShellExecuteW` with the `runas` verb so Windows raises its UAC prompt, returning
the shell handle. `quote_arguments` quotes per argument, not the joined string.
The dependency is `windows-sys` 0.52, which is raw FFI declarations against the
OS's own import libraries, so no C is compiled and the std-only claim holds.

**Not compile-verified on this host, and that must be closed before release.**
The installed `x86_64-pc-windows-gnu` target's `libcore`/`libstd` are stale
artifacts (from 2026-12-10) that do not match the current rustc, so
`cargo check --target x86_64-pc-windows-gnu` fails with "can't find crate for
`core`" before it reaches this crate's code. `rustup target add` reports "up to
date" and does not refresh them offline. The Linux build, tests and clippy are
green and unaffected (the Windows code is `#[cfg(windows)]`). The gate
`rust/verify-port.sh` now reports a missing or unbuildable target as a NOTE
rather than silently passing it, precisely so this cannot be forgotten.
