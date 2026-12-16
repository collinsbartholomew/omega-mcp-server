# SPARK — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

iFlytek's MaaS documentation presents the error table as four columns — **HTTP
Code, Error Code, 原因 (cause), 解决办法 (remedy)** — with the instruction: "接口
调用失败时，可结合 HTTP Code、Error Code、原因和解决办法定位问题" (when a call
fails, locate the problem by combining the HTTP Code, Error Code, cause and
remedy). No message strings are published; the table's cause column is the
authoritative text, and the live legacy-host responses are bare Kong strings.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| legacy `401` | `{"message":"Unauthorized"}` (header `Server: kong/1.3.0`) | No credential on `POST https://spark-api.xf-yun.com/v1/chat/completions`. | Supply the key. This is Kong's own envelope — no `type`, no `param`, no `code`. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| legacy `403` | `{"message":"not found"}` | Returned for **both** `GET /models` and `GET /nonexistent` on the legacy host. | Kong answers 403 for an unknown route, so a bad path and an authorization failure are indistinguishable — and there is no 404 at all. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| MaaS `400` | (cause text) `输入格式不正确` — Error Code `10005` | The input format is incorrect. | Modify the request per the hint; contact technical support if it persists. | `/tmp/cn-docs/spark-product.txt` (`https://static.xfyun.cn/doc/spark/产品使用说明.html`, 1.2) |
| MaaS `400` | (cause text) `输入内容包含敏感内容` — `10013` | The input contains sensitive content. | "请规整输入". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `400` | (cause text) `输出内容包含敏感内容` — `10014` | The output contains sensitive content. | "请规整输入" — change the input. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `400` | (cause text) `部分参数不支持` — `10163` | Some parameters are unsupported. | Modify the request per the hint. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `400` | (cause text) `序列过长` — `10224` | The sequence is too long. | "调整输入大小". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `400` | (cause text) `未使用正确的 model_id` — `10404` | The wrong `model_id` was used. | Consult the docs or contact technical support. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `400` | (cause text) `输入格式不正确` — `10305` | The input format is incorrect. | Modify the request per the hint. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `400` | (cause text) `输入内容包含敏感内容` — `10313` | The input contains sensitive content. | "请规整输入". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `400` | (cause text) `输出内容包含敏感内容` — `10314` | The output contains sensitive content. | "请规整输入". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `400` | (cause text) `服务器内部错误` — `10042` | A server internal error. | "请稍后重试" — retry later. Delivered as a **400**. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `401` | (cause text) `未使用正确的 APIKEY` — no Error Code | The wrong API Key was used. | "请检查 APIKEY 是否正确；若无 APIKEY，则先创建". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `403` | (cause text) `AppID 没有对应授权` — `11200` | The AppID has no authorization. | Open the authorization per the API-integration doc. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `403` | (cause text) `使用套餐不允许的模型` — `11221` | A model not permitted by the plan was used. | "请使用套餐内的模型；若已购买，请稍后 2-3 分钟再请求". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `429` | (cause text) `当日使用量达到上限` — `11201` | The daily usage cap was reached. | "请控制请求速率". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `429` | (cause text) `QPS 超限` — `11202` | QPS over the limit. | "请控制请求速率". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `429` | (cause text) `并发路数或者 TPM 超限` — `11203` | Concurrency paths or TPM over the limit. | "请控制请求速率". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `429` | (cause text) `TPM 超限` — `11210` | TPM over the limit. | "请控制请求速率". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `500` | (cause text) `内部工具报错` — `10020` | An internal tool errored. | "请联系技术支持". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `500` | (cause text) `服务内部错误` — `10041` | A service internal error. | Contact technical support. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `500` | (cause text) `服务内部错误` — `10011` | A service internal error. | Contact technical support. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `500` | (cause text) `引擎服务内部错误` — `10012` | An engine service internal error. | Contact technical support. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `500` | (cause text) `引擎服务内部错误` — `10912` | An engine service internal error. | Contact technical support. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `500` | (cause text) `服务内部错误` — `10222` | A service internal error. | Contact technical support. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `500` | (cause text) `服务内部错误` — `10223` | A service internal error. | Contact technical support. | `/tmp/cn-docs/spark-product.txt` |
| MaaS `500` | (cause text) `与后端引擎连接超时` — `10051` | The backend-engine connection timed out. | "请减少路数请求或者等待后重试". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `503` | (cause text) `引擎并发路数不足` — `10110` | Insufficient engine concurrency paths. | "请减少路数请求或者等待后重试". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `503` | (cause text) `引擎排队较多` — `10010` | The engine queue is long. | "请等待后重试". | `/tmp/cn-docs/spark-product.txt` |
| MaaS `503` | (cause text) `引擎并发路数不足` — `10310` | Insufficient engine concurrency paths. | "请减少路数请求或者等待后重试". | `/tmp/cn-docs/spark-product.txt` |
| success | `Authorization: Bearer $SPARK_API_PASSWORD` and API Key `ak-f30b1********fc84b82e86a`, Model ID `spark-x2.5` | The documented credential forms for the MaaS host. | Use the API Key (prefixed `ak-`) as the bearer token. | `/tmp/cn-docs/spark-product.txt` (1.1 API接入) |
| batch | `{"id":"file-abc123","object":"file","bytes":120000,"created_at":1677610602,"filename":"mydata.jsonl","purpose":"batch"}` | The file-upload response shape on `spark-api-open.xf-yun.com/v1`. | Log the `file_id` for the batch lifecycle. | `/tmp/cn-docs/spark-batch.txt` (`https://static.xfyun.cn/doc/spark/BatchAPI.html`) |
| batch | `{"id":"file-abc123","deleted":true}` | The file-deletion response shape. | Confirm deletion before re-uploading. | `/tmp/cn-docs/spark-batch.txt` |

## Not established

- **Any verbatim message string for the MaaS codes.** The docs publish cause and remedy columns, not message text; no example error body appears. Checked: `/tmp/cn-docs/spark-product.txt`.
- **The envelope shape on the MaaS host** (no error JSON is published, and no authenticated probe was possible). Checked: `/tmp/cn-docs/spark-product.txt`.
- **Any message for the legacy host beyond `Unauthorized` and `not found`.** Only those two were reachable. Checked: the probes.
- **The inline legacy code set** (`20003`, `20008`, `20009`, `24003`, `22000`–`22002`, `24007`) recorded by the earlier pass — no page publishing them was located in this pass. Checked: `/tmp/cn-docs/spark-product.txt`, `/tmp/cn-docs/spark-errquery.txt`, `/tmp/cn-docs/spark-batch.txt`, the probes, and a DuckDuckGo site search.
- **Whether a `429`/`503` carries `Retry-After`.** Not documented; not observed. Checked: both sources.
- **Any Chinese-language variants of the legacy host's strings.** Kong's strings are language-neutral. Checked: the probes.