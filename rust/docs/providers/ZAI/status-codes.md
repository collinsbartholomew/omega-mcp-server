# ZAI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Z.ai uses the same two-layer scheme as its China sibling ZHIPU: "the response code
consists of two parts: the outer layer is the HTTP status code, and the inner
layer is the business error code defined by Z.AI in the response body". The status
alone is not sufficient to classify — `429` covers fifteen distinct business codes
from a platform overload to an expired enterprise plan, and `400` covers both a
parameter typo and a content-safety block.

TRANSIENT OVERLOAD (retry with backoff and jitter): business codes `1302`, `1305`,
and HTTP `500` when the inner code is `1200`/`1230`/`1234`.
PERMANENT REJECTION (correct the request or credentials first): `1000`–`1005`,
`1113`, `1210`–`1215`, `1220`–`1222`, `1261`, `1301`, and every quota/subscription
`429` from `1308` to `1321`.

Z.ai-specific rule a router must honour: **in streaming (SSE) calls these business
codes are never returned** — "if the API terminates abnormally during inference,
the above error codes will not be returned. Instead, the reason for the exception
will be provided in the `finish_reason` parameter of the response body."

## Codes

| Status | Business code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `200` | — | Success. | Info | Nothing to correct. | `/tmp/cn-docs/zai-chat.txt` (`https://docs.z.ai/api-reference/llm/chat-completion.md`) |
| `401` | `1000` | Authentication Failed | Error (PERMANENT REJECTION, account-scope) | Check the credential. | `/tmp/cn-docs/zai-apicode.txt` (`https://docs.z.ai/api-reference/api-code.md`) |
| `401` | `1001` | `Authentication parameter not received in Header, unable to authenticate` | Error (PERMANENT REJECTION, account-scope) | Send the `Authorization` header. **Observed live** — this exact body is returned unauthenticated by `GET /models`, `POST /chat/completions` and `GET /nonexistent` on `https://api.z.ai/api/paas/v4`, matching the docs' curl example byte-for-byte. | `/tmp/cn-docs/zai-apicode.txt` (Error Example: `{"error":{"code":"1001","message":"Authentication parameter not received in Header, unable to authenticate"}}`) · 2026-12-14 probes `/tmp/cn-docs/probes/zai.txt` |
| `401` | `1003` | `Authentication Token expired, please regenerate/obtain` | Error (PERMANENT REJECTION, account-scope) | Regenerate/obtain a new token. | `/tmp/cn-docs/zai-apicode.txt` (1003) |
| `401` | `1005` | `Need Two-Factor Authentication` | Error (PERMANENT REJECTION, account-scope) | Complete the second-factor authentication. | `/tmp/cn-docs/zai-apicode.txt` (1005) |
| `403` | `1220` | `You do not have permission to access ${API_name}` | Error (PERMANENT REJECTION, account-scope) | Request access to that API. | `/tmp/cn-docs/zai-apicode.txt` (1220) |
| `400` | `1210` | `Invalid API parameter, please check the documentation.` | Error (PERMANENT REJECTION) | Fix the parameters per the documentation. | `/tmp/cn-docs/zai-apicode.txt` (1210) |
| `400` | `1211` | `Unknown Model, please check the model code.` | Error (PERMANENT REJECTION, model-scope) | Check the model id. | `/tmp/cn-docs/zai-apicode.txt` (1211) |
| `400` | `1212` | `Current model does not support \`${method}\` call method` | Error (PERMANENT REJECTION, model-scope) | Use a call method the model supports. | `/tmp/cn-docs/zai-apicode.txt` (1212) |
| `400` | `1213` | `Parameter \`${field}\` was not received.` | Error (PERMANENT REJECTION) | Supply the field. | `/tmp/cn-docs/zai-apicode.txt` (1213) |
| `400` | `1214` | `Parameter \`${field}\` is invalid. Please check the documentation.` | Error (PERMANENT REJECTION) | Fix the field. | `/tmp/cn-docs/zai-apicode.txt` (1214) |
| `400` | `1215` | `\`${field1}\` and `\`${field2}\`` cannot be set simultaneously, please check the documentation` | Error (PERMANENT REJECTION) | Send only one of the two. | `/tmp/cn-docs/zai-apicode.txt` (1215) |
| `400` | `1221` | `API \`${API_name}\` has been taken offline` | Error (PERMANENT REJECTION — a dated deprecation) | Migrate off that API. | `/tmp/cn-docs/zai-apicode.txt` (1221) |
| `400` | `1222` | `API \`${API_name}\` does not exist` | Error (PERMANENT REJECTION) | Fix the API name. | `/tmp/cn-docs/zai-apicode.txt` (1222) |
| `400` | `1261` | `Prompt too long` | Error (PERMANENT REJECTION) | Shorten the prompt or switch to a larger-context model. | `/tmp/cn-docs/zai-apicode.txt` (1261) |
| `400` | `1301` | `System detected potentially unsafe or sensitive content in input or generation. Please avoid using prompts that may generate sensitive content. Thank you for your cooperation.` | Error (PERMANENT REJECTION, policy-scope) | Reword. Note the message covers input **or generation**, so the output can trip it and a retry of identical content re-fails. | `/tmp/cn-docs/zai-apicode.txt` (1301) |
| `429` | `1113` | `Insufficient balance or no resource package. Please recharge.` | Error (PERMANENT REJECTION, account-scope) | Recharge or acquire a resource package. | `/tmp/cn-docs/zai-apicode.txt` (1113) |
| `429` | `1302` | `Rate limit reached for requests` | Error (TRANSIENT OVERLOAD — bench it) | Reduce concurrency, add a request queue/pool, avoid flood-peak bursts and fixed-interval high-frequency retries; raise the plan/benefit tier where applicable. | `/tmp/cn-docs/zai-apicode.txt` (1302) · `/tmp/cn-docs/zai-usagepolicy.txt` (`https://docs.z.ai/devpack/usage-policy.md`, Rate Limits) |
| `429` | `1305` | `The service may be temporarily overloaded, please try again later` | Error (TRANSIENT OVERLOAD, platform-side) | Retry later with an increased interval; degrade or defer when the business allows. Z.ai's sibling documentation classes this as platform service overload, unrelated to any single account's behaviour. | `/tmp/cn-docs/zai-apicode.txt` (1305) |
| `429` | `1308` | `Usage limit reached for \`{number}\` \`{unit}\`. Your limit will reset at \`{next_flush_time}\`` | Error (PERMANENT REJECTION until the stated reset) | Wait until `{next_flush_time}` or upgrade. The message carries the reset, so the retry can be scheduled. | `/tmp/cn-docs/zai-apicode.txt` (1308) |
| `429` | `1309` | `Your GLM Coding Plan package has expired and is temporarily unavailable. You can resume using it after renewing the subscription on the official website. https://z.ai/subscribe` | Error (PERMANENT REJECTION, account-scope) | Renew the subscription. | `/tmp/cn-docs/zai-apicode.txt` (1309) |
| `429` | `1310` | `Weekly/Monthly Limit Exhausted. Your limit will reset at \`{next_flush_time}\`` | Error (PERMANENT REJECTION until reset) | Wait for the reset or upgrade. | `/tmp/cn-docs/zai-apicode.txt` (1310) |
| `429` | `1311` | `Your current subscription plan does not yet include access to \`${model_name}\`` | Error (PERMANENT REJECTION, plan-scope) | Upgrade or switch model. | `/tmp/cn-docs/zai-apicode.txt` (1311) |
| `429` | `1313` | `Your account's current usage pattern does not comply with the Fair Usage Policy, and your request frequency has been limited. For details, please refer to the Subscription Service Agreement. To restore access, please submit a request.` | Error (PERMANENT REJECTION until an appeal is granted) | Submit the appeal request; a backoff will not help. | `/tmp/cn-docs/zai-apicode.txt` (1313) |
| `429` | `1314` | `Your enterprise package has expired. Please contact your enterprise administrator.` | Error (PERMANENT REJECTION, account-scope) | Contact the enterprise administrator. | `/tmp/cn-docs/zai-apicode.txt` (1314) |
| `429` | `1315` | `This API Key is limited to enterprise coding package scenarios. Please go to the official website to replace the API Key of the corresponding product type.` | Error (PERMANENT REJECTION, key-scope) | Replace the key with one of the matching product type. | `/tmp/cn-docs/zai-apicode.txt` (1315) |
| `429` | `1316` | `Usage limit reached for the past 5 hours. Insufficient balance for extra usage. Resets at \`{next_flush_time}\`.` | Error (PERMANENT REJECTION until reset or top-up) | Wait for the reset or top up so extra usage can be billed. | `/tmp/cn-docs/zai-apicode.txt` (1316) |
| `429` | `1317` | `Usage limit reached for the past 7 days. Insufficient balance for extra usage. Resets at \`{next_flush_time}\`.` | Error (PERMANENT REJECTION until reset or top-up) | Same on the weekly window. | `/tmp/cn-docs/zai-apicode.txt` (1317) |
| `429` | `1318` | `Usage limit reached for the past 5 hours. Extra usage is not available due to monthly spend limit. Resets at \`{next_flush_time}\`.` | Error (PERMANENT REJECTION, admin-scope) | Ask the administrator to raise the monthly spend limit. | `/tmp/cn-docs/zai-apicode.txt` (1318) |
| `429` | `1319` | `Usage limit reached for the past 7 days. Extra usage is not available due to monthly spend limit. Resets at \`{next_flush_time}\`.` | Error (PERMANENT REJECTION, admin-scope) | Same on the weekly window. | `/tmp/cn-docs/zai-apicode.txt` (1319) |
| `429` | `1320` | `Usage limit reached for the past 5 hours. Extra usage is not available due to monthly spend limit. Resets at \`{next_flush_time}\`.` | Error (PERMANENT REJECTION, admin-scope) | Ask the administrator to raise the monthly spend limit. Note Z.ai's English table repeats the same sentence for `1320` and `1321` with the 5-hour and 7-day prefix, whereas ZHIPU's Chinese original distinguishes enterprise-level monthly spend for `1320`/`1321` from sub-account monthly spend for `1318`/`1319` — the distinction ZHIPU documents is the more informative one. | `/tmp/cn-docs/zai-apicode.txt` (1320) · `/tmp/cn-docs/zhipu-apicode.txt` (1318–1321) |
| `429` | `1321` | `Usage limit reached for the past 7 days. Extra usage is not available due to monthly spend limit. Resets at \`{next_flush_time}\`.` | Error (PERMANENT REJECTION, admin-scope) | Same on the weekly window; see the `1320` note on the enterprise-vs-sub-account distinction. | `/tmp/cn-docs/zai-apicode.txt` (1321) |
| `500` | — (no business code) | `Internal Error` | Error (TRANSIENT OVERLOAD) | Retry later; contact support if persistent. | `/tmp/cn-docs/zai-apicode.txt` (row with business code `-`) |
| `500` | `1200` | `API Call Error` | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/zai-apicode.txt` (1200) |
| `500` | `1230` | `API call process error` | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/zai-apicode.txt` (1230) |
| `500` | `1234` | `Network error, error id: \`${error_id}\`, please try again later` | Error (TRANSIENT OVERLOAD) | Retry; if persistent contact support **with the `${error_id}`**. | `/tmp/cn-docs/zai-apicode.txt` (1234) |
| streaming | (no error code) | The abnormal reason is returned in the response body's `finish_reason` parameter | Warning (a mid-stream failure with no status and no code) | A mid-stream termination has **no HTTP status and no error code**: read `finish_reason` on the terminal chunk. Any router classifying only on status will record a truncated answer as a success. | `/tmp/cn-docs/zai-apicode.txt` (Note after the curl example) |

