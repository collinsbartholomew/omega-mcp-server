# JetBrains AI — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** JetBrains AI Assistant is a **closed-source IDE plugin**
(shown as "AI Assistant 2026.3" in its own help), so nothing could be read from
source. What JetBrains does publish is a status vocabulary of its own, and this table
is that:

1. **Feature-availability statuses** — the documented tri-state of "feature works /
   falls back / is unavailable", which is the closest thing JetBrains offers to a
   status code and is what actually gates agentic work.
2. **MCP server connection statuses** (the Status column of the MCP settings table)
   and the transport/support matrix per surface.
3. **Authentication statuses** (`Test Connection`, `Provider` set to `None`, logging
   out of JetBrains AI, revoking agent authorization) and the region-availability
   gate on the JetBrains AI service.
4. **Quota statuses** — the AI-credit exhaustion state and what remains available.

There are no process exit codes (it is a plugin, not a CLI) and JetBrains publishes
no HTTP status table for the JetBrains AI service or for BYOK provider calls, so
those rows are "does not exist" / "not established" rather than invented.

Evidence: www.jetbrains.com/help/ai-assistant/{mcp,use-custom-models,
bring-your-own-key-byok,chat-mode,configure-project-rules,
licensing-and-subscriptions}.html, all labelled `AI Assistant 2026.3 Help`; fetched
2026-12-14 and kept at `~/research/jb-*.html|txt`. Page footers date the content
(27 May 2026, 07 December 2026, 14 October 2026, 04 August 2026).

## Feature-availability statuses (documented resolution machine)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| feature works | A model you have available is on the feature's **assigned models** list, so AI Assistant uses it. | Info | — | use-custom-models.html#how-automatic-assignment-works |
| fallback | No model on the assigned list is available, but one is on the feature's **fallback models** list, so AI Assistant uses that instead. | Info | No action; the model that serves the feature is not the one you picked. | same |
| feature unavailable | Neither list contains an available model — "If neither list contains an available model, the feature is unavailable." | Error | Add a provider whose model is on the list, or keep a JetBrains AI subscription. | same |
| features covered by JetBrains AI | With both custom models and a JetBrains AI subscription active, "AI Assistant uses JetBrains AI models for the features that your models do not support." | Info | Best-effort coverage. | use-custom-models.html#choose-models-for-ai-assistant-features |
| assignment not automatic | "Models from OpenAI-compatible endpoints are not assigned to AI Assistant features automatically. After you connect the endpoint, assign the models to features." Until then they are "available only in AI Chat". | Warning | Assign Core features / Instant helpers / Context window in Models Assignment. | same |
| local-model assignment | Ollama/LM Studio models are likewise "available only in AI Chat" until assigned in Models Assignment. | Warning | Assign them. | same#connect-local-models |
| code completion / NES unaffected | "AI completion features, such as inline code completion and next edit suggestions, do not use the models assigned in this section." They use JetBrains models unless a different AI Completion provider is configured. | Info | Configure the AI Completion section separately. | same; use-custom-models.html#use-a-custom-model-for-ai-completion |
| tool-calling capability | An OpenAI-compatible endpoint only needs "if the model can call tools from MCP servers, enable Tool calling" during setup. | Info | Enable for MCP tools. | use-custom-models.html#connect-a-third-party-ai-provider |

## MCP server statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| connected | The server started and connected; "the tools provided by the MCP server become available to AI Assistant". Its tool list is shown by clicking the icon in the Status column. | Info | — | mcp.html |
| stopped | The server's checkbox is deselected and Apply is clicked — it is stopped, its tools withdrawn. | Info | Re-enable. | same (Stop the MCP server) |
| reconnected | Select the server and click Reconnect. | Info | Use after a drop. | same (Reconnect to the MCP server) |
| stopped/failed (implied, no named status) | JetBrains names no `Failed`/`Starting` status label; the Status column's exact states are not enumerated in the docs. Debug via the `mcp` folder under the IDE logs directory (Help → Show Log in Explorer/Finder). | Warning | Read the per-server logs. | same (Get MCP server logs) |
| `Server level` | Each server is marked global or project-only; the Level column's button changes it. | Info | Per-project scoping. | same (Change the server level) |

