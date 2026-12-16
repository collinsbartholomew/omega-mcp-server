# Copilot CLI — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

## Interpretation used for this document

The inventory row presumes "Copilot CLI = gh CLI wrapper (presumed `~/.config/gh`)".
Research shows that presumption is wrong as of 2026-12: the product is the
**agentic GitHub Copilot CLI** — the `copilot` binary, MIT-era npm package
`@github/copilot` (v1.0.125, released 2026-12-11), OSS release repo
`github.com/github/copilot-cli`, config directory `~/.copilot` (`COPILOT_HOME`
override). This document describes *that* client. Three families of "own status"
are used, and each row says which family it belongs to:

1. **`exit`** — the process exit code the `copilot` CLI (or its npm loader
   wrapper) returns to a shell or a harness.
2. **`call`** — HTTP statuses the CLI reads while calling GitHub / the Copilot
   backend (auth validation, policy checks, GitHub API during `copilot update`).
   These decide rejection vs. limit vs. retry.
3. **`proto`** — statuses of the CLI's own *served* surface: the Agent Client
   Protocol (ACP) server (`copilot --acp`) and the SDK/container server, which
   speak NDJSON JSON-RPC.

The dated sources are: `github.com/github/copilot-cli` `changelog.md` at tag
1.0.125 (2026-12-11), the GitHub docs raw files
`content/copilot/reference/copilot-cli-reference/*.md` and
`content/copilot/how-tos/copilot-cli/*.md` (read 2026-12-14), and the shipped
npm artifacts `@github/copilot@1.0.125` + `@github/copilot-linux-x64@1.0.125`
(pulled 2026-12-14).

## `exit` — process exit codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `exit 0` | A `-p`/`--prompt` run completed (the CLI "exits after completion"); an interactive session ended with `/exit`. | Info | Treat as success. | docs `cli-command-reference.md` `-p PROMPT` row: "The CLI exits after completion, with a nonzero status if the run is interrupted or the model returns a completely empty final response." |
| `exit nonzero` (unspecified value) | The `-p` run was interrupted, **or** the model returned a completely empty final response. | Error | Treat as failure without assuming a specific code; the exit summary prints a `copilot --resume=SESSION-ID` hint to resume. | same row as above. |
| `exit 130` | Ctrl+C interrupted the run — explicitly documented "including during startup". | Info (user-initiated) | Do not retry blindly; resume with `--resume=SESSION-ID` from the exit summary. | same row; changelog 1.0.120 (2026-12-03): Ctrl+C/SIGTERM during session creation, `--continue` lookup, or resume "no longer reports a launch error with exit status 1" — i.e. startup interrupts are 130/143, not 1. |
| `exit 143` | `SIGTERM` terminated the run, including during startup. | Info (user-initiated) | As above. | same row + changelog 1.0.120. |
| `exit 1` | `copilot config` was asked to read an unset key. | Error | Treat the key as unset; the message goes to stderr/non-zero rather than an empty line, so shell `$(...)` capture does not silently get "". | docs `cli-command-reference.md` "Using `copilot config`": "An unset key exits with status `1`." |
| `exit nonzero` | A `-p` run failed from an LLM-backend error — auth failure, quota exhaustion, or a network issue. | Error | Branch on the message in `messages.md`; these are not transient except network issues. | changelog 0.0.354 (2025-11-03): "Exit with nonzero code when `-p` mode fails due to LLM backend errors (auth failures, quota exhaustion, network issues)". |
| `exit nonzero` | A `--share` / `--share-gist` export failed after an otherwise-complete programmatic run. | Error | The transcript was not written; the run itself may have succeeded — check the export error before re-running the whole prompt. | changelog 1.0.71 (2026-07-16): "Prompt mode now exits non-zero when a `--share` or `--share-gist` export fails". |
| `exit nonzero` (also in the JSON final record) | An interrupted prompt-mode run: non-zero status is returned in **both** the process exit code and the `--output-format json` final result record. | Info | JSON consumers can read the status without parsing stderr. | changelog 1.0.107 (2026-11-06): "Interrupted prompt-mode runs now return non-zero exit status in both process and JSON output." |
| refused startup | Non-interactive run whose only credential is a classic `ghp_` PAT. | Error | The CLI refuses to start; see the message text in `messages.md`. | docs `troubleshoot-copilot-cli-auth.md` §Classic PAT rejected ("the CLI refuses to start"). |
| `exit 1` | npm loader wrapper could not resolve a platform package (e.g. musl Linux without `@github/copilot-linuxmusl-*`). | Error | Reinstall with `npm install -g @github/copilot`; this is a packaging failure, not a run failure. | `@github/copilot@1.0.125` `npm-loader.js`: `console.error("GitHub Copilot CLI: no platform package found. Reinstall with \`npm install -g @github/copilot\` to fetch the package for your platform."),process.exit(1)`. |
| `exit 1` | npm loader: native child died from a signal that was **not** forwarded (forwarded set = `SIGINT`, `SIGTERM`, `SIGHUP`, `SIGQUIT`). | Error | The loader writes `GitHub Copilot native binary at <path> was terminated by signal <signal>.` to stderr and exits 1. Distinguish from forwarded signals below. | `@github/copilot@1.0.125` `npm-loader.js`: `x=["SIGINT","SIGTERM","SIGHUP","SIGQUIT"]`; `if(n.signal)throw process.stderr.write(...terminated by signal ${n.signal}.`). |
| `exit 128+N` (shell convention) | npm loader: child was killed by a *forwarded* signal; the loader re-raises that signal on itself (`process.kill(process.pid, n.signal)`), so the shell reports 130/143/129/131. | Info | The signal reaches the wrapper, so `$?` matches a direct-binary run. | `npm-loader.js`: `if(n.signal&&n.forwarded.has(n.signal))return process.kill(process.pid,n.signal),await new Promise(o=>setTimeout(o,100)),128+(u.signals[n.signal]??0)`; `u` is `os.constants`. |
| `exit 0`/`1`-ish edge: loader spawn error | If the native binary cannot be spawned at all (`o.pid === undefined`), the loader resolves `{status:null,signal:null,error}` and `w()` throws; the outer `S().catch(()=>{})` swallows it after the last candidate. | Warning | Do not rely on the wrapper's code for a missing/corrupt binary; treat "no output + exit 0" as suspicious and check stderr. | `npm-loader.js` spawn-error branch and `S().catch(()=>{})`; documented here as an observation of the shipped stub, not a published contract. |

