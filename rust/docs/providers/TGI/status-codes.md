# TGI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TGI's published documentation contains **no status-code documentation at all**
(grepped across the docs index, the consuming guide and the main docs page:
zero mentions). The full map lives only in the **router source**, which is
therefore the evidence for every row below: `router/src/server.rs` (2445 lines;
the `From<InferError>` mapping, the route handlers' hand-written errors, the auth
layer, the `utoipa` OpenAPI annotations), `router/src/infer/mod.rs` (the
`InferError` enum with verbatim `#[error(...)]` strings and the `error_type()`
mapping), and `router/src/validation.rs` (the `ValidationError` enum, fetched
2026-12-14 from upstream to complete the cached router files). The project is
**in maintenance mode**: "text-generation-inference is now in maintenance mode.
Going forward, we will accept pull requests for minor bug fixes, documentation
improvements and lightweight maintenance tasks. … we contribute to and recommend
using going forward: vllm, SGLang, as well as local engines with inter-compatibility
such as llama.cpp or MLX." The status map below is still the current behaviour of
the code as it stands.

Every error body is the same two-field shape — `{"error": "<text>", "error_type":
"<type>"}` (`ErrorResponse` in `router/src/lib.rs`) — and the status-to-`error_type`
map is the thing to classify on:

- **422** = validation (`validation`, `template_error`,
  `missing_template_variable`, `tool_error`, plus the route-local `suffix not
  supported` and `batch size exceeded`) — PERMANENT REJECTION.
- **424** = `generation` (a backend failure mid-request) — PERMANENT REJECTION of
  this attempt (HTTP `FAILED_DEPENDENCY`).
- **429** = `overloaded` — **TRANSIENT OVERLOAD (bench it)**, and it is raised
  **before validation** (see the row below — an overloaded TGI rejects everything,
  including requests that would have failed validation).
- **500** = `incomplete_generation`, `incomplete_generation_stream`,
  `stream_serialization_error`, and the route-local `headers` — PERMANENT
  REJECTION of this attempt (the connection died mid-generation).
