# PORTKEY — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Portkey has three distinct message surfaces, and the first thing to know is which
one you are reading.

1. **Portkey's own gateway messages**, which are prefixed — "Errors exclusively
   originating from Portkey are **prefixed with "Portkey Error".** While errors
   originating from your LLM providers (or frameworks) are **returned as they
   are**, without any transformations." Evidence:
   `https://docs.portkey.ai/docs/support/common-errors-and-resolutions.md`
   (fetched 2026-12-14).
2. **The Admin API's `AB` codes**, with a JSON envelope that differs from the
   gateway's.
3. **The Error Library** — Portkey's own catalogue of **561 upstream provider
   errors**, 417 distinct error codes and 126 distinct error types, each with a
   verbatim message and a documented solution. "Provider-specific error codes are
   passed through by Portkey. For debugging these errors, refer to our Error
   Library." Evidence:
   `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md`
   (fetched 2026-12-14).

The Error Library is reproduced in full below. It is grouped by provider, and
within a provider by error type; identical message wording that appears under
several error codes is listed once with **every** code that carries it, so no
code and no message is dropped. The library is published at
`https://portkey.ai/error-library` (a Framer SPA that serves no static body); the
rows below were extracted 2026-12-14 from that site's Framer search index at
`https://framerusercontent.com/sites/x2drnTmYgOkd3UDjGCuyk/searchIndex-iGri9FlDuMHT.json`.

**The library carries no HTTP status.** Only 13 of its 561 entries mention an
HTTP status anywhere in their body text ("The HTTP 400 Bad Request error…"), so
this table deliberately has no status column. Mapping a library entry to a status
would be a guess.

## Portkey's own messages

### The one message every unauthenticated route answers with

| Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `Portkey Error: Invalid API Key. Error Code: 03` | No valid credential, on **every** route probed | Send a valid key. Note the envelope: the message appears twice — once at the top level under `"status": "failure"`, and once nested under `error` with a short `"code": "03"` | probe 2026-12-14: `POST /v1/chat/completions`, `GET /v1/models`, `GET /v1/` — all three return `{"status":"failure","message":"Portkey Error: Invalid API Key. Error Code: 03","error":{"message":"Portkey Error: Invalid API Key. Error Code: 03","code":"03"}}` |

### The Admin API's `AB` envelope

The permission error is published in a **third** body shape — `success`/`data`
rather than `status`/`error`:

```json
{
  "success": false,
  "data": {
    "message": "You do not have enough permissions to execute this request",
    "errorCode": "AB03"
  }
}
```

"This means your API key is missing the required **permission scope**." Evidence:
`https://docs.portkey.ai/docs/help-center/you-do-not-have-enough-permissions.md`
(fetched 2026-12-14).

| Error Code | HTTP Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `AB01` | `400` | `Request Validation Error` | "missing required parameters", "incorrect data types (e.g., sending a number instead of a string)", "passing values that are not within the allowed set (enum violations)" | Fix the parameter | `https://docs.portkey.ai/docs/api-reference/admin-api/error.md` (fetched 2026-12-14) |
| `AB02` | `404` | `Request Validation Error` | The same validation class, surfacing as a 404 | Fix the request | same |
| `AB03` | `403` | `User not allowed to access the resource` | "Your API key does **not have the right permissions** for this request." | "Go to app.portkey.ai → **API Keys**, and check the permissioning for your key. Ensure it includes the required scopes for the endpoint you're calling." | same |
| `AB04` | `500` | `Internal Server Error` | A Portkey server fault | Retry | same |
| `AB05` | `401` | `Unauthorized access` | "the user is not authorized to access the resource, often due to incorrect API key permissions" | Check the key's permissions, not only its value | same |
| `AB06` | `429` | `Rate limit exceeded` | The Admin API's rate limit | Back off and retry | same |
| `AB07` | `409` | `Resource already exists` | A name collision | Change the identifier | same |
| `AB08` | `404` | `Resource not found` | A missing id | Fix the id | same |
| `AB09` | `402` | `Subscription exhausted` | "Usage is blocked due to insufficient credits" | Add credits; the same wording appears in the Error Library as `account_billing_error` | same; `https://portkey.ai/error-library` |

### The limit messages

| Situation | Response | Message | Evidence |
| - | - | - | - |
| Budget, token, or request cap reached | `412` | (no verbatim text published) — "Blocked immediately. No spend is incurred. Clears after reset or manual action." | `https://docs.portkey.ai/docs/guides/use-cases/enforcing-limits-and-budgets.md#what-happens-when-a-limit-is-hit` (fetched 2026-12-14) |
| Rate limit exceeded | `429` | (no verbatim text published) — "Blocked temporarily. Clears automatically as the time window rolls forward." | same |
| API key past its expiry date | `401` | (no verbatim text published) — "Blocked until the key is renewed or replaced." | same |
| Guardrail checks failed, request denied | `446` | (no verbatim text published) | `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md` (fetched 2026-12-14) |
| Guardrail checks failed, request successful | `246` | (no verbatim text published) | same |

### Portkey's own guidance for the other two message classes

- **Missing mandatory headers**: "This is a common error where certain mandatory
  headers might be missing from the request. Make sure that all the necessary
  headers as specified in the respective feature documentation are included in
  your requests."
- **Invalid header values**: "At times, an incorrect or unsupported value might
  be passed in a header, causing this error. Cross-check the values provided
  against the allowed ones mentioned in our documentation."
- **The isolation test**: "You can quickly verify if the problem is originating
  from Portkey by **running the same request without Portkey**. If it executes
  successfully, then it's likely that the error is with Portkey or its
  integration."

Evidence: `https://docs.portkey.ai/docs/support/common-errors-and-resolutions.md`
(fetched 2026-12-14). None of the three publishes a verbatim body.

## The Error Library — complete catalogue

Reproduced in full, grouped by provider and error type. 561 library pages, 417
distinct error codes, 126 distinct error types; every code appears in exactly one
group per message it carries.

#### openai — 175 distinct messages covering 291 error codes

