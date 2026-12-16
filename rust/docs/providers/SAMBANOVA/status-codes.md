# SAMBANOVA — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

SambaNova publishes both a category table and a machine-readable error-code
reference (quoted below, fetched 2026-12-14). TRANSIENT OVERLOAD: `429` codes
`rate_limit_per_minute` / `rate_limit_hourly` / `rate_limit_daily` /
`rate_limit_requests` (all: wait the `Retry-After` seconds, then retry), `408`
(`request_timeout` — "Retry with a smaller or optimized request payload"),
`500` (`internal_server_error` — "Retry later"), and `503` `model_overloaded`
("Retry with backoff or reduce request frequency. The response has no
`Retry-After` header."). PERMANENT REJECTION: `400` (all parameter/context
codes, plus `model_not_found` and `unknown_parameter`), `401`
(`invalid_authentication`), `410` (`model_deprecated`), `429`
`insufficient_quota` (an allowance ceiling, not a transient), and `503`
`model_no_serving_capacity` ("Retrying usually doesn't help").

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Bad request — "The server couldn't process the request due to invalid syntax or input values." Codes: `context_length_exceeded` (input/output tokens exceed model context limits), `invalid_type`, `decimal_above_max_value`, `decimal_below_min_value`, `integer_above_max_value`, `model_not_found`, `unknown_parameter`, `unsupported_parameter`. | Error (PERMANENT REJECTION) | Fix the parameter/values/model ID named in the error; do not retry the same body. For `unknown_parameter`: remove the parameter named in `error.param` — and note the docs' rule that on SambaCloud/SambaStack 3.0.1+ the listed endpoints reject unknown top-level parameters ("The parameter is not ignored"), while `POST /v1/responses` ignores them. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14; "Error categories", "Error code reference", "Unknown request parameters") |
| `401` | Unauthorized — "Authentication credentials are missing or invalid." Code `invalid_authentication`: "Invalid or expired API key." | Error (PERMANENT REJECTION) | Generate and use a valid API key from the SambaCloud portal. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `408` | Request timeout — "The server terminated the request due to excessive processing time." Codes: `request_timeout` ("Request timed out due to server load or latency"), `stream_idle_timeout` ("A started stream sent no chunk for too long. On chat completions, the error arrives as the last event of the stream, after HTTP 200."). | Error (TRANSIENT OVERLOAD — timeout-shaped) | Retry with a smaller/optimized payload; consider a higher subscription tier. For `stream_idle_timeout`: retry the request — the failure arrives mid-stream after a 200. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `410` | Gone — "The requested model is no longer available (deprecated or removed)." Code `model_deprecated`. | Error (PERMANENT REJECTION, model-scope) | Use a currently supported model listed in the documentation. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `429` | Too many requests — "Rate limit exceeded for your subscription tier." Codes: `rate_limit_per_minute` / `rate_limit_hourly` / `rate_limit_daily` ("A per-minute/hourly/daily request or token limit was exceeded") and `rate_limit_requests` ("A request limit on a window that isn't a whole number of minutes was exceeded"). | Error (TRANSIENT OVERLOAD — window-bounded) | "Wait the number of seconds in the `Retry-After` header, then retry." | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `429` `insufficient_quota` | Rate-limit family code whose documented suggestion is "Upgrade your plan for higher quota." | Error (PERMANENT REJECTION until the tier changes — an allowance ceiling, not a transient window) | Upgrade the plan; a retry without the tier change fails the same way. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `500` | Something went wrong — "A server-side error occurred." Code `internal_server_error`. | Error (TRANSIENT OVERLOAD) | "Retry later. If the issue persists, contact support." | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `503` `maintenance` | Maintenance — "The model is temporarily unavailable due to maintenance." | Error (TRANSIENT OVERLOAD, time-bounded) | "Try again after some time or check maintenance announcements." | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `503` `model_overloaded` | Model overloaded — "The model's queue is full; the server declined the request." | Error (TRANSIENT OVERLOAD — the benchmarkable capacity row) | "Retry with backoff or reduce request frequency. The response has no `Retry-After` header." | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `503` `model_not_available` | "The model has no deployment behind it." | Error (PERMANENT REJECTION until a deployment exists) | "Use another model. To list available models, call `GET /v1/models`." | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `503` `model_no_serving_capacity` | "No worker on this deployment serves the model for your plan." | Error (PERMANENT REJECTION at this plan — "Retrying usually doesn't help") | Use a model available to your plan, or contact support if the error persists. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |

## Not established

- **A documented `403` on the inference path.** Not in the category table. Checked: `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14).
- **Verbatim bodies for the 429/503 families** beyond the one published example (`top_p` = 100 → `decimal_above_max_value`). Checked: same page.
- **The live probe result.** The README records probe:200 (catalog public) on 2026-12-13; no authenticated error-status capture is on disk. Checked: `rust/docs/providers/SAMBANOVA/README.md`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.