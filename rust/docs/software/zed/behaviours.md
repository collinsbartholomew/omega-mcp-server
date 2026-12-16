# Zed — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** config resolution and precedence, malformed-config
handling, retry/timeout/concurrency, session/state handling, provider-key
behaviour, rate-limit handling, streaming, MCP registration, and every other
documented scenario — read from Zed's own source (commit
`3c13985892fd12d6d262cc60500da974f4240baa`, 2026-12-13 19:42:29 +0000) and from
Zed's in-repo docs (`docs/src/**`, published at zed.dev/docs). Paths are relative
to that repo root.

## Configuration resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| User settings path | `~/.config/zed/settings.json` on macOS **and** Linux (`$XDG_CONFIG_HOME/zed/settings.json`), `%APPDATA%\Zed\settings.json` on Windows. JSON with `//` comments allowed. | This is the file the port must write. | `crates/paths/src/paths.rs:264-268` (`config_dir().join("settings.json")`), `config_dir()` at 122-142; `docs/src/configuring-zed.md` |
| macOS config dir is `~/.config/zed`, **not** `~/Library/Application Support/Zed` | `config_dir()` falls back to `home_dir()/.config/zed` on every non-Windows, non-Linux/FreeBSD platform, i.e. macOS. Only *data* lives in `~/Library/Application Support/Zed`. | A port that writes the macOS path from the README lands in a directory Zed never reads. | `crates/paths/src/paths.rs:64-65` (doc comment: "On macOS, this is `~/.config/zed`"), 139-141 |
| Project settings | `.zed/settings.json` in the project root, plus settings files in subdirectories for finer control (`local_settings_file_relative_path()` = `.zed/settings.json`). | Project layer overrides user layer for that project only. | `crates/paths/src/paths.rs:419-423`; `docs/src/configuring-zed.md` ("Project settings take precedence over user settings for that project only") |
| Global (server) settings | `global_settings.json` in the config dir, merged above user settings. | Wins over user settings. | `crates/paths/src/paths.rs:270-274`; `crates/settings/src/settings_store.rs:1407` |
| Full precedence order | `default_settings` → `extension_settings` → `global_settings` → `user_settings` (profile-aware) → `server_settings` → local/project settings, applied in `recompute_values`. Objects merge key-by-key; lists replace (see `merge_from` semantics). | Determines which value wins when the same key appears in several files. | `crates/settings/src/settings_store.rs:1404-1423`; layer narrative in `docs/src/configuring-zed.md` ("Later layers override earlier ones. For object settings … properties merge rather than replace entirely.") |
| Settings profiles | A user settings file may contain a `profiles` section; selecting one makes its values replace/merge on top of user settings (`for_profile`), and a profile whose base is not `User` suppresses the plain user settings layer. | Same key can resolve differently per active profile. | `crates/settings/src/settings_store.rs:1409-1421`; default `settings profile selector: toggle` action in `assets/settings/default.json` |
| Per-release-channel and per-OS overrides | Top-level `nightly`/`preview`/`dev`/`stable` and `macos`/`linux`/`windows` keys are folded in **for default settings up front** and for user settings at merge time. | The same `settings.json` yields different values on different channels/OSes. | `crates/settings/src/settings_store.rs:981-996` (`parse_default_settings`), 1415-1416; `docs/src/configuring-zed.md` ("Per-Release Channel Overrides") |
| Hot reload | `settings.json` and `global_settings.json` are watched through `watch_config_file` (a canonicalized-path watcher that also fires on parent-dir symlink changes and on `Rescan`); every change re-parses and calls `cx.refresh_windows()`. A removed file sends an empty string (i.e. resets to defaults). | A written config takes effect without a restart. | `crates/settings/src/settings_store.rs:355-405`; `crates/settings/src/settings_file.rs:174-283` |
| Backup on rewrite | `settings_backup.json` and `keymap_backup.json` exist next to the live files in the config dir. | Write path is safe; a previous file is preserved. | `crates/paths/src/paths.rs:270-280` |
| VS Code / Cursor settings import | `import_vscode_settings` maps VS Code keys into Zed settings (e.g. `mcp` → `context_servers`, `window.title` → `window_title_format`); `vscode_settings_file_paths()` and `cursor_settings_file_paths()` locate the source, honouring `VSCODE_PORTABLE`/`VSCODE_APPDATA`. | A machine may already carry equivalent settings from another client. | `crates/settings/src/vscode_import.rs` (import table), `crates/paths/src/paths.rs:475-512` |

