<!-- Vendored 2026-12-17 from https://kiro.dev/docs/cli/chat/background-jobs as the page's published Markdown twin (.md). sha256 of that Markdown: 6710c45a2df56fb092aa5bbce05c82542c9c79b61a56decb085dbad6bfba685c -->

> ## Documentation Index
> Fetch the complete documentation index at: https://kiro.dev/llms.txt
> Use this file to discover all available pages before exploring further.

# Background jobs

> Move long shell commands and subagents to the background so you can keep working while they run, and get the result when they finish

In Kiro CLI 3.9.0 or later, a long shell command or a subagent can run as a **background job** in a V3 session. While the job runs, the prompt is yours again: ask Kiro something else, start more work, or just keep reading. When the job ends, Kiro gets its result and tells you, even if the turn that started it is over.

  [Video](https://kiro.dev/videos/cli-background-jobs.mp4)
  
    **Video transcript**
    <p>The video is titled "Keep working. Kiro runs the rest. Background execution in Kiro CLI, in eight steps" and shows a Kiro CLI session in a project named taskboard. Step 1: the user asks Kiro to run the test suite and presses Ctrl+B while the command runs. The turn summary reads "1 in background", Kiro replies that the test suite is still running and it will report the result once it finishes, and a bar above the status line reads "1 tool running · ctrl+g to view". The user asks Kiro to document the /health endpoint in README.md, and Kiro does. Step 2: a row reads "ran Run the test suite finished in background 47s", and Kiro reports that all 42 tests passed. Step 3: the user asks for the production build. Its card shows "ctrl+b to background", and after about a minute the build moves to the background on its own. The user types /settings to show that automatic moving is a setting. Step 4: the user asks Kiro to start the dev server in the background, and the bar reads "2 tools running". Step 5: Ctrl+G opens the jobs view, which reads "2 running · 1 ended", lists each job with its state, run time, and command, and shows the selected job's live output. Pressing x stops the dev server, which then reads "cancelled · 18s", and Kiro says the dev server stopped because the user cancelled it after about 18 seconds. The production build then finishes in the background after 1 minute 48 seconds. Step 6: the user asks for two subagents in the background, one to run the test suite and one to write docs/API.md. Both cards read "moved to background · ctrl+g to view output", and the bar reads "2 agents running". Ctrl+G opens the agent monitor, which shows each subagent's task and output. Kiro reports when the docs subagent finishes and again when both have finished. Step 7: with the dev server and the production build running in the background, the user presses Ctrl+C, and Kiro warns "2 tools will stop · Press Ctrl+C or Ctrl+D again to exit". Step 8: in the jobs view, pressing Ctrl+X twice stops every job, and the header reads "0 running · 5 ended". The video ends on a card that reads "Kiro CLI. Keep working while it works. Ctrl+B, Ctrl+G, kiro.dev".</p>
  

## What runs in the background

| Work | How it becomes a job |
|------|----------------------|
| A shell command you're waiting on | Press `Ctrl+B` while it runs |
| A shell command that takes a while | Moves on its own after 60 seconds ([Auto background](#auto-background)) |
| A server, watcher, or other command that never exits | Ask Kiro to start it in the background |
| A subagent | Runs as a job from the start |

Each job reports back on its own. When a job ends, Kiro reads its result and continues: if Kiro is idle, it starts a new turn to tell you; if it's busy, it picks the result up as it works.

## Move a running command to the background

While a shell command runs, its card shows a hint:

```text
◦ run    Run the production build        ctrl+b to background
```

Press `Ctrl+B` with the prompt empty. Every shell command running in the current turn moves to the background, the card changes to `moved to background · ctrl+g to view output`, and Kiro carries on with other work or ends its turn.

- With text in the prompt, `Ctrl+B` moves the cursor back one character, as usual.
- A few commands can't move, such as one that starts with `sleep`. Pressing `Ctrl+B` on one shows **This command can't move to the background.**

To use a different key, set `chat.keybindings.moveToBackground`:

```bash
kiro-cli settings chat.keybindings.moveToBackground "ctrl+shift+b"
```

## Auto background

If you don't press `Ctrl+B`, a shell command that's still running after 60 seconds moves to the background on its own. This applies to commands in the main session, not to commands a subagent runs. Commands that start with `sleep` (or `Start-Sleep` in PowerShell) stay in the foreground. The 60-second delay isn't configurable.

Auto background is on by default. To keep commands in the foreground until you move them, turn it off in either place:

- Run `/settings`, open **Features**, and turn off **Auto background**
- Run `kiro-cli settings chat.enableAutoBackground false`

The change applies to new sessions. With Auto background off, `Ctrl+B`, subagent jobs, and the Jobs monitor still work, but Kiro waits for long commands as it did before, and it no longer starts commands in the background on its own.

## Ask Kiro to run something in the background

Ask for it in your prompt:

```text
Start the dev server in the background
```

Kiro starts a command that never exits, such as a dev server or a file watcher, as a job right away, and its card reads `started in background · ctrl+g to view output`. Builds and tests run in the foreground and move to the background after 60 seconds if they're still going. Kiro starts commands in the background only while [Auto background](#auto-background) is on.

**ℹ️ Jobs stop with the session:** Kiro stops a session's jobs when the session ends. On macOS and Linux, a server that a command starts detached, for example with `nohup … &`, stays up after the session ends once the command that started it has finished. A server started by a command that runs in the [local command sandbox](https://kiro.dev/docs/sandbox.md) still stops when the session ends. On Windows, or for a sandboxed command, start the process yourself in another terminal if it needs to outlive the session.

## Subagents in the background

When Kiro delegates work to a [subagent](https://kiro.dev/docs/custom-agents/subagents.md) in an interactive session, the subagent runs as a background job from the start. Its card reads `moved to background · ctrl+g to view output`, and Kiro reports as each subagent finishes:

```text
Start two subagents in the background: one runs the test suite, one writes docs/API.md. Tell me when both finish.
```

- A session can run up to 10 subagent jobs at a time.
- Subagents started by another subagent, and subagents doing spec work or context gathering, run inside their call as before.
- Subagent jobs appear in the agent monitor rather than the Jobs monitor. Press `Ctrl+G`, then `Tab` to move between the two.

## Track your jobs

While jobs run, a bar above the status line counts them:

```text
◉ 1 tool · 2 agents running · ctrl+g to view
```

**Tools** are shell commands; **agents** are subagents.

When a job ends, the transcript adds a row with how it ended and how long it ran:

```text
└ ✓ ran    Run the test suite    finished in background    47s
```

| Ending | Meaning |
|--------|---------|
| `finished` | The job completed |
| `failed` | The job ended with an error |
| `timed out` | The job ran past its time limit |
| `cancelled by you` | You stopped it from the Jobs monitor |
| `cancelled by the agent` | Kiro stopped it |
| `stopped when the session closed` | You exited or left the session while it ran |
| `outcome unknown` | Kiro has no record of how it ended, for example after the session was resumed |

## Jobs monitor

Press `Ctrl+G` to open the Jobs monitor. The header counts running and ended jobs. The left pane lists each job with its state, run time, and command, running jobs first. The right pane shows the selected job's command, working directory, and live output.

```text
│ ⚙ 2 running · 1 ended │ Tab agent monitor
```

| Key | Action |
|-----|--------|
| `↑` / `↓` | Select a job |
| `j` / `k` | Scroll the output |
| `Ctrl+D` / `Ctrl+U` | Page the output |
| `x` | Stop the selected job |
| `Ctrl+X` (twice) | Stop every job. The first press asks you to confirm |
| `[` / `]` | Resize the panes |
| `m` | Turn mouse support on or off |
| `Tab` | Switch to the agent monitor or workflow monitor |
| `Esc`, `q`, or `Ctrl+G` | Return to the chat |

Stopping a job ends the command and any processes it started. Kiro is told that you stopped it, so it doesn't wait for a result.

The Jobs monitor lists shell jobs. When a subagent or a [workflow](https://kiro.dev/docs/workflows.md) is running, `Ctrl+G` opens its monitor first; press `Tab` to reach the Jobs monitor.

## When jobs stop

- **Cancelling a turn** doesn't stop the jobs it started. They keep running and keep their place in the activity bar.
- **Exiting Kiro CLI** stops the session's jobs. If any are running, the first `Ctrl+C` or `Ctrl+D` warns you, for example `2 tools will stop · Press Ctrl+C or Ctrl+D again to exit`. `/quit` exits right away and stops the jobs without a warning.
- **Leaving the session**, for example with `/chat new` or `/chat load`, stops its jobs.
- **Resuming a session** doesn't restart jobs. The transcript shows how each job ended, or `outcome unknown` if the session closed before that was recorded.

## Headless runs

In a V3 [`--no-interactive`](https://kiro.dev/docs/cli/headless.md) run, long shell commands still move to the background after 60 seconds, and the run waits for its jobs, and for Kiro's follow-up on their results, before it exits. Subagents run inside their call. See [Background jobs in headless runs](https://kiro.dev/docs/cli/headless.md#background-jobs) for the time limit.

## Requirements

- Kiro CLI 3.9.0 or later
- A V3 session. The V2 agent harness doesn't run background jobs. See [Choose an agent harness](https://kiro.dev/docs/cli/agent-harness.md).
- Steps inside a workflow run don't use background jobs

## Settings

| Setting | Type | Default | Description |
|---------|------|---------|-------------|
| `chat.enableAutoBackground` | boolean | `true` | Move a shell command to the background after 60 seconds. Set to `false` to keep commands in the foreground until you press `Ctrl+B` |
| `chat.keybindings.moveToBackground` | string | `ctrl+b` | Key that moves running shell commands to the background |

See the [settings reference](https://kiro.dev/docs/reference/settings.md) for every setting.

## Related

- [Terminal UI](https://kiro.dev/docs/cli/terminal-ui.md) — keyboard shortcuts, the activity tray, and the agent monitor
- [Subagents](https://kiro.dev/docs/custom-agents/subagents.md) — delegate focused work to agents that run in parallel
- [Queue steering](https://kiro.dev/docs/cli/chat/queue-steering.md) — send messages to Kiro while it works
- [Headless mode](https://kiro.dev/docs/cli/headless.md) — run Kiro CLI in scripts and CI
