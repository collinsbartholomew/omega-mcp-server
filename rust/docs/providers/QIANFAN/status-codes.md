# QIANFAN — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Qianfan's error body is `{"error":{"code":…,"message":…,"type":…},"id":"as-…"}`
and the catalogue is **44 documented codes across six HTTP statuses**: 34 general
codes plus 10 Coding Plan codes (page last updated 2026-11-11). The status is not
sufficient to classify — `429` alone carries eleven codes spread across RPM, TPM,
*input* TPM, *output* TPM, offline-batch, preemptible-QPS, app-QPS, cluster-QPS,
cluster-RPM, cluster-TPM and Coding Plan quota.

TRANSIENT OVERLOAD (retry with backoff and jitter): `429` codes
`rpm_rate_limit_exceeded`, `tpm_rate_limit_exceeded`,
`input_tpm_rate_limit_exceeded`, `output_tpm_rate_limit_exceeded`,
`Offline_batch_reasoning_refused`, `preemptible_rate_limit_exceeded`,
`user_rate_limit_exceeded`, `cluster_rate_limit_exceeded`,
`cluster_rpm_rate_limit_exceeded`, `cluster_tpm_rate_limit_exceeded`,
`coding_plan_rate_limit_exceeded`, `coding_plan_cluster_rate_limited`; and
`500`/`internal_error`/`dispatch_internal_error`/
`image_generation_interal_error`.
PERMANENT REJECTION (correct the request or credentials first): `400`, `401`,
`403`, `405`, and the Coding Plan **quota** 429s
(`coding_plan_hour_quota_exceeded`, `coding_plan_week_quota_exceeded`,
`coding_plan_month_quota_exceeded`) — those are account-usage problems the docs
say to wait out or upgrade, not to retry.

## Codes

