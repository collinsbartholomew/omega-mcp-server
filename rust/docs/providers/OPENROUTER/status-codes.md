# OPENROUTER — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

OpenRouter documents a flat status-code list, then adds a second, orthogonal
vocabulary — the typed `error_type` string carried in `error.metadata.error_type`
(or `error.error_type` / top-level `error_type` on the other two skins). The docs
are explicit that the HTTP status alone is not enough: "Use this value, not the
HTTP status code alone, to programmatically distinguish error categories."
OpenRouter also normalises every upstream provider error into that vocabulary, so
a 429 in an OpenRouter body may be OpenRouter's own limit or the upstream's, told
apart by `error.metadata.provider_code` and `error.metadata.error_type`.

**TRANSIENT OVERLOAD — bench it:** `408`, `429`, `500`, `502`, `503`, `504`, and the
mid-stream tail of a `200`. `429` and `503` "may include a standard HTTP
`Retry-After` response header indicating how many seconds to wait before
retrying", so the wait is knowable rather than guessed.

**PERMANENT REJECTION — refuse it:** `400`, `401`, `403`, `404`, `410`, `412`,
`413`, `422`. `402` is a rejection in every case *except* the in-flight-spending
budget one, which carries `Retry-After` and is explicitly transient.

**A status alone is not a classification.** `403` is a guardrail block, a budget
cap, a permission problem or a moderation flag — all permanent, all needing
different fixes. `404` can be a missing model *or* "no endpoint is available for
it (including when your data policies, such as ZDR, filter out every endpoint)".
`409` is permanent for one video case ("it can never be continued") and transient
for another ("Wait a few seconds and retry"). Read `error.metadata` before
deciding.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success — "The request was successfully executed". **Also the status every mid-generation failure arrives under:** "the HTTP status remains 200 OK, because the headers were sent before the error occurred" | Info when the body has no `error`; the failure is carried in `error` (top level, or `choices[0].error`, or a `response.failed` event) when it does | "Check the body for an `error` field even on a `200`, rather than relying on the status alone." Treat a `200` carrying an error chunk with no content as a failure, not a success | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` and `https://openrouter.ai/docs/api_reference/streaming.md#handling-errors-during-streaming` (fetched 2026-12-14) |
| `202` | Accepted — an asynchronous job was created and not finished. "Returns `202` with a job (`ImageGenerationJobResponse`) as soon as it is accepted"; batches: "Returns `202` with `status: "validating"`"; speech: "returns `202` with a job … as soon as it is accepted" | Info | Poll the returned `polling_url` until the job's terminal status; never treat acceptance as completion | `https://openrouter.ai/docs/api/api-reference/images/create-an-image-generation-job.md`; `https://openrouter.ai/docs/api/api-reference/batch/create-a-batch.md`; `https://openrouter.ai/docs/api/api-reference/tts/create-a-speech-generation-job.md` (fetched 2026-12-14) |
| `204` | No Content — a successful delete with an empty body: "Returns 204 with no body on success and 404 when the secret does not exist in the selected scope" (vault routes) | Info | Nothing; a `204` is the only success shape on those routes | `https://openrouter.ai/docs/api/api-reference/vault/delete-an-intern-secret.md` (fetched 2026-12-14) |
| `400` | Bad Request — "invalid or missing params, CORS" | Error (PERMANENT REJECTION) | Fix the request. "Your original request is invalid" is the documented condition for the HTTP line carrying the error code | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` (fetched 2026-12-14) |
| `401` | Unauthorized — "Invalid credentials (OAuth session expired, disabled/invalid API key)" | Error (PERMANENT REJECTION) | Read the message: OpenRouter returns six distinct 401 messages that each name the cause (see `messages.md`) | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md`; `https://openrouter.ai/docs/api_reference/authentication.md#troubleshooting-401-errors` (fetched 2026-12-14) |
| `402` | Payment Required — "Your account or API key has insufficient credits. Add more credits and retry the request." Also returned when "This request would exceed your available credits given your current in-flight requests" | Error (PERMANENT REJECTION for an exhausted balance; **TRANSIENT OVERLOAD for the in-flight budget case**, which carries `Retry-After`) | "Check `error.metadata.limit_source`": `openrouter_in_flight_budget` → wait for `Retry-After` and retry; `openrouter_key_limit` → raise or wait for the key's reset; `openrouter_credits` → add credits or shrink the request. "A `402` without the header is not a wait-and-retry case" | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md`; `https://openrouter.ai/docs/api_reference/limits.md#handling-402-errors` (fetched 2026-12-14) |
| `403` | Forbidden — "insufficient permissions, guardrail block, or moderation flag" | Error (PERMANENT REJECTION) | Branch on `error.metadata.limit_source` / `scope`: a guardrail or workspace budget block waits for `resets_at` and cannot be retried sooner; a guardrail content block needs the prompt rewritten; a permission problem needs a different key | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md`; `https://openrouter.ai/docs/api_reference/limits.md#budget-limits` (fetched 2026-12-14) |
| `404` | Not Found — "The requested resource (model, file, etc.) does not exist" | Error (PERMANENT REJECTION) | Fix the id, **or** relax the routing filters: "when you allow providers for a specific request, both restrictions apply: your account-wide allowed providers act as the ceiling, and the request's `only` list narrows within it. If no provider satisfies both, the request fails with a 404" | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md`; `https://openrouter.ai/docs/guides/routing/provider-selection.md#allowing-only-specific-providers` (fetched 2026-12-14) |
| `408` | Request Timeout — "Your request timed out" | Error (TRANSIENT OVERLOAD) | Retry with backoff; no `Retry-After` is documented for it | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` (fetched 2026-12-14) |
| `409` | Conflict — a state conflict on the management surfaces. "Batches still in progress return `409`" on delete; "A disabled preset returns `409`" on restore; policy assignment "Fails with 409 when `expected_assignment` no longer matches the stored state"; SCIM "Requesting a different role for an existing mapping returns `409`" and "Deleting the last `admin` mapping returns `409`". On `GET /videos/{id}/content` it is transient: "the provider reports the video isn't ready yet, even though the job is `completed`" | Error, split: state-conflict `409`s are PERMANENT REJECTIONS of that action; the video `/content` `409` is TRANSIENT OVERLOAD | For state conflicts, read the state and act on it (wait, or choose a different object). For `/content`: "Wait a few seconds and retry" | `https://openrouter.ai/docs/api/api-reference/batch/delete-a-batch.md`; `.../presets/restore-a-preset.md`; `.../guardrail-policies/change-an-api-key-policy-assignment.md`; `.../scim/create-a-scim-group-mapping.md`; `https://openrouter.ai/docs/api_reference/videos.md#errors` (fetched 2026-12-14) |
| `410` | Gone — "The provider has deleted the generated video after its retention window" | Error (PERMANENT REJECTION) | "Download videos soon after completion. Submit a new job to regenerate." A `5xx` does **not** prove the video is gone; "Only a `410` confirms the provider deleted it" | `https://openrouter.ai/docs/api_reference/videos.md#errors` (fetched 2026-12-14) |
| `412` | Precondition Failed — `error_type: precondition_failed`, "A precondition header (e.g. `If-Match`) was not satisfied" | Error (PERMANENT REJECTION) | Re-read the resource and re-satisfy the precondition | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` (fetched 2026-12-14) |
| `413` | Payload Too Large — `error_type: payload_too_large`, "The request body exceeds the maximum allowed size" | Error (PERMANENT REJECTION) | Shrink the body. The video API's own `413` is narrower: "The text in the request exceeds the moderation budget for the endpoint" → "Shorten the prompt" | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md`; `https://openrouter.ai/docs/api_reference/videos.md#errors` (fetched 2026-12-14) |
| `422` | Unprocessable Entity — `error_type: unprocessable`, "The request is syntactically valid but semantically unprocessable" | Error (PERMANENT REJECTION) | Fix the semantics; no retry is documented as helping | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` (fetched 2026-12-14) |
| `429` | Too Many Requests — "You are being rate limited" | Error (**TRANSIENT OVERLOAD**) | "Retry with exponential backoff. Rate limits are transient; wait and retry rather than immediately re-sending. Honor the `Retry-After` header when present." Then decide *whose* limit it was: OpenRouter's ("OpenRouter, when you hit one of the platform limits above") or the provider's, in which case "`error.metadata.provider_code` carries the provider's original error code" and "fallback routing … retries other providers for the same model automatically before the error reaches you" | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md`; `https://openrouter.ai/docs/api_reference/limits.md#handling-429-errors` (fetched 2026-12-14) |
| `500` | Internal Server Error — `error_type: server`, "An unexpected internal error" | Error (TRANSIENT OVERLOAD) | Retry. Note the masking rule: "When a request fails with a `500`, the `message` is replaced with a generic string and `provider_code` and `openrouter_metadata` are omitted, but `error_type` is still present (`server`)" | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` (fetched 2026-12-14) |
| `502` | Bad Gateway — "Your chosen model is down or we received an invalid response from it" | Error (TRANSIENT OVERLOAD) | `error_type: provider_unavailable` — "OpenRouter may auto-retry with another provider if fallback routing is enabled". A caller without fallbacks should supply `models` fallbacks or relax routing | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` (fetched 2026-12-14) |
| `503` | Service Unavailable — "There is no available model provider that meets your routing requirements" | Error (TRANSIENT OVERLOAD) | `error_type: provider_overloaded` — "The upstream provider is temporarily overloaded. Retry after a short delay." `Retry-After` may be present | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` (fetched 2026-12-14) |
| `504` | Gateway Timeout — `error_type: timeout`, "The provider did not respond within the allowed time" | Error (TRANSIENT OVERLOAD) | Retry after a short delay; a repeatedly-timing-out provider is the thing to bench | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` (fetched 2026-12-14) |

