# XINFERENCE — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Xinference's docs (inference.readthedocs.io) document the **authentication
system's** two new status codes (401/403) and the **chat-completion error
contract**; everything else below is verbatim from the **API server's own
source**, re-fetched from upstream `main` on 2026-12-14
(`github.com/xorbitsai/inference`: `xinference/api/restful_api.py`,
`xinference/api/oauth2/advanced/auth_service.py`, `rate_limiter.py`,
`xinference/api/utils.py`, `xinference/core/supervisor.py`,
`xinference/request_priority.py`, `xinference/model/llm/context_length.py`,
`xinference/constants.py`), cross-checked against the cached first-party docs
(`/home/omega/.cache/docs/xi-auth.html` — the Authentication System page,
captured 2026-12-13; re-fetched live 2026-12-14 and identical). No Xinference
server was run on this host during this pass (a full install needs the torch
backends), so every row is documentation- or source-derived — and both are
first-party and explicit.

Two routing facts dominate this surface:

- **Authentication is ON by default since v3.0** — a fresh deployment answers
  401 on every protected route until the first-run admin is created. The env
  `XINFERENCE_AUTH_ADVANCED=false` restores the keyless mode ("Xinference runs
  with no authentication at all, and every endpoint is served without a login
  or API key").
- **The two 429 families must not be confused**: an authentication **ban**
  (brute-force, with `X-Xinference-Error-Code: ip_banned`/`key_banned` and a
  ban-long `Retry-After`) is a *credential* problem; a **model rate limit**
  (`Rate limit reached`, `Retry-After: 1`) is a *capacity* problem. Same status,
  opposite remedies. The 503 with `Retry-After: 30` ("Model is loading") is the
  cold-load lane — retryable, unlike every 401/403/404/409/422.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. Inference endpoints answer the OpenAI response object; `GET /v1/models` answers the model list; streaming responses send SSE after a 200 (and any failure *after* the response starts stays a 200 with an SSE error payload). Every response carries an `X-Request-ID` header (set with `setdefault`, so the caller's own `X-Request-ID` wins). | Info | Read `X-Request-ID` for support correlation; note that a streamed failure is a 200 — inspect the SSE payload for error events. | `xinference/api/restful_api.py` (line ~1800: `response.headers.setdefault("X-Request-ID", request_id)`) · Client API page ("After a streaming response starts, its HTTP status remains 200. Failures are sent in an SSE error payload."), fetched 2026-12-14 |
| `400` | Bad Request — the request-shape layer: the body "is not valid JSON, or is valid JSON but not an object, such as `[]` or `null`" on `/v1/chat/completions` and `/v1/completions` ("This check runs before a model is looked up or streaming starts"); "Invalid media data URI." / `Invalid multimodal input or processing parameters.` (`INVALID_MULTIMODAL_INPUT_DETAIL`); "The model backend does not support cache_salt for this request." (three verbatim vLLM/Xavier cache-salt causes); `InvalidModelRequestError.client_message`; context-length violations → `Request exceeds the model's configured context length.` (`CONTEXT_LENGTH_EXCEEDED_DETAIL`); the priority-version errors (`Request priority requires vLLM >= 0.6.3`, `…TRT-LLM… (1.3.0rc24 or later)…`); an abort body that is not a JSON object or has a non-numeric `block_duration` ("the request keeps running"). | Error (PERMANENT REJECTION of this attempt) | Fix the request; re-sending unchanged cannot succeed. The chat surface's four error families map to distinct reasons (`context_length_exceeded`, `multimodal_limit`, `multimodal_input`, `cache_salt_unsupported`). | Client API page, "Chat completion errors" (fetched 2026-12-14) · `xinference/api/restful_api.py` (`handle_request_limit_error`, `_model_request_error_detail`, the multimodal preflight, `InferenceRequestRejected`) · `xinference/model/llm/context_length.py` (the two DETAIL constants) · `xinference/request_priority.py` (`PRIORITY_ERROR_MESSAGES` verbatim) |
| `400` (unknown model at inference) | Bad Request — `supervisor.get_model(model_uid)` raises `ValueError("Model not found in the model list, uid: <model_uid>. Available model uids: [...]")` (an empty-replica model raises the shorter `ValueError("Model not found in the model list, uid: <uid>")`), and `require_model` converts it to a 400 carrying that text (the docstring's pattern: `except ValueError as ve: raise HTTPException(status_code=400, detail=str(ve))`). A model with no active replica is the same 400. | Error (PERMANENT REJECTION — the model uid is not launched on this server) | Launch the model (or use the uid the `GET /v1/models` list shows). Note the message leaks the available uids — useful for discovery, and worth knowing when deciding what Xinference exposes. | `xinference/core/supervisor.py` (`_select_model`, the two ValueErrors) · `xinference/api/utils.py` (`require_model` docstring pattern) |
| `401` | Unauthorized — the credential gate. Verbatim bodies, all with `WWW-Authenticate` (`Bearer`, or `Bearer scope="<scopes>"` when the route requires scopes): **missing credentials** ("no_credentials") → `Could not validate credentials`; **invalid API key** (a token starting `sk-`/`xf-` that is not in the key cache) → the same `Could not validate credentials`; **expired key** → `API key has expired`; **disabled key** → `API key is disabled`; **invalid/expired JWT** → `Could not validate credentials` (an expired-but-correctly-signed access token gets 401 but is explicitly *not* counted toward the brute-force counter: "Refresh the session or sign in again"); **login** (`POST /token`, wrong username/password) → `Incorrect username or password`. Docs' summary: "401 Unauthorized: login information or token verifies failed." | Error (PERMANENT REJECTION until the credential is fixed) | Send the right credential. The routing-relevant distinction: **missing and wrong keys are the same 401 with the same body**; only expired/disabled keys carry a different message. Check the body text to tell "expired/disabled" from "unknown"; the `WWW-Authenticate` scope value names what the route requires. | `xinference/api/oauth2/advanced/auth_service.py` (`credentials_exception` definition; the `no_credentials`, `invalid_key`, `key_expired`, `key_disabled`, `invalid_token` and `login` raises) · Authentication System page (cached `/home/omega/.cache/docs/xi-auth.html`; re-fetched 2026-12-14): "401 Unauthorized: login information or token verifies failed.", "incorrect credentials return 401 Unauthorized" |
| `403` | Forbidden — the authorization layer, all with `WWW-Authenticate`: a caller lacking the route's scope (`No enough permissions when accessing interfaces` per the docs; the per-route scope comes from FastAPI `SecurityScopes`); an **API key used on a non-model route** → `API keys can only access model query and inference endpoints` (keys are restricted to the scopes `{models:read, models:list}`); an account still flagged for a forced password change → `Password change required before using this account.` (the only request such an account may make is its own password change). | Error (PERMANENT REJECTION — a role/permission decision, not a limit) | Authenticate as a user with the scope (or an admin); for API keys, stay on model/inference routes. Permission changes are live-read per request, so a grant takes effect on the next call without re-login. | `xinference/api/oauth2/advanced/auth_service.py` (the `insufficient_scope`, `must_change_password` raises; `_API_KEY_ALLOWED_SCOPES`) · Authentication System page ("Route scope checks read the user's current permissions from the database on every request, not the scopes baked into the JWT at login") |
| `404` | Not Found — resource lookups outside the model path: Anthropic-compatible `GET /v1/models/{model_id}` → `Model not found: <model_id>`; `GET /v1/models/{model_uid}/runtime` and the replica-drain routes convert `ValueError` to 404; `POST /v1/models/recommend` → the `RecommendationModelNotFound` text; `GET /v1/operations/{request_id}/progress` → `Request operation <request_id> not found` (a `KeyError`). | Error (PERMANENT REJECTION — the resource does not exist) | Fix the id. Note the asymmetry with the inference path: an unknown model uid on **chat/completions** is a 400 (see above), while the model-listing and operator surfaces use 404. | `xinference/api/restful_api.py` (the five 404 raises, verbatim details) |
| `409` | Conflict — client-supplied `request_id` reused among the replica's active requests: "IDs must be unique among active requests on a replica" (all engines). Applies to chat/completions **and** `/v1/images` (generations, variations, inpainting, edits, OCR, document analysis), the `/sdapi/v1` image routes, and video/world/mesh generation. "If the earlier request is still running, retry with a fresh ID or after it finishes; after an abort, retry with a fresh ID or once the block_duration block expires." | Error (PERMANENT REJECTION of the reuse — an idempotency guard, not a limit) | Generate unique request ids; after an abort the id stays blocked for 30 seconds by default (`block_duration` configurable in the abort request). A streaming image edit rejected after the SSE started keeps its 200 and ends with an error event `type: request_id_conflict`. | Client API page, "Request priority" section (fetched 2026-12-14) |
| `413` | Request Too Large — payload ceilings on the media surfaces: `Mesh request is too large`; `The image upload is too large`; `World generation request is too large`. Mapped to Anthropic's `request_too_large` error type on the Anthropic surface. | Error (PERMANENT REJECTION) | Shrink/compress the payload; the ceiling values are not published in these files. | `xinference/api/restful_api.py` (the three 413 raises) · `_anthropic_error_type` map (`413: "request_too_large"`) |
| `422` | Unprocessable Entity — request-schema validation: "A JSON object that fails request-schema validation returns HTTP 422" (chat/completions); invalid priority types or values outside `[-10000, 10000]` ("strings, booleans, and fractional numbers are not converted to integers"); `POST /v1/models/recommend` body validation. | Error (PERMANENT REJECTION — schema) | Fix the field; priority must be an integer in range. | Client API page ("Chat completion errors" + "Request priority") · `xinference/api/restful_api.py` (`recommend_model`) |
| `429` | Too Many Requests — **three distinct sources**. (a) **Model rate limit / queue full**: `RequestQueueFullError` → `Rate limit reached` with `Retry-After: 1` (reason `request_queue_full`); a raw `Rate limit reached` message maps the same way (reason `rate_limited`). Docs: "rate-limit errors return HTTP 429. Messages describe the failure without exposing worker details." (b) **IP ban** (brute force): `Too many failed attempts. IP temporarily banned.` + `X-Xinference-Error-Code: ip_banned` + `Retry-After` = remaining ban seconds (defaults: 10 failures / 300 s window → 3600 s ban). (c) **(IP, key) ban**: `Too many failed attempts for this key.` + `X-Xinference-Error-Code: key_banned` + `Retry-After` (defaults 5 failures / 300 s → 3600 s). "Invalid JWTs also count toward the IP threshold." Ban limits are per-key overridable (`rate_limit_max_failures` / `rate_limit_window_seconds` / `rate_limit_ban_seconds`) and runtime-tunable via `/v1/admin/security/rate-limit`. | Error — (a) is **TRANSIENT OVERLOAD (bench it: `Retry-After: 1`, so wait ~1 s and retry)**; (b)/(c) are **credential-side blocks (refuse the current credential — rotating the key/IP is the remedy, not retrying)**. Docs: "Other 429 responses can indicate model rate limits rather than an authentication ban." | For (a): back off 1 s and retry, or reduce concurrency. For (b)/(c): read `X-Xinference-Error-Code` to know which lane; fix the credential or wait out `Retry-After`; admins can lift bans individually or all at once. | `xinference/api/restful_api.py` (`handle_request_limit_error`'s `RequestQueueFullError`/`Rate limit reached` branches with `Retry-After: 1`; the embeddings handler's 429) · `xinference/api/oauth2/advanced/auth_service.py` (the two ban raises with headers) · `xinference/api/oauth2/advanced/rate_limiter.py` + `xinference/constants.py` (defaults) · Audit Logging and Security page (fetched 2026-12-14) |
| `500` | Internal Server Error — "Unrecognized worker failures return HTTP 500. Messages describe the failure without exposing worker details" (chat/completions); the generic `{"detail": <str(e)>}` pattern on most other handlers. | Error (diagnose; not a documented transient) | Check the server log; the audit trail records the outcome. | Client API page, "Chat completion errors" · `xinference/api/restful_api.py` (the catch-alls) |
| `503` | Service Unavailable — the cold-load lane, with `Retry-After`: `describe_model` (and the equivalent in the generation paths) raises `Model is loading, please retry later: <error>` + `Retry-After: 30` (the embeddings handler uses `Retry-After: 1` for the same `ModelNotReadyError`); `Multimodal request preflight is temporarily unavailable.` (503, no documented header). | Error (TRANSIENT OVERLOAD — the model is loading; retryable) | Wait the advised seconds and retry; do not re-launch the model. | `xinference/api/restful_api.py` (`describe_model`'s `ModelNotReadyError` → 503 + `Retry-After: 30`; the embeddings handler's 503 + `Retry-After: 1`; the multimodal preflight 503) |
| `529` / `504` | **Mapped but not located**: the Anthropic surface's error-type map carries `529 → "overloaded_error"` and `504 → "timeout_error"` (`400/401/403/404/409/413/429` also map, to Anthropic's own type names). The map is the platform's declaration that these statuses exist on that surface; no raiser for 529/504 was found in `restful_api.py` (checked by grep across the file and the API package tree). | — | Treat a 529/504 from Xinference's Anthropic surface as overload/timeout per the map; do not confuse 529 with the generic 500. | `xinference/api/restful_api.py` (`_anthropic_error_type`) · the Responses surface's map (`_responses_error`: `400/401/403/404/409/429` → OpenAI types, default `server_error`) — no 504/529 there |

## Not established

- **Any live capture.** No Xinference server was run on this host during this
  pass: a full install requires the model backends (torch et al.), which are
  multi-gigabyte dependencies outside this pass's scope. Every row above is
  verbatim from the first-party docs or the upstream source, both re-fetched
  2026-12-14. Checked: the docs pages (Authentication System, Audit Logging and
  Security, Client API) and the source files listed above.
- **Where 529 and 504 are actually raised.** They exist only in the Anthropic
  error-type map. Checked: grep for `529`/`504` across `restful_api.py` and the
  `xinference/api/` tree — the map is the only occurrence.
- **The request-schema validation bodies.** The docs establish that schema
  failures are 422, but the literal detail strings come from the generated
  validation layer (pydantic/msgspec) and were not enumerated. Checked: the
  Client API page's error section.
- **Model rate-limit tuning endpoints** (the operator-side `request_limits`
  configuration is described in prose — "Waiting requests count toward
  request_limits; a full limit also rejects later requests with higher
  priority" — but no endpoint documents its values). Checked: the Client API
  page's priority section.
- **The 429 body when the rate limit comes from the engine, not Xinference's
  own queue** (vLLM/SGLang's own 429s passing through). Checked: the Client API
  page ("rate-limit errors return HTTP 429. Messages describe the failure
  without exposing worker details") — no verbatim body.
- **A documented `408`, a body-size ceiling value for the 413s, or a retry/
  backoff policy server-side.** None found. Checked: the Client API page, the
  auth/audit pages, and the source.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.