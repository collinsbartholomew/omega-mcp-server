# TGI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Every string below is **verbatim from the TGI router source** — the platform's
documentation prints no error text at all. Sources: `router/src/infer/mod.rs`
(the `InferError` enum's `#[error("…")]` strings and the `error_type()` map,
captured 2026-12-13), `router/src/server.rs` (route-level hand-written bodies,
the auth middleware, the `utoipa` OpenAPI examples), `router/src/lib.rs` (the
`ErrorResponse { error, error_type }` shape) and `router/src/validation.rs`
(fetched 2026-12-14 from upstream to complete the cached set). No TGI server was
run on this host.

The body is always two fields — `{"error": "<text>", "error_type": "<type>"}` —
and the **`error_type` is the stable classifier**: `generation`, `overloaded`,
`validation`, `incomplete_generation`, `incomplete_generation_stream`,
`template_error`, `missing_template_variable`, `tool_error`,
`stream_serialization_error`, `headers`, `healthcheck`, plus the route-local
`suffix not supported` and `batch size exceeded`. The `error` text embeds the
specific cause. Two quirks to match on: the `ValidationError` variant texts wrap
everything in `Input validation error: …`, and the template error's key message
contains a source-level misspelling (`vatiable`), which is the current behaviour.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` (timing headers) | `x-validation-time: <ms>`, `x-queue-time: <ms>` (and `x-compute-type`, `x-compute-characters`) on generation responses | The router instruments every request: validation time (`queued - start_time`) and queue time (`start - queued`) in milliseconds, plus the compute type and the input's character count. | Use these instead of guessing where latency goes: `x-validation-time` is tokenization/validation, `x-queue-time` is backend queueing. | `router/src/server.rs` (the header inserts ~lines 390-398, ~line 525) |
| `401` | *(empty body — the bare `401` status)* | `--api-key`/`API_KEY` is set and the `Authorization` header is missing, or is not `Bearer <key>` compared case-insensitively as a whole string. | Send exactly `Bearer <key>`; do not expect a JSON body. | `router/src/server.rs` (the auth middleware closure: `_ => Err(StatusCode::UNAUTHORIZED)` and `None => Err(StatusCode::UNAUTHORIZED)`) |
| `422` | `{"error": "Input validation error: `best_of` must be > 0 and <= <n>. Given: <m>", "error_type": "validation"}` | `best_of` out of the allowed range. | Lower `best_of` (or raise the deployment's `max_best_of`). | `router/src/validation.rs` (`BestOf`) · `router/src/server.rs` (`From<InferError>`) |
| `422` | `{"error": "Input validation error: `best_of` != 1 is not allowed for this endpoint", "error_type": "validation"}` | `best_of` on an endpoint that forbids it (the completions/chat batch routes). | Use `best_of: 1` on these routes. | `router/src/validation.rs` (`BestOfDisabled`) |
| `422` | `{"error": "Input validation error: you must use sampling when `best_of` is > 1", "error_type": "validation"}` | `best_of > 1` with sampling off (temperature 0). | Set a positive temperature when `best_of > 1`. | `router/src/validation.rs` (`BestOfSampling`) |
| `422` | `{"error": "Input validation error: `seed` must not be set when `best_of` > 1", "error_type": "validation"}` | `seed` and `best_of > 1` together. | Drop one. | `router/src/validation.rs` (`BestOfSeed`) |
| `422` | `{"error": "Input validation error: `best_of` != 1 is not supported when streaming tokens", "error_type": "validation"}` (**streaming-only path: yielded inside the SSE stream, HTTP stays 200**) | `best_of != 1` with `stream: true`. | Use `best_of: 1` when streaming. | `router/src/validation.rs` (`BestOfStream`) · `router/src/server.rs` (the streaming branch yields `InferError::from(ValidationError::BestOfStream)`) |
| `422` | `{"error": "Input validation error: `top_n_tokens` must be >= 0 and <= <n>. Given: <m>", "error_type": "validation"}` · ``{ …, "error_type": "validation" }` for `top_n_tokens` != 0 is not allowed for this endpoint` | `top_n_tokens` out of range, or set on an endpoint without the feature. | Match the deployment's `max_top_n_tokens`. | `router/src/validation.rs` (`TopNTokens`, `TopNTokensDisabled`) |
| `422` | `{"error": "Input validation error: `decoder_input_details` == true is not supported when streaming tokens", "error_type": "validation"}` (**streaming-only, in-stream**) | `decoder_input_details` with streaming. | Disable it for streams. | `router/src/validation.rs` (`PrefillDetailsStream`) · `router/src/server.rs` (the yield) |
| `422` | `{"error": "Input validation error: `temperature` must be strictly positive", "error_type": "validation"}` · … `repetition_penalty` must be strictly positive` | Non-positive sampling values. | Send > 0. | `router/src/validation.rs` (`Temperature`, `RepetitionPenalty`) |
| `422` | `{"error": "Input validation error: `frequency_penalty` must be >= -2.0 and <= 2.0", "error_type": "validation"}` · ``top_p` must be > 0.0 and < 1.0` · ``top_k` must be strictly positive` · ``truncate` must be strictly positive and less than <n>. Given: <m>` · ``typical_p` must be > 0.0 and < 1.0` | Range violations on the sampling parameters (note `truncate` is bounded by the model's max). | Fix the range; the `Given:` value is echoed. | `router/src/validation.rs` (`FrequencyPenalty`, `TopP`, `TopK`, `Truncate`, `TypicalP`) |
| `422` | `{"error": "Input validation error: one of `max_new_tokens` or `truncate` must be set if a fast tokenizer is not in use", "error_type": "validation"}` · ``max_new_tokens` must be strictly positive` · ``max_new_tokens` must be <= <n>. Given: <m>` | `max_new_tokens` missing, non-positive, or beyond the deployment's `max_total_new_tokens`-derived bound. | Set a positive `max_new_tokens` inside the deployment's budget. | `router/src/validation.rs` (`UnsetMaxNewTokens`, `NegativeMaxNewTokens`, `MaxNewTokens`) |
| `422` | `{"error": "Input validation error: `inputs` tokens + `max_new_tokens` must be <= <n>. Given: <a> `inputs` tokens and <b> `max_new_tokens`", "error_type": "validation"}` | The prompt plus generation would exceed the deployment's token budget. | Shorten the prompt or `max_new_tokens`; the message carries both numbers. | `router/src/validation.rs` (`MaxTotalTokens`) |
| `422` | `{"error": "Input validation error: `inputs` must have less than <n> tokens. Given: <m>", "error_type": "validation"}` · ``inputs` cannot be empty` | Prompt length beyond `max_input_length`, or an empty prompt. | Shorten or supply a prompt. | `router/src/validation.rs` (`InputLength`, `EmptyInput`) |
| `422` | `{"error": "Input validation error: `stop` supports up to <n> stop sequences. Given: <m>", "error_type": "validation"}` | Too many stop sequences (`max_stop_sequences`). | Trim the list. | `router/src/validation.rs` (`StopSequence`) |
| `422` | `{"error": "Input validation error: tokenizer error <text>", "error_type": "validation"}` · ``grammar` is not supported` · ``grammar` is not valid: <text>` · `cannot compile regex from schema: <text>` · `base64 encoding is invalid: <text>` · `invalid image: <text>` · `invalid integer: <text>` · `invalid image content: <text>` · `Could not fetch image: <text>` · `Image size <n> bytes exceeds maximum allowed size of <m> bytes` · `Failed to read image data: <text>` · `<modality> modality is not supported` | The multimodal/grammar/tokenizer family: bad grammar or JSON-schema regex, invalid base64 image, oversized or unreadable images (the 1 GiB default cap appears in the source's own tests), and unsupported modalities. | Fix the payload; image fetches are server-side, so "Could not fetch image" means the *server* could not reach the URL. | `router/src/validation.rs` (the remaining variants) |
| `422` | `{"error": "Suffix is not supported and can be achieved by preprocessing the prompt.", "error_type": "suffix not supported"}` | `suffix` sent to `/v1/completions`. | Preprocess the prompt instead. | `router/src/server.rs` (the completions route's hand-written 422) |
| `422` | `{"error": "Number of prompts exceeds the maximum allowed batch size of <n>", "error_type": "batch size exceeded"}` | More prompts than `info.max_client_batch_size`. | Split the batch. | `router/src/server.rs` (the batch-size branch) |
| `422` | `{"error": "Template error: <minijinja text>", "error_type": "template_error"}` | The model's chat template failed to render. | Fix the model's template or the variables. | `router/src/infer/mod.rs` (`TemplateError`) |
| `422` | `{"error": "Missing template vatiable: <name>", "error_type": "missing_template_variable"}` | A template variable is missing — **the source spells it "vatiable"**; the wire text is the misspelled one. | Match the intended variable; do not expect correct spelling on the wire. | `router/src/infer/mod.rs` (`MissingTemplateVariable`) |
| `422` | `{"error": "Tool error: Failed to parse generated text: <serde error> <generated text>", "error_type": "tool_error"}` · `{"error": "Tool error: Could not convert arguments to JSON map <err>", "error_type": "tool_error"}` | The model produced tool-call output the chat layer could not parse (the model must emit a specific `no_tool`/tool JSON). | Use a model with usable tool grammar; the full generated text is echoed in the error. | `router/src/chat.rs` (the two `InferError::ToolError` raisers) · `router/src/infer/mod.rs` (`error_type()`) |
| `424` | `{"error": "Request failed during generation: <backend text>", "error_type": "generation"}` | The backend failed during generation; the HTTP status is `FAILED_DEPENDENCY`. | Treat as a hard failure of this attempt; the trailing text is the backend's own. | `router/src/infer/mod.rs` (`GenerationError`) · `router/src/server.rs` (the mapping) |
| `429` | `{"error": "Model is overloaded", "error_type": "overloaded"}` | The concurrency semaphore (`MAX_CONCURRENT_REQUESTS`, default 128) is exhausted — raised **before** the request is even validated, so the body says nothing about the request's validity. | Retry with your own backoff (no `Retry-After` header), raise the limit, or add replicas. | `router/src/infer/mod.rs` (`try_acquire_owned` → `Overloaded`) · launcher reference (`--max-concurrent-requests`, default 128) |
| `500` | `{"error": "Incomplete generation", "error_type": "incomplete_generation"}` | The non-streaming generation ended early/without completing. | Re-run the request. | `router/src/infer/mod.rs` (`IncompleteGeneration`) |
| `500` | `{"error": "Incomplete generation stream", "error_type": "incomplete_generation_stream"}` | The streaming generation ended early. | Re-run; check server logs. | `router/src/infer/mod.rs` |
| `500` | `{"error": "Stream event serialization error", "error_type": "stream_serialization_error"}` | A stream event could not be serialized. | Re-run. | `router/src/infer/mod.rs` (`StreamSerializationError`) |
| `500` | `{"error": "Failed to get headers", "error_type": "headers"}` | A streaming route could not obtain its response-header channel ("Failed to get event sender" class of internal failure). | Re-run. | `router/src/server.rs` (the `Failed to get headers` JSONResponse) |
| `503` | `{"error": "unhealthy", "error_type": "healthcheck"}` | `GET /health` / `GET /ping` with the backend-health flag false. The flag starts false when the backend reports unhealthy at boot and flips false on any stream error; a healthy response restores it. | Wait and re-probe; the inference routes themselves still accept requests (health is a separate gate). | `router/src/server.rs` (the `health` route body) · `router/src/infer/mod.rs` (`backend_health`) |
| Streaming | `data: {"token": {"id": …, "text": …, "logprob": …}, "generated_text": null, …}` SSE frames; the OpenAI-compatible chat stream sends OpenAI-shaped chunk events; a mid-stream failure yields an **OpenAI-shaped error event**: `{"error": {"message": "<the InferError text>", "http_status_code": 422}}` (the 422 is hard-coded in the streamed payload) — while the HTTP status line itself stays 200 | Stream token payloads (native) / OpenAI chunks (compat surface); the error event's shape is deliberate: streams cannot change status mid-flight. | Parse for an `error` key in the SSE data; on `finish_reason`/End frames the native stream emits `details` (finish_reason, generated_tokens, seed, input_length) when `details: true`. | `router/src/infer/mod.rs` (`into_openai_event` with `http_status_code: 422`) · `router/src/server.rs` (the SSE branches) · consuming doc (the streaming examples) |

## Not established

- **Any live capture.** No TGI server was run on this host during this pass.
  Checked: the whole router source and all four cached docs pages (none prints
  an error body).
- **The exact detail text inside `{…}` placeholders for deployment-specific
  bounds** (`max_best_of`, `max_stop_sequences`, `max_input_length`,
  `max_total_tokens` values come from launcher flags). Checked: the launcher
  reference for the flag names; the numbers themselves are deployment config.
- **A 4xx body of any kind** (there is none — the 401 is empty-bodied and the
  422s are the whole family). Checked: the status grep across `server.rs`.
- **Whether the streamed OpenAI error event's `http_status_code` ever differs
  from 422** — the constructor hard-codes 422; no other value appears in the
  source. Checked: `router/src/infer/mod.rs` (`into_openai_event`).
- **The `/vertex` and `/invocations` (SageMaker) routes' error bodies** — they
  share the router's plumbing, but no route-specific text was located for them.
  Checked: `server.rs`'s route registrations (the handlers are shared).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.