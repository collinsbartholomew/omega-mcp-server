# NEBIUS — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Nebius Token Factory documents exactly two failure statuses on the inference path
and distinguishes them explicitly (quoted below, fetched 2026-12-14): `429` is
the **rate limit** ("If you exceed the active limit you will receive **HTTP
429**"), and `529` is the **overload** status ("some fail with an HTTP `529`
error and the message `System is overloaded`… A `529` isn't a rate limit error. A
`429` [means] your project reached its rate limit. A `529` means the endpoint is
busy."). TRANSIENT OVERLOAD: both, with the documented recovery of exponential
backoff + random jitter (OpenAI SDKs retry `529` by default) and fallback-model
routing on serverless. PERMANENT REJECTION: none documented on the inference
path in the fetched pages — the `4xx` surface is named in "Not established"
rather than guessed.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` | Rate limit — "If you exceed the active limit you will receive **HTTP 429**" — the project's (dynamically scaled) RPM/TPM allowance. | Error (TRANSIENT OVERLOAD — window-bounded quota) | Track `x-ratelimit-remaining-requests` / `x-ratelimit-remaining-tokens`; honour `Retry-After`; the limit re-scales on the rolling 15-minute cadence. | `https://docs.tokenfactory.nebius.com/ai-models-inference/rate-limits` (fetched 2026-12-14; "Monitoring Headroom and Handling 429s", header table) |
| `529` | Endpoint busy / overloaded — "Overload can happen on both public endpoints (Serverless) and Dedicated Endpoints. When an endpoint is busy, requests can take longer to start, and some fail with an HTTP `529` error and the message `System is overloaded`." | Error (TRANSIENT OVERLOAD — capacity-shaped, explicitly distinct from a rate limit) | "Retry with exponential backoff and random jitter. OpenAI SDKs retry `529` errors by default." Serverless: "If `529` errors continue, send requests to a fallback model" (public endpoints share capacity across all Token Factory customers, so a model can be busy even within your limits). Dedicated: "Retry… If it happens at your normal load, raise the endpoint's maximum replicas. If several applications share the endpoint, limit how many requests each one sends at once." | `https://docs.tokenfactory.nebius.com/ai-models-inference/rate-limits` (fetched 2026-12-14; "Busy Endpoints and Handling 529s") |
| `200` with over-limit marker | "Over-the-Limit Processing": "In some cases, requests that exceed your rate limit may still be processed… handled with a lower priority" — the response carries `x-ratelimit-over-limit: yes`. | Info/Warning (success with an over-limit marker) | "Treat this as an early warning—subsequent calls may be throttled." A success here is not proof of headroom. | `https://docs.tokenfactory.nebius.com/ai-models-inference/rate-limits` (fetched 2026-12-14; "Over-the-Limit Processing") |

## Not established

- **The `4xx`/`5xx` catalogue beyond `429`/`529`** (auth failures, model-not-found, payload errors). The Token Factory docs index lists no error-code page, and the rate-limits page covers only these two. Checked: `https://docs.tokenfactory.nebius.com/llms.txt` (fetched 2026-12-14) and `/ai-models-inference/rate-limits` (fetched 2026-12-14).
- **Verbatim JSON error bodies.** No samples published on the fetched pages. Checked: same pages.
- **Streaming in-stream error events.** Not covered by the fetched pages. Checked: same pages.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.