### Exit codes of *shell commands the agent runs*, reported by the CLI

The CLI surfaces child process exit codes in its own UI; these are not the CLI's
own codes, but a harness reading the timeline must classify them.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `137` | A shell command the agent ran was killed by SIGKILL. | Error | Read as command failure, not agent failure. | changelog 1.0.110 (2026-11-12): "Shell commands terminated by a signal report the correct exit status, such as 137 for SIGKILL or 139 for a segmentation fault". |
| `139` | Shell command segfaulted. | Error | As above. | same. |
| `2` (Windows PowerShell hooks) | A hook script exited 2. | Warning | Exit code 2 is treated as a warning or denial rather than a hook failure — do not classify it as "hook crashed". | changelog 1.0.117 (2026-11-27): "PowerShell hooks on Windows preserve native program exit codes, so exit code 2 is treated as warning or denial rather than a hook failure." |
| any (background/detached commands) | Recorded exit code of completed detached shell commands, reported when listing them and in post-turn summaries. | Info | Use it to tell whether a backgrounded command succeeded. | changelog 1.0.123 (2026-12-08) "Copilot reports the recorded exit code when listing completed detached shell commands…"; 1.0.120: "After you stop Autopilot, your next message includes the exit status of background commands that finish afterward". |

## `call` — HTTP statuses the CLI classifies when calling GitHub

