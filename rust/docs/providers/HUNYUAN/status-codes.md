# HUNYUAN — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Hunyuan's catalogue is the largest single list in this provider set: the error-code
page (last updated 2026-03-16) publishes **38 public/common error codes plus 29
business error codes = 67 codes** in total. Crucially the codes are Tencent Cloud
API codes (CamelCase `Module.Reason`), and the docs state the detection rule
itself: "**if the returned result contains an `Error` field, the API call
failed**", in the Tencent Cloud `Response.Error` envelope:

```json
{
  "Response": {
    "Error": {
      "Code": "AuthFailure.SignatureFailure",
      "Message": "The provided credentials could not be validated. Please check your signature is correct."
    },
    "RequestId": "ed93f3cb-f35e-473f-b9f3-0d451b8b79c6"
  }
}
```

On the OpenAI-compatible surface the envelope is the OpenAI
`{"error":{"id","message","type","param","code"}}` shape instead — see
`messages.md` for the live 401 body. Because the codes are Tencent Cloud codes
rather than slugs, the classification below maps each code to the HTTP status it
carries on the cloud-API surface; where the OpenAI-compatible surface wraps a
code in an HTTP status, that is noted.

TRANSIENT OVERLOAD (retry with backoff and jitter): `InternalError`,
`ServiceUnavailable`, `RequestLimitExceeded` and its three sub-codes,
`LimitExceeded` when it is a rate limit, `FailedOperation.EngineRequestTimeout`,
`FailedOperation.EngineServerError`, `FailedOperation.EngineServerLimitExceeded`,
`ResourceUnavailable`, and `DryRunOperation`-adjacent transient faults.
PERMANENT REJECTION (correct the request or credentials first): every
`AuthFailure.*` code, `InvalidAction`, `InvalidParameter`,
`InvalidParameterValue`, `InvalidRequest`, `MissingParameter`,
`UnknownParameter`, `UnsupportedOperation`, `UnsupportedProtocol`,
`UnsupportedRegion`, `IpInBlacklist`, `IpNotInWhitelist`,
`RequestSizeLimitExceeded`, `ResponseSizeLimitExceeded`, and every
account/billing code (`ResourceUnavailable.*`, `ResourceInsufficient.*`,
`FailedOperation.ServiceStop*`, `FailedOperation.FreeResourcePackExhausted`,
`FailedOperation.ResourcePackExhausted`, `FailedOperation.SetPayModeExceed`,
`FailedOperation.UserUnAuthError`, `FailedOperation.ServiceNotActivated`,
`FailedOperation.PartnerAccountUnSupport`).

## Public / common codes

