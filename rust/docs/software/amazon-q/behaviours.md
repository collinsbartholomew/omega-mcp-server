# Amazon Q — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** the Amazon Q Developer CLI is open source, so everything
below is read from the source at commit
`15cc8f3cd18c4272925ce1c7053268eedff1ea0a` (2026-04-23 14:17:15 -0700) of the public repo
`aws/amazon-q-developer-cli` (Apache-2.0/MIT); the clone the 2026-12-14 audit kept at
`~/research/amazonq-cli.git` is gone from that disk, so every path below is checkable
at https://github.com/aws/amazon-q-developer-cli/blob/15cc8f3cd18c4272925ce1c7053268eedff1ea0a/<path>.
plus the AWS docs pages that are reachable from this host
(`docs.aws.amazon.com/amazonq/latest/qdeveloper-ug/*`, which now publish `.md`
twins) — the four read on 2026-12-14 were re-fetched on 2026-12-17 and vendored
under `rust/configs/fixtures/amazon-q/` (`aws-docs-*.txt`), and the rows citing them
name those files. Paths are relative to that repo root.

**Amazon Q IS account-gated** — model inference is Amazon's own service, reached with
AWS Builder ID / IAM Identity Center / profile credentials, and the model list comes
from the `ListAvailableModels` API. There is no provider key, no base URL for a third
party, and no custom-model file. The channels it *does* accept are listed first, and the
gap is named explicitly.

## The configuration channels Amazon Q accepts, and how a provider is set through each

| Channel | What it is | How a provider would be configured through it — or the gap | Evidence |
|---|---|---|---|
| **1. `q settings` (a real config store)** | A key/value settings database, read with `q settings <key>`, listed with `q settings list [--all]`, output as plain text / `json` / `json-pretty`, set with `q settings <key> <value>`, deleted with `q settings --delete <key>`, edited with `q settings open`. Six booleans, numbers and strings are typed. | There is **no provider section**: the only endpoint-shaped keys are `api.qService` (`Q service endpoint URL (string)`) and `api.codeWhispererService` (`CodeWhisperer service endpoint URL (string)`). Setting `api.codeWhispererService` flips `is_custom_endpoint()` and makes Q skip the auth profile ARN — i.e. these point Q at a *custom/enterprise Q endpoint*, not at OpenAI/Anthropic. **Gap: there is no key field, so a third-party provider cannot be configured here at all.** | `crates/chat-cli/src/database/settings.rs` (enum Setting (the settings vocabulary)); `crates/chat-cli/src/api_client/mod.rs` (fn ApiClient::new (custom-endpoint profile logic)) |
| **2. Custom agent config (the extension surface)** | Agents are JSON files in `~/.aws/amazonq/cli-agents/` (global) and `.amazonq/cli-agents/` (workspace), created with `q agent create --name X -d .`. Fields: `name`, `description`, `prompt` (inline text or `file://` URI), `mcpServers` (command/args/env/timeout), `tools`, `toolAliases`, `allowedTools`, `toolsSettings`, `resources`, `hooks`, `useLegacyMcpJson`, `model`. `q agent` commands and the `agent-format.md` doc are public. | A provider is reachable as a **tool source** through `mcpServers`, not as a model provider. **Gap: `model` takes a model ID from Amazon's catalog (see #3).** | `docs/agent-format.md`; `docs/agent-file-locations.md` |
| **3. `q settings chat.defaultModel` / `--model`** | Model selection is by ID from the ListAvailableModels API; `/model` switches per session; `chat.defaultAgent` selects the default agent. | Only Amazon-served model IDs. **Gap: no custom model ID is accepted.** | `crates/chat-cli/src/database/settings.rs` (enum Setting (ApiQService / ApiCodeWhispererService)); `crates/chat-cli/src/api_client/error.rs` (enum ApiClientError::DefaultModelNotFound) |
| **4. MCP config files** | `~/.aws/amazonq/mcp.json` (global) and `.amazonq/mcp.json` (workspace) — `{"mcpServers": {name: {command, args, env, timeout}}}`; the IDE surface uses `~/.aws/amazonq/agents/default.json`. Managed with `q mcp add` (`--command`/`--args`/`--env`) and `/mcp`. | MCP servers are the extension point; credentials travel in the server's `env` or headers (the CLI's agent-format `mcpServers` supports `command`/`args`/`env`/`timeout`; the `${env:...}` reference syntax exists in the MCP client's tests). | `crates/chat-cli/src/util/paths.rs` (mod workspace (path constants)); `docs/agent-format.md:89-114`; rust/configs/fixtures/amazon-q/aws-docs-qdev-mcp.txt |
| **5. Auth profiles** | Legacy profiles under `~/.aws/amazonq/profiles/` are auto-migrated to `~/.aws/amazonq/cli-agents/` on first startup. | Profile-level config only. | `docs/legacy-profile-to-agent-migration.md` |
| **6. CLI flags & env** | `--model`, `--trust-all-tools` (with the documented warning and link), chat resume, etc.; the CLI reads `HOME`/`USERPROFILE` for path resolution (build metadata `AMAZON_Q_BUILD_DATETIME`/`AMAZON_Q_BUILD_HASH`, `TMPDIR` for checkpoints). | No provider env var exists. **Gap.** | `crates/chat-cli/src/cli/mod.rs`; `crates/chat-cli/src/util/paths.rs` (home_dir / TMPDIR resolution) |
| **7. Hooks** | `hooks` in the agent config — shell commands at trigger points, executed **in parallel**, `conversation_start` (first user prompt, attached once) and `per_prompt` (each prompt, not persisted in history). Default `timeout_ms: 5000`. | A hook shell command can run any credential helper, so a *side-channel* to a gateway is possible — but the model request itself still goes to Amazon. | `crates/chat-cli/src/constants.rs` (help_text::hooks_long_help); `crates/chat-cli/src/cli/chat/cli/hooks.rs` (impl HookExecutor (parallel execution, 5000 ms default)) |