## Malformed / unparseable config

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| A bad layer does not clear the setting | On `ParseStatus::Failed` the parse result is stored in `file_errors`, and the previously good `SettingsContent` stays in the store; only successful parses replace it. | A malformed file silently keeps old behaviour — never assume the file on disk is what is in effect. | `crates/settings/src/settings_store.rs:822-853`, `set_user_settings` 985-1010 |
| Empty file means defaults | `load_settings` returns the initial-user-settings content when `settings.json` is absent (NotFound), and `set_user_settings` treats empty content as `{}`. | Deleting the file resets everything to defaults. | `crates/settings/src/settings_store.rs:547-560`, `parse_and_migrate_zed_settings` 828-829 |
| Migration failure falls back to the old text | If `migrator::migrate_settings` errors, Zed parses the *unmigrated* string, so pre-migration keys keep working and the error is reported as `Failed to migrate settings`. | Version skew is tolerated, not fatal. | `crates/settings/src/settings_store.rs:831-846` |
| Updates refuse to run on unparseable text | `edits_for_update_inner` fails with `"Settings file could not be parsed. Fix syntax errors before updating."` after logging `Failed to parse settings for update: {error}`. | A UI/settings-file write is blocked until the file is hand-fixed. | `crates/settings/src/settings_store.rs:918-923` |
| Atomic write with canonicalization | Writes go through `fs.atomic_write`; if `settings.json` exists it is canonicalized first (`Failed to canonicalize settings path`), otherwise written directly. | Symlinked configs are followed rather than replaced. | `crates/settings/src/settings_store.rs:574-600` |
| Unknown keys are ignored, not rejected | `SettingsContent` deserialization is per-key optional (`Option` fields everywhere in `AllLanguageModelSettings::from_settings`, with `unwrap_or_default`); there is no strict/deny-unknown mode. | Extra keys never break a write; typos silently do nothing. | `crates/language_models/src/settings.rs:54-120` |

## Provider keys

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Keychain, not settings | Keys saved through the UI are stored in the system keychain, not in `settings.json`. | A written `settings.json` must never contain a key. | `docs/src/ai/use-api-access.md` ("Keys saved through Zed are stored in the system keychain, not in `settings.json`") |
| Env var beats keychain | Non-empty env vars take precedence over keychain values; to stop using a key from an env var you must unset it and restart Zed. | The env is the highest-priority key source. | `docs/src/ai/use-api-access.md`; `ApiKeyState::load_if_needed` / `ApiKey::from_env` in `crates/language_model/src/api_key.rs:222-300` |
| The env var names | `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GEMINI_API_KEY` (falling back to `GOOGLE_AI_API_KEY`), `MISTRAL_API_KEY`, `DEEPSEEK_API_KEY`, `XAI_API_KEY`, `OPENCODE_API_KEY`, `OPENROUTER_API_KEY`, `VERCEL_AI_GATEWAY_API_KEY`, `OLLAMA_API_KEY`, `LMSTUDIO_API_KEY`. | These are the only first-party env keys. | `docs/src/ai/use-api-access.md` table; constants in `crates/language_models/src/provider/{anthropic.rs:44,open_ai.rs:40}` |
| OpenAI-compatible env var is derived | `<PROVIDER_ID uppercased, non-alphanumerics → _>_API_KEY`, e.g. provider id `my-gateway` ⇒ `MY_GATEWAY_API_KEY`. | Custom gateways get a deterministic env key. | `docs/src/ai/use-api-access.md` ("OpenAI-compatible provider environment variables are generated from the configured provider ID as upper snake case plus `_API_KEY`") |
| Missing key surfaces as `NoApiKey`, never retried | `LanguageModelCompletionError::NoApiKey { provider }` renders `missing {provider} API key`; `retry_strategy_for` returns `None` for it. | An unauthenticated turn fails immediately; no backoff loop. | `crates/language_model_core/src/language_model_core.rs:233-234`, 434-460; `crates/agent/src/thread.rs:5033` |
| Reserved headers cannot be overridden | Headers Zed manages (`Authorization`, `Content-Type`, `Accept`, `X-Api-Key`, `Anthropic-Version`, provider auth headers) are ignored **with a warning** when set in `custom_headers`. | A custom gateway needing a different auth scheme must be configured another way. | `docs/src/ai/use-api-access.md` ("ignored with a warning if you try to override them"); `RESERVED_HEADER_NAMES` in `crates/language_models/src/provider/anthropic.rs` and the `custom_headers_from` filter in `crates/language_models/src/settings.rs:44-53` |
| Remote projects keep local credentials | In SSH/dev-container projects, keychain keys are read from the **local** machine and provider env vars from the **local** Zed process. | A remote host's own env vars are not used for LLM auth. | `docs/src/ai/use-api-access.md` ("Remote Projects") |

