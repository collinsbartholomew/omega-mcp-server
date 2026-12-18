# JetBrains AI — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** JetBrains AI Assistant is a closed-source IDE plugin, so
this is the **literal text its help pages quote** — button labels, settings fields,
the JSON configuration shapes, and the prose statements that function as error
messages. Where the docs describe a state without quoting a string, it is marked as
a paraphrase. Sources: www.jetbrains.com/help/ai-assistant/{mcp,use-custom-models,
bring-your-own-key-byok,chat-mode,configure-project-rules,
licensing-and-subscriptions}.html, all labelled `AI Assistant 2026.3 Help`. The pages
are public; the 2026-12-14 read was re-fetched on 2026-12-17 and vendored as verbatim
excerpts in `rust/configs/fixtures/jetbrains-ai/`, and each row's Evidence cites the
vendored section by the page's own heading (JetBrains regenerates help-page anchors
per build, so headings are cited rather than URL fragments).

## Configuration / onboarding messages (verbatim labels)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| setup | `Settings \| Tools \| AI Assistant \| Providers & API keys` | The settings path for provider configuration. | Navigate there. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Use third-party and local models |
| setup | `Settings \| Tools \| AI Assistant \| Model Context Protocol (MCP)` | The settings path for MCP. | — | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Connect to an MCP server |
| setup | `Third-party AI providers` (section), `Provider`, `URL`, `API Key`, `Key`, `Base URL`, `Model`, `Project ID`, `Location`, `Test Connection`, `Continue`, `Apply`, `Models Assignment`, `Core features`, `Instant helpers`, `Context window`, `Model context`, `Max output tokens`, `Prompt schema`, `Tool calling`, `JetBrains AI`, `Activate JetBrains AI`, `Log in to JetBrains Account`, `Log out` | The documented field/button vocabulary for each channel. | Fill the fields for the chosen channel. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect a third-party AI provider |
| auth method | `API key` / `ADC (Application Default Credentials)` — "use the Google Cloud credentials already configured in your environment, for example, by your local Google Cloud setup or a service account. Also specify the Project ID and Location." | Google's two auth modes. | Pick one; ADC needs project+location. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect a third-party AI provider |
| vertex auth | `API key` – "use an API key for Vertex AI in express mode" | Vertex express mode. | — | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect a third-party AI provider |
| clear auth | `Provider` = `None` — documented as how to clear BYOK ("set Provider to None if you use BYOK"), alongside "revoke agent authorization, log out of JetBrains AI" | How to reset authentication. | Do this before BYOK onboarding if another method is configured. | rust/configs/fixtures/jetbrains-ai/bring-your-own-key-byok.quotes.md (whole page) |
| MCP config | `{"mcpServers": {"yourServerName": {"command": "path-or-command-to-start-server", "args": ["optional-arguments-passed-to-server"]}}}` and `{"mcpServers": {"yourServerName": {"url": "https://example.com/mcp"}}}` | The two documented MCP JSON shapes (local/remote). | Use them verbatim. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §JSON configuration examples |
| MCP dialog | `New MCP Server`, `JSON configuration`, `Working directory`, `Server level`, `Import from Claude`, `Automatically enable new and changed MCP servers` | The Add-MCP-server dialog's fields. | Working directory "allows you to use relative paths in arguments instead of absolute paths". | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Connect to an MCP server |
| MCP tools review | "To review the list of available tools, click the icon in the Status column" | Tool discovery UI. | — | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Connect to an MCP server |
| completion provider | `AI Completion` section, `OpenAI Compatible` / `JetBrains` as Provider, with `API key`, `Base URL`, `Model`, `Model context`, `Max output tokens`, `Prompt schema` | The separate AI-completion provider config. | "To return to the default models, select `JetBrains`." | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Use a custom model for AI completion |
| completion schema | `(fim) DeepSeek` / `Zeta` / `Sweep` — "a (fim) schema for your code completion model's family (for example, (fim) DeepSeek), or an edit prediction schema (such as Zeta or Sweep) for a next edit prediction model" | When the model is unrecognized you must pick the prompt schema. | Choose by model type. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Use a custom model for AI completion |
| prompts | "Additionally, if you have an existing MCP server configuration in Claude Desktop, you can reuse it by clicking Import from Claude" | Claude Desktop import. | All configured servers are added to the table. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Connect to an MCP server |

