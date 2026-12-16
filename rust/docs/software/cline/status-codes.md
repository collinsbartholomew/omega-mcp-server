# Cline — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used (SOFTWARE):** this table lists the statuses Cline itself owns —
(1) process exit codes of the `cline` CLI, (2) the error enums/codes the client
defines and classifies, (3) the HTTP statuses it *classifies* when a provider
answers, and (4) the HTTP statuses its own hub server *serves*. It deliberately
excludes provider-specific status semantics (OpenAI's own 429 body, Anthropic's
overload codes): those belong to the upstream API, not to Cline.

**Sources:** repository at `/home/omega/@OMEGA/@PROJECTS/@OMEGA-MCP-SERVER/repos-src/cline`
(commit `df56020eed56a6f375e39f04746968d41d0b4df6`, 2026-12-13; read 2026-12-14).
Evidence paths below are relative to that repository root. License Apache-2.0.

## A. Process exit codes — `apps/cli` (`cline` CLI)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| 0 | Normal completion; also a second signal during graceful shutdown and a successful double-SIGINT abort (first signal aborts the runtime, second exits) | Info | Treat as success | `apps/cli/src/index.ts:140`; `apps/cli/src/runtime/run-agent.ts:266` |
| 1 | Fatal process error: `uncaughtException`, `unhandledRejection` (unless an abort is in progress), a `runCli` throw, invalid `--timeout` / `--auto-approve` values, interactive mode without a TTY, `--json` with interactive/TUI mode, connect flag conflicts | Error | Do not retry blindly: re-check flags/TTY first, then treat as a run failure | `apps/cli/src/index.ts:82,91,101,140`; `apps/cli/src/main.ts:805,812`; `apps/cli/src/runtime/interactive/preflight.ts:7,13`; `apps/cli/src/main.ts:448,452` |
| (subcommand `process.exitCode` propagated) | Subcommands set `process.exitCode`; the entry point exits with `exitCode ‖ process.exitCode ‖ 0`, so any subcommand's numeric result reaches the shell (e2e-verified for `history --json` → 0) | Info | Read each subcommand's own contract; the CLI itself adds no other wrapper code | `apps/cli/src/index.ts:140`; `apps/cli/src/cli.e2e.test.ts:165-172` |
| 75 | `CONNECT_ALREADY_RUNNING_EXIT_CODE` — a detached `cline connect` found an already-running instance. Documented as an *internal success*: `runConnectAdapter` maps it to exit 0 without changing persisted autostart state | Info | Treat as "already running", not a failure | `apps/cli/src/connectors/common.ts:31-37`; `apps/cli/src/commands/connect.ts:289,397` |
| 124 | `EXIT_CODE_TIMEOUT` in the CLI test harness helpers only — not a code the shipped CLI produces | Info | Test-harness detail; do not model as product behaviour | `apps/cli/src/tests/helpers/constants.ts:28-30`; `apps/cli/src/tests/helpers/terminal.ts:130` |

## B. Error enums / codes the client defines and classifies

