# Zed — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Zed is open source (GPL-3.0 + Apache-2.0), so this table is
its OWN statuses read from the source: (a) the process exit codes of the `zed`
binary and the `zed` CLI binary, (b) the HTTP statuses Zed issues as a client
against model providers (including the upstream Anthropic/OpenAI codes Zed's own
provider SDKs classify), and (c) Zed's own error enums — `InvalidSettingsError`,
`LanguageModelCompletionError`, `AnthropicError`, `OpenAi RequestError` — which are
the statuses it surfaces to the user. Zed serves no HTTP API of its own that this
port targets (the collab server is a separate closed product surface and is not
covered here).

Source read at commit `3c13985892fd12d6d262cc60500da974f4240baa` (2026-12-13 19:42:29 +0000),
cloned fresh from github.com/zed-industries/zed. Paths below are relative to that repo root.

## Process exit codes — `zed` CLI binary (`crates/cli`)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | Normal exit. Every successful subcommand returns `Ok(())`; `zed --version`, `zed --completions <shell>` and `zed --askpass` all return 0. | Info | Nothing. | `crates/cli/src/main.rs:434-446` (`if let Err(error) = run() { eprintln!("error: {error:#}"); std::process::exit(1); }`), version/completions branches return `Ok(())` |
| `1` | Any `run()` failure: `eprintln!("error: {error:#}")` then `std::process::exit(1)`. | Error | Treat as an unusable CLI invocation or environment; the message names the cause. | `crates/cli/src/main.rs:434-441` |
| `1` | `--system-specs` passed to the **CLI** (supported only on the Zed app binary): bails with a three-line message telling you to run `<app path> --system-specs`. | Error | Do not parse CLI output for system specs; run the app binary. | `crates/cli/src/main.rs:515-523` — verbatim: "The `--system-specs` argument is not supported in the Zed CLI, only on Zed binary." / "To retrieve the system specs on the command line, run the following command:" / `&format!("{} --system-specs", path.display())` |
| `1` | `--completions` with a non-UTF-8 executable name: `"--completions expects a UTF-8 name for cli bin"`. | Error | Rename the binary or invoke completions differently. | `crates/cli/src/main.rs:487-495` |
| `1` | Launch of the app fails bundle detection: anyhow context `"Bundle detection"`. | Error | Fix `--zed <path>` or the installation. | `crates/cli/src/main.rs:481-482` (`Detect::detect(args.zed.as_deref()).context("Bundle detection")?`) |
| `1` | IPC handshake before spawning Zed fails: context `"Handshake before Zed spawn"`. | Error | Usually a stale socket / too many FDs; retry, then check logs. | `crates/cli/src/main.rs:556-558` |
| `1` | Windows sandbox helper errors: `"failed to setsid: ..."`, `"failed to close_fd: ..."`, `"failed to exec {:?}: ..."`, `"failed restart cli on host: {:?}"` — each `process::exit(1)`. | Error | Windows-only sandbox/restart failures. | `crates/cli/src/main.rs:954-969`, `crates/cli/src/main.rs:1034-1035` |
| `2` (clap default) | Argument parse failure (`Args::parse()`), including `zed -h`/`--help` and `--version`-style output which clap treats as a non-error display exit using the same code path. | Info for `--help`; Error for a bad flag | Read clap's usage message; it lists `--wait/-w`, `--add/-a`, `--new/-n`, `--existing/-e`, `--reuse`, `--classic`, `--user-data-dir`, `--zed`, `--dev-server-token`, `--dev-container`, `--debug-state`, `--system-specs`, `--uninstall`, `--completions`. | `crates/cli/src/main.rs:67-...` (`struct Args`, derived `clap::Parser`, parsed by `Args::parse()`); exit code 2 is clap's documented behaviour for `Parser::parse` on a parse error (docs.rs/clap `Error::exit`, clap 4.6.10) — clap itself is not pinned in this table's evidence beyond the derive, so treat the exact code as clap-version dependent |
| script exit code | `zed --uninstall` (Linux/macOS) runs `script/uninstall.sh` and exits with `status.code().unwrap_or(1)` — i.e. the script's code, or 1 if it was killed. | Info/Error | Check the uninstall script's own status. | `crates/cli/src/main.rs:525-542` |
| `0`/`1` | Exit status reported back by the running app over the `zed-cli://` socket: `CliResponse::Exit { status }`. Status 0 when every path opened, **1** when `open_workspaces(...)` returned an error. | Info/Error | 1 means at least one path failed to open; the preceding `CliResponse::Stderr` carries the reason. | `crates/zed/src/zed/open_listener.rs:664-710` (`let status = if open_workspace_result.is_err() { 1 } else { 0 };`), `crates/cli/src/main.rs:704-706` |

