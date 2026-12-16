# FIREWORKS — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Fireworks documents error *names and issue prose* rather than a verbatim message
catalogue; the row labels and quoted strings below are the docs' own words
(fetched 2026-12-14). One debugging tip is quoted verbatim as the closest thing
to a body-shape statement. Nothing is invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `503` | `503 Service Overloaded` — the quoted load-shed response description: "When a deployment is busy, your traffic can still be **load shed**, and those responses are **`503 Service Overloaded`**." | Load shedding under busy capacity, even inside rate limits. | Decrease the chance with Priority tier; retry with backoff. | `https://docs.fireworks.ai/serverless/rate-limits` (fetched 2026-12-14; FAQ "Am I guaranteed successful responses up to my rate limit?") |
| `429` (Spot, limit 0) | "When the Spot limit is currently 0, the response includes `Retry-After: 60`." | Spot capacity is at zero. | Honour `Retry-After`, then send the request to Standard yourself. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14; "Spot errors") |
| `400` | "Bad Request" / "Invalid input or malformed request." | Invalid or malformed input. | Review request parameters; do not retry. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `401` | "Unauthorized" / "Invalid API key or insufficient permissions." | Key or permission fault. | Verify the key and permissions. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `402` | "Payment Required" / "Account is not on a paid plan or has exceeded usage limits." | Billing boundary. | Check billing; upgrade the plan if needed. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `403` | "Forbidden" / "Authentication issues." — or, for Spot, "Your account isn't eligible for Spot. Spot is available to Tier 3+ and Enterprise accounts." | Auth fault or Spot ineligibility. | Verify the key; for Spot, "Send the request to Standard." | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `404` | "Not Found" / "The API endpoint path doesn't exist, the model doesn't exist, the model is not deployed, or you don't have permission to access it." | Route/model/deployment/permission fault — one status, four causes. | Verify URL, model existence, deployment state and permissions. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `405` | "Method Not Allowed" / "Using an unsupported HTTP method (e.g., using GET instead of POST)." | Wrong verb. | Use the documented method. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `408` | "Request Timeout" / "The request took too long to complete, possibly due to server overload or network issues." | Timeout. | Retry after a brief wait; consider raising the client timeout. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `412` | "Precondition Failed" / "Account is suspended or there's an issue with account status. This error also occurs when attempting to invoke a LoRA model that failed to load." | Account state or failed LoRA load. | Check account status/billing; verify LoRA upload/compatibility; contact support if persistent. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `413` | "Payload Too Large" / "Input data exceeds the allowed size limit." | Oversized payload. | Trim text/image data. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `429` | "Too Many Requests" / "Rate limited (serverless) or deployment capacity exceeded (dedicated/on-demand)." | Two distinct causes on one status. | Read the deployment type: serverless → backoff/smooth traffic; dedicated → scale or reduce concurrency. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `500` | "Internal Server Error" / "Server-side code bug that is unlikely to resolve on its own." | Server bug. | "Contact Fireworks support immediately, as this error typically requires intervention from the engineering team." | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `502` | "Bad Gateway" / "The server received an invalid response from an upstream server." | Upstream invalid response. | Wait and retry; persistent → possible outage. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `503` | "Service Unavailable" / "The service is down for maintenance or experiencing issues." (Spot: "temporarily unavailable (for example, during load shedding)") | Maintenance/overload. | Retry after some time; check the status page. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `504` | "Gateway Timeout" / "The server did not receive a response in time from an upstream server." | Upstream timeout. | Wait briefly and retry; consider a shorter prompt. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| `520` | "Unknown Error" / "An unexpected error occurred with no clear explanation." | Unexpected fault. | Retry; contact support if persistent. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14) |
| Diagnostics guidance | "Enable detailed error logging in your application to capture the full error response, including error messages and request IDs, which helps with debugging." | The docs' own logging guidance. | Capture error responses and request IDs in the application. | `https://docs.fireworks.ai/guides/inference-error-codes` (fetched 2026-12-14; "Troubleshooting tips") |

## Not established

- **A verbatim JSON error envelope or any sample body.** The pages document names/issues/resolutions only. Checked: `https://docs.fireworks.ai/guides/inference-error-codes`, `/guides/reliability`, `/serverless/rate-limits` (all fetched 2026-12-14).
- **Verbatim `422` text** (only listed in the retry table). Checked: the same pages.
- **In-stream SSE error events.** Not covered by the fetched pages. Checked: same pages.