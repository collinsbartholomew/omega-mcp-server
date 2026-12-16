# WANDBINFERENCE — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

W&B Inference is now documented by CoreWeave: `https://docs.wandb.ai/inference/`
301-redirects to `https://docs.coreweave.com/products/inference/serverless`
(probe 2026-12-14). The service is OpenAI-compatible, its base URL is
`https://api.inference.wandb.ai/v1`, and its whole documented error surface is
**seven status codes**, each with its own support article. That is a small set, and
every one of it is documented with a verbatim message — so this folder's table can
be complete rather than partial, which is rare.

**TRANSIENT OVERLOAD — bench it:** `429` ("Concurrency limit reached for requests"),
`500`, `503`. All three have documented remedies that involve waiting.

**PERMANENT REJECTION — refuse it:** `401`, `403`, `402`, `404`, `400`, `422`. Note
that `403` has **two unrelated documented causes** — an unsupported location and a
disabled gateway — and `422` is bundled with `400` into one article about parameter
validation, so the boundary between them is where validation ran, not what failed.

**The load signal here is concurrency, not rate.** "Concurrency limits protect
service quality by capping how many requests a project or user can have in flight
at once. If you exceed the concurrency limit, the API returns a `429 Concurrency
limit reached for requests` response." CoreWeave applies them "per Weights & Biases
project and per user. For example, if you have three projects in a team, each
project has its own concurrency limit quota." No request-rate limit, and no
token-per-minute limit, is documented anywhere on the platform — which makes this
the only provider in the folder set whose single documented limit is a concurrency
one. Evidence: `https://docs.coreweave.com/products/inference/serverless/usage-limits.md`
(fetched 2026-12-14).

**The rate-limit remedy is queueing, not retrying.** "Implement request queuing or
throttling in your application. Use exponential backoff when retrying failed
requests." A caller that responds to a 429 by firing more requests is doing the
one thing the docs name as wrong.

## Codes

| Status | Message (verbatim) | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `200` | — | Success | Info | — | `https://docs.coreweave.com/products/inference/serverless/api-reference.md` |
| `400` | (no verbatim body published) | "Invalid parameters on chat completion requests often surface as **HTTP 422 (Unprocessable Entity)** or **HTTP 400 (Bad Request)** depending on where validation runs." Four documented causes: "Unsupported parameter for the model" (`frequency_penalty`, `logprobs`, `response_format`); "Parameter value out of range" ("Values like `temperature` must fall within a valid range for the model (often 0–2)"); "Malformed `messages` payload"; "Invalid `response_format` or other structured-output settings" | Error (PERMANENT REJECTION) | "read the response body before changing your request" — "Many responses use an `error` object with a `message` field (and sometimes `param` or `code`). Some layers return a `detail` field instead. Read whichever field the response includes" | `https://docs.coreweave.com/support/inference/articles/api-error-code-422-invalid-request-parameters.md` (fetched 2026-12-14) |
| `401` | `Authentication failed` | "your authentication credentials are incorrect, or your Forge team name or project name is incorrect" — three causes: "Your API key is invalid, expired, or revoked"; "Your Forge team name is incorrect"; "Your Weights & Biases project name is incorrect" | Error (PERMANENT REJECTION) | Three steps in order: "Verify your API key", "Check your project details", "Contact support" | `https://docs.coreweave.com/support/inference/articles/api-error-code-401-authentication-failed.md` (fetched 2026-12-14) |
| `401` | `Missing bearer authentication in header` — probe body `{"error":{"code":"invalid_api_key","message":"Missing bearer authentication in header","type":"invalid_request_error"}}` | A request with no credential at all. Note the `code` field here is the **string** `invalid_api_key`, not a number, and `type` is `invalid_request_error` — a different code vocabulary from the message-based support articles | Error (PERMANENT REJECTION) | Send `Authorization: Bearer API_KEY` | probe 2026-12-14, `POST /v1/chat/completions` with no `Authorization` header |
| `402` | `You exceeded your current quota, please check your plan and billing details` | "your organization has used up its Inference allowance or reached its spending cap". Two causes: "Your organization has used up its included Inference allowance and pay-as-you-go isn't active. This applies to Free and Academic plans"; "Your organization has reached its spending cap." | Error (PERMANENT REJECTION) | Three remedies: "Check your allowance and usage", "Activate pay-as-you-go or upgrade your plan", "Raise your spending cap" | `https://docs.coreweave.com/support/inference/articles/api-error-code-402-you-exceeded-your-cur.md` (fetched 2026-12-14) |
| `403` | `Country, region, or territory not supported` — body `{"error":{"code":403,"message":"Country, region, or territory not supported"}}` | A geo-block: "Serverless Inference blocked your request because of the location it came from". "Serverless Inference determines your location from your IP address at the time of each request, and returns a `403` error for requests from other locations." | Error (PERMANENT REJECTION, per-request IP-scoped) | "To confirm whether your location is supported, email Support" — "CoreWeave doesn't publish the full list of locations that Serverless Inference blocks, because the list changes as regulatory requirements change." The restriction exists "due to compliance and regulatory requirements, including U.S. trade controls" | `https://docs.coreweave.com/support/inference/articles/api-error-code-403-country-region-or-ter.md`; `https://docs.coreweave.com/products/inference/serverless/usage-limits.md#geographic-restrictions` (fetched 2026-12-14) |
| `403` | `The inference gateway is not enabled for your organization` | An org-level feature flag: "Serverless Inference requires the inference gateway to be enabled at the organization level. If your organization hasn't enabled this feature, the gateway rejects all API requests with a `403` error." | Error (PERMANENT REJECTION, org-scoped) | "Contact your organization administrator: Ask an organization or instance administrator to enable the inference gateway." Not a caller fix | `https://docs.coreweave.com/support/inference/articles/api-error-code-403-the-inference-gateway.md` (fetched 2026-12-14) |
| `404` | (no single body published — "The response body often includes a message such as **"The requested resource was not found"**") | "the server could not find the model or resource you asked for", with four causes: "Incorrect model ID"; "Model is not available on Serverless Inference"; "Using the wrong base URL"; "Model was removed" | Error (PERMANENT REJECTION) | Check the model ID against the models list ("Model IDs are case-sensitive and typically use the format `provider/model-name`"); confirm the base URL is `https://api.inference.wandb.ai/v1` and not `https://api.wandb.ai`; request access if the model isn't onboarded | `https://docs.coreweave.com/support/inference/articles/api-error-code-404-model-not-found.md` (fetched 2026-12-14) |
| `422` | (no verbatim body published) | See the `400` row — the two statuses share one article and differ only in where validation ran | Error (PERMANENT REJECTION) | Same as `400`: read the body, verify parameter support, validate the `messages` array, confirm the base URL, remove unsupported parameters | `https://docs.coreweave.com/support/inference/articles/api-error-code-422-invalid-request-parameters.md` (fetched 2026-12-14) |
| `429` | `Concurrency limit reached for requests` | "you're sending too many concurrent requests to the Serverless Inference API… When the number of simultaneous requests from your account exceeds the allowed limit, additional requests are rejected with a `429` status code." | Error (**TRANSIENT OVERLOAD** — and the *only* documented limit on the platform) | Two documented approaches: "Reduce concurrent requests to stay within your current limit — Implement request queuing or throttling in your application. Use exponential backoff when retrying failed requests." and "Increase your limits… Review your plan's concurrency limits and upgrade if needed." | `https://docs.coreweave.com/support/inference/articles/api-error-code-429-concurrency-limit-rea.md` (fetched 2026-12-14) |
| `500` | `The server had an error while processing your request` | "an internal server error in Serverless Inference. Internal server errors are typically transient and originate on the server side. They aren't caused by your request or configuration." | Error (TRANSIENT OVERLOAD) | "**Retry after a brief wait.** Wait a few seconds, then retry your request. For automated retries, use exponential backoff. Contact support if the error persists" | `https://docs.coreweave.com/support/inference/articles/api-error-code-500-the-server-had-an-err.md` (fetched 2026-12-14) |
| `503` | `The engine is currently overloaded, please try again later` | "the Serverless Inference server is experiencing high traffic and can't process your request… During periods of high demand, the inference engine can become temporarily overloaded. This condition typically resolves on its own as traffic subsides." | Error (TRANSIENT OVERLOAD) | "**Retry after a short delay**: Wait a few seconds before retrying your request. Use exponential backoff to avoid adding to the congestion." Plus "Spread out requests… Implement request queuing to smooth traffic spikes." | `https://docs.coreweave.com/support/inference/articles/api-error-code-503-the-engine-is-current.md` (fetched 2026-12-14) |

