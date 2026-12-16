# Codex CLI — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

## Interpretation used for this document

Codex CLI is an *AI client*, so it has no upstream provider HTTP status code of its
own to mirror. Three families are used, and each row says which family it belongs to:

1. **`exit`** — the process exit code the `codex` CLI returns to a shell or wrapper.
2. **`err`** — the software's own error taxonomy. Codex is open source, so this is a
   real, readable enum: `codex_protocol::error::CodexErrorDetails`, the `CodexErrorInfo`
   classification emitted on the wire, and the `RetryPolicy` that each variant carries.
3. **`http`** — HTTP status codes Codex itself reads from a provider (OpenAI/ChatGPT
   backend or a configured custom provider) and turns into the above.

Repo paths are relative to a checkout of `github.com/openai/codex`, read 2026-12-13.

## `exit` — process exit codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `exit 0` | Normal completion of `codex`, `codex exec`, `codex app-server`, … | Info | — | Counted `14` `std::process::exit(0)` sites across `codex-rs/exec/src`, `codex-rs/cli/src`, `codex-rs/tui/src`. |
| `exit 1` | Any failure the CLI handles by printing to stderr and exiting: config load failure, `codex exec` with no prompt, `-c` override parse error, execpolicy rule load error, login restriction failure, git-repo trust check failure, `--output-schema` file unreadable/invalid, and — importantly — **`codex exec` whose turn produced an error event or whose output was truncated**. | Error | For `codex exec`, exit 1 is the signal that the *turn* failed, not just that the command line was wrong: `if error_seen || event_processor.output().truncated() { std::process::exit(1); }`. An interrupt that cut off a completed turn also suppresses success reporting. | `codex-rs/exec/src/lib.rs:1825-1831`; `codex-rs/exec/src/lib.rs:2920-2931`, `2944-2961`, `1130-1133`, `412-415`, `727-733`, `741-746`, `1128-1131`, `2825-2831`, `2836-2844`, `2925-2930`, `2950-2962`. |
| `exit 128+N` (Unix only) | A child process was killed by a signal; the shell-style code is reported. On Windows there is no signal path and the fallback is `1`. | Info | Same as `$?`-style shell semantics. | `codex-rs/cli/src/exit_status.rs:1-23`: `std::process::exit(128 + signal)` on Unix, `std::process::exit(1)` otherwise, `handle_exit_status`. |

## `err` — Codex's own error taxonomy

`CodexErrorDetails` is the semantic category; `CodexErr::to_error_event()` turns it into
the `ErrorEvent { message, codex_error_info }` the TUI and the app-server emit. Every
variant's `#[error("…")]` string below is verbatim from
`codex-rs/protocol/src/error.rs`.