| Type | Message (verbatim) | Error codes | Evidence |
| - | - | - | - |
| `access_error` | The specified model does not exist or you do not have access to it. | `#10503` | `/error-library/access-error-10503` |
| `audio_decoding_error` | The audio file could not be decoded or its format is not supported. | `#10516` | `/error-library/audio-decoding-error-10516` |
| `audio_length_error` | The provided audio file is too short. Minimum required length is 0.1 seconds. | `#10519` | `/error-library/audio-length-error-10519` |
| `authentication_error` | Incorrect API key provided. You can find your API key at https://platform.openai.com/account/api-keys. | `#10505` | `/error-library/authentication-error-10505` |
| `authentication_error` | Invalid or incorrect API key. Please check your API key at https://platform.openai.com/account/api-keys and ensure it is correctly configured. | `#10533` | `/error-library/authentication-error-10533` |
| `content_block_error` | The request has been blocked due to content filters. | `#10112`, `#10113`, `#11210000` | `/error-library/content-block-error-10112` ; `/error-library/content-block-error-10113` ; `/error-library/content-block-error-11210000` |
| `content_size_limit_error` | Maximum content size limit exceeded. The content size surpasses the allowed limit of 26214400 bytes. | `#10534` | `/error-library/content-size-limit-error-10534` |
| `content_violation_error` | Your input may contain content that is not allowed by our safety system. Please review and ensure it complies with our guidelines. | `#10068`, `#10069`, `#6810000` | `/error-library/content-violation-error-10068` ; `/error-library/content-violation-error-10069` ; `/error-library/content-violation-error-6810000` |
| `context_length_error` | The maximum context length for this model has been exceeded. Please reduce the length of your input messages. | `#10502` | `/error-library/context-length-error-10502` |
| `context_length_exceeded_error` | The total number of tokens exceeds the model"s maximum context length. Please reduce the length of your messages or functions. | `#10045` | `/error-library/context-length-exceeded-error-10045` |
| `context_length_exceeded_error` | The total number of tokens exceeds the model's maximum context length. Please reduce the length of your messages or functions. | `#10046`, `#4510000` | `/error-library/context-length-exceeded-error-10046` ; `/error-library/context-length-exceeded-error-4510000` |
| `data_format_error` | Input data is not of the expected format. Please ensure that the data is structured correctly and try again. | `#10114`, `#10115`, `#11410000` | `/error-library/data-format-error-10114` ; `/error-library/data-format-error-10115` ; `/error-library/data-format-error-11410000` |
| `download_error` | An error occurred while attempting to download a file from a specified URL. Please check the URL for correctness and ensure network connectivity. | `#10528` | `/error-library/download-error-10528` |
| `download_error` | An error occurred while attempting to download a file. Please check the URL or network connection and try again. | `#10515` | `/error-library/download-error-10515` |
| `download_error` | An error occurred while attempting to download the requested file from the specified URL. | `#10520` | `/error-library/download-error-10520` |
| `download_error` | Error while downloading files from the server. Please check your network connection or the server status. | `#10509` | `/error-library/download-error-10509` |
| `download_error` | Error while downloading media from the server. Please check your internet connection and try again. | `#10518` | `/error-library/download-error-10518` |
| `download_error` | Failed to download image due to an invalid URL. Please check the image URL or contact support for assistance. | `#10510` | `/error-library/download-error-10510` |
| `download_error` | There was an issue while downloading files from the server. The operation timed out or encountered an error. Please check your connection and try again. | `#10507` | `/error-library/download-error-10507` |
| `download_timeout_error` | Timeout occurred while downloading a resource from the server. Please check your network connection or try again later. | `#10539` | `/error-library/download-timeout-error-10539` |
| `download_timeout_error` | Timeout occurred while downloading from the specified URL. Please check your internet connection and try again. | `#10548` | `/error-library/download-timeout-error-10548` |
| `endpoint_misuse_error` | The requested operation is not supported on the current API endpoint. Please verify the endpoint URL and ensure it is appropriate for the intended request type. | `#10545` | `/error-library/endpoint-misuse-error-10545` |
| `file_type_error` | Invalid file type: Only image types are supported. | `#10079`, `#10080`, `#7910000` | `/error-library/file-type-error-10079` ; `/error-library/file-type-error-10080` ; `/error-library/file-type-error-7910000` |
| `file_type_error` | Unsupported image file uploaded. Ensure the image format is valid and supported. | `#10511` | `/error-library/file-type-error-10511` |
| `file_validation_error` | Files are invalid. | `#10083`, `#10084`, `#8310000` | `/error-library/file-validation-error-10083` ; `/error-library/file-validation-error-10084` ; `/error-library/file-validation-error-8310000` |
| `function_call_error` | Invalid function call: specified function not found in the "functions" parameter. Please ensure the function name is correctly defined. | `#10063` | `/error-library/function-call-error-10063` |
| `function_call_error` | Invalid function call: specified function not found in the 'functions' parameter. Please ensure the function name is correctly defined. | `#10064`, `#6310000` | `/error-library/function-call-error-10064` ; `/error-library/function-call-error-6310000` |
| `image_download_error` | Failed to download image. The image may contain no data due to an upload error or exceed the size limit. | `#10517` | `/error-library/image-download-error-10517` |
| `image_validation_error` | The provided image is invalid or the data is not recognized. | `#10017` | `/error-library/image-validation-error-10017` |
| `incompatibility_error` | Requested model is not compatible with the current engine. Please contact support for further assistance. | `#10092`, `#10093`, `#9210000` | `/error-library/incompatibility-error-10092` ; `/error-library/incompatibility-error-10093` ; `/error-library/incompatibility-error-9210000` |
| `input_content_error` | An issue was encountered with repetitive patterns in your prompt. Please try again with a different input. | `#10023`, `#10024`, `#2310000` | `/error-library/input-content-error-10023` ; `/error-library/input-content-error-10024` ; `/error-library/input-content-error-2310000` |
| `input_format_error` | Invalid chat format. Content must be either text or image URL type. | `#10073`, `#10074`, `#7310000` | `/error-library/input-format-error-10073` ; `/error-library/input-format-error-10074` ; `/error-library/input-format-error-7310000` |
| `input_format_error` | Invalid chat format: Unexpected keys found in message content. | `#10075`, `#10076`, `#7510000` | `/error-library/input-format-error-10075` ; `/error-library/input-format-error-10076` ; `/error-library/input-format-error-7510000` |
| `input_format_error` | Invalid chat format: missing required "url" field in image_url dictionary. | `#10100` | `/error-library/input-format-error-10100` |
| `input_format_error` | Invalid chat format: missing required 'url' field in image_url dictionary. | `#10010000`, `#10101` | `/error-library/input-format-error-10010000` ; `/error-library/input-format-error-10101` |
| `input_format_error` | The input provided is not in the expected format. Ensure that the input data is structured as an array of messages to proceed correctly. | `#10094`, `#10095`, `#9410000` | `/error-library/input-format-error-10094` ; `/error-library/input-format-error-10095` ; `/error-library/input-format-error-9410000` |
| `input_format_error` | The input provided is not of the expected string type. Ensure the input adheres to the format requirements and try again. | `#10116`, `#10117`, `#11610000` | `/error-library/input-format-error-10116` ; `/error-library/input-format-error-10117` ; `/error-library/input-format-error-11610000` |
| `input_type_error` | Input content is not of the expected type "object". | `#10115` | `/error-library/input-type-error-10115` |
| `input_type_error` | Input content is not of the expected type 'object'. | `#10116`, `#11510000` | `/error-library/input-type-error-10116` ; `/error-library/input-type-error-11510000` |
| `input_type_error` | The input provided is not of the expected string type. Please ensure that 'prompt' is a string. | `#10121`, `#12010000` | `/error-library/input-type-error-10121` ; `/error-library/input-type-error-12010000` |
| `input_type_error` | The provided input does not match the expected type. Ensure that parameters like "prompt" are correctly formatted as strings. | `#10122` | `/error-library/input-type-error-10122` |
| `input_type_error` | The provided input does not match the expected type. Ensure that parameters like 'prompt' are correctly formatted as strings. | `#10123`, `#12210000` | `/error-library/input-type-error-10123` ; `/error-library/input-type-error-12210000` |
| `input_type_error` | The provided value is not of the expected type "number". Please check and provide an appropriate value. | `#10119` | `/error-library/input-type-error-10119` |
| `input_type_error` | The provided value is not of the expected type 'number'. Please check and provide an appropriate value. | `#10120`, `#11910000` | `/error-library/input-type-error-10120` ; `/error-library/input-type-error-11910000` |
| `input_validation_error` | "role" is a required property in the input data. Please ensure all necessary fields are included. | `#10070` | `/error-library/input-validation-error-10070` |
| `input_validation_error` | 'role' is a required property in the input data. Please ensure all necessary fields are included. | `#10071`, `#7010000` | `/error-library/input-validation-error-10071` ; `/error-library/input-validation-error-7010000` |
| `input_validation_error` | Function name does not conform to the required pattern: Only letters, numbers, underscores, or hyphens are allowed, with a maximum length of 64 characters. | `#10046`, `#10047`, `#4610000` | `/error-library/input-validation-error-10046` ; `/error-library/input-validation-error-10047` ; `/error-library/input-validation-error-4610000` |
| `input_validation_error` | Input is too short. Please ensure that the provided input meets the required minimum length. | `#10096`, `#10097`, `#9610000` | `/error-library/input-validation-error-10096` ; `/error-library/input-validation-error-10097` ; `/error-library/input-validation-error-9610000` |
| `input_validation_error` | Invalid 'tools': expected an array with at least one element, but received an empty array. | `#10476` | `/error-library/input-validation-error-10476` |
| `input_validation_error` | Invalid base64 format detected in image_url. Please ensure the input is correctly encoded in base64 format. | `#10117`, `#10118`, `#11710000` | `/error-library/input-validation-error-10117` ; `/error-library/input-validation-error-10118` ; `/error-library/input-validation-error-11710000` |
| `input_validation_error` | Invalid content in message object. Please check the API reference: https://platform.openai.com/docs/api-reference. | `#10036`, `#10037`, `#3610000` | `/error-library/input-validation-error-10036` ; `/error-library/input-validation-error-10037` ; `/error-library/input-validation-error-3610000` |
| `input_validation_error` | Invalid format: Input does not match the required pattern. Please ensure it adheres to the allowed character set and length constraints. | `#10049`, `#10050`, `#4910000` | `/error-library/input-validation-error-10049` ; `/error-library/input-validation-error-10050` ; `/error-library/input-validation-error-4910000` |
| `input_validation_error` | Invalid input detected. Please check the API reference for correct usage: https://platform.openai.com/docs/api-reference. | `#10009` | `/error-library/input-validation-error-10009` |
| `input_validation_error` | Invalid input value: provided value is not among the allowed options. Please ensure the input matches one of ["system", "assistant", "user", "function"]. | `#10121` | `/error-library/input-validation-error-10121` |
| `input_validation_error` | Invalid input value: provided value is not among the allowed options. Please ensure the input matches one of ['system', 'assistant', 'user', 'function']. | `#10122`, `#12110000` | `/error-library/input-validation-error-10122` ; `/error-library/input-validation-error-12110000` |
| `input_validation_error` | Invalid input: The length of the provided string exceeds the maximum limit of 1024 characters. | `#10500` | `/error-library/input-validation-error-10500` |
| `input_validation_error` | Invalid input: The provided input does not meet the expected format or values. Please consult the API reference for more information. | `#10088`, `#10089`, `#8810000` | `/error-library/input-validation-error-10088` ; `/error-library/input-validation-error-10089` ; `/error-library/input-validation-error-8810000` |
| `input_validation_error` | Invalid input: expected a non-empty array but received an empty array. Ensure to provide an array with at least one element. | `#10478` | `/error-library/input-validation-error-10478` |
| `input_validation_error` | Invalid input: expected an array with minimum length 1, but received an empty array. | `#10552` | `/error-library/input-validation-error-10552` |
| `input_validation_error` | Invalid key in "logit_bias": only non-negative integers are allowed. | `#10108` | `/error-library/input-validation-error-10108` |
| `input_validation_error` | Invalid key in 'logit_bias': only non-negative integers are allowed. | `#10109`, `#10810000` | `/error-library/input-validation-error-10109` ; `/error-library/input-validation-error-10810000` |
| `input_validation_error` | Invalid or missing parameter: Expected an object for 'messages[2].tool_calls[0].function', but encountered an incorrect type or missing value. | `#10550` | `/error-library/input-validation-error-10550` |
| `input_validation_error` | Invalid role specified: the role must be one of ["system", "assistant", "user", "function"]. | `#10090` | `/error-library/input-validation-error-10090` |
| `input_validation_error` | Invalid role specified: the role must be one of ['system', 'assistant', 'user', 'function']. | `#10091`, `#9010000` | `/error-library/input-validation-error-10091` ; `/error-library/input-validation-error-9010000` |
| `input_validation_error` | Invalid value for a required field: ensure dependent fields are specified correctly. | `#10076` | `/error-library/input-validation-error-10076` |
| `input_validation_error` | Invalid value for input: expected a non-null string. | `#10020`, `#10021`, `#2010000` | `/error-library/input-validation-error-10020` ; `/error-library/input-validation-error-10021` ; `/error-library/input-validation-error-2010000` |
| `input_validation_error` | The "input" property is required but missing. Please provide the necessary data. | `#10085` | `/error-library/input-validation-error-10085` |
| `input_validation_error` | The 'input' property is required but missing. Please provide the necessary data. | `#10086`, `#8510000` | `/error-library/input-validation-error-10086` ; `/error-library/input-validation-error-8510000` |
| `input_validation_error` | The provided input does not match the required type. Expected a "string" but received a different type. Please adjust the input format to meet the specified constraints. | `#10101` | `/error-library/input-validation-error-10101` |
| `input_validation_error` | The provided input does not match the required type. Expected a 'string' but received a different type. Please adjust the input format to meet the specified constraints. | `#10102`, `#10110000` | `/error-library/input-validation-error-10102` ; `/error-library/input-validation-error-10110000` |
| `input_validation_error` | Validation error for request: additional_instructions must not exceed 32768 characters. | `#10078`, `#7710000` | `/error-library/input-validation-error-10078` ; `/error-library/input-validation-error-7710000` |
| `input_value_error` | Logit bias value is invalid or outside of the acceptable range. | `#10099`, `#10100`, `#9910000` | `/error-library/input-value-error-10099` ; `/error-library/input-value-error-10100` ; `/error-library/input-value-error-9910000` |
| `internal_error` | An unexpected internal error occurred. Please try again later or contact support if the issue persists. | `#10513` | `/error-library/internal-error-10513` |
| `invalid_argument_error` | Unrecognized request argument supplied. Please check the headers or input parameters. | `#10111`, `#10112`, `#11110000` | `/error-library/invalid-argument-error-10111` ; `/error-library/invalid-argument-error-10112` ; `/error-library/invalid-argument-error-11110000` |
| `invalid_argument_error` | Unrecognized request argument supplied. Please check the parameters provided in the request. | `#10103`, `#10104`, `#10310000` | `/error-library/invalid-argument-error-10103` ; `/error-library/invalid-argument-error-10104` ; `/error-library/invalid-argument-error-10310000` |
| `invalid_argument_error` | Unrecognized request argument supplied. Please ensure all arguments are valid. | `#10123`, `#10124`, `#12310000` | `/error-library/invalid-argument-error-10123` ; `/error-library/invalid-argument-error-10124` ; `/error-library/invalid-argument-error-12310000` |
| `invalid_content_error` | The model produced invalid content. Consider modifying your prompt if this error persists. | `#10479` | `/error-library/invalid-content-error-10479` |
| `invalid_file_format_error` | Invalid file format. Please use one of the supported formats: flac, m4a, mp3, mp4, mpeg, mpga, oga, ogg, wav, webm. | `#10555` | `/error-library/invalid-file-format-error-10555` |
| `invalid_image_url_error` | Invalid image URL: Expected a base64-encoded data URL with an image MIME type, but got a value without the 'data:' prefix. | `#10501` | `/error-library/invalid-image-url-error-10501` |
| `invalid_input_error` | Additional properties are not allowed. Unexpected property found in the input. | `#10105`, `#10106`, `#10510000` | `/error-library/invalid-input-error-10105` ; `/error-library/invalid-input-error-10106` ; `/error-library/invalid-input-error-10510000` |
| `invalid_input_error` | Invalid type for 'max_tokens': expected a supported value, but received null. | `#10536` | `/error-library/invalid-input-error-10536` |
| `invalid_model_error` | Invalid model specified. The 'model' argument should be left blank. | `#10556` | `/error-library/invalid-model-error-10556` |
| `invalid_model_error` | Invalid model specified. The model argument should be left blank. | `#10526` | `/error-library/invalid-model-error-10526` |
| `invalid_parameter_error` | Invalid parameter: messages with role "tool" must follow a preceding message with "tool_calls". | `#10034` | `/error-library/invalid-parameter-error-10034` |
| `invalid_parameter_error` | Invalid parameter: messages with role 'tool' must follow a preceding message with 'tool_calls'. | `#10035`, `#3410000` | `/error-library/invalid-parameter-error-10035` ; `/error-library/invalid-parameter-error-3410000` |
| `invalid_parameter_error` | Invalid parameter: the specified response format is not supported with the current model. | `#10014` | `/error-library/invalid-parameter-error-10014` |
| `invalid_parameter_error` | The provided size "1600x900" is not valid. Accepted values are: "256x256", "512x512", "1024x1024", "1024x1792", "1792x1024". | `#10080` | `/error-library/invalid-parameter-error-10080` |
| `invalid_parameter_error` | The provided size '1600x900' is not valid. Accepted values are: '256x256', '512x512', '1024x1024', '1024x1792', '1792x1024'. | `#10081`, `#8010000` | `/error-library/invalid-parameter-error-10081` ; `/error-library/invalid-parameter-error-8010000` |
| `invalid_role_error` | Invalid role specified in the input. The "role" field must be one of: "system", "assistant", "user", or "function". | `#10104` | `/error-library/invalid-role-error-10104` |
| `invalid_role_error` | Invalid role specified in the input. The 'role' field must be one of: 'system', 'assistant', 'user', or 'function'. | `#10105`, `#10410000` | `/error-library/invalid-role-error-10105` ; `/error-library/invalid-role-error-10410000` |
| `invalid_role_error` | Invalid role specified: input value is not one of the allowed roles ["system", "assistant", "user", "function"]. Please ensure the role is correctly defined. | `#10039` | `/error-library/invalid-role-error-10039` |
| `invalid_role_error` | Invalid role specified: input value is not one of the allowed roles ['system', 'assistant', 'user', 'function']. Please ensure the role is correctly defined. | `#10040`, `#3910000` | `/error-library/invalid-role-error-10040` ; `/error-library/invalid-role-error-3910000` |
| `invalid_role_error` | The specified role is not valid. Ensure the role is one of ["system", "assistant", "user", "function"]. | `#10097` | `/error-library/invalid-role-error-10097` |
| `invalid_role_error` | The specified role is not valid. Ensure the role is one of ['system', 'assistant', 'user', 'function']. | `#10098`, `#9710000` | `/error-library/invalid-role-error-10098` ; `/error-library/invalid-role-error-9710000` |
| `invalid_schema_error` | Invalid schema for response_format: required fields are missing or extra keys are supplied. Ensure the schema has all necessary keys and no redundant ones. | `#10535` | `/error-library/invalid-schema-error-10535` |
| `json_parsing_error` | We could not parse the JSON body of your request. Ensure the API expects a JSON payload and verify its validity. Visit help.openai.com for assistance. | `#10109`, `#10110`, `#10910000` | `/error-library/json-parsing-error-10109` ; `/error-library/json-parsing-error-10110` ; `/error-library/json-parsing-error-10910000` |
| `length_error` | The provided input is too short. Ensure that the "messages" field meets the required length. | `#10071` | `/error-library/length-error-10071` |
| `length_error` | The provided input is too short. Ensure that the 'messages' field meets the required length. | `#10072`, `#7110000` | `/error-library/length-error-10072` ; `/error-library/length-error-7110000` |
| `missing_parameter_error` | A required model parameter is missing. Please provide the necessary parameters to proceed. | `#10125`, `#10126`, `#12510000` | `/error-library/missing-parameter-error-10125` ; `/error-library/missing-parameter-error-10126` ; `/error-library/missing-parameter-error-12510000` |
| `missing_parameter_error` | A required parameter is missing in the input. Please ensure that all necessary fields are included. | `#10553` | `/error-library/missing-parameter-error-10553` |
| `missing_parameter_error` | A required parameter is missing in the request. Please ensure all necessary fields are included. | `#10506` | `/error-library/missing-parameter-error-10506` |
| `missing_parameter_error` | A required parameter is missing: 'messages[4].content[0].type'. Please ensure all necessary parameters are included in your request. | `#10554` | `/error-library/missing-parameter-error-10554` |
| `missing_property_error` | A required property is missing: "name" is required but not provided in the specified object. | `#10038` | `/error-library/missing-property-error-10038` |
| `missing_property_error` | A required property is missing: 'name' is required but not provided in the specified object. | `#10039`, `#3810000` | `/error-library/missing-property-error-10039` ; `/error-library/missing-property-error-3810000` |
| `model_access_error` | The specified model does not exist or access is denied. | `#10542` | `/error-library/model-access-error-10542` |
| `model_access_error` | The specified model does not exist or access is restricted. | `#10557` | `/error-library/model-access-error-10557` |
| `model_access_error` | The specified model does not exist or access to it is denied. | `#10537` | `/error-library/model-access-error-10537` |
| `model_access_error` | The specified model does not exist or you do not have access to it. | `#10522`, `#10549` | `/error-library/model-access-error-10522` ; `/error-library/model-access-error-10549` |
| `model_access_error` | The specified model does not exist or you do not have the necessary access permissions. | `#10547` | `/error-library/model-access-error-10547` |
| `model_access_error` | The specified model is unavailable or you lack the necessary access permissions. | `#10541` | `/error-library/model-access-error-10541` |
| `model_argument_error` | Invalid model configuration. The model argument should be left blank. | `#10527` | `/error-library/model-argument-error-10527` |
| `model_deprecation_error` | The model you are attempting to use has been deprecated. Visit the provided link for more information. | `#10544` | `/error-library/model-deprecation-error-10544` |
| `model_deprecation_error` | The selected model has been deprecated. Learn more here: https://platform.openai.com/docs/deprecations. | `#10546` | `/error-library/model-deprecation-error-10546` |
| `model_size_error` | The specified size is not supported by the model. | `#10102`, `#10103`, `#10210000` | `/error-library/model-size-error-10102` ; `/error-library/model-size-error-10103` ; `/error-library/model-size-error-10210000` |
| `model_support_error` | The specified tool is not supported in the current model. Refer to the documentation for a list of supported models. | `#10532` | `/error-library/model-support-error-10532` |
| `network_timeout_error` | Timeout while downloading resources from a remote server. Please check your network connection and try again. | `#10529` | `/error-library/network-timeout-error-10529` |
| `parameter_error` | Missing parameter: Messages with the role "function" require a "name" field to be specified. | `#10040` | `/error-library/parameter-error-10040` |
| `parameter_error` | Missing parameter: Messages with the role 'function' require a 'name' field to be specified. | `#10041`, `#4010000` | `/error-library/parameter-error-10041` ; `/error-library/parameter-error-4010000` |
| `parameter_error` | Unsupported parameter: the specified parameter is not supported with this model. Use the correct alternative parameter as instructed. | `#10524` | `/error-library/parameter-error-10524` |
| `permission_error` | Action not allowed: downloading files for the specified purpose is restricted. | `#10110`, `#10111`, `#11010000` | `/error-library/permission-error-10110` ; `/error-library/permission-error-10111` ; `/error-library/permission-error-11010000` |
| `permission_error` | You have insufficient permissions for this operation. Ensure that you have the correct role and necessary scopes, particularly if using a restricted API key. | `#10530` | `/error-library/permission-error-10530` |
| `property_validation_error` | Unexpected property detected: Certain properties are not allowed. Please review the input for unexpected entries. | `#10124`, `#10125`, `#12410000` | `/error-library/property-validation-error-10124` ; `/error-library/property-validation-error-10125` ; `/error-library/property-validation-error-12410000` |
| `request_parameter_error` | Invalid request: "functions" and "tools" cannot both be provided. "Functions" are deprecated; use the "tools" parameter instead. | `#10113` | `/error-library/request-parameter-error-10113` |
| `request_parameter_error` | Invalid request: 'functions' and 'tools' cannot both be provided. 'Functions' are deprecated; use the 'tools' parameter instead. | `#10114`, `#11310000` | `/error-library/request-parameter-error-10114` ; `/error-library/request-parameter-error-11310000` |
| `response_format_error` | "messages" must include "json" to use "response_format" as "json_object". | `#10006` | `/error-library/response-format-error-10006` |
| `safety_violation_error` | Request rejected due to a violation of safety system guidelines. Your prompt may contain disallowed content. | `#10078`, `#10079`, `#7810000` | `/error-library/safety-violation-error-10078` ; `/error-library/safety-violation-error-10079` ; `/error-library/safety-violation-error-7810000` |
| `schema_validation_error` | Invalid schema for response_format: certain properties in the schema are not permitted, such as 'minimum' or 'default' in specified contexts. | `#10538` | `/error-library/schema-validation-error-10538` |
| `schema_validation_error` | The schema for the function is invalid: Required properties are missing. | `#10107`, `#10108`, `#10710000` | `/error-library/schema-validation-error-10107` ; `/error-library/schema-validation-error-10108` ; `/error-library/schema-validation-error-10710000` |
| `server_error` | The server encountered an error processing your request. Please retry your request or contact support through the help center at help.openai.com if the issue persists. Remember to include your request ID in your communication. | `#10508` | `/error-library/server-error-10508` |
| `server_overload_error` | The server is currently overloaded. Please try again later. | `#10512` | `/error-library/server-overload-error-10512` |
| `server_processing_error` | The server encountered an error while processing your request. Please try again later. | `#10514` | `/error-library/server-processing-error-10514` |
| `string_length_exceeded_error` | Invalid message content: string too long. Expected a string with maximum length 1048576, but received a longer string. Reduce the string length to comply with the limit. | `#10472` | `/error-library/string-length-exceeded-error-10472` |
| `thread_operation_error` | Cannot add messages to a thread while an active run is in progress. | `#10067`, `#10068`, `#6710000` | `/error-library/thread-operation-error-10067` ; `/error-library/thread-operation-error-10068` ; `/error-library/thread-operation-error-6710000` |
| `token_limit_exceeded_error` | The number of completion tokens provided exceeds the model"s limit of 4096. Adjust the max_tokens parameter to comply with this limit. | `#10021` | `/error-library/token-limit-exceeded-error-10021` |
| `token_limit_exceeded_error` | The number of completion tokens provided exceeds the model's limit of 4096. Adjust the max_tokens parameter to comply with this limit. | `#10022`, `#2110000` | `/error-library/token-limit-exceeded-error-10022` ; `/error-library/token-limit-exceeded-error-2110000` |
| `tool_call_response_error` | An assistant message with "tool_calls" must be followed by tool messages responding to each "tool_call_id". Ensure there are response messages for all tool_call_ids. | `#10066` | `/error-library/tool-call-response-error-10066` |
| `tool_call_response_error` | An assistant message with 'tool_calls' must be followed by tool messages responding to each 'tool_call_id'. Ensure there are response messages for all tool_call_ids. | `#10067`, `#6610000` | `/error-library/tool-call-response-error-10067` ; `/error-library/tool-call-response-error-6610000` |
| `type_error` | Input is not of type "string". Please ensure that the input is a valid string for processing. | `#10069` | `/error-library/type-error-10069` |
| `type_error` | Input is not of type 'string'. Please ensure that the input is a valid string for processing. | `#10070`, `#6910000` | `/error-library/type-error-10070` ; `/error-library/type-error-6910000` |
| `type_error` | Invalid input: Expected an object type but received None instead. | `#10118`, `#10119`, `#11810000` | `/error-library/type-error-10118` ; `/error-library/type-error-10119` ; `/error-library/type-error-11810000` |
| `type_error` | Invalid input: expected "top_p" to be of type "number". | `#10106` | `/error-library/type-error-10106` |
| `type_error` | Invalid input: expected 'top_p' to be of type 'number'. | `#10107`, `#10610000` | `/error-library/type-error-10107` ; `/error-library/type-error-10610000` |
| `type_error` | The provided JSON is not of the expected "object" type for the response format specification. | `#10091` | `/error-library/type-error-10091` |
| `type_error` | The provided JSON is not of the expected 'object' type for the response format specification. | `#10092`, `#9110000` | `/error-library/type-error-10092` ; `/error-library/type-error-9110000` |
| `type_mismatch_error` | "null" is not a valid "array" type for the "messages" field. Please ensure the data type matches the expected format. | `#10087` | `/error-library/type-mismatch-error-10087` |
| `type_mismatch_error` | 'null' is not a valid 'array' type for the 'messages' field. Please ensure the data type matches the expected format. | `#10088`, `#8710000` | `/error-library/type-mismatch-error-10088` ; `/error-library/type-mismatch-error-8710000` |
| `type_mismatch_error` | A value is not of the expected type. Ensure that data types in the structure match the required format. | `#10043`, `#4210000` | `/error-library/type-mismatch-error-10043` ; `/error-library/type-mismatch-error-4210000` |
| `type_mismatch_error` | Input value is not of the expected type "number". Please verify compatibility with the required type for the parameter. | `#10084` | `/error-library/type-mismatch-error-10084` |
| `type_mismatch_error` | Input value is not of the expected type 'number'. Please verify compatibility with the required type for the parameter. | `#10085`, `#8410000` | `/error-library/type-mismatch-error-10085` ; `/error-library/type-mismatch-error-8410000` |
| `type_mismatch_error` | Invalid type for input: expected a string, but received a different data type. Ensure the data type matches the expected input requirements. | `#10540` | `/error-library/type-mismatch-error-10540` |
| `type_mismatch_error` | The provided "args" argument is not of type "string". Ensure that the arguments passed are of the expected string type. | `#10095` | `/error-library/type-mismatch-error-10095` |
| `type_mismatch_error` | The provided 'args' argument is not of type 'string'. Ensure that the arguments passed are of the expected string type. | `#10096`, `#9510000` | `/error-library/type-mismatch-error-10096` ; `/error-library/type-mismatch-error-9510000` |
| `type_validation_error` | Invalid type for input: expected an array of objects. Please ensure the correct data format is used. | `#10531` | `/error-library/type-validation-error-10531` |
| `unsupported_content_type_error` | Invalid content type: image URLs are only supported by certain models. | `#10028`, `#10029`, `#2810000` | `/error-library/unsupported-content-type-error-10028` ; `/error-library/unsupported-content-type-error-10029` ; `/error-library/unsupported-content-type-error-2810000` |
| `unsupported_location_error` | The specified country, region, or territory is not supported. | `#10504` | `/error-library/unsupported-location-error-10504` |
| `unsupported_parameter_error` | A specified parameter is not supported with the current model. | `#10525` | `/error-library/unsupported-parameter-error-10525` |
| `unsupported_parameter_error` | Unsupported value: 'temperature' parameter only supports the default value of 1 with this model. | `#10521` | `/error-library/unsupported-parameter-error-10521` |
| `unsupported_value_error` | The provided value for 'messages[0].role' is not supported with the current model configuration. | `#10523` | `/error-library/unsupported-value-error-10523` |
| `unsupported_value_error` | Unsupported value: The specified role is not supported with this model. | `#10543` | `/error-library/unsupported-value-error-10543` |
| `validation_error` | A required field is missing from the request body. Please ensure all necessary fields are provided. | `#10093`, `#10094`, `#9310000` | `/error-library/validation-error-10093` ; `/error-library/validation-error-10094` ; `/error-library/validation-error-9310000` |
| `validation_error` | A required field is missing. Ensure that all mandatory properties are included in the input. | `#10081`, `#10082`, `#8110000` | `/error-library/validation-error-10081` ; `/error-library/validation-error-10082` ; `/error-library/validation-error-8110000` |
| `validation_error` | A required property "type" is missing in the specified section. | `#10051` | `/error-library/validation-error-10051` |
| `validation_error` | A required property 'type' is missing in the specified section. | `#10052`, `#5110000` | `/error-library/validation-error-10052` ; `/error-library/validation-error-5110000` |
| `validation_error` | Input is too short - specific field "functions" is shorter than required length. | `#10089` | `/error-library/validation-error-10089` |
| `validation_error` | Input is too short - specific field 'functions' is shorter than required length. | `#10090`, `#8910000` | `/error-library/validation-error-10090` ; `/error-library/validation-error-8910000` |
| `validation_error` | Input value is less than the required minimum limit. Please ensure "max_tokens" is set to a value of at least 1. | `#10074` | `/error-library/validation-error-10074` |
| `validation_error` | Input value is less than the required minimum limit. Please ensure 'max_tokens' is set to a value of at least 1. | `#10075`, `#7410000` | `/error-library/validation-error-10075` ; `/error-library/validation-error-7410000` |
| `validation_error` | Invalid data type detected in request metadata; expected a string type. | `#10072`, `#10073`, `#7210000` | `/error-library/validation-error-10072` ; `/error-library/validation-error-10073` ; `/error-library/validation-error-7210000` |
| `validation_error` | Invalid input: extra fields are not permitted in the request. | `#10022`, `#10023`, `#2210000` | `/error-library/validation-error-10022` ; `/error-library/validation-error-10023` ; `/error-library/validation-error-2210000` |
| `validation_error` | Invalid model ID provided. Please check the model ID and try again. | `#10083`, `#8210000` | `/error-library/validation-error-10083` ; `/error-library/validation-error-8210000` |
| `validation_error` | Unexpected additional properties are not allowed. The specified properties were not expected within the configuration. | `#10126`, `#10127`, `#12610000` | `/error-library/validation-error-10126` ; `/error-library/validation-error-10127` ; `/error-library/validation-error-12610000` |
| `value_below_minimum_error` | The specified value is less than the minimum requirement of 1 for "max_tokens". | `#10086` | `/error-library/value-below-minimum-error-10086` |
| `value_below_minimum_error` | The specified value is less than the minimum requirement of 1 for 'max_tokens'. | `#10087`, `#8610000` | `/error-library/value-below-minimum-error-10087` ; `/error-library/value-below-minimum-error-8610000` |
| `value_error` | The provided value exceeds the allowable limit. Ensure the value is less than or equal to 100. | `#10098`, `#10099`, `#9810000` | `/error-library/value-error-10098` ; `/error-library/value-error-10099` ; `/error-library/value-error-9810000` |
| `value_mismatch_error` | Invalid value: expected 'function' but received an incompatible input. Please check the input value. | `#10551` | `/error-library/value-mismatch-error-10551` |