## The typed error codes (`error_type`)

OpenRouter's own words: "When a provider error reaches your application,
OpenRouter tags it with a canonical `error_type` string — both on the
non-streaming response body and on mid-stream SSE events. … It is stable across
all three API skins even when the native protocol code is lossy." The complete
catalogue, unmerged:

### Token and length limits

| `error_type` | HTTP Status | Description (verbatim) |
| - | - | - |
| `context_length_exceeded` | 400 | "The combined input and output tokens exceed the model's context window." |
| `max_tokens_exceeded` | 400 | "Generation stopped because the output token limit (`max_output_tokens` on the Responses API, `max_tokens` or `max_completion_tokens` on Chat Completions) was reached." |
| `token_limit_exceeded` | 400 | "A token budget enforced by OpenRouter (e.g. credit-based cap) was exceeded." |
| `string_too_long` | 400 | "A single string field in the request (system prompt, user message, etc.) exceeded the provider's per-field character limit." |

Evidence: `https://openrouter.ai/docs/api_reference/errors-and-debugging.md#typed-error-codes` (fetched 2026-12-14).

### Authentication and authorization

| `error_type` | HTTP Status | Description (verbatim) |
| - | - | - |
| `authentication` | 401 | "The API key is missing, invalid, or revoked. If OpenRouter rejected your OpenRouter credential, see Troubleshooting 401 errors for what each message means." |
| `permission_denied` | 403 | "The key is valid but lacks the required permission or the request was blocked by a guardrail." |
| `payment_required` | 402 | "The account or API key has insufficient credits. Add credits and retry." |

