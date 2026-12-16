# MOONSHOTINTL — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD (retry with backoff and jitter, small attempt limit, honour
`Retry-After`): `429` **only when `error.type` is `engine_overloaded_error` or
`rate_limit_reached_error`**, `499`, `500`, `503`, `504`, connection failures.
PERMANENT REJECTION (correct the request or credentials first): `400`, `401`,
`403`, `404`, and `429` **when `error.type` is `exceeded_current_quota_error`** —
the international docs give the same instruction as the CN site: read `error.type`
first, because the status alone is ambiguous.

The international platform (`platform.kimi.ai`, API at `https://api.moonshot.ai/v1`)
publishes the **same** error catalogue as the China site, with two host-specific
differences recorded below.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. Streaming: Chat Completions ends with `data: [DONE]`; the Anthropic-compatible Messages API ends with `message_delta` (`stop_reason`) then `message_stop`. Failures come back as `4xx`/`5xx` with a JSON `{"error":{"type":…,"message":…}}` body. | Info | Nothing to correct; parse per protocol. | `/tmp/cn-docs/moonshotintl-errors.txt` (`https://platform.kimi.ai/docs/api/errors`, envelope example) |
| `400` | **Bad Request** — invalid request format, missing required parameter, invalid parameter type, or content-safety rejection. Documented causes: input tokens at/over the context window; invalid `purpose` on file upload; file over 100 MB; zero-byte file; too many uploaded files. | Error (PERMANENT REJECTION) | Fix the body per the error message; do not retry unchanged. A `content_filter` may be the *output* being unsafe, not only the input. | `/tmp/cn-docs/moonshotintl-errors.txt` (400 block) |
| `401` | **Authentication Error** — key invalid/malformed, or no key supplied. The international page adds: "Keys issued on platform.kimi.ai are independent from keys issued on other regional Kimi platforms. Mixing keys across platforms returns 401." | Error (PERMANENT REJECTION, account-scope) | Check `Authorization: Bearer <key>` and that the key was issued by the same regional platform as the endpoint. **Observed live**: `GET /models` on `https://api.moonshot.ai/v1` returned `401` with `{"error":{"message":"Incorrect API key provided","type":"incorrect_api_key_error"}}`. | `/tmp/cn-docs/moonshotintl-errors.txt` (401 block, platform key isolation) · 2026-12-14 probe `/tmp/cn-docs/probes/kimi.txt` |
| `403` | **Permission Error** — the API is not open to this account; the caller tried to read another user's info; **or the calling IP is not in the organization's allowlist** (the international page marks this one as "common on the international platform"). | Error (PERMANENT REJECTION, account-scope) | Ask an organization admin to open the API or allowlist the IP. No client-side fix. | `/tmp/cn-docs/moonshotintl-errors.txt` (403 block — the IP-allowlist row is the international-specific entry) |
| `404` | **Resource Not Found** — model not found, or the account has no permission for it. A separate gateway-shaped `404` exists for unknown routes: `api.moonshot.ai` answered `{"code":5,"error":"url.not_found","message":"没找到对象","method":"POST","scode":"0x5","status":false,"ua":"…","url":"…"}` — note the gateway envelope is Chinese even on the international host. | Error (PERMANENT REJECTION, model-scope) | Check the model spelling and the account tier; confirm the base URL is `https://api.moonshot.ai/v1` and not the CN host. | `/tmp/cn-docs/moonshotintl-errors.txt` (404 block) · 2026-12-14 probe `/tmp/cn-docs/probes/kimi.txt` |
| `429` | **Rate Limit / Insufficient Quota** — three distinct causes separated by `error.type`, not status: `engine_overloaded_error` (node load), `rate_limit_reached_error` (organization concurrency / RPM / TPM / TPD), `exceeded_current_quota_error` (balance insufficient or account disabled, or token quota insufficient). | Error (PERMANENT REJECTION when `exceeded_current_quota_error`; TRANSIENT OVERLOAD when `engine_overloaded_error` or `rate_limit_reached_error`) | Read `error.type`. Node overload → wait per `Retry-After`, reduce concurrency, exponential backoff (topping up or upgrading the tier does **not** clear it). Org limit → reduce frequency or upgrade the tier. Quota → top up. | `/tmp/cn-docs/moonshotintl-errors.txt` (429 block, 4 `rate_limit_reached_error` rows) |
| `499` | **`client_closed_request`** — client disconnected before the server responded; typical when a proxy cuts a stream or the user cancels. | Warning / Error (client-side; server work may continue) | Check KeepAlive and timeout settings; treat partial output as partial. | `/tmp/cn-docs/moonshotintl-errors.txt` (499 row) |
| `500` | **Internal Server Error** — types `server_error` / `unexpected_output`. | Error (TRANSIENT OVERLOAD) | Retry later; if persistent, contact support **with the `request_id`**. | `/tmp/cn-docs/moonshotintl-errors.txt` (500 row, Troubleshooting Tips) |
| `503` | **Server Unavailable** — temporarily unavailable, usually node scaling or maintenance. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/moonshotintl-errors.txt` (503 row) |
| `504` | **504 Gateway Time-out** — no response from the server for **900 seconds**; the gateway returns an **HTML** timeout page rather than the JSON envelope. Common with long non-streaming requests. | Error (TRANSIENT OVERLOAD; 900 seconds of work already consumed) | Switch to streaming (`stream: true`) — the docs' own recommendation for this exact failure. | `/tmp/cn-docs/moonshotintl-errors.txt` (504 row) |

## Not established

- **Any status outside 200/400/401/403/404/429/499/500/503/504.** Checked: the full international Common Error Codes page (`/tmp/cn-docs/moonshotintl-errors.txt`) — the error list is exactly these; no `402`/`405`/`408`/`413`/`418`/`422`/`529` row appears.
- **The verbatim body of `400/403/404/429/499/500/503/504`.** Only status + one-line English cause are published; no example JSON bodies. Checked: the whole error page; the 2026-12-14 probe reached only `401` and `404` (`/tmp/cn-docs/probes/kimi.txt`).
- **Whether a `429` on the international inference path carries `Retry-After`, and whether it carries `X-RateLimit-*` headers.** The `X-RateLimit-Limit / X-RateLimit-Remaining / X-RateLimit-Reset` trio is documented only for the web-search endpoints on the limits page; the troubleshooting text refers to `Retry-After` without showing it. Checked: `/tmp/cn-docs/moonshotintl-limits.txt`, `/tmp/cn-docs/moonshotintl-errors.txt`, and the probe capture (401 responses carried no rate-limit headers).
- **Whether the international site's 504 HTML page differs from the CN one.** Not stated. Checked: the 504 rows on both sites.
- **Whether the international platform has any additional region-specific status** (for example an egress/geo-restriction code). The only regional note is the IP-allowlist 403. Checked: the full international error page.
- **Whether `api.moonshot.ai` and `api.kimi.ai` differ in behaviour.** The Kimi Code international host is `api.kimi.ai`; the Open Platform international host is `api.moonshot.ai`. Only the latter was probed. Checked: 2026-12-14 probe `/tmp/cn-docs/probes/kimi.txt`.
- **Whether the international tier table is enforced in USD or local currency.** The table's column is literally "Cumulative Recharge Amount" with `$` values. Checked: `/tmp/cn-docs/moonshotintl-limits.txt`.