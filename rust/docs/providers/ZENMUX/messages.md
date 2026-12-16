# ZENMUX — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

ZenMux publishes the most complete message catalogue in this folder set: a unified
envelope, a status+type quick reference, a per-message table with a cause and a
solution for each, and a streaming section. Every quoted string below is verbatim
from `https://zenmux.ai/docs/guide/advanced/error-codes.html` (fetched 2026-12-14)
unless marked as a probe.

The envelope, in ZenMux's own words: "All errors follow a unified JSON
structure" — `code` is the "HTTP status code (as a string)", `type` is the "Error
type", `message` is the "Error description". Note `code` is a **string**, so
`"403"`, not `403`.

## Envelope

```json
{
  "error": {
    "code": "403",
    "type": "access_denied",
    "message": "You have no permission to access this resource"
  }
}
```

The best-practices line tells you which field to trust: "Always handle errors
programmatically based on the `type` field — Use `type` for code logic; `message`
is for display only."

## Authentication and authorization

| Status | `type` | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `403` | `access_denied` | `You have no permission to access this resource` | "The API Key provided in the request is invalid, expired, or missing." | "Verify that the API Key is correctly passed via the Authorization: Bearer \<key\>, x-api-key, or x-goog-api-key header. Log in to the ZenMux Console to confirm that the API Key has not been revoked or expired. Ensure there are no extra spaces or line breaks when copying the API Key." | error-codes page |
| `403` | `access_denied` | `You have no permission to access this resource (request_id: a3cdfb1eb7c843b0b0ea2b6df0bc8972)` | The same error, returned for a request with **no credentials at all** — the 2026-12-14 probe | Send a key | probe 2026-12-14, `POST /v1/chat/completions` with no `Authorization` |
| `403` | `safety_check_failed` | (no body published — described only) | "the input content was blocked by an upstream safety policy" | "Adjust the prompt, images, files, or tool input content. Reduce descriptions that may trigger safety rules. Switch to a different model if necessary." | error-codes page |

## Parameter validation — every documented message

The table is published as **Error Message / Cause / Solution**, and it is the
longest message catalogue on this platform. All twelve rows:

| Status | `type` | Message (verbatim) | Cause (verbatim) | Solution (verbatim) |
| - | - | - | - | - |
| `400` | `invalid_params` | `Parameter model is required` | "Missing or empty model field" | "Add a valid model value to the request body" |
| `400` | `invalid_params` | `Model {model} is not valid` | "Specified model identifier does not exist" | "Refer to the model list for valid model names" |
| `400` | `invalid_params` | `Parameter messages is required` | "Missing messages field" | "Include a messages array in the request body" |
| `400` | `invalid_params` | `Parameter messages can not be empty` | "messages is an empty array" | "Provide at least one message" |
| `400` | `invalid_params` | `Parameter messages can not contain null elements` | "messages contains null elements" | "Remove null items from the messages array" |
| `400` | `invalid_params` | `Parameter messages can not contain elements without content` | "Message object is missing the content field" | "Ensure every message includes a content value" |
| `400` | `invalid_params` | `Parameter stream_options is not supported while stream is false` | "stream_options is set but stream is false or unset" | "Set stream: true or remove stream_options" |
| `400` | `invalid_params` | `Parameter n grater than 1 is not supported` | "n value is greater than 1" | "Set n to 1 or omit the parameter" |
| `400` | `invalid_params` | `Parameter temperature is not valid` | "temperature is negative" | "Use a temperature value ≥ 0" |
| `400` | `invalid_params` | `Parameter stream_options.include_usage conflict with usage.include` | "stream_options.include_usage conflicts with usage.include" | "Use only one of the two parameters" |
| `400` | `invalid_params` | `Parameter include_reasoning conflict with reasoning.exclude` | "include_reasoning conflicts with reasoning.exclude" | "Use only one of the two parameters" |
| `400` | `invalid_params` | `Parameter type of provider.routing is not valid` | "Invalid provider routing type" | "Refer to the Provider Routing documentation" |
| `400` | `invalid_params` | `Parameter providers of provider.routing is not valid` | "Provider routing list is empty" | "Specify at least one provider" |

`{model}` is a placeholder — the message interpolates the offending id. Note the
typo in the ninth row ("grater") is verbatim from the platform.

## Billing and subscription

| Status | `type` | Message (verbatim) | What it means | What the caller must do |
| - | - | - | - | - |
| `402` | `insufficient_credit` | `Account overdue. To prevent abuse, a non-negative balance is required for all models (including free tiers).` | "The account balance is negative (overdue)." | "Go to the ZenMux Billing page to top up your balance." |
| `402` | `reject_no_credit` | `Credit required. To prevent abuse, a positive balance is required for this model.` | "The account balance is zero or extremely low, and the requested model requires a positive balance." | "Top up your account balance. Switch to a model or plan that allows low-balance access." |
| `402` | `quote_exceeded` | `You have reached your subscription quota limit. Please wait for automatic quota refresh in the rolling time window, upgrade to a higher plan, or use a Pay-As-You-Go API Key for unlimited access. Learn more: https://zenmux.ai/docs/guide/subscription.html` | "The quota included in your current subscription plan has been exhausted." | Three documented options, in the message's own order: wait for refresh, upgrade, or switch to PAYG |

The FAQ's 402 entry is worth quoting because it explains why this status is
confusing: "**Q: I have a positive balance, so why am I getting a 402 error? A:
Check your API Key type. Subscription API Keys have independent quota limits that
are separate from your account balance. When subscription quotas are exhausted, a
402 (`quote_exceeded`) error is returned even if your balance is sufficient." Two
funding systems — a prepaid balance and a subscription quota — both answer `402`.

## Model availability

