# Tabnine — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Tabnine is account-gated and its clients are closed-source
(the legacy Tabnine CLI and the current Tabnine Plugin for OpenCode, an opencode
distribution). Tabnine publishes no exit-code table for either CLI, so this table is
the status vocabulary that its documentation *does* define:

1. **Hook exit codes** — the only documented exit-status contract (`0`/`2`/other),
   verified by querying Tabnine's own documentation ask endpoint.
2. **MCP server status indicators** — the four glyph statuses returned by
   `tabnine mcp list`.
3. **Personal-API-key status** for self-managed models (`key: required` /
   `key: configured`, `[personal key]`).
4. **Model-catalogue gating** (`tabnine/*` only) and the admin-console availability
   states.
5. **Quota/licence failure states** (documented as messages, listed in messages.md,
   cross-referenced here because they are the status a caller must react to).

Evidence: docs.tabnine.com (Markdown twins of every page are published; the site
also exposes an `ask` query endpoint). Re-vendored on 2026-12-17 into
`rust/configs/fixtures/tabnine/` (complete Markdown twins, sha256 per file;
doc-endpoint answers as `ask*.md`). Pages:
`main/getting-started/tabnine-cli/features/settings.md`,
`getting-started.tabnine-cli.features.settings.md`,
`…features.settings.settings-reference.md` (the corpus's `…/settings/settings-reference.md`
path now 404s; the page moved under `features/settings/`),
`…features.commands.md`,
`…troubleshooting.common-issues.md`,
`…tabnine-agent.mcp-intro-and-setup.mcp-server-config.md`,
`…tabnine-plugin-for-opencode.sign-in-and-models.md`,
`…scripts-and-ci.md`, `…troubleshooting.md`,
`…administering-tabnine.self-managed-models.md`.

## Documented exit statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | Hook script success — "stdout is parsed as JSON". | Info | Hooks are the only place an exit status is defined. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.features.hooks.md §Exit codes; rust/configs/fixtures/tabnine/ask1-exit-codes.md |
| `2` | Hook script block — "blocks the action; stderr supplies the rejection reason". | Warning | Read stderr for the reason and relay it to the model. | same |
| other | Hook script failure — "non-fatal warning; execution continues". | Warning | Do not treat a non-0/non-2 hook code as a stop condition. | same |
| CLI process exit codes (legacy Tabnine CLI and Tabnine Plugin for OpenCode) | **Not documented.** The docs ask endpoint answers: "The documentation does not specify exit codes for the Tabnine CLI process when run non-interactively (for example, `tabnine -p "..."`)." | — | Do not build a CI contract on `tabnine run`'s exit status without observing it yourself. | rust/configs/fixtures/tabnine/ask1-exit-codes.md |

## MCP server status indicators (verbatim glyphs)

`tabnine mcp list` reports four statuses:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `✓` | `Connected` | Info | Use its tools. | rust/configs/fixtures/tabnine/getting-started.tabnine-agent.mcp-intro-and-setup.mcp-server-config.md ("Status indicators: ✓ Connected, ✗ Disconnected, ⛔ Blocked, ○ Disabled") |
| `✗` | `Disconnected` | Warning | Reconnect (`tabnine mcp enable`/`/mcp reload`) or fix the server. | same |
| `⛔` | `Blocked` | Error | An org MCP governance rule blocked it — in the OpenCode plugin, "a blocked server is removed for the session". | same; plugin MCP page |
| `○` | `Disabled` | Info | Enable with `tabnine mcp enable <name>` (servers are enabled by default). | same |

Related state: persistent enablement is stored separately from configuration in
`~/.tabnine/agent/mcp-server-enablement.json`.

## Personal-API-key status (self-managed models, OpenCode plugin)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `key: required` | A self-managed model configured for per-user authentication, with no key stored. | Warning | `/tabnine-model-key` — but only after a Tabnine sign-in exists. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |
| `key: configured` | A per-user key is stored (can be replaced). | Info | Select the model to replace it. | same |
| `[personal key]` | The suffix the model picker and `tabnine models` show after the display name of a model that needs one. | Warning | Identify key-requiring models in the list. | same |
| `No models need a personal API key` | No org model uses per-user authentication. | Info | Nothing to configure. | same |

## Model-catalogue and availability gating

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `tabnine/*` only | "The Tabnine plugin locks the CLI to Tabnine-served models: the model picker and the `models` command only ever show `tabnine/*` entries. No other providers, API keys, or catalogs appear." | Info | Only Tabnine-served models (including admin-configured self-managed ones) are selectable. | same |
| org-enabled models | "Model availability is governed by your organization: admins enable models and set quotas and licenses in the Tabnine admin console." | Warning | Ask the admin if a model is missing. | same |
| self-managed model states | Admin Console lists each self-managed model with name, provider, Chat-or-Agent availability, and which is the default for each (one default per use case at a time). A model cannot be disabled or removed while it is a default. | Info/Error | Reassign the default first. | rust/configs/fixtures/tabnine/administering-tabnine.self-managed-models.md |
| model-key collisions | Two models whose slugs collide get numeric suffixes (`-2`, `-3`, …) in their `tabnine/<key>` key. | Info | Use the full key from `tabnine models`. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |

## Quota / licence failure states

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| monthly quota reached | A chat request fails with the documented message; "the message names the exact scope, whether you, your team, or your organization, and the metered unit". | Error | Contact the admin / wait for the reset. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.troubleshooting.md |
| quota warning | Warning toasts at 80/90/95/100% of a configured limit. | Warning | Slow down or top up. | same |
| no agent access | `Agents are unavailable for your account. Your current license does not include agent access.` | Error | Ask the admin to enable agents. | same |
| legacy CLI connection failure | Legacy CLI symptoms are quoted as `"Failed to connect"`, `"Permission denied"` or file not found, and `tabnine: command not found`. | Error | Legacy CLI only (maintenance mode). | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.troubleshooting.common-issues.md |

## Not established

- **No exit codes are published for either Tabnine CLI** — confirmed by Tabnine's own docs
  ask endpoint (re-run and vendored at `rust/configs/fixtures/tabnine/ask1-exit-codes.md`:
  "The docs do not specify exit codes for the Tabnine CLI process itself—including its
  non-interactive or CI runs"), which points to the hook exit codes as the only contract.
- No HTTP status table is published for the Tabnine API or for self-managed model calls;
  provider reachability for self-managed models is expressed through the wizard's **Run Test**
  button and the personal-key verification dialog, not through documented statuses.
- No verbatim provider error strings are published for a self-managed model request failure
  beyond "the CLI displays the provider's message".
- No live run of `tabnine` was performed from this host, so nothing above is an observation.