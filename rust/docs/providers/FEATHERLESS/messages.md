# FEATHERLESS — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Featherless publishes one verbatim error body and a short code vocabulary. The
reading order the platform itself prescribes: "Start with the HTTP status, then
the error code, then the full message"
(`/home/omega/.cache/omega-probe/docs/feather-faq2`,
`https://featherless.ai/docs/api-reference-error-codes`).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` (documented shape) | `{"error": {"message": "This model is temporarily at capacity. Retry in a few seconds.", "type": "rate_limit_error", "code": "capacity_exhausted", "retry_after": 2}}` | The model is busy; "no request is wrong". | Retry the same model after the retry hint, or choose another model. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes — "429 response shape") |
| `429` (in-band, after a stream started) | The same error object delivered in the stream body, with the retry hint in the body only | "If an error arrives after a stream has started, the status is already 200; the same error object is delivered in-band, with the retry hint in the body only." | Parse the stream for the error object; the HTTP status cannot tell you. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |
| `429` code `capacity_exhausted` | Message as above (capacity) | The model is busy; no request is wrong. | Retry after `Retry-After` when present, or choose another model. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |
| `429` code `concurrency_limit_exceeded` | Unpublished message | "your plan's concurrent units are all in use. All apps on the account share this budget." | Wait for in-flight requests to finish, or upgrade. This is a plan ceiling, not a momentary spike. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |
| `429` code `model_switching_limit_exceeded` | Unpublished message | "your plan allows only so many different models per minute." | Reuse a model already used in the last minute, or retry in up to 60 seconds. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |
| `429` code `request_throttled` | Unpublished message | "the API is shedding load before inference starts." | Retry after `Retry-After`. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |
| `429` on the classifier endpoint | Unpublished message, numeric code instead | The classifier reports a numeric code rather than the string codes; a concurrency 429 on that endpoint carries `retry_after: 1`. | Read the numeric code; honour the one-second hint. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |
| `429` on account email endpoints | `type: rate_limit_exceeded`, no retry hint | Password-reset / verification email throttling — unrelated to inference. | Do not retry; wait for the email path to clear. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |
| `400` (observed example) | `{"error": {"message": "max_tokens=32768 leaves no room for the prompt in the model's context size of 32768 tokens for 'Qwen/Qwen3.8-27B'. Set max_tokens below 32768, leaving room for the prompt.", "type": "invalid_request_error", "param": "max_tokens", "code": "max_tokens_too_large"}}` | The output allowance leaves no room for the prompt. | Set `max_tokens` below the limit, leaving room for all input, or shorten the conversation. Retrying the same invalid request will not resolve it. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes — "Observed output-token limit error (HTTP 400)") |
| `400` (cold model) | Unpublished message naming a cold/loading model | "Cold models must load before they can respond; check the model card for its status." No loading time is guaranteed. | Wait before retrying or choose another suitable model. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |
| `403` | Unpublished; the message concerns either model access/licence or a security (Cloudflare) block | Two very different causes share the status. | If it names model access, complete the licence/Unlock steps on the model page; if it is a security/Cloudflare message, send the full sanitised text to support rather than assuming a licence problem. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |
| `403` with `code: organization_permission_denied` | Unpublished | The key's member role cannot manage billing for the organisation. | Use an Admin key for `/credits/balance`. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (`https://featherless.ai/docs/api-reference-credits`) |
| `400` on the speech endpoint | Codes `cloning_unsupported` (one-shot voice cloning), `invalid_voice` (a voice ID outside the published inventory — matching is exact, so letter case is enough), `unsupported_format` (a container the model cannot deliver) | Per-model parameter rejection with a specific code. | Send a supported voice/format; a rejected parameter fails loudly rather than falling back to a preset. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (`https://featherless.ai/docs/audio-speech-model-kokoro`) |
| `422` on the speech endpoint | "none, from request-schema validation" | `response_format` outside the accepted enum, or `speed` outside 0.25–4.0 — rejected before any audio is produced. | Correct the value; omitting `speed` applies 1.0. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (audio-speech-model-kokoro) |
| Any status (support instructions) | Include "the model, app, full error text, approximate time, and request ID if available. Remove API keys, passwords, and private conversation content." | The platform's own diagnostic minimum. | Keep a request ID from the response for support. | `/home/omega/.cache/omega-probe/docs/feather-faq2` (api-reference-error-codes) |

## Not established

- **The verbatim text of the 401, 403, 500 and 503 bodies.** Only the 429 and the `max_tokens_too_large` 400 are printed in the captured docs. Checked: the whole `feather-faq2` capture (the error-codes page is included in full).
- **Which status and body the credit-balance block returns.** "At zero or below, API calls are blocked until more credits are available" is stated without a status or message. Checked: `https://featherless.ai/docs/request-pricing-and-credits` as captured in `feather-faq2`.
- **Whether the billing block and the licence block use distinct codes.** No billing error code appears in the vocabulary.