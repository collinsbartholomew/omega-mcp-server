# Cline — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used (SOFTWARE):** runtime behaviour of the Cline clients (VS Code
extension + `cline` CLI, which share one storage/SDK core) — config-resolution
precedence, malformed-config behaviour, timeouts, concurrency, missing/invalid-key
behaviour, rate-limit behaviour, streaming, and session/state handling.

**Sources:** repository at `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/repos-src/cline`
(commit `df56020eed56a6f375e39f04746968d41d0b4df6`, 2026-12-13; read 2026-12-14).
Evidence paths below are relative to that repository root. License Apache-2.0.

## Config-resolution precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Settings resolution chain | `remote config > session override > task settings > global settings` for every settings key (first non-`undefined` wins); global *state* keys resolve `remote config > global state` | An org remote-config value silently outranks the local file; a bridge that reads only `globalState.json` misses it | `apps/vscode/src/core/storage/StateManager.ts:464-482,716-733` |
| Session overrides | In-memory only, **never persisted**; used for CLI flags like `--yolo` so a run cannot rewrite the user's saved settings | Per-run flags vanish on restart | `apps/vscode/src/core/storage/StateManager.ts:345-358` |
| CLI startup precedence | `explicit CLI flag -> persisted global setting -> built-in default` for mode, tool auto-approval and compaction mode (so TUI choices survive restarts) | A persisted setting beats the built-in default but never beats a flag | `apps/cli/src/utils/startup-settings.ts:1-9,22-69` |
| One-shot mode upgrade | A non-interactive run (prompt arg or piped stdin) in `act` mode upgrades to `yolo` unless auto-approval was explicitly turned off or the prompt is a `/team` command | Nobody is at the keyboard, so unattended runs auto-approve | `apps/cli/src/utils/startup-settings.ts:12-41` |
| Provider base URL | `settings.baseUrl > regional api-line endpoint (china/international) > provider default`; OCA additionally switches on `oca.mode` (`internal`/`external`) | A user base URL always wins; a wrong URL is never masked by a default | `sdk/packages/core/src/services/llms/provider-settings.ts:220-234` |
| API key resolution | With an auth handler: the handler decides. Otherwise `auth.accessToken > apiKey > auth.apiKey`. In the gateway: explicit `apiKey > apiKeyResolver() > apiKeyEnv[] env vars` (e.g. `OPENAI_API_KEY` for `openai-compatible`) | Env keys are the last resort, not the first | `sdk/packages/core/src/auth/provider-auth-registry.ts:363-378`; `sdk/packages/llms/src/providers/http.ts:13-35`; `sdk/packages/llms/src/providers/builtins.ts:812-823` |
| Data-dir resolution | `CLINE_DATA_DIR (trimmed) > CLINE_DIR + "/data" > ~/.cline/data` — one shared resolver; every reader/writer of `globalState.json`, `secrets.json`, `providers.json` must use it so provider state cannot split across directories | Divergent resolvers would run a provider the settings never show | `apps/vscode/src/shared/storage/storage-context.ts:83-98`; `sdk/packages/shared/src/storage/paths.ts:158-193` |
| Individual config paths | `CLINE_PROVIDER_SETTINGS_PATH`, `CLINE_GLOBAL_SETTINGS_PATH`, `CLINE_MCP_SETTINGS_PATH` each override their default under `<dataDir>/settings/` (`providers.json`, `global-settings.json`, `cline_mcp_settings.json`) | Tests and sandboxes relocate state without touching `HOME` | `sdk/packages/shared/src/storage/paths.ts:431-453` |
| `~/.cline` home | `getClineHomePath()` = `os.homedir() + "/.cline"` on **all** platforms (macOS, Linux, Windows); `GlobalFileNames` fixes `cline_mcp_settings.json`, `.clinerules`, `.clinerules/workflows`, `.clinerules/hooks`, `.cline/skills`, `task_metadata.json`, `api_conversation_history.json`, etc. | One path rule everywhere; rules/skills live in the workspace, not the home dir | `apps/vscode/src/core/storage/disk.ts:16-47` |
| Legacy credential migration | On `ProviderSettingsManager` construction, legacy `globalState.json` + `secrets.json` entries are migrated into `providers.json`; never overwrites existing entries and tags them `tokenSource: "migration"` (idempotent) | A fresh install can appear pre-configured from old files | `apps/vscode/src/sdk/provider-migration.ts:1-10,52-77`; `sdk/packages/core/src/services/storage/provider-settings-manager.ts:132-155` |

