# MINIMAX — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

MiniMax publishes **47 numeric error codes** (`错误码查询`, "常见错误码及对应解决方案").
They arrive inside an envelope with **two** layers — an inner `error.type` slug
(`authorized_error`, etc.) *and* an `http_code` — plus the numeric code embedded at
the end of the `message` string, and a `trace_id` the docs ask callers to quote.
The numeric code, not the slug, is the stable identifier.

The published table is a single list of numeric codes with no HTTP status column,
so the HTTP status shown below comes from the `http_code` observed live for `1004`
and from the code semantics; the docs' own guidance for each code is quoted.

TRANSIENT OVERLOAD (retry with backoff and jitter): `1000`, `1001`, `1002`,
`1024`, `1033`, `2045`, `2046`, `2047`, `2064`, `2066`, `2160` — MiniMax's own
remedy for these is "请稍后再试" (retry later) or "请避免请求骤增骤减" (avoid
sudden ramp-up/down).
PERMANENT REJECTION (correct the request or credentials first): `1004`, `1008`,
`1026`, `1027`, `1039`, `1040`, `1042`, `1043`, `1044`, `1046`, `2013`, `20132`,
`2014`, `2022`, `2037`, `2038`, `2039`, `2042`, `2043`, `2048`, `2049`, `2051`,
`2052`, `2053`, `2054`, `2056`, `2057`, `2061`, `2062`, `2067`, `2068`, `2069`,
and `1041` / `1045` (which are ceilings, not transient overloads — the remedy is
to finish in-flight work or contact support).

## Codes

