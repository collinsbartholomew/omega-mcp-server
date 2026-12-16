# CEREBRAS — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Cerebras documents per-status SDK exception classes and quotes verbatim messages
for the image-input failure family (fetched 2026-12-14). Everything below is
quoted from the docs; nothing is invented, and the gaps are named in
"Not established".

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `413` | `"Total request size exceeds maximum"` | Total image payload exceeds the configured request limit. | Reduce the payload; plan-dependent caps (Free Trial 10 MiB total payload, Developer 10 MiB). | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14; "Image Input Errors") |
| `413` | `"Number of image inputs exceeds maximum"` | More images than the configured per-request limit (Free Trial: 2 per request; Developer: 10). | Reduce image count. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `413` | `"Image dimensions {width}x{height} exceed the 15000px per-side limit"` | An image exceeds 15,000 pixels per side. | Downscale the image. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `400` | `"Invalid image_url: expected base64 data URI"` | `image_url.url` is not a valid `data:` URI. | Send a base64 data URI. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `400` | `"HTTPS image URLs are not supported. Use a base64-encoded data URI instead."` | An HTTPS image URL was sent. | Convert to a base64 data URI. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `400` | `"Image data could not be decoded"` | Base64 payload corrupt or image undecodable. | Re-encode the image. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `400` | `"Model {model} does not support image inputs"` | An image was sent to a model without multimodal support. | Use a multimodal model or drop the image. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `429` | No verbatim body published; the documented behaviour is that "The error message will indicate whether your **uncached** or **total** token limit was exceeded." | A rate-limit breach on one of the two token buckets (or a request/time limit). | Read the message to learn the bucket; back off, lower `max_completion_tokens`, improve cache hit rate, or change tier. | `https://inference-docs.cerebras.ai/support/rate-limits` (fetched 2026-12-14; "Notes", dual-bucket model) |
| SDK layer | Exception names: `cerebras.cloud.sdk.APIConnectionError` ("The server could not be reached"), `RateLimitError` ("A 429 status code was received; we should back off a bit."), `APIStatusError` ("Another non-200-range status code was received"), `APITimeoutError` (thrown "on timeout"). In Node, `err.name` is the exception class (the docs' example: status 400, name `BadRequestError`). | The SDK-level names mapped to statuses. | Catch by class; log `e.status_code` / `err.headers` for support. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14; "Handle errors", "Retries", "Timeouts") |

## Not established

- **A JSON error-envelope sample.** The docs document exception classes and message strings but print no error body shape. Checked: `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14).
- **Verbatim `401`/`402`/`403`/`404`/`422`/`500`/`503` messages.** Only the status→class mapping is published for these. Checked: same page.
- **In-stream SSE error events.** Not documented on the fetched pages. Checked: `/support/error` and `/support/rate-limits` (fetched 2026-12-14).