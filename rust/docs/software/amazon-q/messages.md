# Amazon Q — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the Amazon Q Developer CLI is open source, so every message
below is a literal string from its source (thiserror `#[error(...)]` templates and
`style::Print` text) read at commit
`15cc8f3cd18c4272925ce1c7053268eedff1ea0a` (2026-04-23 14:17:15 -0700), repo
`aws/amazon-q-developer-cli` (public repository; every path below is checkable at
https://github.com/aws/amazon-q-developer-cli/blob/15cc8f3cd18c4272925ce1c7053268eedff1ea0a/<path>).
The startup
banner/tips are included because they are what a caller sees first and they name the
settings that change routing. Paths are relative to that repo root (checkable at the pinned
commit linked in the note above); the one AWS-docs entry is the MCP page, vendored at
`rust/configs/fixtures/amazon-q/aws-docs-qdev-mcp.txt` (page Last-Modified 2026-12-12).

## Error messages — API and chat (`crates/chat-cli/src/`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| hold-all | `Amazon Q is having trouble responding right now` | The generic context line printed for any unclassified failure, then `{context}: {report:?}` with ANSI and non-ASCII stripped. | Read the following line; `-v` shows the debug chain. | `crates/chat-cli/src/constants.rs` (const error_messages::TROUBLE_RESPONDING), `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (generic failure context line)) |
| 429 | ` ⚠️  Amazon Q rate limit reached:` then `    Request quota exceeded. Please wait a moment and try again.` | Throttling (`QuotaBreachError`). | Back off and retry. | `crates/chat-cli/src/constants.rs` (const error_messages::RATE_LIMIT_PREFIX), `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (throttling message)) |
| — | `The conversation history has overflowed.` `• Run /compact to compact your conversation` | Context window overflow with auto-compaction disabled. | `/compact`, or re-enable auto-compaction. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (overflow, auto-compaction off)) |
| — | `The context window has overflowed, summarizing the history...` | Context overflow and Q is auto-summarizing. | Wait. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next — the auto-summarizing branch of the overflow path) |
| 429/500 | `\nThe model you've selected is temporarily unavailable. Please select a different model.\n` (interactive) | Model overload / insufficient capacity. | Choose another model. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (model overload, interactive)) |
| 429/500 | `Amazon Q is having trouble responding right now:` + `    The model you've selected is temporarily unavailable. Please relaunch with '--model <model_id>' to use a different model.` + `\n    Request ID: {id}` (non-interactive; exits FAILURE) | Same, but headless — Q cannot ask you to switch. | Relaunch with `--model`. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (model overload, non-interactive; exits FAILURE)) |
| — | `Monthly request limit reached` then `The limits reset on {MM}/01.` and either `\n\n{You've used all your free requests for this month…} - {limits_text}\n\nUse /subscribe to upgrade your subscription.` or ` - {limits_text}\n\n` | Monthly quota reached. | `/subscribe` or wait for the reset. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (monthly-limit message)); `crates/chat-cli/src/constants.rs` (ui_text::limit_reached_text) |
| — | `Unable to verify subscription status: {err}\n\n` | The subscription-status lookup failed while handling a monthly-limit error. | Read the inner error. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (subscription-status lookup)) |
| — | `Your conversation is too large to continue.` `• Run /compact to compact your conversation. See /compact --help for compaction options` `• Run /usage to analyze your context usage` `• Run /clear to reset your conversation state` | Compaction itself failed; Q does not retry. | Take manual action. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (compaction-failure path)) |
| interrupt | `Tool use was interrupted` / `The user interrupted the tool execution.` / `Tool uses were interrupted, waiting for the next user prompt` | Ctrl-C during tool execution; Q appends synthetic messages to reset state. | Nothing. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (interrupt handling)) |
| process | `error: {err}` (or `error: {err:?}` with `--verbose`/log level > INFO) | `main()`'s generic failure line on stderr, printed before exit FAILURE. | Re-run with `-v`. | `crates/chat-cli/src/main.rs` (fn main (`error: {err}` line)) |
| login | `Logged in` (spinner message) | Successful login. | — | `crates/chat-cli/src/cli/user.rs` (impl LoginArgs::execute (`Logged in`)) |