| Code | HTTP status (observed/implied) | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `1000` | 4xx/5xx | 未知错误/系统默认错误 — unknown error / system default error. | Error (TRANSIENT OVERLOAD) | "请稍后再试" — retry later. | `/tmp/cn-docs/mm-errors.txt` (`https://platform.minimaxi.com/docs/api-reference/errorcode.md`) |
| `1001` | 4xx/5xx | 请求超时 — request timeout. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| `1002` | 4xx/5xx | 请求频率超限 — request frequency over the limit. | Error (TRANSIENT OVERLOAD — bench it) | Retry later; reduce the request rate. | `/tmp/cn-docs/mm-errors.txt` |
| `1004` | **`401` (observed live)** | 未授权/Token 不匹配/Cookie 缺失 — unauthorized, token mismatch, or cookie missing. | Error (PERMANENT REJECTION, account-scope) | "请检查 API Key" — check the API key. The live body is `{"type":"error","error":{"type":"authorized_error","message":"login fail: Please carry the API secret key in the 'Authorization' field of the request header (1004)","http_code":"401"},"request_id":"…"}`. | `/tmp/cn-docs/mm-errors.txt` · 2026-12-14 probes `/tmp/cn-docs/probes/minimax.txt` |
| `1008` | 4xx | 余额不足 — insufficient balance. | Error (PERMANENT REJECTION, account-scope) | Check the account balance. | `/tmp/cn-docs/mm-errors.txt` |
| `1024` | 5xx | 内部错误 — internal error. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| `1026` | 4xx | 输入内容涉敏 — the input content is sensitive. | Error (PERMANENT REJECTION, policy-scope) | Adjust the input content. | `/tmp/cn-docs/mm-errors.txt` |
| `1027` | 4xx | 输出内容涉敏 — the output content is sensitive. | Error (PERMANENT REJECTION, policy-scope) | Adjust the **input** content — the remedy is upstream, and retrying identical input re-fails. | `/tmp/cn-docs/mm-errors.txt` |
| `1033` | 5xx | 系统错误/下游服务错误 — system error or downstream service error. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| `1039` | 4xx | Token 限制 — a token limit. | Error (PERMANENT REJECTION) | "请调整 max_tokens" — adjust `max_tokens`. | `/tmp/cn-docs/mm-errors.txt` |
| `1040` | 4xx | 输入音频内容涉敏 — the input audio content is sensitive. | Error (PERMANENT REJECTION, policy-scope) | Adjust the input audio. | `/tmp/cn-docs/mm-errors.txt` |
| `1041` | 4xx | 连接数限制 — connection-count limit. | Error (a hard ceiling, not transient) | "请联系我们" — contact MiniMax. Note the contrast with the ramp codes `2045`–`2047`: hitting the *steady* connection ceiling requires a support request, whereas a sudden ramp-up is a self-inflicted `2047`. | `/tmp/cn-docs/mm-errors.txt` |
| `1042` | 4xx | 不可见字符比例超限/非法字符超过 10% — the invisible-character ratio or illegal-character ratio exceeds 10%. | Error (PERMANENT REJECTION) | Check whether the input contains invisible or illegal characters. A **10%** byte-level threshold the caller must enforce itself. | `/tmp/cn-docs/mm-errors.txt` |
| `1043` | 4xx | ASR 相似度检查失败 — ASR similarity check failed. | Error (PERMANENT REJECTION) | Check the match between `file_id` and `text_validation`. | `/tmp/cn-docs/mm-errors.txt` |
| `1044` | 4xx | 克隆提示词相似度检查失败 — the cloning prompt similarity check failed. | Error (PERMANENT REJECTION) | Check the cloning prompt audio and the prompt text. | `/tmp/cn-docs/mm-errors.txt` |
| `1045` | 4xx | 任务并发数超限 — task concurrency over the limit. | Error (a ceiling; retry after work drains) | "请等待进行中的任务完成后再提交" — wait for in-flight tasks to complete, then resubmit. | `/tmp/cn-docs/mm-errors.txt` |
| `1046` | 4xx | 提示词因身份声明被拒绝 — the prompt was rejected for an identity declaration. | Error (PERMANENT REJECTION, policy-scope) | Remove the identity declaration from the prompt and retry. | `/tmp/cn-docs/mm-errors.txt` |
| `2013` | 4xx | 参数错误 — parameter error. | Error (PERMANENT REJECTION) | Check the request parameters. | `/tmp/cn-docs/mm-errors.txt` |
| `20132` | 4xx | 语音克隆样本或 voice_id 参数错误 — a voice-cloning sample or `voice_id` parameter error. | Error (PERMANENT REJECTION) | Check `file_id` on the Voice Cloning interface and `voice_id` on T2A v2 / T2A Large v2. | `/tmp/cn-docs/mm-errors.txt` |
| `2014` | 4xx | 输入内容为空 — the input content is empty. | Error (PERMANENT REJECTION) | Check the input content. | `/tmp/cn-docs/mm-errors.txt` |
| `2022` | 4xx | 模型不存在或无权使用 — the model does not exist or the account may not use it. | Error (PERMANENT REJECTION, model-scope) | Check the `model` parameter, or confirm the model has been activated for the account. | `/tmp/cn-docs/mm-errors.txt` |
| `2037` | 4xx | 语音时长不符合要求(太长或太短) — the voice duration is out of range. | Error (PERMANENT REJECTION) | Check the `voice_clone` `file_id` duration: **at least 10 seconds, at most 5 minutes**. | `/tmp/cn-docs/mm-errors.txt` |
| `2038` | 4xx | 用户语音克隆功能被禁用 — the user's voice-cloning feature is disabled. | Error (PERMANENT REJECTION, account-scope) | Voice cloning requires account identity verification; complete personal or enterprise verification in account management. | `/tmp/cn-docs/mm-errors.txt` |
| `2039` | 4xx | 语音克隆 voice_id 重复 — a duplicate voice-cloning `voice_id`. | Error (PERMANENT REJECTION) | Change the `voice_id` so it does not collide with an existing one. | `/tmp/cn-docs/mm-errors.txt` |
| `2042` | 4xx | 无权访问该 voice_id — no permission for that `voice_id`. | Error (PERMANENT REJECTION, account-scope) | Confirm you are the creator of that `voice_id`. | `/tmp/cn-docs/mm-errors.txt` |
| `2043` | 4xx | 该模型不支持此 voice_id — the model does not support that `voice_id`. | Error (PERMANENT REJECTION, model-scope) | Change the `voice_id` or the model. | `/tmp/cn-docs/mm-errors.txt` |
| `2045` | 4xx | 请求频率增长超限 — request-frequency growth over the limit. | Error (TRANSIENT OVERLOAD — bench it) | "请避免请求骤增骤减情况" — avoid sudden ramp-up/down of request volume. A **ramp** guard, not a steady-state limit: a caller under the RPM ceiling can still be rejected for growing too fast. | `/tmp/cn-docs/mm-errors.txt` |
| `2046` | 4xx | Token 用量增长超限 — token-usage growth over the limit. | Error (TRANSIENT OVERLOAD — bench it) | Avoid sudden ramp-up/down of token usage. The token analogue of `2045`. | `/tmp/cn-docs/mm-errors.txt` |
| `2047` | 4xx | 连接数增长超限 — connection-count growth over the limit. | Error (TRANSIENT OVERLOAD — bench it) | Avoid sudden ramp-up/down of connection count. The connection analogue of `2045`. | `/tmp/cn-docs/mm-errors.txt` |
| `2048` | 4xx | 语音克隆提示音频太长 — the voice-cloning prompt audio is too long. | Error (PERMANENT REJECTION) | Adjust the `prompt_audio` duration to **under 8 seconds**. | `/tmp/cn-docs/mm-errors.txt` |
| `2049` | 4xx | 无效的 API Key — an invalid API key. | Error (PERMANENT REJECTION, account-scope) | Check the API key. Note that a *distinct* code exists for an invalid key (`2049`) versus a missing/mismatched token (`1004`), so the caller can tell "wrong key" from "no key". | `/tmp/cn-docs/mm-errors.txt` |
| `2051` | 4xx | 克隆音频质量检测未通过 — the cloning audio quality check did not pass. | Error (PERMANENT REJECTION) | Replace with clear audio without obvious noise and retry. | `/tmp/cn-docs/mm-errors.txt` |
| `2052` | 4xx | 音色槽位不足 — insufficient voice slots. | Error (PERMANENT REJECTION, plan-scope) | Upgrade the plan, or delete existing cloned voices to free slots. | `/tmp/cn-docs/mm-errors.txt` |
| `2053` | 4xx | 积分不足 — insufficient credits. | Error (PERMANENT REJECTION, account-scope) | Buy credits or upgrade the plan. | `/tmp/cn-docs/mm-errors.txt` |
| `2054` | 4xx | voice_id 不存在 — the `voice_id` does not exist. | Error (PERMANENT REJECTION) | Check that the `voice_id` is correct. | `/tmp/cn-docs/mm-errors.txt` |
| `2056` | 4xx | 超出 M Plan 资源限制 — over the M Plan resource limit. | Error (PERMANENT REJECTION until the window releases) | Wait for the next time period's resources to be released and retry. | `/tmp/cn-docs/mm-errors.txt` |
| `2057` | 4xx | 非 M Plan 订阅 Key — a non-M-Plan subscription key. | Error (PERMANENT REJECTION, key-scope) | Use an M Plan subscription key for this interface. | `/tmp/cn-docs/mm-errors.txt` |
| `2061` | 4xx | 当前套餐不支持该模型 — the current plan does not support this model. | Error (PERMANENT REJECTION, plan-scope) | Change model or upgrade the plan. | `/tmp/cn-docs/mm-errors.txt` |
| `2062` | 4xx | 超出 M Plan 速率限制；查询用量时也可能表示未订阅 M Plan — over the M Plan rate limit; on a usage query it may also mean M Plan is not subscribed. | Error (TRANSIENT OVERLOAD on the rate branch; PERMANENT on the not-subscribed branch) | Reduce the request rate and concurrency and retry, or upgrade the plan or switch to pay-as-you-go API; when querying usage, confirm M Plan is subscribed. **The same code carries two different meanings depending on the endpoint** — the docs say so explicitly. | `/tmp/cn-docs/mm-errors.txt` |
| `2064` | 5xx | 服务集群负载较高 — the service cluster is under high load. | Error (TRANSIENT OVERLOAD — bench it) | Retry later. The platform's distinct overload code, separate from the account's own rate limit. | `/tmp/cn-docs/mm-errors.txt` |
| `2066` | 4xx/5xx | 请求处理超时 — request processing timed out. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| `2067` | 4xx | 套餐额度已用完，且未开启积分自动消耗 — the plan quota is used up and automatic credit consumption is not enabled. | Error (PERMANENT REJECTION until enabled) | Upgrade the plan, or buy credits and enable automatic credit consumption. | `/tmp/cn-docs/mm-errors.txt` |
| `2068` | 4xx | 当前套餐等级不支持该模型 — the current plan tier does not support this model. | Error (PERMANENT REJECTION, plan-scope) | Upgrade the plan. | `/tmp/cn-docs/mm-errors.txt` |
| `2069` | 4xx | 模型已下线 — the model has been taken offline. | Error (PERMANENT REJECTION, model-scope) | Switch to an in-sale model (the docs link the model release notes). | `/tmp/cn-docs/mm-errors.txt` |
| `2160` | 5xx | 语音识别服务暂时不可用 — the speech-recognition service is temporarily unavailable. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| `2062` (usage query) | 4xx | (same code) — "查询用量时也可能表示未订阅 M Plan". | Error (PERMANENT REJECTION, account-scope) | Subscribe to M Plan. | `/tmp/cn-docs/mm-errors.txt` |