## Process exit codes — `zed` app binary (`crates/zed`)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `1` | `--etw-socket is required for --record-etw-trace` (Windows ETW tracing). | Error | Pass `--etw-socket`. | `crates/zed/src/main.rs:242-244` |
| `1` | `"ETW trace recording failed: {error:#}"` after `etw_tracing::record_etw_trace` fails. | Error | Retry; error text carries the cause. | `crates/zed/src/main.rs:247-249` |
| `1` | Windows only: `Error: {}` when `util::get_zed_cli_path()` fails **and** `ZED_BUNDLE` is set (`option_env!("ZED_BUNDLE").is_some()`). Without `ZED_BUNDLE` it prints and keeps running. | Error (bundled builds) / Warning (dev builds) | Unset/ignore in dev builds; reinstall the CLI in bundled builds. | `crates/zed/src/main.rs:286-291` |
| `1` | `"Could not open log file: {}... Defaulting to stdout"` — logging falls back to stdout instead of `paths::log_file()`. | Warning | Log to stdout; check log-dir permissions. | `crates/zed/src/main.rs:303-309` |
| `1` | `"Zed failed to open a window: {e:?}. See https://zed.dev/docs/linux for troubleshooting steps."` — then `process::exit(1)` on non-Linux; on Linux/FreeBSD Zed first tries an XDG portal notification (`dev.zed.Oops`, "Zed failed to launch", High priority) and exits 1 after it. | Error | Fix the windowing/display stack; the Linux text is the same either way. | `crates/zed/src/main.rs:166-208` (`fail_to_open_window`) |
| return 0 (no explicit exit code) | `files_not_created_on_launch`: some startup directories could not be created — `"Zed failed to launch"` with `"{kind} when creating directory {:?}"` / `"{kind} when creating directories {paths:?}"`, plus a Unix hint about `chown`/`chmod ~/.config`. Zed then opens an empty window and shows a **Critical** prompt with an `Exit` button; `main` returns. | Error | Fix directory permissions (message suggests `sudo chown $(whoami):staff ~/.config` and `chmod +uwrx ~/.config`). | `crates/zed/src/main.rs:108-160` (`files_not_created_on_launch`), invoked at `crates/zed/src/main.rs:299-303` |

## Zed's own error statuses surfaced to the user

