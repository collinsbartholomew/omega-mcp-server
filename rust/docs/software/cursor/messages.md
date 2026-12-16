# Cursor — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the same sourcing rule as status-codes.md — the live
documentation of this client is the xAI Grok Build documentation (docs.cursor.com
redirects there; the pages still document Cursor's own surfaces), plus the live
Cursor-branded repositories. Every string below is verbatim from those sources,
fetched 2026-12-13. `<…>` marks a placeholder exactly as the docs render it.

## Client-side error / state strings

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| startup timeout | "Agent Execution Timed Out" | Extension host did not finish starting within 60 seconds | Export logs (Main/Window/Extension Host); check Output → Extension Host | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| startup timeout (diagnostic form) | "Timeout waiting for EverythingProvider" | Same root cause as above, from network diagnostics | Same as above | docs.grok.com/build/agents-window/help/troubleshooting/network |
| attachment limit | `<filename> is too large (4MB limit)` | Cloud Agent web attachment exceeds 4 MB | Reduce or split the file | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| security block | "suspicious activity" | Request blocked as a security measure; "VPNs can sometimes trigger it" | Turn off the VPN; new chat; wait; sign in via Google or GitHub | docs.grok.com/build/agents-window/help/troubleshooting/network |
| own-key failure | "If a key is invalid or rejected by the provider, requests using that provider fail until you update or remove the key." | BYOK key rejected by the provider | Update or remove the key in Settings > Models | docs.grok.com/build/agents-window/help/models-and-usage/api-keys |
| usage exhausted | "You'll see a notification in the editor" (docs phrase; no verbatim banner text published) | Included weekly/monthly pool exhausted | Prepaid credit, wait for reset, or upgrade | docs.grok.com/build/agents-window/help/models-and-usage/usage-limits |

## Documented UI control strings (recognition strings)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| settings navigation | "Grok Build Settings" > "Models" / "Network" | Where BYOK keys and network toggles live | Add the key; set HTTP Compatibility Mode | docs.grok.com/build/agents-window/help/models-and-usage/api-keys; .../help/troubleshooting/network |
| network toggle | "HTTP Compatibility Mode" = "HTTP/1.1" | Workaround for proxies that block HTTP/2 streaming | Set it, then restart the app | docs.grok.com/build/agents-window/help/troubleshooting/network |
| diagnostics | "Run Diagnostic" (Settings > Network) | Tests the connection to the servers | Run before deep triage | docs.grok.com/build/agents-window/help/troubleshooting/network |
| checkpointing | "Restore Checkpoint" | Rolls back all agent changes after a message; "Checkpoints are stored locally and are separate from git" | Use git for permanent history | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| reindex | "Reindex" (command palette) | Rebuilds project index when Agent misses files | Run after .cursorignore/.gitignore changes | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| bug reporting | "Copy Request ID" (in the response `...` menu) | Request ID for support/forum reports | Post to forum.cursor.com with the ID | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| expansion | "Add to Grok Build" (marketplace entry) | One-click plugin/MCP install | Click; OAuth follows for remote servers | docs.grok.com/build/agents-window/mcp |
| context attach | `@` followed by a file or folder name | Targeted context for Agent | Type `@` in the chat input | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| plan mode | "Plan mode" | Planning before edits for multi-file tasks | Enable first | docs.grok.com/build/agents-window/help/ai-features/plan-mode |

## CLI strings (successor Terminal UI `grok`, legacy `cursor-agent`)

Source: docs.grok.com/build/cli/reference (subcommands and flags, fetched
2026-12-13).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| help | `grok --help`, `grok <subcommand> --help` — "for the complete set" | The published flag list is partial by the docs' own statement | Run `--help` for the authoritative set | docs.grok.com/build/cli/reference |
| auth | `grok login`, `grok logout` ("Sign out and clear cached credentials"); `--device-auth` "uses device-code authentication for headless or remote environments" | Sign-in surface of the TUI | Use `--device-auth` headless | docs.grok.com/build/cli/reference |
| config discovery | `grok inspect [--json]` — "Show the configuration Grok Build discovers for this directory: rules, skills, plugins, hooks, and MCP servers" | The effective, merged config for a directory | Inspect before debugging precedence | docs.grok.com/build/cli/reference |
| MCP | `grok mcp <list\|add\|remove\|doctor>` | TUI MCP management | `doctor` for diagnostics | docs.grok.com/build/cli/reference; docs.grok.com/build/features/mcp-servers |
| sessions | `grok sessions <list\|search\|delete>`, `grok export <session-id> [output]`, `grok import [targets...]` ("Import sessions from Claude Code") | Session lifecycle | — | docs.grok.com/build/cli/reference |
| perms/sandbox | `--always-approve` ("alias `--yolo`"), `--allow <RULE>`, `--deny <RULE>`, `--sandbox <PROFILE>` | Approval and sandbox controls | — | docs.grok.com/build/cli/reference |
| model flags | `-m, --model <MODEL>`, `--effort <LEVEL>`, `-s, --session-id <UUID>`, `--fork-session`, `--max-turns <N>`, `--no-plan`, `--no-subagents`, `--no-memory`, `--disable-web-search`, `--experimental-memory` | Per-session overrides | — | docs.grok.com/build/cli/reference |
| compat aliases | "Claude Code flag names are accepted as aliases where they overlap: `--allowedTools`, `--disallowedTools`, `--append-system-prompt`, `--system-prompt`, and `--dangerously-skip-permissions`." | Cross-tool flag compatibility | Passing a Claude Code flag name works | docs.grok.com/build/cli/reference |
| worker preflight | `cursor-agent worker debug` — "for a preflight report" | Self-hosted worker diagnostics | Run before contacting support | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| pool query | `GET /v0/private-workers/summary` | Machine-pool capacity/run-start failures | Call before scaling | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |
| CI env behaviour | "Grok Build sets `CI=1` as an environment variable when running terminal commands through Agent." (docs suggest `unset CI && your-command-here` to opt out) | Agent terminal commands run under CI=1 | Prefix `unset CI &&` when behaviour differs | docs.grok.com/build/agents-window/help/troubleshooting/agent-issues |

## Terraform-provider / API strings (Cursor-branded, live)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| provider config | `CURSOR_TOKEN` — "Cursor API token. Required." / `CURSOR_ENDPOINT` — "Cursor API base URL. Optional, defaults to `https://api2.cursor.sh`." / `CURSOR_TEAM_API_KEY` / `CURSOR_ORGANIZATION_API_KEY` | The provider's documented env surface | Set them; the provider "talks to the Cursor Automations API over Connect RPC" | github.com/cursor/terraform-provider-cursor README |
| key exchange | "Raw `key_`, `crsr_`, and `grok_` API keys are exchanged for a session token automatically." | Which key prefixes are accepted | Any of the three prefixes | github.com/cursor/terraform-provider-cursor README |
| API auth shape | `Authorization: Basic {base64_encode('YOUR_API_KEY:')}`; `curl https://api.cursor.com/teams/members -u YOUR_API_KEY:` | Basic auth with the key as username | Use the documented scheme per API | docs.grok.com/build/agents-window/api |
| key format | "Key format: `crsr_xxxxxxxx…`" (Admin API key) and "Copy the generated key immediately. You won't see it again" | Admin key shape and one-time display | Store it at creation | docs.grok.com/build/agents-window/api |
| rate-limit header | "On a `429`, the `X-RateLimit-Limit` header shows the limit that applied." | How the platform reports the applied limit | Read the header; do not guess | docs.grok.com/build/agents-window/api |

## Not established

- In-app toast strings for rate-limit/usage events (the docs describe the
  notification, not its text) — no verbatim banner is published.
- The original docs.cursor.com message catalogue (Cursor-era "error messages"
  page) is no longer served; archive.org held snapshots but was rate-limiting
  (429) on 2026-12-13, so no Cursor-era strings could be quoted from it.