### Fatal — never retry (`RetryPolicy::Never`)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `turn_aborted` | `turn aborted. Something went wrong? Hit /feedback to report the issue.` — the unit shape a cancelled turn converts to. | Error | Do not retry; the turn was aborted. | `codex-rs/protocol/src/error.rs:145-146` (`TurnAborted`); `impl From<CancelErr> for CodexErrorDetails → TurnAborted` at `error.rs:401-405`. |
| `session_budget_exceeded` | `budget reached` | Error | Stop; the session's budget is spent. | `error.rs:148`. |
| `context_window_exceeded` | `Codex ran out of room in the model's context window. Start a new thread or clear earlier history before retrying.` (the comment notes "The iOS input-limit classifier matches this message's ASCII prefix") | Error | Start a new thread or clear history; retrying the same context cannot work. | `error.rs:157-161`. |
| `usage_limit_reached` | `UsageLimitReachedError` (carries `plan_type`, `resets_at`, `limit_window_minutes`, `rate_limits`, `promo_message`, `rate_limit_reached_type`) | Error | Wait for `resets_at` / change plan. Also a *terminal sampling outcome* — a new generation cannot repair it. | `error.rs:263`; `codex-rs/core/src/responses_retry.rs:70-80` `is_terminal_sampling_outcome`. |
| `quota_exceeded` | `Quota exceeded. Check your plan and billing details.` | Error | Fix billing. | `error.rs:255-256`. |
| `api_spend_limit_exceeded` | `Your API {key|project|organization} has reached its spend limit.` — the word is chosen by `SpendLimitScope`. | Error | Fix billing for that scope. Terminal sampling outcome. | `error.rs:258-263`; `responses_retry.rs:70-80`. |
| `usage_not_included` | `To use Codex with your ChatGPT plan, upgrade to Plus: https://chatgpt.com/explore/plus.` | Error | Upgrade the plan. | `error.rs:267-268`. |
| `gateway_spend_limit_exceeded` | `{message}` plus an optional `RateLimitSnapshot` | Error | Fix the gateway spend limit. Terminal sampling outcome. | `error.rs:265-266`; `responses_retry.rs:70-80`. |
| `invalid_request` | `{0}` — an invalid request. | Error | Fix the request; never retried. | `error.rs:203-204`. |
| `invalid_audio_input` | `{message}` plus `kind` ∈ `Recording`, `RecordingTooLong`, `CombinedTooLarge`, `UnknownSizeLimit`. | Error | Re-record/shrink the audio. | `error.rs:206-210`; `AudioInputErrorKind` at `error.rs:82-98`. |
| `invalid_prompt` | `{message}` | Error | Fix the prompt. | `error.rs:216-217`. |
| `content_policy_violation` | `{message}` plus an optional upstream `StatusCode` | Error | Do not retry; change the input. | `error.rs:218-222`. |
| `inference_hook_denied` | `{message}` — "The workspace's inference hook explicitly denied this request." | Error | The workspace denied it; retrying cannot help. Terminal sampling outcome. | `error.rs:213-214`; `responses_retry.rs:70-80`. |
| `model_not_found` | `{message}` plus optional `StatusCode` | Error | Change the model. Not retried. | `error.rs:211-212`. |
| `flex_unavailable` | `Flex capacity unavailable.` — `http_status_code_value()` reports **429** for this variant even when no HTTP status was read. | Error | Try a different model/route. | `error.rs:245-246`; `error.rs:706-708`. |
| `tool_collision` | `duplicate tool: {0}` — "Multiple registered tools share the same effective name." | Error | Remove the duplicate tool. | `error.rs:223-224`. |
| `invalid_image_request` | `Image poisoning` | Error | Fix the image input. | `error.rs:225`. |
| `thread_not_found` | `no thread with id: {0}` | Error | Use an existing thread ID; not retried. | `error.rs:162-163`. |
| `agent_limit_reached` | `agent thread limit reached` with `{max_threads}` | Error | Stop spawning subagents. | `error.rs:164-165`. |
| `session_configured_not_first_event` | `session configured event was not the first event in the stream` | Error | Protocol violation; not retried. | `error.rs:166`. |
| `refresh_token_failed` | `RefreshTokenFailedError` | Error | Re-login. | `error.rs:286-287`. |
| `gateway_login_required` | `{0}` — "Gateway credentials require user action before requests can resume." | Error | Complete the login. | `error.rs:288-289`. |
| `unsupported_operation` | `unsupported operation: {0}` | Error | — | `error.rs:285`. |
| `linux_sandbox_executable_not_provided` | `codex-linux-sandbox was required but not provided` | Error | Provide the sandbox helper. | `error.rs:282-283`. |
| `sandbox` | `sandbox error: {0}` (`SandboxErr`) | Error | — | `error.rs:280-281`; `SandboxErr` variants (incl. `seccomp backend error`, `command timed out`, `command was killed by a signal`, `Landlock was not able to fully enforce all sandbox rules`) at `error.rs:40-77`. |
| runtime auth denial | `is_runtime_auth_denial(status, body, identity_error_code)` — only for **401/403**, and only for the identity codes `runtime_assertion_invalid`, `runtime_instance_paused`, `runtime_instance_revoked`, `invalid_agent_instance_assertion`, or a body `error.code` with one of those values. Everything else on 401/403 keeps its existing path. | Error | Not repairable by retrying *or* by refreshing the original credential. | `codex-rs/protocol/src/error.rs:777-806`; the override at `error.rs:532-538` (`RetryPolicy::Never`). |
| landlock errors | `LandlockRuleset` / `LandlockPathFd` (Linux only) | Error | — | `error.rs:294-299`; policy at `error.rs:596-598`. |

