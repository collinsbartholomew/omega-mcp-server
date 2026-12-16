# ZAI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

The envelope is documented as: "Errors are always returned as JSON, with a
top-level `error` object that includes a `code` and `message` value."

```json
{ "error": { "code": "1214", "message": "Parameter `${field}` is invalid. Please check the documentation." } }
```

Codes are numeric strings; every message is English on this platform (the China
sibling publishes the same table in Chinese).

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error":{"code":"1001","message":"Authentication parameter not received in Header, unable to authenticate"}}` | No auth parameter in the header. **Observed live** — the exact body returned unauthenticated by `GET /models`, `POST /chat/completions` and `GET /nonexistent` on `https://api.z.ai/api/paas/v4`, identical to the docs' curl example. | Send the credential header. | `/tmp/cn-docs/zai-apicode.txt` (Error Example: `< HTTP/2 401 … {"error":{"code":"1001","message":"Authentication parameter not received in Header, unable to authenticate"}}`) · 2026-12-14 probes `/tmp/cn-docs/probes/zai.txt` |
| `401` | `Authentication Failed` (`1000`) | Generic authentication failure. | Check the credential. | `/tmp/cn-docs/zai-apicode.txt` |
| `401` | `Authentication Token expired, please regenerate/obtain` (`1003`) | Token expired. | Regenerate/obtain a new token. | `/tmp/cn-docs/zai-apicode.txt` |
| `401` | `Need Two-Factor Authentication` (`1005`) | Second-factor auth required on the account. | Complete the 2FA login. | `/tmp/cn-docs/zai-apicode.txt` |
| `403` | `You do not have permission to access ${API_name}` (`1220`) | No permission for the named API. | Request access. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `Invalid API parameter, please check the documentation.` (`1210`) | Parameters wrong. | Fix per the documentation. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `Unknown Model, please check the model code.` (`1211`) | The model id is unknown. | Check the model code. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `Current model does not support ${method} call method` (`1212`) | The model does not support this invocation method. | Use a supported method. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `Parameter ${field} was not received.` (`1213`) | A required parameter was not received. | Supply the field. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `Parameter ${field} is invalid. Please check the documentation.` (`1214`) | The field is invalid. | Fix the field. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `${field1}` and `${field2}` cannot be set simultaneously, please check the documentation (`1215`) | Two mutually exclusive fields both set. | Send only one. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `API ${API_name} has been taken offline` (`1221`) | The API was retired. | Migrate off it. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `API ${API_name} does not exist` (`1222`) | The API does not exist. | Fix the API name. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `Prompt too long` (`1261`) | The prompt exceeds the model's limit. | Shorten it or switch model. | `/tmp/cn-docs/zai-apicode.txt` |
| `400` | `System detected potentially unsafe or sensitive content in input or generation. Please avoid using prompts that may generate sensitive content. Thank you for your cooperation.` (`1301`) | Unsafe/sensitive content in the input **or the generation**. | Reword the prompt; a retry of identical content re-fails. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Insufficient balance or no resource package. Please recharge.` (`1113`) | No balance and no resource package. | Recharge or acquire a resource package. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Rate limit reached for requests` (`1302`) | Account rate limit reached. | Reduce concurrency, add a queue, avoid flood-peak and fixed-interval retries; raise the tier where applicable. | `/tmp/cn-docs/zai-apicode.txt` · `/tmp/cn-docs/zai-usagepolicy.txt` |
| `429` | `The service may be temporarily overloaded, please try again later` (`1305`) | Platform-side overload. Retry later, avoid immediate high-frequency retries, degrade or defer when allowed. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Usage limit reached for {number} {unit}. Your limit will reset at {next_flush_time}` (`1308`) | A usage cap is reached; the reset time is stated. | Wait until the stated reset or upgrade. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Your GLM Coding Plan package has expired and is temporarily unavailable. You can resume using it after renewing the subscription on the official website. https://z.ai/subscribe` (`1309`) | The GLM Coding Plan subscription expired. | Renew. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Weekly/Monthly Limit Exhausted. Your limit will reset at {next_flush_time}` (`1310`) | Weekly/monthly cap reached. | Wait or upgrade. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Your current subscription plan does not yet include access to ${model_name}` (`1311`) | The plan does not include that model. | Upgrade or switch model. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Your account's current usage pattern does not comply with the Fair Usage Policy, and your request frequency has been limited. For details, please refer to the Subscription Service Agreement. To restore access, please submit a request.` (`1313`) | Fair-usage-policy violation. | Submit the appeal request; no backoff clears this. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Your enterprise package has expired. Please contact your enterprise administrator.` (`1314`) | Enterprise package lapsed. | Contact the enterprise admin. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `This API Key is limited to enterprise coding package scenarios. Please go to the official website to replace the API Key of the corresponding product type.` (`1315`) | The key is enterprise-coding-plan-only. | Replace with a key of the right product type. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Usage limit reached for the past 5 hours. Insufficient balance for extra usage. Resets at {next_flush_time}.` (`1316`) | 5-hour cap plus insufficient balance for extra usage. | Wait or top up. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Usage limit reached for the past 7 days. Insufficient balance for extra usage. Resets at {next_flush_time}.` (`1317`) | 7-day cap plus insufficient balance. | Same on the weekly window. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Usage limit reached for the past 5 hours. Extra usage is not available due to monthly spend limit. Resets at {next_flush_time}.` (`1318`) | 5-hour cap plus a monthly spend limit blocking extra usage. | Ask the administrator to adjust the monthly spend limit. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Usage limit reached for the past 7 days. Extra usage is not available due to monthly spend limit. Resets at {next_flush_time}.` (`1319`) | 7-day cap plus monthly spend limit. | Same on the weekly window. | `/tmp/cn-docs/zai-apicode.txt` |
| `429` | `Usage limit reached for the past 5 hours. Extra usage is not available due to monthly spend limit. Resets at {next_flush_time}.` (`1320`) | Same sentence as `1318`/`1319` on Z.ai's page; ZHIPU's Chinese original assigns `1320` to the **enterprise-level** monthly spend ceiling (and `1318`/`1319` to the **sub-account** ceiling). | Prefer ZHIPU's wording for the enterprise/sub-account distinction; on the international page the two are indistinguishable by text. | `/tmp/cn-docs/zai-apicode.txt` · `/tmp/cn-docs/zhipu-apicode.txt` (1318 vs 1320) |
| `429` | `Usage limit reached for the past 7 days. Extra usage is not available due to monthly spend limit. Resets at {next_flush_time}.` (`1321`) | Same as `1320` on the weekly window. | Same as above. | `/tmp/cn-docs/zai-apicode.txt` |
| `500` | `Internal Error` (no business code) | Internal error. | Retry later; contact support if persistent. | `/tmp/cn-docs/zai-apicode.txt` |
| `500` | `API Call Error` (`1200`) | API call failed. | Retry later. | `/tmp/cn-docs/zai-apicode.txt` |
| `500` | `API call process error` (`1230`) | The API call flow errored. | Retry later. | `/tmp/cn-docs/zai-apicode.txt` |
| `500` | `Network error, error id: ${error_id}, please try again later` (`1234`) | Network error with an error id. | Retry; if persistent, contact support with the `${error_id}`. | `/tmp/cn-docs/zai-apicode.txt` |
| streaming | (no error body) — the exception reason appears in the response body's `finish_reason` parameter | "When using streaming (SSE) calls, if the API terminates abnormally during inference, the above error codes will not be returned. Instead, the reason for the exception will be provided in the `finish_reason` parameter of the response body." | A mid-stream failure has no status and no code; the terminal chunk's `finish_reason` is the only signal. | `/tmp/cn-docs/zai-apicode.txt` (Note) |
| `200` | (response fields) — `usage.prompt_tokens_details.cached_tokens`, `usage.total_tokens`, `usage.prompt_tokens`, `usage.completion_tokens`, and `finish_reason` | Success body. Token usage statistics are "returned when the model call ends", and cached tokens are surfaced explicitly. | Use `prompt_tokens_details.cached_tokens` to measure cache hits; `total_tokens` for the request's whole cost. | `/tmp/cn-docs/zai-chat.txt` (`usage`, `prompt_tokens_details.cached_tokens`, `finish_reason`) |

## Not established

- **The `finish_reason` values that represent an abnormal streaming termination.** Referenced but not enumerated. Checked: `/tmp/cn-docs/zai-apicode.txt`; the finish_reason reference page was not fetched.
- **Whether any message is available in Chinese on this platform.** The catalogue is English-only in the capture. Checked: `/tmp/cn-docs/zai-apicode.txt`.
- **Whether the `${...}` placeholders are substituted with values or left literal.** The docs show template syntax throughout; no real substituted body is published. Checked: `/tmp/cn-docs/zai-apicode.txt`.
- **Any verbatim body for `403` or `500`.** Only the `401` example and the `1214` schema example are published. Checked: `/tmp/cn-docs/zai-apicode.txt`; the probes reached only `401`.
- **Whether `X-Request-ID` is returned on every route.** Observed only on `POST /chat/completions`. Checked: `/tmp/cn-docs/probes/zai.txt`.
- **Whether the docs' own example host `open.z.ai` is a live API host.** It does not resolve from this host; the docs' curl example names it. Checked: 2026-12-14 probe `/tmp/cn-docs/probes/zai.txt`.