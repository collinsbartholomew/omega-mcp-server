# QIANFAN — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

The documented envelope is:

```json
{
  "error": {
    "code": "malformed_json",
    "message": "Invalid Argument",
    "type": "invalid_request_error"
  },
  "id": "as-****xi6mm8"
}
```

The error body fields are `code` (String, the error code), `message` (String, the
description that helps understand and resolve the error) and `type` (String, the
error-description type). A *second*, gateway-level envelope exists in practice
without an `error` object — see the last two rows.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `Invalid Argument` with `code":"malformed_json"`, `type":"invalid_request_error"` | The input is not standard JSON format. | Send standard JSON. | `/tmp/cn-docs/qf-errors.txt` (`https://cloud.baidu.com/doc/qianfan-api/s/Om9b4yj3w`, 错误码格式 + 错误码列表) |
| `400` | `model is empty` (`invalid_model`) | No `model` parameter was specified. | Set `model`. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | (returns the specific error message) (`invalid_messages`) | The `messages` format is non-conforming; the message carries the detail. | Read the message and fix `messages`. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `the max input characters is xxx` (`characters_too_long`) | Input length exceeds the maximum character limit. | Shorten the input. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `Prompt tokens too long` (`tokens_too_long`) | Request content exceeds the model's internal limit. | Shorten the input. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | (returns the specific error message) (`invalid_argument`) | Generic invalid argument. | Follow the returned message. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `prompt is invalid, please check parameter` (`invalid_image_generation_prompt`) | The generation prompt is illegal. | Fix the prompt. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `refer image is invalid, please check parameter` (`invalid_image_generation_refer_image`) | The reference image is illegal. | Fix the reference image. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `the image width and height are not within the allowed range` (`invalid_image_url`) | Image dimensions out of range; must be under 6000px × 6000px with the shortest side at least 5px. | Resize the image. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | (returns the specific error message) (`invalid_plugin_argument`) | The plugin service errored. | Read the returned message. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `the content of image_url.url field is unsafe` (`image_url_unsafe`, type `unsafe_request`) | The image URL content is unsafe. | Change the image; file a console ticket if unresolved. | `/tmp/cn-docs/qf-errors.txt` |
| `401` | (returns the specific error message) (`no_parameter_permission`, type `access_denied`) | Parameter-level permission problem. | Follow the returned message. | `/tmp/cn-docs/qf-errors.txt` |
| `401` | `The model does not exist or you do not have access to it.` (`invalid_model`) | The model does not exist, or the account may not use it. | Check the model id and account access. | `/tmp/cn-docs/qf-errors.txt` |
| `401` | `No permission to use the appid` (`invalid_appid`) | appid authentication failed. | Use an appid the account may call. | `/tmp/cn-docs/qf-errors.txt` |
| `401` | `IAM Certification failed` (`invalid_iam_token`) — the bearer token is invalid or expired, or the `Authorization` header lacks `Bearer`. **Observed live** as `{"error":{"code":"invalid_iam_token","message":"invalid_iam_token","type":"invalid_request_error"},"id":"as-eh62cgwdxi"}`. | IAM auth failure. Note the live body uses the *code* as the `message` too, so a matcher on the documented string `IAM Certification failed` will miss the live body. | Supply a valid IAM token or API key with the `Bearer` prefix. | `/tmp/cn-docs/qf-errors.txt` · 2026-12-14 probes `/tmp/cn-docs/probes/qianfan.txt` |
| `403` | `the content of system field is invalid` (`system_unsafe`, type `unsafe_request`) | The `system` field content is unsafe. | Change the `system` content. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `the content of user field is invalid` (`user_setting_unsafe`) | The `user` field content is illegal. | Change it. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `the content of functions field is invalid` (`functions_unsafe`) | The `functions` field content is illegal. | Change the function/tool definitions. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `Access denied due to overdue account` (`account_overdue`, type `access_denied`) | The account is in arrears (balance < 0). | Top up in the Baidu Cloud financial system. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `The model is offline` (`model_offline`, type `access_denied`) | The requested model has been taken offline. | Migrate to an available model. | `/tmp/cn-docs/qf-errors.txt` |
| `405` | `Only POST requests are accepted` (`method_not_supported`) | The endpoint accepts POST only. | Use POST. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Rate limit reached for RPM` (`rpm_rate_limit_exceeded`, type `rate_limit_exceeded`) | RPM over quota under the Cloud ID. | Control the request rate; purchase a larger TPM/RPM quota in the console; file a ticket if unresolved. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Rate limit reached for TPM` (`tpm_rate_limit_exceeded`) | TPM over quota under the Cloud ID. | Same remedy as RPM. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Rate limit reached for Input TPM` (`input_tpm_rate_limit_exceeded`) | **Input** TPM over quota. | Same remedy; shortening the prompt helps even when output stays small. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Rate limit reached for Output TPM` (`output_tpm_rate_limit_exceeded`) | **Output** TPM over quota. | Same remedy; cap `max_tokens`. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Rate limit reached for offline batch reasoning` (`Offline_batch_reasoning_refused`) | Batch traffic was refused. | Retry later; file a ticket if it persists. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Rate limit reached for preemptible resource` (`preemptible_rate_limit_exceeded`) | The mixed-preemption resource QPS is over the limit (preemptible endpoints, offline inference, offline evaluation). | Reduce the preemptible/offline request rate. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `qps request limit by APP ID reached` (`user_rate_limit_exceeded`) | The account's QPS quota is over the limit. | Control the request frequency; file a ticket if unresolved. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `request limit by resouce cluster reached` (`cluster_rate_limit_exceeded`) | Cluster QPS over the limit. Note the typo "resouce" in the published message — an exact-string matcher must tolerate it. | Request again; file a ticket if it persists. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Rate limit reached for Cluster RPM` (`cluster_rpm_rate_limit_exceeded`) | Cluster RPM over the limit. | File a ticket — no caller-side remedy is documented. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Rate limit reached for Cluster TPM` (`cluster_tpm_rate_limit_exceeded`) | Cluster TPM over the limit. | File a ticket — no caller-side remedy is documented. | `/tmp/cn-docs/qf-errors.txt` |
| `500` | `Internal error` (`internal_error`, type `Internal_error`) | A system-internal error. | "请稍后重试" — retry later. | `/tmp/cn-docs/qf-errors.txt` |
| `500` | `Internal error` (`dispatch_internal_error`) | A system-internal error in dispatch. | Retry later. | `/tmp/cn-docs/qf-errors.txt` |
| `500` | `image generation service interal error` (`image_generation_interal_error`) | A text-to-image service internal error. Note the typo "interal" in the published message. | Retry later. | `/tmp/cn-docs/qf-errors.txt` |
| **Coding Plan** | | | | |
| `401` | `Coding Plan requires a dedicated API key` (`coding_plan_api_key_required`) | The request did not use the Coding Plan's dedicated key. | Use the Coding Plan dedicated key; only that key can call the Coding Plan package. | `/tmp/cn-docs/qf-errors.txt` (Coding Plan 相关错误码) |
| `401` | `Coding Plan API key is not allowed for non-Coding Plan requests` (`coding_plan_api_key_not_allowed`) | A Coding Plan dedicated key was used on a non-Coding-Plan endpoint. | Use a normal key for non-Coding-Plan calls. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `Coding Plan subscription is missing` (`coding_plan_not_subscribed`, type `access_denied`) | The account has not subscribed to Coding Plan. | Subscribe in the console. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `Coding Plan subscription is expired` (`coding_plan_subscription_expired`) | The Coding Plan subscription expired. | Renew in the console. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `The current model does not support Coding Plan` (`coding_plan_model_not_supported`) | The model does not support Coding Plan. | Switch to a Coding-Plan-capable model and retry. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Coding Plan hour quota has been exceeded` (`coding_plan_hour_quota_exceeded`, type `quota_exceeded`) | The account's Coding Plan **5-hour** calling quota is exhausted. | Wait for the quota to refresh or upgrade the plan. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Coding Plan week quota has been exceeded` (`coding_plan_week_quota_exceeded`) | The Coding Plan weekly quota is exhausted. | Wait for refresh or upgrade. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Coding Plan month quota has been exceeded` (`coding_plan_month_quota_exceeded`) | The Coding Plan monthly quota is exhausted. | Wait for refresh or upgrade. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Coding Plan request rate limit exceeded` (`coding_plan_rate_limit_exceeded`, type `rate_limit_exceeded`) | The Coding Plan request rate is too high. | Slow down and retry later. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `The current model is experiencing high demand` (`coding_plan_cluster_rate_limited`) | The current model's resources are tight. | **Try another Coding Plan model** — the only documented 429 whose prescribed remedy is to switch model. | `/tmp/cn-docs/qf-errors.txt` |
| gateway envelope (429) | `{"message":"Over rate limit.","code":"OverRateLimit","requestId":"5ca9dfa9-8d9a-4c21-b789-a31be82c7e2e"}` | A gateway-level rate-limit body with **no `error` object, no `type` and no `id`** — a different envelope from the documented one. **Observed live** on unauthenticated `GET /models`. | Retry later. A parser that only reads `error.code`/`error.type` will find nothing and must fall back to the top-level `code`. | 2026-12-14 probes `/tmp/cn-docs/probes/qianfan.txt` |
| gateway envelope (404) | `{"message":"Resource not found.","code":"ResourceNotFound","requestId":"8e4a7291-3ec9-4fe8-8e06-a720ea31a00f"}` | A gateway-level "resource not found" body, same non-`error` shape. **Observed live** on `GET /nonexistent`. | Fix the path. Note the `404` is delivered by the gateway layer, not by the API's own error catalogue. | 2026-12-14 probes `/tmp/cn-docs/probes/qianfan.txt` |