## Malformed-config behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| State file parse failure | `ClineFileStorage.readFromDisk()` catches the `JSON.parse` error, logs `[<name>] failed to read from <path>:`, and returns `{}` — a malformed config reads as **empty**, never throws | A corrupt file silently looks like "no configuration"; the run proceeds on defaults instead of failing | `apps/vscode/src/shared/storage/ClineFileStorage.ts:78-90` |
| providers.json parse/schema failure | `read()` catches both `JSON.parse` and the zod `safeParse` failure and returns `emptyStoredProviderSettings()` — "invalid content falls back to a clean state" | A corrupt providers file is indistinguishable from being logged out | `sdk/packages/core/src/services/storage/provider-settings-manager.ts:157-184` |
| providers.json cross-process safety | Writes stage to a pid-unique temp file then `renameSync`, then `chmod 0o600`; a bare write could let a racing reader (CLI, extension, hub all share the file) catch a partial file, which `read()` treats as empty | Corrupt-read risk is engineered out; the empty-fallback is still the failure mode | `sdk/packages/core/src/services/storage/provider-settings-manager.ts:186-216` |
| MCP settings tolerance | The read schema preprocesses the timeout (`resolveMcpTimeoutSeconds`) so "a malformed optional timeout must not reject every MCP server"; writes use the strict schema | One bad field never takes down the whole MCP config | `apps/vscode/src/services/mcp/schemas.ts:11-14` |
| MCP timeout resolver | `resolveMcpServerTimeoutMs` re-reads the config per call and never throws — malformed JSON yields the shared default | A bad value degrades per-request, not per-session | `apps/vscode/src/services/mcp/timeout.ts:5-20` |
| MCP settings file creation | `getMcpSettingsFilePath` writes a pid/date/random temp file and publishes it with `fs.link`; `EEXIST` means another process won the create race (not an error); any other error rethrows | Concurrent first-runs do not clobber each other's MCP settings | `apps/vscode/src/core/storage/disk.ts` (`getMcpSettingsFilePath`) |
| Atomic state writes | All file stores write via temp-file + rename (`atomicWriteFileSync`, `wx` flag); secrets store is created with `fileMode: 0o600` | Readers never observe a half-written JSON file; keys are owner-only | `apps/vscode/src/shared/storage/ClineFileStorage.ts:92-120`; `apps/vscode/src/shared/storage/storage-context.ts:135-145` |
| Credential sanitization | Before persisting, credential-bearing fields are stripped of invisible control/format chars (`[\p{Cc}\p{Cf}]` BOM, zero-width, bidi marks) and trimmed; an all-invisible value becomes `undefined` | Prevents a 401 that is really a paste artifact | `sdk/packages/core/src/services/storage/provider-settings-manager.ts:52-101` |

