# Warp — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Warp is a closed product whose official documentation
(docs.warp.dev, read 2026-12-13) is the record; its client is open source under
AGPL-3.0 at github.com/warpdotdev/warp. This table records the statuses Warp
publishes to users: the Codebase Context indexing states, BYOK key-validation
behaviour, MCP server states, the CLI's config-failure behaviour, and its
documented failure modes. No status is invented; anything not published is listed
under "Not established".

## Status codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `Synced` | Codebase Context indexing is complete; the repo is usable as context | Info | Safe to rely on context | https://docs.warp.dev/agents/capabilities/codebase-context/ (2026-12-13) |
| `Discovering files` | Indexing in progress; agents will not use Codebase Context until done, but agentic coding features stay available | Info | Don't block on indexing | same |
| `Failed` | Indexing failed — commonly unreadable `.git` directories or corrupted repositories | Error | Re-clone the repo and sync again | same |
| `Codebase too large` | Files in the repo exceed the plan's limit | Error | Add paths to `.warpindexingignore` (or another honoured ignore file) or upgrade the plan | same |
| Plan file/codebase limits | Free: 3 codebases / 3 000 files per repo; Build+Max: 40 / 100 000; Business: 80 / 100 000; Enterprise: custom | Info/Error | Treat as hard quotas on indexing | same |
| `Login failed` | The browser sign-in was rejected or timed out; the CLI names the underlying cause in the message | Error | `Ctrl+C` to exit, re-run `warp`; check network/proxy/firewall | https://docs.warp.dev/agents/cli/reference/ (Troubleshooting, 2026-12-13) |
| `You are not logged in.` | The `oz` CLI (Automation Platform) command that requires auth printed this and exited | Error | Run `oz login` | Warp Automation Platform CLI docs (in `docs.warp.dev/_llms-txt/agents.txt`, 2026-12-13) |
| `Could not restore conversation` | `warp --resume` failed to load the conversation (malformed token or no longer available) | Error | `Ctrl+C` exit, re-run `warp`, check the token against the printed resume command, or open it with `/conversations` | https://docs.warp.dev/agents/cli/reference/ |
| BYOK key invalid | Warp notifies the user and **halts** the request (documented behaviour for an invalid personal provider key) | Error | Replace the key (`/api-keys`, `--set-provider-api-key`) | https://docs.warp.dev/agents/inference/bring-your-own-api-key/ ("Failover and fallback behavior") |
| BYOK key rate/usage-limited | Warp will **not** retry with Warp-provided inference unless Warp credit fallback is enabled | Error | Enable the fallback toggle (off by default) or wait | same |
| BYOK fallback (when enabled) | A failed BYOK request is retried with Warp-provided inference, consuming Warp usage | Info/Warning | Expect a billing-mode switch mid-session | same + `https://docs.warp.dev/agents/cli/models-and-usage/` |
| MCP server failure | Failed rows in `/mcp` show the error message; `Enter` retries; servers awaiting authentication reopen the OAuth page; a `Log out` row clears saved credentials | Error | Retry or re-authenticate | https://docs.warp.dev/agents/cli/configuration/ (Managing servers with `/mcp`) |
| CLI config invalid value | "If a value is invalid, the CLI logs the problem and uses the default for that setting instead" | Warning | Fix the value; the CLI keeps running | https://docs.warp.dev/agents/cli/configuration/ ("Edit settings") |
| CLI config unparsable | "If the file can't be parsed at all, the CLI starts with default settings." | Warning | Fix or delete `settings.toml` | same |
| `Ctrl+C` exit sequence | At an idle prompt the statusline shows `ctrl-c again to exit` for about one second; a second `Ctrl+C` within that window exits the CLI | Info | Exit is a two-press gesture at the prompt | https://docs.warp.dev/agents/cli/reference/ (Keyboard shortcuts) |
| Busy-terminal notice | A statusline notice when a shell command is submitted while the terminal is already busy; the text stays in the input | Info | One command runs in the session at a time | https://docs.warp.dev/agents/cli/ (Long-running and interactive commands) |
| Permission outcomes (agent actions) | Each action resolves to one of: run now (allowlist / `Always allow`), ask for approval (default for risky), or never (denylist / `Never`); denylist beats allowlist and "Always allow" | Info | Model the precedence denylist > allowlist > Agent decides | https://docs.warp.dev/agents/capabilities/agent-profiles-permissions/ |

## Not established

- **Warp's own inference gateway status contract** (the statuses the Warp-hosted
  provider returns for model calls) is not published; only BYOK failover behaviour
  is documented.
- **CLI exit codes** for the `warp` command are not documented; the failure
  strings above are documented, the numeric codes are not.
- **Cloud-agent run statuses** in the Automation Platform were not read.