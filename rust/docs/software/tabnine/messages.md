# Tabnine — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** Tabnine publishes Markdown twins of every docs page
(`append .md`) plus a documentation `ask` endpoint, so this table is the **verbatim
strings its own documentation quotes** — from the Tabnine Plugin for OpenCode pages
(the current CLI), the legacy Tabnine CLI pages (maintenance mode), and the
Admin Console pages. The pages and query responses were re-vendored on 2026-12-17
into `rust/configs/fixtures/tabnine/` (complete Markdown twins, sha256 per file;
the doc-endpoint answers as `ask*.md` with the question, goal and response hash).
Rows cite the vendored file plus the page's own section heading; the endpoint's
answers are model-generated and non-deterministic, so the `ask*.md` files are the
capture of record. Where the docs only describe a message in prose it is marked
as a paraphrase.

## Authentication messages (verbatim)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| sign-in | `Complete sign-in in your browser; this will finish automatically.` | The browser login flow has started and completes without copying anything back. | Finish in the browser; restart running sessions so models load. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |
| sign-in timeout | `Tabnine authentication timed out after 5 minutes. Please try again, or set TABNINE_TOKEN for non-interactive auth.` | The browser flow waited 5 minutes end to end. | Retry `tabnine auth login`, pin `OAUTH_CALLBACK_PORT`, or use `TABNINE_TOKEN`. | same; rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.troubleshooting.md |
| empty PAT | `An access token is required.` | An empty value was submitted at the Tabnine access token prompt. | Paste a `t9u_…`/`t9ci_…` token. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |
| logout | `Logout successful` | `tabnine auth logout` removed the `tabnine` entry from the shared `auth.json`. | Re-set `TABNINE_TOKEN` if an env credential is defined (it is re-applied at startup). | same |
| callback port | `Invalid value for OAUTH_CALLBACK_PORT: "<value>"` | A non-numeric/invalid port was supplied. Note the variable has no `TABNINE_` prefix. | Set a valid port; also allow it through the firewall. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.troubleshooting.md |
| signed out (model picker) | `Login required` | The model picker shows this when no Tabnine credential exists. | Sign in. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.troubleshooting.md; rust/configs/fixtures/tabnine/ask7-login-required.md |
| signed out (startup) | A startup notice that "begins `[tabnine] No Tabnine models available` and gives the reason" (paraphrase — the exact full notice is not published). | No Tabnine models are reachable for this account. | Read the reason given in the notice. | rust/configs/fixtures/tabnine/ask5-startup-notice.md (the endpoint describes the one-line stderr notice and its two reasons, and states the full exact wording is not published); rust/configs/fixtures/tabnine/ask7-login-required.md |

## Quota and licence messages (verbatim)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| quota exceeded | `You have exceeded your monthly token quota for Tabnine Agent for July.\nPlease contact your admin for more details.` | The org's monthly usage quota is reached; "the message names the exact scope, whether you, your team, or your organization, and the metered unit". | Ask the admin; wait for the reset. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.troubleshooting.md |
| quota warning | `You have used 90% of the configured token limit. Requests are still going through; you may be blocked when the limit is reached.` | A warning toast as usage crosses 80/90/95/100%. | Reduce usage or request an increase. | same |
| no agent access | `Agents are unavailable for your account. Your current license does not include agent access.\nPlease ask your organization admin to enable agents for you.` | The licence lacks agent access. | Ask the admin. | same |

## Personal API key messages (self-managed models, verbatim)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| key needed | `This model requires your personal API key. Run /tabnine-model-key to set it.` | A message was sent to a model requiring a per-user key; the key dialog also opens automatically. | Run `/tabnine-model-key`; the failed message is **not** resent automatically. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |
| key saved | `API key saved. Resend your message.` | The provider verified and the server stored the key. | Resend the message. | same |
| no keys needed | `No models need a personal API key` | No org model uses per-user authentication (requires being signed in first). | Nothing. | same |
| key rejected | "If the provider rejects the key, the CLI displays the provider's message and asks for another key. For a temporary network or provider error, you can retry or cancel." (paraphrase) | Verification failed. | Enter another key or cancel. | same |
| model list suffix | `[personal key]` | Shown after a model's display name in the picker and `tabnine models`. | Identify key-requiring models. | same |

