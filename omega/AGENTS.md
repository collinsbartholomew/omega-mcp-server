# AGENTS.md — Omega Production (MCP Server + Auto Services)

User documentation lives in `docs/README.md` (index + diagram) and `docs/user/`
(01 overview, 02 quickstart, 03 providers, 04 clients, 05 bridge, 06 memory,
07 configuration, 08 install/update, 09 troubleshooting). Design records and the
instruction-to-implementation map are in `docs/TRACEABILITY.md`,
`docs/IMPLEMENTATION-LOG.md`, `docs/EXPANDED-CONTEXT.md`,
`docs/CLIENT-SUPPORT-RESEARCH.md` and `docs/CONTEXT-MANAGEMENT.md`.

Single Go module `omega` (go 1.27.3) combining the AI media production MCP server and the NVIDIA NIM auto-services daemon.

## Commands (build all with `make build`, output to `bin/`)

| Binary | Command | Purpose |
|--------|---------|---------|
| `media-mcp` | `cmd/media-mcp` | MCP server over stdio for AI agents (Crush) |
| `api` | `cmd/api` | REST API on :8080 (requires `OMEGA_API_KEYS` auth) |
| `worker` | `cmd/worker` | Background job processor |
| `auto-services` | `cmd/auto-services` | Model probing daemon + feed server on :8090 |

`auto-services` subcommands: `run` (probe loop, writes Crush RC files), `once` (single cycle), `status` (print last status), `feed` (HTTP feed server with key pool), `write-rc` (Crush allowlists from state), `write-crushrc`/`write-zed`/`write-codex`/`write-hermes`/`write-antigravity`/`write-goose`/`write-deepai`/`write-claude` (one writer per client), `project` (scan|generate|restore|show), `media-fix`, `bridge` (run|mcp|models|limits), `config` (path/show/init/get/set/unset/validate/reset-defaults), `token [--provider <id>|--bridge]`, `update`, `install`/`uninstall`, and `version`.

## Layout

- `cmd/` — 4 entry points (one dir each)
- `internal/autosvc/` — probing service: config, env (credential discovery), service loop, probe, plan, state, status, files (atomic writes), lock_unix/lock_windows, keyfile, cli, providerjson (shared credential/base-URL helpers), crushrc (Crush provider blocks), clients (Codex/Hermes/Antigravity), zed (editor writer), mediafix (pure-Go SQLite)
- `deploy/` — scheduling templates: systemd system units (Linux — `WantedBy=multi-user.target`/`timers.target`; the installer generates the live units itself), launchd plist (macOS), Task Scheduler script (Windows)
- `internal/feed/` — key pool (health tracking, failover), model feed HTTP server, reverse proxy with key rotation
- `internal/middleware/` — request ID, logging, CORS, rate limiter (trusted-proxy aware), timeout
- `internal/logging/`, `internal/health/`, `internal/metrics/`, `internal/circuit/` — observability
- `internal/mcp/` — 19 MCP tools + feedclient (client for the feed server)
- `internal/providers/` — NVIDIA adapter + YAML registry
- `internal/jobs/` — orchestrator with pgxpool, per-job mutex, ctx-aware queue
- `internal/database/` — pgxpool + schema validation
- `internal/auth/` — hashed API keys, header-only auth, constant-time compare
- `internal/storage/` — S3/MinIO with path validation
- `internal/production/` — ffmpeg assembly with protocol whitelist + path validation
- `internal/quality/` — QC rules (fail-closed on unknown types)
- `internal/continuity/` — atomic counters, parameterized SQL

## Runtime settings (`internal/settings`)

Every runtime knob lives in one JSON file, `~/.config/omega/settings.json` (override with `OMEGA_SETTINGS_FILE`), managed by `omega-auto-services config`:

