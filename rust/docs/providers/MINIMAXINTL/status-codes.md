# MINIMAXINTL — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

MiniMax's international and China deployments share **one documentation site and
one error catalogue**: the documentation index at `https://platform.minimaxi.com/docs/llms.txt`
lists every page, and the China host `platform.minimax.cn` serves the same pages
(the error-code page fetched from the `.cn` path resolved to the same document, and
every page link in the index points at `platform.minimaxi.com`). The API hosts
differ — CN `https://api.minimax.chat/v1`, international `https://api.minimaxi.com/v1`
— but the unauthenticated probe returned **byte-identical** bodies on both, so the
same 47 numeric codes and the same envelope apply.

The envelope has four layers: a top-level `type: "error"`, a nested `error.type`
slug, a nested `http_code`, a sibling `request_id`, and the **numeric code appended
to the message in parentheses**. The numeric code is the stable identifier.

TRANSIENT OVERLOAD (retry with backoff and jitter): `1000`, `1001`, `1002`,
`1024`, `1033`, `2045`, `2046`, `2047`, `2064`, `2066`, `2160`.
PERMANENT REJECTION: `1004`, `1008`, `1026`, `1027`, `1039`, `1040`, `1041`,
`1042`, `1043`, `1044`, `1045`, `1046`, `2013`, `20132`, `2014`, `2022`, `2037`,
`2038`, `2039`, `2042`, `2043`, `2048`, `2049`, `2051`, `2052`, `2053`, `2054`,
`2056`, `2057`, `2061`, `2062`, `2067`, `2068`, `2069`.

## Codes

