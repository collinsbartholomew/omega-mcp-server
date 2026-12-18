<!-- Vendored 2026-12-17 from https://kiro.dev/docs/ide/chat/autopilot as the page's published Markdown twin (.md). sha256 of that Markdown: 03dd78f92af6f508a79500e6e35bd55b0fe28124b566d435b4060116ef91c00a -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Permission modes

> Choose how much Kiro does without asking in a chat

## What are permission modes?

Each chat runs in one of three permission modes. The mode sets how much Kiro does on its own before it checks with you: **Supervised**, **Accept file changes**, or **Approve for me**. Pick a mode per chat from the permission mode menu in the chat input.

**ℹ️ Info:** For details on the security properties of each mode, including what it enforces and how to protect sensitive files, see [Privacy and security](https://kiro.dev/docs/privacy-and-security.md#autopilot-versus-supervised-mode).

## How it works

### Approve for me

Kiro works through a task without stopping for routine approvals. Your [permission rules](https://kiro.dev/docs/permissions.md) are applied first. For any action they don't cover, a model approves it if it judges it safe, blocks it if it judges it unsafe, and asks you when it is unsure. Each action approved this way is marked **Approved for you** on its tool card. See [Approve for me](https://kiro.dev/docs/permissions.md#approve-for-me) for details.

### Accept file changes

Kiro creates, edits, and deletes files without asking, so it can make changes across your codebase in one pass. It asks before it runs commands, unless a permission rule already allows them. You stay in control: you can view all changes, revert them, or interrupt Kiro at any time.

**ℹ️ Info:** Accept file changes was called Autopilot before Kiro IDE 1.4.154, and was turned on with the Autopilot switch. It works the same way.

### Supervised mode

Kiro pauses for your approval after each turn that contains file edits. Changes are shown as individual hunks, so you can accept, reject, or discuss each part of a modification. You can also accept changes one file at a time, or accept everything at once to continue.

## Switching between modes

Open the permission mode menu in the chat input and choose **Supervised**, **Accept file changes**, or **Approve for me**. You can switch at any time. The new mode applies from Kiro's next action and stays with that chat.

A chat where Approve for me is not available, and any version before 1.4.154, shows the Autopilot switch instead. It toggles between Supervised and Accept file changes (Autopilot). You can also set this in **Settings → Agent → Agent Autonomy** (settings key: `kiroAgent.agentAutonomy`).

## Working with permissions

The permission mode works in conjunction with the [permissions](https://kiro.dev/docs/permissions.md) system: the mode is the coarse control, permission rules are the fine one. The capability-based permissions layer applies after the mode determines whether to proceed. In Accept file changes, allowed operations run without prompting while your deny and ask rules still gate specific capabilities. In Supervised, the agent prompts before actions regardless. In Approve for me, a model judges only the actions no rule settles. Together, these two layers give you coarse-grained control (the mode) plus fine-grained rules (`permissions.yaml`) for specific capabilities.

## When to use each mode

### Approve for me is best for:

- Long tasks where routine approvals interrupt the work
- Workspaces where your deny rules already protect what matters

### Accept file changes is best for:

- Experienced users familiar with Kiro's capabilities
- Repetitive or well-defined tasks
- Projects where you want to move quickly
- Tasks spanning multiple files or requiring several steps

### Supervised mode is best for:

- New users getting familiar with Kiro
- Critical or sensitive codebases
- Learning how Kiro approaches problems
- When you want to carefully review each change
- Working with unfamiliar code or complex systems

You can switch between these modes at any time based on your current needs and comfort level with the task at hand.

## Kiro's change management features

### In Accept file changes and Approve for me

In these modes, Kiro works autonomously and can make multiple changes to your codebase without requiring approval for each individual action.

However, you still maintain control over these changes through several key features:

1. **View All Changes**

- You can see a comprehensive list of all modifications made by selecting the "View all changes" option in the Chat module
- This gives you visibility into everything Kiro has done across your codebase
- Changes are presented in a diff view that clearly shows what was added, modified, or removed

2. **Revert All Changes**

- If you're not satisfied with the changes Kiro has made, you can select "Revert"
- This will restore your files to their previous state in the filesystem locally
- This is essentially an "undo" function for all of Kiro's modifications
- Note that you can also revert to a [checkpoint](https://kiro.dev/docs/checkpoints.md), which will revert both file changes as well as context additions

3. **Interrupt Execution**

- You can interrupt Kiro mid-execution to regain manual control
- This stops Kiro from making further changes if you notice something going wrong

### In Supervised mode

In Supervised mode, Kiro yields for your approval after each turn that contains file edits. This turn-based approach works in both vibe chat and spec chat sessions.

1. **Review changes**

- Kiro shows you exactly what has been modified, with line change indicators (+x -y lines) visible in chat
- Review each change to ensure it meets your project requirements

2. **Per-file review**

- When multiple files are edited, review each file individually
- Accept or reject changes on a per-file basis

3. **Hunk-based review**

- For file modifications, Kiro presents changes as individual hunks (logical groups of related lines)
- Each hunk can be independently accepted, rejected, or modified with inline chat
- This gives you fine-grained control over exactly which parts of a change to keep

4. **Per-hunk actions**

- **Accept** - Apply this specific hunk to your file
- **Reject** - Discard this hunk while keeping others
- **Chat inline** - Start an inline conversation about this hunk to request adjustments or ask questions

5. **Selective approval**

- You can accept some hunks while rejecting others within the same file
- This lets you keep the parts of a change you like while discarding the rest
- Kiro continues working with your selective approval, adapting to your preferences

6. **Accept All / Reject All**

- Accept All applies all pending changes and continues execution
- Reject All reverts all changes and lets you provide feedback for a different approach