## MCP status glyphs and legacy-CLI messages (verbatim)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| MCP list | `✓ Connected`, `✗ Disconnected`, `⛔ Blocked`, `○ Disabled` | The four documented `tabnine mcp list` statuses. | Reconnect/enable or unblock. | rust/configs/fixtures/tabnine/getting-started.tabnine-agent.mcp-intro-and-setup.mcp-server-config.md |
| legacy CLI connection | `"Failed to connect"` | Cannot connect to the API. | `ping api.tabnine.com`, check port 443, proxy vars, `DEBUG=1 tabnine`. | rust/configs/fixtures/tabnine/getting-started.tabnine-cli.troubleshooting.common-issues.md |
| legacy CLI file access | `"Permission denied"` or file not found | File permission/path problem. | Check permissions, path, CWD; use absolute paths. | same |
| legacy CLI not installed | `tabnine: command not found` | Not on PATH. | Install or add `~/.local/bin` to PATH. | same |
| legacy CLI debug | `DEBUG=1 tabnine` | The documented way to get detailed logs. | — | same |
| legacy CLI proxy | `export NODE_USE_ENV_PROXY=1`, `export HTTP_PROXY=http://proxy:8080`, `export HTTPS_PROXY=http://proxy:8080` | The documented proxy incantation. | Use in restricted networks. | same |
| legacy memory | `High Memory Usage` "**Normal**: 50-200 MB" | Documented baseline memory. | Above that: `/clear`, restart, reduce context. | same |
| Windows uninstall | a "batch file cannot be found" error from the `uninstall.cmd` wrapper, with the supported `powershell -NoProfile -ExecutionPolicy Bypass -File $env:USERPROFILE\.tabnine\opencode\uninstall-tabnine.ps1` fix | `cmd.exe` re-reads the file it deletes. | Run the `.ps1` directly. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.troubleshooting.md |
| issue report | `/prepare-issue-report` (also the command palette entry) | Collects the Tabnine log, the opencode log, version/model info, and a redacted conversation into one archive. | Attach to a ticket. | same |

## Documented startup/prompt-adjacent strings

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| legacy CLI run modes | Commands prefixed by `/`, `@`, or `!`; shell mode sets `TABNINE_CLI=1` for commands it runs, and the docs warn: "Commands executed via the Tabnine CLI will have the same system permissions as the user running the CLI." | The legacy CLI's three command spaces. | — | `…/tabnine-cli/features/commands.md` |
| OpenCode CI flags | `tabnine run --model tabnine/<key> --format json "…"` and `--format default|json` ("Use `json` for machine-readable output"), plus `--continue/-c`, `--session/-s`, `--fork`, `--file/-f`, `--agent`, `--title`, `--share`. | The non-interactive surface and its flags. | Parse `--format json` in pipelines. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.scripts-and-ci.md |
| model keys | Models "are keyed by a readable slug of their display name, prefixed with the `tabnine/` provider id. For example, the model **Claude 4.5 Sonnet** becomes `tabnine/claude-4-5-sonnet`." | The documented model-key scheme. | Use the exact key. | rust/configs/fixtures/tabnine/getting-started.tabnine-plugin-for-opencode.sign-in-and-models.md |
| installer message | "the installer prints that `TABNINE_HOST` was used and does not prompt" (paraphrase) | A non-interactive install with a custom host. | — | same (Advanced: callback and host settings) |

## Not established

- No message catalogue is published for the legacy Tabnine CLI's runtime errors beyond the
  troubleshooting page's quoted symptoms, and none at all for model-provider failures in the
  OpenCode plugin (only "the provider's message" is described).
- No verbatim text is published for rate-limit responses: the docs ask endpoint states
  "The docs don't specify a generic rate-limit error message or HTTP status code for the CLI."
- No live run of `tabnine` was performed from this host, so nothing here is an observation.