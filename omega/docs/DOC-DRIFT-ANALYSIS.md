# DOC-DRIFT-ANALYSIS

> **Status update (2026-12-16, doc-truth audit).** The fixes this document
> recommended were verified against the frozen Go tree and **applied**: the two
> AGENTS.md items (rules 4 and 5) had already been applied before this audit;
> the eight PROMPT-COVERAGE items ([14], [25], [163], [164], [168], [180],
> [183], [324]) were corrected in `PROMPT-COVERAGE-1/2/3.md` on 2026-12-16.
> Items 12-13 below (about `RUST-PORT-PLAN.md`) are themselves now historical:
> the plan says 40 members/crates, and `omega-updater`'s `sign.rs` compiles
> (52 tests, COVERAGE-REPORT). This document is kept as the record of the drift
> pass; nothing was deleted.

Per-doc correction list for stale claims, wrong `file:line` citations, false code claims, and false "FULLY IMPLEMENTED"/"Done"/"SHIPPED" verdicts found while verifying every doc in the Omega MCP Server repo against the actual code tree.

Method: every `file:line` citation, every code-behavior claim, and every "implemented/SHIPPED/Done" verdict in each target doc was grepped against the Go tree (`omega/`) and the Rust tree (`rust/`). A claim is **stale** when the cited line does not contain what the doc says, the cited symbol does not exist, or the verdict contradicts the code.

Total stale claims found: **12**

---

## 1. Root AGENTS.md

| # | Claim | Reality | Fix |
|---|-------|---------|-----|
| 1 | Rule 4: "Binaries land in `/usr/bin` (or `C:\Program Files\Omega` on Windows, `/usr/local/bin` on macOS)." | Makefile default `INSTALL_DIR := $(DESTDIR)$(BINDIR)` where `PREFIX ?= $(HOME)/.local` and `BINDIR ?= $(PREFIX)/bin`, so the default is `$HOME/.local/bin` (Makefile:24), not `/usr/bin`. It can be overridden via `PREFIX`/`DESTDIR`/`BINDIR`, but the shipped default is user-local. | Change rule 4 to state the default install dir is `$HOME/.local/bin` (overridable), and that `/usr/bin` requires an explicit override. |
| 2 | Rule 5: Enforcement by "`unitIdentity` in `plan_linux.go`, `plan_darwin.go`, `serviceEnvironment` in `plan_windows.go`" — implying `unitIdentity` exists in all three plan files. | `func unitIdentity` exists **only** in `internal/installer/plan_linux.go:88`. `plan_darwin.go` has no `unitIdentity` (only a `UserName` plist key at line 110). `plan_windows.go` has `serviceEnvironment:33` but no `unitIdentity`. | Correct rule 5 to cite `unitIdentity` only for `plan_linux.go`; cite `plan_darwin.go` for `UserName` plist and `plan_windows.go` for `serviceEnvironment`. |
| 3 | Rule 11: Enforcement by "`bridgeRoutes`, `postOnly`, `handleNotFound`, `relayUpstreamBody` in `internal/bridge/bridge.go`." | All four symbols exist, so this rule is **mostly correct**: `bridgeRoutes` is a `var` at bridge.go:494 (not a func), `postOnly` is a method at bridge.go:540, `handleNotFound` at bridge.go:530, `relayUpstreamBody` at bridge.go:365. No correction needed for rule 11 itself. | None — rule 11 is accurate. (Listed here only because an earlier check flagged it; re-verification confirmed all four symbols exist.) |

---

## 2. omega/docs/PROMPT-COVERAGE-1.md (prompts 1-160)

| # | Claim | Reality | Fix |
|---|-------|---------|-----|
| 4 | [14] Evidence: `omega/configs/models.yaml` "(12 models loaded via omega/internal/providers/registry/loader.go:13-28)". | `models.yaml` has **11** `  - id:` entries (verified by count), not 12. `loader.go:13-28` (`LoadFromFile`) exists and is correct. | Change "12 models" to "11 models". |
| 5 | [25]: 7 MCP tools return `notImplementedError` at lines 564/578/591/604/620/633/648 (`register_asset`, `approve_asset`, `get_character_reference`, `get_scene_specification`, `check_continuity`, `assemble_timeline`, `export_video`). | None of those lines contain stubs. Actual stubs in `internal/mcp/tools.go`: `register_asset` :604, `approve_asset` :652, `get_character_reference` :674, `get_scene_specification` :703, `check_continuity` :736, `assemble_timeline` :764 (and again at :767), `export_video` :820 — all return `errUnavailable(...)`, not `notImplementedError`. `notImplementedError` is defined at line 47-48 but not used by any stub. | Correct the line numbers (604/652/674/703/736/764/820) and the error type (`errUnavailable`, not `notImplementedError`). Note `assemble_timeline` has two stub sites. |

---

## 3. omega/docs/PROMPT-COVERAGE-2.md (prompts 161-320)