## Documented behaviour statements that act as messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| feature unavailable | "If neither list contains an available model, the feature is unavailable." | The user-visible outcome when no assigned or fallback model is available. | Add a matching provider or keep a JetBrains AI subscription. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §How automatic assignment works |
| assignment gap | "Models from OpenAI-compatible endpoints are not assigned to AI Assistant features automatically. After you connect the endpoint, assign the models to features." / "Until you assign models, these models are available only in AI Chat." | Custom models silently limited to chat. | Assign in Models Assignment. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Choose models for AI Assistant features |
| local model limits | "Agents cannot use local models." / "AI Assistant cannot call tools from configured MCP servers when you use local models." | Two hard limits on Ollama/LM Studio. | Use a cloud provider for agents and MCP tools. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Connect local models |
| completion model check | "`Test Connection` does not check this [that the Base URL serves the Model]. AI Assistant shows whether it recognizes the model and supports it for AI completion." | A passing test does not prove model availability. | Read the recognition result. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Use a custom model for AI completion |
| trimming | "Files and folders may not always be included in full if their size exceeds the language model's context window. In such cases, the file or folder contents are trimmed and only partially added to the context." | Attachment trimming. | See "Set a message trimming threshold". | rust/configs/fixtures/jetbrains-ai/chat-mode.quotes.md §Add attachments manually |
| attachment trimming | "If attachments exceed a certain share of the model context window, AI Assistant trims them so that the request fits the model's capacity. This also applies to local models." | Automatic trimming for custom models. | Raise the context window or attach less. | rust/configs/fixtures/jetbrains-ai/use-custom-models.quotes.md §Assign models manually |
| image limit | "The attached image cannot exceed 20 MB in size." | Image attachment ceiling. | Shrink the image. | rust/configs/fixtures/jetbrains-ai/chat-mode.quotes.md §Add attachments manually |
| `.aiignore` bypass | "some files may be explicitly marked as restricted in the .aiignore file. Adding them as context bypasses this restriction, allowing AI Assistant to process them." | Explicit warning that UI attachment bypasses `.aiignore`. | Don't attach restricted files. | rust/configs/fixtures/jetbrains-ai/chat-mode.quotes.md §Add attachments manually |
| org preconfiguration | "If your organization manages AI centrally through JetBrains IDE Services or JetBrains Central, an administrator can preconfigure the MCP servers available to you and control whether you can add your own. As a result, some MCP servers might already be set up, and you might not be able to connect additional servers." | The org-managed message. | Contact the admin. | rust/configs/fixtures/jetbrains-ai/mcp.quotes.md §Model Context Protocol (MCP) |
| region gate | "Since July 13, 2026, the JetBrains AI service is no longer available in China. You can still use AI Assistant there with your own API keys or third-party and local models." | A documented unavailability message for a whole region. | Use BYOK. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §JetBrains AI plans and usage |
| quota options | "Once the quota for the current period is exhausted, you have the following options: Wait for the next 30-day cycle when the quota resets. (Trial, AI Pro, AI Ultimate) Purchase AI credits to continue using AI features beyond your monthly quota. Use a different license if you have multiple JetBrains AI licenses. Upgrade to a higher tier to renew the quota. Configure AI Assistant to use models from third-party providers or set up agents." | The exhaustion message with five options. | Pick one. | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |
| rules guidance | "Project rules let you define guidelines that AI Assistant follows in chat mode." / rule types `Always`, `Manually`, `By model decision`, `By file patterns`, `Off` | The project-rules vocabulary, with invocation via `@rule:` or `#rule:` or the Add attachment action, and `Patterns` such as `*.kt` or `src/**`. | Configure in `Settings \| Tools \| AI Assistant \| Rules`. | rust/configs/fixtures/jetbrains-ai/configure-project-rules.quotes.md (whole page) |
| license display | "The monthly credits left counter shows how many AI credits you have left out of your subscription quota. The progress bar reflects overall usage and decreases as you use cloud-based features. The date under the progress bar indicates when the monthly quota resets." | The JetBrains AI widget's text. | — | rust/configs/fixtures/jetbrains-ai/licensing-and-subscriptions.quotes.md §Quota and AI credits FAQ |

## Not established

- JetBrains publishes no verbatim error strings for a failed `Test Connection`, a rejected
  API key, a provider outage, a rate limit, or an MCP server failure; the MCP Status column's
  state labels are not named in the docs.
- No message catalogue exists for the AI Chat UI beyond the button/field labels quoted above,
  and no verbatim text for what the assistant says when a model request fails.
- No live setup of JetBrains AI Assistant was performed from this host, so nothing here is an
  observed capture.