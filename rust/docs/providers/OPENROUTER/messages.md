# OPENROUTER — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

OpenRouter's whole error surface is
`{"error":{"code":<status>,"message":"…","metadata":{…}}}`, with the HTTP line set
to the same number as `error.code`. Two things make recognition harder than
that shape suggests. First, the *same* status carries many different texts —
OpenRouter's own 401 vocabulary alone has six messages that each name a different
cause. Second, the 403/402 family appends figures and machine-readable
`metadata`, so the text is both a human sentence and a parse target. Every row
below is quoted verbatim from the docs or from a dated probe; nothing is
paraphrased into a table cell that claims to be verbatim.

## The 401 vocabulary — the docs' own troubleshooting table

| Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `Invalid API key: this is not an OpenRouter API key` | "The `Authorization` or `x-api-key` value is a key from another provider: it starts with `sk-` but not `sk-or-`. OpenAI and Anthropic SDKs fall back to `OPENAI_API_KEY` or `ANTHROPIC_API_KEY` when you don't pass a key explicitly." | "Pass your OpenRouter key explicitly, for example `apiKey: process.env.OPENROUTER_API_KEY`, and check that `OPENROUTER_API_KEY` is set in the process that makes the request." | `https://openrouter.ai/docs/api_reference/authentication.md#troubleshooting-401-errors` (fetched 2026-12-14) |
| `401` | `No API key in the Authorization header` | "The header is `Bearer` followed by nothing, `undefined`, or `null`. This usually means the environment variable holding your key is unset." | "Set the variable, then restart the shell or app that reads it." | same |
| `401` | `Missing Authentication header` | "The `Authorization` header is malformed, for example it has extra spaces, or its value isn't a recognized credential." | "Send exactly `Authorization: Bearer <OPENROUTER_API_KEY>`, with one space and no quotes." | same |
| `401` | `Malformed authentication credential` | "The key contains characters that can't be sent in an HTTP header, often invisible characters picked up during copy-paste." | "Copy the key again from the API keys page." | same |
| `401` | `API key expired` | "The key passed its expiration date." | "Create a new key." | same |
| `401` | `Invalid API key` (with nothing after it) or `User not found.` | "The key has the OpenRouter format but was deleted, disabled, or never existed." | "Check the key on the API keys page, or create a new one." | same |
| `401` | `No cookie auth credentials found` | "A request with no credentials at all (no `Authorization` header, no `x-api-key` header, and no session cookie) returns `No cookie auth credentials found` on endpoints that also accept a signed-in session, such as `/api/v1/chat/completions`. Other endpoints may return `Missing Authentication header` instead." | Send a credential | same |

The docs also state the credential rules that produce these: "OpenRouter treats a
bearer that starts with `sk-or-v1-` as an API key. It treats a JWT as an access
token only when its issuer is `https://openrouter.ai` or
`https://clerk.openrouter.ai`, and rejects any other bearer. OpenRouter also
rejects an expired JWT and a JWT without the scope the endpoint requires."

## Documented verbatim messages by status

| Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `Invalid model specified` | A pre-stream validation failure quoted as the example in the streaming guide | Fix the model id before streaming starts — this arrives as plain JSON, not an SSE event | `https://openrouter.ai/docs/api_reference/streaming.md#errors-before-the-response-is-committed` (fetched 2026-12-14) |
| `400` | `Invalid output_modalities value: "nonsense". Valid values are: text, image, embeddings, audio, video, rerank, decisions, speech, transcription, all` | A Zod validation failure on `GET /api/v1/models`. Probe-captured 2026-12-14, and note the **envelope is different** on this route: `{"success":false,"error":{"name":"ZodError","message":"[…]"}}`, not the `{error:{code,message}}` shape | Send a listed value | dated probe 2026-12-14, `GET https://openrouter.ai/api/v1/models?output_modalities=nonsense` |
| `400` | `Invalid reference URL: ... Only HTTPS URLs are allowed` | "a `frame_images` or `input_references` URL uses `http://`, or is a video or audio data URL on a model that only fetches those by URL" | "Pass a public `https://` URL." | `https://openrouter.ai/docs/api_reference/videos.md#errors` (fetched 2026-12-14) |
| `400` | `Per-attempt overrides such as max_tokens, thinking, speed, or output_config are rejected with a 400 error` | Each `fallbacks` entry on the Anthropic Messages skin "accepts only the `model` field" | Strip the extra fields | `https://openrouter.ai/docs/guides/routing/model-fallbacks.md#limitations` (fetched 2026-12-14) |
| `400` | `fallbacks` cannot be combined with the `models` parameter; sending both returns a 400 error | Both were sent | Send one or the other | same |
| `400` | `fallbacks` accepts at most 3 entries; longer lists return a 400 error | More than three fallbacks listed | Trim to three | same |
| `402` | `This request would exceed your available credits given your current in-flight requests. Retry after in-flight requests settle, or add credits.` | `metadata.reason: "in_flight_budget_exhausted"` with `metadata.limit_source: "openrouter_in_flight_budget"` — **transient**, "can occur with no request still running, while recent costs are settling" | "The response includes a `Retry-After` header; wait for it and retry." Branch on `limit_source`, not the `remedy_hint` text | `https://openrouter.ai/docs/api_reference/limits.md#in-flight-spending-budget` (fetched 2026-12-14) |
| `402` | `Retry after your in-flight requests settle (see the Retry-After header). Adding credits at https://openrouter.ai/settings/credits raises your in-flight budget, up to a capped ceiling.` (this text is `metadata.remedy_hint`, not the `message`) | The one-line next step OpenRouter attaches to every 402 carrying `limit_source` | "It is meant for people reading logs; branch on `limit_source`, not on the hint text" | same |
| `403` | `Request blocked: prompt injection patterns detected` with `metadata.patterns: ["ignore all previous instructions"]` | A guardrail prompt-injection detector blocked the request "before it reaches a provider" | Rewrite the input; the metadata names the matched patterns | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md#guardrail-errors` (fetched 2026-12-14) |
| `403` | `Budget limit exceeded (weekly limit). Contact your org admin. $52.00 of $50.00 used; resets 2026-10-12T00:00:00.000Z.` | A workspace-default guardrail budget is spent. `limit_source: openrouter_guardrail_budget`, `scope: workspace_default_member`, `limit_usd: 50`, `spend_usd: 52`, `resets_at: "2026-10-12T00:00:00.000Z"` | "Wait for the budget window to reset (see metadata.resets_at), or ask your org admin to raise the guardrail budget." "Retrying before it will fail the same way; there is no `Retry-After` header because the wait is usually hours or days" | `https://openrouter.ai/docs/api_reference/limits.md#budget-limits` (fetched 2026-12-14) |
| `403` | `Org member budget limit exceeded (weekly limit). Contact your org admin. $52.00 of $50.00 used; resets 2026-10-12T00:00:00.000Z.` | Same figures, `scope: "member"`, `limit_source: "openrouter_guardrail_budget"` | As above | same |
| `404` | `Not Found` | Probe-captured 2026-12-14 on `GET /api/v1/models/nonexistent-model-xyz`: `{"error":{"message":"Not Found","code":404}}` | Fix the id, or relax routing filters | dated probe 2026-12-14 |
| `409` | (no verbatim text in the docs) — the state is described in prose: "Batches still in progress return `409`", "A disabled preset returns `409`", "Requesting a different role for an existing mapping returns `409`" | A state conflict on the management surfaces | Read the object's state and act on it | `https://openrouter.ai/docs/api/api-reference/batch/delete-a-batch.md`, `.../presets/restore-a-preset.md`, `.../scim/create-a-scim-group-mapping.md` (fetched 2026-12-14) |
| `410` | (no verbatim text) — "The provider has deleted the generated video after its retention window" | The provider-side retention window closed | "Download videos soon after completion. Submit a new job to regenerate." | `https://openrouter.ai/docs/api_reference/videos.md#errors` (fetched 2026-12-14) |
| `429` | `Rate limit exceeded` | The documented 429 body: `{"error":{"code":429,"message":"Rate limit exceeded","metadata":{"error_type":"rate_limit_exceeded"}}}`. Two origins: OpenRouter's own platform limits, or the upstream provider | "Retry with exponential backoff … Honor the `Retry-After` header when present." If `metadata.provider_code` is set, it is the provider's limit and fallback routing already retried other providers | `https://openrouter.ai/docs/api_reference/limits.md#handling-429-errors` (fetched 2026-12-14) |
| `500` | (generic replacement) | "When a request fails with a `500`, the `message` is replaced with a generic string and `provider_code` and `openrouter_metadata` are omitted, but `error_type` is still present (`server`)" | Retry; rely on `error_type`, not on the text | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md` (fetched 2026-12-14) |
| `502` | `Provider disconnected mid-stream` | The example body for a non-streaming provider error: `choices[0].error.code: 502`, `message: "Provider disconnected mid-stream"`, `metadata.error_type: "provider_unavailable"` | Supply `models` fallbacks or relax routing so another provider can serve | same; also `https://openrouter.ai/docs/api_reference/streaming.md` |
| `502` | `Provider disconnected unexpectedly` | The same failure expressed in the Responses skin: `response.error.code: "server_error"`, `response.error_type: "provider_unavailable"`, ended by a `response.failed` event | Read `error_type`, not the native code | `https://openrouter.ai/docs/api_reference/streaming.md#responses-api` (fetched 2026-12-14) |
| `503` | `Provider is temporarily overloaded` | The example Anthropic-skin mid-stream SSE error: `{"type":"error","error":{"type":"overloaded_error","message":"Provider is temporarily overloaded","error_type":"provider_overloaded"}}` | Retry after a short delay | `https://openrouter.ai/docs/api_reference/errors-and-debugging.md#anthropic-messages-apiv1messages` (fetched 2026-12-14) |
| `504` | (no verbatim text) — `error_type: timeout`, "The provider did not respond within the allowed time" | The provider missed its deadline | Retry after a short delay | same |
| job failure (poll response / webhook) | `Generated video rejected by content moderation.` | "A video that the provider's output moderation blocked fails with `status: "failed"`" and the poll response and webhook carry an `error` string | "Change the prompt or inputs before you retry; resubmitting the same request usually fails the same way." | `https://openrouter.ai/docs/api_reference/videos.md#failed-jobs` (fetched 2026-12-14) |

