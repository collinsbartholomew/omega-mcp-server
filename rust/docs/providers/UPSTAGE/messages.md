# UPSTAGE — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Upstage prints exactly one verbatim message — the `invalid_api_key` example — and
warns that it is the *code*, not the wording, that is stable: "Branch your error
handling on `code`, not on `message`. The `code` value is a stable identifier,
while the wording of `message` may change." Everything below is either a quoted
body, a published `code`, or an explicitly unestablished row.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error": {"message": "Your API key is invalid. Please verify your API key or generate a new one from our API keys management page (https://console.upstage.ai/api-keys). Remember to keep your API keys secure and never share them publicly", "type": "invalid_request_error", "param": "", "code": "invalid_api_key"}}` | The only error body Upstage prints in full — the canonical envelope every coded error uses. | Read `code` (`invalid_api_key`), not the prose. Note the key-management URL is embedded in the message itself. | `https://console.upstage.ai/docs/resources/error-codes` · cached copy `/home/omega/.cache/omega-probe/docs/upstage-errors.md` |
| Envelope shape (any coded error) | `{"error": {"message": …, "type": "invalid_request_error", "param": …, "code": …}}` | The one documented error shape: a nested `error` object with `message`, `type`, `param` and `code`. | Branch on `code`. | `https://console.upstage.ai/docs/resources/error-codes` |
| No-body cases | *No message at all* — "Some responses do not carry this body, so no `code` is available — a path that is rejected before routing, an unsupported HTTP method, or an error raised by the service that processes your request." | The failure happened before the API's error layer could write a body. | Classify by status alone; do not expect a `code` to exist for `404 invalid_path`, `405`, the Document AI `413`/`415`/`422` rows, or `502/503`. | `https://console.upstage.ai/docs/resources/error-codes` |
| `400` | `code: invalid_request_body` | Wrong format or data in the request body, or a model that is invalid or no longer supported. | Check JSON syntax, `required` keys, the `model` value, key names, value types, and typos. | `https://console.upstage.ai/docs/resources/error-codes` |
| `400` | `code: invalid_path` | Invalid characters (a newline or other control characters) in the request URL. | Strip the characters from path and query. | `https://console.upstage.ai/docs/resources/error-codes` |
| `401` | `code: api_key_is_blocked` | The key is valid but the organisation is blocked (payment problem or policy violation). "Issuing a new API key or changing the payment method does not resolve this error." | Check email for a Upstage notice and contact support. | `https://console.upstage.ai/docs/resources/error-codes` (callout) |
| `403` | `code: api_key_is_not_allowed` | Key suspended: no remaining credit and no registered payment method. | Register a payment method or buy credit. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `code: studio_subscription_quota_exceeded` | Studio usage used up; the request ran a Studio workflow, which draws on Studio usage instead of Console credit. On the Free plan usage resets the next day. | Check the reset time in the Studio organisation settings, or subscribe/upgrade. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `code: data_residency_region_mismatch` | The org is Korea-only but the request went to `api.upstage.ai`. | Send to `kr.api.upstage.ai`. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `code: region_not_allowed` | The org may not use the Korea region but the request went to `kr.api.upstage.ai`. | Send to `api.upstage.ai`. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `code: model_opt_in_required` | The org has not agreed to the terms required for the requested model. | An org owner agrees on the Model access page. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `code: role_undefined` | The org is not configured to use the API. | Contact support. | `https://console.upstage.ai/docs/resources/error-codes` |
| `404` | `code: invalid_path` (or no body) | Wrong URL path; rejected before routing, so possibly no JSON body. | Check the path in the API reference. | `https://console.upstage.ai/docs/resources/error-codes` |
| `413` | `code: payload_too_large` | Body ≥ 500 MB (500,000,000 bytes). | Reduce or split the body. | `https://console.upstage.ai/docs/resources/error-codes` |
| `413` / `415` / `422` (Document AI) | No code | Body over 50 MB, unsupported file format, or a damaged/corrupted document. | Shrink or split the document, use a supported format, re-save or re-export the file. | `https://console.upstage.ai/docs/resources/error-codes` |
| `429` | `code: too_many_requests` | Rate limit exceeded (RPM, TPM or PPM) — "This includes too many tokens or pages, not only too many requests." | Only the exceeded category returns an `X-Upstage-RateLimit-Retry-After-*` header; wait until that Unix timestamp and reduce volume. No extra penalty period. | `https://console.upstage.ai/docs/resources/error-codes` · `https://console.upstage.ai/docs/guides/rate-limits` |
| `429` | `code: usage_limit_exceeded` | The org reached its monthly postpaid billing limit; credit-covered usage is excluded. "This is not a rate limit, so retrying alone does not help." | Purchase credits, or have the Org Owner raise the limit on the Payment page. | `https://console.upstage.ai/docs/resources/error-codes` |
| `499` | `code: client_closed_request` | The client closed the connection before the response was complete. | Raise the client timeout, use streaming, check intervening proxies/load balancers. | `https://console.upstage.ai/docs/resources/error-codes` |
| `500` | `code: internal_server_error` or `unknown_error` | An error while processing the request. | Retry after some time; check `status.upstage.ai`; then contact support. | `https://console.upstage.ai/docs/resources/error-codes` |
| `503` | `code: studio_subscription_gate_unavailable` | The Studio subscription usage status could not be read for this request; the quota is not necessarily exhausted. | Retry after a short wait. | `https://console.upstage.ai/docs/resources/error-codes` |
| `503` | `code: doorun_runtime_unavailable` | The job runtime for a file-collection import is temporarily unavailable; the import was not started. | Retry with the same `Idempotency-Key` to pick up the existing job instead of creating a duplicate; honour `Retry-After` if present. | `https://console.upstage.ai/docs/resources/error-codes` |
| `503` | `code: kr_region_unavailable` | The Korea region endpoint cannot process the request right now; it is not re-routed to another region. | Retry after some time; check the status page. | `https://console.upstage.ai/docs/resources/error-codes` |
| `502` / `503` / `504` | No code (502/503); `code: gateway_timeout` (504) | Infrastructure failure before/after processing, or the gateway timeout. | Retry after some time; reduce request size for 504; check the status page. | `https://console.upstage.ai/docs/resources/error-codes` |

## Not established

- **The `message` wording for every code except `invalid_api_key`.** Upstage deliberately publishes codes and causes, not strings, and warns the wording may change. Checked: `https://console.upstage.ai/docs/resources/error-codes` (fetched 2026-12-14) and the cached copy `/home/omega/.cache/omega-probe/docs/upstage-errors.md` — no other message appears in either.
- **The full set of `type` values.** Only `invalid_request_error` is shown (in the one printed body).
- **Any error body from a streaming response.** No in-stream error event is documented.