`InvalidSettingsError` (`crates/settings/src/settings_store.rs:1602-1643`) — the settings-store
failure enum, surfaced verbatim through `Display` (`write!(f, "{message}")`):

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `InvalidSettingsError::LocalSettings { path, message }` | A project `.zed/settings.json` failed to parse or migrate. Carries the offending path. | Error | Fix the JSON in that file; Zed keeps the previous good value. | `crates/settings/src/settings_store.rs:1131-1140` (returned from `set_local_settings`), enum at 1602 |
| `InvalidSettingsError::UserSettings { message }` | The user `settings.json` failed to parse/migrate. | Error | Fix `settings.json`; other layers keep working. | `crates/settings/src/settings_store.rs:1602-1607` |
| `InvalidSettingsError::ServerSettings { message }` | The `global_settings.json` (server settings) layer failed. | Error | Fix that file. | same enum |
| `InvalidSettingsError::DefaultSettings { message }` | The built-in `assets/settings/default.json` failed to parse — should not happen in a shipped build. | Error | Bug in the build; report it. | same enum |
| `InvalidSettingsError::Editorconfig { path, message }` | An `.editorconfig` failed. | Error | Fix the file named in `path`. | same enum |
| `InvalidSettingsError::Tasks { path, message }` | `"Attempted to submit tasks into the settings store"` — internal API misuse only. | Error | None for users; internal guard. | `crates/settings/src/settings_store.rs:1092-1103` |
| `InvalidSettingsError::Debug { path, message }` | `"Attempted to submit debugger config into the settings store"` — internal API misuse only. | Error | None for users; internal guard. | `crates/settings/src/settings_store.rs:1104-1116` |
| `ParseStatus::Failed { error }` | A settings file's JSON/comments could not be parsed at all; `SettingsParseResult::result()` wraps it as `"Failed to parse settings"`. Zed keeps the last good content instead of dropping settings. | Error | Repair syntax; `requires_user_action()` is what the UI uses to decide to nag. | `crates/settings/src/settings_store.rs:1557-1579`, `parse_and_migrate_zed_settings` at 822-853 |
| `MigrationStatus::Failed { error }` | Settings migration failed; reported as `"Failed to migrate settings"`. Zed then parses the **unmigrated** text, so old keys still apply. | Error | Fix the migration error; the file is left as-is. | `crates/settings/src/settings_store.rs:827-846` (falls back to `user_settings_content`), 1557-1572 |
| `log::error!("Failed to parse settings for update: {error}")` | A programmatic settings *update* (e.g. from the AI settings UI) hit unparseable JSON, then fails with `"Settings file could not be parsed. Fix syntax errors before updating."` | Error | Hand-fix the file, then retry the UI action. | `crates/settings/src/settings_store.rs:918-923` |
| `log::error!("OutsideWorktree path {:?} with kind {:?} is only supported by editorconfig")` | Internal misuse of `set_local_settings` outside a worktree; returns `Ok(())` and is a no-op. | Warning (logged only) | None. | `crates/settings/src/settings_store.rs:1166-1174` |

## HTTP statuses Zed issues as a client, and how it classifies them

