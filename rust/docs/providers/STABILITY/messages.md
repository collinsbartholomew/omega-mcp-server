# STABILITY — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Stability AI publishes **one error envelope with three fields, and a machine-readable
`name` in it** — "Errors return a JSON body with a machine-readable `name` and a
list of human-readable `errors`". The shape is declared in the endpoint's OpenAPI
as a required `{id, name, errors}` object, so all three fields are guaranteed
present on every failure, and the docs supply verbatim examples for three of the
`name` values.

The practical consequence for a bridge: branch on `name` (which distinguishes
two failures that share a status) and relay `errors[]` verbatim (which names the
offending field), and quote `id` to support — "Include the error `id` when you
contact support. It helps us find the failed request."

Two non-error bodies matter as much as the errors: the async submit answer
(`{"id": …}`) and the in-progress poll answer (`{"id": …, "status":
"in-progress"}`), because a caller that only parses JSON with an `audio` field
will treat a `202` as a failure.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Envelope shape (any error) | `{"id": "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4", "name": "bad_request", "errors": ["prompt: is required"]}` | The documented error object. `id` — "A unique identifier associated with this error. Please include this in any support tickets you file". `name` — "Short-hand name for an error, useful for discriminating between errors with the same status code." `errors` — "One or more error messages indicating what went wrong." All three are `required`. | Branch on `name`; relay `errors` verbatim; quote `id` to support. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") · `/api-reference/audio-results/fetch-audio-result.md` (`components.schemas.Error`, all fields `required`) |
| `400` | `{"id": "a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4", "name": "bad_request", "errors": ["prompt: is required"]}` — the OpenAPI also gives the generic example `errors: ["some-field: is required"]` | "One or more parameters are invalid. Check `errors` for details." | Read the field name out of `errors[]` (the format is `<field>: <reason>`) and fix the request. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") · `/api-reference/audio-results/fetch-audio-result.md` (`BadRequest` response, `Error` schema example `'some-field: is required'`) |
| `401` | No verbatim body published. The documented meaning is "The API key is missing or invalid." The dated unauthenticated probe of `GET https://api.stability.ai/v1/engines/list` returned the bare status `401 Unauthorized`. | Missing or invalid credential. | Set `Authorization: Bearer <key>`. The FAQ adds diagnostic steps: check the account has credits, "Copy and paste the key rather than retyping it, since some characters look alike (O and 0)", and "Try creating a new key." | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14) · `/faq.md` ("Why isn't my API key working?") · dated probe 2026-12-14: `https://api.stability.ai/v1/engines/list` |
| `402` | No verbatim body published; "Your account doesn't have enough credits." | The prepaid credit balance is exhausted. | Top up. This is the *quota* answer on this platform, and it is a distinct status from `429` — one of the few providers that separates them. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") · `/faq.md` |
| `403` | No verbatim body published; "The request was flagged by content moderation." | A moderation verdict on the request. | Do not resend the same content. This is not the rate-limit path. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14) |
| `404` | `{"id": "2bca35116bc5431d6dc4b4ea2ef3da2f", "name": "generation_not_found", "errors": ["id: the generation either does not exist or has expired."]}` — the OpenAPI's `GenerationNotFound` example, quoted verbatim | The result id is unknown or the result has expired. "Results are stored for 24 hours." | Re-run the generation. Do not poll a `404` id. | `https://docs.stability.ai/api-reference/audio-results/fetch-audio-result.md` (fetched 2026-12-14; `GenerationNotFound`, `id: the generation either does not exist or has expired.`) |
| `410` | No verbatim body published; "The endpoint has been retired and no longer accepts requests." | The route itself has been withdrawn. | Move to the `/v2beta` path. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") |
| `413` | No verbatim body published; "The request body is too large." | The multipart body exceeded the limit. | Reduce the audio file. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14) |
| `422` | No verbatim body published; "The request was well-formed but couldn't be processed, for example because an input audio file or language isn't supported." | A semantic rejection of the input, not a syntax error. | Change the input file or language. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14) |
| `429` | No verbatim body published; "You exceeded the rate limit." | Over 150 requests in a 10-second window; a 60-second block follows. | Wait out the 60 seconds, then throttle. There is no documented `Retry-After` header, so the body presumably carries the standard `{id, name, errors}` envelope — but no example is published, so parse for it rather than assuming it. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors", "Rate limits") · `/faq.md` |
| `500` | `{"id": "2a1b2d4eafe2bc6ab4cd4d5c6133f513", "name": "internal_error", "errors": ["An unexpected server error has occurred, please try again later."]}` — the OpenAPI's `InternalError` example, quoted verbatim | An internal failure. | "Retry the request, and contact support if it keeps failing." Include the `id`. | `https://docs.stability.ai/api-reference/audio-results/fetch-audio-result.md` (fetched 2026-12-14; `InternalError` example) · `/api-reference/index.md` ("Errors") |
| `202` (non-error polling body) | `{"id": "a6dc6c6e20acda010fe14d71f180658f2896ed9b4ec25aa99a6ff06c796987c4", "status": "in-progress"}` — `status` is an enum with one value, `in-progress` | The async generation has not finished. | Poll again; the answer is not a failure. | `https://docs.stability.ai/api-reference/audio-results/fetch-audio-result.md` (fetched 2026-12-14; `'202'` response, `status` enum) |
| `200` (async submit body) | `{"id": "a6dc6c6e20acda010fe14d71f180658f2896ed9b4ec25aa99a6ff06c796987c4"}` | An async generation started; the id is returned immediately. | Store the id and poll the results route with the same API key. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Async generations") |
| `200` (JSON audio body) | `{"audio": "AAAAIGZ0eXBpc29tAAACAGlzb21pc28yYXZjMW1...", "seed": 343940597, "finish_reason": "SUCCESS"}` — `seed` "The seed used as random noise for this generation", `finish_reason` enum `SUCCESS` ("It is always `SUCCESS` for this endpoint") | A completed generation in base64. | Record `seed` for reproducibility. | `https://docs.stability.ai/api-reference/audio-results/fetch-audio-result.md` (fetched 2026-12-14; `AudioJSONResponse`) |
| Response headers on raw audio | `x-request-id` ("A unique identifier for this request."), `content-type` (for example `audio/mpeg`, `audio/wav`, or `application/json; type=audio/mpeg`), `finish-reason` (enum `SUCCESS`), `seed`. On JSON responses `finish-reason` and `seed` are **absent as headers** because they are in the body. | The success-side counterpart of the error `id`: `x-request-id` is the handle for a completed request. | Quote `x-request-id` to support; expect the seed and finish reason as headers only when `Accept: audio/*`. | `https://docs.stability.ai/api-reference/audio-results/fetch-audio-result.md` (fetched 2026-12-14; `headers` component, the two "This header is absent on JSON encoded responses" notes) |