## Verbatim SSE message bodies

### Mid-stream error, Chat Completions

```text
data: {"id":"gen-abc123","object":"chat.completion.chunk","created":1234567890,"model":"openai/gpt-4o","provider":"OpenAI","error":{"code":429,"message":"Rate limit exceeded","metadata":{"error_type":"rate_limit_exceeded"}},"choices":[{"index":0,"delta":{"content":""},"finish_reason":"error"}]}
```

and the streaming guide's shorter variant with `provider":"openai"` and no
`metadata`. Both end the stream; the `200` line was already sent. Evidence:
`https://openrouter.ai/docs/api_reference/errors-and-debugging.md#mid-stream-errors`
and `https://openrouter.ai/docs/api_reference/limits.md#mid-stream-rate-limits`
(fetched 2026-12-14).

### Non-streaming provider error, Chat Completions

```json
{
  "error": {
    "code": 429,
    "message": "Rate limit exceeded",
    "metadata": { "error_type": "rate_limit_exceeded", "provider_code": "rate_limited" }
  }
}
```

`metadata.provider_code` is the upstream's own code: "For non-500 errors, the
upstream provider's own error code is surfaced in `error.metadata.provider_code`
when available." Evidence: same page, same fetch.

### Responses API, terminal event and plain error event

```json
{ "type": "response.failed", "response": { "id": "resp_abc123", "status": "failed",
  "error": { "code": "server_error", "message": "Invalid credentials" },
  "error_type": "authentication" } }
```

```json
{ "type": "error", "code": "invalid_api_key", "message": "Invalid API key provided",
  "param": null, "sequence_number": 3 }
```

"OpenRouter ends a failed stream with a `response.failed` event. The stream
schema also defines a plain `error` event (upstream OpenAI behavior), so handling
both is safe." Evidence: same page, same fetch.

### Anthropic Messages, non-streaming and mid-stream