| Status | Error code | Meaning / message | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `400` | `malformed_json` | `Invalid Argument` — the input is not standard JSON. | Error (PERMANENT REJECTION) | Send a valid JSON body. | `/tmp/cn-docs/qf-errors.txt` (`https://cloud.baidu.com/doc/qianfan-api/s/Om9b4yj3w`, 错误码列表, updated 2026-11-11) |
| `400` | `invalid_model` | `model is empty` — no `model` parameter was specified. | Error (PERMANENT REJECTION) | Set `model`. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `invalid_messages` | (returns a specific error message) — the `messages` format is non-conforming; the message explains why. | Error (PERMANENT REJECTION) | Read the returned message and fix the `messages` shape. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `characters_too_long` | `the max input characters is xxx` — input length exceeds the maximum character limit. | Error (PERMANENT REJECTION) | Shorten the input. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `tokens_too_long` | `Prompt tokens too long` — request content exceeds the model's internal limit. | Error (PERMANENT REJECTION) | Shorten the input. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `invalid_argument` | (returns a specific error message) | Error (PERMANENT REJECTION) | Follow the returned error message. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `invalid_image_generation_prompt` | `prompt is invalid, please check parameter` | Error (PERMANENT REJECTION) | Fix the generation prompt. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `invalid_image_generation_refer_image` | `refer image is invalid, please check parameter` | Error (PERMANENT REJECTION) | Fix the reference image. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `invalid_image_url` | `the image width and height are not within the allowed range` — image dimensions must stay under 6000px × 6000px with the shortest side at least 5px. | Error (PERMANENT REJECTION) | Resize the image inside the documented bounds. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `invalid_plugin_argument` | (returns a specific error message) — the plugin service errored. | Error (PERMANENT REJECTION) | Read the returned message. | `/tmp/cn-docs/qf-errors.txt` |
| `400` | `image_url_unsafe` (type `unsafe_request`) | `the content of image_url.url field is unsafe` | Error (PERMANENT REJECTION, policy-scope) | Change the image; if unresolved, file a ticket in the Baidu Cloud console. | `/tmp/cn-docs/qf-errors.txt` |
| `401` | `no_parameter_permission` (type `access_denied`) | (returns a specific error message) | Error (PERMANENT REJECTION, account-scope) | Follow the returned message. | `/tmp/cn-docs/qf-errors.txt` |
| `401` | `invalid_model` | `The model does not exist or you do not have access to it.` | Error (PERMANENT REJECTION, model-scope) | Check the model id and the account's access to it. | `/tmp/cn-docs/qf-errors.txt` |
| `401` | `invalid_appid` | `No permission to use the appid` — appid authentication failed. | Error (PERMANENT REJECTION, account-scope) | Use an appid the account may call. | `/tmp/cn-docs/qf-errors.txt` |
| `401` | `invalid_iam_token` | `IAM Certification failed` — the bearer token is invalid or expired, or the `Authorization` header lacks the `Bearer` prefix. **Observed live**: `POST /chat/completions` without a key returned `401` with `{"error":{"code":"invalid_iam_token","message":"invalid_iam_token","type":"invalid_request_error"},"id":"as-eh62cgwdxi"}`. | Error (PERMANENT REJECTION, account-scope) | Supply a valid IAM token or API key with the `Bearer` prefix. Note the live body uses the code as the message text too. | `/tmp/cn-docs/qf-errors.txt` · 2026-12-14 probes `/tmp/cn-docs/probes/qianfan.txt` |
| `403` | `system_unsafe` (type `unsafe_request`) | `the content of system field is invalid` | Error (PERMANENT REJECTION, policy-scope) | Change the `system` content. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `user_setting_unsafe` | `the content of user field is invalid` | Error (PERMANENT REJECTION, policy-scope) | Change the user-setting content. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `functions_unsafe` | `the content of functions field is invalid` | Error (PERMANENT REJECTION, policy-scope) | Change the function/tool definitions. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `account_overdue` (type `access_denied`) | `Access denied due to overdue account` — the balance is negative. | Error (PERMANENT REJECTION, account-scope) | Top up in the Baidu Cloud financial system. This is the *only* 403 that retrying can never clear and the only one with a self-service fix. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `model_offline` (type `access_denied`) | `The model is offline` | Error (PERMANENT REJECTION, model-scope) | Migrate to an available model. | `/tmp/cn-docs/qf-errors.txt` |
| `405` | `method_not_supported` | `Only POST requests are accepted` | Error (PERMANENT REJECTION) | Use POST. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `rpm_rate_limit_exceeded` | `Rate limit reached for RPM` — RPM over quota under the Cloud ID. | Error (TRANSIENT OVERLOAD — bench it) | Control the request rate; if a larger RPM/TPM quota is needed, purchase a TPM/RPM quota in the console; if unresolved, file a ticket. The docs point at 默认流控 for the default values. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `tpm_rate_limit_exceeded` | `Rate limit reached for TPM` — TPM over quota under the Cloud ID. | Error (TRANSIENT OVERLOAD) | Same remedy as RPM. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `input_tpm_rate_limit_exceeded` | `Rate limit reached for Input TPM` — **input** TPM over quota. | Error (TRANSIENT OVERLOAD) | Same remedy; note the input and output TPM are separate quotas, so cutting the prompt helps even when output is small. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `output_tpm_rate_limit_exceeded` | `Rate limit reached for Output TPM` — **output** TPM over quota. | Error (TRANSIENT OVERLOAD) | Same remedy; cap `max_tokens` to protect the output bucket. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `Offline_batch_reasoning_refused` | `Rate limit reached for offline batch reasoning` — batch traffic was refused. | Error (TRANSIENT OVERLOAD) | Retry later; if it persists, file a ticket. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `preemptible_rate_limit_exceeded` | `Rate limit reached for preemptible resource` — the mixed-preemption resource QPS is over the limit, covering preemptible endpoints, offline inference and offline evaluation requests. | Error (TRANSIENT OVERLOAD) | Reduce the preemptible/offline request rate. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `user_rate_limit_exceeded` | `qps request limit by APP ID reached` — the account's QPS quota is over the limit. | Error (TRANSIENT OVERLOAD) | Control the request frequency; file a ticket if unresolved. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `cluster_rate_limit_exceeded` | `request limit by resouce cluster reached` — cluster QPS over the limit. | Error (TRANSIENT OVERLOAD) | Request again; if it persists, file a ticket. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `cluster_rpm_rate_limit_exceeded` | `Rate limit reached for Cluster RPM` | Error (TRANSIENT OVERLOAD) | File a ticket — the docs give no caller-side remedy for this one. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `cluster_tpm_rate_limit_exceeded` | `Rate limit reached for Cluster TPM` | Error (TRANSIENT OVERLOAD) | File a ticket — same. | `/tmp/cn-docs/qf-errors.txt` |
| `500` | `internal_error` (type `Internal_error`) | `Internal error` — a system-internal error. | Error (TRANSIENT OVERLOAD) | "请稍后重试" — retry later. | `/tmp/cn-docs/qf-errors.txt` |
| `500` | `dispatch_internal_error` | `Internal error` — a system-internal error in dispatch. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/qf-errors.txt` |
| `500` | `image_generation_interal_error` | `image generation service interal error` | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/qf-errors.txt` |
| **Coding Plan** | | | | | |
| `401` | `coding_plan_api_key_required` | `Coding Plan requires a dedicated API key` — the request did not use the Coding Plan's dedicated API key. | Error (PERMANENT REJECTION, key-scope) | Use the Coding Plan dedicated key. | `/tmp/cn-docs/qf-errors.txt` (Coding Plan 相关错误码) |
| `401` | `coding_plan_api_key_not_allowed` | `Coding Plan API key is not allowed for non-Coding Plan requests` — a Coding Plan key was used on a non-Coding Plan endpoint. | Error (PERMANENT REJECTION, key-scope) | Use a normal key for non-Coding-Plan calls. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `coding_plan_not_subscribed` | `Coding Plan subscription is missing` | Error (PERMANENT REJECTION, account-scope) | Subscribe in the console. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `coding_plan_subscription_expired` | `Coding Plan subscription is expired` | Error (PERMANENT REJECTION, account-scope) | Renew in the console. | `/tmp/cn-docs/qf-errors.txt` |
| `403` | `coding_plan_model_not_supported` | `The current model does not support Coding Plan` | Error (PERMANENT REJECTION, model-scope) | Switch to a Coding-Plan-capable model and retry. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `coding_plan_hour_quota_exceeded` (type `quota_exceeded`) | `Coding Plan hour quota has been exceeded` — the account's Coding Plan **5-hour** quota is exhausted. | Error (PERMANENT REJECTION until the window refreshes) | Wait for the quota to refresh or upgrade the plan. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `coding_plan_week_quota_exceeded` | `Coding Plan week quota has been exceeded` | Error (PERMANENT REJECTION until the window refreshes) | Wait for refresh or upgrade. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `coding_plan_month_quota_exceeded` | `Coding Plan month quota has been exceeded` | Error (PERMANENT REJECTION until the window refreshes) | Wait for refresh or upgrade. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `coding_plan_rate_limit_exceeded` | `Coding Plan request rate limit exceeded` | Error (TRANSIENT OVERLOAD) | Slow down and retry later. | `/tmp/cn-docs/qf-errors.txt` |
| `429` | `coding_plan_cluster_rate_limited` | `The current model is experiencing high demand` — the current model's resources are tight. | Error (TRANSIENT OVERLOAD, model-scope) | Try another Coding Plan model — the docs' own remedy is to switch model, which makes this the one 429 where failover is the documented fix. | `/tmp/cn-docs/qf-errors.txt` |
| non-HTTP | `OverRateLimit` (top-level `code`, not inside `error`) | `Over rate limit.` with `requestId` — **observed live** on an unauthenticated `GET /models`: `429` `{"message":"Over rate limit.","code":"OverRateLimit","requestId":"5ca9dfa9-8d9a-4c21-b789-a31be82c7e2e"}`. | Error (TRANSIENT OVERLOAD) | Retry later. Note this body has **no** `error` object and no `type` — it is a second, gateway-level envelope distinct from the documented `{"error":{…}}` shape. | 2026-12-14 probes `/tmp/cn-docs/probes/qianfan.txt` |
| non-HTTP | `ResourceNotFound` (top-level `code`) | `Resource not found.` with `requestId` — **observed live** on `GET /nonexistent`: `404` `{"message":"Resource not found.","code":"ResourceNotFound","requestId":"8e4a7291-3ec9-4fe8-8e06-a720ea31a00f"}`. | Error (PERMANENT REJECTION) | Fix the path. Like `OverRateLimit`, this envelope has no `error` object and no `type`. | 2026-12-14 probes `/tmp/cn-docs/probes/qianfan.txt` |