## Transport / surface support matrix (a documented status matrix)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| STDIO / Streamable HTTP / SSE (legacy) | AI Assistant "supports the following transport mechanisms": STDIO (subprocess), Streamable HTTP (single endpoint, request/response and streaming), and SSE "for legacy MCP servers". | Info | Use Streamable HTTP unless the server only speaks legacy SSE. | mcp.html |
| org-managed | "If your organization manages AI centrally through JetBrains IDE Services or JetBrains Central, an administrator can preconfigure the MCP servers available to you and control whether you can add your own." | Warning/Error | Ask the admin; you may be unable to add servers. | mcp.html; use-custom-models.html |
| org-managed providers | "an administrator can set the AI provider for you and control whether you can connect your own models… the choice of providers might be limited, or this option might be unavailable." | Warning/Error | Same. | use-custom-models.html |

## Authentication / connection statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `Test Connection` | The documented check after entering a key/URL/ADC for every provider and for the AI Completion provider. "AI Assistant shows whether it recognizes the model and supports it for AI completion." For the completion model, `Test Connection does not check [that the endpoint serves] this [model]`. | Info | Treat a passing Test Connection as reachability, not model availability. | use-custom-models.html |
| `Provider` = `None` | BYOK is cleared by setting Provider to None in Providers & API keys (or by revoking agent authorization / logging out of JetBrains AI) — documented as the prerequisite before BYOK onboarding when another auth method is configured. | Info | Set None before re-running BYOK onboarding. | bring-your-own-key-byok.html |
| logged out | "In the JetBrains AI section, click Log out." After logging out "you can configure other authentication options to keep using AI Assistant". | Info | Reconfigure or log back in. | licensing-and-subscriptions.html |
| log in | `Activate JetBrains AI` → `Log in to JetBrains Account`. | Info | Requires an active subscription for full functionality. | use-custom-models.html#enable-jb-ai-alongside-custom-models |
| service unavailable in China | "Since July 13, 2026, the JetBrains AI service is no longer available in China. You can still use AI Assistant there with your own API keys or third-party and local models." Also: purchased AI credits are not available for use in China. | Error (service) | Use BYOK; the JetBrains AI service is unreachable regardless of key. | licensing-and-subscriptions.html |
| ACP agents need no subscription | "In JetBrains IDEs 2025.3.2 and later, you can also install ACP-compatible agents from the ACP registry. Using ACP agents does not require a JetBrains AI subscription." | Info | An escape hatch for availability. | same |

## Quota statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| quota available | AI credits remain; the JetBrains AI widget shows "The monthly credits left counter … The progress bar … The date under the progress bar indicates when the monthly quota resets." | Info | — | licensing-and-subscriptions.html |
| quota exhausted | "Once the quota for the current period is exhausted, you have the following options: Wait for the next 30-day cycle… (Trial, AI Pro, AI Ultimate) Purchase AI credits… Use a different license… Upgrade to a higher tier… Configure AI Assistant to use models from third-party providers or set up agents." | Error | Any of the five documented options. | same |
| purchased-credit ordering | "AI Assistant starts using your purchased AI credits only after your monthly quota is fully used… Once the new monthly quota is available, AI Assistant switches back to using it." | Info | Top-ups are a residual source. | same |
| widget display quirk | "Currently, the progress bar has only two states: Fully filled as long as at least one AI credit. Empty when the balance reaches zero. This implementation is temporary." | Warning | A full bar is not a quantity. | same |
| high-usage cause | Long threads, expensive models, and extensive agent use are the documented drivers of quota consumption. | Info | New chat per task, cheaper models, higher tier. | same |

## Not established

- **No process exit codes exist** — JetBrains AI Assistant is an IDE plugin; there is no CLI
  and no documented exit status. (Junie's CLI, a separate product, has its own folder.)
- **No HTTP status table is published** for the JetBrains AI service or for BYOK provider
  calls; JetBrains documents no 429/401 handling, no rate-limit headers, and no retry
  behaviour.
- The MCP Status column's full state names (e.g. `Failed`, `Starting`, `Connecting`) are not
  enumerated in the docs; only connected/stopped/reconnect behaviour is described.
- The settings storage path for provider configuration inside the IDE is not documented
  (Providers & API keys is a settings screen; no config-file path is published).
- No live setup of JetBrains AI Assistant was performed from this host, so nothing above is
  an observation.