### Server-directed retry (`RetryPolicy::ServerDirected`) — wait exactly as told

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `server_overloaded` | `Selected model is at capacity. Please try a different model.` | Warning | Sleep for the server-advised delay, up to the retry budget. There is no local fallback delay for this class. | `error.rs:240-241`; policy at `error.rs:578-580` (`ServerDirected` → `self.server_retry_delay()`, `None` if the server gave none). |
| `policy_capacity_unavailable` | `Policy-restricted capacity is unavailable. Please try again later.` — "follows the same retry advice as ordinary overloads" | Warning | Same as above. | `error.rs:243-244`; policy at `error.rs:578-580`. |
| `retry_limit` | `exceeded retry limit, last status: {status}{, request id: …}` | Warning | Retry budget exhausted; terminal. | `RetryLimitReachedError` at `error.rs:888-902`; policy at `error.rs:579-580`. |

### Transport fallback (`RetryPolicy::FallBackToHttp`)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `websocket_message_too_large` | `websocket request exceeds the peer's message size limit` | Warning | Re-send the same request over HTTP instead of WebSocket. `requires_http_fallback()` returns true for this. | `error.rs:154-156`; `error.rs:509-512`; policy at `error.rs:581`. |

### Local/backoff retry (`RetryPolicy::Backoff`) — exponential, jittered

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `stream` | `stream disconnected before completion: {0}` — the SSE stream broke **after** the HTTP handshake but **before** `response.completed`. The Session loop treats this as transient and retries the turn automatically. | Warning | Retry; this is the common "network hiccup" class. | `error.rs:151-156` (doc comment: "The Session loop treats this as a transient error and will automatically retry the turn"); policy at `error.rs:582-595`. |
| `content_filter` | `stream disconnected before completion: Incomplete response returned, reason: content_filter` — sampling requests get content-filter guidance injected as a conversational item before the retry decision. | Warning | Retry once with guidance; a *terminal* sampling outcome is a different variant (`ResponseIncomplete`). | `error.rs:157-161`; guidance injection at `codex-rs/core/src/responses_retry.rs:120-133`. |
| `rate_limit_exceeded` | `rate limit exceeded: {0}` | Warning | Respect `Retry-After`; see the `http` rows below. | `error.rs:163-164`; policy at `error.rs:582-595`. |
| `timeout` | `timeout waiting for child process to exit` — returned by `run_command_stream` when the child did not exit (doc says 10s). | Warning | Retry or kill the child. | `error.rs:167-168`. |
| `request_timeout` | `request timed out` | Warning | Retry with backoff. | `error.rs:169-170`. |
| `spawn` | `spawn failed: child stdout/stderr not captured` | Warning | Retry; possibly a resource problem. | `error.rs:171-172`. |
| `unexpected_status` | `UnexpectedResponseError` — see the display format in `messages.md` | Warning | Retryable with backoff unless it is a runtime auth denial. | `error.rs:199-201`; policy at `error.rs:583`; the auth-denial override at `error.rs:532-538`. |
| `response_stream_failed` | `Error while reading the server response: {source}{, request id: …}` | Warning | Retry with backoff. | `ResponseStreamFailed` at `error.rs:736-748`; policy at `error.rs:586`. |
| `connection_failed` | `Connection failed: {source}` | Warning | Retry with backoff — and note the special unbounded-connection-retry path below. | `ConnectionFailedError` at `error.rs:723-731`; policy at `error.rs:587`. |
| `internal_server_error` | `We're currently experiencing high demand, which may cause temporary errors.` | Warning | Backoff-retry. | `error.rs:269-270`. |
| `internal_agent_died` | `internal error; agent loop died unexpectedly` | Warning | Backoff-retry. | `error.rs:273-274`. |
| `io`, `json`, `tokio_join` | `{transparent}` — pass through the underlying `io::Error` / `serde_json::Error` / `JoinError`. | Warning | Backoff-retry. | `error.rs:292-299`; policy at `error.rs:588-594`. |
| `response_incomplete` | `Incomplete response returned, reason: {reason}` (carries `partial_output`, `response_id`, `token_usage`) — **`RetryPolicy::Never`**. Doc: "A new generation cannot repair a terminal provider response or settle the previous attempt's bill." | Error | Do not retry; the previous attempt's bill must still be settled. | `error.rs:118-129`; policy at `error.rs:558`; `is_terminal_sampling_outcome` at `responses_retry.rs:70-80`. |
| `usage_accounting_failed` | `{0}` — "The provider attempt ended. Retrying inference cannot settle its bill." | Error | Do not retry. | `error.rs:290-291`; `responses_retry.rs:70-80`. |
| `websocket_message_too_large` | (see above) | Warning | Fall back to HTTP. | `error.rs:581`. |

