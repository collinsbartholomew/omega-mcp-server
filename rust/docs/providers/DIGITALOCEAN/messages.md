# DIGITALOCEAN — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

DigitalOcean names exactly one error identifier for serverless inference and
prints no error body. The words below are the platform's own, quoted.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` | Error identifier `too_many_requests` (the only named identifier for this path) | The account reached one of its own limits, or the platform overloaded. | Read the `x-ratelimit-reset-<limit-type>` headers for the binding bucket and wait `max(reset_timestamp - now, 1s)` seconds before retrying. | `/home/omega/.cache/omega-probe/docs/do-retry429.md` |
| `503` / overload | The docs' own phrasing for the rejection is a `503` or an **"overloaded" response** | Capacity constrained for that model, model family or third-party provider, while the caller is still within its published limits. | Wait and retry. DigitalOcean states plainly that "this is not a service defect" and that limits "are maximums on shared capacity, not guarantees". | `/home/omega/.cache/omega-probe/docs/do-limits.md` (Serverless Inference Limits) |
| `429` | Docs sentence: "A 429 response means your account reached one of its own limits (a request-rate limit or a model's token limit), or a platform overload. The response headers tell you which limit you hit, how much remains, and when it resets. This error is about your usage." | The provider itself splits the 429 into "your usage" and "a platform overload" — the same status covers both. | Use the headers, not the status, to decide whether to pace (own limit) or to wait out the platform. | `/home/omega/.cache/omega-probe/docs/do-retry429.md` |
| `429` forwarded from upstream | `Retry-After` — "Sometimes, the response also has a `Retry-After` (seconds to wait) header. This header comes from upstream providers such as Anthropic or OpenAI that DigitalOcean forwards." | The limit is really the upstream model provider's, relayed through DigitalOcean. | "If a `Retry-After` header is present, use that value instead of the reset-based calculation." | `/home/omega/.cache/omega-probe/docs/do-retry429.md` |
| `429` with `reset:0` | `x-ratelimit-reset-requests: 0` (example) | "Zero after a rejection is ambiguous or means the projection does not give you a safe wait time." | Do not retry immediately; apply the exponential-backoff safety net. | `/home/omega/.cache/omega-probe/docs/do-retry429.md` |
| Any response (rate-limit surface) | Header triples `x-ratelimit-limit-requests` / `-remaining-requests` / `-reset-requests`, plus `-tokens-per-day` and `-tokens-per-minute` variants | The live quota surface: total capacity, remaining after this request, and a forward projection of when the bucket refills enough for a request of this size. | Read them proactively: "Your code can read these headers and slow down before ever hitting a limit." | `/home/omega/.cache/omega-probe/docs/do-quota-headers.md` |

## Not established

- **The JSON error body shape.** No example body appears in any DigitalOcean inference document captured. Checked: `/home/omega/.cache/omega-probe/docs/do-limits.md`, `do-retry429.md`, `do-quota-headers.md`, `do-endpoints.md`, `do-inference-llms.txt`, `do-llms.txt`, and the live support page `https://docs.digitalocean.com/products/inference/support/index.html.md`.
- **Any message for `401`, `403`, `400`, `404`, `500`, `502`, `504`.** None is documented for serverless inference.
- **In-stream error events** for SSE responses. Not documented anywhere in the captured material.
- **Whether the `503`/overloaded rejection is a JSON body or a bare status.** Checked: `do-limits.md`.