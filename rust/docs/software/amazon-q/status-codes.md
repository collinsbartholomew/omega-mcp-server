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
-0700; the public repository, every path below checkable at
https://github.com/aws/amazon-q-developer-cli/blob/15cc8f3cd18c4272925ce1c7053268eedff1ea0a/<path>):

1. **Process exit codes** of the `q` binary (`crates/chat-cli/src/main.rs` → `ExitCode`), including the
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
| HTTP `429` | `ConverseStreamErrorKind::Throttling` (`Too many requests have been sent recently, please wait and try again later`), reason code `QuotaBreachError` (kept for backwards compatibility). | Warning | Back off and retry; Q's own SDK retry config retries 3 attempts with ≤10s backoff. | `crates/chat-cli/src/api_client/mod.rs` (fn classify_error_kind (Throttling)); `crates/chat-cli/src/api_client/error.rs` (impl ReasonCode (QuotaBreachError)) |
| body contains `Input is too long.` | `ContextWindowOverflow` (`The context window has overflowed`), reason code `ContextWindowOverflow`. | Error | Compact (`/compact`) or `/clear`; Q auto-compacts unless `chat.disableAutoCompaction` is set. | `crates/chat-cli/src/api_client/mod.rs` (fn classify_error_kind (ContextWindowOverflow)); `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::ContextWindowOverflow) |
| body contains `INSUFFICIENT_MODEL_CAPACITY` (or HTTP `500` + `Encountered unexpectedly high load when processing the request, please try again.` with a model ID) | `ModelOverloadedError` (`The model you've selected is temporarily unavailable. Please use '/model' to select a different model and try again.`), reason code `ModelOverloadedError`. **Checked before 429** because both return 429. | Warning | Switch models; Q offers `ChatState::RetryModelOverload` in interactive mode. | `crates/chat-cli/src/api_client/mod.rs` (fn classify_error_kind (ModelOverloadedError, checked before 429)); `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::ModelOverloadedError) |
| body contains `MONTHLY_REQUEST_COUNT` | `MonthlyLimitReached` (`The monthly usage limit has been reached`), reason code `MonthlyLimitReached`. | Error (quota) | Subscribe/upgrade or wait for the reset; Q prints the reset date and `/subscribe`. | `crates/chat-cli/src/api_client/mod.rs` (fn classify_error_kind (MonthlyLimitReached)); `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::MonthlyLimitReached) |
| anything else | `Unknown { reason_code: sdk_error_code(...) }` — `An unknown error occurred: {reason_code}`. The reason code is the SDK service error code, or the error string when no code is present. | Error | Use the reason code and the `request_id` when filing an issue. | `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::Unknown); `api_client/error.rs::sdk_error_code` |
| no status available | `ApiClientError::status_code()` returns `Option<u16>` taken from the SDK's raw response (`res.status().as_u16()`); it is `None` for stream errors, build errors, auth errors, credential errors and `DefaultModelNotFound`. | Error | Rely on the reason code, not a status. | `crates/chat-cli/src/api_client/error.rs` (fn ApiClientError::status_code (Option<u16>)) |