#### azure-openai — 70 distinct messages covering 133 error codes

| Type | Message (verbatim) | Error codes | Evidence |
| - | - | - | - |
| `content_policy_violation_error` | The response was filtered due to the prompt triggering content management policy. Please modify your prompt and retry. See our documentation for more information on content filtering policies. | `#10013`, `#10014`, `#1310000` | `/error-library/content-policy-violation-error-10013` ; `/error-library/content-policy-violation-error-10014` ; `/error-library/content-policy-violation-error-1310000` |
| `context_length_error` | The request exceeds the model"s maximum context length. Please reduce the length of the messages or completion. | `#10012` | `/error-library/context-length-error-10012` |
| `context_length_error` | The request exceeds the model's maximum context length. Please reduce the length of the messages or completion. | `#10013`, `#1210000` | `/error-library/context-length-error-10013` ; `/error-library/context-length-error-1210000` |
| `data_structure_error` | The "messages" parameter is expected to be of type "array". Please ensure the input follows the required data structure. | `#10024` | `/error-library/data-structure-error-10024` |
| `data_structure_error` | The 'messages' parameter is expected to be of type 'array'. Please ensure the input follows the required data structure. | `#10025`, `#2410000` | `/error-library/data-structure-error-10025` ; `/error-library/data-structure-error-2410000` |
| `description_length_error` | The description provided for a function or component is too long and exceeds the acceptable limit. Please shorten the description to comply with length constraints. | `#10058`, `#10059`, `#5810000` | `/error-library/description-length-error-10058` ; `/error-library/description-length-error-10059` ; `/error-library/description-length-error-5810000` |
| `function_call_error` | Invalid function call: The specified function name does not exist in the provided parameters. | `#10065`, `#10066`, `#6510000` | `/error-library/function-call-error-10065` ; `/error-library/function-call-error-10066` ; `/error-library/function-call-error-6510000` |
| `image_validation_error` | The provided image is invalid or the data is not recognized. | `#10018`, `#1710000` | `/error-library/image-validation-error-10018` ; `/error-library/image-validation-error-1710000` |
| `input_format_error` | Input data is not in the correct format: expected a list of messages but received incorrect structure. | `#10061`, `#10062`, `#6110000` | `/error-library/input-format-error-10061` ; `/error-library/input-format-error-10062` ; `/error-library/input-format-error-6110000` |
| `input_format_error` | Invalid image data: the provided image data is not correctly formatted in base64. | `#10043`, `#10044`, `#4310000` | `/error-library/input-format-error-10043` ; `/error-library/input-format-error-10044` ; `/error-library/input-format-error-4310000` |
| `input_size_error` | The image size must be greater than zero and cannot exceed 20971520 bytes. | `#10044`, `#10045`, `#4410000` | `/error-library/input-size-error-10044` ; `/error-library/input-size-error-10045` ; `/error-library/input-size-error-4410000` |
| `input_type_error` | The provided input does not match the expected type "array" for the "functions" field. Ensure that the input structure is an array as required. | `#10018` | `/error-library/input-type-error-10018` |
| `input_type_error` | The provided input does not match the expected type 'array' for the 'functions' field. Ensure that the input structure is an array as required. | `#10019`, `#1810000` | `/error-library/input-type-error-10019` ; `/error-library/input-type-error-1810000` |
| `input_validation_error` | Additional properties are not allowed. Unexpected properties encountered in the input payload. | `#10055`, `#5410000` | `/error-library/input-validation-error-10055` ; `/error-library/input-validation-error-5410000` |
| `input_validation_error` | Invalid image URL: The URL must be a valid HTTP, HTTPS, or a base64-encoded data URL. | `#10048`, `#4710000` | `/error-library/input-validation-error-10048` ; `/error-library/input-validation-error-4710000` |
| `input_validation_error` | Invalid input detected. Please check the API reference for correct usage: https://platform.openai.com/docs/api-reference. | `#10010`, `#910000` | `/error-library/input-validation-error-10010` ; `/error-library/input-validation-error-910000` |
| `input_validation_error` | Invalid input role: expected a role from ["system", "assistant", "user", "function"]. Please correct the role and try again. | `#10056` | `/error-library/input-validation-error-10056` |
| `input_validation_error` | Invalid input role: expected a role from ['system', 'assistant', 'user', 'function']. Please correct the role and try again. | `#10057`, `#5610000` | `/error-library/input-validation-error-10057` ; `/error-library/input-validation-error-5610000` |
| `input_validation_error` | Invalid input: "assitant" is not a recognized role. Accepted roles are "system", "assistant", "user", or "function". | `#10031` | `/error-library/input-validation-error-10031` |
| `input_validation_error` | Invalid input: 'assitant' is not a recognized role. Accepted roles are 'system', 'assistant', 'user', or 'function'. | `#10032`, `#3110000` | `/error-library/input-validation-error-10032` ; `/error-library/input-validation-error-3110000` |
| `input_validation_error` | Invalid input: length of the string exceeds the maximum allowed limit of 1024 characters. | `#10475` | `/error-library/input-validation-error-10475` |
| `input_validation_error` | Invalid value for a required field: ensure dependent fields are specified correctly. | `#10077`, `#7610000` | `/error-library/input-validation-error-10077` ; `/error-library/input-validation-error-7610000` |
| `input_validation_error` | The provided value is invalid. Please check the input and try again. | `#10053`, `#10054`, `#5310000` | `/error-library/input-validation-error-10053` ; `/error-library/input-validation-error-10054` ; `/error-library/input-validation-error-5310000` |
| `invalid_argument_error` | Unrecognized request argument supplied. Please check the request parameters and try again. | `#10011`, `#10012`, `#1110000` | `/error-library/invalid-argument-error-10011` ; `/error-library/invalid-argument-error-10012` ; `/error-library/invalid-argument-error-1110000` |
| `invalid_parameter_error` | Invalid parameter: the specified response format is not supported with the current model. | `#10015`, `#1410000` | `/error-library/invalid-parameter-error-10015` ; `/error-library/invalid-parameter-error-1410000` |
| `invalid_property_error` | Additional properties are not allowed. Unexpected property found in the input. | `#10055`, `#10056`, `#5510000` | `/error-library/invalid-property-error-10055` ; `/error-library/invalid-property-error-10056` ; `/error-library/invalid-property-error-5510000` |
| `invalid_syntax_error` | Invalid usage of syntax or function call detected. Please check the API reference for proper guidelines: https://platform.openai.com/docs/api-reference. | `#10062`, `#10063`, `#6210000` | `/error-library/invalid-syntax-error-10062` ; `/error-library/invalid-syntax-error-10063` ; `/error-library/invalid-syntax-error-6210000` |
| `invalid_type_error` | Invalid type for 'messages[*].content[*].image_url.url': expected a base64-encoded data URL, but got a different type instead. | `#10480` | `/error-library/invalid-type-error-10480` |
| `invalid_value_error` | Invalid value provided. Supported values include: 'system', 'assistant', 'user', 'function', 'tool', and others depending on context. | `#10477` | `/error-library/invalid-value-error-10477` |
| `length_limit_error` | "$.messages" exceeds the maximum length of 2048 items. Please reduce the number of items in the messages. | `#10026` | `/error-library/length-limit-error-10026` |
| `length_limit_error` | '$.messages' exceeds the maximum length of 2048 items. Please reduce the number of items in the messages. | `#10027`, `#2610000` | `/error-library/length-limit-error-10027` ; `/error-library/length-limit-error-2610000` |
| `missing_parameter_error` | Missing required parameter: Ensure all mandatory parameters are included in your request. | `#10482` | `/error-library/missing-parameter-error-10482` |
| `missing_property_error` | "content" is a required property but is missing from the input. | `#10030` | `/error-library/missing-property-error-10030` |
| `missing_property_error` | 'content' is a required property but is missing from the input. | `#10031`, `#3010000` | `/error-library/missing-property-error-10031` ; `/error-library/missing-property-error-3010000` |
| `model_incompatibility_error` | The completion operation does not work with the specified model. Please choose a different model and try again. You can learn more about which models can be used with each operation here: https://go.microsoft.com/fwlink/?linkid=2197993. | `#10025`, `#10026`, `#2510000` | `/error-library/model-incompatibility-error-10025` ; `/error-library/model-incompatibility-error-10026` ; `/error-library/model-incompatibility-error-2510000` |
| `model_incompatibility_error` | The embeddings operation does not work with the specified model. Please choose a different model and try again. You can learn more about compatible models for each operation here: https://go.microsoft.com/fwlink/?linkid=2197993. | `#10008`, `#10009`, `#810000` | `/error-library/model-incompatibility-error-10008` ; `/error-library/model-incompatibility-error-10009` ; `/error-library/model-incompatibility-error-810000` |
| `model_operation_error` | The specified model is incompatible with the chosen operation. Please select a different model and try again. Learn more about compatible models with operations here: https://go.microsoft.com/fwlink/?linkid=2197993. | `#10032`, `#10033`, `#3210000` | `/error-library/model-operation-error-10032` ; `/error-library/model-operation-error-10033` ; `/error-library/model-operation-error-3210000` |
| `pattern_mismatch_error` | The function name does not match the expected pattern. Ensure it only includes letters, numbers, underscores, or hyphens. | `#10474` | `/error-library/pattern-mismatch-error-10474` |
| `prompt_error` | An error was detected in the prompt. Please try again with a different prompt. | `#10016`, `#10017`, `#1610000` | `/error-library/prompt-error-10016` ; `/error-library/prompt-error-10017` ; `/error-library/prompt-error-1610000` |
| `query_error` | User query processing error: The provided input is not of the expected type or format. Please ensure the query adheres to the required structure and retry. Refer to the documentation for valid query formats. | `#10029`, `#10030`, `#2910000` | `/error-library/query-error-10029` ; `/error-library/query-error-10030` ; `/error-library/query-error-2910000` |
| `resource_not_found_error` | The requested resource could not be found. Verify the resource identifier and try again. | `#10471` | `/error-library/resource-not-found-error-10471` |
| `schema_error` | Invalid schema detected for a specified function. Please ensure all required items are included in the array schema. | `#10019`, `#10020`, `#1910000` | `/error-library/schema-error-10019` ; `/error-library/schema-error-10020` ; `/error-library/schema-error-1910000` |
| `schema_validation_error` | Invalid schema detected for function due to missing array items in the specified properties context. | `#10048`, `#10049`, `#4810000` | `/error-library/schema-validation-error-10048` ; `/error-library/schema-validation-error-10049` ; `/error-library/schema-validation-error-4810000` |
| `schema_validation_error` | Invalid schema for function "guidance_web_qna": Required fields or structure do not match the expected object or boolean types. | `#10010` | `/error-library/schema-validation-error-10010` |
| `schema_validation_error` | Invalid schema for function "information_extraction": Input must be an "object" or "boolean" type. | `#10059` | `/error-library/schema-validation-error-10059` |
| `schema_validation_error` | Invalid schema for function "matching_auto_reply": The provided data type is not valid under the defined schemas. | `#10033` | `/error-library/schema-validation-error-10033` |
| `schema_validation_error` | Invalid schema for function 'guidance_web_qna': Required fields or structure do not match the expected object or boolean types. | `#10011`, `#1010000` | `/error-library/schema-validation-error-10011` ; `/error-library/schema-validation-error-1010000` |
| `schema_validation_error` | Invalid schema for function 'information_extraction': Input must be an 'object' or 'boolean' type. | `#10060`, `#5910000` | `/error-library/schema-validation-error-10060` ; `/error-library/schema-validation-error-5910000` |
| `schema_validation_error` | Invalid schema for function 'matching_auto_reply': The provided data type is not valid under the defined schemas. | `#10034`, `#3310000` | `/error-library/schema-validation-error-10034` ; `/error-library/schema-validation-error-3310000` |
| `schema_validation_error` | Invalid schema for response_format: Expected at most a specified number of enum values in total within a single schema when using structured outputs, but received an excess. Consider reducing the number of enums, or opt out of structured outputs by setting 'strict: false'. | `#10473` | `/error-library/schema-validation-error-10473` |
| `schema_validation_error` | Invalid schema type for function "information_extraction": expected type "object" or "boolean". | `#10064` | `/error-library/schema-validation-error-10064` |
| `schema_validation_error` | Invalid schema type for function 'information_extraction': expected type 'object' or 'boolean'. | `#10065`, `#6410000` | `/error-library/schema-validation-error-10065` ; `/error-library/schema-validation-error-6410000` |
| `server_processing_error` | The server encountered an error processing your request. Please try again later, or contact support if the issue persists. Include the request ID from your error message in your support request. | `#10469` | `/error-library/server-processing-error-10469` |
| `service_availability_error` | The service is temporarily unable to process your request. Please try again later. | `#10470` | `/error-library/service-availability-error-10470` |
| `type_mismatch_error` | The input for "tools" or "functions" is expected to be an array, but a different data type was provided. Please ensure the input adheres to the required schema. | `#10041` | `/error-library/type-mismatch-error-10041` |
| `type_mismatch_error` | The input for 'tools' or 'functions' is expected to be an array, but a different data type was provided. Please ensure the input adheres to the required schema. | `#10042`, `#4110000` | `/error-library/type-mismatch-error-10042` ; `/error-library/type-mismatch-error-4110000` |
| `type_mismatch_error` | The input message does not match the required object type in "messages.0". Please ensure your query is formatted correctly and matches the expected data structure. | `#10035` | `/error-library/type-mismatch-error-10035` |
| `type_mismatch_error` | The input message does not match the required object type in 'messages.0'. Please ensure your query is formatted correctly and matches the expected data structure. | `#10036`, `#3510000` | `/error-library/type-mismatch-error-10036` ; `/error-library/type-mismatch-error-3510000` |
| `type_mismatch_error` | The input provided is not of the expected type "array". Ensure the structure of the data matches the required format. | `#10050` | `/error-library/type-mismatch-error-10050` |
| `type_mismatch_error` | The input provided is not of the expected type 'array'. Ensure the structure of the data matches the required format. | `#10051`, `#5010000` | `/error-library/type-mismatch-error-10051` ; `/error-library/type-mismatch-error-5010000` |
| `type_validation_error` | A non-boolean value was encountered where a boolean type was expected. | `#10027`, `#10028`, `#2710000` | `/error-library/type-validation-error-10027` ; `/error-library/type-validation-error-10028` ; `/error-library/type-validation-error-2710000` |
| `type_validation_error` | Invalid data type: expected a "string" for the field "user" but received a different type. | `#10037` | `/error-library/type-validation-error-10037` |
| `type_validation_error` | Invalid data type: expected a 'string' for the field 'user' but received a different type. | `#10038`, `#3710000` | `/error-library/type-validation-error-10038` ; `/error-library/type-validation-error-3710000` |
| `unsupported_image_error` | You uploaded an unsupported image. Ensure the image is below 20 MB and in one of these formats: png, jpeg, gif, webp. | `#10015`, `#10016`, `#1510000` | `/error-library/unsupported-image-error-10015` ; `/error-library/unsupported-image-error-10016` ; `/error-library/unsupported-image-error-1510000` |
| `url_access_error` | The provided image URL is not accessible. Please check the URL and try again. | `#10057`, `#10058`, `#5710000` | `/error-library/url-access-error-10057` ; `/error-library/url-access-error-10058` ; `/error-library/url-access-error-5710000` |
| `validation_error` | "parameters" is a required property in the specified configuration. | `#10060` | `/error-library/validation-error-10060` |
| `validation_error` | 'parameters' is a required property in the specified configuration. | `#10061`, `#6010000` | `/error-library/validation-error-10061` ; `/error-library/validation-error-6010000` |
| `validation_schema_error` | Invalid schema for function "guidance_web_qna": One or more parameters are not of the expected type "object" or "boolean". Please check the types for "query_item", "answer", and "query_variations". | `#10052` | `/error-library/validation-schema-error-10052` |
| `validation_schema_error` | Invalid schema for function 'guidance_web_qna': One or more parameters are not of the expected type 'object' or 'boolean'. Please check the types for 'query_item', 'answer', and 'query_variations'. | `#10053`, `#5210000` | `/error-library/validation-schema-error-10053` ; `/error-library/validation-schema-error-5210000` |
| `value_not_supported_error` | Invalid value provided. Supported values are: 'text', 'image_url', 'audio_url', and 'refusal'. | `#10481` | `/error-library/value-not-supported-error-10481` |

