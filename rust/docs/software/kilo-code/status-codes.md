# Kilo Code — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

## Interpretation used for this document

Kilo Code is an *AI client* (a fork of opencode): the `kilo` CLI/TUI, the VS Code and
JetBrains extensions, and a headless `kilo serve` HTTP API. It has no single upstream
provider status of its own to mirror, so four families of "own status" are used here,
and each row says which family it belongs to:

1. **`exit`** — process exit codes of the `kilo` CLI, i.e. the contract for a shell or
   a CI wrapper.
2. **`err`** — Kilo's own typed error tags (`_tag` / `name` strings) and error codes.
   These are the in-process routing decision: whether a failure is retried, shown as a
   config problem, or shown as "sign in".
3. **`api`** — HTTP status codes of Kilo's *own* local HTTP API (`kilo serve`, and the
   server `kilo attach` / `kilo acp` talk to). Any client of that API has to read these.
4. **`call`** — HTTP status codes Kilo itself reads while calling *something else*
   (upstream model providers, the Kilo gateway, models.dev, remote `.well-known/opencode`
   org config, remote MCP servers). These decide rejection vs. limit vs. retry.

Repo paths are relative to a checkout of `github.com/Kilo-Org/kilocode` at commit
`a360e0ee2a86c9bfab2aa46565dfe7e2571c75a1`, read 2026-12-14. Doc URLs are
`https://kilo.ai/docs/...`. Mounted at `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/repos-src/kilo-code`.

## `exit` — CLI exit codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `exit 0` | Command completed. Normal cobra/fang-style return: no error object and `process.exitCode` never set. | Info | Treat as success. | `packages/opencode/src/index.ts:171-185` — the top-level `catch` only sets `process.exitCode = 1`; the `finally` then calls `process.exit()` with no argument, which emits whatever `process.exitCode` currently holds (0 unless set). |
| `exit 0` (guardian path) | `KiloCli.runner()` returned true, i.e. this process is a persistent guardian (daemon/watchdog) and not a user command. | Info | Not a user-visible command; do not interpret as failure. | `packages/opencode/src/index.ts:60` `if (await KiloCli.runner()) process.exit()`. |
| `exit 1` | yargs rejected the invocation: unknown argument, missing positional, invalid choice value. The `.fail` handler prints help for those three prefixes and otherwise re-throws; when no error object is present it is `process.exit(1)`. | Error | Read stderr/help; fix the argv. | `packages/opencode/src/index.ts:146-152`. |
| `exit 1` | Any uncaught error from a command: `FormatError(e)` printed, then `process.exitCode = 1`. | Error | Read the formatted message — it is one of the strings in `messages.md`. Deterministic, not transient. | `packages/opencode/src/index.ts:171-177`. |
| `exit 1` | `CliError` raised through `fail("…")` from an `effectCmd` handler — the standard user-visible domain-failure path. | Error | Read the message; it names the failing input (session, file, flag combination). | `packages/opencode/src/cli/effect-cmd.ts:19` `export const fail = (message: string, exitCode = 1) => Effect.fail(new CliError({ message, exitCode }))`; formatting at `packages/opencode/src/cli/error.ts:43-46`. |
| `exit <n>` | `CliError` with an explicit `exitCode` — `fail(message, n)`. `FormatError` copies it onto `process.exitCode` verbatim. | Error | Propagate `n`. Nothing in the tree currently passes a value other than the default 1. | `packages/opencode/src/cli/error.ts:44` `if (typeof input.exitCode === "number") process.exitCode = input.exitCode`; field declared at `packages/opencode/src/cli/effect-cmd.ts:16`. |
| `exit 1` | `kilo config check` found at least one config warning. Warnings are printed to **stderr** as `path` + `message` (+ indented `detail`). | Warning (as a failure) | Fix the named file. Exit 0 with `No config warnings.` on **stdout** when clean. | `packages/opencode/src/cli/cmd/config.ts:19-38`. |
| `exit 1` | `kilo run` (non-interactive) hit any fatal setup path: `--mini` with `--command`, `--mini` without the `run` subcommand, `--mini` with `--format json`, unresolvable `--dir`, missing `--file`, `--file` over 10 MiB or a special file, directory attach without a shared filesystem, no message and no command, invalid `--command goal` goal, `--fork` without `--continue`/`--session`, invalid `--cloud-fork` combination, `Session not found`, `Failed to resolve remote directory`. | Error | Read stderr; fix the flag combination or the path. | `packages/opencode/src/cli/cmd/run.ts:303,366,389,396,406,455,466,478,536,547,561,692,783` (all `UI.error(...)` + `process.exit(1)`); `die()` helper at `packages/opencode/src/cli/cmd/run.ts:307-310`. |
| `exit 1` | `kilo run` completed but the attempt failed: the prompt/command request returned `result.error`; a permission request was auto-rejected (`managed permission requires interactive approval; auto-rejecting`); the run ended with no assistant message; or an exception escaped the drain loop. | Error | The stderr text (or the final `error` record under `--format json`) distinguishes them. An empty response is deliberately not exit 0 so a caller cannot mistake it for success. | `packages/opencode/src/cli/cmd/run.ts:1112,1138-1140,1148-1150,1154-1156`. |
| `exit 1` | `kilo attach` could not reach or authenticate against the target server (six sites). | Error | Check the URL, `--password`/`--username`. | `packages/opencode/src/cli/cmd/attach.ts:74,84,122,129,149,165`. |
| `exit 1` | `kilo agent` in a fully non-interactive context, and one other interactive-input guard. | Error | Re-run interactively or supply input. | `packages/opencode/src/cli/cmd/agent.ts:137,219`. |
| `exit 1` | `kilo plug` / plugin command reported a failure. | Error | Read the plugin name. | `packages/opencode/src/cli/cmd/plug.ts:204,228`. |
| `exit 1` | `kilo github` handler: a `git` child exited non-zero (`Process.RunFailedError`), or the handler's own `exitCode` local was set. The handler ends with an explicit `process.exit(exitCode)`. | Error | The git child's status and stderr are in the error. | `packages/opencode/src/cli/cmd/github.handler.ts:452,466-467,473-474,656,681`. |
| `exit 1` (timeout path) | `kilo serve` graceful shutdown: if draining/disposal does not finish within 5 s of `SIGTERM`/`SIGINT`/`SIGHUP`, a `setTimeout` fires `process.exit(1)`. | Warning (a shutdown backstop) | Treat as "shutdown hung", not as a request failure. | `packages/opencode/src/cli/cmd/serve.ts:45` `const timeout = setTimeout(() => process.exit(1), 5000)`. |

