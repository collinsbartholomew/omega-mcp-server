# Amp — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** Amp is closed source, so the message inventory is the
**literal strings the vendor publishes in its own documentation** — the API
reference's per-status error descriptions (which are rendered to callers inside
the `{"error": "..."}` envelope), the settings/CLI documentation's quoted UI
strings, and the `--stream-json` message schema. Everything below is quoted from
ampcode.com as fetched on 2026-12-14; a message that appears nowhere in the
documentation is listed under "Not established", not invented.

Sources: https://ampcode.com/api/external (rendered from
`https://ampcode.com/api/v2/openapi.json`), https://ampcode.com/docs/cli/settings,
…/docs/cli/execute-mode, …/docs/cli/streaming-json, …/docs/cli/runners,
…/docs/customize/mcp, …/docs/customize/model-routing.

## API error envelope

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| any 4xx/5xx | `{"error": "<message describing what went wrong>"}` — the `v2.ErrorResponse` schema, with `error` required. | The only documented error body shape for the Amp External API. | Read `error` verbatim; do not parse for sub-codes, there are none. | OpenAPI `components.schemas.v2.ErrorResponse`; ampcode.com/api/external |

## Amp External API error strings (verbatim per-status text)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 401 | `Unauthorized` / `Unauthorized - authentication required` / `Unauthorized, or a credential other than a Sign in with Amp access token` / `Unauthorized, or the credential is not a Sign in with Amp access token` / `Unauthorized, or a credential this operation does not accept` | Bad, missing, expired, revoked or wrong-scheme credential. An expired/revoked/disabled PAT is documented as 401. | Re-issue; check the accepted auth scheme for the operation. | ampcode.com/api/external (per-operation `401` descriptions) |
| 402 | `The token owner is out of credits` (thread endpoints) · `The user is out of credits` (inference endpoints) | Credits exhausted. | Top up; do not retry. | OpenAPI `402` descriptions |
| 403 | `Forbidden` · `Forbidden: missing client scope(s)` · `Forbidden: missing scope(s), or a Sign in with Amp application or user without access` · `Forbidden: missing amp.api:threads.meta:write, an application or user without access to threads, or a thread the user does not own` · `Forbidden: missing amp.api:threads:write, a Sign in with Amp application or user without access, the requested model is disabled by workspace policy, the requested orb provider or orb type is unavailable or not allowed for this account or workspace, the token owner cannot add threads to the Space, a service account's multiplayer setting conflicts with the Space or requested visibility, or a workspace…` · `Forbidden: missing amp.inference:run, or the application creator does not have access` · `Forbidden: missing token scope` · `Forbidden: missing token scope or project permission` · `Missing scope, grant, or repository permission` · `Forbidden: missing scope(s) or restricted configuration` · `Forbidden: missing scope(s), or the user may not view the member list of this workspace` | Scope, policy or permission failure. The text names the exact scope. | Grant the scope / relax the policy. | ampcode.com/api/external (per-operation `403` descriptions) |
| 404 | `Thread not found, or the credential cannot read it` · `Thread not found, or usage data not available` · `Project not found, or the signed-in user cannot read it` · `Project or Space not found, the token owner cannot use the project or see the Space, or it is outside the token's workspace…` · `Project or ref not found` · `Project, ref, or path not found` · `Workspace entitlement not found` · `Workspace group not found` · `Workspace model provider key not found` · `Workspace not found` | Object missing, out of scope, or hidden. | Check the workspace scoping of the token before assuming absence. | OpenAPI `404` descriptions |
| 409 | `The thread is archived` · `Workspace entitlement conflict` · `Workspace group name already exists` | State conflict. | Unarchive / rename. | OpenAPI `409` descriptions |
| 413 | `File exceeds 1 MiB` | Repository file too large. | Fetch another way. | OpenAPI `413` |
| 422 | `A repository path exceeds the matching work limit` | Search too broad. | Narrow the query. | OpenAPI `422` |
| 429 | `Rate limited` · `The token owner created more than 100 threads in the current minute` · `The token owner posted more than 100 messages in the current minute` | Per-token-owner per-minute limits (100 threads, 100 messages). | Wait a minute. | OpenAPI `429` descriptions |
| 500 | `Internal server error` | Amp-side failure. | Retry with backoff. | OpenAPI `500` |
| 502 | `Repository pagination unavailable` · `The model provider failed` | Upstream (repository or model provider) failure. | Retry. | OpenAPI `502` |
| 400 | `Invalid query parameters` · `Invalid query or cursor` · `Invalid query, path, or cursor` · `Invalid request body` · `Invalid entitlement ID parameter` · `Invalid group ID parameter` · `Invalid key ID parameter` · `Invalid project ID` · `Invalid thread ID` · `Invalid thread ID or query parameters` · `Invalid thread ID or request body` · `Invalid workspace ID or query parameters` · `Invalid form, or audio the model rejected` · `Invalid request body, no change requested, or a change the thread does not allow` · `Invalid request body, a model, agent mode, reasoning effort, speed, visibility, label, orb provider, or orb size that cannot be used, or a spaceID that is not a Space, is archived, or belongs to a different workspace than the project or thread` · `Invalid request body, or a model or reasoning effort the user cannot use` · `Invalid request body, or a state the model rejected` · `Invalid request body, or input the model rejected` · `Invalid request body, key ID parameter, or secret header name` · `Invalid request body, no change requested…` | Malformed request or an unusable model/mode/effort/speed/visibility/label/orb choice. | Fix the field the string names. | OpenAPI `400` descriptions |
| 200/202 semantics | `Message accepted; the agent answers it now, or after its current turn` | Posted message is queued, not answered inline. | Poll the thread. | OpenAPI `202` |

