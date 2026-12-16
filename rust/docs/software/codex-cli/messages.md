# Codex CLI — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Every string below is copied from the Rust source (format verbs shown as `{0}`,
`{status}`, `{err}`, …). Repo paths are relative to a checkout of
`github.com/openai/codex`, read 2026-12-13.

## `ErrorEvent` — the wire shape a consumer must recognise

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| any error | `ErrorEvent { message: String, codex_error_info: Option<CodexErrorInfo>, misalignment: Option<MisalignmentErrorDetails> }` | `message` is `err.to_string()` with an optional `{prefix}: {error_message}` prefix; `codex_error_info` is the classification from `status-codes.md`. | Match on `codex_error_info` first, and only treat `message` as human-readable text. | `codex-rs/protocol/src/error.rs:688-704` `to_error_event`; the rate-limit message rewrite at `codex-rs/core/src/responses_retry.rs:43-65` `terminal_error_event`. |
| 429 (rate limit) | `{original message}. Try again at {retry_at}.` where `retry_at` is formatted `%Y-%m-%d %H:%M:%S UTC`, **or** `{original message}. Try again later. If this keeps happening, check your provider's rate limits.` | The retry limit was hit on a 429 and the server gave a usable deadline (the first form) or did not (the second). The first form is computed from the *original* server deadline, not display time, because "This message is replayed on resume". | Sleep until the printed UTC timestamp rather than immediately retrying. | `codex-rs/core/src/responses_retry.rs:45-65`. |
| stream reconnect | `Reconnecting... {retry_count}/{max_retries}` | A stream retry is in flight. | Informational; the turn continues. Suppressed on the first WebSocket retry unless the wait is long (`>= 10s`) — "Keep quick reconnects quiet." | `codex-rs/core/src/responses_retry.rs:227-246`; `LONG_RETRY_WAIT = 10s` at `responses_retry.rs:31`. |
| stream reconnect (overloaded) | `Reconnecting... {retry_count}/{max_retries}` delivered as a `StreamErrorEvent` with `codex_error_info` and `additional_details = err.to_string()` | "The normal disconnect notice retains HTTP 429, but loses typed overloads" — so overloads get the richer event. | Same. | `codex-rs/core/src/responses_retry.rs:207-225`. |
| websocket→http fallback | `Falling back from WebSockets to HTTPS transport. {err:#}` (a `WarningEvent`) | The request exceeded the peer's WebSocket message-size limit and the session switched transport; the retry counter resets to 0. | Expect a fresh retry budget after the switch. | `codex-rs/core/src/responses_retry.rs:189-201`; `err.requires_http_fallback()`. |
| connection retry | `Reconnecting... waiting for network` | The unbounded-connection-retries feature is on, the error is `ConnectionFailed`, the session is not internal, and the provider is not Bedrock. | Retries indefinitely with doubling delay capped at 60s. | `codex-rs/core/src/responses_retry.rs:143-169`; `INITIAL_CONNECTION_RETRY_DELAY = 5s`, `MAX_CONNECTION_RETRY_DELAY = 60s` at `responses_retry.rs:32-33`. |

