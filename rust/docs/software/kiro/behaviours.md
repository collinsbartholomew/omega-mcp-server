# Kiro — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** Kiro (AWS) is account-gated and closed-source, so every
row is read from kiro.dev, whose entire docs set publishes a Markdown twin (`.md`
suffix) and an index at https://kiro.dev/llms.txt. Fetched 2026-12-14; snapshots
at `~/research/kiro-settings.md`. Pages used: `/docs`, `/docs/reference/exit-codes`,
`/docs/reference/settings`, `/docs/configuration`, `/docs/mcp`,
`/docs/mcp/configuration`, `/docs/models`, `/docs/permissions`,
`/docs/custom-agents*`, `/docs/hooks*`, `/docs/sandbox`, `/docs/compaction`,
`/docs/kiroignore`, `/docs/checkpoints`, `/docs/cli/headless`,
`/docs/enterprise/governance/*`, `/docs/enterprise/enterprise-management/kgl`,
`/docs/privacy-and-security/firewalls`.

**Kiro IS account-gated** — model inference is a fixed catalog served from AWS
(OpenAI, Anthropic, xAI, Amazon, and open-weight models; `Auto` routing), with
**no provider configuration for the model itself** anywhere in the product. That
is the gap, and it is documented as a gap: the docs never mention a base URL, a
provider key, or a custom model. What Kiro *does* accept, concretely, is listed
first — nine channels, of which the first eight are real configuration surfaces.

## The configuration channels Kiro accepts, and how a provider is set through each

| Channel | What it is | How a provider is configured through it | Evidence |
|---|---|---|---|
| **1. MCP config files (`~/.kiro/settings/mcp.json`, `.kiro/settings/mcp.json`)** | The primary extension surface. Local servers: `command` (required), `args[]`, `env{}` (values support `${VAR}` expansion, subject to IDE approval via **Mcp Approved Env Vars**), `disabled`, `autoApprove[]` (tool names; `"*"` = all), `disabledTools[]`, `timeout` (ms; `timeoutMs` accepted from CLI 3.4.0, and `timeout` wins when both are set). Remote servers: `url` (required; HTTPS, or HTTP on localhost), `headers{}`, `env{}`, `oauth{clientId, clientSecret, issuer, redirectUri, clientMetadataUrl, oauthScopes, mode}`, `oauthScopes[]`, plus `disabled`/`autoApprove`/`disabledTools`. | `{"mcpServers":{"gw":{"url":"https://gw.example.com/mcp","headers":{"Authorization":"Bearer ${TOKEN}"}}}}` — a provider gateway is reachable as a *tool* source, with credentials injected from the environment or from an OAuth sign-in. | kiro.dev/docs/mcp/configuration |
| **2. Agent-level `mcpServers`** | `mcpServers` field in an agent's config file (`.kiro/agents/*.json` or `~/.kiro/agents/`), plus `includeMcpJson` (true = also all user+workspace servers). Agent config has the **highest** MCP precedence. | Per-agent provider/gateway access. | kiro.dev/docs/mcp (Agent configuration); /docs/mcp/configuration#mcp-server-loading-priority |
| **3. MCP loading priority** | Agent Config → Workspace `.kiro/settings/mcp.json` → Global `~/.kiro/settings/mcp.json`. Same-name entries **override completely** (not merge); different names are additive; an agent entry with `disabled: true` suppresses a lower-priority definition of the same name. | Repo config beats the user's file for a same-named server. | kiro.dev/docs/mcp/configuration#mcp-server-loading-priority |
| **4. `kiro-cli mcp add` CLI** | `kiro-cli mcp add --name <n> [--scope global|--agent <a>] --command <c> --args <a> --env K=V` for stdio, `--url <u> --oauth-mode <mode> --oauth-client-id <id> --oauth-issuer <iss>` for HTTP. Adding to an agent grants it even if the agent's `tools` list omits it, and (with `chat.enableAutoAgentUpgrade`) upgrades the agent file for V3. | The scripting channel; also `--oauth-mode` ∈ `browser|enterprise|auto|client-credentials`. | kiro.dev/docs/mcp/configuration#adding-servers-via-command-line |
| **5. MCP OAuth / organization IdP** | Per-server `oauth{}` (DCR by default, `clientId`, `clientMetadataUrl`, `redirectUri`, scopes) and a top-level `identityProvider{issuer, clientId, name, authorizationEndpoint, tokenEndpoint}` in the **user** `mcp.json` only (a workspace copy is ignored). `kiro-cli mcp idp setup --issuer --client-id [--name] [--authorization-endpoint] [--token-endpoint] [--force]`, `mcp idp show`, `mcp idp remove`. `oauth.mode` ∈ `browser` (default) / `enterprise` / `auto`; V3 also `client-credentials` (client ID + issuer via CLI, secret entered in `/mcp`). | A provider/gateway can authenticate the whole org through one IdP sign-in, or a service through the client-credentials grant ("with no user and no browser"). | same#organization-sign-in, #sign-in-as-a-service-client |
| **6. Hooks (`~/.kiro/hooks/`, `.kiro/hooks/`)** | Event-driven JSON hook definitions that run shell commands; PreToolUse hooks can block a tool (exit 2 with stderr to the LLM). | The extension point for provider side-effects (e.g. minting credentials, syncing config). | kiro.dev/docs/hooks |
| **7. Custom agents / subagents** | `.kiro/agents/` or `~/.kiro/agents/` agent files (name, description, `mcpServers`, `tools`, `permissions`, `resources`, `hooks` (CLI only), `includeMcpJson`, `includePowers`). Project agents override same-name global agents with a warning. | Agents can be scoped to a specific provider/tool set. | kiro.dev/docs/configuration, /docs/custom-agents |
| **8. Sandbox (`~/.kiro/settings/sandbox.json`, `.kiro/settings/sandbox.json`)** | Local command sandbox that limits what agent shell commands and child processes reach, controls their network access, and can wrap stdio MCP servers. Precedence: "An active global policy is the floor; a project can turn it on or tighten it, but cannot weaken it." | A hard network boundary around whatever the agent runs. | kiro.dev/docs/sandbox; /docs/configuration#resolving-conflicts |
| **9. CLI settings + env** | `~/.kiro/settings/cli.json` (global; **no workspace scope for settings** — "Settings (CLI) | Global ✓ | Project —"), edited with `kiro-cli settings <key> <value>` / `--delete` / `open` / `list [--all] [--format json|json-pretty]`, with flags `--global` and `--workspace`. Some keys are global-only: `chat.agentEngine`, `chat.uiMode`, `chat.terminalTitle`, `chat.notificationSound`, `chat.enableAutoAgentUpgrade`. Env vars: `KIRO_HOME`, `KIRO_DEFAULT_SETTINGS`, `KIRO_AUTH_PORTAL_URL`, `KIRO_LOG_NO_COLOR`, `NO_COLOR`, `KIRO_SCREEN_READER`, `KIRO_CLI_TOOL_SEARCH_MATCHING_THRESHOLD`. | Where routing-relevant defaults live (default model, default agent, timeouts, compaction thresholds). | kiro.dev/docs/reference/settings#settings-scopes, #environment-variables |