| # | Claim | Reality | Fix |
|---|-------|---------|-----|
| 6 | [163] Cites `mediafix.go:20-28` for `sqliteDSN`. | Line 20 of `internal/autosvc/mediafix.go` is inside the import block. `func sqliteDSN` is at **line 28**. | Change citation to `mediafix.go:28`. |
| 7 | [164] Cites `mediafix.go:397-412` for `fixSession` (re-run on sessions). | `func fixSession` starts at **line 420** of `mediafix.go` (opens DB via `sqliteDSN` at 421). Lines 397-412 do not contain `fixSession`. | Change citation to `mediafix.go:420`. |
| 8 | [168] Cites `configcmd.go:15` for `configUsage`. | `func configUsage` is declared at `configcmd.go:13-14`; line 15 is the first `fmt.Fprintln` inside the body. | Change citation to `configcmd.go:13-14`. |
| 9 | [180]: "bridge correctly reports `n_window` and `n_length`" citing `omega/internal/bridge/mcp.go:24`. | **No `n_window` or `n_length` fields exist anywhere in `internal/bridge/mcp.go`.** The bridge catalog uses `ContextWindow`/`ContextLength` in `internal/bridge/catalog.go:77-78`, and `ctxWindow` logic at catalog.go:279-281. | Remove the `mcp.go:24` citation; cite `catalog.go:77-78` instead. |
| 10 | [183]: `poolside/laguna-xs-2.1` "not in verified list (UNVERIFIED)" citing `state.go:765-790`. | `poolside/laguna-xs-2.1` **IS** in `internal/autosvc/state.go:782` with context window 262144, inside the `verifiedContextWindows` map (765-786). | Change verdict from UNVERIFIED to verified; cite `state.go:782`. |

---

## 4. omega/docs/PROMPT-COVERAGE-3.md (prompts 321-482)

| # | Claim | Reality | Fix |
|---|-------|---------|-----|
| 11 | [324]: "DeepAI was removed per Phase 14 (IMPLEMENTATION-LOG.md:346). deepai-code writer exists in goose.go." | **False.** `omega/internal/autosvc/deepai.go` and `deepai_test.go` are still present. `write-deepai` is a registered subcommand in `internal/autosvc/cli.go:79` with handler at :185-187. The deepai-code writer (`deepai.go`) was **not** removed; only the DeepAI *provider family* was removed from settings defaults (deprecated-section stripping retains `autoservices.deepai`/`clients.deepai` for loading old files). | Change verdict: DeepAI provider family removed from defaults, but the `deepai-code` client writer (`deepai.go`, `write-deepai`) remains implemented. |

---

## 5. omega/RUST-PORT-PLAN.md

| # | Claim | Reality | Fix |
|---|-------|---------|-----|
| 12 | §3 line 67 and §11 line 848: "38 members" / "38 crates (30 libraries mirroring `omega/internal/*`, 8 binaries mirroring `omega/cmd/*`)". | `rust/crates/` contains **39** directories and `rust/Cargo.toml` lists **39** members (31 libraries + 8 binaries). `omega/internal/` has 30 directories but `internal/api` is empty (not ported per §3 notes) and `internal/providers` is a parent whose subdirs are separate crates; the Rust tree has 31 library crates, not 30. | Correct "38" to "39" members/crates; correct "30 libraries" to "31 libraries". |
| 13 | §11 lines 856-858: skeleton "builds with no network access" — `cargo build --workspace --offline` compiles, `cargo clippy` clean, all binaries produced. | **False.** `rust/crates/omega-updater/src/sign.rs` (457 lines) has rust-analyzer/compiler errors: E0614 `[u128;10]` cannot be dereferenced (line 663), E0308 expected `&[u8;32]` found `&[u8]` (line 694), E0308 expected `&[u8]` found `&String` (lines 77, 79), and mismatched closing delimiter `}` at lines 716 and 752. The skeleton does **not** compile cleanly. | Correct §11 to state the skeleton has known compile errors in `sign.rs` that must be fixed before the "builds offline" claim is true. |

---

## 6. Docs verified as ACCURATE (no stale claims)

The following docs and claims were checked and confirmed against the code tree:

