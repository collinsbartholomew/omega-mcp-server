# Omega MCP Server — Rust Port test-coverage report

**Date:** 2026-12-10 (snapshot) · **Workspace:** `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/rust`
**Scope:** the crates listed in the port plan (bridge, settings, logging, fsx, fslock, version, updater, packaging, installer, jobs, quality, circuit, health, metrics, config, runtime, memory, feed, mcp, setup, providers-*, database, storage, continuity, production).

> **Reading the table:** "Rust tests" = top-level test functions the Rust crate runs
> (`cargo test -p <crate> --offline`, lib + integration tests). "Go tests" = `func Test…`
> functions in `omega/internal/<package>/*_test.go` (444 total across the Go tree).
> A crate is **not** a gap just because Rust is ahead — the interesting ones are where Go
> has tests the Rust crate does not.

## 1. Workspace state (as of this snapshot)

`cargo test --workspace --offline` **does not build**. As of the snapshot:

| crate | blocker |
|---|---|
| `omega-production` | lib + lib-test fail to compile (E0061 `this function takes 5 arguments but 4 arguments were supplied`, E0308, missing `SLEEP_SECONDS`/`SLEEP_PROBE_ARG`) |
| `omega-updater` | lib + lib-test fail to compile (E0432 `unresolved import crate::http` ×2, `no method named flush … for TcpStream` ×1) |
| `omega-autosvc` | lib fails to compile (transitively via `omega-updater`, plus unresolved imports/lifetimes from before) |
| `omega-cmd-release-manifest` | lib fails to compile (transitively via `omega-updater`) |
| `omega-providers-adapters` | `serde_json` fails to compile: `serde_json requires that either std (default) or alloc feature is enabled` (Cargo.toml pins `default-features = false` with no `std`/`alloc`) |

`omega-auth` and `omega-circuit` lib tests **pass**, but their doctest runs hit
`OS { code: 122, kind: QuotaExceeded }` writing rustc's temp files — the disk/tmpfs is
full (1.2 GB free), so doctest evidence is incomplete even though the lib tests pass.

The working tree is **being actively edited** by other agents (73 modified files at
snapshot time, including `omega-bridge`, `omega-settings`, `omega-circuit`, `omega-autosvc`,
`omega-production`, `omega-updater`, `omega-config` and `omega/internal/autosvc/*_test.go`).
Re-run `cargo test --workspace --offline` before acting on this table; the numbers below
are as of the snapshot and may have moved.

## 2. Per-crate table — Rust vs Go tests (+ advisory coverage)

Coverage is via `cargo tarpaulin -p <crate> --offline --out Stdout --skip-clean --include-files 'crates/<crate>/*'`
(line coverage, LLVM-free `cargo-llvm-cov` is not usable with this toolchain — cargo puts
artifacts under `target/debug/build/<crate>/<hash>/out/`, so `llvm-cov` finds no object files).

| crate | Rust tests | Go tests | gap | line coverage (advisory) |
|---|---:|---:|---:|---|
| omega-bridge | 30 | 80 | **−50** | 80.11% (604/754) |
| omega-settings | 26 | 39 | **−13** | 66.29% (1662/2507) |
| omega-logging | 19 | 0 | +19 | 82.73% (230/278) |
| omega-fsx | 5 | 4 | +1 | 100.00% (7/7) |
| omega-fslock | 11 (8 lib + 3 integration) | 0 | +11 | 79.22% (61/77) |
| omega-version | 3 | 0 | +3 | 98.08% (51/52) |
| omega-updater | 14 (lib currently **broken**) | 19 | −5 | 56.62% (171/302) |
| omega-packaging | 13 | 5 | +8 | 55.99% (215/384) |
| omega-installer | 9 | 13 | **−4** | 62.10% (154/248) |
| omega-jobs | 8 | 2 | +6 | 73.30% (129/176) |
| omega-quality | 14 | 4 | +10 | 80.21% (77/96) |
| omega-circuit | 7 | 0 | +7 | 70.51% (55/78) |
| omega-health | 7 | 0 | +7 | 95.24% (40/42) |
| omega-metrics | 0 | 0 | 0 (no tests at all) | 0.00% (0/106) |
| omega-config | 3 | 3 | 0 | 78.95% (30/38) |
| omega-runtime | 5 | 1 | +4 | 23.81% (5/21) |
| omega-memory | 0 | 12 | **−12** | 0.00% (0/1 — stub) |
| omega-feed | 0 | 13 | **−13** | 0.00% (0/1 — stub) |
| omega-mcp | 26 | 2 | +24 | 69.06% (96/139) |
| omega-setup | 3 | 4 | −1 | 83.33% (45/54) |
| omega-providers-registry | 0 | 4 | **−4** | 0.00% (0/1 — stub) |
| omega-providers-adapters | lib broken | 0 | — | — |
| omega-provider-nvidia | 0 | 0 | 0 | 0.00% (0/114) |
| omega-database | 14 | 0 | +14 | 62.14% (609/980) |
| omega-storage | 2 | 2 | 0 | 80.67% (96/119) |
| omega-continuity | 5 | 2 | +3 | 76.64% (82/107) |
| omega-production | lib broken | 0 | — | (9.00% in the stale run, 36/400) |
| omega-auth | 27 | 4 | +23 | 84.88% (275/324) |
| omega-middleware | 12 | 0 | +12 | n/a — tarpaulin timed out under ptrace (12 tests pass under `cargo test`) |
| omega-autosvc | lib broken | 231 | — | — |