Evidence: same page, same fetch.

### Rate limiting and availability

| `error_type` | HTTP Status | Description (verbatim) |
| - | - | - |
| `rate_limit_exceeded` | 429 | "Request- or token-level rate limit hit. Respect the `Retry-After` header before retrying." |
| `provider_overloaded` | 503 | "The upstream provider is temporarily overloaded. Retry after a short delay." |
| `provider_unavailable` | 502 | "The upstream provider returned an invalid or empty response. OpenRouter may auto-retry with another provider if fallback routing is enabled." |

Evidence: same page, same fetch.

### Request validation

| `error_type` | HTTP Status | Description (verbatim) |
| - | - | - |
| `invalid_request` | 400 | "A request parameter is malformed or missing." |
| `invalid_prompt` | 400 | "A specific message in the request (`input` on the Responses API, `messages` on Chat Completions) is invalid (e.g. unsupported role, empty content)." |
| `not_found` | 404 | "The requested resource (model, file, etc.) does not exist." |
| `precondition_failed` | 412 | "A precondition header (e.g. `If-Match`) was not satisfied." |
| `payload_too_large` | 413 | "The request body exceeds the maximum allowed size." |
| `unprocessable` | 422 | "The request is syntactically valid but semantically unprocessable." |

Evidence: same page, same fetch.

### Content policy

| `error_type` | HTTP Status | Description (verbatim) |
| - | - | - |
| `content_policy_violation` | 403 | "The input or output was flagged by a content filter that runs separately from the model (provider- or OpenRouter-level), such as Gemini's `SAFETY` block." |
| `refusal` | 403 | "The provider reported a model refusal as an error rather than as output (e.g. Anthropic's "refused to respond" / usage-policy error envelopes). `error.message` carries the provider's explanation when one is available." |

Both collapse onto one status, which the docs call out directly: "Both policy
types share one status: the request was understood and declined, so it is a 403
regardless of whether the model or a filter around it made the call, and
regardless of the provider's own wire status. The two `error_type` values only
tell you which mechanism declined it." A refusal the *model* produces as
successful output is not an error at all. Evidence: same page, same fetch.

### Image errors