| Code | HTTP status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `ActionOffline` | — | 接口已下线 — the interface has been taken offline. | Error (PERMANENT REJECTION) | Migrate off that interface. | `/tmp/cn-docs/hy-101847.txt` (`https://cloud.tencent.com/document/product/1729/101847`, 公共错误码) |
| `AuthFailure.InvalidAuthorization` | — | 请求头部的 Authorization 不符合腾讯云标准 — the `Authorization` header does not meet the Tencent Cloud standard. | Error (PERMANENT REJECTION, account-scope) | Rebuild the `Authorization` header per the signature method. | `/tmp/cn-docs/hy-101847.txt` |
| `AuthFailure.InvalidSecretId` | — | 密钥非法（不是云 API 密钥类型） — the secret is not a cloud-API key type. | Error (PERMANENT REJECTION, account-scope) | Use a Tencent Cloud API secret, not another credential type. | `/tmp/cn-docs/hy-101847.txt` |
| `AuthFailure.MFAFailure` | — | MFA 错误 — multi-factor authentication failed. | Error (PERMANENT REJECTION, account-scope) | Complete MFA. | `/tmp/cn-docs/hy-101847.txt` |
| `AuthFailure.SecretIdNotFound` | — | 密钥不存在。请在控制台检查密钥是否已被删除或者禁用，如状态正常，请检查密钥是否填写正确，注意前后不得有空格 — the secret does not exist; check whether it was deleted or disabled in the console, and if its state is normal check that it is entered correctly with **no leading or trailing spaces**. | Error (PERMANENT REJECTION, account-scope) | The docs call out whitespace explicitly, which is the single most common cause of this code. | `/tmp/cn-docs/hy-101847.txt` |
| `AuthFailure.SignatureExpire` | — | 签名过期。Timestamp 和服务器时间相差不得超过五分钟，请检查本地时间是否和标准时间同步 — the signature expired; the `Timestamp` and server time may differ by no more than five minutes. | Error (PERMANENT REJECTION until the clock is fixed — a **5-minute clock-skew window**) | Sync the local clock to standard time. This is a hard 5-minute skew budget, tighter than most providers. | `/tmp/cn-docs/hy-101847.txt` |
| `AuthFailure.SignatureFailure` | — | 签名错误。签名计算错误，请对照调用方式中的签名方法文档检查签名计算过程 — the signature is wrong. | Error (PERMANENT REJECTION, account-scope) | Recompute the signature per the documented method. | `/tmp/cn-docs/hy-101847.txt` |
| `AuthFailure.TokenFailure` | — | token 错误. | Error (PERMANENT REJECTION, account-scope) | Refresh the token. | `/tmp/cn-docs/hy-101847.txt` |
| `AuthFailure.UnauthorizedOperation` | — | 请求未授权。请参考 CAM 文档对鉴权的说明 — the request is unauthorized. | Error (PERMANENT REJECTION, account-scope) | Consult the CAM documentation and grant the policy. | `/tmp/cn-docs/hy-101847.txt` |
| `DryRunOperation` | — | DryRun 操作，代表请求将会是成功的，只是多传了 DryRun 参数 — a DryRun operation; the request would have succeeded, only a `DryRun` parameter was additionally sent. | Info (a deliberate probe that succeeded) | Remove the `DryRun` parameter to execute the call for real. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation` | — | 操作失败 — the operation failed. | Error (TRANSIENT OVERLOAD when generic; read the `Message`) | Inspect the message; retry only when the message indicates a transient cause. | `/tmp/cn-docs/hy-101847.txt` |
| `InternalError` | — | 内部错误 — internal error. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidAction` | — | 接口不存在 — the interface does not exist. | Error (PERMANENT REJECTION) | Fix the action/path. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidParameter` | — | 参数错误（包括参数格式、类型等错误） — parameter error, including format and type. | Error (PERMANENT REJECTION) | Fix the parameter. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidParameterValue` | — | 参数取值错误 — the parameter value is wrong. | Error (PERMANENT REJECTION) | Fix the value. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidRequest` | — | 请求 body 的 multipart 格式错误 — the request body's multipart format is wrong. | Error (PERMANENT REJECTION) | Send a correct multipart body. | `/tmp/cn-docs/hy-101847.txt` |
| `IpInBlacklist` | — | IP 地址在黑名单中 — the IP is blacklisted. | Error (PERMANENT REJECTION, network-scope) | Change the egress IP or have it removed from the blacklist. | `/tmp/cn-docs/hy-101847.txt` |
| `IpNotInWhitelist` | — | IP 地址不在白名单中 — the IP is not in the whitelist. | Error (PERMANENT REJECTION, network-scope) | Have the IP allowlisted. | `/tmp/cn-docs/hy-101847.txt` |
| `LimitExceeded` | — | 超过配额限制 — a quota limit was exceeded. | Error (TRANSIENT OVERLOAD for rate limits; PERMANENT for a hard quota) | Reduce the request rate or raise the quota. | `/tmp/cn-docs/hy-101847.txt` |
| `MissingParameter` | — | 缺少参数 — a parameter is missing. | Error (PERMANENT REJECTION) | Supply the parameter. | `/tmp/cn-docs/hy-101847.txt` |
| `NoSuchProduct` | — | 产品不存在 — the product does not exist. | Error (PERMANENT REJECTION) | Use a valid product. | `/tmp/cn-docs/hy-101847.txt` |
| `NoSuchVersion` | — | 接口版本不存在 — the interface version does not exist. | Error (PERMANENT REJECTION) | Fix the version. | `/tmp/cn-docs/hy-101847.txt` |
| `RequestLimitExceeded` | — | 请求的次数超过了频率限制 — the number of requests exceeded the frequency limit. | Error (TRANSIENT OVERLOAD — bench it) | Reduce the request rate. | `/tmp/cn-docs/hy-101847.txt` |
| `RequestLimitExceeded.GlobalRegionUinLimitExceeded` | — | 主账号超过频率限制 — the primary account exceeded the frequency limit. | Error (TRANSIENT OVERLOAD, account-scope) | Reduce the rate; the limit is shared by the primary account. | `/tmp/cn-docs/hy-101847.txt` |
| `RequestLimitExceeded.IPLimitExceeded` | — | IP 限频 — IP-level rate limiting. | Error (TRANSIENT OVERLOAD, network-scope) | Reduce the rate from that IP. | `/tmp/cn-docs/hy-101847.txt` |
| `RequestLimitExceeded.UinLimitExceeded` | — | 主账号限频 — primary-account rate limiting. | Error (TRANSIENT OVERLOAD, account-scope) | Reduce the rate for that account. | `/tmp/cn-docs/hy-101847.txt` |
| `RequestSizeLimitExceeded` | — | 请求包超过限制大小 — the request packet exceeds the size limit. | Error (PERMANENT REJECTION) | Shrink the request. | `/tmp/cn-docs/hy-101847.txt` |
| `ResourceInUse` | — | 资源被占用 — the resource is in use. | Error (PERMANENT REJECTION until released) | Wait for release or use another resource. | `/tmp/cn-docs/hy-101847.txt` |
| `ResourceInsufficient` | — | 资源不足 — insufficient resources. | Error (TRANSIENT OVERLOAD when capacity; PERMANENT when a purchase is needed) | Check the specific business code (`ResourceInsufficient.ChargeResourceExhaust`) and top up or wait. | `/tmp/cn-docs/hy-101847.txt` |
| `ResourceNotFound` | — | 资源不存在 — the resource does not exist. | Error (PERMANENT REJECTION) | Fix the resource id. | `/tmp/cn-docs/hy-101847.txt` |
| `ResourceUnavailable` | — | 资源不可用 — the resource is unavailable. | Error (read the business sub-code: `InArrears`, `LowBalance`, `NotExist`, `StopUsing`) | See the business rows below. | `/tmp/cn-docs/hy-101847.txt` |
| `ResponseSizeLimitExceeded` | — | 返回包超过限制大小 — the response packet exceeds the size limit. | Error (TRANSIENT OVERLOAD — a smaller ask may succeed) | Reduce `max_tokens` or the requested output size. | `/tmp/cn-docs/hy-101847.txt` |
| `ServiceUnavailable` | — | 当前服务暂时不可用 — the service is temporarily unavailable. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/hy-101847.txt` |
| `UnauthorizedOperation` | — | 未授权操作 — unauthorized operation. | Error (PERMANENT REJECTION, account-scope) | Grant the CAM policy. | `/tmp/cn-docs/hy-101847.txt` |
| `UnknownParameter` | — | 未知参数错误，用户多传未定义的参数会导致错误 — an unknown parameter error; sending extra undefined parameters causes it. | Error (PERMANENT REJECTION) | Remove the extra parameter — a strict-schema provider. | `/tmp/cn-docs/hy-101847.txt` |
| `UnsupportedOperation` | — | 操作不支持 — the operation is not supported. | Error (PERMANENT REJECTION) | Use a supported operation. | `/tmp/cn-docs/hy-101847.txt` |
| `UnsupportedProtocol` | — | http(s) 请求协议错误，只支持 GET 和 POST 请求 — the protocol is wrong; only GET and POST are supported. | Error (PERMANENT REJECTION) | Use GET or POST (not PUT/DELETE/PATCH). | `/tmp/cn-docs/hy-101847.txt` |
| `UnsupportedRegion` | — | 接口不支持所传地域 — the interface does not support the given region. | Error (PERMANENT REJECTION, network-scope) | Use a supported region. | `/tmp/cn-docs/hy-101847.txt` |

