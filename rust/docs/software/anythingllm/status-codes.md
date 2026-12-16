# AnythingLLM — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** AnythingLLM is a self-hosted Express server (plus a Node
"collector" worker and a Python-free stack), so its own statuses are the **HTTP status
codes it serves** from its Express routers and the API-key middleware. There is no
error-code *enumeration* in the codebase; failures are returned as
`{ success: false, error: "<literal>" }` bodies or bare `sendStatus(n)`. The one
high-frequency quirk that matters for routing is that **most business failures return
HTTP 200** — the failure is in the body, not the status.

## Process exit codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `0` | `server/utils/helpers/index.js` exits 0 when run as a helper script rather than the server | Info | Not a provider signal | `server/utils/helpers/index.js:20` |
| `1` | `server/jobs/embedding-worker.js` exits 1 on worker failure and on the `server/prisma/migrate.js` / `server/prisma/seed.js` failure paths | Error | Check the logs; migration/seed failed | `server/jobs/embedding-worker.js:173, 184`; `server/prisma/migrate.js:113`; `server/prisma/seed.js:26` |

## HTTP status histogram (whole `server/endpoints` tree)

Extracted by grepping every `response.status(N)` call in `server/endpoints`:

| Status/Code | Occurrences | Meaning | Info / Warning / Error | Evidence |
|---|---|---|---|---|
| `200` | 276 | Success **and most business failures** (e.g. `{ success: false, error }`) | Info in the body only | `grep -rho "response\.status([0-9]*)" server/endpoints \| sort \| uniq -c` |
| `500` | 114 | Unhandled server error; usually `response.status(500).json({ success: false, error })` or a bare `.end()` | Error | same grep |
| `400` | 80 | Bad request / validation | Error | same grep |
| `404` | 23 | Resource not found | Error | same grep |
| `403` | 7 | Forbidden / unauthorized (incl. all API-key denials) | Error | same grep |
| `401` | 5 | Unauthorized (route-level, not the key middleware) | Error | same grep |
| `201` | 3 | Created | Info | same grep |

## API-key authentication (`/api/v1/*` developer API)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `403` `{"error":"No valid api key found."}` | No `Authorization: Bearer <key>` header present | Error | Send a bearer token | `server/utils/middleware/validApiKey.js:15-19, 33-37` |
| `503` `{"error":"Could not validate the API key right now. Please try again."}` + `Retry-After: 5` | `ApiKey.getBySecret()` **threw** (DB failure) — note this is a *lookup failure*, not a bad key | Error | Retry after 5 s; the key may be valid | `server/utils/middleware/validApiKey.js:23-30` |
| `403` `{"error":"No valid api key found."}` | Key looked up but not found | Error | Fix the key | `server/utils/middleware/validApiKey.js:32-37` |
| `403` `This api key's scopes do not permit access to this endpoint.` | The route's required scope is not held by the key | Error | Use a key with the right scope | `server/utils/middleware/apiKeyScopes.js:428-431` |
| `403` `This api key is not permitted to access this workspace.` | Workspace-scoped key hitting another workspace | Error | Use a key scoped to that workspace | `server/utils/middleware/apiKeyScopes.js:360-362, 109` |
| `403` `This api key is not permitted to access one or more of these workspaces.` (`{ invite: null }`) | Invite targets a workspace the key cannot reach | Error | Retarget | `server/utils/middleware/apiKeyScopes.js:97-103` |
| `403` `This api key is limited to specific workspaces and cannot access the shared document store.` | Workspace-limited key hitting the shared document store | Error | Use a full-access key | `server/utils/middleware/apiKeyScopes.js:75-80` |
| `403` `This api key is limited to specific workspaces and can only add documents that are already in one of them.` | Embed adds a document not held by the key's workspaces | Error | Restrict the paths | `server/utils/middleware/apiKeyScopes.js:125-132` |
| `403` `Only a full access api key can create or change an admin.` (`{ success: false }`) | Scoped key trying to create/change an admin-tier user | Error | Use a full-access key | `server/utils/middleware/apiKeyScopes.js:143-150` |
| `403` `Workspace not found` | Browser-extension route with an unknown workspace id | Error | Fix the id | `server/endpoints/browserExtension.js:196-198, 222-224, 255-257, 294-297` |
| `403` `Unauthorized` | Browser-extension route without an API key | Error | Supply a key | `server/endpoints/browserExtension.js:511-513` |
| `403` `Personalization is disabled.` | Memory route when memories are disabled instance-wide | Error | Enable memories | `server/endpoints/memory.js:12-14` |
| `403` `Invalid role.` (`{ success: false }`) | `role` body field is not a string | Error | Fix the payload | `server/utils/middleware/apiKeyScopes.js:86-87` |
| `404` `Workspace does not exist.` | Route's workspace lookup returned null | Error | Fix the slug/id | `server/utils/middleware/apiKeyScopes.js:359-360` |
| `404` `Workspace thread does not exist.` | `:threadSlug` lookup returned null | Error | Fix the slug | `server/utils/middleware/apiKeyScopes.js:378` |
| `404` `User not found.` (`{ success: false }`) | `/:id` user lookup returned null (multi-user mode) | Error | Fix the id | `server/utils/middleware/apiKeyScopes.js:393` |
| `401` `Instance is not in Multi-User mode. Permission denied.` | User-management API called in single-user mode | Error | Enable multi-user mode | `server/endpoints/api/userManagement/index.js:49-52` |
| `401` `Unauthorized` | `agentSkillWhitelist` route in multi-user mode without a session user | Error | Authenticate | `server/endpoints/agentSkillWhitelist.js:105-108` |

