# SGLANG — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

SGLang's docs document the API surface and troubleshooting but **no error
catalogue**; the status map below is reconstructed from the **server's own
source** (upstream `main`, fetched 2026-12-14): `python/sglang/srt/entrypoints/http_server.py`
(the global FastAPI exception handlers, the content-type gate, the health
routes), `python/sglang/srt/entrypoints/openai/protocol.py` (the `ErrorResponse`
model), `python/sglang/srt/entrypoints/openai/serving_base.py` and
`serving_chat.py` (the per-handler error creator), `python/sglang/srt/utils/auth.py`
+ `auth_levels.json` (the three-level API-key middleware),
`python/sglang/srt/managers/tokenizer_manager.py` and `managers/utils.py` (the
input-length rejection), and the **sgl-router README** (the router's own status
codes). No SGLang server was run on this host during this pass, so every row is
source- or doc-derived.

Two things make this surface unusual and routing-critical:

1. **The default error body is not OpenAI's.** It is SGLang's own
   `ErrorResponse`: `{"object": "error", "message", "type", "param", "code"}` —
   an `object: "error"` field, with the numeric status duplicated in `code` —
   and **the type is usually the HTTP phrase** (`"Bad Request"`) on the default
   surface. FastAPI's stock 422 is overridden to **400** on nearly every route.
2. **Four different envelopes exist, chosen by route**: the default
   SGLang shape; the chat wire's envelope on `/v1/chat/completions` when the
   model's wire defines one; OpenAI's nested `{"error": {...}}` on
   `/v1/responses`; Anthropic's `{"type": "error", "error": {...}}` on
   `/v1/messages`. Only `/v1/systemone` keeps FastAPI's 422.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. Inference endpoints answer their response objects; `GET /flush_cache` answers **200 with the body** "Cache flushed.\nPlease check backend logs for more details. (When there are running or waiting requests, the operation will not be performed.)" — the text warns that a flush is *skipped* while requests are in flight, yet that skip still answers 200 (a skip is a success; only a hard failure answers 400 — see the 400 row). | Info | Do not treat the 200 as "the KV cache is empty" — the sentence is part of the contract. | `python/sglang/srt/entrypoints/http_server.py` (`flush_cache`: the success content, then `status_code=200 if ret.success else HTTPStatus.BAD_REQUEST`) |
