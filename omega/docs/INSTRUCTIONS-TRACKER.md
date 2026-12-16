# Instruction tracker — every instruction from the user, its status, and its evidence

> **HISTORICAL RECORD (note added 2026-12-16 by the doc-truth audit).** The
> source file named below, `docs/INSTRUCTIONS-FULL.md`, is **no longer in the
> tree**. This tracker is the 2026-12-08 Go-era record; the recovered and
> re-checked record of every instruction is `TOTAL-PROMPTS.MD` (939 prompts)
> and `PROMPT-INSTRUCTION-MATRIX.md` (per-prompt state, re-checked 2026-12-15)
> at the repository root. Kept as history; nothing here was deleted.

Source: `docs/INSTRUCTIONS-FULL.md` (verbatim user messages from session
224d5ec0, 5,803 messages, 2026-11-05..2026-12-08) plus the continuation
instructions given in session ec3d2432 (2026-12-08). Each row: the instruction,
what was implemented, and where the proof lives. Status is IMPLEMENTED /
PARTIAL / MISSING, judged by code, not by intent.

## Cluster A — model discovery and capability fidelity

| # | Instruction | Status | Implementation + evidence |
|---|---|---|---|
| A1 | All providers nvidia1-4 identical config | IMPLEMENTED | Family-driven writers; identical shapes for every account (`internal/autosvc/crushrc.go`, `state.go` buildAllowlistMeta) |
| A2 | Only image-capable models get image attachments | IMPLEMENTED | Media probes (`probe.go` probeChatMedia) plus provider-declared capability blocks (Coarena `capabilities.vision`); allowlist emits `--supports-images` only on a yes verdict |
| A3 | Avoid models outside free endpoints | IMPLEMENTED | free_only policy + provider-declared free ids (`:free`/`-free`) + zero-pricing detection (both spellings and encodings) |
| A4 | No duplicate model entries | IMPLEMENTED | state keyed by id; `validateRC` fails on duplicates |
| A5 | Probe before registration, no hardcoding | IMPLEMENTED | prober decides; provider-declared metadata overrides only what the catalog proves; `# unavailable <reason>` annotations |
| A6 | Models being missed | IMPLEMENTED (2026-12-08) | not-routed models retry once on /chat/completions; NotRouted excluded from offline writers; limited-aware expectation in every writer; degraded cycles still admit healthy new models |
| A7 | Probe failures escalate backoff 5m→60m | IMPLEMENTED | `nextRetryCount` (plan.go) |
| A8 | Probe schedule persisted even when rc write fails | IMPLEMENTED | `persistSchedule` (service.go) |
| A9 | Per-modality probe timeout | IMPLEMENTED | `autoservices.media_probe_timeout` (5m default) + limit-recheck deadline |
| A10 | Audio/video tracked | IMPLEMENTED | state fields; carried to pi models.json (input list), bridge catalog (modalities), Zed where the schema allows |

## Cluster B — clients, MCP, bridge

