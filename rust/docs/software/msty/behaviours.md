# Msty — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes a call should do.

**Interpretation used:** "everything that affects agentic work" here covers
config resolution and precedence, malformed-config behaviour, retry/timeout,
streaming, concurrency, session/state handling, missing/invalid provider key,
rate limits, and MCP registration — and, because Msty is one of the
account-gated clients, the last section answers concretely **what Msty does
accept** (its provider-configuration channels, env-variable surface, and
org-level policy API) and how a provider would be configured through each. All
rows are from docs.msty.ai (source markdown in github.com/cloudstack-llc/
msty-studio-docs, fetched 2026-12-13); nothing is inferred from the closed-source
binary.

## Config resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| No provider config file | Msty Studio (v2 and v3) keeps providers in the app's own store, managed through **Settings > Model Providers > Add Provider**; no provider file format or path is published | A port cannot write Msty's provider list; the bridge must go through the documented channels below | docs.msty.ai/studio/v3/managing-models/online-providers; /studio/v2/managing-models/online-providers (no file path documented anywhere in either doc set) |
| Parameter precedence | Conversation-level parameter changes are separate from model defaults: "**Apply and Save as Model Default** stores settings for that model as well as applying them to the current conversation. Use a conversation-only change when you do not want a new default." | A per-conversation edit does not persist unless "Save as Model Default" is chosen | docs.msty.ai/studio/v3/managing-models/model-parameters (`content/v3/2.managing-models/5.model-parameters.md`) |
| Presets | "Use the parameter menu to save a preset or apply an existing one. The menu also supports JSON import and export." — reusable parameter presets are portable JSON | A preset file is the only portable parameter artifact; it is not a provider credential file | `content/v3/2.managing-models/5.model-parameters.md` |
| Environments (named variables) | "Environments store values used by workflows that accept environment variables." Create under **Settings → Environments**, then **Make Active**; values hidden by default; **Clone** to copy; one "base environment" cannot be deleted; **Export Environments** and restore ("Restoring replaces existing environments") | Msty's only documented variable store; an active environment is a runtime switch, not a config file | docs.msty.ai/studio/v3/workspaces/environment (`content/v3/13.workspaces/1.environment.md`) |
| Malformed config (restore) | "Restoring replaces existing environments, so export the current set first if you want to keep it." — a bad restore silently replaces the set; the platform's mitigation is export-first, not validation messaging | A malformed environment set is replaced wholesale; no merge/rollback is offered | `content/v3/13.workspaces/1.environment.md` |
| Malformed config (advanced JSON) | "If you try to add them to a model that doesn't support them, they will be ignored or an error may be thrown." — invalid advanced parameters are either ignored or rejected by the provider | A typo in an advanced option can silently vanish instead of failing loudly | docs.msty.ai/studio/v2/managing-models/advanced-configs (`content/v2/2.managing-models/7.advanced-configs.md`); v3: "An unsupported option can cause the provider to reject a request" (`content/v3/2.managing-models/5.model-parameters.md`) |
| Web vs desktop state | v2 web "saves data locally on your browser" (OPFS database); the desktop app has an app data directory and a Lost & Found scan ("Scan App Data – searches the app's internal data directory") | Browser data loss deletes the Msty data; desktop state survives | `content/v2/10.settings/6.data-backups.md`; `content/v2/10.settings/7.lost-and-found.md` |

## Retry, timeout, streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Request timeout (default) | `runtimeConfig.timeout: 60000` — "Request timeout in milliseconds", set per model via Advanced Parameter / Provider Options JSON | A slow provider call fails after 60s by default | `content/v2/2.managing-models/7.advanced-configs.md` (`runtimeConfig`) |
| Retries (default) | `runtimeConfig.maxRetries: 3` — "Maximum retry attempts" | Up to 3 attempts per request; no backoff policy is documented | `content/v2/2.managing-models/7.advanced-configs.md` |
| Streaming (default) | `runtimeConfig.stream: true` — "Enable streaming responses" | Responses stream by default; disable per model in advanced config | `content/v2/2.managing-models/7.advanced-configs.md` |
| Stream chunking/latency | `streamChunkSize: 16` ("Number of tokens per streaming chunk") and `streamLatency: "low"` (options "low", "balanced", "consistent") | Chunk size/latency trade-off is per-model configurable | `content/v2/2.managing-models/7.advanced-configs.md` |
| Request priority | `runtimeConfig.priority` — options "low", "standard", "high" | Per-request priority tier is client-configurable | `content/v2/2.managing-models/7.advanced-configs.md` |
| Service-level retries | Vibe CLI Proxy settings include "Network access, logs, port, and **retries**"; MLX Service settings include "Network and logging options" | Retry counts are also exposed per local service, not just per model | docs.msty.ai/studio/v2/settings/settings (`content/v2/10.settings/0.settings.md`) |
| Caching | `runtimeConfig.caching: {enabled, tl: 3600}` — "Enable response caching" / "Cache time-to-live in seconds" | Response caching can mask provider-side changes; TTL is configurable | `content/v2/2.managing-models/7.advanced-configs.md` |
| Logging of prompts/responses | `runtimeConfig.logging: {level: "info" ("debug","info","warn","error"), includePrompts, includeResponses}` | Prompts/responses can be included in logs — a data-handling decision | `content/v2/2.managing-models/7.advanced-configs.md` |