#### anthropic — 22 distinct messages covering 30 error codes

| Type | Message (verbatim) | Error codes | Evidence |
| - | - | - | - |
| `account_billing_error` | Usage is blocked due to insufficient credits. Please visit Plans and Billing to upgrade or purchase credits. | `#10154`, `#10155`, `#15410000` | `/error-library/account-billing-error-10154` ; `/error-library/account-billing-error-10155` ; `/error-library/account-billing-error-15410000` |
| `image_size_error` | The image size exceeds the maximum allowed limit of 5 MB. Please upload a smaller image. | `#10499` | `/error-library/image-size-error-10499` |
| `input_length_error` | Prompt is too long: the number of tokens exceeds the maximum allowed limit. | `#10152`, `#10153`, `#15210000` | `/error-library/input-length-error-10152` ; `/error-library/input-length-error-10153` ; `/error-library/input-length-error-15210000` |
| `input_limit_exceeded_error` | Max tokens exceed the allowable limit for the model. Reduce the number of tokens to comply with the model"s constraints. | `#10155` | `/error-library/input-limit-exceeded-error-10155` |
| `input_limit_exceeded_error` | Max tokens exceed the allowable limit for the model. Reduce the number of tokens to comply with the model's constraints. | `#10156`, `#15510000` | `/error-library/input-limit-exceeded-error-10156` ; `/error-library/input-limit-exceeded-error-15510000` |
| `input_validation_error` | At least one message is required. Please ensure your input includes one or more messages. | `#10153`, `#10154`, `#15310000` | `/error-library/input-validation-error-10153` ; `/error-library/input-validation-error-10154` ; `/error-library/input-validation-error-15310000` |
| `input_validation_error` | Input error: text content blocks must not be empty. | `#10487` | `/error-library/input-validation-error-10487` |
| `input_validation_error` | Input should be a valid list. Please ensure the input format is correct. | `#10497` | `/error-library/input-validation-error-10497` |
| `input_validation_error` | Input should be a valid string. | `#10494` | `/error-library/input-validation-error-10494` |
| `input_validation_error` | The 'max_tokens' field is required and cannot be left empty. | `#10152`, `#15110000` | `/error-library/input-validation-error-10152` ; `/error-library/input-validation-error-15110000` |
| `input_validation_error` | The input for 'messages.0.content.2.image.source.media_type' is invalid. Acceptable media types are 'image/jpeg', 'image/png', 'image/gif', or 'image/webp'. | `#10498` | `/error-library/input-validation-error-10498` |
| `input_validation_error` | The text content block cannot be empty. Please ensure all input fields are filled. | `#10496` | `/error-library/input-validation-error-10496` |
| `insufficient_balance_error` | Your credit balance is too low to access the requested service. Please visit Plans & Billing to upgrade or purchase credits. | `#10489` | `/error-library/insufficient-balance-error-10489` |
| `invalid_image_error` | The provided image data is invalid. Please ensure the image is correctly formatted. | `#10495` | `/error-library/invalid-image-error-10495` |
| `message_content_error` | All messages must have non-empty content except for the optional final assistant message. | `#10492` | `/error-library/message-content-error-10492` |
| `model_configuration_error` | There is an issue with the model configuration for 'portkey-claude-rag'. Please check the model settings and parameters. | `#10491` | `/error-library/model-configuration-error-10491` |
| `model_error` | The model specified is not recognized or supported. Please ensure you are using a valid model identifier. | `#10485` | `/error-library/model-error-10485` |
| `model_selection_error` | The selected model 'claude-3-5-sonnet' is not available or recognized. Please verify the model name and try again. | `#10493` | `/error-library/model-selection-error-10493` |
| `model_unavailable_error` | The specified model 'meta-llama/Llama-3-70b-chat-hf' is unavailable or cannot be accessed at this time. Please verify the model identifier or check system availability. | `#10486` | `/error-library/model-unavailable-error-10486` |
| `permission_error` | The request could not be processed due to insufficient permissions or restrictions. | `#10490` | `/error-library/permission-error-10490` |
| `system_overload_error` | The system encountered an overload and is unable to process the request at this time. Please try again later. | `#10483` | `/error-library/system-overload-error-10483` |
| `tool_definition_error` | Requests must define tools when including 'tool_use' or 'tool_result' blocks. | `#10488` | `/error-library/tool-definition-error-10488` |