| `error_type` | HTTP Status | Description (verbatim) |
| - | - | - |
| `invalid_image` | 400 | "An image in the request is corrupt or unreadable." |
| `image_too_large` | 400 | "An image exceeds the provider's maximum file size or pixel dimensions." |
| `image_too_small` | 400 | "An image is below the provider's minimum pixel dimensions." |
| `unsupported_image_format` | 400 | "The image format is not supported by the provider." |
| `image_not_found` | 404 | "The referenced image URL or file ID could not be resolved." |
| `image_download_failed` | 400 | "OpenRouter could not download the image from the provided URL (DNS failure, timeout, non-200 response, etc.)." |

Evidence: same page, same fetch.

### Generic

| `error_type` | HTTP Status | Description (verbatim) |
| - | - | - |
| `server` | 500 | "An unexpected internal error. The upstream error message is masked on this type." |
| `timeout` | 504 | "The provider did not respond within the allowed time." |
| `unmapped` | 500 | "An upstream error that doesn't map to any known category. `error.metadata.provider_code` may contain the original code." |

Evidence: same page, same fetch.

## Skin-specific status and code mapping

The same internal `error_type` is re-expressed per skin, and the docs warn that
the native code "is best-effort and can differ between formats — `error_type` is
the field to rely on across all of them."

### Chat Completions (`/api/v1/chat/completions`)

"Mid-stream errors appear as a `chat.completion.chunk` with a top-level `error`
object … The `error.metadata.error_type` field carries the typed code."
Non-streaming, the error sits on the choice: `finish_reason: "error"` plus an
`error` object beside the partial content.

### Responses API (`/api/v1/responses`)

| Internal `error_type` | Responses API `code` |
| - | - |
| `rate_limit_exceeded` | `rate_limit_exceeded` |
| `context_length_exceeded`, `invalid_request`, `refusal` | `invalid_prompt` |
| `content_policy_violation` | `image_content_policy_violation` |
| `authentication`, `provider_overloaded`, `provider_unavailable`, `timeout`, `server` | `server_error` |
| All others (including `invalid_prompt`) | `server_error` |

"Both the streaming terminal event and the non-streaming JSON body carry the
canonical `error_type` at the top level of the response object. For example, an
authentication failure collapses to the native `server_error` code but keeps
`error_type: "authentication"`."

Length-error transformation, same page: `context_length_exceeded` with
`param: "input"` (or an overflow message) stays a terminal failure ending in
`response.failed` with `error.code: "invalid_prompt"`, while
`context_length_exceeded` against the output budget, `max_tokens_exceeded`,
`token_limit_exceeded` and `string_too_long` all become
`status: "incomplete"` / `incomplete_details.reason: "max_output_tokens"`
(`finish_reason: "length"` on Chat Completions). "This allows graceful handling
of output-limit errors without treating them as failures."

### Anthropic Messages (`/api/v1/messages`)

| Internal `error_type` | Anthropic `error.type` |
| - | - |
| `authentication` | `authentication_error` |
| `permission_denied` | `permission_error` |
| `payment_required` | `billing_error` |
| `not_found`, `image_not_found` | `not_found_error` |
| `rate_limit_exceeded` | `rate_limit_error` |
| `provider_overloaded`, `timeout` | `overloaded_error` |
| `context_length_exceeded`, `content_policy_violation`, `refusal`, `invalid_request`, … | `invalid_request_error` |
| `provider_unavailable`, `server`, `unmapped`, … | `api_error` |

"Because the native `error.type` is lossy (many internal types collapse to
`api_error`), the canonical `error_type` is added inside the `error` object
alongside it." A pre-Router error carries `request_id: null`; a post-Router one
carries the `gen-` generation id. Evidence: same page, same fetch.

## Status codes that arrive inside a `200`

Once the provider has returned headers, "the `200 OK` status is committed even if
no token has been produced yet." Every later failure arrives as data:

- Chat Completions: a `chat.completion.chunk` with a top-level `error`
  (`code` can be 400, 429 or 502) and `choices[0].finish_reason: "error"`.
- Responses: a terminal `response.failed` event, or the plain `error` event the
  stream schema also defines.
- Anthropic Messages: an SSE `error` event with the same non-streaming envelope
  shape.
- "The stream is terminated after this event", and "the error can be the first
  and only event in the stream, so treat a `200` carrying an error chunk with no
  content as a failure, not a success."
- Five documented mid-stream causes: provider disconnect, provider timeout, token
  limit hit during generation, output content filter, provider overload.
- "Failover also stops once part of the answer has reached you."