**The gap, concretely:** nothing in the product accepts a provider API key, a model
catalogue entry, or a third-party base URL. The only lever that even resembles one is
`api.qService` / `api.codeWhispererService`, which redirect Q to a different **Amazon Q
service endpoint** (used for enterprise/custom deployments) and disable the profile ARN.
Closing the gap would require a product feature that does not exist today — a provider/
base_url/model section analogous to Droid's `customModels`, exposed in `q settings`.

## Configuration resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Two agent scopes | Workspace `.amazonq/cli-agents/` and global `~/.aws/amazonq/cli-agents/`; workspace agents override same-named global agents (with a warning on name conflict, per the Kiro-documented pattern Q inherits). | A repo can override the user's agent. | `docs/agent-file-locations.md`; `crates/chat-cli/src/util/paths.rs` (mod workspace (path constants)) |
| MCP loading priority | Agent `mcpServers` → workspace `.amazonq/mcp.json` → global `~/.aws/amazonq/mcp.json` (the same three-level rule the AWS docs state for the CLI and the IDE). | Same-name servers in a higher scope win. | rust/configs/fixtures/amazon-q/aws-docs-qdev-mcp.txt (MCP server loading); `crates/chat-cli/src/util/paths.rs` (mod workspace (MCP_CONFIG)) |
| `useLegacyMcpJson` | An agent field controlling whether the legacy `.amazonq/mcp.json` servers are included in addition to the agent's own `mcpServers`. | Opt-in to the old file for an agent. | `docs/agent-format.md:20, …` |
| Settings are global only | `q settings` writes one database; there is no documented project-level settings file. `chat.defaultAgent`, `chat.defaultModel` are global. | A repo cannot set the model; the agent can. | `crates/chat-cli/src/database/settings.rs` |
| Resources / context | Agent `resources` are `file://` URIs and globs; older `paths` config migrates into them. `~/.aws/amazonq/global_context.json` is **no longer supported**. | Context is per-agent now. | `docs/legacy-profile-to-agent-migration.md` |
| Prompt sources | Agent `prompt` accepts inline text or `file://` URIs; default resources are `file://AmazonQ.md`, `file://AGENTS.md`, `file://README.md`. | Instruction discovery has a documented order. | `crates/chat-cli/src/util/paths.rs` (mod workspace (default resources: AmazonQ.md, AGENTS.md, README.md)); `docs/agent-format.md` |

## Malformed / unparseable config

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| MCP config unreadable | Q logs `Failed to check MCP configuration, defaulting to enabled` and continues with MCP enabled. | A broken MCP file does not disable MCP. | `crates/chat-cli/src/cli/mcp.rs` (fn get_mcp_server_configs (warn-and-continue)) |
| Bad MCP `--env` | `Failed to parse environment variables, invalid environment variable '{}'. Expected 'name=value'` | Fix the flag. | `crates/chat-cli/src/cli/mcp.rs` (fn parse_env_vars) |
| Bad MCP `--args` | `Failed to parse arguments as JSON array. Expected format: '["arg1", "arg2", "arg,with,commas"]'` | Fix the flag. | `crates/chat-cli/src/cli/mcp.rs` (fn parse_args) |
| Profile/migration failure | If profiles cannot migrate, Q logs an error and continues (migration is best-effort on first startup). | Old profiles stop applying. | `docs/legacy-profile-to-agent-migration.md` |

