# ZHIPU — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Zhipu uses a **two-layer code**: an outer HTTP status and an inner business error
code in the response body ("the response code received when calling the Zhipu open
platform API consists of an outer HTTP status code and an inner business error
code defined in the response body, which provides a more specific error
description"). The status alone is therefore *not* sufficient to classify a Zhipu
failure — `429` covers six business codes from "you are being throttled" to "your
enterprise plan expired", and `400` covers both a parameter typo and a
content-safety block.

TRANSIENT OVERLOAD (retry with backoff and jitter): business codes `1302`,
`1305`, and HTTP `500` when the inner code is `1200`/`1230`/`1234`.
PERMANENT REJECTION (correct the request or credentials first): business codes
`1000`–`1005`, `1113`, `1210`–`1215`, `1220`–`1222`, `1261`, `1301`, and every
subscription/quota `429` from `1309` to `1321`.

One more Zhipu-specific rule that a router must honour: **in streaming (SSE) calls
the business error codes above are never returned**. "When calling with streaming
(SSE), if the API terminates abnormally during inference, the above error codes
are not returned; instead, the abnormal reason is returned in the `finish_reason`
parameter of the response body."

## Codes

| Status | Business code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `200` | — | Success. Streaming: `finish_reason` carries the abnormal-termination reason rather than an error code. | Info | Nothing to correct. | `/tmp/cn-docs/zhipu-apicode.txt` (`https://docs.bigmodel.cn/cn/api/api-code`, note on streaming) |
| `401` | `1000` | 身份验证失败 — authentication failed. | Error (PERMANENT REJECTION, account-scope) | Check the credential. | `/tmp/cn-docs/zhipu-apicode.txt` (1000 row) |
| `401` | `1001` | `Header 中未收到 Authentication 参数，无法进行身份验证` — no Authorization parameter in the header. **Observed live**: `GET /models`, `POST /chat/completions` and `GET /nonexistent` on `https://open.bigmodel.cn/api/paas/v4` all returned `401` with `{"error":{"code":"1001","message":"Header中未收到Authorization参数，无法进行身份验证。"}}`. | Error (PERMANENT REJECTION, account-scope) | Send `Authorization: Bearer <id>.<secret>` (Zhipu's key is an id.secret pair). The response also carries `X-Request-ID: 57fe20f9-a7be-4a58-ba51-654db61af379` on the POST path. | `/tmp/cn-docs/zhipu-apicode.txt` (1001 row + curl example) · 2026-12-14 probes `/tmp/cn-docs/probes/zhipu.txt` |
| `401` | `1003` | `Authentication Token 已过期，请重新生成/获取` — the token has expired. | Error (PERMANENT REJECTION, account-scope) | Generate/obtain a new token (Zhipu's JWT-style auth token has a lifetime). | `/tmp/cn-docs/zhipu-apicode.txt` (1003 row) |
| `401` | `1005` | `已开启二次认证保护，需要二次认证登录。` — second-factor authentication is enabled on the account. | Error (PERMANENT REJECTION, account-scope) | Complete the second-factor login; the key itself is fine. | `/tmp/cn-docs/zhipu-apicode.txt` (1005 row) |
| `403` | `1220` | `您无权访问 ${API_name}` — no permission to access the named API. | Error (PERMANENT REJECTION, account-scope) | Request access to that API for the account. | `/tmp/cn-docs/zhipu-apicode.txt` (1220 row) |
| `400` | `1210` | `API 调用参数有误，请检查文档` — parameters wrong. | Error (PERMANENT REJECTION) | Fix the parameters per the docs. | `/tmp/cn-docs/zhipu-apicode.txt` (1210 row) |
| `400` | `1211` | `模型不存在，请检查模型代码` — the model does not exist. | Error (PERMANENT REJECTION, model-scope) | Check the model id. | `/tmp/cn-docs/zhipu-apicode.txt` (1211 row) |
| `400` | `1212` | `当前模型不支持 ${method} 调用方式` — the model does not support this invocation method. | Error (PERMANENT REJECTION, model-scope) | Use a supported invocation method for that model. | `/tmp/cn-docs/zhipu-apicode.txt` (1212 row) |
| `400` | `1213` | `未正常接收到 ${field} 参数` — a required parameter was not received. | Error (PERMANENT REJECTION) | Supply the field. | `/tmp/cn-docs/zhipu-apicode.txt` (1213 row) |
| `400` | `1214` | `${field} 参数非法。请检查文档` — the field is invalid. | Error (PERMANENT REJECTION) | Fix the field per the docs. | `/tmp/cn-docs/zhipu-apicode.txt` (1214 row) |
| `400` | `1215` | `${field1} 与 ${field2} 不能同时设置，请检查文档` — two mutually exclusive fields were both set. | Error (PERMANENT REJECTION) | Send only one. | `/tmp/cn-docs/zhipu-apicode.txt` (1215 row) |
| `400` | `1221` | `API ${API_name} 已下线` — the API has been taken offline. | Error (PERMANENT REJECTION; a dated deprecation, not a transient fault) | Migrate off that API. | `/tmp/cn-docs/zhipu-apicode.txt` (1221 row) |
| `400` | `1222` | `API ${API_name} 不存在` — the API does not exist. | Error (PERMANENT REJECTION) | Fix the API name/path. | `/tmp/cn-docs/zhipu-apicode.txt` (1222 row) |
| `400` | `1261` | `Prompt 超长` — the prompt is too long. | Error (PERMANENT REJECTION) | Shorten the prompt or switch to a larger-context model. | `/tmp/cn-docs/zhipu-apicode.txt` (1261 row) |
| `400` | `1301` | `系统检测到输入或生成内容可能包含不安全或敏感内容，请您避免输入易产生敏感内容的提示语，感谢您的配合` — unsafe or sensitive content detected **in the input or the generated content**. | Error (PERMANENT REJECTION, policy-scope) | Reword the prompt; note that the *output* can also trip it, so a retry of identical content re-fails. | `/tmp/cn-docs/zhipu-apicode.txt` (1301 row) |
| `429` | `1113` | `您的账户已欠费，请充值后重试` — the account is in arrears. | Error (PERMANENT REJECTION, account-scope) | Top up. Retrying will not clear it. | `/tmp/cn-docs/zhipu-apicode.txt` (1113 row) |
| `429` | `1302` | `您的账户已达到速率限制，请您控制请求频率` — the account hit its rate limit. | Error (TRANSIENT OVERLOAD — bench it) | Zhipu's own remedy: reduce concurrent requests, add a request queue/pool, avoid bursty "flood-peak" traffic, and avoid fixed-interval high-frequency retries. Raising the account's benefit tier raises the concurrency quota (not available to Coding Plan users). | `/tmp/cn-docs/zhipu-ratelimit.txt` (`https://docs.bigmodel.cn/cn/api/rate-limit`, 错误码 1302) · `/tmp/cn-docs/zhipu-apicode.txt` (1302 row) |
| `429` | `1305` | `该模型当前访问量过大，请您稍后再试` — the model is currently over-accessed. | Error (TRANSIENT OVERLOAD — platform-side) | Retry later, increase the retry interval, avoid immediate high-frequency retries, and degrade or defer if the business allows. Zhipu classes this as **platform service overload**, unrelated to any single account's behaviour. | `/tmp/cn-docs/zhipu-ratelimit.txt` (错误码 1305; 平台级服务过载说明) · `/tmp/cn-docs/zhipu-apicode.txt` (1305 row) |
| `429` | `1308` | `已达到 ${number} ${unit} 的使用上限。您的限额将在 ${next_flush_time} 重置` — a `${number} ${unit}` usage cap was reached; the limit resets at `${next_flush_time}`. | Error (PERMANENT REJECTION until the reset time; the message carries the reset) | Wait until `${next_flush_time}` or upgrade. The message states the reset, so the caller can schedule rather than guess. | `/tmp/cn-docs/zhipu-apicode.txt` (1308 row) |
| `429` | `1309` | `您的 GLM Coding Plan 套餐已到期，暂无法使用，前往官方续订后即可恢复` (with `https://bigmodel.cn/claude-code`) — the GLM Coding Plan subscription expired. | Error (PERMANENT REJECTION, account-scope) | Renew the plan. | `/tmp/cn-docs/zhipu-apicode.txt` (1309 row) |
| `429` | `1310` | `您已达到每周/每月使用上限，您的限额将在 ${next_flush_time} 重置` — weekly/monthly cap reached. | Error (PERMANENT REJECTION until reset) | Wait for the reset or upgrade. | `/tmp/cn-docs/zhipu-apicode.txt` (1310 row) |
| `429` | `1311` | `当前订阅套餐暂未开放 ${model_name} 权限` — the current subscription does not open `${model_name}`. | Error (PERMANENT REJECTION, plan-scope) | Upgrade the plan or use a model the plan includes. | `/tmp/cn-docs/zhipu-apicode.txt` (1311 row) |
| `429` | `1313` | `您的账户当前使用模式不符合公平使用策略，请求频率已受到限制。详情请参阅《条款与协议-订阅及自动续费协议》，如需恢复请前往个人中心-编程套餐总览-顶部申请解除限制` — the usage pattern violates the fair-use policy. | Error (PERMANENT REJECTION until an appeal is granted) | Apply to lift the restriction via 个人中心 → 编程套餐总览 → the application at the top of the page. A backoff will not help. | `/tmp/cn-docs/zhipu-apicode.txt` (1313 row) |
| `429` | `1314` | `您的企业套餐已失效，请联系企业管理员。` — the enterprise plan has lapsed. | Error (PERMANENT REJECTION, account-scope) | Contact the enterprise administrator. | `/tmp/cn-docs/zhipu-apicode.txt` (1314 row) |
| `429` | `1315` | `该 API Key 仅限企业编程套餐场景使用，请到官网更换对应产品类型的 API Key` — this key is only for the enterprise coding-plan scenario. | Error (PERMANENT REJECTION, key-scope) | Replace the key with one of the matching product type. | `/tmp/cn-docs/zhipu-apicode.txt` (1315 row) |
| `429` | `1316` | `已达到 5 小时使用上限。主账号余额不足，无法使用超额按量付费。您的限额将在 {next_flush_time} 重置。` — the 5-hour cap is reached and the main account's balance is too low for overage pay-as-you-go. | Error (PERMANENT REJECTION until reset or top-up) | Wait for the reset, or top up the main account so overage billing can take over. | `/tmp/cn-docs/zhipu-apicode.txt` (1316 row) |
| `429` | `1317` | `已达到 7 天使用上限。主账号余额不足，无法使用超额按量付费。您的限额将在 {next_flush_time} 重置。` — 7-day cap plus insufficient main-account balance. | Error (PERMANENT REJECTION until reset or top-up) | Same as 1316, on the weekly window. | `/tmp/cn-docs/zhipu-apicode.txt` (1317 row) |
| `429` | `1318` | `已达到 5 小时使用上限，且已达子账号月消费上限，无法使用超额按量付费，请联系管理员调整。您的限额将在 {next_flush_time} 重置。` — 5-hour cap **and** the sub-account's monthly spend ceiling. | Error (PERMANENT REJECTION, admin-scope) | Ask the administrator to raise the sub-account's monthly spend cap, or wait for the reset. | `/tmp/cn-docs/zhipu-apicode.txt` (1318 row) |
| `429` | `1319` | `已达到 7 天使用上限，且已达子账号月消费上限，无法使用超额按量付费，请联系管理员调整。您的限额将在 {next_flush_time} 重置。` — 7-day cap plus sub-account monthly ceiling. | Error (PERMANENT REJECTION, admin-scope) | Same as 1318 on the weekly window. | `/tmp/cn-docs/zhipu-apicode.txt` (1319 row) |
| `429` | `1320` | `已达到 5 小时使用上限，且已达企业级月消费上限，无法使用超额按量付费，请联系管理员调整。您的限额将在 {next_flush_time} 重置。` — 5-hour cap plus the enterprise monthly spend ceiling. | Error (PERMANENT REJECTION, admin-scope) | Ask the enterprise administrator to adjust the cap, or wait for the reset. | `/tmp/cn-docs/zhipu-apicode.txt` (1320 row) |
| `429` | `1321` | `已达到 7 天使用上限，且已达企业级月消费上限，无法使用超额按量付费，请联系管理员调整。您的限额将在 {next_flush_time} 重置。` — 7-day cap plus enterprise monthly ceiling. | Error (PERMANENT REJECTION, admin-scope) | Same as 1320 on the weekly window. | `/tmp/cn-docs/zhipu-apicode.txt` (1321 row) |
| `500` | — (no business code) | `内部错误` — internal error, with **no** business code at all. | Error (TRANSIENT OVERLOAD) | Retry later; contact support if persistent. | `/tmp/cn-docs/zhipu-apicode.txt` (row with business code `-`, HTTP 500, `内部错误`) |
| `500` | `1200` | `API 调用失败` — the API call failed. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/zhipu-apicode.txt` (1200 row) |
| `500` | `1230` | `API 调用流程出错` — the API call flow errored. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/zhipu-apicode.txt` (1230 row) |
| `500` | `1234` | `网络错误，错误id： ${error_id} ，请联系客服` — a network error with an error id. | Error (TRANSIENT OVERLOAD) | Retry later; if persistent, contact support **with the `${error_id}`**. | `/tmp/cn-docs/zhipu-apicode.txt` (1234 row) |

## Not established

- **Whether Zhipu returns any HTTP status other than `200/400/401/403/429/500`.** The business-code table maps only these six HTTP statuses. Checked: the whole of `/tmp/cn-docs/zhipu-apicode.txt` — every row's HTTP column is one of 400/401/403/429/500; no `404`, `409`, `413`, `422`, `502`, `503` or `504` appears.
- **Whether a `429` or `500` carries `Retry-After` or rate-limit headers.** Not documented; the only header observed live was `X-Request-ID` on the POST path. Checked: `/tmp/cn-docs/zhipu-apicode.txt`, `/tmp/cn-docs/zhipu-ratelimit.txt`, and `/tmp/cn-docs/probes/zhipu.txt`.
- **Whether the numeric concurrency ceilings per model and per benefit tier are published.** The rate-limit page says concurrency differs by model and by user-benefit tier and points at the console's 速率限制 page for the current per-model values; no numbers appear in the docs. Checked: `/tmp/cn-docs/zhipu-ratelimit.txt`.
- **Whether `finish_reason` values for abnormal streaming termination are enumerated** (the error page references the finish_reason parameter description but does not list the values). Checked: `/tmp/cn-docs/zhipu-apicode.txt`; the finish_reason reference page was not fetched.
- **The full list of GLM Coding Plan tier concurrency numbers.** The page gives project-count guidance (Lite: one project; Pro: 1–2 projects; Max: 2+ projects) and says concurrency is dynamically raised off-peak with `Max > Pro > Lite`, but no numeric limits. Checked: `/tmp/cn-docs/zhipu-ratelimit.txt`.
- **Whether codes between the listed gaps exist** (e.g. 1002, 1004, 1006–1112, 1114–1199, 1201–1209, 1216–1219, 1223–1229, 1231–1233, 1235–1260, 1262–1300, 1303, 1304, 1306, 1307, 1312). The published table runs 1000–1321 but skips these; whether they are reserved, internal or retired is not stated. Checked: the whole table in `/tmp/cn-docs/zhipu-apicode.txt`.