## Not established

- **Any HTTP status outside 200/400/401/403/405/429/500** (e.g. `404` as a *documented* code, `409`, `413`, `422`, `502`, `503`, `504`). Checked: the whole `错误码列表` and `Coding Plan 相关错误码` tables in `/tmp/cn-docs/qf-errors.txt` — every documented row's HTTP column is one of 400/401/403/405/429/500. A `404` exists in practice (probe) but is not in the documented table, so it has no documented error code.
- **The verbatim text of every message.** Several rows publish "返回的具体错误信息" (the specific error returned) instead of a fixed string — `invalid_messages`, `invalid_argument`, `invalid_plugin_argument`, `no_parameter_permission`. Checked: `/tmp/cn-docs/qf-errors.txt`.
- **Whether the `type` field is always present.** The documented envelope has `code`, `message`, `type`; the live `OverRateLimit`/`ResourceNotFound` bodies have no `type`. Checked: the docs' envelope example and the probes.
- **The numeric default RPM/TPM values** behind 默认流控. The error table links "默认流控" for the defaults but the page itself was not locatable from the doc tree (tried several candidate slugs). Checked: `/tmp/cn-docs/qf-errors.txt` (the link), `/tmp/cn-docs/qf-auth.txt`, `/tmp/cn-docs/qf-struct.txt`, and four candidate URLs (all 404).
- **Whether a `429` or `500` carries `Retry-After` or rate-limit headers.** Not documented; the only response header documented at all is `X-Request-Id`. Checked: `/tmp/cn-docs/qf-struct.txt` (公共响应头 lists only `Content-Type` and `X-Request-Id`), `/tmp/cn-docs/qf-errors.txt`, and the probe capture (only `X-Request-Id` observed).
- **Whether the input-TPM and output-TPM quotas are independent buckets or two views of one TPM limit.** The docs list three separate codes with three separate remedies, which implies independence, but never state it. Checked: `/tmp/cn-docs/qf-errors.txt`.
- **Whether the "cluster" limits (QPS/RPM/TPM) are reachable independently of the account's own quota.** Three codes exist and two have no caller-side remedy, but the relationship to per-account limits is not explained. Checked: `/tmp/cn-docs/qf-errors.txt`.