## Q's own error statuses (surfaced verbatim)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `ApiClientError::DefaultModelNotFound` | `No default model found in the ListAvailableModels API response`. | Error | Set a model with `q settings chat.defaultModel MODEL` or `/model`. | `crates/chat-cli/src/api_client/error.rs` (enum ApiClientError::DefaultModelNotFound) |
| `ApiClientError::Credentials` | `failed to load credentials: {err}`. | Error | Re-login (`q login`) or fix the profile. | `crates/chat-cli/src/api_client/error.rs` (enum ApiClientError::Credentials) |
| `AuthError::NoToken` | `No token`. | Error | Login. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::NoToken) |
| `AuthError::OAuthStateMismatch` | `OAuth state mismatch. Actual: {actual} \| Expected: {expected}`. | Error | Restart the login. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::OAuthStateMismatch) |
| `AuthError::OAuthTimeout` | `Timeout waiting for authentication to complete`. | Error | Retry the login. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::OAuthTimeout) |
| `AuthError::OAuthMissingCode` | `No code received on redirect`. | Error | Retry; check the browser/redirect. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::OAuthMissingCode) |
| `AuthError::OAuthCustomError` | `OAuth error: {0}`. | Error | Read the provider's message. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::OAuthCustomError) |
| `ChatError::CompactHistoryFailure` | `Your conversation is too large to continue.` + `• Run /compact …` / `• Run /usage …` / `• Run /clear …`, telemetry reason `Unable to compact the conversation history` | Error | Manual intervention required — not retried by Q. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (compaction-failure path)) |
| `ChatError::Interrupted` | `Tool use was interrupted` (and, with tool uses in flight, `The user interrupted the tool execution.` plus `Tool uses were interrupted, waiting for the next user prompt`). | Info/Error | Nothing. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (interrupt handling)) |
| context overflow (auto-compaction off) | `The conversation history has overflowed.` + `• Run /compact to compact your conversation` | Error | `/compact` or turn auto-compaction back on. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (overflow, auto-compaction off)) |
| context overflow (auto-compaction on) | `The context window has overflowed, summarizing the history...` and Q switches to `ChatState::CompactHistory`. | Info | Wait. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (auto-compaction → `ChatState::CompactHistory`)) |
| throttling (chat) | `⚠️  Amazon Q rate limit reached:` + `    Request quota exceeded. Please wait a moment and try again.` (`RATE_LIMIT_PREFIX`) | Warning | Retry. | `crates/chat-cli/src/constants.rs` (const error_messages::RATE_LIMIT_PREFIX) |
| model overload (interactive) | `The model you've selected is temporarily unavailable. Please select a different model.` (+ `Model unavailable (Request ID: {id})` in the transcript) | Warning | Pick another model. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (model overload, interactive)) |
| model overload (non-interactive) | `Amazon Q is having trouble responding right now:` + `    The model you've selected is temporarily unavailable. Please relaunch with '--model <model_id>' to use a different model.` (+ `Request ID: {id}`) — and the process exits FAILURE. | Error | Relaunch with `--model`. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (model overload, non-interactive; exits FAILURE)) |
| monthly limit | `Monthly request limit reached` + `The limits reset on {MM}/01.` and either the two-option text (`You've used all your free requests for this month. You have two options: 1. Upgrade to a paid subscription … 2. Wait until next month when your limit automatically resets.`) or the brief variant. `Unable to verify subscription status: {err}` is printed first if that lookup fails. | Error (quota) | `/subscribe` or wait. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (monthly-limit message)); `crates/chat-cli/src/constants.rs` (ui_text::limit_reached_text) |
| everything else | `Amazon Q is having trouble responding right now` (`TROUBLE_RESPONDING`) as the context line, with ANSI/non-ASCII stripped from `{context}: {report:?}`. In non-verbose mode the report is the one-line error; with `--verbose` it is the debug chain. | Error | Read stderr; `-v` for details. | `crates/chat-cli/src/constants.rs` (const error_messages::TROUBLE_RESPONDING); `crates/chat-cli/src/main.rs` (fn main (`error: {err}` line)) |

## MCP-related statuses/timeouts (documented + source)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| MCP init wait (interactive) | `mcp.initTimeout` default **5000 ms** — the time Q waits for MCP servers before letting you interact. | Info | `q settings mcp.initTimeout <ms>`. | `crates/chat-cli/src/cli/chat/tool_manager.rs` (impl ToolManager::load_tools (init timeouts)); rust/configs/fixtures/amazon-q/aws-docs-qdev-mcp.txt |
| MCP init wait (non-interactive) | `mcp.noInteractiveTimeout` default **30000 ms**. | Info | Same setting family. | `crates/chat-cli/src/cli/chat/tool_manager.rs` (impl ToolManager::load_tools (non-interactive timeout)) |
| MCP per-request timeout | `timeout` per server in the agent config, default **120000 ms** (2 minutes). | Info | Set per server. | `docs/agent-format.md:114` |
| hook timeout | `timeout_ms: 5000` defaults on hook definitions. | Info | Per-hook override. | `crates/chat-cli/src/cli/chat/cli/hooks.rs` (impl HookExecutor (parallel execution, 5000 ms default)) |
| API timeouts | `api.timeout` default **300000 ms** (5 min); used for read, operation, per-attempt and connect timeouts. | Info | `q settings api.timeout <ms>`. | `crates/chat-cli/src/api_client/mod.rs` (const DEFAULT_TIMEOUT_DURATION) |
| retry policy | `RetryConfig::adaptive().with_max_attempts(3).with_max_backoff(10 s)`; a `DelayTrackingInterceptor` enforces the max delay. | Info | Retries are bounded at 3 attempts. | `crates/chat-cli/src/api_client/mod.rs` (fn retry_config (RetryConfig::adaptive, 3 attempts)), `crates/chat-cli/src/api_client/delay_interceptor.rs` (const MAX_DELAY), `MAX_RETRY_DELAY_DURATION = 10s` at `crates/chat-cli/src/api_client/mod.rs` (const MAX_RETRY_DELAY_DURATION) |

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