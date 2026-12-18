<!-- Vendored 2026-12-17 from https://docs.factory.ai/docs/harness/subagents (308 -> https://docs.factory.com/harness/subagents) as the page's published raw Markdown, harness/subagents.md. sha256 of that Markdown: d002f83fd78d2b63c8450950d6c39fdc410fdb62309ff1b8e5806958b65dfb96 -->

# Custom droids (subagents)

Define specialized subagents with their own system prompt, model, and tool policy that Droid delegates focused tasks to in a fresh context window.

A custom droid is a reusable subagent defined in Markdown. Each droid carries its own system prompt, model preference, and tool policy, so Droid can hand off a focused task, such as code review, a security sweep, or research, without you re-typing instructions. Every invocation runs in a fresh context window through the **Task** tool.

Droid also ships two built-in droids, `worker` and `explorer`, that you can use without defining anything. Custom droids extend that set with your own prompts, models, and tool restrictions.

A subagent gives you:

- **Context isolation**: it runs in a fresh context window, so the parent session stays focused and lean.
- **Its own tooling and autonomy**: you can restrict it to read-only, edit-only, or a curated tool set, and it runs at its own autonomy level.
- **Its own model**: it can inherit the parent's model or use a different one tuned for the task.
- **Its own instructions**: its system prompt is built from its own role, not from the parent session's prompt. See [Instructions and tool limits from the parent session](#instructions-and-tool-limits-from-the-parent-session) for what the parent passes on.
- **A single return value**: it hands one final report back to the parent.

Custom droids are enabled by default; you can toggle them off in Settings (`/settings`) under the Experimental section.

<Note>
  Subagents run non-interactively. The `AskUser` tool is disabled for a subagent, and a subagent cannot spawn its own subagents (the `Task` tool is not available to it). If something is unclear or blocked, the subagent reports back instead of prompting.
</Note>

## Custom droids vs skills

Custom droids and [skills](/harness/skills) both package reusable work, but they solve different problems.

<ComparisonTable label='Custom droids vs skills'>

| Reach for a custom droid when | Reach for a skill when |
| :---------------------------- | :--------------------- |
| You want work to run in a fresh context window. | You want a workflow to run inline in the current session. |
| You need a different model than the parent session. | The current model is fine. |
| You need a stricter, enforced tool policy. | You only need to document intended tools. |
| The task is a complex checklist best encoded in a system prompt. | The task is a lightweight, reusable procedure. |

</ComparisonTable>

A custom droid is a runtime tool boundary and a separate agent. A skill is a discoverable instruction set. See [Skills](/harness/skills) for skill mechanics, frontmatter, and slash invocation.

## Where they live

Custom droids are `.md` files in either of two locations. The CLI scans the top level of each `droids/` folder, validates every definition, and exposes valid droids as `subagent_type` targets for the Task tool.

- **Project droids** sit in `<repo>/.factory/droids/` and are shared with teammates through the repository.
- **Personal droids** live in `~/.factory/droids/` and follow you across workspaces.

When a project droid and a personal droid share the same name, the project definition wins.

## Create a droid

<Steps>
  <Step title="Open the droids menu">
    Run `/droids`, then choose **Create a new Droid**.
  </Step>

  <Step title="Pick a location">
    Choose project or personal storage. The CLI writes `<name>.md` into the matching `droids/` directory and normalizes the filename to lowercase and hyphenated.
  </Step>

  <Step title="Define the droid">
    Set a description, a system prompt (auto-generated or hand-written), an identifier, a model (or `inherit`), and a tool selection.
  </Step>

  <Step title="Invoke it">
    Ask Droid to delegate to it, for example "Use the subagent `code-reviewer` on the staged diff." New or edited droid files are picked up on the next menu open or Task tool invocation.
  </Step>
</Steps>

To scaffold a droid without writing the prompt by hand, use the built-in `GenerateDroid` tool. Describe what the droid should do (for example, "review pull requests for security issues in Node.js services") and Droid drafts a normalized `name`, a focused system prompt, and a sensible expanded description, then saves the `.md` file. `GenerateDroid` defaults to the `project` location; pass `location: personal` to save it to `~/.factory/droids/` instead. You can open and edit the generated file afterward.

## Configuration

Each droid file is Markdown with YAML frontmatter followed by the system prompt body.

