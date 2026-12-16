# Chatbox — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Chatbox is an Electron desktop app (plus a Web and Mobile build), so
it has two status surfaces, both recorded:

1. **Its own numeric error codes** (`src/shared/models/errors.ts`) — `BaseError.code`, the
   `MESSAGE_ERROR_CODES` map, and the `ChatboxAIAPIError.codeNameMap` table. These are the
   app's real, enumerated statuses.
2. **The upstream HTTP statuses it relays and classifies** — which status it retries, which
   it treats as a mid-stream failure, and how an HTML gateway page is rewritten.

There is no process-exit-code table and no HTTP server, so no such section exists.

## Numeric error codes (`src/shared/models/errors.ts`)

`BaseError` sets `code = 1` and every subclass overrides it. The comment at the top of
`MESSAGE_ERROR_CODES` states the range split: "10000 - 19999 为通用网络接口错误"
(generic network/API errors) and "20000 - 29999 为 Chatbox AI 服务错误".

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `1` | `BaseError` default code — carries `requestId` | Error | Read `message` | `src/shared/models/errors.ts:1-8` |
| `10001` | `ApiError` — a non-success HTTP response from a provider. Message is prefixed `API Error: `. Carries `responseBody`, `statusCode`, `retryAfter`, `requestId` | Error | Read `statusCode`/`responseBody` | `src/shared/models/errors.ts:23-32` |
| `10002` | `NetworkError` — a failure *before* a `Response` existed. Message is prefixed `Network Error: `. Carries `host` | Error | Retry (it is in the retryable network set) | `src/shared/models/errors.ts:38-45`; `src/shared/models/retryable-chat-model.ts:52-78` |
| `10003` | `AIProviderNoImplementedPaintError` — `Current AI Provider <name> Does Not Support Painting` | Error | Switch provider | `src/shared/models/errors.ts:47-52` |
| `10004` | `CHATBOX_AI_QUOTA_EXCHANGED`/`token_quota_exhausted` — `You have used up your monthly Chatbox AI quota. Please go to Settings to view your quota usage or upgrade your plan.` | Error | Upgrade or wait for the reset | `src/shared/models/errors.ts:10, 108-114` |
| `10005` | `AIProviderNoImplementedChatError` — `Current AI Provider <name> Does Not Support Chat Completions API` | Error | Switch provider | `src/shared/models/errors.ts:54-59` |
| `10006` | `OCR_FAILED` | Error | Retry or change parser | `src/shared/models/errors.ts:11` |
| `10007` | `ModelProviderNotFoundError` — `Model provider <id> is no longer available. Please select another model.` ("The session references a provider that no longer exists (e.g. a deleted custom provider)") | Error | Re-select a model | `src/shared/models/errors.ts:9, 61-68` |
| `20001` | `license_upgrade_required` — `Your current License (Chatbox AI Free/Lite) does not support the {{model}} model. To use this model, please upgrade to Chatbox AI Pro or a higher-tier package.` | Error | Upgrade | `src/shared/models/errors.ts:135-140` |
| `20002` | `expired_license` — `Your license has expired. Please check your subscription or purchase a new one.` | Error | Renew | `src/shared/models/errors.ts:141-143` |
| `20003` | `license_key_required` — `You have selected Chatbox AI as the model provider, but a license key has not been entered yet. Please click here to open Settings and enter your license key, or choose a different model provider.` | Error | Enter a key | `src/shared/models/errors.ts:144-148` |
| `20004` | `license_not_found` — `The license key you entered is invalid. Please check your license key and try again.` | Error | Fix the key | `src/shared/models/errors.ts:149-151` |
| `20005` | `rate_limit_exceeded` — `You have exceeded the rate limit for the Chatbox AI service. Please try again later.` | Warning | Back off | `src/shared/models/errors.ts:152-155` |
| `20006` | `bad_params` — `Invalid request parameters detected. Please try again later. Persistent failures may indicate an outdated software version. Consider upgrading to access the latest performance improvements and features.` | Error | Upgrade the client | `src/shared/models/errors.ts:156-160` |
| `20007` | `file_type_not_supported` — `File type not supported. Supported formats vary by parser. Try PDF, modern Office files, EPUB, CSV/TSV, HTML/Markdown, or non-binary text/code files. Legacy Office formats may require Chatbox AI cloud parsing.` | Error | Change the file | `src/shared/models/errors.ts:161-165` |
| `20008` | `file_expired` — `The file you sent has expired. To protect your privacy, all file-related cache data has been cleared. You need to create a new conversation or refresh the context, and then send the file again.` | Error | Refresh the context | `src/shared/models/errors.ts:166-169` |
| `20009` | `file_not_found` — `The cache data for the file was not found. Please create a new conversation or refresh the context, and then send the file again.` | Error | Same | `src/shared/models/errors.ts:170-173` |
| `20010` | `file_too_large` — `The file size exceeds the limit of 50MB. Please reduce the file size and try again.` | Error | Shrink the file | `src/shared/models/errors.ts:174-176` |
| `20011` | `model_not_support_file` — `The {{model}} API doesn't support document understanding. You can use Chatbox AI Service for cloud-based document analysis, or download Chatbox Desktop App for local document analysis.` | Error | Switch model or use the cloud service | `src/shared/models/errors.ts:177-181` |
| `20012` | `model_not_support_file_2` — `The {{model}} API doesn't support document understanding. You can download Chatbox Desktop App for local document analysis.` | Error | Same | `src/shared/models/errors.ts:182-186` |
| `20013` | `model_not_support_image` — `Sorry, the current model {{model}} API itself does not support image understanding. If you need to send images, please switch to another model or use the recommended Chatbox AI Models.` | Error | Switch model | `src/shared/models/errors.ts:187-191` |
| `20014` | `model_not_support_image_2` — `Vision capability is not enabled for Model {{model}}. Please enable it or set a default OCR model in Settings` | Error | Enable vision | `src/shared/models/errors.ts:192-195` |
| `20017` | `model_not_support_non_text_file` — `The {{model}} API itself does not support sending files. Due to the complexity of file parsing locally, Chatbox only processes text-based files (including code). For additional file formats and enhanced document understanding capabilities, Chatbox AI Service is recommended.` | Error | Use text-based files or the cloud service | `src/shared/models/errors.ts:196-201` |
| `20018` | `model_not_support_non_text_file_2` — `The {{model}} API itself does not support sending files. Due to the complexity of file parsing locally, Chatbox only processes text-based files (including code).` | Error | Same | `src/shared/models/errors.ts:202-206` |
| `20019` | `system_error` — `An error occurred while processing your request. Please try again later. If this error continues, please send an email to hi@chatboxai.com for support.` | Error | Retry later | `src/shared/models/errors.ts:207-211` |
| `20020` | `unknown` — `An unknown error occurred. Please try again later. If this error continues, please send an email to hi@chatboxai.com for support.` | Error | Retry later | `src/shared/models/errors.ts:212-216` |
| `20021` | `model_not_support_web_browsing` — `The {{model}} API itself does not support web browsing. Supported models: Chatbox AI models, {{supported_web_browsing_models}}` | Error | Switch model | `src/shared/models/errors.ts:217-221` |
| `20022` | `model_not_support_web_browsing_2` — `The {{model}} API itself does not support web browsing. Supported models: {{supported_web_browsing_models}}` | Error | Same | `src/shared/models/errors.ts:222-226` |
| `20023` | `no_search_result` — `No search results found. Please use another search provider or try again later.` | Warning | Change provider | `src/shared/models/errors.ts:227-231` |
| `20024` | `chatbox_search_license_key_required` — `You have selected Chatbox AI as the search provider, but a license key has not been entered yet. Please click here to open Settings and enter your license key, or choose a different search provider.` | Error | Enter a key | `src/shared/models/errors.ts:232-237` |
| `20025` | `tavily_api_key_required` — `You have selected Tavily as the search provider, but an API key has not been entered yet. Please click here to open Settings and enter your API key, or choose a different search provider.` | Error | Enter a key | `src/shared/models/errors.ts:238-243` |
| `20026` | `model_not_support_tool_use` — `Tool use is not enabled for Model {{model}}. Please enable it in provider settings or switch to a model that supports tool use.` | Error | Enable tool use | `src/shared/models/errors.ts:244-248` |
| `20027` | `mobile_not_support_local_file_parsing` — `Mobile devices temporarily do not support local parsing of this file type. Please use text files (txt, markdown, etc.) or use Chatbox AI Service for cloud-based document analysis.` | Error | Change file | `src/shared/models/errors.ts:249-253` |
| `20028` | `web_not_support_local_file_parsing` — `The web version temporarily does not support local parsing of this file type. Please use text files (txt, markdown, etc.) or use Chatbox AI Service for cloud-based document analysis.` | Error | Change file | `src/shared/models/errors.ts:254-258` |
| `20029` | `local_parser_failed` — `Local document parsing failed. You can go to Settings and switch to Chatbox AI for cloud-based document parsing.` | Error | Switch parser | `src/shared/models/errors.ts:259-263` |
| `20030` | `chatbox_ai_parser_failed` — `Chatbox AI document parsing failed. Please try again later.` | Error | Retry later | `src/shared/models/errors.ts:264-266` |
| `20031` | `third_party_parser_failed` — `Document parsing failed. You can go to Settings and switch to Chatbox AI for cloud-based document parsing.` | Error | Switch parser | `src/shared/models/errors.ts:267-271` |
| `20032` | `third_party_parser_not_supported_in_chat` — `Selected document parser is currently only supported in Knowledge Base. For chat file attachments, please go to Settings and switch to Local or Chatbox AI.` | Error | Switch parser | `src/shared/models/errors.ts:272-276` |
| `20033` | `mineru_api_token_required` — `MinerU API token is required. Please go to Settings and configure your MinerU API token.` | Error | Configure the token | `src/shared/models/errors.ts:277-281` |
| `20034` | `document_parser_not_configured` — `This file type requires a document parser. Please go to Settings and enable Chatbox AI document parsing.` | Error | Enable a parser | `src/shared/models/errors.ts:282-286` |
| `20035` | `bocha_api_key_required` — `You have selected BoCha as the search provider, but an API key has not been entered yet. Please click here to open Settings and enter your API key, or choose a different search provider.` | Error | Enter a key | `src/shared/models/errors.ts:287-291` |
| `20036` | `searxng_base_url_required` — `You have selected SearXNG as the search provider, but an instance URL has not been entered yet. Please click here to open Settings and enter your SearXNG instance URL, or choose a different search provider.` | Error | Enter a URL | `src/shared/models/errors.ts:292-296` |
| `20037` | `parse_link_failed` — `Failed to read webpage content. Please try again later or use a different URL.` | Error | Retry / change URL | `src/shared/models/errors.ts:297-299` |
| `20038` | `parse_link_not_supported` — `The current search provider does not support reading webpages. Please choose a different search provider that supports this capability.` | Error | Change provider | `src/shared/models/errors.ts:300-304` |
| `20039` | `CHATBOX_AI_FREE_QUOTA_EXCHANGED`/`free_token_quota_exhausted` or `token_quota_exhausted_free` — `You have used up your daily Chatbox AI quota. Please go to Settings to view your quota usage or upgrade your plan.` | Error | Upgrade or wait | `src/shared/models/errors.ts:12, 117-127` |
| `20040` | `CHATBOX_AI_FREE_AGENT_MODE_QUOTA_EXCHANGED`/`free_agent_mode_token_quota_exhausted` — `Your points are used up. Claim free reward quota to continue.` ("Free users in work mode with points exhausted can still claim a one-time bonus to continue the current task") | Error | Claim the bonus | `src/shared/models/errors.ts:13, 415-419` |
| `20041` | `FILE_PREPROCESS_FAILED`/`file_preprocess_failed` — `Failed to parse file. Please try again or use a different file format.` | Error | Retry / change file | `src/shared/models/errors.ts:14, 405-409` |
| `20042` | `FILE_STORAGE_QUOTA_EXCHANGED`/`file_storage_quota_exceeded` — `Storage is full. Delete some old conversations or large attachments, or free up device space, then try again.` | Error | Free space | `src/shared/models/errors.ts:15, 382-386` |
| `20043` | `EMPTY_ATTACHMENT_CONTENT`/`empty_attachment_content` — `No readable content was found in this attachment. Please check the file and try again.` | Error | Fix the file | `src/shared/models/errors.ts:16, 410-413` |
| `20044` | `CHATBOX_AI_OCR_QUOTA_EXCHANGED` — OCR under the monthly Chatbox AI quota | Error | Upgrade | `src/shared/models/errors.ts:17`; remapped in `OCRError` at 98-106 |
| `20045` | `CHATBOX_AI_FREE_OCR_QUOTA_EXCHANGED` — OCR under the daily free quota | Error | Wait / upgrade | `src/shared/models/errors.ts:18` |
| `20046` | `chatbox_ai_parser_license_key_required` — `Sign in to Chatbox AI to use your account license, or choose a different document parser.` | Error | Sign in or change parser | `src/shared/models/errors.ts:320-325` |
| `20047` | `license_downgraded` — `Your plan has expired and has been automatically downgraded to the Free plan. Please refresh your license information and try again.` | Error | Refresh the license | `src/shared/models/errors.ts:146-149` |
| `20048` | `deepseek_api_key_required` — `You have selected DeepSeek as the search provider, but no DeepSeek API key is set up yet. Please add it in the DeepSeek model provider settings, or choose a different search provider.` | Error | Add a key | `src/shared/models/errors.ts:363-368` |
| `20049` | `IMAGE_POINTS_INSUFFICIENT`/`image_points_insufficient` — `Insufficient points` | Error | Top up points | `src/shared/models/errors.ts:19, 120-124` |
| `20050` | `deepseek_parser_api_key_required` — `You have selected DeepSeek as the document parser, but no DeepSeek API key is set up yet. Please add it in the DeepSeek model provider settings, or choose a different document parser.` | Error | Add a key | `src/shared/models/errors.ts:350-356` |
| `20051` | `deepseek_insufficient_balance` — `Your DeepSeek account balance is insufficient. Please top up your DeepSeek account and try again.` | Error | Top up | `src/shared/models/errors.ts:357-359` |
| `20052` | `deepseek_parser_file_too_large` — `This file exceeds the DeepSeek document parsing limits (100 MiB and 1,000 pages). Please upload a smaller file.` | Error | Shrink the file | `src/shared/models/errors.ts:360-363` |
| `10006` (remapped) | `OCRError` — `OCR Error (<ocrProvider>): <cause.message>`; code becomes `CHATBOX_AI_OCR_QUOTA_EXCHED` (20044) when the cause is the monthly quota, `CHATBOX_AI_FREE_OCR_QUOTA_EXCHED` (20045) when the cause is the daily free quota, otherwise `OCR_FAILED` (10006) | Error | Read the cause | `src/shared/models/errors.ts:92-107` |

