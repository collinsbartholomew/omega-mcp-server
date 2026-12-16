# HUNYUAN — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

## Messages

Two envelopes exist. The **cloud-API** envelope, which the error-code page
documents as the detection rule — "if the returned result contains an `Error`
field, the API call failed":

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

And the **OpenAI-compatible** envelope observed live, which has `id`, `param` and
`code` and no `Response` wrapper. "Error 中的 Code 表示错误码，Message 表示该错误
的具体信息" — in `Error`, `Code` is the error code and `Message` is the specific
information about that error.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `Incorrect API key provided: . You can find your API key at https://console.cloud.tencent.com/hunyuan/start.` (with `code":"invalid_api_key"`, `type":"invalid_request_error"`, `param":null`, and `id":"380a12f5fff9d8fc81164cb43d310af7"`) | The API key is wrong or absent. **Observed live, identical on `GET /models` and `POST /chat/completions`.** | Create a key at the Hunyuan console. Note the odd `provided: .` spacing in the served string — an exact-end matcher will miss it. | 2026-12-14 probes `/tmp/cn-docs/probes/hunyuan.txt` |
| `404` | (empty body) with header `X-Request-Id: 3992db73-1935-4f64-8352-d0d723cccc49` | An unknown path returns a bodyless 404 — no `Response.Error`, no `{"error":…}`. | Fix the path; the only signal is the status plus the request id. | 2026-12-14 probe `/tmp/cn-docs/probes/hunyuan.txt` |
| cloud | `接口已下线。` (`ActionOffline`) | The interface has been taken offline. | Migrate off it. | `/tmp/cn-docs/hy-101847.txt` (`https://cloud.tencent.com/document/product/1729/101847`, updated 2026-03-16) |
| cloud | `请求头部的 Authorization 不符合腾讯云标准。` (`AuthFailure.InvalidAuthorization`) | The `Authorization` header does not meet the Tencent Cloud standard. | Rebuild the header. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `密钥非法（不是云 API 密钥类型）。` (`AuthFailure.InvalidSecretId`) | The secret is not a cloud-API key type. | Use a cloud-API secret. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `MFA 错误。` (`AuthFailure.MFAFailure`) | MFA failed. | Complete MFA. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `密钥不存在。请在 控制台 检查密钥是否已被删除或者禁用，如状态正常，请检查密钥是否填写正确，注意前后不得有空格。` (`AuthFailure.SecretIdNotFound`) | The secret does not exist; the docs explicitly say **no leading or trailing spaces**. | Re-enter the secret without whitespace. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `签名过期。Timestamp 和服务器时间相差不得超过五分钟，请检查本地时间是否和标准时间同步。` (`AuthFailure.SignatureExpire`) | The signature expired — a **5-minute** maximum `Timestamp` skew. | Sync the clock. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `签名错误。签名计算错误，请对照调用方式中的签名方法文档检查签名计算过程。` (`AuthFailure.SignatureFailure`) | The signature computation is wrong. | Recompute per the documented method. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `token 错误。` (`AuthFailure.TokenFailure`) | The token is wrong. | Refresh the token. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `请求未授权。请参考 CAM 文档对鉴权的说明。` (`AuthFailure.UnauthorizedOperation`) | The request is unauthorized. | Grant the CAM policy. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `DryRun 操作，代表请求将会是成功的，只是多传了 DryRun 参数。` (`DryRunOperation`) | A DryRun probe — the request *would* have succeeded. | Drop the `DryRun` parameter. This is the only "error" in the catalogue that reports success. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `操作失败。` (`FailedOperation`) | Generic operation failure. | Read the message; retry only if transient. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `内部错误。` (`InternalError`) | Internal error. | Retry later. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `接口不存在。` (`InvalidAction`) | The interface does not exist. | Fix the action. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `参数错误（包括参数格式、类型等错误）。` (`InvalidParameter`) | Parameter format/type error. | Fix the parameter. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `参数取值错误。` (`InvalidParameterValue`) | Parameter value error. | Fix the value. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `请求 body 的 multipart 格式错误。` (`InvalidRequest`) | The multipart body is malformed. | Fix the body. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `IP 地址在黑名单中。` (`IpInBlacklist`) | The IP is blacklisted. | Change egress IP. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `IP 地址不在白名单中。` (`IpNotInWhitelist`) | The IP is not allowlisted. | Allowlist the IP. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `超过配额限制。` (`LimitExceeded`) | A quota limit was exceeded. | Reduce the rate or raise the quota. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `缺少参数。` (`MissingParameter`) | A parameter is missing. | Supply it. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `产品不存在` (`NoSuchProduct`) | The product does not exist. | Use a valid product. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `接口版本不存在。` (`NoSuchVersion`) | The interface version does not exist. | Fix the version. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `请求的次数超过了频率限制。` (`RequestLimitExceeded`) | The request count exceeded the frequency limit. | Reduce the rate. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `主账号超过频率限制。` (`RequestLimitExceeded.GlobalRegionUinLimitExceeded`) | The primary account exceeded the frequency limit. | Reduce the rate. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `IP 限频。` (`RequestLimitExceeded.IPLimitExceeded`) | IP-level rate limiting. | Reduce the rate from that IP. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `主账号限频。` (`RequestLimitExceeded.UinLimitExceeded`) | Primary-account rate limiting. | Reduce the rate. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `请求包超过限制大小。` (`RequestSizeLimitExceeded`) | The request packet is too large. | Shrink it. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `资源被占用。` (`ResourceInUse`) | The resource is in use. | Wait or use another. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `资源不足。` (`ResourceInsufficient`) | Insufficient resources. | See the business sub-code. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `资源不存在。` (`ResourceNotFound`) | The resource does not exist. | Fix the resource id. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `资源不可用。` (`ResourceUnavailable`) | The resource is unavailable. | See the four business sub-codes. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `返回包超过限制大小。` (`ResponseSizeLimitExceeded`) | The response packet is too large. | Reduce the requested output size. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `当前服务暂时不可用。` (`ServiceUnavailable`) | The service is temporarily unavailable. | Retry later. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `未授权操作。` (`UnauthorizedOperation`) | Unauthorized operation. | Grant the CAM policy. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `未知参数错误，用户多传未定义的参数会导致错误。` (`UnknownParameter`) | An extra, undefined parameter was sent. | Remove it. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `操作不支持。` (`UnsupportedOperation`) | The operation is not supported. | Use a supported one. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `http(s) 请求协议错误，只支持 GET 和 POST 请求。` (`UnsupportedProtocol`) | Only GET and POST are supported. | Use GET or POST. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `接口不支持所传地域。` (`UnsupportedRegion`) | The region is not supported. | Use a supported region. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `控制台服务异常。` (`FailedOperation.ConsoleServerError`) | The console service is abnormal. | Retry later. | `/tmp/cn-docs/hy-101847.txt` (业务错误码) |
| cloud | `LogoUrl 或 LogoImage 有误，水印图下载失败。` (`FailedOperation.DownloadError` / `FailedOperation.ImageDownloadError`) | The watermark image download failed. | Fix the URL/image. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `引擎层请求超时；请稍后重试。` (`FailedOperation.EngineRequestTimeout`) | Engine-layer request timeout. | "请稍后重试" — retry later. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `引擎层内部错误；请稍后重试。` (`FailedOperation.EngineServerError`) | Engine-layer internal error. | Retry later. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `引擎层请求超过限额；请稍后重试。` (`FailedOperation.EngineServerLimitExceeded`) | Engine-layer quota exceeded. | Retry later and reduce the rate. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `免费资源包余量已用尽，请购买资源包或开通后付费。` (`FailedOperation.FreeResourcePackExhausted`) | The free resource pack is exhausted. | Buy a resource pack or enable post-payment. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `图片包含敏感内容` (`FailedOperation.GenerateImageFailed`) | The image contains sensitive content. | Change the content. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `水印图解码失败` (`FailedOperation.ImageDecodeFailed`) | The watermark image failed to decode. | Re-encode it. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `合作伙伴账号不允许开通，请更换账号。` (`FailedOperation.PartnerAccountUnSupport`) | Partner accounts cannot activate this. | Change accounts. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `资源包余量已用尽，请购买资源包或开通后付费。` (`FailedOperation.ResourcePackExhausted`) | The resource pack is exhausted. | Buy a pack or enable post-payment. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `服务未开通，请前往控制台申请试用。` (`FailedOperation.ServiceNotActivated`) | The service is not activated. | Apply for a trial in the console. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `用户主动停服。` (`FailedOperation.ServiceStop`) | The user stopped the service. | Resume it. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `欠费停服。` (`FailedOperation.ServiceStopArrears`) | Service stopped for arrears. | Pay. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `后付费设置次数超过每月限制。` (`FailedOperation.SetPayModeExceed`) | Post-pay set more than the monthly limit. | Wait for the monthly reset. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `用户未实名，请先进行实名认证。` (`FailedOperation.UserUnAuthError`) | The user is not real-name verified. | Complete verification. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `图片数量超限错误。` (`InvalidParameter.ImageCountLimitExceededError`) | Too many images. | Reduce the count. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `图片处理失败错误。` (`InvalidParameter.ImageProcessingFailureError`) | Image processing failed. | Fix the image. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `参数不合法。` (`InvalidParameter.InvalidParameter`) | The parameter is invalid. | Fix it. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `图片请求错误。` (`InvalidParameterValue.ImageRequestError`) | The image request is wrong. | Fix the image request. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `模型不存在。` (`InvalidParameterValue.Model`) | The model does not exist. | Fix the model id. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `参数字段或者值有误` (`InvalidParameterValue.ParameterValueError`) | A parameter field or value is wrong. | Fix it. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `图片可能包含敏感信息，请重试` (`OperationDenied.ImageIllegalDetected`) | The image may contain sensitive information. | Change the image. The docs say "请重试" but retrying the same image re-fails. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `文本包含违法违规信息，审核不通过。` (`OperationDenied.TextIllegalDetected`) | The text failed the legality review. | Change the text. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `计费资源已耗尽。` (`ResourceInsufficient.ChargeResourceExhaust`) | Billing resources are exhausted. | Top up. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `账号已欠费。` (`ResourceUnavailable.InArrears`) | The account is in arrears. | Pay. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `余额不足。` (`ResourceUnavailable.LowBalance`) | The balance is insufficient. | Top up. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `计费状态未知，请确认是否已在控制台开通服务。` (`ResourceUnavailable.NotExist`) | The billing state is unknown; confirm the service is activated. | Activate the service. | `/tmp/cn-docs/hy-101847.txt` |
| cloud | `账号已停服。` (`ResourceUnavailable.StopUsing`) | The account's service has been stopped. | Resume it. | `/tmp/cn-docs/hy-101847.txt` |

## Not established

- **Any English-language message for the 67 documented codes.** The catalogue is published in Chinese only; the only English string observed is the live `Incorrect API key provided:` on the OpenAI-compatible surface. Checked: `/tmp/cn-docs/hy-101847.txt` and `/tmp/cn-docs/probes/hunyuan.txt`.
- **Whether the cloud-API envelope's `Message` text is served verbatim on the OpenAI-compatible surface.** Only the 401 was observable, and it was OpenAI-shaped. Checked: the probes.
- **The status code for each of the 67 codes.** No status column is published. Checked: `/tmp/cn-docs/hy-101847.txt`.
- **Whether a `429` or `503` carries `Retry-After` or rate-limit headers.** Not documented; not observable. Checked: the catalogue and the probes.
- **Whether `RequestLimitExceeded` on the OpenAI-compatible surface is an HTTP 429 or a 200 with an `Error` field.** Not stated. Checked: `/tmp/cn-docs/hy-101847.txt`; no limit could be reached.
- **Any Midjourney-style `code` slug set** (e.g. `invalid_api_key` siblings like `model_not_found`) for the OpenAI-compatible surface — only `invalid_api_key` was observed. Checked: `/tmp/cn-docs/probes/hunyuan.txt`.