### Fatal-with-message variants (also `Never`)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `workspace_access_denied` | `{0}` (`UnexpectedResponseError`) — "The account cannot use Codex in the selected workspace." | Error | — | `error.rs:185-187`. |
| `access_program_not_enabled` | `{0}` (`ProviderRejection`) — "The provider denied the access program required for this request." | Error | — | `error.rs:188-190`. |
| `cyber_policy` / `bio_policy` | `{message}` | Error | — | `error.rs:246-250`. |
| `misalignment_policy_violation` | `{message}` with optional `MisalignmentErrorDetails` | Error | — | `error.rs:251-254`. |
| `fatal` | `Fatal error: {0}` | Error | — | `error.rs:282`. |
| `turn_aborted` / `interrupted` | `interrupted (Ctrl-C). Something went wrong? Hit /feedback to report the issue.` — "Session uses this to surface a polite FunctionCallOutput back to the model instead of crashing the CLI." | Info (not a failure) | Treat as a user interrupt. | `error.rs:173-174`; policy `Never` at `error.rs:534`. |

## `err` — the wire-level classification (`CodexErrorInfo`)

This enum is what a *client of the app-server* receives on an `ErrorEvent`. It carries
`http_status_code: Option<u16>` on four variants and is deliberately coarser than
`CodexErrorDetails`.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `context_window_exceeded` | Ran out of context room. | Error | New thread / clear history. | `codex-rs/protocol/src/protocol.rs:2093`. |
| `session_budget_exceeded` | Session budget spent. | Error | Stop. | `protocol.rs:2094`. |
| `usage_limit_exceeded` | `UsageLimitReached`, `QuotaExceeded` and `UsageNotIncluded` all collapse into this one category. | Error | Wait / change plan. | `protocol.rs:2095,2144-2146` `is_usage_limit()`. |
| `api_key_spend_limit_exceeded` / `project_spend_limit_exceeded` / `organization_spend_limit_exceeded` | Spend limit, split by scope. | Error | Fix billing for that scope. | `protocol.rs:2096-2098`; mapping at `error.rs:631-639`. |
| `gateway_spend_limit_exceeded` | Gateway spend limit. | Error | Fix the gateway budget. | `protocol.rs:2099`. |
| `rate_limit_exceeded` | Rate limit. | Error | Respect the deadline. | `protocol.rs:2100`. |
| `flex_unavailable` | Flex capacity unavailable. | Error | Different model. | `protocol.rs:2101`. |
| `server_overloaded` | Capacity. | Error | Different model / retry. | `protocol.rs:2102`. |
| `policy_capacity_unavailable` | Capacity on a route restricted by server policy. | Error | Retry later. | `protocol.rs:2104-2105`. |
| `inference_hook_denied` | The workspace's inference hook denied the request. | Error | Fix the hook. | `protocol.rs:2106-2107`. |
| `cyber_policy` / `bio_policy` / `misalignment_policy_violation` / `too_many_denials` | Policy refusals. | Error | Change the request. | `protocol.rs:2108-2111`. |
| `http_connection_failed { http_status_code }` | `ConnectionFailed`, `WorkspaceAccessDenied`, `AccessProgramNotEnabled` and `UnexpectedStatus` all collapse here. | Error | Carry `http_status_code` through. | `protocol.rs:2112-2114`; mapping at `error.rs:664-668`. |
| `response_stream_connection_failed { http_status_code }` | The SSE stream could not be connected. | Error | — | `protocol.rs:2115-2118`. |
| `internal_server_error` | `InternalServerError`. | Error | Retry. | `protocol.rs:2119`. |
| `unauthorized` | `Unauthorized` → mapped from `CodexErrorDetails::Unauthorized`. | Error | Re-auth. | `protocol.rs:2120`; mapping at `error.rs:669`. |
| `bad_request` | `BadRequest`. | Error | Fix the request. | `protocol.rs:2121`; mapping at `error.rs:670`. |
| `invalid_prompt` | `InvalidPrompt` **and** `ContentPolicyViolation` both map here. | Error | Change the prompt. | `protocol.rs:2122`; mapping at `error.rs:655-657`. |
| `sandbox_error` | Sandbox failure. | Error | — | `protocol.rs:2123`. |
| `response_stream_disconnected { http_status_code }` | "The response SSE stream disconnected in the middle of a turn before completion." | Error | Retry. | `protocol.rs:2124-2127`. |
| `response_too_many_failed_attempts { http_status_code }` | Retry budget exhausted for responses. | Error | Stop. | `protocol.rs:2128-2131`. |
| `active_turn_not_steerable { turn_kind }` | `turn/start` or `turn/steer` submitted while the active turn cannot accept same-turn steering (e.g. `/review`, manual `/compact`). | Error | Wait for the turn to finish. | `protocol.rs:2132-2136`. |
| `thread_rollback_failed` | "Retained to deserialize errors recorded in legacy rollouts." — the only variant (with `ActiveTurnNotSteerable`) that does **not** mark the turn failed on replay. | Warning | — | `protocol.rs:2137-2138`; `affects_turn_status()` at `protocol.rs:2154-2187`. |
| `other` | Anything else. | Error | — | `protocol.rs:2139`. |
| `model_not_found` | `ModelNotFound`. | Error | Change the model. | `protocol.rs:2103,2155`. |

