# Implementation log

Chronological record of every instruction received and every step taken, with
verification notes. Newest phases at the bottom. Kept up to date as work
proceeds (instruction from the user: document every step of the way and every
instruction properly).

---

## Phase 1 — Token Harbor accounts wired into every client

Instructions: "this key is for token harbor, set it up but only the free models",
then four more keys, then "nvidia5 not tokenharbor", "context handling and
thinking level needs work", "add it for zeditor", "the zed configuration is still
not perfect", "it should show the models".

Steps:

- Added the Token Harbor provider to Crush (`~/.config/crush/crushrc`), the pi
  agent dir (`~/.pi/agent/models.json` + `auth.json`) and Zed
  (`~/.config/zed/settings.json`), following the existing multi-account pattern.
- Discovered the deepai-code app rewrites its own `models.json`; a pi agent dir appeared to be the durable target. (The whole pi/DeepAI writer was removed in Phase 12 at the user's request.)
- Found Zed ignores a flat `language_models.<name>`; a custom provider must nest
  under `language_models.openai_compatible.<name>`. Fixed.
- Fetched the live catalog for context/thinking/price: `context_length`,
  `reasoning.can_disable`, `pricing`, `label`, `max_output_tokens`.
- Free-tier rules and rate limits documented (60/min, 1,800/h per account,
  4 MB request cap, 7-day free allowance).
- Nvidia5 added alongside nvidia1-4.

Verification: `crush models` shows all providers; live completions passed;
Zed JSON validated.

## Phase 2 — "No external runners, everything in the Go project"

Instructions: remove the external sync script, implement in the Go project;
agents may only use Token Harbor free models.

Steps:

- Deleted `~/bin/sync-llm-providers.py` and the deepai extension hack; moved the
  logic into `internal/autosvc` (prober, free-only catalog selection, writers).
- Added `FreeOnly` catalog filtering, `--thinking toggleable` (later `always`),
  label-driven `--name`, per-provider base URLs in the pi writer, a Zed writer
  (`write-zed`) and `nvidia5` provider support.
- `write-rc` / `write-zed` subcommands (the pi/DeepAI writer added here was removed later); daemon runs the writers.

Verification: daemon cycle probed all accounts and wrote configs; tests added.

## Phase 3 — Credentials in the environment with unique, validated names

Instructions: move every key to `~/.zshrc` as `<FAMILY>_AGENT_<N>`, make the tool
read providers from the env on all platforms, handle every edge case (wrong,
broken, duplicated keys).

Steps:

- `internal/autosvc/env.go`: numbering scan with gaps, quote/whitespace
  normalisation, key-prefix validation (`nvapi-`, `thk_`), duplicate rejection,
  per-family disable switch, legacy key-file fallback, `OMEGA_KEYS_FILE`,
  shell-rc parsing restricted to credential variables.
- Wrote the ten export lines into `~/.zshrc`; deleted the legacy `*.env` files;
  scrubbed stale key entries from `~/.local/share/crush/crush.json`.
- Rewrote `crushrc` as env loops with a shell-rc fallback (works even in a shell
  that never sourced the profile).
- `crushrc`/daemon verified: 100 provider-model rows, 10 pi providers, 10 Zed
  providers.

## Phase 4 — Cross-platform hardening and audits

Instructions: production-ready on Linux/macOS/Windows; then a plan agent +
implementation; then bug/perf audits.

Steps:

- Build-tagged file lock (`flock` / `LockFileEx`), `replaceFile` with Windows
  read-only/sharing-violation retries, pure-Go `modernc.org/sqlite`, per-OS Zed
  path, Windows-safe permission checks.
- `make crossbuild` (6 OS/arch pairs, CGO off) + cross `go vet`; CI job; deploy
  templates for systemd/launchd/Task Scheduler.
- Audit fixes: feed chat-proxy auth + constant-time compare, retry body rewind,
  transient errors no longer kill keys, media-fix signature validation + image
  threshold + DSN escaping + cache keying, per-model exponential backoff,
  excluded-model filtering, log level wiring, `once` exit semantics, subcommand
  locks, atomic-replace safety.

Verification: full suite + race, cross-builds, scoped linters to zero on new code.

## Phase 5 — Runtime configuration system

Instructions: a professional config system with every runtime value, defaults
retained, instant regeneration, live reload; then "the configs are empty" and
"thinking was turned off".

Steps:

- `internal/settings`: defaults → file → env precedence, strict unknown-field
  rejection, aggregated validation, atomic 0600 save, polling watcher with
  invalid-edit rejection.
- `config` CLI (`path/show/init/get/set/unset/validate/reset-defaults`), strict
  value coercion, dot-path edits with default fallback on unset.
- Daemon live reload applies intervals, timeouts, concurrency, media fix,
  writers, providers and logging without a restart.
- `internal/config` (api/worker/media-mcp) reads the same file when present.
- Generated `~/.config/omega/settings.json`; preserved prior service defaults.
- Thinking fix: `--thinking always` (a `toggleable` flag had let a session
  toggle reasoning off silently).

Verification: live reload observed in logs, settings lint clean, tests green.

## Phase 6 — Releases, self-update, privileged install

Instructions: production executables for all platforms, install/execute with
admin rights, auto-updating from a GitHub release manifest without interrupting
execution.

Steps:

- `internal/version` + ldflags; `make dist` builds 6 archives, `.sha256` files
  and `latest.json` via `cmd/release-manifest`; `.github/workflows/release.yml`
  on `v*` tags; CI runs `make dist`.
- `internal/updater`: manifest (own shape or GitHub API), semver compare,
  mandatory sha256, archive extraction, `.previous` snapshot, atomic replace,
  re-exec (Unix `syscall.Exec`, Windows rename + child), `update check|apply|status`
  and a daemon-side check that only runs between cycles.
- `internal/installer`: privileged install/uninstall with plans (systemd units +
  sync timer, launchd plists, `sc.exe` + scheduled task), root/Administrator
  enforcement, `--dry-run`, `--user`.

Verification: E2E update from a local release server (devel → 1.0.0 with checksum
and backup) and a live daemon that re-execed itself on the same PID.

## Phase 7 — Three new clients: research first

Instructions: add Codex CLI, Antigravity and Hermes CLI support with their native
providers; research extensively first; expand the instruction's context before
any implementation; use todos; document everything.

Steps:

- Wrote `docs/EXPANDED-CONTEXT.md` (the bigger picture, constraints, open
  questions) and `docs/CLIENT-SUPPORT-RESEARCH.md` (per-client facts with
  sources).
- Findings: Codex (`~/.codex/config.toml`, `[model_providers.x]` with
  `base_url`/`env_key`/`wire_api`, `[mcp_servers.*]`, profiles, Windows path);
  Hermes (`~/.hermes/config.yaml` `providers.<name>` dict + `.env`,
  `model.provider/default`, `mcp_servers`); Antigravity (CLI `agy`,
  `~/.gemini/antigravity-cli/settings.json`, MCP `~/.gemini/config/mcp_config.json`,
  Gemini-only: `modelProvider: "gemini"` + `GEMINI_API_KEY` + `customModelsConfig`
  `gemini-api://<base_url>/models/<model>` + `GOOGLE_GEMINI_BASE_URL`; enterprise
  `AGY_LLM_GATEWAY_*`; App/IDE have no custom endpoint).
- Two delegated research agents failed because the Token Harbor `:free` allowance
  on their accounts was exhausted by earlier probing; a third (Antigravity) later
  succeeded and is folded into the research doc.

## Phase 8 — Unique env names, bridge, tier detection, marking, rotation

Instructions: ensure unique/correct provider env names; build a production,
fast, multithreaded MCP server in our tool for clients that cannot take custom
providers (also toggleable for clients that can); detect whether a key is pro so
models can be marked free/pro like the `:free` convention (free keys register
free models only; configurable to register both); rotate multiple keys per model
until usage limits are exhausted.

Steps taken so far:

- `docs/EXPANDED-CONTEXT.md` v2 appended with the requirements and the decisions
  taken (bridge bind/port/token, family-qualified model ids, `least_used`
  rotation default, tier probe cadence, MCP registration plan).
- Settings: new `bridge` section, `providers.models` policy
  (`free_only`/`all`), `providers.tier_recheck_interval`, per-family `tier_url`
  and `free_suffix`; env overrides and validation for all of them.
- Tier detection: `internal/autosvc/tier.go` probes Token Harbor's
  `GET /api/cli/free-tier` (plan_name, on_plan, plan_used_pct, plan_exhausted,
  used_pct, exhausted, models, models_enabled, reset_at) and persists per-account
  state (`<provider>.account.json`, 0600). NVIDIA is free by definition.
- Model marking: catalog now records free models; `ModelState.Free` persists it;
  registration policy filters paid models out on free accounts (and honours
  `models: all` on paid accounts); labels get a `(Free)` marker where the id
  lacks a `:free` suffix.
- Verified: `go test ./internal/autosvc ./internal/settings` green.

Pending from this instruction: the bridge HTTP/MCP server with per-model
rotation, the Gemini-compatible surface for Antigravity, MCP registration
writers for the three clients, and tests for rotation eligibility.

## Phase 9 — Context management (PROGRESS.md + compaction)

Instructions: research better context management to cut token cost; a hidden,
unique PROGRESS.md for the MCP that the agent can read to remember; compact the
live context after a number of requests so nothing is lost but the unnecessary is
dropped, materially shrinking the window; design the system prompt for it;
research deeply, document each step, expand the idea; implement it in our MCP.

Steps taken so far:

- Read Anthropic's "Effective context engineering for AI agents" (compaction,
  structured note-taking, sub-agents; context-rot references) plus the MCP memory
  pattern.
