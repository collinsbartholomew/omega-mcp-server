# Roo Code — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

## Interpretation used

Roo Code (VS Code extension + `roo` CLI) **serves no HTTP API of its own** — it makes
outbound provider calls. Its behaviour surface is therefore:

1. how a **provider profile becomes a handler and a request** (`buildApiHandler`,
   `ProviderSettingsManager`, `base-openai-compatible-provider.ts`);
2. how the two config stores **precede one another** — the `roo` CLI's
   `~/.roo/cli-settings.json` and flags versus the extension's VS Code secrets /
   global state and the `roo-cline.*` settings keys in `src/package.json`;
3. the **retry, backoff, rate-limit and cancellation semantics** in
   `src/core/task/Task.ts`;
4. **concurrency and session/state handling** (`ClineProvider`, `MessageQueueService`,
   `ContextProxy`, `src/utils/storage.ts`).

Repository: github.com/RooCodeInc/Roo-Code, Apache-2.0. All paths below are relative
to that repo root; line numbers from the shallow clone in `repos-src/roo-code`
at commit `b867ec9` (2026-05-15).

## Config resolution precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| CLI option precedence | CLI flag > `~/.roo/cli-settings.json` > built-in defaults (`mode: "code"`, `reasoningEffort: "medium"`, `model: "anthropic/claude-opus-4.6"`, `consecutiveMistakeLimit: 10`); `provider` has no default entry and falls straight back to `"openrouter"` | The flag wins; the file wins over defaults; only then the compiled default applies | `apps/cli/src/commands/cli/run.ts:113,118-132`; `apps/cli/src/types/constants.ts:3-8` |
| CLI config location | `os.homedir()/.roo` (`getConfigDir()`), settings file `cli-settings.json` under it | Defines the single CLI-side config file | `apps/cli/src/lib/storage/config-dir.ts:5-7`; `apps/cli/src/lib/storage/settings.ts:8-10` |
| `cli-settings.json` schema | Holds no credentials: `onboardingProviderChoice`, `mode`, `provider`, `model`, `reasoningEffort`, `consecutiveMistakeLimit`, `requireApproval`, deprecated `dangerouslySkipPermissions`, `oneshot` | The CLI file cannot carry an API key or a provider profile | `apps/cli/src/types/types.ts:55-73` |
| CLI API key resolution | `--api-key` flag, else the per-provider env var (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GOOGLE_API_KEY`, `OPENROUTER_API_KEY`, `VERCEL_AI_GATEWAY_API_KEY`); no stored key | Key choice changes which provider the call routes to | `apps/cli/src/commands/cli/run.ts:182-191`; `apps/cli/src/lib/utils/provider.ts:5-20` |
| Provider profile storage (extension) | Named profiles (`apiConfigs`, `currentApiConfigName`, `modeApiConfigs`) live in VS Code **secrets** under scope prefix `roo_cline_config_` + `api_config`, written as pretty-printed JSON — not in `globalState` | The profile store is secrets storage; only legacy scalar keys are read from globalState | `src/core/config/ProviderSettingsManager.ts:45,569-571,655-661` |
| Fresh-install default | Missing secret → `defaultProviderProfiles`: one profile `default`, provider `openRouter`, default OpenRouter model, every mode mapped to it, migrations pre-flagged true | First run routes to OpenRouter with the compiled default model | `src/core/config/ProviderSettingsManager.ts:52-69,573-579` |
| Partial-profile merge on load | Top-level schema parsed with `apiConfigs` values as `z.any()`; each entry is sanitised (unknown `apiProvider` reset to `undefined`) then `safeParse`d (retired providers use `passthrough()`); entries that fail are dropped, the failure is not fatal | A corrupt entry disappears silently instead of blocking the load | `src/core/config/ProviderSettingsManager.ts:581-607,629-653` |
| Init-time migrations | `initialize()` seeds `modeApiConfigs` from the current config, applies model migrations, backfills ids and defaults, removes legacy `claude-code` keys; rewrites only when dirty | Profiles are normalised before first use | `src/core/config/ProviderSettingsManager.ts:95-196` |
| Write path | All read-modify-write operations serialise through one promise lock to avoid lost updates | Concurrent writes cannot interleave | `src/core/config/ProviderSettingsManager.ts:84-90` |
| Save path | Active providers go through the strict discriminated union (unknown keys stripped, invalid input throws `Failed to save config`); retired providers use `passthrough()` to keep legacy fields | Cross-provider key leakage is stripped on save | `src/core/config/ProviderSettingsManager.ts:348-371` |
| `roo-cline.*` settings keys | `customStoragePath` (default `""`), `autoImportSettingsPath` (default `""`), `apiRequestTimeout` (default `600`, min `0`, max `3600`) in `src/package.json` | These VS Code settings steer storage, import and timeout | `src/package.json:334-338,344-348,361-367` |
| `customStoragePath` resolution | Empty → VS Code `globalStorage` default; set → `mkdir -p` plus R/W/X check; unusable → error message and fallback to the default path | Moves all task state; unusable path never blocks startup | `src/utils/storage.ts:14-48` |
| `autoImportSettingsPath` | Read at activation; empty or missing file → skip with a log line; import failure → warning only, activation continues; `~` and relative paths resolve against `os.homedir()` | Pre-seeds profiles/modes before first task | `src/utils/autoImportSettings.ts:16-84` |
| Global-state reader | `ContextProxy.initialize()` caches every `GLOBAL_STATE_KEYS` entry in a per-key `try/catch` (logs, never throws); passthrough keys read `globalState` live | A single unreadable key cannot break state loading | `src/core/config/ContextProxy.ts:56-64,316-337,339-341` |
| CLI host | The CLI spawns the bundled extension host (`--extension`, default path resolved) and hands it provider/model/workspace | Profiles and secrets come from that host's VS Code storage, not from `cli-settings.json` | `apps/cli/src/commands/cli/run.ts:154-169` |

## Malformed-config behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Unreadable profile store | `load()` throws `Failed to read provider profiles from secrets: <err>` when the JSON is unparseable or the top-level schema fails | No profiles load; every operation that depends on them fails | `src/core/config/ProviderSettingsManager.ts:581-585,618-620` |
| Partial profile | Only the offending `apiConfigs` entries are dropped; valid entries still load | A bad entry silently disappears instead of failing the whole load | `src/core/config/ProviderSettingsManager.ts:606-607` |
| Failed initialisation | `initialize()` wraps errors as `Failed to initialize config: …`, but the constructor catches and logs (`console.error`) — the extension keeps running | Startup is never blocked by a broken profile store | `src/core/config/ProviderSettingsManager.ts:76-78,95-96,193-195` |
| Wrapped operation errors | `Failed to save config`, `Failed to import provider profiles`, `Failed to export provider profiles` wrap their causes | Operation-level failures are surfaced with a stable prefix | `src/core/config/ProviderSettingsManager.ts:368-370,547-549,556-558` |
| Malformed `cli-settings.json` | Only `ENOENT` returns `{}`; every other error (including invalid JSON) is thrown out of `loadSettings` | Lands in `run()`'s catch → runtime error emitted, exit code 1 | `apps/cli/src/lib/storage/settings.ts:12-24`; `apps/cli/src/commands/cli/run.ts:541-549` |
| Settings save merge | `saveSettings` shallow-merges over the existing file and writes with mode `0o600` | Overwrites per key, keeps the rest | `apps/cli/src/lib/storage/settings.ts:26-36` |

## Timeouts and retries

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Request timeout | `roo-cline.apiRequestTimeout` in seconds → ms; non-number/NaN → 600 s; `<= 0` → `undefined` (SDK default, because the SDK reads `0` as abort-immediately) | One knob governs every SDK client timeout | `src/api/providers/utils/timeout-config.ts:10-26`; `src/package.json:361-367` |
| Timeout wiring | Passed at client construction in the OpenAI-compatible base and in `OpenAiHandler` (all three Azure/non-Azure variants) | A hung request fails at the deadline, not never | `src/api/providers/base-openai-compatible-provider.ts:58-67`; `src/api/providers/openai.ts:51-79` |
| Router-family clients | Router base class and subclasses (e.g. OpenRouter) construct their client without a timeout kwarg | Router requests inherit the SDK default rather than the configured value | `src/api/providers/router-provider.ts:27-34`; `src/api/providers/openrouter.ts:152-154` |
| Retry policy (task layer) | First-chunk failure with auto-approval enabled → backoff, abort check, then recursive retry; no fixed cap on generic errors | Retries continue while approval is on and the task is not aborted | `src/core/task/Task.ts:4218-4235` |
| Context-window retries | `MAX_CONTEXT_WINDOW_RETRIES = 3` attempts with automatic truncation between them | A too-long conversation auto-compacts up to three times | `src/core/task/Task.ts:132,135,4205-4215` |
| Backoff schedule | Base `requestDelaySeconds ?? 5` s; `min(base · 2^attempt, 600 s)`; final delay is the max of exponential and any remaining rate-limit window | Delay grows 5→10→20… capped at 10 minutes | `src/core/task/Task.ts:4268-4297` |
| 429 preference | On `status === 429` a google `RetryInfo` body detail with `retryDelay` matching `^Ns$` replaces the exponential delay with `N + 1` s | Provider-directed delay beats the local schedule | `src/core/task/Task.ts:4286-4295` |
| Empty-response retry | An assistant turn with no messages backoffs and re-pushes the same content with `retryAttempt + 1` (auto-approval only) | Empty model output is retried like a failure | `src/core/task/Task.ts:3546-3575` |
| Manual approval path | Without auto-approval a failure asks `api_req_failed` and retries only on `yesButtonClicked`; otherwise the task throws | Failure handling changes with the approval setting | `src/core/task/Task.ts:4236-4253` |

## Concurrency

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Single active task | Tasks live on a LIFO stack; a subtask runs as the current task and the parent waits; completion/abort pops back to the parent | Only the top-of-stack task issues requests at a time | `src/core/webview/ClineProvider.ts:125,341-360,382-395` |
| Message queue | Messages sent while a task is busy are queued FIFO (`MessageQueueService`: uuid, timestamp, images) and drained at ask boundaries | User input is deferred, never dropped | `src/core/message-queue/MessageQueueService.ts:36-84`; `src/core/task/Task.ts:1340-1412` |
| Global request spacing | `Task.lastGlobalApiRequestTime` is a static field shared by every task and subtask | The provider rate limit is enforced across the whole process | `src/core/task/Task.ts:282,2520-2525,3899-3906,3853-3861` |
| Profile-store writes | All profile operations serialise through the promise lock | No lost updates under concurrent edits | `src/core/config/ProviderSettingsManager.ts:84-90` |
| Rehydration | Reopening the current task aborts the old instance and replaces it in place to avoid UI flicker | At most one instance per task id is live | `src/core/webview/ClineProvider.ts:958-983` |

## Missing or invalid API keys

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Missing key (fail fast) | Every `BaseOpenAiCompatibleProvider` subclass throws `API key is required` from its constructor when no key is configured | The handler cannot be built; nothing is sent | `src/api/providers/base-openai-compatible-provider.ts:58-60` |
| Placeholder keys | Some handlers default the key to the literal `"not-provided"` (OpenAI handler, OpenRouter) and attempt the request anyway | The call is made and fails upstream (401-class) instead of locally | `src/api/providers/openai.ts:41`; `src/api/providers/openrouter.ts:152` |
| Key-required special cases | `checkExistKey` treats `fake-ai`, `openai-codex` and `qwen-code` as needing no configuration; otherwise any provider secret key or `awsRegion`/`vertexProjectId`/`ollamaModelId`/`lmStudioModelId`/`vsCodeLmModelSelector` counts as configured | These providers route without any key material | `src/shared/checkExistApiConfig.ts:3-27` |
| CLI missing key | No `--api-key` and no env var → error naming the env var to set, exit 1 | Run aborts before any provider call | `apps/cli/src/commands/cli/run.ts:182-191` |
| Invalid key characters | A `Cannot convert argument to a ByteString` SDK error is remapped to `errors.api.invalidKeyInvalidChars` | Bad key bytes surface as an "invalid key" message | `src/api/providers/utils/error-handler.ts:63-66` |
| Auth-status wording | 401/403 responses get provider-specific text (openai-native, openai-codex) instead of the raw status | Recognisable auth-failure wording per provider | `src/api/providers/openai-native.ts:604-610`; `src/api/providers/openai-codex.ts:549-556` |

## Rate limits

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Per-profile spacing | `rateLimitSeconds` on the active profile enforces a minimum gap between API requests; countdown surfaced via `api_req_rate_limit_wait` and explicitly not treated as an error; `<= 0` disables | A slow provider profile paces every request in the process | `src/core/task/Task.ts:3842-3874,3853-3861,3906` |
| Legacy key migration | The old globalState `rateLimitSeconds` is copied into each profile at init when missing (read failure defaults to `0`) | One-time upgrade path for pre-profiles installs | `src/core/config/ProviderSettingsManager.ts:144-148,198-221` |
| 429 handling | `finalDelay = max(exponential, remaining window)`; google `RetryInfo` detail preferred when present | Local pacing and retry honour both the profile window and the provider hint | `src/core/task/Task.ts:4278-4297` |

## Streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Generator protocol | Every handler exposes `ApiStream` as an async generator yielding `text`, `reasoning`, `tool_call_partial`/`tool_call_end`, `usage` chunks | Consumers can interleave content, tools and usage from one stream | `src/api/transform/stream.ts:1-30`; `src/api/providers/base-openai-compatible-provider.ts:113-199` |
| OpenAI-compatible request | `stream: true` with `stream_options.include_usage: true`; final usage emitted as the last chunk | Token counts arrive only after the stream ends | `src/api/providers/base-openai-compatible-provider.ts:89-99,187-194` |
| Tool-call finalisation | `finish_reason: "tool_calls"` emits `tool_call_end` for every active tool-call id | Tools are finalised even on an abrupt stream end | `src/api/providers/base-openai-compatible-provider.ts:178-186` |
| Reasoning split | A tag matcher re-tags streamed content as `reasoning` vs `text`; remainder flushed at stream end | Thinking text is separated from answer text | `src/api/providers/base-openai-compatible-provider.ts:120-127,196-199` |
| First-chunk gating | The first chunk races the abort signal; only failures before the first chunk are retryable/askable | Mid-stream failure forces task cancellation | `src/core/task/Task.ts:4180-4199,4217,4256-4264` |
| Cancellation | A per-request `AbortController`; abort rejects with `Request cancelled by user` and clears the controller reference | Cancelling mid-stream stops the provider call | `src/core/task/Task.ts:4160-4178,4186-4195` |
| In-band provider errors | Provider error payloads inside the stream (e.g. MiniMax `base_resp.status_code !== 0`) are thrown mid-stream | Some providers report failure only via stream chunks | `src/api/providers/base-openai-compatible-provider.ts:133-139` |

## Session and state handling

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| On-disk task state | Per task directory `tasks/<taskId>/` with `api_conversation_history.json`, `ui_messages.json`, `task_metadata.json`, `history_item.json`, plus `settings/`, `cache/` and a `_index.json` history index | Session resume is file-based under the storage base path | `src/shared/globalFileNames.ts:1-10`; `src/utils/storage.ts:53-78` |
| Storage base path | `customStoragePath` or VS Code `globalStorage`, with unusable-path fallback (see config section) | Moving the setting moves all sessions | `src/utils/storage.ts:14-48` |
| Extension state reads | `getState()`/`updateGlobalState()` served from `ContextProxy`'s cache; passthrough keys read/write `globalState` live | State is consistent within a session, live for passthrough keys | `src/core/config/ContextProxy.ts:316-337` |
| CLI session resume | `--session-id <uuid>` or `--continue` resolves against workspace task sessions; `--create-with-session-id` must be a UUID; resume requires no prompt | Resuming rehydrates an existing task instead of starting one | `apps/cli/src/commands/cli/run.ts:100-108,151-181,326-335` |
| CLI ephemeral mode | `--ephemeral` gives the host a fresh `os.tmpdir()/roo-cli-<id>` directory | Nothing persists between runs | `apps/cli/src/lib/storage/ephemeral.ts:5-12`; `apps/cli/src/commands/cli/run.ts:165` |
| CLI shutdown | SIGINT/SIGTERM during a run → graceful dispose then exit 130/143; `--signal-only-exit` parks after the task loop until a signal arrives | Exit code depends on how the run ended | `apps/cli/src/commands/cli/run.ts:462-490,535-536` |

## Not established

Checked and not found in the repo at commit `b867ec9`:

- **`apiKeyOptional`-style handling** — no occurrence of `apiKeyOptional` (or an equivalent optional-key schema flag) in `src/`, `apps/`, or `packages/`. The nearest behaviours are the constructor throw and the `"not-provided"` defaults cited above; there is no "key optional, request may proceed" mode to describe.
- **`providerProfiles` in VS Code global state** — the store is `context.secrets` (`src/core/config/ProviderSettingsManager.ts:655-661`); no `globalState` key named `providerProfiles` exists. Only legacy scalar keys (e.g. `rateLimitSeconds`, `taskHistory`) are read from globalState.
- **SDK default retry count / timeout** — no in-repo client sets `maxRetries`, so the OpenAI/Anthropic SDK defaults apply, but their values are defined in the SDK packages, not in this repository.
- **`Retry-After` header handling** — no parsing of the HTTP `Retry-After` header anywhere in `src/api`; the only provider retry hint used is the google `RetryInfo` body detail at `src/core/task/Task.ts:4286-4295`.
- **Pagination / idempotency keys on outbound calls** — Roo Code is a client with no HTTP API of its own (see `status-codes.md`); no request-idempotency or pagination logic exists to document.
- **Whether `cli-settings.json` and the extension secret store ever cross-import automatically** — the CLI only reads the settings file for flag defaults and passes provider/model to the embedded host (`apps/cli/src/commands/cli/run.ts:113-169`); no code path copies `cli-settings.json` into provider profiles or vice versa.