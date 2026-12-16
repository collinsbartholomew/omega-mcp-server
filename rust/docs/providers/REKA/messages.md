# REKA — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Reka prints exactly two verbatim bodies — one per API surface — and nothing else.
A reader must know which surface a call went to before reading the body, because
the field that carries the machine-readable code differs: `code` on the
OpenAI-compatible surface, `type` on the Vision API.

## Messages — OpenAI-compatible surface

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400`, envelope | `{"error": {"message": "body.messages: Field required", "type": "invalid_request_error", "code": "invalid_request", "param": null}}` | The documented OpenAI-compatible envelope. Note the message names the **field path** (`body.messages`) rather than a prose sentence. | Read `error.code` (or `type`); the documented `type` values are `invalid_request_error`, `authentication_error` and `rate_limit_error`. | `https://docs.reka.ai/errors.md` (fetched 2026-12-14) |
| `404` | (no example published) | "Unknown model ID" — "IDs have no namespace prefix, so `reka/glm5.3` is a `404`". | Use an ID from `GET /v1/models`, unprefixed. | `https://docs.reka.ai/errors.md` |
| `429` | (no example published) | "Rate or capacity limit". | "Retry with backoff." | `https://docs.reka.ai/errors.md` |

## Messages — Vision API

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `404`, envelope | `{"error": {"type": "not_found_error", "message": "Video not found", "param": "video_id", "details": [...]}}` | The Vision API's different shape: `type` is the machine-readable category, `param` names the offending parameter, and `details` is an optional array for more information. | Read `error.type`, then `param`; expect an optional `details` array. | `https://docs.reka.ai/vision/errors.md` (fetched 2026-12-14) |
| `400` | `type: "validation_error"` | The request is invalid. | "Fix your request and retry." | `https://docs.reka.ai/vision/errors.md` |
| `401` | `type: "authentication_error"` | "Check that you're using a valid Reka API key." | Fix the key. | `https://docs.reka.ai/vision/errors.md` |
| `429` | `type: "rate_limit_error"` | "Wait until your rate limit is restored and retry, or upgrade your API tier for higher limits." | Wait for the window, or upgrade the tier. | `https://docs.reka.ai/vision/errors.md` |
| `500` | `type: "server_error"` | Server error. | "Retry with backoff. If this persists, contact Reka at contact@reka.ai." | `https://docs.reka.ai/vision/errors.md` |

## Not established

- **Any verbatim message on the chat surface other than `body.messages: Field required`**, and any Vision-API message other than `Video not found`. Checked: `https://docs.reka.ai/errors.md` and `https://docs.reka.ai/vision/errors.md` (both pages in full, 46 and ~35 lines).
- **The full `code`/`type` vocabulary.** Only the three chat `type` values and the five Vision `type` values are published.
- **What `details` contains** — "When present, more detail on the request error."
- **Whether a `429` body carries a limit field or a reset hint.** Checked: both pages.
- **In-stream error events.** Neither page mentions streaming errors.
- **No dated probe capture.** The folder README records only an unauthenticated route probe.