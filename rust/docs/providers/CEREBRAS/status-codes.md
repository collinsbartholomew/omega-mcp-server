# CEREBRAS — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Cerebras publishes a status-code table with SDK exception classes (quoted below,
fetched 2026-12-14) and SDK retry semantics: connection errors, `408`, `429`
and `>= 500` are retried "two times with a short exponential backoff" by default.
TRANSIENT OVERLOAD: `429` (dual-bucket token/quota limits — the 429 message
names which bucket), `500`, `503`, `408`, and `APIConnectionError`.
PERMANENT REJECTION: `400`, `401`, `402` (payment — the trial/credit boundary),
`403`, `404`, `413`, `422`.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `BadRequestError` — bad request. Documented image-input causes: `image_url.url` not a valid `data:` URI; an HTTPS image URL; corrupt base64/image; image content in an unsupported message role; image sent to a model without multimodal support. | Error (PERMANENT REJECTION) | Fix the request: use base64 data URIs (HTTPS image URLs are not supported), check model/role support. Do not retry the same body. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14; "HTTP Status Codes", "Image Input Errors") |
| `401` | `AuthenticationError` | Error (PERMANENT REJECTION) | Fix the API key. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `402` | `PaymentRequired` | Error (PERMANENT REJECTION until the account is funded — the trial/credit boundary) | Purchase credits (Pay as You Go); on the Free Trial, "API and Playground access stop… until you purchase credits." | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) · `https://inference-docs.cerebras.ai/support/rate-limits` (fetched 2026-12-14; FAQ) |
| `403` | `PermissionDeniedError` | Error (PERMANENT REJECTION) | Fix permissions/access on the account. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `404` | `NotFoundError` | Error (PERMANENT REJECTION, model/route-scope) | Check the model ID/endpoint. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `413` | `ContentTooLarge` — request payload over the configured limit. Documented messages: `"Total request size exceeds maximum"`, `"Number of image inputs exceeds maximum"`, `"Image dimensions {width}x{height} exceed the 15000px per-side limit"`; per-endpoint image-count and payload caps differ by plan (Free Trial: 2 images per request, 10 MiB total payload; Developer: 10 per request, 10 MiB). | Error (PERMANENT REJECTION) | Reduce payload size/count or image dimensions. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14; "Image Input Errors") · `https://inference-docs.cerebras.ai/support/rate-limits` (fetched 2026-12-14; tier footnotes) |
| `422` | `UnprocessableEntityError` | Error (PERMANENT REJECTION) | Fix the semantically invalid request. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `429` | `RateLimitError` / Too many requests — raised on any of RPM/RPH/RPD, uncached TPM/TPH/TPD or total TPM; "The error message will indicate whether your **uncached** or **total** token limit was exceeded." | Error (TRANSIENT OVERLOAD on quota; a ceiling needs a plan/tier change) | Back off (the SDK retries 429 by default); read the message to learn which bucket; lower `max_completion_tokens`, raise cache hit rate, or upgrade tier. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) · `https://inference-docs.cerebras.ai/support/rate-limits` (fetched 2026-12-14; "Notes", dual-bucket model) |
| `500` | `InternalServerError` | Error (TRANSIENT OVERLOAD — SDK-retried) | Retry with backoff; escalate if persistent. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| `503` | `ServiceUnavailable` | Error (TRANSIENT OVERLOAD — SDK-retried) | Retry with backoff. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |
| Connection failure (no HTTP status) | `APIConnectionError` — "The SDK raises this error when the library cannot connect to the API." | Error (TRANSIENT OVERLOAD on the connection layer — SDK-retried) | Retry with backoff; check network/proxy/DNS. | `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14) |

## Not established

- **A documented `408` as a server response** (it appears only in the SDK's retry list, not the status table). Checked: `https://inference-docs.cerebras.ai/support/error` (fetched 2026-12-14).
- **Verbatim `429`/`401` bodies.** Only the status→exception mapping and the bucket-naming behaviour are documented; no sample JSON is printed. Checked: same page.
- **Rate-limit response headers.** Neither fetched page documents any. Checked: `/support/error` and `/support/rate-limits` (fetched 2026-12-14).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.