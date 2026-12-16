# Qwen Code — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Qwen Code is a Node CLI (a fork of gemini-cli). Its own statuses
are (a) **process exit codes**, (b) the **HTTP statuses it classifies as a client** of a
provider, and (c) the **error classes it maps those statuses into**. It serves no HTTP
endpoints of its own in the `qwen -p` path (`qwen serve` is a separate daemon, noted below).

## Process exit codes

`FatalError` subclasses in `packages/core/src/utils/errors.ts`. Qwen Code carries the same
41/42/44/52/53 set as gemini-cli **plus 55 for budget exhaustion** — see the divergence row.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | Normal termination | Info | Treat as success | `packages/core/src/utils/errors.ts:362-368` (`FatalError` base, callers exit with 0 on success) |
| `41` `FatalAuthenticationError` | Authentication process failed | Error | Re-authenticate; a retry with the same credential fails | `packages/core/src/utils/errors.ts:371-375`; `docs/users/support/troubleshooting.md` "Exit Codes" |
| `42` `FatalInputError` | Invalid or missing input supplied to the CLI (non-interactive mode only) | Error | Fix the invocation | `packages/core/src/utils/errors.ts:376-380`; `docs/users/support/troubleshooting.md` |
| `44` `FatalSandboxError` | Sandboxing environment error (Docker, Podman, Seatbelt, bwrap) | Error | Fix the sandbox | `packages/core/src/utils/errors.ts:381-385`; `docs/users/support/troubleshooting.md` |
| `52` `FatalConfigError` | A configuration file (`settings.json`) is invalid or contains errors | Error | Repair `settings.json` | `packages/core/src/utils/errors.ts:386-390`; `docs/users/support/troubleshooting.md` |
| `53` `FatalTurnLimitedError` | Maximum number of conversational turns for the session was reached (non-interactive only). Pre-existing counter: `--max-session-turns` / `model.maxSessionTurns` | Error | Raise the turn cap or accept the partial result | `packages/core/src/utils/errors.ts:391-395`; `docs/users/features/headless.md` "Run-level budgets" |
| `54` `FatalToolExecutionError` | A tool execution failed fatally | Error | Inspect the tool error | `packages/core/src/utils/errors.ts:396-400` |
| `55` `FatalBudgetExceededError` | A run-level budget (`--max-wall-time` / `--max-tool-calls`) was exceeded. **Divergence from gemini-cli, which uses 55 for `FatalUntrustedWorkspaceError`** — distinct on purpose so CI can branch "budget exhausted" (55) from "turn cap" (53) from SIGINT (130) | Error | Raise the budget or split the run; issue QwenLM/qwen-code#4103 is cited in the source comment | `packages/core/src/utils/errors.ts:401-411` (docstring cites `QwenLM/qwen-code#4103`); `docs/users/features/headless.md` "Run-level budgets" |
| `130` `FatalCancellationError` | SIGINT / cancellation | Error | Operator-initiated stop | `packages/core/src/utils/errors.ts:412-416` |
| Unnumbered | `Operation cancelled.` — `handleCancellationError` exits with `cancellationError.exitCode` (130) after writing the message | Error | Stop | `packages/cli/src/utils/errors.ts:271-289` |

## HTTP statuses Qwen Code classifies as a client

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` | Rate Limit — retried. In persistent retry mode (`QWEN_CODE_UNATTENDED_RETRY`) retried **indefinitely** with exponential backoff capped at 5 min per retry and a 30 s stderr heartbeat | Warning | If persistent retry is on, do not fail fast; if off, treat as a normal retryable error | `docs/users/features/headless.md` "Persistent Retry Mode"; `docs/users/configuration/settings.md` (env table, `QWEN_CODE_UNATTENDED_RETRY`) |
| `529` | **Overloaded — retried indefinitely in persistent retry mode.** 529 is the Qwen Code addition; gemini-cli has no 529 branch | Warning | Same handling as 429 | `docs/users/features/headless.md` "Persistent Retry Mode" |
| `400` / `500` / etc. | "Other errors (400, 500, etc.) still fail normally" under persistent retry | Error | Do not expect the persistent retry loop to absorb these | `docs/users/features/headless.md` "How it works" |

## Typed error classes (source-level, for matching rather than guessing)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `FatalError` (base) | Carries `exitCode`; all fatal subclasses extend it | Error | Exit with `exitCode` | `packages/core/src/utils/errors.ts:362-368` |
| `ForbiddenError` | `readonly status = 403` | Error | Branch on the status, not the text | `packages/core/src/utils/errors.ts:418-420` |
| `UnauthorizedError` | `readonly status = 401` | Error | Refresh the key | `packages/core/src/utils/errors.ts:421-423` |
| `BadRequestError` | 400-class | Error | Change the request | `packages/core/src/utils/errors.ts:425-` |
| `NetworkError` / `fetch failed` / `incomplete json segment` | Transport and stream failures; counted as retryable when `retryFetchErrors` is on (gemini-cli lineage) | Warning | Retry with backoff | `packages/core/src/utils/errors.ts` (same classifier lineage as gemini-cli `retry.ts:143-215`) |

## Not established

- `qwen serve` / ACP daemon status codes: the serve daemon is a separate package
  (`packages/serve`, published as `@qwen-code/serve`); its HTTP/JSON-RPC status table was
  not read.
- A published exit-code table including **55**: `docs/users/support/troubleshooting.md`
  "Exit Codes" lists only 41/42/44/52/53. Code 55 is established only in
  `packages/core/src/utils/errors.ts` and `docs/users/features/headless.md`, and codes
  54/130 have no published table entry.
- Whether `qwen` exits `1` for a generic failure: `general.maxAttempts`-style settings and
  the "1: General error" row published for gemini-cli were not found in the Qwen docs.