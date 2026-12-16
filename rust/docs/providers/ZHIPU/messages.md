# ZHIPU — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

The envelope is `{"error":{"code":"<business code>","message":"<text>"}}`. Every
documented message is Chinese; the codes are numeric strings, not slugs.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error":{"code":"1001","message":"Header中未收到Authorization参数，无法进行身份验证。"}}` | No Authorization parameter in the header. **Observed live** — this is the exact body returned unauthenticated by `GET /models`, `POST /chat/completions` and `GET /nonexistent` on `https://open.bigmodel.cn/api/paas/v4`, matching the docs' 401 example. | Send the credential. Note the docs' own example reads `Header 中未收到 Authentication 参数，无法进行身份验证` (with a space after 中 and the word `Authentication`), while the live service returns `Header中未收到Authorization参数` — the two differ in spacing and in the word used, so an exact-string matcher must tolerate both. | 2026-12-14 probes `/tmp/cn-docs/probes/zhipu.txt` · `/tmp/cn-docs/zhipu-apicode.txt` (错误响应示例, `{"error":{"code":"1001","message":"Header 中未收到 Authentication 参数，无法进行身份验证"}}`) |
| `401` | `身份验证失败` | Authentication failed (business code `1000`). | Check the credential. | `/tmp/cn-docs/zhipu-apicode.txt` (1000) |
| `401` | `Authentication Token 已过期，请重新生成/获取` | The auth token expired (`1003`). | Regenerate/obtain a new token. | `/tmp/cn-docs/zhipu-apicode.txt` (1003) |
| `401` | `已开启二次认证保护，需要二次认证登录。` | The account has second-factor authentication enabled (`1005`). | Complete the second-factor login. | `/tmp/cn-docs/zhipu-apicode.txt` (1005) |
| `403` | `您无权访问 ${API_name}` | No permission for the named API (`1220`). The `${API_name}` placeholder is replaced by the API name. | Request access. | `/tmp/cn-docs/zhipu-apicode.txt` (1220) |
| `400` | `API 调用参数有误，请检查文档` | Parameters wrong (`1210`). | Fix per the docs. | `/tmp/cn-docs/zhipu-apicode.txt` (1210) |
| `400` | `模型不存在，请检查模型代码` | The model does not exist (`1211`). | Check the model id. | `/tmp/cn-docs/zhipu-apicode.txt` (1211) |
| `400` | `当前模型不支持 ${method} 调用方式` | The model does not support this call method (`1212`). | Use a supported method. | `/tmp/cn-docs/zhipu-apicode.txt` (1212) |
| `400` | `未正常接收到 ${field} 参数` | A required field was not received (`1213`). | Supply the field. | `/tmp/cn-docs/zhipu-apicode.txt` (1213) |
| `400` | `${field} 参数非法。请检查文档` | The field is invalid (`1214`). | Fix the field. | `/tmp/cn-docs/zhipu-apicode.txt` (1214) |
| `400` | `${field1} 与 ${field2} 不能同时设置，请检查文档` | Two mutually exclusive fields both set (`1215`). | Send only one. | `/tmp/cn-docs/zhipu-apicode.txt` (1215) |
| `400` | `API ${API_name} 已下线` | The API has been taken offline (`1221`). | Migrate off it. | `/tmp/cn-docs/zhipu-apicode.txt` (1221) |
| `400` | `API ${API_name} 不存在` | The API does not exist (`1222`). | Fix the API name. | `/tmp/cn-docs/zhipu-apicode.txt` (1222) |
| `400` | `Prompt 超长` | The prompt is too long (`1261`). | Shorten it or use a larger-context model. | `/tmp/cn-docs/zhipu-apicode.txt` (1261) |
| `400` | `系统检测到输入或生成内容可能包含不安全或敏感内容，请您避免输入易产生敏感内容的提示语，感谢您的配合` | Unsafe/sensitive content in the **input or the generated output** (`1301`). | Reword; avoid prompts that tend to produce sensitive content. A retry of identical content fails again. | `/tmp/cn-docs/zhipu-apicode.txt` (1301) |
| `429` | `您的账户已欠费，请充值后重试` | The account is in arrears (`1113`). | Top up. | `/tmp/cn-docs/zhipu-apicode.txt` (1113) |
| `429` | `您的账户已达到速率限制，请您控制请求频率` | Account rate limit reached (`1302`). | Reduce concurrency, add a queue, avoid flood-peak bursts and fixed-interval retries; optionally raise the benefit tier. | `/tmp/cn-docs/zhipu-ratelimit.txt` (错误码 1302) · `/tmp/cn-docs/zhipu-apicode.txt` |
| `429` | `该模型当前访问量过大，请您稍后再试` | The model is over-accessed — Zhipu classes this as **platform service overload** (`1305`). | Retry later with a longer interval; degrade or defer if allowed. | `/tmp/cn-docs/zhipu-ratelimit.txt` (错误码 1305) · `/tmp/cn-docs/zhipu-apicode.txt` |
| `429` | `已达到 ${number} ${unit} 的使用上限。您的限额将在 ${next_flush_time} 重置` | A usage cap is reached; the message states when the limit resets (`1308`). | Wait until `${next_flush_time}` or upgrade. | `/tmp/cn-docs/zhipu-apicode.txt` (1308) |
| `429` | `您的 GLM Coding Plan 套餐已到期，暂无法使用，前往官方续订后即可恢复 https://bigmodel.cn/claude-code` | The GLM Coding Plan expired (`1309`). | Renew. | `/tmp/cn-docs/zhipu-apicode.txt` (1309) |
| `429` | `您已达到每周/每月使用上限，您的限额将在 ${next_flush_time} 重置` | Weekly/monthly cap reached (`1310`). | Wait for reset or upgrade. | `/tmp/cn-docs/zhipu-apicode.txt` (1310) |
| `429` | `当前订阅套餐暂未开放 ${model_name} 权限` | The subscription does not open `${model_name}` (`1311`). | Upgrade or switch model. | `/tmp/cn-docs/zhipu-apicode.txt` (1311) |
| `429` | `您的账户当前使用模式不符合公平使用策略，请求频率已受到限制。详情请参阅《条款与协议-订阅及自动续费协议》，如需恢复请前往个人中心-编程套餐总览-顶部申请解除限制` | Fair-use-policy violation; the request rate is restricted (`1313`). | Apply to lift it in 个人中心 → 编程套餐总览. No backoff clears this. | `/tmp/cn-docs/zhipu-apicode.txt` (1313) |
| `429` | `您的企业套餐已失效，请联系企业管理员。` | The enterprise plan lapsed (`1314`). | Contact the enterprise admin. | `/tmp/cn-docs/zhipu-apicode.txt` (1314) |
| `429` | `该 API Key 仅限企业编程套餐场景使用，请到官网更换对应产品类型的 API Key` | The key is enterprise-coding-plan-only (`1315`). | Replace with a key of the right product type. | `/tmp/cn-docs/zhipu-apicode.txt` (1315) |
| `429` | `已达到 5 小时使用上限。主账号余额不足，无法使用超额按量付费。您的限额将在 {next_flush_time} 重置。` | 5-hour cap reached and the main account cannot fund overage (`1316`). | Wait for the reset or top up the main account. | `/tmp/cn-docs/zhipu-apicode.txt` (1316) |
| `429` | `已达到 7 天使用上限。主账号余额不足，无法使用超额按量付费。您的限额将在 {next_flush_time} 重置。` | 7-day cap plus insufficient balance (`1317`). | Same on the weekly window. | `/tmp/cn-docs/zhipu-apicode.txt` (1317) |
| `429` | `已达到 5 小时使用上限，且已达子账号月消费上限，无法使用超额按量付费，请联系管理员调整。您的限额将在 {next_flush_time} 重置。` | 5-hour cap plus the sub-account's monthly spend ceiling (`1318`). | Ask the admin to raise the cap. | `/tmp/cn-docs/zhipu-apicode.txt` (1318) |
| `429` | `已达到 7 天使用上限，且已达子账号月消费上限，无法使用超额按量付费，请联系管理员调整。您的限额将在 {next_flush_time} 重置。` | 7-day cap plus sub-account monthly ceiling (`1319`). | Same on the weekly window. | `/tmp/cn-docs/zhipu-apicode.txt` (1319) |
| `429` | `已达到 5 小时使用上限，且已达企业级月消费上限，无法使用超额按量付费，请联系管理员调整。您的限额将在 {next_flush_time} 重置。` | 5-hour cap plus the enterprise monthly ceiling (`1320`). | Ask the enterprise admin. | `/tmp/cn-docs/zhipu-apicode.txt` (1320) |
| `429` | `已达到 7 天使用上限，且已达企业级月消费上限，无法使用超额按量付费，请联系管理员调整。您的限额将在 {next_flush_time} 重置。` | 7-day cap plus enterprise monthly ceiling (`1321`). | Same on the weekly window. | `/tmp/cn-docs/zhipu-apicode.txt` (1321) |
| `500` | `内部错误` | Internal error with **no business code**. | Retry later; contact support if persistent. | `/tmp/cn-docs/zhipu-apicode.txt` (row: business code `-`) |
| `500` | `API 调用失败` | API call failed (`1200`). | Retry later. | `/tmp/cn-docs/zhipu-apicode.txt` (1200) |
| `500` | `API 调用流程出错` | API call flow errored (`1230`). | Retry later. | `/tmp/cn-docs/zhipu-apicode.txt` (1230) |
| `500` | `网络错误，错误id： ${error_id} ，请联系客服` | Network error with an error id (`1234`). | Retry; if persistent contact support **with the `${error_id}`**. | `/tmp/cn-docs/zhipu-apicode.txt` (1234) |
| streaming | (no error body) — the abnormal reason is returned in the response body's `finish_reason` parameter | "When calling with streaming (SSE), if the API terminates abnormally during inference, the above error codes are not returned; instead, the abnormal reason is returned in the `finish_reason` parameter of the response body." | A mid-stream failure has **no status code and no error code** to classify: the caller must read `finish_reason` on the final chunk. Any router that only inspects HTTP status will treat an aborted stream as a success. | `/tmp/cn-docs/zhipu-apicode.txt` (note after the error-response example) |