## Observed live

| Status | Body | Meaning | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"type":"error","error":{"type":"authorized_error","message":"login fail: Please carry the API secret key in the 'Authorization' field of the request header (1004)","http_code":"401"},"request_id":"076eec24c29632da29cf4d37e9f1469a"}` | No credential supplied. **Identical on `https://api.minimax.chat/v1` (CN) and `https://api.minimaxi.com/v1` (international)** for both `GET /models` and `POST /chat/completions`. | Supply the key. Note the envelope has a **top-level `type: "error"`, a nested `error.type` (`authorized_error`), a nested `http_code`, and a sibling `request_id`** — four fields where other providers use two. | 2026-12-14 probes `/tmp/cn-docs/probes/minimax.txt` |
| `404` | **bodyless plain text** `404 page not found` | An unknown path returns a plain-text 404 — not JSON, not the error envelope. | Fix the path; do not attempt to parse JSON. | 2026-12-14 probes `/tmp/cn-docs/probes/minimax.txt` |

## Not established

- **The HTTP status each numeric code is delivered with.** The docs' table has only 错误码 / 含义 / 解决方法 columns — no HTTP status. Only `401` (for `1004`) and `404` (unknown path) were observed. Checked: the whole of `/tmp/cn-docs/mm-errors.txt` and `/tmp/cn-docs/probes/minimax.txt`.
- **Whether the numeric code always appears at the end of the `message` string.** The live `1004` message ends with `(1004)`; the docs do not describe the envelope format. Checked: the probe capture.
- **Which of the 47 codes can occur on the chat-completions path.** The catalogue is shared with MiniMax's voice-cloning, ASR, music, image and video products; the docs do not separate them. Checked: `/tmp/cn-docs/mm-errors.txt`.
- **Whether a `429`-class code carries `Retry-After` or rate-limit headers.** Not documented; no rate-limit header was observed live. Checked: `/tmp/cn-docs/mm-errors.txt` and the probes.
- **The relationship between `error.type` slugs and numeric codes** (only `authorized_error` was observed). Checked: `/tmp/cn-docs/mm-errors.txt` — the slug vocabulary is not published.
- **Whether `1041` (connection limit) is returned as an HTTP status or only as a body.** Not documented. Checked: `/tmp/cn-docs/mm-errors.txt`.