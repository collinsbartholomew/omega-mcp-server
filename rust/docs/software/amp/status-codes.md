# Amp — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Amp (ampcode.com, Sourcegraph) is a closed-source,
account-gated product, so nothing could be read from source. Instead this table is
its OWN statuses from the vendor's first-party published artefacts, which are
unusually complete:

1. The **process exit statuses** documented for the CLI's execute mode
   (`amp -x` / `--execute`).
2. The **HTTP statuses of the Amp External API** (`https://ampcode.com/api/v2`),
   taken from Amp's published OpenAPI 3.0 document
   (`https://ampcode.com/api/v2/openapi.json`, 43 paths on the 2026-12-17 fetch) and
   the API reference page.
   This is an HTTP surface Amp *serves*, so every code below is first-party.
3. The **statuses Amp surfaces for MCP servers** in its `--stream-json` `init`
   message, and the connection/authentication failures it documents for its
   Amp-ID-token and workload-identity schemes.

Evidence: doc URLs below, plus the OpenAPI JSON and the CLI settings JSON Schema -
both public, both re-fetched on 2026-12-17 and vendored unmodified into
`rust/configs/fixtures/amp/` (`openapi.json`, 452,869 bytes, sha256 in the file
header - the 2026-12-14 read recorded 445,843 bytes and 42 paths, so the rows below
carry the 2026-12-17 numbers and the fixture README records the drift;
`cli-settings.schema.json`, 9,688 bytes).

## CLI process exit status (execute mode)

Documented verbatim at https://ampcode.com/docs/cli/execute-mode ("Exit Status"):

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | The agent finished its turn in `-x` / `--execute` mode. | Info | Treat the run as complete. | ampcode.com/docs/cli/execute-mode#exit-status |
| `1` | The run failed: **Amp cannot be reached**, the agent stopped on an error after its automatic retries, **a tool call needs approval**, or the process received **SIGINT/SIGTERM**. | Error | In CI, distinguish "needs approval" from "network": both are exit 1, so also read the final `result` message. | same |
| `0` | `-ox` (run in an orb) **without** `--stream-json`: exits 0 as soon as the orb thread starts, because the CLI does not wait for the agent. | Info (misleading) | A 0 here means "thread started", not "work done". Poll the thread or use `--stream-json`. | same |
| `0`/`1` | `--executor runner:<id>` with `-x`: prints the thread URL and exits while the agent keeps working on the runner — same "exit ≠ done" semantics as `-ox`. | Info | Same. | same |

## Amp External API — HTTP statuses (first-party, from the OpenAPI document)