## Not established

- **The `finish_reason` values that represent an abnormal streaming termination.** The error page refers the reader to the `finish_reason` parameter description but does not enumerate them, and that page was not fetched. Checked: `/tmp/cn-docs/zhipu-apicode.txt`.
- **Whether any Zhipu message is available in English.** The catalogue is entirely Chinese; no English twins are published on the captured pages. Checked: `/tmp/cn-docs/zhipu-apicode.txt`.
- **Whether the `${...}` placeholders are substituted with values or with the literal placeholder text.** The docs show them as `${field}`, `${number} ${unit}`, `${next_flush_time}`, `${model_name}`, `${API_name}`, `${method}`, `${error_id}` — all template syntax, so substitution is implied but not demonstrated with a real body. Checked: `/tmp/cn-docs/zhipu-apicode.txt`.
- **Whether any message carries a machine-readable `type` field** (OpenAI-style `invalid_request_error` etc.). The envelope has only `code` and `message`. Checked: the 401 example body in `/tmp/cn-docs/zhipu-apicode.txt` and the live probes.
- **Any verbatim body for `403` or `500`** — only the status and code are documented, plus the one `401` example. Checked: the whole of `/tmp/cn-docs/zhipu-apicode.txt`; the probes reached only `401`.
- **Whether `X-Request-ID` is returned on every route.** It was observed only on `POST /chat/completions`. Checked: `/tmp/cn-docs/probes/zhipu.txt`.