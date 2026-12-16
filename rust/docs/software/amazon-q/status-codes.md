# Amazon Q — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** the Amazon Q Developer **CLI is open source (Apache-2.0 /
MIT; repo `aws/amazon-q-developer-cli`, public docs under `docs/`, generated API
clients under `crates/`), so this table is its own statuses read from the
source at commit `15cc8f3cd18c4272925ce1c7053268eedff1ea0a` (2026-04-23 14:17:15
-0700, cloned 2026-12-14 to `~/research/amazonq-cli.git`):

1. **Process exit codes** of the `q` binary (`main.rs` → `ExitCode`), including the
   clap-derived usage codes and the two explicit `exit(1)` paths.
2. **The HTTP statuses and reason codes Q receives and classifies** — Q is an
   account-gated *client* of the Amazon Q Developer service (CodeWhisperer /
   QDeveloper streaming APIs), and its own classifier
   (`crates/chat-cli/src/api_client/mod.rs::classify_error_kind`) decides what each
   status/body means. Those classifications are the statuses that matter for routing.
3. **Q's own error enums** (`ApiClientError`, `ConverseStreamError`,
   `ConverseStreamErrorKind`, `AuthError`) — the statuses it surfaces to the user.

The IDE/chat-app surfaces are separate closed products; only what the CLI source and
the AWS docs state is recorded. Paths below are relative to the repo root.

## Process exit codes (`q` CLI)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | `ExitCode::SUCCESS` — every successful subcommand (`q chat`, `q settings …`, `q mcp …`, `q issue`, `q diagnostics`, …) returns `Ok(ExitCode::SUCCESS)`. | Info | — | `crates/chat-cli/src/cli/{mod,chat/mod,settings,mcp,user,issue,diagnostics}.rs` (`Ok(ExitCode::SUCCESS)` at 30+ sites) |
| `1` | `ExitCode::FAILURE` — `main()` catches any `Err` from `parsed.execute()`, prints `error: {err}` to stderr (`{err:?}` when `--verbose` or the log level is above INFO), and returns FAILURE. This is the generic failure code for auth errors, network errors, and unclassified API errors. | Error | Read stderr; re-run with `-v` for the debug chain. | `crates/chat-cli/src/main.rs:38-53` |
| `0` / `2` (clap) | Argument parsing: `cli::Cli::try_parse()`; on error Q prints clap's message and returns `ExitCode::from(err.exit_code().try_into().unwrap_or(2))`. clap uses `2` for usage errors and `0` for `--help`/`--version`, so both are possible. | Info for help; Error for bad args | Fix the command line. | `crates/chat-cli/src/main.rs:29-37` |
| `1` | Ctrl-C during the browser (`PKCE`) login flow: `Ok(_) = ctrl_c_stream => exit(1)`, after telemetry `send_auth_failed(..., "PKCE", "NewLogin", None)`. | Error (interrupted) | Retry login. | `crates/chat-cli/src/cli/user.rs:155-158` |
| `1` | Ctrl-C during the device-code flow poll loop: `exit(1)` on `ctrl_c_stream`. | Error (interrupted) | Retry login. | `crates/chat-cli/src/cli/user.rs:316-319` |
| `1` | Ctrl-C during `q diagnostics` while the spinner is shown: the `ctrlc` handler shows the cursor and `std::process::exit(1)`. | Error (interrupted) | Retry. | `crates/chat-cli/src/cli/diagnostics.rs:47-50` |

## Q's classification of the API responses it receives