## Not established

- **The verbatim text of the four "returns the specific error message" codes** — `invalid_messages`, `invalid_argument`, `invalid_plugin_argument`, `no_parameter_permission`. The docs deliberately publish no fixed string. Checked: `/tmp/cn-docs/qf-errors.txt`.
- **Whether the `type` field is present on every response.** The documented envelope includes it; the live gateway bodies do not. Checked: the docs' example and `/tmp/cn-docs/probes/qianfan.txt`.
- **Whether the `id` field always has the `as-…` prefix.** The docs' example shows `as-****xi6mm8`; the live body shows `as-eh62cgwdxi`; the gateway bodies have no `id` at all but do have `requestId`. Checked: both sources.
- **Whether the documented message `IAM Certification failed` is ever actually served.** The live `401` used `invalid_iam_token` as the message. Checked: `/tmp/cn-docs/qf-errors.txt` and the probe.
- **Whether a `429` or `500` carries `Retry-After`.** Not documented; the only documented response header is `X-Request-Id`. Checked: `/tmp/cn-docs/qf-struct.txt`, `/tmp/cn-docs/qf-errors.txt`, and the probes.
- **Any Chinese-language variants of the messages.** Several 说明 cells are Chinese but the published `message` column is English throughout. Checked: `/tmp/cn-docs/qf-errors.txt`.
- **Whether the Coding Plan messages are also returned on the metered path** (the catalogue separates them into their own table, implying they are Coding-Plan-only). Checked: `/tmp/cn-docs/qf-errors.txt`.