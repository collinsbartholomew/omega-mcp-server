# XINFERENCE — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Every string below is **verbatim from Xinference's first-party sources**,
re-fetched 2026-12-14: the Authentication System and Audit Logging pages
(cached 2026-12-13 at `/home/omega/.cache/docs/xi-auth.html`; live pages on
inference.readthedocs.io), the Client API page ("Chat completion errors" and
"Request priority"), and the upstream source
(`xinference/api/restful_api.py`, `xinference/api/oauth2/advanced/auth_service.py`,
`rate_limiter.py`, `xinference/model/llm/context_length.py`,
`xinference/request_priority.py`, `xinference/core/supervisor.py`,
`xinference/constants.py`). No Xinference server was run on this host.

Three response shapes exist:

- **FastAPI's `{"detail": …}`** on the OpenAI-compatible surface (nearly
  everything).
- **Anthropic's `{"type": "error", "error": {"type", "message"}}`** on the
  Anthropic surface, with the status→type map:
  `400 invalid_request_error`, `401 authentication_error`,
  `403 permission_error`, `404 not_found_error`, `409 invalid_request_error`,
  `413 request_too_large`, `429 rate_limit_error`, `504 timeout_error`,
  **`529 overloaded_error`**, `ContextLengthExceeded invalid_request_error`,
  default `api_error`.
- **OpenAI Responses' shape** (`_responses_error`): `400 invalid_request_error`,
  `401 authentication_error`, `403 permission_error`, `404 not_found_error`,
  `409 invalid_request_error`, `429 rate_limit_error`, default `server_error`.