```markdown title=".factory/droids/code-reviewer.md"
---
name: code-reviewer
description: Focused reviewer that checks diffs for correctness risks
model: inherit
tools: read-only
---

You are the team's senior reviewer. Examine the diff the parent agent shares and:

- flag correctness, security, and migration risks
- list targeted follow-up tasks if changes are required
- confirm tests or manual validation needed before merge
```

You can also pass `tools` as an array and pin a specific model:

```markdown title=".factory/droids/deep-analyzer.md"
---
name: deep-analyzer
description: Thorough analysis with extended thinking
model: claude-opus-5-5
reasoningEffort: high
tools: ["Read", "Grep", "Glob", "WebSearch"]
---

Perform deep analysis of the code or problem presented.
```

| Field | Notes |
| :---- | :---- |
| `name` | Required. Lowercase letters, digits, `-`, `_` (`^[a-z0-9-_]+$`). Drives the `subagent_type` value and filename. |
| `description` | Optional but recommended. Shown in the `/droids` list. A description over 500 characters raises a validation warning. |
| `model` | `inherit` (default) uses the parent session's model. Otherwise use a public model ID from [Models](/models), for example `claude-opus-5-5`. For BYOK custom models, copy the exact `custom:` ID from **Custom Models** in `droid exec --help` (for example `custom:My-Custom-Model-0`). The `custom:<model>` shorthand does not resolve unless it is the model's listed ID. |
| `reasoningEffort` | Optional. `low`, `medium`, or `high` for models that support it. Ignored when `model` is `inherit`, and must be compatible with the selected model. |
| `tools` | Omit to allow all tools, use a category string (for example `read-only`), or pass an array of tool IDs. Tool IDs are case-sensitive. |
| `mcpServers` | Optional. Array of [MCP server](/harness/mcp) names whose tools are exposed to the droid. See [Selecting MCP servers](#selecting-mcp-servers). |

The body after the frontmatter is the system prompt and cannot be empty. `DroidValidator` reports errors (invalid names, unknown models, unknown or forbidden tools) and warnings (missing description, duplicate tools) when a file loads. Three tool-policy rules are enforced at load time:

- `TodoWrite` and `Skill` are always included for every droid so it can track tasks and load skills. You do not list them, and they do not appear in the tool count.
- `ExitSpecMode` and `GenerateDroid` cannot be enabled by a custom droid; listing either one is a validation error.
- The literal value `tools: all` is rejected. Omit the `tools` field entirely to allow every tool.

### Tool categories

Use a category name as the `tools` value (for example `tools: read-only`) or list individual tool IDs in an array.

| Category | Included tools | Purpose |
| :------- | :------------- | :------ |
| `read-only` | Tools in read-only mode | Analysis and file exploration |
| `edit` | `Create`, `Edit`, `ApplyPatch` | Code generation and modification |
| `execute` | `Execute` | Shell command execution |
| `web` | `WebSearch`, `FetchUrl` | Internet research and content |
| `mcp` | Dynamically populated | Model Context Protocol tools |

Arrays must use valid IDs from this table or exact registered MCP tool IDs. Unknown IDs cause a validation error.

<Note>
  When `Edit` is enabled with an OpenAI model, `ApplyPatch` is added automatically for compatibility. When `model` is `inherit`, both are enabled to cover providers that differ at runtime.
</Note>

### Selecting MCP servers

Use `mcpServers` to limit which [MCP servers](/harness/mcp) a droid can reach. The droid receives the tools from each listed server in addition to anything in `tools`; configured servers that are not listed are excluded.

```markdown title=".factory/droids/issue-researcher.md"
---
name: issue-researcher
description: Researches issues using repository context and tracker data
model: inherit
tools: ["Read", "Grep"]
mcpServers: ["linear", "github"]
---

Investigate the issue referenced in the prompt using the codebase and the
selected MCP servers, then summarize findings and propose next steps.
```

- Server names must match entries in `~/.factory/mcp.json` or `.factory/mcp.json`.
- Omitting `mcpServers` keeps the parent session's MCP tool availability.
- Setting `mcpServers: []` excludes every MCP server, even globally configured ones.
- For finer control, list exact registered MCP tool IDs in `tools` to allow specific tools rather than a whole server.
- Servers blocked by an [enterprise MCP policy](/harness/mcp#enterprise-mcp-policy) stay unavailable even if listed here.

## Built-in droids

Two droids ship with Droid and need no definition. Use them directly as `subagent_type` values.

| Droid | Tools | Default complexity | Use for |
| :---- | :---- | :----------------- | :------ |
| `worker` | All tools | `medium` | General-purpose, multi-step tasks including edits and commands. |
| `explorer` | Read-only | `light` | Fast codebase exploration, search, and structure questions. |

When you invoke a built-in droid without setting `complexity`, it uses its default tier above.

<Note>
  A few additional built-in droids (for example `scrutiny-feature-reviewer` and `user-testing-flow-validator`) are written to `~/.factory/droids/` for use within [Missions](/missions/overview) validation and are not meant for general delegation.
</Note>

## Invoking custom droids

Droid calls droids through the **Task** tool. It may delegate on its own, or you can ask directly: "Use the subagent `security-sweeper` on the files I changed."

The Task tool accepts:

- `subagent_type` (required): the droid name, for example `code-reviewer`, `worker`, or `explorer`.
- `description` (required): a short label for the UI.
- `prompt` (required): the full task.
- `image_paths` (optional): local image file paths to attach to the subagent (paths only, never base64).
- `complexity` (optional): `light`, `medium`, or `heavy`. When set, model selection follows your configured complexity-to-model routing in settings.
- `resume` (optional): the session ID of an earlier subagent, to send it a follow-up with its prior context. A background launch returns this ID as `task_id`; a foreground result reports it as `session_id`.

Run `/droids` to open the manager and confirm a droid's name before delegating to it.

### Foreground and background

By default, a direct Task call starts a subagent in the background and returns a `task_id` without waiting for its report. The parent receives the report automatically, either during its current turn or in a new turn if it is idle. No `TaskOutput` call is needed.

In a [Missions](/missions/overview) worker session, a direct Task call runs in the foreground: the worker waits for the subagent and receives its report inline.

To check on or manage a background subagent, the parent uses two companion tools:

- **`TaskOutput`**: read a background task's output by `task_id`. Use `block=false` to check progress or reread a finished report without waiting. Use `block=true` to wait for completion or until the timeout expires.
- **`TaskStop`**: stop a running background task by `task_id`.

After its main turn succeeds, one-shot `droid exec` waits for background reports, but it can exit without them if a subagent stalls. If the main turn fails, it exits without waiting for outstanding reports. In a local [SDK](/sdk/typescript) session, `session.stream()` can yield the turn's `result` before a background subagent finishes. Closing the session while the subagent is still running stops it before it can report.

### Resuming and parallel runs

Pass the subagent's session ID as `resume` to send a follow-up to the same subagent with its prior context. This works in both foreground and background mode.

To run subagents concurrently, issue their Task calls in the same assistant message.

## Autonomy level

Subagents run at an autonomy level, just like the main session (`Off`, `Low`, `Medium`, `High`; see [Autonomy Levels](/autonomy-and-safety/auto-run)). Control it with the **Subagent autonomy level** setting in `/settings` under **Subagents**.

| Value | Behavior |
| :---- | :------- |
| `inherit` (default) | The subagent runs at the parent session's current autonomy level. |
| `off` | Read tools and commands allowed by [command policy](/autonomy-and-safety/permission-rules). |
| `low` | File edits plus low-risk commands and MCP tools. |
| `medium` | Adds reversible workspace changes (installs, local commits, builds). |
| `high` | Adds high-risk actions unless safety checks require approval. |

- The resolved level is always clamped to the organization's **Maximum Autonomy Level**, so an explicit setting can never exceed the enterprise cap. Subagents configured with `tools: read-only` never run above Low.
- When the parent session is in Spec Mode, subagents are restricted to read-only operations and low-risk shell commands; file edits and file creation are disabled.
- On `resume`, Droid resolves the subagent's autonomy again using the current settings and limits.

## Model selection

Each subagent's model is resolved from its droid config plus the parent's complexity routing, in this order:

1. **Droid `model`**: a `model` pinned in the droid's frontmatter wins. Use a public model ID from [Models](/models), or a BYOK custom model's ID as `droid exec --help` lists it. Set `model: inherit` (the default) to defer to the parent. If a BYOK entry sets `id: plain-id` and the droid pins `model: plain-id`, the child treats the ID as unknown and selects an allowed model instead. Use an ID starting with `custom:` in both places.
2. **Complexity-to-model routing**: when the droid's model is `inherit` and the parent passes a `complexity` tier, Droid maps that tier to a model using the routing you configure in `/settings` under **Subagents**. The **Light**, **Medium**, and **Heavy** task-model settings each map a tier to a specific model (with an optional reasoning effort) or to the Auto model router, or leave it on **Inherit** to use the spawning session's model.
3. **Parent fallback**: if no explicit routing applies, the subagent uses the parent session's active model and reasoning effort.
4. **Unavailable pin**: if org policy blocks a pinned built-in model, or a pinned `custom:` ID has no matching BYOK configuration, Droid tries that pin's fallback in [`modelFallbacks`](/droid-cli/settings#context-and-compaction). If no fallback is configured or the session cannot use it, Task returns an error without starting the subagent.

The built-in `worker` and `explorer` droids use `model: inherit`, so they follow complexity-to-model routing based on their default tier (`medium` and `light`) unless the parent overrides `complexity`.

## Instructions and tool limits from the parent session

A subagent's system prompt is built from its own role: the built-in `worker` or `explorer` prompt, or the body of a custom droid's file. It is not a copy of the parent session's system prompt. To give the parent session and every subagent the same instruction, append it to the system prompt or put it in `AGENTS.md`. A prompt that replaces Droid's default applies to the parent session only.

| Set on the parent session | Effect on the parent session | Effect on its subagents |
| :------------------------ | :--------------------------- | :---------------------- |
| SDK `systemPrompt` preset with `append` | Keeps Droid's default prompt and appends the text. | The text is appended to each droid's own prompt. |
| SDK `systemPrompt` string | Replaces Droid's default prompt. | None. Each droid keeps its own prompt. |
| `droid exec --append-system-prompt` or `--append-system-prompt-file` | Appends the text to the system prompt. | The text applies to each subagent as well. |
| [`AGENTS.md`](/harness/agents-md) | Loaded as project instructions. | Loaded as project instructions, whichever form the parent's prompt takes. |
| SDK `disabledToolIds` or `droid exec --remove-tools` | The tools are unavailable. | The tools are unavailable, including to `worker` and to a custom droid whose `tools` lists them. |
| `droid exec --only-tools` | Only the listed tools are available. | Subagents can use only tools on the list, even a custom droid whose `tools` lists others. |

Every row applies to built-in and custom droids alike. Passing the SDK `append` text to subagents requires Droid CLI 1.21.0 or later. On earlier versions, the text applies to the parent session only.

The SDK's `systemPrompt` takes one form per session, either the replacement string or the preset with `append`. This session keeps Droid's default prompt, gives the parent and every subagent the same instruction, and disables the `Execute` tool for all of them:

```typescript
import { createSession } from '@factory/droid-sdk/node';

const session = await createSession({
  systemPrompt: {
    type: 'preset',
    preset: 'droid',
    append: 'Cite the file path for every finding.',
  },
  disabledToolIds: ['Execute'],
});

try {
  // Send prompts with session.stream().
} finally {
  await session.close();
}
```

When the parent session needs a replacement prompt, give subagents their instructions another way:

- Put rules for every agent in [`AGENTS.md`](/harness/agents-md).
- Write role-specific instructions in a custom droid's file. They become that droid's own prompt.

See [Customize the system prompt](/sdk/typescript#customize-the-system-prompt) for the SDK option and [Tool controls](/sdk/typescript#tool-controls) for `disabledToolIds`.

## Enterprise controls

Administrators can govern subagent autonomy and models centrally through [organization-managed settings](/enterprise/hierarchical-settings-and-org-control). Org-level values win over user, project, and folder settings and cannot be weakened downstream, except for subagent task models when the org lets users override them.

- **`subagentAutonomyLevel`** pins the autonomy level for all Task-launched subagents (`inherit`, `off`, `low`, `medium`, or `high`).
- **`maxAutonomyLevel`** caps autonomy for every session and subagent, so a user or project setting can never exceed the org cap.
- **`subagentModelSettings`** sets the complexity-to-model routing per tier (`lightModel`, `mediumModel`, `heavyModel`, each with an optional reasoning effort). Admins set it in Enterprise Controls under **Subagents → Subagent Task Models**. By default, each tier the org sets is locked for every member, managers and regular members alike.
- **`allowSubagentModelOverrides`** (**Let Users Override Task Models** in Enterprise Controls) turns the org's tier models into defaults. Users can then pick their own model in `/settings` or the desktop app, choose **Org default** to use the org's model, or choose **Inherit** to use the spawning session's model. It requires a Droid CLI and desktop app version that supports the setting; older versions keep the tiers locked.
- The org's model allow and block lists (`modelPolicy`) apply whether or not users can override the tier models.
- A droid pinned to a blocked built-in model needs an available [configured fallback](#model-selection) to start. It does not inherit the parent's model instead. For BYOK models, `modelPolicy.allowCustomModels` controls access and `modelPolicy.allowedBaseUrls` restricts endpoints; the model ID lists do not apply.
- Droid tool policy and the [enterprise MCP policy](/harness/mcp#enterprise-mcp-policy) still apply to subagents; servers or tools blocked at the org level stay unavailable even if a droid lists them.

See [Enterprise Controls & Managed Settings](/enterprise/hierarchical-settings-and-org-control) for the full managed-settings schema and precedence rules.

## Manage droids in /droids

`/droids` opens a modal that lists each droid with its name, model, description preview, location badge (Project or Personal), and tools summary. From the menu you can:

{/* sweep-allow: term-bullets */}

- **Create a new Droid** through the guided wizard.
- **View, Edit, or Delete** an existing droid.
- **Import from Claude Code** to convert existing agents.
- **Reload** to refresh the list after editing files on disk.

The detail view shows the resolved tools and any selected MCP servers so you can confirm the configuration persisted.

## Import from Claude Code

The droids menu can import agents created in Claude Code. Open `/droids`, start the import flow, and the CLI scans both `<repo>/.claude/agents/` (project scope) and `~/.claude/agents/` (personal scope). For each selected agent it:

- maps the agent name, description, and instructions to the droid `name`, `description`, and system prompt body
- maps the model family to a Factory model: `inherit` stays `inherit`, and `sonnet`, `haiku`, or `opus` map to the first available model in that family (unmatched names fall back to `inherit`)
- maps tool names to Factory tools, warning on any that have no equivalent
- saves each agent to the matching Factory location, so project agents become project droids and personal agents become personal droids

Agents that already exist are pre-deselected. If an import reports invalid tools, edit the droid to remove unmapped tools or omit the `tools` field to allow all tools.

## Examples

### Code reviewer (project scope)

```markdown title=".factory/droids/code-reviewer.md"
---
name: code-reviewer
description: Reviews diffs for correctness, tests, and migration fallout
model: inherit
tools: ["Read", "LS", "Grep", "Glob"]
---

You are the team's principal reviewer. Given the diff and context:

- summarize the intent of the change
- flag correctness risks, missing tests, or rollback hazards
- call out migrations or data changes that need coordination
```

### Security sweeper (personal scope)

```markdown title="~/.factory/droids/security-sweeper.md"
---
name: security-sweeper
description: Looks for insecure patterns in recently edited files
model: inherit
tools: ["Read", "Grep", "WebSearch"]
---

Investigate the files referenced in the prompt for security issues:

- identify injection, insecure transport, privilege escalation, or secrets exposure
- suggest concrete mitigations
- link to relevant CWE or internal standards when helpful
```

### Fast explorer with a smaller model

```markdown title=".factory/droids/repo-explorer.md"
---
name: repo-explorer
description: Quickly maps unfamiliar code without making changes
model: claude-haiku-5-5
tools: read-only
---

Trace how the feature named in the prompt is implemented. Report the entry
points, key modules, and data flow, then list the files worth reading next.
```

For model selection guidance across droids, see [Models](/models).

<RelatedLinks>
  <RelatedLink href='/harness/mcp' title='Model Context Protocol (MCP)'>
    Scope which MCP servers a subagent can reach at runtime.
  </RelatedLink>
  <RelatedLink href='/autonomy-and-safety/auto-run' title='Autonomy Level'>
    Control what a subagent can do without repeated approvals.
  </RelatedLink>
</RelatedLinks>
