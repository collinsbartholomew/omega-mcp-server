# LOCALAI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

LocalAI has **three documented envelope formats**, and which one a caller sees
depends on the endpoint:

- **OpenAI-compatible** (`{"error": {"code", "message", "type", "param"}}`) —
  "used by: /v1/chat/completions, /v1/completions, /v1/embeddings,
  /v1/images/generations, /v1/audio/transcriptions, /models, and other
  OpenAI-compatible endpoints" (API Error Reference).
- **Anthropic** (`{"type": "error", "error": {"type", "message"}}`) — documented
  for `/v1/messages`.
- **Open Responses** (`{"error": {"type", "message", "code", "param"}}`) —
  documented for `/v1/responses`, with types `invalid_request`, `not_found`,
  `server_error`, `model_error`, `invalid_request_error`.

Two live-vs-doc divergences found on v5.2.0 (probes 2026-12-14): the
`/v1/messages` error body is actually the **OpenAI envelope** wrapping the
Anthropic message text (`code=400, message=model is required`), and an unknown
model returns **404**, not the 400 the per-endpoint tables print. Row-level
citations below.

`LOCALAI_OPAQUE_ERRORS=true` ("all error responses return an empty body with
only the HTTP status code") was also live-verified — the opaque mode row is at
the bottom.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` (models) | `{"object":"list","data":[{"id":"broken-gemma","object":"model"}]}` (live); an empty installation answers `{"object":"list","data":[]}` | The model list. Both `GET /v1/models` and `GET /models` answer this shape. | Resolve model ids here before calling inference; an empty list means no model is installed. | Live probe 2026-12-14 (v5.2.0) · `/home/omega/.cache/docs/localai-apierrors.html` (Models table) |
| `200` (version) | `{"version":"v5.2.0 (238b1cbdb5d3c60cb33e62f3afef347c520a6921)"}` (live) | The build version and commit. Note `GET /version` **requires credentials** when authentication is enabled (live: 401 without a key), even though the authentication page lists it among discovery APIs' surroundings. | Use it for capability pinning; send the key. | Live probe 2026-12-14 |
| `200` (chat) | `{"created":…,"object":"chat.completion","id":"…","model":"gemma-3-270m-it-qat","choices":[{"index":0,"finish_reason":"stop","message":{"role":"assistant","content":"Hello!"}}],"usage":{…},"service_tier":"default"}` (live) | Standard OpenAI chat completion object, `service_tier` included. | Nothing — success shape. | Live probe 2026-12-14 |
| `200` (stream) | `data: {"created":…,"object":"chat.completion.chunk","id":"…","model":"…","choices":[{"index":0,"finish_reason":null,"delta":{"role":"assistant","content":null}}],"service_tier":"default"}` then token deltas; headers `Content-Type: text/event-stream`, `Cache-Control: no-cache`, `Transfer-Encoding: chunked` (live) | OpenAI-shaped SSE chunks; the first chunk carries the assistant role with null content, matching OpenAI's convention. | Parse as SSE `data:` frames; the stream ends with `[DONE]` per OpenAI convention (not separately documented by LocalAI). | Live probe 2026-12-14 (v5.2.0, `stream: true`, first four chunks captured) |
| `400` | `{"error":{"code":400,"message":"code=400, message=Bad Request","type":""}}` (live, for no body / missing `model` / no embeddings model configured) | Generic bad-request: "Invalid or malformed request body" or "Model not found in configuration" per the per-endpoint tables — live v5.2.0 collapses these into one body. | Check the body: missing `model`, unknown field, or a body the endpoint requires. Re-sending unchanged cannot succeed. | `/home/omega/.cache/docs/localai-apierrors.html` (per-endpoint tables; e.g. Chat Completions "Invalid or malformed request body → Bad Request", "Model not found in configuration → Bad Request"; Embeddings "No model in the body and no embeddings model configured") · Live probe 2026-12-14 |
| `400` (parse) | `{"error":{"code":400,"message":"code=400, message=failed parsing request body: code=400, message=unexpected EOF, internal=unexpected EOF","type":""}}` (live); documented shape `failed parsing request body: <details>` | The request body cannot be parsed; the trailing text is the underlying parse error. | Repair the JSON. The embedded message names the exact parse failure. | `/home/omega/.cache/docs/localai-apierrors.html` ("All endpoints return a 400 error if the request body cannot be parsed") · Live probe 2026-12-14 |
| `400` (`/v1/messages`) | `{"error":{"code":400,"message":"code=400, message=model is required","type":""}}` (live); documented Anthropic-envelope example `{"type": "error", "error": {"type": "invalid_request_error", "message": "model is required"}}` | A required field is missing on the Anthropic-compat endpoint. **Divergence:** docs print an Anthropic-shaped example, live v5.2.0 returns the OpenAI envelope wrapping the same text. | Add the field. Match on the `model is required` substring, not the envelope, to survive both shapes. | `/home/omega/.cache/docs/localai-apierrors.html` (Anthropic Messages table + example) · Live probe 2026-12-14 |
| `400` (`/v1/messages`, max_tokens) | `max_tokens is required and must be greater than 0` (docs) | `max_tokens` missing or invalid on `/v1/messages`. | Send a positive `max_tokens`. | `/home/omega/.cache/docs/localai-apierrors.html` (Anthropic Messages table) |
| `400` (`/v1/responses`) | `model is required` · `model configuration not found` · `failed to parse input: <details>` · `background=true requires store=true` (docs; Open Responses envelope, `type: invalid_request` / `invalid_request_error`) | Request-shape failures on the Responses API, including the documented coupling `background=true requires store=true`. | Fix the named parameter. The `background`/`store` pairing is a documented rule, not an incidental one. | `/home/omega/.cache/docs/localai-apierrors.html` (Open Responses tables) |
| `400` (`/v1/images/edits`) | `missing image file` · `missing mask file` (docs) | A required multipart file is absent. | Attach the file named by the message. | `/home/omega/.cache/docs/localai-apierrors.html` (Image Editing table) |
| `400` (`/v1/responses/:id/events`) | `response ID is required` · `cannot stream a response that was not created with stream=true` · `starting_after must be an integer` (docs) | The events stream was requested wrongly. | Create the response with `stream=true` first, send an integer `starting_after`. | `/home/omega/.cache/docs/localai-apierrors.html` (Open Responses Events table) |
| `401` | `{"error":{"code":401,"message":"An authentication key is required","type":"invalid_request_error"}}` (live, both for a missing key and for a wrong key); response header `Www-Authenticate: Bearer` | Authentication is enabled and the credential is absent **or** invalid — the message does not distinguish the two (live-probed). | Send one of `Authorization: Bearer <key>`, `x-api-key`, `xi-api-key` (live-probed all three work). Because missing and wrong are indistinguishable, check key presence first. | `/home/omega/.cache/docs/localai-apierrors.html` ("Authentication Errors (401)" example + "The response also includes the header WWW-Authenticate: Bearer") · Live probe 2026-12-14 (v5.2.0) |
| `403` | `Forbidden` (docs, slot-cache row) | Admin-only endpoint reached by a non-admin user; "admin-only endpoints (model management, system settings, traces, agents, etc.) return 403 if accessed by a non-admin user". | Authenticate with an admin identity (legacy API keys are full-admin; user-auth accounts need the admin role). | `/home/omega/.cache/docs/localai-apierrors.html` (slot-cache table + Authorization Errors paragraph) |
| `404` (route) | `{"error":{"code":404,"message":"Resource not found","type":""}}` (live; identical to the documented example) | Undefined route. | Fix the path. (On a keyed server an anonymous caller gets 401 here instead — auth precedes routing, live-probed.) | `/home/omega/.cache/docs/localai-apierrors.html` ("Requests to undefined routes return…") · Live probe 2026-12-14 |
| `404` (model) | `{"error":{"code":404,"message":"model \"nope\" not found. To see available models, call GET /v1/models","type":"invalid_request_error"}}` (live, identical body on chat, completions, embeddings, tokenize, rerank, messages and responses) | Unknown model — and the message itself names the remedy endpoint. | Resolve the id from `GET /v1/models`; do not retry. | Live probe 2026-12-14 (v5.2.0). Docs' per-endpoint tables still print 400/"Bad Request" for model-not-found; the live 404 body is the current behaviour |
| `404` (responses) | `{"error":{"message":"response not found: abc","param":"id","type":"not_found"}}` (live); `previous response not found: <id>` (docs) | Unknown response id (or expired, since the store is local). | Re-create the response; ids do not survive a store reset. | `/home/omega/.cache/docs/localai-apierrors.html` (Open Responses tables) · Live probe 2026-12-14 |
| `404` (events route) | `{"error":{"code":404,"message":"Resource not found","type":""}}` (live, for `GET /v1/responses/<id>/events` on an unknown id) | The events route answers the generic 404 rather than the documented 404 body when the id is unknown. | Treat route-level 404 and response-level 404 as different layers. | Live probe 2026-12-14 |
| `422` | `top_n - should be greater than or equal to 1` (docs) | `top_n` below 1 on `POST /v1/rerank` or `POST /jina/v1/rerank`. | Send `top_n ≥ 1`. | `/home/omega/.cache/docs/localai-apierrors.html` (Reranking table) |
| `500` (load failure) | `{"error":{"code":500,"message":"failed to load model with internal loader: backend not found: llama-cpp","type":""}}` (live) | The internal loader could not start the backend process — here the backend was not installed. The API Error Reference documents the general shape (`Internal Server Error`, "Backend inference failure"); the specific text is live-captured. | Install the backend (`local-ai backends install llama-cpp`), then retry once — but expect the cooldown 503 first (see below). | Live probe 2026-12-14 (v5.2.0; broken model `backend: llama-cpp`, backend absent) · `/home/omega/.cache/docs/localai-apierrors.html` (per-endpoint "Backend inference failure → Internal Server Error") |
| `500` (Anthropic surface) | `model inference failed: <details>` · `prediction failed: <details>` (docs; Anthropic envelope, `error.type: api_error`) | Backend inference failure on `/v1/messages`. | Read the details; the concrete cause is in the server log too. | `/home/omega/.cache/docs/localai-apierrors.html` (Anthropic Messages table) |
| `500` (Responses surface) | `model inference failed: <details>` · `prediction failed: <details>` · `failed to execute tools: <details>` (docs, `type: model_error`); `failed to get MCP config: <details>` · `no working MCP servers found` (docs, `type: server_error`) | The Responses API splits failure domains by `type`: `model_error` = the model/tools, `server_error` = MCP wiring. | Classify on `type` first — an MCP `server_error` is a deployment fix, a `model_error` is a generation problem. | `/home/omega/.cache/docs/localai-apierrors.html` (Open Responses tables) |
| `500` (Responses events) | `failed to get events: <details>` (docs, `type: server_error`) | The event store could not be read. | Retry or restart; check logs for the details. | `/home/omega/.cache/docs/localai-apierrors.html` (Open Responses Events table) |
| `500` (models listing) | `Internal Server Error` (docs) | `GET /v1/models` failed to list models. | Check the models path and its permissions. | `/home/omega/.cache/docs/localai-apierrors.html` (Models table) |
| `500` (images/edits) | `failed to prepare storage` (docs) | Storage preparation failed before image editing. | Check the generated-content path and disk space. | `/home/omega/.cache/docs/localai-apierrors.html` (Image Editing table) |
| `503` (cooldown) | `{"error":{"code":503,"message":"model \"broken-gemma\" load is in cooldown after a recent failure; retry after 8s","type":""}}` (live; `Retry-After: 8`; after a second failure `Retry-After: 20`) | The model-load cooldown is active after a recent load failure; the message names the model and echoes the remaining window in seconds. | Wait `Retry-After` seconds, retry once; if the load keeps failing the window doubles (10s → 20s → … up to 5m). Fix the load or set `--model-load-failure-cooldown 0`. | Live probe 2026-12-14 (v5.2.0) · `/home/omega/.cache/docs/localai-rt-errors.html` (cooldown row, "The window starts at --model-load-failure-cooldown (default 10s) and doubles per consecutive failure up to 5m") |
| `503` (opaque of everything) | Empty body, `Content-Length: 0`, status only (live, with `LOCALAI_OPAQUE_ERRORS=true`) | "When LOCALAI_OPAQUE_ERRORS=true is set, all error responses return an empty body with only the HTTP status code. This is a security hardening option that prevents information leaks." Live-confirmed for 401, 400 and unknown-route (401 there, since auth precedes routing). | In opaque mode classify by status alone; the message table above does not apply. The real cause is only in the server log. | `/home/omega/.cache/docs/localai-apierrors.html` ("Opaque Errors Mode") · Live probe 2026-12-14 (v5.2.0, `LOCALAI_OPAQUE_ERRORS=true`) |
| `503` (cluster/ready) | No body documented for the node cases ("HTTP 503 with no available nodes…", "HTTP 503 with no node has enough free memory…", "HTTP 503 with the scheduling rule of the model cannot be read"); `/readyz` answers 503 while a graceful shutdown drains | Cluster capacity / scheduling / shutdown states, each with a `Retry-After` header per the runtime-errors page. | Retry after the header; for the scheduling-rule case check database load and the frontend logs. | `/home/omega/.cache/docs/localai-rt-errors.html` · CLI reference `/tmp/localai-cli.txt` (`--shutdown-timeout` row: "/readyz answer[s] 503") |
| `501` | `slot save and restore is not supported by this model's backend` (docs) | The backend cannot save/restore slots. | Drop the call; it is a backend capability, not a transient. | `/home/omega/.cache/docs/localai-apierrors.html` (Slot cache table) |
| `507` | `the saved state is larger than the 8589934592 byte limit and was deleted` (docs) | The saved slot state exceeded 8 GiB and was deleted. | Re-save smaller; do not retry the restore. | `/home/omega/.cache/docs/localai-apierrors.html` (Slot cache table) |
| `412` | `slot save/restore is disabled` (docs) | Backend save/restore off, or the saved file no longer matches its record. | Re-save the slot. | `/home/omega/.cache/docs/localai-apierrors.html` (Slot cache table) |
| `404`/`400` (slots) | `invalid id: expected 32 lowercase hex characters` (400) · `no saved state with this id for this model` (404) · `slot save and restore is disabled for this model: set the slot_save_path option` (400) (docs) | Slot-cache id/format/configuration failures; the message text names the exact expectation (32 lowercase hex). | Match the id format; set `slot_save_path` on the model. | `/home/omega/.cache/docs/localai-apierrors.html` (Slot cache table) |
| Runtime strings (log layer) | `could not load model: ...` · `could not load model (no success): ...` · `could not load model - all backends returned error: ...` · `grpc service not ready` · `failed to load model: ...` · `Backend was terminated by the watchdog` (docs: "The left column is the string as it appears in the LocalAI server log (or, for the cooldown case, in the HTTP response)") | Backend load failures: the `...` is the backend engine's own message ("its wording can change between versions. Match on the LocalAI prefix (could not load model, grpc service not ready) and read the trailing text as the backend's diagnosis"). The watchdog string means an expected idle/busy kill, not a crash. | These live at HTTP 500 (real text only in the server log) or 503 (cooldown). Match on the prefix, read the trailing text for the cause: out of memory, missing library, unsupported quantization, illegal instruction, corrupt GGUF. | `/home/omega/.cache/docs/localai-rt-errors.html` (Symptom table + "How to read the real error") |

## Not established

- **The verbatim `429` body from the inference lanes.** The runtime-errors page
  establishes the two 429 reasons ("Per-model concurrency limit reached",
  "backend inference is saturated") and that both carry `Retry-After`, but
  prints no body. Checked: the whole runtime-errors page and the CLI reference.
- **The literal bodies for the cluster `503` cases** (no healthy nodes, no free
  memory, scheduling rule unreadable) — the page names each case and states the
  `Retry-After` header, without a body. Checked: the runtime-errors page.
- **The `409` body** (duplicate token): the global table has one line and no
  example. Checked: the API Error Reference.
- **A live `/v1/messages` or `/v1/responses` Anthropic-format error envelope.**
  Live v5.2.0 returned the OpenAI envelope on `/v1/messages`; the documented
  Anthropic-shaped example body was never observed on the wire. Checked: live
  probes 2026-12-14 against `/v1/messages` (missing model, unknown model) and
  `/v1/responses` (missing model, unknown model, unknown id).
- **The `[DONE]` sentinel and keep-alive/ping events on the SSE stream.** The
  docs' streaming material covers overhead benchmarks, not the event grammar;
  the live capture saw role/delta chunks but no ping frames. Checked: the
  performance page (re-fetched 2026-12-14, `/tmp/localai-perf.txt`) and the
  live stream probe.
- **Any live capture from the app surface** (auth endpoints, chats, plugins,
  P2P) — those 429/410/501 rows come from the live server's OpenAPI spec
  (`/swagger/doc.json`, captured 2026-12-14), which documents descriptions, not
  bodies. Not probed live in this pass. Checked: the captured spec.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.