| `400` | Bad Request — the default-surface rejection, in SGLang's own envelope `{"object": "error", "message": …, "type": "Bad Request", "param": null, "code": 400}` (the `type` is the HTTP status phrase; `create_error_response`'s default `err_type` is `"BadRequestError"`, which the chat handler passes through its wire). Raised for: every `ValueError` from validation (the input-length family, see messages.md); the content-type gate (`"Unsupported Media Type: Only 'application/json' is allowed"`, loc `["header", "content-type"]`); `/generate` bodies admitted by the Python dataclass but rejected by the generated protobuf schema (`generate_contract_error` — "the schema's own error text"); the dumper route's `"Request body must be a JSON object."`; a failed `/flush_cache`. **FastAPI's stock 422 is overridden to 400** by the app's `RequestValidationError` handler on all routes except `/v1/systemone`. | Error (PERMANENT REJECTION of this attempt) | Fix the request; re-sending unchanged cannot succeed. For chat streams the same rejection arrives **before the 200** — the handler "kick-start[s] the generator to trigger validation before HTTP 200 is sent" so a context-length error is a real 400, not an SSE frame. | `openai/protocol.py` (`ErrorResponse`) · `openai/serving_base.py` + `serving_chat.py` (`create_error_response(message, err_type="BadRequestError", status_code=400, param=None)`; the kick-start) · `http_server.py` (the `RequestValidationError` handler: "Override FastAPI's default 422 validation error with 400"; `validate_json_request`; `generate_contract_error`; the dumper route) |
| `400` (Anthropic surface) | Bad Request — `RequestValidationError` on `/v1/messages*` is re-shaped into Anthropic's envelope with a **scrubbed** message: `{"type": "error", "error": {"type": "invalid_request_error", "message": …}}`, the message built from the error list but "so file paths or Python internals from the default `str(exc)` representation never reach the client". | Error (PERMANENT REJECTION) | Fix the fields; the body is Anthropic-shaped even though the status is 400. | `http_server.py` (the handler's `/v1/messages` branch + `_anthropic_validation_message`) |
| `400` (Responses surface) | Bad Request — on `/v1/responses*` both handlers nest the error OpenAI-style: `{"error": {"message": …, "type": "Bad Request", "param": null, "code": 400}}` (the type is again the HTTP phrase). | Error (PERMANENT REJECTION) | Fix the request; note the different envelope from the default surface. | `http_server.py` (both handlers' `/v1/responses` branches) |
| `401` | Unauthorized — the ASGI API-key middleware (`add_api_key_middleware`, active only when the server was started with `--api-key`/`--admin-api-key`): a missing or wrong `Authorization: Bearer <key>` on any **NORMAL** route answers `{"error": "Unauthorized"}` with 401. The comparison is `secrets.compare_digest` (constant-time) on the exact bearer token after "bearer ". Health/liveness/readiness/metrics are **always exempt**, "to support k8s probes and Prometheus scraping without embedding secrets", matched by path prefix (`/health`, `/liveness`, `/ready`, `/metrics`). `OPTIONS` is always allowed. | Error (PERMANENT REJECTION until the credential is fixed) | Send `Authorization: Bearer <api-key>`. A keyless server (the default) never returns 401; when only `--admin-api-key` is set, NORMAL routes are open but ADMIN routes reject. | `python/sglang/srt/utils/auth.py` (`decide_request_auth`, the `_ApiKeyASGIMiddleware` rejection body) |
| `403` | Forbidden — an `ADMIN_FORCE` route (43 of them in `auth_levels.json`) on a server started **without** `--admin-api-key`: `{"error": "This endpoint requires admin API key, but this server was started without one (admin-api-key). Restart with --admin-api-key to enable."}` — "The Rust server answers with the same text (`ADMIN_KEY_MISSING`)". A wrong admin key on those routes is a 401 instead. (Websocket handshakes to such a route are closed with code 1008 → the handshake answers 403.) | Error (PERMANENT REJECTION — the deployment lacks the admin credential) | Start the server with `--admin-api-key`, or drop the admin-route call. | `python/sglang/srt/utils/auth.py` (`ADMIN_API_KEY_MISSING_MESSAGE`, `AuthDecision.error_status_code=403`, the `ADMIN_FORCE` branch, the websocket close) · `auth_levels.json` (the 43 admin_force paths: `load_lora_adapter`, `pause_generation`, `update_weights_from_disk`, `release_memory_occupation`, …) |
| `404` | Not Found — **no raiser on the Python server surface** was located; the status exists only as a mapping on the Anthropic surface (`404: "not_found_error"`). The router answers 501 (not 404) for routes it does not implement. | Error (PERMANENT REJECTION) | Treat a 404 as intermediary-generated on a direct SGLang deployment; on the router, an unimplemented route is a 501. | `http_server.py` (the Anthropic map) · `/home/omega/.cache/docs/sglang-router-readme.md` (the 501 row) · absence on the Python surface verified by grep across `http_server.py` and the openai entrypoints |
| `409` | Conflict — the router's worker control plane only: a `PUT`/`DELETE /workers/{id}` whose `If-Match` revision is not current answers `409` with error code `stale_revision` ("This revision is the Worker control record's version, not an HTTP entity tag; read it from the JSON response"). | Error (PERMANENT REJECTION — optimistic-concurrency conflict) | Re-read the worker, retry with its current revision. | `/home/omega/.cache/docs/sglang-router-readme.md` (the worker-mutation paragraph: "A missing or invalid revision returns `400`; a non-current revision returns `409` with `stale_revision`") |
| `413` | Request Too Large — mapped on the Anthropic surface (`413: "request_too_large"`); no raiser located on the Python surface. | Error (PERMANENT REJECTION) | Shrink the payload; see the mapped-envelope row. | `http_server.py` (the Anthropic type map) |
| `422` | Unprocessable Entity — **only `/v1/systemone`**: "The System One API documents FastAPI's default 422 detail list", so that route keeps FastAPI's stock body (`{"detail": [...]}`, with the input echo stripped: "the optional input echo is left out, since it can be any client value"). Every other route converts schema failures to 400. | Error (PERMANENT REJECTION) | Fix the field the detail names; expect 422 only on `/v1/systemone`. | `http_server.py` (the `/v1/systemone` branch of the validation handler) |
| `429` | Too Many Requests — **mapped but not raised on the Python surface**: the Anthropic surface maps `429: "rate_limit_error"`, but no rate limiter or queue-full rejection was located in the entrypoints or the managers. SGLang's admission control is *not* a 429: requests beyond `--max-running-requests` are admitted into the scheduler's waiting queue instead (see behaviours.md). | — | Do not build routing logic on a SGLang 429 from the direct server; any 429 seen in practice comes from an intermediary or from the vLLM backend it embeds. | `http_server.py` (the Anthropic map) + `python/sglang/srt/entrypoints/anthropic/serving.py` (`ERROR_TYPE_MAP`) · absence of a raiser verified by grep across the entrypoints and `tokenizer_manager.py` |
| `500` | Internal Server Error — the streaming failure path and the Anthropic surface's scrubbed message. A `ToolCallParseError` mid-stream is yielded as an SSE error frame with status 500 (`create_streaming_error_response(str(e), e.error_type, 500)`), while the **HTTP status stays 200**; other mid-stream exceptions use the default (400-typed) streaming error frame. On `/v1/messages`, any ≥500 response's message is replaced with `"Internal server error"` — "5xx must never echo upstream detail (may contain stack/PII)". | Error (diagnose; the mid-stream 500 is invisible to the status line) | For streams, parse the SSE body for the error frame; for the Anthropic surface, expect a generic message and read the server log. | `openai/serving_chat.py` (the two streaming error yields) · `http_server.py` (the `>= 500 → "Internal server error"` rule) |
| `501` | Not Implemented — the router only, for platform features it does not yet serve: "the stored-response routes under `/v1/responses/`, the Conversations API, `/v1/loads`" answer `501` with error code `unsupported_endpoint`. | Error (PERMANENT REJECTION — the feature is absent) | Do not retry; the route is declared unsupported by the router. | `/home/omega/.cache/docs/sglang-router-readme.md` (the endpoints paragraph) |
| `503` | Service Unavailable — **two documented families**. (a) **Health/readiness**: `GET /ready` answers 503 while the tokenizer manager is not ready (`status_code = 200 if _global_state.tokenizer_manager.is_ready() else 503`); `GET /health` and `GET /health_generate` answer 503 during graceful shutdown ("Health check request received during shutdown. Returning 503.") and while `ServerStatus.Starting`. (b) **Overload (the Rust frontend, `sglang-server`)**: "Generations failed as overloaded because a stage queue was full: a 503, or a 503 error item in a stream or batch. `stage` is the full queue: `tokenizer`, `mm` or `scheduler` … (`intake` waits for room instead of refusing)" — counted by `sglang:frontend_queue_full_total`. | Error — (a) is TRANSIENT readiness/shutdown; (b) is **TRANSIENT OVERLOAD (bench it)** — and critically it "a 503 **error item in a stream**" too, so a stream that started with 200 can carry a 503-class failure inside its frames | Use `/ready` as the warm-up gate and `/health_generate` as the true end-to-end probe (it actually generates one token); for overload, retry (the queue drains in seconds) and watch `sglang:frontend_queue_full_total` + `sglang:frontend_queue_depth` by stage to see which queue is the bottleneck. On the Anthropic surface, 503 maps to `overloaded_error`. | `http_server.py` (`/ready`, `health_generate`) · Metrics reference (cached `/home/omega/.cache/docs/sglang-metrics.md`, "Rust frontend metrics" table — fetched from upstream docs; the `frontend_queue_full_total` row, verbatim) |
| `202` | Accepted — the router's worker mutations (`POST`/`PUT`/`DELETE /workers…`) "return `202`"; the operation is asynchronous and queryable under the worker's id. | Info | Poll `GET /workers/{id}` for the outcome. | `/home/omega/.cache/docs/sglang-router-readme.md` (the worker-mutation paragraph) |

## Not established

- **Any live capture.** No SGLang server was run on this host during this pass
  (a GPU/model deployment is required); every row is source- or doc-derived.
  Checked: the whole `http_server.py`, the OpenAI/Auth entrypoints,
  `tokenizer_manager.py`, `managers/utils.py`, and the sgl-router README — all
  fetched from upstream `main` on 2026-12-14 — plus the cached docs
  (`sglang-faq.md`, `sglang-llms.txt`, `sglang-router.md`,
  `sglang-router-readme.md`, `sglang-oai*.md`, `sglang-metrics.md`).
- **The "token budgets charged after the response (so a 429 lands on the NEXT
  request)" behaviour attributed to SGLang during this pass.** No such
  mechanism was found anywhere: SGLang's overload path is a **queue-full 503**
  (tokenizer/mm/scheduler stage queues; `sglang:frontend_queue_full_total`,
  "a 503, or a 503 error item in a stream or batch"), delivered *before or
  during* the request — never a retrospective token charge on a later request.
  The charge-after-response/429-on-next-request pattern is documented verbatim
  for **Envoy AI Gateway** (a sibling folder — `rust/docs/providers/ENVOYGATEWAY/behaviours.md`,
  `/docs/capabilities/traffic/usage-based-ratelimiting.md`, "Token Usage
  Behavior": "Token usage is charged after the response completes… the request
  that crosses the limit succeeds and the next one gets the 429"), and the
  class name in that discussion ("EngineSig") appears only in the session
  notes, not in any checked source. Checked: the full SGLang entrypoint tree
  and router docs (grep for budget/charged/429/EngineSig) and the sourcegraph
  index — nothing to cite. Recorded here rather than guessed into a row.
- **A `/v1/models` failure mode** (the route lists served models; no error
  branch was located). Checked: `http_server.py`'s model routes.
- **The request-schema validation bodies' literal detail texts** (the 400s
  carry `str(exc)` of pydantic/msgspec errors; the enumerated families are in
  messages.md). Checked: the validation handler.
- **The router's own error envelope for the OpenAI surface** (the router
  proxies worker responses; its own 501/401/409/400/202 are documented in its
  README, but the body shape of its worker-proxied errors is the worker's).
  Checked: the README's endpoint and worker-mutation sections.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.