# Amazon Q — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the Amazon Q Developer CLI is open source, so every message
below is a literal string from its source (thiserror `#[error(...)]` templates and
`style::Print` text) read at commit
`15cc8f3cd18c4272925ce1c7053268eedff1ea0a` (2026-04-23 14:17:15 -0700), repo
`aws/amazon-q-developer-cli`, cloned to `~/research/amazonq-cli.git`. The startup
banner/tips are included because they are what a caller sees first and they name the
settings that change routing. Paths are relative to that repo root; a few entries are
from the AWS docs page for MCP (dated 2026-12-12).

## Error messages — API and chat (`crates/chat-cli/src/`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| hold-all | `Amazon Q is having trouble responding right now` | The generic context line printed for any unclassified failure, then `{context}: {report:?}` with ANSI and non-ASCII stripped. | Read the following line; `-v` shows the debug chain. | `constants.rs:14`, `cli/chat/mod.rs:1148-1170` |
| 429 | ` ⚠️  Amazon Q rate limit reached:` then `    Request quota exceeded. Please wait a moment and try again.` | Throttling (`QuotaBreachError`). | Back off and retry. | `constants.rs:17`, `cli/chat/mod.rs:1033-1046` |
| — | `The conversation history has overflowed.` `• Run /compact to compact your conversation` | Context window overflow with auto-compaction disabled. | `/compact`, or re-enable auto-compaction. | `cli/chat/mod.rs:996-1006` |
| — | `The context window has overflowed, summarizing the history...` | Context overflow and Q is auto-summarizing. | Wait. | `cli/chat/mod.rs:1012-1020` |
| 429/500 | `\nThe model you've selected is temporarily unavailable. Please select a different model.\n` (interactive) | Model overload / insufficient capacity. | Choose another model. | `cli/chat/mod.rs:1052-1059` |
| 429/500 | `Amazon Q is having trouble responding right now:` + `    The model you've selected is temporarily unavailable. Please relaunch with '--model <model_id>' to use a different model.` + `\n    Request ID: {id}` (non-interactive; exits FAILURE) | Same, but headless — Q cannot ask you to switch. | Relaunch with `--model`. | `cli/chat/mod.rs:1074-1092` |
| — | `Monthly request limit reached` then `The limits reset on {MM}/01.` and either `\n\n{You've used all your free requests for this month…} - {limits_text}\n\nUse /subscribe to upgrade your subscription.` or ` - {limits_text}\n\n` | Monthly quota reached. | `/subscribe` or wait for the reset. | `cli/chat/mod.rs:1093-1132`; `constants.rs:50-60` |
| — | `Unable to verify subscription status: {err}\n\n` | The subscription-status lookup failed while handling a monthly-limit error. | Read the inner error. | `cli/chat/mod.rs:1100-1107` |
| — | `Your conversation is too large to continue.` `• Run /compact to compact your conversation. See /compact --help for compaction options` `• Run /usage to analyze your context usage` `• Run /clear to reset your conversation state` | Compaction itself failed; Q does not retry. | Take manual action. | `cli/chat/mod.rs:964-982` |
| interrupt | `Tool use was interrupted` / `The user interrupted the tool execution.` / `Tool uses were interrupted, waiting for the next user prompt` | Ctrl-C during tool execution; Q appends synthetic messages to reset state. | Nothing. | `cli/chat/mod.rs:940-967` |
| process | `error: {err}` (or `error: {err:?}` with `--verbose`/log level > INFO) | `main()`'s generic failure line on stderr, printed before exit FAILURE. | Re-run with `-v`. | `main.rs:44-51` |
| login | `Logged in` (spinner message) | Successful login. | — | `cli/user.rs:161` |

## Error messages — API client envelope (`api_client/error.rs`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| — | `Too many requests have been sent recently, please wait and try again later` | `ConverseStreamErrorKind::Throttling`. | Wait. | `api_client/error.rs:186-187` |
| — | `The monthly usage limit has been reached` | `MonthlyLimitReached`. | Upgrade or wait. | `api_client/error.rs:188-189` |
| — | `The context window has overflowed` | `ContextWindowOverflow` (backend said `Input is too long.`). | Compact. | `api_client/error.rs:195-196` |
| — | `The model you've selected is temporarily unavailable. Please use '/model' to select a different model and try again.` | `ModelOverloadedError` (`INSUFFICIENT_MODEL_CAPACITY`). | `/model`. | `api_client/error.rs:197-200` |
| — | `An unknown error occurred: {reason_code}` | `Unknown{reason_code}` — the reason code is the SDK error code, or the error string. | Use the code. | `api_client/error.rs:201-202` |
| — | `No default model found in the ListAvailableModels API response` | `ApiClientError::DefaultModelNotFound`. | Set a default model. | `api_client/error.rs:73-74` |
| — | `failed to load credentials: {err}` | `ApiClientError::Credentials`. | Re-login. | `api_client/error.rs:69-70` |
| — | `Model unavailable (Request ID: {id})` | Transcript line for an unavailable model. | Include the request ID in bug reports. | `cli/chat/mod.rs:1063-1065` |

