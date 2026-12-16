# SPARK — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

iFlytek Spark runs **two API generations**, and the inventory's base URL points at
the legacy one:

- **星辰 MaaS (new)**: `https://maas-api.cn-huabei-1.xf-yun.com/v2/chat/completions`
  (plus `/v1/responses` and `/anthropic/v1/messages`), documented with a **31-code
  error table** and a full rate-limit specification. Auth is `Authorization: Bearer
  $SPARK_API_PASSWORD` with an `ak-…` API Key and a Model ID (`spark-x2.5`).
- **Legacy**: `https://spark-api.xf-yun.com/v1`, fronted by **Kong**
  (`Server: kong/1.3.0` on every response). The 2026-12-14 probe of this host
  returned bare-text bodies (`{"message":"Unauthorized"}`, `{"message":"not found"}`)
  with no error-code field, so its catalogue is not documented in the pages
  captured here. Its batch surface lives on a third host,
  `spark-api-open.xf-yun.com/v1`.

The status/`Error Code` table below is the MaaS catalogue. TRANSIENT OVERLOAD:
`429` (`11201`, `11202`, `11203`, `11210`), `503` (`10110`, `10010`, `10310`),
`500` when the code is `10042`. PERMANENT REJECTION: `400` (all ten codes),
`401`, `403` (`11200`, `11221`), `500` except `10042`.

## MaaS error codes

