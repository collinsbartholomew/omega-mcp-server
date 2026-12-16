# PERPLEXITY — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Perplexity publishes four verbatim error bodies and one in-band stream event. The
important subtlety: on the Orchestrator API the **message** identifies the limit
and "The error `type` does not identify the limit", while on the Agent API the
reverse is true — the **type** is the discriminator.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` (Agent API, token limit) | `{"error":{"message":"Token rate limit exceeded (TPM). Retry after the Retry-After interval.","type":"token_rate_limit_exceeded","code":429}}` | The organisation's token budget for that model is exhausted in the TPM window. | Wait `Retry-After` seconds, then retry with backoff. "The token limit message does not tell you which limit you reached, TPM or TPH" on the Orchestrator API — but on the Agent API the message names the window. | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` (Agent API Token Rate Limits) |
| `429` (Agent API, request limit) | `{"error":{"message":"Request rate limit exceeded, please try again later.","type":"request_rate_limit_exceeded","code":429}}` | The organisation's QPS limit for the Agent API was hit. | Wait `Retry-After` ("normally 1 second"), then retry. | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| `429` (Orchestrator API, request limit) | `Request rate limit exceeded, please try again later.` | The request limit. | Wait `Retry-After`; "Do not retry before that time." | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` (Orchestrator API Rate Limits — "Which `429` did you get?") |
| `429` (Orchestrator API, token limit) | `Token rate limit exceeded, please try again later.` | TPM or TPH — "The token limit message does not tell you which limit you reached". | Wait `Retry-After`; on this API the message does not disambiguate the window. | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| `429` (upstream capacity) | `upstream model is overloaded, please try again later` (Orchestrator) — Agent API equivalent: `type: "overloaded"`, described as "Not a rate limit. Upstream model capacity" | No upstream deployment could serve the request. | "Retry with backoff, or use the `models` fallback list." This is the platform's queue, not the account's quota. | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| `type` values on the Orchestrator API | `rate_limit_error` on `/chat/completions` and `/messages`; `too_many_requests` on `/responses` | "The error `type` does not identify the limit" — the same `type` covers all three causes, and it differs per endpoint. | Read `error.message` on the Orchestrator API; never branch on `type` there. | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| In-band pause event | `event: response.paused` / `data: {"type":"response.paused","reason":"token_rate_limit","window":"TPM","estimated_resume_in_seconds":12,"message":"Task paused: organization TPM budget exhausted. It will resume automatically; do not resubmit."}` | A running Agent API request paused because the organisation's token budget ran out mid-run. | Do **not** resubmit. Opt in with `stream_options.include_token_pause_events: true`; keepalive comments arrive every 15 seconds while paused. Note: "Pause events have no `sequence_number`, so do not use them as `starting_after` values." | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| Pause resume event | `event: response.resumed` / `data: {"type":"response.resumed"}` | The paused request resumed. | Continue reading the stream; these events "do not end the stream". | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| Background poll, paused | `{"status":"in_progress","paused":{"reason":"token_rate_limit","window":"TPM","estimated_resume_at":1791302400}}` | A background request is paused; `estimated_resume_at` is a Unix timestamp that "can briefly be in the past while the request waits to resume". | Keep polling — "If `paused` is missing from a polled response, keep polling; that alone does not mean the request has resumed." | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| `409` (Monitor API) | `error.type: "quota_exceeded"` with **no** `Retry-After` header | The active-monitor limit for the tier is reached. | "Pause or delete an active monitor, or move to a tier with a higher limit." | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| `400` (Context API) | `error.type: "invalid_request"`, `param: "urls"` | More URLs in one request than the tier allows (no request may carry more than 50). | Split it into smaller requests; the rejection "does not count against your rate limit". | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| SDK retry behaviour | "The SDKs already retry connection errors, 408, 409, 429, and 5xx responses twice by default, waiting for the `Retry-After` interval when the server sends one." The Python SDK "only follows `Retry-After` values of 60 seconds or less and uses its own backoff for longer values; the TypeScript SDK follows any value." | The two official SDKs differ in how they honour a long `Retry-After`. | A caller must know which SDK it has: Python ignores a `Retry-After` above 60 s. | `https://docs.perplexity.ai/docs/sdk/error-handling.md` |
| SDK exception mapping | `AuthenticationError` → 401, `PermissionDeniedError` → 403, `RateLimitError` → 429, `InternalServerError` → 500+, `APIStatusError`/`APIError` as the base for all HTTP status errors. | The SDK classifies by status only. | Catch the base class and read `e.status_code` / `error.status`. | `https://docs.perplexity.ai/docs/sdk/error-handling.md` |

## Not established

- **Any verbatim body for `400`, `401`, `403`, `404` or `500`.** Only the two `429` bodies, the `409` type and the `400` type/param are published. Checked: `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md`, `https://docs.perplexity.ai/docs/sdk/error-handling.md`, `https://docs.perplexity.ai/docs/search/overview.md`, `https://docs.perplexity.ai/llms.txt`.
- **Whether a `503`/`502` exists and what it says.** Only "500+" is named. Checked: the same pages.
- **Any in-stream error event on a synchronous stream.** Only the pause/resume pair is documented.