## Timeouts

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Gateway fetch default | `fetchJson` aborts after `timeoutMs ?? 30_000` ms with the message `Request timed out`; `timeoutMs <= 0` disables the timer | A hung catalog/control-plane call dies at 30 s unless configured | `sdk/packages/llms/src/providers/http.ts:37-52` |
| Provider request timeout | `requestTimeoutMs` is a persisted settings key (default `undefined`); today the session factory consumes it for the Ollama provider (`timeoutMs` only forwarded when a positive number) | Not yet a universal knob — do not assume every provider honours it | `apps/vscode/src/shared/storage/state-keys.ts:142`; `apps/vscode/src/sdk/cline-session-factory.ts:711-714` |
| MCP server timeout | Per-server `timeout` in **seconds**: default 60, min 1, max 3600; the same resolver backs tools/call, list, resources and prompts | One bad value cannot break a server; all request kinds share the bound | `sdk/packages/shared/src/mcp.ts:10-12`; `apps/vscode/src/services/mcp/timeout.ts:5-20` |
| Undici idle timeout | Local-server providers (`lmstudio`, `ollama`, `openai-compatible`, `litellm`) get `fetchWithoutIdleTimeouts` when the base URL is on a local network (127/8, 0.0.0.0/32, 10/8, 172.16/12, 192.168/16, 169.254/16, 100.64/10, ::1, fc00::/7, fe80::/10); everything else keeps the proxy-aware fetch with the dead-connection cap | Local first-token waits beyond undici's 300 s idle timeout don't kill the stream; remote providers keep `http.proxy` support | `apps/vscode/src/sdk/cline-session-factory.ts:716-760` |
| Banner/control-plane backoff | 429 → backoff from the `retry-after` header (seconds or HTTP-date); other 5xx → 15 min; 3 consecutive failures trip a 1-hour circuit breaker | Transport-level rate limiting for non-model calls | `apps/vscode/src/services/banner/BannerService.ts:15-19,366-399` |

## Concurrency

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Multi-instance isolation | Each StateManager reads disk **only** during `initialize()`; afterwards every read is from the in-memory cache. Multiple windows/processes do not see each other's writes until restart — intentional, for performance and isolation | A second instance can run on stale settings; no hot reload of config | `apps/vscode/src/core/storage/StateManager.ts:30-50` |
| Debounced persistence | All writes coalesce into one disk pass after `PERSISTENCE_DELAY_MS = 500`; `flushPendingState()` forces an immediate write; persistence failure fires `onPersistenceError` and `reInitialize()` reloads from disk | Up to 500 ms of settings can be lost on a hard kill | `apps/vscode/src/core/storage/StateManager.ts:68-78,596-633,517-535` |
| Parallel persistence batches | Global state, secrets, workspace state and task state flush concurrently (`Promise.all`); task settings merge shallowly into the existing per-task file | Writes are per-store atomic; a merge, not a replace | `apps/vscode/src/core/storage/StateManager.ts:566-594,656-679`; `apps/vscode/src/core/storage/disk.ts` (`writeTaskSettingsToStorage`) |
| Hooks execution | Hooks from the runtime dir (`--hooks-dir`), the global dir and each trusted workspace's `.clinerules/hooks` may execute **concurrently**; no execution order is guaranteed between directories | Plugin/automation ordering is not deterministic | `apps/vscode/src/core/storage/disk.ts` (`getAllHooksDirs` doc comment) |
| Workspace isolation | Workspace state lives in `workspaces/<8-hex-hash>/workspaceState.json`, hashed from the workspace path; multi-root workspaces contribute multiple hooks dirs | Per-project state cannot leak across projects | `apps/vscode/src/shared/storage/storage-context.ts:62-133`; `apps/vscode/src/core/storage/disk.ts` (`getWindowWorkspaceRoots`) |
| Task-history writes | Optimistic-concurrency retry against the session store; if the write loses the race (deleted session / racing writer), the metadata cache is **invalidated** rather than patched with a fake record | History stays truthful under concurrent writers | `apps/vscode/src/sdk/sdk-task-history.ts:630-645` |
| MCP list-change coalescing | `list_changed` notifications debounce 300 ms, with a 2000 ms max wait and 3 retries at 1000 ms base backoff | Notification storms collapse into one refresh | `apps/vscode/src/services/mcp/McpHub.ts:70-75` |
| No client-side request queue | No semaphore/queue around model calls was found in-tree; the agent core runs one task per session. (`maxConcurrentRuns` in the agenda task manager bounds *scheduled* tasks, not model concurrency) | Concurrency control is the caller's job | grep across `apps/vscode/src`, `apps/cli/src`, `sdk/packages/core/src`; `sdk/packages/core/src/tasks/agenda-task-manager.ts:1280` |