- Wrote `docs/CONTEXT-MANAGEMENT.md`: evidence, requirements, artifact layout
  (`.omega/progress/PROGRESS-<session>.md`, checkpoints, index), ledger schema
  with stable ids, compaction triggers/algorithm/invariants, system-prompt block,
  the six MCP tools, the `memory` settings section, a step-by-step implementation
  plan, and risks.
- This log created to satisfy "document every step of the way and every
  instruction properly".

Pending: implement `internal/memory`, wire the MCP tools, the system-prompt
injection, tests and docs updates.

---

## Documentation set

| File | Purpose |
|---|---|
| `docs/EXPANDED-CONTEXT.md` | expanded instruction context, decisions, open questions |
| `docs/CLIENT-SUPPORT-RESEARCH.md` | per-client research with sources and writer proposals |
| `docs/CONTEXT-MANAGEMENT.md` | context-management research, design and step plan |
| `docs/IMPLEMENTATION-LOG.md` | this chronological record |
| `AGENTS.md` | living codebase/operating notes (settings, updater, installer, writers) |
| `deploy/README.md` | install, scheduling and self-update instructions |
## Phase 10 — Real-time limit tracking (models + keys)

Instruction: the always-running tool must know when a model or an API key hits
its limit, update the configs, keep monitoring until the limit lifts, and the
MCP/bridge must use that state for rotation.

Steps:

- `settings.limits`: enabled, monitor interval, model/account cooldowns,
  honour Retry-After, drop-limited-models.
- Probe layer records 429/402/503 observations with Retry-After
  (`Prober.Limits()`), and the service persists per-model
  `LimitKind/LimitUntil/LimitReason`; account-level quota limits come from the
  tier endpoint (`exhausted`, `plan_exhausted`, `reset_at`).
- Allowlist writer suppresses limited models (`# limited model ...`), and a new
  daemon ticker (`RunLimitRecheck`) re-probes only limited models/accounts,
  clears what recovered, rewrites configs, and keeps repeating until lifted.
- Verified: fake-429 cycle records a rate limit; recheck with a healthy upstream
  clears it and restores the model; tier probe detects plan/quota and reset.

## Phase 11 — Context management for the MCP (PROGRESS.md + compaction)

Instruction: research better context management to cut token cost; hidden,
unique PROGRESS.md the agent can re-read; compact after N requests without
losing anything; design the system prompt; implement it in our MCP.

Steps:

- Research recorded in `docs/CONTEXT-MANAGEMENT.md` (Anthropic context
  engineering: compaction, structured note-taking, sub-agents, context rot).
- `internal/memory`: `.omega/` (0700, self-ignored) with
  `progress/PROGRESS-<session>.md` (append-only ledger, stable ids D/F/Q/E/CP,
  redaction, atomic writes, per-session locks), structured checkpoints under
  `summaries/`, digest builder, status triggers (turns/tokens/window %), search
  across ledger + checkpoints, invariant check that nothing supplied was lost.
- `settings.memory` (enabled, dir, compaction knobs, strategy, redaction) with
  env overrides; wired into `internal/config` and `cmd/media-mcp`.
- MCP tools: `memory_instructions`, `progress_read`, `progress_append`,
  `progress_set_goal`, `context_compact`, `memory_search`, `context_status`.
- Note: an MCP server cannot rewrite a client's conversation window; the tools
  provide the durable half (ledger + checkpoint + digest + triggers), and the
  instructions block tells the agent to read/append/compact.
- Verified: ids/redaction/atomicity, checkpoint loss invariants, search after
  compaction, concurrent appends under `-race`.

## Phase 12 — Bridge, client writers, and the 401 diagnosis

Instruction: unique provider env names; a production, fast, multithreaded MCP
server for clients that cannot use custom providers (toggleable elsewhere); key
tier detection with free/pro model marking; rotate keys per model until limits;
then: fix "unauthorized access on every run", keep all keys in ~/.zshrc, and the
MCP is only for clients without custom providers (Crush has native providers).

Steps:

- Diagnosed the 401s: `~/.local/share/crush/crush.json` still carried nvidia1-4
  provider entries whose `api_key` referenced the retired
  `$NVIDIA_NIM_API_KEY*` variables. That file merges last, so the providers lost
  their keys. Removed the stale entries; crushrc (env-based) is authoritative
  again. Verified `crush run` on tokenharbor5, tokenharbor2 and nvidia1.
- Key inventory: all ten env keys authenticate. Free allowance status:
  tok1/tok3/tok4 exhausted (reset 14 Dec), tok2 borderline, tok5 active (39%).
  Added client-facing aliases in `~/.zshrc`: `NVIDIA_API_KEY[_N]`,
  `TOKENHARBOR_API_KEY[_N]` (unique per account).
- `internal/bridge`: OpenAI `/v1/models` + `/v1/chat/completions`, Gemini
  `/v1beta/models` + `:generateContent`/`:streamGenerateContent`, `/v1/limits`,
  `/healthz`; token auth (Bearer, x-goog-api-key, ?key); per-model account
  rotation (least_used/round_robin/sticky) with tier/limit eligibility from the
  persisted state, cooldowns on 429/403; catalog refresh (free/paid policy,
  exhaustion-aware); MCP server with `list_models`, `chat`, `limits_status` plus
  the memory tools. CLI: `bridge run|mcp|models|limits`; the daemon starts it
  when `settings.bridge.enabled`.
- `settings.clients` + writers: Codex `config.toml` managed block
  (`[model_providers.*]`, `env_key`, `wire_api`), Hermes `config.yaml` providers
  with `${VAR}` refs + `.env` seeding, Antigravity `mcp_config.json`
  (`mcpServers.omega` -> `bridge mcp`) and optional Gemini-compatible
  `customModelsConfig` for the CLI; unique env-name validation; merge-only with
  backups and idempotency; `write-codex|write-hermes|write-antigravity`.
- MCP scope decision (per the user): the bridge/MCP is for clients without custom
  provider support (Antigravity App/IDE; CLI via the Gemini surface). Crush,
  pi, Zed, Codex and Hermes keep native providers; MCP registration is optional
  for them.
- Verified: bridge smoke (models 36, OpenAI chat `BRIDGE`, Gemini `GEMINI`,
  limits 10 accounts), writer smoke (Codex/Hermes/Antigravity files produced and
  merged), full suite green.

## Phase 13 — Provider-specific hardening and the user guide

Instructions: remember providers differ, apply provider-specific fixes wherever
possible; write documentation a user can read and understand perfectly with
visual clarity; revisit every instruction and improve what is lacking.

Steps:

- Provider capability flags on families: `has_pricing`, `wire_api`,
  `free_models_field` (alongside `tier_url`, `free_suffix`). Free/paid
  classification no longer guesses: no pricing means the family is free (NVIDIA),
  pricing/suffix means mixed (Token Harbor).
- Per-key gating is now precise: `models_enabled=false` blocks free models for
  that account, and when the tier endpoint lists the exact free model ids the key
  may call, models outside that list are skipped (daemon allowlists and bridge
  rotation both honour it).
- Codex writer uses the family `wire_api` (`responses` for Token Harbor, `chat`
  for NVIDIA) instead of a substring heuristic.
- Bridge no longer forwards client credentials upstream (Authorization,
  `x-goog-api-key`, `x-api-key`, `api-key`, Host, Content-Length are stripped
  before the account key is applied). Verified in tests.
- Tests added for models_enabled/free-list gating, wire-API parenting, and
  credential isolation.
- Wrote the user documentation set: `docs/README.md` (index + diagram) and
  `docs/user/01..09` covering overview, quickstart, provider differences,
  clients, bridge, memory/compaction, configuration, install/self-update, and
  troubleshooting, plus `docs/TRACEABILITY.md` mapping every instruction to its
  implementation and listing honest limitations.

## Phase 14 — DeepAI removed, writers hardened, services activated, audit archive

Instructions: "remove deepai from the setup, and focus on the rest of the work";
"check all the instructions i gave and see if they were well carried out";
record every sub-agent report; keep a comprehensive todo list.

Steps:

- DeepAI removal: deleted `internal/autosvc/deepai.go` and its tests, the
  `write-deepai` subcommand and every usage line, `WriteDeepaiModels`, and the
  `autoservices.deepai` settings block (`DeepaiEnabled/AgentDir/BaseURL`, env
  bindings). Only the disabled `clients.deepai` struct field stays decoded so an
  older settings file still loads. `crushrc`, clients, AGENTS.md and
  `docs/user/*` were scrubbed of pi/DeepAI references (IMPLEMENTATION-LOG keeps
  the historical phases as written history).
