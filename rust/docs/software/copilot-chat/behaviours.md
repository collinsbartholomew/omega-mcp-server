# Copilot Chat — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

Evidence base: the shipped `github.copilot-chat@0.48.1` VSIX `package.json` +
`dist/extension.js` (pulled and read 2026-12-13), plus
`https://docs.github.com/en/copilot`. 177 contributed settings were enumerated.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Settings namespace | All settings live under `github.copilot.*` / `github.copilot.chat.*` in VS Code `settings.json` (177 contributed keys in 0.48.1); no standalone config file | Config precedence is VS Code's own (default ← user ← workspace ← folder) | `github.copilot-chat@0.48.1` `package.json` (contributes.configuration) |
| Model selection | `github.copilot.selectedCompletionModel` (string, default `""`); the model picker disables models the plan/team settings don't allow | Effective model is plan-gated client-side | same |
| Per-language enable | `github.copilot.enable` object default `{'*': true, 'plaintext': false, 'markdown': false, 'scminput': false}` | Completions are off by default in plaintext/markdown/scminput | same |
| NES | `github.copilot.nextEditSuggestions.enabled` (true), `.extendedRange` (false), `.fixes` (true), `.allowWhitespaceOnlyChanges` (true) | Next-edit suggestions are on by default | same |
| Locale | `github.copilot.chat.localeOverride` enum `auto`/`en`/`fr`/`it`/`de`/`es`/`ru`/`zh-CN`/`zh-TW`/`ja`/`ko`/`cs`/`pt-br`/`tr`/`pl` (default `auto`) | Message language is user-selectable | same |
| Terminal chat location | `github.copilot.chat.terminalChatLocation` enum `chatView`/`quickChat`/`terminal` (default `chatView`) | Where chat opens | same |
| Instruction files | `github.copilot.chat.codeGeneration.useInstructionFiles` (true), plus per-feature instruction arrays: `codeGeneration.instructions`, `testGeneration.instructions`, `commitMessageGeneration.instructions`, `pullRequestDescriptionGeneration.instructions` | Custom instructions feed generation | same |
| Tool virtualization | `github.copilot.chat.virtualTools.threshold` (number, default 128) — the same value as the client-side tool limit `RC = 128` | Requests above 128 tools need tool search | same + bundle constant `RC=128` |
| Retry policy | `chat.advanced.enableRetryNetworkErrors` (default `true`), `chat.advanced.retryServerErrorStatusCodes` (default `"500,502"`), `chat.advanced.enableFallbackNodeFetchOnNetworkProcessCrash` (default `true`) | The extension's own retry surface is exactly the listed statuses + network errors, with a fetcher fallback on network-process crash | bundle (`RetryNetworkErrors`, `RetryServerErrorStatusCodes`, `FallbackNodeFetchOnNetworkProcessCrash`) |
| Token reset on quota | Quota/overage/billing CAPI codes call `resetCopilotToken(402)` — the cached Copilot token is discarded and re-fetched once before the error is returned | One automatic credential refresh per quota event | bundle |
| Auto model routing | `chat.advanced.useAutoModeRouter` (default false) and `chat.advanced.autoModeRoutingMethod` (experiment-gated) route prompts to a model automatically | Auto is opt-in | bundle |
| Anthropic settings | `github.copilot.chat.anthropic.useMessagesApi` (true), `.contextEditing.mode` enum `off`/`clear-thinking`/`clear-tooluse`/`clear-both` (default `off`), `github.copilot.chat.anthropic.tools.websearch.*` (enabled false, `maxUses` 5, allowed/blocked domains, userLocation null) | Claude-backed requests use the Messages API by default with optional context editing | package.json |
| Responses API | `github.copilot.chat.responsesApiReasoningSummary` enum `off`/`detailed` (default `detailed`); prompt cache key, tool search and context management are experiment flags (default off); `chat.responsesApi.webSocket.enabled` (default true) | Reasoning summaries are on by default | package.json + bundle |
| Reasoning effort | `chat.inlineChat.reasoningEffort` (default `"low"`), `chat.inlineChat.enableThinking` (default false) | Inline-chat thinking defaults | bundle |
| Rate-limit auto-switch | `github.copilot.chat.rateLimitAutoSwitchToAuto` (boolean, default false) | When on, a rate-limited model switches to Auto automatically | package.json |
| Cloud agents | `github.copilot.chat.cloudAgent.enabled` (true), `github.copilot.chat.backgroundAgent.enabled` (true); cloud-session polling treats 401/403/422 as expected statuses; session caches keyed by `github.copilot.chat.cloudSessions.openRepository` / `clearCaches`; poll constants include a 7-day (`10080*60*1e3` ms) and a 15-minute (`900*1e3` ms) window | Delegated agent runs have a long-poll lifecycle with expected-failure statuses | package.json + bundle |
| Claude/Codex agents | `github.copilot.chat.claudeAgent.enabled` (true), `.allowDangerouslySkipPermissions` (false), `github.copilot.chat.reviewAgent.enabled` (true), `github.copilot.chat.switchAgent.enabled` (false) | Agent harnesses are opt-in except the default agent | package.json |
| GitHub MCP server | `github.copilot.chat.githubMcpServer.enabled` (false), `.toolsets` (default `['default']`), `.readonly` (false), `.lockdown` (false), `.channel` enum `stable`/`insiders` | Built-in GitHub MCP is off by default | package.json |
| MCP/tool config in CLI | `chat.cli.mcp.enabled` (true) and other `chat.cli.*` flags (plan mode, auto model, model details, branch support, thinking effort, remote, session controller, auto-commit, fork sessions…) | The CLI surface mirrors the chat settings | bundle |
| Language context (TS) | `github.copilot.chat.languageContext.typescript.enabled` (true), `.items` enum `minimal`/`double`/`fillHalf`/`fill` (default `double`), `.cacheTimeout` 500 ms, `.includeDocumentations` (false), plus `.fix.typescript.enabled` and `.inline.typescript.enabled` (false) | TS context depth is configurable; cached 500 ms | package.json |
| Code search | `github.copilot.chat.codesearch.enabled` (false); local index `chat.localIndex.enabled` (false); `chat.codesearch.agent.enabled` (true) | Remote code search off by default | package.json + bundle |
| Ask/explore agents | `chat.advanced.enableAskAgent` (false), `chat.exploreAgent.enabled` (true), `chat.searchSubagent.*` (enabled false, toolCallLimit 4), `chat.executionSubagent.*` (enabled false, toolCallLimit 10) | Subagent tool-call budgets are declared defaults | bundle |
| Instant apply | `chat.instantApply.modelName` default `gpt-4o-instant-apply-full-ft-v66`, `.shortContextModelName` `gpt-4o-instant-apply-full-ft-v66-short`, `.shortContextLimit` 8000 | Fast-apply model and its short-context limit | bundle |
| Inline edits | `chat.advanced.inlineEdits.triggerOnEditorChangeAfterSeconds` default 10; NES cursor prediction `currentFileMaxTokens` 3000; aggressiveness min-response times 1500/700 ms and debounce 0 ms by level; `verifyTextDocumentChanges` false | Inline-suggestion timing knobs | bundle |
| Conversation summarization | `github.copilot.chat.summarizeAgentConversationHistory.enabled` (true); `chat.advanced.summarizeAgentConversationHistoryThreshold` (unset) | Long agent histories are summarized | package.json + bundle |
| Debug overrides | `chat.debug.promptOverrideString`/`promptOverrideFile` (null), `chat.advanced.debug.overrideProxyUrl`, `overrideCapiUrl`, `chat.advanced.debug.simulateWebSocketResponse`, `chat.debug.requestLogger.maxEntries` (100) | Proxy/CAPI URL overrides exist for debugging | bundle |
| Config migrations | Settings can declare `oldKey` — the framework migrates the old key's value to the new key and clears the old one (`registerConfigurationMigrations`); code defaults must match `package.json` defaults (a mismatch throws `The default value for setting {name} is different in packageJson and in code`), and a public setting cannot be marked internal | Renamed settings transparently migrate; defaults are cross-checked | bundle (`wvn`, `mt`, `Evt`) |
| Internal/experiment gating | `configType: 1` marks experiment-shared settings; `valueIgnoredForExternals` settings read as their default for non-internal users | Some behaviour only applies to internal/experiment cohorts | bundle |
| Auth provider | `advanced.authProvider` default `"github"` (microsoft/entraId + apiKey variants exist), `advanced.authPermissions` default `"default"` | Auth backend is selectable | bundle |
| Skills | Skill discovery paths: `.github/skills`, `.claude/skills`, `.copilot/skills`; skill files are `SKILL.md` with front-matter (`name`, `description`, `argument-hint`, `model`, `target`, `disable-model-invocation`, `user-invocable`, `tools`, `agents`, `handoffs`) | Skills are a file-based extension surface | bundle (`xvn`, `Evn`, `Svn`, `Mz`/`nI`) |
| Instructions file names | `.github/copilot-instructions.md` (constant) plus `*.instructions.md` and `*.agent.md` files; `chat.instructionsFilesLocations` / `chat.agentSkillsLocations` settings name the locations | Instruction discovery is path-driven | bundle |
| Streaming transport | Chat runs over a WebSocket (the Responses API WebSocket is enabled by default; errors arrive as coded frames whose `code` is split at `:` for the failKind); a `chat.advanced.debug.simulateWebSocketResponse` hook exists | Error codes arrive in-band on the socket, not as HTTP statuses | bundle |
| Default tools group | `chat.advanced.tools.defaultToolsGrouped` (false) | Tool grouping is a display/perf option | bundle |

## Not established

- **Exact concurrency limits** (parallel chat sessions, agent runs) are not
  declared in the settings read.
- **Timeout values** for requests are not visible in the extracted strings.
- **Cloud-agent poll constants**: a 7-day and a 15-minute window were observed
  adjacent to the expected-status set, but their exact roles were not confirmed.