#### google — 24 distinct messages covering 42 error codes

| Type | Message (verbatim) | Error codes | Evidence |
| `api_precondition_error` | Invalid response received: User location is not supported for the API use. Please check the API preconditions and try again. | `#10127`, `#10128`, `#12710000` | `/error-library/api-precondition-error-10127` ; `/error-library/api-precondition-error-10128` ; `/error-library/api-precondition-error-12710000` |
| `authentication_error` | Authentication failed due to an expired API key. Please renew your API key to restore access. | `#10129`, `#10130`, `#12910000` | `/error-library/authentication-error-10129` ; `/error-library/authentication-error-10130` ; `/error-library/authentication-error-12910000` |
| `authentication_error` | Invalid response from Google: API key not found or invalid. Please provide a valid API key. | `#10134`, `#10135`, `#13410000` | `/error-library/authentication-error-10134` ; `/error-library/authentication-error-10135` ; `/error-library/authentication-error-13410000` |
| `configuration_error` | Json mode is not enabled for the specified model configuration. | `#10567` | `/error-library/configuration-error-10567` |
| `input_validation_error` | Contents must not be empty. Ensure that the required input parts are provided before submitting the request. | `#10571` | `/error-library/input-validation-error-10571` |
| `input_validation_error` | The "contents" field is missing in the request. Please provide the necessary content before proceeding. | `#10131` | `/error-library/input-validation-error-10131` |
| `input_validation_error` | The 'contents' field is missing in the request. Please provide the necessary content before proceeding. | `#10132`, `#13110000` | `/error-library/input-validation-error-10132` ; `/error-library/input-validation-error-13110000` |
| `internal_server_error` | An internal error occurred. Please try again later or contact support if the issue persists. | `#10560` | `/error-library/internal-server-error-10560` |
| `invalid_argument_error` | Invalid response received due to missing required fields in the request. Please ensure all necessary content is specified properly. | `#10137`, `#13610000` | `/error-library/invalid-argument-error-10137` ; `/error-library/invalid-argument-error-13610000` |
| `invalid_argument_error` | Invalid response received: Ensure that multiturn requests alternate between user and model for proper processing. | `#10135`, `#10136`, `#13510000` | `/error-library/invalid-argument-error-10135` ; `/error-library/invalid-argument-error-10136` ; `/error-library/invalid-argument-error-13510000` |
| `invalid_argument_error` | Invalid response received: Please ensure multiturn requests end with a user role or a function response. | `#10130`, `#10131`, `#13010000` | `/error-library/invalid-argument-error-10130` ; `/error-library/invalid-argument-error-10131` ; `/error-library/invalid-argument-error-13010000` |
| `invalid_argument_error` | Invalid response received: Please use a valid role such as user or model. | `#10128`, `#10129`, `#12810000` | `/error-library/invalid-argument-error-10128` ; `/error-library/invalid-argument-error-10129` ; `/error-library/invalid-argument-error-12810000` |
| `invalid_input_error` | The provided image file is not valid. | `#10559` | `/error-library/invalid-input-error-10559` |
| `invalid_json_error` | Invalid JSON payload received due to unrecognized field 'additionalProperties' in the configuration schema. Ensure the field is correctly specified. | `#10565` | `/error-library/invalid-json-error-10565` |
| `json_parsing_error` | Invalid JSON payload received. Unknown field name identified within 'tools[0].google_search_retrieval.dynamic_retrieval_config'. Please verify the field names in your JSON structure. | `#10569` | `/error-library/json-parsing-error-10569` |
| `location_restriction_error` | User location is not supported for API use. | `#10132`, `#10133`, `#13210000` | `/error-library/location-restriction-error-10132` ; `/error-library/location-restriction-error-10133` ; `/error-library/location-restriction-error-13210000` |
| `missing_input_error` | Unable to submit request due to missing or empty text parameter. Add a value to the text parameter and try again. Learn more: https://cloud.google.com/vertex-ai/generative-ai/docs/model-reference/gemini | `#10563` | `/error-library/missing-input-error-10563` |
| `model_not_found_error` | The specified model is not found or is unsupported for the requested operation. Call ListModels to view available models and their supported methods. | `#10562` | `/error-library/model-not-found-error-10562` |
| `model_not_supported_error` | The specified model is not found or is unsupported for the requested operation. Verify the model's availability and supported methods by using the ListModels feature. | `#10564` | `/error-library/model-not-supported-error-10564` |
| `payload_size_error` | Request payload size exceeds the allowable limit. Please reduce the size of the payload and try again. | `#10561` | `/error-library/payload-size-error-10561` |
| `request_format_error` | Ensure that multi-turn requests are properly formatted to end with a user role or a function response. | `#10133`, `#10134`, `#13310000` | `/error-library/request-format-error-10133` ; `/error-library/request-format-error-10134` ; `/error-library/request-format-error-13310000` |
| `service_unavailability_error` | Unable to submit request due to temporary service unavailability. Please try again later. | `#10568` | `/error-library/service-unavailability-error-10568` |
| `unsupported_file_error` | Invalid or unsupported file URI encountered. Please ensure the file link is correct and supported. | `#10570` | `/error-library/unsupported-file-error-10570` |
| `validation_error` | The property 'logic' must be non-empty for OBJECT type as per the response schema requirements. | `#10566` | `/error-library/validation-error-10566` |