- `config init [--force]` writes the complete document with the built-in defaults (`config reset-defaults` does the same); `config show` prints the *effective* value of every setting (defaults + file + environment); `config get/set/unset <dot.path>` reads and edits individual keys (`config set autoservices.interval 5m`, `config set providers.families.0.enabled false`); `config validate` checks the file without starting anything; `config path` prints the location.
- Precedence is defaults < file < environment, so existing `OMEGA_*`/`SERVER_*`/`DB_*`/`JOB_*` variables keep working and always win. A value that is only in the file stays as written.
- The loader rejects unknown fields (a typo fails loudly) and validates the whole document at once, reporting every problem in one message. `config set` validates before writing, so a bad edit never lands.
- The daemon watches the file and applies changes to a running process: probe interval, timeouts, concurrency, probe-slot cap, overload cooldown, media-fix settings, writer enable/paths, provider families and account keys, feed limits, and the log level/destination are all live. An invalid edit is logged and the running configuration stays untouched. Set `autoservices.reload_interval` to `0` to disable watching.
- Sections (17, matching the `Settings` struct): `autoservices` (daemon + writers + reload), `media_fix`, `providers` (families, `keys_file`, inline `accounts`, `max_accounts`), `feed` (server + rate limits + key pool), `logging`, `server`, `database`, `storage`, `nvidia`, `mcp`, `job`, `update`, `bridge`, `limits`, `memory`, `clients`, `agents`. The non-autoservices sections are honoured by `internal/config`, i.e. by `cmd/api`, `cmd/worker` and `cmd/media-mcp`, whenever the file exists.
- Platform paths resolve per OS: Zed settings live in `%APPDATA%\Zed\settings.json` on Windows and `$XDG_CONFIG_HOME/zed/settings.json` (else `~/.config/zed`) elsewhere.

## Releases, self-update and privileged install

- Version identity is injected at link time (`internal/version`, `-X omega/internal/version.Version=...`); `omega-auto-services version` prints it. `make dist` cross-builds linux/darwin/windows x amd64/arm64 archives (tar.gz/zip), per-asset `.sha256` files and `latest.json` (via `cmd/release-manifest`).
- `latest.json` is the update contract: `{version, notes, platforms: {"linux-amd64": {name, sha256, size, url?}}}`. `.github/workflows/release.yml` builds and attaches it on every `v*` tag, so the manifest URL is `https://github.com/<owner>/<repo>/releases/latest/download/latest.json`. The updater also understands the GitHub "latest release" API and follows its `latest.json` asset.
- Self-update lives in `internal/updater` and is driven by the `update` settings section (`enabled`, `manifest_url`, `check_interval`, `auto_apply`, `allow_prerelease`, `require_checksum`, env `OMEGA_UPDATE_*`). With no manifest URL the checker is inert.
  - `update check|apply|status` for manual control; the daemon polls on `check_interval`, and on a newer version it downloads the archive, **verifies sha256** (required unless `require_checksum=false`), extracts the binary, snapshots the current one to `<binary>.previous`, and replaces it atomically.
  - On Unix the running process keeps executing the old image, so replacement never interrupts a cycle; the daemon re-execs from its idle select loop (`updater.Reexec` -> `syscall.Exec`, same PID, lock re-acquired). Windows cannot exec in place: the destination is renamed to `.stale`, the new image moved in, and a child process is started before the old one exits; a service manager sees one restart.
- Privileged install: `omega-auto-services install [--dry-run] [--user] [--no-timer] [--bin PATH]`, `uninstall` the reverse. Root/Administrator is required for system installs (`installer.IsPrivileged` checks euid on Unix and token elevation on Windows) and the failure message says so; `--user` installs a Linux user unit / macOS LaunchAgent without root. Plans are pure data (`installer.Plan`), so `--dry-run` prints exactly which unit/plist files and commands would run. Linux writes systemd units (daemon + optional 30-minute sync timer), macOS writes launchd plists (`launchctl bootstrap`), Windows uses `sc.exe` plus a scheduled task for the sync pass.

## Live limits, bridge, memory, and external client writers

- **Live limit tracking** (`settings.limits`): probing records 429/402/503 with
  Retry-After; `ModelState.LimitKind/LimitUntil/LimitReason` and the account
  quota fields (`<provider>.account.json`) persist it; limited models are
  suppressed from allowlists and re-probed by `RunLimitRecheck` on
  `limits.monitor_interval` until they answer again. `bridge` reads the same
  state for rotation eligibility.
