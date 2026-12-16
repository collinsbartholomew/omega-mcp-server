# STEPFUN — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

StepFun documents **eight HTTP statuses plus three organization-credit codes**, and
explicitly splits errors into two kinds: "Stepfun API exposes two kinds of errors:
**HTTP-level errors** and **Model-level errors**." The model-level kind is not a
status at all — it is the `finish_reason` field, which a router must read
separately.

TRANSIENT OVERLOAD: `429`, `500`, `503`, `504`, and the "wait briefly and retry"
guidance StepFun attaches to all three.
PERMANENT REJECTION: `400`, `401`, `402`, `404`, `451`.
Note `402` is a balance problem delivered as a rejection, not a limit.

## HTTP-level errors

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | "The request exceeded parameter constraints. Revisit the API docs and validate the request. If you accept UGC input, validate user input against Stepfun's limits before sending it." The Chinese catalogue lists five causes: 1. the image cannot be downloaded; 2. the image count exceeds the limit; 3. the model does not support video input; 4. the model does not exist or there is no permission; 5. an invalid parameter value. | Error (PERMANENT REJECTION) | "请参照文档正确传递参数信息" — pass parameters correctly per the docs. For UGC input, validate against StepFun's limits **before** sending. | `/tmp/cn-docs/sfun-exc.txt` (`https://platform.stepfun.ai/docs/en/guides/developer/exception`) · `/tmp/cn-docs/sfun-err-zh.txt` (`https://platform.stepfun.com/docs/zh/api-reference/error-codes`) |
| `401` | "Authentication failed, often due to an incorrect API key. Double-check the key. If the issue persists, contact support for help." — `认证无效`. | Error (PERMANENT REJECTION, account-scope) | "确保使用正确的 API 密钥" — ensure the correct API key is used. **Observed live**: `GET /models` and `POST /chat/completions` without a key both returned `401` with `{"error":{"message":"Incorrect API key provided","type":"invalid_api_key"}}`. | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` · 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `402` | "Your balance is insufficient for this call. Recharge on the Stepfun console to resume requests." — `余额不足`. | Error (PERMANENT REJECTION, account-scope) | "确保账户里面有足够余额" — ensure the account has enough balance. This is the only provider in this set where a payment problem is delivered as a clean `402` rather than a `403`/`429` hybrid. | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `404` | "The request path is incorrect and the resource cannot be found. Verify the path against the docs (including **casing and special characters**). If it still fails, review the documented resource structure. Contact support if you need further help." | Error (PERMANENT REJECTION, route-scope) | "请参照文档修复请求路径信息". Note the docs call out casing and special characters specifically. **Observed live**: an unknown path returns `404` with an **empty body** (header `Server: volcalb`). | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` · 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `429` | "You exceeded the allowed request rate. Retry after a delay. If that is not enough, **recharge to raise your rate limit**. For higher limits beyond recharge, contact us." — `请求的资源超限，可能原因是您发送请求太快，超过了速率限制`. | Error (TRANSIENT OVERLOAD — bench it) | "请稍候重试您的请求" — retry after a delay. StepFun is explicit that the first remedy is **payment**, and that further increases need a support request — so a 429 is not purely a pacing problem here. | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `451` | "The request or model response failed a safety check. **Add safety review upstream** so users get early feedback about problematic content." — `请求内容或者响应内容未审核通过`. | Error (PERMANENT REJECTION, policy-scope) | "修改请求信息后再重试" — modify the request and retry. `451` is an unusual choice (the HTTP "Unavailable For Legal Reasons" status used here for content moderation) and the docs' remedy is upstream filtering, not retry. | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `500` | "A server-side issue occurred. Wait briefly and retry. If repeated retries fail, contact us to investigate." — `我们服务器上的问题`. | Error (TRANSIENT OVERLOAD) | "稍等片刻后重试请求，如果问题仍然存在，请联系我们". | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `503` | "目前服务器负载过高" — the server is currently overloaded. (The English page groups it with 500/504.) | Error (TRANSIENT OVERLOAD — bench it) | "请稍候重试您的请求". | `/tmp/cn-docs/sfun-err-zh.txt` · `/tmp/cn-docs/sfun-exc.txt` |
| `504` | Grouped with 500/503 on the English page as "a server-side issue occurred. Wait briefly and retry." | Error (TRANSIENT OVERLOAD) | Wait briefly and retry. | `/tmp/cn-docs/sfun-exc.txt` |

## Organization-credit error codes

