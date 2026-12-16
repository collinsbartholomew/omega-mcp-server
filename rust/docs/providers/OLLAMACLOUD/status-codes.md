# OLLAMACLOUD — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Ollama Cloud is the hosted inference service at `https://ollama.com/v1` (and the
native `https://ollama.com/api`). It shares Ollama's documented status table with
the local server, but only the cloud rows can actually fire here: the catalog is
public (probed 200 without a key on 2026-12-14) while inference and metering
endpoints are credential-gated (probed 401).

TRANSIENT OVERLOAD: `429` (request rate or usage limit — `Retry-After` when
present), `500`, `502` (cloud model cannot be reached), `503` (server overloaded,
service temporarily unavailable — also the documented state of usage/balance
reporting).
PERMANENT REJECTION until fixed: `400`, `401`, `402`, `403`, `404`, `413`. The
`402` is a billing state — depletion or payment failure — and must not be
confused with the `429` rate window.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. Cloud catalog endpoints answer without a key. | Info | Use `GET /v1/models` and `GET /api/tags` for route discovery before spending a credential. | Live probe 2026-12-14: `GET https://ollama.com/v1/models` (no key, and with a junk key — both `200`, `{"object":"list","data":[{"id":"gpt-oss:20b",...}]}`) · `GET /v1/models/gpt-oss:20b` → `200` · `GET /api/tags` → `200` |
| `400` | Bad Request — "missing parameters, invalid JSON, etc." (shared table). | Error (PERMANENT REJECTION of this attempt) | Fix the request body; the cloud API cannot parse it. | `https://docs.ollama.com/api/errors` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/ollama-errors.md`; URL re-verified 2026-12-14) |
| `401` | Unauthorized — "missing or invalid cloud credentials". Two live envelopes observed: the OpenAI-compatible chat path returns `{"error":{"message":"Unauthorized","type":"api_error","param":null,"code":null}}`; the native and System One paths return the bare string `{"error":"Unauthorized"}` / `{"error":"invalid credentials"}` (balance, usage). | Error (PERMANENT REJECTION until the credential is fixed) | Set a valid `OLLAMA_API_KEY` in `Authorization: Bearer` (the Anthropic-compatible Messages API also accepts `x-api-key`; a valid `Authorization` credential takes precedence). Keys do not expire — revoke at `ollama.com/settings/keys`. | Live probes 2026-12-14: `POST /v1/chat/completions` (junk key) → `401` structured; `POST /v1/systemone` (junk key) → `401` `{"error":"Unauthorized"}`; `GET /api/balance` and `GET /api/usage?range=24h` (junk key) → `401` `{"error":"invalid credentials"}` · `https://docs.ollama.com/api/authentication` (captured at `/home/omega/.cache/docs/ollama-auth.md`) |
| `402` | Payment Required — "model requires paid usage, required usage credits are depleted, or payment failed". | Error (PERMANENT REJECTION until the account is fixed — billing, not overload) | Top up credits or fix payment; check `/api/balance` (included period + purchased credits). Retrying cannot succeed; do not bench. | `https://docs.ollama.com/api/errors` · balance semantics at `https://docs.ollama.com/api/balance` (captured at `/home/omega/.cache/docs/ollama-balance.md`) |
| `403` | Forbidden — "cloud disabled, account suspended, or insufficient permissions". | Error (PERMANENT REJECTION, account/operator-side) | A suspended account or a permission gap needs the account fixed; no retry. | `https://docs.ollama.com/api/errors` |
| `404` | Not Found — "model doesn't exist, etc." | Error (PERMANENT REJECTION, model-scope) | Use an identifier from `https://ollama.com/api/tags` (direct requests) — e.g. `gemma4:31b` — not a `:cloud` name, which only resolves through a signed-in local server. | `https://docs.ollama.com/api/errors` · naming at `https://docs.ollama.com/cloud/models` (captured at `/home/omega/.cache/docs/ollama-cloud-models.md`) |
| `413` | Request Entity Too Large — "request or input exceeds an endpoint's size limits". | Error (PERMANENT REJECTION of this payload) | Shrink the request; documented input caps: `/v1/audio/speech` `input` up to 4,096 characters, transcription file up to 512 MB / 2 hours. | `https://docs.ollama.com/api/errors` · caps at `https://docs.ollama.com/api/openai-compatibility` (captured at `/home/omega/.cache/docs/ollama-oai.md`) |
| `429` | Too Many Requests — "request rate or usage limit exceeded". When the response includes a `Retry-After` header, "wait the specified number of seconds before retrying". Documented numeric limit: the cloud `balance` endpoint allows 10 requests per minute per user, shared across API keys and devices. | Error (TRANSIENT OVERLOAD) | Honour `Retry-After`; otherwise back off. Metering endpoints are far tighter than inference — poll usage/balance at most once a minute. | `https://docs.ollama.com/api/errors` · `https://docs.ollama.com/api/balance` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/ollama-balance.md`) |
| `500` | Internal Server Error. | Error (TRANSIENT OVERLOAD) | Retry after a brief wait; no local logs to consult on a hosted route. | `https://docs.ollama.com/api/errors` |
| `502` | Bad Gateway — "e.g. when a cloud model cannot be reached". | Error (TRANSIENT OVERLOAD on the model path) | Retry; a persistent 502 on one model while others answer is a model-side signal, not an account one. | `https://docs.ollama.com/api/errors` |
| `503` | Service Unavailable — "server overloaded or a service temporarily unavailable"; "cloud usage and balance reporting can also return 503 when temporarily unavailable". | Error (TRANSIENT OVERLOAD) | Back off and retry; if only `/api/usage` or `/api/balance` answer 503 while inference succeeds, the metering plane is the fault. | `https://docs.ollama.com/api/errors` |
| No HTTP status (streaming) | Mid-stream errors arrive after the response starts, so the status is not changed; OpenAI/Anthropic-compatible streams carry them as SSE events, Anthropic-compatible distinguishing `authentication_error`, `permission_error`, `rate_limit_error`, `overloaded_error`. | Error (discovered mid-generation) | Parse the stream for errors even on 200; do not replay automatically. | `https://docs.ollama.com/api/errors` ("Streaming errors") |

## Not established

- **The full text of a successful inference body, logprobs, or per-model limits.** Not covered by the error pages; the catalog probe carries only id/object/created/owned_by (no pricing, no context window — consistent with the README's "catalog carries per-model pricing: false"). Checked: `GET /v1/models` and `GET /api/tags` (2026-12-14) and the captured cloud/model pages.
- **A live 402/403/404/413/429/503 on the inference path.** Only `401` was provoked without a valid key; the rest are documented states. Checked: `POST /v1/chat/completions` and `POST /v1/systemone` with a junk key (2026-12-14).
- **Whether the cloud OpenAI-compatible surface ever returns the bare-string envelope.** The bare shape was observed on `/api/*` (native) and on `/v1/systemone`; the structured shape on `/v1/chat/completions`. Checked: those probes (2026-12-14).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.