#### mistral-ai — 12 distinct messages covering 26 error codes

| Type | Message (verbatim) | Error codes | Evidence |
| - | - | - | - |
| `context_length_exceeded_error` | The number of tokens in the prompt exceeds the model"s maximum context length of 32768. Please use a shorter prompt. | `#10137` | `/error-library/context-length-exceeded-error-10137` |
| `context_length_exceeded_error` | The number of tokens in the prompt exceeds the model's maximum context length of 32768. Please use a shorter prompt. | `#10138`, `#13710000` | `/error-library/context-length-exceeded-error-10138` ; `/error-library/context-length-exceeded-error-13710000` |
| `invalid_model_error` | The specified model is invalid or unsupported. Please check the model name and try again. | `#10140`, `#10141`, `#14010000` | `/error-library/invalid-model-error-10140` ; `/error-library/invalid-model-error-10141` ; `/error-library/invalid-model-error-14010000` |
| `invalid_model_error` | The specified model is invalid. Please ensure you are using a supported model. | `#10142`, `#14110000` | `/error-library/invalid-model-error-10142` ; `/error-library/invalid-model-error-14110000` |
| `model_selection_error` | Invalid model specified: Please ensure the model name is correct. | `#10138`, `#10139`, `#13810000` | `/error-library/model-selection-error-10138` ; `/error-library/model-selection-error-10139` ; `/error-library/model-selection-error-13810000` |
| `model_selection_error` | Invalid model: The specified model is not recognized or unavailable. Please verify the model name. | `#10140`, `#13910000` | `/error-library/model-selection-error-10140` ; `/error-library/model-selection-error-13910000` |
| `model_selection_error` | Invalid model: The specified model version is not recognized. Please verify the model name and version, and try again. | `#10142`, `#10143`, `#14210000` | `/error-library/model-selection-error-10142` ; `/error-library/model-selection-error-10143` ; `/error-library/model-selection-error-14210000` |
| `model_selection_error` | The model name provided is invalid. Please ensure the model name is correct and try again. | `#10144`, `#14310000` | `/error-library/model-selection-error-10144` ; `/error-library/model-selection-error-14310000` |
| `response_role_error` | Unexpected role received for serving. Expected 'User' or 'Tool' but got 'Assistant'. | `#10573` | `/error-library/response-role-error-10573` |
| `role_assignment_error` | Expected the last role to be user but received a different role. Ensure proper role assignment in your configuration. | `#10144`, `#10145`, `#14410000` | `/error-library/role-assignment-error-10144` ; `/error-library/role-assignment-error-10145` ; `/error-library/role-assignment-error-14410000` |
| `sampling_parameter_error` | Invalid sampling parameter: top_p must be set to 1 when using greedy sampling. | `#10145`, `#10146`, `#14510000` | `/error-library/sampling-parameter-error-10145` ; `/error-library/sampling-parameter-error-10146` ; `/error-library/sampling-parameter-error-14510000` |
| `subscription_error` | Account inactive or usage limit reached. | `#10572` | `/error-library/subscription-error-10572` |

