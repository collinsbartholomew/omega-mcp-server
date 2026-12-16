# IONOS — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

IONOS prints two verbatim bodies — the standard envelope and the `529` variant —
and states plainly which field to trust: "Branch on `errorCode` rather than on
`message`. The message is written for people and may be reworded, while the code
is part of the API contract."

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Any coded error | `{"httpStatus": 400, "messages": [{"errorCode": "VALIDATION_ERROR", "message": "field 'messages' must not be empty"}]}` | The standard envelope: an `httpStatus` plus a **list** of messages, each with an `errorCode` and a human-readable `message`. "A request that fails validation in more than one way returns one entry per problem, so a client can report them together." | Read `messages[].errorCode`; expect possibly more than one entry per response. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` (Error format) |
| `529` | `{"error": {"message": "The service is temporarily overloaded. Please try again shortly.", "type": "overloaded_error", "code": "server_overloaded"}}` | The `529` overload response is the one exception to the `messages[]` envelope — it "follows the OpenAI error format", so its code lives in `error.code`. | Read `error.code` (`server_overloaded` or `user_overloaded`), never `messages[]`, on a 529. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` (Capacity errors) |
| `529` with `code: user_overloaded` | Same envelope, `code: "user_overloaded"` | "Your own requests are being throttled to protect overall service capacity." | Wait for `Retry-After`, then resume at a lower rate. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `529` with `code: server_overloaded` | Same envelope, `code: "server_overloaded"` | "Capacity is currently exhausted across the entire service." Platform-side load shedding, not the caller's quota. | Wait for `Retry-After` and retry; do not bench the account. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` · `/home/omega/.cache/omega-probe/docs/ionos-ratelimits.md` |
| `400` | `errorCode: VALIDATION_ERROR` — e.g. `field 'messages' must not be empty` | A field is missing, malformed or out of range (a `temperature` above 2, a tool definition without `function.name`). | The message names the field; correct and resend. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `400` | `errorCode: INVALID_JSON` | Body is not valid JSON. | Check for a truncated body, trailing comma, or unescaped characters. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `400` | `errorCode: INVALID_MULTIPART` | A multipart form (e.g. image edit) could not be parsed. | Check the form encoding and that every file part has a filename. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `401` | `errorCode: INVALID_TOKEN` | Token missing, malformed, expired or revoked. | Check the token and its expiry; renew it. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `404` | `errorCode: MODEL_NOT_SUPPORTED` | The model does not exist, or cannot serve this endpoint (an embedding model asked for chat). | Call `/v1/models`; check the model card's capabilities. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `404` | `errorCode: ROUTE_NOT_FOUND` | The path is not an endpoint of this API. | Check the path including the `/v1` prefix. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `405` | `errorCode: METHOD_NOT_ALLOWED` | The endpoint does not accept this method. | Use the documented method. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `413` | `errorCode: RESOURCE_LIMIT_ERROR` | A documented size or count limit was exceeded (rerank document count, inline image size). | Split the request or pass media by remote URL. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `429` | `errorCode: RATE_LIMIT_EXCEEDED` | The contract's rate limit is exhausted. | Wait for `Retry-After`; monitor `X-RateLimit-Remaining-Requests` / `X-RateLimit-Reset-Requests`. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` · `/home/omega/.cache/omega-probe/docs/ionos-ratelimits.md` |
| `499` | `errorCode: CLIENT_DISCONNECTED` | The client closed the connection before the response was ready. Logs only — the client never sees it. | No action; tokens already generated are billed. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `4xx` | `errorCode: UPSTREAM_REJECTED` | The model itself rejected the request; status and explanation come from the model. | Read the message and adjust; retrying unchanged repeats the error. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `422` | `errorCode: UPSTREAM_NOT_IMPLEMENTED` | The model understood the request but did not implement part of it (an unsupported sampling parameter). | Remove the parameter or switch model. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `502` | `errorCode: UPSTREAM_UNAVAILABLE` | The model could not be reached, or stopped before completing. | Retry after a brief wait; no partial answer is substituted. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `503` | `errorCode: SERVICE_OVERLOADED` | Too many large requests in flight; requests above 4 MiB or using chunked transfer are capped at six concurrent requests. | Wait for `Retry-After`; pass media by remote URL to stay under the threshold. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| `500` | `errorCode: CHAT_COMPLETION_ERROR` / `COMPLETION_ERROR` / `EMBEDDING_ERROR` / `IMAGE_ERROR` / `RERANK_ERROR` / `RESPONSES_ERROR` / `CONVERSION_ERROR` | Internal server error on IONOS infrastructure; the code names the failed operation and "is not intended for branching". | Retry only if the operation is idempotent; report persistently with headers. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` |
| Unknown code | *whatever it is* | "Treat an error code you do not recognize as a generic failure of its HTTP status class. New codes may be added, and a client that rejects unknown codes breaks when one is." | Fall back to the status class rather than failing closed. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` (Note) |
| OpenAPI-style client exceptions | Status→exception mapping published: `400`,`413` → `BadRequestError`; `401` → `AuthenticationError`; `404` → `NotFoundError`; `422` → `UnprocessableEntityError`; `429` → `RateLimitError`; `5xx` → `InternalServerError`; no response → `APIConnectionError` / `APITimeoutError`. | The API is OpenAI-compatible, so the `openai` library raises its usual types by status. | Catch the library's exceptions; read `errorCode` from the body when more precision is needed. | `/home/omega/.cache/omega-probe/docs/ionos-errors.md` (Handling errors in Python) |

## Not established

- **The `message` text for anything other than the two printed examples** (`field 'messages' must not be empty` and the 529 overload string). Checked: `/home/omega/.cache/omega-probe/docs/ionos-errors.md`, `ionos-ratelimits.md`, `ionos-llms.txt` — the table publishes causes and solutions, not message strings.
- **The exact `4xx` status behind `UPSTREAM_REJECTED`** (and whether it shares the `422` of `UPSTREAM_NOT_IMPLEMENTED`).
- **Whether a `503`/`529` can arrive mid-stream**, and what an in-band stream error looks like.
- **Any dated probe capture.** The folder README records only an unauthenticated route probe.