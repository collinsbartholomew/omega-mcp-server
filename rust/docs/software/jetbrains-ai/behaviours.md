# JetBrains AI — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** JetBrains AI Assistant is a **closed-source IDE plugin**
("AI Assistant 2026.3" in its own help), so every row is read from JetBrains' own
published help pages at www.jetbrains.com/help/ai-assistant/. The pages are public;
the 2026-12-14 read was re-fetched on 2026-12-17 and vendored as verbatim excerpts in
`rust/configs/fixtures/jetbrains-ai/` (`use-custom-models.quotes.md`, `mcp.quotes.md`,
`bring-your-own-key-byok.quotes.md`, `chat-mode.quotes.md`,
`configure-project-rules.quotes.md`, `licensing-and-subscriptions.quotes.md`,
`agent-skills.quotes.md`). Each row's Evidence cites the vendored section by the page's
own heading; JetBrains regenerates help-page anchors per build, so section headings are
cited instead of URL fragments (see the fixture README for which anchors went stale).

**JetBrains AI IS account-gated** (JetBrains AI subscription / JetBrains Central AI
access), but unlike most of the account-gated clients it has a **fully documented
BYOK path with real provider configuration**: six provider channels, each with named
fields. Those channels are the first section.

## The configuration channels JetBrains AI accepts, and how a provider is set through each

| Channel | What it is | How a provider is configured through it | Evidence |
|---|---|---|---|
| **1. JetBrains AI (default)** | `Settings \| Tools \| AI Assistant \| Providers & API keys` → **JetBrains AI** section → `Activate JetBrains AI` → `Log in to JetBrains Account`. | The account-gated default; the only route that guarantees every feature. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Enable JetBrains AI alongside custom models |
| **2. Anthropic** | A first-party BYOK provider: enter the **Key**, `Test Connection`, Apply. "Models from Anthropic, Google, and OpenAI are assigned to AI Assistant features automatically." | Key only. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect a third-party AI provider |
| **3. Google** | Two auth methods: `API key` (Vertex AI **express mode** key) or `ADC (Application Default credentials)` — "the Google Cloud credentials already configured in your environment, for example, by your local Google Cloud setup or a service account. Also specify the **Project ID** and **Location**." Both need a `Test Connection`. | Key, or ADC + Project ID + Location. | same |
| **4. OpenAI** | `Key` + `Test Connection`. Auto-assigned to features like Anthropic/Google. | Key only. | same |
| **5. Any OpenAI-compatible endpoint** | `URL` + `API Key` + optional **Tool calling** checkbox + `Test Connection`. "Models from OpenAI-compatible endpoints are not assigned to AI Assistant features automatically… assign the models to features." | This is the "every provider" channel: LiteLLM, vLLM, Ollama/LM Studio's OpenAI-compatible servers, gateways. | same |
| **6. Local models (Ollama, LM Studio)** | `Provider` = Ollama or LM Studio, `URL` of the local server, `Test Connection`, then assign in **Models Assignment** (Core features / Instant helpers / Context window). | Base URL + model assignment. Hard limits: "Agents cannot use local models" and "AI Assistant cannot call tools from configured MCP servers when you use local models." | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect local models |
| **7. AI Completion provider (separate)** | The **AI Completion** section accepts `OpenAI Compatible` as Provider, with `API key`, `Base URL`, `Model`, `Model context`, `Max output tokens`, and `Prompt schema` (`(fim) …`, `Zeta`, `Sweep`); `JetBrains` restores the default (Mellum). "It does not reuse or change the third-party AI provider that you use for AI Chat and other features." | A second, independent provider config for inline completion / next-edit suggestions. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Use a custom model for AI completion |
| **8. MCP servers (tools)** | `Settings \| Tools \| AI Assistant \| Model Context Protocol (MCP)`; JSON `mcpServers` with `command`/`args` (STDIO) or `url` (Streamable HTTP / SSE), plus `Working directory` and `Server level` (global or project). `Import from Claude` reuses an existing Claude Desktop config. | The tool-source channel; org-managed via IDE Services / JetBrains Central. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Connect to an MCP server |
| **9. Project rules** | `.aiassistant/rules/*.md` created from `Settings \| Tools \| AI Assistant \| Rules` → `New Project Rules File`, with `Rule type` ∈ `Always`, `Manually` (invoked with `@rule:`/`#rule:` or Add attachment), `By model decision` (needs an `Instruction`), `By file patterns` (needs `Patterns`, e.g. `*.kt`, `src/**`), `Off`. "By default, project rules are automatically added to each chat session." | Per-project instruction injection with fine-grained activation. | rust/configs/fixtures/jetbrains-ai/configure-project-rules.quotes.md (whole page) |

