# Codeium — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** "everything that affects agentic work" for an
account-gated plugin product means: how the plugin resolves its configuration
and with what precedence, what it does on malformed configuration, its
connection/session handling, what happens when the credential is missing or
invalid, and the concrete channels the client accepts (auth flows, enterprise
self-hosted URLs, per-language config, IDE property keys). All rows come from
Codeium's own OSS plugin sources (github.com/Exafunction/CodeiumJetBrains,
github.com/Exafunction/codeium.el) and their READMEs, observed 2026-12-13; the
vendor's doc site no longer serves Codeium pages. The "every provider" question
is answered concretely in the final section, including the named gap.

## Config resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| API key storage | Persisted as an IDE property `codeium.api_key` (`PERSISTED_API_KEY_NAME`); `logout()` removes it with `unsetValue`; on startup `isLoggedIn()` re-reads it and marks the plugin logged-in without a prompt | The session survives restarts purely through this key | CodeiumAuthService.kt |
| Enterprise vs SaaS selection | `hasEnterprisePlugin()` tests for the plugin id `com.codeium.enterprise`; when absent the defaults are `DEFAULT_API_SERVER_URL = "https://server.codeium.com"` and `DEFAULT_WEBSITE_URL = "https://www.codeium.com"` | Installing the enterprise plugin switches every endpoint | CodeiumStatusService.kt:32-91 |
| Enterprise endpoint override | With the enterprise plugin present, the API server URL comes from the property `com.codeium.apiServerUrl` and the portal URL from `com.codeium.portalUrl`; if unset, a warning is logged and the default is used | A misconfigured enterprise install silently talks to the SaaS default | CodeiumStatusService.kt:64-90 |
| Emacs equivalent | `codeium-enterprise t` + `codeium-portal-url "<PORTAL URL>"` + `codeium-api-url "<PORTAL URL>/_route/api_server"` — documented for "the Windsurf Self-Hosted Enterprise deployment" | Same two-URL split on Emacs | codeium.el README (Self-Hosted Enterprise) |
| Per-language enable map | `codeium.language_configuration` is a JSON map of language id → boolean, persisted in the same PropertiesComponent; default when absent is `{"*": true}`; toggling removes the entry again when it equalises the default | A language can be disabled without a global logout; events `EVENT_TYPE_ENABLE_CODEIUM`/`EVENT_TYPE_DISABLE_CODEIUM` are reported to the server | CodeiumStatusService.kt (init, `toggleCodeiumEnabled`) |
| Malformed language config | A stored `codeium.language_configuration` that fails `JSONParser` is not caught in `init` — the plugin would throw during construction; the fallback for an *absent* value is `"*": true` | A corrupt language-config string breaks plugin startup (documented by absence of error handling) | CodeiumStatusService.kt (init block) |
| IDE settings file | `@State(name = "com.codeium.intellij.settings.AppSettingsState", storages = [Storage("CodeiumSettings.xml")])` — `chatInlayEnabled` (default true), `indexingEnabled` (default false), `indexingMaxFileCount` (default 5000) | The settings XML is the only file the plugin owns | AppSettingsState.kt |
| Indexing scope rule | "If indexing is enabled, we will only attempt to index workspaces that have up to this many files. This file count ignores .gitignore and binary files. Raising this limit from default may lead to performance issues. Values 0 or below will be treated as unlimited." (label "Indexing Max Workspace Size (File Count)") | Indexing breadth — a context-availability decision | AppSettingsConfigurable.kt |

## Session / connection handling

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Local language server | The plugin ships/downloads a local language server (`codeium cannot fetch local language server`, `successfully installed codeium local language server`, path validation `field %s is set to path %s which is not valid`) | Completions depend on a local process; its absence is a hard state | codeium.el:427-649 |
| Redirect port binding | `setAuthPort(port)` sets `redirectUri = "http://127.0.0.1:$port/auth"`; login aborts with "Redirect URI is empty. Cannot log in." if unset | The login flow needs a local port | CodeiumAuthService.kt |
| Request identity | `Metadata` carries `setRequestId(++requestId)`, `setSessionId(sessionId)`, extension/IDE name+version, locale, and the API key | Requests are correlated by request id — a support identifier | LanguageServerService.kt (`getMetadata`) |
| Server disconnect | On a failed completion the state becomes ERROR "Disconnected from Codeium Server" and the call returns an empty list | The plugin degrades silently (no completions) rather than blocking the editor | LanguageServerService.kt |
| Login state machine | `maybeShowLoginPrompt` waits for the language server (polling `delay(1000)`), sets WARNING, shows a single notification guarded by `showingNotification` (AtomicBoolean), and expires it on action | One prompt at a time; no prompt storm | CodeiumAuthService.kt |

