# SGLANG — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Every string below is **verbatim from SGLang's source or router README**,
fetched from upstream `main` on 2026-12-14
(`python/sglang/srt/entrypoints/openai/protocol.py`, `serving_base.py`,
`serving_chat.py`, `http_server.py`, `python/sglang/srt/utils/auth.py`,
`python/sglang/srt/managers/tokenizer_manager.py`, `managers/utils.py`, and the
sgl-router README). No SGLang server was run on this host. The default envelope
is **SGLang's own**, not OpenAI's:

```
{"object": "error", "message": "<text>", "type": "<type>", "param": "<param|null>", "code": <status>}
```

…and on three routes it transmutes: `/v1/chat/completions` uses the model wire's
envelope when it defines one; `/v1/responses` uses OpenAI's nested
`{"error": {"message", "type", "param", "code"}}` (with `type` = the HTTP
phrase, e.g. `"Bad Request"`); `/v1/messages` uses Anthropic's
`{"type": "error", "error": {"type", "message"}}`. The `type` on the default
surface is the HTTP status **phrase** (`"Bad Request"`), not OpenAI's
`invalid_request_error`.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` (flush) | `Cache flushed.\nPlease check backend logs for more details. (When there are running or waiting requests, the operation will not be performed.)\n` | `/flush_cache` succeeded — but the text is the contract: a flush is skipped (not failed) while requests are running or waiting, and still answers 200. | Treat a 200 as "accepted", and the absence of `Flush cache failed` as the success signal; a hard failure answers **400** with `ret.message` or `Flush cache failed.\n`. | `http_server.py` (`flush_cache`) |
| `400` | `{"object": "error", "message": "Unsupported Media Type: Only 'application/json' is allowed", "type": "Bad Request", "param": null, "code": 400}` | The content-type gate: `validate_json_request` raises a `RequestValidationError` with `loc: ["header", "content-type"]` and this message, which the app's handler turns into the 400 envelope (media type compared after stripping parameters). | Send `Content-Type: application/json`. | `http_server.py` (`validate_json_request` + the validation handler) |
| `400` | `{"object": "error", "message": "Input length (<n> tokens) exceeds the maximum allowed length (<m> tokens). This model's maximum context length is (<k> tokens) on this server.", "type": "Bad Request", "param": null, "code": 400}` | The prompt over `max_req_input_len`. The exact composition is `f"Input length ({input_len} tokens) exceeds the maximum allowed length ({max_req_input_len} tokens). " + get_context_length_sentence(max_req_input_len)` where `get_context_length_sentence` returns `f"This model's maximum context length is {max_tokens} tokens on this server."`. Text-only prompts are **truncated instead** when `allow_auto_truncate` is on ("The input (<n> tokens) is longer than the maximum allowed length (<m> tokens on this server). Truncating the input." is logged, not returned). | Shorten the prompt, or rely on auto-truncate for non-multimodal/non-bidir prompts. | `managers/utils.py` (`get_input_length_error`, `get_context_length_sentence`) · `tokenizer_manager.py` (the raise/truncate branch) |
| `400` | `Multimodal prompt is too long after expanding multimodal tokens. Input length (<n> tokens) exceeds the maximum allowed length (<m> tokens). This model's maximum context length is (<k> tokens) on this server. Use a shorter input.` | The same over-length rejection for multimodal prompts — never truncated, "since a cut can split placeholder tokens". | Shorten the input; truncation is refused for this case. | `managers/utils.py` (`get_input_length_error`, the multimodal branch) |
| `400` | `Nemotron Decision requires the complete prompt in one prefill (<n> tokens, limit <m>); shorten the input or increase the server's prompt budget.` · `Nemotron Decision supports single-token reads only; use /v1/systemone or max_new_tokens <= 1.` | The decision endpoint's own admission rules (single prefill, single-token reads). | Use `/v1/systemone`, or satisfy the limit. | `tokenizer_manager.py` (the Nemotron Decision branches) |
| `400` | `{"error": "<the schema's own error text>"}` | The `/generate` contract gate: "a `/generate` body the Python dataclass parse admitted but the schema rejects is refused here with the schema's own error text" (`generate_contract_error` → the generated decoder's `JsonContractError`). The literal strings live in the protobuf-derived schema, not in the handler. | Fix the body per the schema's message; the check runs before scheduling. | `http_server.py` (`generate_request` + the contract gate) · `entrypoints/api_contract.py` (the docstring) |
| `400` | `{"error": "Request body must be a JSON object."}` | The dumper control route (`/dumper/{method}`) reached with a non-object JSON body. | Send an object. | `http_server.py` (the dumper route) |
| `400` | `{"object": "error", "message": "<the pydantic/msgspec validation text>", "type": "Bad Request", "param": null, "code": 400}` — the default for **every schema validation failure** | FastAPI's stock 422 is overridden to 400 with the legacy envelope: "Override FastAPI's default 422 validation error with 400." The message is `str(exc)` plus `str(exc.errors())` when they differ. | Fix the fields; do not expect a 422 (except on `/v1/systemone`). | `http_server.py` (the `RequestValidationError` handler's default branch) |
| `400` (Responses surface) | `{"error": {"message": "<validation text>", "type": "Bad Request", "param": null, "code": 400}}` | The same schema failure on `/v1/responses`, in OpenAI's nested shape. | Fix the fields; parse the nested envelope. | `http_server.py` (the handler's `/v1/responses` branch) |
| `400` (Anthropic surface) | `{"type": "error", "error": {"type": "invalid_request_error", "message": "<scrubbed, '; '-joined field errors>"}}` | The same schema failure on `/v1/messages`, in Anthropic's envelope with internals scrubbed. | Fix the fields; parse the Anthropic envelope. | `http_server.py` (the handler's `/v1/messages` branch, `_anthropic_validation_message`) |
| `400` (streaming) | The same 400 envelope — returned **before** the 200: "Kick-start the generator to trigger validation before HTTP 200 is sent. If validation fails (e.g., context length exceeded), we can still return a proper HTTP 400 error response instead of streaming it as SSE payload." | A validation failure on a streamed chat request arrives as a normal 400, not an SSE frame. | Check the status line even for streams that fail early. | `openai/serving_chat.py` (the kick-start block) |
| `401` | `{"error": "Unauthorized"}` | The API-key middleware refused the bearer token (missing, or not `Bearer <key>` with a constant-time compare), or a NORMAL route on a server started with `--api-key`. | Send the exact `Authorization: Bearer <key>`; `/health*`, `/liveness*`, `/ready*`, `/metrics*` and `OPTIONS` never require it. | `python/sglang/srt/utils/auth.py` (the middleware's rejection response) |
| `401` (router) | `401` with error code `worker_management_unauthorized` | The router's worker mutations: "Worker mutations require `--worker-management-api-key` and a matching `Authorization: Bearer <key>` header; without the flag they are unavailable." | Send the management key; without the flag the routes do not exist. | sgl-router README (the worker-mutation paragraph) |
| `403` | `{"error": "This endpoint requires admin API key, but this server was started without one (admin-api-key). Restart with --admin-api-key to enable."}` | An ADMIN_FORCE route on a server with no admin key configured. "The Rust server answers with the same text (`ADMIN_KEY_MISSING`)." | Restart with `--admin-api-key`, or drop the call. | `python/sglang/srt/utils/auth.py` (`ADMIN_API_KEY_MISSING_MESSAGE`, the ADMIN_FORCE branch) |
| `500` (stream, invisible on the wire's status) | `data: {"error": {"message": "<the ToolCallParseError text>", "type": "<e.error_type>", ...}}` with the streamed frame carrying status 500 — while the HTTP status stays 200 | A tool-call parse failure mid-stream (`create_streaming_error_response(str(e), e.error_type, 500)`). | Parse the SSE data for the `error` key; the status line will not tell you. | `openai/serving_chat.py` (the `ToolCallParseError` branch of the stream) |
| `500` (Anthropic surface, scrubbed) | `{"type": "error", "error": {"type": "api_error", "message": "Internal server error"}}` | Any ≥500 on `/v1/messages`: "5xx must never echo upstream detail (may contain stack/PII)" — the detail is replaced with this fixed text. | Read the server log; the wire message is deliberately generic. | `http_server.py` (the ≥500 message rule in the HTTPException handler) |
| `404` (Anthropic surface, mapped) | `{"type": "error", "error": {"type": "not_found_error", "message": …}}` | The Anthropic type map carries 404; no raiser was located on the Python surface. | See status-codes.md. | `http_server.py` (the Anthropic map) |
| `503` (Anthropic surface, mapped) | `{"type": "error", "error": {"type": "overloaded_error", "message": …}}` | The Anthropic map's 503 type — note SGLang's 503s are readiness/shutdown only, so `overloaded_error` is the map's word for a status this server raises for health reasons. | See status-codes.md. | `http_server.py` (the Anthropic map) |
| `503` (health) | *(empty body — the bare `503` status)* | `GET /ready` while the tokenizer manager is not ready; `GET /health`/`/health_generate` during graceful shutdown (log line: "Health check request received during shutdown. Returning 503.") or `ServerStatus.Starting`. | Wait for 200; `/health_generate` is the real end-to-end probe (it generates one token). | `http_server.py` (the `/ready`, `health_generate` routes) |
| `501` (router) | `501` with error code `unsupported_endpoint` | The router's routes it does not implement yet: "the stored-response routes under `/v1/responses/`, the Conversations API, `/v1/loads`". | Do not retry; drop the feature. | sgl-router README (the endpoints paragraph) |
| `409` (router) | `409` with error code `stale_revision` | A worker `PUT`/`DELETE` whose `If-Match` revision is not current. | Re-read the worker and retry with its current revision; the revision is "the Worker control record's version, not an HTTP entity tag". | sgl-router README (the worker-mutation paragraph) |
| Worker-creation detail | A failed worker create "remains queryable under its assigned ID and keeps its URL reserved. Retry it with `PUT` using the same ID, URL, and current revision" — and if discovery restored a worker for that URL, "retry and create requests conflict until discovery releases it". | Worker control-plane idempotency semantics. | Reuse the reserved id for the retry; do not mint a new one. | sgl-router README (the worker-mutation paragraph) |

## Not established

- **Any live capture of these bodies.** No SGLang server was run on this host
  during this pass. Checked: the whole of the source files listed above and the
  sgl-router README.
- **The generated schema's verbatim contract-error strings** (they come from
  the protobuf-derived decoder, `proto/sglang/api/v1`). Checked:
  `entrypoints/api_contract.py` — the mechanism is documented, the strings are
  generated.
- **The chat-wire envelope's exact body** for models whose wire defines one
  ("An error in the shape of this handler's wire"): the code path
  (`create_error_response` → `self.chat_wire.error_body(error)`) is verified,
  but which wires define one (and their text) was not enumerated. Checked:
  `openai/serving_chat.py`'s override.
- **A `/v1/models` error body** (no error branch located). Checked: the model
  routes in `http_server.py`.
- **Any 429 body.** No raiser exists on the Python surface; the Anthropic map
  entry is the only occurrence. Checked: the entrypoints and the managers.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.