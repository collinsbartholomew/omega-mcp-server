# Cursor — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** "everything that affects agentic work" here covers
config resolution and precedence, the file layout per surface, MCP registration,
retry/timeout/streaming behaviour, concurrency, sessions, behaviour when a
provider key is missing or invalid, rate limits and tier transitions — and,
because Cursor is one of the account-gated clients, the last section answers
concretely what the client **does** accept: per-provider API keys in Settings >
Models (OpenAI, Anthropic, Google, Azure OpenAI, AWS Bedrock), a custom
inference base URL for the Terminal UI, the `mcp.json`/plugin/hook/skill file
surfaces, and the team/organization Admin APIs. Sourcing is as in status-codes.md:
the live successor documentation (docs.grok.com/build — docs.cursor.com redirects
there) plus the live Cursor-branded repositories. All fetched 2026-12-13.

## Config resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Home-folder files are per-machine | "Config in your home folder applies only on the machine where it lives." | A config written on one machine does not reach cloud agents | docs.grok.com/build/agents-window/customize-cursor |
| Per-surface file table | Editor reads `~/.cursor/skills/`, `~/.agents/skills/`, `~/.cursor/agents/`, `~/.cursor/commands/`, `~/.cursor/mcp.json`, `~/.cursor/hooks.json`, `~/.cursor/plugins/local/` (last "if local plugin imports are allowed"); the legacy CLI (`cursor-agent`) reads the same except `~/.cursor/agents/`; **hosted Cloud Agents read none of them**; a self-hosted worker reads them on the worker machine | Which files matter depends on where the run executes — local editor/CLI vs hosted cloud | docs.grok.com/build/agents-window/customize-cursor |
| Project vs global MCP | "**Project Configuration** — Create `.cursor/mcp.json` in your project… **Global Configuration** — Create `~/.cursor/mcp.json` in your home directory" | Project servers are workspace-scoped; global servers apply everywhere the editor/CLI runs | docs.grok.com/build/agents-window/mcp |
| Rules scopes | Project rules (`.cursor/rules/*.mdc`), User Rules ("Global to your Grok Build environment"), Team Rules ("Team-wide rules managed from the dashboard. Available on Team and Enterprise plans"), AGENTS.md | Rule selection is a four-way scope decision | docs.grok.com/build/agents-window/rules |
| Team rules win | "Team Rules work alongside other rule types and **take precedence** to ensure organizational standards are maintained across all projects."; "**Enforce this rule**: When enabled, the rule is required for all team members and cannot be disabled in Customize." | An enforced team rule overrides user configuration | docs.grok.com/build/agents-window/rules |
| Extension order for hooks | Load order is "enterprise, team, project, and user hooks" | Later scopes can layer on; an admin hook can observe everything | docs.grok.com/build/agents-window/hooks |
| `.mdc` vs `.md` rule split | "A plain `.md` file in `.cursor/rules` is ignored by the rules system… The Terminal UI… reads every `*.md` file in `.grok/rules/`, and reads the `*.md` files in `.cursor/rules/` and `.claude/rules/` for compatibility, loading each one in full every session… Rules you want on both surfaces need a copy in `.grok/rules/` as `*.md`, or their content in an AGENTS.md" | The same directory means opposite things per surface — a silent-config trap | docs.grok.com/build/agents-window/rules |
| Effective-config inspection | `grok inspect [--json]` — "Show the configuration Grok Build discovers for this directory: rules, skills, plugins, hooks, and MCP servers" | The documented way to see the merged result before debugging precedence | docs.grok.com/build/cli/reference |
| Ignore files | "Files listed [in `.cursorignore`] are blocked from Agent, codebase search, and `@` mentions"; "`.gitignore` patterns… can also prevent Agent from discovering files" | An ignore file silently removes context from routing | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |

## MCP registration (the extension point)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Transports | "Grok Build supports three transport methods": **stdio** (Local, Grok Build manages, single user, shell command, manual auth), **SSE** (Local/Remote, deploy as server, multiple users, URL, OAuth), **Streamable HTTP** (same, URL, OAuth) | Both local command servers and remote URL servers are first-class | docs.grok.com/build/agents-window/mcp |
| Config shape | `mcp.json`: stdio `{command, args[], env{}}`; remote `{url, headers{}}`; static OAuth via an `auth` object with `CLIENT_ID`, `CLIENT_SECRET`, `scopes[]` | The documented file the bridge can write | docs.grok.com/build/agents-window/mcp |
| stdio fields | `type: "stdio"`, `command` (on PATH or full path), `args[]`, `env{}`, plus **`envFile`** ("Path to an environment file to load more variables" — "only available for STDIO servers") | Env files can carry credentials for stdio servers | docs.grok.com/build/agents-window/mcp |
| Interpolation | Variables resolved in `command`, `args`, `env`, `url`, `headers`: `${env:NAME}`, `${userHome}`, `${workspaceFolder}`, `${workspaceFolderBasename}`, `${pathSeparator}`, `${/}` | Credentials can be referenced without being written | docs.grok.com/build/agents-window/mcp |
| OAuth specifics | "Sign-in uses the authorization code flow with PKCE… reads the server's protected resource metadata (RFC 9728)… resource indicator (RFC 8707). With dynamic client registration, Grok Build registers as a public client with no client secret." Fixed redirect URLs: `https://www.cursor.com/agents/mcp/oauth/callback` (web) and `http://localhost:8787/callback` (desktop) | Remote MCP auth is OAuth-first, with a documented static-credential escape hatch | docs.grok.com/build/agents-window/mcp |
| MCP capabilities | Tools, Prompts, Resources, Roots, Elicitation, Apps (extension) — "If a host cannot render app UI, the same tool still works through normal MCP responses" | Feature surface per server is protocol-advertised | docs.grok.com/build/agents-window/mcp |
| Surface note | "The Terminal UI configures them in `[mcp_servers]` in `config.toml` and with `grok mcp add`… The Terminal UI also reads `.cursor/mcp.json` for compatibility" | Two config dialects; `.cursor/mcp.json` is the shared one | docs.grok.com/build/agents-window/mcp |
| Hosted/self-hosted scoping | "Hosted Cloud Agents don't read `~/.cursor/mcp.json`. They use the servers configured in the Grok Build web app and your team's servers." A self-hosted worker "also run[s] command (stdio) servers bundled in the worker's local plugins, plus command and loopback URL servers in the worker machine's own `~/.cursor/mcp.json`" | MCP availability differs by execution surface | docs.grok.com/build/agents-window/mcp; .../customize-cursor |
| Programmatic registration | "For programmatic MCP server registration, Grok Build provides an extension API… Register MCP servers programmatically using `vscode.cursor.mcp.registerServer()`" | An extension can add servers with no file edit | docs.grok.com/build/agents-window/mcp |
| MCP timeouts | `GROK_MCP_STARTUP_TIMEOUT_SECS` (default 30 s; "Per-server `startup_timeout_sec` still wins") and `MCP_TIMEOUT` ("Claude-compatible MCP startup timeout in **milliseconds** (checked before `GROK_MCP_STARTUP_TIMEOUT_SECS`)") | Startup timeout precedence: per-server > MCP_TIMEOUT (ms) > GROK_MCP_STARTUP_TIMEOUT_SECS | docs.grok.com/build/settings/reference |
| Marketplace / team distribution | One-click install from the marketplace (`cursor.com/marketplace`); "Team admins can also distribute MCP servers through a team marketplace… appear in Customize alongside personal and workspace MCP servers" | Org-level distribution of servers | docs.grok.com/build/agents-window/mcp; .../customize-cursor |