## `CodexErrorDetails` — verbatim `#[error(...)]` strings

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `TurnAborted` | `turn aborted. Something went wrong? Hit /feedback to report the issue.` | The turn was aborted (a `CancelErr` converts to this). | Report via `/feedback`; do not retry. | `codex-rs/protocol/src/error.rs:145-146`, `:401-405`. |
| `SessionBudgetExceeded` | `budget reached` | Session budget exhausted. | Stop. | `error.rs:148-149`. |
| `Stream` | `stream disconnected before completion: {0}` | SSE broke after handshake, before `response.completed`. | Transient; the Session loop retries automatically. The `Debug` impl also appends the server retry delay. | `error.rs:151-156`, `:324-333`. |
| `WebsocketMessageTooLarge` | `websocket request exceeds the peer's message size limit` | Retry over HTTP. | Switch transport. | `error.rs:156`. |
| `ContentFilter` | `stream disconnected before completion: Incomplete response returned, reason: content_filter` | Content filter stopped the stream. | Sampling requests get `content_filter_guidance` injected before the retry decision. | `error.rs:157-161`; `responses_retry.rs:120-133`. |
| `ResponseIncomplete` | `Incomplete response returned, reason: {reason}` | A terminal provider response or a spent attempt. | Do not retry; the previous attempt's bill still has to be settled. | `error.rs:118-129`. |
| `RateLimitExceeded` | `rate limit exceeded: {0}` | Upstream rate limit inside the response stream. | Backoff; see `Retry-After` handling. | `error.rs:163-164`. |
| `ContextWindowExceeded` | `Codex ran out of room in the model's context window. Start a new thread or clear earlier history before retrying.` | Context full. Note "The iOS input-limit classifier matches this message's ASCII prefix." | New thread / clear history. | `error.rs:157-161` (comment at `:159`). |
| `ThreadNotFound` | `no thread with id: {0}` | Unknown thread. | Use an existing ID. | `error.rs:162-163`. |
| `AgentLimitReached` | `agent thread limit reached` | `{max_threads}` hit. | Stop spawning. | `error.rs:164-165`. |
| `SessionConfiguredNotFirstEvent` | `session configured event was not the first event in the stream` | Protocol violation. | Do not retry. | `error.rs:166`. |
| `Timeout` | `timeout waiting for child process to exit` | `run_command_stream` child did not exit (doc says 10s). | Retry/kill. | `error.rs:167-168`. |
| `RequestTimeout` | `request timed out` | Request timeout. | Backoff-retry. | `error.rs:169-170`. |
| `Spawn` | `spawn failed: child stdout/stderr not captured` | Child stdout/stderr pipes could not be captured. | Retry. | `error.rs:171-172`. |
| `Interrupted` | `interrupted (Ctrl-C). Something went wrong? Hit /feedback to report the issue.` | User pressed Ctrl-C (SIGINT). | "Session uses this to surface a polite FunctionCallOutput back to the model instead of crashing the CLI." — treat as a graceful stop. | `error.rs:173-174`. |
| `WorkspaceAccessDenied` | `{0}` | The account cannot use Codex in the selected workspace. | Change workspace. | `error.rs:185-187`. |
| `AccessProgramNotEnabled` | `{0}` | The provider denied the required access program. | Enable it. | `error.rs:188-190`. |
| `UnexpectedStatus` | see the `UnexpectedResponseError` row below | Any unclassified HTTP status. | Backoff unless it is a runtime auth denial. | `error.rs:199-201`. |
| `InvalidRequest` | `{0}` | Invalid request. | Fix it. | `error.rs:203-204`. |
| `InvalidAudioInput` | `{message}` | Invalid audio, with `kind` identifying which input. | See the four `AudioInputErrorKind` values in `status-codes.md`. | `error.rs:206-210`. |
| `ModelNotFound` | `{message}` | Model not found (optional upstream `status`). | Change model. | `error.rs:211-212`. |
| `InvalidPrompt` | `{message}` | Invalid prompt. | Change prompt. | `error.rs:216-217`. |
| `InferenceHookDenied` | `{message}` | The workspace's inference hook denied it. | Fix the hook. | `error.rs:213-214`. |
| `ContentPolicyViolation` | `{message}` | Content policy rejection (optional `status`). | Change input. | `error.rs:218-222`. |
| `ToolCollision` | `duplicate tool: {0}` | Two tools share one effective name. | Rename/remove one. | `error.rs:223-224`. |
| `InvalidImageRequest` | `Image poisoning` | Image input rejected. | Change image. | `error.rs:225`. |
| `UsageLimitReached` | `{0}` (`UsageLimitReachedError`) | Usage limit reached, with plan/reset metadata. | Wait for reset. | `error.rs:263`. |
| `ServerOverloaded` | `Selected model is at capacity. Please try a different model.` | Capacity. | Different model, or wait the server-directed delay. | `error.rs:240-241`. |
| `PolicyCapacityUnavailable` | `Policy-restricted capacity is unavailable. Please try again later.` | Capacity on a policy-restricted route; same retry advice as overload. | Wait. | `error.rs:243-244`. |
| `FlexUnavailable` | `Flex capacity unavailable.` | Flex capacity gone. | Different model/route. | `error.rs:245-246`. |
| `CyberPolicy` | `{message}` | Cyber policy refusal. | Change request. | `error.rs:246-247`. |
| `BioPolicy` | `{message}` | Bio policy refusal. | Change request. | `error.rs:248-249`. |
| `MisalignmentPolicyViolation` | `{message}` | Misalignment policy violation. | Change request. | `error.rs:251-254`. |
| `ResponseStreamFailed` | `Error while reading the server response: {source}{, request id: {id}}` | The response stream errored while being read. | Backoff-retry. | `error.rs:736-748`. |
| `ConnectionFailed` | `Connection failed: {source}` | Could not connect. | Backoff-retry. | `error.rs:723-731`. |
| `QuotaExceeded` | `Quota exceeded. Check your plan and billing details.` | Billing. | Fix billing. | `error.rs:255-256`. |
| `APISpendLimitExceeded` | `Your API {key|project|organization} has reached its spend limit.` | Spend limit; the noun comes from `SpendLimitScope`. | Fix billing for that scope. | `error.rs:258-263`. |
| `GatewaySpendLimitExceeded` | `{message}` | Gateway spend limit (optional `RateLimitSnapshot`). | Fix gateway budget. | `error.rs:265-266`. |
| `UsageNotIncluded` | `To use Codex with your ChatGPT plan, upgrade to Plus: https://chatgpt.com/explore/plus.` | Plan too low. | Upgrade. | `error.rs:267-268`. |
| `InternalServerError` | `We're currently experiencing high demand, which may cause temporary errors.` | 5xx-class trouble. | Backoff-retry. | `error.rs:269-270`. |
| `RetryLimit` | `exceeded retry limit, last status: {status}{, request id: {id}}` | Retry budget exhausted. | Stop; note the last status and request ID. | `error.rs:888-902`. |
| `InternalAgentDied` | `internal error; agent loop died unexpectedly` | Agent loop crash. | Backoff-retry. | `error.rs:273-274`. |
| `Sandbox` | `sandbox error: {0}` | `SandboxErr`: `seccomp backend error`, `command timed out`, `command was killed by a signal`, or `Landlock was not able to fully enforce all sandbox rules`. | Fix the sandbox. | `error.rs:280-281`, `:40-77`. |
| `LinuxSandboxExecutableNotProvided` | `codex-linux-sandbox was required but not provided` | Missing helper binary. | Provide it. | `error.rs:282-283`. |
| `UnsupportedOperation` | `unsupported operation: {0}` | — | — | `error.rs:285`. |
| `RefreshTokenFailed` | `{0}` (`RefreshTokenFailedError`) | Token refresh failed. | Re-login. | `error.rs:286-287`. |
| `GatewayLoginRequired` | `{0}` | Gateway credentials need user action. | Complete login. | `error.rs:288-289`. |
| `Fatal` | `Fatal error: {0}` | Fatal. | — | `error.rs:282`. |
| `UsageAccountingFailed` | `{0}` | "The provider attempt ended. Retrying inference cannot settle its bill." | Do not retry. | `error.rs:290-291`. |
| `EnvVar` | see below | Missing provider env var. | Set the variable. | `error.rs:301`. |

