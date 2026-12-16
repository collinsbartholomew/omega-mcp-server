# Windsurf — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** "everything that affects agentic work" for Windsurf
covers config resolution and precedence, its MCP registration and file layout,
its documented caps and concurrency, its session/state handling, its
quota/rate-limit behaviour, and its account/org policy surfaces — and, because
Windsurf is one of the account-gated clients, the last section answers
concretely what it **does** accept: the `~/.codeium/<channel>/mcp_config.json`
file, the `.windsurf/` project files, the `~/.codeium/windsurf/` global
directories, the enterprise policy files/registry, the SCIM attributes, and the
Enterprise Analytics API with service keys. The vendor's own configuration
documentation (which reads and imports Windsurf's files) is the evidence for
the file layout; the enterprise-policies page and the Analytics API docs are
Windsurf-branded and still served. All fetched 2026-12-13.

## Config resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Channel-dependent home dir | "Devin CLI reads from the Windsurf config directory matching its own channel: stable reads from `~/.codeium/windsurf/`, next reads from `~/.codeium/windsurf-next/`, insiders reads from `~/.codeium/windsurf-insiders/`." | The Windsurf install's release channel changes every home path — a writer must not hardcode `~/.codeium/windsurf/` | docs.devin.ai/cli/reference/configuration/read-config-from |
| Project rule files | `.windsurf/rules/*.md` and `.windsurf/global_rules.md` "at workspace root and subdirectories"; "Rules at the workspace root are loaded at session start. Rules in subdirectories are discovered lazily when the agent accesses files in that directory." | Sub-directory rules arrive late — context can change mid-run | docs.devin.ai/cli/reference/configuration/read-config-from |
| Standard rules also read | `AGENTS.md`, `AGENTS.local.md`, `AGENT.md`, `.windsurfrules` are imported alongside | A stray `.windsurfrules` changes agent behaviour with no Windsurf-specific action | docs.devin.ai/cli/reference/configuration/read-config-from |
| Skills paths | Project: `.windsurf/skills/` and `.codeium/skills/`; global: `~/.codeium/<channel>/skills/` | Two project locations and one global location, channel-dependent | docs.devin.ai/cli/reference/configuration/read-config-from |
| Rule-file coexistence | In the successor editor: "Rule files in both `.devin/rules/` and `.windsurf/rules/` load; when both `global_rules.md` files exist, only `.devin/global_rules.md` loads." | The successor's rule file *replaces* the Windsurf global rules file — precedence is by filename | docs.devin.ai/desktop/devin-local/customizations |
| Ignore files | `.devinignore` (or the legacy `.codeiumignore`) at the workspace root; "you can declare the file paths in a format similar to `.gitignore`"; enterprise: "a global `.codeiumignore` file in the `~/.codeium/` folder… will apply to all Devin Desktop workspaces on your system" | Ignoring is additive (project + global) | docs.devin.ai/desktop/cascade |
| Workflow discovery | "**Current workspace and sub-directories**: All `.devin/workflows/` (and legacy `.windsurf/workflows/`) directories"; "**Git repository structure**: … also searches up to the git root"; "**Multiple workspace support**: … workflows are deduplicated and displayed with the shortest relative path" | Three-level discovery with dedup by shortest path | docs.devin.ai/desktop/cascade |
| Workflow scopes | Workspace: `.devin/workflows/*.md` (preferred) or `.windsurf/workflows/*.md` (fallback) — "In your current workspace, any sub-directory, or any parent directory up to the git root. Committed with your repo."; Global: `~/.codeium/windsurf/global_workflows/*.md` — "Available in every workspace on your machine. Not committed."; Built-in: "Managed by Devin Desktop … (e.g. `/plan`)"; System (Enterprise): "OS-specific (e.g. `/etc/devin/workflows/`, legacy `/etc/windsurf/workflows/`) — Deployed by IT, read-only for end users." | Four scopes with a documented order; enterprise files are read-only | docs.devin.ai/desktop/cascade |
| Workflow save behaviour | "When you create a new workflow through the UI, it will be saved in the `.devin/workflows/` directory of your current workspace, not necessarily at the git root. If you declined migration for a workspace that still has a `.windsurf/` directory, it is saved in `.windsurf/workflows/` instead." | New UI writes follow the migration choice — a config path can move under the user | docs.devin.ai/desktop/cascade |
| Enterprise policy override | "When a policy value is set, it overrides the Devin Desktop setting configured at any level (default, user, and workspace)." (Windsurf-era policy root retained: registry `Software\Policies\Windsurf\Devin`, legacy `Software\Policies\Windsurf\Windsurf`) | Org policy beats every local setting | docs.windsurf.com/windsurf/enterprise-policies |
| Malformed/absent config | Not documented as an error state: the docs describe discovery and import, not parse failures | A silently-unread config file is not a documented scenario — recorded as such | docs.devin.ai/cli/reference/configuration/read-config-from (no error semantics published) |

## MCP registration

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| MCP file path | "MCP servers | `~/.codeium/<channel>/mcp_config.json` (channel-dependent)" — the documented import list names exactly this file | Windsurf's MCP servers live in a **file**: the channel-dependent `mcp_config.json` | docs.devin.ai/cli/reference/configuration/read-config-from |
| Channel mapping | stable → `~/.codeium/windsurf/`, next → `~/.codeium/windsurf-next/`, insiders → `~/.codeium/windsurf-insiders/` | Which file is live depends on the installed channel | docs.devin.ai/cli/reference/configuration/read-config-from |
| Transports | "Devin Local supports the `stdio`, `Streamable HTTP`, and `SSE` transports, plus OAuth for remote servers." (the successor's statement for the same MCP surface) | Remote servers support OAuth | docs.devin.ai/desktop/devin-local/customizations |
| Workflow exclusion from import | "Windsurf workflows (`.windsurf/workflows/` and `~/.codeium/<channel>/global_workflows/`) are **not** imported as skills." | Workflows are not skills; they stay Cascade-only | docs.devin.ai/cli/reference/configuration/read-config-from |
| MCP permissions | "By default the agent prompts for approval before calling any MCP tool… admins can default-allow trusted integrations." | Approval default is prompt-every-time; orgs can pre-allow | docs.devin.ai/desktop/devin-local/customizations |

## Caps, concurrency, sessions

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Tool-invocation cap | "By default, Cascade can make up to 40 invocations per prompt." | A hard per-prompt tool-call budget; continuation is explicit and costs credits | docs.devin.ai/desktop/cascade |
| Auto-continue | `devin.autoContinue`: "`0` or a negative value turns auto-continue on, so Cascade continues indefinitely, and a positive value (the default is `40`) turns it off" | Unbounded runs are opt-in via a negative value | docs.devin.ai/desktop/cascade |
| Parallel Cascades race | "Users can have multiple Cascades running simultaneously… If two Cascades edit the same file at the same time, the edits can race, and sometimes the second edit will fail." | Concurrency is allowed and unsafe by default on shared files | docs.devin.ai/desktop/cascade |
| Worktree isolation | "Devin Desktop supports using git worktrees to run Cascade tasks in parallel without interfering with your main workspace… you can only switch to a worktree at the beginning of a Cascade session. Conversations cannot be moved to a different worktree once started." | Isolation is chosen at session start and is immutable | docs.devin.ai/desktop/cascade |
| Worktree storage & lifecycle | "Worktrees are organized by repo name inside `~/.windsurf/worktrees/<repo_name>`"; "Each workspace can have up to **20** worktrees"; cleanup is oldest-accessed-first, per workspace; "if you manually delete a Cascade conversation, Devin Desktop will automatically delete the associated worktree" | Parallel runs are capped at 20 per workspace and GC'd by access time | docs.devin.ai/desktop/cascade |
| Worktree env gap | "Each worktree contains a copy of your repository files, but does not include `.env` files or other packages that aren't version-controlled." → `post_setup_worktree` hook with `$ROOT_WORKSPACE_PATH` | A new worktree is not runnable until a setup hook restores env/deps | docs.devin.ai/desktop/cascade |
| Worktree relative-path hazard | "build systems or tools that rely on relative paths (e.g. `../shared-lib` references, symlinked dependencies, or monorepo source dependencies resolved by path) may break inside a worktree" | Same project, different outcome in a worktree | docs.devin.ai/desktop/cascade |
| Reverts / checkpoints | "Reverts are currently irreversible"; named snapshots/checkpoints exist; "Checkpoints are stored locally and are separate from git" (Cascade) | Session state is local; revert is one-way | docs.devin.ai/desktop/cascade |
| Workflow file cap | "Workflow files are limited to 12000 characters each." | Large procedures must be split | docs.devin.ai/desktop/cascade |
| Auto-fix lint | Auto-fixing is on by default, disable per tool call, "This edit will not consume any credits"; lint-fix edits "may discount the edit to be free of credit charge" | Credit accounting has documented exemptions | docs.devin.ai/desktop/cascade |
| @-mention context | "It typically will not retrieve the full conversation as to not overwhelm the context window." | Cross-conversation retrieval is deliberately lossy | docs.devin.ai/desktop/cascade |

## Quota, rate limits, tier transitions

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Credit → quota migration | "In March 2026, Devin Desktop replaced the credit-based system with a **quota-based usage system**. Instead of buying and spending credits, your plan now includes a daily and weekly usage allowance that refreshes automatically." | The metering model changed wholesale; old credit arithmetic is invalid | docs.windsurf.com/windsurf/accounts/quota |
| Reset cadence | "Your quota resets on a daily and weekly basis, based on the calendar date." and "Your daily quota is more than 1/7 of your weekly quota, enabling users who work on weekends to fully use their weekly allowance." | Two clocks; daily > weekly/7 | docs.windsurf.com/windsurf/accounts/quota |
| Free models | "using a model that is free for your plan does not count against your quota. Which models are free, and for how long, depends on your plan and current promotions." | Model choice interacts with metering per plan | docs.windsurf.com/windsurf/accounts/quota |
| Extra usage | "Extra usage lets you continue using Devin Desktop **after hitting your included quota**… Quota limits **never** limit your extra usage" | A paid continuation path exists | docs.windsurf.com/windsurf/accounts/quota |
| Credit conversion | "$0.04/credit… every 250 add-on credits → $10 in extra usage balance"; unused prompt credits "Quotas replace the built-in prompt credits" | One-time migration arithmetic, documented | docs.windsurf.com/windsurf/accounts/quota |
| Capacity throttling | "We're subject to rate limits and unfortunately sometimes hit capacity for the premium models we work with." | Capacity is a separate axis from quota | docs.windsurf.com/troubleshooting/windsurf-common-issues |
| API rate limits | Analytics API `429 Too Many Requests` with documented remedies (wait, exponential backoff, batch, contact support) | The Enterprise API has its own limits; no numeric values published in that page | docs.windsurf.com/windsurf/accounts/api-reference/errors |
| Enterprise metering | "Enterprise plans are billed in **Agent Compute Units (ACUs)**… For local agents — Cascade, Devin CLI, Devin Local, and similar products — ACUs are based on inference." | Enterprise metering is token-derived | docs.windsurf.com/windsurf/accounts/usage |
| Legacy Windsurf auth | "Enterprise users can authenticate to Devin CLI using their existing legacy Windsurf enterprise accounts… billing handled through the standard Windsurf legacy credit model"; "User management, team organization, SSO, RBAC, billing, and consumption are all inherited natively through the Windsurf dashboard" | Legacy accounts keep their own billing model | docs.devin.ai/cli/enterprise/windsurf-auth |

## The operator's "every provider" test — what Windsurf DOES accept

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| 1. MCP config file (the concrete file channel) | `~/.codeium/<channel>/mcp_config.json` — the documented Windsurf MCP server store, channel-dependent (windsurf / windsurf-next / windsurf-insiders) | A file-based provider/tool configuration surface exists; the bridge can write it | docs.devin.ai/cli/reference/configuration/read-config-from |
| 2. Project files | `.windsurf/rules/*.md`, `.windsurf/global_rules.md`, `.windsurfrules`, `.windsurf/skills/`, `.codeium/skills/`, `.windsurf/workflows/`, `.windsurf/hooks.json`, `.codeiumignore` | Per-project agent configuration is files in the repo | docs.devin.ai/cli/reference/configuration/read-config-from; docs.devin.ai/desktop/cascade |
| 3. Global files | `~/.codeium/windsurf/global_workflows/*.md`, `~/.codeium/<channel>/skills/`, `~/.codeium/` (global `.codeiumignore`) | Machine-wide agent configuration is files under `~/.codeium/` | docs.devin.ai/cli/reference/configuration/read-config-from; docs.devin.ai/desktop/cascade |
| 4. Enterprise policy files | Windows registry `Software\Policies\Windsurf\Devin` (legacy root `Software\Policies\Windsurf\Windsurf`) plus macOS/Linux policy files; "When a policy value is set, it overrides the … setting configured at any level (default, user, and workspace)" | Org-level configuration of the client itself | docs.windsurf.com/windsurf/enterprise-policies |
| 5. Org-level dashboards & SCIM | Team Members dashboard (`windsurf.com/team/members`), Devin CLI Team Settings (`windsurf.com/team/cli-settings`), SCIM attribute `cliActive` for per-user CLI access | Access and capabilities are org-managed | docs.devin.ai/cli/enterprise/windsurf-auth |
| 6. Enterprise Analytics API | Service-key authentication (`Invalid service key` / `Insufficient permissions` are its documented auth errors); usage endpoints for autocomplete/chat/command/Cascade metrics; usage-configuration endpoints ("Set or clear per-user add-on credit caps… across a team, group, or individual user") | Org-level usage policy is an API | docs.windsurf.com/windsurf/accounts/api-reference/errors; .../api-introduction; .../usage-config |
| 7. BYOK (partially documented) | The Windsurf documentation index describes the AI Models page as covering "SWE-1.6, SWE-1.5, Claude, GPT, and BYOK options" — but that page now serves the successor's model list, and no page states how a key is added | Named gap: BYOK is advertised in the docs index; the configuration steps are not readable at the cited page today | docs.windsurf.com/llms.txt (observed 2026-12-13); docs.windsurf.com/windsurf/models (now successor content) |
| 8. Model selection | "Select your desired model from the selection menu below the Cascade conversation input box." | Model choice is per conversation, account-gated | docs.devin.ai/desktop/cascade |

**Gap, stated plainly:** there is no documented Windsurf file that holds a
model provider's base URL and key — the account is the provider (built-in
models plus the advertised-but-unreadable BYOK). What the client *does* accept
is files for tools/rules/workflows (`~/.codeium/<channel>/mcp_config.json`,
`.windsurf/*`, global workflows) and org-level policy (registry/policy files,
SCIM, Analytics API service keys). Closing the provider gap would need a
documented Windsurf provider-config surface (a BYOK settings page with an
OpenAI-compatible endpoint, or an import file); the docs index names BYOK, so
the work is to recover that page's content, not to invent a shape.

## Not established

- Retry/backoff for editor requests: not documented (only the Analytics API's
  generic "implement exponential backoff" advice).
- Streaming behaviour specifics ( transports, chunking ) are not documented for
  the editor.
- Numeric Analytics API rate limits: the error page documents the 429 and the
  remedies but not the numbers.
- The exact JSON schema of `mcp_config.json`: the path is documented by the
  import page; the Windsurf page that defined the schema is no longer served
  (archive.org snapshot `20260529144606` exists but was rate-limiting on
  2026-12-13), so the schema is recorded as not-established rather than
  borrowed from another product's format.