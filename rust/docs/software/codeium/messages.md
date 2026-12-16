# Codeium — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** Codeium's clients are OSS plugins, so its message
surface is in the plugin sources — every string below is verbatim from
github.com/Exafunction/CodeiumJetBrains (Kotlin) or github.com/Exafunction/codeium.el
(Emacs Lisp), both official Exafunction repositories observed 2026-12-13 (both now
archived by the vendor). The vendor's own documentation does not publish a
message catalogue (docs.codeium.com now serves Devin's docs), so the plugin
sources are the authoritative record. `%s`/`%d` mark interpolated fields.

## JetBrains plugin (verbatim)

Source: `src/main/kotlin/com/codeium/intellij/auth/CodeiumAuthService.kt`,
`.../language_server/LanguageServerService.kt`, `.../statusbar/CodeiumStatusService.kt`.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| WARNING notification | "Please log in to Codeium to use the plugin." (title "Codeium", action **Log in**) | Not authenticated | Click Log in; same message is restored on logout | CodeiumAuthService.kt (`maybeShowLoginPrompt`, `logout`) |
| ERROR state | "Failed to authenticate to Codeium" | Login or manual-token registration threw | Retry; check network to the auth host | CodeiumAuthService.kt (catch blocks) |
| INFO notification | "Successfully logged in to Codeium!" | Registration succeeded and the key was persisted | Nothing | CodeiumAuthService.kt (`registerUser`) |
| ERROR state | "Not logged into Codeium" (with thrown `Exception("API key is empty")`) | Metadata requested with an empty key | Log in first | LanguageServerService.kt (`getMetadata`) |
| ERROR state | "Disconnected from Codeium Server" | Completion/accept call failed after disconnect | Reconnect; completions degrade to empty | LanguageServerService.kt (completion + accept catch blocks) |
| gRPC status | abort status surfaced through `showAbortErrorNotification(e.status, editor)` | The server aborted the request | Read the notification text | LanguageServerService.kt (~line 180) |
| log warning | "Redirect URI is empty. Cannot log in." | `setAuthPort` never ran | Restart the plugin | CodeiumAuthService.kt (`login`) |
| log warning | "com.codeium.apiServerUrl is not set for the enterprise plugin" | Enterprise API URL unset → default used | Set the property | CodeiumStatusService.kt (`getApiServerUrl`) |
| log warning | "com.codeium.portalUrl is not set for the enterprise plugin" | Enterprise portal URL unset → default used | Set the property | CodeiumStatusService.kt (`getWebsiteUrl`) |

## Emacs plugin (verbatim)

Source: `codeium.el` in github.com/Exafunction/codeium.el.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| error | `codeium-state is not alive! %s` | Plugin subprocess dead | Restart the mode | codeium.el:585 |
| message | `codeium cannot fetch local language server: %s %s` | Language-server download failed | Retry install | codeium.el:636 |
| message | `successfully installed codeium local language server` | Language server installed | Nothing | codeium.el:649 |
| prompt | `codeium is already running! are you sure to codeium-install? ` | Install while running | Answer y/n (aborted → `user-error` "aborted") | codeium.el:605 |
| user-error | `aborted` | The user declined a prompt (install/overwrite) | Re-run when ready | codeium.el:605,613,618 |
| error | `unable to automatically determine your system, or your system is not supported yet. Please file an issue on github.` | Platform not detected | File a GitHub issue | codeium.el:118 |
| message | `%s sent to kill-ring` | Auth URL copied to the clipboard | Complete browser sign-in | codeium.el:574 |
| error | `field %s is set to path %s which is not valid` | Configured path invalid | Fix the path | codeium.el:427,431 |
| prompt | `%s already exists; overwrite? ` | Install target exists | Answer y/n | codeium.el:613 |
| user-error | `zlib is unable to decompress` | The downloaded language-server archive failed to decompress | Re-download | codeium.el:646 |
| error | `invalid name` | An internal name check failed | File an issue | codeium.el:63 |
| log events | the plugin renders the language server's JSON log `message`/`state` fields | Server-side diagnostics relayed to the user | Read them | codeium.el:679-701 |

## Auth-flow URL shapes (so a sign-in page can be recognised)

Source: CodeiumAuthService.kt (`login`, `provideAuthToken`).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| browser login URL | `$websiteUrl/profile?response_type=token&redirect_uri=http://127.0.0.1:$port/auth&state=$uuid&scope=openid%20profile%20email&redirect_parameters_type=query` | The OAuth implicit-token sign-in the plugin opens | Complete it in the browser; the local redirect collects the token | CodeiumAuthService.kt (`login`) |
| manual token URL | `$websiteUrl/profile?response_type=token&redirect_uri=jetbrains-show-auth-token&state=a&scope=openid%20profile%20email&redirect_parameters_type=query` | The "provide auth token" flow — the token is pasted into a dialog instead of a localhost redirect | Paste the token into `ProvideAuthTokenDialog` | CodeiumAuthService.kt (`provideAuthToken`) |
| register request | POST `https://api.codeium.com/register_user/` (enterprise: `${apiServerUrl}/exa.seat_management_pb.SeatManagementService/RegisterUser`) with body `{"firebase_id_token": "..."}` | The token → API-key exchange | Nothing user-facing; the response's `api_key` is persisted | CodeiumAuthService.kt (`registerUser`) |

## Not established

- No vendor-published message catalogue exists for the plugins' *server-side*
  errors (e.g. quota messages): the plugins surface whatever the language server
  reports, and those strings live in the closed-source language server.
- docs.codeium.com no longer serves any Codeium page (observed 2026-12-13: it
  serves the Devin documentation), so no doc-page strings could be quoted.