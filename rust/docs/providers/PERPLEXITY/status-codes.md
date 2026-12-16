# PERPLEXITY — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: `429` with `overloaded` (upstream model capacity) or with a
token/request rate limit, plus `408`, `409` and `5xx` (which the SDKs retry by
default). PERMANENT until the caller acts: `400` (including the Context API's
URL-count rejection), `401`, `403`, `404`, and `409` with `quota_exceeded` on the
Monitor API.

Perplexity is unusual in that **the same status carries several meanings and the
field that disambiguates them differs by API**: `error.message` on the
Orchestrator API, `error.type` on the Agent API. Both are documented.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. Note that a successful response may include `x-ratelimit-limit`, `-remaining`, `-used`, `-reset` headers ("Responses that went through rate limiting include" them). | Info | Read them to pace. | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` (fetched 2026-12-14) |
| `400` | Bad Request. Documented concretely on the Context API: "A request with more URLs than your tier allows fails with `400`, error type `invalid_request`, and `param` `urls`, without counting against your rate limit." Also the SDK's generic "400 (Bad Request)". | Error (PERMANENT REJECTION) | Split the request; do not retry. | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` · `https://docs.perplexity.ai/docs/sdk/error-handling.md` |
| `401` | Authentication — "invalid API key or authentication issues" (SDK `AuthenticationError`). | Error (PERMANENT REJECTION, account-scope) | Fix the key; the SDKs do not retry 401. | `https://docs.perplexity.ai/docs/sdk/error-handling.md` |
| `403` | Permission Denied (SDK `PermissionDeniedError`). | Error (PERMANENT REJECTION, account-scope) | Check permissions; not retried by the SDKs. | `https://docs.perplexity.ai/docs/sdk/error-handling.md` |
| `404` | Not Found (listed among the "Common HTTP status codes"). | Error (PERMANENT REJECTION, model-scope) | Check the path or model. | `https://docs.perplexity.ai/docs/sdk/error-handling.md` |
| `409` | Conflict — on the Monitor API, a quota rejection: "At the limit, a request to create or resume a monitor returns `409` with `error.type: "quota_exceeded"`. The response has no `Retry-After` header." The SDKs also retry 409 by default ("retry connection errors, 408, 409, 429, and 5xx responses twice"). | Error (a plan/state limit, not a momentary one) | "Before you try again, pause or delete an active monitor, or move to a tier with a higher limit. Changes to available capacity can take a short time to appear." | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` · `https://docs.perplexity.ai/docs/sdk/error-handling.md` |
| `429` | Too Many Requests — three documented shapes. Agent API: `request_rate_limit_exceeded` (QPS), `token_rate_limit_exceeded` (TPM or TPH, and "the message names the window"), and `overloaded` — "Not a rate limit. Upstream model capacity". Orchestrator API: the same status but disambiguated by `error.message` — "Request rate limit exceeded, please try again later." / "Token rate limit exceeded, please try again later." / "upstream model is overloaded, please try again later". Every `429` carries `Retry-After`; "Requests rejected with a `429` are not billed." | Error (TRANSIENT OVERLOAD in all three shapes — the overloaded case is not even the caller's quota) | Wait `Retry-After` seconds — "Do not retry before that time" — then retry with exponential backoff and jitter. For `overloaded`, "Retry with backoff, or use the `models` fallback list." Do not confuse a pause (`response.paused`) with an error. | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |
| `500`+ | Server Error — "500+ (Server Error)", SDK `InternalServerError`. | Error (TRANSIENT OVERLOAD) | The SDKs retry 5xx twice by default, honouring `Retry-After` when present. | `https://docs.perplexity.ai/docs/sdk/error-handling.md` |
| `408` | Request timeout — named in the SDK's default-retry list ("retry connection errors, 408, 409, 429, and 5xx responses twice by default"). | Error (TRANSIENT OVERLOAD) | Let the SDK retry, or retry with backoff. | `https://docs.perplexity.ai/docs/sdk/error-handling.md` |
| `200` with `status: "in_progress"` and a `paused` object | Not an error at all — a background Agent API request paused because the organisation's token budget ran out mid-run. "A pause is not an error. Do not resubmit a paused request." | Info | Poll `GET /v1/agent/{id}` and watch for `status: "in_progress"` with the `paused` object; it disappears when the request resumes or finishes. | `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md` |

## Not established

- **A full status catalogue.** No Perplexity page lists every status the platform can return; the concrete documentation covers 400/401/403/404/408/409/429/500+ and the two JSON error shapes above. `402`, `405`, `410`, `413`, `422`, `425` and any non-standard 5xx are undocumented. Checked: `https://docs.perplexity.ai/docs/admin/rate-limits-usage-tiers.md`, `https://docs.perplexity.ai/docs/sdk/error-handling.md`, `https://docs.perplexity.ai/docs/search/overview.md`, `https://docs.perplexity.ai/llms.txt` (the full index).
- **The verbatim error body for `400`, `401`, `403`, `404` and `500`.** Only the two `429` bodies are printed. Checked: the two pages above.
- **Whether a `500` or `503` carries a `code`/`type`.** Checked: the same pages.
- **No dated authenticated probe capture is on disk.**

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.