## Rate limits, retries, backoff

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Local concurrency cap: 16 per model | `DEFAULT_MODEL_CONCURRENCY = 16`; one `RateLimiter` (an `async_lock::Semaphore`) per model id, shared by threads, subagents and summaries. It bounds in-flight requests only — it does not emulate provider quotas. | 17 parallel requests to the *same* model queue locally rather than hitting the provider. | `crates/language_model_core/src/rate_limiter.rs:14-56` |
| Auto-retry is on for non-Zed-cloud providers | `handle_completion_error`: `auto_retry = true` unless `model.provider_id() == ZED_CLOUD_PROVIDER_ID`, where it requires a `Plan`. | Zed-cloud turns without a plan surface the error instead of looping. | `crates/agent/src/thread.rs:3779-3786` |
| Retry budget: 4 attempts | `MAX_RETRY_ATTEMPTS = 4` with `RetryStrategy::ExponentialBackoff`. | Up to 4 retries per turn for transient errors. | `crates/agent/src/thread.rs:187-212` |
| Exponential backoff 5s → 40s | `INITIAL_BACKOFF = 5s`, `MAXIMUM_BACKOFF = 40s`, doubling (5, 10, 20, 40, capped), plus up to **10% jitter** (`MAXIMUM_RETRY_JITTER_FRACTION = 0.1`). | A provider that sends no `Retry-After` gets 5-40s waits. | `crates/language_model_core/src/language_model_core.rs:519-533`; `crates/agent/src/agent.rs:75-87` |
| Provider `Retry-After` wins | If the rejection carries `retry_after`, Zed switches to `FixedDelay { delay: retry_after, max_attempts: 4 }`. | Honour the provider's number, not Zed's backoff. | `crates/agent/src/thread.rs:5014-5025` |
| Transport errors: fixed 5s, 3 attempts | `ApiReadResponseError`, `HttpSend`, `DeserializeResponse` ⇒ `FixedDelay { 5s, 3 }`. | Short, bounded retries for plumbing failures. | `crates/agent/src/thread.rs:5026-5031` |
| Serialization/serialization-body/stream-end errors: 1 attempt | `SerializeRequest`, `BuildRequestBody`, `StreamEndedUnexpectedly` ⇒ `FixedDelay { 5s, 1 }`. | A single quick retry. | `crates/agent/src/thread.rs:5035-5040` |
| Never retried | `NoApiKey`, `DataRetentionConsentRequired`, and any `ProviderRejection` whose `is_transient()` is false — including `PaymentRequired` even when it arrived on a 429, plus `InvalidRequest`, `Authentication`, `Permission`, `PromptTooLarge`, `ContentPolicy`, `EndpointNotFound`, `Conflict`, `ModelUnavailable`, `Other`. | These must be treated as terminal by the caller. | `crates/language_model_core/src/language_model_core.rs:434-460`, `crates/agent/src/thread.rs:5007-5013` |
| OpenAI 404 counts as transient | `is_retryable_provider_status` treats `408`, `425`, `429` and any 5xx as retryable for every provider, and additionally `404` **only** for the OpenAI provider. | A 404 on a non-OpenAI provider is terminal. | `crates/language_model_core/src/language_model_core.rs:507-517` |
| Anthropic rate-limit headers are read, not just `Retry-After` | `RateLimitInfo::from_headers` parses `retry-after` (integer seconds only) plus `anthropic-ratelimit-{requests,tokens,input-tokens,output-tokens}-{limit,remaining,reset}` (reset is RFC 3339). If no rate-limit header is present at all, all fields are `None`. | A 429 with `retry-after` becomes `RateLimit{retry_after}` even if the body says something else. | `crates/anthropic/src/anthropic.rs:689-772` |
| Cancellation during a retry wait | The retry loop watches a cancellation channel and exits if the turn is cancelled while waiting. | A cancelled turn stops spending retries. | `crates/agent/src/thread.rs:3511-3517` |
| Retry telemetry accumulates | Telemetry is preserved across retries so the retry count keeps accumulating instead of resetting per attempt. | Diagnostics stay accurate. | `crates/agent/src/thread.rs:3536` |
| Context-compaction retry is separate | Auto-compaction failure wraps as `"Automatic context compaction failed"`; the strategy still uses the same attempt counter. | Compaction and completion retries share the budget. | `crates/agent/src/thread.rs:3168-3176` |