| HTTP Code | Error Code | 原因 (cause) | 解决办法 (remedy) | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|---|
| `400` | `10005` | 输入格式不正确 — the input format is incorrect. | Modify the request per the hint; if it persists, contact technical support. | Error (PERMANENT REJECTION) | Fix the request body. | `/tmp/cn-docs/spark-product.txt` (`https://static.xfyun.cn/doc/spark/产品使用说明.html`, 1.2 错误码速查) |
| `400` | `10013` | 输入内容包含敏感内容 — the input contains sensitive content. | "请规整输入" — tidy up the input. | Error (PERMANENT REJECTION, policy-scope) | Change the input. | `/tmp/cn-docs/spark-product.txt` |
| `400` | `10014` | 输出内容包含敏感内容 — the output contains sensitive content. | "请规整输入" — tidy up the input. | Error (PERMANENT REJECTION, policy-scope) | Change the **input**; the remedy is upstream and retrying identical content re-fails. | `/tmp/cn-docs/spark-product.txt` |
| `400` | `10163` | 部分参数不支持 — some parameters are unsupported. | Modify the request per the hint; if it persists, contact technical support. | Error (PERMANENT REJECTION) | Remove the unsupported parameter. | `/tmp/cn-docs/spark-product.txt` |
| `400` | `10224` | 序列过长 — the sequence is too long. | "调整输入大小" — adjust the input size. | Error (PERMANENT REJECTION) | Shorten the input. | `/tmp/cn-docs/spark-product.txt` |
| `400` | `10404` | 未使用正确的 model_id — the wrong `model_id` was used. | Consult the documentation or contact technical support. | Error (PERMANENT REJECTION, model-scope) | Fix the model id. | `/tmp/cn-docs/spark-product.txt` |
| `400` | `10305` | 输入格式不正确 — the input format is incorrect. | Modify the request per the hint; if it persists, contact technical support. | Error (PERMANENT REJECTION) | Fix the request body. | `/tmp/cn-docs/spark-product.txt` |
| `400` | `10313` | 输入内容包含敏感内容 — the input contains sensitive content. | "请规整输入". | Error (PERMANENT REJECTION, policy-scope) | Change the input. | `/tmp/cn-docs/spark-product.txt` |
| `400` | `10314` | 输出内容包含敏感内容 — the output contains sensitive content. | "请规整输入". | Error (PERMANENT REJECTION, policy-scope) | Change the input. | `/tmp/cn-docs/spark-product.txt` |
| `400` | `10042` | 服务器内部错误 — a server internal error. | "请稍后重试" — retry later. | Error (**TRANSIENT OVERLOAD delivered as a 400**) | Retry later. Note the status/class mismatch: an internal server error is returned with HTTP **400**, so a caller that treats all 400s as permanent will drop a retryable fault. | `/tmp/cn-docs/spark-product.txt` |
| `401` | — (no Error Code) | 未使用正确的 APIKEY — the wrong API Key was used. | "请检查 APIKEY 是否正确；若无 APIKEY，则先创建" — check the key; if none exists, create one first. | Error (PERMANENT REJECTION, account-scope) | Fix or create the key. The MaaS catalogue publishes **no Error Code** for 401 — the only status with an empty code cell. | `/tmp/cn-docs/spark-product.txt` |
| `403` | `11200` | AppID 没有对应授权 — the AppID has no corresponding authorization. | Consult the API-integration doc and open the authorization. | Error (PERMANENT REJECTION, account-scope) | Activate the authorization for the AppID. | `/tmp/cn-docs/spark-product.txt` |
| `403` | `11221` | 使用套餐不允许的模型 — a model not permitted by the plan was used. | "请使用套餐内的模型；若已购买，请稍后 2-3 分钟再请求" — use a model inside the plan; if already purchased, wait **2–3 minutes** and request again. | Error (PERMANENT REJECTION on the "wrong plan" branch; TRANSIENT on the "just purchased" branch) | The docs give a concrete propagation delay: after purchasing, wait 2–3 minutes before the entitlement is visible. A caller that retries immediately after a purchase will see 403s. | `/tmp/cn-docs/spark-product.txt` |
| `429` | `11201` | 当日使用量达到上限 — the daily usage cap was reached. | "请控制请求速率" — control the request rate. | Error (PERMANENT REJECTION until the day rolls) | Wait for the daily reset. Note the remedy text says "control the request rate", but the cause is a **daily** cap — so backoff will not help. | `/tmp/cn-docs/spark-product.txt` |
| `429` | `11202` | QPS 超限 — QPS over the limit. | "请控制请求速率". | Error (TRANSIENT OVERLOAD — bench it) | Reduce the request rate. | `/tmp/cn-docs/spark-product.txt` |
| `429` | `11203` | 并发路数或者 TPM 超限 — concurrency paths or TPM over the limit. | "请控制请求速率". | Error (TRANSIENT OVERLOAD — bench it) | Reduce concurrency or token rate. | `/tmp/cn-docs/spark-product.txt` |
| `429` | `11210` | TPM 超限 — TPM over the limit. | "请控制请求速率". | Error (TRANSIENT OVERLOAD — bench it) | Reduce the token rate. | `/tmp/cn-docs/spark-product.txt` |
| `500` | `10020` | 内部工具报错 — an internal tool errored. | "请联系技术支持" — contact technical support. | Error (TRANSIENT OVERLOAD) | Retry later; contact support if persistent. | `/tmp/cn-docs/spark-product.txt` |
| `500` | `10041` | 服务内部错误 — a service internal error. | Contact technical support. | Error (TRANSIENT OVERLOAD) | Retry later; contact support. | `/tmp/cn-docs/spark-product.txt` |
| `500` | `10011` | 服务内部错误 — a service internal error. | Contact technical support. | Error (TRANSIENT OVERLOAD) | Retry later; contact support. | `/tmp/cn-docs/spark-product.txt` |
| `500` | `10012` | 引擎服务内部错误 — an engine service internal error. | Contact technical support. | Error (TRANSIENT OVERLOAD) | Retry later; contact support. | `/tmp/cn-docs/spark-product.txt` |
| `500` | `10912` | 引擎服务内部错误 — an engine service internal error. | Contact technical support. | Error (TRANSIENT OVERLOAD) | Retry later; contact support. | `/tmp/cn-docs/spark-product.txt` |
| `500` | `10222` | 服务内部错误 — a service internal error. | Contact technical support. | Error (TRANSIENT OVERLOAD) | Retry later; contact support. | `/tmp/cn-docs/spark-product.txt` |
| `500` | `10223` | 服务内部错误 — a service internal error. | Contact technical support. | Error (TRANSIENT OVERLOAD) | Retry later; contact support. | `/tmp/cn-docs/spark-product.txt` |
| `500` | `10051` | 与后端引擎连接超时 — the connection to the backend engine timed out. | "请减少路数请求或者等待后重试" — reduce the number of concurrent paths or wait and retry. | Error (TRANSIENT OVERLOAD) | Reduce concurrency or retry later. | `/tmp/cn-docs/spark-product.txt` |
| `503` | `10110` | 引擎并发路数不足 — insufficient engine concurrency paths. | "请减少路数请求或者等待后重试". | Error (TRANSIENT OVERLOAD — bench it) | Reduce concurrency or retry later. | `/tmp/cn-docs/spark-product.txt` |
| `503` | `10010` | 引擎排队较多 — the engine has a long queue. | "请等待后重试" — wait and retry. | Error (TRANSIENT OVERLOAD — bench it) | Retry later. | `/tmp/cn-docs/spark-product.txt` |
| `503` | `10310` | 引擎并发路数不足 — insufficient engine concurrency paths. | "请减少路数请求或者等待后重试". | Error (TRANSIENT OVERLOAD — bench it) | Reduce concurrency or retry later. | `/tmp/cn-docs/spark-product.txt` |

