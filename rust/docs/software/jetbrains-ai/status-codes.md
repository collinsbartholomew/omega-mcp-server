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
licensing-and-subscriptions}.html, all labelled `AI Assistant 2026.3 Help`; re-fetched
2026-12-17 from the live pages and vendored as verbatim excerpts in
`rust/configs/fixtures/jetbrains-ai/`, which rows cite by the page's own section
heading. Page footers date the content (03 August 2026 chat-mode, 04 August 2026
BYOK, 14 August 2026 MCP, 07 October 2026 skills, 14 October 2026 licensing, 07 December
2026 use-custom-models, 27 May 2026 project rules; each is recorded in the fixture README).

## Feature-availability statuses (documented resolution machine)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| feature works | A model you have available is on the feature's **assigned models** list, so AI Assistant uses it. | Info | — | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §How automatic assignment works |
| fallback | No model on the assigned list is available, but one is on the feature's **fallback models** list, so AI Assistant uses that instead. | Info | No action; the model that serves the feature is not the one you picked. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §How automatic assignment works |
| feature unavailable | Neither list contains an available model — "If neither list contains an available model, the feature is unavailable." | Error | Add a provider whose model is on the list, or keep a JetBrains AI subscription. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §How automatic assignment works |
| features covered by JetBrains AI | With both custom models and a JetBrains AI subscription active, "AI Assistant uses JetBrains AI models for the features that your models do not support." | Info | Best-effort coverage. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Choose models for AI Assistant features |
| assignment not automatic | "Models from OpenAI-compatible endpoints are not assigned to AI Assistant features automatically. After you connect the endpoint, assign the models to features." Until then they are "available only in AI Chat". | Warning | Assign Core features / Instant helpers / Context window in Models Assignment. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Choose models for AI Assistant features |
| local-model assignment | Ollama/LM Studio models are likewise "available only in AI Chat" until assigned in Models Assignment. | Warning | Assign them. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect local models |
| code completion / NES unaffected | "AI completion features, such as inline code completion and next edit suggestions, do not use the models assigned in this section." They use JetBrains models unless a different AI Completion provider is configured. | Info | Configure the AI Completion section separately. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Choose models for AI Assistant features, §Use a custom model for AI completion |
| tool-calling capability | An OpenAI-compatible endpoint only needs "if the model can call tools from MCP servers, enable Tool calling" during setup. | Info | Enable for MCP tools. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect a third-party AI provider |

## MCP server statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| connected | The server started and connected; "the tools provided by the MCP server become available to AI Assistant". Its tool list is shown by clicking the icon in the Status column. | Info | — | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Connect to an MCP server |
| stopped | The server's checkbox is deselected and Apply is clicked — it is stopped, its tools withdrawn. | Info | Re-enable. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Stop the MCP server |
| reconnected | Select the server and click Reconnect. | Info | Use after a drop. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Reconnect to the MCP server |
| stopped/failed (implied, no named status) | JetBrains names no `Failed`/`Starting` status label; the Status column's exact states are not enumerated in the docs. Debug via the `mcp` folder under the IDE logs directory (Help → Show Log in Explorer/Finder). | Warning | Read the per-server logs. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Get MCP server logs |
| `Server level` | Each server is marked global or project-only; the Level column's button changes it. | Info | Per-project scoping. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Change the server level |

## Transport / surface support matrix (a documented status matrix)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| STDIO / Streamable HTTP / SSE (legacy) | AI Assistant "supports the following transport mechanisms": STDIO (subprocess), Streamable HTTP (single endpoint, request/response and streaming), and SSE "for legacy MCP servers". | Info | Use Streamable HTTP unless the server only speaks legacy SSE. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Model Context Protocol (MCP) |
| org-managed | "If your organization manages AI centrally through JetBrains IDE Services or JetBrains Central, an administrator can preconfigure the MCP servers available to you and control whether you can add your own." | Warning/Error | Ask the admin; you may be unable to add servers. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Model Context Protocol (MCP) |
| org-managed providers | "an administrator can set the AI provider for you and control whether you can connect your own models… the choice of providers might be limited, or this option might be unavailable." | Warning/Error | Same. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Use third-party and local models |

## Authentication / connection statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `Test Connection` | The documented check after entering a key/URL/ADC for every provider and for the AI Completion provider. "AI Assistant shows whether it recognizes the model and supports it for AI completion." For the completion model, `Test Connection does not check [that the endpoint serves] this [model]`. | Info | Treat a passing Test Connection as reachability, not model availability. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect a third-party AI provider |
| `Provider` = `None` | BYOK is cleared by setting Provider to None in Providers & API keys (or by revoking agent authorization / logging out of JetBrains AI) — documented as the prerequisite before BYOK onboarding when another auth method is configured. | Info | Set None before re-running BYOK onboarding. | rust/configs/fixtures/jetbrains-ai/bring-your-own-key-byok.quotes.md (whole page) |
| logged out | "In the JetBrains AI section, click Log out." After logging out "you can configure other authentication options to keep using AI Assistant". | Info | Reconfigure or log back in. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §JetBrains AI plans and usage |
| log in | `Activate JetBrains AI` → `Log in to JetBrains Account`. | Info | Requires an active subscription for full functionality. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Enable JetBrains AI alongside custom models |
| service unavailable in China | "Since July 13, 2026, the JetBrains AI service is no longer available in China. You can still use AI Assistant there with your own API keys or third-party and local models." Also: purchased AI credits are not available for use in China. | Error (service) | Use BYOK; the JetBrains AI service is unreachable regardless of key. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §JetBrains AI plans and usage |
| ACP agents need no subscription | "In JetBrains IDEs 2025.3.2 and later, you can also install ACP-compatible agents from the ACP registry. Using ACP agents does not require a JetBrains AI subscription." | Info | An escape hatch for availability. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §JetBrains AI plans and usage |

## Quota statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| quota available | AI credits remain; the JetBrains AI widget shows "The monthly credits left counter … The progress bar … The date under the progress bar indicates when the monthly quota resets." | Info | — | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |
| quota exhausted | "Once the quota for the current period is exhausted, you have the following options: Wait for the next 30-day cycle… (Trial, AI Pro, AI Ultimate) Purchase AI credits… Use a different license… Upgrade to a higher tier… Configure AI Assistant to use models from third-party providers or set up agents." | Error | Any of the five documented options. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |
| purchased-credit ordering | "AI Assistant starts using your purchased AI credits only after your monthly quota is fully used… Once the new monthly quota is available, AI Assistant switches back to using it." | Info | Top-ups are a residual source. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |
| widget display quirk | "Currently, the progress bar has only two states: Fully filled as long as at least one AI credit. Empty when the balance reaches zero. This implementation is temporary." | Warning | A full bar is not a quantity. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |
| high-usage cause | Long threads, expensive models, and extensive agent use are the documented drivers of quota consumption. | Info | New chat per task, cheaper models, higher tier. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |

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