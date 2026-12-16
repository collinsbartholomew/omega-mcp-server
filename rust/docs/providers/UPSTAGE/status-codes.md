# UPSTAGE — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: `429` with `too_many_requests`, `500`, `502`, `503`, `504`.
PERMANENT REJECTION until the caller acts: `400`, `401`, `403`, `404`, `405`,
`413`, `415`, `422`, and `429` with `usage_limit_exceeded` (a billing ceiling, not
a momentary spike). `499` is informational.

Upstage is one of the few providers that publishes a **stable machine-readable
code** and tells the caller to branch on it: "Branch your error handling on
`code`, not on `message`. The `code` value is a stable identifier, while the
wording of `message` may change." Some responses carry no body at all — "a path
that is rejected before routing, an unsupported HTTP method, or an error raised by
the service that processes your request" — and those rows are marked `—`.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `invalid_request_body` — wrong format or data in the request body, or a model that is invalid or no longer supported. | Error (PERMANENT REJECTION) | Check the JSON syntax, that all `required` keys exist, that `model` names an available model, that key names and value types are right, and for typos. For Document AI, check the file location, format, and the 50 MB (52,428,800 byte) cap. | `https://console.upstage.ai/docs/resources/error-codes` (fetched 2026-12-14) · cached copy `/home/omega/.cache/omega-probe/docs/upstage-errors.md` |
| `400` | `invalid_path` — the request URL contains invalid characters such as a newline or other control characters. | Error (PERMANENT REJECTION) | Remove unintended characters from the path and query parameters. | `https://console.upstage.ai/docs/resources/error-codes` |
| `401` | `invalid_api_key` — invalid, deleted or missing API key. | Error (PERMANENT REJECTION, account-scope) | Check the key is in the header, that `Authorization` reads `Bearer <key>`, that the key is not deleted in Console, and for typos. Do not retry. | `https://console.upstage.ai/docs/resources/error-codes` |
| `401` | `api_key_is_blocked` — the key itself is valid but Upstage has blocked the organisation (payment problem or policy violation). | Error (PERMANENT REJECTION, account-scope — a new key does **not** fix it) | "Check your email for a notice from Upstage" and contact support; "Issuing a new API key or changing the payment method does not resolve this error." | `https://console.upstage.ai/docs/resources/error-codes` (callout) |
| `403` | `api_key_is_not_allowed` — key suspended because the organisation has no remaining credit and no registered payment method. | Error (PERMANENT REJECTION, account-scope) | Register a payment method or purchase credit. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `studio_subscription_quota_exceeded` — the organisation used up its Studio usage; returned when the request runs a Studio workflow, which draws on Studio usage instead of Console credit. | Error (plan ceiling; resets on the Free plan the next day) | Check when usage resets in the Studio organisation settings, or subscribe/upgrade. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `data_residency_region_mismatch` — the organisation is set to process data only in the Korea region but the request went elsewhere (e.g. `api.upstage.ai`). | Error (PERMANENT REJECTION — a routing error, not a limit) | Send the request to `kr.api.upstage.ai`. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `region_not_allowed` — the organisation is not allowed to use the Korea region but the request was sent to `kr.api.upstage.ai`. | Error (PERMANENT REJECTION) | Send the request to `api.upstage.ai` instead. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `model_opt_in_required` — the organisation has not agreed to the terms required to use the requested model. | Error (PERMANENT REJECTION, model-scope in effect) | Have an organisation owner agree to the terms on the Model access page. | `https://console.upstage.ai/docs/resources/error-codes` |
| `403` | `role_undefined` — the organisation is not configured to use the API. | Error (PERMANENT REJECTION, account-scope) | Contact support. | `https://console.upstage.ai/docs/resources/error-codes` |
| `404` | `invalid_path` / no body — wrong URL path; "Paths that do not match any endpoint are rejected before routing and return no JSON body." | Error (PERMANENT REJECTION, model-scope for a bad model path) | Check the request path against the API reference; do not expect an error body. | `https://console.upstage.ai/docs/resources/error-codes` · `rust/crates/omega-bridge/src/upstream.rs` (`404` = Model) |
| `405` | No code — the HTTP method is not allowed for that endpoint (e.g. `GET` on a `POST`-only route). | Error (PERMANENT REJECTION) | Use the method the endpoint requires. Note "Requests sent to `http://` are redirected to `https://` with `301`. If your client does not follow redirects, call `https://` directly." | `https://console.upstage.ai/docs/resources/error-codes` |
| `413` | `payload_too_large` — the request body is 500 MB (500,000,000 bytes) or larger. | Error (PERMANENT REJECTION) | Reduce the body or split the request. | `https://console.upstage.ai/docs/resources/error-codes` |
| `413` | No code — the uploaded document is larger than 50 MB (52,428,800 bytes), returned by the Document AI service. | Error (PERMANENT REJECTION) | Keep the document at or under 50 MB, or split it. | `https://console.upstage.ai/docs/resources/error-codes` |
| `415` | No code — unsupported file format for the operation (Document AI service). | Error (PERMANENT REJECTION) | Use a supported format for conversion, split or extraction. | `https://console.upstage.ai/docs/resources/error-codes` |
| `422` | No code — the document is damaged or corrupted (Document AI service). | Error (PERMANENT REJECTION) | Re-save or re-export the file. | `https://console.upstage.ai/docs/resources/error-codes` |
| `429` | `too_many_requests` — the rate limit was exceeded (RPM, TPM or PPM). "This includes too many tokens or pages, not only too many requests." | Error (TRANSIENT OVERLOAD) | Wait until the time in the `X-Upstage-RateLimit-Retry-After-*` header (a Unix timestamp in seconds) for whichever category was exceeded — only the exceeded category returns that header — then reduce requests, tokens or pages per window. "There is no extra penalty period." | `https://console.upstage.ai/docs/resources/error-codes` · `https://console.upstage.ai/docs/guides/rate-limits` |
| `429` | `usage_limit_exceeded` — the organisation reached its monthly postpaid billing limit; credit-covered usage is excluded from the calculation. "This is not a rate limit, so retrying alone does not help." | Error (PERMANENT REJECTION, account-scope) | Purchase credits, or have the Org Owner raise the monthly postpaid billing limit on the organisation's Payment page. | `https://console.upstage.ai/docs/resources/error-codes` |
| `499` | `client_closed_request` — the client closed the connection before the response was complete, usually a client-side timeout or cancellation. | Info | Increase the HTTP client's timeout, use streaming so the first tokens arrive earlier, and check for a proxy or load balancer cutting the connection. | `https://console.upstage.ai/docs/resources/error-codes` |
| `500` | `internal_server_error` / `unknown_error` — an error while processing the request. | Error (TRANSIENT OVERLOAD) | Retry after some time, check `status.upstage.ai`, then contact support. | `https://console.upstage.ai/docs/resources/error-codes` |
| `502` / `503` | No code — "The request failed at the infrastructure layer before or after the API processed it." | Error (TRANSIENT OVERLOAD) | Retry after some time and check the status page. | `https://console.upstage.ai/docs/resources/error-codes` |
| `503` | `studio_subscription_gate_unavailable` — the Studio subscription usage status could not be read for this request; "Your quota is not necessarily exhausted." | Error (TRANSIENT OVERLOAD) | Retry after a short wait; contact support if it persists. | `https://console.upstage.ai/docs/resources/error-codes` |
| `503` | `kr_region_unavailable` — the Korea region endpoint cannot process the request right now; "The request is not sent to another region." | Error (TRANSIENT OVERLOAD) | Retry after some time, check the status page, contact support if it persists. | `https://console.upstage.ai/docs/resources/error-codes` |
| `503` | `doorun_runtime_unavailable` — the job runtime for a file-collection import is temporarily unavailable; the import was not started. | Error (TRANSIENT OVERLOAD) | Retry with the same `Idempotency-Key` to pick up the existing job rather than creating a duplicate; if a `Retry-After` header is present, wait that many seconds. | `https://console.upstage.ai/docs/resources/error-codes` |
| `504` | `gateway_timeout` — the request did not complete within the gateway timeout. | Error (TRANSIENT OVERLOAD) | Retry after some time, reduce the request size (number of pages or prompt length), then contact support. | `https://console.upstage.ai/docs/resources/error-codes` |

## Not established

- **The numeric rate-limit values per tier.** The rate-limits page states that limits are assigned by commitment tier and publishes the capability list (Generate, Decide, Embed, Parse, Extract, Classify) but its per-tier table did not render in the fetched page. The page directs readers to the Credit page's "Rate limit section under Commitment" for their current tier, and notes a legacy tier structure from before the 4 November 2025 pricing update. Checked: `https://console.upstage.ai/docs/guides/rate-limits` (fetched 2026-12-14) and the cached `/home/omega/.cache/omega-probe/docs/upstage-errors.md`.
- **Whether a `503`/`504` carries `Retry-After`.** Only `doorun_runtime_unavailable` is documented to return one ("If the response includes a `Retry-After` header"), so its presence on other codes is unconfirmed.
- **Any dated probe of an authenticated Upstage call.** The folder README's verification is an unauthenticated route probe; no captured header set is on disk.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.