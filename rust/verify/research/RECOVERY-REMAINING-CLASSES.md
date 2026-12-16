# Recovery — the 13 remaining classes as a build-ready spec

**Status:** research-only design. One adapter + one class per section, thinnest slice first, each proving its class's shape. No code changed, no cargo run, no client doc edited.
**Date:** 2026-12-16 · **Model:** stepfun-ai/step-5-preview.
**Contract:** `rust/verify/research/RECOVERY-REGISTRY-DESIGN.md` §1 (detector predicate, artifact, ordered admitted repairs, posture), §2 (adapter record), §3 (evidence invariant), §4 (auto-vs-user rule). **Builds on the existing shape:** `rust/crates/omega-autosvc/src/recovery/{registry,adapters,runner,report,mcp}.rs`.

## The ordered-step shape every verb below is written in

`CONFIG-CORRUPT` is the one implemented verb (`registry.rs:198-212`, `Posture::Auto`). Its ordered `Vec<Step>` is the template; every class below either reuses it, narrows it, or explains why it has no verb:

1. `Snapshot` → 2. `LockCheck` → 3. `RestoreNewestFirst` → 4. `ResetToDefault` → 5. `ReReadAndReValidate` → 6. `ReportManual`.

Rules the shape encodes, quoted from `runner.rs:1-15`: snapshot runs **FIRST** at the artifact's own mode (0600, original bytes) into the tool's quarantine (0700 root), because a provider `apiKey` rides in the same blob; `ReReadAndReValidate` runs **LAST** — the post-condition is "the bytes on disk parse and are whole", not "the write returned Ok"; a repair that fails it rolls back from the snapshot and reports. Steps a class does not license are dropped from its `Vec<Step>`, never run.

**Two facts that constrain all 13:**

- The three operator-action arms for `PROVIDER-QUOTA-EXHAUSTED`, `PROVIDER-ENDPOINT-DEAD` and `PATH-RELOCATED` **already exist** in `mcp.rs:146-174` (and are unit-tested at `mcp.rs:274-295`). They are generic today; each below names the per-client destination the docs give, to replace the generic tail.
- `runner.rs:78-81` finds the verb by hardcoding `FailureClass::ConfigCorrupt`, and `runner.rs`'s detection (lines 61-74) is a single inlined `is_whole` call for JSON. Landing any 2nd class first requires generalising both — see the build order. Every detect-only class below is cheap once that classifier exists; every verb class is sequential because it extends the step executor.
---

## 1. `STALE-BACKUP` — the second automatic licence (a new verb on the existing Chatbox adapter)

**Adapter(s).** No new adapter for the thinnest slice: `adapters::chatbox(home)` already exists (`adapters.rs:103-126`) and already names the backup set as `Backups { owned: true, pattern: "config-backup-", separator: '-' }`. The verb is added to it. Exact artifact set, per `chatbox/behaviours.md:15-24`: siblings of `<userData>/config.json` matching `configBackupFilenamePattern = /^config-backup-\d{4}-\d{2}-\d{2}T\d{2}_\d{2}_\d{2}\.\d{3}Z\.json$/` (the ISO colons are rewritten to `_`), across Linux `~/.config/xyz.chatboxapp.ce/`, macOS `~/Library/Application Support/xyz.chatboxapp.ce/`, Windows `%APPDATA%\xyz.chatboxapp.ce\`. The report-only variants that prove the class's other arm: claude-code `~/.claude/backups/.claude.json.corrupted.<timestamp>` (relocated by `CLAUDE_CONFIG_DIR`; "no documented pruning"), and zed `~/.config/zed/settings_backup.json` + `keymap_backup.json` (one generation, overwritten per write).

**Detector predicate:**
```
for entry in read_dir(parent_of(artifact)):
    if !matches(entry.name, adapter.backups.pattern): continue      // the client's own regex
    if parse_iso_infix_days(entry.name) < now - retention(adapter):
        FINDING(StaleBackup, entry)                                   // clause (a): older than retention
    else if adapter.backups.single_generation:
        FINDING(StaleBackup, entry, reason="single-generation, may be overwritten")