## Not established

- **Any HTTP status other than 200/400/401/403/429/500.** The business-code table maps only these six. Checked: the whole of `/tmp/cn-docs/zai-apicode.txt` — every row's HTTP column is one of 400/401/403/429/500; no `404`, `409`, `413`, `422`, `502`, `503` or `504` appears.
- **Whether a `429` or `500` carries `Retry-After` or rate-limit headers.** Not documented; the only header observed live was `X-Request-ID` on the POST path. Checked: `/tmp/cn-docs/zai-apicode.txt`, `/tmp/cn-docs/zai-usagepolicy.txt`, and `/tmp/cn-docs/probes/zai.txt`.
- **Numeric concurrency values** for any plan tier. The usage-policy page gives concurrency as recommended *project counts* (Lite 1, Pro 1–2, Max 2+) and defers to the console; no request-concurrency number is published. Checked: `/tmp/cn-docs/zai-usagepolicy.txt`.
- **The `finish_reason` values used for abnormal streaming termination.** The error page refers to the parameter description without enumerating values. Checked: `/tmp/cn-docs/zai-apicode.txt`.
- **Whether Z.ai's per-model concurrency table** (the sibling ZHIPU page splits general / image-video / embedding / realtime audio-video models) has an international equivalent with numbers. The `rate-limit.md` page redirects to a logged-in console page. Checked: `/tmp/cn-docs/zai-ratelimit.txt` (redirect target `https://z.ai/manage-apikey/rate-limits`), `/tmp/cn-docs/zai-usagepolicy.txt`.
- **Whether codes in the gaps of the 1000–1321 range exist** (e.g. 1002, 1004, 1006–1112, 1114–1199, 1201–1209, 1216–1219, 1223–1229, 1231–1233, 1235–1260, 1262–1300, 1303, 1304, 1306, 1307, 1312). Checked: the whole table in `/tmp/cn-docs/zai-apicode.txt`.
- **Whether `open.z.ai` (the host in the docs' own curl example) serves the API.** It does not resolve from this host. Checked: 2026-12-14 probe `/tmp/cn-docs/probes/zai.txt` (`<urlopen error [Errno -2] Name or service not known>`).