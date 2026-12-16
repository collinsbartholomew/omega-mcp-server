# ZENMUX — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

ZenMux publishes a complete status-code reference — the only provider in this
folder set that does — and it publishes one as a **status + `type` + `message`
triple** where `code` is the HTTP status as a *string*. It also states its own
retry policy in a single line, which makes the TRANSIENT/PERMANENT split a
documented fact rather than an inference:

> "Implement retry logic for retryable errors: **Retryable: 429, 500, 502, 503,
> 504** · **Non-retryable: 400, 402, 403, 404, 413, 422**"

Evidence: `https://zenmux.ai/docs/guide/advanced/error-codes.html` (fetched
2026-12-14). Two things about that line deserve attention. First, it lists `503`
and `504` as retryable **even though the catalogue's own table contains no `503`
or `504` row** — so those two are declared retryable without being enumerated,
which means an upstream passthrough status is expected but not catalogued. Second,
`413` is classed non-retryable, which is the only provider in this folder set to
say so explicitly about a payload-too-large.

The catalogue also carries four statuses that exist nowhere else here: **`520`
and `524`** (Cloudflare's own "Web server is returning an unknown error" and "A
timeout occurred"), which tells you the gateway sits behind Cloudflare, and a
**`404` with three distinct `type` values** that separate "not in your plan" from
"does not exist" from "does not support this API". That three-way 404 split is the
single most useful thing in this table: a caller that treats every 404 as a bad
id will tell an operator their model id is wrong when the real problem is their
subscription tier.

## Codes

| Status | `type` | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `400` | `invalid_params` | "Invalid request parameters" — twelve documented causes, each with its own verbatim message (see `messages.md`) | Error (PERMANENT REJECTION) | Fix the named parameter | `https://zenmux.ai/docs/guide/advanced/error-codes.html` (fetched 2026-12-14) |
| `402` | `insufficient_credit` | "Account overdue" — "The account balance is negative (overdue)." | Error (PERMANENT REJECTION) | "Go to the ZenMux Billing page to top up your balance." Note the message's own reach: "To prevent abuse, a non-negative balance is required for all models (including free tiers)." | same |
| `402` | `reject_no_credit` | "Insufficient balance" — "The account balance is zero or extremely low, and the requested model requires a positive balance." | Error (PERMANENT REJECTION) | "Top up your account balance. Switch to a model or plan that allows low-balance access." | same |
| `402` | `quote_exceeded` | "Subscription quota exhausted" — "The quota included in your current subscription plan has been exhausted." | Error (PERMANENT REJECTION of this attempt; clears on the quota window) | "Wait for refresh — Quotas automatically replenish within the rolling time window. Upgrade your plan… Pay-As-You-Go — Create a Pay-As-You-Go API Key for unlimited usage" | same |
| `403` | `access_denied` | "Invalid or missing API Key" — "The API Key provided in the request is invalid, expired, or missing." | Error (PERMANENT REJECTION) | "Verify that the API Key is correctly passed via the `Authorization: Bearer <key>`, `x-api-key`, or `x-goog-api-key` header. Log in to the ZenMux Console to confirm that the API Key has not been revoked or expired. Ensure there are no extra spaces or line breaks when copying the API Key." | same |
| `403` | `safety_check_failed` | "Upstream safety policy triggered" — "the input content was blocked by an upstream safety policy" | Error (PERMANENT REJECTION by policy) | "Adjust the prompt, images, files, or tool input content. Reduce descriptions that may trigger safety rules. Switch to a different model if necessary." | same |
| `404` | `model_not_available` | "Model not included in current subscription plan" — "The requested model exists but is not included in your current subscription plan." | Error (PERMANENT REJECTION — a plan problem, not a bad id) | "Check the Subscription Guide to confirm which models are supported by your current plan. Upgrade your subscription plan… Use a Pay-As-You-Go API Key" | same |
| `404` | `invalid_model` | "Model does not exist" — "The specified model identifier does not match any known model." | Error (PERMANENT REJECTION) | "Check for typos in the model name. Refer to the model list for valid model identifiers." | same |
| `404` | `model_not_supported` | "Model does not support this API" — "The model exists but does not support the API being called." | Error (PERMANENT REJECTION) | "Check the model's detail page to confirm which APIs it supports. Switch to a model that supports the current API." | same |
| `413` | `invalid_params` | "Prompt too long" — "The request body (including all messages) exceeds the model's maximum context length." | Error (PERMANENT REJECTION; explicitly non-retryable) | "Reduce the number or length of messages… Consider using a model that supports a larger context window. Summarize earlier conversation turns instead of including the full history." | same |
| `422` | `provider_unprocessable_entity_error` | "Upstream cannot process the request" — "The request passed platform-side validation, but the upstream model provider was unable to process it. This typically occurs when the upstream provider has stricter requirements for field structure, tools, formatted output, or multimodal inputs." | Error (PERMANENT REJECTION) | "Review the specific description in the `message` field… Check that all parameters are compatible with the selected model. Remove optional/advanced parameters and retry with a minimal request." | same |
| `422` | (management plane, no `type` published) | "Exceeding the limit returns a 422 error" on `GET /api/v1/management/flow_rate` — "Each endpoint has its own independent rate limit counter. The maximum number of requests per minute is configured at the platform level." | Error (TRANSIENT OVERLOAD on the management plane, despite the 422) | Wait out the window. Note the collision: a `422` means "upstream unprocessable" on the inference plane and "management rate limit" on the management plane | `https://zenmux.ai/docs/api/platform/flow-rate.html` (fetched 2026-12-14) |
| `429` | `rate_limit` | "Rate limit exceeded" — "The request rate has exceeded the allowed limit. This may originate from platform-level rate limiting or upstream provider rate limiting." | Error (**TRANSIENT OVERLOAD**) | "Reduce request frequency — Add delays between requests or use an exponential backoff strategy. Spread peak traffic — Distribute calls more evenly over time." | same |
| `500` | `internal_server_error` | "Platform internal error" — "An unexpected server error occurred, possibly due to: A transient platform failure. An upstream error being consolidated into an internal error by the platform." | Error (TRANSIENT OVERLOAD) | "Retry with backoff — Most 500 errors are transient and can be resolved with exponential backoff retries. If the issue persists, contact support with the X-ZenMux-RequestId from the response headers." | same |
| `500` | `provider_api_error` | "Upstream provider API returned an error" — "The request reached the upstream provider, and the issue most likely originated on the provider's side." | Error (TRANSIENT OVERLOAD) | "Retry with backoff… contact support with the X-ZenMux-RequestId" | same |
| `500` | `provider_error` | "Upstream provider service error" — same cause and remedy as `provider_api_error` | Error (TRANSIENT OVERLOAD) | Same | same |
| `502` | `no_provider_available` | "No upstream provider available" — "No upstream provider is currently available to handle the request, possibly due to: The specified provider does not exist. All configured upstream providers for this model are experiencing failures. All providers failed after multiple retries." | Error (TRANSIENT OVERLOAD — but with one permanent sub-case) | "Relax or remove provider-specific routing rules. Wait briefly and retry." A routing rule naming a provider that "does not exist" will fail identically forever | same |
| `520` | `provider_internal_server_error` | "Unable to communicate with provider" — Cloudflare's own 520 | Error (TRANSIENT OVERLOAD) | Retry with backoff | same |
| `524` | `provider_internal_server_error` | "Provider timed out" — Cloudflare's own 524 | Error (TRANSIENT OVERLOAD) | Retry with backoff | same |
| `503` | (not in the catalogue) | Declared retryable in the best-practices line but absent from the quick-reference table | Error (TRANSIENT OVERLOAD) | Retry with backoff | same |
| `504` | (not in the catalogue) | Same — declared retryable, not enumerated | Error (TRANSIENT OVERLOAD) | Retry with backoff | same |
| `200` | — | Success | Info | Check the response's `model` field against the requested one: "The response annotates the actual model used to facilitate monitoring and analysis" | `https://zenmux.ai/docs/guide/advanced/fallback.html` (fetched 2026-12-14) |

## The one message that means two different things

`You have no permission to access this resource` is documented as a **403
`access_denied`** whose cause is "The API Key provided in the request is invalid,
expired, or missing." The probe from this workspace on 2026-12-14 returned it for
a request with **no credentials at all** — not the 401 most gateways answer with.
Evidence: probe 2026-12-14,
`POST https://zenmux.ai/api/v1/chat/completions` with no `Authorization` header →
`403` `{"error":{"code":"403","type":"access_denied","message":"You have no permission to access this resource (request_id: a3cdfb1eb7c843b0b0ea2b6df0bc8972)"}}`.
A caller that maps 403 to "forbidden, ask an admin" will mis-diagnose a missing
key on this platform.

## Streaming statuses are not HTTP statuses

"When using `stream: true`, errors may manifest differently: If an error occurs
after streaming has started, it will not fall back to a standard JSON error body.
Instead, the stream will terminate or emit a failure event within the stream."
The four things a client must handle are listed verbatim: "HTTP status code
evaluation", "Event stream completeness checks", "Business-level end markers",
"In-stream error event parsing". And on keep-alives: "During long-running
requests, you may receive SSE comments like `: ZENMUX PROCESSING`. This is not an
error — it is a keep-alive signal sent every 10 seconds to prevent connection
timeouts."

Also: "If the client disconnects voluntarily (e.g., cancels the request), the
server will clean up the in-progress stream and release resources. Client-initiated
disconnections do not produce error responses." — but see the billing warning in
`behaviours.md`: cancelling does not reverse a charge.

Evidence: `https://zenmux.ai/docs/guide/advanced/error-codes.html#streaming-request-edge-cases`
(fetched 2026-12-14).

## Header names

"Save the X-ZenMux-RequestId from response headers — Including this ID when
contacting support helps expedite issue resolution." The probe above shows the
same id also embedded in the message body as `request_id`. Evidence: the
error-codes page and the probe.

## Dated probes (2026-12-14, this workspace, unauthenticated)

| Probe | Result |
| - | - |
| `POST https://zenmux.ai/api/v1/chat/completions` with no `Authorization` | `403` — `{"error":{"code":"403","type":"access_denied","message":"You have no permission to access this resource (request_id: a3cdfb1eb7c843b0b0ea2b6df0bc8972)"}}` |
| `GET https://zenmux.ai/api/v1/models` | `200`, 172,824 bytes, 233 models |

Probe captured 2026-12-14 with `curl` from this workspace; no API key was used.

## Not established

- **A verbatim body for every catalogue row.** Quick-reference descriptions are
  published for all of them, but full JSON examples are printed only for
  `403 access_denied`, `403 safety_check_failed` (described, not shown),
  `413 invalid_params`, `402 insufficient_credit`, `402 reject_no_credit`,
  `402 quote_exceeded`, `404 model_not_available`, `429 rate_limit`. The
  `404 invalid_model`, `404 model_not_supported`, `422
  provider_unprocessable_entity_error`, `500 internal_server_error`,
  `500 provider_api_error`, `500 provider_error`, `502 no_provider_available`,
  `520`, and `524` rows give cause and troubleshooting with no example body.
  Checked: the whole `error-codes` page.
- **The verbatim text of `403 safety_check_failed`** — "Indicates that the input
  content was blocked by an upstream safety policy", with no body. Checked: same page.
- **The exact rate-limit numbers on the inference plane.** "What rate limits apply
  to my API Key? A: Rate limits depend on your subscription plan tier. Log in to
  the ZenMux Console to view your current plan details." The only published
  inference-plane numbers are the Builder Plan's "10–15 RPM" and "Weekly Limit
  applies" for concurrency. Checked: the error-codes FAQ and
  `https://zenmux.ai/docs/guide/quickstart.html`.
- **The management plane's per-endpoint request-per-minute values.** "The maximum
  number of requests per minute is configured at the platform level" — no number.
  Checked: `https://zenmux.ai/docs/api/platform/flow-rate.html`.
- **Whether a `429` carries `Retry-After` or any rate-limit header.** Only
  `X-ZenMux-RequestId` is named. Checked: the error-codes page in full.
- **A live capture of any limited-path message.** Every 2026-12-14 probe was
  unauthenticated and answered 403. Checked: the probes above.
- **Any documented idempotency key or request-deduplication header** for
  inference. Checked: the error-codes page, the quickstart, the pricing page and
  the get-generation page.
- **Any documented client-side timeout.** `524` is "Provider timed out" but the
  timeout's value is not published. Checked: the error-codes page.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.