Token validation and policy checks produce the following classifications. The
messages that carry them are in `messages.md`.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `401 Unauthorized` | The credential could not be validated (bad/expired token, or network/VPN blocked validation). | Error | Check the reported error and network; a failed token from `COPILOT_GITHUB_TOKEN`/`GH_TOKEN`/`GITHUB_TOKEN` must be replaced or unset **and the CLI restarted** — an env token otherwise keeps overriding the saved login. | docs `how-tos/copilot-cli/set-up-copilot-cli/troubleshoot-copilot-cli-auth.md` rows "Token could not be validated, including 401 Unauthorized" + fix text. |
| `403 Forbidden` / policy denied | Org policy blocks Copilot CLI, or the account lacks a Copilot license. | Error | Check subscription and org/enterprise settings; not retryable without a policy change. | same file, rows "403 Forbidden or policy denied" + "Access denied" section. |
| (no HTTP status) | No usable credential at all. In non-interactive use the CLI refuses with "No authentication information found." | Error | Run `copilot login` or export a token. | same file, "No authentication information found" section. |
| (no HTTP status) | A token whose prefix is `ghp_` (classic PAT). | Error — fatal in non-interactive mode; **warning in interactive mode** | Interactive: the classic PAT is ignored and the session keeps running so another method can be used. Non-interactive: if it is the only credential, the CLI refuses to start. | same file, "Classic Personal Access Tokens rejected" section (interactive warning vs `copilot -p` refusal). |
| GitHub API rate limit (403 body "rate limit") during `copilot update` | Release-API call throttled — common on shared NAT. | Warning | An actionable error message is shown; authenticate release API requests (`copilot update`/`copilot version` do this since 1.0.57) or retry later. | changelog 1.0.57 (2026-06-01): "Actionable error message shown when GitHub API rate limit is hit during `copilot update`" and "`copilot update` and `copilot version` authenticate release API requests to avoid rate limit errors in shared-NAT environments". |
| `429` on GitHub API (statusline items) | The `ci-status` statusline item polls GitHub and can be throttled. | Warning | Back-off is built in (2 min while checks run, 10 min once finished; 1 point per PR lookup instead of 5); registry-policy refresh failures degrade gracefully rather than dropping MCP servers. | changelog 1.0.125 area (1.0.123/1.0.124 entries) — "The ci-status statusline item checks GitHub less often…" and "MCP servers allowed by a recent registry policy stay available when GitHub API rate limits prevent the CLI from refreshing that policy." |
| `429`/rate-limit from the Copilot model backend | Per-model, weekly, integration, session, or generic rate limit. | Warning → auto-switch | With `continueOnAutoMode: true` (default `false`) the CLI switches to auto mode and retries for per-model, weekly, integration, and *generic* Copilot rate limits; it does **not** switch for global rate limits or BYOK providers. Queued messages pause and auto-retry instead of dropping. | docs `cli-config-dir-reference.md` `continueOnAutoMode` row; changelog 1.0.35 (2026-04-23) "Add continueOnAutoMode config option to automatically switch to auto model on rate limit instead of pausing"; 1.0.32 (2026-04-17) "Rate-limited sessions now pause queued messages and automatically retry instead of dropping them"; 1.0.122 "…a Copilot rate limit without a specific code also switches to auto mode". |
| Quota / additional-spend-limit rejection | Weekly or plan quota exhausted; pay-as-you-go additional usage cap reached. | Error (plan limit) | Usage is shown in `/usage` and the exit summary; a friendly message appears when the additional usage limit is reached, and the budget view refreshes after a rejection. | changelog 1.0.64 (2026-06-23) "Show the pay-as-you-go additional usage budget at launch, refresh it after a request is rejected for hitting the additional spend limit, and show a friendly message when the additional usage limit is reached". |
| WebSocket quota / spending-limit errors | The Responses-over-WebSocket path reports quota errors distinctly. | Error | These are reported **without** being retried as server failures — a quota stop must not be mistaken for a flaky 5xx. | changelog 1.0.107 (2026-11-06): "Report WebSocket quota and spending limit errors without retrying them as server failures". |
| SDK auth-token validation failure | An SDK client failed token validation. | Error | The underlying reason (e.g. GitHub API rate limit) is surfaced instead of the generic "Session was not created with authentication info or custom provider". | changelog 1.0.57: "Surface the underlying reason … when SDK auth-token validation fails, instead of the misleading … message." |

## `proto` — statuses of the CLI's own served surface