## Error messages — API client envelope (`crates/chat-cli/src/api_client/error.rs`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| — | `Too many requests have been sent recently, please wait and try again later` | `ConverseStreamErrorKind::Throttling`. | Wait. | `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::Throttling) |
| — | `The monthly usage limit has been reached` | `MonthlyLimitReached`. | Upgrade or wait. | `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::MonthlyLimitReached) |
| — | `The context window has overflowed` | `ContextWindowOverflow` (backend said `Input is too long.`). | Compact. | `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::ContextWindowOverflow) |
| — | `The model you've selected is temporarily unavailable. Please use '/model' to select a different model and try again.` | `ModelOverloadedError` (`INSUFFICIENT_MODEL_CAPACITY`). | `/model`. | `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::ModelOverloadedError) |
| — | `An unknown error occurred: {reason_code}` | `Unknown{reason_code}` — the reason code is the SDK error code, or the error string. | Use the code. | `crates/chat-cli/src/api_client/error.rs` (enum ConverseStreamErrorKind::Unknown) |
| — | `No default model found in the ListAvailableModels API response` | `ApiClientError::DefaultModelNotFound`. | Set a default model. | `crates/chat-cli/src/api_client/error.rs` (enum ApiClientError::DefaultModelNotFound) |
| — | `failed to load credentials: {err}` | `ApiClientError::Credentials`. | Re-login. | `crates/chat-cli/src/api_client/error.rs` (enum ApiClientError::Credentials) |
| — | `Model unavailable (Request ID: {id})` | Transcript line for an unavailable model. | Include the request ID in bug reports. | `crates/chat-cli/src/cli/chat/mod.rs` (impl ChatSession::next (model-unavailable transcript line)) |

## Error messages — auth (`crates/chat-cli/src/auth/mod.rs`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| login | `No token` | No stored credentials. | `q login`. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::NoToken) |
| OAuth | `OAuth state mismatch. Actual: {actual} \| Expected: {expected}` | The redirect's state did not match. | Restart login. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::OAuthStateMismatch) |
| OAuth | `Timeout waiting for authentication to complete` | The browser flow did not finish. | Retry. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::OAuthTimeout) |
| OAuth | `No code received on redirect` | The callback had no code. | Retry. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::OAuthMissingCode) |
| OAuth | `OAuth error: {0}` | A provider-reported OAuth failure. | Read the message. | `crates/chat-cli/src/auth/mod.rs` (enum AuthError::OAuthCustomError) |

## Error messages — MCP config parsing (`crates/chat-cli/src/cli/mcp.rs`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| — | `Failed to check MCP configuration, defaulting to enabled` (tracing::warn) | The MCP config could not be read; Q proceeds with MCP on. | Fix the config. | `crates/chat-cli/src/cli/mcp.rs` (fn get_mcp_server_configs (warn-and-continue)) |
| — | `Failed to parse environment variables, invalid environment variable '{name}'. Expected 'name=value'` | A bad `--env` value for `q mcp add`. | Quote `NAME=VALUE`. | `crates/chat-cli/src/cli/mcp.rs` (fn parse_env_vars) |
| — | `Failed to parse arguments as JSON array. Expected format: '["arg1", "arg2", "arg, with, commas"]'` | A bad `--args` value for `q mcp add`. | Pass a JSON array. | `crates/chat-cli/src/cli/mcp.rs` (fn parse_args) |

## Startup banner and tips (`crates/chat-cli/src/constants.rs`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| info | `Welcome to Amazon Q!` (small screens) / an ASCII-art `Amazon Q` logo (large screens) | The startup banner. | — | `crates/chat-cli/src/constants.rs` (ui_text (small-screen welcome + ASCII-art banner: `small_screen_welcome`/`welcome_text`)) |
| info | `All tools are now trusted (!). Amazon Q will execute tools without asking for confirmation.` + `Agents can sometimes do unexpected things so understand the risks.` + the trust-all docs link | Shown after `/tools trust`. | Understand the risk. | `crates/chat-cli/src/constants.rs` (ui_text::trust_all_warning) |
| info | `Picking up where we left off...` | `q chat --resume` restoring a conversation. | — | `crates/chat-cli/src/constants.rs` (ui_text::resume_text) |
| info | `What's New in Amazon Q CLI` | `q changelog` header. | — | `crates/chat-cli/src/constants.rs` (ui_text::changelog_header) |
| info | The rotating tips, including verbatim lines: `You can resume the last conversation from your current directory by launching with q chat --resume`, `Get notified whenever Amazon Q CLI finishes responding. Just run q settings chat.enableNotifications true`, `You can use /editor to edit your prompt with a vim-like experience`, `/usage shows you a visual breakdown of your current context window usage`, `You can execute bash commands by typing ! followed by the command`, `Q can use tools without asking for confirmation every time. Give /tools trust a try`, `You can programmatically inject context to your prompts by using hooks. Check out /context hooks help`, `You can use /compact to replace the conversation history with its summary to free up the context space`, `If you want to file an issue to the Amazon Q CLI team, just tell me, or run q issue`, `You can enable custom tools with MCP servers. Learn more with /help`, `You can specify wait time (in ms) for mcp server loading with q settings mcp.initTimeout {timeout in int}. Servers that take longer than the specified time will continue to load in the background. Use /tools to see pending servers.`, `You can see the server load status as well as any warnings or errors associated with /mcp`, `Use /model to select the model to use for this conversation`, `Set a default model by running q settings chat.defaultModel MODEL. Run /model to learn more.`, `Run /prompts to learn how to build & run repeatable workflows`, `Use /tangent or ctrl + t (customizable) to start isolated conversations ( ↯ ) that don't affect your main chat history`, `Ask me directly about my capabilities! Try questions like "What can you do?" or "Can you save conversations?"`, `Stay up to date with the latest features and improvements! Use /changelog to see what's new in Amazon Q CLI`, `Enable workspace checkpoints to snapshot & restore changes. Just run q settings …` | The rotating tip set — each names a routing-relevant setting. | — | `crates/chat-cli/src/constants.rs` (ui_text::get_rotating_tips, with the /help block in ui_text::extra_help) |
| info | The `/help` MCP block: `MCP:` / `You can now configure the Amazon Q CLI to use MCP servers.` / `Learn how: https://docs.aws.amazon.com/amazonq/latest/qdeveloper-ug/qdev-mcp.html` and the Tips block (`!{command}`, `Ctrl(^) + j`, `Ctrl(^) + s` + `Use Tab to select multiple items` + `Change the keybind using: q settings chat.skimCommandKey x`, `Ctrl(^) + t` + `q settings chat.tangentModeKey x`, `chat.editMode`) | The extra help text. | — | `crates/chat-cli/src/constants.rs` (ui_text::extra_help) |
| info | `all commands  •  new lines  •  fuzzy search` (or the small-screen variant) with `/help`, `ctrl + j`, `ctrl + s` | The popular-shortcuts line. | — | `crates/chat-cli/src/constants.rs` (ui_text::popular_shortcuts / small_screen_popular_shortcuts) |
| announcement | `Kiro CLI is the next update of the Q CLI. Your existing Q Developer CLI workflows and subscription continue to work without any changes. You can update to Kiro CLI manually with q update today, or wait for the auto-update on 11/24 to apply the change. To learn more, go to kiro.dev/cli-upgrade.\n\nKiro CLI is licensed under, and by updating to it you agree to, the AWS Intellectual Property License (kiro.dev/license).` | The Q→Kiro upgrade announcement. | Plan the migration. | `crates/chat-cli/src/constants.rs` (help_text::kiro_upgrade_announcement) |
| help text | `By default, Amazon Q will ask for your permission to use certain tools. You can control which tools you trust so that no confirmation is required.` + the agent-format tools link | `q tools` long help. | — | `crates/chat-cli/src/constants.rs` (help_text::tools_long_help) |
| help text | `Use context hooks to specify shell commands to run. The output from these commands will be appended to the prompt to Amazon Q.` + `Notes: • Hooks are executed in parallel • 'conversation_start' hooks run on the first user prompt and are attached once to the conversation history sent to Amazon Q • 'per_prompt' hooks run on each user prompt and are attached to the prompt, but are not stored in conversation history` | `q hooks` long help — parallel hooks and hook scoping rules. | — | `crates/chat-cli/src/constants.rs` (help_text::hooks_long_help) |
| help text | `Context rules determine which files are included in your Amazon Q session. They are derived from the current active agent… Context changes are NOT preserved between chat sessions. To make these changes permanent, edit the agent config file.` | `q context` long help. | — | `crates/chat-cli/src/constants.rs` (help_text::context_long_help (+ CONTEXT_DESCRIPTION)) |

