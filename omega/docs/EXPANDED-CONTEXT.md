# Expanded context: multi-client support (Codex CLI, Antigravity, Hermes CLI)

Status: research complete; **implemented since** (status line corrected 2026-12-16
by the doc-truth audit — it said "no implementation started"). The Codex,
Antigravity and Hermes writers exist in both trees: Go
(`internal/autosvc/clients.go`, TRACEABILITY.md rows 11 and 23-24) and Rust
(`rust/crates/omega-agent-studio/src/clients.rs`: `write_codex` :2223,
`write_antigravity` :2028, `write_hermes` :3255).

## The request restated

The tool (this Go project: `omega-auto-services` plus its provider/credential
model, config writers and settings system) must learn to configure three more
AI coding clients, in addition to the ones it already manages (Crush, Zed,
Codex, Hermes, Antigravity):

1. OpenAI Codex CLI
2. Google Antigravity
3. Nous Research Hermes Agent CLI

For each client the tool should do what it already does for Crush/pi/Zed:

- discover provider accounts from the single credential source
  (`<FAMILY>_AGENT_<N>` env vars, settings file, keys file, shell rc),
- keep only what is allowed (Token Harbor free-tier only, NVIDIA free endpoint),
- probe/verify health and track context/thinking metadata,
- write that client's native config so the client sees the same providers and
  models, idempotently, preserving foreign settings,
- keep working across Linux, macOS and Windows, with tests and cross-builds.

The three clients are not interchangeable, so "support" means something
different for each (see the research dossier). The bigger picture is a single
credential source and one curation pipeline fanning out to N native client
configs, with live reload, health checking and no silent config corruption.

## Standing instructions captured (kept in the todo list)

- Research each client extensively before implementing.
- Expand the instruction's context properly before any implementation (this
  document).
- Use todos to monitor and save everything requested; the user will send
  further implementation instructions for other aspects of the tool.
- Whenever agents are used, they must run only on Token Harbor's free
  `deepseek-v4-flash` / `mimo-v2.5` models (5 accounts).

## Research summary (details + citations in CLIENT-SUPPORT-RESEARCH.md)

| Client | Speaks | Native config | Can use Token Harbor / NVIDIA? |
|---|---|---|---|
| Codex CLI | OpenAI Chat + Responses API | `$CODEX_HOME/config.toml` (default `~/.codex/config.toml`; Windows `%USERPROFILE%\.codex\config.toml`), `auth.json`, profile files `~/.codex/<name>.config.toml`, MCP `[mcp_servers.*]` | Yes. `[model_providers.<id>] base_url` + `env_key`; `model_provider` + `model` at the top. Token Harbor documents `wire_api = "responses"`; NVIDIA needs `chat`-style wire (to verify). |
| Hermes CLI (Nous Research `hermes-agent`) | OpenAI Chat, Anthropic Messages, Responses, Bedrock, ... | `~/.hermes/config.yaml`, `~/.hermes/.env`, `~/.hermes/auth.json`, `mcp_servers` in `config.yaml` | Yes. `providers.<name>` with `api` (base URL), `api_key`/`key_env`, `models`, `discover_models`, `transport`; `model.provider/default/base_url`. `hermes config set` routes `UPPER_SNAKE` to `.env`. |
| Antigravity (Google, CLI `agy`) | Gemini API only (plus partner models via the Google plan) | `~/.gemini/antigravity-cli/settings.json` (sparse JSON), MCP `~/.gemini/config/mcp_config.json` (global) or `<workspace>/.agents/mcp_config.json`, keybindings/hooks alongside | No direct OpenAI-compatible support. Custom endpoints must be Gemini-compatible: `modelProvider: "gemini"` + `GEMINI_API_KEY` + `customModelsConfig` entries shaped `gemini-api://<base_url>/models/<model>`; the CLI only honours `GOOGLE_GEMINI_BASE_URL`. The desktop App has no custom endpoint at all. |

### Consequence that shapes the whole design (decision needed)

