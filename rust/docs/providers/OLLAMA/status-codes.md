# OLLAMA — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Ollama's error surface has two layers. The **local server** (no authentication,
`http://localhost:11434`) answers with its own codes, including a nonstandard
`499` and a queue-full `503`. The **cloud** layer (ollama.com, reached directly
or through the local server's proxy) adds credential and billing codes. Ollama
documents both in one table at `https://docs.ollama.com/api/errors`.

TRANSIENT OVERLOAD: `429` (request rate or usage limit — wait `Retry-After` when
present), `500`, `502` (cloud model unreachable), `503` (server overloaded,
service temporarily unavailable, or the **local request queue is full** — the
queue-full case is benchmarkable via `OLLAMA_MAX_QUEUE`, default 512).
PERMANENT REJECTION until fixed: `400`, `401`, `402`, `403`, `404`, `413`.
CANCELED, not an error: `499` — the request was canceled before generation began;
it is the caller's own cancellation surfacing as a status.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. Note the streaming exception: a stream that ends without `done: true` is incomplete "even with HTTP `200`". | Info | For `/api/chat` and `/api/generate`, verify the terminal `done: true`; an HTTP 200 that simply ends is an incomplete generation, not a success. | `https://docs.ollama.com/api/errors` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/ollama-errors.md`; URL re-verified 2026-12-14) |
| `400` | Bad Request — "missing parameters, invalid JSON, etc." | Error (PERMANENT REJECTION of this attempt) | Fix the request body. Re-sending the same body cannot succeed. | `https://docs.ollama.com/api/errors` (status-codes list) |
| `401` | Unauthorized — "missing or invalid cloud credentials". For cloud requests **through the local server**, a 401 may include a `signin_url`; opening it signs in. | Error (PERMANENT REJECTION until credentials are fixed; local inference is unaffected) | For direct cloud calls, set a valid `OLLAMA_API_KEY` in the `Authorization: Bearer` header. Through the local server, surface the `signin_url` to the user or run `ollama signin`. | `https://docs.ollama.com/api/errors` · `https://docs.ollama.com/api/authentication` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/ollama-auth.md`) |
| `402` | Payment Required — "model requires paid usage, required usage credits are depleted, or payment failed". | Error (PERMANENT REJECTION until the account is fixed — a billing state, not overload) | Top up credits or fix the payment method; retrying the same call cannot succeed. Distinguish from `429` (a true rate signal) and from `403` (suspension). | `https://docs.ollama.com/api/errors` |
| `403` | Forbidden — "cloud disabled, account suspended, or insufficient permissions". | Error (PERMANENT REJECTION, account/operator-side) | A suspended account or an administrator-disabled cloud needs the account or the `disable_ollama_cloud` setting fixed, not a retry. | `https://docs.ollama.com/api/errors` · cloud-disable setting documented at `https://docs.ollama.com/faq` ("How do I disable Ollama's cloud features?") |
| `404` | Not Found — "model doesn't exist, etc." | Error (PERMANENT REJECTION, model-scope) | Pull the model (`ollama pull <model>`) or use a valid `:cloud` identifier; check the exact model name. | `https://docs.ollama.com/api/errors` · cloud naming at `https://docs.ollama.com/cloud/models` (captured at `/home/omega/.cache/docs/ollama-cloud-models.md`) |
| `413` | Request Entity Too Large — "request or input exceeds an endpoint's size limits". | Error (PERMANENT REJECTION of this payload) | Shrink the request; for audio input the documented caps are up to 4,096 characters for `/v1/audio/speech` and up to 512 MB / 2 hours / WAV at 384 kHz for transcription. | `https://docs.ollama.com/api/errors` · audio caps at `https://docs.ollama.com/api/openai-compatibility` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/ollama-oai.md`) |
| `429` | Too Many Requests — "request rate or usage limit exceeded". When the response includes a `Retry-After` header, wait the specified number of seconds. Documented numeric limit: the cloud `balance` endpoint allows 10 requests per minute per user, shared across API keys and devices. | Error (TRANSIENT OVERLOAD — wait out the window) | Honour `Retry-After` when present; otherwise apply exponential backoff. Treat it as capacity, not as a rejection — the local path, however, is not rate-limited in any documented way. | `https://docs.ollama.com/api/errors` · `https://docs.ollama.com/api/balance` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/ollama-balance.md`) |
| `499` | Nonstandard, **local server only**: the request was canceled before generation began. | Error (caller cancellation — not a provider fault) | Nothing to retry: the client aborted. A handler must not count a 499 against the provider or bench the route on it. | `https://docs.ollama.com/api/errors` ("The local server can also return the nonstandard `499` status when a request is canceled before generation begins") |
| `500` | Internal Server Error. | Error (TRANSIENT OVERLOAD) | Retry after a brief wait; if it persists, inspect the server logs (`ollama serve` output) since the local runtime is operator-controlled. | `https://docs.ollama.com/api/errors` |
| `502` | Bad Gateway — "e.g. when a cloud model cannot be reached". Through the local cloud proxy this is returned "when the proxy cannot reach Ollama's cloud", as a bare `error` string without `error.message` (it occurs before compatibility handling). | Error (TRANSIENT OVERLOAD on the cloud path; no effect on local models) | Retry after a brief wait; if it persists, check connectivity to ollama.com or the cloud-disabled state. Handle both the bare-string and structured envelopes. | `https://docs.ollama.com/api/errors` |
| `503` | Service Unavailable — "server overloaded or a service temporarily unavailable". Documented causes: the **local server returns 503 when its request queue is full** (raise `OLLAMA_MAX_QUEUE`, default 512), and "cloud usage and balance reporting can also return 503 when temporarily unavailable". | Error (TRANSIENT OVERLOAD — the queue-full case is directly benchmarkable) | Retry with backoff; on the local path, raise `OLLAMA_MAX_QUEUE` or reduce concurrency before benching hardware — the queue depth is a documented knob, not a hardware wall. | `https://docs.ollama.com/api/errors` · `https://docs.ollama.com/faq` ("How do I manage the maximum number of requests the Ollama server can queue?") |
| No HTTP status (streaming) | Mid-stream failures arrive as a JSON/NDJSON object with an `error` property **after the response has started**, so "the status code of the response will not be changed". OpenAI/Anthropic-compatible streams carry errors as SSE events in that API's format. | Error (TRANSIENT OVERLOAD or model fault, discovered mid-stream) | Parse the stream for the `error` property even on HTTP 200; do not replay automatically — tokens were already consumed. Anthropic-compatible errors distinguish `authentication_error`, `permission_error`, `rate_limit_error` and `overloaded_error` by `error.type`. | `https://docs.ollama.com/api/errors` ("Streaming errors") |

## Not established

- **The verbatim text of local error messages.** The docs specify the envelope shape (`{"error": "the model failed to generate a response"}` and the example in the streaming section: `{"error":"an error was encountered while running the model"}`) but not a catalogue of local strings. No Ollama server was running on this host during the 2026-12-14 pass (nothing listening on 127.0.0.1:11434; no `ollama` binary installed). Checked: `https://docs.ollama.com/api/errors` and the local port probe of 2026-12-14.
- **`408`, `409`, `425`, `504` or other codes.** The documented table lists only 200/400/401/402/403/404/413/429/499/500/502/503. Checked: the whole of `https://docs.ollama.com/api/errors` (fetched 2026-12-13, re-verified 2026-12-14).
- **Whether the local server ever returns 401.** The docs scope 401 to cloud credentials and state the local API "does not require authentication"; no local 401 case is documented. Checked: `https://docs.ollama.com/api/errors` and `https://docs.ollama.com/api/authentication`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.