**What is NOT a channel:** there is no `base_url`, no provider API key, and no custom-model
entry anywhere in Kiro's product or docs. The nearest surfaces are (a) Kiro's own API keys
for automation — governed by `apikey_create` / "Enable users to generate API keys", off by
default — which authenticate *to Kiro*, not to a provider, and (b) MCP, which lets a provider
be reached as a tool source. Closing the gap would require a product feature that does not
exist: a provider/base-url/model catalog in `cli.json` or a BYOK connection store.

## Settings resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Three scopes | **Global** `~/.kiro/`, **Project** `<project-root>/.kiro/`, **Agent** `~/.kiro/agents/` or `.kiro/agents/`. "Configuration closer to your current context takes priority over broader settings." | Nearest scope wins. | kiro.dev/docs/configuration#scopes |
| `KIRO_HOME` | An absolute path that, in V3, overrides the global Kiro directory for configuration, sign-ins, sessions and agent state; existing MCP sign-ins are copied there once. A relative path, filesystem root, home directory or an ancestor is ignored → `~/.kiro` is used. | Two profiles on one machine. | /docs/configuration; /docs/reference/settings#environment-variables |
| `KIRO_DEFAULT_SETTINGS` | CLI 3.1.0+, macOS/Linux: a root-owned file (not group/other-writable, ≤1 MiB, a JSON object) whose values form the **lowest** settings layer; global and workspace `cli.json` override it. `kiro-cli settings` cannot set or remove values in it. A relative path or a failed check produces one warning and the file is ignored. | An MDM-style default layer, below everything. | /docs/reference/settings#environment-variables |
| MCP precedence | Agent > Project > Global (see above). | A repo can override a user's gateway definition. | /docs/mcp/configuration#mcp-server-loading-priority |
| Permissions precedence | **deny wins regardless of scope** ("deny-overrides algorithm") — a `deny` in any scope blocks the action regardless of `allow` rules elsewhere. | Safety is not overridable by scope. | /docs/configuration#resolving-conflicts |
| Sandbox precedence | Global policy is the floor; a project may enable or tighten it, never weaken it. | Network limits cannot be loosened per repo. | same |
| Custom agents | Project > Global; a same-name conflict warns and the project agent wins. | Repo agents shadow user agents. | same |
| Steering, Skills, Hooks | **All scopes merged** (not overridden). | Instructions from every scope combine. | same |
| Workflows | Project > Global > synchronized account recipes > bundled recipes; "An invalid higher-priority workflow recipe does not hide a valid lower-priority recipe with the same name." | Recipes degrade gracefully. | same |
| Powers | Global only (no project scope); agent scope via `includePowers`. | — | same#file-paths |
| Specs | Project only. | — | same |
| Hot reload | A file watcher over `.kiro/agents` and `mcp.json` reconciles running servers/agents without restarting the session: "Only changed servers restart"; "Order-independent config diff — reordering environment variables or JSON keys does not count as a change"; "Session-injected servers preserved". Changes take effect "at the next idle boundary (between turns)". | Config edits are live but not mid-turn. | /docs/mcp/configuration#hot-reload |