## `http` — HTTP statuses Codex reads from a provider

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| any non-2xx | `TransportClient::execute` / `stream` return `TransportError::Http { status, url, headers, body, retry_after }` on *every* non-success status, for both buffered and streaming calls. | Warning | The status is preserved verbatim in the error; classification happens later in `CodexErr`. | `codex-rs/http-client/src/transport.rs:206-232` (`execute`) and `transport.rs:239-281` (`stream`). |
| `Retry-After` header (any non-2xx) | Captured once at receipt into `RetryAfter` — accepts both **non-negative delay seconds** and an **HTTP date** (parsed with `httpdate`). Wall time is sampled first "so a scheduling pause cannot shorten the server's deadline"; `remaining_delay()` saturates to zero rather than going negative. | Info | Use `retry_after.deadline()` to sleep, not the display value. Captured advice is never restarted by passing the error between callers. | `codex-rs/http-client/src/retry_after.rs:1-55`; module doc: "Server retry advice captured once so passing an error between callers does not restart it." |
| `429 Too Many Requests` | The only status that (a) drives a `RetryLimitReachedError` into the rate-limit message branch and (b) can make `CodexErrorDetails::FlexUnavailable` report 429 with no HTTP read at all. | Warning | Rate limit. Sleep until the advised deadline; see the `. Try again at {retry_at}.` message. | `codex-rs/core/src/responses_retry.rs:47`, `:254`; `codex-rs/protocol/src/error.rs:706-708`. |
| `401 Unauthorized` | Either a runtime auth denial (terminal, see above) or an ordinary credential error that keeps its existing recovery path (refresh + retry). | Error | Distinguish via `is_runtime_auth_denial` — the four identity codes and their body `error.code` equivalents are the terminal ones. | `codex-rs/protocol/src/error.rs:777-806`; the retry-after-unauthorized flow in `codex-rs/core/src/client.rs:3507-3567`, `:2015-2065`. |
| `403 Forbidden` | Same branch as 401 for the runtime-denial test. | Error | As above. | `error.rs:782`. |
| other (4xx/5xx) | Rendered as `unexpected status {status}: {body}` unless the provider supplied a structured `error.message`, and `Backoff` retry policy applies. | Warning | The provider's own message is preferred over the raw body (see `messages.md`). | `codex-rs/protocol/src/error.rs:840-864`; policy at `error.rs:583`. |

## Not established

- **A documented CLI exit-code reference.** The `docs/` tree in this clone redirects
  almost every user-facing topic (config, non-interactive mode, exec, sandbox,
  slash commands, authentication) to `https://developers.openai.com/codex/...`; nothing
  in the checked-out markdown enumerates exit codes. Every `exit` row above is derived
  from source, not from a published table.
- **`codex exec`'s exit code when the app-server itself fails.** The many `exit(1)`
  sites are individually citable, but I did not exhaustively verify that no path exits
  with a code other than 0 or 1.
- **The full set of provider statuses that map to each `CodexErrorInfo` variant.** The
  mapping is `to_codex_protocol_error()` (`error.rs:627-686`), which I read; but where
  a specific upstream status (e.g. 404 vs 400 for `ModelNotFound`) is *classified* lives
  in `codex-rs/codex-client` / `codex-rs/core` provider code that I did not check out,
  so the status→variant table is only partially established.
- **Rate-limit headers Codex consumes** other than `Retry-After`. `RateLimitSnapshot`
  exists as a type, but I did not trace which response header or body field populates it.