| Status | `type` | Message (verbatim) | What it means | What the caller must do |
| - | - | - | - | - |
| `404` | `model_not_available` | `The requested model is not included in your subscription plan. Please create a Pay-As-You-Go API Key to access this model, or check available models for your plan at https://zenmux.ai/docs/guide/subscription.html` | "The requested model exists but is not included in your current subscription plan." | "Check the Subscription Guide… Upgrade your subscription plan… Use a Pay-As-You-Go API Key" |
| `404` | `invalid_model` | (no body published — described only) | "The specified model identifier does not match any known model." | "Check for typos in the model name. Refer to the model list for valid model identifiers." |
| `404` | `model_not_supported` | (no body published — described only) | "The model exists but does not support the API being called." | "Check the model's detail page to confirm which APIs it supports." |

Three `404`s, three different problems, and only one of them publishes a body.
`model_not_available` is the plan problem; `invalid_model` is the id problem;
`model_not_supported` is the protocol problem.

## Rate and capacity

| Status | `type` | Message (verbatim) | What it means | What the caller must do |
| - | - | - | - | - |
| `429` | `rate_limit` | `Rate limit exceeded` | "The request rate has exceeded the allowed limit. This may originate from platform-level rate limiting or upstream provider rate limiting." | "Reduce request frequency — Add delays between requests or use an exponential backoff strategy. Spread peak traffic — Distribute calls more evenly over time." |
| `413` | `invalid_params` | `Prompt is too long` | "The request body (including all messages) exceeds the model's maximum context length." | "Reduce the number or length of messages in the messages array. Consider using a model that supports a larger context window. Summarize earlier conversation turns instead of including the full history." |
| `422` | `provider_unprocessable_entity_error` | (no body published — the `message` is described as carrying "the specific description") | "The request passed platform-side validation, but the upstream model provider was unable to process it. This typically occurs when the upstream provider has stricter requirements for field structure, tools, formatted output, or multimodal inputs." | "Review the specific description in the message field of the response… Remove optional/advanced parameters and retry with a minimal request." |
| `502` | `no_provider_available` | (no body published) | "No upstream provider is currently available to handle the request, possibly due to: The specified provider does not exist. All configured upstream providers for this model are experiencing failures. All providers failed after multiple retries." | "Relax or remove provider-specific routing rules. Wait briefly and retry." |
| `520` | `provider_internal_server_error` | (no body published) | "Unable to communicate with provider" | Retry with backoff |
| `524` | `provider_internal_server_error` | (no body published) | "Provider timed out" | Retry with backoff |
| `422` | (management plane, no `type` published) | (no body published) | "Exceeding the limit returns a 422 error" on `GET /api/v1/management/flow_rate` | Wait out the window; each endpoint has an independent counter |

## Server errors

| Status | `type` | Message (verbatim) | What it means | What the caller must do |
| - | - | - | - | - |
| `500` | `internal_server_error` | (no body published) | "An unexpected server error occurred, possibly due to: A transient platform failure. An upstream error being consolidated into an internal error by the platform." | "Retry with backoff — Most 500 errors are transient and can be resolved with exponential backoff retries. If the issue persists, contact support with the X-ZenMux-RequestId from the response headers." |
| `500` | `provider_api_error` / `provider_error` | (no body published) | "The request reached the upstream provider, and the issue most likely originated on the provider's side." | "Retry with backoff… contact support with the X-ZenMux-RequestId" |

## Streaming messages

| Situation | Verbatim | What it means |
| - | - | - |
| SSE keep-alive comment | `: ZENMUX PROCESSING` | "This is not an error — it is a keep-alive signal sent every 10 seconds to prevent connection timeouts. Per the SSE specification, your client parser should ignore lines starting with `:`." |
| In-stream failure | (no verbatim body) | "If an error occurs after streaming has started, it will not fall back to a standard JSON error body. Instead, the stream will terminate or emit a failure event within the stream." |
| Client-initiated disconnect | (no body) | "If the client disconnects voluntarily (e.g., cancels the request), the server will clean up the in-progress stream and release resources. Client-initiated disconnections do not produce error responses." |

## Probe-captured body (2026-12-14, this workspace, no key)

`POST https://zenmux.ai/api/v1/chat/completions`, no `Authorization` header:

```json
{"error":{"code":"403","type":"access_denied","message":"You have no permission to access this resource (request_id: a3cdfb1eb7c843b0b0ea2b6df0bc8972)"}}
```

The request id appears twice on this platform — once in the body as `request_id`
and once in the `X-ZenMux-RequestId` response header, which the docs flag as the
thing to quote to support.

## Not established

- **A verbatim body for the rows marked "(no body published)".** The catalogue
  publishes a quick-reference description for every code, but a JSON example only
  for `403 access_denied`, `413`, and the three `402`s. Checked: the whole
  `error-codes` page.
- **The verbatim text of `403 safety_check_failed`.** Checked: same page — it is
  described with troubleshooting and no body.
- **Any rate-limit number on the inference plane.** "Rate limits depend on your
  subscription plan tier." Checked: the error-codes FAQ; the only published
  inference numbers are the Builder Plan's "10–15 RPM" and its weekly concurrency
  cap, from `https://zenmux.ai/docs/guide/quickstart.html`.
- **Whether a `429` carries `Retry-After`.** Only `X-ZenMux-RequestId` is named.
  Checked: the error-codes page.
- **Any live capture of a limited-path message.** Every 2026-12-14 probe was
  unauthenticated. Checked: the probe above.
- **Any in-stream error event body** for any protocol. Checked: the streaming
  section of the error-codes page, which describes the shape in prose only.
- **The `type` value for the management-plane `422` rate limit.** No type is
  published for it. Checked: `https://zenmux.ai/docs/api/platform/flow-rate.html`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.