## Hooks (they change what an agentic run is allowed to do)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Event catalogue | Agent events: `sessionStart`, `sessionEnd`, `preToolUse`, `postToolUse`, `postToolUseFailure`, `subagentStart`, `subagentStop`, `beforeShellExecution`, `afterShellExecution`, `beforeMCPExecution`, `afterMCPExecution`, `beforeReadFile`, `afterFileEdit`, `beforeSubmitPrompt`, `preCompact`, `stop`, `afterAgentResponse`, `afterAgentThought`; Tab events: `beforeTabFileRead`, `afterTabFileEdit`; app lifecycle: `workspaceOpen` | Lifecycle scripts can gate any step | docs.grok.com/build/agents-window/hooks |
| Hook config surface | `~/.cursor/hooks.json` (and project/team/enterprise equivalents), with per-entry `command`, `timeout`, `loop_limit`, `failClosed`, `matcher` | The file the bridge writes | docs.grok.com/build/agents-window/hooks; .../customize-cursor |
| Defaults | `timeout`: platform default; `loop_limit`: "`5`. Per-script loop limit for stop/subagentStop hooks. `null` means no limit. Default is `5` for Grok Build hooks, `null` for Claude Code hooks."; `failClosed`: `false` — "When `true`, hook failures (crash, timeout, non-zero exit code, no output) block the action instead of allowing it through" | Failure semantics are per-hook configurable | docs.grok.com/build/agents-window/hooks |
| Permission hooks | "Every permission hook can block"; "Permission hooks block on invalid JSON or an invalid response even when this is `false`" | Malformed hook output fails closed for permission hooks | docs.grok.com/build/agents-window/hooks |
| Hook load blocking | "By default, the desktop app waits only a short time for hooks to load before it sends a prompt. Turn on **Block until hooks are ready** in the dashboard's hook settings to make it wait with no timeout until enterprise, team, project, and user hooks have loaded" | First prompt after restart can miss hooks unless enabled | docs.grok.com/build/agents-window/hooks |
| Naming compatibility | Grok Build uses camelCase event names (`beforeShellExecution`), Claude Code uses PascalCase (`PreToolUse`); blocking sets differ ("`PreToolUse` and `UserPromptSubmit`" for Claude Code) | Migrated hook configs must be renamed to keep blocking | docs.grok.com/build/agents-window/hooks |

## Streaming, timeouts, concurrency

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Streaming transport | "Grok Build uses HTTP/2 for streaming responses." | A proxy that breaks HTTP/2 breaks streaming; the documented fix is HTTP Compatibility Mode (HTTP/1.1) | docs.grok.com/build/agents-window/help/troubleshooting/network |
| Streams vs gateways | A secure web gateway "scanning `cursor.com` responses as downloads and holding the agent stream until it closes" — desktop unaffected ("uses a different connection") | Web streaming and desktop streaming are different paths | docs.grok.com/build/agents-window/help/troubleshooting/network |
| Domain allowlist | `*.cursor.sh` (incl. `authenticate.cursor.sh`, `authenticator.cursor.sh`), `*.cursor-cdn.com`, `*.cursorapi.com` (incl. `marketplace.cursorapi.com`), `*.cursorvm.com` and `*.*.cursorvm.com` ("both patterns are required"), `cursor.com`/`*.cursor.com`, `grok.com` | The documented network surface of the product | docs.grok.com/build/agents-window/help/troubleshooting/network |
| Extension-host startup budget | 60 seconds before "Agent Execution Timed Out" | Slow/endpoint-security-blocked machines fail agent init | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| Agent terminal env | "Grok Build sets `CI=1` as an environment variable when running terminal commands through Agent." | Commands run in CI mode unless the user unsets it | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| Checkpointing | "**Restore Checkpoint**… rolls back all changes Agent made after that point. Checkpoints are stored locally and are separate from git." | Local-only state; no cloud recovery | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| Sessions / worktrees | TUI: `grok sessions <list\|search\|delete>`, `grok export`, `grok import` (from Claude Code), `grok worktree <list\|show\|rm\|gc>`, `--fork-session`, `-r/--resume [<ID>]`, `-c/--continue` | Session state is local to the machine/CLI | docs.grok.com/build/cli/reference |
| Subagents | "Specialized assistants Agent delegates to for parallel or isolated work. Each subagent runs in its own context window." | Fan-out is isolated by design; per-subagent model can bill differently | docs.grok.com/build/agents-window/customize-cursor; .../help/models-and-usage/usage-limits |

