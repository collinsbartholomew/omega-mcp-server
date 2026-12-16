# ARCEE — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: `500`, `503` (Arcee's own words: "Server Error" and "Server
Overloaded"). PERMANENT REJECTION: `400`, `401`, `402`, `403`, `404`, `422`.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success — "Chat completion result. When `stream: true`, the response is returned as `text/event-stream` instead of JSON, with OpenAI-style `data: {chunk}\n\n` framing terminated by `data: [DONE]\n\n`." | Info | For streams, read to the `data: [DONE]` terminator; an early close without it is an interrupted stream. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `200`) |
| `400` | "Invalid Format" — the request body or a field's shape is wrong. | Error (PERMANENT REJECTION) | Correct the request; do not retry. The error body is the single `Error` object (`detail`). | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `400`) |
| `401` | "Authentication Fails" — the bearer token is missing, malformed or invalid (keys are prefixed `rcai-`). | Error (PERMANENT REJECTION, account-scope) | Send `Authorization: Bearer <key>`. Do not retry. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `401`, security scheme) |
| `402` | "Insufficient Balance" — the account is out of credit. | Error (PERMANENT REJECTION, account-scope) | Top up; do not retry, no model on this key answers while it holds. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `402`) · `rust/crates/omega-bridge/src/upstream.rs` (`401..=403` = Account) |
| `403` | "Permission Denied" — the key is valid but not permitted for this model or route. | Error (PERMANENT REJECTION, account-scope) | Check the key's permissions on the Arcee Platform; do not retry. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `403`) |
| `404` | "Not Found" — the path or model does not exist. | Error (PERMANENT REJECTION, model-scope) | Check the model name against the pricing/model list; the model is not routable on this key. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `404`) · `rust/crates/omega-bridge/src/upstream.rs` (`404` = Model) |
| `422` | "Invalid Parameters" — the request parsed but a parameter failed validation. | Error (PERMANENT REJECTION) | Correct the parameters; do not retry. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `422`) |
| `429` | "Rate Limit Reached". | Error (TRANSIENT OVERLOAD unless a quota ceiling) | Wait and retry. No `Retry-After` header or rate-limit header is documented for this endpoint — see behaviours. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `429`) |
| `500` | "Server Error". | Error (TRANSIENT OVERLOAD) | Retry with backoff; if it persists, contact support. Nothing in the docs distinguishes a caller's model failure from the platform's. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `500`) |
| `503` | "Server Overloaded" — the platform's own overload answer. | Error (TRANSIENT OVERLOAD) | Retry with backoff; the queue depth is the endpoint's, so a short stand-down is the right response. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `503`) |
| `401` / `422` / `500` (management API) | The same three codes on `/api/v1/usage/stats` and `/api/v1/usage/summary` ("Authentication Fails", "Invalid Parameters", "Server Error"). | Error | Same handling as on the inference path. | `https://docs.arcee.ai/api-reference/usage.md` (responses) |

## Not established

- **The verbatim text of any error body.** The only schema published is `Error` = `{"detail": "<human-readable error message>"}`, and no example response body appears in the docs. No dated probe capture of an authenticated Arcee call is on disk.
- **Whether a `429` or `503` carries `Retry-After` or any `x-ratelimit-*` header.** Checked: `https://docs.arcee.ai/api-reference/chat-completion.md` (no header is mentioned in the operation or its responses), `https://docs.arcee.ai/api-reference/usage.md`, `https://docs.arcee.ai/api-reference/models.md` is the only other reference page.
- **Any numeric rate limit.** No RPM/TPM table, concurrency limit or tier table appears anywhere in the Arcee documentation index (`https://docs.arcee.ai/llms.txt`), which lists pricing but no rate-limit page.
- **`408`, `409`, `413`, `425` or any non-standard 5xx on the inference path.** Only the nine codes above appear in the published response list.
- **Which status a cold/loading model returns.** No cold-start behaviour is documented for the hosted API.