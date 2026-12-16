# Gemini CLI — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal, template-level strings gemini-cli itself emits —
UI feedback (`coreEvents.emitFeedback` / `debugLogger` / thrown `Error.message`), plus
the retry/quota log lines. Provider bodies it relays verbatim are not re-printed here
except where the CLI rewrites them.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Exit 41 | `Please set an Auth method in your ~/.gemini/settings.json or specify one of the following environment variables before running: GEMINI_API_KEY, GOOGLE_GENAI_USE_VERTEXAI, GOOGLE_GENAI_USE_GCA` | No auth type resolved in non-interactive mode | Set one of the three, then re-run | `packages/cli/src/validateNonInterActiveAuth.ts:38` (path is `USER_SETTINGS_PATH`, resolved to `~/.gemini/settings.json` at `packages/cli/src/config/settings.ts:85`) |
| Exit 41 | `The auth type '<enforced>' is enforced, but no authentication is configured.` | `security.auth.enforcedType` set but nothing configured | Configure the enforced type | `packages/cli/src/validateNonInterActiveAuth.ts:33` |
| Exit 41 | `The enforced authentication type is '<enforced>', but the current type is '<current>'. Please re-authenticate with the correct type.` | Configured auth differs from the admin-enforced type | Re-authenticate with the enforced type | `packages/cli/src/validateNonInterActiveAuth.ts:32` |
| Exit 41 | `provide a GEMINI_API_KEY, or ensure Application Default Credentials are configured.` | Code Assist OAuth flow exhausted without a credential | Supply a key or ADC | `packages/core/src/code_assist/oauth2.ts:265` |
| Exit 52 | `MCP is disabled by your administrator. To enable it, please request an update to the settings at: https://goo.gle/manage-gemini-cli[?project=<id>]` | Admin policy disabled `mcp`, and the `mcp` command was invoked | Ask the admin; the `?project=` suffix is appended when a Code Assist project id is known | `packages/core/src/code_assist/admin/admin_controls.ts:237-244`, called from `packages/cli/src/deferred.ts:36-43` |
| Exit 52 | `Extensions is disabled by your administrator. To enable it, please request an update to the settings at: https://goo.gle/manage-gemini-cli[?project=<id>]` | Same, for `extensions` | Same | `packages/cli/src/deferred.ts:45-55` + `admin_controls.ts:237-244` |
| Exit 52 | `Agent skills is disabled by your administrator. To enable it, please request an update to the settings at: https://goo.gle/manage-gemini-cli[?project=<id>]` | Same, for `skills` | Same | `packages/cli/src/deferred.ts:57-64` + `admin_controls.ts:237-244` |
| Startup warning | `<N> MCP server is not allowlisted by your administrator. …` / `<N> MCP servers are not allowlisted by your administrator. …` (singular/plural switch), ending `…please request an update to the settings at: https://goo.gle/manage-gemini-cli[?project=<id>]` | MCP servers blocked by the admin allowlist | Remove or ask for the servers | `packages/core/src/code_assist/admin/admin_controls.ts:254-268` |
| Exit 55 | `Cannot modify settings in an untrusted workspace. To enable this, verify the source of the repository and set GEMINI_CLI_TRUST_WORKSPACE=true or move your configuration to the global settings file.` | `UNTRUSTED_WORKSPACE_SETTINGS_ERROR` — a write to workspace settings in an untrusted folder | Trust the folder or edit global settings | `packages/cli/src/config/settings.ts:341-343` |
| Exit 52 | `Cannot enable privileged approval modes in an untrusted folder.` | Approval mode other than `default`/`plan` requested from an untrusted folder | Trust the folder | `packages/core/src/config/config.ts:2826-2830` |
| UI error box | `Initialization Error: <detail>` then ` Please check API key and configuration.` (note the leading space before "Please" in the second line, and it is suppressed while `streamingState === Responding`) | `initError` from the app context is surfaced in a red box | Check the API key / config; the detail is CLI-specific | `packages/cli/src/ui/components/Notifications.tsx:170-179` |
| UI nudge | `You are currently in screen reader-friendly view. To switch out, open <settingsPath> and remove the entry for {"screenReader"}. This will disappear on next run.` | Legacy screen-reader marker file seen | Remove the entry; the message self-retires | `packages/cli/src/ui/components/Notifications.tsx:139-145` |
| UI dialog | `Please enter your Gemini API key. It will be securely stored in your system keyring.` + `You can get an API key from …` | First-run API-key dialog | Paste a key | `packages/cli/src/ui/auth/ApiAuthDialog.tsx:113,117` |
| UI | `API key cannot be empty or whitespace only.` | Empty API key submitted | Enter a real key | `packages/cli/src/ui/AppContainer.tsx:1094` |
| UI | `Failed to save API key: <message>` | Keychain write failed | Fix keychain access | `packages/cli/src/ui/AppContainer.tsx:1104` |
| UI | `Existing API key detected (GEMINI_API_KEY). Select "Gemini API Key" option to use it.` | Informational about an env-provided key | Pick that auth option | `packages/cli/src/ui/auth/useAuth.ts:100` |
| UI (quota flow) | `Please /auth to upgrade or switch to an API key to continue.` | Quota exhausted on the OAuth path | Re-auth or switch to an API key | `packages/cli/src/ui/components/QuotaStatsInfo.tsx:65`, `packages/cli/src/ui/hooks/useQuotaAndFallback.ts:172` |
| UI (quota flow) | `Please check API key and configuration.` (variant shown in `Notifications.tsx` after a quota/empty-wallet dialog) | Same family | Same | `packages/cli/src/ui/components/Notifications.tsx:175` |
| Retry log | `Attempt <n> failed. Retrying with backoff...` | Generic retryable failure | Wait | `packages/core/src/utils/retry.ts:598` |
| Retry log | `Attempt <n> failed with status <status>. Retrying with backoff...` | Retryable HTTP failure | Wait | `packages/core/src/utils/retry.ts:600` |
| Retry log (quota) | `Attempt <n> failed: <message>. Retrying after <ms>ms...` | `RetryableQuotaError` with a server delay | Wait; delay is jittered +20% | `packages/core/src/utils/retry.ts:536-538` |
| Retry (final) | `Retry attempts exhausted` | All attempts used | Surface the failure | `packages/core/src/utils/retry.ts:584` |
| Retry validation | `maxAttempts must be a positive number.` | Programmer error in `retryWithBackoff` options | Fix the caller | `packages/core/src/utils/retry.ts:293` |
| Quota enrichment | `<message>\n\n💡 Tip: The shared Google Cloud project is experiencing high traffic and has hit its quota limits. To get dedicated, uninterrupted quota, please set your own Google Cloud project by running:\n  gcloud config set project [PROJECT_ID]\nor by setting the GOOGLE_CLOUD_PROJECT environment variable.` | Quota error under `oauth-personal` / `compute-default-credentials` / `LOGIN_WITH_GOOGLE` / `COMPUTE_ADC` with no `GOOGLE_CLOUD_PROJECT`(or `_ID`); appended once (guarded by `includes('💡 Tip:')`) | Set a dedicated project | `packages/core/src/utils/retry.ts:260-273` |
| Quota (daily) | `You have exhausted your daily quota on this model.` | `QuotaFailure` violation whose `quotaId` contains `PerDay` or `Daily` → `TerminalQuotaError` | Terminal; fall back or stop | `packages/core/src/utils/googleQuotaErrors.ts:350-355` |
| Model | `Model not found` | 404 fallback message when the provider's body has no text | Change the model | `packages/core/src/utils/googleQuotaErrors.ts:249` |
| Base LLM client | `BaseLlmClient not initialized. Ensure experiments have been fetched and configuration is ready.` / `… Ensure authentication has occurred and ContentGenerator is ready.` | Deferred init used before it was ready | Wait for init | `packages/core/src/config/config.ts:1732,1742` |
| Keychain | `Failed to load API key from storage: <error>` (debug logger) | Keychain read failed; `loadApiKey` returns `null` so the user can re-enter | Re-enter the key | `packages/core/src/core/apiKeyCredentialStorage.ts:46` |
| Keychain | `Failed to delete API key from storage: <error>` (warn) | Deletion failed on an empty/blank key path | Ignore or investigate | `packages/core/src/core/apiKeyCredentialStorage.ts:63` |
| Keychain | `Failed to clear API key from storage: <error>` | Clear failed | Ignore or investigate | `packages/core/src/core/apiKeyCredentialStorage.ts:90` |
| Cancellation | `The operation was canceled.` (default `CanceledError`) | Abort | Stop | `packages/core/src/utils/errors.ts:131` |
| Change auth | `User requested to change authentication method` (`ChangeAuthRequestedError`) | Auth switch requested mid-session | Re-auth | `packages/core/src/utils/errors.ts:169` |

## Not established

- Verbatim strings for many interactive dialogs (quota/overage menus, fallback prompt,
  budget/credits dialogs) live in `packages/cli/src/ui/components/*` as JSX with inline
  substitution; they were not transcribed here.
- The exact text of the `/auth` flow, `run_shell_command` failures, and tool-level error
  strings belongs to tool implementations, not to a status/message surface, and was not
  checked.