## Dated probes (2026-12-14, this workspace, unauthenticated)

| Probe | Result |
| - | - |
| `POST https://api.inference.wandb.ai/v1/chat/completions`, no `Authorization` | `401` — `{"error":{"code":"invalid_api_key","message":"Missing bearer authentication in header","type":"invalid_request_error"}}` |
| `GET https://api.inference.wandb.ai/v1/models` | `401`, 119 bytes — the catalog is **not** public |
| `GET https://docs.wandb.ai/inference/` | `301` → `https://docs.coreweave.com/products/inference/serverless` |
| `https://docs.coreweave.com/inference/llms.txt` | `302` → a login page, so the CoreWeave docs index is gated; individual `.md` pages are public |

Probe captured 2026-12-14 with `curl` from this workspace; no API key was used.

## Not established

- **Any other status code.** Seven codes (400, 401, 402, 403, 404, 422, 429, 500,
  503 — nine counting the two 403 causes separately) are all the platform
  documents, spread across seven support articles plus the usage-limits page. No
  page lists a complete enumeration, so it is possible but unevidenced that others
  exist. Checked: the seven support articles at
  `https://docs.coreweave.com/support/inference/`, the usage-limits page, the API
  reference, the serverless overview, and the privacy-and-security page.
- **Whether a `429` carries `Retry-After` or any rate-limit header.** No header is
  named in any article. Checked: the 429 article and the usage-limits page.
- **The actual concurrency-limit numbers.** "CoreWeave applies concurrency limits
  per Weights & Biases project and per user" and "Review your plan's concurrency
  limits" — no value is published for any plan. Checked: the usage-limits page and
  the 429 article.
- **The verbatim text of the `400`/`422` bodies.** The article names the shapes
  ("an `error` object with a `message` field (and sometimes `param` or `code`).
  Some layers return a `detail` field instead") but quotes none. Checked: the
  422 article.
- **A verbatim `429` body, `402` body, `404` body or `500` body.** Only the
  messages are quoted. Checked: the four articles.
- **Whether a `500` or `503` is ever the *provider's* rather than CoreWeave's.**
  No passthrough behaviour is described. Checked: the two server-error articles.
- **Any in-stream error event or SSE failure envelope.** Nothing is documented
  about errors during a stream — the streaming page documents only the happy path
  and the final usage chunk. Checked:
  `https://docs.coreweave.com/products/inference/serverless/response-settings/streaming.md`.
- **Any documented idempotency key or request-deduplication header.** None is
  named. Checked: the API reference, the chat-completions reference, the
  list-models reference and the error articles.
- **Any documented client-side timeout.** `503` is capacity, not a deadline; the
  streaming page warns that "non-streaming requests can time out if the model
  takes a long time to start producing output" without naming a duration. Checked:
  the streaming page and the error articles.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.