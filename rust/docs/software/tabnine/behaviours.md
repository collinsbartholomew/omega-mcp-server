# Tabnine — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** Tabnine is account-gated and its clients are closed source,
so every row is read from Tabnine's published documentation at docs.tabnine.com,
which exposes a **Markdown twin of every page** (`append .md`) plus a documentation
`ask` query endpoint (`GET <page>.md?ask=…&goal=…`). The 2026-12-14 read was
re-vendored on 2026-12-17 into `rust/configs/fixtures/tabnine/`: the complete
Markdown twin of every cited page (sha256 per file), plus re-runs of the corpus's
doc-endpoint questions (`ask1-exit-codes.md`, `ask2-base-url-format.md`,
`ask3-token-limits.md`, `ask4-config-layering.md`, `ask5-startup-notice.md`,
`ask6-rate-limit-message.md`, `ask7-login-required.md` — the endpoint's answers are
model-generated and non-deterministic, so each file records the exact question,
goal and response hash). Rows cite the vendored file plus the page's own section
heading. Three distinct surfaces are covered
because Tabnine documents them separately and they behave differently:
(1) the **legacy Tabnine CLI** (maintenance mode, deprecated after 2026-12-31),
(2) the **Tabnine Plugin for OpenCode** (the current CLI), and (3) the **Tabnine
Agent inside IDE plugins**.

**Tabnine IS account-gated** — model inference is Tabnine-served, and the OpenCode
plugin's catalogue is locked to `tabnine/*` — but an admin *can* connect the
organization's own provider endpoints through **Self-Managed Models**, and a user can
supply a personal API key per self-managed model. Those are the concrete channels,
listed first; the gap is named where it is a gap.

## The configuration channels Tabnine accepts, and how a provider is set through each