## Error messages — auth (`auth/mod.rs`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| login | `No token` | No stored credentials. | `q login`. | `auth/mod.rs:39-40` |
| OAuth | `OAuth state mismatch. Actual: {actual} \| Expected: {expected}` | The redirect's state did not match. | Restart login. | `auth/mod.rs:41-42` |
| OAuth | `Timeout waiting for authentication to complete` | The browser flow did not finish. | Retry. | `auth/mod.rs:43-44` |
| OAuth | `No code received on redirect` | The callback had no code. | Retry. | `auth/mod.rs:45-46` |
| OAuth | `OAuth error: {0}` | A provider-reported OAuth failure. | Read the message. | `auth/mod.rs:47-48` |

## Error messages — MCP config parsing (`cli/mcp.rs`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| — | `Failed to check MCP configuration, defaulting to enabled` (tracing::warn) | The MCP config could not be read; Q proceeds with MCP on. | Fix the config. | `cli/mcp.rs:441` |
| — | `Failed to parse environment variables, invalid environment variable '{name}'. Expected 'name=value'` | A bad `--env` value for `q mcp add`. | Quote `NAME=VALUE`. | `cli/mcp.rs:519` |
| — | `Failed to parse arguments as JSON array. Expected format: '["arg1", "arg2", "arg, with, commas"]'` | A bad `--args` value for `q mcp add`. | Pass a JSON array. | `cli/mcp.rs:536` |

## Startup banner and tips (`constants.rs`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| info | `Welcome to Amazon Q!` (small screens) / an ASCII-art `Amazon Q` logo (large screens) | The startup banner. | — | `constants.rs:22-26, 143-155` |
| info | `All tools are now trusted (!). Amazon Q will execute tools without asking for confirmation.` + `Agents can sometimes do unexpected things so understand the risks.` + the trust-all docs link | Shown after `/tools trust`. | Understand the risk. | `constants.rs:35-46` |
| info | `Picking up where we left off...` | `q chat --resume` restoring a conversation. | — | `constants.rs:159-161` |
| info | `What's New in Amazon Q CLI` | `q changelog` header. | — | `constants.rs:29-32` |
| info | The rotating tips, including verbatim lines: `You can resume the last conversation from your current directory by launching with q chat --resume`, `Get notified whenever Amazon Q CLI finishes responding. Just run q settings chat.enableNotifications true`, `You can use /editor to edit your prompt with a vim-like experience`, `/usage shows you a visual breakdown of your current context window usage`, `You can execute bash commands by typing ! followed by the command`, `Q can use tools without asking for confirmation every time. Give /tools trust a try`, `You can programmatically inject context to your prompts by using hooks. Check out /context hooks help`, `You can use /compact to replace the conversation history with its summary to free up the context space`, `If you want to file an issue to the Amazon Q CLI team, just tell me, or run q issue`, `You can enable custom tools with MCP servers. Learn more with /help`, `You can specify wait time (in ms) for mcp server loading with q settings mcp.initTimeout {timeout in int}. Servers that take longer than the specified time will continue to load in the background. Use /tools to see pending servers.`, `You can see the server load status as well as any warnings or errors associated with /mcp`, `Use /model to select the model to use for this conversation`, `Set a default model by running q settings chat.defaultModel MODEL. Run /model to learn more.`, `Run /prompts to learn how to build & run repeatable workflows`, `Use /tangent or ctrl + t (customizable) to start isolated conversations ( ↯ ) that don't affect your main chat history`, `Ask me directly about my capabilities! Try questions like "What can you do?" or "Can you save conversations?"`, `Stay up to date with the latest features and improvements! Use /changelog to see what's new in Amazon Q CLI`, `Enable workspace checkpoints to snapshot & restore changes. Just run q settings …` | The rotating tip set — each names a routing-relevant setting. | — | `constants.rs:167-286` |
| info | The `/help` MCP block: `MCP:` / `You can now configure the Amazon Q CLI to use MCP servers.` / `Learn how: https://docs.aws.amazon.com/amazonq/latest/qdeveloper-ug/qdev-mcp.html` and the Tips block (`!{command}`, `Ctrl(^) + j`, `Ctrl(^) + s` + `Use Tab to select multiple items` + `Change the keybind using: q settings chat.skimCommandKey x`, `Ctrl(^) + t` + `q settings chat.tangentModeKey x`, `chat.editMode`) | The extra help text. | — | `constants.rs:62-140` |
| info | `all commands  •  new lines  •  fuzzy search` (or the small-screen variant) with `/help`, `ctrl + j`, `ctrl + s` | The popular-shortcuts line. | — | `constants.rs:163-179` |
| announcement | `Kiro CLI is the next update of the Q CLI. Your existing Q Developer CLI workflows and subscription continue to work without any changes. You can update to Kiro CLI manually with q update today, or wait for the auto-update on 11/24 to apply the change. To learn more, go to kiro.dev/cli-upgrade.\n\nKiro CLI is licensed under, and by updating to it you agree to, the AWS Intellectual Property License (kiro.dev/license).` | The Q→Kiro upgrade announcement. | Plan the migration. | `constants.rs:182-190` |
| help text | `By default, Amazon Q will ask for your permission to use certain tools. You can control which tools you trust so that no confirmation is required.` + the agent-format tools link | `q tools` long help. | — | `constants.rs:206-212` |
| help text | `Use context hooks to specify shell commands to run. The output from these commands will be appended to the prompt to Amazon Q.` + `Notes: • Hooks are executed in parallel • 'conversation_start' hooks run on the first user prompt and are attached once to the conversation history sent to Amazon Q • 'per_prompt' hooks run on each user prompt and are attached to the prompt, but are not stored in conversation history` | `q hooks` long help — parallel hooks and hook scoping rules. | — | `constants.rs:214-224` |
| help text | `Context rules determine which files are included in your Amazon Q session. They are derived from the current active agent… Context changes are NOT preserved between chat sessions. To make these changes permanent, edit the agent config file.` | `q context` long help. | — | `constants.rs:191-204` |