`copilot --acp` (stdio, default, or TCP with `--port`) and the container/SDK
server (`ghcr.io/github/copilot-cli`, port 4321) serve JSON-RPC over
newline-delimited JSON. The ACP layer itself uses standard JSON-RPC error
semantics; the CLI-specific failure modes are protocol-shaped, not HTTP-shaped.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| NDJSON framing violation (server-side) | A client (or an MCP stdio server) writes non-JSON to the protocol stream. | Error | The server's stdout is reserved for NDJSON in stdio mode; logs must go to stderr. For MCP servers the CLI filters non-JSON frames to stall-proof the handshake. | docs `acp-server.md` transport table ("Standard output: Reserved for the NDJSON protocol stream, so it can't be used for logs or other text"); `cli-command-reference.md` MCP section: "A server that writes logs or error messages to stdout can trigger a parse-error feedback loop that stalls the initialization handshake; the filter prevents this by silently dropping non-JSON frames." |
| `--stdio` + `--port` together | Mutually exclusive transports. | Error | Pass exactly one; the CLI rejects both. | docs `acp-server.md`: "The two modes are mutually exclusive: passing both `--stdio` and `--port` is rejected." |
| stdio transport EOF | The client that spawned `copilot --acp` exits or closes the pipe. | Info | The server shuts down automatically — treat as normal lifecycle, not a crash. | docs `acp-server.md` transport table ("Lifecycle: Tied to the parent process. When the input stream closes … the server shuts down automatically."). |
| TCP listener absent | No `--port` given → stdio mode is inferred and defaulted. | Info | For TCP, pass `--port N` (binds `127.0.0.1` by default). | docs `acp-server.md` "Starting the ACP server". |
| `session/new` with per-session tool/effort params | ACP `session/new` only accepts working directory + MCP servers; tool filters and reasoning effort are fixed by whoever launched the server. | Warning | Do not try to set them per session — configure `--available-tools`, `--excluded-tools`, `--effort` on the server command line instead. | docs `acp-server.md` "Options applied to every session". |
| Unknown/unadvertised slash command over ACP | Command text the server does not recognize is forwarded to the model as an ordinary prompt. | Info | Check the `available_commands_update` notification (full-snapshot list) before invoking; commands that open pickers/UIs (`/diff`, `/resume`, `/theme`, `/settings`, `/login`, `/help`, `/tasks`, `/undo`) never run over ACP. | docs `acp-server.md` "Commands that cannot be used over ACP" + "Discovering available commands". |

## Not established

- **The full internal exit-code table.** Only the codes above are documented
  (130/143/nonzero-on-empty-response, `config` unset-key 1, loader 1, the
  non-zero rows for share-export failure (1.0.71), LLM-backend failure in `-p`
  (0.0.354), and interrupted `-p` runs in JSON output (1.0.107) now have their
  own rows). No single published reference enumerates them, and the binary is a
  Node SEA whose payload is partly compressed, so a strings grep is not
  conclusive.
- **Whether the Copilot CLI ever returns HTTP `402` or enforces a 128-tool cap
  (`RC = 128`), and the CAPI `failKind` taxonomy**
  (`user_global_rate_limited`, `user_weekly_rate_limited`,
  `integration_rate_limited`, `free_quota_exceeded`, `overage_limit_reached`).
  These are established for **Copilot Chat** (the VS Code extension) and are
  documented in `rust/docs/software/copilot-chat/` from its shipped VSIX. For
  *this* client I checked: the full 1.0.125 `changelog.md` (210 versions — no
  entry for any of those strings), the reference/how-to docs (no occurrence),
  and a plaintext grep of the shipped `@github/copilot-linux-x64@1.0.125`
  native binary, which finds e.g. `COPILOT_HOME` and "rate limit" but none of
  the taxonomy strings; because some payload text in that binary is compressed,
  the negative is indicative, not conclusive. Treat those rows as
  Copilot-Chat-only unless re-verified against a CLI artifact.
- **Raw HTTP status on the model path.** The CLI's error taxonomy for model
  calls is presented to users as messages (rate-limit type, retry timing,
  quota), not as a documented HTTP status map. The gateway's own status contract
  is not published in the CLI docs.