`classify_error_kind` (`crates/chat-cli/src/api_client/mod.rs:524-570`) maps an HTTP
status + response body to one of five kinds. The reason codes are emitted to
telemetry (`ReasonCode` impls at `crates/chat-cli/src/api_client/error.rs:161-183`):

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| HTTP `429` | `ConverseStreamErrorKind::Throttling` (`Too many requests have been sent recently, please wait and try again later`), reason code `QuotaBreachError` (kept for backwards compatibility). | Warning | Back off and retry; Q's own SDK retry config retries 3 attempts with ≤10s backoff. | `api_client/mod.rs:529-532, 555-557`; `error.rs:163-166` |
| body contains `Input is too long.` | `ContextWindowOverflow` (`The context window has overflowed`), reason code `ContextWindowOverflow`. | Error | Compact (`/compact`) or `/clear`; Q auto-compacts unless `chat.disableAutoCompaction` is set. | `api_client/mod.rs:530, 542-544`; `error.rs:195-196` |
| body contains `INSUFFICIENT_MODEL_CAPACITY` (or HTTP `500` + `Encountered unexpectedly high load when processing the request, please try again.` with a model ID) | `ModelOverloadedError` (`The model you've selected is temporarily unavailable. Please use '/model' to select a different model and try again.`), reason code `ModelOverloadedError`. **Checked before 429** because both return 429. | Warning | Switch models; Q offers `ChatState::RetryModelOverload` in interactive mode. | `api_client/mod.rs:534-540, 547-550`; `error.rs:197-200` |
| body contains `MONTHLY_REQUEST_COUNT` | `MonthlyLimitReached` (`The monthly usage limit has been reached`), reason code `MonthlyLimitReached`. | Error (quota) | Subscribe/upgrade or wait for the reset; Q prints the reset date and `/subscribe`. | `api_client/mod.rs:541, 558-561`; `error.rs:188-189` |
| anything else | `Unknown { reason_code: sdk_error_code(...) }` — `An unknown error occurred: {reason_code}`. The reason code is the SDK service error code, or the error string when no code is present. | Error | Use the reason code and the `request_id` when filing an issue. | `error.rs:201-202, 215-219, 561-568`; `api_client/error.rs::sdk_error_code` |
| no status available | `ApiClientError::status_code()` returns `Option<u16>` taken from the SDK's raw response (`res.status().as_u16()`); it is `None` for stream errors, build errors, auth errors, credential errors and `DefaultModelNotFound`. | Error | Rely on the reason code, not a status. | `api_client/error.rs:82-105, 221-223` |

## Q's own error statuses (surfaced verbatim)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `ApiClientError::DefaultModelNotFound` | `No default model found in the ListAvailableModels API response`. | Error | Set a model with `q settings chat.defaultModel MODEL` or `/model`. | `api_client/error.rs:73-74` |
| `ApiClientError::Credentials` | `failed to load credentials: {err}`. | Error | Re-login (`q login`) or fix the profile. | `api_client/error.rs:69-70` |
| `AuthError::NoToken` | `No token`. | Error | Login. | `auth/mod.rs:39-40` |
| `AuthError::OAuthStateMismatch` | `OAuth state mismatch. Actual: {actual} \| Expected: {expected}`. | Error | Restart the login. | `auth/mod.rs:41-42` |
| `AuthError::OAuthTimeout` | `Timeout waiting for authentication to complete`. | Error | Retry the login. | `auth/mod.rs:43-44` |
| `AuthError::OAuthMissingCode` | `No code received on redirect`. | Error | Retry; check the browser/redirect. | `auth/mod.rs:45-46` |
| `AuthError::OAuthCustomError` | `OAuth error: {0}`. | Error | Read the provider's message. | `auth/mod.rs:47-48` |
| `ChatError::CompactHistoryFailure` | `Your conversation is too large to continue.` + `• Run /compact …` / `• Run /usage …` / `• Run /clear …`, telemetry reason `Unable to compact the conversation history` | Error | Manual intervention required — not retried by Q. | `cli/chat/mod.rs:964-982` |
| `ChatError::Interrupted` | `Tool use was interrupted` (and, with tool uses in flight, `The user interrupted the tool execution.` plus `Tool uses were interrupted, waiting for the next user prompt`). | Info/Error | Nothing. | `cli/chat/mod.rs:940-967` |
| context overflow (auto-compaction off) | `The conversation history has overflowed.` + `• Run /compact to compact your conversation` | Error | `/compact` or turn auto-compaction back on. | `cli/chat/mod.rs:996-1006` |
| context overflow (auto-compaction on) | `The context window has overflowed, summarizing the history...` and Q switches to `ChatState::CompactHistory`. | Info | Wait. | `cli/chat/mod.rs:1007-1030` |
| throttling (chat) | `⚠️  Amazon Q rate limit reached:` + `    Request quota exceeded. Please wait a moment and try again.` (`RATE_LIMIT_PREFIX`) | Warning | Retry. | `constants.rs:17, 1033-1046` |
| model overload (interactive) | `The model you've selected is temporarily unavailable. Please select a different model.` (+ `Model unavailable (Request ID: {id})` in the transcript) | Warning | Pick another model. | `cli/chat/mod.rs:1048-1072` |
| model overload (non-interactive) | `Amazon Q is having trouble responding right now:` + `    The model you've selected is temporarily unavailable. Please relaunch with '--model <model_id>' to use a different model.` (+ `Request ID: {id}`) — and the process exits FAILURE. | Error | Relaunch with `--model`. | `cli/chat/mod.rs:1074-1092` |
| monthly limit | `Monthly request limit reached` + `The limits reset on {MM}/01.` and either the two-option text (`You've used all your free requests for this month. You have two options: 1. Upgrade to a paid subscription … 2. Wait until next month when your limit automatically resets.`) or the brief variant. `Unable to verify subscription status: {err}` is printed first if that lookup fails. | Error (quota) | `/subscribe` or wait. | `cli/chat/mod.rs:1093-1132`; `constants.rs:50-60` |
| everything else | `Amazon Q is having trouble responding right now` (`TROUBLE_RESPONDING`) as the context line, with ANSI/non-ASCII stripped from `{context}: {report:?}`. In non-verbose mode the report is the one-line error; with `--verbose` it is the debug chain. | Error | Read stderr; `-v` for details. | `constants.rs:14, 1148-1170`; `main.rs:45-51` |

