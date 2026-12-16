# VENICE — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

`402` on Venice is **not** an insufficient-balance answer. It is an x402 payment
**challenge**: a request that arrived without credentials, answered with the
payment options the caller may use. Where other providers use `402` for "top up
your account", Venice uses it for "here is how you can pay", and the caller is
expected to sign a payment and retry the *same* request.

TRANSIENT OVERLOAD: `429` (a rate limit or a failed-request/unsupported-feature
budget), `500`, `503`. PERMANENT until the caller acts: `400`, `401`, `403`,
`404`, `413`, and the two `429` budget cases (which clear only after 30 seconds).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. Inference responses carry `x-ratelimit-limit-requests`, `-remaining-requests`, `-reset-requests`, `-limit-tokens`, `-remaining-tokens`, `-reset-tokens`. | Info | Read the headers to pace. They are sent only on inference routes, "not… on models, API key, billing, or x402 routes". | `https://docs.venice.ai/api-reference/rate-limiting.md` (fetched 2026-12-14) |
| `400` | Bad Request (the SDK/OpenAI-compatible surface, plus the documented model-capability rejections). | Error (PERMANENT REJECTION) | Fix the request. Note that asking a model for a feature it lacks is counted against a separate budget (see the `429` unsupported-feature row). | `https://docs.venice.ai/api-reference/rate-limiting.md` (Error Budgets) |
| `401` | Unauthorized — on the x402 path, a **signed-message** problem rather than a key problem: "Reusing a message returns `401` (nonce already used), as does a message issued more than 5 minutes ago." Also a missing/invalid Bearer key. | Error (PERMANENT REJECTION, account-scope) | Sign a new message with a fresh nonce and send it within 5 minutes of its `issuedAt`. | `https://docs.venice.ai/guides/integrations/x402-venice-api.md` |
| `402` | Payment Required — an **x402 challenge**, not a balance error. "The first call returns `402 Payment Required` with a `PAYMENT-REQUIRED` header containing an `accepts` array. Each entry describes one accepted payment option, including `network`, `asset`, `payTo`, and `amount`." | Error (a payment precondition — recoverable without an account) | Choose the Base or Solana option, build a `PAYMENT-SIGNATURE` header from those exact details, and retry the same route. "Sending USDC straight to a `payTo` address does not top up your balance. Credit is only added when a signed `PAYMENT-SIGNATURE` settles through `POST /x402/top-up`." | `https://docs.venice.ai/guides/integrations/x402-venice-api.md` |
| `403` | Forbidden. | Error (PERMANENT REJECTION, account-scope) | Check the key's permissions. | `https://docs.venice.ai/api-reference/llms.txt` (OpenAI-compatible API surface) |
| `404` | Not Found. | Error (PERMANENT REJECTION, model-scope) | Read model IDs from `GET /models` / `GET /models/traits` at runtime: "models are added and retired often." | `https://docs.venice.ai/llms.txt` (Agent Instructions) |
| `429` | Too Many Requests — three documented causes: (1) the per-model, per-tier RPM/TPM/RPD limit; (2) the failed-request budget, "50 per 30s… All endpoints"; (3) the unsupported-feature budget, "200 per 30s… `/chat/completions`, `/responses`". "Both are counted per model per API key, and both return `429`." | Error (TRANSIENT OVERLOAD for the rate limit; a 30-second cooldown for the budgets) | For the rate limit, wait until `x-ratelimit-reset-requests`; for the budgets, "Please wait 30 seconds and try again." Do not retry into them. | `https://docs.venice.ai/api-reference/rate-limiting.md` |
| `429` (budget message) | `Too many failed attempts (> 50) resulting in a non-success status code. Please wait 30 seconds and try again. See https://docs.venice.ai/api-reference/rate-limiting for more information.` — "The response body's `error` field names the threshold that tripped." | Error | The verbatim body for the failed-request budget; a retry loop that ignores it will spin. | `https://docs.venice.ai/api-reference/rate-limiting.md` (Error Budgets) |
| `500` | Server error. | Error (TRANSIENT OVERLOAD) | "Failed requests (500, 503, 429) should be retried with exponential backoff." | `https://docs.venice.ai/api-reference/rate-limiting.md` (Handling Errors) |
| `503` | Service unavailable / overload. | Error (TRANSIENT OVERLOAD) | Retry with exponential backoff. | `https://docs.venice.ai/api-reference/rate-limiting.md` |
| Crypto RPC route (own statuses) | `/crypto/rpc/{network}` "uses its own limits and its own `X-RateLimit-Limit`, `X-RateLimit-Remaining`, and `X-RateLimit-Reset` headers, which are set only on 429 responses. Unlike the millisecond headers above, `X-RateLimit-Reset` is a Unix timestamp in seconds." | Error / Info | A separate limiter with a different unit and a different header spelling — including capitalisation. | `https://docs.venice.ai/api-reference/rate-limiting.md` |

## Not established

- **The `400` and `403` bodies**, and any structured error envelope. Venice publishes no error-code page; the only verbatim body on record is the failed-request-budget `error` string. Checked: `https://docs.venice.ai/api-reference/rate-limiting.md`, `https://docs.venice.ai/guides/integrations/x402-venice-api.md`, `https://docs.venice.ai/llms.txt`.
- **`408`, `409`, `413`, `422`, `425`** and any non-standard 5xx. Checked: the same pages.
- **Whether a `429`/`500`/`503` carries `Retry-After`.** Venice's documented retry hint is `x-ratelimit-reset-requests` (a millisecond Unix timestamp), not `Retry-After`. Checked: the rate-limiting page.
- **The numeric RPM/TPM/RPD per model and tier.** Deliberately not published: "Limits can change, so read them from the API rather than hardcoding them" — the authoritative source is `GET /api_keys/rate_limits`. Checked: the rate-limiting page.
- **No dated authenticated probe capture is on disk.**

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.