## Model routing (assignment, fallback, availability)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Two-list resolution | Each feature has a list of **assigned models** and some have **fallback models**. "If one of your available models is on the feature's list of assigned models, AI Assistant uses it. Otherwise, if the feature has fallback models, AI Assistant looks for one of your available models on the fallback list. If neither list contains an available model, the feature is unavailable." | Availability is a document-level, per-feature decision — not a per-request fallback. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §How automatic assignment works |
| Auto vs manual assignment | Anthropic/Google/OpenAI models are assigned automatically; OpenAI-compatible endpoints and local models must be assigned manually (Core features, Instant helpers, Context window). | A custom OpenAI-compatible provider is chat-only until assigned. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Choose models for AI Assistant features |
| Documented per-feature model lists | In-editor code generation requires Anthropic Claude 4.5 Sonnet, Gemini 2.5 Pro, or GPT-4o; documentation/tests/Git-conflict resolution need Gemini 2.5 Pro or GPT-4o; RustRover's Fix with AI needs Claude 3.7 Sonnet; instant helpers need Gemini 2.0/2.5 Flash or GPT-4o/GPT-4o mini; completion uses Mellum by default (AI Enterprise can use Claude 4.5/3.5 Haiku or Sonnet, Gemini 2.5/2.0 Flash, GPT-5 mini/4o/4o mini). | These are the only models that make a feature work. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §List of assigned and fallback models |
| Fallback list | "Anthropic models: Claude 4.5 Sonnet, Claude 4 Sonnet, Claude 3.7 Sonnet, Claude 3.5 Sonnet, Claude 4.5 Haiku, Claude 3.5 Haiku / Google models: Gemini 2.5 Pro, Gemini 2.5 Flash, Gemini 2.0 Flash / OpenAI models: GPT-4o, GPT-4o mini". | A 12-entry fallback vocabulary. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Fallback models |
| Hybrid operation | "To keep all features available, use your own models together with a JetBrains AI subscription. In this case, AI Assistant uses JetBrains AI models for the features that your models do not support." | BYOK + subscription is the documented best configuration. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Choose models for AI Assistant features |
| Local-model context window | "The default model context window for local models is 64 000 tokens. You can change it in the Models Assignment section." | Local models get an explicit, tunable window. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect local models |
| Code completion path | Separate: `AI Completion` provider is `OpenAI Compatible` with `Model context` and `Max output tokens`; a *code completion model* supports FIM, a *next edit prediction model* supports FIM and predicts edits. "The model needs to be built for code completion. General-purpose chat models are usually not suitable." "If AI Assistant recognizes the model, it selects the matching schema automatically." | Completion is a distinct routing decision from chat. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Use a custom model for AI completion |

## Configuration resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| One authentication method at a time | AI Assistant supports BYOK, JetBrains AI, local models and agents, and onboarding docs tell you to clear auth first: "revoke agent authorization, log out of JetBrains AI, or set Provider to None if you use BYOK." | Exactly one primary route is active; hybrid = BYOK + subscription. | rust/configs/fixtures/jetbrains-ai/bring-your-own-key-byok.quotes.md (whole page) |
| Org layer | "If your organization manages AI centrally through JetBrains IDE Services or JetBrains Central, an administrator can preconfigure the MCP servers available to you and control whether you can add your own." For providers: "an administrator can set the AI provider for you and control whether you can connect your own models… the choice of providers might be limited, or this option might be unavailable." | An org profile can pin the provider and forbid BYOK. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Model Context Protocol (MCP); use-custom-models.quotes.md §Use third-party and local models |
| MCP server levels | Each server is global or project-only, changeable in the Level column; a project's servers are only visible in that project. | Repo-level MCP is opt-in per project. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Change the server level |
| MCP auto-enable | "If you want to automatically start newly added MCP servers or servers whose configuration was changed, enable the Automatically enable new and changed MCP servers setting." | New/changed servers auto-start only when enabled. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Connect to an MCP server |
| Project rules default | "By default, project rules are automatically added to each chat session, so AI Assistant adheres to the provided guidelines." | Instructions are on by default; the rule type decides when each file applies. | rust/configs/fixtures/jetbrains-ai/configure-project-rules.quotes.md (whole page) |
| Attachment vs `.aiignore` | "some files may be explicitly marked as restricted in the `.aiignore` file. Adding them as context bypasses this restriction, allowing AI Assistant to process them." | A manual attachment defeats the ignore file. | rust/configs/fixtures/jetbrains-ai/chat-mode.quotes.md §Add attachments manually |
| No config file | Provider keys, providers, MCP servers and rules are stored by the IDE; JetBrains publishes no on-disk config path for AI Assistant settings. | A port must drive the IDE settings UI/registry, or a documented JSON export, not a file. | (no documented path) |