```
`retention(adapter)` returns the client's own rule (chatbox: latest-per-hour today/yesterday key `YYYY-MM-DD-HH`, latest-per-day from 30d-ago..yesterday key `YYYY-MM-DD`, delete beyond — `store-node.ts:159-238`). claude/zed carry no retention rule, so the detector only reports, never computes a prune.

**Verb — yes, the design's 2nd auto licence (§4).** New step `PruneUnderClientRule` — only in the client's own directory, only under the client's own rule, only files passing the client's deletion-safety trio (pattern-match AND resolved-path-is-the-expected-userData AND regular-file — `store-node.ts:214-231`); every deletion named in the report. Then `ReReadAndReValidate`, then `ReportManual`. Posture `Auto` **for chatbox only**. No `ResetToDefault`/`RestoreNewestFirst`, no lock-step: pruning a condemned tail never reads a backup as current.

**Operator-action string.** claude-code: *"Backups exist that no rule prunes: `~/.claude/backups/.claude.json.corrupted.<timestamp>` (under `$CLAUDE_CONFIG_DIR` if set). The tool did not delete them — they are the evidence of the failure that made them. Delete by hand if you no longer need the diagnosis. No configuration change was made."* zed: *"`~/.config/zed/settings_backup.json` is one generation, overwritten on every write; the tool never reads it as current, so a stale backup cannot masquerade as your settings. No configuration change was made."*

**Tests, each with its revert.**
- *A >30-day-old `config-backup-…` sibling is pruned; a 2-day-old one is kept.* Revert: drop the `retention()` parse of the ISO infix → the newest-per-hour survivor is deleted.
- *A file whose name does not match the regex is never pruned even when old.* Revert: match on `contains("config-backup-")` alone instead of the client's full regex → a crafted neighbour is deleted.
- *A prune targeting a symlink or a path outside `userData` is refused.* Revert: drop the regular-file + expected-path guards.
- *The inventory is snapshotted before any delete, so a prune that errors can be undone.* Revert: `PruneUnderClientRule` before `Snapshot`.
- *Negative: a claude `.corrupted.<timestamp>` set is reported but nothing is deleted.* Revert: treat "older than 30d" as licence for claude too.

**Genuinely unknown.** Chatbox's `clearBackups` bucket boundaries are read from `store-node.ts:159-238` but the exact "now" reference (wall clock vs the backup's own ISO infix) for the hourly bucket edge is not asserted; the prune rule must be re-derived from that source before shipping, not from this prose. Whether claude-code prunes `.corrupted.*` at all is undocumented.

---

## 2. `PLUGIN-MCP-BROKEN` — the repair direction on writers that already exist

**Adapter(s).** No new write path: the tool already writes MCP registrations for three clients — crush's `mcp add omega …` in the crushrc block (`clients.rs:1507-1519`), the merged `omega` entry in a settings doc's `mcpServers` map (`clients.rs:2373-2395`), and antigravity's `mcp_config.json` with a non-object-`mcpServers` guard (`clients.rs:2007-2070`). This class is the **read/repair** direction over those same artifacts. Per client, all from `PLUGIN-MCP-SURFACE.md`: crush `mcp` map in `~/.config/crush/crush.json`; claude `.mcp.json` (project) + `~/.claude.json` (user); codex `[mcp_servers.<name>]` in `~/.codex/config.toml`; cline `~/.cline/cline_mcp_settings.json`; cursor `~/.cursor/mcp.json`; windsurf `~/.codeium/windsurf/mcp_config.json` (key `serverUrl`); zed `context_servers`; gemini/qwen `mcpServers`; kiro `~/.kiro/settings/mcp.json`; junie `~/.junie/mcp/mcp.json`; amp `amp.mcpServers`; copilot-cli `~/.copilot/mcp-config.json`; jan `mcp_config.json`; goose `extensions:`; continue `mcpServers[]`; librechat `mcpServers`. 22 clients exhibit it; 25 of 42 are FILE-installable.

**Detector predicate:** `if e is stdio and which(e.command) is None and not is_file(e.command): FINDING(...,"command not resolvable")`; `if e is remote and parse_url(e.url).is_err(): FINDING(...,"unparseable URL")` (goose uses `uri`; windsurf `serverUrl`); `if e.type == "sse" and client is goose: FINDING(...,"goose has no SSE transport")`; and any recorded `blocked/failed/not_approved/awaiting_approval` class. `which()` is a PATH walk in the client's documented order (goose: `GOOSE_SEARCH_PATHS` → built-in → system `PATH`). No live spawn.

**Verb — no automatic verb; operator-toggled, disable-without-delete only (§2 step 2).** New step `DisableWithoutDelete` sets the client's own enablement flag — `disabled:true` crush/cline/kiro, `enabled:false` kilo, `mcp-server-enablement.json` tabnine, the tombstone API librechat — **never delete**. The single forbidden direction: never remove an entry the way copilot-cli auto-removes stale permission entries.

**Operator-action string.** FILE clients get the exact JSON the tool prepared to paste plus the verb (`claude mcp add-json`, `codex mcp add`, `droid mcp add`, `kiro-cli mcp add`, `q mcp add`, `jan cli mcp add`, `tabnine mcp add`); GUI clients get the exact dialog — JetBrains AI "Settings | Tools | AI Assistant | Model Context Protocol (MCP)", Msty "Toolbox → Tools → Add New Tool", Trae "Settings > MCP → Raw Config (JSON)", Void "no plaintext file — the encrypted `void.settingsServiceStorageII` blob". Repointing a dead **stdio binary** is a repair; repointing a dead **remote provider** is `PROVIDER-ENDPOINT-DEAD`, not this class.

**Tests, each with its revert.**
- *A stdio entry whose command is not on PATH is detected; one that is, is not.* Revert: drop the `which()` probe.
- *Malformed siblings survive: per-entry skip is honoured.* Revert: treat one bad entry as whole-file corruption.
- *Disable-without-delete: after the toggle the entry is still present with the flag set; nothing deleted.* Revert: implement it as a remove.
- *Negative: an `omega` entry the tool itself wrote and whose `<self>` is resolvable is never flagged.* Revert: flag registrations without re-resolving.

**Genuinely unknown.** trae's global/marketplace `mcp.json` internal format is undocumented (GUI-report only); copilot-chat/avante/codecompanion have no user-server MCP surface recorded; amp's remote definitions live behind the account API (FILE partial only); the copilot-cli enterprise allowlist and droid's empty-allowlist-blocks-all are reported as-is, never "repaired".

---

## 3. `PARTIAL-WRITE` — the truncated-tail case; shares CONFIG-CORRUPT's restore, adds the debris detector

**Adapter(s).** cline (debris): `<dataDir>/settings/providers.json` (+ `global-settings.json`, `cline_mcp_settings.json`, each overridable by `CLINE_*_PATH`; `~/.cline` on all three OSes), where the writer "stages to a **pid-unique temp file** then `renameSync`, then `chmod 0o600`"; MCP settings publish via a "pid/date/random temp file" with `fs.link` — the leftover temp is the debris. qwen-code: `.qwen/settings.json` whose failed parse is "preserved to `<path>.corrupted` (copy of the original bytes, same mode)" — the `.corrupted` sibling is the debris marker. The atomic-writer set that makes temp+rename non-observable: wave `AtomicWriteFile` + `configWriteLock`, zed `fs.atomic_write`, cline `atomicWriteFileSync` `wx`.

**Detector predicate:** truncated tail reuses `balanced_object` (`runner.rs:209-263`, `mod.rs:51-87`); the debris arm is new — a sibling matching the client's own temp glob, or a `<artifact>.corrupted` sibling. Distinguish from CONFIG-CORRUPT: a semantic-but-parseable file is neither.

**Verb — reuses the CONFIG-CORRUPT restore, report by default.** Posture **`Report`**, not `Auto`: temp+rename means no half-written file is observable, so the detector's target is the debris and the truncation that slipped through. New step `DebrisSweep` deletes **the tool's own leftover temps only**; a client staging temp the client may still be writing is reported, never deleted. The `.corrupted`/`.bad` evidence is **preserved**, never consumed — there is no auto prune here.

**Operator-action string.** qwen: *"Workspace `settings.json` failed to parse and qwen-code preserved it to `.qwen/settings.json.corrupted` and reset the live file to `{}`. The tool preserved the `.corrupted` copy rather than consuming it. To restore, copy it back by hand, or launch qwen-code so its own recovery runs. No configuration change was made."* cline debris: *"A leftover staging temp sits beside `<dataDir>/settings/providers.json`; readers treat a partial file as empty, so this is the corrupt-read risk engineered out. The tool left the client's temp alone. No configuration change was made."*

**Tests, each with its revert.**
- *A truncated `providers.json` is PARTIAL-WRITE, not CONFIG-CORRUPT.* Revert: drop the UnexpectedEof/brace-balance branch.
- *A leftover temp is reported as debris and never used as a restore source.* Revert: let `backups_newest_first` also enumerate temps.
- *A `.corrupted` sibling is reported-and-preserved, and the live file left exactly as it was.* Revert: consume it as the restore source — the "never consume the only copy" invariant fails.
- *Negative: an atomically-written whole config with no temp is neither detected nor touched.* Revert: flag any directory containing any `tmp`.

**Genuinely unknown.** The exact temp filename glob per client (cline's pid-unique/pid+date+random, and whether a `-wal`/`-shm` SQLite sidecar counts as debris) is asserted from function names, not a captured filename; the glob must be confirmed against a live `~/.cline` before the debris filter ships.

---

## 4. `LOCK-HELD` — a documented lock, with the pid-liveness probe

**Adapter(s).** kilo-code: the file lock keyed `config:global:${path.resolve(Global.Path.config)}` wrapping read-merge-write. crush: the single-connection file lock on `<root>/crush.db`. wave: the process-wide `configWriteLock`. codecompanionnvim: the concurrent-Copilot-token fetch flag + `vim.wait`. crush.db discovery: `~/.crush/crush.db`, `$XDG_DATA_HOME/crush/crush.db`, `$XDG_STATE_HOME/crush/crush.db`, and per project root `<root>/crush.db` + `<root>/.crush/crush.db` (`mediafix.rs:2140-2158`).

**Detector predicate:** read the lock artifact; `pid = parse_holder_pid(lock)`; `if pid != 0 and !pid_alive(pid): FINDING(LockHeld, reason="holder <pid> not alive")`. `pid_alive` is a `kill(pid, 0)` (or a `flock(LOCK_EX|LOCK_NB)` probe for a raw advisory lock). This is a detector only — the tool's own `LockCheck` step is what a *repair* takes; a stale client lock is never deleted.

**Verb — no write verb; the "verb" is refusal.** `LockCheck` is already step 2 of every verb. The behaviour: take the tool's own advisory lock, refuse the repair when a live holder exists, never delete a lock the tool did not create, report the stale one with the client's own recovery text. Posture **`Report` always.**

**Operator-action string.** kilo-code: *"The global config lock is held by a process that is no longer alive. Kilo's own stale-lock recovery is `Database is busy. Please try again in a moment.` — wait and re-run, or confirm no second kilo process holds `~/.config/kilo`. The tool did not delete the lock. No configuration change was made."* crush: *"A file lock prevents a second crush process on `<root>/crush.db`; the holder pid is not alive. Crush documents no behaviour for a lock left by a dead process — confirm no crush process remains and remove the lock by hand only if you are certain. The tool did not touch it."*

**Tests:** a lock whose holder pid is dead is reported, one alive is not (revert: make `pid_alive` always true); a repair refuses when the tool's own `acquire_lock_wait` finds a live holder and the bytes are untouched (revert: delete the client's lock to "make progress"); negative — no lock present → skipped, not failed.

**Genuinely unknown.** crush has **no documented stale-lock recovery**; whether wave's `configWriteLock` is a named OS file or an in-process `sync` primitive is not established.

---

## 5. `PROVIDER-ENDPOINT-DEAD` — offline, decided from the dead-provider READMEs

**Adapter(s).** The detector reads the custom-endpoint surface: goose `~/.config/goose/custom_providers/<id>.json` `base_url` (+ `GOOSE_PROVIDER__HOST`); codex `[model_providers.<id>]` in `~/.codex/config.toml`; jan `[providers.<name>].base_url`; chatbox `settings.providers.<id>.apiHost`; trae Settings > Models custom "request URL" (GUI, report only).

**Detector predicate:** `if dead_registry.contains_host(host(u)): FINDING(ProviderEndpointDead, reason=dead_registry.verbatim_note(family))`; `if recorded_error.status == 404 and body has no auth marker: FINDING(...)`. The dead-registry family wording, verbatim from `rust/docs/providers/<FAMILY>/README.md`: ANYSCALE "live probe returned 404 … service is sunset"; HYPERBOLIC "decommissioned" while "`GET /` returns 200"; GITHUBMODELS "Retired 30 July 2026 … the 200 is a plain-text `OK` health answer on *every* route"; LAMBDA "No DNS record exists".

**Verb — none; never rewrite a correct config because the endpoint behind it died.** Posture **`Report` always.** trae 4054 "The request of your custom model failed … verify that the relevant configuration is correct" is the canonical false positive a naive "repair the config" pass must not imitate.

**Operator-action string** quotes the registry's own words, then names the destination: goose *"remove or repoint `base_url` in `~/.config/goose/custom_providers/<id>.json` (or unset `GOOSE_PROVIDER__HOST`)"*; codex *"`[model_providers.<id>]` in `~/.codex/config.toml`"*; jan *"`[providers.<name>].base_url` in `~/.jan/config.toml`"*; chatbox *"`settings.providers.<id>.apiHost` in `<userData>/config.json`"*; trae *"Settings > Models custom request URL (GUI)"*. Closes with §4's "No configuration change was made and none would help."

**Tests:** a `base_url` whose host is in the dead set is flagged with the family's verbatim note (revert: derive the set from a live DNS probe — GITHUBMODELS and HYPERBOLIC answer 200 and would be wrongly cleared); a 404 is distinguished from a 401 (revert: fold 4xx into one branch); negative — a correct config pointing at a transiently-dead-but-alive endpoint is only reported (revert: implement repoint-on-detect).

**Genuinely unknown — the spec's biggest risk.** `provider-probes.json` is a probe-**caveat** list of three families, **not** a base-URL→dead map, and it omits ANYSCALE and LAMBDA entirely. The host→dead mapping must be newly derived from four READMEs that state it in prose, and a liveness/DNS-style check would wrongly clear the two that answer 200 — exactly what the caveat file warns against. The detector must be a pure base-URL-map against a newly-built dead set.

---

## 6. `ENV-CONFIG-INVALID` — detect-only; cite the coercion each client documents

**Adapter(s).** The `.env`/env surface of the no-config-file clients: anythingllm `.env`; open-webui `.env` at `BASE_DIR`; aider `.env` (home → git-root → cwd → `--env-file`); qwen-code `~/.env` / `~/.qwen/.env` (read by `preResolveHomeEnvOverrides`); wave part files (`$ENV:VAR`); zed proxy URL in `settings.json`. These have no config file to repair; the artifact is the variable and the effective value.

**Detector predicate:** for each `var` in `adapter.env_rows`, compute `eff = coercion(raw)` and emit when `coercion_fell_back(raw, eff)` — naming **the variable, the raw value and the coerced effective value**. A path-relocating variable routes to `PATH-RELOCATED`, never edited here.

**Verb — none (detect-only).** §1: "any edit is a settings change on the operator's toggle; path-relocating variables are forbidden outright." A `Verb` would still posture `Report`; nothing is written.

**Operator-action string** — open-webui *"`AUDIT_LOG_LEVEL` in `.env` at `BASE_DIR` was `<raw>`; the client coerced it to `NONE`, silently disabling audit logging. Set it to a valid level and restart. No configuration change was made."* anythingllm *"`ANYTHINGLLM_FETCH_TIMEOUT` is not a valid positive integer; effective value is the default 600000 ms. Fix it in `.env`. No configuration change was made."* This is §4's silent-degrader alarm: for the silent degraders the detection is the whole value of the tool.

**Tests:** a non-integer `ANYTHINGLLM_FETCH_TIMEOUT` is reported with the raw string AND the effective default (revert: compare only the effective value — the operator cannot see what they typed); a malformed-JSON env (→`{}`) is reported (revert: run the coercion without capturing the fallback); a `PATH-RELOCATED` variable is routed and never edited (revert: treat it as an ordinary coercion).

**Genuinely unknown.** The precise fallback value per variable is documented as prose rather than as a constant the tool can import; each `coercion` must be transcribed from the client's own parser and unit-pinned against `rust/configs/fixtures/<client>/` valid/invalid pairs before it acts.

---

## 7. `PROVIDER-QUOTA-EXHAUSTED` — detect-and-report only; the phrasing template is the whole value

**Adapter(s).** No client-side artifact ("the artifact is the account on the provider's side"). The adapter exists only to cite the client's own recorded error class. Families and their exact wording: claude-code's three 429s — spend-limit "marked `x-should-retry: false`", out-of-credits 429 (no overage-status header), and the throttle; cline Balance/SpendLimit/QuotaExceeded; kilo-code `insufficient_quota` "explicitly not retryable"; amazon-q `MonthlyLimitReached` + reset date + `/subscribe`; goose `CreditsExhausted` never retried; copilot-cli quota/additional-spend-limit "without being retried" (usage shown in `/usage`, refreshes after a rejection). The `mcp.rs:148-153` arm already exists and is tested.

**Detector predicate** (recorded classes only — the tool must never place a call to test a quota): `if rec.status == 402: FINDING(...)`; `if rec.code in {"insufficient_quota","insufficient_credits","usage_limit_reached","budget_exceeded"}: FINDING(...)`; `if rec.status == 429 and rec.headers.get("x-should-retry") == "false": FINDING(...)` — the spend-limit, not the throttle. Distinguished from a throttle (has overage-status / a honoured retry-after) and from 401/403 (CREDENTIAL-INVALID).

**Verb — none (§4: "This is the operator's named manual case").** Posture `Report`. Never retry, never silently switch accounts, never edit a config.

**Operator-action string** — the §4 template, with the per-client destination the docs give: amazon-q names the reset date, `/subscribe`, and the two-option text; tabnine names "the exact scope — you, your team, or your organization — and the metered unit"; jetbrains-ai lists five options including "Configure AI Assistant to use models from third-party providers". Closes verbatim with "No configuration change was made and none would help."

**Tests:** a 402 and a spend-limit 429 are classified quota, not throttle/credential (revert: key on status alone); the action string names the reset/subscribe destination and ends with the no-change sentence (revert: emit a bare failure); negative — a 429 carrying a valid overage-status/`retry-after` is a throttle (revert: classify every 429 as quota).

**Genuinely unknown.** Whether the probe/roster bookkeeping actually persists per-provider 402/429 bodies for every client to read back is not established in the recovery module today; the detector's input surface is a dependency on that existing bookkeeping.

---

## 8. `PATH-RELOCATED` — detect-and-report only; cite the relocation variable per client

**Adapter(s).** One relocation-var adapter per client; the artifact is the variable plus the effective root it resolves and the defaults it shadows. Verified: openhands `OH_PERSISTENCE_DIR` ("a relative value is honoured but **anchored to the import-time CWD** with a warning"); crush `--data-dir` / `CRUSH_DATA_DIR` relocating `.crush/`; claude-code `CLAUDE_CONFIG_DIR` ("also relocates settings, session history and plugins"); goose `GOOSE_PATH_ROOT` ("the whole config/data/state/plugins tree moves under it; must be absolute (relative values are ignored)"); qwen-code `QWEN_HOME` ("a one-time warning … nothing is auto-migrated"); copilot-cli `COPILOT_HOME`; cherry-studio `CHERRY_HOME` / `CS_DEV_USER_DATA_SUFFIX`; cline `CLINE_DATA_DIR > CLINE_DIR+"/data" > ~/.cline/data`; roo-code `customStoragePath` ("unusable → moves all task state").

**Detector predicate:** `for var in adapter.relocation_vars: if v is set: FINDING(PathRelocated, effective_root=client.resolve_root(v), shadows=adapter.default_roots)`. The resolved root is a legitimate input to artifact **discovery** (§1), so after reporting the sweep re-scopes other classes' artifact paths to it — but never writes there.

**Verb — none.** §1: "never follow a relocated root to write; never 'fix' the variable — a state migration, not a repair." The `mcp.rs:160-167` arm already exists.

**Operator-action string:** *"`OH_PERSISTENCE_DIR` relocates openhands' whole state tree to `<effective root>` (a relative value is anchored to the import-time CWD). Every other artifact now lives there. Remedy: `unset OH_PERSISTENCE_DIR` and restart, or migrate the tree by hand. Pointing a client at a different directory is a state migration, not a repair; no configuration change was made and none would help."* Same shape for `CRUSH_DATA_DIR`, `CLAUDE_CONFIG_DIR`, `GOOSE_PATH_ROOT`, `QWEN_HOME`, `COPILOT_HOME`, `CHERRY_HOME`, `CLINE_DATA_DIR`.

**Tests:** a set relocation var is reported with the effective root the client resolves (revert: report the raw string only — the "anchored to CWD" case is invisible); discovery follows the effective root to *find* artifacts while a repair refuses to *write* under it (revert: write under `eff`); negative — unset var → skipped.

**Genuinely unknown.** The design's §1 row lists "jan (data folder)" but no documented relocation env var for jan was found — the weakest citation in the class and a candidate to drop or re-source. openhands' import-time CWD is a process fact the daemon cannot reconstruct after the fact, so the reported root for a relative value is necessarily approximate.

---

## 9. `CREDENTIAL-INVALID` — detect-only, never write; cite the re-entry path per client

**Adapter(s).** The exact store, `shape` decides presence-check-only: gemini-cli keychain service `gemini-cli-api-key` entry `default-api-key`; codex `~/.codex/.credentials.json`; jan `<jan_data_folder>/provider_secrets.enc` (0600); cline `<dataDir>/settings/providers.json`; zed system keychain (never in `settings.json`); claude `apiKeyHelper` script. These are `keychain-entry`/`secret-store` — "can only be checked for presence and reported" (§2).

**Detector predicate** (recorded evidence, never a live probe): a keychain read returning null/error; a secret-store empty or undecryptable; a recorded 401/403/auth-denial. An identity-code denial (codex `runtime_assertion_invalid`) is terminal.

**Verb — none, never write/copy/migrate a credential, never blank an IDE property to make a client start.** Posture `Report` — always user-toggled. The warp rule ("credentials and OAuth state are never copied") and the codeium rule (blanking the property is a silent policy change) are the two cited reasons.

**Operator-action string** (the re-entry path each doc names): gemini-cli re-prompts, and `saveApiKey('')` deletes rather than saves; codex — a runtime-auth denial is terminal and "not repairable by retrying or by refreshing", re-run `codex login`, a 401 gets exactly one refresh+retry; claude's `apiKeyHelper` is re-run on a 401/403 within the retry budget; cline's empty-string secret is a delete. Ends with "No configuration change was made."

**Tests:** an empty/undecryptable store is detected by presence-check, never written (revert: implement a "repair" that blanks the store — the "never write a credential" invariant fails); a recorded 401 is CREDENTIAL-INVALID while a 404 is PROVIDER-ENDPOINT-DEAD (revert: fold auth + not-found into one branch); negative — a resolvable entry is not flagged and the tool never copies a token across a warp-style migration.

**Genuinely unknown.** The keychain read is host-bound (macOS Keychain / Win Credential Manager / Linux Secret Service); a std-only, cross-platform keychain *presence* probe is an external dependency the recovery module does not yet have — no such probe exists in `omega-autosvc` today, so this class ships report-only against on-disk secret-stores until one does.

---

## 10. `TRUST-APPROVAL-LOSS` — detect-only, never re-grant; cite the approval class per client

**Adapter(s).** copilot-cli directory approvals + safety-review/policy-granted approvals ("Option-2 approvals restored on resume; **directory approvals and safety-review/policy-granted approvals are not**"); droid approvals "bound to a **stable fingerprint of the server's transport configuration**"; amp workspace `awaiting approval`; junie's project-trust key in the OS keyring with an owner-only `authentication-key` fallback file; tabnine `~/.tabnine/agent/mcp-server-enablement.json`; kiro hot-reload reconciliation.

**Detector predicate:** `if trust_store missing: FINDING(...)`; `if trust_store.fingerprint != fingerprint(transport_config): FINDING(...,"bound fingerprint no longer matches transport config")`; a recorded `awaiting_approval`/`blocked_by_policy`/`server_not_approved`; and an approval class the client documents as not-restored-on-resume.

**Verb — none; never re-grant, never copy a trust marker between scopes or machines.** Posture `Report` — always.

**Operator-action string:** copilot-cli re-approve the directory (`--allow-all-paths`) or the tool for the session; droid re-approve via `/mcp` (approvals are bound to a fingerprint, so re-pointing a trusted name re-prompts); amp `amp mcp approve`; tabnine `tabnine mcp enable <name>`; junie trust the project so its integrity code matches the keychain trust key. "No configuration change was made."

**Tests:** a trust artifact whose fingerprint moved is reported, a matching one is not (revert: skip the fingerprint compare — the droid re-point case is invisible); never re-grant — the tool has no code path that writes a trust marker (revert: add an auto-approve — "an auto re-grant would be a silent policy change"); negative — an `awaiting approval` server is this class, not PLUGIN-MCP-BROKEN (revert: route it to the disable step, collapsing an approval gate into a broken registration).

**Genuinely unknown.** The "not-restored-on-resume" class is only concrete for copilot-cli; for kiro "hot reload reconciles only changed servers" the exact reconciliation scope is not established.

---

## 11. `SESSION-DB-CORRUPT` — the one licensed data-plane repair is crush.db's compare-and-swap; the other six only report

**Adapter(s).** crush (auto): `mediafix.rs`'s well-known set + rotating walk — `~/.crush/crush.db`, `$XDG_DATA_HOME/crush/crush.db`, `$XDG_STATE_HOME/crush/crush.db`, and per project `<root>/crush.db` + `<root>/.crush/crush.db`; `CRUSH_DB_WALK_BUDGET` 10s, `CRUSH_DB_WALK_DEPTH` 6, `SKIP_DIRS`, `DISCOVERY_CACHE_TTL` 60s, `MAX_SESSION_SCAN_ENTRIES` 20000, `max_db_bytes` default 268435456. Report-only: cline `<dataDir>/db/sessions.db`; kilo-code `kilo.db` (`KILO_DB`); copilot-cli `~/.copilot/session-store.db`; cherry-studio SQLite under `CHERRY_HOME`; continue `~/.continue/index/{index,docs,autocompleteCache}.sqlite` + `lancedb/`; msty's OPFS/web app-data.

**Detector predicate:** `if read_exact(db_path,16) != b"SQLite format 3\0": FINDING(...,"bad header")`; `if integrity_check(db) reports errors: FINDING(...)`; `if try_exclusive_lock(db) fails: FINDING(...,"locked")` (LOCK-HELD overlap); a recorded `cherry DATA_INCONSISTENT` / `kilo Database is busy`; and for crush, a media blob past threshold or a C0 control byte in a message part. The integrity check and row scan reuse `mediafix.rs` predicates. No rebuild.

**Verb — crush.db only, the design's 3rd auto licence.** Ordered: `Snapshot` (the **whole file**, not a row export — already bounded by `max_db_bytes`) → new `Step::RowCompareAndSwap` (the mediafix plan applied through the compare-and-swap `UPDATE messages SET parts = ? WHERE id = ? AND parts = ?`, so "a live session is never reverted") → `ReReadAndReValidate` → `ReportManual`. Posture `Auto` **for crush.db content only**; oversized DBs skipped. The other six have **no verb** — they report the client's own code.

**Operator-action string.** kilo-code `Database is busy. Please try again in a moment.` is lock contention; session data is portable via `kilo export`/`kilo import`. cherry-studio `DATA_INCONSISTENT` "requires investigation or data repair" and is not retryable; `MIGRATION_ERROR` means migration state is broken. copilot-cli's `session-store.db` has no documented recovery. msty's export/restore "replaces everything" so the tool must never trigger it. All end "No configuration change was made."

**Tests:** a crush.db with an oversized media blob is repaired via compare-and-swap and re-validated, and a live row rewritten between plan and write is not reverted (revert: make the UPDATE blind — the guard test fails); a DB over `max_db_bytes` is skipped (revert: drop the size gate); a cline/kilo/copilot-cli `sessions.db` is detected and only reported, never rebuilt or deleted (revert: implement rebuild); negative — a clean DB is untouched.

**Genuinely unknown.** cline's `sessions.db` schema, copilot-cli's `session-store.db` recovery, and msty's OPFS layout are only partly documented (every `SESSION-DB-CORRUPT` adapter for these ships as detect-and-report); crush's *file-level* corruption recovery is undocumented in Crush's own docs, so the header/integrity checks for crush.db have no client licence — they inform a report, not a repair.

---

## 12. `STATE-LOSS` — detect-only, never prune, never restore; cite the retention window per client

**Adapter(s).** The session/history store **and the setting that names the window**: gemini-cli `general.sessionRetention` (default `true`, `maxAge "30d"`); claude-code `cleanupPeriodDays` (default 30) in `settings.json`; tabnine `general.sessionRetention.{enabled,maxAge=30d,maxCount,minRetention=1d}`; jan `prune_threads` + per-project `thread_retention_days`/`max_threads`. The irreversible set, reported but never touched: cursor/windsurf checkpoint & revert stores ("Reverts are currently irreversible"), msty export/restore ("replaces everything").

**Detector predicate:** `win = client.retention_window(adapter)` — read from the setting that names it, so the report quotes the effective value; `if mtime(store) older than win: FINDING(StateLoss, window=win)`; and `if one_way_state_missing: FINDING(...)`. The mtime compare is exact for file-based transcript stores (gemini/claude/tabnine); DB-backed stores degrade to "existence + the client's own purge log".

**Verb — none.** §1: "never prune; never restore wholesale (msty); never trigger a one-way revert." Posture `Report` — always.

**Operator-action string:** *"… `general.sessionRetention.maxAge` (effective `<value>`) deletes gemini-cli sessions older than the window; the store fell out of it. To keep more, raise `maxAge`/set `general.sessionRetention.enabled=false` in `~/.gemini/settings.json` before the next launch — the client prunes by policy and the tool will not. No configuration change was made."* claude: `cleanupPeriodDays` in `~/.claude/settings.json`; tabnine: `general.sessionRetention.*`; jan: `prune_threads`/`thread_retention_days`/`max_threads` in the project `agent.toml`. For the irreversible set: *"Cursor's reverts are currently irreversible and are the only copy of the undo state; the tool never deletes or restores this store."*

**Tests:** a session older than the window is reported with the effective window value (revert: report without reading the setting — the operator cannot see the effective window); never prune — the tool has no delete path over a session store (revert: delete the aged store on its own schedule); the irreversible store is reported but the tool never triggers restore or deletes checkpoints (revert: trigger restore — "the destructive act, not the repair").

**Genuinely unknown.** "Absent vs older-than-window" requires a stable per-file mtime, which several stores lack (msty OPFS has no file mtime; continue's `sessions.json` list is the record). The predicate is exact only for file-based transcript stores.

---

## 13. `SCHEMA-DRIFT` — detect-only, never re-run a one-time migration; cite the marker per client

**Adapter(s).** The config **plus the migration marker**: continue `~/.continue/.migrations/<id>` ("the marker still exists, so it never reruns"); kilo-code `.bash-permission-migrated` + the one-time legacy-TOML import; goose `run_migrations`/`run_read_migrations` on load *and* write; chatbox `migrateSettings` ending in a strict Zod parse that **throws**; qwen-code V1→V2 legacy keys collected as warnings "not automatically migrated"; copilot-chat's `oldKey` migration that clears the old key.

**Detector predicate:** `if doc.version_marker < client.current_version: FINDING(...,"stale version marker")` (`configVersion`/`__version`/`$schema`); `if doc has legacy_key_shape: FINDING(...,"legacy key shape present")`; `if marker expected and (missing or present-but-failed): FINDING(...,"one-time migration marker absent/failed")`; `if chatbox and migrateSettings would throw: FINDING(...,"migration output no longer validates")`. `parse` here is the *tolerant* parse that distinguishes SCHEMA-DRIFT from CONFIG-CORRUPT: "a *semantic* failure is never CONFIG-CORRUPT".

**Verb — none.** §1: "never re-run a one-time migration; never delete the legacy file the migration left." Posture `Report` — always. The report names the exact keys and the migration the client would run.

**Operator-action string:** continue *"… a `.migrations/<id>` marker is present but the callback logged `Migration … failed`; the marker means it will **never rerun**, so the migration must be applied by hand (or the marker removed so the next launch retries). The tool did not touch `~/.continue/config.yaml` or the marker. No configuration change was made."* goose/kilo/chatbox: *"… the client migrates on next load/write; launch it to let the migration run. The tool did not re-run it — re-running a half-applied transform twice is the documented destructive act."*

**Tests:** a stale `$schema`/`configVersion`/`__version` is SCHEMA-DRIFT, not CONFIG-CORRUPT — it parses (revert: classify by parse failure only); a present-but-failed migration marker is reported and the migration never re-run (revert: delete the marker or re-run the callback — the "apply a half-applied transform twice" test fails); the legacy file a migration left is reported, never deleted; negative — a current-version config with no legacy keys is not flagged.

**Genuinely unknown.** The "current version" per client is a moving target read from each client's schema/migration source, not from the recovery module; "present-but-failed" is only directly observable for continue and is inferred for the others. Chatbox's exact strict-Zod throw condition depends on `migrateSettings` reaching `SettingsSchema.parse`, which the tool can only approximate without running the client.

---

## Closing — the build order that reaches a complete registry fastest without deferring the evidence invariant

**Foundation (must land first, and alone).** Generalise `runner.rs` from its inlined CONFIG-CORRUPT path (`runner.rs:61-74` detection, `:78-81` verb lookup) into (a) a per-artifact **classifier** returning `FailureClass`, and (b) a step executor that reads the class's `Verb` from `registry::verbs()` and runs its `Vec<Step>` in order — snapshot-first, re-read-and-re-validate-last, rollback-on-failed-post-condition, report-manual-fallback unchanged. Every one of the 310 passing tests must still pass and `auto-services repair` / MCP `recovery` must behave identically for Chatbox. Nothing else can safely land before this, and it must not be allowed to "temporarily" skip the snapshot or the re-validate for any class — those two clauses are the invariant, not per-class options.

**Then the parallel track (each touches a different file; independent adapters, detectors and operator-action arms).** All of these are **detection + report** work that does not extend the repair loop's step executor, so they land concurrently once the classifier exists:
- `adapters.rs` additions (additive fns, version-tolerant) — one per client per class: `STATE-LOSS`, `SCHEMA-DRIFT`, `CREDENTIAL-INVALID`, `TRUST-APPROVAL-LOSS`, `ENV-CONFIG-INVALID`, `PROVIDER-ENDPOINT-DEAD`, `PATH-RELOCATED`, and the report-only arms of `PLUGIN-MCP-BROKEN`, `PARTIAL-WRITE`, `SESSION-DB-CORRUPT`. Adding a client never rewrites another (§2).
- Detector predicates — each a pure function over on-disk bytes / recorded classes, added as a match arm to the classifier.
- `mcp.rs` / `report.rs` operator-action strings — the `PROVIDER-QUOTA`/`PROVIDER-ENDPOINT-DEAD`/`PATH-RELOCATED` arms already exist (`mcp.rs:146-174`); the rest are new `match` arms.

**Then the sequential track (each extends the repair loop's step executor — these are the verb classes, chained because they touch the same `Step` enum and the same executor in `runner.rs`):**
1. **`STALE-BACKUP`** first among them — a new verb on the *existing* chatbox adapter; it adds `Step::PruneUnderClientRule` and proves the second auto licence end-to-end with no new adapter (thinnest verb slice).
2. **`SESSION-DB-CORRUPT` crush.db** — adds `Step::RowCompareAndSwap` wired to the existing `mediafix.rs` compare-and-swap UPDATE; proves the third auto licence and the only data-plane repair. (The other six DBs are in the parallel track as report-only.)
3. **`PARTIAL-WRITE`** — extends the shared restore path with the debris detector and `Step::DebrisSweep`; sequenced after STALE-BACKUP because it reuses `RestoreNewestFirst` and the snapshot/rollback it just hardened.
4. **`LOCK-HELD`** — extends `Step::LockCheck` (already step 2 of every verb) with the pid-liveness probe; sequenced last-but-one because it mutates a step *every* verb runs.
5. **`PLUGIN-MCP-BROKEN`** — the operator-toggled `Step::DisableWithoutDelete` reuses the prefix; sequenced last because it exposes a write toggle and must inherit every invariant guard the earlier verb classes forced in.

Everything detect-only (classes 5, 6, 8, 9, 10, 12, 13 and the report arms) can be complete before any verb beyond CONFIG-CORRUPT ships — so the registry reaches "all 14 detected, reported, operator-actioned" fast, and the four verb classes arrive in the STALE-BACKUP → crush.db → PARTIAL-WRITE → LOCK-HELD → PLUGIN-MCP-BROKEN order. `pearai` stays `unresearched: true, artifacts: []` throughout.

### Report summary

- **Class count covered: 13** (every declared-but-verb-less class), plus the already-implemented `CONFIG-CORRUPT` as the template.
- **Which have verbs:** 3 carry an automatic licence — `CONFIG-CORRUPT` (done), **`STALE-BACKUP`** (auto prune, chatbox-only), **`SESSION-DB-CORRUPT`** (auto compare-and-swap, crush.db content only, reusing `mediafix.rs`). `PARTIAL-WRITE` has a *report-posture* verb reusing CONFIG-CORRUPT's restore plus a debris-only step (operator-toggled); `PLUGIN-MCP-BROKEN` has an operator-toggled disable-without-delete step. The remaining nine are **detect-only / report** with no write verb — matching §4's "3 classes carry a bounded automatic-repair licence; 11 are detect-and-report".
- **Build order:** foundation classifier/step-executor refactor first (sequential, alone); then the detect-only classes in parallel (independent adapters, detectors, operator-action arms across `adapters.rs`, the classifier, and `mcp.rs`/`report.rs`); then the verb classes sequentially — `STALE-BACKUP` → `SESSION-DB-CORRUPT` (crush.db) → `PARTIAL-WRITE` → `LOCK-HELD` → `PLUGIN-MCP-BROKEN` — because each extends the shared `Step` enum and `runner.rs`'s step executor. The evidence invariant (snapshot-first, re-read-and-re-validate-last, never-consume-only-copy, never-write-unparseable) is not deferrable past the foundation.
- **The one thing in this spec most likely to be wrong:** the `PROVIDER-ENDPOINT-DEAD` detector's data source. `provider-probes.json` — the only machine-readable file — is a probe-**caveat** list (three families), **not** a base-URL→dead map, and it omits ANYSCALE and LAMBDA entirely. A build that assumes a ready-made dead-provider registry exists will be wrong: the host→dead mapping must be newly derived from four READMEs that state it in prose, and because GITHUBMODELS and HYPERBOLIC answer 200 on `GET /`, a liveness/DNS-style check would wrongly clear them — exactly what the caveat file warns against. The detector must be a pure base-URL-map against a newly-built dead set. (Honourable mention: the `PATH-RELOCATED` "jan (data folder)" citation, which could not be substantiated from `jan/behaviours.md` — the second-weakest row and a candidate to drop or re-source.)