## MCP-related statuses/timeouts (documented + source)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| MCP init wait (interactive) | `mcp.initTimeout` default **5000 ms** — the time Q waits for MCP servers before letting you interact. | Info | `q settings mcp.initTimeout <ms>`. | `cli/chat/tool_manager.rs:774-779`; AWS docs qdev-mcp.md |
| MCP init wait (non-interactive) | `mcp.noInteractiveTimeout` default **30000 ms**. | Info | Same setting family. | `tool_manager.rs:782-787` |
| MCP per-request timeout | `timeout` per server in the agent config, default **120000 ms** (2 minutes). | Info | Set per server. | `docs/agent-format.md:114` |
| hook timeout | `timeout_ms: 5000` defaults on hook definitions. | Info | Per-hook override. | `cli/chat/cli/hooks.rs:453-507` |
| API timeouts | `api.timeout` default **300000 ms** (5 min); used for read, operation, per-attempt and connect timeouts. | Info | `q settings api.timeout <ms>`. | `api_client/mod.rs:79, 568-581` |
| retry policy | `RetryConfig::adaptive().with_max_attempts(3).with_max_backoff(10 s)`; a `DelayTrackingInterceptor` enforces the max delay. | Info | Retries are bounded at 3 attempts. | `api_client/mod.rs:583-587`, `delay_interceptor.rs:21, 67-73`, `MAX_RETRY_DELAY_DURATION = 10s` at `api_client/mod.rs:81` |

## Not established

- Amazon Q publishes no status table for the **IDE extensions** (VS Code, JetBrains,
  Visual Studio, Eclipse) — only the CLI is open source, and the AWS docs for the IDE
  surfaces describe no error catalogue.
- The **exact** HTTP status codes the Q Developer service returns for each error class are
  only partly observable in the source: `429` for throttling and model-overload,
  `500` + a specific body for the legacy load message, and the body-string markers above.
  Everything else arrives as an SDK error code, not a documented status list.
- The IDE-plugin and chat-app MCP statuses (`Authorization required` style states) are not
  published; only the CLI's `/mcp` and `/tools` views exist in source.
- No live run of `q` was performed from this host (no AWS Builder ID), so nothing above is
  an observation; the AWS doc pages used are dated 2026-12-12 (Last-Modified) and the repo
  commit is dated 2026-04-23.

Cite the source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.