| Code | HTTP status (observed/implied) | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `1000` | 4xx/5xx | 未知错误/系统默认错误 — unknown error / system default error. | Error (TRANSIENT OVERLOAD) | "请稍后再试" — retry later. | `/tmp/cn-docs/mm-errors.txt` (`https://platform.minimaxi.com/docs/api-reference/errorcode.md`, the shared catalogue) |
| `1001` | 4xx/5xx | 请求超时 — request timeout. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| `1002` | 4xx/5xx | 请求频率超限 — request frequency over the limit. | Error (TRANSIENT OVERLOAD — bench it) | Retry later; reduce the request rate. | `/tmp/cn-docs/mm-errors.txt` |
| `1004` | **`401` (observed live)** | 未授权/Token 不匹配/Cookie 缺失 — unauthorized, token mismatch, or cookie missing. | Error (PERMANENT REJECTION, account-scope) | "请检查 API Key" — check the API key. Observed on `GET /models` and `POST /chat/completions` at `https://api.minimaxi.com/v1`. | `/tmp/cn-docs/mm-errors.txt` · 2026-12-14 probes `/tmp/cn-docs/probes/minimax.txt` |
| `1008` | 4xx | 余额不足 — insufficient balance. | Error (PERMANENT REJECTION, account-scope) | Check the account balance. | `/tmp/cn-docs/mm-errors.txt` |
| `1024` | 5xx | 内部错误 — internal error. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| `1026` | 4xx | 输入内容涉敏 — the input content is sensitive. | Error (PERMANENT REJECTION, policy-scope) | Adjust the input content. | `/tmp/cn-docs/mm-errors.txt` |
| `1027` | 4xx | 输出内容涉敏 — the output content is sensitive. | Error (PERMANENT REJECTION, policy-scope) | Adjust the **input** content; retrying identical input re-fails. | `/tmp/cn-docs/mm-errors.txt` |
| `1033` | 5xx | 系统错误/下游服务错误 — system error or downstream service error. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| `1039` | 4xx | Token 限制 — a token limit. | Error (PERMANENT REJECTION) | "请调整 max_tokens" — adjust `max_tokens`. | `/tmp/cn-docs/mm-errors.txt` |
| `1040` | 4xx | 输入音频内容涉敏 — the input audio content is sensitive. | Error (PERMANENT REJECTION, policy-scope) | Adjust the input audio. | `/tmp/cn-docs/mm-errors.txt` |
| `1041` | 4xx | 连接数限制 — connection-count limit. | Error (a hard ceiling) | "请联系我们" — contact MiniMax. Contrast the ramp code `2047`. | `/tmp/cn-docs/mm-errors.txt` |
| `1042` | 4xx | 不可见字符比例超限/非法字符超过 10% — the invisible-character or illegal-character ratio exceeds 10%. | Error (PERMANENT REJECTION) | Check the input for invisible or illegal characters. | `/tmp/cn-docs/mm-errors.txt` |
| `1043` | 4xx | ASR 相似度检查失败 — ASR similarity check failed. | Error (PERMANENT REJECTION) | Check the `file_id` / `text_validation` match. | `/tmp/cn-docs/mm-errors.txt` |
| `1044` | 4xx | 克隆提示词相似度检查失败 — cloning prompt similarity check failed. | Error (PERMANENT REJECTION) | Check the cloning prompt audio and the prompt text. | `/tmp/cn-docs/mm-errors.txt` |
| `1045` | 4xx | 任务并发数超限 — task concurrency over the limit. | Error (a ceiling; drain then resubmit) | "请等待进行中的任务完成后再提交". | `/tmp/cn-docs/mm-errors.txt` |
| `1046` | 4xx | 提示词因身份声明被拒绝 — the prompt was rejected for an identity declaration. | Error (PERMANENT REJECTION, policy-scope) | Remove the identity declaration and retry. | `/tmp/cn-docs/mm-errors.txt` |
| `2013` | 4xx | 参数错误 — parameter error. | Error (PERMANENT REJECTION) | Check the request parameters. | `/tmp/cn-docs/mm-errors.txt` |
| `20132` | 4xx | 语音克隆样本或 voice_id 参数错误 — a voice-cloning sample or `voice_id` parameter error. | Error (PERMANENT REJECTION) | Check `file_id` on Voice Cloning and `voice_id` on T2A v2 / T2A Large v2. | `/tmp/cn-docs/mm-errors.txt` |
| `2014` | 4xx | 输入内容为空 — the input content is empty. | Error (PERMANENT REJECTION) | Check the input content. | `/tmp/cn-docs/mm-errors.txt` |
| `2022` | 4xx | 模型不存在或无权使用 — the model does not exist or the account may not use it. | Error (PERMANENT REJECTION, model-scope) | Check `model`, or confirm the model is activated. | `/tmp/cn-docs/mm-errors.txt` |
| `2037` | 4xx | 语音时长不符合要求(太长或太短) — voice duration out of range. | Error (PERMANENT REJECTION) | Keep the `voice_clone` `file_id` between **10 seconds and 5 minutes**. | `/tmp/cn-docs/mm-errors.txt` |
| `2038` | 4xx | 用户语音克隆功能被禁用 — the user's voice-cloning feature is disabled. | Error (PERMANENT REJECTION, account-scope) | Complete personal or enterprise identity verification. | `/tmp/cn-docs/mm-errors.txt` |
| `2039` | 4xx | 语音克隆 voice_id 重复 — duplicate voice-cloning `voice_id`. | Error (PERMANENT REJECTION) | Change the `voice_id`. | `/tmp/cn-docs/mm-errors.txt` |
| `2042` | 4xx | 无权访问该 voice_id — no permission for that `voice_id`. | Error (PERMANENT REJECTION, account-scope) | Confirm you created it. | `/tmp/cn-docs/mm-errors.txt` |
| `2043` | 4xx | 该模型不支持此 voice_id — the model does not support that `voice_id`. | Error (PERMANENT REJECTION, model-scope) | Change the `voice_id` or the model. | `/tmp/cn-docs/mm-errors.txt` |
| `2045` | 4xx | 请求频率增长超限 — request-frequency growth over the limit. | Error (TRANSIENT OVERLOAD — bench it) | "请避免请求骤增骤减情况" — avoid sudden ramp-up/down. A **ramp** guard, not a steady-state limit. | `/tmp/cn-docs/mm-errors.txt` |
| `2046` | 4xx | Token 用量增长超限 — token-usage growth over the limit. | Error (TRANSIENT OVERLOAD — bench it) | Avoid sudden ramp-up/down of token usage. | `/tmp/cn-docs/mm-errors.txt` |
| `2047` | 4xx | 连接数增长超限 — connection-count growth over the limit. | Error (TRANSIENT OVERLOAD — bench it) | Avoid sudden ramp-up/down of connection count. | `/tmp/cn-docs/mm-errors.txt` |
| `2048` | 4xx | 语音克隆提示音频太长 — the voice-cloning prompt audio is too long. | Error (PERMANENT REJECTION) | Keep `prompt_audio` **under 8 seconds**. | `/tmp/cn-docs/mm-errors.txt` |
| `2049` | 4xx | 无效的 API Key — an invalid API key. | Error (PERMANENT REJECTION, account-scope) | Check the API key. Distinct from `1004` (missing/mismatched), so "wrong key" and "no key" are separable. | `/tmp/cn-docs/mm-errors.txt` |
| `2051` | 4xx | 克隆音频质量检测未通过 — cloning audio quality check failed. | Error (PERMANENT REJECTION) | Replace with clear audio without obvious noise. | `/tmp/cn-docs/mm-errors.txt` |
| `2052` | 4xx | 音色槽位不足 — insufficient voice slots. | Error (PERMANENT REJECTION, plan-scope) | Upgrade the plan, or delete existing cloned voices. | `/tmp/cn-docs/mm-errors.txt` |
| `2053` | 4xx | 积分不足 — insufficient credits. | Error (PERMANENT REJECTION, account-scope) | Buy credits or upgrade the plan. | `/tmp/cn-docs/mm-errors.txt` |
| `2054` | 4xx | voice_id 不存在 — the `voice_id` does not exist. | Error (PERMANENT REJECTION) | Check the `voice_id`. | `/tmp/cn-docs/mm-errors.txt` |
| `2056` | 4xx | 超出 M Plan 资源限制 — over the M Plan resource limit. | Error (PERMANENT REJECTION until the window releases) | Wait for the next time period's resources and retry. | `/tmp/cn-docs/mm-errors.txt` |
| `2057` | 4xx | 非 M Plan 订阅 Key — a non-M-Plan subscription key. | Error (PERMANENT REJECTION, key-scope) | Use an M Plan subscription key. | `/tmp/cn-docs/mm-errors.txt` |
| `2061` | 4xx | 当前套餐不支持该模型 — the current plan does not support this model. | Error (PERMANENT REJECTION, plan-scope) | Change model or upgrade the plan. | `/tmp/cn-docs/mm-errors.txt` |
| `2062` | 4xx | 超出 M Plan 速率限制；查询用量时也可能表示未订阅 M Plan — over the M Plan rate limit, **or** M Plan not subscribed when queried on the usage endpoint. | Error (TRANSIENT on the rate branch; PERMANENT on the not-subscribed branch) | Reduce rate/concurrency and retry, or upgrade or switch to pay-as-you-go; on a usage query confirm M Plan is subscribed. **One code, two meanings, endpoint-dependent** — the docs say so explicitly. | `/tmp/cn-docs/mm-errors.txt` |
| `2064` | 5xx | 服务集群负载较高 — the service cluster is under high load. | Error (TRANSIENT OVERLOAD — bench it) | Retry later. The platform's distinct overload code. | `/tmp/cn-docs/mm-errors.txt` |
| `2066` | 4xx/5xx | 请求处理超时 — request processing timed out. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| `2067` | 4xx | 套餐额度已用完，且未开启积分自动消耗 — plan quota used up and automatic credit consumption not enabled. | Error (PERMANENT REJECTION until enabled) | Upgrade, or buy credits and enable automatic credit consumption. | `/tmp/cn-docs/mm-errors.txt` |
| `2068` | 4xx | 当前套餐等级不支持该模型 — the current plan **tier** does not support this model. | Error (PERMANENT REJECTION, plan-scope) | Upgrade the plan. | `/tmp/cn-docs/mm-errors.txt` |
| `2069` | 4xx | 模型已下线 — the model has been taken offline. | Error (PERMANENT REJECTION, model-scope) | Switch to an in-sale model. | `/tmp/cn-docs/mm-errors.txt` |
| `2160` | 5xx | 语音识别服务暂时不可用 — the speech-recognition service is temporarily unavailable. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/mm-errors.txt` |

## Observed live

| Status | Body | Meaning | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"type":"error","error":{"type":"authorized_error","message":"login fail: Please carry the API secret key in the 'Authorization' field of the request header (1004)","http_code":"401"},"request_id":"076eec2a2075021bcd639fa50363592c"}` | No credential supplied on `https://api.minimaxi.com/v1`. | Supply the key. | 2026-12-14 probes `/tmp/cn-docs/probes/minimax.txt` |
| `404` | **plain text** `404 page not found` | Unknown path. | Fix the path; the body is not JSON. | 2026-12-14 probes `/tmp/cn-docs/probes/minimax.txt` |

## Not established

- **Whether the international deployment publishes any code the CN one does not.** One shared catalog page exists and the unauthenticated bodies are byte-identical, but no authenticated international probe was possible to confirm divergence. Checked: `/tmp/cn-docs/mm-errors.txt`, `/tmp/cn-docs/mm-cn-nav.txt`, `/tmp/cn-docs/probes/minimax.txt`.
- **The HTTP status each numeric code is delivered with.** The catalogue has no status column; only `401` (`1004`) and `404` (unknown path) were observed. Checked: `/tmp/cn-docs/mm-errors.txt` and the probes.
- **Whether the international site's docs host serves an English twin of the catalogue.** `https://www.minimax.io/docs/api-reference/errorcode.md` returned the marketing home page (164,777 bytes) rather than the doc. Checked: that URL and `/docs/guides/rate-limits.md`.
- **Which codes can occur on the chat-completions path** (the catalogue is shared with voice/ASR/music/image/video). Checked: `/tmp/cn-docs/mm-errors.txt`.
- **Whether a rate-limit code carries `Retry-After` or rate-limit headers.** Not documented; not observable. Checked: both sources.
- **The `error.type` slug vocabulary** (only `authorized_error` observed). Checked: `/tmp/cn-docs/mm-errors.txt`.