# FIREWORKS — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Fireworks publishes a per-code table plus a separate retryability table and a
`429` decomposition by deployment type (quoted below, fetched 2026-12-14).
TRANSIENT OVERLOAD: `429` (serverless adaptive limits — honour `Retry-After`,
else exponential backoff with jitter; on dedicated/on-demand it is a **capacity
saturation signal, not quota enforcement**), `502`, `503` (including load
shedding — "Staying within your rate limits does not guarantee that every
request succeeds"), `504`, `520` ("Retry the request"), `408`. PERMANENT
REJECTION: `400`, `401`, `403`, `404`, `405`, `413`, `422`, plus `412`
(suspended account / LoRA load failure), `402` (plan/usage), and `500` — the
docs treat `500` as "Server-side code bug that is unlikely to resolve on its
own" requiring support, **not** an automatic retry, even though the retryability
table lists it as transient.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Bad Request — "Invalid input or malformed request." | Error (PERMANENT REJECTION) | Review request parameters against the expected format; do not retry the same body. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14; "Common error codes") |
| `401` | Unauthorized — "Invalid API key or insufficient permissions." | Error (PERMANENT REJECTION) | Verify the API key and its permissions. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `402` | Payment Required — "Account is not on a paid plan or has exceeded usage limits." | Error (PERMANENT REJECTION until billing is fixed) | Check billing status and payment method; upgrade the plan if necessary. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `403` | Forbidden — "Authentication issues." (Also the Spot-eligibility failure: "Your account isn't eligible for Spot. Spot is available to Tier 3+ and Enterprise accounts." — resolution: "Send the request to Standard.") | Error (PERMANENT REJECTION) | Verify the API key; for Spot, route to Standard instead. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14; "Spot errors") |
| `404` | Not Found — "The API endpoint path doesn't exist, the model doesn't exist, the model is not deployed, or you don't have permission to access it." | Error (PERMANENT REJECTION, model/route-scope) | Verify the URL path, model existence/availability, and permissions. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `405` | Method Not Allowed — "Using an unsupported HTTP method (e.g., using GET instead of POST)." | Error (PERMANENT REJECTION) | Use the documented method. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `408` | Request Timeout — "The request took too long to complete, possibly due to server overload or network issues." | Error (TRANSIENT OVERLOAD) | "Retry the request after a brief wait. Consider increasing the timeout value if applicable." | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `412` | Precondition Failed — "Account is suspended or there's an issue with account status. This error also occurs when attempting to invoke a LoRA model that failed to load." | Error (PERMANENT REJECTION, account/model-scope) | Check account status and billing; for LoRA, verify the upload and compatibility; contact support if persistent. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `413` | Payload Too Large — "Input data exceeds the allowed size limit." | Error (PERMANENT REJECTION) | Reduce the payload (trim large text or image data). | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `429` | Too Many Requests — two documented causes. Serverless: "your account has exceeded its current serverless request or TPM limit" (Standard, Priority and Fast share one policy; Spot has its own capacity-dependent limit that "can be 0"). Dedicated/on-demand: "there are no account-level rate limits. A 429 instead indicates that your deployment's processing capacity is saturated… This is a capacity signal, not quota enforcement." | Error (TRANSIENT OVERLOAD in both cases — quota-shaped on serverless, capacity-shaped on dedicated) | Serverless: wait and retry with exponential backoff, smooth bursts, check rate-limit response headers, review the serverless limits page, or move to on-demand for dedicated capacity. Dedicated: reduce burst concurrency, scale replicas/GPUs, optimize request patterns. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14; "Understanding 429 errors") |
| `429` (Spot) | "Your Spot limit is reached, or Spot capacity is unavailable. When the Spot limit is currently 0, the response includes `Retry-After: 60`." | Error (TRANSIENT OVERLOAD) | "Honor `Retry-After`, then send the request to Standard yourself" — "Fireworks doesn't fall back to Standard automatically." | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14; "Spot errors") |
| `500` | Internal Server Error — "Server-side code bug that is unlikely to resolve on its own… typically requires intervention from the engineering team." | Error (PERMANENT from the operator's view — though the retry table marks it transient) | "Contact Fireworks support immediately"; the reliability guide still lists it retryable-with-backoff — both facts recorded. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) · `https://docs.fireworks.ai/guides/reliability` (fetched 2026-12-14; retry table) |
| `502` | Bad Gateway — "The server received an invalid response from an upstream server." | Error (TRANSIENT OVERLOAD) | "Wait and retry the request. If the error persists, it may indicate a server outage." | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `503` | Service Unavailable — "The service is down for maintenance or experiencing issues." Also the load-shed signal: staying within limits "does not guarantee that every request succeeds… your traffic can still be load shed, and those responses are `503 Service Overloaded`." Spot: "temporarily unavailable (for example, during load shedding)". | Error (TRANSIENT OVERLOAD) | Retry after some time; check status.fireworks.ai. For load shedding, use Priority tier to decrease the chance; for Spot, honour `Retry-After` then send to Standard. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) · `https://docs.fireworks.ai/serverless/rate-limits` (fetched 2026-12-14; FAQ) |
| `504` | Gateway Timeout — "The server did not receive a response in time from an upstream server." | Error (TRANSIENT OVERLOAD) | "Wait briefly and retry the request. Consider using a shorter input prompt if applicable." | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `520` | Unknown Error — "An unexpected error occurred with no clear explanation." | Error (TRANSIENT per the docs) | "Retry the request. If the issue persists, contact support." | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |

## Not established

- **A documented `422` in the inference table** (it appears only in the reliability guide's retry table — "❌ No — fix the request body"). Checked: `https://docs.fireworks.ai/guides/inference-error-codes` and `/guides/reliability` (fetched 2026-12-14).
- **Verbatim error bodies.** Neither page prints a JSON sample. Checked: same pages.
- **Streaming in-stream error events.** Not covered by the fetched pages. Checked: same pages.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.