## Legacy host (observed)

| Status | Body | Meaning | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"message":"Unauthorized"}` (header `Server: kong/1.3.0`) | No credential on `POST https://spark-api.xf-yun.com/v1/chat/completions`. | Supply the key. Note this envelope is **Kong's**, not an OpenAI or iFlytek error envelope, and carries no error code. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `403` | `{"message":"not found"}` (header `Server: kong/1.3.0`) | Returned for **both** `GET /models` and `GET /nonexistent` on the legacy host. | Kong answers 403 for an unknown route here, so a wrong path is indistinguishable from an authorization problem — and there is no 404 signal at all. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |

## Not established

- **Any error-code catalogue for the legacy host `spark-api.xf-yun.com/v1`.** The captured pages document the MaaS host; the legacy host's responses were bare Kong strings with no `Error Code`. Checked: `/tmp/cn-docs/spark-product.txt`, `/tmp/cn-docs/spark-errquery.txt` (1,522 bytes — a JS shell), and the probes.
- **The inline code set the original pass recorded for the legacy contract** (`400/20003`, `400/20008`, `404/20009`, `400/24003`, `429/22000/22001/22002`, `24007`, and mid-stream HTTP-200 error frames). Those codes are **not** in the MaaS table captured here and no page was located that publishes them, so they are carried forward from the earlier pass without an on-disk citation in this pass. Checked: `/tmp/cn-docs/spark-product.txt`, `/tmp/cn-docs/spark-errquery.txt`, `/tmp/cn-docs/spark-batch.txt`, the probes, and a DuckDuckGo search restricted to `site:xfyun.cn` for those code numbers (which surfaced only the general error-code query page).
- **Whether a `429`/`503` carries `Retry-After` or rate-limit headers.** Not documented; the only header observed live was `Server: kong/1.3.0`. Checked: `/tmp/cn-docs/spark-product.txt` and the probes.
- **Whether the MaaS `Error Code` appears in a body field or only in the documentation table.** The docs present the table but no example body. Checked: `/tmp/cn-docs/spark-product.txt`.
- **Any status beyond 400/401/403/429/500/503** (e.g. `404`, `409`, `413`, `422`, `502`, `504`). Checked: the whole 1.2 table.
- **Whether the MaaS and legacy hosts share an error catalogue.** Not stated. Checked: the captured pages.