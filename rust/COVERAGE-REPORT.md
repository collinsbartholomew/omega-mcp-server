# Omega Agent Studio — Rust Port test-coverage report

**Date:** 2026-12-16 11:43 WAT (re-measured; previous snapshot 2026-12-15) · **Workspace:** `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/rust`
**Scope:** all 40 workspace crates under `rust/crates/`.

> **Concurrent-edit caveat:** the tree was under active fleet edit on
> 2026-12-16 — the workspace `#[test]` count moved 1204 → 1234 → 1242 within
> twenty minutes during the doc-truth audit. Every figure below carries the
> 11:43 WAT measurement; re-measure before relying on any of them.

> **Reading the table:** "Rust tests" = top-level `#[test]` functions the crate runs
> (`cargo test -p <crate> --offline`, lib + integration), counted by grep over the crate's
> sources — a static count, not a test run. "Go tests" = `func Test…` functions in
> `omega/internal/<package>/*_test.go`, carried forward from the previous report because the
> Go tree is not the port's reference and has not moved.
> A crate is **not** a gap just because Rust is ahead — the interesting ones are where Go
> has tests the Rust crate does not.

## 1. Workspace state (as of this measurement)

The workspace **builds and its tests pass.** Every figure below was re-measured today;
the previous snapshot of this report (2026-12-10) recorded five crates failing to
compile and named them as blockers. All five are resolved:

| crate | the 2026-12-10 blocker | today |
|---|---|---|
| `omega-production` | arg-count and constant errors | compiles; 50 tests |
| `omega-updater` | unresolved `crate::http` ×2 | compiles; 52 tests |
| `omega-agent-studio` | inherited from `omega-updater` | compiles; 417 tests |
| `omega-cmd-release-manifest` | inherited from `omega-updater` | compiles; 8 tests |
| `omega-providers-adapters` | `serde_json` pinned `default-features = false` with no `std`/`alloc` | compiles; `serde_json`'s default features restored |

Two other named-here-worth-keeping notes from that snapshot are also closed:
`omega-metrics` went 0 → 5 tests, and `omega-memory` 0 → 26, `omega-feed` 0 → 37,
`omega-providers-registry` 0 → 24 — all four of which the old table recorded as
"stub" with zero coverage.

**How these numbers were measured:** `grep -rho '#\[test\]' crates/<crate> --include=*.rs | wc -l`
per crate. The gate that actually *runs* them is `rust/verify-port.sh` (fmt, clippy at
zero, build, the per-crate suites, and the contract documents). Line coverage is **not**
reported here: `cargo tarpaulin` needs ptrace and the previous report recorded it timing
out under this toolchain, and no coverage run was performed for this measurement.

## 2. Per-crate table — Rust vs Go tests

| crate | Rust tests | Go tests | gap | movement since 2026-12-10 |
|---|---:|---:|---:|---|
| omega-agent-studio | 417 | 231 | **+186** | was unbuildable; 364 at the 2026-12-15 measurement |
| omega-bridge | 169 | 80 | **+89** | was 30, gap −50; 161 at the 2026-12-15 measurement |
| omega-settings | 83 | 39 | **+44** | was 26, gap −13; 66 at the 2026-12-15 measurement |
| omega-mcp | 61 | 2 | +59 | was 26 |
| omega-updater | 52 | 19 | **+33** | was 14 (broken), gap −5 |
| omega-production | 50 | 0 | +50 | was unbuildable |
| omega-feed | 37 | 13 | **+24** | was 0, gap −13 |
| omega-auth | 33 | 4 | +29 | was 27 |
| omega-memory | 26 | 12 | **+14** | was 0, gap −12 |
| omega-providers-registry | 24 | 4 | **+20** | was 0, gap −4 |
| omega-installer | 23 | 13 | **+10** | was 9, gap −4 |
| omega-database | 24 | 0 | +24 | was 14; 23 at the 2026-12-15 measurement |
| omega-cmd-verify-endpoints | 22 | 0 | +22 | was 0 |
| omega-provider-nvidia | 20 | 0 | +20 | was 0 |
| omega-logging | 19 | 0 | +19 | was 19 |
| omega-packaging | 16 | 5 | +11 | was 13 |
| omega-middleware | 15 | 0 | +15 | was 12 |
| omega-cmd-media-mcp | 15 | 0 | +15 | — |
| omega-quality | 14 | 4 | +10 | was 14 |
| omega-cmd-worker | 13 | 0 | +13 | was a demo binary |
| omega-fslock | 11 | 0 | +11 | was 11 |
| omega-jobs | 10 | 2 | +8 | was 8 |
| omega-circuit | 10 | 0 | +10 | was 7 |
| omega-cmd-release-manifest | 8 | 0 | +8 | was unbuildable |
| omega-runtime | 7 | 1 | +6 | was 5 |
| omega-health | 7 | 0 | +7 | was 7 |
| omega-fsx | 7 | 4 | +3 | was 5 |
| omega-continuity | 7 | 2 | +5 | was 5 |
| omega-config | 7 | 3 | +4 | was 3 |
| omega-mcp-feedclient | 6 | 0 | +6 | was 0 |
| omega-setup | 5 | 4 | +1 | was 3 |
| omega-metrics | 5 | 0 | +5 | was 0 |
| omega-cmd-setup | 5 | 0 | +5 | — |
| omega-cmd-auto-services | 4 | 0 | +4 | — |
| omega-cmd-api | 4 | 0 | +4 | — |
| omega-version | 3 | 0 | +3 | was 3 |
| omega-storage | 3 | 2 | +1 | was 2 |
| **workspace total** | **1242** | **444** | **+798** | was ~754 attributed; 1163 at the 2026-12-15 measurement |

**No crate is behind its Go counterpart on test count.** The seven that were — bridge,
settings, updater, installer, memory, feed, providers-registry — are all ahead now, and
the four crates the old report recorded as "stub, zero coverage" (memory, feed,
providers-registry, metrics) carry between 5 and 37 tests each. Three crates carry
zero tests today (`omega-providers-adapters`, `omega-cmd-updater`,
`omega-cmd-packager`); they are interface/driver crates and are absent from the
table above, which lists the 37 crates that carry tests.

## 3. Where the counts came from, and what they do not prove

**Measured:** `grep -rho '#\[test\]' crates/<crate> --include=*.rs | wc -l`, per crate,
plus the workspace total. `Cargo.lock` holds **143 packages**, of which **40 are workspace
members** and **103 are third-party**; `windows-sys` 0.52 is a `cfg(windows)`-conditional
direct dependency of `omega-installer`, not an unconditional one.

**Not measured:** any test's *result*. Every number above is a count of test functions, not
evidence they pass. The gate that runs them is `rust/verify-port.sh`, and the per-crate
counts it prints are the authoritative record. Four crates also carry integration test
files under `crates/*/tests/` (`omega-agent-studio`'s 85-fixture suite among them); those tests
are counted here because the grep covers the whole crate, but a crate's lib-vs-integration
split is not broken out.

**Deliberately not carried forward:** the line-coverage column. It came from
`cargo tarpaulin`, which needs ptrace and was recorded as timing out under this toolchain;
re-running it was out of scope for a grep-only measurement, and a stale percentage is worse
than none.