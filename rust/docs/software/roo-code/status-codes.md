# Roo Code — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

## Interpretation used

Roo Code (VS Code extension + `roo` CLI) **serves no HTTP API of its own** — it makes
outbound provider calls. Its status surface is therefore:

1. the CLI's **process exit codes** (verified in `apps/cli/src/commands/cli/run.ts`
   and `apps/cli/src/index.ts` at commit `b867ec9`, 2026-05-15);
2. the **classifications the extension applies to upstream HTTP statuses** it relays
   from LLM providers (per-status UI mapping in
   `webview-ui/src/i18n/locales/en/chat.json` and the context-window/retry logic in
   `src/core/task/Task.ts`, `src/core/context/context-management/context-error-handling.ts`);
3. its **internal error codes/enums** (zod discriminated unions, retired-provider
   guard, CLI ask/say message types).

Repository: github.com/RooCodeInc/Roo-Code, Apache-2.0. All paths below are relative
to that repo root; line numbers from the shallow clone in `repos-src/roo-code`.

## Process exit codes — `roo` CLI

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| 0 | Task loop finished (or `--oneshot` exit-on-complete) after normal completion | Info | Treat stdout as complete; exit code confirms success | `apps/cli/src/commands/cli/run.ts:538` (`process.exit(0)`); list/`upgrade` success exits: `apps/cli/src/index.ts:79,90` |
| 1 | Any usage/validation failure: missing prompt file, empty or non-UUID `--session-id`/`--create-with-session-id`, conflicting flags (`--session-id` with `--continue`, prompt with resume, `--create-with-session-id` with resume), invalid `--consecutive-mistake-limit`, unsupported `--provider`, no API key, missing workspace path, invalid `--reasoning-effort`, invalid `--output-format`, `--output-format`/`--stdin-prompt-stream`/`--signal-only-exit` combination rules, session-resolution failure, no prompt in non-interactive mode | Error | Read the preceding `[CLI] Error:` line on stderr; all of these abort before any model call | `apps/cli/src/commands/cli/run.ts:63,76,81,86,91,96,101,106,134,175,185,192,197,207,215,221,227,233,239,247,253,262,273,316,429,450` |
| 1 | Task loop failed: any exception from `host.runTask`/`resumeTask`, `uncaughtException`, or `unhandledRejection` (non-control-flow) | Error | stderr carries `[CLI] Error:` plus stack; with `--exit-on-error` the failure is the first backoff message instead | `apps/cli/src/commands/cli/run.ts:539-555`; uncaught `:429`; unhandled rejection `:450` |
| 1 | `list commands/modes/models/sessions` or `upgrade` subcommand threw | Error | The subcommand prints `[CLI] Error: <message>` then exits 1 | `apps/cli/src/index.ts:76-96` |
| 130 | SIGINT received during run (double-press Ctrl+C path in the TUI; signal exit in print mode) | Info (planned) | Caller sees graceful shutdown after host disposal and stdout flush | `apps/cli/src/commands/cli/run.ts:404-406` (`shutdown("SIGINT", 130)`) |
| 143 | SIGTERM received during run | Info (planned) | Same graceful shutdown path, exit code 143 | `apps/cli/src/commands/cli/run.ts:408-410` (`shutdown("SIGTERM", 143)`) |
| (no exit) | `--signal-only-exit`: after success *or* failure the process parks on an empty promise (with a 60 s keep-alive interval) and only terminates on SIGINT/SIGTERM | Info | Harness must send a signal; uncaught errors are logged but do not exit | `apps/cli/src/commands/cli/run.ts:453-462,530-532,547-549,391`; keep-alive const `SIGNAL_ONLY_EXIT_KEEPALIVE_MS = 60_000` at `:34` |