## Business codes

| Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `FailedOperation.ConsoleServerError` | 控制台服务异常 — the console service is abnormal. | Error (TRANSIENT OVERLOAD) | Retry later; contact support if persistent. | `/tmp/cn-docs/hy-101847.txt` (业务错误码) |
| `FailedOperation.DownloadError` | LogoUrl 或 LogoImage 有误，水印图下载失败 — the watermark image download failed. | Error (PERMANENT REJECTION) | Fix the `LogoUrl`/`LogoImage`. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.EngineRequestTimeout` | 引擎层请求超时；请稍后重试 — an engine-layer request timeout. | Error (TRANSIENT OVERLOAD) | Retry later — the docs' own wording is "retry later". | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.EngineServerError` | 引擎层内部错误；请稍后重试 — an engine-layer internal error. | Error (TRANSIENT OVERLOAD) | Retry later. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.EngineServerLimitExceeded` | 引擎层请求超过限额；请稍后重试 — an engine-layer quota exceeded. | Error (TRANSIENT OVERLOAD — bench it) | Retry later; reduce the rate. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.FreeResourcePackExhausted` | 免费资源包余量已用尽，请购买资源包或开通后付费 — the free resource pack's remaining quota is exhausted. | Error (PERMANENT REJECTION until purchased) | Buy a resource pack or enable post-payment. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.GenerateImageFailed` | 图片包含敏感内容 — the image contains sensitive content. | Error (PERMANENT REJECTION, policy-scope) | Change the prompt/content. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.ImageDecodeFailed` | 水印图解码失败 — the watermark image failed to decode. | Error (PERMANENT REJECTION) | Re-encode the watermark image. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.ImageDownloadError` | LogoUrl 或 LogoImage 有误，水印图下载失败 — the watermark image download failed. | Error (PERMANENT REJECTION) | Fix the URL/image. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.PartnerAccountUnSupport` | 合作伙伴账号不允许开通，请更换账号 — partner accounts cannot activate this; change accounts. | Error (PERMANENT REJECTION, account-scope) | Use a non-partner account. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.ResourcePackExhausted` | 资源包余量已用尽，请购买资源包或开通后付费 — the resource pack's remaining quota is exhausted. | Error (PERMANENT REJECTION until purchased) | Buy a resource pack or enable post-payment. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.ServiceNotActivated` | 服务未开通，请前往控制台申请试用 — the service is not activated; apply for a trial in the console. | Error (PERMANENT REJECTION, account-scope) | Activate the service. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.ServiceStop` | 用户主动停服 — the user voluntarily stopped the service. | Error (PERMANENT REJECTION until resumed) | Resume the service. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.ServiceStopArrears` | 欠费停服 — service stopped for arrears. | Error (PERMANENT REJECTION until paid) | Pay the arrears. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.SetPayModeExceed` | 后付费设置次数超过每月限制 — post-pay mode has been set more than the monthly limit allows. | Error (PERMANENT REJECTION until the month rolls) | Wait for the monthly reset. | `/tmp/cn-docs/hy-101847.txt` |
| `FailedOperation.UserUnAuthError` | 用户未实名，请先进行实名认证 — the user is not real-name verified. | Error (PERMANENT REJECTION, account-scope) | Complete real-name verification. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidParameter.ImageCountLimitExceededError` | 图片数量超限错误 — too many images. | Error (PERMANENT REJECTION) | Reduce the image count. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidParameter.ImageProcessingFailureError` | 图片处理失败错误 — image processing failed. | Error (PERMANENT REJECTION) | Fix the image. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidParameter.InvalidParameter` | 参数不合法 — the parameter is invalid. | Error (PERMANENT REJECTION) | Fix the parameter. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidParameterValue.ImageRequestError` | 图片请求错误 — the image request is wrong. | Error (PERMANENT REJECTION) | Fix the image request. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidParameterValue.Model` | 模型不存在 — the model does not exist. | Error (PERMANENT REJECTION, model-scope) | Fix the model id. | `/tmp/cn-docs/hy-101847.txt` |
| `InvalidParameterValue.ParameterValueError` | 参数字段或者值有误 — a parameter field or value is wrong. | Error (PERMANENT REJECTION) | Fix the field/value. | `/tmp/cn-docs/hy-101847.txt` |
| `OperationDenied.ImageIllegalDetected` | 图片可能包含敏感信息，请重试 — the image may contain sensitive information. | Error (PERMANENT REJECTION, policy-scope) | Change the image. Note the docs say "请重试" (retry), but a retry of the same image re-fails. | `/tmp/cn-docs/hy-101847.txt` |
| `OperationDenied.TextIllegalDetected` | 文本包含违法违规信息，审核不通过 — the text contains illegal content and failed review. | Error (PERMANENT REJECTION, policy-scope) | Change the text. | `/tmp/cn-docs/hy-101847.txt` |
| `ResourceInsufficient.ChargeResourceExhaust` | 计费资源已耗尽 — billing resources are exhausted. | Error (PERMANENT REJECTION until topped up) | Top up. | `/tmp/cn-docs/hy-101847.txt` |
| `ResourceUnavailable.InArrears` | 账号已欠费 — the account is in arrears. | Error (PERMANENT REJECTION, account-scope) | Pay the arrears. | `/tmp/cn-docs/hy-101847.txt` |
| `ResourceUnavailable.LowBalance` | 余额不足 — the balance is insufficient. | Error (PERMANENT REJECTION, account-scope) | Top up. | `/tmp/cn-docs/hy-101847.txt` |
| `ResourceUnavailable.NotExist` | 计费状态未知，请确认是否已在控制台开通服务 — the billing state is unknown; confirm the service is activated in the console. | Error (PERMANENT REJECTION, account-scope) | Activate the service. | `/tmp/cn-docs/hy-101847.txt` |
| `ResourceUnavailable.StopUsing` | 账号已停服 — the account's service has been stopped. | Error (PERMANENT REJECTION, account-scope) | Resume the service. | `/tmp/cn-docs/hy-101847.txt` |

## Observed live (OpenAI-compatible surface)

| Status | Body | Meaning | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error":{"id":"380a12f5fff9d8fc81164cb43d310af7","message":"Incorrect API key provided: . You can find your API key at https://console.cloud.tencent.com/hunyuan/start.","type":"invalid_request_error","param":null,"code":"invalid_api_key"}}` — identical on `GET /models` and `POST /chat/completions` | The API key is wrong/absent, delivered in the **OpenAI** envelope (with `id`, `param`, `code`), not the Tencent Cloud `Response.Error` envelope, even though the code catalogue is Tencent Cloud codes. | Get a key from the Hunyuan console. | 2026-12-14 probes `/tmp/cn-docs/probes/hunyuan.txt` |
| `404` | **empty body**, with `X-Request-Id: 3992db73-1935-4f64-8352-d0d723cccc49` | An unknown path returns a bodyless 404 — no `Response.Error` and no `{"error":…}`. | Fix the path; do not attempt to parse JSON. | 2026-12-14 probe `/tmp/cn-docs/probes/hunyuan.txt` |

