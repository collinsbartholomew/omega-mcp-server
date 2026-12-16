# Codeium — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Codeium (Exafunction, Inc.) is a closed-source *service*
whose clients are OSS plugins; the vendor's doc site (docs.codeium.com) now
serves the Devin documentation and no Codeium-specific page exists (observed
2026-12-13). It has **no CLI and no numeric status-code table**, but its official
JetBrains plugin is open source and defines the exact states a user sees — the
`LanguageServer.CodeiumState` enum plus the message attached to each state — so
this table is that state machine, read from the source, plus the plugin-store
and account-gating states the OSS plugins document. Each row cites the file and
line it was read from (repos archived by the vendor; contents observed
2026-12-13).

## Plugin state machine (`LanguageServer.CodeiumState`, from the OSS JetBrains plugin)

Source: github.com/Exafunction/CodeiumJetBrains — `src/main/kotlin/com/codeium/intellij/auth/CodeiumAuthService.kt`,
`.../language_server/LanguageServerService.kt`, `.../statusbar/CodeiumStatusService.kt`
(fetched 2026-12-13; repo archived 2026-01-26).

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `CODEIUM_STATE_SUCCESS` | The plugin is authenticated and connected | Info | Nothing | CodeiumAuthService.kt (`registerUser` sets SUCCESS) |
| `CODEIUM_STATE_WARNING` (login prompt) | Not logged in — notification "Please log in to Codeium to use the plugin." with a **Log in** action | Warning | Click Log in (or sign in via the status-bar widget) | CodeiumAuthService.kt (`maybeShowLoginPrompt`) |
| `CODEIUM_STATE_ERROR` + "Not logged into Codeium" | A request was built with an empty API key; the plugin also throws `Exception("API key is empty")` | Error (auth) | Log in; the API key is stored under the IDE property `codeium.api_key` | LanguageServerService.kt (`getMetadata`, lines ~101-110) |
| `CODEIUM_STATE_ERROR` + "Failed to authenticate to Codeium" | The login/registration flow threw | Error (auth) | Retry login; check network to the auth host | CodeiumAuthService.kt (both `login` and `provideAuthToken` catch blocks) |
| `CODEIUM_STATE_ERROR` + "Disconnected from Codeium Server" | A completion call (or accept call) failed after the server connection dropped | Error (connection) | Reconnect (restart the language server); completions degrade to empty lists | LanguageServerService.kt (lines ~186-190, ~347-351) |
| gRPC abort → `showAbortErrorNotification(e.status, editor)` | A completion request was aborted by the server; the plugin surfaces the gRPC status as a notification | Error (server) | Read the notification; the call returns an empty completion list | LanguageServerService.kt (line ~180) |
| `Exception("API key is empty")` | Thrown (not just displayed) when metadata is requested without a key | Error (auth) | Log in first | LanguageServerService.kt (`getMetadata`) |
| `isLoggedIn()` fallback path | On startup the plugin re-reads the persisted key (`PropertiesComponent.getValue("codeium.api_key")`) and sets `loggedIn` — no prompt | Info | Nothing; logout clears it via `unsetValue` | CodeiumAuthService.kt (`isLoggedIn`, `logout`) |

## Codeium's OSS Emacs plugin strings

Source: github.com/Exafunction/codeium.el — `codeium.el` (fetched 2026-12-13;
repo archived 2025-06-27).

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `codeium-state is not alive! %s` | The plugin's subprocess/state is dead | Error | Restart the mode / reinstall the language server | codeium.el:585 |
| `codeium cannot fetch local language server: %s %s` | The language-server download failed | Error | Retry `codeium-install`; check network | codeium.el:636 |
| `successfully installed codeium local language server` | The language server was installed | Info | Nothing | codeium.el:649 |
| `codeium is already running! are you sure to codeium-install? ` | Install attempted while running (y/n prompt; "aborted" is a `user-error`) | Warning | Answer the prompt | codeium.el:605 |
| `unable to automatically determine your system, or your system is not supported yet. Please file an issue on github.` | Platform detection failed during install | Error | File a GitHub issue | codeium.el:118 |
| `%s sent to kill-ring` | The auth URL was copied | Info | Complete the browser sign-in | codeium.el:574 |
| `field %s is set to path %s which is not valid` | A configured path (e.g. language-server binary) is invalid | Error (config) | Fix the path | codeium.el:427,431 |
| log event parsing | Plugin parses the server's JSON log and shows `message` / `state` fields from the language server | Info | Use for diagnostics | codeium.el:679-701 |

## Enterprise / account states

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| Enterprise plugin absent | `hasEnterprisePlugin()` checks for plugin id `com.codeium.enterprise`; when absent, the client uses the defaults `https://server.codeium.com` (API) and `https://www.codeium.com` (website) | Info | Nothing for SaaS users | CodeiumStatusService.kt:58-91 |
| Enterprise config missing | `logger.warn("com.codeium.apiServerUrl is not set for the enterprise plugin")` / same for `com.codeium.portalUrl` — the value falls back to the default | Warning | Set the IDE properties for the self-hosted deployment | CodeiumStatusService.kt:64-90 |
| Redirect URI empty | `logger.warn("Redirect URI is empty. Cannot log in.")` — login aborts before opening the browser | Warning | Restart the plugin so `setAuthPort` runs | CodeiumAuthService.kt (`login`) |
| Per-language disabled | The plugin persists a per-language enable map (`codeium.language_configuration` JSON; `"*": true` default) and toggles Codeium off per language — "Disable Codeium" events are sent to the server | Info | A disabled language gets no completions — a routing state, not an error | CodeiumStatusService.kt (`toggleCodeiumEnabled`, init block) |

## Not established

- **Exit codes:** none — Codeium ships no CLI; the plugins are in-editor.
- **HTTP status codes:** the plugin POSTs to `https://api.codeium.com/register_user/`
  and reads `api_key` from the JSON response, but it maps no HTTP statuses to
  user-visible states (failures surface as the generic "Failed to authenticate
  to Codeium"). Checked: `CodeiumAuthService.kt`, `LanguageServerService.kt`,
  `codeium.el`.
- The vendor publishes no rate-limit/quota documentation for Codeium (the free
  tier's limits were historically account-side); nothing is recorded because
  nothing is published — docs.codeium.com no longer serves Codeium pages
  (observed 2026-12-13: it serves the Devin documentation).