| # | Instruction | Status | Implementation + evidence |
|---|---|---|---|
| B1 | Codex/Antigravity/Hermes/GZed/Crush writers | IMPLEMENTED | internal/autosvc/{clients,goose,zed,crushrc}.go; merge-only, 0600, backed up, idempotent |
| B2 | Codex wire_api=responses | IMPLEMENTED | NVIDIA has no /v1/responses (404 verified) → every table points at the bridge; bridge translates |
| B3 | Codex 404 /v1/responses | IMPLEMENTED | bridge serves the route; live 200 |
| B4 | Claude Code | IMPLEMENTED (2026-12-08) | internal/autosvc/claude.go + bridge Anthropic Messages surface (`/v1/messages`) |
| B5 | MCP for clients without custom providers | IMPLEMENTED | internal/bridge (chat/Responses/Gemini/Anthropic) + `bridge mcp` |
| B6 | Key rotation per model till limit | IMPLEMENTED (bridge) | rotation on 429/402/403/5xx + Retry-After; native clients documented as single-account |
| B7 | 503 busy must wait and retry | IMPLEMENTED (2026-12-08) | bridge waits the provider's hint (5s default) and retries the rotation once; regression test |
| B8 | MCP switch (config only) | IMPLEMENTED (2026-12-08) | settings.mcp.enabled; writers skip MCP registration; `bridge mcp` and media-mcp refuse to start |
| B9 | MCP model scope | IMPLEMENTED (2026-12-08) | settings.mcp.models (ids + family/*) filters the bridge MCP catalog |
| B10 | Per-client models (Codex/Antigravity/Hermes) | IMPLEMENTED (2026-12-08) | clients.<id>.model; live: codex→gpt-6-luna, antigravity→gemini-4-carbon, hermes→nemotron-3-ultra |
| B11 | Context management (PROGRESS.md, compaction) | PARTIAL | ledger + 8 tools exist; handshake instructions, auto session id, workspace resolution, digest bounds, rollover safety, retention: open (analysis running) |
| B12 | MCP performance | IN PROGRESS | sanitize+cap on every tool result (30k), sanitize middleware on both servers; dedicated performance audit running |

## Cluster C — configuration system

| # | Instruction | Status | Implementation + evidence |
|---|---|---|---|
| C1 | Powerful config system, defaults retained | IMPLEMENTED | internal/settings; config init/show/get/set/unset/validate/reset-defaults |
| C2 | Live refresh | IMPLEMENTED | watcher + daemon reload loop |
| C3 | Config values survive updates | IMPLEMENTED | settings file is user data; only the binary is replaced; new fields backfill defaults |
| C4 | Never change user custom values unless outdated | PARTIAL | documented contract, version-migration design in analysis |
| C5 | Everything configurable | IN PROGRESS | configurability audit running |

## Cluster D — production delivery

| # | Instruction | Status | Implementation + evidence |
|---|---|---|---|
| D1 | Cross-platform production executables | IMPLEMENTED | make crossbuild/dist; 6 platforms; private-release manifest fetch; public repo (2026-12-08) |
| D2 | Admin install | IMPLEMENTED | installer plans per OS; privilege checks |
| D3 | Auto-update without interruption | IMPLEMENTED | sha256-verified replace, re-exec same PID; verified end to end against v1.2.0 |
| D4 | System service restarting on kill | IMPLEMENTED (2026-12-08) | Restart=always RestartSec=5 in deploy units and installer plans |
| D5 | Per-OS installation packages | PARTIAL | dist archives + service units; nfpm/MSI/pkg packaging research running |
| D6 | Project config capability | IMPLEMENTED | projectconfig.go; .omega/project.json 0600 + .bak; project scan/generate/restore/show |
| D7 | Session health (422/media/control bytes) | IMPLEMENTED | mediafix sweeps 14+ DBs; control-byte stripper with CAS + verification |

## Cluster E — providers

| # | Instruction | Status | Implementation + evidence |
|---|---|---|---|
| E1 | 100milionseek (HMS) | IMPLEMENTED (2026-12-08) | 6 accounts, /v1 base, per-family policy, literal goose key |
| E2 | Coarena | IMPLEMENTED (2026-12-08) | 6 accounts, /api/v1 base, capability block, 24 models |
| E3 | DeepAI provider removed | IMPLEMENTED | family and writers removed; deepai-code app setup preserved |
| E4 | Top-20 providers | IN PROGRESS | research wave running; implementation follows |
| E5 | Keys in ~/.zshrc as <FAMILY>_AGENT_<N> | IMPLEMENTED | env.go discovery; naming documented in docs/SETUP-GUIDE.md |

## Cluster F — session/context tooling

| # | Instruction | Status | Implementation + evidence |
|---|---|---|---|
| F1 | Don't override fixes the daemon makes | IMPLEMENTED | writers own their configs; backups; merge-only |
| F2 | Media fix memory efficiency | IMPLEMENTED | streaming sweep, CAS, bounded reads, verify-after |
| F3 | Context-window per model | IMPLEMENTED | catalog + verified map; every model line |
| F4 | Max reasoning effort | IMPLEMENTED (with documented FreeOnly exception) | --reasoning-effort max / --thinking always |

## Open threads (being worked now)

1. B11 context management completion (P0-P4 from the memory audit).
2. B12/D5 performance + packaging.
3. C4/C5 update contract + total configurability.
4. E4 top-20 providers (research).
5. B-extension: top-20 agent softwares (research).
6. JWT-401 prevention in native clients: the family-key guard in crushrc.