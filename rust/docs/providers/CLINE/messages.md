# CLINE — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

"All errors follow the OpenAI error format"
(`/tmp/pdocs/cl-errors.md`, `https://docs.cline.bot/api/errors`):

```json
{
  "error": {
    "code": 401,
    "message": "Invalid API key",
    "metadata": {}
  }
}
```

`code` is the "HTTP status code or error identifier" (number or string), `message`
is human-readable, and `metadata` may carry "provider details, request IDs".
Cline prints the generic envelope plus the mid-stream frame; the probe row below
is dated 2026-12-14T05:25Z (`/tmp/probe-results.txt`).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` (probe — verbatim live body) | `{"error":"Unauthorized: Please make sure you're using the latest version of Cline and re-authenticate your Cline account."}` | The unauthenticated `POST https://api.cline.bot/api/v1/chat/completions` refusal; the response carried `X-Request-Id: vKZMTMhwPzgcHRFLEFxQdPMSmNgGAlcN` (models route) / `OLKwpPPGYJCCgoxTiUAAUnCEfxCWwbTZ` (chat route). | Authenticate the Cline account / refresh the token; the message explicitly names re-authentication, so a stale account token is the expected cause. | `/tmp/probe-results.txt` (2026-12-14) |
| `401` (documented example body) | `{"error":{"code":401,"message":"Invalid API key","metadata":{}}}` | The documented envelope for an invalid or missing key. | Verify the key in the `Authorization: Bearer` header. | `/tmp/pdocs/cl-errors.md` (Error Format) |
| Mid-stream context overflow | `{"choices":[{"finish_reason":"error","error":{"code":"context_length_exceeded","message":"The input exceeds the model's maximum context length."}}]}` | Input tokens exceed the model's window — discovered only after the stream began. | Trim history/lower `max_tokens`; the request-side fix, not a retry. | `/tmp/pdocs/cl-errors.md` (Mid-Stream Errors) |
| Mid-stream safety block | `error.code = "content_filter"` — "Content was blocked by a safety filter" | A safety filter stopped generation mid-stream. | Treat the output as blocked; do not retry identical content. | `/tmp/pdocs/cl-errors.md` (Mid-Stream Errors table) |
| Mid-stream rate limit | `error.code = "rate_limit"` — "Rate limit hit during generation" | The rate limit was hit while the response was generating. | Retry the full request with exponential backoff. | `/tmp/pdocs/cl-errors.md` (Mid-Stream Errors table; When to Retry) |
| Mid-stream upstream failure | `error.code = "server_error"` — "Upstream provider failed during generation" | The upstream provider failed after the stream started. | Retry the full request with backoff. | `/tmp/pdocs/cl-errors.md` (Mid-Stream Errors table) |
| `400` | Body text not published — documented cause: "Malformed request body, missing required fields" | The request itself is wrong. | "Check your JSON syntax and required parameters". | `/tmp/pdocs/cl-errors.md` (HTTP Errors) |
| `402` | Body text not published — documented cause: "Insufficient credits" | The account's credits are exhausted. | "Add credits at [app.cline.bot](https://app.cline.bot)". | `/tmp/pdocs/cl-errors.md` (HTTP Errors) |
| `403` | Body text not published — documented cause: "Key does not have access to this resource" | The key lacks permission for the resource/model. | "Check key permissions". | `/tmp/pdocs/cl-errors.md` (HTTP Errors) |
| `404` | Body text not published — documented cause: "Invalid endpoint or model ID" | Wrong URL or a model ID not in `provider/model-name` form. | "Verify the URL and model ID format". | `/tmp/pdocs/cl-errors.md` (HTTP Errors); `/tmp/pdocs/cl-models.md` |
| `429` | Body text not published — documented cause: "Rate limit exceeded" | Rate limit exceeded. | "Wait and retry with exponential backoff" (start at 1s). | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry) |
| `500` | Body text not published — documented cause: "Server-side issue" | Cline-side failure. | "Retry once after 1s". | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry) |
| `502` | Body text not published — documented cause: "Upstream provider error" | The upstream provider failed. | "Retry up to 3 times with backoff". | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry) |
| `503` | Body text not published — documented cause: "Service temporarily down" | The service is temporarily unavailable. | "Retry up to 3 times with backoff". | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry) |

## Not established

- **The verbatim `error.message` text for every documented status** beyond the generic `"Invalid API key"` example and the mid-stream frame. Cline prints causes and actions, not bodies. Checked: `/tmp/pdocs/cl-errors.md` (whole page).
- **Any `error.metadata` contents** (the docs say it may hold "provider details, request IDs" without an example), and the upstream provider's own wording when Cline relays a `502`. Checked: `/tmp/pdocs/cl-errors.md`.
- **Any message tied to quota exhaustion on ClinePass** (5-hour rolling / weekly / monthly windows). The windows are documented; the exhaustion response is not. Checked: `/tmp/pdocs/cl-clinepass.md` (Usage).
- **Whether free-model API attempts produce a distinct message.** Free models are excluded from the API entirely ("not supported through the Cline API"), so no message is documented. Checked: `/tmp/pdocs/cl-freemodels.md`.