Codex and Hermes can be pointed at Token Harbor / NVIDIA directly. Antigravity
cannot: it speaks the Gemini API (`generateContent`), and Token Harbor exposes
OpenAI Chat/Responses plus Anthropic Messages, with no Gemini surface. So for
Antigravity "provider support" realistically means one of:

1. MCP-only support: register our Omega MCP server (and/or other MCP servers) in
   `mcp_config.json`, and leave model choice to Google. Fully in scope, useful.
2. Gemini-compatible gateway support: only if the user has (or wants) a
   Gemini-compatible endpoint; then `modelProvider`/`GEMINI_API_KEY`/
   `customModelsConfig`/`GOOGLE_GEMINI_BASE_URL` can be written.
3. Key management only: store/propagate a `GEMINI_API_KEY` so the CLI can use
   it (no provider fan-out).

This is the single biggest ambiguity in the request.

## What a client writer will look like (proposed, not built)

Mirror the existing `zed.go` / `clients.go` writers:

- one file per client under `internal/autosvc` (e.g. `codex.go`, `hermes.go`,
  `antigravity.go`), each a pure function `WriteXConfig(cfg Config, logger) error`
  fed from the Crush allowlists + provider metadata (context window, thinking,
  modality, labels) already computed by the daemon;
- settings section `clients` toggling each client (enabled + path override),
  with platform-resolved defaults shared with `settings` (no hardcoded paths);
- merge-not-replace semantics (preserve foreign TOML/YAML/JSON), strict
  validation before writing, 0600 files, atomic writes, `.bak` snapshots
  consistent with the existing writers;
- live reload: a settings change re-runs the writers; nothing needs a daemon
  restart;
- `write-codex` / `write-hermes` / `write-antigravity` subcommands + inclusion in
  `once` and the daemon's writer pass;
- tests per writer: golden files, foreign-key preservation, idempotency,
  precedence, and cross-platform paths (cross `go vet`).

Format notes: TOML for Codex (a small TOML read/merge helper is needed; check
`go.mod` before adding a dependency), YAML for Hermes (gopkg.in/yaml.v3 is
already a dependency), JSON for Antigravity.

## Constraints / risks already identified

- Credential naming per client: Codex reads `env_key` (point it at
  `TOKENHARBOR_AGENT_1` etc.); Hermes wants `OPENAI_BASE_URL`/`OPENAI_API_KEY`
  or a `providers` entry with a `${VAR}` reference in `.env`; Antigravity reads
  `GEMINI_API_KEY`. One account family, three different variable names; the
  writers must translate without duplicating secrets unnecessarily.
- Model selection: each client stores a default model differently
  (`model`+`model_provider` in Codex, `model.provider/default` in Hermes,
  `model` label in Antigravity). Decide whether the tool sets a default (and
  which) or only publishes the catalog.
- Wire protocol: Codex `wire_api` must match the endpoint (`responses` for Token
  Harbor per vendor docs; `chat` for providers without a Responses API such as
  NVIDIA NIM - to verify against a real Codex run).
- Windows: Codex config is `%USERPROFILE%\.codex`; Hermes has native Windows
  support; Antigravity CLI supports Windows (v1.4.4+). All paths must be
  resolved, not hardcoded.
- Free-allowance burn (already observed): routine probing consumed the first
  Token Harbor account's weekly `:free` allowance; agents on that account now
  fail until 14 Dec. Probing cost per cycle must be budgeted (media probes are
  three extra requests per model); this becomes a settings-level quota guard.
- MCP angle: all three clients support MCP. Our Omega MCP server could be
  registered in Codex (`[mcp_servers.*]`), Hermes (`mcp_servers:`) and
  Antigravity (`mcpServers` in `mcp_config.json`) - likely wanted regardless of
  provider support.

## Open questions to confirm before coding

1. Antigravity scope: MCP-only, Gemini-compatible gateway, key management, or all
   three? (Token Harbor has no Gemini API, so direct provider use is impossible
   without a Gemini-compatible proxy.)