## `UnexpectedResponseError` — the most common provider message

This is how *any* unclassified HTTP failure is rendered, so it is the string a bridge
will see most often.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| non-2xx | `unexpected status {status}: {body}` — **unless** the body is JSON with a non-empty `error.message`, in which case that message replaces `{body}` entirely; `{user_message}` replaces the whole line when present. An empty body prints `Unknown error`; a body over 1000 bytes is truncated with a trailing `...` (cutting on a char boundary). | The provider's own words, not Codex's. | Prefer the structured `error.message`; the raw body is truncated at `UNEXPECTED_RESPONSE_BODY_MAX_BYTES = 1000`. | `codex-rs/protocol/src/error.rs:816-864`; `extract_error_message` at `:822-838`; `display_body` at `:819-829`; `truncate_with_ellipsis` at `:866-880`. |
| non-2xx (suffixes) | `, url: {url}`, `, cf-ray: {cf_ray}`, `, request id: {request_id}`, `, auth error: {identity_authorization_error}`, `, auth error code: {identity_error_code}` — appended in that order when the corresponding field is present. | Diagnostic context. | Keep `request id` when reporting; it is the provider's own correlation ID. | `error.rs:846-864`. |

## Provider credential / env-var errors

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `EnvVar` | `Missing environment variable: \`{VAR}\`.` optionally followed by ` {instructions}` from `env_key_instructions` | The provider declared `env_key` but the variable is unset **or empty/whitespace**. | Export the variable. If `env_key_instructions` is set on the provider, that text is the fix. | `codex-rs/protocol/src/error.rs:1092-1110`; the resolution (`.filter(|v| !v.trim().is_empty())`) at `codex-rs/model-provider-info/src/lib.rs:537-556`. |

