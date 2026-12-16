# Omega — NIM account router, config writer, and MCP bridge

Omega is a production service that keeps every account of every provider you
use in one registry, keeps every client configuration you own in sync with
what those accounts can actually serve *right now*, and bridges the wire
protocols for clients that have no custom-provider support of their own.

One binary (`omega-auto-services`) is the daemon, the config writer, the
bridge, and the feed; `media-mcp` is the MCP server clients launch. This
document covers what the tool does, how to install and run it, how to
configure it, and how to extend it.

---

## 1. What it does

| Responsibility | Where | What it means in practice |
|---|---|---|
| **Account discovery** | `internal/autosvc/env.go` | Accounts are environment variables `NVIDIA_AGENT_1..N`, `TOKENHARBOR_AGENT_1..N`, `HMS_AGENT_1..N`, `COARENA_AGENT_1..N`, … one key per variable, gaps preserved. A malformed key is skipped with a warning and never takes the healthy accounts down. |
| **Capability probing** | `internal/autosvc/probe.go`, `plan.go` | Every model is probed before registration: chat liveness, image/audio/video modality, per-model limits, overloads, and the provider's own reason when a model cannot be served. Provider-declared capability blocks (e.g. Coarena's `capabilities.vision`) are used directly. Nothing is hardcoded. |
| **Config writing** | `internal/autosvc/{crushrc,clients,goose,zed,claude,deepai,projectconfig}.go` | Crush (`crushrc` + `<id>-models.rc`), Codex, Antigravity, Hermes, Goose, Zed, Claude Code, and the deepai-code pi agent. Every writer merges only its own keys, backs up, is idempotent, writes 0600, and never touches settings it does not own. |
| **The bridge** | `internal/bridge/` | One HTTP listener speaking OpenAI (`/v1/chat/completions`, `/v1/responses`), Anthropic (`/v1/messages`), and Gemini (`/v1beta/…`), with per-model account rotation, tier/limit-aware eligibility, Retry-After relay, and provider-specific error handling. |
| **The MCP servers** | `cmd/media-mcp`, `internal/bridge/mcp.go` | The media tools for clients, and (on the bridge) catalog/chat/limits plus the memory tools. |
| **Limit tracking** | `internal/autosvc/tier.go`, `service.go` | Free/pro per key, per-account allowance, per-model limits (429/402/503 + Retry-After). Limited models are annotated out of the configs and re-probed until the limit lifts. |
| **Session health** | `internal/autosvc/mediafix.go` | Sweeps every Crush session database on the machine and repairs poisoned sessions (base64 media storms, NUL/C0 control bytes) with compare-and-swap writes and post-write verification. |
| **Live configuration** | `internal/settings/` | One JSON settings file (defaults < file < environment) with live reload, strict unknown-key rejection, and `config init/show/get/set/unset/validate/reset-defaults`. |
| **Install and update** | `internal/installer/`, `internal/updater/` | Per-OS service installation (systemd/launchd/schtasks) and sha256-verified self-update that swaps the binary without interrupting the running cycle. |
| **Per-project configs** | `internal/autosvc/projectconfig.go` | Any directory hosting an agent folder (`.crush`, `.codex`, `.claude`, …) gets `.omega/project.json` — hidden, 0600, backed up, with `project scan/generate/restore/show`. |

---

## 2. Provider families

A family is a provider plus its quirks. Discovery, probing, free/paid
classification, wire protocol, and the model-catalog fields are all per family
(in `internal/settings/defaults.go`).

| Family | Base URL | Key prefix | Wire | Notes |
|---|---|---|---|---|
| `NVIDIA` | `https://integrate.api.nvidia.com/v1` | `nvapi-` | chat | Catalog has no pricing; per-account model functions; 401 JWT-serialization vs 403 Authorization-failed |
| `TOKENHARBOR` | `https://tokenharbor.ai/v1` | `thk_` | responses | Allowance endpoint per key; `:free` ids |
| `HMS` | `https://100milionseek.top/v1` | `hms-` | chat | Custom-endpoint models (judge models on `/v1/systemone`) are excluded from chat allowlists |
| `COARENA` | `https://coarena.ai/api/v1` | `coa_` | responses | Declared capability block; string-encoded pricing |
| … | add a family, not a special case | | | |