| Channel | What it is | How a provider is configured through it | Evidence |
|---|---|---|---|
| **1. Self-Managed Models (Admin Console → Models → Add model)** | The primary provider channel: a four-step wizard — ① Provider (ChatGPT, Amazon Bedrock, Gemini Enterprise Agent Platform (formerly GCP Vertex AI), Azure AI Foundry, or an **OpenAI-compatible endpoint**), ② Credentials, ③ Model Details, ④ Model Availability. Bedrock needs "region, access key ID, secret access key, and an optional custom endpoint"; Google Agent Platform supports OAuth 2.0 / Google Sign-In as an alternative to a service-account JSON; Bedrock supports AWS SSO / IAM Identity Center via **Workload Identity Federation** (region + IAM Role ARN, optional cross-region inference prefix, external ID, custom endpoint). Model Details: **Technical Model Name**, Display Name, **Maximum Content Length**, **Maximum Tokens Per Request**, **Maximum Response Tokens**, toggles **Use Responses API** / **Supports Image Attachments** / **Enable Thinking/Reasoning**, **Custom Headers** (with `%EMAIL%`/`%TEAM%` placeholders resolved per request), advanced pricing (input/output/input-cache/output-cache) and **Advanced Properties** JSON (e.g. temperature, top_p, top_k), then **Run Test**. Availability can be limited to specific teams via the `updateTeamsFeatures` API. | This is how any OpenAI/Anthropic/OpenAI-compatible provider becomes selectable in the client. **Gap: the base URL field's exact format for an OpenAI-compatible endpoint is not specified** (the docs ask endpoint says so explicitly); only Bedrock documents a custom endpoint. | rust/configs/fixtures/tabnine/administering-tabnine.self-managed-models.md; rust/configs/fixtures/tabnine/ask2-base-url-format.md |
| **2. Per-user personal API keys** | A self-managed model can require per-user auth; then "Each developer must then provide a personal API key for that model." Managed in the TUI with `/tabnine-model-key` (also the command palette's "Set a personal API key for a model"). The CLI verifies the key with the provider before saving; the key is stored **on the Tabnine server** for the user and model, never in the local config, key-value storage, or `auth.json`, and never sent in chat requests. | The only per-user credential channel, and it is server-side. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |
| **3. Authentication (account-gated default)** | Browser login or a PAT (`t9u_…`/`t9ci_…`) created in the admin console; credentials in opencode's shared `auth.json` under provider id `tabnine` at `${XDG_DATA_HOME:-~/.local/share}/opencode/auth.json`, which is shared with a personal opencode install that added the plugin. | No provider key is accepted for the account route — the account is the credential. | same |
| **4. Auth environment variables** | `TABNINE_TOKEN` (PAT; "the recommended variable and has the highest priority"), `TABNINE_JWT` (legacy, used verbatim), `TABNINE_REFRESH_TOKEN`; plus `TABNINE_LOGIN_CALLBACK_HOST`, `OAUTH_CALLBACK_PORT`, `TABNINE_HOST`. At startup the highest-priority env credential is applied, **overwriting any prior interactive login**. | The CI/headless channel; it overrides interactive logins. | same; rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.scripts-and-ci.md |
| **5. OpenCode config files (plugin)** | `~/.tabnine/opencode/config/opencode.json` (the Tabnine copy the `tabnine` launcher points at) — used for `model` ("Pin a default model") and the top-level `mcp` map; a project root `opencode.json`/`opencode.jsonc` for project scope. The Tabnine config is merged **after** project files and overrides them. | Model pinning and MCP servers; **no provider/base-URL keys** (the plugin's catalogue is `tabnine/*` only). | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md; rust/configs/fixtures/tabnine/ask4-config-layering.md |
| **6. Legacy CLI `settings.json`** | Scopes (highest→lowest): System (`/etc/tabnine-cli/settings.json`, `/Library/Application Support/TabnineCli/settings.json`, `C:\ProgramData\tabnine-cli\settings.json`), Workspace `<project>/.tabnine/agent/settings.json`, User `~/.tabnine/agent/settings.json`, System Defaults (`…/system-defaults.json`), Schema defaults. Settings are **deep-merged**; paths overridable with `TABNINE_CLI_SYSTEM_SETTINGS_PATH` / `TABNINE_CLI_SYSTEM_DEFAULTS_PATH`. "Workspace settings from untrusted folders are ignored." | The legacy CLI's full behavioural surface — including `model.name`, approval modes, retries, sandbox, telemetry. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.md, rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md |
| **7. MCP servers (all three surfaces)** | Plugin: top-level `mcp` in `opencode.json` with `{type: "local", command: [...], environment, enabled, timeout}` or `{type: "remote", url, headers, oauth, enabled, timeout}`. Legacy CLI: top-level `mcpServers` in `settings.json` with `command`/`args`/`env`/`cwd`/`timeout` (default 600000 ms) or `url`/`type`/`headers`, plus `trust`, `description`, `includeTools`, `excludeTools`; managed with `tabnine mcp add/list/enable/disable/remove`. IDE Agent: `.tabnine/mcp_servers.json` (project) or `~/.tabnine/mcp_servers.json`. | The tool-source channel on every surface. | rust/configs/fixtures/tabnine/getting-started.tabnine-agent.mcp-intro-and-setup.mcp-server-config.md; rust/configs/fixtures/tabnine/ask4-config-layering.md |
| **8. Hooks** | `hooksConfig` + per-event arrays under the `hooks` key: `BeforeTool`, `AfterTool`, `BeforeAgent`, `AfterAgent`, `Notification`, `SessionStart`, `SessionEnd`, `PreCompress`, `BeforeModel`, `AfterModel`, `BeforeToolSelection`; `hooksConfig.{enabled,notifications,disabled}`. | Side effects on lifecycle events (exit `2` blocks a tool). | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md; rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.hooks.md |

## Precedence and file layering

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Legacy CLI precedence | System Settings > Workspace > User > System Defaults > Schema defaults, deep-merged (only overrides needed). System Defaults are "organization-wide baseline configuration that individual users can override"; System Settings "override everything". | An admin's System file wins over every user/project choice. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md |
| Plugin config layering | 1 personal global `~/.config/opencode/opencode.json`, 2 project `opencode.json`/`opencode.jsonc`, 3 Tabnine `~/.tabnine/opencode/config/opencode.json` (highest). "Changes are read at startup, so restart `tabnine` after editing." | The vendor config wins last. | rust/configs/fixtures/tabnine/ask4-config-layering.md |
| Plugin model pinning | `"model": "tabnine/claude-4-5-sonnet"` in the Tabnine copy = "Everywhere (all sessions)"; in a project root = one project; "The Tabnine config is merged after project files, so it overrides them when both set `model`." When no default is pinned, opencode's default applies. | Default-model resolution is documented. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |
| MCP shallow merge | Legacy CLI: "MCP servers use a **shallow merge** strategy: workspace-level servers merge with (not replace) user-level servers. If the same server name exists in both scopes, the higher-priority scope wins." Plugin: org MCP governance still applies, and "a blocked server is removed for the session". | Same-named servers resolve to the highest scope; others accumulate. | rust/configs/fixtures/tabnine/getting-started.tabnine-agent.mcp-intro-and-setup.mcp-server-config.md; rust/configs/fixtures/tabnine/ask4-config-layering.md |
| Enablement state | Separate file: `~/.tabnine/agent/mcp-server-enablement.json`; `tabnine mcp enable/disable <name>` accept a `--session` flag for session-only changes; "Servers are enabled by default." | Disabling does not delete config. | rust/configs/fixtures/tabnine/getting-started.tabnine-agent.mcp-intro-and-setup.mcp-server-config.md |
| IDE MCP precedence | "The documentation does not specify precedence between the project and home files" for `.tabnine/mcp_servers.json` vs `~/.tabnine/mcp_servers.json`. | Unknown. | rust/configs/fixtures/tabnine/ask4-config-layering.md |
| `TABNINE_HOST` resolution | Order: the `host` plugin option in your config (written when a host is set at install time) → `TABNINE_HOST` → `https://console.tabnine.com`. Setting it during install writes it into the config and prints that it was used. | A self-hosted/redirected backend is reachable via this knob. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |

## Approval, trust, sandbox, security

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Approval modes (legacy CLI) | `general.defaultApprovalMode` ∈ `default` (always ask), `auto_edit` (auto-approve edit tools, ask for shell), `plan` (read-only). | Autonomy is user-configurable. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.md |
| YOLO mode | "YOLO mode (auto-approve everything) can only be enabled via the command line with `--yolo` or `--approval-mode=yolo`. It cannot be set in the settings file." `security.disableYoloMode: true` blocks it even from flags. | A CLI-only escape hatch that policy can disable. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.md; rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md |
| Approval security switches | `security.disableAlwaysAllow`, `security.enablePermanentToolApproval` ("Allow for all future sessions"), `security.autoAddToPolicyByDefault` (defaults low-risk approvals on), `security.toolSandboxing`, `security.blockGitExtensions` (default true), `security.allowedExtensions` (regex allowlist), `security.folderTrust.enabled` (default true), `security.enableConseca` (context-aware checker), and environment-variable redaction (`security.environmentVariableRedaction.{enabled,allowed,blocked}`, default off). | The documented security posture surface. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md |
| Sandbox | `tools.sandbox` = `true`/`false`, a string command name (`"docker"`, `"podman"`), or an object with `enabled`, `command`, `image`, `allowedPaths`, `networkAccess`; requires restart. | Command execution can be containerised. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md |
| Folder trust | `/permissions` manages folder trust; "Workspace settings from untrusted folders are ignored." | Untrusted repos cannot change settings. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.md; rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.commands.md |
| Recovery | `general.checkpointing.enabled` (default false) enables session checkpointing; `/restore [tool_call_id]` restores project files to a pre-tool state and lists available checkpoints. | Undo is a documented recovery path. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md; rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.commands.md |

## Retries, timeouts, limits, streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Network retries | `general.retryFetchErrors` (default true) — "The CLI will automatically retry network fetch errors". | Retry is on by default. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md |
| Retry budget | `general.maxAttempts` default **10**, and "this cannot be set higher than 10". | A bounded, documented retry ceiling. | same |
| Shell inactivity | `tools.shell.inactivityTimeout` default **300** seconds ("maximum number of seconds without output"). | A long-silent shell command is cut off. | same |
| Context compression | `model.compressionThreshold` default **0.7** — "the context usage fraction that triggers compression". | Compaction fires at 70% context use. | same |
| Loop protection | `model.disableLoopDetection` (default false) — infinite-loop detection is on by default. | A runaway turn is stopped. | same |
| Turn limit | `model.maxSessionTurns` default `-1` (unlimited). | No default cap on turns. | same |
| Tool-output truncation | `tools.truncateToolOutputThreshold` default **40000** chars; `tools.searchMaxChars` default **50000**; `tools.searchOutputLimitEnabled` (true); `tools.summarizeToolOutput` per-tool token budgets (e.g. `{"run_shell_command": {"tokenBudget": 2000}}`). | Output size caps before the model sees it. | same |
| MCP request timeout | `timeout` per server, default **600000 ms (10 minutes)**. | A slow MCP server gets 10 minutes. | rust/configs/fixtures/tabnine/getting-started.tabnine-agent.mcp-intro-and-setup.mcp-server-config.md |
| Tool filtering | `includeTools` (allowlist; all tools enabled when omitted), `excludeTools` ("Tools to disable even if exposed by the server"), `trust` ("When `true` and the workspace is trusted, tools from this server are auto-approved without confirmation"), plus `--allowed-mcp-server-names server1,server2` (comma or space separated) which restricts which servers load. | Per-server tool gating and a server allowlist flag. | same |
| Streaming / output | Legacy CLI `output.format` ∈ `text`/`json`; plugin `tabnine run --format default|json`. | Machine-readable output exists in both. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md; rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.scripts-and-ci.md |
| Session retention | `general.sessionRetention.{enabled,maxAge=30d,maxCount,minRetention=1d}` — "Automatic cleanup of old chat sessions". | Old sessions are deleted by default after 30 days. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md |
| Plan-mode model routing | `general.plan.modelRouting` default true — "Automatically switches between Pro (planning) and Flash (implementation) models". | Two-model routing inside one session. | same |
| Terminal background polling | `ui.terminalBackgroundPollingInterval` default **60** s. | Theme auto-switch cadence. | same |
| Memory / directory scan | `context.discoveryMaxDirs` default **200**. | Bounded memory-file discovery. | same |

## Quota, limits, tier behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Regular-user limit | "A monthly fair-use limit of **1 billion tokens per user**… When reached, additional model interactions are blocked until the limit resets." | A hard monthly token cap. | rust/configs/fixtures/tabnine/ask3-token-limits.md |
| Service-account limits | "Separate monthly limits apply per service account: **5 billion tokens on Business** and **50 billion on Enterprise**." | Automation identities get their own budget; docs recommend service accounts for agentic CI. | same |
| Cost caps | Admins can set a monthly organization-wide token-cost cap and a monthly per-user token-cost cap in Cost Control; also a monthly **team** cost cap — "Requests for that team are blocked once it is reached, until the next reset period." | Dollar-denominated quotas, not token counts. | same |
| Warning cadence | Warning toasts at **80%, 90%, 95%, 100%** of a configured limit. | Predictable pre-block warning. | rust/configs/fixtures/tabnine/ask3-token-limits.md; rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.troubleshooting.md |
| Scope of limits | "Quota and license limits also apply to headless runs, and limits apply to self-managed models as well as Tabnine-managed models." | BYOK models are still metered. | same |
| Overage strategy | `billing.overageStrategy` ∈ `ask`/`always`/`never` — "how to handle quota exhaustion". | Client-side policy on exceeding quota. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md |
| LLM Priority Scheduling | Admins "assign a numeric priority (1–100) to each team, controlling which teams are served first when the self-hosted model is under heavy load". | A documented queuing/priority control for self-hosted models. | rust/configs/fixtures/tabnine/administering-tabnine.llm-priority-scheduling.md |

## Environment, networking, telemetry

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Proxy | "**Proxy**: `HTTP_PROXY`, `HTTPS_PROXY`, and `NO_PROXY` (lowercase variants too) are honored by default, with no opt-in flag needed. All outbound traffic (LLM, auth, model discovery, MCP) inherits them. Proxy credentials may be embedded in the proxy URL." The launcher appends `localhost,127.0.0.1` to `NO_PROXY`. | Standard env-based proxying, no config keys. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.troubleshooting.md |
| Custom CA | The bundled opencode binary trusts the OS certificate store on every launch; `NODE_EXTRA_CA_CERTS` adds a PEM bundle; `NODE_TLS_REJECT_UNAUTHORIZED=0` disables verification (not recommended). | CA handling is env/OS based. | same |
| Legacy CLI proxy | `NODE_USE_ENV_PROXY=1` + `HTTP_PROXY`/`HTTPS_PROXY` (documented on the legacy CLI page). | The legacy client needed an opt-in flag. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.troubleshooting.common-issues.md |
| Telemetry | `telemetry.{enabled,otlpEndpoint,otlpProtocol (grpc|http),logPrompts,outfile}`. | OTLP export for telemetry. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md |
| Memory files | `context.fileName`, `context.importFormat` (`tree`/`flat`), `context.loadMemoryFromIncludeDirectories`, `context.includeDirectories`, `context.fileFiltering.{respectGitIgnore,respectGeminiIgnore,enableRecursiveFileSearch,enableFuzzySearch,customIgnoreFilePaths}`; `TABNINE.md` files are the memory format and `/memory reload` reloads them. | Memory and ignore-file behaviour. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md; rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.commands.md |
| Custom commands | TOML files in `~/.tabnine/agent/commands/` (global) and `<project>/.tabnine/agent/commands/` (project; project wins on name collision), with `prompt` + `description`, `{{args}}` shell-escaped inside `!{...}`, `@{...}` file injection. | User-extensible prompt surface. | commands.md |
| IDE integration | `ide.enabled` (default false); `/ide` manages status. | IDE coupling is opt-in. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.settings.settings-reference.md; rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.commands.md |

## Product-state behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Legacy CLI is EOL | "Tabnine CLI is in maintenance mode. As of 6.6, we have stopped active development. It will receive only critical updates through December 31, 2026. After that, we will fully deprecate it. We are transitioning CLI users to Tabnine Plugin for OpenCode." | Anything written against the legacy CLI has a hard expiry. | every legacy CLI page's banner |
| Binary reassignment | "Installed the Tabnine plugin for OpenCode? That installer reassigns the `tabnine` command to the newer, opencode-based CLI and renames this one to `tabnine-legacy`." | Two CLIs may coexist under different names. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.md |
| Shared sign-in | One Tabnine sign-in "covers both the Tabnine copy of opencode and your own opencode install (if you added the Tabnine plugin there during install)". | Sign-in state is shared across installs. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |
| Model discovery | "At startup, the plugin discovers the agent-capable models available to your account and adds them to the list." | Model list is dynamic per account. | same |
| Model slug collisions | Numeric suffixes (`-2`, `-3`, …) keep colliding slugs distinct. | Keys are stable and disambiguated. | same |
| Self-managed model listing | "On entering the Model Details step, Tabnine calls your provider's model listing API and auto-populates available models (v6.3.0) a searchable dropdown… If the model listing API call fails or returns empty, the field falls back to a plain text input." | A provider listing API is a dependency of the wizard. | rust/configs/fixtures/tabnine/administering-tabnine.self-managed-models.md |
| Custom header placeholders | `%EMAIL%` and `%TEAM%`, resolved server-side per request from the authenticated session; an unresolvable placeholder "is replaced with an empty string"; values are composed (e.g. `user-%EMAIL%`), stored in the Tabnine server config and visible only to admins. They do not override the wizard's auth headers. | Per-user attribution to a gateway without local secrets. | rust/configs/fixtures/tabnine/administering-tabnine.self-managed-models.md |

## Not established

- **No exit codes are published for either CLI** (verified via Tabnine's docs ask
  endpoint — re-run and vendored at `rust/configs/fixtures/tabnine/ask1-exit-codes.md`,
  which answers "The docs do not specify exit codes for the Tabnine CLI process
  itself—including its non-interactive or CI runs" and points to the hook exit codes as
  the only contract), and no HTTP status table for the Tabnine API or self-managed
  model calls.
- No rate-limit headers, no retry-after semantics, and no per-request concurrency limits
  are published; the only rate/limit model is monthly token quotas and team cost caps.
- The base-URL field format for an OpenAI-compatible self-managed model, and how to
  register a provider not in the wizard's list, are not documented.
- The IDE Agent's project-vs-home MCP file precedence is not documented.
- No live run of `tabnine` was performed from this host (no account), so nothing above is
  an observation.