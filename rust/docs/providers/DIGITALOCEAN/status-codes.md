# DIGITALOCEAN — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: `429` and the `503`/overloaded family. PERMANENT until the
caller acts: none is catalogued by DigitalOcean — see Not established.

DigitalOcean publishes no status-code table for serverless inference. What it does
publish is precise about two answers, and the second is the one that matters for
routing: an overload can happen **inside** the account's own limits.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. | Info | Nothing. | `/home/omega/.cache/omega-probe/docs/do-endpoints.md` (endpoint table) |
| `429` | Too Many Requests — "A 429 response means your account reached one of its own limits (a request-rate limit or a model's token limit), or a platform overload." The body carries the error identifier `too_many_requests`. | Error (TRANSIENT OVERLOAD when it is a rate window; the platform-overload case is not the caller's quota) | Read the `x-ratelimit-reset-<limit-type>` headers, find the soonest non-zero reset, wait `max(reset_timestamp - now, 1s)` seconds plus 250–500 ms of jitter, then retry. If a `Retry-After` header is present (it "comes from upstream providers such as Anthropic or OpenAI that DigitalOcean forwards"), prefer it over the reset calculation. When several buckets are contended or a reset reads `0`, fall back to exponential backoff `min(base × 2^attempt + jitter, 60s)` with `base = 500 ms`, capped at 5 retries. | `/home/omega/.cache/omega-probe/docs/do-retry429.md` |
| `503` / `overloaded` | Capacity rejection **inside** the limits: "When capacity is constrained (including capacity for a specific model, model family, or third-party provider), requests may be queued, throttled, or rejected (for example, with a 503 or 'overloaded' response) even when you are within your limits, and this is not a service defect." | Error (TRANSIENT OVERLOAD — the provider's queue, not the account's limit) | Wait and retry. Crucially, "These limits are maximums on shared capacity, not guarantees… Operating within your published limits does not guarantee that any given request will be served, or any particular throughput, latency, or availability." So a 503/overloaded must not be read as an account-level bench. | `/home/omega/.cache/omega-probe/docs/do-limits.md` (Serverless Inference Limits) |
| `503`-class header hint | On a 429 caused by serverless quotas, the headers tell you which limit was hit: `x-ratelimit-reset-<limit-type>` for `requests`, `tokens-per-day` and `tokens-per-minute`. | Warning | "The response headers tell you which limit you hit, how much remains, and when it resets." | `/home/omega/.cache/omega-probe/docs/do-retry429.md` · `/home/omega/.cache/omega-probe/docs/do-quota-headers.md` |
| `reset: 0` | A zero reset is ambiguous: "If you see a `reset:0` header (such as `x-ratelimit-reset-requests: 0`) after a rejection, it does not mean to retry the request immediately. Zero after a rejection is ambiguous or means the projection does not give you a safe wait time, so blind immediate retries without waiting can send more traffic to an already limited endpoint, increase failures, and make throttling worse." | Warning | Do not retry immediately on a zero reset; use the exponential-backoff safety net. | `/home/omega/.cache/omega-probe/docs/do-retry429.md` |
| (no status published) | Asynchronous job endpoints — video generation and fal models return a job ID and the result is fetched separately; "For asynchronous video generation requests, result storage is temporary and expires 2 hours after the job completes. After this window, the generated video and any presigned download URLs are permanently purged and cannot be retrieved." | Info | Poll for the result and fetch it before the 2-hour expiry. | `/home/omega/.cache/omega-probe/docs/do-endpoints.md` |

## Not established

- **The full status list.** DigitalOcean publishes no error-code or status-code page for serverless inference; only `429` and the `503`/overloaded family are named in the captured documentation. Checked: `/home/omega/.cache/omega-probe/docs/do-limits.md`, `do-retry429.md`, `do-quota-headers.md`, `do-endpoints.md`, `do-inference-llms.txt` (the Inference page index), and the live support page `https://docs.digitalocean.com/products/inference/support/index.html.md`, which contains one entry — the 429 retry article. `401`, `403`, `400`, `404`, `500`, `502`, `504` are all unestablished for this path.
- **The verbatim error body.** Only the identifier `too_many_requests` is named, with no JSON example. Checked: `do-retry429.md`.
- **Whether a `503`/overloaded carries `Retry-After` or a body.** Checked: `do-limits.md`.
- **Whether overload can arrive mid-stream.** Not documented. Checked: the five on-disk files.
- **No dated authenticated probe capture is on disk.**

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.