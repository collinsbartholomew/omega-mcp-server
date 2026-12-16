# TOGETHER — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Together publishes a flat code table plus serverless-specific guidance (quoted
below, fetched 2026-12-14). TRANSIENT OVERLOAD: `429` (serverless limiting
during high demand — "Reduce your request rate. Spread requests out over time
and avoid sending large bursts. Use exponential backoff when retrying."), `503`
("Wait briefly, then retry. Use exponential backoff if the error continues."),
`504`, `524`, `529` ("The model has reached its maximum replica count and can't
take more requests… retry with exponential backoff. If the error persists,
contact support… to raise the model's maximum replica count."), `500`.
PERMANENT REJECTION: `400`, `401`, `402` (balance/spend cut-off), `403`
(plan/model/passthrough/blocked account), `404`, `413`. Note that a `429` can
also be a **dedicated-endpoint GPU quota** breach — not a serverless overload —
with different fixes (lower replica count, stop unused deployments, or raise the
quota).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Invalid Request — "The request is misconfigured, the input token count plus `max_tokens` exceeds the model's context length, or a request to the dedicated model inference management API includes an unknown field." | Error (PERMANENT REJECTION) | Check the request is valid JSON and the key is correct; use the model's expected prompt format (differs between Mistral and Llama); lower `max_tokens` (or set it `null` to let the model decide when to stop); remove any `unknown field` the management API names. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `401` | Authentication Error — "The API key is missing or invalid." | Error (PERMANENT REJECTION) | Use the correct key and pass it correctly. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `402` | Payment Required — "Your organization's balance has reached its spend cut-off ($0 for prepaid accounts), or the model requires a positive credit balance." | Error (PERMANENT REJECTION until the balance is restored) | Add credits; "If you've already paid, wait up to 5 minutes for your balance to update, then retry." | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `403` | Forbidden — "Your account can't access the requested model or feature": plan doesn't include the model, model requires a credit card on file, organization turned off passthrough models, or the account is blocked. | Error (PERMANENT REJECTION, account-scope) | "The error message names the reason": upgrade plan/add payment method, ask an org admin to turn on passthrough models, or contact support if blocked. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `404` | Not Found — "The endpoint URL or model name is invalid." | Error (PERMANENT REJECTION, model/route-scope) | Check the URL against the API reference and that the model is available. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `413` | Request Entity Too Large — "The request body is larger than the endpoint accepts. Limits vary by endpoint." | Error (PERMANENT REJECTION) | Reduce the request; pass large images/audio as URLs instead of embedding them. Direct audio uploads are capped at 80 MB (transcription limits). | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `429` | Too Many Requests — "Together is limiting serverless requests during high demand, or a deployment on a dedicated endpoint would exceed your project's or organization's GPU quota for its GPU type." | Error (TRANSIENT OVERLOAD when serverless; a quota ceiling when dedicated-endpoint GPU quota) | Serverless: "reduce your request rate, spread out bursts, and retry with exponential backoff." GPU quota: lower the requested replica count, stop unused deployments on that GPU type, or raise the quota; "If the platform itself is out of capacity for that GPU type, retry later." | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) · `https://docs.together.ai/docs/serverless/rate-limits` (fetched 2026-12-14) |
| `500` | Server Error — "An unknown server error occurred." | Error (TRANSIENT OVERLOAD) | "Wait briefly, then retry. If the error persists, contact support." | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `503` | Service Unavailable — "The service is temporarily unavailable, for example during high demand." | Error (TRANSIENT OVERLOAD) | "Wait briefly, then retry with exponential backoff. If the error persists, contact support." | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `504` | Timeout — "The request didn't complete in time." | Error (TRANSIENT OVERLOAD, timeout-shaped) | Wait briefly, then retry. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `524` | Cloudflare Timeout — "The connection timed out at the network edge." | Error (TRANSIENT OVERLOAD, edge-shaped) | Wait briefly, then retry. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |
| `529` | Overloaded — "The model has reached its maximum replica count and can't take more requests." | Error (TRANSIENT OVERLOAD — model-capacity, the benchmarkable replica ceiling) | Retry with exponential backoff; persistent → contact support to raise the model's maximum replica count. | `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14) |

## Not established

- **A documented `408` or `422` on the inference path.** Not in the table. Checked: `https://docs.together.ai/docs/error-codes` (fetched 2026-12-14).
- **Verbatim error bodies.** The page lists codes/causes/solutions, no JSON samples. Checked: same page.
- **Rate-limit response headers.** Not documented on either fetched page. Checked: `https://docs.together.ai/docs/error-codes` and `/docs/serverless/rate-limits` (fetched 2026-12-14).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.