## HTTP statuses the extension classifies (relayed from providers)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| 400 (+ "context length/window", "maximum context", "tokens exceed", "too many tokens") | Classified as **context-window-exceeded**, not a generic rejection; also OpenAI `LengthFinishReasonError` name and Anthropic `invalid_request_error` with `context_length_exceeded`-class messages | Error (recoverable) | Expect the client to auto-truncate and retry in-task up to `MAX_CONTEXT_WINDOW_RETRIES = 3` before surfacing the error; treat as transient/recoverable, not a limit | `src/core/context/context-management/context-error-handling.ts:11-95`; retry cap `src/core/task/Task.ts:135,4202-4215` |
| 401 | Auth failure against the provider | Error | Fix the API key/profile; the client's own text is "Couldn't authenticate with provider. Please check your API key configuration." | `webview-ui/src/i18n/locales/en/chat.json` (`apiRequest.errorMessage.401`); surfaced via `src/core/task/Task.ts:4304-4309` (`"<status>\n<message>"` format) |
| 402 | Provider credits exhausted | Error | Top up the provider account; text: "You seem to have run out of funds/credits in your account…" | `webview-ui/src/i18n/locales/en/chat.json` `apiRequest.errorMessage.402` |
| 403 | Key valid but request refused | Error | Not a rate limit — re-check scope/permissions; text: "Unauthorized. Your API key is valid, but the provider refused…" | `webview-ui/src/i18n/locales/en/chat.json` `apiRequest.errorMessage.403` |
| 429 | Provider rate limit | Error (transient) | The client honours a `google.rpc.RetryInfo` `retryDelay` (`"Ns"` → wait `Ns+1` s) before its own exponential backoff; do not treat as a hard rejection | `src/core/task/Task.ts:4287-4295`; message text in `webview-ui/src/i18n/locales/en/chat.json` `apiRequest.errorMessage.429` |
| 500 | Provider-side server error | Error (transient) | Retry path is the client's normal backoff; text: "Provider server error…" | `webview-ui/src/i18n/locales/en/chat.json` `apiRequest.errorMessage.500` |
| (any other ≥400 in first 3 chars) | Any other HTTP status embedded in message text is parsed by `parseInt(text.substring(0,3))` and mapped to a per-code message if one exists | Error | Caller should read status from the first line of the relayed text | `webview-ui/src/components/chat/ChatRow.tsx:1100-1122`; format producer `src/core/task/Task.ts:4304-4309` |
| (network failure) | No status — connection-class failure | Error | Client shows "Connection error. Make sure you have a working internet connection." | `webview-ui/src/i18n/locales/en/chat.json` `apiRequest.errorMessage.connection` |
| (unknown) | Status absent or unmapped | Error | Client shows "Unknown API error. Please report this on GitHub." with bug-report URL `https://github.com/RooCodeInc/Roo-Code/issues/new?template=bug_report.yml` | `webview-ui/src/components/chat/ChatRow.tsx:1117-1121`; `chat.json` `errorMessage.unknown` |
| MiniMax `base_resp.status_code` ≠ 0 (in-stream) | Provider error delivered inside a 200 stream chunk | Error | Thrown as `` `${providerName} API Error (${code}): ${msg or "Unknown error"}` `` mid-stream; caller aborts the task | `src/api/providers/base-openai-compatible-provider.ts:135-139` (stream) and `:240-244` (completion) |

## Internal error codes / enums (client's own)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `apiProvider` = retired name (e.g. `groq`, `deepinfra`, `roo`, …) | Refused at handler build | Error | `"This provider is no longer supported."`; for `roo` the sunset message; both end with "Please select a different provider in your API profile settings." | `src/api/index.ts:114-121`; retired list `packages/types/src/provider-settings.ts:135-153` |
| Unknown/removed `apiProvider` on load | Sanitized to `undefined` (profile kept, provider cleared) | Warning | Profile must be reconfigured; on import the warning text is `Profile "<name>": Invalid provider "<x>" was removed. Please reconfigure this profile.` | `src/core/config/ProviderSettingsManager.ts:629-653`; import warning `src/core/config/importExport.ts:43-62` |
| Zod issue path format | Validation errors are flattened as `[<dotted.path>]: <message>` lines | Error | Parse the bracketed path to locate the offending field, e.g. `[providerProfiles.currentApiConfigName]: Required` | `src/core/config/importExport.ts:188-192`; expected string asserted in `src/core/config/__tests__/importExport.spec.ts:228` |
| `"Cannot convert argument to a ByteString"` | API key contains invalid characters | Error | Client replaces the message with `common:errors.api.invalidKeyInvalidChars` = "API key contains invalid characters." | `src/api/providers/utils/error-handler.ts:63-66`; text `src/i18n/locales/en/common.json` (`errors.api.invalidKeyInvalidChars`) |
| `API key is required` | OpenAI-compatible handler constructed without a key | Error | Thrown in the constructor of the base OpenAI-compatible provider before any request | `src/api/providers/base-openai-compatible-provider.ts:58-60` |
| say-type `api_req_rate_limit_wait` | Not an error — deliberately surfaced as expected behaviour during the configured rate-limit wait | Info | Distinguish from error paths; it carries `{"seconds": N}` JSON while partialness is true | `src/core/task/Task.ts:3842-3873`; comment at `:3845-3846` |
| say-type `api_req_retry_delayed` / `api_req_retried`, ask-type `api_req_failed`, ask-type `mistake_limit_reached` | The extension's own retry/mistake-limit message codes | Warning / Info / Error mix | `api_req_retried` and `api_req_failed` mark retry state; with CLI `--exit-on-error` the first `api_req_retry_delayed` is treated as the exit trigger | `src/core/task/Task.ts:3579-3584,4238-4248,4325-4329`; CLI exit wiring `apps/cli/src/agent/extension-host.ts:499-512` |

## Not established

- **HTTP statuses served by Roo Code itself.** The extension and CLI make outbound
  provider requests only; no inbound HTTP server was found in the repo. Checked:
  `src/api/` (client handlers only), `apps/cli/src/` (no `listen`/`createServer`),
  and the `roo-cline.debugProxy.*` settings (`src/package.json:385-402`) which point
  at an external proxy, not a server the extension opens.
- **Exit codes other than 0/1/130/143.** No other numeric exit path was found; the
  CLI has no exit-code enum or constants file (checked `apps/cli/src` for
  `process.exit` and `exitCode` — all call sites are the literals above or the two
  signal handlers).
- **Structured error enum/code field for API failures.** `handleProviderError`
  preserves `status`, `errorDetails`, `code` and `$metadata` by re-attaching them to
  a plain `Error` (`src/api/providers/utils/error-handler.ts:75-91`); there is no
  exported error-code enum in `packages/types/src/api.ts` (read in full — it holds
  `ApiHandler`/`SingleCompletionHandler` interfaces only).
- **Per-provider error enums for Bedrock/Vertex.** Only AWS `$metadata` preservation
  was verified (`error-handler.ts:87-90`); no provider-specific code tables were
  read.