## `codex exec` — CLI-level stderr

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| exit 1 | `Error parsing -c overrides: {e}` | A `-c key=value` override could not be parsed. | Fix the override syntax. | `codex-rs/exec/src/lib.rs:409`. |
| exit 1 | `Error finding codex home: {err}` | `CODEX_HOME` resolution failed — see `CODEX_HOME points to {val:?}, but that path does not exist`, `... that path is not a directory`, `failed to read CODEX_HOME {val:?}: {err}`, `failed to canonicalize CODEX_HOME {val:?}: {err}`, or `Could not find home directory`. | Fix `CODEX_HOME`. Note that when `CODEX_HOME` **is** set it must exist and be a directory; when it is unset, `~/.codex` is not required to exist. | `codex-rs/exec/src/lib.rs:427`; `codex-rs/utils/home-dir/src/lib.rs:20-64` and the doc comment at `codex-rs/core/src/config/mod.rs:5617-5624`. |
| exit 1 | `Error loading config.toml:\n{formatted config error}` or `Error loading config.toml: {err}` | Config failed to load; the first form is used when the error downcasts to `ConfigLoadError` (it then renders with source context). | Read the formatted error; a strict-config failure shows the offending key with its file and range. | `codex-rs/exec/src/lib.rs:940-955` `load_bootstrap_config_or_exit`. |
| strict config | `unknown configuration field \`{dotted.path}\`` | `--strict-config` rejected an unrecognised key. Path is joined with `.`; the error carries the source file and a text range. | Remove or rename the key. Note this is checked *before* `serde` drops it, using `serde_ignored` + `serde_path_to_error`. | `codex-rs/config/src/strict_config.rs:157-174` `unknown_field_error_from_paths`; mechanism at `:36-46` and `:126-152`. |
| exit 1 | `Error loading rules:\n{}` | execpolicy rules failed to load. | Fix the rules file. | `codex-rs/exec/src/lib.rs:726-733`. |
| exit 1 | `{err}` | `enforce_login_restrictions` failed. | Fix auth/login restrictions. | `codex-rs/exec/src/lib.rs:741-746`. |
| exit 1 | `Not inside a trusted directory and --skip-git-repo-check was not specified.` | Git-repo trust check failed (also emitted via `anyhow::ensure!`). | Add the flag or run inside a repo. | `codex-rs/exec/src/lib.rs:751`, `:1130-1133`. |
| exit 1 | `Failed to read output schema file {path}: {err}` | `--output-schema` file unreadable. | Fix the file. | `codex-rs/exec/src/lib.rs:2825-2831`. |
| exit 1 | `Output schema file {path} is not valid JSON: {err}` | `--output-schema` not valid JSON. | Fix the JSON. | `codex-rs/exec/src/lib.rs:2838-2844`. |
| exit 1 | `No prompt provided. Either specify one as an argument or pipe the prompt into stdin.` | `StdinPromptBehavior::RequiredIfPiped` with a TTY on stdin. | Pass a prompt or pipe one. | `codex-rs/exec/src/lib.rs:2934-2939`. |
| stderr (info) | `Reading prompt from stdin...` | Stdin is a pipe and the prompt is being read from it. | Informational. | `codex-rs/exec/src/lib.rs:2941-2943`. |
| stderr (info) | `Reading additional input from stdin. Close stdin to start the turn.` | `OptionalAppend` with piped stdin. | Close stdin to start. | `codex-rs/exec/src/lib.rs:2947-2949`. |
| exit 1 | `Failed to read prompt from stdin: {e}` | Stdin read failure **or** prompt decode failure — the same message covers both, including the `PromptDecodeError` text below. | Fix stdin. | `codex-rs/exec/src/lib.rs:2955-2966`. |
| exit 1 | `input is not valid UTF-8 (invalid byte at offset {valid_up_to}). Convert it to UTF-8 and retry (e.g., \`iconv -f <ENC> -t UTF-8 prompt.txt\`).` | Prompt bytes are not UTF-8. | Convert to UTF-8. A UTF-8 BOM is stripped first, so only non-BOM content triggers this. | `codex-rs/exec/src/lib.rs:2857-2868` `PromptDecodeError`; `decode_prompt_bytes` at `:2883-2906`. |
| exit 1 | `input looked like {UTF-16LE|UTF-16BE|UTF-32LE|UTF-32BE} but could not be decoded. Convert it to UTF-8 and retry.` | Prompt looked like an encoding but could not be decoded. | Convert to UTF-8. | `codex-rs/exec/src/lib.rs:2860-2862`. |
| exit 1 | `input appears to be {UTF-32LE|UTF-32BE}. Convert it to UTF-8 and retry.` | A UTF-32 BOM was detected (unsupported). | Convert to UTF-8. | `codex-rs/exec/src/lib.rs:2863-2864`; BOM detection at `:2886-2895`. |
| exit 1 | `No prompt provided via stdin.` | Stdin read produced only whitespace. | Provide a real prompt. | `codex-rs/exec/src/lib.rs:2969-2974`. |
| anyhow (exit 1) | `--worktree requires local execution` | `--worktree` with a remote default environment. | Drop `--worktree` or use a local environment. | `codex-rs/exec/src/lib.rs:446`. |
| anyhow (exit 1) | `--worktree requires a source that is not explicitly untrusted; unused checkout at {path} remains. Remove it manually with \`git worktree remove\` when safe` | Worktree source is explicitly untrusted. | Fix trust. | `codex-rs/exec/src/lib.rs:585-590`. |
| anyhow (exit 1) | `{trust_key} is marked as untrusted. Update its trust setting first.` | `--trust` on a saved-untrusted project. | Update the trust setting first. | `codex-rs/exec/src/lib.rs:604-608`. |
| anyhow (exit 1) | `--worktree cannot be combined with --ignore-user-config` / `--worktree cannot be combined with --ephemeral` / `--worktree is not supported with \`codex exec resume\`` / `--worktree is not supported with \`codex exec review\`` | Incompatible flags. | Drop one. | `codex-rs/exec/src/lib.rs:367,370,374,377`. |
| anyhow (exit 1) | `Forking with --cyber-access-program requires a prompt` / `Forking with images requires a prompt` / `Forking with output options requires a prompt` / `Ephemeral forks require a prompt` | A fork/ephemeral run needs a prompt. | Add a prompt. | `codex-rs/exec/src/lib.rs:342,1097,1099,1101`. |
| anyhow (exit 1) | `--cyber-access-program is not supported with \`codex exec review\`` | Incompatible flag + subcommand. | Drop the flag. | `codex-rs/exec/src/lib.rs:339`. |
| anyhow (exit 1) | `Daybreak requires the OpenAI model provider` | `--oss` combined with an unsupported command. | Use the OpenAI provider. | `codex-rs/exec/src/lib.rs:985-991`. |
| anyhow (exit 1) | `app-server disconnected before turn completion` / `app-server disconnected: {message}` / `app-server stream disconnected: {error.error.message}` | The embedded app-server dropped mid-turn. | Retry the run. | `codex-rs/exec/src/lib.rs:1662,1793,1796`. |
| anyhow (exit 1) | `--strict-config is not supported for \`codex {subcommand}\`` | Strict config on a subcommand that does not accept it (also checked for app-server subcommands). | Drop `--strict-config` or use the supported subcommand. | `codex-rs/cli/src/main.rs:2478-2485`; `:1148-1150`, `:1341-1343`. |
| turn ended in error | whatever the provider said (the `ErrorEvent` message above) | `codex exec` exits **1** when an error event was seen, or when output was truncated. An interrupt that cut off a completed turn suppresses the success report and the last-message file write. | Check `error_seen`; do not assume exit 0 means the turn succeeded without checking. | `codex-rs/exec/src/lib.rs:2816-2831` and the comment at `:1824-1827`. |

## Not established

- **`docs/` message catalogue.** The checked-out `docs/*.md` files are stubs that point at
  `https://developers.openai.com/codex/...`; no user-facing message list is in the repo.
  Everything above is from Rust source.
- **TUI-rendered strings.** `codex-rs/tui` was only partially checked out; banner,
  toast and `/status` screen wording beyond the `ErrorEvent`/`WarningEvent`/`StreamErrorEvent`
  bodies listed above was not enumerated.
- **Where each upstream status is classified into `ModelNotFound` / `BadRequest` /
  `Unauthorized`.** Those mappings live in `codex-rs/codex-client` and provider code I did
  not check out, so the status→variant direction of the table is incomplete.
- **`RateLimitSnapshot` population.** Which header or body field fills it was not traced.