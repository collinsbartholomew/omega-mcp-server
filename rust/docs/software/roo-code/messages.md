# Roo Code — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Interpretation used

Roo Code's message surface has four parts, all verified in the source at commit
`b867ec9` (2026-05-15):

1. **CLI stderr strings**, all prefixed `[CLI]` — `apps/cli/src/commands/cli/run.ts`,
   `apps/cli/src/index.ts` (the `roo` binary's own words);
2. **Relayed provider errors** — the `<status>\n<message>` envelope plus the
   per-HTTP-status UI text in `webview-ui/src/i18n/locales/en/chat.json`
   (`apiRequest.errorMessage.*`) and `src/i18n/locales/en/common.json`
   (`errors.api.*`);
3. **Settings import/export and storage messages** — `src/core/config/importExport.ts`,
   `src/utils/storage.ts`, `src/utils/autoImportSettings.ts`;
4. **Provider-handler words** — `src/api/index.ts`,
   `src/api/providers/base-openai-compatible-provider.ts`,
   `src/api/providers/utils/error-handler.ts`,
   `src/core/config/ProviderSettingsManager.ts`.

All strings below are verbatim from the en-locale files or source literals;
`{{...}}` marks i18n interpolation slots.

## CLI exit-path messages (exit 1 unless noted)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 1 | `[CLI] Error: Prompt file does not exist: <path>` | `--prompt-file` target missing | Fix the path or drop the flag | `apps/cli/src/commands/cli/run.ts:63` |
| 1 | `[CLI] Error: --create-with-session-id requires a non-empty session id` | Empty string passed | Pass a UUID | `run.ts:76` |
| 1 | `[CLI] Error: --session-id requires a non-empty session id` | Empty string passed | Pass a UUID | `run.ts:81` |
| 1 | `[CLI] Error: --create-with-session-id must be a valid UUID session id` | Not a UUID | Pass a UUID | `run.ts:86` |
| 1 | `[CLI] Error: --session-id must be a valid UUID session id` | Not a UUID | Pass a UUID | `run.ts:91` |
| 1 | `[CLI] Error: cannot use --create-with-session-id with --session-id/--continue` | Conflicting resume flags | Choose one mode | `run.ts:96` |
| 1 | `[CLI] Error: cannot use --session-id with --continue` | Conflicting resume flags | Choose one mode | `run.ts:101` |
| 1 | `[CLI] Error: cannot use prompt or --prompt-file with --session-id/--continue` | Prompt + resume are exclusive | Drop the prompt when resuming (usage hint follows: `[CLI] Usage: roo [--session-id <session-id> | --continue] [options]`) | `run.ts:106-107` |
| 1 | `[CLI] Error: Invalid consecutive mistake limit: <n>; must be a non-negative integer` | Bad `--consecutive-mistake-limit` | Pass an integer ≥ 0 (0 disables the limit) | `run.ts:135-137`; flag doc at `run.ts` option `--consecutive-mistake-limit` (`apps/cli/src/index.ts:47-51`) |
| 1 | `[CLI] Error: Invalid provider: <p>; must be one of: anthropic, openai-native, gemini, openrouter, vercel-ai-gateway` | Provider outside `supportedProviders` | Use one of the five listed | `run.ts:176-178`; list at `apps/cli/src/types/types.ts:4-10` |
| 1 | `[CLI] Error: No API key provided. Use --api-key or set the appropriate environment variable.` followed by `[CLI] For <provider>, set <ENV>` | No key from flag or env | Provide `--api-key` or the env var: `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `GOOGLE_API_KEY`, `OPENROUTER_API_KEY`, `VERCEL_AI_GATEWAY_API_KEY` | `run.ts:186-187`; env map `apps/cli/src/lib/utils/provider.ts:5-15` |
| 1 | `[CLI] Error: Workspace path does not exist: <path>` | `-w/--workspace` target missing | Fix the path | `run.ts:193` |
| 1 | `[CLI] Error: Invalid reasoning effort: <e>, must be one of: unspecified, disabled, none, minimal, low, medium, high, xhigh` | Bad `-r/--reasoning-effort` | Use a listed value | `run.ts:198-200`; list built in `apps/cli/src/types/constants.ts:10` |
| 1 | `[CLI] Error: Invalid output format: <f>; must be one of: text, json, stream-json` | Bad `--output-format` | Use a listed value | `run.ts:208-210` |
| 1 | `[CLI] Error: --output-format requires --print mode` (+ `[CLI] Usage: roo --print --output-format json`) | Non-text format without `-p` | Add `--print` | `run.ts:216-217` |
| 1 | `[CLI] Error: --stdin-prompt-stream requires --print mode` | Missing `-p` | Add `--print` | `run.ts:222` |
| 1 | `[CLI] Error: --signal-only-exit requires --stdin-prompt-stream` | Wrong combination | Add `--stdin-prompt-stream` | `run.ts:228` |
| 1 | `[CLI] Error: --stdin-prompt-stream requires --output-format=stream-json` | Wrong format | Use `stream-json` | `run.ts:234` |
| 1 | `[CLI] Error: --stdin-prompt-stream requires piped stdin` | TTY stdin | Pipe stdin | `run.ts:240` |
| 1 | `[CLI] Error: cannot use positional prompt or --prompt-file with --stdin-prompt-stream` | Conflicting prompt sources | Send prompts via stdin commands | `run.ts:248` |
| 1 | `[CLI] Error: --create-with-session-id is not supported with --stdin-prompt-stream` (hint: `[CLI] Use per-request "taskId" in stdin start commands instead.`) | Unsupported combination | Use per-request `taskId` | `run.ts:254-255` |
| 1 | `[CLI] Error: no prompt provided` (with `[CLI] Usage: roo --print [options] <prompt>` and the stdin-control usage line) | Print mode without prompt | Pass a prompt or use stdin control mode | `run.ts:276-280` |
| 1 | `[CLI] Error: prompt is required in non-interactive mode` (hints: `roo <prompt> [options]`, `Run without -p for interactive mode`) | No TTY and no prompt | Pass a prompt or drop `-p` | `run.ts:282-284` |
| warn | `[CLI] Warning: ignoring --terminal-shell "<path>" (<reason>)` | Shell failed validation | Shell setting ignored; run continues | `run.ts:146-148` |
| warn | `[CLI] TUI disabled (no TTY support), falling back to print mode` | No TTY | Non-interactive fallback; not fatal | `run.ts:291` |
| 1 | `[CLI] Failed to start TUI: <message>` (+ stack) | TUI bootstrap threw | Check the printed stack | `run.ts:316-320` |
| 1 | `[CLI] Error: <message>` (runtime failures; stack follows; in json/stream-json mode the same text is emitted as `{"type":"error","id":<ts>,"content":"<msg>"}` on stdout instead) | Task loop/uncaught error | Parse stderr — or the JSON error event under `--output-format json` | `run.ts:343-354,429,450` |
| 0/1 | `[CLI] Error: <message>` | `list …` / `upgrade` subcommand failed (success exits 0 silently) | Read stderr | `apps/cli/src/index.ts:80-84,92-94` |
| 130/143 | `\n[CLI] Received SIGINT, shutting down...` / `\n[CLI] Received SIGTERM, shutting down...` | Signal shutdown | None — graceful teardown follows | `run.ts:477` |
| parked | `[CLI] Task loop completed (--signal-only-exit active; waiting for SIGINT/SIGTERM).` / `…Task loop failed…` | `--signal-only-exit` park | Send SIGINT/SIGTERM to exit | `run.ts:457,531,548` |

## Relayed provider errors — per HTTP status (verbatim en-locale text)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| (envelope) | `"<status>\n<message>"` (first line = status for `parseInt(text.substring(0,3))`, remainder = detail in `errorDetails`) | Retry/backoff message payload | Read the status from line 1, the detail after it | `src/core/task/Task.ts:4302-4316`; parser `webview-ui/src/components/chat/ChatRow.tsx:1104-1105` |
| (title) | `Provider Error {{code}}` | Error-row header | — | `webview-ui/src/i18n/locales/en/chat.json` `apiRequest.errorTitle` |
| (title) | `API Request Failed` | Generic retry header when no code parses | — | `chat.json` `apiRequest.failed`; used at `ChatRow.tsx:1100` |
| (title) | `API Streaming Failed` | Mid-stream failure | Cancel the task; a mid-stream failure cannot be retried in place | `chat.json` `apiRequest.streamingFailed`; rendered as `ErrorRow type="api_failure"` in the `api_req_started` branch, `ChatRow.tsx:1084-1095` |
| (title) | `API Request Cancelled` | User abort | — | `chat.json` `apiRequest.cancelled` |
| (title) | `Rate limiting` | Configured client-side wait (not an error) | — | `chat.json` `apiRequest.rateLimitWait`; payload `{"seconds": N}` parsed at `ChatRow.tsx:1151-1162` |
| 400 | `The provider couldn't process the request as made. Stop the task and try a different approach.` | Malformed request (note: 400 with context-length patterns is instead treated as context-window-exceeded and auto-retried) | Stop and change approach | `chat.json` `apiRequest.errorMessage.400`; classification `src/core/context/context-management/context-error-handling.ts` |
| 401 | `Couldn't authenticate with provider. Please check your API key configuration.` | Bad/missing key | Fix the key/profile | `chat.json` `apiRequest.errorMessage.401` |
| 402 | `You seem to have run out of funds/credits in your account. Go to your provider and add more to continue.` | Credits exhausted | Top up | `chat.json` `apiRequest.errorMessage.402` |
| 403 | `Unauthorized. Your API key is valid, but the provider refused to complete this request.` | Scope/permission refusal | Check permissions, not rate limits | `chat.json` `apiRequest.errorMessage.403` |
| 429 | `Too many requests. You're being rate-limited by the provider. Please wait a bit before your next API call.` | Provider rate limit | Wait; the client also honours `RetryInfo.retryDelay` before this display | `chat.json` `apiRequest.errorMessage.429`; retry-info logic `src/core/task/Task.ts:4287-4295` |
| 500 | `Provider server error. Something is wrong on the provider side, there's nothing wrong with your request.` | Upstream fault | Retry after backoff | `chat.json` `apiRequest.errorMessage.500` |
| (network) | `Connection error. Make sure you have a working internet connection.` | No status; connection-class failure | Check connectivity | `chat.json` `apiRequest.errorMessage.connection` |
| (unknown) | `Unknown API error. Please report this on GitHub.` (+ `docsURL` = `https://github.com/RooCodeInc/Roo-Code/issues/new?template=bug_report.yml`) | Unmapped status or non-numeric error | File a bug report | `chat.json` `apiRequest.errorMessage.unknown`; `ChatRow.tsx:1117-1121` |
| (retry tag) | `<retry_timer>N</retry_timer>` appended inside the message text, stripped before display and rendered as an `Ns` countdown | The in-flight backoff countdown | — | `src/core/task/Task.ts:4325`; regex strip `ChatRow.tsx:1127-1129` |
| (other) | `API request failed ({{status}})` | Common API-error wrapper | — | `src/i18n/locales/en/common.json` `errors.api.apiRequestFailed` |
| (key) | `API key contains invalid characters.` | OpenAI-SDK ByteString conversion failure on the key | Replace the key | `src/i18n/locales/en/common.json` `errors.api.invalidKeyInvalidChars`; trigger `src/api/providers/utils/error-handler.ts:63-66` |
| mini max | `<providerName> API Error (<base_resp.status_code>): <base_resp.status_msg or "Unknown error">` | MiniMax-style error carried inside a 200 stream chunk | Treat as hard error mid-stream | `src/api/providers/base-openai-compatible-provider.ts:135-139,240-244` |
| openai-compat | `<ProviderName> completion error: <original message>` | Wrapped SDK error (non-Error objects get the same prefix with `String(error)`) | Read the tail for the provider's own words | `src/api/providers/utils/error-handler.ts:69-72,96-97` |
| anthropic-style | `Anthropic completion error: …` / `Anthropic streaming error: …` (via `messagePrefix`) | Same wrapper, prefix from the call site | — | `error-handler.ts:37-47` (docstring examples) |

## Settings, storage and profile messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| import | `Settings imported successfully.` | Import succeeded with no warnings | — | `src/i18n/locales/en/common.json` `info.settings_imported`; shown at `src/core/config/importExport.ts:334` |
| import (warn) | `Settings imported successfully. <N profile(s) had issues during import.> See Developer Tools console for details.` | Import succeeded but some profiles were repaired/skipped | Inspect warnings in the console | `importExport.ts:327-332` |
| import | `Profile "<name>": Invalid provider "<x>" was removed. Please reconfigure this profile.` | Unknown `apiProvider` stripped during import | Reconfigure the profile | `importExport.ts:57` |
| import | `Profile "<name>" was skipped: <path>: <message>, …` | Profile failed `providerSettingsWithIdSchema.safeParse` | Fix the offending fields | `importExport.ts:110-114` |
| import | `No valid profiles could be imported:\n<warning lines>` | Nothing valid in the file | Fix the file; check the joined warnings | `importExport.ts:118-123` |
| import | `Profile "<x>" was not available; defaulting to "<y>".` | Imported `currentApiConfigName` missing; falls back to first valid profile | — | `importExport.ts:133-136`; fallback order `:125-141` |
| import | `Settings import failed: <error>.` | Whole-file failure (zod issues flattened as `[<path>]: <message>` lines) | Parse the bracketed paths | `common.json` `errors.settings_import_failed`; shown `importExport.ts:337`; zod format `:188-192` |
| import (file dialog) | `User cancelled file selection` | Dialog cancelled | — | `importExport.ts:217` |
| import (auto) | `[AutoImport] No auto-import settings path specified, skipping auto-import` / `[AutoImport] Checking for settings file at: <path>` / `[AutoImport] Settings file not found at <path>, skipping auto-import` / `[AutoImport] Successfully imported settings from <path>` / `[AutoImport] Failed to import settings: <error>` / `[AutoImport] Unexpected error during auto-import: <error>` | OutputChannel trace of `roo-cline.autoImportSettingsPath` handling (~ and relative paths resolved against home) | — | `src/utils/autoImportSettings.ts:25,31,35,47,54,61`; resolve `:71-85` |
| import (auto, warn) | `Failed to auto-import RooCode settings: {{error}}` | Warning toast; activation continues | — | `common.json` `warnings.auto_import_failed`; `autoImportSettings.ts:57` |
| import (auto, info) | `RooCode settings automatically imported from {{filename}}` | Success toast | — | `common.json` `info.auto_import_success`; `autoImportSettings.ts:50-52` |
| import (file access) | `Cannot access file at path "<path>": <message>` | `fs.access(F_OK|R_OK)` failed | Fix path/permissions | `importExport.ts:308-311` |
| storage | `Custom storage path "<path>" is unusable, will use default path` | `roo-cline.customStoragePath` failed mkdir/access; falls back to the VS Code global storage path | Fix the path or unset it | `common.json` `errors.custom_storage_path_unusable`; `src/utils/storage.ts:40-47` |
| storage | `Cannot access path {{path}}: {{error}}` | Storage relocation failure | — | `common.json` `errors.cannot_access_path`; `src/utils/storage.ts:138` |
| storage (info) | `Custom storage path set: {{path}}` / `Reverted to using default storage path` | Storage path changed via command | — | `common.json` `info.custom_storage_path_set`, `info.default_storage_path` |
| profiles | `Config with name '<name>' not found` / `Config with ID '<id>' not found` | `getProfile` miss | Use a valid name/id | `src/core/config/ProviderSettingsManager.ts:386,398` |
| profiles | `Cannot delete the last remaining configuration` | Last profile protection | Keep at least one profile | `ProviderSettingsManager.ts:445` |
| profiles | `Config '<name>' not found` | `deleteConfig` miss | — | `ProviderSettingsManager.ts:441` |
| profiles | `Failed to initialize config: <err>` / `Failed to list configs: <err>` / `Failed to save config: <err>` / `Failed to get profile: <err>` / `Failed to activate profile: <err>` / `Failed to delete config: <err>` / `Failed to set mode config: <err>` / `Failed to get mode config: <err>` / `Failed to check config existence: <err>` / `Failed to export provider profiles: <err>` / `Failed to import provider profiles: <err>` / `Failed to read provider profiles from secrets: <err>` / `Failed to write provider profiles to secrets: <err>` | Wrapped manager failures (secrets storage key `roo_cline_config_api_config`) | Read the wrapped cause | `ProviderSettingsManager.ts:194,339,369,408,428,452,466,486,500,548,556,619,659`; key `:45,569-571` |
| profiles (log) | `[ProviderSettingsManager] Sanitizing unknown provider "<x>" - resetting to undefined` | Console log when a removed provider is neutralized on load | Reconfigure the profile | `ProviderSettingsManager.ts:643-645` |
| retired provider | `This provider is no longer supported.` — or for `roo`: `As part of our decision to sunset the Roo Code extension, we also ended the Roo Code Router, which only existed to support the extension. Sorry about the hassle.` — both followed by `Please select a different provider in your API profile settings.` | Retired `apiProvider` at handler build | Pick another provider | `src/api/index.ts:114-121` |
| missing key | `API key is required` | OpenAI-compatible base provider constructed without a key | Set the key before constructing | `src/api/providers/base-openai-compatible-provider.ts:58-60` |
| mistake limit | `This may indicate a failure in the model's thought process or inability to use a tool properly, which can be mitigated with some user guidance (e.g. "Try breaking down the task into smaller steps").` | `mistake_limit_reached` ask body (counter ≥ `consecutiveMistakeLimit`) | Give guidance; the counter then resets | `common.json` `errors.mistake_limit_guidance`; used `src/core/task/Task.ts:2483-2500` |

## Not established

- **Non-English message text.** Only the `en` locales were read
  (`src/i18n/locales/en/common.json`, `webview-ui/src/i18n/locales/en/chat.json`);
  the other 15 locales in `src/i18n/locales/` were not compared.
- **Streaming chunk payloads.** The usage chunk shape (`type: "usage"`,
  `inputTokens`, `outputTokens`, `cacheWriteTokens`, `cacheReadTokens`, `totalCost`)
  was verified in `src/api/providers/base-openai-compatible-provider.ts:202-220`,
  but it is a structured event, not message text, so no rows were added.
- **TUI-rendered strings in `apps/cli/src/ui/`.** Not read; the CLI message
  surface above covers stderr, JSON events and the settings/import paths only.
- **The full VS Code settings UI text** (`%settings.*%` placeholders in
  `src/package.json` resolve to `src/package.nls.json`) was not dumped; only key
  names and defaults were taken from `src/package.json`.