## OpenAI-compatible API (`/api/v1/openai/*`)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` `{ object: "list", data: [...] }` | `GET /v1/openai/models` — each workspace becomes a "model" whose `id` is the workspace **slug** and `owned_by` is `workspace.chatProvider ?? process.env.LLM_PROVIDER` | Info | Model names are workspace slugs, not LLM names | `server/endpoints/api/openai/index.js:57-81` |
| `500` (bare `sendStatus`) | `GET /v1/openai/models` threw | Error | Check the log (`console.error`) | `server/endpoints/api/openai/index.js:78-80` |
| `400` `No user prompt found. Must be last element in message array with 'user' role.` (body also carries `id`, `type: "abort"`, `textResponse: null`, `sources: []`, `close: true`) | `POST /v1/openai/chat/completions` with the last message not a `user` role | Error | Reorder the messages | `server/endpoints/api/openai/index.js:118-131` |
| `400` `A prompt is required.` | Image endpoint with an empty prompt | Error | Supply a prompt | `server/endpoints/api/openai/index.js:243` |
| `200` (empty body, `response.end()`) | Image request aborted by the client (`isAbortError`) — the handler returns without a status body | Info | Treat a truncated body as a client abort | `server/endpoints/api/openai/index.js:285-286` |
| `500` `{"error": e.message}` | Image generation failed for a non-abort reason | Error | Read the message; it is the raw provider error text | `server/endpoints/api/openai/index.js:286-288` |
| `500` (bare `sendStatus`) | Chat/embed failures in the OpenAI router | Error | Check the log | `server/endpoints/api/openai/index.js:193, 355, 433` |

## Not established

- A documented table of all Express statuses: none exists in the repo; the histogram above
  is the result of a grep over `server/endpoints` and is a count, not a per-endpoint census.
- The collector's (`collector/index.js`) HTTP status codes were not read.
- Whether any route returns `422`, `423` or `405` was not checked (the histogram shows none
  in `server/endpoints`; the `RESOURCE_LOCKED` (423) vocabulary belongs to Cherry Studio, not
  AnythingLLM).
- A separate OpenHands-style sandbox/conversation status vocabulary was found in
  `OpenHands/legacy` (`openhands/app_server/...`) — that is a **different product's** repo and
  is recorded under `rust/docs/software/openhands/`, not here.