## `--stream-json` messages (documented schema, verbatim fields)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `system`/`init` | `{"type":"system","subtype":"init","cwd":"…","session_id":"T-…","tools":["Bash","create_file",…],"mcp_servers":[{"name":"postgres","status":"connected"}],"agent_mode":"…","subagents":[{"tool_use_id":"…","description":"…"}]}` | First message of a conversation; lists tools, MCP servers with status, the agent mode, and any background subagents still running when this process attached. | Read `mcp_servers[].status` before assuming a tool exists. | ampcode.com/docs/cli/streaming-json |
| `assistant` | `{"type":"assistant","message":{"type":"message","role":"assistant","content":[{"type":"text","text":"8"}],"stop_reason":"end_turn","usage":{"input_tokens":10,"cache_creation_input_tokens":16256,"cache_read_input_tokens":0,"output_tokens":99,"max_tokens":968000,"service_tier":"standard"}},…}` | One assistant message; `stop_reason` is one of `end_turn`, `max_tokens`, `stop_sequence`, `tool_use`, `pause_turn`, `refusal`, or `null`. `service_tier` is `standard` or `enterprise`. | Route on `stop_reason`; `max_tokens` here is the *model's* window as reported by Amp. | same |
| `user` (tool result) | `{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_…","content":"[\"index.js\", \"README.md\"] ","is_error":false}]},…}` | A tool result echoed back; `is_error` flags a failed tool. | Check `is_error` before treating the result as data. | same |
| `user` (subagent end marker) | `subagent_tool_use_id` set on a `user` message | Marks the message that reports a single background subagent's end. | Correlate by `tool_use_id`. | same |
| `system`/`subagent_finished` | `{"type":"system","subtype":"subagent_finished","tool_use_id":"…","status":"completed","session_id":"…"}` with status `completed`/`failed`/`cancelled` | A background subagent (Task with `mode:"async"`) stopped. | A `failed`/`cancelled` subagent does not fail the parent run. | same |
| `result` (success) | `{"type":"result","subtype":"success","duration_ms":5400,"is_error":false,"num_turns":1,"result":"8","session_id":"…","usage":{…},"permission_denials":[]}` | The only message that signals the run is over. `permission_denials` lists denied tool permissions. | Treat this as the terminal message. | same; also `duration_api_ms` optional |
| `result` (failure) | `{"type":"result","subtype":"error_during_execution","duration_ms":…,"is_error":true,"num_turns":…,"error":"…","session_id":"…"}` (also `subtype:"error_max_turns"`) | The failed-run terminal message; carries `error` instead of `result`. | Map to exit 1. | same; execute-mode page |
| `system` error | `{"type":"system","subtype":"error_max_turns","error":"…","session_id":"…"}` or `subtype:"error_during_execution"` | A system-level error message. | Read `error`. | same |
| input mode | `{"type":"user","steer":true,"message":{"role":"user","content":[{"type":"text","text":"…"}]}}` | `--stream-json-input` message; `steer:true` makes Amp handle a queued message at the next interruption point. | Use `steer` to interrupt politely. | same (Streaming JSON Input) |
| input image block | `{"type":"user","message":{…"content":[{"type":"image","source_path":"file:///…","source":{"type":"base64","media_type":"image/png","data":"…"}}]}}` | Image input; `source_path` optional; declared `media_type` must match the decoded bytes. Accepted as input, **omitted from streamed `user` messages on stdout** so the output stays Claude-Code compatible. | Don't rely on images appearing in output. | same |

