# SILICONFLOW — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

SiliconFlow publishes a **six-status troubleshooting page** (not a numeric code
catalogue) plus a numeric business code embedded in the body. The documented
envelope is `{"code":<number>,"message":"…","data":null}`, and the page's first
instruction is to read the **HTTP status first** and then the message: "Try
obtaining the HTTP error code to initially locate the issue… Using this
information, most issues can be located."

TRANSIENT OVERLOAD (retry with backoff and jitter): `429`, `503`, `504`.
PERMANENT REJECTION (correct the request or credentials first): `400`, `401`,
`403`, `500`.

Note that `500` is classified as a server fault but the docs give **no retry**
guidance for it — only an email address — so a caller must decide its own policy.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. | Info | Nothing to correct. | `/tmp/cn-docs/sf-errcode.txt` (`https://docs.siliconflow.com/en/faqs/error-code.md`) |
| `400` | "Incorrect parameters." — the request carries invalid parameters. | Error (PERMANENT REJECTION) | "Refer to the error message (`message`) to correct invalid request parameters." The docs' example body for a 400 is `{"code":20012,"message":"Model does not exist. Please check it carefully.","data":null}` — so **`20012` is a business code carried on a 400**, and the HTTP status alone does not identify the cause. | `/tmp/cn-docs/sf-errcode.txt` (common error codes list + the shell transcript showing `HTTP/1.1 400 Bad Request` with `{"code":20012,…}`) |
| `401` | "API Key is not properly set." | Error (PERMANENT REJECTION, account-scope) | Set the key correctly. **Observed live** on `GET /models`, `GET /user/info` and `POST /chat/completions` at both hosts, with body `{"code":30014,"data":null,"message":"Token is invalid."}` — a *third* business code (`30014`) on the 401 path, distinct from the docs' `20012` on the 400 path. | `/tmp/cn-docs/sf-errcode.txt` · 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `403` | "Insufficient permissions. The most common reason is that the model requires real-name authentication. For other cases, refer to the error message." | Error (PERMANENT REJECTION, account-scope) | Complete real-name authentication for the model, or read the message. The docs name **real-name verification** as the primary cause — a distinctive, non-obvious 403 cause that a router would otherwise mis-file as a key problem. | `/tmp/cn-docs/sf-errcode.txt` |
| `429` | "Rate limits triggered. Refer to the error message (`message`) to determine whether the issue is related to `RPM / RPD / TPM / TPD / IPM / IPD`." | Error (TRANSIENT OVERLOAD — bench it) | The message names **which of six dimensions** was hit, so the caller can pace the right one. The docs give the exact response shape: `HTTP/1.1 429 Too Many Requests`, `Content-Type: application/json`, `Request was rejected due to rate limiting. If you want more, please contact contact@siliconflow.com`. | `/tmp/cn-docs/sf-errcode.txt` · `/tmp/cn-docs/sf-rl.txt` (`https://docs.siliconflow.com/cn/userguide/rate-limits/rate-limit-and-upgradation`, 3.1) |
| `500` | "An unknown server error occurred. You can send an email to help@siliconflow.com for troubleshooting." | Error (TRANSIENT OVERLOAD, but the docs prescribe no retry) | Email support. Note the docs give **no retry advice** for 500 — unlike 429/503/504, where they do — so a caller must set its own policy here. Also note the two different support addresses: `contact@siliconflow.com` for rate limits, `help@siliconflow.com` for server errors. | `/tmp/cn-docs/sf-errcode.txt` · `/tmp/cn-docs/sf-rl.txt` |
| `503` / `504` | "Generally caused by high system load. You can try again later." — and, specifically: "For chat and text-to-speech requests, you can try using streaming output (`\"stream\": true`)." | Error (TRANSIENT OVERLOAD) | Retry later; for chat and TTS, switch to streaming as the documented mitigation. This is a concrete, endpoint-specific mitigation rather than a generic "retry". | `/tmp/cn-docs/sf-errcode.txt` |
| `404` | Not found (undocumented on the error page). **Observed live**: an unknown path returns `404` with the **plain-text** body `Not Found` — not JSON. | Error (PERMANENT REJECTION, route-scope) | Fix the path; a JSON parser will throw. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` (`GET /nonexistent`) |
| `20011`-family (business codes) | The numeric `code` field inside the body is a distinct identifier from the HTTP status: `20012` on a 400 ("Model does not exist. Please check it carefully."), `30014` on a 401 ("Token is invalid."), and `20000` as the success code (the `user/info` OpenAPI example shows `"code": 20000, "message": "OK", "status": true`). | Info / Error | Classify on the business code when present, because the HTTP status is ambiguous (`400` and `401` each carry more than one code). | `/tmp/cn-docs/sf-errcode.txt` (20012) · 2026-12-14 probes (30014) · `/tmp/cn-docs/sf-userinfo.txt` (20000) |

## Not established

- **A complete numeric code catalogue.** The error page names only `20012` (on a 400) and the probes yielded `30014` (on a 401) and `20000` (success). The page deliberately routes the reader to the HTTP status and the message instead. Checked: `/tmp/cn-docs/sf-errcode.txt`, `/tmp/cn-docs/sf-userinfo.txt`, `/tmp/cn-docs/probes/rest.txt`.
- **Whether a `429` body carries a `Retry-After` header or rate-limit headers.** Not documented; the only headers observed were none on the CN host and `Server: cloudflare` / `CF-RAY` on the international host. Checked: `/tmp/cn-docs/sf-rl.txt`, `/tmp/cn-docs/sf-errcode.txt`, `/tmp/cn-docs/probes/rest.txt`.
- **Any `402`, `409`, `413`, `422`, `502` or `529` status.** The error page lists only 400/401/403/429/500/503/504. Checked: the whole page.
- **The verbatim English message for a `403` real-name-verification failure.** Only the cause is described. Checked: `/tmp/cn-docs/sf-errcode.txt`.
- **Whether `429` is returned as HTTP 429 on every route.** Documented as the rate-limit status; not observable. Checked: `/tmp/cn-docs/sf-rl.txt`.
- **Whether the numeric `code` is always present** (the plain-text `Not Found` 404 shows at least one response without it). Checked: `/tmp/cn-docs/probes/rest.txt`.
- **Whether a mid-stream error frame exists.** Not documented. Checked: `/tmp/cn-docs/sf-stream.txt` (streaming mechanics only).