## Retries, backoff, timeouts, concurrency

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Retry policy | `RetryConfig::adaptive().with_max_attempts(3).with_max_backoff(MAX_RETRY_DELAY_DURATION)`; `MAX_RETRY_DELAY_DURATION = 10 s`. A `DelayTrackingInterceptor` clamps the delay to the max since the last attempt. | At most 3 SDK attempts per operation, backoff capped at 10s. | `crates/chat-cli/src/api_client/mod.rs` (const MAX_RETRY_DELAY_DURATION); `crates/chat-cli/src/api_client/delay_interceptor.rs` (const MAX_DELAY) |
| Timeouts | `api.timeout` default **300000 ms** (5 min); applied to read, operation, per-attempt and connect timeouts alike. | A hung request fails at 5 minutes. | `crates/chat-cli/src/api_client/mod.rs` (const DEFAULT_TIMEOUT_DURATION) |
| Stalled stream protection | `stalled_stream_protection_config()` is applied to both streaming clients. | A silent stream is cut off by the SDK's own protection. | `crates/chat-cli/src/api_client/mod.rs` (fn ApiClient::new (stalled-stream protection wiring)) (config builder); the constant values live in the SDK |
| MCP init timeouts | `mcp.initTimeout` 5000 ms (interactive), `mcp.noInteractiveTimeout` 30000 ms; after the timeout the pending servers list is returned and they keep loading in the background. | Tools appear progressively. | `crates/chat-cli/src/cli/chat/tool_manager.rs` (impl ToolManager::load_tools (init timeouts)); rust/configs/fixtures/amazon-q/aws-docs-qdev-mcp.txt |
| MCP per-request timeout | `timeout` per server, default **120000 ms**. | A slow tool call is cut off. | `docs/agent-format.md:114` |
| Hook timeout | `timeout_ms: 5000` by default; hooks run in parallel. | A hook cannot stall a turn for long. | `crates/chat-cli/src/cli/chat/cli/hooks.rs` (impl HookExecutor (parallel execution, 5000 ms default)); `crates/chat-cli/src/constants.rs` (help_text::hooks_long_help) |
| Concurrency | MCP servers load in the background while Q accepts input ("Amazon Q loads MCP servers in the background, allowing you to start interacting immediately"); hooks run in parallel. Subagents/delegation exist as a tool (`chat.enableDelegate`). | Fan-out is MCP-load + hooks; the model turn itself is single-threaded. | rust/configs/fixtures/amazon-q/aws-docs-qdev-mcp.txt; `crates/chat-cli/src/database/settings.rs` (enum Setting (chat.enableDelegate)) |
| Auto-compaction | On `ContextWindowOverflow` Q enters `ChatState::CompactHistory` with a `CompactStrategy` (truncating large messages and capping message length at 25,000 when the history has ≤2 messages), unless `chat.disableAutoCompaction` is true. | Context management is automatic and size-aware. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (auto-compaction → `ChatState::CompactHistory`)) |
| Compaction failure | `Your conversation is too large to continue.` + `/compact`, `/usage`, `/clear` — explicitly not retried. | Terminal for that turn. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (compaction-failure path)) |