## UI / CLI strings quoted in the docs

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| MCP approval (orbs) | `Allow Once` · `Always Allow for Me` · `Always Allow for Workspace` | The three approval choices for a workspace MCP server in an orb; a multiplayer thread offers only `Allow Once`. | Approve deliberately; "Always" choices are stored with your account and re-asked when the server's configuration changes. | ampcode.com/docs/customize/mcp#mcp-trust |
| MCP trust | `awaiting approval` (shown in `amp mcp doctor`) | A workspace `.amp/settings.json` server that has not been approved. | `amp mcp approve <server>`. | same |
| ID token misuse | `` `${amp:id-token}` requires an Amp orb. `` | `${amp:id-token}` used outside an orb (also rejected in URLs and in a local server's command/args/env). | Only use it in headers of HTTPS servers inside an orb. | ampcode.com/docs/customize/mcp#mcp-amp-id-tokens |
| multiplayer badge | `Not in Multiplayer` | A server whose **Use in Multiplayer Threads** is off; its tools cannot be used in that thread while multiplayer is on, including by the thread owner. | Turn the setting on, or end multiplayer. | same (Privacy in Multiplayer Threads) |
| managed settings view | `settings: show managed` (command-palette command) | Lists each managed key, its value, and whether it replaces or merges with a local value. | Run it to see what the workspace controls. | ampcode.com/docs/cli/settings#managed-settings |
| tool policy names | `Allow` · `Ask First` · `Disabled` | The per-tool policy for a remote MCP server. `Ask First` cannot be set off for a tool whose `_meta` has `"anthropic/requiresUserInteraction": true`; `amp.tools.disable` does **not** apply to remote definitions. | Choose a policy per tool. | ampcode.com/docs/customize/mcp#controlling-remote-tools |
| runner commands (quoted as commands, not errors) | `amp config model-providers list`, `… set-priority <id> 0`, `… test <id>`, `… check-access --provider-model <provider/model>`, `… activate <id>`, `… deactivate <id>` (warning: the CLI asks for `--yes` before deactivating a subscription) | The model-routing CLI surface. | Use these to drive routing from a script. | ampcode.com/docs/customize/model-routing |
| Block Amp-Billed Inference failure | "A request that no connection serves fails with a message that says the workspace requires a connection and where to add one, instead of using Amp credits." (paraphrased in the docs, not quoted verbatim) | A workspace has blocked Amp-billed inference and no connection covers the request. | Add a connection covering that model. | same#block-amp-billed-inference |
| model-mapping warning | "The connection form and `show` report nonblocking warnings about a mapping, for example a line that names a model the provider does not offer or an option the provider requires for it. A warning does not stop the connection from being saved or used." | Non-fatal mapping warning. | Safe to ignore, but the model may fail at call time. | same#model-mappings |

## Not established

- **Amp's CLI does not publish its own stderr/stdout messages.** `amp --help`, `amp login`
  failure text, `amp mcp doctor`'s per-server diagnostics text, `amp config` error text, and
  the "message that says the workspace requires a connection" are all described in prose but
  never quoted verbatim. Nothing in this table is reconstructed for them.
- No verbatim message text for provider-originated errors: Amp makes model requests from its
  own servers, so the caller sees Amp's own wording, which is unpublished.
- No live run of `amp` was performed from this host (no account), so nothing above is an
  observed capture.