# Droid — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Droid (Factory AI) is a closed-source, account-gated
product, so nothing could be read from source. Instead this table is its OWN
statuses from the vendor's first-party documentation, which is unusually specific:

1. The **process exit codes** of the Droid CLI (`droid`, `droid exec`,
   `droid rules check`, `droid mcp auth`, `droid loop`/`work-item`/`analytics`).
2. The **machine-readable failure codes** the CLI prints to stderr.
3. The **HTTP statuses of the Factory API** (`https://api.factory.ai/api/v0/…`),
   read from the API reference's per-operation response tables — an HTTP surface
   Factory serves.
4. The **session/agent execution statuses** (`idle`/`pending`/`running`) and the
   **MCP server statuses** Droid reports.

Evidence: https://docs.factory.ai/droid-cli/cli-reference#exit-codes (and the
surrounding sections), https://docs.factory.ai/api-reference/sessions,
https://docs.factory.ai/harness/mcp. Page copies kept at `~/research/cliref.html`,
`~/research/cliref.txt`, `~/research/sess.html`, `~/research/sess.txt` (fetched
2026-12-14).

## CLI process exit codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | Success. | Info | — | https://docs.factory.ai/droid-cli/cli-reference#exit-codes ("Code 0 Success") |
| `1` | General runtime error. Also: `droid rules check` with invalid rules or failed embedded examples (a *block* preview is still exit 0); `droid mcp auth` "exits with code `1` when any server fails to authenticate and `0` otherwise"; `droid loop`/`droid work-item link`/`droid analytics readiness store` run in a terminal that must run them as tools, or inside a session's shell. | Error | For `rules check` and `mcp auth` the exit code is the documented pass/fail signal for scripts. | cli-reference#exit-codes, #check-permission-rules, #mcp-command-reference, #run-loop-work-item-and-analytics-commands |
| `1` | `--no-telemetry` was requested but "the organization policy known at startup requires telemetry" — the run refuses to start. Checked **once**, as the run starts. With no policy known (e.g. offline, nothing saved) the run starts with telemetry off. A requirement that arrives after the run starts does not stop it. | Error | Remove `--no-telemetry` or change the org policy. | cli-reference (`--no-telemetry` flag row) |
| `1` | `--no-cloud-sync` requested while org policy requires session contents sync — same one-time check semantics. | Error | Remove the flag or change the org policy. | cli-reference (`--no-cloud-sync` flag row) |
| `2` | Invalid CLI arguments/options. | Error | Read the usage message. | cli-reference#exit-codes ("Code 2 Invalid CLI arguments/options") |
| `2` (implied by "invalid CLI arguments") | An `@file` argument that cannot be read, an unknown flag, or a flag/tool field that fails its schema → reported as the `invalid_input` code on stderr (see below). | Error | See `invalid_input`. | cli-reference#run-loop-work-item-and-analytics-commands |

## Machine-readable failure codes (stderr, exit 1)

Documented for `droid loop`, `droid work-item link` and `droid analytics`, with the shape
`{"ok": true, "data": {...}}` on stdout for success, and
`{"ok": false, "code": "...", "error": "...", "details": {...}}` on stderr for failure:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `invalid_input` | The command line could not be parsed: unknown flag, unreadable `@file`, a flag or tool field that failed its schema, or `loop_resume` given a loop that is not paused. | Error | Fix the arguments. | cli-reference (code table) |
| `not_found` | The loop ID matched no loop in this session, or `loop_pause`/`loop_resume` was given a cancelled or expired loop. | Error | List the session's loops. | same |
| `unavailable` | The command needs a session, this machine cannot schedule loops, or session contents sync is off. | Error | Run inside a session / enable sync. | same |
| `permission_denied` | A permission rule or the sandbox denied a file the command writes (e.g. the report `droid analytics effectiveness render` saves). | Error | Adjust the rule; not a bug. | same |
| `in_process_command` | A session's shell ran the command, or a terminal ran a command that only runs as a tool. `details.tool` and `details.scriptPath` name the tool to call instead. | Error | Call the named tool. | same |
| `request_failed` | The local daemon or Droid refused a request the command made. "When Droid answered, `status` carries its HTTP status." | Error | Escalate using the carried HTTP status. | same |
| unknown-command | A command group that is not enabled for your organization. | Error | Ask the org admin to enable it. | same |
| plain text | A failure while Droid starts, "such as a settings file it cannot read", can print a plain-text error instead of the JSON envelope. | Error | Read stderr as text in that case. | same |