- **503** = `healthcheck` on `GET /health` (`/ping`) when the backend is
  unhealthy — TRANSIENT (service-level), not a per-request overload.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. All inference routes answer 200 with the response (JSON or SSE). Response headers on generation routes carry `x-compute-type`, `x-compute-characters` (the input's char count), `X-Accel-Buffering: no` (streams must not be buffered by an intermediary) and, once generation finishes, the timing headers `x-validation-time` and `x-queue-time` (milliseconds). | Info | Read `x-queue-time` to see backend queueing and `x-validation-time` for the tokenizer/validation cost; `X-Accel-Buffering: no` documents the non-buffering contract. | `router/src/server.rs` (the header inserts at ~line 525; the timing headers at ~lines 390-398; the inspect of the response) |
| `400` | **No documented 400 path exists in the router source.** Requests that other providers would answer with 400 (malformed JSON, unknown fields) are handled by axum's framework layer or by pydantic-style checks in launcher land; the router's own map starts at 401. | — | Do not build routing logic on a TGI 400; the router's own vocabulary is 401/422/424/429/500/503. | Absence verified by grep for `StatusCode::` across `/home/omega/.cache/docs/tgi-server.rs` — only UNAUTHORIZED, UNPROCESSABLE_ENTITY, FAILED_DEPENDENCY, TOO_MANY_REQUESTS, INTERNAL_SERVER_ERROR and SERVICE_UNAVAILABLE occur |
| `401` | Unauthorized — the optional API-key middleware. When `--api-key`/`API_KEY` is set, **every route on the base router** (`/`, `/generate`, `/generate_stream`, `/v1/chat/completions`, `/v1/completions`, `/vertex`, `/invocations`, `/tokenize`) is layered with an auth function that compares the `Authorization` header to `Bearer <api_key>` **case-insensitively, as a whole-string equality** (`token_str.to_lowercase() == api_key.to_lowercase()`); a missing header or any mismatch answers the bare status code — **no body**. Routes outside that layer (the info router: `/`, `/info`, `/health`, `/ping`, `/metrics`, `/v1/models`, `/chat_tokenize`) have no key check. | Error (PERMANENT REJECTION until the credential is fixed) | Send exactly `Authorization: Bearer <key>`. Note: `/health`, `/metrics` and `/v1/models` stay reachable without the key (a liveness probe works on a keyed server), and the 401 carries no JSON — a client expecting an error body gets nothing. | `router/src/server.rs` (the `auth` middleware closure at ~line 2213; the router split into `base_routes` and `info_routes`) · launcher reference (`--api-key` / `API_KEY`, fetched 2026-12-14) |
| `422` | Unprocessable Entity — `ValidationError` from the validation layer, serialized `{"error": "Input validation error: <variant text>", "error_type": "validation"}`. The variants (verbatim from `ValidationError`'s `#[error(...)]` strings): `best_of` must be > 0 and <= {0}. Given: {1}` · ``best_of` != 1 is not allowed for this endpoint` · `you must use sampling when best_of is > 1` · ``seed` must not be set when best_of > 1` · ``best_of` != 1 is not supported when streaming tokens` · ``top_n_tokens` must be >= 0 and <= {0}. Given: {1}` · ``top_n_tokens` != 0 is not allowed for this endpoint` · ``decoder_input_details` == true is not supported when streaming tokens` · ``temperature` must be strictly positive` · ``repetition_penalty` must be strictly positive` · ``frequency_penalty` must be >= -2.0 and <= 2.0` · ``top_p` must be > 0.0 and < 1.0` · ``top_k` must be strictly positive` · ``truncate` must be strictly positive and less than {0}. Given: {1}` · ``typical_p` must be > 0.0 and < 1.0` · `one of max_new_tokens or truncate must be set if a fast tokenizer is not in use` · ``max_new_tokens` must be strictly positive` · ``max_new_tokens` must be <= {0}. Given: {1}` · ``inputs` tokens + max_new_tokens must be <= {0}. Given: {1} inputs tokens and {2} max_new_tokens` · ``inputs` must have less than {0} tokens. Given: {1}` · ``inputs` cannot be empty` · ``stop` supports up to {0} stop sequences. Given: {1}` · `tokenizer error {0}` · `grammar is not supported` · `grammar is not valid: {0}` · `cannot compile regex from schema: {0}` · `base64 encoding is invalid: {0}` · `invalid image: {0}` · `invalid integer: {0}` · `invalid image content: {0}` · `Could not fetch image: {0}` · `Image size {0} bytes exceeds maximum allowed size of {1} bytes` · `Failed to read image data: {0}` · `{0} modality is not supported`. | Error (PERMANENT REJECTION of this attempt) | Fix the parameter the message names; re-sending unchanged cannot succeed. Two variants are **streaming-only** (`best_of` != 1, `decoder_input_details`) and surface inside the SSE stream rather than as an HTTP status. | `router/src/validation.rs` (the whole enum, fetched 2026-12-14 — the cached router files omit it) · `router/src/server.rs` (`InferError::ValidationError` → `StatusCode::UNPROCESSABLE_ENTITY`; the streaming yields of `ValidationError::BestOfStream`/`PrefillDetailsStream`) |
| `422` (route-local) | Unprocessable Entity — two hand-written route bodies: completions with a `suffix` → `{"error": "Suffix is not supported and can be achieved by preprocessing the prompt.", "error_type": "suffix not supported"}`; completions with more prompts than allowed → `{"error": "Number of prompts exceeds the maximum allowed batch size of <n>", "error_type": "batch size exceeded"}` (`info.max_client_batch_size`). | Error (PERMANENT REJECTION) | Drop `suffix`, or split the batch. | `router/src/server.rs` (the two completions-route branches, ~lines 746-770) |
| `422` (template / tool) | Unprocessable Entity — chat-template and tool-call failures: ``Template error: {0}`` (`error_type: "template_error"`, from minijinja), ``Missing template vatiable: {0}`` (`error_type: "missing_template_variable"` — **the misspelling "vatiable" is verbatim in the source**), ``Tool error: {0}`` (`error_type: "tool_error"`; the chat layer raises "Failed to parse generated text: {e} {generated_text:?}" and "Could not convert arguments to JSON map {err}"). | Error (PERMANENT REJECTION — the model's chat template or tool output is malformed) | Fix the chat template, or pick a model whose tool-use output parses. These are *server-content* failures, not caller mistakes, but the caller must change the request to avoid them. | `router/src/infer/mod.rs` (the three variants and `error_type()`) · `router/src/chat.rs` (the two `ToolError` raisers, verbatim) |
| `424` | Failed Dependency — `InferError::GenerationError`: `{"error": "Request failed during generation: {0}", "error_type": "generation"}`. The router maps this to `StatusCode::FAILED_DEPENDENCY` — a backend failure during generation. | Error (PERMANENT REJECTION of this attempt — not a transient signal) | Treat as a hard failure of this request; the underlying `{0}` is the backend's own text. Do not bench as overload. | `router/src/infer/mod.rs` (`GenerationError` + `error_type()`) · `router/src/server.rs` (`From<InferError>`: `InferError::GenerationError(_) => StatusCode::FAILED_DEPENDENCY`) |
| `429` | Too Many Requests — `InferError::Overloaded` (`TryAcquireError`): `{"error": "Model is overloaded", "error_type": "overloaded"}`. Raised by `try_acquire_owned` on the semaphore sized `MAX_CONCURRENT_REQUESTS` (**default 128**: "Having a low limit will refuse clients requests instead of having them wait for too long and is usually good to handle backpressure correctly"). **The acquire happens BEFORE validation** — an overloaded server rejects every request, including one that would fail validation, so a 429 never implies the request was well-formed. `try_acquire` is non-blocking: **TGI refuses, it does not queue**, when the limit is hit. | Error (**TRANSIENT OVERLOAD — bench it**) | Back off and retry (no `Retry-After` header is set on this path — the interval is the caller's), raise `--max-concurrent-requests`, or add replicas. A stream never sees this as an HTTP status (see streaming rows). | `router/src/infer/mod.rs` (`try_acquire_owned` at the top of `generate_stream`, before `self.validation.validate`; `Overloaded(#[from] TryAcquireError)`; `error_type()`) · `router/src/server.rs` (`InferError::Overloaded(_) => StatusCode::TOO_MANY_REQUESTS`) · launcher reference (`MAX_CONCURRENT_REQUESTS`, default 128) |
| `500` | Internal Server Error — three `InferError` variants and one route-local body: `IncompleteGeneration` → `{"error": "Incomplete generation", "error_type": "incomplete_generation"}`; `IncompleteGenerationStream` → `{"error": "Incomplete generation stream", "error_type": "incomplete_generation_stream"}`; `StreamSerializationError` → `{"error": "Stream event serialization error", "error_type": "stream_serialization_error"}`; and on streaming routes a failure to obtain the stream's header channel → `{"error": "Failed to get headers", "error_type": "headers"}`. | Error (PERMANENT REJECTION of this attempt — the generation did not complete) | Re-run the request; the response did not arrive. `incomplete_generation` on the non-streaming path means the backend stream ended early. | `router/src/infer/mod.rs` (the three variants) · `router/src/server.rs` (the mapping and the `Failed to get headers` branch) |
| `503` | Service Unavailable — health only: `GET /health` and `GET /ping` answer 200, or `503 {"error": "unhealthy", "error_type": "healthcheck"}` when the backend's health flag is false (`infer.health()`). The flag is `backend.start_health()` at boot and is flipped to false whenever a stream yields an error (`.inspect_err(\|_err\| self.backend_health.store(false, …))`) — **a single failed generation marks the whole server unhealthy**, and only a new successful response flips it back. | Error (service-level TRANSIENT — a liveness signal, not a per-request overload) | Use `/health` or `/ping` as the gate; a 503 means the backend is marked unhealthy — wait and re-probe rather than firing inference at a dead backend. There is no `Retry-After` on this path. | `router/src/server.rs` (the `health` route and its 503 body) · `router/src/infer/mod.rs` (`backend_health` initialization and the `inspect_err` flip) |

## Not established

- **Any live capture.** No TGI server was run on this host during this pass
  (a GPU/model deployment is required); the rows are router-source-verbatim.
  Checked: the whole of `/home/omega/.cache/docs/tgi-server.rs`,
  `tgi-infer-mod.rs`, `tgi-chat.rs`, `tgi-lib.rs` (the `ErrorResponse` struct is
  the two-field `{error, error_type}`), plus the docs pages
  (`tgi-api.md`, `tgi-consuming.md`, `tgi-docs.html`, `tgi-readme.md`) — none
  documents a status code; `validation.rs` was fetched from upstream on
  2026-12-14 to complete the map.
- **A request-body-size or payload-limit code** (no 413 path exists in the
  router; launcher-side limits like `--max-batch-total-tokens` are budget
  knobs, not rejections). Checked: the router source and the launcher reference.
- **The exact HTTP status for a launcher/startup failure** (the server returns
  framework-level responses before the router mounts). Checked: the docs; no
  such status is documented.
- **Any 502 or 4xx beyond the above.** The router's own vocabulary is exactly
  {200, 401, 422, 424, 429, 500, 503}; anything else comes from axum/utoipa
  defaults or an intermediary. Checked: the status-code grep across
  `server.rs`.
- **Whether the streaming OpenAI error events can carry statuses other than
  422** (`into_openai_event` hard-codes `http_status_code: 422` in the streamed
  error payload, verified in source; the HTTP status line itself stays 200 at
  that point). Checked: `router/src/infer/mod.rs` (`into_openai_event`).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.