## Not established

- **The HTTP status each code is delivered with.** The docs list the codes without an HTTP status column; the mapping above is by code semantics, and only `401` and `404` were observed live. Checked: the whole of `/tmp/cn-docs/hy-101847.txt` and `/tmp/cn-docs/probes/hunyuan.txt`.
- **Whether the Tencent Cloud `Response.Error` envelope is ever returned on the OpenAI-compatible surface.** The catalogue page shows that envelope; the live OpenAI-compatible surface returned the OpenAI envelope for 401 and an empty body for 404. No authenticated probe was possible. Checked: `/tmp/cn-docs/hy-101847.txt` (功能说明) and the probes.
- **The count of codes applicable to the chat/completions path specifically.** The published catalogue is 38 public + 29 business = 67 codes; several (watermark/logo image codes, `SetPayModeExceed`, `PartnerAccountUnSupport`, console codes) clearly belong to other Hunyuan products (image generation, watermarking, console) rather than the text-generation path. The docs do not separate them by product, so all 67 are recorded. Checked: `/tmp/cn-docs/hy-101847.txt`.
- **Whether a `429`/`503` carries `Retry-After` or rate-limit headers.** Not documented; the only header observed live was `X-Request-Id`. Checked: `/tmp/cn-docs/hy-101847.txt` and the probe capture.
- **Any per-model concurrency value other than the default of 5.** The docs state only "混元生文 hunyuan 接口默认限制为5个并发" (the hunyuan text-generation interface is limited to 5 concurrent by default). Checked: `/tmp/cn-docs/hy-111007.txt`.
- **Whether `RequestLimitExceeded` on the OpenAI-compatible surface is returned as an HTTP 429 or as an HTTP 200 with an `Error` field.** Not stated and not observable. Checked: `/tmp/cn-docs/hy-101847.txt`; no rate limit could be reached from this host.