## Subclasses that are status-markers rather than new codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `10001` (subclass) | `MidStreamApiError extends ApiError` — "Upstream failed after part of the response had already streamed. **Never safe to auto-retry**: the provider may have billed the partial generation, and the partial text has already reached the UI, so a silent retry would duplicate it" | Error | Never retry | `src/shared/models/errors.ts:34-36`; enforced by `hasNonReplayableCause()` at `src/shared/models/retryable-chat-model.ts:33-41` |
| `10001` (subclass) | `NonReplayableRequestError extends ApiError` — "The server may already have accepted this request; automatic replay is unsafe" | Error | Never retry | `src/shared/models/errors.ts:38-39` |
| unnumbered | `IncompleteGenerationError` — `Generation stopped early: content-filter` or `Generation stopped early: error`. "The provider ended a one-shot reply through its content filter or an error, so the partial output is unusable" | Error | Do not resend unchanged; change the request | `src/shared/models/errors.ts:70-77` |

## Upstream HTTP statuses it relays / classifies

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` | Retried by `isRetryableStatusError` (429 or any 5xx) | Warning | Retry with backoff | `src/shared/models/retryable-chat-model.ts:43-47` |
| `>= 500 && < 600` | Retried | Error | Retry with backoff | `src/shared/models/retryable-chat-model.ts:43-47` |
| `408`, `409` | Not in Chatbox's own retry set (unlike OpenHands, which retries 408/409) | Error | Do not assume a retry | `src/shared/models/retryable-chat-model.ts:43-47` |
| `502` / `503` / `504` | HTML error pages from a gateway are rewritten by `sanitizeResponseBody`: `<Bad Gateway\|Service Unavailable\|Gateway Timeout> - The server returned an HTML error page instead of a valid response.` | Error | Recognize the rewritten shape; other statuses fall back to `HTTP <status> - ...`, and unknown ones to `Server Error - ...` | `src/shared/models/abstract-ai-sdk.ts:786-799` |
| any 4xx/5xx inside a 200 stream | A gateway may answer an upstream failure "with an `{ error: { message } }` frame inside a 200 stream"; `extractStreamErrorStatusCode` reads a numeric `status`/`statusCode`/`code` field **or a bracketed status inside the message** (`"model — [402]: ..."`), accepting only integer values in [400, 600) | Error | Parse the frame, not the HTTP status | `src/shared/models/utils/stream-error-message.ts:36-42, 70-90`; comment at `abstract-ai-sdk.ts:770-773` |
| `retry-after` | Read by `retryAfterMs` from `ApiError.retryAfter` or an AI-SDK `APICallError`'s `responseHeaders`; a plain number is seconds, an HTTP-date (starts with a letter) is parsed as a date, and "malformed numeric values" are not interpreted as dates | Info | Respect the header when present | `src/shared/models/retryable-chat-model.ts:80-92` |

## Not established

- Any process exit-code or Electron `app.exit` table: none found in the files read.
- The full `ChatboxAIAPIError.codeNameMap`: 50+ codes were transcribed from
  `src/shared/models/errors.ts`; the map was read in full, but a few entries with
  commented-out codes (`model_not_support_link`, `model_not_support_link_2`, 20015/20016)
  are explicitly **commented out** and therefore not live.
- The `qwen`/`gemini`/`deepseek` provider-adapter status handling under
  `packages/chatbox-core/src/domain/...` was not read.