Zed normalises every provider rejection into `ProviderErrorCategory`
(`crates/language_model_core/src/language_model_core.rs:158-225`, mapping in
`ProviderErrorCategory::from_http_status`). These are the statuses Zed *consumes*;
the caller of this port must map them the same way.

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400 Bad Request` | Either `InvalidEncryptedContent`, `PromptTooLarge{tokens}` (message starts `"prompt is too long: N tokens"`, or contains `context_length_exceeded` / `"exceeds the context window"`), or `InvalidRequest`. | Error | Never blind-retry: a too-large prompt must be compacted, an invalid request must be changed. | `crates/language_model_core/src/language_model_core.rs:190-203`; sniffers `parse_prompt_too_long` / `is_context_window_exceeded_message` in `crates/language_model_core/src/util.rs:42-56` and `crates/anthropic/src/anthropic.rs:1451-1458` |
| `401 Unauthorized` | `Authentication`. | Error | New/injected key. Not retried by Zed. | `crates/language_model_core/src/language_model_core.rs:204` |
| `402 Payment Required` | `PaymentRequired`. | Error | Never retried, even with `retry_after` — `is_transient()` explicitly excludes it. | `crates/language_model_core/src/language_model_core.rs:206`, `is_transient` at 434-460 |
| `403 Forbidden` | `Permission`. | Error | Key lacks scope/entitlement. | line 205 |
| `404 Not Found` | `EndpointNotFound` — **except** for OpenAI where a 404 is treated as possibly transient (OpenAI returns 404 during disruptions). | Error (general) / Warning-retryable (OpenAI only) | Retry only for the OpenAI provider. | `crates/language_model_core/src/language_model_core.rs:207` + `is_retryable_provider_status` at 507-517 |
| `408 Request Timeout`, `504 Gateway Timeout` | `Timeout`. | Warning | Retryable. | line 210-211 |
| `409 Conflict` | `Conflict`. | Error | Not retried. | line 212 |
| `413 Payload Too Large` | `PromptTooLarge{tokens}`. | Error | Compact the prompt. | line 213-215 |
| `425 Too Early` | Treated as retryable alongside 408/429. | Warning | Retry. | `is_retryable_provider_status` 507-517 |
| `429 Too Many Requests` | `RateLimit`. | Warning | Honour `Retry-After` when present; otherwise exponential backoff (see behaviours.md). | line 216; retry handling `crates/agent/src/thread.rs:5003-5025` |
| `503 Service Unavailable` | `Overloaded`. | Warning | Retryable. | line 217 |
| `529` (unofficial, "overloaded") | `Overloaded` — Zed explicitly handles Anthropic's 529. | Warning | Retryable. | `crates/language_model_core/src/language_model_core.rs:219-224` (comment cites https://http.dev/529) |
| any other `5xx` | `InternalServer`. | Warning | Retryable. | line 225-226 |
| anything else | `Other` — falls back to raw `status`/`code`. | Error | Use the provider's own `code`. | line 227 |
| no status at all (Zed cloud / streaming) | Codes are matched textually instead: `upstream_http_error` parses the JSON body for `upstream_status`+`message`; `upstream_http_<NNN>` and `http_<NNN>` prefixes are parsed back into statuses. | Mixed | Re-derive the status from the code string. | `LanguageModelCompletionError::from_cloud_failure` — `crates/language_model_core/src/language_model_core.rs:311-384` |

## Upstream provider codes Zed classifies verbatim

Anthropic (`crates/anthropic/src/anthropic.rs:1413-1434`) — the SDK's own
`ApiErrorCode`, each doc-commented with its HTTP status:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| 400 `invalid_request_error` | "There was an issue with the format or content of your request." | Error | Fix the request; also the only code Zed sniffs for `"prompt is too long: N tokens"`. | `crates/anthropic/src/anthropic.rs:1414-1415`, `match_window_exceeded` 1448-1456 |
| 401 `authentication_error` | "There's an issue with your API key." | Error | Replace the key. | 1416-1417 |
| 402 `billing_error` | "There's an issue with the account's billing." | Error | Top up credits. | 1418-1419 |
| 403 `permission_error` | "Your API key does not have permission to use the specified resource." | Error | Change scopes/model. | 1420 |
| 404 `not_found_error` | "The requested resource was not found." | Error | Check model id / `api_url`. | 1421 |
| 409 `conflict_error` | "The request conflicts with the current state of the resource." | Error | Not retried. | 1422 |
| 413 `request_too_large` | "Request exceeds the maximum allowed number of bytes." | Error | Shrink the request. | 1423 |
| 429 `rate_limit_error` | "Your account has hit a rate limit." | Warning | Retry with backoff; Zed prefers a present `Retry-After`. | 1424; `AnthropicError::RateLimit` 1383-1386 |
| 500 `api_error` | "An unexpected error has occurred internal to Anthropic's systems." | Error/retryable | Retry. | 1433 |
| 504 `timeout_error` | "Anthropic's gateway timed out while processing the request." | Warning | Retry. | 1429 |
| 529 `overloaded_error` | "Anthropic's API is temporarily overloaded." | Warning | Retry; Zed returns `ServerOverloaded{status, retry_after}`. | 1434; `handle_error_response` 647-664 |

OpenAI/OpenAI-compatible (`crates/open_ai/src/completion.rs:1596-1633`) — the
discriminator → category table. `code` wins over `error_type`, which wins over HTTP status:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `context_length_exceeded`, `request_too_large` | `PromptTooLarge{tokens: None}`. | Error | Compact. | `crates/open_ai/src/completion.rs:1605-1608` |
| `invalid_encrypted_content` | `InvalidEncryptedContent` (opaque reasoning state rejected). | Error | Drop stored reasoning items. | 1609 |
| `invalid_request_error` | `InvalidRequest`. | Error | Fix the request. | 1610 |
| `authentication_error` | `Authentication`. | Error | Fix key. | 1611 |
| `billing_error`, `payment_required_error`, `credit_balance_exhausted`, `insufficient_quota`, `organization_spend_limit_exceeded`, `project_spend_limit_exceeded`, `organization_usage_limit_exceeded`, `usage_limit_reached` | `PaymentRequired`. Note `credit_balance_exhausted`/`insufficient_quota`/`usage_limit_reached` can arrive **on a 429**. | Error | Never auto-retry; surface as billing. | 1612-1619; tests `crates/open_ai/src/open_ai.rs:604-668`, `crates/open_ai/src/completion.rs:3568-3625` |
| `permission_error` | `Permission`. | Error | Fix scopes. | 1620 |
| `cyber_policy`, `invalid_prompt` | `ContentPolicy`. | Error | Do not retry — same request, same answer. | 1621; comment `crates/agent/src/thread.rs:5007-5013` |
| `not_found_error` | `EndpointNotFound`. | Error | Fix URL/model. | 1622 |
| `conflict_error` | `Conflict`. | Error | — | 1623 |
| `rate_limit_error`, `rate_limit_exceeded` | `RateLimit`. | Warning | Backoff. | 1624 |
| `timeout_error`, `request_timed_out` | `Timeout`. | Warning | Retry. | 1625 |
| `api_error`, `internal_server_error`, `server_error` | `InternalServer`. | Warning | Retry. | 1626-1628 |
| `overloaded_error`, `server_is_overloaded`, `slow_down` | `Overloaded`. | Warning | Retry. | 1629-1631 |

Zed cloud (`crates/language_model_core/src/language_model_core.rs:478-505`) maps its
own failure codes to the same categories: `context_length_exceeded`/`request_too_large`,
`invalid_encrypted_content`/`invalid_encrypted_content`, `invalid_request_error`,
`authentication_error`, `billing_error`/`payment_required_error`, `permission_error`,
`cyber_policy`/`invalid_prompt`, `not_found_error`, `conflict_error`,
`rate_limit_error`/`rate_limit_exceeded`, `timeout_error`/`request_timed_out`,
`api_error`/`internal_server_error`, `overloaded_error`, and anything else `Other`.

## Statuses Zed surfaces for MCP/context servers

`ContextServerStatus` (`crates/project/src/context_server_store.rs:52-86`) — what the
**Settings → AI → MCP Servers** indicator dot and its tooltip report
(`docs/src/ai/mcp.md` documents "Server is active" for the healthy case):

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `Starting` | The server process/connection is being brought up. | Info | Wait. | `crates/project/src/context_server_store.rs:53` |
| `Running` | Server is up; tooltip reads `Server is active`. | Info | None. | line 54; `docs/src/ai/mcp.md` ("the indicator will be green and its tooltip will say \"Server is active\"") |
| `Stopped` | Server was shut down (settings removed, disabled, or project closed). | Info | Restart by re-adding/enabling. | line 55 |
| `Error(Arc<str>)` | The server failed; the carried string is the error text shown in the UI. | Error | Read the text; fix the command/url/env. | line 56 |
| `AuthRequired` | The server returned **401** and Zed must run the MCP OAuth flow; the UI shows an *Authenticate* button. | Warning | Authenticate, or add an `Authorization` header in `context_servers.<id>.headers` to skip the prompt. | lines 57-59; `docs/src/ai/mcp.md` (note about the OAuth prompt when no `Authorization` header is configured) |
| `ClientSecretRequired { error }` | A pre-registered OAuth `client_id` exists but the `client_secret` is missing from settings or keychain. | Warning | Supply the secret. | lines 60-64 |
| `Authenticating` | The browser OAuth flow is in progress, waiting on the redirect callback (loopback HTTP server on an ephemeral port). | Info | Complete it in the browser. | lines 65-67; `authenticate_server` doc comment at `crates/project/src/context_server_store.rs:1238-1250` |

## Not established

- Zed's collaboration server (`crates/collab`) HTTP statuses are not covered: the
  server's route table was not read for this table, and no public status list exists.
- The `zed --dev-server-token` and `zed --debug-state` paths' failure modes were not
  exercised; no error strings beyond the ones above are documented in the source.
- The exact clap usage-error exit code (2) is clap's documented behaviour, not a Zed
  constant; Zed pins clap only through the workspace `Cargo.toml`.
- No live HTTP probes were run against any provider from this host, so every provider
  status row above is source-derived, not observed.

Cite the source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.