- **Bridge** (`settings.bridge`, `internal/bridge`): one listener that speaks
  OpenAI (`/v1/models`, `/v1/chat/completions`, `/v1/responses`), Anthropic
  (`/v1/messages`, the surface Claude Code speaks, tools included) and Gemini
  (`/v1beta/models`, `:generateContent`, `:streamGenerateContent`, tools
  included) plus MCP
  (`bridge mcp`). Token auth is mandatory when enabled: any one of Bearer,
  `x-goog-api-key` or `?key` is accepted, and the server refuses to start with
  an empty `auth_token` unless `bridge.allow_anonymous=true` (loopback bind
  only). Per-model rotation is `least_used` (default), `round_robin` or
  `sticky`; an account whose tier/allowance cannot serve the model, or whose
  model/account limit is active, is skipped; a 429/402/403/5xx cools that
  account down and the request moves to the next, and the largest upstream
  `Retry-After` is relayed to the client. `stream:true` responses are proxied
  chunk by chunk (flushed per write, `X-Accel-Buffering: no`). Streaming is
  protocol-faithful: the Responses stream emits the full event lifecycle
  (`content_part.done`, `output_text.done`, `function_call_arguments.delta/done`)
  and reports a truncated upstream as `status: "incomplete"` with
  `incomplete_details.reason` instead of a false success; the Gemini stream
  emits `usageMetadata` even when the provider sends it in a separate final
  chunk. Bodies over 32 MiB are rejected with 413; upstream headers time out
  after 30 s and non-streaming calls after 120 s. Model ids are family-qualified
  (`tokenharbor/deepseek-v4.1-flash:free`). The daemon starts it when enabled and
  restarts it on settings reload. Scope: clients WITHOUT custom providers
  (Antigravity App/IDE; Antigravity CLI via `GOOGLE_GEMINI_BASE_URL` +
  `customModelsConfig`); clients with native providers keep them.
- **Memory / context management** (`settings.memory`, `internal/memory`): hidden
  `.omega/` (0700, self-ignored) holds `progress/PROGRESS-<session>.md` (append
  only, stable ids, redaction) and `summaries/CP-*.json`; MCP tools
  `progress_read|progress_append|progress_set_goal|context_compact|memory_search|context_status|memory_instructions`.
  Compaction is driven by the agent (the server cannot rewrite a client's
  window): it supplies structured items, the store persists them, verifies none
  were lost, and returns a small digest; triggers (turns/token cap/window %) tell
  it when. Design and invariants in `docs/CONTEXT-MANAGEMENT.md`.
- **External client writers** (`settings.clients`): `write-codex` (managed TOML
  block with `[model_providers.*]`; every provider points at the bridge with
  `wire_api = "responses"`, `model_catalog_url` and `auth.command` =
  `omega-auto-services token` (the bridge token; NVIDIA NIM has no
  `/v1/responses` route of its own, verified by probe, so the bridge is
  mandatory and also rotates the upstream accounts); Codex
  removed the `chat` wire API and refuses to load a config that sets it),
  `write-goose` (one declarative provider JSON per account in
  `~/.config/goose/custom_providers/`, `api_key_env` = the account variable),
  `write-hermes` (`providers.<id>` with `${VAR}` refs + `~/.hermes/.env`
  seeding), `write-antigravity` (`mcpServers.omega` -> `bridge mcp`, optional
  Gemini `customModelsConfig`), `write-claude` (Claude Code's
  `~/.claude/settings.json`: env block with `ANTHROPIC_BASE_URL`/`ANTHROPIC_AUTH_TOKEN`
  -> the local bridge, which serves the Anthropic Messages API for clients that
  only speak Anthropic, plus the MCP registration), `write-deepai` (the deepai-code app's
  `~/.pi/agent/models.json` + `auth.json`: `$<FAMILY>_AGENT_<N>` references
  in models.json, literal credentials only in auth.json). All merge-only,
  backed up, idempotent, 0600, and
  gated by `only_if_installed` (default true). Provider credential variables are
  validated for uniqueness (`<FAMILY>_AGENT_<N>`).