```json
{ "type": "error", "error": { "type": "authentication_error", "message": "Invalid credentials", "error_type": "authentication" }, "request_id": null }
```

```json
{ "type": "error", "error": { "type": "overloaded_error", "message": "Provider is temporarily overloaded", "error_type": "provider_overloaded" } }
```

"Non-streaming error envelope (pre-Router errors such as authentication failures
carry a `null` `request_id`; post-Router errors carry the `gen-` generation ID)."
Evidence: same page, same fetch.

### Moderation error metadata shape

```typescript
type ModerationErrorMetadata = {
  reasons: string[];            // Why your input was flagged
  flagged_input: string;        // limited to 100 characters, truncated in the middle with ...
  provider_name: string;        // The name of the provider that requested moderation
  model_slug: string;
};
```

"If your input was flagged, the `error.metadata` will contain information about
the issue." Evidence: same page, same fetch.

## Probe-captured bodies (2026-12-14, this workspace, no API key)

| Probe | Status and body |
| - | - |
| `GET /api/v1/key`, no credentials | `401` — `{"error":{"message":"No cookie auth credentials found","code":401}}` |
| `POST /api/v1/chat/completions`, no `Authorization` | `401` — `{"error":{"message":"No cookie auth credentials found","code":401}}` |
| `POST /api/v1/chat/completions`, `Bearer sk-or-v1-` + 64 hex | `401` — `{"error":{"message":"User not found.","code":401}}` |
| `GET /api/v1/models/nonexistent-model-xyz` | `404` — `{"error":{"message":"Not Found","code":404}}` |
| `GET /api/v1/models?output_modalities=nonsense` | `400` — `{"success":false,"error":{"name":"ZodError","message":"[\n  {\n    \"code\": \"custom\",\n    \"message\": \"Invalid output_modalities value: \\\"nonsense\\\". Valid values are: text, image, embeddings, audio, video, rerank, decisions, speech, transcription, all\",\n    \"path\": [\n      \"output_modalities\"\n    ]\n  }\n]"}}` |

Every probe above also returned `x-openrouter-error-origin: client` on the 401s.
`access-control-expose-headers` on the 401 listed: `WWW-Authenticate`,
`PAYMENT-REQUIRED`, `Payment-Receipt`, `PAYMENT-RESPONSE`, `Location`,
`X-Generation-Id`, `X-Audio-Media-Type`, `x-openrouter-error-origin`,
`x-openrouter-error-tool`, `X-Provider-Name`, `request-id`,
`x-openrouter-subscription-passthrough`, `anthropic-ratelimit-unified-status`,
`Retry-After`, `cf-ray` — so those are the header names a browser client can
read, including on an error.

## Not established

- **A live capture of any limited-path message.** Every 429, 402 and budget-403
  body above is the documentation's own example or shape, not a capture from this
  workspace, because each needs a key that has exhausted the corresponding
  limit. Checked: the limits and errors pages, both of which print shapes rather
  than captures.
- **The verbatim text of a `403` permission denial** (a valid key lacking a
  permission, as opposed to a guardrail or budget block). The flat list says
  "insufficient permissions, guardrail block, or moderation flag" but quotes no
  message for the permission case. Checked: `errors-and-debugging.md` and
  `authentication.md`.
- **The verbatim text of the video `403` HIPAA and moderation blocks**, beyond
  the cause columns: "The message lists the flagged categories and says no
  credits were charged" and "Your workspace is HIPAA-enabled" is described, not
  quoted. Checked: `https://openrouter.ai/docs/api_reference/videos.md#errors`.
- **Any in-stream error event text from the Anthropic Messages skin for a
  non-overloaded type.** Only the `overloaded_error` example is printed.
  Checked: the Anthropic Messages section of `errors-and-debugging.md`.
- **Whether the `X-Generation-Id` header appears on error responses.** It is
  exposed by CORS on the 401 probe and documented for successful responses
  ("returned in the `X-Generation-Id` response header for all endpoints"), but
  its presence on a failed one is not stated. Checked: `streaming.md` and the
  probe headers above.
- **Any non-English or localized message.** Nothing in the docs mentions
  locale-dependent error text. Checked: the errors and authentication pages.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.