## Not established

- **Any verbatim body for `401`, `402`, `403`, `410`, `413`, `422` and `429`.** The docs name the meanings and publish worked bodies only for `bad_request`, `generation_not_found` and `internal_error`. Checked: `https://docs.stability.ai/api-reference/index.md`, `/faq.md`, `/api-reference/audio-results/fetch-audio-result.md`, `/getting-started.md`, `/pricing.md` (all fetched 2026-12-14).
- **Whether the `429` body carries the `{id, name, errors}` envelope, and what its `name` is.** The envelope is documented for the error schema generally, but no rate-limit example is published. Checked: `/api-reference/index.md` ("Errors") and the OpenAPI's `Error` schema.
- **A full enumeration of `name` values.** The docs describe `name` as "useful for discriminating between errors with the same status code" and give three examples — `bad_request`, `generation_not_found`, `internal_error`. No list is published. Checked: `/api-reference/index.md` and `/api-reference/audio-results/fetch-audio-result.md`.
- **Any message from a chat, completion or embedding route.** No such route exists. Checked: `https://docs.stability.ai/llms.txt` (the complete page index; no chat/LLM reference) and the dated 2026-12-14 probe of `https://api.stability.ai/v1/engines/list`.
- **The message of the legacy REST v1 surface.** The dated keyless probe reached only a `401`. Checked: `https://api.stability.ai/v1/engines/list` (unauthenticated, 2026-12-14).
- **Any in-band streaming or SSE error event.** Generation returns a file or a base64 JSON object; no streaming protocol is documented. Checked: `/api-reference/index.md` ("Requests", "Responses") and `/faq.md` ("What format does Stable Audio return?").
- **A message for a partially-failed or content-filtered generation.** `finish_reason` is an enum with the single value `SUCCESS` on the audio result route, and `403` is the only moderation signal documented. Checked: `/api-reference/audio-results/fetch-audio-result.md` (`AudioJSONResponse`, `AudioFinishReason`).