- `internal/autosvc/crushrc.go`: the daemon now writes the provider blocks of
  `~/.config/crush/crushrc` itself (managed delimited block, no credential
  values, `(NVIDIA|TOKENHARBOR)_AGENT_N` fallback loop, `option
  request-timeout`, `provider add` guarded by `[[ -n ${VAR:-} ]]`, sourcing of
  `<id>-models.rc`), wired into `writeClientConfigs` and `write-crushrc`.
- Client writers: Codex strips foreign `[model_providers.<id>]` tables it owns,
  Hermes merges `.env` (exported/commented lines replaced, quoted only when
  needed) and prunes dead providers, Antigravity writes to the explicit
  `settings_path`, parses JSONC and dedupes model ids, Zed drops duplicated
  `custom_headers` and prunes flat/stale provider entries. Tests added for each
  (duplicate table, stale table, rotated env, pruned provider, dedupe, cleanup,
  stale flat entry removal).
- Version identity in telemetry: probe and tier `User-Agent` now carry
  `version.Version` instead of hard-coded `omega-auto-services/2|3`.
- Services activated for real: rebuilt the binaries, refreshed
  `~/.local/bin/omega-auto-services`, killed a stale manual daemon that held the
  lock (the only reason systemd kept reporting `another cycle is already
  running`), and enabled and started the systemd **user** unit plus the
  30-minute `omega-auto-services-sync.timer`. The root unit was written by
  mistake and removed: a system unit runs with `$HOME=/root` and cannot read the
  operator's settings or `~/.zshrc` accounts.
- Installer templates learned the lesson: macOS launchd plists now set `HOME`,
  and the Linux unit sets `HOME` + `XDG_CONFIG_HOME` so a system-scope install
  reads the same settings file the `config` command writes.
- Wrote `docs/AUDIT-REPORTS.md`: every substantive sub-agent report from the
  session database, verbatim, so no audit finding is lost.

Verification: `go build ./...`, `go test -race -count=1 ./...` green;
`systemctl --user status omega-auto-services` active and a full probe cycle
applied provider updates; `omega-auto-services install --dry-run` output
matches the installed units.

---

## Phase 14 — Session reconstruction and the continuation pass (2026-12-08)

Instructions (verbatim): "you lost the context of what we were working on, this
is the first instruction I gave you [study the ai session in the db file and
make a deep analysis of the project to know how to continue from where the agent
stopped] and the second is [take another tour of the db file and then continue
from where the agents stopped; run multiple agents; most of the implementations
are still lacking so research expansion and analysis very seriously]" +
"check the prompts that I gave and make them a priority" + "remove deepai from
the setup, and focus on the rest of the work" + "use more than 2 agents... check
all the instructions... see if they were well carried out" + "one more
capability: if it finds any project with the agent folder... create a config
specifically for that project... protected and hidden... the user can still
modify... a backup... a command to restore... another to generate one manually"
+ the Codex `wire_api = "chat"` error + the Codex/Crush diagnostic prompt.

Steps:

- **Context recovery**: read the previous session out of
  `.crush/crush.db` (5,803 messages, Nov 5 – Dec 8) and reconstructed every
  instruction, the audit reports (all 15 preserved in
  `docs/AUDIT-REPORTS.md`) and the exact stopping point (the agent was
  mid-fix on the memory ledger cap test).