## Documented setting descriptions (verbatim, from `crates/chat-cli/src/database/settings.rs`)

Each is printed by `q settings list --all`:

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| info | `telemetry.enabled` Enable/disable telemetry collection (boolean) | — | — | `crates/chat-cli/src/database/settings.rs` (enum Setting (telemetry.* keys)) |
| info | `telemetryClientId` Legacy client identifier for telemetry (string) | — | — | `crates/chat-cli/src/database/settings.rs` (enum Setting — OldClientId, rendered by impl AsRef<str>) |
| info | `codewhisperer.shareContentWithAWS`-style: `Share content with CodeWhisperer service (boolean)` | — | — | `crates/chat-cli/src/database/settings.rs` (enum Setting — the share-content key, rendered by impl AsRef<str>) |
| info | `chat.enableThinking` Enable thinking tool for complex reasoning (boolean) · `knowledge.enabled` Enable knowledge base functionality (boolean) + the knowledge pattern/file/chunk/index keys · `chat.skimCommandKey` Key binding for fuzzy search command (single character) · `chat.autocompletionKey` Key binding for autocompletion hint acceptance (single character) · `chat.enableTangentMode` Enable tangent mode feature (boolean) · `chat.tangentModeKey` · `chat.delegateModeKey` · `chat.introspectTangentMode` Auto-enter tangent mode for introspect questions (boolean) · `chat.greetingEnabled` Show greeting message on chat start (boolean) · `api.timeout` API request timeout in seconds (number) · `chat.editMode` Enable edit mode for chat interface (boolean) · `chat.enableNotifications` Enable desktop notifications (boolean) · `api.codeWhispererService` CodeWhisperer service endpoint URL (string) · `api.qService` Q service endpoint URL (string) · `mcp.initTimeout` MCP server initialization timeout (number) · `mcp.noInteractiveTimeout` Non-interactive MCP timeout (number) · `mcp.loadedBefore` Track previously loaded MCP servers (boolean) · `chat.enableContextUsageIndicator` Show context usage percentage in prompt (boolean) · `chat.defaultModel` Default AI model for conversations (string) · `chat.disableMarkdownRendering` · `chat.defaultAgent` Default agent configuration (string) · `chat.disableAutoCompaction` Disable automatic conversation summarization (boolean) · `chat.enableHistoryHints` · `chat.enableTodoList` · `chat.enableCheckpoint` · `chat.enableDelegate` Enable the delegate tool for subagent management (boolean) · `chat.uiMode` Specify UI variant to use (string) | The complete settings vocabulary, each with its type. | Use `q settings list --all` at runtime. | `crates/chat-cli/src/database/settings.rs` (enum Setting (the settings vocabulary)), key strings at 96-176 |

## Not established

- Amazon Q publishes no message catalogue beyond the CLI source: the IDE plugins and chat
  apps are closed, and the AWS docs for the CLI (docs.aws.amazon.com/amazonq) expose only a
  handful of pages from this host.
- No verbatim text is published for network/transport errors (DNS, TLS, proxy) — those arrive
  as SDK errors Q wraps in `Unknown`.
- No live run of `q` was performed from this host (no AWS Builder ID), so nothing above is an
  observed capture.