## Missing / invalid credential

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Missing key | ERROR "Not logged into Codeium" + thrown `Exception("API key is empty")` when metadata is requested | The request never leaves the editor | LanguageServerService.kt |
| Failed registration | ERROR "Failed to authenticate to Codeium" after any exception in `registerUser` | Login must be retried | CodeiumAuthService.kt |
| Key rehydration | A previously stored key is read at startup and marks the plugin logged-in without any prompt | A machine that logged in once keeps working | CodeiumAuthService.kt (`isLoggedIn`) |
| Manual token path | `provideAuthToken` opens the profile URL with `redirect_uri=jetbrains-show-auth-token` and shows `ProvideAuthTokenDialog` for the pasted token | A user without the localhost redirect can still authenticate | CodeiumAuthService.kt |

## Rate limits / retries / streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| No documented rate-limit surface | The plugin sources contain no rate-limit handling or headers parsing; the free tier's limits were account-side and are not published | Nothing to record; recorded as absent rather than guessed | CodeiumJetBrains (full `src/main/kotlin` tree inspected) |
| No documented retry/backoff | No retry loop exists in the completion path: a failure sets an error state and returns empty | Failures are surfaced, not retried | LanguageServerService.kt |
| Streaming | Completions arrive as a gRPC stream from the language server (`getCompletions` consumes the response; `showAbortErrorNotification` handles aborts) | Streaming is the normal path; an abort ends the stream | LanguageServerService.kt |

## The operator's "every provider" test — what Codeium DOES accept

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| 1. Account login (the primary channel) | OAuth implicit-token flow to `$websiteUrl/profile` with scopes `openid profile email`, token collected on `http://127.0.0.1:$port/auth`, exchanged at `https://api.codeium.com/register_user/` for an `api_key` | The account is the provider; the returned key is the only credential | CodeiumAuthService.kt |
| 2. Manual auth token | `ProvideAuthTokenDialog` — the same profile URL with `redirect_uri=jetbrains-show-auth-token`, token pasted by hand | Works where the localhost redirect cannot (remote/headless) | CodeiumAuthService.kt |
| 3. Enterprise self-hosted URLs | Properties `com.codeium.apiServerUrl` / `com.codeium.portalUrl` (JetBrains), `codeium-api-url` / `codeium-portal-url` (Emacs) — the documented "Windsurf Self-Hosted Enterprise deployment" | The endpoint itself is configurable — the closest thing to a provider base-URL | CodeiumStatusService.kt; codeium.el README |
| 4. Emacs credential sources | `(setq codeium/metadata/api_key "…")` or auth-sources: "machine codeium.com login apikey secret \<insert_api_key_here\>" | A second, file-based credential channel on Emacs | codeium.el README |
| 5. Per-language configuration | `codeium.language_configuration` JSON (`*` default true) | Fine-grained on/off control per language | CodeiumStatusService.kt |
| 6. IDE settings file | `CodeiumSettings.xml` with `chatInlayEnabled`, `indexingEnabled`, `indexingMaxFileCount` | Behaviour toggles, not provider config | AppSettingsState.kt |

**Gap, stated plainly:** there is no model/provider selection surface in the
Codeium plugin — the plugin sends the API key and lets the service choose the
model; no base-URL, model list, or key-per-provider field exists outside the
enterprise portal/API URLs, which point the whole client at one deployment
rather than selecting among providers. Closing the gap would need the service
to expose a provider/model surface (Windsurf later carried BYOK; the Codeium
plugin never documented one) — recorded as a gap, not a guess.

## Not established

- Any CLI: Codeium's plugins expose none in these repositories (the language
  server is a separate binary whose flags are not published here).
- Quota/rate-limit values for the free or teams tiers: not published anywhere
  still live (docs.codeium.com serves Devin docs as of 2026-12-13).
- Whether the VS Code plugin (closed-source, marketplace-only) reads any
  file-based config: not verifiable from these sources; only the OSS JetBrains
  and Emacs plugins were inspected.