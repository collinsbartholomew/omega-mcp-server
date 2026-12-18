<!-- Vendored 2026-12-17 from https://kiro.dev/docs/reference/slash-commands as the page's published Markdown twin (.md). sha256 of that Markdown: d8e9f8c5176014d3b4916447a4609d25b0d79b6a84313e2ad19a511c4cb46cb4 -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Slash commands

> Quick reference for in-chat slash commands in Kiro CLI

## Overview

Slash commands are special commands you can use within an interactive chat session to quickly perform actions without leaving the conversation. They start with a forward slash (`/`) and provide shortcuts for common tasks.

## Using slash commands

Slash commands are only available in interactive chat mode:

```bash
kiro chat
> /help
```

## Available commands

### `/help`

Switch to the Help Agent to ask questions about Kiro CLI features, or display classic help text.

```bash
# Switch to Help Agent
> /help

# Ask a question directly
> /help How do I configure MCP servers?

# Show classic help text
> /help --legacy

# Show help for a specific command
> /help --legacy /context
```

See [Help Agent](https://kiro.dev/docs/custom-agents/built-in.md) for more details.

### `/quit`

Exit the interactive chat session.
```bash
> /quit
```

Aliases: /exit, /q

### `/clear`

Clear the active conversation state without starting a new session.

```bash
> /clear
```

**⚠️ Clear or start a new session:** `/clear` erases the current session's conversation history and resets its context while keeping the same session. Use `/chat new` to preserve the current conversation and start a separate one. In V3, both commands keep the current model while it remains available. `/clear` keeps its effort level, while `/chat new` loads that model's saved effort level. If the current model is unavailable, see [Model availability notices](https://kiro.dev/docs/cli/terminal-ui.md#model-availability-notices) for selection rules and recovery.

### `/recap`

In a V3 session (Kiro CLI 3.6 or later), show a short recap of the conversation so far.

```bash
> /recap
```

Run `/settings` and open **Features** to turn on **Session recap**. In Kiro CLI 3.6 or later, Kiro generates an automatic recap after the terminal has lost focus for three minutes. See [In-session settings](https://kiro.dev/docs/cli/chat/settings.md#settings-features).

### `/context`

Manage context files and view context window usage. Context rules determine which files are included in your Kiro session and are derived from the current active agent.

```bash
# Display context rule configuration and matched files
> /context show

# Add context rules (filenames or glob patterns)
> /context add src/app.js
> /context add "*.py"
> /context add "src/**/*.js"

# Remove specified rules
> /context remove src/app.js

# Remove all rules
> /context clear
```

**Available subcommands:**
- `show` - Display the context rule configuration and matched files
- `add` - Add context rules (filenames or glob patterns)
- `remove` - Remove specified rules

**Notes:**
- You can add specific files or use glob patterns (e.g., `*.py`, `src/**/*.js`)
- Agent rules apply only to the current agent
- Context changes are NOT preserved between chat sessions. To make changes permanent, edit the agent config file.
- The files matched by these rules provide Kiro with additional information about your project or environment

See [Context Management](https://kiro.dev/docs/cli/chat/context.md) for detailed documentation.

### `/model`

Select an AI model for the current session and configure its reasoning settings. Use the interactive picker or specify a model name directly. In the picker, choose **Thinking** or **Effort** to see the options supported by the selected model.

In Kiro CLI 3.9.0 or later, press the left and right arrow keys to switch between search, sort, and edit in the picker. `/model edit` lists the shown and hidden models apart, and **Auto** and the active model always stay shown.

```bash
# Open interactive model picker
> /model

# Select a model directly by name
> /model claude-opus-4.8

# Tab completion for model names
> /model clau<Tab>

# Explicitly write the current model as the default
> /model set-current-as-default

# Show the current model's fallback (V1 and V2) or open the fallback picker (V3)
> /model fallback

# Set one fallback for the current model
> /model fallback <model-id>

# Clear the current model's fallback
> /model fallback clear

# Choose which models the picker shows
> /model edit
```

**Available subcommands:**
- `set-current-as-default` - Explicitly persist your current model selection as the default for all future sessions
- `fallback [<model-id> | clear]` - Show, set, or clear the current model's fallback. In V3, bare `/model fallback` opens the fallback picker for the current model
- `edit` - Choose which models the picker lists. Press Space or Enter to toggle a model, a provider, or all models. Hidden models remain available through `/model <model-id>`, `--model`, agent configuration, and fallback settings

**Features:**
- Tab completion shows available models from the API as you type
- Ghost text hints appear showing matching model names
- Fuzzy matching suggests similar models if exact name not found
- Case-insensitive matching against model names and IDs

**Reasoning settings:**
- **Thinking** controls whether a supported model uses extended reasoning
- **Effort** controls how much reasoning the model applies
- **Thinking** in `/settings output-details` (Kiro CLI 3.2.1 or later; **Show thinking** in `/settings display` before that) controls only whether reasoning blocks appear in the terminal

**Model fallback:**
- In a V3 session (Kiro CLI 3.2.1 or later), `/model fallback` opens the fallback picker for the current model. Choose a model, or **Use default** to clear your choice. Kiro saves the choice in your settings.
- In a V2 session, `/model fallback` is available from Kiro CLI 2.27.1.
- The **Fallback** row in the `/model` settings pane shows the saved choice.
- A model cannot fall back to itself.
- Subagents use the fallback settings for their own model. A subagent's switch does not change the parent session's model. Fallback support for V2 subagents requires Kiro CLI 2.32.0 or later.
- If you have not set a fallback, Kiro can use a vendor-recommended fallback for refusals only. Model unavailability then ends the turn with an error.
- An API-key session cannot set or clear a fallback. In a V3 session on Kiro CLI 3.10.3 or later, it uses the fallbacks the key owner set while signed in, and `/model fallback` shows them. In a V2 session, it does not read them.

See [Model fallback](https://kiro.dev/docs/models.md#model-fallback-notices) for what happens on an unavailable model or a refusal.

**Note:** Your `/model` selection applies to the current session only. To save the current model as the default for future sessions, run `/model set-current-as-default`. The saved default is stored in `~/.kiro/settings/cli.json`. See [Persistence](https://kiro.dev/docs/cli/chat/settings.md#persistence) for details. V3 terminal UI sessions also check whether saved and session models remain available. See [Model availability notices](https://kiro.dev/docs/cli/terminal-ui.md#model-availability-notices).

### `/agent`

Manage agents and switch between different agent configurations.

```bash
# List all available agents
> /agent list

# Create a new agent (AI-assisted by default)
> /agent create my-agent

# Create with description and MCP servers
> /agent create my-agent -D "Code reviewer" -m code-analysis

# Create using editor-based mode instead of AI generation
> /agent create my-agent --manual

# Create in a specific directory
> /agent create my-agent --directory workspace

# Generate is an alias for create
> /agent generate my-agent

# Edit the current agent
> /agent edit

# Edit a specific agent by name (interactive picker when no name given)
> /agent edit my-agent

# Edit an agent by file path
> /agent edit --path /absolute/path/to/my-agent.json

# Show agent config schema
> /agent schema

# Set default agent (interactive picker when no name given)
> /agent set-default my-agent

# Swap to a different agent at runtime
> /agent swap code-reviewer
```

**Available subcommands:**
- `list` - List all available agents with their descriptions
- `create` - Create a new agent using AI-assisted generation by default. Pass `--manual` for editor-based creation. Supports `-D` (description), `-m` (MCP server), `-d` (directory), and `-f` (template agent) flags.
- `edit` - Edit an existing agent configuration. Shows an interactive picker when no agent name is provided. Supports `--path` for direct file access.
- `generate` - Alias for `create`
- `schema` - Show agent config schema
- `set-default` - Define a default agent for new chat sessions. Shows an interactive picker when no agent name is provided.
- `swap` - Swap to a new agent at runtime (shows agent descriptions for selection)

**Notes:**
- Agent creation and editing are available in a local V3 session started with `kiro-cli --v3`. Cloud sessions don't support these operations.
- `/agent create` uses AI-assisted generation by default. Pass `--manual` to create the profile in your configured editor.
- `/agent edit` opens the selected profile in your configured editor.
- Agents can be stored globally in `~/.kiro/agents/` or per-workspace in `.kiro/agents/`
- The `--directory` flag accepts `workspace`, `global`, or a custom path
- Launch kiro-cli chat with a specific agent using `kiro-cli chat --agent agent_name`
- Built-in agents (`kiro_default`, `kiro_help`, `kiro_planner`) cannot be edited
- Type `/agent ` or `/agent swap ` and press Tab to autocomplete agent names. Ghost text hints appear inline as you type, matching the behavior in `/model`.
- Switching agents preserves your current `/model` selection unless the target agent's configuration specifies a model of its own — then it switches to that one.

When you edit an agent, changes are made in a **temporary file** first. If validation fails (for example, invalid JSON or missing required fields), you're prompted to continue editing or cancel. The original configuration file is never overwritten by a failed edit.

See [Custom Agents](https://kiro.dev/docs/custom-agents.md) for detailed documentation.

### `/upgrade-agent`

Migrate older agent configurations to the [current agent configuration format](https://kiro.dev/docs/custom-agents/configuration-reference.md).

```bash
# Scan agents and open the selection menu
> /upgrade-agent

# Review upgraded agents and conversion warnings
> /upgrade-agent diagnostics
```

**Available subcommands:**
- `run` - Scan agents and open the selection menu (default)
- `diagnostics` - Review upgraded agents and their conversion warnings

**Notes:**
- Scans `.kiro/agents/` in the workspace and `~/.kiro/agents/` globally. If those directories don't exist, Kiro checks `.amazonq/cli-agents/` in the workspace and `~/.aws/amazonq/cli-agents/` globally. When `KIRO_AGENT_CONFIG_DIR` is set, Kiro uses that directory for the global scan and skips the workspace scan.
- Original files are backed up to `.json.bak` before any changes
- A symlinked config is updated through its target without replacing the symlink
- Only agents that need upgrading appear in the selection menu

See [Upgrading agent configs](https://kiro.dev/docs/cli/v3/upgrade-agent.md) for detailed documentation.

### `/spawn`

Spawn a new agent session that runs a task in parallel with your current conversation.

```bash
# Spawn an agent with a task
> /spawn Analyze the test coverage in src/utils and suggest improvements

# Give the spawned session a name
> /spawn --name test-analysis Review all failing tests and categorize the failures
```

Spawned sessions run alongside your main conversation without blocking it. Monitor them in real time with `Ctrl+G` to open the crew monitor, which shows status for every spawned session.

Unlike [subagents](https://kiro.dev/docs/custom-agents/subagents.md), which are spawned by the main agent to delegate focused work within a task graph, `/spawn` is a user-driven command that starts a fresh long-running session you can return to later.

**Notes:**
- A task description is required — `/spawn` with no arguments fails.
- Use `--name` to label a session for easier identification in the crew monitor.

### `/chat`

Manage chat sessions, including saving, loading, and switching between sessions. Kiro CLI automatically saves all chat sessions on every conversation turn.

```bash
# Start a fresh conversation without restarting the CLI
> /chat new

# Start a fresh conversation with an initial prompt
> /chat new how do I set up a React project

# Open interactive session picker to resume a previous session
> /chat resume

# Save current V3 session to an archive
> /chat save /myproject/codereview.zip

# Overwrite an existing V3 archive
> /chat save -f /myproject/codereview.zip

# Load a V3 session archive
> /chat load /myproject/codereview.zip
```

**Available subcommands:**
- `new` - Start a fresh conversation without restarting the CLI. Optionally pass an initial prompt (e.g., `/chat new how do I set up a React project`). Use `/chat resume` to return to previous sessions. In V3, the new conversation keeps the current model while it remains available and uses that model's saved effort level. When the model list is available and the current model is unavailable, Kiro follows the [model availability rules](https://kiro.dev/docs/cli/terminal-ui.md#model-availability-notices).
- `resume` - Open interactive session picker to choose a session to resume
- `save` - Save the current session. V3 writes a zip archive; CLI 2.x writes JSON. In V3, pass `--force` or its short alias `-f` to overwrite an existing archive at that path. A `-f`-shaped token inside a quoted path (e.g. `"a -f b".zip`) is treated as part of the path, not parsed as the flag.
- `load` - Load a saved session. V3 reads zip archives; CLI 2.x accepts JSON files and can infer an omitted `.json` extension.
- `save-via-script` - Save session using a custom script (receives JSON via stdin)
- `load-via-script` - Load session using a custom script (outputs JSON to stdout)

In V3, resumed or loaded sessions keep their stored model when it is unavailable. Kiro reports that requests will fail and points you to `/model`.

**Notes:**
- Sessions are automatically saved on every conversation turn
- Sessions are stored per directory, so each project has its own set of sessions
- The session picker shows session name, last activity, and message preview
- Use keyboard shortcuts in the picker: `↑`/`↓` to navigate, `Enter` to select, `/` to filter

### `/fullscreen`

Toggle the current interactive session between inline and fullscreen mode.

```
> /fullscreen
```

Fullscreen gives the conversation a dedicated terminal screen with mouse, touchpad, and keyboard scrolling. Run `/fullscreen` again to return inline. The command works with V2 and V3 and is available in both TUI and Lite; it is not available in non-interactive sessions.

To start future interactive TUI sessions in fullscreen, open `/settings`, choose **Display** → **Full Screen**, and turn on **Start fullscreen**. See [Fullscreen mode](https://kiro.dev/docs/cli/fullscreen.md) for navigation, selection, and troubleshooting details.

### `/sessions`

Open the V3 session dashboard to browse, search, resume, and clean up local and cloud sessions.

```bash
# Open the dashboard
> /sessions

# Preview cleanup of empty local sessions
> /sessions clean

# Confirm permanent cleanup
> /sessions clean --yes

# Rename the current session
> /sessions rename <name>
```

`/sessions rename <name>` renames the current local session and, in Kiro CLI 3.5.0 or later, a cloud session too; earlier versions refused it in a cloud session as an unknown subcommand. The title is saved on this machine and, for a cloud session, sent to the session. On success Kiro prints `Session renamed to "<name>"`; when the cloud session does not confirm, it prints `Session renamed on this machine; the cloud session did not confirm the new title`. To confirm, run `kiro-cli chat --list-sessions`, which shows the new title. See [Current limitations](https://kiro.dev/docs/cloud-sessions.md#current-limitations) for what cloud sessions still cannot do.

The dashboard is available only in V3. To open it before starting a chat, run `kiro-cli chat --sessions`. See [Session management](https://kiro.dev/docs/cli/chat/session-management.md) for search coverage, cleanup safeguards, and engine-selection behavior.

### `/session-id`

Print the current chat session ID. Useful when you want to resume this exact session later with `kiro-cli chat --resume-id <ID>` or share the ID with support.

```bash
> /session-id
```

On exit, Kiro CLI also shows a resume hint with the ID so you can jump back into the same session from your next terminal.

#### Custom session storage

You can use custom scripts to control where chat sessions are saved to and loaded from. This allows you to store sessions in version control systems, cloud storage, databases, or any custom location.

**Save via script:**
```bash
> /chat save-via-script ./scripts/save-to-git.sh
```

Your script receives the chat session JSON via stdin. Example script to save to Git notes:

```bash
#!/bin/bash
set -ex
COMMIT=$(git rev-parse HEAD)
TEMP=$(mktemp)
cat > "$TEMP"
git notes --ref=kiro/notes add -F "$TEMP" "$COMMIT" --force
rm "$TEMP"
echo "Saved to commit ${COMMIT:0:8}" >&2
```

**Load via script:**
```bash
> /chat load-via-script ./scripts/load-from-git.sh
```

Your script should output the chat session JSON to stdout. Example script to load from Git notes:

```bash
#!/bin/bash
set -ex
COMMIT=$(git rev-parse HEAD)
git notes --ref=kiro/notes show "$COMMIT"
```

### `/save`

Save the current conversation to a file.

```bash
# Save <PATH>
> /chat save /myproject/codereview.json
```

### `/load`

Load a previously saved conversation.

```bash
# List available conversations
> /chat load /myproject/codereview.json
```

### `/editor`

Open your default editor to compose a longer prompt.

```bash
> /editor
```

Opens `$EDITOR` (defaults to vi if not set) to compose a multi-line message. Useful for crafting detailed prompts, pasting code snippets, or writing longer instructions. Save and exit the editor to send the message.

### `/reply`

Open your editor with the most recent assistant message quoted for reply.

```bash
> /reply
```

Opens `$EDITOR` with the AI's last response quoted, allowing you to reference and respond to specific parts of the message. Useful for providing feedback on specific sections or asking follow-up questions about particular details.

### `/checkpoint`

Manage workspace checkpoints to track and restore file changes.

```bash
# Initialize a new checkpoint
> /checkpoint init

# List all checkpoints
> /checkpoint list

# Restore to a checkpoint (interactive picker)
> /checkpoint restore

# Restore to specific checkpoint
> /checkpoint restore 2

# Restore with exact state match (removes newer files)
> /checkpoint restore 2 --hard

# View checkpoint details
> /checkpoint expand 1

# View differences between checkpoints
> /checkpoint diff 1 2

# Clean up checkpoint data
> /checkpoint clean
```

**Available subcommands:**
- `init` - Create a snapshot of current workspace state
- `list` - Show available checkpoints with timestamps and file stats
- `restore` - Restore workspace to a previous checkpoint state
- `expand` - Show detailed checkpoint information
- `diff` - View differences between checkpoints
- `clean` - Clean up checkpoint shadow repository

**How it works:**
- Creates a shadow bare git repository to track file changes
- Checkpoints created per conversation turn
- Sub-checkpoints for each tool use
- Conversation history reverts when restoring to a checkpoint
- Auto-enabled in git repositories (ephemeral mode)
- Can be manually initialized in non-git directories

**Restore modes:**
- **Default**: Reverts tracked changes and deletions, keeps files created after checkpoint
- **Hard mode** (`--hard`): Exactly matches checkpoint state, deletes files created after checkpoint

**Note:** This is an experimental feature. Enable with `kiro-cli settings chat.enableCheckpoint true`.

### `/plan`

Switch to the Plan agent for breaking down complex ideas into implementation plans.

```bash
# Switch to Plan agent
> /plan

# Switch with immediate prompt
> /plan Build a REST API for user management
```

The Plan agent specializes in breaking down complex ideas into actionable implementation plans. Use `Shift+Tab` to return to your previous agent.

### `/spec`

List specs, switch to spec mode, run spec tasks, or analyze requirements.

```bash
# List specs and switch to spec mode
> /spec

# Start a new spec
> /spec new my-feature

# Execute the spec's tasks
> /spec run my-feature

# Open a spec document
> /spec view my-feature requirements

# Analyze requirements for ambiguities and gaps
> /spec analyze_requirements my-feature
```

**Available subcommands:**

- `new <feature-name>` - Start a new spec and switch to spec mode
- `run <feature-name>` - Execute the spec's tasks
- `view <feature-name> [requirements|design|tasks]` - Open one of the spec's documents
- `analyze_requirements [feature-name]` - Analyze a spec's requirements for ambiguities, inconsistencies, and missing acceptance criteria. With no feature name, a searchable picker lists the specs that have a `requirements.md`

**Notes:**

- `/spec` is not available while a cloud session is active

See [Specs](https://kiro.dev/docs/specs.md) and [Analyze Requirements](https://kiro.dev/docs/specs/analyze-requirements.md) for detailed documentation.

### `/guide`

Switch to the Guide agent for documentation-grounded help and onboarding.

```bash
# Switch to Guide agent
> /guide
```

The Guide agent answers questions about Kiro CLI features, commands, tools, and settings using indexed documentation. It can also create configuration files in your `.kiro/` directory (agents, prompts, steering files).

Use `Shift+Tab` or `/agent swap` to return to your previous agent.

**ℹ️ Info:** The `/guide` command is only available in the terminal UI. In the classic interface, use `/help` for the same interactive agent experience.

See [Guide agent](https://kiro.dev/docs/custom-agents/built-in.md) for detailed documentation.

### `/knowledge`

Manage your knowledge base for semantic search across files and directories.

```bash
# Show all knowledge base entries
> /knowledge show

# Add a file or directory
> /knowledge add --name my-docs --path ./docs

# Add with include/exclude patterns
> /knowledge add --name src --path ./src --include "*.ts" --exclude "*.test.ts"

# Add with indexing type
> /knowledge add --name api --path ./api --index-type Best

# Search the knowledge base
> /knowledge search "authentication flow"

# Remove an entry
> /knowledge remove ./docs

# Update (re-index) an entry
> /knowledge update ./docs

# Re-index every knowledge base at once
> /knowledge update

# Clear entire knowledge base
> /knowledge clear

# Cancel background indexing operation
> /knowledge cancel
```

**Available subcommands:**
- `show` - List all knowledge base entries with status
- `add` - Add files or directories to knowledge base
- `search` - Semantically search indexed content
- `remove` (alias: `rm`) - Remove entry by path
- `update` - Re-index an existing entry. Run with no arguments to re-index every knowledge base at once.
- `clear` - Clear entire knowledge base (requires confirmation)
- `cancel` - Cancel background indexing operation

**Add options:**
- `--name, -n` - Entry name (required)
- `--path, -p` - File or directory path (required)
- `--include` - Include patterns (can specify multiple)
- `--exclude` - Exclude patterns (can specify multiple)
- `--index-type` - Fast or Best (default from settings)

**Note:** V3 enables knowledge by default. Set `chat.enableKnowledge false` to turn it off. In V1 and V2, knowledge is experimental; enable it with `kiro-cli settings chat.enableKnowledge true`.

See [Knowledge Management](https://kiro.dev/docs/cli/experimental/knowledge-management.md) for detailed documentation.

### `/compact`

Summarize the conversation to free up context space.

```bash
> /compact
```

Condenses the conversation history while preserving key information, useful when approaching context limits. The AI creates a summary of the conversation so far and replaces the message history with this summary, freeing up tokens in your context window.

### `/paste`

Paste an image from your clipboard into the conversation.

```bash
> /paste
```

Adds an image from your system clipboard to the conversation, allowing the AI to analyze screenshots, diagrams, error messages, or any visual content. Supports common image formats (PNG, JPEG, etc.).

### `/tools`

View tools and permissions. By default, Kiro will ask for your permission to use certain tools. You can control which tools you trust so that no confirmation is required.

```bash
# View all tools, estimated token counts, and permissions
> /tools

# Show the input schema for all available tools
> /tools schema

# Trust a specific tool for the session
> /tools trust write

# Revert a tool to per-request confirmation
> /tools untrust write

# Trust all tools (equivalent to deprecated /acceptall)
> /tools trust-all

# Reset all tools to default permission levels
> /tools reset
```

**Available subcommands:**
- `schema` - Show the input schema for all available tools
- `trust` - Trust a specific tool or tools for the session
- `untrust` - Revert a tool or tools to per-request confirmation
- `trust-all` - Trust all tools (equivalent to deprecated /acceptall)
- `reset` - Reset all runtime permissions to defaults, including shell trust patterns, filesystem path permissions, and denied tools

**Output columns:**
- `~Tokens` - Estimated token count for each tool's schema (values 1000+ shown as `k`)
- `Permission` - Current permission status (Trusted, Ask, or Allowed)
- `Total` - Combined token count per origin (Native tools, each MCP server)

**Note:** For permanent tool configuration, see [Agent Configuration Reference](https://kiro.dev/docs/custom-agents/configuration-reference.md#tools-field).

### `/permissions`

Choose how Kiro handles actions your permission rules do not settle in the current workspace. In Kiro CLI 2.36 or later, an interactive V3 session offers the **Policies** page, where you choose between **ask for approval** and **approve for me**.

```bash
# Open the permissions menu
> /permissions

# Open the Policies page
> /permissions policies

# Ask before every action your rules do not cover
> /permissions policies ask-for-approval

# Let Kiro approve routine actions, block risky ones, and ask when unsure
> /permissions policies approve-for-me
```

**Available subcommands:**
- `policies` - Open the **Policies** page; the current choice is marked `[active]`
- `policies ask-for-approval` - Remove the `approve-for-me` preset from the workspace permissions file, so Kiro asks about every action your rules do not cover
- `policies approve-for-me` - Add the `approve-for-me` policy preset to the workspace permissions file (`~/.kiro/workspace-roots/<hash>/permissions.yaml`), so the choice stays with that repository

**Notes:**
- **approve for me** can be chosen only in sessions where Approve for me is available; otherwise the **Policies** page says so and Kiro keeps asking
- Every deny, ask, and allow rule you have decides first; Approve for me handles only what no rule settles
- `/permissions` is not available in cloud sessions

See [Approve for me](https://kiro.dev/docs/permissions.md#approve-for-me) for what the mode can do on your behalf, what it still asks about, and how to verify it.

### `/prompts`

View and manage reusable prompts. In V3, workspace, global, and MCP prompts are also advertised as direct slash commands with argument hints; invoking one resolves its template or MCP content before the expanded text reaches the model.

```bash
# List available prompts from a tool or show all available prompts
> /prompts list

# Show detailed information about a specific prompt
> /prompts details code-review

# Get a specific prompt by name
> /prompts get code-review [arg]

# Direct V3 invocation with completion hints
> /code-review [arg]

# Create a new local prompt
> /prompts create my-prompt

# Edit an existing local prompt
> /prompts edit my-prompt

# Remove an existing local prompt
> /prompts remove my-prompt
```

**Available subcommands:**
- `list` - List available prompts from a tool or show all available prompts
- `details` - Show detailed information about a specific prompt
- `get` - Get a specific prompt by name
- `create` - Create a new local prompt
- `edit` - Edit an existing local prompt
- `remove` - Remove an existing local prompt

**Quick tip:** In V3, type `/` to discover saved and MCP prompts, then invoke one as `/<prompt-name> [arguments]`. Other CLI harnesses continue to support `@<prompt-name> [arguments]`.

See [Manage Prompts](https://kiro.dev/docs/cli/chat/manage-prompts.md) for detailed documentation.

### `/hooks`

View context hooks.

```bash
> /hooks
```

Display active context hooks for the current session.

### `/usage`

Show billing and credits information.

```bash
> /usage
```

View your current usage statistics and remaining credits. In Kiro CLI 3.1.0 or later, `/usage` also shows the credits the current session has used so far. In non-interactive runs, `/usage` prints the full usage breakdown instead of a one-line summary.

### `/mcp`

View MCP servers and registry status.

```bash
> /mcp
```

Display Model Context Protocol servers currently active, their available tools, and registry status for managed servers.

In the MCP panel, pressing `Enter` starts OAuth authentication for the selected server only when it is enabled, configured, and has a pending OAuth URL.

**OAuth client secrets**

In Kiro CLI 3.10.1 or later, a local V3 session stores the OAuth client secret for a server whose authorization server requires one. A server waiting for its secret reads `Needs the OAuth client secret`, names the authorization server the secret is `sent to`, and adds `Enter to add it` while selected. A server whose stored secret was refused reads `Stored client secret refused` and adds `Enter to replace it`. Press `^T` on the row of a server that signs in with OAuth to add, replace, or remove its secret. See [Enter a client secret in the CLI](https://kiro.dev/docs/mcp/configuration.md#enter-a-client-secret-in-the-cli).

**Organization sign-in**

In Kiro CLI 3.5.0 or later, when an [organization sign-in](https://kiro.dev/docs/mcp/configuration.md#organization-sign-in) is set up with `kiro-cli mcp idp setup`, a V3 session lists an `org sign-in` row first in the panel. It shows the provider's name and, once signed in, your account in parentheses; otherwise `not signed in`, `session expired`, or `signing in`. While the row is selected and signed out or expired, it adds `Enter to sign in`. An invalid `identityProvider` block shows its error on this row.

| Key | On the `org sign-in` row |
|-----|--------------------------|
| `Enter` | Sign in. Kiro shows the sign-in URL and copies it to your clipboard |
| `^R` | Sign out; while a sign-in is in progress, cancel it. Signing out makes every server that used it reconnect and ask again |

Servers with `oauth.mode` `enterprise` or `auto` show how they use it. The status text starts with the fixed part; the additions in the second column appear only when Kiro has them.

| Server status | Meaning and additions |
|---------------|-----------------------|
| `via <provider>` after the tool count, for example `3 tools · via idp.example.com` | Connected through the organization sign-in |
| `Needs organization sign-in` | Waiting for you to sign in. Adds ` (<provider>)` when the provider's name is known |
| `Organization sign-in expired` | Sign in again. Adds ` (<provider>)` when the provider's name is known |
| `Not granted by your organization` | Your organization has not granted this server. Adds `: <reason>` when the organization gave one, and `Enter to check again` while the row is selected. `Enter` checks access again without opening a browser; Kiro does not re-check on its own, so press `Enter` after an administrator grants access |
| `Needs an organization sign-in · set one up with kiro-cli mcp idp setup` | The server is in `enterprise` mode but no `identityProvider` is configured |
| `Does not accept organization sign-in` | The server does not support it |
| `Organization sign-in failed` | The sign-in did not complete. Adds `: <reason>` when there is one |

While servers wait on the sign-in, a prompt above the input offers `Ctrl+y` to sign in, and a tool call that finds the sign-in expired shows the sign-in URL in the conversation. Setup alone connects nothing: servers in `enterprise` or `auto` mode stay disconnected until you sign in here.

After completing [organization sign-in setup](https://kiro.dev/docs/mcp/configuration.md#organization-sign-in), start `kiro-cli --v3` and type `/mcp`. Confirm the first row reads `org sign-in`; before sign-in, its status is `not signed in`.

When your organization has a registry configured, `/mcp add` and `/mcp remove` persist changes to your agent's configuration file, so additions and removals survive restarts.

**MCP disabled by your administrator**

If your organization's administrator has disabled MCP in the Kiro console, `/mcp` shows one of two messages:

- **`MCP has been disabled by your administrator`** — MCP is turned off for your organization. All servers (user-configured, legacy, registry, and session-injected) are suppressed and no MCP tools are available to the agent.
- **`Failed to retrieve MCP settings — MCP disabled`** — the Kiro client couldn't reach the governance API. MCP fails closed for security. This is usually transient; retry, check connectivity, or contact your administrator if it persists.

MCP governance applies to IAM Identity Center and API key users. Builder ID and social auth users are not affected.

See [MCP governance](https://kiro.dev/docs/enterprise/governance/mcp.md) for the administrator setup.

**Related commands:**
- `/mcp auth` — Force re-authentication for a remote server
- `/mcp cancel-auth` — Cancel a stuck authentication flow
- `/mcp logout` — Remove stored credentials for a server
- `kiro-cli mcp idp` — Set up, show, or remove the organization sign-in from the shell; see [CLI commands](https://kiro.dev/docs/reference/cli-commands.md#kiro-cli-mcp-idp)

### `/mcp auth`

Force re-authentication for a remote MCP server whose OAuth token has expired or become invalid.

```bash
# Re-authenticate with a specific server
> /mcp auth my-server
```

Use this when a remote MCP server stops responding due to an expired or revoked token. Kiro opens a browser-based OAuth flow to obtain a fresh token without requiring you to restart your session.

You can also press `^A` in the MCP panel status view to trigger the same action.

### `/mcp cancel-auth`

Abort a pending OAuth authentication flow that is stuck waiting for browser confirmation.

```bash
# Cancel a stuck auth flow
> /mcp cancel-auth my-server
```

If you triggered an OAuth flow (either automatically or via `/mcp auth`) and the server stays in a "waiting for authentication" state — for example, because the browser tab was closed or a popup was blocked — this command cancels the pending request so you can retry authentication or continue without that server.

You can also press `^X` in the MCP panel status view to abort.

### `/mcp logout`

Remove stored OAuth credentials for a remote MCP server.

```bash
# Remove credentials for a specific server
> /mcp logout my-server
```

This clears the locally cached token for the specified server. The next time the server requires authentication, a fresh OAuth flow is triggered. Use this when you need to switch accounts or fully revoke access.

You can also press `^R` in the MCP panel status view to remove credentials.

### `/config`

Review the agents, MCP servers, Powers, Steering, Skills, and Hooks configured for the current V3 session.

```bash
# Open the configuration summary
> /config

# Open a category directly
> /config skills
```

Available in local and cloud V3 sessions. When source information is available, the panel identifies configuration as local or cloud. See [Configuration scopes](https://kiro.dev/docs/configuration.md) for source-label behavior and category details.

### `/powers`

List, install, or uninstall Powers.

```bash
# List installed Powers
> /powers

# Install by catalog name or local path
> /powers install <name|path>

# Uninstall by name
> /powers uninstall <name>
```

The install and uninstall subcommands are available in local V3 sessions. See [Install powers](https://kiro.dev/docs/powers/installation.md) for interactive and no-chat instructions.

Type `/` at the prompt to find installed Powers alongside built-in commands.

Available in a local V3 session started with `kiro-cli --v3`.

### `/theme`

Override theme colors for prompt and response text.

```bash
> /theme
```

Customize the colors used for your prompt input and agent response text. Falls back to ANSI colors when terminal color detection has low confidence.

### `/title`

Set, clear, or show the terminal window title for the current session. This helps you keep track of which session is running in which terminal window. The title displays as `kiro: <text>`.

```bash
# Show the current title
> /title

# Set a sticky custom title
> /title weekly standup notes

# Clear the custom title
> /title --clear
```

A title you set manually is sticky — it persists through session updates until you clear it with `--clear`.

Requires the terminal title feature to be enabled. Turn it on from `/settings display` → **Terminal title**, or run `kiro-cli settings chat.terminalTitle true`; when it's off, `/title` tells you how to enable it. When you have not set a title, the terminal shows the session's title, or the workspace folder name when the session has none. In Kiro CLI 2.33 or later, a V3 session shows its session title; before 2.33, a V3 session fell back to the workspace folder name.

**ℹ️ Info:** Titles are truncated to 60 characters. Some terminals ignore the OSC 0 escape sequence used to set the title, and under tmux you need `set-titles on` for the outer terminal to update. The title resets on exit, with exact behavior varying by terminal.

See [In-session settings](https://kiro.dev/docs/cli/chat/settings.md) for the `/settings display` toggle.

### `/copy`

Copy an assistant response, or the last few messages, to your clipboard.

```bash
# Copy the latest response
> /copy

# Copy the Nth-latest response (Kiro CLI 3.3.0 or later)
> /copy 2

# Copy the latest N messages, prompts and replies alike (Kiro CLI 3.3.0 or later)
> /copy last 3
```

`/copy` copies the full content of the most recent assistant response, including all segments across tool calls. It uses a system clipboard tool first. On macOS and Linux, it falls back to OSC 52 clipboard escape sequences, which work over SSH and through terminal multiplexers (tmux, Zellij); that fallback skips text over 100,000 bytes to avoid silent truncation on terminals with size limits.

In Kiro CLI 3.3.0 or later, `/copy N` copies the Nth-latest response, so `/copy 2` copies the one before the latest; `/copy` and `/copy 1` are the same. `/copy last N` copies the latest N messages, oldest first, whether they are your prompts or Kiro's replies. Each prompt is labeled `**You:**` and each reply `**Kiro:**`. A reply split around tool calls counts as one message, and a mid-turn steer counts as its own message. `N` is a positive whole number; when it is larger than the number of responses or messages in the conversation, Kiro tells you how many there are. For the whole conversation, use `/transcript`.

### `/diagram`

Open the newest Mermaid diagram that was too wide for your terminal on its own screen (Kiro CLI 3.2.0 or later).

```bash
> /diagram
```

The diagram draws at full width. Use the arrow keys or the mouse wheel to move around it, press `Tab` to step to older diagrams, and press `Esc` or `q` to return to the chat. `Ctrl+]` does the same; change it with the `chat.keybindings.viewDiagram` setting. A notice says when the latest reply holds no such diagram.

See [Mermaid diagrams](https://kiro.dev/docs/cli/terminal-ui.md#mermaid-diagrams) for what Kiro draws inline.

### `/transcript`

Open the conversation transcript in your pager, or save it to a file.

```bash
# Open the transcript in your pager
> /transcript

# Render the transcript as plaintext or JSON
> /transcript --plain
> /transcript --json

# Export the conversation to a file (markdown by default)
> /transcript save conversation.md

# Export as plaintext or JSON
> /transcript save conversation.txt --plain
> /transcript save conversation.json --json
```

Opens the full conversation history in `$PAGER` (defaults to `less`, or `notepad` on Windows). Press `q` to exit and return to the chat. Also available via `Ctrl+T`.

**Available subcommands:**
- `save` - Export the conversation to a file as markdown (default), plaintext, or JSON

**Format flags:**
- `--plain` - Render the transcript as plaintext instead of formatted markdown
- `--json` - Render the transcript as JSON

The `--plain` and `--json` flags switch the rendered transcript format inline, so you can read the conversation the way you want without leaving the pager. Combine them with `save` to control the exported format — `save` writes markdown by default, and the flag (not the file extension) determines the format.

### `/code`
Manage code intelligence configuration and get feedback.

```bash
# Initialize LSP-powered code intelligence in the current directory
> /code init

# Force reinitialization in the current directory - restarts LSP servers
> /code init -f

# Get a complete overview of the workspace
> /code overview

# Get overview with cleaner output
> /code overview --silent

# Get workspace status and LSP server statuses
> /code status

# View LSP logs for troubleshooting
> /code logs # Show last 20 ERROR logs

> /code logs -l INFO            # Show INFO level and above

> /code logs -n 50              # Show last 50 entries

> /code logs -l DEBUG -n 100    # Show last 100 DEBUG+ logs

> /code logs -p ./lsp-logs.json # Export logs to JSON file

```

**Available subcommands:**
- `init` - Initialize LSP servers for enhanced code intelligence
- `overview` - Get a complete overview of the workspace structure
- `status` - Show the detailed status of the LSP servers and workspace status
- `logs` - View logs

### `/experiment`

Toggle experimental features.

```bash
> /experiment
```

Enable or disable experimental CLI features.

### `/tangent`

Manage side conversations in V3, or toggle the earlier experimental tangent mode.

```bash
# V3: branch or return to the parent
> /tangent

# V3: merge findings into the parent
> /tangent merge

# V3: merge findings into the root or an existing named session
> /tangent merge root
> /tangent merge ddb
```

In V3, `/tangent merge [dest]` sends a short findings summary to the parent by default, the conversation root with `root`, or an existing named session. The source tangent remains available. See [Tangent](https://kiro.dev/docs/cli/chat/tangent.md) for naming, navigation, reopening behavior, and errors.

In the earlier experimental tangent mode, `/tangent` or `Ctrl+T` toggles one checkpoint. See [Tangent mode](https://kiro.dev/docs/cli/experimental/tangent-mode.md).

### `/todos`

View, manage, and resume to-do lists.

```bash
# View todo
> /todo

# Add todo
> /todo add "Fix authentication bug"

# Complete todo
> /todo complete 1
```

### `/issue`

Create a new GitHub issue or make a feature request.

```bash
> /issue
```

Opens a workflow to submit issues or feature requests to the Kiro team.

### `/logdump`

Create a zip file with logs for support investigation and troubleshooting.

```bash
# Create log archive with chat logs
> /logdump

# Include MCP server logs
> /logdump --mcp
```

**Available options:**
- `--mcp` - Include MCP server logs in addition to chat logs

**Output:**

Creates a timestamped zip file in the current directory with the format `q-logs-YYYY-MM-DDTHH-MM-SSZ.zip`.

**What's included:**
- `logs/kiro-chat.log` - Main chat logs (always included)
- `logs/mcp.log` - MCP server logs (only with `--mcp` flag)

**When to use:**
- Reporting bugs or unexpected errors
- Sharing diagnostic information with AWS support
- Investigating agent or MCP server issues
- Troubleshooting tool execution problems

**Example output:**
```
Collecting logs...
✓ Successfully created q-logs-2025-01-22T14-30-52Z.zip with 1 log file
```

**Note:** Review the log contents before sharing publicly, as logs may contain file paths and conversation history from your session.

**Related:** See also [kiro-cli diagnostic](https://kiro.dev/docs/reference/cli-commands.md#kiro-cli-diagnostic) for system diagnostics and `/code logs` for LSP server logs.

### `/settings`

Configure theme, keybindings, terminal input, display preferences, account-available features, and prompt history scope through an interactive menu.

```bash
# Open the settings menu
> /settings

# Customize theme colors
> /settings theme

# View keyboard shortcuts
> /settings keybindings

# Configure multi-line input for your terminal
> /settings terminal

# Toggle animations, ASCII art, icons, status-line segments, and V3 Output style
> /settings display

# Choose how much detail tool calls show (Kiro CLI 3.2.1 or later)
> /settings output-details

# Toggle account-available features
> /settings features

# Choose per-session or global prompt history
> /settings history
```

**Available subcommands:**
- `theme` — Customize prompt and response colors with a live preview
- `keybindings` — View configurable keyboard shortcuts (read-only reference)
- `terminal` — Enable `Shift+Enter` / `Option+Enter` for multi-line input. Auto-configures supported terminal apps (VS Code, Alacritty, Zed, Apple Terminal, and others) or shows manual workarounds for unsupported terminals
- `display`: Toggle animations, ASCII art, icon rendering, status-line segments for date, time, current usage percentage, and remaining credits, and the V3 **Output style** row. Before Kiro CLI 3.2.1, the thinking display (`Show thinking`) is here too. In the full terminal UI, **Screen reader** sets screen reader support to `auto`, `on`, or `off`. Status-line segments are hidden by default; changes apply immediately and persist across sessions.
- `output-details` (Kiro CLI 3.2.1 or later): Choose how much detail tool calls show. Pick the `collapsed`, `lean`, `default`, or `full` density preset, or set tool arguments, reasoning, subagent detail, the thinking display, output filters, and truncation one by one. `/settings verbosity` opens the same menu. See [Output details](https://kiro.dev/docs/cli/chat/settings.md#settings-output-details).
- `features` — Enable account-available features. Enabling declarative workflows writes `chat.enableWorkflows`; restart Kiro CLI to apply the change.
- `history` — Switch prompt history between `session` (default) and `global` modes

**Notes:**
- The `terminal` subcommand creates a `.bak` backup before modifying any terminal configuration files.
- tmux users need `set -s extended-keys on` in their `tmux.conf` for `Shift+Enter` to work.
- Animation, ASCII art, and icon changes apply immediately. Status-line changes apply immediately and persist across sessions. The `history` mode, and before Kiro CLI 3.2.1 the `Show thinking` toggle, apply to your next session.

See [In-session settings](https://kiro.dev/docs/cli/chat/settings.md) for the full subcommand reference.

### `/autonomous`

Manage local autonomous mode in a local V3 session. Run the command without an argument to choose **on** or **off**. Turning it on lets Kiro work through a task without asking you to approve each shell command. Kiro switches to the Default agent and activates the local command sandbox first. Autonomous mode does not start when sandbox protection cannot be confirmed. Turning it off ends autonomous mode and leaves the sandbox on. Workflows do not run in autonomous mode; in Kiro CLI 3.2.0 or later, Kiro tells you so when you ask for one.

```bash
# Open the on/off picker
> /autonomous

# Change the mode directly
> /autonomous on
> /autonomous off
```

See [Local command sandbox](https://kiro.dev/docs/sandbox.md#use-local-autonomous-mode/cli) for its protection rules and recovery behavior.

### `/sandbox`

Manage the [local command sandbox](https://kiro.dev/docs/sandbox.md#cli) in Kiro CLI 2.31 and later local V3 sessions. The command is not available in cloud sessions.

```bash
# Open sandbox settings
> /sandbox

# Choose the network mode
> /sandbox network

# Enable or disable the sandbox in your global config
> /sandbox on
> /sandbox off

# Enable the sandbox in this project's config
> /sandbox project on

# Write enabled:false to this project's config (an active global policy stays enabled)
> /sandbox project off

# Windows only: run the one-time administrator setup
> /sandbox setup
```

Changes save to `sandbox.json` and apply to the running session. See [Local command sandbox](https://kiro.dev/docs/sandbox.md#cli) for configuration, network modes, and recovery.

### `/effort`

`/model` is the primary reasoning interface. In V2 and V3, bare `/effort` opens the `/model` picker focused on the Effort setting. `/effort <level>` remains supported in both.

```bash
# Open effort controls
> /effort

# Set a level directly
> /effort high
```

The available levels are `low`, `medium`, `high`, `xhigh`, and `max`, depending on the active model. `/effort <level>` changes the current session only; run `/effort set-current-as-default` to save that level for the current model, or choose the level in `/model`, which saves it automatically. Use `--effort` when starting Kiro CLI to set the level before the first prompt; in V3, the flag applies only to that starting session and isn't saved as a default.

See [Reasoning effort](https://kiro.dev/docs/models/effort.md) for supported models, persistent per-model defaults, and configuration examples.

### `/workflow`

Open workflow history or start and manage declarative workflow runs. Workflows must be available for your account and enabled under `/settings features`; restart Kiro CLI after changing the setting.

```bash
# Open Workflow history and select a run
> /workflow

# Start a recipe through the picker
> /workflow run

# Start a named recipe with inputs
> /workflow run investigate --brief "Trace timeout configuration" --report_path /path/to/report.md

# Inspect or control a known run
> /workflow status <workflowId>
> /workflow pause <workflowId>
> /workflow resume <workflowId>
> /workflow cancel <workflowId>
> /workflow retry <workflowId> [nodeId]
```

**Subcommands:**

| Subcommand | Purpose |
|---|---|
| `run [recipe] [inputs]` | Select or start a bundled, synchronized, user, or project recipe |
| `new <description>` | Create a reusable workflow recipe from a goal description |
| `list` | List known workflow runs |
| `status <workflowId>` | Print a known run's current status |
| `pause <workflowId>` | Request a cooperative pause at the next node boundary |
| `resume <workflowId>` | Continue a paused run. In Kiro CLI 3.2.0 or later, a loop paused at its iteration cap shows a notice instead, pointing to the monitor's choice to run one more iteration or mark the loop complete |
| `cancel <workflowId>` | Stop a run immediately; file changes remain |
| `retry <workflowId> [nodeId]` | Retry failed or aborted work |

Recipe inputs accept `--key=value`, `--key value`, or the interactive form. Retry is not available for completed runs; start the recipe again to create a new run.

Inside the workflow monitor, use `p` to pause, state-dependent `r` to resume or retry, `s` to respond to the selected paused step, and `Ctrl+X` to stop. See [Run and manage workflows](https://kiro.dev/docs/workflows/manage.md) for status, recovery, and cancellation behavior.

### `/goal`

Start a goal-driven iterative loop where the agent works autonomously toward an objective and verifies completion before stopping.

```bash
# Set a goal (default: 5 iterations)
> /goal refactor the auth module to use JWT tokens and ensure all tests pass

# Allow more iterations for complex tasks
> /goal --max 10 migrate the entire test suite from Jest to Vitest

# Cancel an active goal
> /goal clear
```

Unlike a regular prompt, `/goal` keeps the agent running through multiple cycles of implementation and self-check until the acceptance criteria in your goal statement are met. Be explicit about what "done" looks like — "all tests pass" or "no TypeScript errors" gives the agent a concrete verification target.

**Available subcommands:**
- `clear` — Cancel the active goal loop and return to standard interactive mode

**Options:**
- `--max <number>` — Maximum number of iterations (default: 5)

**Notes:**
- The agent runs up to 5 iterations by default. Use `--max` to increase for complex tasks.
- You can interrupt the agent at any point during a goal to give additional instructions.
- File changes made during the loop remain on disk even after clearing.
- Use [queue steering](https://kiro.dev/docs/cli/chat/queue-steering.md) (Ctrl+S) to nudge the agent mid-loop without cancelling.

See [Goal](https://kiro.dev/docs/cli/chat/goal.md) for detailed documentation.

### `/rewind`

Fork the conversation at an earlier turn to explore a different path.

```bash
# Open interactive turn picker
> /rewind

# Jump to a specific turn by index
> /rewind 4
```

Creates a new session starting from the selected turn. The original session is preserved and you can switch back with `/chat load` or `/chat resume`.

The interactive picker shows prompt previews, tool call details, and context usage percentage at each turn, listed newest-first.

**Notes:**
- The new session is a fork, not a destructive rewrite. Your original conversation remains intact.
- Useful for backtracking when a conversation went in the wrong direction, or for exploring alternative approaches from the same starting point.

See [Rewind](https://kiro.dev/docs/checkpoints.md) for detailed documentation.

### `/review`

Ask Kiro to review the changes on your branch before you open a pull request. Kiro reviewer is in preview, needs Kiro CLI 3.8.1 or later, and is for paid Kiro plans only. Some users may not have access yet. Turn on the **Kiro reviewer (Preview)** setting under Features in `/settings` (named **Kiro Review (Preview)** before Kiro CLI 3.9.0), restart Kiro CLI, then run `/review` in a git repository. To have Kiro also review before it opens a pull request, or fix findings until the review is clean, set the [Kiro reviewer mode](https://kiro.dev/docs/cli/chat/settings.md#settings-features).

`/review` first shows what Kiro will send: the repository, your branch compared with its base branch, and the files included. Press `S` to send it for review. Kiro then lists its findings, each with its severity and the lines it applies to.

```bash
# Review your changes, or reopen your last review
> /review

# Start a new review against a base branch
> /review new main
```

**Available subcommands:**
- `new [base branch]` — Start a new review instead of reopening the last one

**Notes:**
- `/review` runs in local sessions with the default agent. It is not available in cloud sessions, plan mode, or custom agents.

See [Introducing Kiro reviewer (Preview) in Kiro CLI](https://kiro.dev/changelog/cli/introducing-kiro-reviewer-preview-cli/) for limits, availability, and how to work through findings.

### `/changelog`

View recent release notes inline in the CLI.

```bash
> /changelog
```

Displays the latest Kiro CLI release notes directly in your terminal, so you can see what changed without leaving your session.

### Skill-based slash commands

In addition to the built-in commands above, skills defined in `.kiro/skills/` and `~/.kiro/skills/` are automatically available as slash commands. Type `/` followed by the skill name to invoke it directly.

```bash
# Invoke a skill named "pr-review"
> /pr-review

# Invoke a skill named "cdk-deploy"
> /cdk-deploy
```

The available skill commands depend on which skills are present in your workspace and global skill directories. See [Agent Skills](https://kiro.dev/docs/skills.md) for details on creating and managing skills.

### Keyboard shortcuts

In interactive mode, you can also use:
- `Ctrl+B` - Move running shell commands to the background, with an empty prompt (Kiro CLI 3.9.0 or later, V3). See [Background jobs](https://kiro.dev/docs/cli/chat/background-jobs.md)
- `Ctrl+C` - Cancel current input / exit session
- `Ctrl+D` - Exit session
- `Ctrl+D/U` - Navigate between subagents in the monitor
- `Ctrl+G` - Open subagent execution monitor, or the Jobs monitor when only background jobs are running (Kiro CLI 3.9.0 or later)
- `Ctrl+J` - Insert newline (all terminals including tmux)
- `Ctrl+O` - Open or close the newest turn's steps, or expand collapsed shell output
- `Ctrl+R` - Reverse incremental history search
- `Ctrl+S` - Fuzzy search commands and context files, use tab to select multiple items
- `Ctrl+T` - Toggle tangent mode for isolated conversations (if enabled)
- `Ctrl+]` - Open the newest wide Mermaid diagram on its own screen (Kiro CLI 3.2.0 or later)
- `Alt+Enter` - Insert newline (Terminal.app, Ghostty)
- `Alt+Backspace` - Delete previous word
- `Shift+Enter` - Insert newline (iTerm2, Ghostty, Kitty, Warp, Zed)
- `Shift+Tab` - Enter plan mode
- `Up/Down arrows` - Navigate prompt history (per-session by default; configure with `/settings history`)
- `Tab` - Drill into approval options / autocomplete file references
- `Esc` - Close panels, cancel agent execution, clear prompt queue

## Next steps

- Learn about [CLI Commands](https://kiro.dev/docs/reference/cli-commands.md) for terminal usage
- Explore [Chat](https://kiro.dev/docs/cli/chat.md) for interactive chat features
- Check [Context Management](https://kiro.dev/docs/cli/chat/context.md) for advanced context handling
