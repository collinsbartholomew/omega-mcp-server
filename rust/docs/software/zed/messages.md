# Zed — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal strings Zed itself formats — from the CLI
(`crates/cli`, `crates/zed`), from its settings store, and from its own error enums
(`thiserror` `#[error(...)]` templates in `crates/language_model_core`,
`crates/anthropic`, `crates/open_ai`). Placeholders in `{}` are filled by Zed at
runtime and are shown as-is. Zed is open source, so every message below was read
from the source at commit `3c13985892fd12d6d262cc60500da974f4240baa`
(2026-12-13 19:42:29 +0000); paths are relative to that repo root.

## CLI messages (`crates/cli`, `crates/zed`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| exit 1 | `error: {error:#}` | Any `run()` failure from the CLI; `{error:#}` is the full anyhow chain. | Read the chain; the last line is the cause. | `crates/cli/src/main.rs:437-440` |
| exit 1 | `The \`--system-specs\` argument is not supported in the Zed CLI, only on Zed binary.` + `To retrieve the system specs on the command line, run the following command:` + `{app path} --system-specs` (joined by `\n`) | You asked the CLI for system specs. | Run the app binary instead. | `crates/cli/src/main.rs:515-523` |
| exit 1 | `--completions expects a UTF-8 name for cli bin` | The `current_exe()` file name is not UTF-8. | Invoke via a UTF-8 path. | `crates/cli/src/main.rs:493-495` |
| exit 1 (context) | `Bundle detection` | `Detect::detect` failed to find the Zed app. | Pass `--zed <path>`; check the install. | `crates/cli/src/main.rs:481-482` |
| exit 1 (context) | `Handshake before Zed spawn` | The one-shot IPC server could not be created. | Retry; check FD limits (`Zed` also runs `util::increase_open_file_limit()`). | `crates/cli/src/main.rs:556-558` |
| exit 1 | `failed to setsid: {}` / `failed to close_fd: {}` / `failed to exec {:?}: {}` / `failed restart cli on host: {:?}` | Windows sandbox/restart helper failures. | Windows-only. | `crates/cli/src/main.rs:954-969`, `1034-1035` |
| exit 1 | `user is empty in wsl argument` | The `--wsl user@distro` value had no user component. | Give `me@Ubuntu` or `Ubuntu`. | `crates/cli/src/main.rs:394` |
| `CliResponse::Stderr{message}` then `Exit{status:1}` | `{e}` (the `Display` of the `OpenRequest::parse` error) | A `zed://` URL from `CliRequest::Open` could not be parsed. | Fix the URL; the app then exits 1. | `crates/zed/src/zed/open_listener.rs:642-655` |
| (stderr) | `error opening {path:?}: {error:#}` | One path in an open request failed. That path is replaced by this error, other paths still open. | Check the named path; the overall exit status is still 1 because `open_workspaces` failed. | `crates/zed/src/zed/open_listener.rs:572-577`, exit 1 at 709 |
| exit 1 | `Zed failed to open a window: {e:?}. See https://zed.dev/docs/linux for troubleshooting steps.` | The app could not open its first window. Non-Linux: exits immediately. | Follow the Linux troubleshooting steps linked in the message. | `crates/zed/src/main.rs:168-170` |
| exit 1 (Linux/FreeBSD) | Notification `dev.zed.Oops`, title `Zed failed to launch`, body `{e:?}. See https://zed.dev/docs/linux for troubleshooting steps.`, priority `High`, icon `dialog-question-symbolic` | Same failure, delivered as an XDG portal notification when no desktop is available. | Same; then the process exits 1. | `crates/zed/src/main.rs:176-208` |
| exit 1 | `--etw-socket is required for --record-etw-trace` | ETW tracing requested without a socket. | Pass the socket. | `crates/zed/src/main.rs:243-244` |
| exit 1 | `ETW trace recording failed: {error:#}` | ETW recording failed. | Retry. | `crates/zed/src/main.rs:248-249` |
| exit 1 (bundled Windows only) | `Error: {}` (from `util::get_zed_cli_path()`) | The Zed CLI path could not be resolved in a bundled build. | Reinstall. | `crates/zed/src/main.rs:286-291` |
| (stderr, then stdout logging) | `Could not open log file: {}... Defaulting to stdout` | The log file could not be opened. | Logs go to stdout; fix the log-dir permissions. | `crates/zed/src/main.rs:303-309` |
| (prompt, app stays open) | Title `Zed failed to launch`; body `{kind} when creating directory {:?}` or `{kind} when creating directories {paths:?}`, and on Unix, when the kind is `PermissionDenied`, also: `Consider using chown and chmod tools for altering the directories permissions if your user has corresponding rights.\nFor example, \`sudo chown $(whoami):staff ~/.config\` and \`chmod +uwrx ~/.config`` | Startup directories could not be created; a Critical prompt with an `Exit` button is shown. | Apply the chown/chmod hint, or change the data dir. | `crates/zed/src/main.rs:112-160` |

## Settings-store messages (`crates/settings`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| parse failure | `Failed to parse settings` (context) around the underlying parse `{error}` | A settings layer's JSON(with comments) could not be parsed. | Fix the file; previous values stay in effect. | `crates/settings/src/settings_store.rs:1571-1575` |
| migration failure | `Failed to migrate settings` (context) | A settings migration errored. | Zed then parses the *unmigrated* text, so behaviour is the old schema. | `crates/settings/src/settings_store.rs:1557-1572`, 831-844 |
| update path | `Settings file could not be parsed. Fix syntax errors before updating.` | The AI settings UI tried to write settings while the file is unparseable. Also logs `Failed to parse settings for update: {error}`. | Hand-fix, then retry. | `crates/settings/src/settings_store.rs:918-923` |
| write path | `Failed to canonicalize settings path {:?}` | `settings.json` could not be canonicalized before an atomic write. | Remove the symlink loop / fix the path. | `crates/settings/src/settings_store.rs:576-583` |
| write path | `Failed to write settings to file {:?}` | The atomic write of `settings.json` failed. | Check permissions/disk. | `crates/settings/src/settings_store.rs:583-599` |
| (logged, warning) | `Failed to update settings file: {}` | The update task could not be queued. Logged at `Warn`. | Retry. | `crates/settings/src/settings_store.rs:613-616` |
| (logged, warning) | `OutsideWorktree path {:?} with kind {:?} is only supported by editorconfig` | Internal misuse of local settings outside a worktree; returns `Ok(())`. | None — user-visible only in the log. | `crates/settings/src/settings_store.rs:1166-1174` |
| (internal) | `Attempted to submit tasks into the settings store` | `InvalidSettingsError::Tasks`. | Internal. | `crates/settings/src/settings_store.rs:1092-1103` |
| (internal) | `Attempted to submit debugger config into the settings store` | `InvalidSettingsError::Debug`. | Internal. | `crates/settings/src/settings_store.rs:1104-1116` |

## `LanguageModelCompletionError` (Zed's provider error enum)

All strings are `thiserror` templates in
`crates/language_model_core/src/language_model_core.rs:224-293`; the `ProviderRejection`
variant's `message`/`status`/`code` are preserved verbatim from the provider.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| — (user action) | `missing {provider} API key` | `NoApiKey` — the provider has neither a keychain entry nor an env var. | Set the key or the env var; `retry_delay` returns `None` for this error, so Zed never auto-retries it. | lines 233-234, 5033 area `crates/agent/src/thread.rs:5033` |
| provider status | `{message}` (the provider's own text) | `ProviderRejection`; `status`, `code` and `retry_after` are kept alongside the category. | Route on `category`, relay the text. | lines 242-250 |
| provider status | `{model_name} cannot be offered with Zero Data Retention. Anthropic will retain inference logs.` | `DataRetentionConsentRequired` — the model needs the user to accept log retention. | Ask the user to consent or switch models; never retried. | lines 228-232 |
| transport | `I/O error reading response from {provider}'s API` | `ApiReadResponseError`. | Retried: fixed 5s delay, up to 3 attempts. | lines 251-256; `crates/agent/src/thread.rs:5026-5031` |
| transport | `error serializing request to {provider} API` | `SerializeRequest`. | Retried once after 5s. | lines 257-262; `thread.rs:5035-5040` |
| transport | `error building request body to {provider} API` | `BuildRequestBody`. | Retried once after 5s. | lines 263-268 |
| transport | `error sending HTTP request to {host} for {provider}` | `HttpSend`. | Retried: fixed 5s delay, up to 3 attempts. | lines 269-275 |
| transport | `error deserializing {provider} API response` | `DeserializeResponse`. | Retried: fixed 5s delay, up to 3 attempts. | lines 276-281 |
| stream | `stream from {provider} ended unexpectedly` | `StreamEndedUnexpectedly`. | Retried once after 5s. | lines 282-283 |
| config drift | `{provider} no longer offers the model {model_id}` | `ModelUnavailable` — the settings/fetched model list no longer contains the model. | Refresh the model list. | lines 286-290 |
| catch-all | (transparent anyhow) | `Other(#[from] anyhow::Error)`. | Read the inner error. | line 291-292 |
| (UI, agent panel) | `no language model configured` | `NoModelConfiguredError` — a turn was attempted with no model selected. | Select a model in the agent panel. | `crates/agent/src/thread.rs:131-137` |
| (UI, retry indicator) | `RetryStatus { last_error: "{error}", attempt, max_attempts, started_at, duration }` | What the transcript shows while a turn is being retried. | Nothing; diagnostic. | `crates/agent/src/thread.rs:3762-3806`, type at `crates/agent/src/thread.rs:926` |
| (log) | `Retry attempt {attempt} with delay {delay:?}` | `log::debug!` before each retry. | Diagnostic. | `crates/agent/src/thread.rs:3798` |
| (log) | `Calling model.stream_completion, attempt {}` | `log::debug!` per attempt. | Diagnostic. | `crates/agent/src/thread.rs:3225` |

