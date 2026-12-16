# AnythingLLM — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal `error:` / `detail:` strings AnythingLLM's own code
produces — the API-key middleware, the developer-API scope checks, the OpenAI-compatible
router, and the LLM-provider constructor guards. Provider bodies relayed through are not
re-printed (they belong in the provider's folder). AnythingLLM has **no error-code
enumeration**; every string here is a literal in a `.js` file.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 403 | `No valid api key found.` | No bearer key on an `/api/v1/*` route | Send `Authorization: Bearer <key>` | `server/utils/middleware/validApiKey.js:16-18` |
| 503 | `Could not validate the API key right now. Please try again.` | The key lookup **threw** (DB error), not a bad key; response also carries `Retry-After: 5` | Retry after 5 s — the same key may work | `server/utils/middleware/validApiKey.js:27-29` |
| 403 | `No valid api key found.` | Key looked up and not found | Fix the key | `server/utils/middleware/validApiKey.js:34-36` |
| 503 | `Could not validate API key:` (console.error prefix) | Log line emitted before the 503 above | n/a | `server/utils/middleware/validApiKey.js:25` |
| 403 | `This api key's scopes do not permit access to this endpoint.` | Route's scope not held | Use a correctly scoped key | `server/utils/middleware/apiKeyScopes.js:429-431` |
| 403 | `This api key is not permitted to access this workspace.` | Workspace-scoped key, wrong workspace | Retarget the key | `server/utils/middleware/apiKeyScopes.js:109, 362` |
| 403 | `This api key is not permitted to access one or more of these workspaces.` | Invite targets an out-of-scope workspace (body also has `invite: null`) | Retarget | `server/utils/middleware/apiKeyScopes.js:99-102` |
| 403 | `This api key is limited to specific workspaces and cannot access the shared document store.` | Workspace-limited key on the shared store | Use a full-access key | `server/utils/middleware/apiKeyScopes.js:76-79` |
| 403 | `This api key is limited to specific workspaces and can only add documents that are already in one of them.` | Embed adds a foreign document | Restrict paths | `server/utils/middleware/apiKeyScopes.js:128-131` |
| 403 | `Only a full access api key can create or change an admin.` | Scoped key on an admin-tier action (`success: false` in body) | Use a full-access key | `server/utils/middleware/apiKeyScopes.js:143-149` |
| 400 | `Invalid role.` | `role` body field is not a string (`success: false` in body) | Fix the payload | `server/utils/middleware/apiKeyScopes.js:87` |
| 404 | `Workspace does not exist.` | Route's workspace lookup returned null | Fix the slug/id | `server/utils/middleware/apiKeyScopes.js:360` |
| 404 | `Workspace thread does not exist.` | `:threadSlug` lookup null | Fix the slug | `server/utils/middleware/apiKeyScopes.js:378` |
| 404 | `User not found.` | `/:id` lookup null in multi-user mode (`success: false`) | Fix the id | `server/utils/middleware/apiKeyScopes.js:393` |
| 401 | `Instance is not in Multi-User mode. Permission denied.` | User-management API in single-user mode | Enable multi-user | `server/endpoints/api/userManagement/index.js:51-52` |
| 401 | `Unauthorized` | No session user on a multi-user-only route | Authenticate | `server/endpoints/agentSkillWhitelist.js:107-108` |
| 403 | `Unauthorized` | Browser extension without an API key | Supply a key | `server/endpoints/browserExtension.js:512` |
| 403 | `Workspace not found` | Browser extension, unknown workspace | Fix the id | `server/endpoints/browserExtension.js:198, 224, 257, 297` |
| 403 | `Personalization is disabled.` | Memory route with memories off | Enable memories | `server/endpoints/memory.js:14` |
| 500 | `Cannot create JWT as JWT_SECRET is unset.` | Thrown (not an HTTP response) when `JWT_SECRET` is missing while making a JWT | Set `JWT_SECRET` | `server/utils/http/index.js:56-58` |
| Constructor | `GenericOpenAI must have a valid base path to use for the api.` | `LLM_PROVIDER=generic-openai` with no `GENERIC_OPEN_AI_BASE_PATH` | Set the env var | `server/utils/AiProviders/genericOpenAi/index.js:28-30` |
| Constructor | `GenericOpenAI must have a valid model set.` | No `modelPreference` and no `GENERIC_OPEN_AI_MODEL_PREF` | Set one of the two | `server/utils/AiProviders/genericOpenAi/index.js:48` |
| Log | `Inference API: <basePath> Model: <model>` | Startup log line for the generic OpenAI provider (cyan, prefixed `[GenericOpenAiLLM]`) | n/a | `server/utils/AiProviders/genericOpenAi/index.js:56`; log helper at 61-63 |
| Context limit | `No token context limit was set.` | Raised twice from the generic OpenAI provider when the token limit is unknown | Set a token limit | `server/utils/AiProviders/genericOpenAi/index.js:118, 127` |
| 400 (OpenAI API) | `No user prompt found. Must be last element in message array with 'user' role.` | `/v1/openai/chat/completions` last message is not a user message. The body also carries `id` (a uuid), `type: "abort"`, `textResponse: null`, `sources: []`, `close: true` | Put a `user` message last | `server/endpoints/api/openai/index.js:121-130` |
| 400 (OpenAI API) | `A prompt is required.` | Image endpoint with an empty/whitespace prompt | Supply a prompt | `server/endpoints/api/openai/index.js:243` |
| 500 (OpenAI API) | `{"error": e.message}` | Image generation failed; the message is the raw provider error text | Read the message | `server/endpoints/api/openai/index.js:288` |
| 200 (empty) | *(no body)* | Client aborted an image request — `isAbortError(e)` → `response.end()` with no status and no body | Treat an empty 200 body as an abort | `server/endpoints/api/openai/index.js:285-286` |

## Not established

- Any per-provider error string beyond the generic-OpenAI constructor guards: the ~39
  provider modules under `server/utils/AiProviders/*` were not individually read.
- Frontend/UI-facing copy was not read.
- The collector's messages were not read.