## Factory API — HTTP statuses (`api.factory.ai`)

Read from the per-operation response tables of the API reference. The error envelope is
`{detail, status, title, metadata, requestId, code?, displayToUser?, error?}` where
`detail` is the human-readable message, `code` is a "stable machine-readable error code,
when one applies", `displayToUser` is "true when `detail` is curated copy that is safe to
show users", and `error` repeats the same fields "for clients that only read `body.error`".
One endpoint (415) uses a different shape: `{message, errors[]}`.

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success (sessions, messages, workstreams, elicitations, computer lists, environments). | Info | — | sess.txt: `200 Response for status 200 application/json …` |
| `201` | Created — `POST /api/v0/sessions` returns `{sessionId, computerId, messageId}`; `POST /api/v0/sessions/{id}/messages` and workstream creation also return 201. | Info | Use the returned ids. | sess.txt `201` blocks |
| `204` | No response body (delete a session, delete workstreams, etc.). | Info | — | sess.txt `204 Response for status 204 No response body.` |
| `400` | Bad request. Second documented variant is `{message: "Request validation error", errors: [...]}`. | Error | Fix the request; `detail` names the cause. | sess.txt `400` variants |
| `401` | Unauthenticated / bad bearer token. | Error | Re-auth (`FACTORY_API_KEY` / `FACTORY_BEARER_TOKEN`). | sess.txt `401` |
| `402` | Out of credits / payment required. | Error | Top up; do not retry. | sess.txt `402` |
| `403` | Forbidden. Documented cases include: the `X-Factory-Org-Id` header names a sub-organization the user cannot access ("without it, the request acts in the user's root organization, or is rejected with 403 when the user cannot access the root organization"; "API keys always act in their own organization and ignore this header"). | Error | Fix the org header / membership. | sess.txt `403`; `X-Factory-Org-Id` parameter description |
| `404` | Not found. | Error | Check the id and the organization. | sess.txt `404` |
| `409` | Conflict. | Error | Resolve the state. | sess.txt `409` |
| `413` | Payload too large. | Error | Shrink the request. | sess.txt `413` |
| `415` | Unsupported media type — `{message: "Request validation error", errors: [...]}`. | Error | Fix content-type/body. | sess.txt `415` |
| `424` | Failed dependency. | Error/retryable | Retry; then read `detail`. | sess.txt `424` |
| `429` | Rate limited. | Warning | Back off. | sess.txt `429` |
| `451` | Unavailable for legal reasons. | Error | Do not retry. | sess.txt `451` |
| `500` | Internal server error. | Error/retryable | Retry with backoff. | sess.txt `500` |
| `503` | Service unavailable. Also returned by the sessions list when "older storage that cannot apply this filter returns 503, never an unfiltered list" (the `sessionIds` filter). | Warning | Retry; for the 503-on-storage case, drop the filter. | sess.txt `503`; `sessionIds` parameter description |
| `504` | Gateway timeout. | Warning | Retry. | sess.txt `504` |

