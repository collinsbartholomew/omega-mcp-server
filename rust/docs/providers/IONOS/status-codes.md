# IONOS — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD (both carry `Retry-After`): `429 RATE_LIMIT_EXCEEDED`,
`503 SERVICE_OVERLOADED`, `529 user_overloaded`, `529 server_overloaded`,
`502 UPSTREAM_UNAVAILABLE`. PERMANENT until the caller acts: `400`, `401`, `404`,
`405`, `413`, `422 UPSTREAM_NOT_IMPLEMENTED`, `4xx UPSTREAM_REJECTED`.

IONOS classifies its own errors into four types — **Client** (invalid requests),
**Model** (model serving issues), **Capacity** (rate limiting), **Server**
(internal failures) — and publishes a machine-readable `errorCode` for each.
`529` is the one exception: it uses the OpenAI error format, so its code lives in
`error.code`.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. | Info | Nothing. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` (base URL example) |
| `400` | `VALIDATION_ERROR` — "A field is missing, malformed, or outside its documented range, such as a `temperature` above 2 or a tool definition without a `function.name`." | Error (PERMANENT REJECTION) | "The message names the field. Correct it and resend. Retrying unchanged always fails." | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `400` | `INVALID_JSON` — the request body is not valid JSON. | Error (PERMANENT REJECTION) | Check for a truncated body, a trailing comma, or unescaped characters in a string. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `400` | `INVALID_MULTIPART` — a multipart form (such as an image edit request) could not be parsed. | Error (PERMANENT REJECTION) | Check the form encoding and that every file part has a filename. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `401` | `INVALID_TOKEN` — the token is missing, malformed, expired or revoked. | Error (PERMANENT REJECTION, account-scope) | Check the token value and its expiry; see the troubleshooting page for verification and renewal. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `404` | `MODEL_NOT_SUPPORTED` — the model does not exist, or exists but cannot serve this endpoint (for example an embedding model asked for a chat completion). | Error (PERMANENT REJECTION, model-scope) | Call `/v1/models` for the current list and check the model card's advertised capabilities. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `404` | `ROUTE_NOT_FOUND` — the request path is not an endpoint of this API. | Error (PERMANENT REJECTION) | Check the path against the API reference, including the `/v1` prefix. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `405` | `METHOD_NOT_ALLOWED` — the endpoint exists but does not accept this HTTP method. | Error (PERMANENT REJECTION) | Use the method the API reference specifies for the endpoint. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `413` | `RESOURCE_LIMIT_ERROR` — the request exceeds a documented size or count limit, "such as the number of documents in a rerank request or the size of an inline image". | Error (PERMANENT REJECTION) | Split the request, or pass large media as a remote URL rather than inline. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `422` | `UPSTREAM_NOT_IMPLEMENTED` (Model type) — "The model understood the request but did not implement part of it. For example, a sampling parameter that the model does not support." | Error (PERMANENT REJECTION, model-scope in effect) | "Remove the unsupported parameter, or use a model that offers it. Retrying does not help." | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `4xx` | `UPSTREAM_REJECTED` (Model type) — "The model rejected the request. The status and explanation come directly from the model." | Error (PERMANENT REJECTION) | Read the returned message and adjust the request; "Retrying the same request without changes will result in the same error." | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `429` | `RATE_LIMIT_EXCEEDED` (Capacity type) — "Your contract's rate limit is exhausted." Limits are per contract and per model (default 5 requests/second base, 10 requests/second burst per model and for `GET /v1/models`). | Error (TRANSIENT OVERLOAD — wait for the window) | "Wait for the duration specified in the `Retry-After` header before retrying." Monitor `X-RateLimit-Remaining-Requests` and `X-RateLimit-Reset-Requests` on successful responses to avoid reaching the limit. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` · `/home/omega/.cache/omega-probe/docs/ionos-ratelimits.md` |
| `499` | `CLIENT_DISCONNECTED` — the connection closed before the response was ready because the request was cancelled or the caller timed out. | Info — "The client never receives this error itself; it exists in logs only and is recorded so a canceled request is not counted as a service failure." | No action required. Note "Tokens generated before the disconnect are billed, since the model produced them; canceling only limits further generation, not what was already produced." | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `500` | `CHAT_COMPLETION_ERROR`, `COMPLETION_ERROR`, `EMBEDDING_ERROR`, `IMAGE_ERROR`, `RERANK_ERROR`, `RESPONSES_ERROR`, `CONVERSION_ERROR` (Server type) — "The request failed due to an internal server error … The code identifies which operation failed and is not intended for branching." | Error (TRANSIENT OVERLOAD, but retries are conditional) | "The request may or may not have completed, so retries are only safe for idempotent operations." If it persists, report it with the model, status, `errorCode`, `X-Request-Id`, `X-Gateway-Version`, timestamp and time zone. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` · `/home/omega/.cache/omega-probe/docs/ionos-ratelimits.md` |
| `502` | `UPSTREAM_UNAVAILABLE` (Model type) — "The model could not be reached, or it stopped before it completed answering." | Error (TRANSIENT OVERLOAD) | "Retry after a brief wait." If it persists, check the status page and contact support. "A partial answer is never returned in place of a complete one, and an answer that was not completed is not billed." | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `503` | `SERVICE_OVERLOADED` (Capacity type) — "Too many large requests are currently in flight. Requests above 4 MiB, or those using chunked transfer encoding, are limited to six concurrent requests." | Error (TRANSIENT OVERLOAD) | "Wait for the duration specified in the `Retry-After` header before retrying. To keep requests below the threshold, pass media via remote URLs rather than an inline base64 payload." | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `529` | `user_overloaded` (Capacity type) — "Your own requests are being throttled to protect overall service capacity." | Error (TRANSIENT OVERLOAD) | "Wait for the duration specified in the `Retry-After` header before retrying, then resume sending requests at a lower rate." | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `529` | `server_overloaded` (Capacity type) — "Capacity is currently exhausted across the entire service." The platform "can temporarily shed load on the platform side … instead of processing the request", and "Unlike a `429` response, a `529` response does not mean your contract has exceeded its quota or that your requests alone caused the overload." | Error (TRANSIENT OVERLOAD — the platform's, not the account's) | Wait out `Retry-After` and retry. This is exactly the case the bridge's short overload stand-down is for: it is not a key limit. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` · `/home/omega/.cache/omega-probe/docs/ionos-ratelimits.md` (Service Protection During High Demand) |

## Not established

- **The `4xx` status value that carries `UPSTREAM_REJECTED` and `UPSTREAM_NOT_IMPLEMENTED`.** The docs name the `4xx` class and the `422` code separately; the exact status behind `UPSTREAM_REJECTED` is not published. Checked: `/home/omega/.cache/omega-probe/docs/ionos-errors.md` (whole file).
- **Whether a `503`/`529` can arrive mid-stream.** The OpenAI-compatible surface streams, but no in-stream error event is documented. Checked: `ionos-errors.md`, `ionos-ratelimits.md`, `ionos-llms.txt`.
- **`408`, `409`, `425`, `499`-beyond-the-client case.** Only the codes above appear in the published table.
- **Any dated authenticated probe.** The folder README records an unauthenticated route probe; no capture of headers or bodies is on disk.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.