Evidence: `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` and
`https://openrouter.ai/docs/api_reference/streaming.md#handling-errors-during-streaming`
(fetched 2026-12-14).

## Dated probes (2026-12-14, unauthenticated, this workspace)

| Probe | Result |
| - | - |
| `GET https://openrouter.ai/api/v1/key` with no credentials | `401` — `{"error":{"message":"No cookie auth credentials found","code":401}}`; response header `x-openrouter-error-origin: client` |
| `POST https://openrouter.ai/api/v1/chat/completions`, no `Authorization` header | `401` — `{"error":{"message":"No cookie auth credentials found","code":401}}` |
| `POST https://openrouter.ai/api/v1/chat/completions`, `Authorization: Bearer sk-or-v1-` + 64 hex | `401` — `{"error":{"message":"User not found.","code":401}}` |
| `GET https://openrouter.ai/api/v1/models/nonexistent-model-xyz` | `404` — `{"error":{"message":"Not Found","code":404}}` |
| `GET https://openrouter.ai/api/v1/models?output_modalities=nonsense` | `400` — `{"success":false,"error":{"name":"ZodError","message":"[\n  {\n    \"code\": \"custom\",\n    \"message\": \"Invalid output_modalities value: \\\"nonsense\\\". Valid values are: text, image, embeddings, audio, video, rerank, decisions, speech, transcription, all\",\n    \"path\": [\n      \"output_modalities\"\n    ]\n  }\n]"}}` — note this route's **envelope differs** from the documented `{error:{code,message}}` shape |
| `GET https://openrouter.ai/api/v1/models/openai/gpt-4o` (and `:free` variants) | `404` — `{"error":{"message":"Not Found","code":404}}` |
| `GET https://openrouter.ai/api/v1/models` | `200`, 466 models, 11 of them `:free`-suffixed |

Probes captured 2026-12-14 with `curl` from this workspace; no API key was used.

## Not established

Nothing below is documented, and none of it is guessed at here:

- **A verbatim `429` body from OpenRouter's own platform limits.** The shape is
  documented (`{"error":{"code":429,"message":"Rate limit exceeded","metadata":{"error_type":"rate_limit_exceeded"}}}`)
  but a live capture needs a key that has exhausted the free-model daily or
  per-minute cap. Checked: `https://openrouter.ai/docs/api_reference/limits.md#handling-429-errors`,
  which prints the shape rather than a capture.
- **Which `error_type` values a 408 carries.** `408` appears in the flat status
  list and in the streaming "common HTTP status codes" list, but in none of the
  typed-code tables. Checked: `errors-and-debugging.md` (both lists) — no
  `error_type` is mapped to it.
- **The exact `Retry-After` range and its absence conditions.** The docs say
  OpenRouter "may include" the header on `429`, `503` and the in-flight-budget
  `402`; which limits omit it is not stated beyond "A `402` without the header
  is not a wait-and-retry case". Checked: the Retry-After section of
  `errors-and-debugging.md` and the limits page.
- **The `X-RateLimit-*` header values.** The names are documented
  (`X-RateLimit-Limit`, `X-RateLimit-Remaining`, `X-RateLimit-Reset`, the reset
  "in milliseconds since the Unix epoch"), but "Successful inference responses
  do not include `X-RateLimit-*` headers", so a capture needs a live 429.
  Checked: the note in `limits.md`.
- **The per-IP burst limit numbers.** "The limits for key writes are lower than
  the limits for the other endpoints" — the actual numbers per endpoint are not
  published. Checked: `https://openrouter.ai/docs/api_reference/limits.md#rate-limits`.
- **Free-model per-minute overage behaviour at the boundary.** The table is
  published; what an account answers on request 21 within a minute is not.
  Checked: the same page.
- **The in-flight budget's fractions, ceilings and exemption thresholds.**
  "Exact budget fractions, ceilings, and balance or spend-history exemption
  thresholds are managed dynamically and are not published as fixed numbers."
  Checked: the in-flight section of the limits page.
- **Key-management limit headers.** `X-RateLimit-Reset` is named for that limit;
  whether `X-RateLimit-Limit` / `Remaining` accompany it is not. Checked: same page.
- **Any retry semantics for the management surfaces** (429 on `/api/v1/keys`),
  beyond "wait a few seconds and retry with exponential backoff" for the per-IP
  burst limits. Checked: same page.
- **Whether a batch item failure is reported with its own status code** inside
  the normalized results, or only as a body. Checked:
  `https://openrouter.ai/docs/api/api-reference/batch/get-batch-results.md` — it
  documents "normalized OpenRouter-format results" and cursor pagination, not a
  per-item status column.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.