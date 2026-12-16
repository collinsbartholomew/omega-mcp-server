# STEPFUN — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

StepFun publishes **cause-and-remedy prose rather than message strings**, in both
English and Chinese. The observed envelope is OpenAI-shaped with `type` but no
`param` and no `code`. The organization-credit codes add an **error identifier**
field that the docs say is the only reliable discriminator, because two of them
share HTTP `429` with rate limiting.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error":{"message":"Incorrect API key provided","type":"invalid_api_key"}}` | Authentication failed. **Observed live**, identical on `GET /models` and `POST /chat/completions` at `https://api.stepfun.com/v1`, with headers `Server: volcalb` and `X-Upstream-Latency: 0`. | Double-check the key; contact support if it persists. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` · `/tmp/cn-docs/sfun-exc.txt` (`https://platform.stepfun.ai/docs/en/guides/developer/exception`) |
| `404` | (empty body) | The path is incorrect and the resource cannot be found. **Observed live.** | Verify the path against the docs, "including casing and special characters". | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` · `/tmp/cn-docs/sfun-exc.txt` |
| `400` | (English) "The request exceeded parameter constraints." · (Chinese) `请求参数格式不正确，可能原因如下：1.图片无法下载 2.图片数量超过限制 3.该模型不支持视频输入 4.模型不存在或无权限 5.参数值不合法` | Parameter constraints exceeded — five enumerated causes covering undownloadable images, image-count limits, video-input support, model existence/permission and invalid values. | "请参照文档正确传递参数信息". For UGC input, validate against StepFun's limits before sending. | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` (`https://platform.stepfun.com/docs/zh/api-reference/error-codes`) |
| `401` | (English) "Authentication failed, often due to an incorrect API key." · (Chinese) `认证无效` | Authentication is invalid. | "确保使用正确的 API 密钥". | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `402` | (English) "Your balance is insufficient for this call." · (Chinese) `余额不足` | The account balance is insufficient. | "确保账户里面有足够余额" — recharge on the StepFun console. | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `404` | (English) "The request path is incorrect and the resource cannot be found." · (Chinese) `请求路径不正确` | The path is wrong. | "请参照文档修复请求路径信息". | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `429` | (English) "You exceeded the allowed request rate." · (Chinese) `请求的资源超限，可能原因是您发送请求太快，超过了速率限制` | Rate limit exceeded. | "请稍候重试您的请求" — and, per the English text, "recharge to raise your rate limit. For higher limits beyond recharge, contact us." | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `451` | (English) "The request or model response failed a safety check." · (Chinese) `请求内容或者响应内容未审核通过` | A safety check failed on the request or the response. | "修改请求信息后再重试" — and "add safety review upstream so users get early feedback about problematic content." | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `500` | (English) "A server-side issue occurred." · (Chinese) `我们服务器上的问题` | A server-side problem. | "稍等片刻后重试请求，如果问题仍然存在，请联系我们". | `/tmp/cn-docs/sfun-exc.txt` · `/tmp/cn-docs/sfun-err-zh.txt` |
| `503` | (Chinese) `目前服务器负载过高` | The server is currently overloaded. | "请稍候重试您的请求". | `/tmp/cn-docs/sfun-err-zh.txt` |
| `402` + `insufficient_credit` | 组织资金池（自有余额与授信剩余）不足 — the organization fund pool (own balance + remaining credit) is insufficient. | Organization credit exhaustion. | "由主账号充值或还款" — the **primary account** recharges or repays. The identifier distinguishes this from a plain balance 402. | `/tmp/cn-docs/sfun-err-zh.txt` (组织额度相关错误码) |
| `429` + `project_credit_limit_exceeded` | 项目达到当期 Credit 上限 — the project reached its current-period Credit ceiling. | Project credit exhaustion. | "由主账号调高项目上限，或等待下月 1 号重置". | `/tmp/cn-docs/sfun-err-zh.txt` |
| `429` + `member_project_credit_limit_exceeded` | 成员在该项目内达到当期 Credit 上限 — the member reached their Credit ceiling in the project. | Member credit exhaustion. | "由主账号调高该成员的上限，或等待下月 1 号重置". | `/tmp/cn-docs/sfun-err-zh.txt` |
| `finish_reason` | `stop` / `length` / `content_filter` / `tool_calls` | Normal completion / cut off by `max_tokens` / failed a safety check / wants to call a function. | "Process the message as-is" (`stop`); handle truncation (`length`); "add a safety layer earlier" (`content_filter`); "execute it and pass the result into the next request" (`tool_calls`). | `/tmp/cn-docs/sfun-exc.txt` (Model-level errors) |
| streaming skeleton | `if choice.finish_reason == "stop": …` / `if choice.finish_reason == "content_filter": …` | The documented streaming-handling skeleton: branch per choice on `finish_reason`. | Inspect `finish_reason` on **each chunk**, because generation can end mid-stream. | `/tmp/cn-docs/sfun-exc.txt` (Handling streaming responses) |

## Not established

- **Any verbatim message string beyond the live `Incorrect API key provided`.** StepFun publishes cause/remedy prose only. Checked: `/tmp/cn-docs/sfun-exc.txt`, `/tmp/cn-docs/sfun-err-zh.txt`, `/tmp/cn-docs/probes/rest.txt`.
- **The JSON envelope for the Chinese catalogue's codes** (no example error body is published). Checked: `/tmp/cn-docs/sfun-err-zh.txt`.
- **The field name carrying the error identifier** (`insufficient_credit`, `project_credit_limit_exceeded`, `member_project_credit_limit_exceeded`) — the docs name it 错误标识 but do not show the JSON key. Checked: `/tmp/cn-docs/sfun-err-zh.txt`.
- **Whether a `429`/`503` carries `Retry-After`.** Not documented; not observed. Checked: both doc pages and the probes.
- **Any Chinese-language variants of the live 401 string.** Only the English string was observed. Checked: the probes.
- **Whether `451` distinguishes request-side from response-side failures in the body.** The prose covers both without separating them. Checked: `/tmp/cn-docs/sfun-exc.txt`.
- **Whether the model-level `finish_reason` values include anything beyond the four listed.** Checked: `/tmp/cn-docs/sfun-exc.txt`.