- **Nine agents** ran in parallel: five code audits (autosvc core, autosvc
  writers, bridge/MCP, settings/feed, build/CI) and four instruction-coverage
  verifications (early instructions, platform, bridge, deepai/docs), plus web
  research (Codex wire API, NVIDIA Responses support, the JWT error's origin).
- **Root causes proved, not guessed**: NVIDIA has no `/v1/responses` (live probe:
  404); NVIDIA parses any non-`nvapi-` credential as a JWT and answers
  401 "Invalid JWT serialization: Missing dot delimiter(s)" (live probe);
  Codex 0.174 removed `wire_api = "chat"` (openai/codex PR #10157) and the
  documented bridge pattern for hosted NVIDIA is exactly the one this tool now
  writes.
- **Fixes** (all with tests): bridge routing for Codex + `token --bridge` +
  no `models` array; crushrc strict parser (never `eval`) + family key-prefix
  guards; settings family decode by prefix (a cross-provider key-routing bug);
  feed fail-closed + URL join + Retry-After + no body reflection; auth token
  actually stored on the feed server; limited-model aware rc writers in every
  path; probe-schedule persistence on failure; per-model backoff escalation;
  per-modality probe timeouts; mediafix CAS + post-write verification; Gemini
  tool calling + streaming usage; Responses stream lifecycle + incomplete
  status; Claude Code (bridge `/v1/messages` + `write-claude`); deepai provider
  removal + deepai-code writer restored; project config capability; compose
  SSL opt-out; systemd/installer unit sandboxing; memory ceiling; updater size
  verification; Zed null-map, Antigravity, goose, .bak hardening.
- **Deployment**: every fix was rebuilt and installed on the running daemon
  (bin/auto-services, bin/media-mcp) as it landed; the Codex chain and the
  crushrc were regenerated and verified end-to-end (bridge
  `/v1/responses` → NVIDIA → 200).
- **Documentation**: AGENTS.md (subcommands, bridge surface, project config,
  coarena, media timeout, memory limit), TRACEABILITY rows 19-37, .env.example.

Verification: `go build ./...`, `go vet ./...`, `go test ./...` (15 packages)
green throughout; final binaries built; daemon and MCP server running the
current build; live configs (`~/.codex/config.toml`, `~/.config/crush/crushrc`,
`~/.pi/agent/models.json`, `.omega/project.json`) regenerated and syntax-checked.

Not done (out of scope this pass): Claude Code compaction client integration,
vLLM/other families, and the daemon-side Claude `customHeaders` nuance.


---

## Phase 15 — Provider completeness, capabilities, and per-client parity (2026-12-08)

Instructions addressed: "the model discovering is still lacking, some models are being missed", "the config entries are not giving the software the information to know whether the models accept media inputs or not... varies by configs too", "all the providers must be configured for all the softwares' configs properly too not just one", "the tool must be able to know which is free and which is not free... be able to prefix :free for free models", "all the capabilities of the models must be probed before registration to ensure that it is valid instead of manually doing or blindly hardcoding values", plus the pasted session-poisoning report.

Providers added/changed:
- **100milionseek (HMS)**: 6 accounts added; provider probed live (chat works, /v1/responses does not, context_length/max_output_tokens discovered). Its custom model endpoint (/v1/systemone) is honoured through the catalog's `endpoint` field with a version-aware URL join.
- **Coarena**: 6 accounts added; base URL corrected to https://coarena.ai/api (the /v1 was doubling); family models policy set to "all" because its catalog is paid; free/paid detection fixed for its pricing spellings (prompt/completion, string-encoded) — every paid model was parsing as free before.

Fixes:
- **Missing models**: a not-routed probe result retries once on /chat/completions, so the name heuristic can never hide a chat model; fragile "unavailable" models are annotated in the rc with the provider's own reason.
- **Capabilities**: provider-declared capabilities (Coarena's vision block) populate the same state fields as a media probe; media verdicts reach deepai-code (input lists), Zed, the bridge catalog (modalities + capabilities for Codex/Claude clients); intermittent media verdicts no longer consume the six-hour recheck window.
- **Per-client parity**: the daemon rewrites every client config when the provider set changes or any cycle applies, so a new account reaches Crush, Codex, Claude, Zed, pi/deepai-code, Goose and Hermes in the same sweep.
- **Free/paid**: both pricing spellings and both encodings parse; stale free flags clear when the catalog stops claiming them; a mixed catalog synthesizes the :free marker on free ids (allowlist and bridge catalog).
- **Paid access**: a family with no tier endpoint bills its key directly, so its paid models are servable (they were all being filtered out).
- **Session poisoning** (the pasted report): the media-fix sweeper also strips NUL/C0 control bytes from message parts with a compare-and-swap update and a post-write verification pass; the MCP server sanitizes and caps every tool result so a hostile output can never poison a client session.
- **Isolation**: writers refuse to touch a non-object section rather than replacing it (hermes, antigravity, claude, goose), and only omega-owned entries are deleted.

Verification: all 17 packages green, vet, crossbuild (6 platforms), live daemon + MCP on the final build; every client config carries every provider (Crush 4 families, Codex via the bridge, Zed, pi/deepai-code, Goose, Claude Code).

---

## Phase 16 — Correct provider base URLs and the 404 that followed (2026-12-08)

- Coarena's OpenAI-compatible base is https://coarena.ai/api/v1: every client appends its own /chat/completions, which does not exist under the bare /api (the Anthropic SDK lives there). The "Page not found" paste the user shared is exactly what a client receives from the wrong base.
- The URL join is version-aware, so the daemon's probes and every client config compose correctly from either shape.
- Base URLs corrected in the family defaults and the live settings; every client config regenerated (Crush, pi/deepai-code, Zed, Goose, Codex via the bridge); the bridge's rotation path verified end to end against Coarena (200, answered).

---

## Phase 17 — Production delivery: rotation, MCP switch, release (2026-12-08)

Instructions served: "make the tool a full blown system service that will restart when you kill it", "let every endpoint point to it", "for the previous 3 software i provided, i want by default for it to do the api key rotation on limit reached then it must be configurable in config file to toggle and have more control over the models to rotate", "remember that the user has the option to turn off the mcp server from the config too and just use the config population only", "making it a system service and all that will all come from the installation packages for each os", "build the windows and linux installation packages to full production and push to github under releases but also push the entire codebase too", "ensure that the current implementation state is production ready", "must document every instruction".

- **Busy-overload retries**: the bridge waits the provider's own hint (5 s default, Retry-After when shorter, capped at 10 s) and retries the whole rotation once when every account answers 503/502/504, so a transient "service is busy" serves the turn instead of failing the agent run (HMS 503 case). Regression test in bridge_test.go.
- **Per-client model defaults**: clients.codex.model, clients.antigravity.model, clients.hermes.model select a different model per client (Codex -> gpt-6-luna, Antigravity -> gemini-4-carbon, Hermes -> nemotron-3-ultra-550b-a55b) without touching the global agents selection.
- **Rotation toggle**: per-client `rotation` (bridge = rotate keys on limit reached, the default; direct = the family's own endpoint). The bridge already rotates on 429/402/403/5xx and relays Retry-After.
- **MCP switch**: settings.mcp.enabled (default true) plus per-client scoping — mcp.models accepts family-qualified ids and family/* entries; when off, no writer registers an omega MCP entry, `bridge mcp` and `media-mcp` refuse to start, and the install becomes config-population only.
- **Config CLI**: list settings (mcp.models, chatgpt_accounts) are now settable (nil-slice and JSON-null shapes were hiding every list path from the schema); list indices grow on demand; new fields are settable as soon as they exist in the schema.
- **System service**: systemd/launchd/schtasks units are generated by the installation packages; Restart=always / RestartSec=5 so a killed service comes back. Units ship in deploy/ and the installer's plan templates.
- **Release**: make dist cross-builds linux/darwin/windows x amd64/arm64 with sha256 and latest.json; the release workflow publishes on v* tags; update.manifest_url points at this repo's latest.json.
- **Documentation**: docs/SETUP-GUIDE.md (credential naming convention, install, self-update, MCP switch, per-client models, troubleshooting).

---

## Phase 18 — README, model correctness, and packaging fixes (2026-12-08)

- **README**: rewritten as the top-level entry document (what the tool does, families, install/run, the credential rule, the clients, configuration, bridge/MCP, architecture, development, honest limits).
- **Non-chat endpoints**: a model the catalog serves from a custom route (HMS judge models on POST /v1/systemone) is excluded from every chat allowlist with the provider's own reason, so no client registers a model it cannot call.
- **Media re-probe gate**: a model with no verdict at all is re-probed instead of consuming the six-hour recheck window (the previous binary marked models checked with no verdicts, which silently hid image support for hours).
- **Disk hygiene**: the test suite is hermetic and temp-cleaned; /tmp preamble bloat removed.

---

## Phase 19 — Operator lock UX (2026-12-08)

- `withLock` now waits up to 30 s for a running probe cycle instead of
  failing an operator's `write-*` command instantly; a full cycle with media
  probes can hold the lock for many minutes, which made every manual writer
  invocation fail. `acquireLockWait` (files.go) is the bounded retry.

---

## Phase 20 — Bridge catalog parity and daemon stability (2026-12-09)

Instructions served: "let the system stat using the new binary. continuee, you now have the access to call systemctl", continuing the deep-audit fix list (HMS models absent from the bridge catalog).

- **HMS models are served again**: the bridge's free-tier detection only
  accepted a ":free" id suffix, while 100milionseek spells its free models
  "deepseek-v4.1-flash-free" and returns no pricing block for them. Every HMS
  model was therefore treated as paid, and with no HMS account plan on record
  the eligibility filter dropped the whole family from the served catalog.
  The detection now mirrors the daemon's own rules (":free" or "-free" id, or
  a pricing block whose every price is absent or zero) and reads both pricing
  spellings providers use (Token Harbor's *_usd_per_1m and Coarena's
  prompt/completion/input_cache_write, number or quoted string). Verified
  live: the catalog carries hms/deepseek-v4.1-flash-free again (57 models) and
  a chat completion through the bridge succeeds.
- **Non-chat routes stay out of the catalog**: a model the provider serves
  from a named non-chat endpoint (HMS's /v1/systemone judge surface) is not
  advertised by the bridge, exactly as the daemon's allowlist writer already
  excludes it, so no chat client is handed an id every request would 404 on.
- **The control-byte sweep streams**: it previously materialised every
  matching message of a database in one slice — 50k poisoned messages of a
  592 MB crush.db meant 2.9 GB RSS and a systemd OOM kill (21 restarts in
  three days). The scan now reads one message at a time under a per-sweep row
  cap (media_fix.max_control_rows_per_sweep, default 2000), writes the batch
  in one transaction, and resumes next sweep because a cleaned message stops
  matching the scan predicate. Coverage is proven by a backlog-drain test.
- **Discovery walk is budgeted and rotating**: walking the whole home
  directory every 60 s cost 21-26% CPU on an idle daemon. Well-known database
  locations (the daemon's data dir, XDG dirs, every configured root) are
  checked directly; the home walk runs under a 10 s budget starting from a
  rotating top-level entry, and results merge across sweeps so a database
  found once stays found until it disappears.
- **Only the sweep that owns the slot touches the lock**: the media fix
  releases the daemon lock for its duration so operator commands can run, but
  an overlapping sweep that merely waited for the previous one used to unlock
  a lock it never held, leaving the daemon without its lock for the rest of
  its life. The sweep slot (AcquireMediaFix/ReleaseMediaFix) now gates the
  dance. The second half of that bug was subtler: the reacquired lock was
  thrown away, and since Unlock closes the old lock object the garbage
  collector dropped the replacement too, so the daemon held nothing and the
  next sweep failed to take its own lock back. releaseAndReacquire now
  installs the lock back into the daemon's variable, and the tests pin both
  halves (the lock is free during the sweep and held after it).
- **Rotation now covers the statuses that actually need it**: a 401 was
  handed straight back to the client, so one mis-exported key (NVIDIA answers
  401 for any non-nvapi credential) broke requests instead of failing over;
  a 404/410 never rotated at all, so an account that cannot route a model
  blocked it for every client while other accounts could serve it. Statuses
  are now classified by scope: 401/403/402/429/5xx (and transport failures)
  bench the key and rotate; 404/410 bench only that model on that account —
  the key stays eligible for its other models, the next account gets its
  chance, and when no account can serve the model the provider's own 404/410
  is relayed instead of a synthetic 429. Client errors (400/413/422) still
  pass through untouched.
- **Catalog and limits answer what a client or operator asks**: the served
  model list now carries the provider's max_output_tokens and serves the
  context window under the OpenAI spelling (context_window) as well as the
  bridge's (context_length), because Codex's model picker reads exactly those
  fields; a provider whose catalog declares no caps (NVIDIA) borrows the caps
  the daemon recorded from its probes instead of advertising zero. /v1/limits
  and the MCP limits_status tool now report the plan an account is on, how much
  of the allowance is spent, and when it resets — facts the daemon already
  persisted but the surfaces dropped, which left an operator unable to tell why
  a family was quietly unavailable.
- **A deferred provider is not a failed cycle**: "no models due for probing"
  and "no successful probes; previous allowlist kept" were recorded as errors,
  so a pass where eleven providers merely sat in overload cooldown exited 1
  and systemd marked the model-sync unit failed every 30 minutes. The plan now
  marks those deferrals (ProviderReport.Deferred, surfaced in status.json as
  "deferred"), the exit accounting ignores them, and only a cycle that could
  not read a provider's model list still fails.
- **The service unit no longer makes home read-only**: ProtectHome=read-only
  silently broke every daemon write — the client configs, the per-project
  .omega/project.json files, and the Crush session databases the media fix
  maintains. Removed from both the installed unit and deploy/.

---

## Phase 21 — Conformance harness, warmup, overload spreading (2026-12-09)

Instructions served: "for all the agent softwares supported, i want you to check their git repo for the config part of the project, every single file that is related to the configuration should be integrated into our tool for testing to be able to emulate the real behaviour", "i want the mcp to properly spread requests between all available providers properly ... and it should never silently fail from that error but immediately route to the next available api variant", "the mcp should be the default", "dont clone the repo just get the config related files", "some models take very long to respond so always give them warmups even before a tool uses them ... increase the timeout and the warm up must be done efficiently in parallel".

- **Conformance harness** (`tests/clientconf/` + `internal/autosvc/clientconf_test.go`): each client's own config files are vendored from the client's repository (Crush's schema.json, Codex's config.schema.json, goose's declarative provider sources, the Gemini CLI settings schema for Antigravity) and the generated configs are loaded by the software that reads them: the real Crush binary (`crush models`, which reproduces the "provider does not exist" failure a user hit), the real goose binary (`goose doctor`), and each project's own parser contract for the rest. Claude Code adds a live tier that authenticates and routes a turn through the bridge's Anthropic Messages surface, gated on a live bridge. The harness caught three defects on its first run, all fixed: goose's config.yaml was never created on a fresh machine (no active provider, so goose refused to start), the direct routing mode had no active provider or model either, and Crush's MCP registration used a flag form Crush rejects (`--args` repeats, it does not take a list).
- **Connection warmup** (`internal/bridge/warmup.go`): one minimal request per account, in parallel across every account that can serve the model, on its own budget so a client that cancels does not kill the next turn's warmup. A turn that reaches the provider marks the connection warm, so the warmup is paid once per model rather than once per request; a family with no warmup route is marked unwarmable instead of being waited for on every turn. The warmup carries `X-Omega-Warmup` so a client or a test can tell it from a real turn.
- **Timeouts**: the upstream header timeout rises from 30s to 300s and the non-streaming deadline from two to five minutes, because a reasoning model thinking for minutes is not an error and the 30s bound answered those turns with a 503.
- **Overload spreading**: an account answering 503/502/504 is a queue depth, not a broken key, so it is stood down for 15 seconds rather than the whole cooldown and returns to the rotation almost immediately; only a real limit (429/402/403) benches for its Retry-After. When every account answers the same way the client is told what the provider said, carrying the widest Retry-After seen across the rotation, so an overload reads as a recoverable 503 instead of a synthetic 429 over it.
- **x-api-key is a credential source** on the Anthropic surface: Claude Code sends it for ANTHROPIC_API_KEY and the bridge answers 401 without it.
- **The MCP server is registered in Crush** (`mcp add omega` in the managed crushrc block, with the repeated `--args` form), so the model catalog, chat and limits tools are available wherever Claude and Antigravity already had them, subject to the same `mcp.enabled` switch.

---

## Phase 22 — The audit cycle: release-blocking defects, identity parity, the state cache

Instructions: "run the build without resource limit ... then update the one on
the system", then "port the entire project to pure rust ... revisit the entire
deduped prompts one by one ... check the community for research data ... update
all docs properly too and push to github ... every direct behavioural instruction
must be appended to the AGENTS md file".

Steps (each verified live before moving on; the daemon restarted in under five
seconds on every deploy, and the model allowlists kept refreshing):

- **The model allowlists were frozen.** The systemd sync unit is the only
  component that probes providers, and it was written without the operator
  identity the daemon unit carries, so under systemd's bare environment it could
  not resolve a home directory and exited before doing any work. It then lost a
  race for the daemon lock to a daemon that held the lock for its entire
  lifetime. The installer writes the sync unit with the daemon's User/HOME/
  config-home lines (omitted for a user-scope install, where systemd rejects
  them); configuration loading falls back to the account database when no HOME
  is exported, which is what a system unit looks like; the run daemon yields the
  lock while idle and takes it per pass; and the once pass waits for an in-flight
  sweep. Live: the sync unit exits 0 and the catalog refreshes.
- **Release signing** (Ed25519, stdlib only): `update keygen`, `update sign`, and
  `update verify <file> [key]` which works offline, with or without a pinned
  key. A pinned key file with a trailing newline decodes the same as the raw
  bytes (a raw key is never trimmed), and the token is only sent to GitHub's
  hosts. v1.4.0 is published with 24 signed assets.
- **The .deb put its maintainer scripts in the data archive**, where dpkg
  extracts them to `/postinst` and `/prerm` and never runs them, so `apt install`
  installed the binaries but never enabled the service; they now live in the
  control archive and enable the units the package ships. The rpm had the same
  house style and now derives its unit names from the unit set. cmd/setup
  panicked on a nil logger, which killed the Windows setup after it copied the
  binaries.
- **Bridge corrections**: a malformed body is no longer reported as a missing
  model; an invalid conversation is refused before a provider call; unknown
  paths answer a JSON envelope with the route list; `/health` aliases
  `/healthz`; POST surfaces answer 405 with `Allow`; an oversized Anthropic body
  answers 413; a plain upstream 500 benches 15s instead of 2 minutes and no
  longer re-runs the whole rotation; an empty relaying provider body is replaced
  by a bridge-owned error; the query-string credential is Gemini-only (URLs land
  in logs and history); a provider serving a different model than requested is
  annotated and logged; the served id carries the `:free` marker the allowlist
  writer already carried (decided before dedup, so the model is not served
  twice); the Anthropic stream numbers every block from one counter, stops them
  in open order, and maps stop_reason from the upstream finish reason.
- **Identity parity across the desktop platforms**: the Windows service now
  carries the operator's environment (HOME/USERPROFILE/XDG plus the probing
  flag) through its registry key, the macOS sync job carries
  EnvironmentVariables, the daemon plist carries UserName in system scope, logs
  move to ~/Library/Logs in user scope, and the Windows sync task runs a small
  wrapper because schtasks cannot set an environment. Each platform's plan
  asserts these invariants in its own test.
- **The media fixer proves what it strips**: the verification read the wrong key
  for tool_result (always zero, so success was claimed blind), the nested branch
  blanked any 500-byte payload without proving it was media (destroying long
  text tool results), and the SQL pre-filter did not know MP4/WebM, so every
  video blob was invisible. Fixed, with tests.
- **The bridge stopped re-reading 23 state files per request**: parsed state is
  memoised per path and validated by mtime+size, and the rotation notes are
  index lookups instead of an unsynchronised scan of every account. `/v1/models`
  went from 250-470 ms to ~2-12 ms.
- **The Rust port begins** (`rust/`, 38 crates mirroring the Go packages,
  pure-Rust, edition 2024): plan at `RUST-PORT-PLAN.md`, milestones M1-M8.
- **Docs**: AGENTS.md (the behavioural rules, with the code that enforces each),
  the platform parity audit, the release playbook, and prompt-coverage reports
  for all 482 prompts (109 fully implemented, 98 partial, 133 not implemented in
  the ranges reviewed; the gaps are research memos and product surface this
  repository does not claim).

Corrections to earlier phases: the "full suite green" notes were true at the
time of each phase but are no longer - keep the verb tense per phase. Phase 20's
`releaseAndReacquire` is now referenced only by its own test; the daemon's live
mechanism is the per-pass lock. Phase 15's `:free` marker now actually reaches
the catalog entry (it was decided after the dedup check, so the map key and the
advertised id disagreed).

---

## Phase 23 — Fidelity and memory on the request path

Instructions: the deep audit's remaining request-path findings ("the bridge
re-reads state per request", "the updater buffers the artifact twice", "the body
reaches the provider changed"), plus the media sweeper's transaction shape.

Steps (each verified; the daemon redeployed atomically after the batch):

- **The bridge stopped re-reading 23 state files per request.** `eligible()`
  parsed 5-19 KB per account to answer one turn and the catalog refresh parsed
  the same files once per model per account; the parsed form is now memoised per
  path and validated by mtime+size (sound because the daemon is the only writer
  and writes atomically), and a file that cannot be read keeps its previous
  parse instead of reading as "no models". The rotation notes became index
  lookups instead of an unsynchronised scan. `/v1/models` went from 250-470 ms
  to ~2-12 ms.
- **The updater streams instead of buffering twice.** A self-update read the
  whole archive into RAM and then copied the member into a second buffer, twice
  the artifact size on a unit capped at MemoryMax=512M; the download now streams
  into the temp file the install renames into place, checksummed while it
  copies, with the size cap enforced during the copy.
- **The upstream body reaches the provider as the client sent it.** The model
  field used to be replaced through a map round-trip, which reordered the keys,
  dropped unknown fields, and turned large integers into float64s; it is now a
  byte-wise edit with the author's spacing preserved, and a body that already
  carries the right id is sent untouched.
- **A bridge shutdown a live stream is holding open now ends.** Shutdown waits
  for in-flight responses, so a stream the model keeps feeding held the whole
  ten-second budget and the daemon's stop ended only when systemd's timeout
  escalated; the connections are now closed and the reason logged.
- **The control-byte sweep reads its candidates before it writes.** A live read
  cursor held across the write transaction, plus per-row errors that were
  skipped and committed anyway, left a session half-sanitised on the rare
  "database is locked"; the ids are collected first, the cursor closed, and the
  writes run against ids read inside the transaction.
- The docs followed: the install guide now names the identity each scheduler
  carries and the sign-pin-verify order a release follows, the docs index
  reaches the release, parity and coverage records, and the root README points
  at them.

## Phase — 2026-12-11: parity gate green, the lock crash-loop, and the Rust-default campaign

Instructions: "is the rust port ready, if so make it default", then "complete the
porting but first i want you to manually set step-5-preview as default in codex",
then "the limit of nvidia is per model not per key, the entire 5 nvidia providers
are blocked even though only a few different models are running which shouldnt
be. the routing should be more smarter for all the provider at the same time not
just the nvida providers... find the issue and fix it... i want the fixes to
hapen there [the Rust port]", and "be doing the things you can while they work".

Steps:

- **The Go↔Rust parity gate went green end to end** (rust/parity-check.sh): the
  version stamp (omega-version/build.rs stamps the release tag, 1.4.0), the
  installer's Go FileMode.String() mode rendering, and the fully ported `config`
  command group (path/show/--raw/validate/init/get/set/unset/reset-defaults in
  omega-agent-studio/src/configcmd.rs) all match the deployed Go binary byte for
  byte. The settings decoder now emits Go's encoding/json UnmarshalTypeError
  wording (verified across 13 cases). Workspace: 73 targets, 612 passed,
  0 failed; build/clippy zero warnings; fmt clean. §12 of RUST-PORT-PLAN.md
  records the green state and the two named deviations (Go's out-of-bounds
  panic not reproduced; explicitly-empty list vs nil slice).
- **Deployed the Go daemon** (1.4.0, commit 4d8b559) atomically: build, stage
  `.omega-auto-services.new` beside /usr/bin, mv, one systemctl restart (~1 s),
  bridge polled ready after 4 s. The Makefile deploy target's readiness poll
  was itself a defect — it polled with no pause, so twenty connection-refused
  probes burned the budget in milliseconds and every successful deploy
  reported failure; it now sleeps one second between probes.
- **Live incident: the daemon crash-looped on cycle-lock contention.** The
  `run` loop used the fail-fast lock acquisition while the periodic sync
  (`once`) holds the lock for its whole probe sweep, so a restart landing
  mid-sweep exited 1, systemd restarted it every five seconds, and each
  window took the bridge down — which is the connection route every agent
  dispatch uses (one subagent turn died on exactly that). Fixed in the Go
  tree: the bridge binds before the lock, and the lock waits (five minutes,
  the same bound the sync uses); a second daemon still fails fast on the
  bridge's port. AGENTS.md rule 3 now carries the invariant; the full
  internal/autosvc suite passes and the fix was deployed atomically.
- **The routing defect is being fixed in the Rust port**, as instructed: the
  bridge's bench is scoped per account today, so one model's limit darkens
  the account for every model (hms runs one model family across six
  accounts). AGENTS.md rule 14 now requires the bench to be scoped per
  (account, model), capped at 15 s honouring a shorter Retry-After, with
  rotation continuing; the port's omega-bridge rotation surface (server.rs,
  gemini.rs, responses_surface.rs) implements it.
- **Codex default** set by hand to nvidia/stepfun-ai/step-5-preview in
  ~/.codex/config.toml; the managed app-server daemon had kept rewriting the
  file with its in-memory model, so it was stopped once to let the edit
  stick (it respawns on the next launch).
- **The Rust-default campaign is dispatched on the fast models** (nemotron
  3.5 super/lightning, laguna-xs-2.1, per the operator's speed instruction):
  the probing service (service.go → omega-agent-studio/src/service.rs) and the
  bridge routing fix are in flight; the client writers, the bridge-runtime
  wiring and the port's lock-wait semantics follow, then the live acceptance
  proofs and the atomic Rust deploy.
