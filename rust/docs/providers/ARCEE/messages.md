# ARCEE — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Arcee publishes exactly one error schema and no message catalogue: every failure
body is the `Error` object whose single field is `detail` — "Human-readable error
message" (`https://docs.arcee.ai/api-reference/chat-completion.md`, components
`Error`). The only text that can be quoted with confidence is the *description*
the API attaches to each status code; those words are the platform's own.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Any error status, body shape | `{"detail": "<human-readable error message>"}` | The one documented error envelope — a single `detail` string, no error code, no type, no param field. | Read `detail`; there is no machine-readable code to branch on, so a caller classifies by status. | `https://docs.arcee.ai/api-reference/chat-completion.md` (components/schemas/Error) |
| `400` | Description in the API: `Invalid Format` | The request body or a field's shape is wrong. | Correct the request; do not retry. | `https://docs.arcee.ai/api-reference/chat-completion.md` (responses `400`) |
| `401` | Description: `Authentication Fails` | The bearer token is missing, malformed or invalid (keys are `rcai-`-prefixed). | Send a valid `Authorization: Bearer` key. | `https://docs.arcee.ai/api-reference/chat-completion.md` |
| `402` | Description: `Insufficient Balance` | The account's credit is exhausted. | Top up the account. | `https://docs.arcee.ai/api-reference/chat-completion.md` |
| `403` | Description: `Permission Denied` | The key is valid but not permitted for this route or model. | Check the key's permissions in the Arcee Platform. | `https://docs.arcee.ai/api-reference/chat-completion.md` |
| `404` | Description: `Not Found` | The path or the model does not exist. | Check the model name (see the pricing/model list) and the base URL. | `https://docs.arcee.ai/api-reference/chat-completion.md` |
| `422` | Description: `Invalid Parameters` | A parameter failed validation. | Correct the parameters. | `https://docs.arcee.ai/api-reference/chat-completion.md` |
| `429` | Description: `Rate Limit Reached` | The account or the endpoint is rate limited; the docs give no further wording. | Wait and retry. No `Retry-After` or rate-limit header is documented, so the wait is the caller's judgement. | `https://docs.arcee.ai/api-reference/chat-completion.md` |
| `500` | Description: `Server Error` | The platform failed. | Retry with backoff; escalate to support if persistent. | `https://docs.arcee.ai/api-reference/chat-completion.md` |
| `503` | Description: `Server Overloaded` | The platform is over capacity. | Retry with backoff; this is the transient case, not a rejection. | `https://docs.arcee.ai/api-reference/chat-completion.md` |
| `200` (stream) | Framing: `data: {"choices":[{"delta":{"content":"Hello"}}]}` … `data: [DONE]` | Normal streamed completion, terminated by `data: [DONE]`. | Treat a stream that ends without `data: [DONE]` as interrupted. | `https://docs.arcee.ai/api-reference/chat-completion.md` (200 description) · `https://docs.arcee.ai/capabilities/streaming-messages.md` (response example) |
| Usage API (`/api/v1/usage/stats`, `/api/v1/usage/summary`) | Same three descriptions: `Authentication Fails` (401), `Invalid Parameters` (422), `Server Error` (500) — no `Error` schema is declared for these routes, only `application/json` with no content schema. | The usage endpoints document their codes by description alone. | Read the body; nothing more is specified. | `https://docs.arcee.ai/api-reference/usage.md` (responses) |

## Not established

- **The verbatim `detail` text for any status.** Not one example error response is published in any Arcee doc page, and no authenticated probe capture is on disk. Checked: `https://docs.arcee.ai/api-reference/chat-completion.md`, `https://docs.arcee.ai/api-reference/usage.md`, `https://docs.arcee.ai/api-reference/models.md`, `https://docs.arcee.ai/api-reference/your-first-api-call.md`, `https://docs.arcee.ai/capabilities/streaming-messages.md`, `https://docs.arcee.ai/llms.txt` (the full index).
- **Whether the hosted API ever returns a non-standard 5xx or an in-stream error object.** Only the nine codes above exist in the published spec.