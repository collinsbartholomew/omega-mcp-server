# Chatbox — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal, template-level strings in `src/shared/models/errors.ts`
(constructor messages and the `i18nKey` templates) plus the log lines the main process writes
for config/backup handling. Angle-bracket names are placeholders the runtime substitutes.
`<OpenSettingButton>…</OpenSettingButton>` and friends are i18n markup tokens, not part of
the rendered text.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `10001` | `API Error: <message>` | Non-success HTTP response from a provider | Read `statusCode`/`responseBody` on the error object | `src/shared/models/errors.ts:30` |
| `10002` | `Network Error: <message>` | Failure before a `Response` existed | Retry | `src/shared/models/errors.ts:42` |
| `10003` | `Current AI Provider <aiProvider> Does Not Support Painting` | Provider cannot generate images | Switch provider | `src/shared/models/errors.ts:49` |
| `10005` | `Current AI Provider <aiProvider> Does Not Support Chat Completions API` | Provider cannot chat | Switch provider | `src/shared/models/errors.ts:56` |
| `10007` | `Model provider <providerId> is no longer available. Please select another model.` | Session references a deleted provider | Re-select a model | `src/shared/models/errors.ts:64` |
| unnumbered | `Generation stopped early: content-filter` / `Generation stopped early: error` | `IncompleteGenerationError` — provider's content filter or an error ended a one-shot reply | Change the request; do not resend unchanged | `src/shared/models/errors.ts:74` |
| `10006` | `OCR Error (<ocrProvider>): <cause.message>` | OCR failure, with the cause's message inline | Read the cause | `src/shared/models/errors.ts:96` |
| `10004` | `You have used up your monthly Chatbox AI quota. Please <OpenSettingButton>go to Settings</OpenSettingButton> to view your quota usage or upgrade your plan.` | `token_quota_exhausted` | Upgrade or wait for the reset | `src/shared/models/errors.ts:110-112` |
| `20049` | `Insufficient points` | `image_points_insufficient` | Top up points | `src/shared/models/errors.ts:122` |
| `20039` | `You have used up your daily Chatbox AI quota. Please <OpenSettingButton>go to Settings</OpenSettingButton> to view your quota usage or upgrade your plan.` | `free_token_quota_exhausted` **and** `token_quota_exhausted_free` — two names, one code, one message | Upgrade or wait | `src/shared/models/errors.ts:124-134` |
| `20001` | `Your current License (Chatbox AI Free/Lite) does not support the {{model}} model. To use this model, please <OpenMorePlanButton>upgrade</OpenMorePlanButton> to Chatbox AI Pro or a higher-tier package.` | `license_upgrade_required` | Upgrade | `src/shared/models/errors.ts:137-139` |
| `20002` | `Your license has expired. Please check your subscription or purchase a new one.` | `expired_license` | Renew | `src/shared/models/errors.ts:142` |
| `20047` | `Your plan has expired and has been automatically downgraded to the Free plan. Please refresh your license information and try again.` | `license_downgraded` | Refresh the license | `src/shared/models/errors.ts:148` |
| `20003` | `You have selected Chatbox AI as the model provider, but a license key has not been entered yet. Please <OpenSettingButton>click here to open Settings</OpenSettingButton> and enter your license key, or choose a different model provider.` | `license_key_required` | Enter a key | `src/shared/models/errors.ts:146-147` |
| `20004` | `The license key you entered is invalid. Please check your license key and try again.` | `license_not_found` | Fix the key | `src/shared/models/errors.ts:150` |
| `20005` | `You have exceeded the rate limit for the Chatbox AI service. Please try again later.` | `rate_limit_exceeded` | Back off | `src/shared/models/errors.ts:154` |
| `20006` | `Invalid request parameters detected. Please try again later. Persistent failures may indicate an outdated software version. Consider upgrading to access the latest performance improvements and features.` | `bad_params` | Upgrade the client | `src/shared/models/errors.ts:158-159` |
| `20007` | `File type not supported. Supported formats vary by parser. Try PDF, modern Office files, EPUB, CSV/TSV, HTML/Markdown, or non-binary text/code files. Legacy Office formats may require Chatbox AI cloud parsing.` | `file_type_not_supported` | Change the file | `src/shared/models/errors.ts:163-164` |
| `20008` | `The file you sent has expired. To protect your privacy, all file-related cache data has been cleared. You need to create a new conversation or refresh the context, and then send the file again.` | `file_expired` (7-day cache TTL implied) | Refresh the context | `src/shared/models/errors.ts:167-168` |
| `20009` | `The cache data for the file was not found. Please create a new conversation or refresh the context, and then send the file again.` | `file_not_found` | Refresh | `src/shared/models/errors.ts:171-172` |
| `20010` | `The file size exceeds the limit of 50MB. Please reduce the file size and try again.` | `file_too_large` | Shrink the file | `src/shared/models/errors.ts:175` |
| `20011` | `The {{model}} API doesn't support document understanding. You can use <LinkToAdvancedFileProcessing>Chatbox AI Service</LinkToAdvancedFileProcessing> for cloud-based document analysis, or download <LinkToHomePage>Chatbox Desktop App</LinkToHomePage> for local document analysis.` | `model_not_support_file` | Switch model or use the cloud service | `src/shared/models/errors.ts:179-180` |
| `20012` | `The {{model}} API doesn't support document understanding. You can download <LinkToHomePage>Chatbox Desktop App</LinkToHomePage> for local document analysis.` | `model_not_support_file_2` | Same | `src/shared/models/errors.ts:184-185` |
| `20013` | `Sorry, the current model {{model}} API itself does not support image understanding. If you need to send images, please switch to another model or use the recommended <OpenMorePlanButton>Chatbox AI Models</OpenMorePlanButton>.` | `model_not_support_image` | Switch model | `src/shared/models/errors.ts:189-190` |
| `20014` | `Vision capability is not enabled for Model {{model}}. Please enable it or set a default OCR model in <OpenSettingButton>Settings</OpenSettingButton>` | `model_not_support_image_2` | Enable vision / set an OCR model | `src/shared/models/errors.ts:193-194` |
| `20017` | `The {{model}} API itself does not support sending files. Due to the complexity of file parsing locally, Chatbox only processes text-based files (including code). For additional file formats and enhanced document understanding capabilities, <LinkToAdvancedFileProcessing>Chatbox AI Service</LinkToAdvancedFileProcessing> is recommended.` | `model_not_support_non_text_file` | Use text files or the cloud service | `src/shared/models/errors.ts:198-200` |
| `20018` | `The {{model}} API itself does not support sending files. Due to the complexity of file parsing locally, Chatbox only processes text-based files (including code).` | `model_not_support_non_text_file_2` | Same | `src/shared/models/errors.ts:203-205` |
| `20019` | `An error occurred while processing your request. Please try again later. If this error continues, please send an email to hi@chatboxai.com for support.` | `system_error` | Retry later | `src/shared/models/errors.ts:209-210` |
| `20020` | `An unknown error occurred. Please try again later. If this error continues, please send an email to hi@chatboxai.com for support.` | `unknown` | Retry later | `src/shared/models/errors.ts:214-215` |
| `20021` | `The {{model}} API itself does not support web browsing. Supported models: <OpenMorePlanButton>Chatbox AI models</OpenMorePlanButton>, {{supported_web_browsing_models}}` | `model_not_support_web_browsing` | Switch model | `src/shared/models/errors.ts:219-220` |
| `20022` | `The {{model}} API itself does not support web browsing. Supported models: {{supported_web_browsing_models}}` | `model_not_support_web_browsing_2` | Same | `src/shared/models/errors.ts:224-225` |
| `20023` | `No search results found. Please use another <OpenExtensionSettingButton>search provider</OpenExtensionSettingButton> or try again later.` | `no_search_result` | Change provider | `src/shared/models/errors.ts:229-230` |
| `20024` | `You have selected Chatbox AI as the search provider, but a license key has not been entered yet. Please <OpenSettingButton>click here to open Settings</OpenSettingButton> and enter your license key, or choose a different <OpenExtensionSettingButton>search provider</OpenExtensionSettingButton>.` | `chatbox_search_license_key_required` | Enter a key | `src/shared/models/errors.ts:234-236` |
| `20025` | `You have selected Tavily as the search provider, but an API key has not been entered yet. Please <OpenExtensionSettingButton>click here to open Settings</OpenExtensionSettingButton> and enter your API key, or choose a different search provider.` | `tavily_api_key_required` | Enter a key | `src/shared/models/errors.ts:240-242` |
| `20026` | `Tool use is not enabled for Model {{model}}. Please enable it in <OpenSettingButton>provider settings</OpenSettingButton> or switch to a model that supports tool use.` | `model_not_support_tool_use` | Enable tool use | `src/shared/models/errors.ts:246-247` |
| `20027` | `Mobile devices temporarily do not support local parsing of this file type. Please use text files (txt, markdown, etc.) or use <LinkToAdvancedFileProcessing>Chatbox AI Service</LinkToAdvancedFileProcessing> for cloud-based document analysis.` | `mobile_not_support_local_file_parsing` | Change file | `src/shared/models/errors.ts:251-252` |
| `20028` | `The web version temporarily does not support local parsing of this file type. Please use text files (txt, markdown, etc.) or use <LinkToAdvancedFileProcessing>Chatbox AI Service</LinkToAdvancedFileProcessing> for cloud-based document analysis.` | `web_not_support_local_file_parsing` | Change file | `src/shared/models/errors.ts:256-257` |
| `20029` | `Local document parsing failed. You can go to <OpenDocumentParserSettingButton>Settings</OpenDocumentParserSettingButton> and switch to Chatbox AI for cloud-based document parsing.` | `local_parser_failed` | Switch parser | `src/shared/models/errors.ts:261-262` |
| `20030` | `Chatbox AI document parsing failed. Please try again later.` | `chatbox_ai_parser_failed` | Retry later | `src/shared/models/errors.ts:265` |
| `20031` | `Document parsing failed. You can go to <OpenDocumentParserSettingButton>Settings</OpenDocumentParserSettingButton> and switch to Chatbox AI for cloud-based document parsing.` | `third_party_parser_failed` | Switch parser | `src/shared/models/errors.ts:269-270` |
| `20032` | `Selected document parser is currently only supported in Knowledge Base. For chat file attachments, please go to <OpenDocumentParserSettingButton>Settings</OpenDocumentParserSettingButton> and switch to Local or Chatbox AI.` | `third_party_parser_not_supported_in_chat` | Switch parser | `src/shared/models/errors.ts:274-275` |
| `20033` | `MinerU API token is required. Please go to <OpenDocumentParserSettingButton>Settings</OpenDocumentParserSettingButton> and configure your MinerU API token.` | `mineru_api_token_required` | Configure the token | `src/shared/models/errors.ts:279-280` |
| `20034` | `This file type requires a document parser. Please go to <OpenDocumentParserSettingButton>Settings</OpenDocumentParserSettingButton> and enable Chatbox AI document parsing.` | `document_parser_not_configured` | Enable a parser | `src/shared/models/errors.ts:284-285` |
| `20042` | `Storage is full. Delete some old conversations or large attachments, or free up device space, then try again.` | `file_storage_quota_exceeded` | Free space | `src/shared/models/errors.ts:384-385` |
| `20035` | `You have selected BoCha as the search provider, but an API key has not been entered yet. Please <OpenExtensionSettingButton>click here to open Settings</OpenExtensionSettingButton> and enter your API key, or choose a different search provider.` | `bocha_api_key_required` | Enter a key | `src/shared/models/errors.ts:289-291` |
| `20036` | `You have selected SearXNG as the search provider, but an instance URL has not been entered yet. Please <OpenExtensionSettingButton>click here to open Settings</OpenExtensionSettingButton> and enter your SearXNG instance URL, or choose a different search provider.` | `searxng_base_url_required` | Enter a URL | `src/shared/models/errors.ts:294-296` |
| `20048` | `You have selected DeepSeek as the search provider, but no DeepSeek API key is set up yet. Please <OpenDeepSeekProviderSettingButton>add it in the DeepSeek model provider settings</OpenDeepSeekProviderSettingButton>, or choose a different <OpenExtensionSettingButton>search provider</OpenExtensionSettingButton>.` | `deepseek_api_key_required` | Add a key | `src/shared/models/errors.ts:365-367` |
| `20037` | `Failed to read webpage content. Please try again later or use a different URL.` | `parse_link_failed` | Retry / change URL | `src/shared/models/errors.ts:298` |
| `20038` | `The current search provider does not support reading webpages. Please <OpenExtensionSettingButton>choose a different search provider</OpenExtensionSettingButton> that supports this capability.` | `parse_link_not_supported` | Change provider | `src/shared/models/errors.ts:302-303` |
| `20041` | `Failed to parse file. Please try again or use a different file format.` | `file_preprocess_failed` | Retry / change file | `src/shared/models/errors.ts:407` |
| `20043` | `No readable content was found in this attachment. Please check the file and try again.` | `empty_attachment_content` | Fix the file | `src/shared/models/errors.ts:412` |
| `20040` | `Your points are used up. Claim free reward quota to continue.` | `free_agent_mode_token_quota_exhausted` | Claim the bonus | `src/shared/models/errors.ts:417-418` |
| `20046` | `<OpenSettingButton>Sign in to Chatbox AI</OpenSettingButton> to use your account license, or choose a different <OpenDocumentParserSettingButton>document parser</OpenDocumentParserSettingButton>.` | `chatbox_ai_parser_license_key_required` | Sign in or change parser | `src/shared/models/errors.ts:322-325` |
| `20050` | `You have selected DeepSeek as the document parser, but no DeepSeek API key is set up yet. Please <OpenDeepSeekProviderSettingButton>add it in the DeepSeek model provider settings</OpenDeepSeekProviderSettingButton>, or choose a different <OpenDocumentParserSettingButton>document parser</OpenDocumentParserSettingButton>.` | `deepseek_parser_api_key_required` | Add a key | `src/shared/models/errors.ts:352-354` |
| `20051` | `Your DeepSeek account balance is insufficient. Please top up your DeepSeek account and try again.` | `deepseek_insufficient_balance` | Top up | `src/shared/models/errors.ts:358` |
| `20052` | `This file exceeds the DeepSeek document parsing limits (100 MiB and 1,000 pages). Please upload a smaller file.` | `deepseek_parser_file_too_large` | Shrink the file | `src/shared/models/errors.ts:362` |
| constructor | `Error from <providerName>: <message>` / `Error from <providerName><context>: <message>` | `handleError` unwraps ai-retry's `RetryError` to the raw error ("so the original error's message/statusCode/responseBody reach the UI instead of the generic 'Failed after N attempts'"), then wraps an `APICallError` | Read the provider name and body | `src/shared/models/abstract-ai-sdk.ts:754-780` |
| constructor | `Error from <providerName>: Unknown error` | `extractStreamErrorMessage` on a null/undefined stream error | Inspect | `src/shared/models/utils/stream-error-message.ts:36-39` |
| constructor | `<message>` (string passthrough) | `extractStreamErrorMessage` on a string error | Inspect | `src/shared/models/utils/stream-error-message.ts:40-43` |
| constructor | `{"<json>": ...}` | `extractStreamErrorMessage` on an object with no readable `message` | Inspect the JSON | `src/shared/models/utils/stream-error-message.ts:56-64` |
| log | `config.json is invalid.` | Startup: the Electron-store config failed validation | Nothing (the app recovers from a backup) | `src/main/store-node.ts:18` |
| log | `use backup: <filepath>` | Startup: the newest valid backup was copied over the invalid config | Nothing | `src/main/store-node.ts:26` |
| log | `init store, config path: <path>` | Startup: the store path in use | Nothing | `src/main/store-node.ts:43` |
| log | `auto backup: <filename>` | A 10-minute-interval backup was taken | Nothing | `src/main/store-node.ts:60` |
| log | `auto backup error: <err>` | Backup failed | Investigate disk space | `src/main/store-node.ts:65` |
| log | `skip backup because config.json does not exist.` | No config to back up | Nothing | `src/main/store-node.ts:95` |
| log | `skip backup because config.json is invalid.` | Refusing to back up a broken config | Nothing | `src/main/store-node.ts:99` |
| log | `Failed to backup config: <err>` | Copy failed | Investigate | `src/main/store-node.ts:107` |
| log | `backup config to: <path>` | Backup written | Nothing | `src/main/store-node.ts:110` |
| log | `Ignoring invalid config backup filename: <filename>` | A `config-backup-*` file whose name does not match the strict timestamp pattern | Nothing | `src/main/store-node.ts:127`; pattern at line 13 |
| log | `Clearing <n> old backup(s)...` / `Finished clearing old backups.` | Backup rotation pass | Nothing | `src/main/store-node.ts:211, 233` |
| log | `Skip deleting invalid config backup filename: <filename>` | Refusing to delete a non-matching backup name | Nothing | `src/main/store-node.ts:216` |
| log | `Skip deleting config backup with unexpected path: <path>` | Path does not match the expected `userData` resolution | Nothing | `src/main/store-node.ts:221` |
| log | `Skip deleting config backup because it is not a file: <path>` | Not a regular file | Nothing | `src/main/store-node.ts:226` |
| log | `Failed to clear some backups: <err>` | Deletion partially failed | Investigate | `src/main/store-node.ts:235` |

## Not established

- User-facing copy from the renderer (`src/renderer/**`) and the i18n catalogues: the
  library prefixes every button/label with an `<…Button>` token whose rendered text lives in
  `packages/chatbox-i18n`, which was not read.
- The `qwen`/`gemini`/`deepseek` adapters' provider-specific error rewrites were not read.
- `ChatboxAIAPIError.fromCodeName(response, codeName, requestId)` and `getDetail(code)`
  return `null` for an unknown name/code — the literal fallback text for that case was not
  found.