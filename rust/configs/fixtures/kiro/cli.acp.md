<!-- Vendored 2026-12-17 from https://kiro.dev/docs/cli/acp as the page's published Markdown twin (.md). sha256 of that Markdown: 14afd82c4ebe09da9ee07f32abb14f9c01e1f1d8bd07b6471a5e632e5dba97a3 -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Agent Client Protocol (ACP)

> Use Kiro in JetBrains IDEs, Zed, and other ACP-compatible editors by running Kiro CLI as an Agent Client Protocol agent

Kiro CLI implements the [Agent Client Protocol (ACP)](https://agentclientprotocol.com/get-started/introduction), an open standard that enables AI agents to work with any compatible editor. This means you can use Kiro's agentic capabilities in JetBrains IDEs, Zed, and other ACP-compatible editors.

**ℹ️ Info:** This page documents editor setup and the legacy CLI v2 ACP server. If you maintain an ACP client that is moving to CLI V3, follow [Migrate an ACP client to CLI V3](https://kiro.dev/docs/cli/v3/acp-migration.md).

## What is ACP?

ACP (Agent Client Protocol) standardizes how editors connect to AI agents, the same way the Language Server Protocol (LSP) standardized language server integration. Kiro CLI implements ACP so you can use it in a compatible editor without a custom integration for each agent. See [Agent Client Protocol](https://kiro.dev/docs/acp.md) for the client and harness architecture.

## Quick start

Run Kiro as an ACP agent:

```bash
kiro-cli acp
```

In Kiro CLI 3.6 or later, when `kiro-cli acp` runs on the V3 agent, it upgrades eligible V2 agent configurations before it starts. Set `chat.enableAutoAgentUpgrade` to `false` to skip automatic upgrades.

To use a specific agent configuration:

```bash
kiro-cli acp --agent my-agent
```

The agent communicates over stdin/stdout using JSON-RPC 2.0. Configure your editor to spawn this command, and you're ready to go.

### Choose the agent harness

Which harness `kiro-cli acp` starts when nothing names one, and the flags that keep a client on V2, are covered under [ACP clients](https://kiro.dev/docs/cli/agent-harness.md#acp-clients). In Kiro CLI 2.36 or later, set the harness once with the `acp.agentEngine` setting, or pass `--agent-engine` in your editor's command arguments; the flag overrides the setting. Valid values are `v1`, `v2`, and `v3`. The `chat.agentEngine` setting applies to `kiro-cli chat` and does not change `kiro-cli acp`.

```bash
kiro-cli settings acp.agentEngine v3
kiro-cli acp --agent-engine=v2
```

To confirm the saved value, run `kiro-cli settings acp.agentEngine`. In Kiro CLI 3.2.0 or later, `kiro-cli acp` ignores a saved value that is not `v1`, `v2`, or `v3` and, when the value came from your own settings, prints a warning on stderr that names the setting but not the value. For every `kiro-cli acp` flag, see [CLI commands](https://kiro.dev/docs/reference/cli-commands.md#kiro-cli-acp). For what changes when a client moves to the V3 harness, see [Migrate an ACP client to CLI V3](https://kiro.dev/docs/cli/v3/acp-migration.md).

### Choose workspace trust

In Kiro CLI 3.9.0 or later, an ACP client can tell Kiro whether to trust the workspace. Add `--workspace-trust=trusted` or `--workspace-trust=untrusted` to a `kiro-cli acp --agent-engine=v3` launch. Without the flag, the workspace is trusted. The flag works only with `--agent-engine=v3`.

```bash
kiro-cli acp --agent-engine=v3 --workspace-trust=untrusted
```

In an untrusted workspace, Kiro runs no Hooks, including your global ones, does not load the workspace's agents or MCP servers, and does not load Agent Plugins that contain hooks.

### Default agent and model on V3

The `--agent` and `--model` flags of `kiro-cli acp` are V2 only. In Kiro CLI 3.5.0 or later, a V3 session that the client creates with `session/new` starts with your [`chat.defaultAgent` and `chat.defaultModel`](https://kiro.dev/docs/reference/settings.md#chat-interface) settings instead. A mode or model the client chose on `session/new` (`_meta.kiro.modeId`, `_meta.kiro.modelId`) stays. `session/load` is not affected.

A default the session does not serve is skipped, and the session continues. stderr shows `warning: chat.defaultModel "<id>" is not available, so the session keeps its default model`, or a warning that the `chat.defaultAgent` was not found.

Kiro waits up to 10 seconds for the engine to confirm the `chat.defaultModel` change before it answers the client's `session/new`. If the engine does not answer in time, the session continues and stderr shows a different warning: `warning: could not confirm chat.defaultModel "<id>": the v3 engine did not answer within 10 seconds, so the session may still switch to it`. As the warning says, the session may still switch to that model after it starts.

```bash
kiro-cli settings chat.defaultAgent <name>
kiro-cli settings chat.defaultModel <id>
```

To confirm, start your editor's ACP client on V3 and create a session: the session's model config option reports the configured ID, or stderr shows one of the two warnings above. See [Create, discover, and load sessions](https://kiro.dev/docs/cli/v3/acp-migration.md#3-create-discover-and-load-sessions) for how a client sets the mode and model on `session/new`.

### Saved compaction and Tool Search settings on V3

In Kiro CLI 3.8.1 or later, V3 sessions started with `kiro-cli acp` use the compaction and Tool Search settings you save with `kiro-cli settings`, the same ones headless runs apply. Kiro adds them to the client's `initialize`, `session/new`, and `session/load` requests. A setting the client sends itself keeps the client's value. For the list of settings, see [Saved V3 settings](https://kiro.dev/docs/cli/headless.md#saved-v3-settings).

## Sign in from an ACP client

`kiro-cli acp` needs a signed-in Kiro account. In Kiro CLI 2.37 or later, if it starts while you are signed out, it answers the client's `initialize` request with one authentication method and returns an authentication-required error for every other request until you sign in.

- A client that declares terminal authentication in `initialize` is offered a terminal method named Log in to Kiro. Choosing it runs the Kiro sign-in in a terminal the client opens. Kiro accepts any of the three declaration forms: `clientCapabilities.auth.terminal: true`, the pre-standard `clientCapabilities._meta["terminal-auth"]: true`, or an ACP v2 `capabilities.auth.terminal` object.
- A client that declares none of these is offered a method that asks you to run `kiro-cli login` yourself.

After the sign-in finishes, reconnect from the client. The new `kiro-cli acp` process finds your credentials and starts the agent. To confirm, create a session: `session/new` succeeds instead of returning the authentication-required error.

## Editor setup

Kiro CLI can be used as an ACP agent in any editor that supports the protocol.

**ℹ️ Info:** Use the full path to `kiro-cli` in your editor configuration. IDEs often don't inherit your shell's PATH, so commands like `kiro-cli` may not be found. Run `which kiro-cli` to find the path on your system (commonly `~/.local/bin/kiro-cli` on Linux/macOS).

### JetBrains IDEs

JetBrains IDEs (IntelliJ IDEA, WebStorm, PyCharm, etc.) support ACP through AI Assistant. See the [JetBrains ACP documentation](https://www.jetbrains.com/help/ai-assistant/acp.html) for full details.

  [Video](https://kiro.dev/videos/acp-intellij.mp4)

To add Kiro as a custom agent:

1. Open the AI Chat tool window
2. Click the settings button and select **Add Custom Agent**
3. Add the following to `~/.jetbrains/acp.json`:

```json
{
  "agent_servers": {
    "Kiro Agent": {
      "command": "/full/path/to/kiro-cli",
      "args": ["acp"]
    }
  }
}
```

The agent will appear in the AI Chat mode selector.

### Zed

Zed supports ACP agents natively. See the [Zed external agents documentation](https://zed.dev/docs/ai/external-agents#custom-agents) for full details. Add the following to your Zed settings (`~/.config/zed/settings.json`):

  [Video](https://kiro.dev/videos/acp-zed.mp4)


```json
{
  "agent_servers": {
    "Kiro Agent": {
      "type": "custom",
      "command": "~/.local/bin/kiro-cli",
      "args": ["acp"],
      "env": {}
    }
  }
}
```

Select "Kiro Agent" from the agent picker in Zed's AI panel.

### Other editors

Any editor supporting ACP can integrate Kiro by spawning `kiro-cli acp` and communicating via JSON-RPC over stdio. See the [ACP specification](https://agentclientprotocol.com) for protocol details.

## Supported ACP methods

Kiro CLI implements the following ACP methods, giving you access to session management, model selection, and streaming responses when using Kiro through any ACP-compatible editor.

### Core protocol

| Method | Description |
|--------|-------------|
| `initialize` | Initialize the connection and exchange capabilities |
| `session/new` | Create a new chat session |
| `session/load` | Load an existing session by ID |
| `session/prompt` | Send a prompt to the agent |
| `session/cancel` | Cancel the current operation |
| `session/set_mode` | Switch agent mode (e.g., different agent configs) |
| `session/set_model` | Change the model for the session (CLI v2 only — CLI V3 uses `session/set_config_option`) |

### Agent capabilities

The Kiro ACP agent advertises these capabilities during initialization:

- `loadSession: true` - Supports loading existing sessions
- `promptCapabilities.image: true` - Supports image content in prompts

### Session updates

The agent sends these session update types via `session/notification`:

| Update Type | Description |
|-------------|-------------|
| `AgentMessageChunk` | Streaming text/content from the agent |
| `ToolCall` | Tool invocation with name, parameters, status |
| `ToolCallUpdate` | Progress updates for running tools |
| `TurnEnd` | Signals the agent turn has completed (CLI v2 only — CLI V3 settles turns from the `session/prompt` response) |

For CLI v2, a content-filtered final response ends with `stopReason: refusal` rather than `end_turn`. ACP clients can present it as a refusal instead of normal completion, without exposing internal details.

## Kiro extensions

Kiro extends the CLI v2 ACP server with custom methods (prefixed with `_kiro.dev/` per the ACP spec) to expose Kiro-specific features like [slash commands](https://kiro.dev/docs/reference/slash-commands.md), [MCP servers](https://kiro.dev/docs/mcp.md), and [context compaction](https://kiro.dev/docs/compaction.md). Clients that don't support these extensions can safely ignore them — they're optional enhancements on the v2 server.

**⚠️ Warning:** These extensions apply to the CLI v2 ACP server only. CLI V3 replaces them with negotiated extensions advertised through `agentCapabilities._meta.kiro.extensionMethods`. If you are migrating to CLI V3, see the [replacement table](https://kiro.dev/docs/cli/v3/acp-migration.md) in the migration guide.

### Slash commands

| Method | Type | Description |
|--------|------|-------------|
| `_kiro.dev/commands/execute` | Request | Execute a slash command (e.g., `/agent swap`, `/context add`) |
| `_kiro.dev/commands/options` | Request | Get autocomplete suggestions for a partial command |
| `_kiro.dev/commands/available` | Notification | Sent after session creation with the list of available commands |

### MCP server events

| Method | Type | Description |
|--------|------|-------------|
| `_kiro.dev/mcp/oauth_request` | Notification | Provides OAuth URL when an MCP server requires authentication |
| `_kiro.dev/mcp/server_initialized` | Notification | Indicates an MCP server has finished initializing and its tools are available |

### Session management

| Method | Type | Description |
|--------|------|-------------|
| `_kiro.dev/compaction/status` | Notification | Reports progress when compacting conversation context |
| `_kiro.dev/clear/status` | Notification | Reports status when clearing session history |
| `_session/terminate` | Notification | Terminates a subagent session |

## Example: Initialize connection

Here's how an ACP client initializes a connection with Kiro:

```json
// Client sends initialize request
{
  "jsonrpc": "2.0",
  "id": 0,
  "method": "initialize",
  "params": {
    "protocolVersion": 1,
    "clientCapabilities": {
      "fs": {
        "readTextFile": true,
        "writeTextFile": true
      },
      "terminal": true
    },
    "clientInfo": {
      "name": "my-editor",
      "version": "1.0.0"
    }
  }
}

// Kiro responds with capabilities
{
  "jsonrpc": "2.0",
  "id": 0,
  "result": {
    "protocolVersion": 1,
    "agentCapabilities": {
      "loadSession": true,
      "promptCapabilities": {
        "image": true
      }
    },
    "agentInfo": {
      "name": "kiro-cli",
      "version": "1.5.0"
    }
  }
}
```

After initialization, create a session and start prompting:

```json
// Create a new session
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "session/new",
  "params": {
    "cwd": "/home/user/my-project",
    "mcpServers": []
  }
}

// Send a prompt
{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "session/prompt",
  "params": {
    "sessionId": "sess_abc123",
    "content": [
      {
        "type": "text",
        "text": "Explain this codebase"
      }
    ]
  }
}
```

## Logging

ACP agent logs are written to the standard Kiro log location:

| Platform | Location |
|----------|----------|
| macOS | `$TMPDIR/kiro-log/kiro-chat.log` |
| Linux | `$XDG_RUNTIME_DIR/kiro-log/kiro-chat.log` |

Control log verbosity with environment variables:

```bash
KIRO_LOG_LEVEL=debug kiro-cli acp
KIRO_CHAT_LOG_FILE=/path/to/custom.log kiro-cli acp
```

## Related

- [Agent Client Protocol (ACP)](https://kiro.dev/docs/acp.md) — how ACP connects clients to the unified agent harness
- [Migrate an ACP client to CLI V3](https://kiro.dev/docs/cli/v3/acp-migration.md) — migrate from the CLI v2 ACP server
- [Interactive Chat](https://kiro.dev/docs/cli/chat.md) — uses ACP internally
- [MCP Integration](https://kiro.dev/docs/mcp.md) — MCP servers can be passed to ACP sessions
- [CLI commands reference](https://kiro.dev/docs/reference/cli-commands.md)