The docs note these appear "使用**组织空间**的 API Key 调用时，组织资金池不足或达到额度上限" (when calling with an organization-space API key and the organization's fund pool is insufficient or its quota ceiling is reached) and, critically: "**其中两种情况的错误码与速率限制相同，请以错误标识区分**" (two of them share the status code with rate limiting, so distinguish them **by the error identifier**).

| Status | 错误标识 (error identifier) | 原因 (cause) | 解决方案 (remedy) | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|---|
| `402` | `insufficient_credit` | 组织资金池（自有余额与授信剩余）不足 — the organization's fund pool (own balance plus remaining credit) is insufficient. | 由主账号充值或还款 — the primary account recharges or repays. | Error (PERMANENT REJECTION, account-scope) | Top up or repay via the primary account. **This is a `402` that shares its status with a plain balance error but has a different identifier and a different actor** — the primary account, not the caller. | `/tmp/cn-docs/sfun-err-zh.txt` (组织额度相关错误码) |
| `429` | `project_credit_limit_exceeded` | 项目达到当期 Credit 上限 — the project reached its current-period Credit ceiling. | 由主账号调高项目上限，或等待下月 1 号重置 — the primary account raises the project ceiling, or wait for the reset on the **1st of next month**. | Error (PERMANENT REJECTION until reset or ceiling raise) | Raise the project ceiling or wait for the 1st. Because this shares HTTP `429` with rate limiting, a caller that classifies on status alone will mis-diagnose a quota as overload and back off pointlessly. | `/tmp/cn-docs/sfun-err-zh.txt` |
| `429` | `member_project_credit_limit_exceeded` | 成员在该项目内达到当期 Credit 上限 — the member reached their Credit ceiling within the project. | 由主账号调高该成员的上限，或等待下月 1 号重置 — the primary account raises that member's ceiling, or wait for the 1st. | Error (PERMANENT REJECTION until reset or ceiling raise) | Same as above, scoped to a member. Two of the three org codes are 429s, which is exactly why the docs warn to use the identifier. | `/tmp/cn-docs/sfun-err-zh.txt` |

## Model-level errors (not statuses)

| Signal | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `finish_reason: "stop"` | 正常完成 — normal completion. | Info | "Process the message as-is." | `/tmp/cn-docs/sfun-exc.txt` (Model-level errors) |
| `finish_reason: "length"` | `length` — output was cut off by `max_tokens`. | Warning | Handle as truncation; the docs list it as a model-level error to react to. | `/tmp/cn-docs/sfun-exc.txt` |
| `finish_reason: "content_filter"` | `content_filter` — the response failed a safety check. | Error (policy-scope, delivered in a 200) | "Add a safety layer earlier so users see the issue sooner." Note this arrives **inside a 200**, so a status-only classifier records a blocked response as success. | `/tmp/cn-docs/sfun-exc.txt` |
| `finish_reason: "tool_calls"` | `tool_calls` — the model wants to call a function. | Info | "Execute it and pass the result into the next request." | `/tmp/cn-docs/sfun-exc.txt` |
| streaming `finish_reason` | "For streaming requests, generation can end mid-stream. **Inspect the `finish_reason` on each chunk** and react accordingly." | Warning | A mid-stream termination has **no HTTP status**; the terminal chunk's `finish_reason` is the only signal. The docs give a skeleton that branches on `"stop"` and `"content_filter"` per choice. | `/tmp/cn-docs/sfun-exc.txt` (Handling streaming responses) |

## Observed live

| Status | Body | Meaning | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error":{"message":"Incorrect API key provided","type":"invalid_api_key"}}` (header `Server: volcalb`) | No key on `GET /models` and `POST /chat/completions`. Note the response also carried `X-Upstream-Latency: 0`. | Supply the key. The envelope is OpenAI-shaped with `type` but **no `param` and no `code`**. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `404` | **empty body** | Unknown path. | Fix the path; there is no JSON to parse. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |

## Not established

- **Any verbatim message string.** StepFun publishes cause and remedy prose, not message text; the only observed strings are the live `Incorrect API key provided` and the bare `余额不足`/`认证无效` cause labels. Checked: `/tmp/cn-docs/sfun-exc.txt`, `/tmp/cn-docs/sfun-err-zh.txt`, the probes.
- **The envelope shape on the MaaS path** (no error JSON is published for the Chinese catalogue). Checked: `/tmp/cn-docs/sfun-err-zh.txt`.
- **Whether a `429` or `503` carries `Retry-After` or rate-limit headers.** Not documented; the only headers observed were `Server: volcalb` and `X-Upstream-Latency: 0`. Checked: both doc pages and the probes.
- **Whether `451` is used for the request side, the response side, or both.** The English text says "The request **or model response** failed a safety check" without separating them. Checked: `/tmp/cn-docs/sfun-exc.txt`.
- **Any status beyond 400/401/402/404/429/451/500/503/504** (e.g. `403`, `409`, `413`, `422`, `529`). Checked: both catalogues.
- **Whether the organization-credit codes appear on the pay-as-you-go path.** The docs scope them to organization-space keys. Checked: `/tmp/cn-docs/sfun-err-zh.txt`.
- **The exact reset time for `project_credit_limit_exceeded`** ("下月 1 号" = the 1st of next month, but no time zone is given). Checked: `/tmp/cn-docs/sfun-err-zh.txt`.