#### anyscale — 8 distinct messages covering 19 error codes

| Type | Message (verbatim) | Error codes | Evidence |
| - | - | - | - |
| `input_length_error` | Input too long: The number of tokens in the input exceeds the maximum allowed length of 4096 tokens. Please reduce the input size. | `#10000`, `#10001` | `/error-library/input-length-error-010000` ; `/error-library/input-length-error-10001` |
| `json_decoding_error` | Could not decode the generated JSON. Ensure your schema is correct, as common issues include typos and bad references. | `#10002`, `#10003`, `#210000` | `/error-library/json-decoding-error-10002` ; `/error-library/json-decoding-error-10003` ; `/error-library/json-decoding-error-210000` |
| `missing_data_error` | The tool_calls information is missing in the second to last message. Please ensure all required fields are provided. | `#10005`, `#10006`, `#510000` | `/error-library/missing-data-error-10005` ; `/error-library/missing-data-error-10006` ; `/error-library/missing-data-error-510000` |
| `response_format_error` | 'messages' must include 'json' to use 'response_format' as 'json_object'. | `#10007`, `#610000` | `/error-library/response-format-error-10007` ; `/error-library/response-format-error-610000` |
| `system_message_error` | Only one system message can be specified. Please ensure no more than one system message is included in your request. | `#10003`, `#10004`, `#310000` | `/error-library/system-message-error-10003` ; `/error-library/system-message-error-10004` ; `/error-library/system-message-error-310000` |
| `validation_error` | Invalid configuration: "top_p" must be set to 1 when using greedy sampling. Please adjust your settings accordingly. | `#10004` | `/error-library/validation-error-10004` |
| `validation_error` | Invalid configuration: 'top_p' must be set to 1 when using greedy sampling. Please adjust your settings accordingly. | `#10005`, `#410000` | `/error-library/validation-error-10005` ; `/error-library/validation-error-410000` |
| `validation_error` | Validation failed: The current system does not support n>1. Refer to the documentation or support for more details. | `#10007`, `#10008`, `#710000` | `/error-library/validation-error-10007` ; `/error-library/validation-error-10008` ; `/error-library/validation-error-710000` |