## Documented setting descriptions (verbatim, from `database/settings.rs`)

Each is printed by `q settings list --all`:

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| info | `telemetry.enabled` Enable/disable telemetry collection (boolean) | — | — | `database/settings.rs:21-22` |
| info | `telemetryClientId` Legacy client identifier for telemetry (string) | — | — | `database/settings.rs:23-24` |
| info | `codewhisperer.shareContentWithAWS`-style: `Share content with CodeWhisperer service (boolean)` | — | — | `database/settings.rs:25-26` |
| info | `chat.enableThinking` Enable thinking tool for complex reasoning (boolean) · `knowledge.enabled` Enable knowledge base functionality (boolean) + the knowledge pattern/file/chunk/index keys · `chat.skimCommandKey` Key binding for fuzzy search command (single character) · `chat.autocompletionKey` Key binding for autocompletion hint acceptance (single character) · `chat.enableTangentMode` Enable tangent mode feature (boolean) · `chat.tangentModeKey` · `chat.delegateModeKey` · `chat.introspectTangentMode` Auto-enter tangent mode for introspect questions (boolean) · `chat.greetingEnabled` Show greeting message on chat start (boolean) · `api.timeout` API request timeout in seconds (number) · `chat.editMode` Enable edit mode for chat interface (boolean) · `chat.enableNotifications` Enable desktop notifications (boolean) · `api.codeWhispererService` CodeWhisperer service endpoint URL (string) · `api.qService` Q service endpoint URL (string) · `mcp.initTimeout` MCP server initialization timeout (number) · `mcp.noInteractiveTimeout` Non-interactive MCP timeout (number) · `mcp.loadedBefore` Track previously loaded MCP servers (boolean) · `chat.enableContextUsageIndicator` Show context usage percentage in prompt (boolean) · `chat.defaultModel` Default AI model for conversations (string) · `chat.disableMarkdownRendering` · `chat.defaultAgent` Default agent configuration (string) · `chat.disableAutoCompaction` Disable automatic conversation summarization (boolean) · `chat.enableHistoryHints` · `chat.enableTodoList` · `chat.enableCheckpoint` · `chat.enableDelegate` Enable the delegate tool for subagent management (boolean) · `chat.uiMode` Specify UI variant to use (string) | The complete settings vocabulary, each with its type. | Use `q settings list --all` at runtime. | `database/settings.rs:20-93`, key strings at 96-176 |

## Not established

- Amazon Q publishes no message catalogue beyond the CLI source: the IDE plugins and chat
  apps are closed, and the AWS docs for the CLI (docs.aws.amazon.com/amazonq) expose only a
  handful of pages from this host.
- No verbatim text is published for network/transport errors (DNS, TLS, proxy) — those arrive
  as SDK errors Q wraps in `Unknown`.
- No live run of `q` was performed from this host (no AWS Builder ID), so nothing above is an
  observed capture.