## Anthropic SDK messages (`crates/anthropic`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| any error body | `Anthropic API Error: {error_type}: {message}` | `ApiError`'s `Display`: `{"type": <error_type>, "message": <message>}`. | Map `error_type` via `ApiErrorCode`. | `crates/anthropic/src/anthropic.rs:1401-1407` |
| 429 (any status with `Retry-After`) | `AnthropicError::RateLimit { status, retry_after }` | A `retry-after` header was present on a non-success response, so Zed prefers the rate-limit reading over the body. Always integer seconds (`parse_retry_after` uses `v.parse::<u64>()`; an HTTP-date form is **not** parsed and yields `None`). | Sleep at least `retry_after`. | `crates/anthropic/src/anthropic.rs:647-664`, `parse_retry_after` 765-772 |
| 529 | `AnthropicError::ServerOverloaded { status, retry_after }` | Anthropic's overload signal. | Retry. | `crates/anthropic/src/anthropic.rs:651-657` |
| non-2xx, no `Retry-After`, body parses as an `Event::Error` | `AnthropicError::ApiError { status: Some(status), error }` | Structured error. | Use the code table. | `crates/anthropic/src/anthropic.rs:676-682` |
| non-2xx, body is not an error event | `AnthropicError::HttpResponseError { status_code, message: <raw body> }` | Unstructured error text; `message` is the raw body string. | Relay verbatim. | `crates/anthropic/src/anthropic.rs:682-686` |
| request build | `SerializeRequest(...)`, `BuildRequestBody(...)`, `HttpSend { host, .. }`, `ReadResponse(...)`, `DeserializeResponse(...)` | Same five transport variants as `LanguageModelCompletionError`, converted into it. | See above. | `crates/anthropic/src/anthropic.rs:1360-1399` |
| header parsing | `missing header \`{key}\`` | Context message when an expected `anthropic-ratelimit-*` header is absent; surfaced only inside `RateLimit::from_headers(...).ok()`, so it degrades silently. | None. | `crates/anthropic/src/anthropic.rs:774-780` |