These are Cline's own classification surfaces; a routing layer must map onto them,
not onto raw provider bodies.

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `ClineErrorType.Auth` (`"auth"`) | Credential rejection: HTTP 401/403, axios `ERR_BAD_REQUEST` with no status, `AuthInvalidTokenError`, or message matching /(?:in)?valid[-_ ]?(?:api )?(?:token|key)/i, /authentication[-_ ]?failed/i, /unauthorized/i | Error | Re-enter the key or switch provider; do not retry the same request unchanged | `apps/vscode/src/services/error/ClineError.ts:12,40,94,259-262,281-285` |
| `ClineErrorType.RateLimit` (`"rateLimit"`) | Message matches /status code 429/i, /rate limit/i, /too many requests/i, /quota exceeded/i, or /resource exhausted/i (checked after the status branch, so it catches statusless bodies) | Warning | Back off and retry; honour any retry-after | `apps/vscode/src/services/error/ClineError.ts:94,289-292` |
| `ClineErrorType.Balance` (`"balance"`) | `code === "insufficient_credits"` **and** numeric `details.current_balance`, or HTTP 402 (`PAYMENT_REQUIRED_STATUS`) | Error | Top up credits; retrying will not help | `apps/vscode/src/services/error/ClineError.ts:41,190-192`; `apps/vscode/src/sdk/message-translator.ts:2834-2848` |
| `ClineErrorType.SpendLimit` (`"spendLimit"`) | `code`/`details.code === "SPEND_LIMIT_EXCEEDED"` (an org budget cap served as 429); checked before the generic rate-limit branch because both use 429 | Error | Budget exhausted until `resets_at`; switch to usage-based billing | `apps/vscode/src/services/error/ClineError.ts:194-196`; `apps/vscode/src/sdk/message-translator.ts:2850-2866` |
| `ClineErrorType.QuotaExceeded` (`"quotaExceeded"`) | `code === "INFERENCE_CAP_ERROR"` | Warning | Quota cap reached; wait or raise the cap | `apps/vscode/src/services/error/ClineError.ts:275-277` |
| `ClineErrorType.Entitlement` (`"entitlement"`) | Message/detail matches the "not subscribed" detector (`the user is not subscribed to required model plan` / `no access to clinepass subscription models yet. subscribe to clinepass`) | Error | Subscribe or switch provider | `apps/vscode/src/services/error/ClineError.ts:215-219`; `sdk/packages/llms/src/providers/errors.ts:3-6,119-124` |
| `ClineErrorType.OrgClinePassRestriction` (`"orgClinePassRestriction"`) | Message equals/matches `organization accounts cannot use individual model inference subscriptions` | Error | Switch to a personal account for ClinePass | `apps/vscode/src/services/error/ClineError.ts:198-203`; `sdk/packages/llms/src/providers/errors.ts:7-8` |
| `ClineErrorType.ClinePassLimit` (`"clinePassLimit"`) | Message bounded by `you have reached your` … `clinepass limit` … `please try again later.` | Warning | Wait for reset or switch to usage-based billing | `apps/vscode/src/services/error/ClineError.ts:221-225`; `sdk/packages/llms/src/providers/errors.ts:9-11,132-138` |
| `ClineErrorType.ClineFreeModelLimit` (`"clineFreeModelLimit"`) | Message contains `free limit reached on model` (reset time mined from `try again in `) | Warning | Wait for the daily reset or pick another model | `apps/vscode/src/services/error/ClineError.ts:207-211`; `sdk/packages/llms/src/providers/errors.ts:12-13,148-162` |
| `ClineErrorType.ClineFreePromotionEnded` (`"clineFreePromotionEnded"`) | Stamped code `cline_free_promotion_ended` (host-side, when model id starts with `cline-free/` and the answer is "model not found"); classified before the status branch because the backend answers 404 | Error | The model is gone from the catalog; pick another model, retrying cannot succeed | `apps/vscode/src/services/error/ClineError.ts:45-46,49-58,239-252`; `apps/vscode/src/sdk/message-translator.ts:2736-2746` |
| `ClineErrorType.NotFound` (`"notFound"`) | HTTP 404/405/410 (`NOT_FOUND_STATUSES`) — model id or endpoint path does not exist | Error | Fix the model id / base URL; retrying the same id fails again | `apps/vscode/src/services/error/ClineError.ts:25,42,264-266` |
| `ProviderErrorClass` = `"context_window_exceeded"` / `"auth"` / `"unknown"` | The SDK-side class used for turn-level retry decisions (3 values only) | — | Drives compaction vs. re-auth vs. retry in the agent loop | `sdk/packages/shared/src/agent.ts:316`; `sdk/packages/llms/src/providers/error-classification.ts` |
| code `context_length_exceeded` | Overflow code that unambiguously marks a context-window overflow regardless of message wording | Error | Compact/trim context; never retry as-is | `sdk/packages/llms/src/providers/error-classification.ts:8` |