## Session execution statuses (agent state, not HTTP)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `idle` | The session is not running. | Info | Safe to read/resume. | sess.txt: `status string required Current session execution status Allowed values idle pending running` |
| `pending` | A message has been submitted and a turn is queued. | Info | Wait. | same |
| `running` | The agent is executing. | Info | Do not double-submit. | same |
| `idle` (computer-listed sessions) | Rows listed with `computerId` "record no run state, so every row reports `status` `idle`"; read a session with `GET /api/v0/sessions/{sessionId}?computerId=` for whether it is running. | Warning (misleading) | Never infer run state from a computer-scoped list row. | sess.txt: list-sessions description |
| `recipientDroidStatus` | "The recipient's agent status before this message was submitted: idle means the message starts a turn" (enum `idle`/`pending`/`running`). | Info | Diagnostic for message submission. | sess.txt: `POST …/messages` response |
| `unknown` (computer status) | In `droid computer list` human output, "An unknown status appears as `unknown` in the human table." | Warning | Treat as unknown, not as inactive. | cli-reference (Read the human output) |
| workstream `status` | "What the orchestrator is doing; `null` for a status this version does not name." | Info | Handle `null`. | sess.txt: workstreams list |

## MCP server statuses (reported by `droid mcp list` / `/mcp`)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `connected` | The server is up and its tools are available. | Info | — | https://docs.factory.ai/harness/mcp ("Each server reports its current status: connected, connecting, needs authentication, or failed") |
| `connecting` | The connection is being established. | Info | Wait. | same |
| `needs authentication` | The server requires OAuth; shown until the browser sign-in finishes (`droid mcp auth` or `/mcp`). | Warning | Complete OAuth; in `droid mcp auth` press Esc to skip or Ctrl+C to stop. | same |
| `failed` | The server failed to start or connect. | Error | Check command/URL/env/headers. | same |

## Other documented statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `X-Factory-Org-Id` rejection | Acting in a sub-organization the caller cannot access → 403. | Error | Omit the header to act in the root org (if allowed). | sess.txt parameter description |
| permission-prompt options | The option a session settled a permission prompt with: `proceed_once`, `proceed_always`, `proceed_always_file`, `proceed_auto_run`, `proceed_auto_run_low`, `proceed_auto_run_medium`, `proceed_auto_run_high`, `proceed_new_session`, `proceed_new_session_low`, `proceed_new_session_medium`, `proceed_new_session_high`. | Info | These are the only documented outcomes of an approval; map them in a port. | sess.txt: `selectedOption` enum |
| `factoryTier` lookup failure | When a system-managed settings file is present, "the `factoryTier` signal is still queried from the Factory API on a best-effort basis (failures are non-fatal)". | Warning | Ignore. | https://docs.factory.ai/enterprise/hierarchical-settings-and-org-control#system-managed-settings-file |
| org-settings fetch (15s) | A `droid exec` run waits up to **15 seconds** for Factory's org settings before the first turn; on error/timeout it continues from the last saved copy, or with no org settings at all. | Warning | Do not treat a slow org-settings call as a failed run. | same page, #when-factory-cannot-be-reached |
| provider lock | `providerLock` (session setting) ∈ `anthropic`, `openai`, `generic-chat-completion-api`, `factory`, `google`, `xai`, `bedrock-converse`; `apiProviderLock` ∈ `bedrock`, `anthropic`, `vertex_anthropic`, `bedrock_anthropic`, `bedrock_converse`, `bedrock_openai`, `openai`, `azure_openai`, `azure_anthropic`, `google`, `xai`, `mistral`, `fireworks`, `baseten`, `together`, `snowflake`, `databricks`. | Info | These are the only lockable provider identities in a session record. | sess.txt: sessionSettings enums |

## Not established

- Droid's own exit code for a **model/provider failure** (a 401/429/5xx from an upstream
  provider) is not documented; the reference only names "general runtime error" for code 1.
- Droid does not publish its internal retry count, backoff, or per-request timeouts for model
  calls.
- The `code` values (stable machine-readable error codes) of the API envelope are not enumerated
  anywhere; the field is documented but its vocabulary is not.
- Droid's stdout/stderr message text for CLI failures is not published verbatim (see
  messages.md).
- No live run of `droid` and no API probe were performed from this host (no account), so every
  row above is read from documentation rather than observed.