## OpenAI SDK messages (`crates/open_ai`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| non-2xx | `HTTP response error from {provider}'s API: status {status_code} - {body:?}` | `RequestError::HttpResponseError`; the body is the raw JSON text (debug-formatted). | Parse the body's `error.code`/`error.type`. | `crates/open_ai/src/open_ai.rs:950-957` |
| non-2xx body | `{code}: {message}` | `response_error_message` — when a non-empty code and non-empty message both exist. Empty message ⇒ message alone; no code ⇒ `response error` when both are empty. | Use the combined string as the user-facing text. | `crates/open_ai/src/completion.rs:1636-1647` |
| stream error chunk | `data: {"error":{"type":"usage_limit_reached",...}}` inside the SSE stream | OpenAI can deliver the failure mid-stream; Zed surfaces it as `PaymentRequired` and `is_transient() == false`. | Stop; do not retry. | `crates/open_ai/src/chat_completion_transport_tests.rs:120-170`, `crates/open_ai/src/completion.rs:3570-3600` |
| 429 body | `You have no credits remaining.` with `type: insufficient_quota`, `code: credit_balance_exhausted` | Billing, not throttling — category `PaymentRequired` even though the status is 429. | Never blindly retry a 429. | `crates/open_ai/src/open_ai.rs:604-634` |
| 429 body | `The usage limit has been reached` with `type: usage_limit_reached`, `plan_type: plus` | A subscription cap, not a rate limit. | Don't retry. | `crates/open_ai/src/open_ai.rs:636-668` |

## Not established

- Zed prints no message catalogue beyond the strings above; every user-visible string in
  `crates/cli`, `crates/zed/src/main.rs`, `crates/settings`,
  `crates/language_model_core`, `crates/anthropic` and `crates/open_ai` that matches an
  error path is listed, but UI-only labels (button text, notification titles in the
  editor chrome) were not catalogued exhaustively.
- Zed's MCP layer (`crates/project/src/context_server_store.rs`) tool/server error
  strings were not read for this table.
- No provider was contacted from this host, so provider-originatedmessages are the
  shapes Zed's code parses, not observed bytes.