## Concurrency and local services

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Parallel chats | Local AI Service configuration includes "port, **parallel chats**, loaded models, network access, logs" | Concurrency for local inference is an explicit setting | docs.msty.ai/studio/v2/settings/settings (`content/v2/10.settings/0.settings.md`) |
| Local service lifecycle | "Start, stop, restart, update, and remove actions" for the Local AI Service; health/endpoint/version shown in Settings | A stopped service breaks its models (see status-codes.md) | `content/v2/10.settings/0.settings.md` |
| Keep-alive / model-level config | "Model-level configuration like keep-alive and advanced JSON options" | Per-model keep-alive controls local memory residency | `content/v2/10.settings/0.settings.md` |
| Remote Tools connector | Desktop **Settings → Remote Tools**: enter a connection token, "Enable tunneling only if the connection needs to reach the desktop outside its local network", optionally remember the token, copy the local (or tunnel) URL into the remote connection; **Disable** stops accepting connections | Two exposure modes: LAN URL vs tunnel URL; the token is the credential | docs.msty.ai/studio/v3/settings/remote-connections (`content/v3/14.settings/3.remote-connections.md`) |
| Vibe CLI Proxy | "Vibe CLI Proxy runs a local service that connects supported coding assistant accounts to Msty Studio." — start/stop the service, manage authentication, review logs, "change its port and network settings"; "The proxy runs locally, while requests to connected models go to their providers." | A local relay for assistant-account models; its port is configurable | docs.msty.ai/studio/v3/managing-models/vibe-cli-proxy (`content/v3/2.managing-models/7.vibe-cli-proxy.md`) |
| Sidecar | Companion desktop app; "Sidecar serves as a proxy between the Studio web app and your local (or remote) machine, and must remain connected for these features to work"; tunneling is "an **experimental** feature"; launchable via `open -a MstySidecar` | The web app's local features depend on Sidecar staying connected | docs.msty.ai/studio/v2/how-tos/sidecar (`content/v2/14.how-tos/4.sidecar.md`) |

## Rate limits

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Client-side quota management | `runtimeConfig.quotaManagement: {"tokensPerMinute": 10000, "requestsPerDay": 1000}` — "Rate limit for tokens" / "Daily request limit" | Msty can enforce its own token/minute and request/day ceilings per model before the provider is called | `content/v2/2.managing-models/7.advanced-configs.md` |
| Provider-side limits | Not documented as an Msty surface: "API access and billing are managed by the provider. An Msty license does not supply a provider API key or include its usage charges." | Rate-limit responses come from the provider; Msty publishes no mapping of 429 to a UI message | `content/v3/2.managing-models/1.online-providers.md`; see status-codes.md "Not established" |
| Enterprise model gating | "Enterprise Admins can enable or disable the use of external online models for their teams. Including, allowing only specific online models to be used, or none at all." | An org policy can remove a provider entirely — routing must treat "model unavailable" as a policy state, not an error | docs.msty.ai/studio/v2/enterprise/overview (`content/v2/12.enterprise/0.overview.md`) |

## Missing / invalid provider key