Adding a family = one entry in `defaults.go` plus any probe/writer branches
the family's quirks need. See `docs/CLIENT-SUPPORT-RESEARCH.md` for the
per-provider research notes each family was built from.

---

## 3. Install and run

```sh
cd omega
make build                      # → bin/{auto-services,media-mcp,api,worker}
make dist VERSION=1.3.0         # → dist/1.3.0/*.tar.gz|zip + .sha256 + latest.json
```

Install the service (per OS, generates the unit itself):

```sh
omega-auto-services install --dry-run     # prints exactly what would happen
omega-auto-services install               # systemd (Linux) / launchd (macOS) / sc.exe+scheduled task (Windows)
omega-auto-services install --user        # user-level service, no root
omega-auto-services uninstall
```

Release: tag `vX.Y.Z`, and `.github/workflows/release.yml` cross-builds every
platform and publishes `latest.json`. The updater then checks
`update.manifest_url` (default: this repository's `latest/latest.json`),
verifies the sha256, replaces the binary and re-execs on the same PID — the
running cycle is never interrupted.

---

## 4. The credential rule (read this before anything else)

Accounts are discovered **only** through `<FAMILY>_AGENT_<N>` variables:

```sh
export NVIDIA_AGENT_1="nvapi-..."        # → provider id nvidia1
export TOKENHARBOR_AGENT_5="thk_..."     # → tokenharbor5
export HMS_AGENT_1="hms-..."
export COARENA_AGENT_1="coa_..."
```

* Gaps are preserved; adding an account is exporting one variable.
* The key must carry the family's prefix (`nvapi-`, `thk_`, `hms-`, `coa_`).
  NVIDIA answers any credential that is not an `nvapi-` key with
  `401 Invalid JWT serialization: Missing dot delimiter(s)` — that error is
  always a wrong-family or malformed key, never an auth outage.
* Put them in `~/.zshrc` (the daemon also parses that file for hosts without
  a profile). Where a client cannot read an environment variable at request
  time (Goose, Zed settings, the deepai-code agent), the writer copies the
  literal key into that client's own machine-local 0600 file.

`docs/SETUP-GUIDE.md` is the full operator guide.

---

## 5. The clients

| Client | Mechanism | Notes |
|---|---|---|
| Crush | `crushrc` + `<id>-models.rc` | env-key references only; family-prefix guard; `--reasoning-effort`, `--context-window`, `--supports-images` per model |
| Codex CLI | `config.toml` managed block | always the bridge (`wire_api = "responses"`); NVIDIA has no Responses route of its own |
| Claude Code | `settings.json` env block | `ANTHROPIC_BASE_URL` → the bridge's `/v1/messages` |
| Antigravity | `mcp_config.json` + CLI `settings.json` | MCP-only for the app; CLI gets the Gemini surface |
| Hermes | `config.yaml` + `.env` | env references in config, literal keys in the 0600 `.env` |
| Goose | `custom_providers/<id>.json` | literal key in the 0600 file (Goose resolves `api_key_env` in its own process) |
| Zed | `settings.json` `language_models.openai_compatible` | literal key; Zed has no env expansion |
| deepai-code | `~/.pi/agent/models.json` + `auth.json` | `$VAR` refs in models.json, literal key only in auth.json |

Every writer is gated by `only_if_installed` (default true), so nothing is
written for software that is not installed.

---

## 6. Configuration

One file, `~/.config/omega/settings.json` (override with
`OMEGA_SETTINGS_FILE`), 17 sections, every runtime knob:

```sh
omega-auto-services config init                 # complete document with defaults
omega-auto-services config show                 # effective values (secrets redacted)
omega-auto-services config set autoservices.interval 5m
omega-auto-services config get bridge.port
omega-auto-services config unset clients.codex.model  # back to the default
omega-auto-services config validate
```

Precedence: defaults < file < environment. The daemon watches the file and
applies live (interval, timeouts, concurrency, limits, writers, families,
logging) without a restart; an invalid edit is rejected and the running config
stays. Your values are never overwritten by an update — only the binary is
replaced, and newly added settings appear with their defaults.

`config set` validates any list setting (`mcp.models`, `chatgpt_accounts`,
…) and grows list indices on demand.

---

## 7. The bridge and the MCP

```
POST   /v1/chat/completions     OpenAI chat
POST   /v1/responses            OpenAI Responses (Codex)
POST   /v1/messages             Anthropic Messages (Claude Code)
GET    /v1/models               catalog with modalities, free/pro, context
POST   /v1beta/models/…:generateContent[:streamGenerateContent]   Gemini
```

*(The `GET /v1/limits` HTTP route this section used to list was removed from
the bridge in commit d746a77 — "Remove the limits status surface" — and never
existed in the Rust port. Per-account tier and active limits are read with
`omega-auto-services bridge limits` and from `status.json`.)*

* Auth is mandatory (`bridge.auth_token`; Bearer, `x-goog-api-key`, or `?key`).
* Rotation is `least_used` (default) / `round_robin` / `sticky`, and an
  account is skipped when its tier, allowance, or a per-model limit disqualifies
  it. On 429/402/403/5xx the account is benched with the provider's Retry-After
  and the request rotates. When **every** account answers 503 "busy", the
  bridge waits the provider's own hint (5 s default) and retries once — a
  transient overload serves the turn instead of failing the agent.
* The MCP surface is a config choice: `mcp.enabled=false` makes the install
  config-population only, and `mcp.models` scopes which models it exposes
  (`nvidia/*`, exact ids, empty = all).

---

## 8. Architecture at a glance

```
cmd/auto-services ──► internal/autosvc ──► internal/settings      (config + reload)
   ├─ run/once ──────► probe loop ──► plan ──► state/allowlists ──► writers (per client)
   ├─ bridge ────────► internal/bridge ──► providers (rotation, limits)
   ├─ feed ──────────► internal/feed (key pool)
   └─ media-fix ─────► internal/autosvc/mediafix (session DB sweeper)
cmd/media-mcp ──────► internal/mcp (tools + context management)
cmd/api, cmd/worker ─► internal/{jobs,database,storage,production}
```

State lives in `~/.local/state/omega-auto-services/` (0700): per-provider
model state, per-account tier/limits, the status file, and the daemon lock.
Client configs live where each client expects them. Nothing sensitive is
written outside those paths.

---

## 9. Documentation map

| Document | Contents |
|---|---|
| `docs/SETUP-GUIDE.md` | the operator guide (credentials, install, update, clients) |
| `docs/user/01..09` | overview, quickstart, providers, clients, bridge, memory, configuration, install, troubleshooting |
| `docs/INSTRUCTIONS-TRACKER.md` | every user instruction and its status, with evidence (Go-era record; its source file `INSTRUCTIONS-FULL.md` is no longer in the tree — the recovered record is `TOTAL-PROMPTS.MD` + `PROMPT-INSTRUCTION-MATRIX.md` at the repo root) |
| `docs/CONTEXT-MANAGEMENT.md` | the memory/compaction design |
| `docs/CLIENT-SUPPORT-RESEARCH.md` | provider/client research notes |
| `docs/TRACEABILITY.md` | instruction → implementation map |
| `docs/IMPLEMENTATION-LOG.md` | the chronological implementation record |
| `AGENTS.md` | the machine-facing project contract |

---

## 10. Development

```sh
make all          # fmt → vet → test -race → build
make audit        # vet + govulncheck + go mod verify
make crossbuild   # 6 OS/arch combos, CGO disabled
```

* Go 1.27+, pure Go (no CGO); `modernc.org/sqlite` for session databases.
* Tests are hermetic: env credential variables are scrubbed, so a developer
  machine with real keys never leaks one into a fixture or a log.
* Locking: `flock` on Unix, `LockFileEx` on Windows; atomic writes go through
  `atomicWrite` (temp → fsync → rename → dir fsync).

## 11. Status and limits (honest list)

* Native clients (Crush, pi, Zed) do not rotate keys per request; they point
  at one account, and the daemon drops limited/exhausted models from that
  account's allowlist and re-probes until the limit lifts. Rotation is a
  bridge/MCP feature.
* Antigravity **App/IDE** has no custom-endpoint support; it gets the MCP
  server, not a provider table.
* The compaction of a *client's* conversation window is agent-executed: the
  server meters, decides, and hands over an exact drop list; the agent
  performs it. For bridge traffic the bridge performs the reduction itself.
* DeepAI (the task-style API) is not a chat provider and is not integrated;
  the deepai-code app's own setup is untouched.