- **Per-project configuration**: any directory that hosts a supported agent's
  state folder (`.crush`, `.codex`, `.claude`, `.gemini`, `.hermes`, `.goose`,
  `.zed`) gets `<project>/.omega/project.json` — a hidden (0700 dotfolder)
  protected (0600) record of the project, the agents found, and the
  project-scoped defaults (families, model policy, memory toggle, bridge
  endpoint); it never carries a credential. The daemon writes it at startup
  (`omega-auto-services project scan [paths]` forces one; roots come from
  `OMEGA_PROJECT_ROOTS`, default `$HOME`), keeps the previous version at
  `.omega/project.json.bak`, and `omega-auto-services project restore <path>`
  puts that backup back (the file it replaces is kept as `.bak.restored`, so a
  restore is itself revertible). `project show <path>` prints what is on disk
  and whether a backup exists. A manual regeneration is
  `omega-auto-services project generate <path>`.
- **Crush gotcha (401s)**: `~/.local/share/crush/crush.json` merges last and
  overrides crushrc; stale provider entries referencing retired variables (for
  example `$NVIDIA_NIM_API_KEY`) silently blank the keys and every request is
  unauthorized. Keep that file free of provider entries the daemon manages.
  `crush models` proving a model exists does not prove auth; run one completion
  per provider after config changes.

## Security requirements (enforced in code)

- **Feed server** (`:8090`): requires `OMEGA_MODEL_FEED_AUTH_TOKEN` (bearer auth on all `/v1/feed/*` routes). Never returns raw keys without auth. Body limited to 64KB. Server has read/write/idle timeouts. CORS is explicit-origin, no credentials.
- **REST API** (`:8080`): requires `OMEGA_API_KEYS` (hashed at rest, header-only, no query params). Rate limited (100rps/200 burst per IP, capped at 10k IPs). Server timeouts set. Binds to `127.0.0.1` by default.
- **TLS**: `DB_SSL_MODE=require` and `STORAGE_USE_SSL=true` by default. Provider base URLs must be `https://` (localhost exempt).
- **Rate limiter**: trusts `X-Forwarded-For`/`X-Real-IP` only from loopback or `OMEGA_TRUSTED_PROXIES` CIDRs.
- **DB**: uses `pgxpool` (never shared `*pgx.Conn`). DSN passwords sanitized from error messages. All queries parameterized.
- **ffmpeg**: `-protocol_whitelist file,pipe`, paths validated against traversal, `exec.CommandContext` with timeout.
- **Storage**: asset paths validated (no `..`, absolute paths, control chars). Presigned URLs clamped.
- **Keys**: never logged, `json:"-"` in structs, key files `0600`, state dirs `0700`, atomic writes.
- **Docker**: runs as non-root user `omega` (uid 1000), `no-new-privileges`, drops all caps, pids/memory/cpu limits, healthcheck, pinned image versions, no secrets in image, DB/storage ports bound to `127.0.0.1` only.
- `.gitignore` excludes `.env`, keys, binaries.

## Essential commands

```
make all          # fmt → vet → test -race → build
make audit        # vet + govulncheck + go mod verify
make crossbuild   # GOOS=linux/darwin/windows x amd64/arm64, CGO disabled
make build        # builds all 4 binaries to bin/
make test         # go test -race -count=1 ./...
make clean
```

## Config (env vars)

See `.env.example` for the full list. Critical: `OMEGA_MODEL_FEED_AUTH_TOKEN` (feed server), `OMEGA_API_KEYS` (REST API), `NVIDIA_API_KEY_1/2/3` (feed key pool), `DB_*` (Postgres, TLS required), `STORAGE_*` (MinIO, TLS required). Config writers: `OMEGA_CLIENTS_*` / `OMEGA_ZED_ENABLED|_SETTINGS_PATH` (default `~/.config/zed/settings.json`), `OMEGA_CRUSH_ENABLED|_PATH|_REQUEST_TIMEOUT`, `OMEGA_TOKENHARBOR_ENABLED=false` to skip Token Harbor entirely.