## Malformed / unparseable config

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Corrupted `cli.json` | Documented recovery: back up with `kiro-cli settings list --format json > backup.json`, `kiro-cli settings open`, "Verify JSON syntax or restore from backup". No mention of automatic fallback or a backup file. | You must repair by hand; behaviour on corruption is not otherwise specified. | /docs/reference/settings#settings-file-issues |
| Invalid values are not saved | Booleans must be lowercase `true`/`false`; `False`, `off`, `no`, `0` "are rejected and are not saved". Arrays must be JSON in single quotes. | Silent rejection rather than coercion. | /docs/reference/settings#troubleshooting-settings |
| `KIRO_DEFAULT_SETTINGS` failure | One warning, then the file is ignored. | Degrades silently. | /docs/reference/settings#environment-variables |
| MCP JSON errors | A syntax error names its line and column (IDE 1.5.49+) but does not echo the file. A bad `redirectUri` is a per-server configuration error, not a global ignore. | Per-server isolation. | /docs/mcp/configuration#troubleshooting-configuration |
| Invalid local permission rules | "For local files, invalid rules can instead be skipped at runtime" (Documented for the CLI's rule checker: exit 0 means the check succeeded, exit 1 means invalid rules or failed examples). | A broken rule silently disappears; run the checker. | /docs/reference/exit-codes; /docs/autonomy-and-safety/permission-rules |
| Tool validation exclusions | A malformed MCP tool is excluded with a message rather than breaking the server. | The server keeps working. | /docs/mcp (Tool validation errors) |

## Retries, timeouts, streaming, concurrency

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Overall stream timeout | `api.timeout`, default **3600 seconds** — "Overall timeout in seconds for a streaming response… Counts the full duration of the response, so the hour-long default gives long responses room to finish". | A single response may take an hour. | /docs/reference/settings (`api.timeout`) |
| Idle timeouts | `api.streamIdleSoftTimeout` default **60 s** ("Seconds of response-stream silence before a stall warning is shown"); `api.streamIdleHardTimeout` default **300 s** ("…before the stalled request is cancelled"). | A silent stream is cancelled at 5 minutes; warned at 1. | same |
| Subagent timeout | `api.subagentTimeout` default **3600 s** — "Seconds a subagent can sit idle before it times out, instead of stalling the parent turn". | Subagents get their own idle clock. | same |
| MCP connect timeout | Per-server `timeout` in milliseconds (CLI), `timeoutMs` accepted in V2 and from CLI 3.4.0 in V3; `timeout` wins when both are set. Verification recipe: set `"timeoutMs": 1` on a slow local server and `/mcp` shows it "failed to start within the timeout". | Per-server deadline. | /docs/mcp/configuration#configuration-properties |
| Required-MCP startup window | With `--require-mcp-startup`, a V3 non-interactive run needs a reported status "within 30 seconds" or it exits 3. | 30-second MCP budget in CI. | /docs/reference/exit-codes#requiring-mcp-servers |
| Model retry behaviour | Not published. No retry count, backoff curve, or `Retry-After` handling is documented; the documented failure path is the **fallback model** instead. | See Not established. | /docs/models#model-fallback-notices |
| Fallback as the retry mechanism | "When a model is unavailable or refuses a request, Kiro can move the turn to a fallback model, and the transcript names the model that answered." Vendor-recommended fallbacks cover refusals only; a user-set fallback also covers unavailability; an unavailable model with no fallback ends the turn with an error; an unavailability fallback applies to that turn only, a refusal fallback sticks. | Fallback replaces retry as the resilience control. | same |
| Compaction | `compaction.autoCompactionThreshold` (0-100, ≤2 decimals; CLI accepts the range the harness advertises), `compaction.excludeMessages`, `compaction.excludeContextWindowPercent`, and `chat.disableAutoCompaction`. IDE 1.0 added checkpoint-based session persistence and "Improved compaction". | Context management is threshold-driven. | /docs/reference/settings; /docs/compaction; /docs/ide/whats-new-v1/compaction |
| Checkpoints / rewind | Agent file changes can be undone or a conversation forked (`/rewind` equivalent; `chat.enableCheckpoint` in experimental features). | Session branching is a first-class behaviour. | /docs/checkpoints |
| Queue steering | Messages can be sent while the agent is working to redirect it without cancelling. | Non-blocking steering. | /docs/cli/chat/queue-steering |
| Background jobs | Long shell commands and subagents can move to the background with results delivered later. | Parallelism without blocking the turn. | /docs/cli/chat/background-jobs |
| Subagents | Delegation to parallel sub-agents with isolated context; `subagentAutonomyLevel` etc. are governed at the org level. | Fan-out is first-class. | /docs/custom-agents/subagents |

## Model access and credit behaviour (routing-relevant)

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Fixed catalog, no BYOK | 30+ models with per-model context windows (128K-1M), credit multipliers (0.05x-7.2x), and per-profile region routing (US/EU/Global). `Auto` = 1.0x baseline. | A port cannot substitute a provider; only the catalog is selectable. | kiro.dev/docs/models |
| Two-tier context pricing | GPT-5.6 (Sol 8.8x, Terra 4.4x, Luna 1.2x over 272K), GPT 6 Luna (0.4x), GPT 6.2 Astra (14.4x), Claude Haiku 5.5 (0.3x over 100K), Grok 4.7 (5.4x over 200K). | Cost doubles past a token threshold — a routing input. | same |
| Lifecycle statuses | `Active`, `Experimental`, `EOL` per model; independent of routing. | An `Experimental` model can disappear. | same |
| Region routing | US profile = us-east-1/us-west-2/us-east-2; EU profile = eu-central-1/eu-west-1/eu-west-3/eu-north-1/eu-south-1/eu-south-2; `Global` uses cross-region inference. | Requests leave the profile geography for `Global` models. | same#inference-endpoint-regions |
| Reasoning effort | Per-model levels, per-surface pickers, `/effort <level>` session-only in V3 unless `/effort set-current-as-default`; `--effort` launch flag. | Effort is a cost/quality dial, session-scoped. | /docs/models#reasoning-effort, /docs/models/effort |

## Sessions, state, and environment

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Settings scope asymmetry | CLI settings are global-only (`~/.kiro/settings/cli.json`); a workspace `.kiro/settings/cli.json` cannot override them, though the docs mention "workspace settings" as a deletable scope — the workspace-overridable set excludes `chat.agentEngine`, `chat.uiMode`, `chat.terminalTitle`. | A repo cannot change the harness or default model. | /docs/reference/settings#settings-scopes |
| Prompt-history scope | `chat.historyMode` ∈ `session` (default) or `global`; `chat.sessionDashboard.scope` ∈ `current`/`all`; `chat.sessionDashboard.indexResponses` (default true; "tool output never is"). | What is indexed for search. | /docs/reference/settings |
| Project `.env` not loaded | "Project `.env` files are not loaded automatically. Export required variables before starting Kiro CLI, then reference them in your MCP server configuration as shown above." | MCP env must come from the process environment. | /docs/mcp/configuration#environment-variables |
| IDE env approval | "Kiro only expands environment variables that are explicitly approved… Kiro displays a security warning popup listing the variables that need approval" — managed under **Mcp Approved Env Vars** in settings. | The IDE gates env expansion; the CLI does not. | same |
| Secrets file | `~/.kiro/secrets.json` holds MCP client secrets: "readable only by you and is not encrypted". | A credential store with known properties. | /docs/mcp/configuration#enter-a-client-secret-in-the-cli |
| Autopilot / permission modes | IDE chat permission modes (`/docs/ide/chat/autopilot`) and capability-based permissions (`deny`-overrides). | Autonomy is user-selectable and org-capped. | /docs/permissions |
| Kiroignore | gitignore-style patterns controlling which files the agent can access. | Context scoping. | /docs/kiroignore |
| Cloud sessions | Sandboxed managed sessions with VPC connectivity, sandbox env vars/secrets, sandbox MCP settings, and Configuration Sync (upload personal `.kiro` folders; optionally "Apply your cloud configuration to local sessions" which "does not write cloud content to your local `.kiro` directory"). Server-side config bypasses local files. | Cloud sessions don't read `~/.kiro`. | /docs/cloud-sessions, /docs/web/cloud-configuration |
| Remote development | Remote SSH or Dev Containers; cloud sessions can open as a remote workspace in the IDE. | Where the agent runs changes which config applies. | /docs/ide/remote-development |
| ACP | Kiro CLI runs as an Agent Client Protocol agent for JetBrains IDEs, Zed and other ACP editors; `chat.agentEngine` "does not apply to `kiro-cli acp`". | ACP clients skip the harness setting. | /docs/cli/acp; /docs/reference/settings |
| `/config` inspection | In V3, `/config` reviews the session's agents, MCP servers, Powers, Steering, Skills and Hooks, with a **Source** column of `local`, `cloud`, or `local + cloud`. "Opening `/config` does not upload your local files". | A first-party way to see effective config origin. | /docs/configuration#inspect-configuration-in-v3 |
| Firewall/allowlist | `/docs/privacy-and-security/firewalls` lists the URLs and proxy settings Kiro needs; TLS-inspection compatibility requires turning off post-quantum key exchange. | Network policy is documented. | /docs/privacy-and-security/firewalls, /docs/enterprise/tls-inspection |

## Rate limits, usage, and enterprise controls

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Credits, not tokens | Usage is billed in credits against a multiplier; plan tiers Free/Pro/Pro+/Pro Max/Power; add-on credits and proactive usage notifications. | Model choice is a direct cost control. | kiro.dev/docs/billing, /docs/billing/add-on-credits |
| No published API rate limits | Kiro publishes no rate-limit header table or request-per-minute quota for the CLI or the model API. | See Not established. | (no page) |
| Enterprise model governance | Admins manage a **Manage approved list** of models; certain models (Claude Fable 5.x, Amazon Ergo on EU profiles) require org enablement. | A model can be unavailable by policy, not by plan. | /docs/models |
| MCP governance | MCP registry for IAM Identity Center teams; org policies that change how Kiro accesses models and MCP tools. | Registry-managed servers: `--oauth-mode`, `--oauth-client-id`, `--oauth-issuer` are refused for them. | /docs/mcp/registry, /docs/enterprise/governance |
| Enterprise Management (KGL) | A YAML policy language (`KGL`) published from the AWS console; enforces rules for built-in tools, models and API keys across IDE, CLI and Web, with `apikey_create` gating API-key generation. | Policy is the top layer above every local file. | /docs/enterprise/enterprise-management/kgl |
| API keys for automation | "By default, the ability to generate API keys is turned off." Admins toggle **Enable users to generate API keys** in the Kiro console, or add an `apikey_create` rule to the policy. | Automation auth is admin-gated; the key authenticates to Kiro. | /docs/enterprise/governance/api-keys |

## Not established

- Kiro's internal retry count, backoff, and `Retry-After` handling for a model request are
  not published; the only documented resilience mechanism is the fallback model.
- No rate limits, quotas, or per-minute request caps are published for the model API.
- No HTTP status codes are published for any Kiro-served endpoint; Kiro's networking docs
  are an allowlist, not an API reference. The Crew Gateway API (`/docs/crew/api`) was not
  extracted.
- Behaviour on a corrupted `~/.kiro/settings/cli.json` is only described as a manual repair
  procedure; no automatic recovery is documented.
- No live run of `kiro-cli` was performed from this host (no account), so nothing above is
  an observation.