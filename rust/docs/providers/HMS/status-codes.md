# HMS — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD (wait and retry — the platform hands you the wait in the
body): `429 daily_quota_exceeded` (allowance spent; the body carries
`reset_at`/`retry_after_s`), `429 session_limit_reached` (over 5 concurrent
requests per account; finishes when a running request ends), `503
upstream_saturated` / `upstream_busy` (retry after the `Retry-After` seconds —
passes get extra retries), `502 upstream_error` ("Retry. Failed requests do not
count against your allowance").

PERMANENT REJECTION (fix the request or the key first): `401 missing_api_key` /
`invalid_api_key`, `400 invalid_json` / `invalid_messages`, `400
context_length_exceeded` (over the 198K window), `400 invalid_max_tokens`
(max_tokens over 64K), `404 model_not_found` (only one model id exists),
`413 body_too_large` (over 4 MB).

The primary routing signal is the quota family: an account whose 100M-token
grant is spent is refused until 00:00 UTC — and for a free account the grant is
one-time at sign-up and does not refill, so the refusal is permanent for that
account until a pass is bought.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` `missing_api_key` / `invalid_api_key` | The key is missing or wrong. Observed live on `GET /v1/models`, `POST /v1/chat/completions` and `POST /v1/systemone`. The platform documents both codes for 401: "The key is missing or wrong." | Error (PERMANENT REJECTION) | Send `Authorization: Bearer hms-…`. "Sign in to rotate the key if you lost it." | Live probes 2026-12-14 `/tmp/mcp-docs/probes/hms.txt` · `https://100milionseek.top/docs` (fetched 2026-12-14; Errors table) |
| `400` `invalid_json` / `invalid_messages` | "The request body is not valid." | Error (PERMANENT REJECTION) | "Check the JSON and the messages array." | `https://100milionseek.top/docs` (fetched 2026-12-14; Errors table) |
| `400` `context_length_exceeded` | "The input is longer than the context window." The window is 198K tokens (context_length 198000 on the live status feed). | Error (PERMANENT REJECTION) | "Shorten the conversation or drop old messages." The refusal happens "before it reaches the model" — no tokens are spent. | `https://100milionseek.top/docs` (fetched 2026-12-14; Size limits, Errors table) · `https://100milionseek.top/api/status` (fetched 2026-12-14; `model.context_length`) |
| `400` `invalid_max_tokens` | `max_tokens` is over 64K — the model's maximum output (max_output_tokens 65536 on the live status feed). | Error (PERMANENT REJECTION) | Clamp `max_tokens` to ≤ 65536. | `https://100milionseek.top/docs` (fetched 2026-12-14; Size limits, Errors table) · `https://100milionseek.top/api/status` (fetched 2026-12-14; `model.max_output_tokens`) |
| `404` `model_not_found` | "Unknown model." Only one chat model exists: `deepseek-v4.1-flash-free` (plus the judge model `jev-1.13-free` on `/v1/systemone`). Observed body on an unknown route: `{"error":{"message":"Unknown endpoint.","type":"not_found_error","code":"not_found"}}`. | Error (PERMANENT REJECTION) | "Use `deepseek-v4.1-flash-free`." | `https://100milionseek.top/docs` (fetched 2026-12-14; Errors table) · live probes 2026-12-14 `/tmp/mcp-docs/probes/hms.txt` (`POST /v1/responses` → 404; `GET /v1/nope` → 404) |
| `413` `body_too_large` | "The body is larger than 4 MB." | Error (PERMANENT REJECTION) | "Send less text per request." | `https://100milionseek.top/docs` (fetched 2026-12-14; Size limits, Errors table) |
| `429` `daily_quota_exceeded` | The allowance is used up. Verbatim body: `{"error":{"message":"You have used today's 100,000,000 tokens. The allowance resets at 2026-11-13T00:00:00.000Z (00:00 UTC).","type":"rate_limit_error","code":"daily_quota_exceeded","limit":100000000,"used":100000412,"reset_at":"2026-11-13T00:00:00.000Z","retry_after_s":30512}}` with `Retry-After: 30512` and `x-quota-remaining: 0`. | Error (TRANSIENT OVERLOAD on the daily window — but PERMANENT for a spent free grant) | "Wait until the time in `reset_at` (00:00 UTC)." On a free account the 100M grant is one-time at sign-up and does not refill, so the refusal only ends when a pass supplies a fresh daily allowance. A request already running when the allowance runs out "is allowed to finish." | `https://100milionseek.top/docs` (fetched 2026-12-14; Daily allowance, Errors table) · `https://100milionseek.top/` (fetched 2026-12-14; "Free plan update" notice) |
| `429` `session_limit_reached` | "Too many requests from your account at once" — more than 5 concurrent requests per account. | Error (TRANSIENT OVERLOAD) | "Wait for a running request to finish." The account's concurrency is a hard 5 — pool wider than that and the extra calls are refused, not queued. | `https://100milionseek.top/docs` (fetched 2026-12-14; Parallel requests, Errors table) · `https://100milionseek.top/api/status` (fetched 2026-12-14; `allowance.session_limit: 5`) |
| `503` `upstream_saturated` / `upstream_busy` | "The service is at full capacity." | Error (TRANSIENT OVERLOAD) | "Retry after the `Retry-After` seconds." Paid passes from Priority up carry one extra retry when busy; when the service is busy, free traffic is slowed (QoS) while pass traffic keeps full speed. | `https://100milionseek.top/docs` (fetched 2026-12-14; Errors table, Speed) · `https://100milionseek.top/pricing` (fetched 2026-12-14; "Extra retries when busy") · `https://100milionseek.top/oss` (fetched 2026-12-14) |
| `502` `upstream_error` | "The model failed to answer." | Error (TRANSIENT OVERLOAD — upstream failure) | "Retry." Importantly, "Failed requests do not count against your allowance" — a retry costs no tokens. | `https://100milionseek.top/docs` (fetched 2026-12-14; Errors table) |
| Per-minute rate refusal (status not published) | Every tier has a requests-per-minute limit (Free 5, Boost 8, Priority 10, Priority+ 15, Priority++ 30). The docs' error table lists only the two named 429 codes; the code a per-minute refusal carries is not published. | Error (limit-shaped) | Pace calls to the tier's per-minute value; treat a refusal without `daily_quota_exceeded`/`session_limit_reached` in the body as the per-minute limit and wait. | `https://100milionseek.top/pricing` (fetched 2026-12-14; tier table) — codes not published on `/docs` |

## Not established

- **The body of a per-minute rate refusal** (Free tier is 5 rpm; the tier table publishes the numbers, but no per-minute error body or code is documented). Checked: `https://100milionseek.top/docs` (Errors table has only the two 429 codes), `/pricing`, `/` FAQ.
- **A documented `408`, `409`, `500`, `504` or auth-shape variant for `/v1/systemone`** — the docs error table is the complete published catalogue and lists none. Checked: `/docs` in full, `/api/status` field list.
- **The exact retry policy on `502`** — "Retry." is the whole documented guidance: no count, backoff or jitter is published. Checked: `/docs` (Errors table).
- **Whether `429 session_limit_reached` carries `Retry-After`** — the docs show `Retry-After` only on the daily-quota example. Checked: `/docs` (the 429 example body) — not published for the session code.
- **Any per-key variant of the limits** — the status feed reports internal `per_key_limit`/`per_key` upstream stats, but no user-facing per-key limits are documented. Checked: `/api/status` (upstream block), `/docs`, `/pricing`.