## Testing

`go test -race -count=1 ./...` — race detector always on. Tests cover autosvc (probing, plan, state), feed (keypool, endpoints), jobs, auth, middleware, registry.

## Gotchas

- `auto-services feed` panics if `/health` is registered twice — fixed; health handler comes from the health registry only.
- The `feed` command requires `OMEGA_MODEL_FEED_AUTH_TOKEN` set when `OMEGA_MODEL_FEED_ENABLED=true`; without a token it now refuses to start instead of serving keys unauthenticated.
- Every Crush rc credential line is parsed, never executed: the shell-rc fallback uses a `while read` loop with a charset check (an `eval` of dotfile content would run any payload the grep filters did not catch), and each `provider add` is additionally guarded by the family key prefix (`nvapi-*`, `thk_*`) so a wrong-family or malformed key can never reach the provider (NVIDIA answers a non-nvapi credential with 401 "Invalid JWT serialization: Missing dot delimiter(s)").
- Per-modality (image/audio/video) probes carry their own deadline (`autoservices.media_probe_timeout`, default 5m, `OMEGA_MEDIA_PROBE_TIMEOUT_SECONDS`): a hung modality endpoint can no longer hold a provider slot for the whole cycle.
- Per-model probe failures escalate the backoff (5m -> 10m -> ... -> 60m cap) instead of re-probing every 5 minutes forever.
- Coarena is a paid OpenAI-compatible catalog: the base URL is https://coarena.ai/api/v1 because every client appends its own /chat/completions (the bare /api is the Anthropic SDK base and answers 404 to a chat route). The family carries models="all" so a global free_only policy does not filter it, its prices arrive as strings under prompt/completion, and its capability block declares vision. Turning the family on is config set providers.families.<n>.enabled true plus COARENA_AGENT_1.
- All binaries set a Go soft memory limit (`OMEGA_MEMORY_LIMIT_MIB`, default 512, matching the systemd unit's MemoryMax) so the GC works before the OOM killer arrives.
- MCP tools that are stubs (approve_asset, register_asset, assemble_timeline, export_video) return explicit not-implemented errors — they do NOT return fake success.
- Quality controller fails closed on unknown asset types.
- `pgx.Conn` is never shared across goroutines; always use `pgxpool.Pool`.
- Job state is protected by per-job mutex; `GetStatus` returns a copy.
- `OMEGA_PROBING_ENABLED=false` turns the daemon into the session media fix only: no model probes, no model list refresh, and no allowlist rewrites, so it cannot interfere with how Crush connects to a provider. Crush then owns its own model list.
- The curated NVIDIA model list lives in `~/.config/crush/nvidia{1..5}-models.rc` (generated by `omega-auto-services once` from the live catalog; the allowlist is the only thing Crush reads besides the provider blocks in `crushrc`) (one `model add` line per verified model). Provider discovery is off on purpose: NVIDIA's `/models` endpoint still advertises models whose pool is saturated (for example `moonshotai/kimi-k3.1-pro`), and Crush has no model exclusion flag, so discovery would put a broken model back into the picker.
- The session media fix streams one message at a time. It plans the media locations per session, then rewrites only the messages that need it, so its memory is bound by the largest single message instead of the session size. Sessions whose message count and highest row id did not change are skipped on later cycles, and `OMEGA_MEDIA_FIX_MAX_DB_BYTES` skips oversized session databases. The systemd unit caps the daemon with `MemoryMax=512M`, `MemoryHigh=256M`, `CPUQuota=25%` and `TasksMax=64`.
- NVIDIA's router queue is per model id and shared by every API key of the account. A model that answers 503 `Overloaded` (for example `moonshotai/kimi-k3.1-pro`) cannot be rescued by switching keys. It has to be removed from the model list, and parallel agents have to be spread over different model ids (a dispatch accepts a `model`/`provider` override) instead of piling up on one id.
- Crush merges `~/.local/share/crush/crush.json` last, so its `models`/`recent_models` win over the rc files. A stale entry there keeps sending sessions to a broken model even when the rc files are correct.
- Token Harbor is a second provider family: accounts come from `TOKENHARBOR_AGENT_1..N` (`tokenharbor`, `tokenharbor2..5` today), discovered exactly like the NVIDIA accounts. Legacy `tokenharbor*.env`/`nim*.env` key files are still honoured as a fallback, but only for a family that has no environment account, so the environment always wins and a stale file cannot shadow a rotated key. Everything else is derived from the live catalog: `GET https://tokenharbor.ai/v1/models` carries `context_length` (parsed in addition to NVIDIA's `context_window`), a `label` (used as `--name` and as the pi/Zed display name), `max_output_tokens`, `reasoning.can_disable` (drives `--thinking always`: reasoning stays on by default, since a toggleable flag let an in-session toggle silently disable it) and `pricing`. Free selection is enforced at the catalog (`Prober.SetFreeOnly`): an entry survives only when its id ends in `:free` or every price is zero, so a billed route can never reach a Crush allowlist. A `FreeOnly` provider emits no `--reasoning-effort` for models whose reasoning surface is unknown (`can_disable` null), and `--default-max-tokens` comes from the provider/model metadata.
- The Zed writer (`internal/autosvc/zed.go`, `write-zed`) only recognises custom providers nested under `language_models.openai_compatible.<name>`. A flat `language_models.<name>` entry is silently ignored by Zed, which is how a "configured" file ends up showing no providers. The writer keeps the document as raw JSON so every foreign setting, foreign provider and top-level key survives; it merges `api_url`, `api_key`, an Authorization `custom_headers`, and `available_models` (`max_tokens`/`max_input_tokens`/`context_window` from the allowlist context, `max_output_tokens` from `--default-max-tokens`, `supports_images`/`supports_thinking` from the parsed flags).
- Every writer points a provider at its own `BaseURL` (`providerBaseURL`), so a Token Harbor provider is never sent to NVIDIA's endpoint; generated `*-models.rc` files carry the thinking/context/default-max-tokens flags that the client surfaces understand.
- There is no external sync script: model discovery, free/paid selection, context/thinking metadata, the health probes, and every config writer (Crush rc/`crushrc`, Codex, Hermes, Antigravity, Zed) live in `internal/autosvc`. `omega-auto-services once` is the single entry point that refreshes every config; run it on a timer if the live model list must stay current.

- Provider credentials are discovered from the environment, one account per numbered variable: `NVIDIA_AGENT_1..N`, `TOKENHARBOR_AGENT_1..N` (`internal/autosvc/env.go`). Account numbers may have gaps and are preserved in the provider ID; account 1 of Token Harbor keeps the bare id `tokenharbor` while NVIDIA keeps `nvidia1`. Adding an account is exporting one variable; there is no provider file to keep in sync. `OMEGA_<FAMILY>_ENABLED=false` skips a whole family, and `OMEGA_KEYS_FILE` points at a `KEY=VALUE` file for hosts without a shell profile.
- Every malformed account is skipped with a warning rather than probed or written: an empty or whitespace-only value, a value with whitespace inside, a key missing its family prefix (`nvapi-` for NVIDIA, `thk_` for Token Harbor), or a key that duplicates an earlier account. Warnings are logged at startup and stored in `status.json` under `warnings`. A broken key therefore never takes the working accounts down with it; a key that is well-formed but rejected by the provider shows up as a failed model list (401/403) and the previous allowlist is kept.
- The daemon runs as a service and does not inherit an interactive shell, so it also reads credential lines from `~/.zshrc`/`~/.zshenv`/`~/.zprofile`/`~/.bashrc`/`~/.bash_profile`/`~/.profile`. Only `<FAMILY>_AGENT_<N>` names are taken from those files and they are parsed, never executed (lines with command substitution, backticks, or unterminated quotes are ignored). Every other `OMEGA_*` setting must come from the real process environment, so a personal `~/.zshrc` exporting `OMEGA_BASE_URL` cannot silently redirect the daemon.
- Crush reads the same variables: `~/.config/crush/crushrc` loops over `NVIDIA_AGENT_<n>` and `TOKENHARBOR_AGENT_<n>` with plain bash (`eval "key=\${VAR:-}"`, `while` loop, no `seq`), so Crush must be launched from a shell that exports them.
- The tool is portable by design: the daemon lock is build-tagged (`lock_unix.go` uses `flock`, `lock_windows.go` uses `LockFileEx`), atomic writes go through `replaceFile` (`replace_windows.go` clears a read-only destination and retries on `ERROR_SHARING_VIOLATION`, which `os.Rename` alone cannot survive), the SQLite driver is pure Go (`modernc.org/sqlite`, DSN built by `sqliteDSN` with `_pragma=busy_timeout(...)`/`_pragma=journal_mode(WAL)`), key-permission warnings are skipped on Windows (synthesized mode bits), and Zed's settings path resolves to `%APPDATA%\Zed\settings.json` on Windows and `~/.config/zed/settings.json` elsewhere. `make crossbuild` (and the CI crossbuild job) compiles all six platform/arch pairs with CGO disabled and cross-`go vet`s Windows/macOS; tests assert file modes through `assertPerm`/`testHome`/`testPath` so the suite is green on Windows runners too. Do not reintroduce a CGO-only dependency.
- Credential handling in generated files: `~/.config/zed/settings.json` holds a literal `api_key` (Zed has no environment expansion), while Codex, Hermes and the generated `crushrc` keep only `$<FAMILY>_AGENT_<N>` references. Treat any file that carries a literal key as a secret (0600) when sharing a machine.

- There is no DeepAI provider any more: the DeepAI/DEEPINFRA family, its `DEEPINFRA_AGENT_<N>` credentials and its allowlist writers were removed (DeepAI's task-style API answers every call with 402 "Pro members only", so it cannot serve as an OpenAI-compatible provider). The deepai-code app itself is unaffected and Omega keeps configuring it: `write-deepai` (and every sync) refreshes `~/.pi/agent/models.json` + `auth.json` (`internal/autosvc/deepai.go`, settings `clients.deepai_code`, `OMEGA_DEEPAI_CODE_ENABLED|_AGENT_DIR`), merging with what the app wrote and referencing credentials as `$NVIDIA_AGENT_<N>` variables so no key lands in models.json. The app's own settings (`~/.deepai-code/userdata/settings.json`) remain a manual step.
- The auto-services daemon must NOT re-probe every model on every cycle. Healthy models keep their verified state for `OMEGA_HEALTHY_RECHECK_SECONDS` (default 1h), media (image/audio/video) probes run at most once per `OMEGA_MEDIA_RECHECK_SECONDS` (default 6h), and failures back off exponentially (5m → 60m cap). Re-probing everything every cycle saturates NVIDIA's router queue and breaks concurrent Crush sessions with 503 `Overloaded` responses. A provider that answers 503 is paused for `OMEGA_OVERLOAD_COOLDOWN_SECONDS`, and the probe run for that provider stops immediately.
- The probe schedule must be persisted even when the allowlist is not rewritten. A cycle that ends with "no successful probes" or "degraded" keeps the previous allowlist but still stores the backoff, otherwise the same models are probed again on every cycle.
- NVIDIA's free endpoint cold-starts a model per account and the router gives up after a 15 s queue wait (`max_wait_ms`), so the first request to a cold model answers 503. Crush retries it. Do not "warm up" models with extra probes: every probe is another queued request that pushes the user's request past the limit.
- Probe slots are a shared `chan struct{}` across providers. `make(chan struct{}, 0)` is unbuffered and deadlocks probes; always use `probeSlotLimit()` and treat `cap(slots) == 0` as "no limit".
- A media probe that the provider answers without naming the modality is inconclusive. It still counts as an attempt for scheduling, so unknown modalities fall back to the name heuristic instead of being re-probed every cycle.