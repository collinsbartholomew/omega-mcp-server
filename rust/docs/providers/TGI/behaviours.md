# TGI — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

TGI's docs document behaviours generously (streaming, backends, metrics, launcher
flags) but **no error or retry behaviour** — and the project is in maintenance
mode ("minor bug fixes, documentation improvements and lightweight maintenance
tasks"). The rows below come from the docs where they exist and from the
**router source** where they do not: `router/src/server.rs` (routes, auth,
headers, health), `router/src/infer/mod.rs` (the semaphore, validation order,
backend-health flag, stream continuation), `router/src/chat.rs` (tool calling),
`router/src/validation.rs` (the bound checks), plus the launcher and streaming
docs pages fetched 2026-12-14. No TGI server was run on this host.

The behaviours that dominate routing: **refusal instead of queueing at 128
concurrent requests** (`try_acquire`, non-blocking, 429 before validation);
**one optional API key that is a whole-string case-insensitive equality check
and leaves `/health`, `/metrics`, `/v1/models` open**; a **backend-health flag
that any failed generation flips to unhealthy**; **streams that keep their HTTP
200 even when they fail**; a **permit held for the life of a stream**; and a
**generation continuation loop** that re-validates and keeps generating inside
one request when the finish reason is `length`.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Default port and shape | The inference server listens on **8080** inside the container (`-p 8080:80` in every docker example; the consuming docs use `localhost:8080`), serving the native TGI API and the OpenAI-compatible `/v1` surface on the same port. The chat model name is `"tgi"` (the OpenAI client's `model` value), and `adapter_id` maps a non-`tgi` model to LoRA adapter selection. | One port carries both dialects; a router points at 8080 with either route family. | README (cached `/home/omega/.cache/docs/tgi-readme.md`: `docker run … -p 8080:80 …`, `curl localhost:8080/v1/chat/completions`) · consuming doc (cached `/home/omega/.cache/docs/tgi-consuming.md`) |
| Route inventory | Base (inference) router: `POST /`, `POST /generate`, `POST /generate_stream`, `POST /v1/chat/completions`, `POST /v1/completions`, `POST /vertex`, `POST /invocations` (SageMaker), `POST /tokenize`. Info router (no key check): `GET /`, `GET /info`, `GET /health`, `GET /ping`, `GET /metrics`, `GET /v1/models`, `POST /chat_tokenize`. Swagger UI is served at `/docs` from the generated OpenAPI document. | Four compatibility dialects on one server (native, OpenAI, Vertex, SageMaker) plus a Prometheus endpoint and a **key-free** model list. A keyed deployment is still enumerable via `/v1/models`. | `router/src/server.rs` (the two route registrations and the SwaggerUi mount) |
| Authentication | `--api-key` / `API_KEY` (docker `-e API_KEY=…`). When set, the whole base router is wrapped in an auth middleware: `Authorization` must equal `Bearer <api_key>` **compared case-insensitively** (`token_str.to_lowercase() == api_key.to_lowercase()`); anything else or nothing → bare 401. Off by default. The comparison is a plain string equality — no constant-time compare, no key list, no scopes. | A keyed TGI is all-or-nothing on inference and open on health/metrics/models. A missing or wrong key is indistinguishable (same empty 401). | `router/src/server.rs` (the auth closure and the layering) · launcher reference (`## API_KEY`, `--api-key [env: API_KEY=]`, fetched 2026-12-14) |
| Concurrency: refuse, not queue | `--max-concurrent-requests` / `MAX_CONCURRENT_REQUESTS`, **default 128**, sizes a `tokio::sync::Semaphore`. The route path **`try_acquire_owned`s** a permit — non-blocking — and maps failure to `429 {"error": "Model is overloaded", "error_type": "overloaded"}`. The launcher's own rationale: "Having a low limit will refuse clients requests instead of having them wait for too long and is usually good to handle backpressure correctly." | **The capacity policy is an immediate 429, not an admission queue**: a bench measures the limit by pushing past 128 in-flight requests. There is no `Retry-After` header on this path — the client's own exponential backoff is the only guidance the platform gives. | `router/src/infer/mod.rs` (`try_acquire_owned` in `generate_stream`) · launcher reference (`MAX_CONCURRENT_REQUESTS`, default 128) |
| 429 before validation | Inside `generate_stream`, the semaphore acquire precedes `self.validation.validate(request)`: the permit is taken first, and only then is the request tokenized/validated. | **An overloaded TGI returns 429 for requests that would have been rejected at 422** (bad temperature, empty input, oversized prompt). A router must not read a 429 as "the request was acceptable"; conversely a 422 proves admission succeeded. | `router/src/infer/mod.rs` (the permit acquire at the top of `generate_stream`, validation immediately after) |
| Streaming transport | SSE for `stream: true`; every generation response (streaming or not) carries `X-Accel-Buffering: no` so intermediaries do not buffer; native streams emit token frames with optional `top_tokens` and a final End frame with `details` (`finish_reason`, `generated_tokens`, `seed`, `input_length`) when `details: true`; the OpenAI-compatible surfaces emit OpenAI-shaped chunk events. Mid-stream failures are **yielded as data**, not raised: the HTTP status stays 200. | Streams never change status mid-flight; failure detection must parse the SSE body (an OpenAI-shaped `{"error": {...}}` event). The permit is held for the entire stream (`Ok((_permit, ...))` is kept alive with the response stream) — an abandoned-but-open stream keeps occupying a concurrency slot. | `router/src/server.rs` (the SSE branches, the `X-Accel-Buffering` insert) · `router/src/infer/mod.rs` (`into_openai_event`; the permit's lifetime comment "Keep permit as long as generate_stream lives") · streaming doc (fetched 2026-12-14) |
| Streaming validation quirks | Two validation variants only exist for streams and are yielded **inside** the stream (HTTP 200): `best_of != 1` (`BestOfStream`) and `decoder_input_details == true` (`PrefillDetailsStream`). | A streaming request can start, deliver nothing usable, and end with a validation error event — a client that only checks the HTTP status will treat it as a successful generation of zero tokens. | `router/src/server.rs` (the two `yield Err(err)` in the stream) · `router/src/validation.rs` (the variants) |
| Generation continuation (length loop) | When the backend's finish reason is `Length` and `total_generated_tokens < max_total_new_tokens`, the stream re-validates the extended inputs and continues into a new `generation_stream` — one request can span multiple scheduling rounds ("Continue request"). If re-validation or re-scheduling fails, the accumulated text is emitted with an End frame instead. | One request can outlive a single backend batch; the concurrency permit persists across the whole multi-phase generation, so a long generation holds its slot for its lifetime. | `router/src/infer/mod.rs` (the `matches!(generation_stream.finish_reason, FinishReason::Length)` branch) |
| Timing headers | Generation responses carry `x-validation-time` (tokenize+validate duration) and `x-queue-time` (queued→start duration) in milliseconds, recorded onto the tracing span and mirrored into Prometheus histograms (`tgi_request_validation_duration`, `tgi_request_queue_duration`), plus `x-compute-type` / `x-compute-characters` at request start. | A bench gets server-side latency decomposition without client instrumentation — validation vs queue vs inference are all visible per response and as scrape metrics. | `router/src/server.rs` (the header block and the histogram records) |
| Health semantics | `GET /health` and `GET /ping` answer 200 or 503 `{"error": "unhealthy", "error_type": "healthcheck"}`. The flag is `backend.start_health()` at boot and is stored to `false` on **any** stream error (`inspect_err`), i.e. one failed generation marks the server unhealthy; a healthy response restores it. Inference routes do not consult the flag. | Health is sticky-failure-flavoured: after a single backend hiccup `/health` reports 503 until a successful generation clears it. A monitor should not treat one failed request itself as a health transition. | `router/src/server.rs` (the `health` route) · `router/src/infer/mod.rs` (`backend_health`) |
| Chat template & tools | The chat template comes from the tokenizer/processor config at boot (single or the `default` named variant), and tool calling works by asking the model to emit a specific `no_tool`/tool JSON that the router parses (`parse_output`); a parse failure is a `tool_error` 422. `chat.tools = None` disables tools on non-tool-capable paths, and tool state is rebuilt per turn (`ChatState`). | Tool support is model- and template-dependent at *runtime*: the same request succeeds on a tool-tuned model and yields 422 `tool_error` on another. | `router/src/chat.rs` (`parse_output`, the `ChatState` logic) · `router/src/server.rs` (the chat route) |
| Limits surfaced in validation | The router enforces deployment-set bounds as 422s: `max_best_of`, `max_stop_sequences`, `max_top_n_tokens`, `max_input_length`, `max_total_tokens` (the "memory budget": "Clients will send input sequences and ask to generate max_new_tokens on top… The larger this value, the larger amount each request will be in your RAM and the less effective batching can be"), `max_client_batch_size`, and the 1 GiB image cap in the validation tests. | The limits are all config; a 422's `Given:` numbers tell the caller the effective budget of the deployment they hit. | `router/src/validation.rs` (every range variant) · launcher reference (`--max-total-tokens`, `--max-batch-total-tokens`) |
| Rate limits, retry, backoff | No rate limit, quota, `Retry-After`, retry or backoff behaviour exists anywhere — the only "limit" is the concurrency semaphore's 429, with no timing guidance. | The router gives no server-side retry policy; a client must own its backoff entirely. | Absence verified across `router/src/server.rs`, the validator, the streaming doc and the launcher reference |
| Timeouts | No request/inference timeout knobs in the router; the launcher exposes no `--timeout` flag in the fetched reference. Long generations simply run; the permit bounds concurrency, not duration. | A stuck generation holds its permit indefinitely; the only external bound is the caller's own client timeout. | Absence verified in the launcher reference and the router source (no timeout constants) |
| Pagination | None — no endpoint returns a list with cursors; `/v1/models` is a single object. | Nothing to page through. | `router/src/server.rs` (the route handlers) |
| Idempotency | No idempotency-key support; each request is a fresh generation. | Re-sends are new generations; the caller dedupes by intent. | Absence verified in the router source |
| Tier transitions / billing | None — TGI is free software for self-hosted inference; no accounts, plans or balances exist. | Nothing to bench tier-wise. | README (cached capture) · absence in the router |
| Maintenance mode (forward-looking routing) | "text-generation-inference is now in maintenance mode… This approach is now adopted by downstream inference engines, which we contribute to and recommend using going forward: vllm, SGLang, as well as local engines with inter-compatibility such as llama.cpp or MLX." | New deployments should route to the successor engines (SGLang/vLLM, both covered by their own folders in this inventory); a TGI target should be treated as a maintained-but-frozen endpoint whose error surface is the map in this folder. | README (cached `/home/omega/.cache/docs/tgi-readme.md`, the CAUTION banner at the top) |

## Not established

- **Any live behaviour** (timing-header values, the unhealthy flip's recovery
  time, semaphore latency under load). No TGI server was run on this host
  (needs a GPU/model deployment). Checked: the whole router source and all four
  cached doc pages.
- **Stream keep-alive/ping events.** The docs' streaming page covers the client
  experience but no ping interval or keep-alive frame is documented for TGI
  (unlike llama.cpp's `--sse-ping-interval`). Checked: the streaming doc and the
  router source (no ping emitter found).
- **The `--max-concurrent-requests` interaction with multi-shard/tensor-parallel
  deployments** (the flag is per-deployment; the docs describe tensor parallelism
  but not its relation to the semaphore). Checked: the launcher reference.
- **`/vertex` and `/invocations` route specifics** (schema translation, error
  mapping): both handlers are registered in the same router and share its
  plumbing, but their platform-specific error behaviour is not documented.
  Checked: `server.rs`'s route list; not read handler-by-handler.
- **Auth failure logging or brute-force behaviour** — none exists (no limiter in
  the router). Checked: the auth closure.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.