## Timeouts and HTTP transport

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Connect timeout 10s | `reqwest::Client::builder()` sets `connect_timeout(10s)`, `tcp_keepalive(30s)`, `pool_idle_timeout(30s)`, `http2_keep_alive_interval(15s)`, `http2_keep_alive_timeout(10s)`, `http2_keep_alive_while_idle(true)`. Rustls TLS only. | A provider socket that never connects fails in 10s. | `crates/reqwest_client/src/reqwest_client.rs:33-50` |
| Per-request timeout via `RequestTimeout` | `RequestTimeout` in the request's extensions is applied with `request_builder.timeout(...)`; the default client is built with **no** read timeout (`read_timeout: None`). | Provider calls have no overall deadline by default — a hung provider hangs the turn (subject to the local semaphore). | `crates/reqwest_client/src/reqwest_client.rs:46-47, 286-287`; doc comment on `proxy_user_agent_and_read_timeout` (idle read timeout resets per chunk; macOS clock pauses during sleep) |
| Proxy from settings + `NO_PROXY` | `proxy_user_agent_and_read_timeout` sets `reqwest::Proxy::all` and `proxy.no_proxy(reqwest::NoProxy::from_env())`; a bad proxy URL logs `Failed to parse proxy URL '{}': ...` and the client runs unproxied. | Proxy misconfiguration degrades silently. | `crates/reqwest_client/src/reqwest_client.rs:89-120` |
| MCP context-server tool timeout: 60s | `context_server_timeout` defaults to **60** seconds and is per-server overridable (`"timeout": 120` in the server's config). | An MCP tool call is cut off at 60s by default. | `assets/settings/default.json:3033-3045`; `crates/project/src/project_settings.rs:823` (`unwrap_or(60)`), `crates/project/src/context_server_store.rs:1224-1235` |
| Agent debugger timeout 2000 (ms) | `debugger.timeout: 2000` in default settings — unrelated to LLM but part of the same file. | No effect on model routing. | `assets/settings/default.json` (`"timeout": 2000` under `debugger`) |

## Streaming behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Streaming is the default path | Providers are called through `stream_completion` (`anthropic.rs`, `open_ai.rs`) returning `futures::BoxStream<Result<Event, _>>`. | Errors can arrive mid-stream; a partially rendered answer is normal. | `crates/language_models/src/provider/anthropic.rs:242`, `crates/language_models/src/provider/open_ai_compatible.rs` (imports `stream_completion`) |
| Background stream buffer of 32 | `stream_in_background` uses `async_channel::bounded(32)` on the background executor, deliberately avoiding a `futures::channel::mpsc` sender that traps on the browser main thread. | Slow consumers back-pressure after 32 buffered events. | `crates/language_model/src/language_model.rs:29-58` |
| Mid-stream failures are first-class | `CompletionRequestStatus::Failed { code, message, request_id, retry_after }` becomes a `LanguageModelCompletionError` through `from_cloud_failure` — including `upstream_http_error` bodies that carry an `upstream_status` JSON field. | A stream that dies halfway is retried exactly like a synchronous failure. | `crates/language_model_core/src/language_model_core.rs:132-147`, 311-384 |
| Events carry structured signals | `Queued{position}`, `Started`, `Stop(StopReason)`, `Text`, `Thinking{text,signature}`, `RedactedThinking`, `ToolUse`, `ToolUseJsonParseError{id,tool_name,raw_input,json_parse_error}`, `StartMessage`, `ReasoningDetails`, `UsageUpdate`, `Compaction(CompactionUpdate)`, `InputTransformations`. | The port's event mapper must reproduce all of them; `ToolUseJsonParseError` means a malformed tool call still reaches the model as an error result. | `crates/language_model_core/src/language_model_core.rs:39-88`; `handle_tool_use_json_parse_error_event` in `crates/agent/src/thread.rs:3850+` |
| Streamed JSON is repaired | `fix_streamed_json` strips incomplete trailing escapes so partial tool arguments still parse. | A truncated stream can still yield a usable tool call. | `crates/language_model_core/src/util.rs` (`fix_streamed_json`, with tests) |
| `Queue` position is surfaced | Zed-cloud streams can report `Queued{position}`, which Zed renders. | A provider-side queue is not an error. | `crates/language_model_core/src/language_model_core.rs:40-42, 133-136` |

## Concurrency, subagents, compaction

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| 16 concurrent requests per model, shared | One limiter per model id across threads, subagents and summaries. | Fan-out to the same model is capped, not unlimited. | `crates/language_model_core/src/rate_limiter.rs:14-56` |
| Subagents are depth-tracked | `SubagentContext { parent_thread_id, depth }` with `SubagentOutcome { entry_count, stop_reason }` persisted per run. | Parent/child turns share the model limiter. | `crates/agent/src/thread.rs:140-169` |
| Auto-compaction at 90% by default | `agent.auto_compact.enabled: true`, `threshold: "90%"`; threshold may be a percentage, an absolute token count, or a negative remaining-tokens value; `0` is invalid. | A long thread is compacted before the context window is hit, changing what tokens are sent. | `assets/settings/default.json` (`"auto_compact"` block); `MIN_COMPACTION_CONTEXT_WINDOW = 80_000` in `crates/agent/src/thread.rs:121-127` |
| Compaction is skipped for small models | Models with a context window under 80k tokens keep no headroom for a compaction pass; the UI warns instead. | Small-context models never get auto-compacted. | `crates/agent/src/thread.rs:121-127` (doc comment) |
| Retained user-message budget | `COMPACTION_RETAINED_USER_MESSAGES_BYTE_BUDGET = 80_000` bytes (~20k tokens) of the last user messages survive compaction (1 token ≈ 4 bytes heuristic). | Older user instructions can drop out of context. | `crates/agent/src/thread.rs:128-129` |
| Refusal fallback | On a provider-reported refusal Zed retries once with a fallback model (`Refusal fallback: retrying with {fallback id}`, `attempt: 1, max_attempts: 1`). | A refusal can silently change which model serves the turn. | `crates/agent/src/thread.rs:3392-3401` |
| Tool/agent profiles | `agent.profiles.<name>` with a `tools` map and `enable_all_context_servers`, selectable via `agent.default_profile` (default `write`). The `Ask` profile disables context servers by default. | Which tools are available changes per profile, which changes what a routing layer must supply. | `assets/settings/default.json:1316-1380`; `docs/src/ai/agent-profiles.md` |

## Sessions / state

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Data dir override | `--user-data-dir DIR` sets *all* user data (databases, extensions, logs) and must be resolved before any path call; `set_custom_data_dir` panics if called after `data_dir()`/`config_dir()`. | Two processes with different `--user-data-dir` do not share state. | `crates/zed/src/main.rs:277-286`; `crates/paths/src/paths.rs:104-118` |
| Derived dirs | `data_dir()` macOS `~/Library/Application Support/Zed`, Linux `$XDG_DATA_HOME/zed`, Windows `%LOCALAPPDATA%\Zed`; `database_dir()` = `data_dir()/db`; `logs_dir()`, `state_dir()`, `temp_dir()` (Flatpak-aware via `FLATPAK_XDG_*`). | Backups/logs live next to the config dir on macOS only by convention. | `crates/paths/src/paths.rs:144-260` |
| Project trust gates settings | `session.trust_all_worktrees` (default `false`): untrusted projects do not get project settings, language servers or MCP servers applied automatically. | An untrusted checkout silently ignores its `.zed/settings.json`. | `assets/settings/default.json` (`"trust_all_worktrees": false` with the comment "When trusted, project settings are synchronized automatically, language and MCP servers are downloaded and started automatically.") |
| Worktree-level `disable_ai` | `project.disable_ai` is OR-merged across every local settings layer into the global value, so *any* project can disable AI globally in the UI. | A single repo can turn AI off for the whole editor. | `crates/settings/src/settings_store.rs:1425-1434, 1442-1471` |

## MCP / context-server registration (Zed's extension point)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| `context_servers` map | Top-level `context_servers: { "<id>": { command, args, env } \| { url, headers } }` in `settings.json` (empty by default). Local servers get a `command`/`args`/`env`; remote servers a `url` and optional `headers`. | This is the file-level channel for registering an MCP server. | `assets/settings/default.json:3044-3045` (`"context_servers": {}`); `docs/src/ai/mcp.md` examples |
| Remote auth prompt | When a remote server has no configured `Authorization` header, Zed runs the standard MCP OAuth flow (loopback callback server, browser redirect, tokens in the keychain) and then restarts the server with the new token. | A remote MCP server can be made to work without a key in the file. | `docs/src/ai/mcp.md` (note), `crates/project/src/context_server_store.rs:52-68, 1238-1250` |
| Per-profile tool gating | `agent.profiles.<name>.enable_all_context_servers` and `agent.profiles.<name>.context_servers.<id>.tools` select which MCP tools the agent may call. | An MCP server can be registered but effectively off. | `docs/src/ai/mcp.md`, `docs/src/ai/agent-profiles.md`; example in `assets/settings/default.json:1353` (Ask profile leaves `enable_all_context_servers` commented out) |
| Server status surface | `Starting` / `Running` ("Server is active") / `Stopped` / `Error(text)` / `AuthRequired` (401) / `ClientSecretRequired{error}` / `Authenticating`. | An MCP failure is not an LLM failure; do not fold them together. | `crates/project/src/context_server_store.rs:52-86`; `docs/src/ai/mcp.md` |

## Environment

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| CLI-launched Zed inherits the shell env; launcher-launched Zed spawns a login shell | When started from the CLI (`zed`), Zed inherits the surrounding shell's variables. When started from the Dock/launcher, Zed spawns a login shell in `$HOME` and adopts that environment for the whole process, plus a **second** login shell per project whose environment is *not* put on the process (it is used only for tasks/terminals/LSPs). | Whether `ANTHROPIC_API_KEY` reaches Zed depends on how Zed was launched — a routing port must not assume the exporting shell is Zed's parent. | `docs/src/environment.md` ("Where does Zed get its environment variables from?"), Zed 0.152.0+ note |
| `ZED_ASKPASS_SOCKET` | The CLI checks it before argument parsing and switches to netcat/askpass mode (also `--askpass`). | A stray socket env var changes the process's whole behaviour. | `crates/cli/src/main.rs:466-472` |
| Flatpak redirection | `FLATPAK_XDG_CONFIG_HOME/_DATA_HOME/_STATE_HOME/_CACHE_HOME` override each path category on Linux. | Config can land outside `~/.config/zed` in a Flatpak sandbox. | `crates/paths/src/paths.rs:131, 153, 177, 209` |

## Not established

- Zed's collaboration/collab server endpoints, auth, and websocket reconnect policy were not
  read for this table.
- No live probe of any provider was performed from this host, so all retry/timeout values are
  source readings rather than observations.
- `crates/language_models/src/provider/bedrock.rs` (6.6k lines), `ollama.rs`, `lmstudio.rs`,
  `llama_cpp.rs`, `google.rs`, `mistral.rs`, `open_router.rs`, `vercel_ai_gateway.rs`,
  `copilot_chat.rs`, `cloud.rs`, `opencode.rs` were skimmed only for the shared error/retry
  paths; provider-specific quirks (e.g. Ollama's per-provider retry button in the settings UI,
  Bedrock's authentication methods/guardrails) are not itemised here.