| Behaviour | What it means | Effect on routing | Evidence |
|---|---|---|---|
| Msty supplies no key | "API access and billing are managed by the provider. An Msty license does not supply a provider API key or include its usage charges." | A licensed install can be fully configured with zero working providers; every provider needs its own credential | docs.msty.ai/studio/v3/managing-models/online-providers (`content/v3/2.managing-models/1.online-providers.md`) |
| Key entered per provider | "Add your API key (and any required endpoint details), then save." — credentials live in the provider connection, editable later ("update credentials, change the selected models, or refresh the provider list") | Rotation is a UI edit of the existing connection, preserving its model selection | docs.msty.ai/studio/v2/managing-models/online-providers (`content/v2/2.managing-models/1.online-providers.md`); `content/v3/.../1.online-providers.md` ("Manage a connection") |
| Optional auth upstream | "**LM Studio:** … If its API authentication is enabled, enter the API key too." / "Enter its endpoint and any required token or API key." (external servers) | Some endpoints accept no key at all — an empty credential is valid there | docs.msty.ai/studio/v3/managing-models/external-servers (`content/v3/2.managing-models/4.external-servers.md`) |
| Provider visibility switch | "**Show in Model Selector** controls whether that provider appears when choosing models." | A configured-but-hidden provider is a routing dead end by choice | `content/v3/2.managing-models/1.online-providers.md` |
| Workspace scoping | "Providers belong to workspaces. The provider form can copy or sync a connection to other workspaces." | A provider may exist in one workspace and be absent in another | `content/v3/2.managing-models/1.online-providers.md` |

## Sessions / state

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Conversation model selection | "Select the model for each conversation from its model selector." | Model choice is per conversation, not global | docs.msty.ai/studio/v3/managing-models (`content/v3/2.managing-models/0.index.md`) |
| Agent sessions | Agent Mode resume: "Choose the same agent on the Agent Mode start screen. Open **View session**." → **Recent Sessions**; "Session history depends on the selected agent; Msty shows a notice when it is unavailable."; a session can "be opened in a new conversation" | Session continuity is delegated to the agent, not stored by Msty as a contract | docs.msty.ai/studio/v3/agent-mode/sessions-and-permissions (`content/v3/4.agent-mode/1.sessions-and-permissions.md`) |
| Permissions | "Choose **Allow Once**, **Allow Always**, or **Deny**, when offered. The available choices come from the agent." / "An operating mode can change what the agent is allowed to do." | Approval scope is agent-defined; modes can widen folder access | `content/v3/4.agent-mode/1.sessions-and-permissions.md` |
| Backups | Periodic backup prompts with a configurable interval; **Export Data** produces a zip of all data; restore is drag-and-drop and replaces everything | State portability is export/import zips, not files the bridge can write | docs.msty.ai/studio/v2/settings/data-backups (`content/v2/10.settings/6.data-backups.md`) |
| Model Squad | "**Model Squad** — Models assigned to supporting tasks." (Settings > Models) | Supporting tasks (e.g. summarization) route to a designated model set | docs.msty.ai/studio/v3/settings/settings (`content/v3/14.settings/0.settings.md`) |

