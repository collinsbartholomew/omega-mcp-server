# Gemini CLI — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Gemini CLI is a Node CLI, not a server. Its "own" statuses are
(a) its **process exit codes**, (b) the **HTTP status codes it emits as a client**
to the Code Assist / Gemini APIs and to OpenAI-compatible endpoints it is pointed at
(which it classifies internally), and (c) the **error classes it maps those statuses
into**. Exit codes and mapped HTTP classes are listed below. No HTTP endpoint is
served by the CLI itself, so no server-side status table exists to record.

## Process exit codes

Declared in `packages/core/src/utils/exitCodes.ts` and carried by the `FatalError`
subclasses in `packages/core/src/utils/errors.ts`. The troubleshooting page in the
repo's own `docs/` publishes the same table (minus 44/54/55).

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` (`ExitCodes.SUCCESS`) | Normal termination — `runDeferredCommand` exits 0 after a deferred `mcp`/`extensions`/`skills` command completes | Info | Treat as success | `packages/cli/src/deferred.ts:74`, `packages/core/src/utils/exitCodes.ts:8` |
| `41` `FatalAuthenticationError` | Authentication process failed (headless/`validateNonInteractiveAuth`: no auth method set, enforced type mismatch, or `validateAuthMethod` returned an error) | Error | Do not retry; re-authenticate or set an auth method, then retry | `packages/cli/src/validateNonInterActiveAuth.ts:57,62`; `docs/resources/troubleshooting.md` "Exit codes" table |
| `42` `FatalInputError` | Invalid or missing input supplied to the CLI (invalid prompt or arguments); non-interactive mode only | Error | Fix the invocation; a retry with the same input fails deterministically | `docs/cli/headless.md` "Exit codes"; `docs/resources/troubleshooting.md` "Exit codes" |
| `44` `FatalSandboxError` | Sandboxing environment error (Docker, Podman, Seatbelt) | Error | Fix the sandbox configuration | `packages/core/src/utils/errors.ts:93-98`; `docs/resources/troubleshooting.md` |
| `52` `FatalConfigError` | A configuration file (`settings.json`, or a system settings file) is invalid or contains errors. Also the exit when an admin policy disables the requested `mcp`/`extensions`/`skills` command, and when folder trust is refused | Error | Repair `settings.json` (or ask the admin); a retry without repair reproduces the exit | `packages/cli/src/deferred.ts:42,54,63`; `packages/cli/src/ui/hooks/useFolderTrust.ts:117`; `docs/resources/troubleshooting.md` |
| `53` `FatalTurnLimitedError` | Maximum number of conversational turns for the session was reached (non-interactive only) | Error | Re-run with a higher turn limit, or accept the partial result | `docs/cli/headless.md` "Exit codes"; `packages/core/src/utils/errors.ts:105-110` |
| `54` `FatalToolExecutionError` | A tool execution failed fatally | Error | Inspect the tool error; no automatic recovery | `packages/core/src/utils/errors.ts:111-116` |
| `55` `FatalUntrustedWorkspaceError` | The workspace is untrusted and the requested action needs trust | Error | Trust the folder (`GEMINI_CLI_TRUST_WORKSPACE=true`) or move the config to the global file | `packages/core/src/utils/errors.ts:117-122` |
| `130` `FatalCancellationError` | SIGINT / user cancellation (default exit code for the class, and the graceful-shutdown path for SIGINT) | Error | Distinguish from a provider failure; the run did not complete | `packages/core/src/utils/errors.ts:123-128`; `packages/cli/src/utils/cleanup.ts:182-190` |
| `143` | SIGTERM received (signal-based graceful shutdown) | Error | Treat as operator-initiated stop | `packages/cli/src/utils/cleanup.ts:185-186` |
| `129` | SIGHUP received (signal-based graceful shutdown) | Error | Treat as operator-initiated stop | `packages/cli/src/utils/cleanup.ts:187-188` |
| `199` (`RELAUNCH_EXIT_CODE`) | Internal: the supervised child signals its parent to relaunch it (update/relaunch supervisor) | Info | Not a provider or routing signal; never bench on it | `packages/cli/src/utils/processUtils.ts:94`; `packages/cli/src/config/settings.ts:1840` |

## HTTP statuses the CLI classifies as a client

`classifyGoogleError` (`packages/core/src/utils/googleQuotaErrors.ts`) and `isRetryableError`
(`packages/core/src/utils/retry.ts`) decide what a status *means* for the run. These rows
are the statuses the code names explicitly.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Bad Request (explicitly **not** retried) | Error | Do not retry; change the request | `packages/core/src/utils/retry.ts:218-226` |
| `401` | Unauthorized — mapped to `UnauthorizedError` | Error | Refresh/re-enter the API key; retrying the same key fails | `packages/core/src/utils/errors.ts:238-239` |
| `403` | Forbidden — mapped to `ForbiddenError`; also 403 with `reason: TOS_VIOLATION` → `AccountSuspendedError` (carries `appeal_url` / `appeal_url_link_text`); also 403 with `reason: VALIDATION_REQUIRED` from a `cloudcode-pa.googleapis.com` domain → `ValidationRequiredError` | Error | For TOS: surface the appeal link. For VALIDATION_REQUIRED: prompt the user to verify (a `verify` intent resets the attempt counter, bounded by `MAX_VALIDATION_ATTEMPTS = 3`); `change_auth`/`cancel` mark the error handled and throw | `packages/core/src/utils/errors.ts:143-153, 216-229`; `packages/core/src/utils/googleQuotaErrors.ts:147-209, 254-259`; `packages/core/src/utils/retry.ts:471-493` |
| `404` | Model not found — mapped to `ModelNotFoundError` (default `code = 404`); **not** retried and does not trigger the retry loop's fallback path | Error | Switch model or fix the model name | `packages/core/src/utils/httpErrors.ts:39-46`; `packages/core/src/utils/googleQuotaErrors.ts:248-251` |
| `408` / `500` / `502` / `503` / `504` | Server-side failures — retried by the generic backoff path (any `status >= 500 && < 600`) | Warning | Retry with backoff | `packages/core/src/utils/retry.ts:218-226, 229-232, 495-519` |
| `429` | Rate limit — retried; `TerminalQuotaError` when a long-term/per-day/capacity reason is present, `RetryableQuotaError` otherwise; 429 with `limit:\s*0` in the message is terminal | Warning → Error | Read `reason` before deciding: `QUOTA_EXHAUSTED` / `MODEL_CAPACITY_EXHAUSTED` / `MODEL_CAPACITY_EXCEEDED` / `INSUFFICIENT_G1_CREDITS_BALANCE` / PerDay quota are terminal (fall back to another model or stop); a plain 429 is retryable | `packages/core/src/utils/googleQuotaErrors.ts:261-333, 334-400`; `packages/core/src/utils/retry.ts:364-469` |
| `499` | Treated exactly like 429 by the classifier and the retry predicate | Warning → Error | Same handling as 429 | `packages/core/src/utils/retry.ts:223, 231`; `packages/core/src/utils/googleQuotaErrors.ts:264` |
| `529` | **Not present in gemini-cli** — 529/Overloaded is the Qwen Code fork's addition | n/a | Do not map 529 to a gemini-cli status | `packages/core/src/utils/retry.ts` (no 529 branch); contrast `qwen-code` `docs/users/features/headless.md` |

## Provider error classes the CLI surfaces

These are the class names the CLI itself constructs; a caller matching on text should
match on these names / messages instead.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `TerminalQuotaError` | Non-retryable hard quota limit (daily/per-day, project spending cap, capacity exhaustion, zero limit). Carries `retryDelayMs`, `reason`, `status`. A `reason` > 300 s (`MAX_RETRYABLE_DELAY_SECONDS`) is treated as terminal, not silent-waited | Error | Trigger the fallback/credits flow; do not retry | `packages/core/src/utils/googleQuotaErrors.ts:28-51, 120, 306-308` |
| `RetryableQuotaError` | Temporary per-minute/per-model quota issue | Warning | Retry with the provider's delay, capped by `maxDelayMs` | `packages/core/src/utils/googleQuotaErrors.ts:56-72` |
| `ValidationRequiredError` | User must complete a verification step before the run may continue; carries `validationLink`, `validationDescription`, `learnMoreUrl`, `userHandled` | Warning | Show the link; on `verify` retry, on `change_auth`/`cancel` stop | `packages/core/src/utils/googleQuotaErrors.ts:77-96` |
| `AccountSuspendedError` | 403 TOS_VIOLATION; carries `appealUrl` and `appealLinkText` | Error | Surface the appeal link; the account is blocked | `packages/core/src/utils/errors.ts:143-153` |
| `ModelNotFoundError` | 404 on the requested model, `code` defaults to 404 | Error | Change the model | `packages/core/src/utils/httpErrors.ts:39-46` |
| `BadRequestError` / `UnauthorizedError` / `ForbiddenError` | 400 / 401 / 403 mapped from a Gaxios response body carrying `error.code` + `error.message` | Error | Branch on the HTTP code, not the message | `packages/core/src/utils/errors.ts:232-245` |
| `FatalError` (base) | Any of the fatal classes above; carries `exitCode` | Error | Exit with `exitCode` | `packages/core/src/utils/errors.ts:71-79` |
| `CanceledError` | `AbortController` cancellation; default message `The operation was canceled.` | Info | Stop; not a provider failure | `packages/core/src/utils/errors.ts:130-135` |

## Not established

- Any HTTP status served by the CLI itself: it serves no HTTP endpoints (no `--port`-style
  HTTP surface was found in `packages/cli/src` or `packages/core/src`), so no server-status
  section exists.
- A full documented list of exit codes in the *published* docs beyond 0/1/42/41/44/52/53:
  `docs/cli/headless.md` publishes only `0`, `1`, `42`, `53`, and `docs/resources/troubleshooting.md`
  publishes 41/42/44/52/53. Codes 54, 55, 130, 143, 129 and 199 exist only in source, and
  `1` is documented as "General error or API failure" without a dedicated constant found.