## `err` — Kilo's own error tags and codes

These are the values a caller must switch on. `Name` is the string on the error object
(`name` or `_tag`); `FormatError` in `packages/opencode/src/cli/error.ts` is the single
formatter that maps each to user-visible text.

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `CliError` | A command failed for a user-facing reason; carries `message` and optional `exitCode`. | Error | Print `message`; exit with `exitCode` (default 1). | `packages/opencode/src/cli/effect-cmd.ts:12-17`. |
| `ConfigJsonError` | A config file is not valid JSONC. Carries `path` and the multi-line JSONC diagnostic. | Error | Fix the named file; nothing else loads. | `packages/core/src/v1/config/error.ts` `JsonError`; formatted at `packages/opencode/src/cli/error.ts:80-85`. |
| `ConfigInvalidError` | Schema decode failed. Carries `path`, optional `message`, and `issues[]` (`{ message, path[] }`). | Error | Each issue is printed as `↳ <message> <dotted path>`. | `packages/core/src/v1/config/error.ts` `InvalidError`; `packages/opencode/src/cli/error.ts:111-119`. |
| `ConfigFrontmatterError` | An agent/command markdown file's frontmatter is invalid. | Error | Fix the named file. | `packages/core/src/v1/config/error.ts`; `packages/opencode/src/cli/error.ts:93-96`. |
| `ConfigDirectoryTypoError` | A config *directory* name is a known typo (e.g. `.opencode` where `opencode` was meant). Carries `dir`, `path`, `suggestion`. | Error | Rename or remove the directory. | `packages/core/src/v1/config/error.ts`; `packages/opencode/src/cli/error.ts:87-91`. |
| `ConfigRemoteAuthError` | A remote org config URL answered with an HTML login page instead of JSON — an SSO/identity-aware proxy intercepted it. | Error | Re-authenticate: `kilo auth login <url>`. | `packages/core/src/v1/config/error.ts` `RemoteAuthError`; `packages/opencode/src/cli/error.ts:99-108`; detection at `packages/opencode/src/config/config.ts:340-347`. |
| `ProviderModelNotFoundError` | The selected `provider/model` does not exist. Carries `providerID`, `modelID`, `suggestions[]`, `modelsEmpty`, `catalogError`. | Error | Run `kilo models`; check `kilo.json` provider/model names. Do not retry. | `packages/opencode/src/provider/provider.ts:1196-1213`; `packages/opencode/src/cli/error.ts:59-72`; expected text asserted in `packages/opencode/test/cli/error.test.ts:76-88`. |
| `ProviderInitError` | A provider could not be constructed (SDK init/credential failure). | Error | Check credentials and configuration; do not retry blindly. | `packages/opencode/src/provider/provider.ts:1214-1226`; `packages/opencode/src/cli/error.ts:74-78`. |
| `ProviderNoProvidersError` | No providers are available at all. Message: `No providers are available`. | Error | Configure a provider or sign in. | `packages/opencode/src/provider/provider.ts:1228-1236`. |
| `ProviderNoModelsError` | A provider exists but exposes no models. | Error | Refresh/configure models for that provider. | `packages/opencode/src/provider/provider.ts` `NoModelsError`. |
| `ProviderAuthError` | Credential problem for a provider (e.g. the AI SDK's `LoadAPIKeyError` mapped in, or an expired Codex/ChatGPT token). | Error | Sign in again / set the key. Not retried. | `packages/core/src/v1/session.ts` `AuthError`; mapping at `packages/opencode/src/session/message-v2.ts:767-782`. |
| `APIError` | A provider call failed. Carries `message`, `statusCode`, `isRetryable`, `responseHeaders`, `responseBody`, `metadata`. | Error | Branch on `isRetryable`/`statusCode` — see the `call` table and `behaviours.md`. | `packages/core/src/v1/session.ts:55-62`; produced at `packages/opencode/src/session/message-v2.ts:786-880`. |
| `ContextOverflowError` | The input exceeds the model's context window (also HTTP 413, also code `context_length_exceeded`). | Error | Never retried; compact or shorten the context. | `packages/core/src/v1/session.ts:64`; `packages/opencode/src/session/retry.ts:88` `if (SessionV1.ContextOverflowError.isInstance(error)) return undefined`; `packages/opencode/src/provider/error.ts:192`. |
| `MessageAbortedError` | The user (or a signal, or a queued-prompt handoff) cancelled the turn. | Info | Do not retry. | `packages/core/src/v1/session.ts:50`; `packages/opencode/src/session/message-v2.ts:759-765,798`. |
| `MessageOutputLengthError` | The model hit its output cap. | Warning | Continue the conversation; not an error. | `packages/core/src/v1/session.ts:48`; `packages/opencode/src/session/message-v2.ts:765`. |
| `StructuredOutputError` | Structured output could not be produced after `retries` attempts. | Error | Carries the retry count; treat as terminal. | `packages/core/src/v1/session.ts:51-54`. |
| `ContentFilterError` | The provider's safety classifier refused. | Error | Do not re-send verbatim. | `packages/core/src/v1/session.ts` `ContentFilterError`. |
| `NotFoundError` (storage) | A storage read missed. On the HTTP API it is mapped to a 404 `NotFoundError` carrying the same message. | Warning | Treat as "absent"; for the API see the 404 rows. | `packages/opencode/src/storage/storage.ts:11-15`; mapping at `packages/opencode/src/server/routes/instance/httpapi/handlers/session-errors.ts:9-11`. |
| `SessionBusyError` | The session already has a running turn. | Warning | Wait, or use a different session. On the API this is HTTP 409. | `packages/opencode/src/session/session.ts:514-516`; mapping at `packages/opencode/src/server/routes/instance/httpapi/handlers/session-errors.ts:13-26`. |
| `MCPFailed` | An MCP server failed. Message: `MCP server "<name>" failed.` | Error | Check that server's config/auth. | `packages/opencode/src/cli/error.ts:48-52`; `packages/tui/src/util/error.ts` (same string). |
| `UICancelledError` | The user cancelled an interactive prompt. | Info | Formats to the empty string — no output at all. | `packages/opencode/src/cli/error.ts:123-125`; `packages/opencode/test/cli/error.test.ts:104-106`. |
| `PAID_MODEL_AUTH_REQUIRED` | Kilo gateway: this model requires a signed-in Kilo account. Title `You need to sign in to use this model`. | Error | Sign in or create an account. **Not retryable.** | `packages/opencode/src/kilocode/kilo-errors.ts` `KILO_ERROR_CODES` / `kiloErrorTitle` / `kiloErrorDescription`; non-retry at `packages/opencode/src/session/retry.ts:92` `if (isKiloError(error)) return undefined`. |
| `PROMOTION_MODEL_LIMIT_REACHED` | Kilo gateway: free-tier promotion cap hit. Title `You need to sign up to keep going`. | Error | Sign up, or come back later. **Not retryable.** | Same files. |
| `INVALID_TOKEN` | Kilo gateway rejected the stored credential; the user was signed out. Title `You've been signed out of Kilo`. | Error | Sign in again, then resend. **Not retryable.** | Same files. |

## `api` — HTTP status codes returned by Kilo's own HTTP API

`kilo serve` (and the server that `kilo attach` and `kilo acp` speak to) exposes an
Effect HttpApi. Statuses come from two places: the `httpApiStatus` annotations on each
declared error class, and the defect middleware that replaces empty 500s.

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `InvalidRequestError` — schema rejection of the request body/query. Also `InvalidCursorError` (bad pagination cursor). | Error | Body is the `NamedError` shape so `.data.message` extracts; the reason is truncated at 1024 chars. | `packages/opencode/src/server/routes/instance/httpapi/errors.ts` `InvalidRequestError`/`InvalidCursorError` (`httpApiStatus: 400`); truncation at `packages/opencode/src/server/routes/instance/httpapi/middleware/schema-error.ts:9-11`. |
| `400` | A *config* defect reached the boundary: `ConfigJsonError`, `ConfigInvalidError`, `ConfigFrontmatterError` or `ConfigDirectoryTypoError`. | Error | The JSON body is the error's own `toObject()`; fix the config file named inside. | `packages/opencode/src/server/routes/instance/httpapi/middleware/error.ts:34-40`. |
| `401` | `UnauthorizedError`, and `HttpApiError.Unauthorized` — basic auth required and missing/wrong. Response carries `www-authenticate: Basic realm="Secure Area"`. | Error | Send `Authorization: Basic …` (or `?auth_token=<base64 user:password>`). | `packages/opencode/src/server/routes/instance/httpapi/errors.ts` `UnauthorizedError`; `packages/opencode/src/server/routes/instance/httpapi/middleware/authorization.ts:20-21,48-53,110-118`; credentials from `packages/opencode/src/server/auth.ts` (`KILO_SERVER_PASSWORD`, username default `kilo`). |
| `401` | High-risk endpoints require auth even on a passwordless server: `/permission/allow-everything`, `/kilocode/snapshot/remove`, `/kilocode/worktree/teardown`. Also any local-account route when global auth is optional. | Error | Set `KILO_SERVER_PASSWORD` and authenticate. | `packages/opencode/src/server/routes/instance/httpapi/middleware/authorization.ts:23-29,79-92`. |
| `403` | `ForbiddenError`, and `PtyForbiddenError` (PTY connect without a valid ticket). | Error | Check permissions/ticket; not retryable as-is. | `packages/opencode/src/server/routes/instance/httpapi/errors.ts` `ForbiddenError`/`PtyForbiddenError`. |
| `404` | Any `…NotFoundError`: `ProviderNotFoundError`, `ModelNotFoundError`, `SessionNotFoundError`, `MessageNotFoundError`, `QuestionNotFoundError`, `PermissionNotFoundError`, `McpServerNotFoundError`, `PtyNotFoundError`, `ProjectNotFoundError`, plus the generic `ApiNotFoundError` (storage misses). | Warning | The resource genuinely is not there; do not retry. | `packages/opencode/src/server/routes/instance/httpapi/errors.ts`; mapping at `handlers/session-errors.ts:9-11`. |
| `409` | `ConflictError`, and `SessionBusyError` (`Session is busy: <sessionID>`). | Warning | The session is mid-turn; wait or pick another session. | `packages/opencode/src/server/routes/instance/httpapi/errors.ts` `ConflictError`/`SessionBusyError`; message at `handlers/session-errors.ts:20-25`. |
| `500` | `UnknownError` / `NamedError.Unknown` for an unrecognised defect. Body message: `Unexpected server error. Check server logs for details.` with an `err_<8 hex>` reference. | Error | The `ref` is the correlation id — quote it in a bug report. Server logs hold the cause. | `packages/opencode/src/server/routes/instance/httpapi/middleware/error.ts:44-52`. |
| `502` | `UpstreamError` — an upstream service (carries `service`, optional upstream `status`). | Error | Retry later; the upstream status is included when known. | `packages/opencode/src/server/routes/instance/httpapi/errors.ts` `UpstreamError`. |
| `503` | `ServiceUnavailableError`, and the SQLite contention path: message `Database is busy. Please try again in a moment.` with an `err_<8 hex>` reference. | Warning (transient) | Retry after a moment. This is expected with multiple local clients, not a fatal error. | `packages/opencode/src/server/routes/instance/httpapi/errors.ts` `ServiceUnavailableError`; `packages/opencode/src/server/routes/instance/httpapi/middleware/error.ts:21-33`; message text at `packages/opencode/src/kilocode/database/sqlite-error.ts`. |
| `504` | `TimeoutError` (carries `operation`). | Warning (transient) | Retry; a gateway/upstream deadline expired. | `packages/opencode/src/server/routes/instance/httpapi/errors.ts` `TimeoutError`. |

## `call` — upstream statuses Kilo classifies when calling someone else

These are not Kilo's statuses; they are the ones Kilo *reads* and turns into retry /
reject / "sign in". They are the ones a routing layer has to agree with.

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `408`, `429`, `500`–`599` | Kilo model-catalog fetch failure — retryable. Empty model sets also count as retryable (`Object.keys(models).length === 0`). | Warning (transient) | Retry; backoff is `min(max(30 · 2^min(attempt,4), 300s), retryAfter)`. | `packages/opencode/src/kilocode/provider/catalog-recovery.ts:3-12`. |
| `429` (numeric code in a stream error frame) | Rate limit inside a provider stream error body. `isRetryable: true`. | Warning (transient) | Honour `retry-after`; retry. | `packages/opencode/src/kilocode/provider/error.ts:65-70` (`retryable()`: `numeric === 429 \|\| (>= 500 && < 600)`); normalised message at `packages/opencode/src/provider/error.ts:129-138`. |
| `500`–`599` (numeric code in a stream error frame) | Server-side failure inside a stream error body. `isRetryable: true`. | Warning (transient) | Retry. | `packages/opencode/src/kilocode/provider/error.ts:65-70`. |
| `413` | Payload too large — treated as **context overflow**, not as a retry. | Error | Compact the context; never retry. | `packages/opencode/src/provider/error.ts:192`. |
| `404` for `openai*` providers | Treated as **retryable**, because "openai sometimes returns 404 for models that are actually available". Applies only when `providerID.startsWith("openai")`. | Warning (transient) | Retry once; if it persists, treat as a real not-found. | `packages/opencode/src/provider/error.ts:24-29`, applied at `:205`. |
| `401` + HTML body | A gateway/proxy blocked the call and returned a login page. Message: `Unauthorized: request was blocked by a gateway or proxy. Your authentication token may be missing or expired — try running \`kilo auth login <your provider URL>\` to re-authenticate.` | Error | Re-authenticate; do not retry the same token. | `packages/opencode/src/provider/error.ts:66-70`. |
| `403` + HTML body | `Forbidden: request was blocked by a gateway or proxy. You may not have permission to access this resource — check your account and provider settings.` | Error | Check account/provider settings. | `packages/opencode/src/provider/error.ts:71-74`. |
| `403` from `github-copilot` | Branded reauth hint: `Please reauthenticate with the copilot provider to ensure your credentials work properly with Kilo.` | Error | Re-run copilot auth. | `packages/opencode/src/provider/error.ts:38-41`. |
| `401` from `google` with the exact Google auth error | Google rejected the key type/status; the hint points at Google AI Studio and notes restricted Standard keys work only until September 2026. | Error | Replace the key; not a Kilo bug. | `packages/opencode/src/kilocode/provider/error.ts:88-98`. |
| `context_length_exceeded` | Provider error code for context overflow. | Error | Compact; never retry. | `packages/opencode/src/provider/error.ts:122-127,192`. |
| `rate_limit_exceeded` | Empty rate-limit errors are normalised to `Provider rate limit exceeded. Please try again shortly.`, retryable. | Warning (transient) | Back off and retry. | `packages/opencode/src/provider/error.ts:129-138`. |
| `insufficient_quota` | Billing quota is gone. `Quota exceeded. Check your plan and billing details.` — explicitly **not** retryable. | Error | Fix billing; do not retry. | `packages/opencode/src/provider/error.ts:140-146`. |
| `usage_not_included` | `To use Codex with your ChatGPT plan, upgrade to Plus: https://chatgpt.com/explore/plus.` — not retryable. | Error | Upgrade the plan. | `packages/opencode/src/provider/error.ts:147-152`. |
| `invalid_prompt` | `Invalid prompt.` — not retryable. | Error | Fix the prompt. | `packages/opencode/src/provider/error.ts:154-159`. |
| `server_is_overloaded` / `server_error` | `Server error.` — retryable. | Warning (transient) | Retry with backoff. | `packages/opencode/src/provider/error.ts:161-167`. |
| `200` with an HTML body (remote org config) | An auth proxy answered a *successful* status with a login page. Treated as `ConfigRemoteAuthError`, not a decode failure. | Error | Re-authenticate with `kilo auth login`. | `packages/opencode/src/config/config.ts:340-347`. |
| non-2xx from a remote well-known config URL | Logged as `skipped remote config due to error` and recorded as a warning; the run continues with the rest of the config chain. | Warning (non-fatal) | Nothing required; the config source is skipped. | `packages/opencode/src/config/config.ts:733-746`. |

## Not established

- **`exit 124` (documented timeout).** `packages/kilo-docs/pages/code-with-ai/platforms/cli.md:603-609` documents `124: Timeout (task exceeded time limit)` for `kilo run`, but I could not find any code path that emits it: `packages/opencode/src/cli/cmd/run.ts` only ever sets `process.exitCode = 1` or calls `process.exit(1)`, and no `124` literal exists anywhere under `packages/opencode/src`. The row is therefore **documented but unverified in this revision** — treat 124 as possible, not guaranteed, until a timeout wrapper is found.
- **Rate-limit response headers Kilo surfaces to users.** Only `retry-after` / `retry-after-ms` are consumed (for backoff, `packages/opencode/src/session/retry.ts:47-75`); I found no code that reads or re-emits `x-ratelimit-*` headers, so no such rows are claimed.
- **VS Code / JetBrains extension status surface.** Those hosts render errors through the TUI/extension UI (`packages/tui/src/util/error.ts` mirrors the CLI strings); I did not establish separate extension-only status codes or notification codes.
- **`kilo acp` and PTY endpoints.** I read the auth/authorization middleware for them but did not enumerate per-endpoint status behaviour for the PTY ticket flow beyond the 403/404 rows above.