## Missing / invalid key, rate limits, tiers

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Own-key invalid | "If a key is invalid or rejected by the provider, requests using that provider fail until you update or remove the key." | A bad key is a hard, per-provider failure — not a fallback to built-in models | docs.grok.com/build/agents-window/help/models-and-usage/api-keys |
| Key storage | "Grok Build does not store your API key. It is sent to the Grok Build backend with every request because all requests are routed through Grok Build's servers for final prompt building… not persisted after the request completes." | Every request carries the key to the vendor backend | docs.grok.com/build/agents-window/help/models-and-usage/api-keys |
| ZDR interaction | "Grok Build's Zero Data Retention policy does not apply when you use your own API keys. Your data handling follows the privacy policy of your chosen provider" | BYOK changes the compliance posture | docs.grok.com/build/agents-window/help/models-and-usage/api-keys |
| Scope of BYOK | "Custom API keys only work with chat models. Tab completion continues using Grok Build's built-in models." | Inline completion cannot be rerouted to your provider | docs.grok.com/build/agents-window/help/models-and-usage/api-keys |
| Plan gating of BYOK | Individual plans (Premium/Super/Ultra; legacy Pro/Pro+/Ultra): "No. Your provider bills you… those requests don't draw from your included usage or prepaid credit." Teams/Enterprise: own-key requests carry the "Grok Build Token Rate of $0.25 per million tokens (input, output, and cached)" on eligible models; "Third-party models are exempt when their cache-read price is strictly below $0.10 per million tokens across every pricing tier" | Whether BYOK is free-of-charge depends on the plan | docs.grok.com/build/agents-window/help/models-and-usage/api-keys; .../usage-limits |
| Free/Plus exclusions | Plus: "No Auto, Cloud Agents, Automations, Bugbot, Origin, third-party models, or your own API keys." | BYOK itself is a paid feature | docs.grok.com/build/agents-window/models-and-pricing |
| API rate limits | Default "20 requests per minute" per endpoint; per-API tables (Admin 20/min, `/teams/filtered-usage-events` 60/min, `/teams/user-spend-limit` 250/min; Analytics 100/min team-level; AI Code Tracking 20/min; Bugbot `/bugbot/review` 30/min, `dryRun` +10/min; Cloud Agents per-endpoint per-minute+per-hour budgets). "Budgets belong to the caller, not the key"; "Windows start with the first request"; "The numbers are defaults… On a `429`, the `X-RateLimit-Limit` header shows the limit that applied" | API pacing must be per-endpoint and per-caller | docs.grok.com/build/agents-window/api |
| Usage limits | X Subscription: one weekly pool shared across Grok Build/Grok Bot/Grok apps, refreshing weekly, visible at grok.com/dashboard/usage and in editor settings; "Unused included usage does not roll over". Legacy plans: two monthly pools (first-party models / Other Models); Pro/Pro+/Ultra/Teams include both, "Start covers the first-party models pool only" | Metering is weekly (new) or monthly (legacy); reset dates are published in-product | docs.grok.com/build/agents-window/help/models-and-usage/usage-limits |
| On hitting the limit | "You'll see a notification in the editor" → prepaid credit / wait for reset / upgrade (new); on-demand usage or upgrade (legacy). Legacy Teams with On-demand off: "those requests stop until the next billing cycle" | A hard stop with published recovery paths | docs.grok.com/build/agents-window/help/models-and-usage/usage-limits |
| Auto/Router routing | "Cost mode (classic Auto) bills as a first-party-model request… On Teams and Enterprise with Grok Build Router on, Balance and Intelligence bill at the routed model's list price"; "Individual plans have Cost mode only"; "Subagents can also run a named third-party model while the picker still shows Auto, Grok, or Composer" | Model selection is a billing decision per plan | docs.grok.com/build/agents-window/help/models-and-usage/usage-limits |
| Max mode | "Max Mode is available only on legacy request-based plans… billed at the model's API rate plus 20%"; "The setting stays on across conversations. Models that require Max Mode enable it automatically when selected." | A persistent per-install setting that changes cost/context | docs.grok.com/build/agents-window/help/ai-features/max-mode |
| Sandbox | TUI env: `GROK_SANDBOX` (`off`/`workspace`/`read-only`/`strict`/custom), `GROK_SANDBOX_AUTO_ALLOW_BASH` (`0`), `--sandbox <PROFILE>` | Sandbox profile constrains what commands may do | docs.grok.com/build/settings/reference; docs.grok.com/build/cli/reference |