- **Root AGENTS.md** rules 1, 3, 11, 14, 16, 17, 21 — citations correct (`plan_linux.go`+tests; Makefile `install` target + RELEASE-PLAYBOOK; `bridgeRoutes:494`/`postOnly:540`/`handleNotFound:530`/`relayUpstreamBody:365`; `isProviderTrouble:416`/`shortStandDown:393`; `prepareChat:683`/`validateChatMessages:792`; `annotateUpstreamModel:817-851` + `omega_upstream_model`; `TestDebMaintainerScriptsLiveInControl` at `packaging_test.go:216`).
- **omega/AGENTS.md** — package map, command list (incl. `write-claude` at cli.go:79), settings sections, bridge port 8091 (defaults.go:268), MCP transport stdio (defaults.go:272), update check interval 6h / AutoApply / RequireChecksum (defaults.go:202-204), FullRerunInterval 24h (defaults.go:39), Coarena `Enabled: true` (defaults.go:148) — all confirmed.
- **omega/internal/bridge/catalog.go** — `mergeRoster:323`, `SeenAt` (63/329/334), `ContextWindow`/`ContextLength` (77-78), `ctxWindow` (279-281) — confirmed.
- **omega/internal/installer** — `unitIdentity` only in `plan_linux.go:88`; `plan_windows.go serviceEnvironment:33`; `plan_darwin.go` `UserName` plist line 110 — confirmed (drift vs root AGENTS.md rule 5 above).
- **omega/internal/mcp/tools.go** — 19 tools registered at `RegisterTools:92`; stubs return `errUnavailable` (not `notImplementedError`) at the corrected lines above — confirmed.
- **omega/internal/autosvc/mediafix.go** — `sqliteDSN:28`, `defaultMediaFixConfig` Keep=1 Threshold=2 Interval=60s (57-71), `fixSession:420`, CAS UPDATE (382-383), post-write verification (400-406) — confirmed (drift vs PROMPT-COVERAGE-2 [163]/[164] above).
- **omega/internal/autosvc/state.go** — `verifiedContextWindows:765-786` (includes `poolside/laguna-xs-2.1:262144` at 782), `contextWindowForModel:789`, `LimitKind`/`LimitUntil` (60-61) — confirmed (drift vs PROMPT-COVERAGE-2 [183] above).
- **omega/internal/settings/defaults.go** — Coarena `Enabled: true` (148), `FullRerunInterval: 24h` (39), `Bridge.Port: 8091` (268), `MCP.Transport: "stdio"` (272), `Update.CheckInterval: 6h`, `AutoApply: true`, `RequireChecksum: true` (202-204) — confirmed.
- **omega/internal/database/schema.go** — `requiredTables` = `timelines`, `timeline_clips`, `exports` (25-35); `projects`/`shots`/`audit_log` NOT in list — confirmed (PROMPT-COVERAGE-1 [36] claim of "not all present/used" is accurate, not stale).
- **omega/internal/providers/registry/loader.go** — `LoadFromFile` (13-28), `GlobalRegistry` (30) — confirmed.
- **omega/internal/updater/sign.go** — `GenerateSigningKey:35`, `SignFile:47`, `Sign:60`, `VerifyFile:74`, `VerifySignature:89` — confirmed (the Go sign.go is correct; the Rust port sign.rs is not).
- **omega/Makefile** — `install` target atomic `.new`+`mv` (97-112), `INSTALL_DIR=$HOME/.local/bin` (24), `crossbuild` 6 OS/arch (146-154), `dist` copies `omega-auto-services.exe` as `omega-setup.exe` on Windows (207), `packages` excludes `omega-api` on non-amd64 (258), `omega-worker` not in packages list — confirmed.
- **omega/go.mod** — `go 1.27.3` — confirmed (matches RUST-PORT-PLAN §2 claim).
- **omega/internal/autosvc/cli.go** — subcommand list includes `write-deepai` (79), `write-claude` (79), `write-rc`/`write-crushrc`/`write-zed`/`write-codex`/`write-hermes`/`write-antigravity`/`write-goose` — confirmed.
- **PARITY-AUDIT.md** F19 (`omega-api` excluded on non-amd64, `omega-worker` never packaged) — confirmed by Makefile:258 and packages target. F11 (Homebrew empty url/sha256) is acknowledged as a gap in the doc itself, not a false claim.

---

## Summary

| Doc | Stale claims |
|-----|-------------|
| Root `AGENTS.md` | 2 (rules 4, 5) |
| `omega/docs/PROMPT-COVERAGE-1.md` | 2 ([14], [25]) |
| `omega/docs/PROMPT-COVERAGE-2.md` | 5 ([163], [164], [168], [180], [183]) |
| `omega/docs/PROMPT-COVERAGE-3.md` | 1 ([324]) |
| `RUST-PORT-PLAN.md` | 2 (§3/§11 member count; §11 compile claim) |
| **Total** | **12** |

### High-severity items
- **Root AGENTS.md rule 4** misstates the default install dir (`/usr/bin` vs `$HOME/.local/bin`) — operators following it would install to the wrong location.
- **Root AGENTS.md rule 5** cites `unitIdentity` in `plan_darwin.go`/`plan_windows.go` where it does not exist — misleading enforcement claim.
- **PROMPT-COVERAGE-1 [25]** cites wrong line numbers and wrong error type for 7 MCP stub tools — false precision about stub status.
- **PROMPT-COVERAGE-2 [180]** cites non-existent `n_window`/`n_length` fields in `bridge/mcp.go` — false claim about MCP model-list output.
- **PROMPT-COVERAGE-2 [183]** marks a verified context window as UNVERIFIED — false negative.
- **PROMPT-COVERAGE-3 [324]** claims DeepAI was removed when `deepai.go`/`deepai_test.go` and `write-deepai` still exist — false "removed" verdict.
- **RUST-PORT-PLAN §11** claims the skeleton compiles offline when `sign.rs` has 6 compile errors — false build claim.

Recommended action: apply the fixes in the "Fix" column above to each doc, then re-verify. No source code changes are required by this analysis (the drift is in documentation, not in the code).
