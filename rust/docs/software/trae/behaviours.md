# Trae — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** "everything that affects agentic work" for TRAE means
its config resolution and precedence, its MCP registration and file layout, its
retry/timeout/streaming behaviour, concurrency, session handling, its behaviour
when a provider key is missing or invalid, its rate limits and tier transitions
— and, because TRAE is one of the account-gated clients, the last section answers
concretely what TRAE **does** accept: its custom-model channel (API format,
request URL, model ID, API key, validation), its MCP file formats and paths, its
permission-mode file (`global.json`), and its subagent file paths with their
override rules. Every row cites a docs.trae.ai page (fetched 2026-12-13).

## Config resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Model configuration lives in Settings>Models | "In the IDE or Agent window, go to Settings>Models" — the model management panel; Add Model supports "Preset model provider" or "Custom Model" | No provider config *file* is needed or published: the UI form is the storage | docs.trae.ai/ide/models |
| Project-level MCP file | "Create an mcp.json file in the .trae/ directory under the project root" — "When the corresponding capabilities are needed, TRAE will automatically load the relevant MCP server configuration from this file." Requires toggling Settings>MCP → "Enable Project MCP" first | A project file does configure servers; it must be explicitly enabled | docs.trae.ai/ide/add-mcp-servers |
| Project vs global MCP | Global MCP servers: Settings>MCP panel (+ marketplace "Create from Market", "Create Manually", "Raw Config (JSON)" paste into TRAE's mcp.json). Project MCP servers "only work in the projects that they are added to" | Scope is a real distinction: a server can be global or project-only | docs.trae.ai/ide/add-mcp-servers |
| Subagent override rules | "A project subagent overrides a user subagent with the same name." / "For multiple subagents with the same name of the same type… only the first loaded subagent takes effect. Later ones are ignored." | Two-level precedence with first-load-wins within a level — a shadowed subagent silently disappears | docs.trae.ai/ide/subagents |
| Sandbox permission precedence | "Read and write permissions inherit the current user's permissions; when read-write and read-only permissions conflict, **read-only permissions take precedence**." Root "/" is read-only by default ("all directories not explicitly declared as writable are read-only") | The default-deny filesystem rule is what shapes command success | docs.trae.ai/ide/sandbox |
| Untrusted-project warning | "Ensure all project files in the workspace are from trusted sources to avoid security risks from malicious configuration files." | Project config files are executable policy, not inert data | docs.trae.ai/ide/add-mcp-servers |
| Privacy-mode dependency | "Privacy mode is only effective when your TRAE account is logged in. Once logged out, Privacy mode is no longer active." | An account state changes data handling mid-session | docs.trae.ai/ide/privacy-mode |

## MCP registration (the extension point)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Transports | "In TRAE, MCP servers support three transport types: stdio, SSE, and Streamable HTTP." stdio runs Local; SSE and Streamable HTTP run "Local / Remote" | Both a local command and a remote URL can be registered | docs.trae.ai/ide/model-context-protocol |
| Agent-window runtime split | "(Agent window only) Select a runtime environment for the MCP server: **Local**: Local MCP server can only be used in local and worktree tasks. **Cloud**: Cloud MCP server can only be used in cloud tasks." | The same server cannot serve both local and cloud tasks — routing is task-kind dependent | docs.trae.ai/ide/add-mcp-servers |
| stdio config shape | Fields `command` (required; "must be located in the system PATH or use the full path"; "**must not contain spaces, otherwise parsing errors will occur**"), `args` (list of strings), `env` (string values) | A space in the command is a documented parse failure | docs.trae.ai/ide/add-mcp-servers |
| HTTP config shape | `url` (required, valid HTTP/HTTPS URL), `headers` (custom headers, e.g. `Authorization: Bearer …`) | Auth is a plain header the operator supplies | docs.trae.ai/ide/add-mcp-servers |
| Timeout knobs | stdio: env `START_MCP_TIMEOUT_MS` and `RUN_MCP_TIMEOUT_MS` (both documented as 60000 ms in the example). HTTP: the same names as **headers** | Startup and per-call timeouts are configurable per server, per transport type | docs.trae.ai/ide/add-mcp-servers |
| Variable reference | "Currently, only `${workspaceFolder}` is supported." — replaced with the project root at server start | The only variable expansion available; no env passthrough beyond the literal `env` map | docs.trae.ai/ide/add-mcp-servers |
| Marketplace flow | "Add > Create from Market" → pick a server → "fill the JSON configuration information" → Confirm; "For MCP servers marked as 'Local', NPX or UVX needs to be installed locally" | Marketplace installs still land as JSON config | docs.trae.ai/ide/add-mcp-servers |
| Per-agent tool selection | Built-in "Agent": "All configured MCP servers are automatically added to this agent. You can enable or disable MCP servers for it on its edit page." Custom agents: "In the Tools - MCP section of the Create Agent panel, select the MCP servers and the tools within those MCP servers for the agent to use." | Tool availability is per agent, not global | docs.trae.ai/ide/use-mcp-servers-in-agents |
| MCP logs | Output panel (⌘⇧U / Ctrl+Shift+U), channel "MCP Server Host"; or the server list's gear icon → Logs | The documented diagnostics path for a failing server | docs.trae.ai/ide/check-mcp-server-logs |
| Install links | A separate "MCP server install links" page exists (one-click install links) | Another registration channel | docs.trae.ai/ide/mcp-server-install-links |

## Retry, timeout, streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| No published retry policy | TRAE documents **no** client-side retry/backoff parameters (no retry count, no jitter). What is documented: queue timeouts (4050/4051/4052) and "try again during off-peak hours" as the remediation for throttling | The bench must assume *no* client retry: a 429-shaped throttling fails the call | docs.trae.ai/ide/error-codes (3004, 4007, 4050-4052) |
| Model request timeout | 993/995 "Network request timed out" — "the current model is likely under heavy load and could not return results within the specified time" | Timeouts are surfaced as codes; no value is published | docs.trae.ai/ide/error-codes |
| Device-sleep interruption | 976: "possibly due to device screen shutdown causing process or network interruption"; docs advise keeping the device active during long tasks | A sleeping host kills long agent runs | docs.trae.ai/ide/error-codes |
| Output truncation | 987: "Output is too long, please enter 'continue' to get more." — "The model's reply is too long and has been automatically truncated." | Streaming responses are truncated autonomously; resuming is an explicit 'continue' | docs.trae.ai/ide/error-codes |
| Thinking-round limit | 4000002: "Model thinking limit reached, please enter 'Continue' to get more." | Reasoning rounds are capped; continuation is manual | docs.trae.ai/ide/error-codes |
| Stream corruption | 992: "An interruption or data format error occurred while receiving the data stream returned by the model." | Confirms streamed responses; corruption is a documented failure | docs.trae.ai/ide/error-codes |
| MCP timeouts | `START_MCP_TIMEOUT_MS` / `RUN_MCP_TIMEOUT_MS` (60000 in docs) | Tool startup/call timeouts are operator-configurable | docs.trae.ai/ide/add-mcp-servers |

## Concurrency, context, sessions

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Concurrency cap (documented symptom) | 600: "When executing multiple concurrent tasks, access to local database may time out. Retry after reducing the number of application windows and concurrent tasks." | Concurrency is bounded in practice by an undocumented limit; overload surfaces as 600 | docs.trae.ai/ide/error-codes |
| Max mode limits | "Ultra-large context window: … expanded to a maximum of 1M" · "Large-scale tool invocation: A single task supports up to 200 rounds of tool invocation" · "Long file reading: Up to 750 lines can be read at a time" | Per-task tool rounds and read size are hard-capped; Max mode changes all three | docs.trae.ai/ide/max-mode |
| Tool-call rounds (custom models) | Advanced setting "Tool Call Rounds": "Set the maximum number of tool call rounds the model can perform in a single task… If left empty, TRAE uses its built-in optimal default value." | Per-model override of the tool-round budget | docs.trae.ai/ide/models |
| Context window (custom models) | Advanced setting "Context Window (Token)": max input tokens per request and output tokens per response; preset or manual; "If left empty, TRAE uses its built-in optimal default values. Default values vary by model." | A wrong context window routes oversized prompts to failures | docs.trae.ai/ide/models |
| Per-chat context | "Each chat has its own independent context management process." "When a new chat is started, the previous context will be cleared." | Sessions are per-chat; new chat = clean state | docs.trae.ai/ide/context-compaction |
| Auto compaction | "when the context used exceeds the allowed context window, the system will automatically trigger context compaction **once**"; manual Compact button; "the context window available to the model and the context usage rate for the current round are displayed at the bottom of the chat content" | One automatic compaction per chat, then manual — the model sees a rewritten context after that | docs.trae.ai/ide/context-compaction |
| Compaction availability | "Limitations: Only available for the built-in 'Agent' and other agents with Max mode enabled." | Non-Agent agents without Max mode get no compaction | docs.trae.ai/ide/context-compaction |
| Subagent isolation | "Subagents have independent context windows. Their intermediate reasoning and execution steps do not pollute the chat history of 'Agent'" | Delegated work consumes its own budget and returns only a summary | docs.trae.ai/ide/subagents |
| Suspended-task expiry | 4000100/4000101: "A task that has been suspended for an extended period (for example, more than 24 hours) fails to execute upon resumption due to cache expiration." | Session state older than ~24h is not resumable | docs.trae.ai/ide/error-codes |
| Loop guards | 4000009/4000012: repeated tool calls / repeated content → "the request has been proactively interrupted" | The client self-terminates runaway loops; a bench must expect mid-run aborts | docs.trae.ai/ide/error-codes |

## Missing / invalid provider key, and custom-model validation

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Key validation on add | "TRAE will call the provider's API to check whether the API key is valid: If the connection is successful, the model will be added to the model list. If the connection fails, the window will display error messages and logs returned by the provider." | A bad key is caught at configuration time with the provider's own error text — before any chat | docs.trae.ai/ide/models |
| Wrong model name | 984: "Incorrect model name, please verify it matches the provider's name." | The model ID must equal the provider's exact name | docs.trae.ai/ide/error-codes |
| Custom model failure | 4054: "The request of your custom model failed. Check whether your custom model service is available and verify that the relevant configuration is correct." | Custom-model failures are attributed to the service/config, not TRAE | docs.trae.ai/ide/error-codes |
| Provider errors relayed | 4028: "{original error information provided by the model provider}" — "TRAE has forwarded the original error message from the provider to you." | The provider's status text reaches the user verbatim under code 4028 | docs.trae.ai/ide/error-codes |
| Model enable/disable | "After enabling, the custom model will appear in the model list of the chat input box; after disabling, the model will remain on the model management panel but will not appear in the model list of the chat input box." | A disabled model is invisible to selection | docs.trae.ai/ide/models |
| Vision gate | Advanced setting "Image Input Support": "the model itself must support vision understanding"; 7000: "The current model does not support questions containing images." | Image input is per-model opt-in | docs.trae.ai/ide/models; docs.trae.ai/ide/error-codes |

## Rate limits, quotas, tier transitions

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Rate limiting exists | Codes 3004 and 4007 both state "The request triggered a rate limiting policy. You can try again during off-peak hours." | Off-peak retry is the documented remedy; no headers or reset times are published | docs.trae.ai/ide/error-codes |
| Daily quotas | 4011 "AI Chat usage today has reached the limit."; 4021 "The number of sessions today has reached the upper limit" | Daily chat/session caps reset tomorrow | docs.trae.ai/ide/error-codes |
| Monthly quota + on-demand | "After your monthly Basic Usage is exhausted, you will no longer be able to use AI chat." On-Demand: billed by token "according to the official standard API pricing of the model provider", $3 payment trigger, settlement on toggle-off and membership end, payment retry every 3 minutes, "If payment fails, you will not be able to continue using TRAE's AI services." | Tier transition changes both availability and who pays | docs.trae.ai/ide/on-demand-usage |
| Tier feature gating | New plans: Free ($0/month, "Auto mode only" model selection), Lite $8, Pro $20, Pro+ $60, Ultra $200 with Dollar Usage quotas $8/$20/$60/$200; "Some models are available only after you upgrade to the new plan."; price protection for existing monthly subscribers | A plan decides which models exist — model lists are entitlements | docs.trae.ai/ide/new-plans-and-billing; docs.trae.ai/ide/models |
| Auto mode model policy | "In Auto mode, the system intelligently selects the appropriate built-in model by comprehensively considering response speed, performance, and resource usage" and "After enabling the Auto mode, the system will not use the custom models added by you." | Auto mode is built-in-models-only: custom models are excluded from routing | docs.trae.ai/ide/auto-mode |
| Region/device gating | 4013 region restriction; device limit 3 concurrent sign-ins (TRAE, TraeWork Desktop, TRAE Mobile count; TraeWork Web does not) | Access itself is entitlement-gated | docs.trae.ai/ide/error-codes; docs.trae.ai/ide/device-limit |

## Auto-run and permissions (they change what a call is allowed to do)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Auto-Run settings | Settings>Conversation → Auto-Run: "Automatically Run MCP" switch for IDE and/or SOLO mode; command execution mode "Auto-Run" for IDE and/or SOLO mode | Approval behaviour is a settings-level toggle | docs.trae.ai/ide/auto-run-and-security |
| Auto-run commands | "When using the agent, commands are always auto-run **outside the sandbox**" when command mode is Auto-Run; "This mode bypasses all security checks" | Sandbox and auto-run interact: auto-run = no isolation | docs.trae.ai/ide/auto-run-and-security; docs.trae.ai/ide/sandbox |
| First-time MCP auth | "All external MCP server connections require your explicit authorization the first time." | A new server needs one approval before tools route | docs.trae.ai/ide/auto-run-and-security |
| Sandbox file map | Read-only: `.vscode`, root `/` (default-deny). Read-write: project dir except `.trae`, `.vscode`, `.git`; temp dirs (macOS `/tmp`, `/var/folders`, `$TMPDIR`; Windows `~/AppData/Local/Temp`, `~/AppData/LocalLow/Temp`; Linux `/tmp`, `$TMPDIR`); cache dirs; `~/.local/lib|bin|share` (macOS/Linux) / LOCALAPPDATA tool paths (Windows); language toolchains | Which paths a command may write is a fixed, documented allowlist | docs.trae.ai/ide/sandbox |
| Sandbox OS support | "macOS · Windows (including native Windows operating system and remote WSL 2) · Linux: Debian 10 or later, Ubuntu 20.04 or later (should be implemented via Remote SSH and bubblewrap)" | Sandbox availability is platform-dependent | docs.trae.ai/ide/sandbox |
| Permission modes | "Manual Approval" (sandbox on, user confirms each), "Automatic Approval" (sandbox on; "approval decisions are made… by TRAE's built-in LLM Guardian" — "if the user uses a custom model, this model will do the evaluation"), "Full Access" (sandbox off, no checks). "Custom configurations are managed through the `global.json` file" | Approval authority can be delegated to a custom model — a routing consequence | docs.trae.ai/ide/permission-and-approval |
| Deletion safety | "After the agent deletes files using the built-in deletion tool, the deleted files can be found in the operating system's recycle bin." | Recoverable deletes | docs.trae.ai/ide/auto-run-and-security |

## The operator's "every provider" test — what TRAE DOES accept

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Custom Model (the primary channel) | Settings>Models → Add Model → **Custom Model**, with: **API Format** = "OpenAI Chat Completions" ("Compatible with the OpenAI /v1/chat/completions API specification. Suitable for most OpenAI-compatible model services") or "Anthropic Messages" ("Compatible with the Anthropic /v1/messages API specification"); **Custom Request URL** — either Full URL (e.g. `https://api.openai.com/v1/chat/completions`, `https://api.anthropic.com/v1/messages`) or base URL ("TRAE appends the request path based on the selected API format"); **Model ID**; **Display Name**; **API Key** | **Any** OpenAI-compatible or Anthropic-compatible provider is configurable through the app's own form — the answer to "it has no config file" | docs.trae.ai/ide/models |
| Preset providers with keys | "Preset model provider: Select models from TRAE's preset model providers and model lists, and add models by entering the API key as prompted"; provider parameters include Provider, Config Type ("Pay-as-you-go", "Coding Plan", "Agent Plan"), Model (preset or "Other Models" with an entered model ID), API Key | Third-party plans are usable as TRAE models | docs.trae.ai/ide/models |
| Advanced per-model settings | Model Series (GPT-5, Gemini-3, Deepseek-4, Default) with documented effects — e.g. GPT-5 series: "Temperature is fixed at 1… TopP is set to 0, and TopK is set to 50", "Input limit increased to 240,000 tokens, output limit increased to 32,000 tokens"; Gemini-3: "Temperature is set to 0.1, TopP is set to 0.9, and TopK is set to 50", "Input limit increased to 184,000… 16,000"; Deepseek-4: "Thinking mode enabled by default", "Input limit increased from the default 112,000 to 616,000 tokens, output limit increased from the default 16,000 to 384,000 tokens", "does not support multimodal Input (such as images)" | Hyperparameters and context limits are silently rewritten per series — the port must not fight them | docs.trae.ai/ide/models |
| Sampling ranges | Temperature [0, 2], Top P [0, 1], Top K [1, 100] — "If left empty, TRAE uses the model provider's built-in defaults" | Request bodies are normalized by TRAE | docs.trae.ai/ide/models |
| MCP file formats | Project `mcp.json` at `.trae/mcp.json` (stdio/HTTP shapes above); global servers via Settings>MCP UI; "Raw Config (JSON)" paste into TRAE's own mcp.json | Three registration surfaces, all JSON | docs.trae.ai/ide/add-mcp-servers |
| Subagent files | User: `~/.trae-cn/agents/{my_agent}.md` (macOS/Linux) / `%userprofile%/.trae-cn/agents/{my_agent}.md` (Windows); Project: `{project_folder}/.trae/agents/{my_agent}.md` | Agent definitions are files — the writeable surface | docs.trae.ai/ide/subagents |
| Permission config file | "Custom configurations are managed through the `global.json` file" (custom permission modes, global permission policies) | A second JSON file surface | docs.trae.ai/ide/permission-and-approval |
| IDE extension surface | "You can install extensions from TRAE's extension store or from the marketplace of VS Code, or you can directly install extensions by installing local .vsix files into TRAE" (documented Marketplace URL template: `https://marketplace.visualstudio.com/_apis/public/gallery/publishers/${fieldA}/vsextensions/${fieldB}/${version}/vspackage`) | VS Code-extensions are installable — an extension could carry provider config if one existed | docs.trae.ai/ide/manage-extensions |
| Environment variables | **None documented** for TRAE itself: the pages above use only the Settings UI, the `env` map inside an MCP server config, and `${workspaceFolder}` inside an mcp.json. (The sandbox page references `TMPDIR`/`XDG_CACHE_HOME`/`LOCALAPPDATA` only as writable directories.) | A port cannot env-var its way into TRAE; the custom-model form is the channel | docs.trae.ai/ide/add-mcp-servers; docs.trae.ai/ide/sandbox |
| CLI | **None** — TRAE publishes no CLI, hence no flags | No scriptable provider registration exists | docs.trae.ai/ide/* (no CLI page in the catalog) |

**Gap, stated plainly:** there is no TRAE *file* that holds a model provider's
base URL + key: the Custom Model form is stored inside the app, not on disk, so
the bridge cannot write it. Closing the gap would need TRAE to publish an
import/export for model connections (the MCP "Raw Config (JSON)" paste is the
closest documented analogue and carries no credentials) or a documented config
file for models. Neither exists in the current documentation.

## Not established

- TRAE's own retry/backoff policy (counts, delays) is not published; only
  queue-timeout and throttling codes exist.
- HTTP status codes TRAE's backend returns are not published (codes are its own
  numbering), and provider statuses arrive verbatim under code 4028.
- The internal name/format of TRAE's own `mcp.json` (the global server store) is
  not documented — only the project `.trae/mcp.json` schema is.
- Whether `~/.trae-cn` (documented for the CN region) has a non-CN counterpart is
  not stated in the pages fetched; the docs quote `~/.trae-cn/agents/` verbatim
  for "macOS & Linux".