## MCP registration

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Registration point | Toolbox → Tools → **Add New Tool** (name), then **HTTP** (server URL + auth: bearer token or OAuth) or **STDIO / JSON** (paste the server's command configuration); **Test tool** then **Save** | MCP servers are stored in the app, not in a `mcp.json`-style file the bridge can write | docs.msty.ai/studio/v3/toolbox/tools (`content/v3/11.toolbox/0.tools.md`) |
| Making tools callable | "Add the server to a [toolset](/v3/toolbox/toolsets), then select that toolset in the conversation. Use a model that supports tool calling." | Two-step: server → toolset → conversation; a model without tool support cannot use them | `content/v3/11.toolbox/0.tools.md` |
| stdio prerequisites | "Its command and dependencies must be available on the desktop." / "verify the required executable is installed and reachable" | Missing binaries surface as a tool-connection failure | `content/v3/11.toolbox/0.tools.md` |

## The operator's "every provider" test — what Msty DOES accept

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| 1. OpenAI-compatible endpoint (the primary channel) | **Settings > Model Providers > Add Provider** → provider type "OpenAI-compatible" → "enter the inference endpoint required by that service. Many use a base URL ending in `/v1`" + API key → **Fetch Models** or **Add Custom Model** with the model ID → **Save**. v2 docs name the use cases: "Self-hosted gateways / Enterprise AI platforms / Private inference endpoints that follow the OpenAI API format" | **Any** OpenAI-compatible provider is configurable through the app's own form; this is the answer to "it has no config file" | docs.msty.ai/studio/v3/managing-models/online-providers (`content/v3/2.managing-models/1.online-providers.md`); docs.msty.ai/studio/v2/managing-models/online-providers (`content/v2/2.managing-models/1.online-providers.md`) |
| 2. External model servers | Same form: **Ollama Remote**, **LM Studio**, or an OpenAI-compatible server, with endpoint + optional token; "The server must remain running and reachable" | Local/remote self-hosted servers are first-class providers | docs.msty.ai/studio/v3/managing-models/external-servers (`content/v3/2.managing-models/4.external-servers.md`) |
| 3. Msty Nexus | "**Settings > Model Providers** also offers a Msty Nexus connection. Open Nexus, choose **Connect** in Studio, approve the displayed code in Nexus, and return to Studio. Studio then loads the models available through that connection." | A device-code OAuth channel that imports a remote model catalogue | `content/v3/2.managing-models/4.external-servers.md` |
| 4. Vibe CLI Proxy (coding-assistant accounts) | Authorize a supported provider account through the local proxy (browser sign-in or device-code flow); "Msty discovers and synchronizes the connected models automatically"; "Available providers and models depend on the proxy version and your account" | An account-level channel: another product's plans become Msty models | docs.msty.ai/studio/v3/managing-models/vibe-cli-proxy (`content/v3/2.managing-models/7.vibe-cli-proxy.md`) |
| 5. Msty Sidecar Local AI Proxy | Remote devices connect by selecting the provider option "**Msty Sidecar Local AI Proxy**" and entering the copied proxy endpoint; Sidecar's token is a `.token` file in its app-data dir (`~/Library/Application Support/MstySidecar` / `%APPDATA%\MstySidecar`) | A file-based credential does exist — for the Sidecar proxy, not for model providers | docs.msty.ai/studio/v2/how-tos/sidecar (`content/v2/14.how-tos/4.sidecar.md`) |
| 6. Environment variables (named, in-app) | **Settings → Environments**: named sets of workflow variables, activated per workflow ("Make Active"); the platform documents no OS-level env-var contract for Msty itself | Variables are in-app records, not process env — a port cannot inject them by exporting | docs.msty.ai/studio/v3/workspaces/environment (`content/v3/13.workspaces/1.environment.md`) |
| 7. Org-level policy (Enterprise) | Admins "can enable or disable the use of external online models for their teams. Including, allowing only specific online models to be used, or none at all." + user/team management, SSO (Entra ID), shared resources on customer S3-compatible storage, audit logs | The provider allowlist can be set centrally; per-team policy overrides individual configuration | docs.msty.ai/studio/v2/enterprise/overview (`content/v2/12.enterprise/0.overview.md`), /teams, /users, /storage, /sharing, /audit-log |
| 8. Per-model advanced parameters | `runtimeConfig`/`contextConfig`/`samplingConfig`/`thinkingConfig`/`toolConfig` JSON in Advanced Parameter or Provider Options, with presets and JSON import/export | Provider-native options (including provider-native tools: OpenAI Web Search/Code Interpreter, Anthropic Web Search/Web Fetch/Code Execution, Gemini URL Context, xAI web search, Groq Browser Search) are selected here | `content/v2/2.managing-models/7.advanced-configs.md`; `content/v2/2.managing-models/1.online-providers.md` ("Provider-Native Tools") |

**Gap, stated plainly:** there is no Msty file (path, format, or schema) that
names a provider, a base URL, or a key — the bridge cannot write Msty's provider
list the way it writes goose's or Crush's. Closing that gap would need either
(a) a documented Msty import for provider presets/connections (the parameter
preset JSON import/export is the only documented, file-shaped import surface and
carries no credentials), or (b) an Msty-side change (a startup flag, config
file, or import endpoint). Neither is documented, so neither is claimed.

## Not established

- Msty's local-service ports (Local AI Service, MLX, Vibe CLI Proxy) are
  configurable but no default port values are published (Ollama 11434 and LM
  Studio 1234/v1 defaults are the *servers'*, quoted in external-servers).
- Desktop app-data directory paths for Msty Studio itself are not published
  (only the Sidecar dir `~/Library/Application Support/MstySidecar` /
  `%APPDATA%\MstySidecar` is).
- Retry backoff semantics (exponential? jitter?) are not documented; only the
  `maxRetries: 3` count.
- No headers-based rate-limit reporting (e.g. `Retry-After` handling) is
  documented; quota management is token/day counters, not header parsing.