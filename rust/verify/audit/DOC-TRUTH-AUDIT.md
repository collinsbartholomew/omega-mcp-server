# DOC-TRUTH-AUDIT — every document vs the code it describes

**Date:** 2026-12-16 · **Method:** read and grep only. No cargo builds, no test
runs, no service mutation (operator rule: do not touch the running service).
**Rule applied:** AGENTS.md rule 24 — "Docs describe what the code does today.
A doc that claims a mechanism the code no longer has is a bug."

**Concurrent-edit caveat:** the tree was under active concurrent edit during
this audit (AGENTS.md modified 11:23, `rust/verify/research/DEPLOY-READINESS.md`
written 11:37, test counts moved 1204 → 1234 between two greps 20 minutes
apart). Every number below carries its measurement time; re-measure before
relying on any of them, exactly as RUST-PORT-PLAN.md §12 instructs.

---

## 1. Canonical measurements (2026-12-16, grep, working tree)

| Fact | Measured value | Command |
|---|---|---|
| Rust workspace crates | **40** (31 libraries + 9 binaries) | `grep -c '"crates/' rust/Cargo.toml` |
| `#[test]` functions, whole workspace | **1,234** at 11:39 WAT (was 1,163 in COVERAGE-REPORT 2026-12-15, 1,198 in DEPLOY-READINESS 11:37, 1,204 at first measurement ~11:20 — the fleet is adding tests live) | `grep -rho '#\[test\]' rust/crates --include=*.rs \| wc -l` |
| `Cargo.lock` packages | **143** = 40 workspace + **103 third-party** | `grep -c '^\[\[package\]\]' rust/Cargo.lock` |
| Go test functions (`omega/internal`) | **444** (445 incl. one `TestMain`) | `grep -rhoE '^func Test…' omega/internal --include=*_test.go` |
| Go tree | 30 internal packages, 8 commands, **33,132** non-test lines (31,587 internal-only) | `find omega -name '*.go' ! -name '*_test.go' \| xargs cat \| wc -l` |
| `omega/internal/autosvc` files | **68** total, **36** non-test | `ls omega/internal/autosvc/*.go \| wc -l` |
| Provider doc folders | **100** (+ `PROGRESS.md` and `README.md` = 102 entries; the tree holds 100 folders, not 102) | `find rust/docs/providers -maxdepth 1 -type d \| wc -l` minus self |
| Provider doc folders with content | **100 of 100** — zero skeleton folders remain (PROGRESS.md's "35 of 100" is stale) | PROGRESS.md's own re-measure command |
| Software doc folders | **42** (41 inventory rows + `goose/`, which its own README documents as created outside the inventory); every folder holds all four docs | `find rust/docs/software -maxdepth 1 -type d` |
| Software behaviours.md lines | **4,206** across the 42 folders (matches PLUGIN-MCP-SURFACE.md and RECOVERY-REGISTRY-DESIGN.md) | `cat rust/docs/software/*/behaviours.md \| wc -l` |
| Prompt records | `PROMPTS.MD` 482 numbered prompts; `TOTAL-PROMPTS.MD` **939** `---`-separated blocks, all non-empty; `PROMPT-INSTRUCTION-MATRIX.md` **939** rows numbered 1..939, no duplicates, no gaps | block split + row extraction |
| Bridge LOC | `omega-bridge` src is now **13,066** lines (BRIDGE-SPEED-AUDIT's 8,990 was the 2026-12-13 snapshot) | `wc -l rust/crates/omega-bridge/src/*.rs` |

## 2. Prompt-record verification (task item 4)

Every check below was run, not sampled:

| Claim | Verdict |
|---|---|
| `PROMPT-INSTRUCTION-MATRIX.md` has one row per prompt, 939 rows, numbered 1..939 | **TRUE** — extracted all row numbers: 1..939 complete, zero duplicates, zero gaps |
| Row anchors match `TOTAL-PROMPTS.MD` block-for-block | **TRUE** — all 939 anchors match the first words of their `---`-separated block (prefix compare, whitespace-normalised) |
| `TOTAL-PROMPTS.MD` is the complete recovered record | **TRUE** — 939 non-empty blocks; the file carries no numbers of its own, so the matrix's "numbered exactly as that file numbers them" is positional (wording fixed) |
| Re-check coverage: 595 re-checked rows (recheck-1: 188, 2a: 94, 2c: 52, 2d: 42, 3a: 94, 3b: 94, 45: 31) | **TRUE** — data rows counted per file (comment `#` rows excluded); ranges match the matrix's audit-trail table |
| Every re-checked row's State matches its TSV verdict | **TRUE** — all 595 rows mapped through the verdict key with **one** exception: row 489 is classed `A / SUPERSEDED` while the key maps `SUPERSEDED → C / SUPERSEDED` (fixed) |
| The 344 UNVERIFIED rows have no re-check row | **TRUE** — zero overlap |
| Tally tables (231 DONE / 59 PARTIAL / 0 OPEN / 20 DEFERRED / 246 NOISE / 38 OUT-OF-SCOPE / 1 SUPERSEDED / 344 UNVERIFIED = 939) | **TRUE** — recounted from the rows themselves; sums and per-class counts match (row 489's class fix moves 1 from A to C inside the same 595) |
| First-audit chunks cover 939 prompts | **TRUE** — chunk-1..4 = 188 each, chunk-5 = 187 |

**Code defects named here: none.** The prompt record is internally consistent;
the only defect found was row 489's class letter and one wording imprecision.

## 3. AGENTS.md rules vs the code (task item 5)

Before this pass the file carried 57 numbered entries over 55 distinct numbers
(two duplicates: "29" twice, "55" twice) plus an unnumbered orphaned rule body
(the task brief said 54 rules). **Fixed 2026-12-16: the file now carries 58
uniquely numbered rules (1-58)** — the testing-side duplicate 29 became 58,
the operator-instructions duplicate 55 became 57, and rule 56's heading was
restored. Every external "rule 29" citation in the prompt record means the
work-division rule, which kept its number. Each rule's code citations were
grepped:

| Rule | Citation check | Verdict |
|---|---|---|
| 1 | `internal/installer/plan_linux.go` + `installer_test.go` exist; unit names match; Rust `omega-installer` emits the same three units | **HOLDS** |
| 2 | process rule, no code citation | **HOLDS** |
| 3 | Makefile `install` (atomic `.new`+rename, omega/Makefile:97-112); `acquireLockWait` in Go `cli.go` run path binds the bridge **before** the lock (cli.go:409 `startBridge` → :417 `acquireLockWait`); Rust mirrors it (cli.rs:905 `start_bridge` → :915 `acquire_lock_wait`, with the ordering comment citing Go); `lock_integration_test.go` exists | **HOLDS** |
| 4 | `PREFIX ?= $(HOME)/.local` (Makefile:21), `BINDIR ?= $(PREFIX)/bin` (:22), `INSTALL_DIR := $(DESTDIR)$(BINDIR)` (:24) — the rule's "Makefile:24" citation is exact | **HOLDS** |
| 5 | `unitIdentity` at `plan_linux.go:88` (exact); plist `EnvironmentVariables`/`UserName` in `plan_darwin.go` (:28/:110); `serviceEnvironment` in `plan_windows.go:33`; Rust `unit_identity` at `omega-installer/src/lib.rs:311` | **HOLDS** |
| 6 | review rule; examples (`:free` handling, rotation, shared writers) exist in both trees | **HOLDS** |
| 7 | `plan_linux.go`/`plan_darwin.go`/`plan_windows.go` all exist; Go `make crossbuild` covers 6 OS/arch pairs; Rust `install_plan` dispatches linux/darwin/windows via `cfg!` (lib.rs:271-281) | **HOLDS** |
| 8 | families are settings data (`defaults.rs`/`defaults.go` `providers.families`); no per-family code branches found in the discovery path | **HOLDS** |
| 9/32 | process rule (editor tools, no heredocs) | **HOLDS** |
| 10 | process rule | **HOLDS** |
| 11 | `bridgeRoutes`, `postOnly`, `handleNotFound`, `relayUpstreamBody` all in `omega/internal/bridge/bridge.go` (:494/:540/:530/:365) | **HOLDS** |
| 12 | `SeenAt`/`mergeRoster` in bridge.go+catalog.go; `unknownModelMessage` in bridge.go+anthropic.go; Rust roster TTL in `server.rs:56-72` | **HOLDS** |
| 13 | served-id/resolution shape: Rust `omega-bridge/src/server.rs` resolve + `catalog.rs` served_id (matrix row 395 cites the same); Go two-pass resolve exists | **HOLDS** |
| 14 | `isProviderTrouble`/`shortStandDown` in bridge.go; `surface_test.go` exists — at `omega/internal/bridge/surface_test.go` (the rule does not name a directory; citation correct); Rust per-(account,model) bench in omega-bridge | **HOLDS** |
| 15 | `?key=` accepted only on Gemini paths: Go `isGeminiPath` (bridge.go:472-475); Rust server.rs:1296 `route.starts_with("/v1beta/")` | **HOLDS** |
| 16 | `prepareChat`/`validateChatMessages` in bridge.go (Rust `prepare_chat` server.rs:1379) — **but** the Rust Gemini surface still builds `ChatCall` by hand (gemini.rs:901) and skips it; the Rust doc comment at server.rs:1375 claims "Every surface … translates its own request into this shape first", which is false for Gemini | **RULE HOLDS; CODE DEFECT CD-4** |
| 17 | `omega_upstream_model` annotation in both trees | **HOLDS** |
| 18 | `internal/updater/sign.go` exists; `update sign` subcommand exists (updatecmd.go:45); `updater.Apply` verifies the signature (apply.go:107 `verifyArtifactSignature`) | **HOLDS** |
| 19 | verify-before-apply: apply.go verifies checksum+signature before extract/replace | **HOLDS** |
| 20 | `update.public_key` setting + `config set` path exist | **HOLDS** |
| 21 | `internal/packaging` exists; `TestDebMaintainerScriptsLiveInControl` at `packaging_test.go` | **HOLDS** |
| 22 | `PROMPTS.MD` present, 482 numbered prompts, append-only record | **HOLDS** |
| 23/24/25 | process rules (this audit is rule 24/25 in action) | **HOLDS** |
| 26 | hermetic tests — **code defects**: `mediafix.rs:2106` still reads the real `HOME` first in discovery (PROJECT-DEFECT-AUDIT named it at :2097; still present). `omega-database`'s sqlite3-CLI dependency now **skips** properly (`sqlite3_available()` gate, lib.rs:43-60) — that older finding is fixed | **RULE HOLDS; CODE DEFECT CD-3** |
| 27 | Go `make crossbuild` (6 pairs + vet); Rust `verify-port.sh` cross-target check (NOTE-not-pass behaviour, lines 58-65) | **HOLDS** |
| 28 | process rule | **HOLDS** |
| 29 (testing) | process rule — but the number collides with the work-division 29 | **NUMBERING DEFECT D-AG-1** |
| 29 (work-division) | process rule; cited by matrix rows 1/461/483/489 | **HOLDS; D-AG-1** |
| 30-32 | process rules | **HOLDS** |
| 33 | `verify-port.sh` runs fmt, clippy, build, test, contract-present gates (lines 33-55) — matches the rule's enforcement text exactly; "Go binary is not a reference" recorded in the rule, README, BRIDGE-CONTRACT and the plan's 2026-12-12 section — **but** RUST-PORT-PLAN.md §1/§10 still said the Go tree is authoritative (fixed, D-PLAN-2) | **HOLDS** |
| 34/35 | safety rules; DEPLOY-READINESS.md (new, 2026-12-16) gates the next swap | **HOLDS** |
| 36 | "bridge binding before the cycle lock": Go cli.go:409→417 and Rust cli.rs:905→915 both bind first; no `sleep` in either startup path (media-mcp's 40 ms sleep removed, main.rs:176 comment) | **HOLDS** |
| 37 | `MemoryMax=512M` in the unit contract (INSTALLER-CONTRACT §6, live unit per DEPLOY-READINESS §0) | **HOLDS; see CD-2** for the in-binary `apply_memory_limit` no-op |
| 38 | `internal/autosvc/probe.go` + Rust probe path exist; **code defect**: `omega-feed/src/server.rs:631` `models_for_key` still returns a hand-written NVIDIA table with fabricated `healthy: true` | **RULE HOLDS; CODE DEFECT CD-1** |
| 39 | same as 38 for hardcoded entries | **HOLDS; CD-1** |
| 40 | writers merge only owned entries; `backup_and_write` + `.bak` exist (clients.rs, recover.rs:140) | **HOLDS** |
| 41 | `noteFailure`/`noteModelFailure` in Go bridge.go; Rust per-(account,model) bench | **HOLDS** |
| 42 | overload wait-and-retry: Go bridge busy-round logic; Rust 15 s short stand-down (BRIDGE-CONTRACT §4) | **HOLDS** |
| 43 | fully-benched 503 names account+until-time (BRIDGE-CONTRACT §4; Rust `limit_message`) | **HOLDS** |
| 44 | all providers populated into every software config: 8 Rust writers registered (clients.rs:1563-1598) | **HOLDS** |
| 45 | `<PROVIDER>_AGENT_<n>` discovery in both trees (env.go / omega-auth env.rs) | **HOLDS** |
| 46 | `mcp.enabled`, probe/registration/rotation/writer toggles exist in settings | **HOLDS** |
| 47 | `mediafix.rs` repair + `recover.rs` `.bak` revert + recovery registry (`omega-autosvc/src/recovery/`) | **HOLDS** |
| 48 | `TOTAL-PROMPTS.MD` + `PROMPT-BACKLOG.md` — the backlog is the 2026-12-10 Go-era tracker (482 prompts); the live tracker is `PROMPT-INSTRUCTION-MATRIX.md` (939). Backlog now carries a supersession note (D-BL-1) | **HOLDS** |
| 49 | process rule | **HOLDS** |
| 50 | process rule | **HOLDS** |
| 51 | `bridgemcp.rs` exists (the delivery mechanism) — but the cited corpus file `rust/verify/research/ACTIONABLE-STATUS-TABLE.md` **does not exist** | **FALSE CITATION, FIXED (D-AG-3)** |
| 52 | `RECOVERY-REGISTRY-DESIGN.md` exists; registry modules `recovery/{registry,adapters,runner,report,mcp}.rs` exist; `CONFIG-CORRUPT` verb with `Posture::Auto` at registry.rs (verbs()); three operator-action arms in mcp.rs | **HOLDS** |
| 53 | "Enforced by: the load check that precedes every heavy command" — **no load-average check exists anywhere** (`grep -rn "load_average\|loadavg\|/proc/loadavg"` over both trees: zero hits) | **FALSE ENFORCEMENT CLAIM, FIXED (D-AG-4); CODE GAP CD-6** |
| 54 | cross-platform rule; `verify-port.sh` cross-target check exists (NOTE behaviour); installer plans exist for all three OS in both trees | **HOLDS** |
| 55 (bridge) | `ensure_bridge_token` at `omega-settings/src/load.rs:70`; `bridge.enabled: true` default at `defaults.rs:196`; relaxed token validation in validate.rs | **HOLDS** |
| 55 (operator instructions, added 2026-12-16) | cites the `DEPLOY-READINESS.md` gate — exists at `rust/verify/research/DEPLOY-READINESS.md` | **HOLDS; NUMBER COLLISION D-AG-2** |
| 51/52/53 ordering | appear after 54/55/56 in the file | **ORDERING NOTE (cosmetic, left alone: renumbering would break every cross-reference in the matrix)** |
| 56 | `SERVICE_UNIT` (lib.rs:500) / `CONFIG_RECOVERY_UNIT` (lib.rs:545) exist; `ProtectSystem=full` + `ReadWritePaths` naming only the tool's own state/config (lib.rs:519-532); unit-content test asserts it (lib.rs:1951-1956) — **but** the rule's number and heading were destroyed by the 11:23 concurrent edit (its body dangles inside rule 55's enforcement paragraph) | **HEADING RESTORED (D-AG-5)** |

## 4. Cross-platform claims (task item 3)

| Doc claim | Code reality | Verdict |
|---|---|---|
| Root README: "linux/macOS/windows · amd64 + arm64" | Go Makefile `crossbuild`/`dist` cover 3 OS × 2 arch; Rust installer plans for all three; Rust Windows path compile-verification gap is recorded honestly in RUST-PORT-PLAN §12 (stale rustup target artifacts, NOTE not silent pass) | **TRUE** |
| AGENTS.md rule 7 (every feature on every platform) | `plan_linux.go`/`plan_darwin.go`/`plan_windows.go` + tests in Go; `linux_/darwin_/windows_install_plan` + 23 installer tests in Rust | **TRUE** |
| INSTALLER-CONTRACT §6-8 (systemd/launchd/schtasks contracts) | Rust `omega-installer` implements all three plans; `ProtectKernelTunables` spelled correctly (lib.rs:522 — the CONFORMANCE typo is fixed); sync unit carries no PATH line | **TRUE** |
| PARITY-AUDIT.md (Go-era) | Its ✅/⚠️/❌ matrix and "Remaining gaps" (sandboxing Linux-only, etc.) describe the frozen Go tree honestly; it is a record, not a present-tense claim about Rust | **TRUE as a record** |
| SETUP-GUIDE §3 (root required for system installs, `--user` without, Windows elevated) | matches installer privilege code both trees | **TRUE** |
| omega/AGENTS.md: "deploy/ — systemd **user** units" | `omega/deploy/systemd/*.service` carry `WantedBy=multi-user.target` / `timers.target` — they are **system** units | **FALSE, FIXED (D-OM-AG-1)** |
| DEPLOY-READINESS.md §0 (live unit matches SERVICE_UNIT shape) | consistent with `omega-installer` SERVICE_UNIT; live observation is its own, dated, read-only | **TRUE as recorded** |

## 5. Per-document findings and fixes

Verdict key: **TRUE** = every checked claim verified against code ·
**FIXED** = defect found and corrected in this pass · **RECORDED** = historical
snapshot whose present-tense framing was misleading; now carries a dated status
note instead of a rewrite (nothing deleted).

### Root

| Doc | Findings |
|---|---|
| `README.md` | **FIXED**: "39 crates" → 40 (D-RD-1). Everything else checked true: bridge :8091, three wire protocols, register syntax, `update verify` subcommand exists (updatecmd.go:47), Ed25519 `.sig` story, doc-table links all resolve, Docker file exists (`omega/docker-compose.yml`). |
| `AGENTS.md` | **FIXED**: D-AG-1 (duplicate rule 29 → testing-side rule renumbered 58; every external "rule 29" citation points at the work-division rule, which keeps its number), D-AG-2 (duplicate 55 → the new operator-instructions rule renumbered 57), D-AG-3 (rule 51 cited the nonexistent `ACTIONABLE-STATUS-TABLE.md`; now cites the corpus that exists), D-AG-4 (rule 53's enforcement claimed a load check that does not exist in either tree; the claim now says so and names the gap), D-AG-5 (rule 56's heading restored after the 11:23 concurrent edit orphaned its body). Rule-by-rule table in §3. |
| `RUST-PORT-PLAN.md` | **FIXED**: D-PLAN-1 (status line "not yet green" contradicted §12/2026-12-12), D-PLAN-2 (§header + §1.2 + §1.5 + §10 still made the Go tree the authoritative reference / byte-parity gate — contradicts rule 33 and the plan's own 2026-12-12 section; rewritten to the contract-docs-are-the-truth rule with the Go tree as divergence report), D-PLAN-3 ("30 330 lines" → 33,132 measured), D-PLAN-4 ("67-file daemon" / "40 Go files" → 68 files / 36 non-test measured), D-PLAN-5 (§12 test count 1,163 → 1,234 at 11:39 with the concurrent-edit caveat), D-PLAN-6 (§5.6 `limits.rs` and §7 Layer-4 `/v1/limits`: the limits HTTP surface was removed from the Go bridge in commit d746a77 and never existed in the Rust bridge; noted at both sites). §11 is already marked historical-with-supersession; §12's dated snapshots kept as records. |
| `TOTAL-PROMPTS.MD` | **TRUE** — 939 blocks, complete record. Untouched (append-only; adding a header would shift every anchor). |
| `PROMPTS.MD` | **TRUE** — 482 numbered prompts, matches its own header. Untouched (rule 22 append-only). |
| `PROMPT-INSTRUCTION-MATRIX.md` | **FIXED**: row 489 class A→C (the verdict key maps SUPERSEDED→C; the tally row follows), the "numbered exactly as that file numbers them" wording (the source file carries no numbers; numbering is positional), a re-check-currency note (row 491's named gap — `omega-provider-nvidia` placeholders — has since closed: 20 tests, zero placeholders, verified 2026-12-16), and an AGENTS.md-citation note (line citations are 2026-12-15-vintage; rule numbers govern). All 939 rows, anchors, verdicts, tallies and TSV cross-references verified (§2). **Cross-reference:** the sibling pass `rust/verify/audit/PROMPTS-BACKLOG-FINAL.md` (2026-12-16, written concurrently) re-audits all 939 prompts against the current tree and supersedes the matrix's State/Verdict columns where they disagree — it is the newer record for prompt states; this audit verified the matrix's internal consistency and its agreement with the recheck TSVs, not its verdicts against the post-11:38 tree. |
| `PROMPT-BACKLOG.md` | **FIXED**: D-BL-1 — added a dated supersession banner: it is the 2026-12-10 snapshot over the 482-prompt Go-era coverage reports; its "146 still open" is not current state; the live tracker is `PROMPT-INSTRUCTION-MATRIX.md`. Content kept as history. |
| `NEXT-BIG-THING.md` | **FIXED**: D-NBT-1 — its source line claimed `NEXT-BIG-THING.TXT` was "recovered verbatim in `TOTAL-PROMPTS.MD`". It was not: grep finds zero occurrences of the TXT's phrases ("100 of the top provided", "supper fast and parallel", "status codes of all the providers", "when the agents gather the config related files") anywhere in the 939 prompts. The claim now says so and points at the TXT (the real verbatim record) and at the recovery gap tracked as A2 of `rust/verify/audit/PROMPTS-BACKLOG-FINAL.md`. Everything else checked true: deliverables table, clarifications, doc-layout contract all match the tree (100 provider folders + 42 software folders exist as specified; `PROGRESS.md`, `software.40.md`, `software.40-sources.md`, `providers.100.md` all resolve). "the 41 named are the start" matches `software.40.md`'s 41 rows. |

### `rust/*.md`

| Doc | Findings |
|---|---|
| `BRIDGE-CONTRACT.md` | **TRUE** — every contract claim checked against `omega-bridge`: nine routes (server.rs:1114-1167), 404-before-auth, 413 over 32 MiB (server.rs:1084), health `{"status":"ok","models":N}` (server.rs:1116), `POST required` + Allow (server.rs:2088), `?key=` Gemini-only (server.rs:1296), roster TTL 24 h (server.rs:72), poison-recovering guards, per-connection threads, sanitize module. It is a normative requirement doc, and the code meets it except CD-5 (Gemini bypass) which the contract itself forbids — named, not fixed. |
| `CONFORMANCE-ANALYSIS.md` | **FIXED (rewrite)**: all 12 divergence rows were re-checked against the current tree and **all 12 are closed** — nine routes registered (server.rs:1123-1126 + gemini_model), full 9-entry `routes_json()` (server.rs:2113-2119), 404 before auth, 413 present, health carries `models`, `POST required` envelope, `?key=` accepted on Gemini, real upstream transport (`upstream.rs` ureq agent), `ProtectKernelTunables` spelled correctly, no extra PATH line in the sync unit, installer plans for all three OS (lib.rs:271-281), manifest `built_by` = `omega_version::string()` and `notes` omitempty honoured (main.rs:110-123). The doc was undated and read as current truth; it is now a dated re-audit with per-row evidence. |
| `COVERAGE-REPORT.md` | **FIXED**: D-CR-1 — per-crate counts re-measured at 11:43 WAT (omega-autosvc 364→417, omega-bridge 161→169, omega-settings 66→83, omega-database 23→24, the other 33 unchanged), workspace total 1,163→1,242, gap total +719→+798; Go column re-verified at 444 (the report's method counts `func Test…` excluding `TestMain` — 444 confirmed); lock facts (143/40/103) re-verified true. Timestamped with the concurrent-edit caveat. Its "workspace builds and its tests pass" is carried from the recorded gate runs (grep-only pass cannot re-run them; the report already says so). |
| `INSTALLER-CONTRACT.md` | **TRUE** — §6 unit contract matches `omega-installer` SERVICE_UNIT byte-for-byte in the checked directives (ProtectKernelTunables :522, ProtectSystem=full :519, ReadWritePaths :532, identity block :311); §7/§8 macOS/Windows contracts match `darwin_install_plan`/`windows_install_plan`; §3 bridge-before-lock matches both trees; §4 install locations match the Makefile. |
| `PACKAGING-CONTRACT.md` | **TRUE as a requirement doc** — naming (`omega_<version>_<os>_<arch>`), `.sha256`/`.sig` formats, deb layout, updater procedure all match the Go packager/updater and the Rust `omega-packaging`/`omega-updater`. The rpm "delegate to rpmbuild" row matches `rpm.rs`. Its reproducibility gap is code defect CD-7. |
| `PORT-GAP-ANALYSIS.md` | **FIXED**: D-PG-1 — added a dated supersession banner. Every gap it names is closed in the current tree (verified individually: `acquire_lock_wait` files.rs:146, roster TTL server.rs:56-72, `sanitize_tool_call_arguments` sanitize.rs:19, omega-mcp `sanitize_value/strip_controls`, all 8 client writers clients.rs:1563-1598, `cmd/api` has a real server, `omega-cmd-worker` is 1,555 lines with 13 tests, 38 of 40 crates carry tests). The snapshot body is kept as history; the banner names the current records. |
| `RUST-RISK-ANALYSIS.md` | **FIXED**: D-RR-1 — added a re-verification section: risks 1-7 and 9-10 closed with evidence (ffmpeg deadline+kill in ffprobe.rs, per-connection threads + catch_unwind in server.rs, database u16/fsync/rename-commit in pager.rs, jobs catch_unwind + Failed transition lib.rs:473-480, fsx double-fsync bracket in replace_unix.rs, per-watcher stamp, output capture via piped stdio); risk 8 **partially remains** (auth store.rs:60/67, metrics lib.rs:58/72/78, health lib.rs:75/80 still unwrap; the bridge itself has zero request-path unwraps); its "crates out of scope … stubs or do not compile" line is stale (memory/feed/mcp carry 26/37/61 tests). |

### `rust/verify/`

| Doc | Findings |
|---|---|
| `audit/BRIDGE-SPEED-AUDIT.md` | **FIXED**: D-BS-1 — re-verification note (2026-12-16): A2 keep-alive landed (`serve_keep_alive`, server.rs:1076); A6 warmup still has **no production caller** (grep: `warmup_within` reached only from tests); A10 chunked request bodies still not accepted, now documented as a decision at http.rs:107; crate grew 8,990 → 13,066 LOC. A1/A3/A4/A5/A7/A8/A9 states left as recorded except where verified. |
| `audit/FAILURE-BEHAVIOUR-AUDIT.md` | **FIXED**: D-FB-1 — "all 39 crates" → 40 (the audit's own scope line). The rest is a dated, self-declared snapshot with moving line numbers; spot checks confirm its headline patterns still hold (rate.rs:159 request-path unwrap still present; media-mcp sleep gone as it recorded; `Connection: close`→keep-alive since landed as its "not killed by design" note predicted). |
| `audit/PROJECT-DEFECT-AUDIT.md` | **FIXED**: D-PD-1 — "39 crates" → 40. D-PD-2 — State column re-verified for every TOP-15 row: #2 DONE (try_unwrap in `match`, main.rs:257), #3 DONE (interval read under short recovered guard, rate.rs:103-117), #4 DONE (no sleep; main.rs:176), #5 DONE (`is_elevated`/`elevated_probe`/`ensure_elevated` at lib.rs:1633/1704/1842, zero TODOs in the crate), #6 DONE (`refresh_account_tier` calls `lookup_account_tier` with the prober), #7 DONE (keep-alive: `write_to`/`write_to_terminal`, server.rs:522-533), #11 DONE (`deadline.max(SHUTDOWN_POLL_INTERVAL)`, cli.rs:1099), #14 DONE (`collect_reports` files by real index with a warn, service.rs:3398-3420). Still OPEN and verified: #8 (feed's hardcoded 12-model table, server.rs:631), #9 (Gemini bypasses `prepare_chat`, gemini.rs:901), #10 PARTIAL (`structuredContent` sanitised via `sanitize_value` but still uncapped, mcp/server.rs:256-270), #13 (`omega-cmd-api` still env-only `omega_config::load()`, main.rs:48), #15 (rpm spec iterates HashMaps, rpm.rs:239-249). D-PD-3 — per-crate notes updated: `omega-cmd-worker` "admitted stub" is stale (1,555 lines, 13 tests); `omega-database` sqlite3-CLI finding is fixed (tests skip via `sqlite3_available()`); the `omega-runtime` finding stands (see CD-2). The "could not determine without building" apply.rs item is closed by the recorded green build (omega-updater compiles, 52 tests). |
| `audit/prompts/*.tsv` | **TRUE** — 12 files, 1,553 lines, ranges and verdict vocabularies match the matrix's audit-trail table (verified row-by-row in §2). |
| `research/SOFTWARE-REPAIR-SURFACE.md` | **FIXED**: D-SR-1 — "102 folders" → 100 (the tree holds 100 provider folders; 102 is the entry count including `PROGRESS.md` and `README.md`). Its "41 external clients plus the host client" scope line is correct (42 folders). |
| `research/PLUGIN-MCP-SURFACE.md` | **TRUE** — its "42 folders, not 41; the 42nd is crush" count note matches the disk; "all 42 files, 4,206 lines" matches `wc -l` exactly. |
| `research/RECOVERY-REGISTRY-DESIGN.md` | **TRUE** — "100 folders" correct; the registry modules, the `CONFIG-CORRUPT` auto verb and the three operator-action arms all exist as described. |
| `research/RECOVERY-REMAINING-CLASSES.md` | **TRUE** — its citations (registry.rs verbs, runner.rs snapshot-first shape, mcp.rs:146-174 arms) verified against the current files. |
| `research/DEPLOY-READINESS.md` | **TRUE as recorded** (written 11:37 today by another agent, read-only method stated). One number corrected against a later measurement: its G4 table says 1,198 tests / settings 64; at 11:39 the tree held 1,234 / settings 82 — the doc now carries a measurement-time note instead of a rewrite (D-DR-1). Its parity-check finding is **verified true**: `parity-check.sh:7` defaults `GO_BIN=/usr/bin/omega-auto-services`, and per its own §0 that path is now the Rust release build, so the default is self-referential. |

### `rust/docs/`

| Doc | Findings |
|---|---|
| `providers/PROGRESS.md` | **FIXED**: D-PR-1 — its headline "35 of 100 folders carry content, 65 still hold only the skeleton header row" is stale: the file's own re-measure command now prints **zero** skeleton folders (all 100 carry content). Updated to the completed state with the measurement; the resume ledger is kept as the record of how it got there. |
| `software/README.md` | **FIXED**: D-SD-1 — the index lists 41 folders but 42 exist; `goose/` (created 2026-12-13 outside the inventory, per its own README) was missing. Added. |
| `providers/README.md` | **TRUE** — lists all 100 folders; all 100 exist with all four docs. |
| 100 provider folders × 4 docs, 42 software folders × 4 docs | **Structurally TRUE** — every folder holds `README.md`, `status-codes.md`, `messages.md`, `behaviours.md`; zero missing files. Spot-checked NVIDIA/OPENAI/VERCELAIGATEWAY/chatbox/junie content: citations are to the external platforms, dated, and internally consistent. `copilot_extra.md` is a dated appendix, consistent. |
| `configs/providers.100.md` / `software.40.md` / `software.40-sources.md` | **TRUE** — 100 provider rows, 41 software rows (the doc itself records the 41-vs-40 discrepancy honestly); referenced by the doc folders and the generator script, all resolve. |

### `omega/` and `omega/docs/`

| Doc | Findings |
|---|---|
| `omega/README.md` | **FIXED**: D-OM-1 — the `GET /v1/limits` route line: the limits HTTP surface was removed from the Go bridge (commit d746a77 "Remove the limits status surface") and never existed in the Rust bridge; the line described a mechanism the code no longer has. Removed (the `bridge limits` CLI subcommand still exists and is what the doc map should point at). D-OM-2 — "16 sections" → 17 (the `Settings` struct has 17 top-level fields, counted). D-OM-3 — the doc map cited `docs/INSTRUCTIONS-FULL.md`, which does not exist; replaced with the records that do (`TOTAL-PROMPTS.MD` + `PROMPT-INSTRUCTION-MATRIX.md`). All other claims checked true: families table vs `defaults.go`, build outputs, credential rules, client mechanisms, architecture map, state dir. |
| `omega/AGENTS.md` | **FIXED**: D-OM-AG-1 — "deploy/ — systemd **user** units": the shipped units carry `WantedBy=multi-user.target`/`timers.target` and are system units. D-OM-AG-2 — the "Sections:" list named 11 of the 17 settings sections; completed. Checked true: 4 binaries + subcommand list (incl. `bridge run\|mcp\|models\|limits` — the CLI subcommand exists even though the HTTP route is gone), feed :8090 (defaults.go:171), 19 MCP tools, update section behaviour, install flags (`--dry-run/--user/--no-timer/--bin`, cli.go:168-174). |
| `omega/docs/SETUP-GUIDE.md` | **TRUE** — family table matches `defaults.go`; `make build`/`make dist` targets exist; `install --dry-run` exists; `go test ./internal/autosvc/ -run TestConformance` target exists (`clientconf_test.go`); `docs/user/01..09` exist; api :8080, feed :8090, bridge :8091 all match defaults; Windows setup story matches `cmd/setup` + Makefile `SETUP_ENTRY=omega-setup.exe`. It documents the Go binary, which is a frozen record of the product the Go tree ships — not a claim about Rust. |
| `omega/docs/RELEASE-PLAYBOOK.md` | **FIXED**: D-RP-1 — Phase 4's `cp bin/omega-auto-services …` / `cp bin/omega-media-mcp …` / `cp bin/omega-api …` cite binaries `make build` does not produce: the Makefile builds `bin/auto-services`, `bin/media-mcp`, `bin/api`, `bin/worker` (no `omega-` prefix), while `make packages` consumes `bin/omega-<name>@amd64` staging names. The cp lines now name the real sources. The api line's "amd64 hosts only" comment was backwards — the Makefile passes `omega-api=…@amd64` when the host is **not** amd64 (`$(if $(filter amd64,$(GOARCH)),,…)`); corrected. D-RP-2 — post-release verification §3 probed the **bridge** at `127.0.0.1:8080` expecting `{"status":"healthy","service":"omega-production"}`: that body is the **api** binary's health (cmd/api/main.go:136) on :8080; the bridge listens on 8091 (defaults.go:286) and answers `{"status":"ok","models":N}` (bridge.go:603). Corrected to probe the bridge properly and note the api endpoint separately. Everything else checked true: dist artifact names (Makefile:217 `omega_${version}_${os}_${arch}`), `update keygen/sign/verify/check/apply/status` subcommands, `deploy/systemd` unit set, release.yml `v*` trigger, `--restart` flag (updatecmd.go:104), rollback story (`<binary>.previous`). |
| `omega/docs/user/08-install-update.md` | **FIXED**: D-U8-1 — both archive-name examples said `omega-auto-services_<version>_<os>_<arch>.tar.gz`; the Makefile names them `omega_<version>_<os>_<arch>` (Makefile:217) and `latest.json` carries the same name. Corrected in both places. Platform table, install commands, update flow, `version` output format (cli.go:44 prints String + Platform) all verified true. |
| `omega/docs/user/01..09` (rest) | **TRUE** (spot-checked every port/path/command claim): bridge :8091 everywhere, client config snippets match the writers, `sudo … install` story matches the installer, no `sudo make install` anywhere (rule 4 respected). |
| `omega/docs/TRACEABILITY.md` | **TRUE as a record** — Go-era instruction map, internally consistent with the frozen tree; its "phases 1–12" line describes what the log held at the time. |
| `omega/docs/INSTRUCTIONS-TRACKER.md` | **FIXED**: D-IT-1 — its source line cites `docs/INSTRUCTIONS-FULL.md`, which does not exist in the tree. Added a dated note: the source file is gone, the tracker is the 2026-12-08 Go-era record, and the live per-prompt record is `TOTAL-PROMPTS.MD` + `PROMPT-INSTRUCTION-MATRIX.md`. |
| `omega/docs/DOC-DRIFT-ANALYSIS.md` | **FIXED**: D-DD-1 — added a status note: the 12 corrections it recommended were verified against the frozen Go tree and **applied in this pass** (the eight PROMPT-COVERAGE items below plus the two AGENTS.md items it records as already applied); its own items 12-13 (plan said "38 members", `sign.rs` compile errors) are themselves now historical — the plan says 40 and `omega-updater` compiles with 52 tests. |
| `omega/docs/PROMPT-COVERAGE-1.md` | **FIXED**: D-PC1-1 — [14] "12 models loaded" → **11** (`configs/models.yaml` has 11 `  - id:` entries, counted). D-PC1-2 — [25] the seven MCP stub tools: cited lines 564/578/591/604/620/633/648 and error type `notImplementedError` are both wrong; the stubs return `errUnavailable` at tools.go:604/652/674/703/736/764/820 (each line verified). Corrected. |
| `omega/docs/PROMPT-COVERAGE-2.md` | **FIXED**: D-PC2-1 — [163] `mediafix.go:20-28;:413` → `sqliteDSN` is at :28 and `fixSession` at :420 (both verified). D-PC2-2 — [164] `:397-412` → `:420`. D-PC2-3 — [168] `configcmd.go:15` → `configUsage` is declared at :13-14 (:15 is its first body line). D-PC2-4 — [180] "bridge correctly reports `n_window` and `n_length`" citing `bridge/mcp.go:24`: no such fields exist anywhere in mcp.go; the catalog carries `ContextWindow`/`ContextLength` (catalog.go:77-78) with the ctxWindow preference at :279-281. Corrected. D-PC2-5 — [183] `poolside/laguna-xs-2.1` marked UNVERIFIED: it **is** in the verified map at state.go:782 with 262144. Corrected to verified. |
| `omega/docs/PROMPT-COVERAGE-3.md` | **FIXED**: D-PC3-1 — [324] "DeepAI was removed per Phase 14 … deepai-code writer exists in goose.go": false on both halves. `internal/autosvc/deepai.go` + `deepai_test.go` exist, `write-deepai` is a registered subcommand (cli.go:79, handler :185-187), and the writer lives in `deepai.go`, not `goose.go`. What was removed is the DeepAI **provider family** from settings defaults. Corrected. |
| `omega/docs/PARITY-AUDIT.md` | **TRUE as a record** — the matrix and gap list describe the frozen Go tree; its F-findings match the code cited (Makefile:258 api exclusion, deploy units, plan_windows identity). |
| `omega/docs/IMPLEMENTATION-LOG.md` | **TRUE as a record** — chronological phase log, newest at bottom; it is the Go-era build record and does not claim present Rust state. |
| `omega/docs/AUDIT-REPORTS.md` | **TRUE as a record** — verbatim sub-agent reports from the session DB, dated 2026-11-25..12-07, with remediation tracked in the implementation log. Its `/v1/limits` citations (report #2066 etc.) describe the bridge **as it was when the report was written**; the surface was removed afterwards (commit d746a77). Left as verbatim history — rewriting quoted audit output would falsify the record. |
| `omega/docs/CLIENT-SUPPORT-RESEARCH.md` | **TRUE as a record** — dated 2026-12-07 research dossier, method stated, sources cited per section. |
| `omega/docs/CONTEXT-MANAGEMENT.md` | **FIXED**: D-CM-1 — status line "implementation queued" is stale: the Rust port implements it (`omega-memory` `append`/`read`/`compact`/`search` at lib.rs:200/225/314/367; ledger tools registered in `bridgemcp.rs:416-452`). Note added. |
| `omega/docs/EXPANDED-CONTEXT.md` | **FIXED**: D-EC-1 — status line "research complete, no implementation started" is stale: Codex/Antigravity/Hermes writers exist in both trees (Go `clients.go`/`zed.go`; Rust `write_codex`/`write_antigravity`/`write_hermes` at clients.rs:2223/2028/3255). Note added. |
| `omega/docs/GO-TREE-ANALYSIS.md` | **TRUE as a record** — dated 2026-12-10 static-analysis/test-run snapshot of the Go tree; a record of what was run that day, not a present-tense claim. |

## 6. Code defects named, not fixed (this pass is docs-only; module bodies and
## manifests were not touched)

| # | Defect | Evidence | Rule |
|---|---|---|---|
| CD-1 | `omega-feed/src/server.rs:631` `models_for_key` returns a hand-written NVIDIA model table with fabricated `healthy: true` as the only source of `/v1/feed/models` | verified present | 6, 38, 39 |
| CD-2 | `omega-runtime`: `apply_memory_limit` parses and discards (lib.rs:8-14), `limits.rs` is not declared by `lib.rs` (dead), and the only caller does `let _ = apply_memory_limit(...)` (cmd-auto-services/main.rs:47). The daemon's in-binary memory bound is a no-op; the real cap is the unit's `MemoryMax=512M` | verified present | 37 |
| CD-3 | `omega-autosvc/src/mediafix.rs:2106` reads the real `HOME` first in session discovery — non-hermetic on a host with a live `~/.crush` (rule 26) | verified present | 26 |
| CD-4 | Rust Gemini surface builds `ChatCall` by hand (gemini.rs:901), skipping `prepare_chat`'s conversation validation and tool-call sanitisation; the `prepare_chat` doc comment (server.rs:1375) falsely claims "Every surface" goes through it | verified present | 16, 24 |
| CD-5 | Bridge warmup (`warmup_within`) has no production caller — startup never warms accounts (BRIDGE-SPEED-AUDIT A6) | verified: grep finds callers only in tests | contract §9 |
| CD-6 | Rule 53's load/memory check before heavy commands does not exist in either tree (zero `loadavg` hits) | verified absent | 53 |
| CD-7 | `omega-packaging/src/rpm.rs:239-249` iterates `HashMap`s when generating the spec — the rpm is not byte-reproducible | verified present | 18, 21 |
| CD-8 | Request-path lock unwraps remain outside the bridge: auth store.rs:60/67, metrics lib.rs:58/72/78, health lib.rs:75/80, middleware rate.rs:159 | verified present | 24 (risk doc R8) |
| CD-9 | `omega-mcp` `structuredContent` is sanitised but not capped (mcp/server.rs:256-270) | verified present | 37 |
| CD-10 | `omega-cmd-api` still uses env-only `omega_config::load()` (main.rs:48); `omega_config::from_settings` has no non-test caller | verified present | 46 |
| CD-11 | Chunked request bodies unsupported by the bridge (http.rs:107 documents the decision; Claude Code/Codex send them on large POSTs) | verified present | BRIDGE-SPEED A10 |
| CD-12 | Windows cross-compile of the Rust port was not verified on this host at the time of RUST-PORT-PLAN §12 (stale `x86_64-pc-windows-gnu` std artifacts); `verify-port.sh` reports it as a NOTE, not a pass. **Update:** the sibling pass `rust/verify/audit/CROSS-PLATFORM-VERIFICATION.md` (2026-12-16) installed the three gate targets via rustup and ran per-crate `cargo check`/`cargo test` on this host — it is the newer record for cross-platform compile status; this audit's own claim stands only for the window before that pass | recorded in RUST-PORT-PLAN §12 | 27, 54 |
| CD-13 | `parity-check.sh` default `GO_BIN=/usr/bin/omega-auto-services` is self-referential now that the live `/usr/bin` binary is the Rust build (DEPLOY-READINESS §0) | verified: parity-check.sh:7 + DEPLOY-READINESS md5 evidence | 33 |
| CD-14 | `verify-port.sh:37`'s clippy gate runs `cargo clippy --workspace --all-targets --offline` **without `-D warnings`**, so the "clippy at zero" the gate's own name and RUST-PORT-PLAN claim does not fail on warnings — a warning-laden build passes the gate (independently found by `FULL-ARCHITECTURE-REVIEW.md`; verified at verify-port.sh:37) | verified present | 33 |

## 7. Verdict summary

- **Documents audited:** 54 project-owned markdown documents (8 root incl.
  `PROMPT-BACKLOG.md` and `PROMPTS.MD`, 7 `rust/*.md`, 3 `rust/verify/audit`
  plus this file's subject set, 5 `rust/verify/research`, 3 `rust/docs`
  indexes/ledgers, 2 `omega/`, 16 `omega/docs`, 9 `omega/docs/user`), plus 568
  generated provider/software folder documents checked structurally (all four
  docs present in all 142 folders) and 12 prompt TSVs checked row-by-row.
- **Sibling documents that appeared during the pass** (written by concurrent
  agents, 11:37-11:50): `rust/verify/research/DEPLOY-READINESS.md`,
  `rust/verify/audit/FULL-ARCHITECTURE-REVIEW.md`,
  `rust/verify/audit/BRIDGE-ROUTING-DEEP-AUDIT.md`,
  `rust/verify/audit/CROSS-PLATFORM-VERIFICATION.md`,
  `rust/verify/audit/PROMPTS-BACKLOG-FINAL.md`. They were not in the task's
  file list at assignment; they were consistency-checked against this audit
  where they touch the same claims (FULL-ARCHITECTURE-REVIEW independently
  confirms the duplicate-rule-29 and phantom-citation defects fixed here;
  PROMPTS-BACKLOG-FINAL supersedes the matrix's State/Verdict columns and is
  the newer prompt-state record; CROSS-PLATFORM-VERIFICATION supersedes the
  Windows compile-verification status; DEPLOY-READINESS carries its own
  re-check note after this audit's numbering fixes). This audit's findings
  that they contradict are re-verified above (CD-4/CD-5 re-checked at 11:52
  after the sibling bridge fixes landed and still stand).
- **Claims checked:** ~240 distinct mechanism/number/citation claims (the
  rule-by-rule table alone carries 58 entries; the prompt record was verified
  exhaustively — 939 anchors, 595 verdicts, 8 tally cells).
- **Verdicts:** the large majority verified TRUE as written or as honestly
  dated records · **53 doc defects FIXED** in this pass (each listed with its
  fix in §5; nothing deleted silently — stale snapshots carry dated
  supersession notes with their content preserved) · **14 code defects NAMED**
  in §6 (not fixed — this pass is docs-only; module bodies, manifests and
  scripts were not touched).
- **Rule-24 bottom line:** every document that claimed a mechanism the code no
  longer has was either corrected in place or re-marked as a dated record;
  every number was re-measured (with measurement times, because the tree moved
  during the pass); every cross-platform claim was checked against platform
  code; the Go binary is no longer presented as the source of truth anywhere —
  RUST-PORT-PLAN §1/§10 now carry the rule-33 ruling, matching README,
  BRIDGE-CONTRACT, INSTALLER-CONTRACT and AGENTS.md.