2. Should the tool also register the Omega MCP server in these three clients?
3. Default model policy per client: none, "first free model", or a configured
   `clients.<x>.default_model`?
4. Codex: confirm `wire_api = "chat"` is accepted for NVIDIA-style endpoints
   (vendor docs only show `responses`), and whether to write a dedicated Codex
   provider id per family or one aggregated id.
5. Hermes: prefer the modern `providers:` dict (config v12) over legacy
   `custom_providers:`; confirm the minimum Hermes version to target.
6. Windows: first-class or best-effort for these clients?
7. Secrets: is it acceptable that Codex/Hermes/Antigravity configs end up with
   literal keys (like Zed/auth.json), or must everything stay `${VAR}` references
   even where the client cannot expand them?

## Definition of done (proposed)

- Three writers + settings section + CLI subcommands + daemon wiring, with
  documented per-OS paths and formats.
- Preserves foreign config, validates before write, 0600, atomic, idempotent.
- Tests: golden/merge/idempotency/precedence + cross-build (`make crossbuild`).
- Docs: expanded context (this file), research dossier, AGENTS.md section.
- Verification on this machine: write configs, then run each CLI (where
  installed) to confirm the provider/model appears. None of the three is
  currently installed here, so installation is a prerequisite for live checks.
---

## v2 requirements (arrived after the first research pass)