## Sessions, state, and streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Session resume | `/resume` prints `Picking up where we left off...`; `q chat --resume`; sessions are stored per working directory. | State is directory-scoped. | `crates/chat-cli/src/constants.rs` (ui_text::resume_text); `crates/chat-cli/src/constants.rs` (ui_text::small_screen_popular_shortcuts) |
| Checkpoints | `chat.enableCheckpoint` — workspace checkpoints to snapshot & restore changes; checkpoint scratch space uses `TMPDIR`. | Undo is a first-class feature. | `crates/chat-cli/src/database/settings.rs` (enum Setting (chat.enableCheckpoint)); `crates/chat-cli/src/util/paths.rs` (TMPDIR) |
| Tangent mode | `/tangent` + `ctrl + t` (rebindable via `chat.tangentModeKey`) for isolated conversations that don't affect main history. | Isolated sub-conversations. | `crates/chat-cli/src/constants.rs` (ui_text::extra_help) |
| Token usage | `/usage` shows a visual breakdown of current context-window usage; `chat.enableContextUsageIndicator` shows it in the prompt. | Context accounting is user-visible. | `crates/chat-cli/src/constants.rs` (ui_text (context-usage indicator strings)); `crates/chat-cli/src/database/settings.rs` (enum Setting (usage-indicator keys)) |
| Streaming | Q consumes the CodeWhisperer/QDeveloper **event-stream** (`ChatResponseStream`), so responses stream; `stalled_stream_protection` guards a silent stream. | Mid-stream failures surface as stream errors with no status code. | `crates/chat-cli/src/api_client/error.rs` (enum ApiClientError (stream-error variants)); `crates/chat-cli/src/api_client/mod.rs` (fn ApiClient::new (stalled-stream protection wiring)) |
| Telemetry | `telemetry.enabled`, `telemetryClientId`, `codewhisperer.shareContentWithAWS`; events like `send_auth_failed(..., "PKCE", "NewLogin", None)` and `send_user_logged_in()`. | Off by configuration; documented keys. | `crates/chat-cli/src/database/settings.rs` (enum Setting (telemetry.* keys)); `crates/chat-cli/src/cli/user.rs` (impl LoginArgs::execute (telemetry)) |
| Knowledge bases | `~/.aws/amazonq/knowledge_bases` with `knowledge.*` settings (include/exclude patterns, max files, chunk size/overlap, index type). | A separate retrieval surface with its own config. | `crates/chat-cli/src/util/paths.rs` (mod global (KNOWLEDGE_BASES_DIR)); `crates/chat-cli/src/database/settings.rs` (enum Setting (knowledge.* keys)) |

## Rate limits, quotas, usage

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| 429 throttling | Body/status classify to `Throttling` (`QuotaBreachError`); retried at most 3 times with ≤10s backoff by the SDK. | Bounded retry, then the user-visible error. | `crates/chat-cli/src/api_client/mod.rs` (fn classify_error_kind (Throttling)); `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::Throttling) |
| Monthly quota | `MONTHLY_REQUEST_COUNT` in the body → `MonthlyLimitReached`; Q prints the reset date and `/subscribe`. | A hard monthly cap, surfaced with the date. | `crates/chat-cli/src/api_client/mod.rs` (fn classify_error_kind (MonthlyLimitReached)); `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (monthly-limit message)) |
| Model capacity | `INSUFFICIENT_MODEL_CAPACITY` (or 500 + the legacy load message) → `ModelOverloadedError`, checked **before** the 429 path because both return 429. | A 429 can mean capacity, not quota. | `crates/chat-cli/src/api_client/mod.rs` (fn classify_error_kind (ModelOverloadedError, checked before 429)) |
| No rate-limit headers | Q's error classification reads only the status code and the body text; no `Retry-After`/`X-RateLimit-*` handling exists. | Do not expect header-driven backoff. | `crates/chat-cli/src/api_client/mod.rs` (fn classify_error_kind) (no header access) |
| Plan tiers | Free tier and the Amazon Q Developer Pro subscription; the free tier's monthly request count is the documented cap in the message text. | Tier changes the cap, not the client behaviour. | `crates/chat-cli/src/constants.rs` (ui_text::limit_reached_text); rust/configs/fixtures/amazon-q/aws-docs-what-is.txt |

## End of support / product transition

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Q CLI → Kiro CLI | Q announces the auto-update date and the `q update` path, and states that existing workflows and subscriptions continue to work. | A port targeting Q must plan for Kiro. | `crates/chat-cli/src/constants.rs` (help_text::kiro_upgrade_announcement) |
| IDE plugins end of support | "On April 30, 2027, AWS will discontinue support for Amazon Q Developer IDE plugins" and points to Kiro. | The IDE surface is on a clock. | rust/configs/fixtures/amazon-q/aws-docs-what-is.txt (dated 2026-12-12) |

## Not established

- Amazon Q's own HTTP status table for the Q Developer service is not published; only the
  body-string markers and the 429/500 behaviour visible in the source are known.
- The `q` CLI's settings database file path is not documented in the source read (the
  database lives under the Q home directory; the exact filename was not located).
- No rate-limit headers or per-minute quotas are published.
- The AWS docs for the CLI command reference, chat commands, and troubleshooting pages were
  unreachable from this host (the guide's page slugs return the index redirect for unknown
  names and no TOC was retrievable), so only `what-is`, rust/configs/fixtures/amazon-q/aws-docs-q-in-IDE-setup.txt, `qdev-mcp` and
  rust/configs/fixtures/amazon-q/aws-docs-q-developer-ide-end-of-support.txt were read.
- No live run of `q` was performed from this host (no AWS Builder ID), so nothing above is
  an observation.