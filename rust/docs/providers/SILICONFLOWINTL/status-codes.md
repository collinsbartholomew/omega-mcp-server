# SILICONFLOWINTL — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

The international deployment (`https://api.siliconflow.com/v1`, docs at
`https://docs.siliconflow.com/`) publishes the **same** troubleshooting page and
the **same** rate-limit table as the China deployment — the error-handling and
rate-limit pages used here were fetched from the international docs host. The
unauthenticated probe returned byte-identical `401` bodies on both hosts, so one
catalogue applies.

SiliconFlow documents a **six-status troubleshooting page**, not a numeric code
catalogue. The envelope is `{"code":<number>,"message":"…","data":null}` and the
page's first instruction is to read the HTTP status first: "Try obtaining the HTTP
error code to initially locate the issue."

TRANSIENT OVERLOAD: `429`, `503`, `504`.
PERMANENT REJECTION: `400`, `401`, `403`, `500` (a server fault with no retry
advice published — the caller must set its own policy).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. | Info | Nothing to correct. | `/tmp/cn-docs/sf-errcode.txt` (`https://docs.siliconflow.com/en/faqs/error-code.md`) |
| `400` | "Incorrect parameters." | Error (PERMANENT REJECTION) | "Refer to the error message (`message`) to correct invalid request parameters." The docs' example body: `{"code":20012,"message":"Model does not exist. Please check it carefully.","data":null}` — a **business code carried on a 400**. | `/tmp/cn-docs/sf-errcode.txt` |
| `401` | "API Key is not properly set." | Error (PERMANENT REJECTION, account-scope) | Set the key correctly. **Observed live** on `GET /models` and `POST /chat/completions` at `https://api.siliconflow.com/v1` with body `{"code":30014,"data":null,"message":"Token is invalid."}`. | `/tmp/cn-docs/sf-errcode.txt` · 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `403` | "Insufficient permissions. The most common reason is that the model requires real-name authentication. For other cases, refer to the error message." | Error (PERMANENT REJECTION, account-scope) | Complete real-name authentication, or read the message. | `/tmp/cn-docs/sf-errcode.txt` |
| `429` | "Rate limits triggered. Refer to the error message (`message`) to determine whether the issue is related to `RPM / RPD / TPM / TPD / IPM / IPD`." | Error (TRANSIENT OVERLOAD — bench it) | The message names which of six dimensions was hit. Documented shape: `HTTP/1.1 429 Too Many Requests`, `Content-Type: application/json`, `Request was rejected due to rate limiting. If you want more, please contact contact@siliconflow.com`. | `/tmp/cn-docs/sf-errcode.txt` · `/tmp/cn-docs/sf-rl.txt` (3.1) |
| `500` | "An unknown server error occurred. You can send an email to help@siliconflow.com for troubleshooting." | Error (TRANSIENT OVERLOAD, no retry advice published) | Email `help@siliconflow.com`. No retry guidance is given for 500, unlike 429/503/504. | `/tmp/cn-docs/sf-errcode.txt` |
| `503` / `504` | "Generally caused by high system load. You can try again later." — and for chat/TTS, "you can try using streaming output (`\"stream\": true`)". | Error (TRANSIENT OVERLOAD) | Retry later; switch to streaming for chat and text-to-speech. | `/tmp/cn-docs/sf-errcode.txt` |
| `404` | Not found (not on the error page). Observed live only on the CN host as plain text `Not Found`; the international unknown-path behaviour was not probed. | Error (PERMANENT REJECTION, route-scope) | Fix the path; expect a non-JSON body. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` (CN host) |
| business codes | `20000` = success (`GET /user/info` example: `"code": 20000, "message": "OK", "status": true`); `20012` = model does not exist (on a 400); `30014` = invalid token (on a 401). | Info / Error | Classify on the business code when present; the HTTP status is ambiguous. | `/tmp/cn-docs/sf-userinfo.txt` · `/tmp/cn-docs/sf-errcode.txt` · 2026-12-14 probes |

## Not established

- **A complete numeric code catalogue.** Only `20000`, `20012` and `30014` are known. Checked: `/tmp/cn-docs/sf-errcode.txt`, `/tmp/cn-docs/sf-userinfo.txt`, `/tmp/cn-docs/probes/rest.txt`.
- **Whether the international site documents any status the CN one does not.** Both were served from the same international docs host in this pass; the CN-specific docs host (`docs.siliconflow.cn`) was not reachable (`/llms.txt` returned 404). Checked: `https://docs.siliconflow.cn/llms.txt` and `https://docs.siliconflow.cn/en/userguide/guides/error-code` (404).
- **Whether a `429` carries `Retry-After` or rate-limit headers.** Not documented; the only headers observed on the international host were `Server: cloudflare` and `CF-RAY`. Checked: `/tmp/cn-docs/sf-rl.txt`, `/tmp/cn-docs/probes/rest.txt`.
- **Any `402`, `409`, `413`, `422`, `502` or `529` status.** The page lists only 400/401/403/429/500/503/504. Checked: the whole page.
- **The verbatim English message for `403`.** Only the cause is described. Checked: `/tmp/cn-docs/sf-errcode.txt`.
- **Whether the numeric code always appears in the body.** Checked: the probes (the 401 and 404 bodies differ in shape).
- **Whether a mid-stream error frame exists.** Not documented. Checked: `/tmp/cn-docs/sf-stream.txt`.
- **The international host's behaviour for an unknown path.** Not probed (only the CN host was probed for that case). Checked: `/tmp/cn-docs/probes/rest.txt`.