All are documented per-operation in Amp's published OpenAPI spec. The envelope for
errors is the `v2.ErrorResponse` schema: `{"error": "<message describing what went
wrong>"}` (`error` is required).

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success (also streamed responses: `A stream of thread list events`, `Diff`, `File or directory contents`, `Search results`). | Info | — | rust/configs/fixtures/amp/openapi.json (`paths.*.responses.200` descriptions) |
| `201` | Created — `Thread created`, `Workspace entitlement created`, `Workspace group created`, `Workspace model provider key created`. | Info | — | rust/configs/fixtures/amp/openapi.json (`201` response descriptions) |
| `202` | `Message accepted; the agent answers it now, or after its current turn` — `POST /threads/{threadID}/messages`. | Info | Do not assume the reply is in this response. | rust/configs/fixtures/amp/openapi.json (`202`) |
| `204` | No content: the documented descriptions are "Thread successfully deleted", "The thread was updated", "The thread was marked" (thread deleted/updated/marked read-or-unread; entitlement/group/model-provider key deleted). | Info | — | rust/configs/fixtures/amp/openapi.json (`204` response descriptions) |
| `400` | Invalid input. Documented variants: `Invalid query parameters` / `Invalid query or cursor` (threads, repository search), `Invalid request body`, `Invalid entitlement ID parameter`, `Invalid group ID parameter`, `Invalid key ID parameter`, `Invalid project ID`, `Invalid thread ID`, `Invalid workspace ID or query parameters`, `Invalid query, path, or cursor`, `Invalid form, or audio the model rejected` (transcriptions), `Invalid request body, no change requested, or a change the thread does not allow`, `Invalid request body, a model, agent mode, reasoning effort, speed, visibility, label, orb provider, or orb size that cannot be used, or a spaceID that is not a Space, is archived, or belongs to a different workspace…`. Also: `project` not found in the workspace on thread listing; unknown thread `fields` names. | Error | Fix the request; the `error` string names the field. | rust/configs/fixtures/amp/openapi.json (`400` response descriptions) (per operation) |
| `401` | `Unauthorized` / `Unauthorized - authentication required` / `Unauthorized, or a credential other than a Sign in with Amp access token` / `Unauthorized, or the credential is not a Sign in with Amp access token` / `Unauthorized, or a credential this operation does not accept`. The API docs add: **an expired, revoked, or disabled personal access token returns 401**. | Error | Re-issue the credential; check which auth scheme the operation accepts. | rust/configs/fixtures/amp/openapi.json (`401` response descriptions); ampcode.com/api/external (Personal Access Token → Git section) |
| `402` | Out of credits: `The token owner is out of credits` (threads) or `The user is out of credits` (inference endpoints). | Error | Top up credits; do not retry. | rust/configs/fixtures/amp/openapi.json (`402` response descriptions) |
| `403` | Forbidden, always with the reason. Documented variants include: `Forbidden: missing client scope(s)` (on most CRUD), `Forbidden: missing scope(s), or a Sign in with Amp application or user without access`, `Forbidden: missing amp.api:threads.meta:write …`, `Forbidden: missing amp.api:threads:write, … the requested model is disabled by workspace policy, the requested orb provider or orb type is unavailable or not allowed…`, `Forbidden: missing amp.inference:run, or the application creator does not have access`, `Forbidden: missing token scope`, `Forbidden: missing token scope or project permission`, `Missing scope, grant, or repository permission`, and `Forbidden: missing scope(s) or restricted configuration` on model-provider keys. A **missing Git scope** on a PAT also returns 403. | Error | Grant the named scope; the string says which. | rust/configs/fixtures/amp/openapi.json (`403` response descriptions); API reference (Git: "A missing scope returns `403`") |
| `404` | Not found or not visible. Documented variants: `Thread not found, or the credential cannot read it`, `Thread not found, or usage data not available`, `Project not found, or the signed-in user cannot read it`, `Project or Space not found…`, `Project or ref not found`, `Project, ref, or path not found`, `Workspace entitlement not found`, `Workspace group not found`, `Workspace model provider key not found`, `Workspace not found`. A workspace-scoped PAT returns **404 for personal or other-workspace resources, and 403 if the owner is no longer a member**. | Error | Check scoping before assuming the object is absent. | rust/configs/fixtures/amp/openapi.json (`404` response descriptions); API reference (Workspace scoping) |
| `409` | Conflict: `The thread is archived` (posting a message), `Workspace entitlement conflict`, `Workspace group name already exists`. | Error | Unarchive, rename, or change the entitlement. | rust/configs/fixtures/amp/openapi.json (`409` response descriptions) |
| `413` | `File exceeds 1 MiB` — repository contents endpoint. | Error | Read the file another way. | rust/configs/fixtures/amp/openapi.json (`413`) |
| `422` | `A repository path exceeds the matching work limit` — repository search endpoints. | Error | Narrow the search. | rust/configs/fixtures/amp/openapi.json (`422`) |
| `429` | Rate limited, with two documented limits: `The token owner created more than 100 threads in the current minute` (POST /threads) and `The token owner posted more than 100 messages in the current minute` (POST /threads/{id}/messages), plus plain `Rate limited` on the `/inference` endpoints. | Warning | Back off at least a minute; the per-minute counters are per token owner. | rust/configs/fixtures/amp/openapi.json (`429` response descriptions) |
| `500` | `Internal server error` (present on 55 of 43 paths' operations, 2026-12-17 fetch; the 2026-12-14 read recorded 54 of 42). | Error/retryable | Retry with backoff. | rust/configs/fixtures/amp/openapi.json (`500` response descriptions) |
| `502` | `Repository pagination unavailable` (repository endpoints) and `The model provider failed` (inference endpoints). | Error/retryable | Retry; for inference it is the upstream provider, not Amp. | rust/configs/fixtures/amp/openapi.json (`502` response descriptions) |

## Statuses Amp surfaces for MCP servers (`--stream-json` `init`)

From the documented `StreamJSONMessage` schema at
https://ampcode.com/docs/cli/streaming-json — each entry of `mcp_servers[]` carries
`{name, status}`:

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `connected` | The MCP server is up and its tools are available. | Info | — | ampcode.com/docs/cli/streaming-json (mcp_servers status enum; example shows `{"name":"postgres","status":"connected"}`) |
| `awaiting-approval` | A workspace `.amp/settings.json` MCP server has not been approved yet (`awaiting approval` in `amp mcp doctor`). | Warning | `amp mcp approve <server>`; approve in the orb dialog (Allow Once / Always Allow for Me / Always Allow for Workspace). | streaming-json schema; ampcode.com/docs/customize/mcp#mcp-trust |
| `authenticating` | OAuth sign-in is in progress. | Info | Complete the browser flow. | streaming-json schema |
| `connecting` | The server is being started/connected. | Info | Wait. | streaming-json schema |
| `reconnecting` | The connection dropped and Amp is retrying. | Warning | Wait. | streaming-json schema |
| `denied` | The server's approval was denied. | Error | Approve it or remove it. | streaming-json schema |
| `failed` | The server failed to start or connect. | Error | Check command/url/env; `amp mcp doctor`. | streaming-json schema |
| `blocked-by-registry` | An enterprise MCP-registry allowlist blocked the server. | Error | Ask the workspace admin to allowlist it. | streaming-json schema; ampcode.com/docs/enterprise/mcp-registry-allowlist |

## Remote-MCP authentication failures (documented)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| HTTP `401` while connecting with an `${amp:id-token}` header | **The connection fails and Amp does not retry it** (documented explicitly). | Error | Fix the server's token verification; do not rely on Amp retrying. | ampcode.com/docs/customize/mcp#mcp-amp-id-token |
| token exchange failure (ID token / workload identity) | **Amp retries the connection.** | Warning | Wait; the token is re-minted. | same |
| server returns a provider-unsupported notice | `amp mcp remote add` "prints the provider's notice and does not add the definition". | Warning | Use a different auth type. | ampcode.com/docs/customize/mcp (Remote MCP Definitions) |

## Other documented statuses

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `--stream-json` `result` `subtype: "success"` / `"error_during_execution"` / `"error_max_turns"` | The run-level outcome carried on the last JSON line; `is_error` is `false` only for `success`. | Info / Error | Map `error_during_execution` and `error_max_turns` to exit 1. | ampcode.com/docs/cli/streaming-json (schema); execute-mode page ("With `--stream-json`, the last line of a failed run is a `result` message with `is_error: true`") |
| `system` `subtype: "error_max_turns"` / `"error_during_execution"` | A system error message carrying `{type:"system", subtype, error, session_id}`. | Error | Read `error`. | streaming-json schema |
| background subagent `status: "completed" / "failed" / "cancelled"` | Reported on `system` `subtype: "subagent_finished"` with the starting `tool_use_id`. | Info / Warning / Warning | A `failed` or `cancelled` subagent does not fail the parent run by itself. | streaming-json schema |
| `context-server_timeout`-equivalent (Amp) | Not published. | — | See Not established. | — |
| runner desktop restart cap | If the Linux virtual desktop **stops four times within five minutes**, the runner stops restarting it and reports it unavailable until the runner restarts. | Error | Restart the runner. | ampcode.com/docs/cli/runners (Linux Details) |
| runner discovery cap | Directory discovery **serves at most 500 checkouts**; past that, main checkouts take precedence over linked worktrees. | Warning | Use `--discover-exclude` or `amp runner dirs add`. | ampcode.com/docs/cli/runners (Serve Multiple Directories) |
| runner without served directories | While the runner serves no directories it does not register with Amp, so it does not appear when creating a thread; requests that omit or target an unserved directory are rejected. | Warning | Add a directory. | same (Serve Only Selected Directories) |
| Windows runner portals | `amp orb service` and `amp orb portal` stop with a message on Windows runners (portals unsupported). | Error | Use another OS for portals. | ampcode.com/docs/cli/runners (Portals on Your Runner) |
| runner missing tmux | The runner **warns at startup** when it cannot find tmux (required for `--remote-control-terminal`). | Warning | `brew install tmux`. | same (See and Control the Runner's Desktop) |
| runner desktop start failure | With `AMP_DESKTOP_WLR_RENDERER` set, if the renderer cannot start the desktop **fails to start instead of falling back to software**. | Error | Unset the variable. | same (Linux Details) |

## Not established

- Amp's CLI is not open source and publishes no full exit-code table: only `0` and `1` for
  execute mode are documented, and no exit codes for `amp login`, `amp mcp`, `amp config`,
  `amp version`, `amp runner`, `amp orb`, or `amp update`.
- Amp's own stderr messages are not published (see messages.md), so exit `1` cannot be mapped
  to a specific string from documentation.
- Amp makes model requests **from its own servers**, so any per-provider HTTP status (401/429/…)
  is observed on Amp's side; Amp publishes no mapping from provider status to its own
  behaviour. The only documented statement is that `Check Access` reports providers that answer
  an invalid key with an HTTP 200 body containing an error as failures (ampcode.com/docs/customize/model-routing).
- No live probe of `https://ampcode.com/api/v2` was run from this host (all endpoints require a
  workspace credential), so every API row is read from the published OpenAPI document rather
  than observed.
- The number of "automatic retries" before the agent stops is not published.