Crates with Go tests and **zero** Rust tests measured: **omega-feed** (13), **omega-memory** (12),
**omega-providers-registry** (4) — plus **omega-autosvc** (231) if you count the unbuildable crate.
Note the claim "35+ crates have Go tests but no Rust tests" cannot be substantiated from this sweep:
measured crates with Go tests currently failing to compile or having zero Rust tests are the above.

Also worth flagging (out of the stated scope, but relevant to the same gap list):
`omega-mcp-feedclient` (0 Go tests, 0 Rust tests), `omega-cmd-*` (0–1 Rust tests, 0 Go tests).

## 3. Top five per-crate gaps — exact Go test files to translate

Largest gaps = Go tests minus Rust tests, on the in-scope crates.

### 1. `omega-bridge` — 80 Go tests vs 30 Rust (gap −50; the biggest gap by far)
Source files under `omega/internal/bridge/`:
- `hardening_test.go` — **27 tests** (the biggest single file; e.g. the hardening/allow-list family)
- `responses_test.go` — 12
- `surface_test.go` — 11
- `bridge_test.go` — 9
- `catalog_test.go` — 6
- `messages_validation_test.go` — 5
- `sanitize_test.go` — 4
- `mcp_test.go` — 3
- `warmup_test.go` — 2
- `anthropic_test.go` — 1

### 2. `omega-settings` — 39 Go tests vs 26 Rust (gap −13)
Source files under `omega/internal/settings/`:
- `settings_test.go` — **17 tests**
- `clients_test.go` — 6
- `env_test.go` — 3
- `home_test.go` — 3
- `overlay_test.go` — 3
- `paths_test.go` — 2
- `redact_test.go` — 2
- `validate_test.go` — 2
- `zedpath_test.go` — 1

### 3. `omega-feed` — 13 Go tests vs 0 Rust (gap −13; stub crate)
Source files under `omega/internal/feed/`:
- `production_test.go` — **13 tests** (the only test file; the whole `feed` port, including
  `internal/feed/server.go`, `internal/feed/keypool.go`, `internal/feed/proxy.go`, is unported)

### 4. `omega-memory` — 12 Go tests vs 0 Rust (gap −12; stub crate)
Source files under `omega/internal/memory/`:
- `memory_test.go` — **8 tests**
- `memory_hardening_test.go` — 4

### 5. `omega-updater` — 19 Go tests vs 14 Rust (gap −5; lib currently broken)
Source files under `omega/internal/updater/`:
- `sign_test.go` — **7 tests**
- `security_test.go` — 6
- `updater_test.go` — 5
- `apply_test.go` — 1

**Flagged separately (out of the top five but real):**
- `omega-installer` — 13 Go vs 9 Rust (gap −4): `installer_test.go` (7), `plan_windows_test.go` (4), `plan_darwin_test.go` (2).
- `omega-providers-registry` — 4 Go vs 0 Rust (gap −4; stub crate): `registry_test.go` (4). Note `crates/omega-providers-registry/src/types.rs` (530 lines) is dead code — `lib.rs` only exports a placeholder and does not `mod types;`, so the registry port is not wired.
- `omega-setup` — 4 Go vs 3 Rust (gap −1): `setup_test.go` (4).
- `omega-autosvc` (whole `omega/internal/autosvc/` tree, **231 Go tests** vs ~38 test-attrs, lib currently broken) — the single biggest gap in the repository outside this table. Files: `service_test.go` (34), `state_test.go` (21), `plan_test.go` (18), `probe_test.go` (16), `clients_test.go` (14), `mediafix_test.go` (12), `config_test.go` (11), `clientconf_test.go` (9), `configcmd_test.go` (9), `files_test.go` (9), `env_test.go` (8), `crushrc_test.go` (7), `goose_test.go` (7), `zed_test.go` (6), `limits_test.go` (5), `tokenharbor_test.go` (5), `projectconfig_test.go` (4), `register_test.go` (4), `deepai_test.go` (4), `status_test.go` (4), `agents_test.go` (3), `keyfile_test.go` (3), `token_test.go` (3), `recover_test.go` (3), `modeltype_test.go` (3), `helpers_test.go` (2), `lock_integration_test.go` (2), `sqlite_portable_test.go` (1), `envrefresh_other_test.go` (1), `url_test.go` (1), `catalog_free_test.go` (1), `claude_test.go` (1). Translate per-file; do not bulk-translate.

## 4. Known environment issues recorded while producing this report

- **`cargo llvm-cov` cannot collect object files**: this toolchain puts artifacts under
  `target/debug/build/<crate>/<hash>/out/` instead of `target/debug/deps/`, so cargo-llvm-cov
  fails with "not found object files (searched directories: target/llvm-cov-target/debug)".
  Coverage above therefore comes from `cargo tarpaulin`, not llvm-cov.
- **Disk quota**: `/tmp` is tmpfs at 80% with 1.2 GB free; doctest temp-file writes failed with
  `QuotaExceeded` for `omega-auth` and `omega-circuit` (lib tests still passed). Temporary
  scratch artifacts I created were removed; leave `/tmp` alone for other agents.
- **`omega-middleware` coverage** timed out under tarpaulin's ptrace instrumentation
  (rate tests hang under `ptrace`); 12 tests do pass under plain `cargo test`.
- **Transient tree state**: the working tree is mid-edit (73 modified files). Some crates
  were failing to compile at snapshot time (`omega-updater`, `omega-production`, `omega-autosvc`,
  `omega-providers-adapters`). Re-verify before treating the table as ground truth.