## C. HTTP statuses Cline *classifies* when a provider answers

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| 401, 403 | `AUTH_STATUSES` in both classifiers → `Auth` / `"auth"` | Error | Fix credentials; do not retry the same request | `apps/vscode/src/services/error/ClineError.ts:40`; `sdk/packages/llms/src/providers/error-classification.ts:44` |
| 402 | `PAYMENT_REQUIRED_STATUS` → `Balance` | Error | Top up credits | `apps/vscode/src/services/error/ClineError.ts:41` |
| 404, 405, 410 | `NOT_FOUND_STATUSES` → `NotFound` | Error | Fix model id / base URL | `apps/vscode/src/services/error/ClineError.ts:42` |
| 407 | Deliberately **not** `Auth` — "it is the proxy rejecting credentials, not the provider"; stays on the generic error row showing the real status and message | Warning | Do not send the user to sign-in; inspect the proxy credentials | `apps/vscode/src/services/error/ClineError.ts:36-39,250-268` |
| 429 | `RATE_LIMIT_STATUS`: classified `"unknown"` (i.e. explicitly *not* a context-window overflow) and is retryable; in the host classifier it only becomes `RateLimit` via the message patterns in §B | Warning | Back off (honour retry-after) and retry; do not compact | `sdk/packages/llms/src/providers/error-classification.ts:37,195-199`; `apps/vscode/src/services/error/ClineError.ts:94` |
| 400, 413, 422 | `CONTEXT_WINDOW_STATUSES` — the invalid-request family where overflow rejections arrive; only classified as overflow when a message pattern (or `context_length_exceeded`) agrees, and no rate-limit signal vetoes it | Error | Compact the context; if no overflow pattern matches, treat as a plain 4xx rejection | `sdk/packages/llms/src/providers/error-classification.ts:36,55-64,171-183` |
| 408, 409, 425, 429, 500, 502, 503, 504, 529, and any 5xx | `RETRYABLE_STATUSES` (+ the `>= 500 && <= 599` range) — transient failures worth a backoff retry; 529 is the widely used "overloaded" status | Warning | Retry with backoff | `sdk/packages/llms/src/providers/error-classification.ts:312-321,353-360` |
| Any other 4xx | The caller's own request being rejected — non-retryable | Error | Fix the request; retrying cannot help | `sdk/packages/llms/src/providers/error-classification.ts:352-356,363-365` |
| No status + message "provider returned error" | The single statusless retry special-case (OpenRouter forwards an upstream failure mid-stream as a bare string) | Warning | Retryable by exception; everything else statusless is terminal | `sdk/packages/llms/src/providers/error-classification.ts:326-330,366-369` |

## D. HTTP statuses Cline *serves* — hub server (`apps/cline-hub`)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| 403 `{"error":"unauthorized_browser"}` | Browser→desktop request failed the authorization check (bind host/port, public URL, room secret) | Error | Re-authorize the browser peer; the response is JSON on purpose | `apps/cline-hub/src/server.ts:114` |
| 400 `upgrade failed` | WebSocket upgrade on `/browser` was refused | Error | Fall back to polling or reconnect | `apps/cline-hub/src/server.ts:131` |
| 502 | `/api/marketplace/catalog` upstream fetch threw; body is `{"error": <message>}` | Warning | Retry later; the hub stays up | `apps/cline-hub/src/server.ts` (`fetchMarketplaceCatalog` branch) |
| 404 `not found` | Static asset miss (plain text) | Info | Fix the path | `apps/cline-hub/src/server/http.ts:174,188` |
| 200 | `/health` (refreshed on demand), `/version` (`{coreVersion}`), `/config.json`, static assets | Info | Health is probed on request, not cached blindly | `apps/cline-hub/src/server.ts:116-128` |

## Not established

- **Per-provider HTTP status semantics.** Cline forwards providers' own bodies
  verbatim (`reshapeErrorForWebview` passes unrecognized structured errors
  through); only the families in §B/§C are Cline's own. Checked
  `apps/vscode/src/services/error/ClineError.ts` and
  `sdk/packages/llms/src/providers/error-classification.ts` — no other status
  table exists in-tree.
- **Exit codes other than 0, 1 and 75.** Checked `apps/cli/src/index.ts`,
  `apps/cli/src/main.ts`, and the `commands/*.ts` subcommands (auth, connect,
  doctor, history, hub, mcp, schedule, update): all set 0/1 via
  `process.exitCode`. No documented numeric code besides 75
  (`apps/cli/src/connectors/common.ts:37`).
- **The VS Code extension has no process exit codes.** It is an extension host
  process; failures surface as thrown errors and webview error rows, checked in
  `apps/vscode/src` (no `process.exit` surface).