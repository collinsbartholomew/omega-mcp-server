# MINIMAX — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

The observed envelope is a **four-layer** shape:

```json
{
  "type": "error",
  "error": {
    "type": "authorized_error",
    "message": "login fail: Please carry the API secret key in the 'Authorization' field of the request header (1004)",
    "http_code": "401"
  },
  "request_id": "076eec24c29632da29cf4d37e9f1469a"
}
```

Top-level `type: "error"`, a nested `error.type` slug, a nested `http_code`, a
sibling `request_id`, and the **numeric code appended to the message in
parentheses**. The docs additionally ask callers to "提供 Header 中的 `trace_id`"
(supply the `trace_id` from the Header) when reporting a problem — so a *second*
correlation identifier exists at the header level.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `login fail: Please carry the API secret key in the 'Authorization' field of the request header (1004)` — inside `{"type":"error","error":{"type":"authorized_error",…,"http_code":"401"},"request_id":"…"}` | Unauthorized / token mismatch / cookie missing (`1004`). **Observed live, identical on `api.minimax.chat` and `api.minimaxi.com`, for `GET /models` and `POST /chat/completions`.** | Supply the API secret key in the `Authorization` request header. Note the message names the *header field*, not the credential value. | 2026-12-14 probes `/tmp/cn-docs/probes/minimax.txt` · `/tmp/cn-docs/mm-errors.txt` (`https://platform.minimaxi.com/docs/api-reference/errorcode.md`) |
| `404` | `404 page not found` (plain text, no JSON) | The path does not exist. | Fix the path. A JSON parser will throw; handle plain text. | 2026-12-14 probe `/tmp/cn-docs/probes/minimax.txt` |
| — | `未知错误/系统默认错误` (`1000`) | Unknown / system default error. | "请稍后再试" — retry later. | `/tmp/cn-docs/mm-errors.txt` |
| — | `请求超时` (`1001`) | Request timeout. | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| — | `请求频率超限` (`1002`) | Request frequency over the limit. | Retry later; reduce the rate. | `/tmp/cn-docs/mm-errors.txt` |
| — | `未授权/Token 不匹配/Cookie 缺失` (`1004`) | Unauthorized, token mismatch, or cookie missing. | Check the API key. | `/tmp/cn-docs/mm-errors.txt` |
| — | `余额不足` (`1008`) | Insufficient balance. | Check the account balance. | `/tmp/cn-docs/mm-errors.txt` |
| — | `内部错误` (`1024`) | Internal error. | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| — | `输入内容涉敏` (`1026`) | The input content is sensitive. | Adjust the input content. | `/tmp/cn-docs/mm-errors.txt` |
| — | `输出内容涉敏` (`1027`) | The output content is sensitive. | Adjust the **input** content. | `/tmp/cn-docs/mm-errors.txt` |
| — | `系统错误/下游服务错误` (`1033`) | System error or downstream service error. | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| — | `Token 限制` (`1039`) | Token limit. | Adjust `max_tokens`. | `/tmp/cn-docs/mm-errors.txt` |
| — | `输入音频内容涉敏` (`1040`) | The input audio content is sensitive. | Adjust the input audio. | `/tmp/cn-docs/mm-errors.txt` |
| — | `连接数限制` (`1041`) | Connection-count limit. | Contact MiniMax. | `/tmp/cn-docs/mm-errors.txt` |
| — | `不可见字符比例超限/非法字符超过 10%` (`1042`) | The invisible-character or illegal-character ratio exceeds 10%. | Check the input for invisible or illegal characters. | `/tmp/cn-docs/mm-errors.txt` |
| — | `ASR 相似度检查失败` (`1043`) | The ASR similarity check failed. | Check the `file_id` / `text_validation` match. | `/tmp/cn-docs/mm-errors.txt` |
| — | `克隆提示词相似度检查失败` (`1044`) | The cloning prompt similarity check failed. | Check the cloning prompt audio and the prompt text. | `/tmp/cn-docs/mm-errors.txt` |
| — | `任务并发数超限` (`1045`) | Task concurrency over the limit. | Wait for in-flight tasks to complete, then resubmit. | `/tmp/cn-docs/mm-errors.txt` |
| — | `提示词因身份声明被拒绝` (`1046`) | The prompt was rejected for an identity declaration. | Remove the identity declaration and retry. | `/tmp/cn-docs/mm-errors.txt` |
| — | `参数错误` (`2013`) | Parameter error. | Check the request parameters. | `/tmp/cn-docs/mm-errors.txt` |
| — | `语音克隆样本或 voice_id 参数错误` (`20132`) | A voice-cloning sample or `voice_id` parameter error. | Check `file_id` on Voice Cloning and `voice_id` on T2A v2 / T2A Large v2. | `/tmp/cn-docs/mm-errors.txt` |
| — | `输入内容为空` (`2014`) | The input content is empty. | Check the input content. | `/tmp/cn-docs/mm-errors.txt` |
| — | `模型不存在或无权使用` (`2022`) | The model does not exist or the account may not use it. | Check `model`, or confirm the model is activated. | `/tmp/cn-docs/mm-errors.txt` |
| — | `语音时长不符合要求(太长或太短)` (`2037`) | Voice duration out of range. | Keep the `voice_clone` `file_id` between **10 seconds and 5 minutes**. | `/tmp/cn-docs/mm-errors.txt` |
| — | `用户语音克隆功能被禁用` (`2038`) | The user's voice-cloning feature is disabled. | Complete personal or enterprise identity verification. | `/tmp/cn-docs/mm-errors.txt` |
| — | `语音克隆 voice_id 重复` (`2039`) | Duplicate voice-cloning `voice_id`. | Change the `voice_id`. | `/tmp/cn-docs/mm-errors.txt` |
| — | `无权访问该 voice_id` (`2042`) | No permission for that `voice_id`. | Confirm you created it. | `/tmp/cn-docs/mm-errors.txt` |
| — | `该模型不支持此 voice_id` (`2043`) | The model does not support that `voice_id`. | Change the `voice_id` or the model. | `/tmp/cn-docs/mm-errors.txt` |
| — | `请求频率增长超限` (`2045`) | Request-frequency growth over the limit. | Avoid sudden ramp-up/down of request volume. | `/tmp/cn-docs/mm-errors.txt` |
| — | `Token 用量增长超限` (`2046`) | Token-usage growth over the limit. | Avoid sudden ramp-up/down of token usage. | `/tmp/cn-docs/mm-errors.txt` |
| — | `连接数增长超限` (`2047`) | Connection-count growth over the limit. | Avoid sudden ramp-up/down of connection count. | `/tmp/cn-docs/mm-errors.txt` |
| — | `语音克隆提示音频太长` (`2048`) | The voice-cloning prompt audio is too long. | Keep `prompt_audio` **under 8 seconds**. | `/tmp/cn-docs/mm-errors.txt` |
| — | `无效的 API Key` (`2049`) | An invalid API key. | Check the API key. | `/tmp/cn-docs/mm-errors.txt` |
| — | `克隆音频质量检测未通过` (`2051`) | The cloning audio quality check did not pass. | Replace with clear audio without obvious noise. | `/tmp/cn-docs/mm-errors.txt` |
| — | `音色槽位不足` (`2052`) | Insufficient voice slots. | Upgrade the plan, or delete existing cloned voices. | `/tmp/cn-docs/mm-errors.txt` |
| — | `积分不足` (`2053`) | Insufficient credits. | Buy credits or upgrade the plan. | `/tmp/cn-docs/mm-errors.txt` |
| — | `voice_id 不存在` (`2054`) | The `voice_id` does not exist. | Check the `voice_id`. | `/tmp/cn-docs/mm-errors.txt` |
| — | `超出 M Plan 资源限制` (`2056`) | Over the M Plan resource limit. | Wait for the next time period's resources and retry. | `/tmp/cn-docs/mm-errors.txt` |
| — | `非 M Plan 订阅 Key` (`2057`) | A non-M-Plan subscription key. | Use an M Plan subscription key. | `/tmp/cn-docs/mm-errors.txt` |
| — | `当前套餐不支持该模型` (`2061`) | The current plan does not support this model. | Change model or upgrade the plan. | `/tmp/cn-docs/mm-errors.txt` |
| — | `超出 M Plan 速率限制；查询用量时也可能表示未订阅 M Plan` (`2062`) | Over the M Plan rate limit, **or** M Plan not subscribed when queried on the usage endpoint. | Reduce the rate/concurrency and retry, or upgrade or switch to pay-as-you-go; on a usage query, confirm M Plan is subscribed. The same message covers two states. | `/tmp/cn-docs/mm-errors.txt` |
| — | `服务集群负载较高` (`2064`) | The service cluster is under high load. | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| — | `请求处理超时` (`2066`) | Request processing timed out. | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| — | `套餐额度已用完，且未开启积分自动消耗` (`2067`) | Plan quota used up and automatic credit consumption not enabled. | Upgrade, or buy credits and enable automatic credit consumption. | `/tmp/cn-docs/mm-errors.txt` |
| — | `当前套餐等级不支持该模型` (`2068`) | The current plan tier does not support this model. | Upgrade the plan. | `/tmp/cn-docs/mm-errors.txt` |
| — | `模型已下线` (`2069`) | The model has been taken offline. | Switch to an in-sale model. | `/tmp/cn-docs/mm-errors.txt` |
| — | `语音识别服务暂时不可用` (`2160`) | The speech-recognition service is temporarily unavailable. | Retry later. | `/tmp/cn-docs/mm-errors.txt` |
| support | (escalation) — "如需反馈问题，请提供 Header 中的 `trace_id`" | When reporting a problem, supply the `trace_id` from the response Header. | Log the `trace_id` **and** the `request_id` — two identifiers, only one of which (`request_id`) is in the body. | `/tmp/cn-docs/mm-errors.txt` |
| support | (contact) — "如有其他疑问，请联系我们 api@minimax.io" | The documented support address. | Escalate with `trace_id`. | `/tmp/cn-docs/mm-errors.txt` |

## Not established

- **The verbatim English text of the 47 codes.** The error catalogue is published in Chinese; the only English message observed is the live `login fail: Please carry the API secret key…` for `1004`. Checked: `/tmp/cn-docs/mm-errors.txt` and the probe capture.
- **Whether the numeric code always appears in the message.** Observed for `1004` only. Checked: the probe.
- **The `error.type` slug vocabulary** (only `authorized_error` observed). Checked: `/tmp/cn-docs/mm-errors.txt`.
- **Whether the `trace_id` header is present on every response.** It is referenced for support but never shown. Checked: `/tmp/cn-docs/mm-errors.txt`; the probe recorded no `trace_id` header on the 401/404.
- **Any verbatim body for a rate-limit or overload code** (no authenticated probe was possible). Checked: `/tmp/cn-docs/mm-errors.txt` and the probes.
- **Whether `429`-class codes carry `Retry-After`.** Not documented and not observable. Checked: both sources.