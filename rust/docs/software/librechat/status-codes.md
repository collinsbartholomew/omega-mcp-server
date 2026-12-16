# LibreChat — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** LibreChat is a self-hosted Node server, so "status codes"
are its own HTTP surface (Express middleware, the Code API and the agent
limiters) plus its startup exit code. Read from the source on 2026-12-13.

## Status codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| Exit 1 (`process.exit(1)`) | Invalid `librechat.yaml` at startup: after logging `Invalid custom config file at {path}:\n{json}` and `Exiting due to invalid configuration. Set CONFIG_BYPASS_VALIDATION=true to bypass this check.` the process dies | Error | Fix the YAML or set `CONFIG_BYPASS_VALIDATION=true` to boot on defaults | LibreChat `packages/api/src/app/loader.ts` (`loadCustomConfig`) |
| Exit 0 with `null` config | Missing or unparseable YAML at startup logs `Custom config file missing or YAML format invalid.` (+ doc link) at **info** level and continues with defaults (no crash) | Info/Warning | Absence of librechat.yaml is normal | LibreChat `packages/api/src/app/loader.ts` |
| Startup process exit (remote config timeout) | `Timed out fetching the remote config file from {path}` — thrown when the fetch times out (`ECONNABORTED`/`ETIMEDOUT`/`TimeoutError`), deliberately not falling back to defaults because booting on defaults would drop policy such as `registration.allowedDomains` | Error | Make the remote config reachable | LibreChat `packages/api/src/app/loader.ts` (`fetchRemote`, `isFetchTimeout`) |
| Reload failure | `ConfigReloadError` with `code: 'CONFIG_INVALID'` and a Zod `issues[]` list (path segments + code) when a reload of an invalid file is refused | Error | Treat a failed reload as "old config still active", not a restart | LibreChat `packages/api/src/app/loader.ts` (`ConfigReloadError`, `configOverrideIssue`) |
| Storage-selection reload failure | `Deployment config unavailable for storage selection` — a reload that cannot read the deployment config while storage selection depends on it | Error | Do not swap storage on a failed config read | LibreChat `packages/api/src/app/loader.ts` |
| `imageOutputType` invalid | Throws with the list of valid options (`jpeg`, `png`, `webp`) and the doc link — special-cased before the generic message | Error | Fix the case-sensitive value | LibreChat `packages/api/src/app/loader.ts` |
| Speech config invalid | `unrecognized_keys` issue whose message mentions `stt`/`tts` triggers the extra warning: `The Speech-to-text and Text-to-speech configuration format has recently changed.` + docs link | Error/Warning | Migrate stt/tts config | LibreChat `packages/api/src/app/loader.ts` |
| HTTP 401/403 (model validation) | `Illegal model request` via `handleError` after logging a violation (`ViolationTypes.ILLEGAL_MODEL_REQUEST`, score from `ILLEGAL_MODEL_REQ_SCORE`, default 1) | Error | Send a model present in the endpoint's model list | LibreChat `api/server/middleware/validateModel.js` |
| HTTP 400 (model validation) | `Model not provided` · `Invalid model identifier` (empty, >256 chars, or failing `/^[a-zA-Z0-9][a-zA-Z0-9_.:/@+-]*$/`) · `Models not loaded` · `Endpoint models not loaded` | Error | Fix the request; note `userProvide` endpoints skip the list check | LibreChat `api/server/middleware/validateModel.js` |
| HTTP 429 (message limiter) | `createMessageLimiters`: per IP and per user, `max = env.MESSAGE_*_MAX ?? 40` per `window = env.MESSAGE_*_WINDOW ?? 1` minute; violation logged then `denyRequest` | Error | Back off ≤1 minute; tune `MESSAGE_IP_MAX`/`MESSAGE_USER_MAX` | LibreChat `packages/api/src/middleware/resourceLimiters.ts` (`createMessageLimiters`) |
| HTTP 429 (login/register/reset/passkey/email) | `createLoginLimiter`: `LOGIN_MAX ?? 7` in `LOGIN_WINDOW ?? 5` min; register `5`/60 min; reset-password `2`/2 min; verify-email `2`/2 min; email-change `3`/2 min; passkey `20`/5 min; passkey step-up `20`/15 min | Error | Each has its own bucket and window | LibreChat `packages/api/src/auth/rateLimits.ts` |
| HTTP 429 (tool calls) | `createToolCallLimiter`: `max = 1`, `window = 1/60` minutes (1 per 3600 s), per user, body `{ message: 'Too many tool call requests. Try again later' }` | Error | One tool-call request per hour per user by default — a real routing constraint for agent loops | LibreChat `packages/api/src/middleware/resourceLimiters.ts` |
| HTTP 429 (file/fork/import/stt/tts/share/prompt-usage) | fileUpload 100/15 min per IP, 50/15 min per user; fileUsage 120/15 min; fork 30/1 IP, 7/1 user; import 100/15 IP, 50/15 user; stt 100/1 IP, 50/1 user; tts 100/1 IP, 50/1 user; share 100/1 IP, 60/1 user; promptUsage 30/1 min | Error | Each bucket is env-tunable (`<PREFIX>_MAX`, `<PREFIX>_WINDOW`) | LibreChat `packages/api/src/middleware/resourceLimiters.ts` (`resource`, `createFileLimiters`, `createForkLimiters`, `createImportLimiters`, `createSTTLimiters`, `createTTSLimiters`, `createShareLimiters`, `createPromptUsageLimiter`) |
| HTTP 429 (agent runs) | `createAgentRateLimiter` (per user and per key from `AGENT_RUN_USER_MAX`/`AGENT_RUN_KEY_MAX` + `_WINDOW`, default window 1 min): JSON 429 + `Retry-After` header, and **no violation is recorded** | Error | Read `Retry-After`; the response body is the limiter's configured JSON | LibreChat `packages/api/src/agents/limits/rate.ts` |
| HTTP 429 (Code API) | Outbound 429 from the Code API is waited out while a shared budget covers it: `Retry-After` header preferred, `retry_after_seconds` body field as fallback (blank header treated as absent), minimum wait 1000 ms; a 429 the budget cannot absorb throws `CodeApiRateLimitError` with `code: 'CODE_API_RATE_LIMITED'`, `status/statusCode: 429` | Error | Catch the named error (`isCodeApiRateLimitError`) instead of a bare status | LibreChat `packages/api/src/utils/code.ts` (`withCodeApiRateLimit`, `getCodeApiRetryAfterMs`) |
| HTTP 402 (Copilot-style quota) | The quota/overage/billing codes (`quota_exceeded`, `free_quota_exceeded`, `overage_limit_reached`, `billing_not_configured`) trigger `resetCopilotToken(402)` before surfacing — the token cache is cleared so the next request re-mints | Error | Expect one token refresh; then the error propagates | LibreChat `packages/api/src/app/loader.ts` + `packages/api/src/utils/code.ts` area — see `resetCopilotToken(402)` in the auth service |
| `Code API upload concurrency` | `CODE_API_UPLOAD_CONCURRENCY_DEFAULT = 3` per scope (route × tenant × principal); a non-positive-integer concurrency throws `Code API upload concurrency must be a positive integer (got N)` | Error | Serialize uploads per scope; config `endpoints.agents.codeApiUploadConcurrency` overrides the default | LibreChat `packages/api/src/utils/code.ts` |
| Log levels / warn-only mode | Config problems at startup are logged (error or info) but do not change the HTTP status; a **reload** always throws `ConfigReloadError` on failure | Info | Startup ≠ reload: boot can degrade to defaults, reload refuses | LibreChat `packages/api/src/app/loader.ts` (`failSourceLoad`) |

## Not established

- **The main chat streaming error path's HTTP shape** (`api/server/middleware/error.js`
  `sendError` saves an error message and emits an SSE error turn rather than an HTTP
  status) — the SSE payload shape it emits was not traced.
- **`api/server/middleware/limiters/*` bodies**: the per-limiter 429 JSON bodies
  were read for the ones listed; others (mcpApp\*, twoFactor, share variants)
  follow the same `res.status(429).json({ message })` pattern per
  `resourceLimiters.ts` but each file was not opened.