#### together-ai — 5 distinct messages covering 10 error codes

| Type | Message (verbatim) | Error codes | Evidence |
| - | - | - | - |
| `input_error` | Input required: Please ensure that all necessary inputs are provided before proceeding. | `#10148`, `#10149`, `#14810000` | `/error-library/input-error-10148` ; `/error-library/input-error-10149` ; `/error-library/input-error-14810000` |
| `input_validation_error` | Input validation error: The sum of 'inputs' tokens and 'max_new_tokens' must not exceed 4097. Please adjust your inputs accordingly. | `#10151`, `#15010000` | `/error-library/input-validation-error-10151` ; `/error-library/input-validation-error-15010000` |
| `input_validation_error` | Input validation error: input fields cannot be empty. | `#10149`, `#10150`, `#14910000` | `/error-library/input-validation-error-10149` ; `/error-library/input-validation-error-10150` ; `/error-library/input-validation-error-14910000` |
| `model_input_error` | The selected model does not support image inputs. | `#10558` | `/error-library/model-input-error-10558` |
| `server_error` | An internal server error occurred. Please try again later. | `#10484` | `/error-library/server-error-10484` |

#### cohere — 2 distinct messages covering 6 error codes

| Type | Message (verbatim) | Error codes | Evidence |
| - | - | - | - |
| `input_limit_exceeded_error` | Too many tokens: the total number of tokens in the prompt exceeds the limit of 4081. Try using a shorter prompt or enable prompt truncating. See https://docs.cohere.com/reference/generate for more details. | `#10146`, `#10147`, `#14610000` | `/error-library/input-limit-exceeded-error-10146` ; `/error-library/input-limit-exceeded-error-10147` ; `/error-library/input-limit-exceeded-error-14610000` |
| `unsupported_model_error` | Invalid request: the specified model is not supported by the API. Please verify the model name and version. | `#10147`, `#10148`, `#14710000` | `/error-library/unsupported-model-error-10147` ; `/error-library/unsupported-model-error-10148` ; `/error-library/unsupported-model-error-14710000` |

#### palm — 1 distinct messages covering 3 error codes

| Type | Message (verbatim) | Error codes | Evidence |
| - | - | - | - |
| `generic_error` | An unknown error has occurred. Please try again or contact support if the problem persists. | `#10001`, `#10002`, `#110000` | `/error-library/generic-error-10001` ; `/error-library/generic-error-10002` ; `/error-library/generic-error-110000` |

## Coverage check

Every library entry is present above: 561 library pages → 560 unique
(code, type, message) triples → 319 grouped rows → 417 distinct error codes, all
listed. Provider counts in the library: `openai` 291 codes / 175 messages,
`azure-openai` 133 / 70, `google` 42 / 24, `anthropic` 30 / 22, `mistral-ai` 26 /
12, `anyscale` 19 / 8, `together-ai` 10 / 5, `cohere` 6 / 2, `palm` 3 / 1.

Extraction provenance: the `/error-library` route is a Framer single-page
application that returns no static content, so the rows were recovered from the
site's own Framer search index
(`https://framerusercontent.com/sites/x2drnTmYgOkd3UDjGCuyk/searchIndex-iGri9FlDuMHT.json`),
fetched 2026-12-14. Each row's Evidence column is the library slug it came from;
prefix it with `https://portkey.ai` for the published page.

## Not established

- **Any Error Library entry's HTTP status.** Only 13 of 561 entries mention a
  status in their body text, all of them `400` ("The HTTP 400 Bad Request error
  in the Anthropic API…"). Checked: the full search-index extraction — no entry
  carries a structured status field.
- **Whether the library's error codes appear in Portkey's own responses.**
  "Provider-specific error codes are passed through by Portkey" is the whole
  statement; no page shows a library code inside a live body. Checked:
  `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md`,
  `https://docs.portkey.ai/docs/support/common-errors-and-resolutions.md`.
- **A verbatim `412`, `429`, `408`, `246` or `446` body.** None is published.
  Checked: the inference error-codes page and the limits guide.
- **The full text of the free-tier, allowlist, `customer_verification_required`
  403s.** Checked: `https://docs.portkey.ai/docs/ai-gateway/faq` equivalent —
  `https://portkey.ai/docs/_llms/latest.txt` contains no such page for Portkey's
  own gateway beyond the AB03 help page.
- **Whether the `246`/`446` guardrail codes carry a body.** No page shows one.
  Checked: the inference error-codes page and the guardrails pages referenced from
  the index (`https://portkey.ai/docs/_llms/latest.txt`, 322 entries).
- **Any in-stream error message or SSE failure envelope.** No Portkey page
  describes one. Checked: the inference error-codes page, the fallbacks page, and
  the enterprise unified-API guide.
- **A live capture of any limited-path message.** Every 2026-12-14 probe from this
  workspace was unauthenticated and answered 401. Checked: the probes recorded in
  this file and in `status-codes.md`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.