1. **Unique, correct provider env names per client.** One canonical credential
   namespace (`<FAMILY>_AGENT_<N>`) stays authoritative; each client config
   references it by the name that client understands (`env_key` for Codex,
   `${VAR}` in Hermes' config/.env, bridge-side key for Antigravity). Generated
   configs must never reuse a variable for two accounts/families and must be
   validated for collisions.
2. **A production MCP bridge inside the tool** for clients that cannot take a
   custom provider (Antigravity is Gemini-only), toggleable for clients that
   can. It must be fast, efficient and multithreaded:
   - OpenAI-compatible surface (`/v1/models`, `/v1/chat/completions`, streaming)
     and a **Gemini-compatible surface** (`/v1beta/models`,
     `:generateContent`, `:streamGenerateContent`) so Antigravity CLI can point
     `GOOGLE_GEMINI_BASE_URL` at it;
   - an **MCP server** (stdio and streamable HTTP) exposing at least
     `list_models` and `chat`, so any MCP-capable client (Antigravity App
     included) can use the providers as tools;
   - per-model **multi-key rotation** across every account in the env, with
     cooldowns on 429/403 and exhaustion detection, continuing until the
     allowances are spent.
3. **Key tier detection.** The tool must know whether a key is on a paid plan so
   it can mark models free vs pro. Token Harbor exposes this precisely:
   `GET https://tokenharbor.ai/api/cli/free-tier` (Bearer) returns `plan_name`,
   `on_plan`, `plan_used_pct`, `plan_exhausted`, `used_pct`, `exhausted`,
   `models` (ids the key may call right now), `models_enabled`, `reset_at`.
   NVIDIA keys are free-tier by definition. Tier is persisted per account.
4. **Free/pro registration policy.** A free key registers only free models;
   a pro key may register both when configured (`providers.models = "free_only"
   | "all"`). When both are registered they must be distinguishable exactly like
   the `:free` convention: free ids keep `:free`, pro ids stay plain, labels get
   a `(Free)`/`(Pro)` marker, and duplicate ids across accounts collapse to one.

### Decisions taken (documented so implementation can proceed)

- Bridge listens on `127.0.0.1` by default (port 8091), authenticates with a
  token from settings/env (also accepted as `x-goog-api-key`/`?key=` for the
  Gemini surface and as `Authorization: Bearer` for OpenAI), and never exposes
  upstream keys to clients.
- Bridge model ids are family-qualified (`<family>/<model>`) to avoid collisions
  across NVIDIA/Token Harbor, preserving `:free` inside the id.
- Rotation strategy default: `least_used` within the eligible account set
  (tier-eligible + not cooling down); `round_robin` and `sticky` are options.
  Eligibility for a free model: any account whose free allowance is not
  exhausted; for a pro model: only accounts with `on_plan` (or wallet) that can
  serve it.
- Tier probing cadence: alongside the catalog refresh, cached (the endpoint
  itself caches 15 s), one request per account; results persisted so restarts
  keep eligibility.
- The MCP bridge is registered in Codex (`[mcp_servers.omega]`), Hermes
  (`mcp_servers: omega`), and Antigravity (`mcp_config.json`), and the Gemini
  base URL guidance is written for Antigravity CLI (`GOOGLE_GEMINI_BASE_URL`).

---

## v3 requirements (context management + documentation discipline)

1. **Context management to cut token cost.** The MCP must keep a **hidden,
   unique PROGRESS.md** per session that the agent can read when it has forgotten
   something, and the live context must be **compacted after N requests** so
   nothing is lost while everything unnecessary is dropped (large reduction in
   the working window). The system prompt must steer the read/write/compact
   behaviour.
2. **Research deeply and document every step.** Expand the idea beyond this seed;
   analysis, decisions and step-by-step plans live in
   `docs/CONTEXT-MANAGEMENT.md`; progress is tracked in
   `docs/IMPLEMENTATION-LOG.md`.

Design summary (full detail + invariants + tool schemas in
`docs/CONTEXT-MANAGEMENT.md`):

- `.omega/` hidden workspace dir (0700, self-ignored via `.omega/.gitignore`)
  containing `progress/PROGRESS-<session>.md` (0600, append-only ledger with
  stable ids), `progress/index.json`, and `summaries/CP-<session>-<n>.json`.
- Compaction triggers: `after_turns` (20), `token_budget_pct` (70% of the model
  window) or a hard token cap, plus an explicit tool call. Steps: extract durable
  facts, summarize into a strict JSON checkpoint with a fallback deterministic
  extractor, append a `CP<n>` line to the ledger, rebuild live context (system
  prompt + ledger digest + last `keep_turns` turns + file refs; oversized tool
  outputs replaced by digests), verify invariants (no decision/question/error
  loss, no secrets, budget respected), then emit metrics. The ledger is never
  truncated; anything dropped from the window is retrievable.
- MCP tools: `progress_read`, `progress_append`, `progress_update`,
  `context_compact`, `memory_search`, `context_status`; per-session locks,
  atomic writes, size caps, redaction, concurrent-safe.
- Settings `memory` section (enabled, dir, compaction knobs, strategy, model,
  redaction) with env overrides and live reload.
- The same handlers are exposed by the Omega MCP server and by the bridge MCP
  server, so every client that registers the Omega MCP gets it.

Documentation discipline: every instruction and every step is recorded in
`docs/IMPLEMENTATION-LOG.md`; research and decisions are kept in the three
design documents listed at the end of that log.

---

## v4 implementation status (all pending items from v2/v3)

Implemented and verified: live limit tracking (model + account, persisted,
auto-recheck, config rewrite, bridge eligibility); the bridge (OpenAI + Gemini
surfaces, MCP server, per-model rotation with cooldowns, tier/exhaustion
eligibility); tier detection (`/api/cli/free-tier`) with free/pro marking and
policy filtering; memory/PROGRESS.md ledger + compaction tools + settings;
Codex/Hermes/Antigravity writers with unique env validation and MCP registration;
`bridge` and `write-*` CLI commands; daemon wiring and live reload.

Correction applied from the user's clarification: the bridge/MCP is only for
clients without custom providers (Antigravity). Crush, pi, Zed, Codex and Hermes
keep their native provider configs; MCP registration stays optional for them.

The 401 report was traced to stale provider entries in the Crush machine-state
file (they referenced retired env vars and overrode crushrc); removed and
verified with live completions. All ten keys authenticate; the free allowance on
tok1/tok3/tok4 is spent until 14 Dec, tok5 is active and tok2 is borderline.