## Streaming, trimming, timeouts, limits

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Streaming transports | MCP supports Streamable HTTP with "both request/response and streaming interactions" plus SSE for legacy servers. | Streaming exists at the tool layer. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Model Context Protocol (MCP) |
| Message/attachment trimming | "If attachments exceed a certain share of the model context window, AI Assistant trims them so that the request fits the model's capacity." + "Files and folders may not always be included in full if their size exceeds the language model's context window." A "Set a message trimming threshold" control exists in chat-mode. | Effective context is smaller than the window. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Use third-party and local models; chat-mode.quotes.md §Set a message trimming threshold |
| Image ceiling | 20 MB per attached image. | Hard limit. | rust/configs/fixtures/jetbrains-ai/chat-mode.quotes.md §Add attachments manually |
| Local-model limits | No agents, no MCP tools with local models. | Agentic work requires a cloud provider. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect local models |
| Quota accounting | Monthly AI credits, reset every 30 days from first use, consumed "dynamically for each interaction based on several factors, primarily the number of tokens used". | Usage is token-based, not per-request. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |
| Approximate credit yields | "One AI credit gives you about: ~10 requests to generate code in AI Chat. ~40 requests to generate code in the editor. ~25 requests to explain selected code fragments with AI. ~280 requests to write documentation. ~140 requests to generate commit messages." | Routing has a measurable unit cost. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |
| Tiers & limits | AI Trial (10 credits/trial), AI Free (3 / 30 days), AI Pro ($10 / 10), AI Ultimate ($30 / 35); org tiers AI Pro $20 / 20, AI Ultimate $60 / 70, AI Enterprise $60 "On par with AI Ultimate quota, or higher". AI Free is unavailable in Android Studio and in Community editions of PyCharm/IntelliJ; AI Free/Ultimate require 2025.1+; Ultimate requires 2024.2.1+. | Availability is version- and edition-gated. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Available license tiers |
| Credit purchase/expiry | Purchased credits valid 12 months, used only after the monthly quota, shared across an organization, "not available for use in China". | Residual-credit order is documented. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |
| High-usage drivers | Long threads, expensive models, extensive agent use. | Quota consumption is a routing input. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |
| Regional gating | The JetBrains AI service is unavailable in China since 13 July 2026; AI Pro via All Products Pack/dotUltimate and AI Free "cannot be activated if the IDE license is obtained through the License Server". | Territory depends on the model route, not the key. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §JetBrains AI plans and usage |

## Retries, concurrency, idempotency

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Provider-side retries | Not documented. JetBrains publishes no retry count, backoff, `Retry-After` handling, or rate-limit headers for either the JetBrains AI service or a BYOK provider. | Unknown — see Not established. | (no page) |
| Concurrency | Not documented. No statement about parallel requests, parallel subagents, or a per-model concurrency cap. | Unknown. | (no page) |
| MCP server lifecycle | Servers are started/stopped per the checkbox, reconnected on demand, and logged per server in the `mcp` folder under the IDE logs. No documented restart policy. | A failed server's recovery is manual. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Get MCP server logs |
| Idempotency | Not documented. | Unknown. | (no page) |

## MCP tools (documented tool surface)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Tool invocation | "It can trigger them automatically when processing your request, or you can invoke them manually by typing the appropriate / command in the chat." | Tools may be auto-triggered. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Connect to an MCP server |
| Universal toolset | The docs list a universal toolset plus Xdebug tool names (`xdebug_evaluate_expression`, `xdebug_get_debugger_status`, `xdebug_get_stack`, `xdebug_get_threads`, `xdebug_get_value_by_path`, `xdebug_list_breakpoints`, `xdebug_set_breakpoint`, `xdebug_start_debugger_session`, `xdebug_get_frame_values`), and run-configuration tools (`execute_run_configuration`, `get_run_configurations`). | Tool naming is documented and stable. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Universal tools + grep windows for `xdebug_*`, `execute_run_configuration`, `get_run_configurations` |
| Database object attachment | Attach a specific database object or schema via `@dbObject:` or Add Attachment → Database Schema (DataGrip / IDEs with Database Tools from 2025.2). | Extra context channels. | rust/configs/fixtures/jetbrains-ai/chat-mode.quotes.md §Use @mentions |
| Skills | Agent skills are a separate documented feature (`agent-skills.html`, "install skills"). | A second extension surface. | rust/configs/fixtures/jetbrains-ai/agent-skills.quotes.md §Install skills |
| ACP agents | "In JetBrains IDEs 2025.3.2 and later, you can also install ACP-compatible agents from the ACP registry. Using ACP agents does not require a JetBrains AI subscription." | A third route that bypasses both the subscription and BYOK provider. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |

## Not established

- **No rate-limit, retry, backoff, timeout, concurrency, or streaming-timeout behaviour is
  published** for JetBrains AI Assistant, for either the JetBrains AI service or BYOK.
- **No config file path** for provider keys, MCP servers, or rules is published (all are IDE
  settings screens); the storage format is unknown.
- No MCP server `Failed`/`Starting` status label is published, and no verbatim error strings
  exist for connection failures.
- No exit codes exist (plugin, not CLI).
- No live setup of JetBrains AI Assistant was performed from this host, so nothing above is
  an observation.