## Missing / invalid key behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| No credential pre-flight | "Don't preflight-check for a missing API key. If credentials are missing or wrong, the provider's own response (e.g. 401) is the authoritative error and is surfaced to the user as-is" — `llms` stays unopinionated about which providers need a key | A missing key is only observable when the call runs; there is no cheap local check | `sdk/packages/llms/src/providers/vendors/openai-compatible.ts:228-234`; `apps/cli/src/utils/provider-auth.ts:49-51` |
| Keyless-capable providers | The `openai-compatible` provider is marked `apiKeyOptional: true` — self-hosted endpoints (vLLM, llama.cpp, LM Studio) run without a key | Do not require a key for every provider | `sdk/packages/llms/src/providers/builtins.ts:812-823` |
| Empty secret = delete | Persisting an empty-string secret writes `undefined`, i.e. removes the key | Clearing a key in the UI really deletes it | `apps/vscode/src/core/storage/StateManager.ts:685-692` |
| LiteLLM remote override | A `remoteLiteLlmApiKey` set via remote config takes precedence over the local `liteLlmApiKey` | Remote config can rotate a key without touching the local file | `apps/vscode/src/core/storage/StateManager.ts:744-755` |
| Bad-key text detection | Missing auth header → "Missing API key for provider …" rewrite; 401/403 from a BYOK provider → "Provider … rejected the configured credentials" | A wrong key is pointed at key configuration, not at sign-in | `apps/vscode/src/sdk/provider-credential-error.ts` |

## Rate-limit behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Retryable statuses | 408, 409, 425, 429, 500, 502, 503, 504, 529 and any 5xx are transient; credential rejections, `context_length_exceeded` and other 4xx are not | Retry policy is status-driven, not message-driven | `sdk/packages/llms/src/providers/error-classification.ts:312-321,353-365` |
| Retry budgets | 3 request-start retries (`maxRetries`) before streaming and 3 stream retries after it starts, with `retry-after`-aware backoff; the AI SDK's typed `isRetryable` is preferred over re-deriving | Budgets do not multiply across layers | `sdk/packages/llms/src/providers/ai-sdk.ts:1007-1018,2322,2330` |
| Turn-level retry | A `RetryError` (SDK retries exhausted) is **terminal** for the agent's whole-turn retry — re-running would multiply attempts; raw stream-reader failures are still judged separately | An exhausted SDK retry must not be retried again by the loop | `sdk/packages/llms/src/providers/error-classification.ts:432-447,481-490` |
| Rate-limit vs overflow | A rate-limit signal (`429` or /rate[\s_-]?limit/i or /per[\s_-]?minute\b/i) vetoes a context-window verdict even when the text says tokens were exceeded | Token-per-minute limits must not trigger compaction | `sdk/packages/llms/src/providers/error-classification.ts:36-37,56-64` |
| Banner/control-plane 429 | `retry-after` (seconds or HTTP-date) sets the backoff; 5xx → 15 min; 3 consecutive failures → 1 h circuit breaker | Non-model calls are also rate-limit aware | `apps/vscode/src/services/banner/BannerService.ts:366-399` |

## Streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Unified stream shape | All providers yield one `ApiStream` async generator whose chunks are `text`, `media`, `reasoning`, `usage`, `tool_calls`, `done` (`done.success` / `done.error`) | One relay path for every provider | `sdk/packages/llms/src/providers/stream.ts:10-129` |
| Abort propagation | The caller's `abortSignal` is passed into `streamText`; a timeout abort vs. a user abort is distinguished (`isTimeoutReason`) | Cancellation semantics survive to the provider | `sdk/packages/llms/src/providers/ai-sdk.ts:2319,2332-2336` |
| Mid-stream failures | Error parts after streaming starts use `streamRetries` (3), not `maxRetries`; an exhausted SDK stream recovery disables whole-turn retries for that error part | A mid-stream failure has its own, smaller budget | `sdk/packages/llms/src/providers/ai-sdk.ts:1007-1013` |
| Empty-response retry | Providers that can emit an empty completion are wrapped with `withEmptyResponseRetry` before the stream starts | A silent empty 200 is retried like a failure | `sdk/packages/llms/src/providers/ai-sdk.ts:2316-2319` |
| Statusless provider quirk | OpenRouter's mid-stream "Provider returned error" string (no status, no typed error) is the only message-text retry rule | Keeps OpenRouter stream failures retryable | `sdk/packages/llms/src/providers/error-classification.ts:326-330` |
| Tool-loop bound | When the provider executes model tools, the step count is capped at 8 (`stopWhen: stepCountIs(8)`) | Bounded tool loops per turn | `sdk/packages/llms/src/providers/ai-sdk.ts:2326-2328` |