The OpenAI-compatible chat surface deliberately **sanitizes**: worker-internal
text is replaced by fixed client-safe messages while the original lives in the
server logs and error events ("unexpected worker failures return a generic error
message. Server logs and error events retain the original diagnostics").

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Fixed client-safe message naming a body-shape failure (the parse error itself is not echoed) | The request-shape gate on `/v1/chat/completions` and `/v1/completions`: "the request body is not valid JSON, or is valid JSON but not an object, such as `[]` or `null`. This check runs before a model is looked up or streaming starts." | Send a JSON object; the check precedes model lookup, so fixing it is the first-order fix. | Client API page, "Chat completion errors" (fetched 2026-12-14) |
| `400` | `Model not found in the model list, uid: <model_uid>. Available model uids: ['<uid>', …]` · `Model not found in the model list, uid: <model_uid>` (no active replica) | The requested model uid is not launched (or has no active replica) on this server. | Launch the model, or use a listed uid — the message itself enumerates the available ones. | `xinference/core/supervisor.py` (`_select_model`, both ValueErrors) · `xinference/api/utils.py` (`require_model` converts them to 400) |
| `400` | `Request exceeds the model's configured context length.` (`CONTEXT_LENGTH_EXCEEDED_DETAIL`) | A recognized context-length violation; "for non-streaming requests, recognized context-length violations … return HTTP 400". | Shorten the prompt or raise the model's context; the error is sanitized to this fixed sentence. | `xinference/model/llm/context_length.py` (the constant) · `xinference/api/restful_api.py` (`handle_request_limit_error`, reason `context_length_exceeded`) · Client API page |
| `400` | `Invalid multimodal input or processing parameters.` (`INVALID_MULTIMODAL_INPUT_DETAIL`) · `Invalid media data URI.` · the engine's own `At most <n> image(s) may be provided in one prompt; received <m>.` (regex-matched from the message) | Multimodal input validation failures, including vLLM's per-prompt image/video/audio limits. | Fix the media input; the limit sentence is passed through when it matches the documented pattern. | `xinference/model/llm/context_length.py` (the constant) · `xinference/api/restful_api.py` (the multimodal branches) · Client API page ("detected vLLM multimodal per-prompt limit violations return HTTP 400") |
| `400` | `The model backend does not support cache_salt for this request.` | `cache_salt` sent to an engine that cannot honor it — three recognized causes (ending in `This vLLM V1 version does not support cache_salt`, `cache_salt on legacy vLLM requires Xavier`, `cache_salt is not supported by this model engine`). | Drop `cache_salt` for this model. | `xinference/api/restful_api.py` (`_model_request_error_detail`) · Client API page ("known media or cache-salt validation errors return HTTP 400") |
| `400` | `<the engine's InvalidModelRequestError.client_message>` | An invalid generation request at the model layer. | Read the client message (it is authored to be client-safe). | `xinference/api/restful_api.py` (`_model_request_error_detail`, the embeddings handler) |
| `400` | `priority must be an integer` · `priority must be between -10000 and 10000` (`INVALID_PRIORITY`, `PRIORITY_OUT_OF_RANGE`) | Priority shape/range failures, mapped to reason `invalid_priority`. The schema layer independently returns 422 for the same mistakes. | Send an integer in `[-10000, 10000]`. | `xinference/request_priority.py` (the constants) · `xinference/api/restful_api.py` (`handle_request_limit_error`, `PRIORITY_ERROR_MESSAGES` loop) |
| `400` | `Request priority requires vLLM >= 0.6.3` · `Nonzero priority requires launching vLLM with scheduling_policy=priority` · `Nonzero priority requires launching SGLang with enable_priority_scheduling=true` · `Nonzero priority requires launching TRT-LLM with scheduler_config.waiting_queue_policy=priority` · `Request priority requires a TRT-LLM version with native priority support (1.3.0rc24 or later); omit priority on older versions` | Nonzero priority sent to an engine that is not configured (or too old) for native priority scheduling; the endpoint messages name the exact flag to set. | Set the documented launch flag, or omit priority. **For streaming requests these checks happen after the 200**, so the error appears inside the SSE stream instead of the status line. | `xinference/request_priority.py` (all six constants) · Client API page, "Request priority" ("For streaming requests, engine configuration and version checks happen after HTTP 200 is sent, so these errors appear in the SSE stream") |
| `400` (abort) | The abort request "returns HTTP 400 and the request keeps running" when "a body … is not a JSON object, [or] `block_duration`, when present, [is not] a number of seconds" | A malformed abort body. | Send a JSON object with a numeric `block_duration` — or no body at all (both are optional; the default block is 30 s). | Client API page, "Request priority" |
| `401` | `Could not validate credentials` + `WWW-Authenticate: Bearer` (or `Bearer scope="<scopes>"`) | **No credential**, or an **unrecognized** credential: missing Authorization (audit status `no_credentials`); a token starting `sk-`/`xf-` absent from the API-key cache (`invalid_key`); an invalid JWT (`invalid_token`). Missing and invalid are the same body. | Send a valid API key (`Authorization: Bearer …`) or access token; on the Anthropic routes the credential may also arrive as `x-api-key`. | `xinference/api/oauth2/advanced/auth_service.py` (`credentials_exception`, defined once and raised by all three paths) · Authentication System page: "401 Unauthorized: login information or token verifies failed." |
| `401` | `API key has expired` + `WWW-Authenticate` | The key exists in the cache but `expires_at` has passed (audit status `key_expired`). | Create/rotate the key. | `xinference/api/oauth2/advanced/auth_service.py` |
| `401` | `API key is disabled` + `WWW-Authenticate` | The key exists but is disabled (audit status `key_disabled`). | Re-enable the key (admin) or use another. | `xinference/api/oauth2/advanced/auth_service.py` |
| `401` | `Incorrect username or password` + `WWW-Authenticate: Bearer` | `POST /token` (or the UI login) failed. Form-encoded, malformed, or non-object bodies and non-string credentials are 400 first; only wrong credentials reach this. | Retry with correct credentials; watch the brute-force counters (5 wrong keys from one IP in 300 s bans the pair; 10 total failures ban the IP). | `xinference/api/oauth2/advanced/auth_service.py` (`login`) · Authentication System page: "incorrect credentials return 401 Unauthorized" |
| `401` | (expired JWT) `Could not validate credentials` — and "A correctly signed access-token that has expired still receives 401 Unauthorized, but does not increment this counter." | A stale browser-session token. | Refresh or re-login; an expiring session does not itself build toward an IP ban. | `xinference/api/oauth2/advanced/auth_service.py` (`_is_expired_access_token` gate around `record_invalid_key`) · Audit Logging and Security page |
| `403` | `API keys can only access model query and inference endpoints` + `WWW-Authenticate` | An API key reached a route whose scope is outside the keys' allowed set `{models:read, models:list}` (audit status `insufficient_scope`). | Use a JWT (login) for admin/management routes, or keep the key on model routes. | `xinference/api/oauth2/advanced/auth_service.py` (`_API_KEY_ALLOWED_SCOPES` check) |
| `403` | `Password change required before using this account.` + `WWW-Authenticate` | The account still has `must_change_password` set; the only permitted request is its own `PUT /v1/admin/users/{user_id}/password` (`current_password` + `new_password`, or just `new_password` on a forced first change). | Change the password; afterwards sign in again ("existing access and refresh tokens are revoked"). | `xinference/api/oauth2/advanced/auth_service.py` (the `must_change_password` gates, JWT and key paths) · Authentication System page, "Behavior notes" |
| `403` | (docs) "403 Forbidden: No enough permissions when accessing interfaces." | The route's scope is not in the caller's permission set. | Authenticate as a user holding the scope; grants take effect on the next request (permissions are live-read from the database). | Authentication System page (cached capture; re-fetched 2026-12-14) · `GET /v1/auth/me` "returns current account permissions" |
| `404` | `Model not found: <model_id>` | Anthropic-compatible `GET /v1/models/<model_id>` for an unknown id. | Use a launched model id. | `xinference/api/restful_api.py` (`anthropic_get_model`) |
| `404` | `Request operation <request_id> not found` | `GET …/progress` for an unknown/expired operation id (a `KeyError`). | Retry with a live operation id. | `xinference/api/restful_api.py` (the progress route) |
| `409` | The conflict message for a duplicate `request_id` — sanitized to not expose worker details; the audit trail records the outcome | A `request_id` reused among the replica's active requests (also on the image/SD/video/world/mesh routes). | Retry with a fresh id; after an abort, the id is blocked for `block_duration` (default 30 s). In a streaming image edit this arrives as an SSE error event with `type: request_id_conflict` — after a 200. | Client API page, "Request priority" |
| `413` | `Mesh request is too large` · `The image upload is too large` · `World generation request is too large` | Payload ceilings on the media surfaces. | Shrink the payload. | `xinference/api/restful_api.py` (the three 413 raises) |
| `413` | (Anthropic surface) the type is `request_too_large` | Same 413 seen through the Anthropic map. | Map the type, not the number. | `xinference/api/restful_api.py` (`_anthropic_error_type`) |
| `422` | (Client API page) "A JSON object that fails request-schema validation returns HTTP 422" — the body is FastAPI's `{"detail": [<errors>]}` | Schema rejection of a well-formed JSON object. | Fix the fields the detail names. | Client API page, "Chat completion errors" |
| `422` | `priority must be an integer` / `priority must be between -10000 and 10000` (as a schema error) — "Invalid priority types or values outside [-10000, 10000] return HTTP 422; strings, booleans, and fractional numbers are not converted to integers." | Priority shape/range at the schema layer (the engine-side path returns 400 for the same mistakes — see 400 row). | Fix the type/range. | Client API page, "Request priority" |
| `429` | `Rate limit reached` + `Retry-After: 1` | `RequestQueueFullError` — the model's request queue is full ("Waiting requests count toward request_limits; a full limit also rejects later requests with higher priority"). Sanitized: the engine's own text is replaced by this fixed sentence. | Wait ~1 s and retry (or reduce concurrency / raise the model's limits). This is the capacity lane. | `xinference/api/restful_api.py` (`handle_request_limit_error`, reasons `request_queue_full` and `rate_limited`, `headers={"Retry-After": "1"}`) · Client API page ("rate-limit errors return HTTP 429") |
| `429` | `Too many failed attempts. IP temporarily banned.` + `X-Xinference-Error-Code: ip_banned` + `Retry-After: <remaining ban seconds>` | The IP is banned after repeated failures (defaults: 10 failures within 300 s → 3600 s ban). | Rotate the source IP or wait out `Retry-After`; an admin can lift the ban (`GET /v1/admin/security/banned-ips`, the unban routes). | `xinference/api/oauth2/advanced/auth_service.py` (the raise with headers) · `xinference/constants.py` (defaults) · Audit Logging and Security page (fetched 2026-12-14) |
| `429` | `Too many failed attempts for this key.` + `X-Xinference-Error-Code: key_banned` + `Retry-After: <remaining ban seconds>` | The (IP, key) pair is banned (defaults: 5 failures within 300 s → 3600 s ban; per-key overrides exist). | Use a different key for this IP, or wait out the ban. | `xinference/api/oauth2/advanced/auth_service.py` · Authentication System page ("Individual API keys can override the key-level limits…") |
| `500` | `The chat completion request failed. Check the server logs for details.` (`_chat_completion_error_detail`) · a `StrictToolArgumentsError`'s own `client_message` | "Unrecognized worker failures return HTTP 500. Messages describe the failure without exposing worker details." | Read the server log / the SSE error event; nothing actionable at the HTTP layer. | `xinference/api/restful_api.py` (`_chat_completion_error_detail`) · Client API page |
| `503` | `Model is loading, please retry later: <error>` + `Retry-After: 30` (on `describe_model`; `Retry-After: 1` on the embeddings path for the same `ModelNotReadyError`) | The model is still loading when the call arrives ("Cold-load hold hit its absolute cap while still reporting progress" is the related worker-side log line). | Wait the advised seconds and retry; launch progress is separately queryable (`get_launch_model_progress`). | `xinference/api/restful_api.py` (`describe_model`'s `ModelNotReadyError` branch with `Retry-After: 30`; the embeddings branch with `Retry-After: 1`) |
| `503` | `Multimodal request preflight is temporarily unavailable.` · `Multimodal request preflight failed.` (500) | The live limit-lookup for multimodal requests is unavailable — "If live limit lookup is unavailable, validation is deferred to the worker." | Retry later; the request will either be validated by the worker or fail downstream. | `xinference/api/restful_api.py` (the preflight branches) · Client API page |
| `504` / `529` | (Anthropic surface only) types `timeout_error` / `overloaded_error` | Declared mappings in the Anthropic error-type table; no raiser located in the API source (checked 2026-12-14). | Treat 529 as the overload signal (never a credential error) and 504 as a timeout, per the map. | `xinference/api/restful_api.py` (`_anthropic_error_type`) |
| Streaming | `For a streaming image edit that a replica rejects after the SSE response has started …, the stream ends with an error event whose type is request_id_conflict`; chat streams carry error events for failures after the 200 | Mid-stream failure vocabulary: the HTTP status stays 200. | Parse the stream for error events; do not rely on the status line for streams. | Client API page ("After a streaming response starts, its HTTP status remains 200. Failures are sent in an SSE error payload." + the request_id_conflict event) |

## Not established

- **Any live capture of these bodies.** No Xinference server was run on this
  host during this pass. Every row is verbatim from the docs or the source.
  Checked: the five doc pages and the seven source files cited above, all
  re-fetched 2026-12-14.
- **The literal `{"detail": …}` texts for schema validation (422)** and for the
  engine-internal failures behind the sanitized 429/500 messages. The docs state
  the sanitization rule ("Messages describe the failure without exposing worker
  details"); the raw strings exist only in the server logs. Checked: the Client
  API page's error section and `restful_api.py`'s sanitize branches.
- **The `409` body text** — the conflict message is constructed from the
  duplicate-id error and not printed verbatim in the docs or the source. Checked:
  the Client API page and `restful_api.py`.
- **Any message for the request-schema 422 on `/v1/models/recommend`** (the
  body is `str(exc)` of a pydantic `ValidationError`). Checked: `restful_api.py`.
- **Message text on the token-router and Xavier surfaces** (the vLLM token
  router's 429s pass through Xinference's own mapping; their raw text is not
  documented). Checked: `restful_api.py`'s `Rate limit reached` branch.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.