## The operator's "every provider" test — what Cursor DOES accept

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| 1. Per-provider API keys (the primary channel) | **Grok Build Settings > Models** → provider (OpenAI, Anthropic, Google, Azure OpenAI, AWS Bedrock) → paste key → Save: "Grok Build now uses your key for that provider's models. They appear in the model picker." | **Any** of those five providers becomes usable with your own account; the picker shows the models | docs.grok.com/build/agents-window/help/models-and-usage/api-keys |
| 2. AWS Bedrock specifics | "Use AWS access keys and secret keys in the IDE, or configure an IAM role in Workspace Settings… Works with models available in your Bedrock configuration" | Bedrock supports two auth shapes | docs.grok.com/build/agents-window/help/models-and-usage/api-keys |
| 3. Custom inference base URL (Terminal UI) | `GROK_MODELS_BASE_URL` — "Custom inference base URL; model list from `{base}/models`"; `GROK_MODELS_LIST_URL` overrides the list URL; `GROK_XAI_API_BASE_URL` (default `https://api.x.ai/v1`); `XAI_API_KEY` for headless/CI auth | The TUI can be pointed at a custom endpoint and reads its model list | docs.grok.com/build/settings/reference |
| 4. TUI home/config | `GROK_HOME` (default `~/.grok`) — "Home for config, auth, sessions, skills, plugins, and logs"; Terminal UI also reads `[compat.cursor]` paths in `config.toml` | The TUI's own config location | docs.grok.com/build/settings/reference; .../customize-cursor |
| 5. MCP file surfaces | `~/.cursor/mcp.json` (global), `.cursor/mcp.json` (project), `~/.cursor/hooks.json`, `~/.cursor/skills/`, `~/.cursor/agents/`, `~/.cursor/commands/`, `~/.cursor/plugins/local/`, plus team marketplaces | A full file-based extension surface exists | docs.grok.com/build/agents-window/mcp; .../customize-cursor |
| 6. Extension API | `vscode.cursor.mcp.registerServer()` — "dynamic configuration without modifying `mcp.json` files… particularly useful for enterprise environments and automated setup workflows" | Programmatic server registration | docs.grok.com/build/agents-window/mcp |
| 7. Org-level policy API | Admin API (Enterprise teams): "Manage team members, settings, usage data, spending, and **model access**"; key owners Personal/Team/Organization/Service account; Team permissions include "usage and spend… automations, Cloud Agents, and Grok Bot"; Basic auth with the key as username; `admin:*` scope | Model access and spend are centrally manageable | docs.grok.com/build/agents-window/api; .../security/api-keys |
| 8. Automations API (Terraform) | `cursor_platform_workflow` resources with triggers (e.g. `git_pull_request`) and actions (e.g. `pr_comment`); env `CURSOR_TOKEN`/`CURSOR_ENDPOINT` (default `https://api2.cursor.sh`)/`CURSOR_TEAM_API_KEY`/`CURSOR_ORGANIZATION_API_KEY`; "It talks to the Cursor Automations API over Connect RPC" | Platform workflows are code-managed | github.com/cursor/terraform-provider-cursor |
| 9. Plugin system | Plugin manifest `.cursor-plugin/plugin.json` (`name`, `displayName`, `version`, `skills`, `agents`, `hooks` paths) + marketplace JSON; hooks.json events and `loop_limit` | Plugins package rules/skills/agents/commands/MCP/hooks | github.com/cursor/plugins (advisor/.cursor-plugin/plugin.json, hooks/hooks.json) |

**Gap, stated plainly:** there is no documented Cursor file that holds an
arbitrary OpenAI-compatible `base_url` + key for the editor's chat models — the
five BYOK providers are fixed, and their endpoints are the vendors' own. The
closest documented custom-endpoint channel is the Terminal UI's
`GROK_MODELS_BASE_URL` (custom inference base URL + model list at `{base}/models`).
An editor-side custom endpoint would need a Cursor feature that the current
documentation does not describe.

## Not established

- Retry/backoff: no client-side retry parameters are documented for the editor
  or TUI (only MCP startup timeouts and hook timeouts are documented).
- Concurrency limits for local agent runs are not documented; the only numeric
  budgets published are the API rate-limit tables above.
- The original docs.cursor.com "rate limits" page content (Cursor-era numbering)
  could not be re-read: archive.org snapshots exist
  (`docs.cursor.com/account/rate-limits`, snapshot 20250626045154) but
  web.archive.org was returning HTTP 429 to this workstation on 2026-12-13.
- Exit codes for the TUI/legacy CLI are not published in the successor docs.