## Session / state handling

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Task-scoped settings | Per-task settings live in `<globalStorage>/tasks/<taskId>/settings.json`; writes shallow-merge into the existing file and only defined keys are written | A task overrides the global config for its lifetime only | `apps/vscode/src/core/storage/disk.ts` (`readTaskSettingsToStorage`/`writeTaskSettingsToStorage`); `apps/vscode/src/core/storage/StateManager.ts:656-679` |
| Task-settings load failure | An unreadable task settings file logs and falls back to "globally selected settings" | Degraded, not fatal | `apps/vscode/src/core/storage/StateManager.ts:236-249` |
| Task history separation | `taskHistory` is an async property excluded from the regular batch write (it goes to its own file/store); cloud task records are owned by the control plane and never persisted locally | History writes have a different path and cadence | `apps/vscode/src/core/storage/StateManager.ts:639-654`; `apps/vscode/src/sdk/sdk-task-history.ts:647-653` |
| Session store | Local sessions live in a SQLite DB `sessions.db` under the data dir (`CLINE_DB_DATA_DIR > <dataDir>/db`), legacy migrations included | Session state is not JSON-config; a config-only bridge must read the DB | `sdk/packages/core/src/services/storage/sqlite-session-store.ts:30-56`; `sdk/packages/shared/src/storage/paths.ts:248-252` |
| Session data dirs | `CLINE_SESSION_DATA_DIR` / `CLINE_TEAM_DATA_DIR` / `CLINE_CONNECTOR_DATA_DIR` each override their subdirectory under the data dir | Sandboxes can split session storage per concern | `sdk/packages/shared/src/storage/paths.ts:195-215` |
| Reset paths | `resetGlobalState()` clears every global key and secret then `reInitialize()`s; `resetWorkspaceState()` clears all local-state keys | Resets are full-cache reloads, not partial edits | `apps/vscode/src/core/storage/utils/state-helpers.ts:102-118` |
| CLI run defaults | The CLI enables what core leaves off: loop detection (soft 3 / hard 5), checkpoints (always on), and tolerates 3 consecutive mistakes before stopping (`--retries` overrides) | Routing must expect aggressive self-correction in CLI runs | `apps/cli/src/runtime/defaults.ts:1-25` |
| CLI mode default | With a prompt the CLI runs in **yolo** mode by default; `--auto-approve` defaults to true and `--auto-approve false` (or `--act`/`--plan`) opts out | Unattended runs auto-approve tools unless told otherwise | `apps/cli/src/commands/program.ts:29-35,120,135-160` |

## Not established

- **A documented hard cap on concurrent model requests per client instance.**
  No semaphore, queue, or `maxConcurrent` setting exists around provider calls
  (searched `apps/vscode/src`, `apps/cli/src`, `sdk/packages/core/src`,
  `sdk/packages/llms/src`); the only `maxConcurrentRuns` found bounds the
  *agenda scheduler's* task runs (`sdk/packages/core/src/tasks/agenda-task-manager.ts:1280`).
- **Tier transitions / plan upgrades at runtime** (free → paid behaviour) — the
  error types (`entitlement`, `spendLimit`, `clinePassLimit`) classify the
  outcomes, but no transition state machine was found.
- **Pagination of any Cline-owned API** — none found; the hub serves fixed
  routes only.
- **`requestTimeoutMs` honoured by providers other than Ollama.** The key is
  plumbed through proto conversions, but only the Ollama branch in
  `cline-session-factory.ts` was observed to consume it; other vendors may rely
  on AI-SDK defaults.