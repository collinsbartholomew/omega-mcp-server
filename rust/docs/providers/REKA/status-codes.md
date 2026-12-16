# REKA — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: `429` ("Rate or capacity limit") and `5xx`. PERMANENT until
the caller acts: `400`, `401`, `404`.

Reka documents two different error envelopes: the OpenAI-compatible one for
`/v1/chat/completions` and `/v1/models`, and a separate shape for the Vision API.
The code vocabulary differs between them.

## Codes — OpenAI-compatible surface (`/v1/chat/completions`, `/v1/models`)

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. Every response carries an `X-Request-ID` header. | Info | Nothing. | `https://docs.reka.ai/errors.md` (fetched 2026-12-14) |
| `400` | "The request body is invalid". | Error (PERMANENT REJECTION) | "Fix the request and retry." | `https://docs.reka.ai/errors.md` (Status codes table) |
| `401` | "Missing or revoked API key". | Error (PERMANENT REJECTION, account-scope) | "Check the `Authorization` header." | `https://docs.reka.ai/errors.md` |
| `404` | "Unknown model ID" — and Reka is explicit about the naming rule: "IDs have no namespace prefix, so `reka/glm5.3` is a `404`". | Error (PERMANENT REJECTION, model-scope) | "Use an ID from `GET /v1/models`" — with no `reka/` prefix. | `https://docs.reka.ai/errors.md` |
| `429` | "Rate or capacity limit". | Error (TRANSIENT OVERLOAD) | "Retry with backoff." | `https://docs.reka.ai/errors.md` |
| `5xx` | "Server error". | Error (TRANSIENT OVERLOAD) | "Retry with backoff. If it persists, contact contact@reka.ai with the request ID." | `https://docs.reka.ai/errors.md` |

## Codes — Vision API

| Status | Error type (verbatim) | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `400` | `validation_error` | The request is invalid. | Error (PERMANENT REJECTION) | "Fix your request and retry." | `https://docs.reka.ai/vision/errors.md` (fetched 2026-12-14) |
| `401` | `authentication_error` | "Check that you're using a valid Reka API key." | Error (PERMANENT REJECTION, account-scope) | Fix the key. | `https://docs.reka.ai/vision/errors.md` |
| `404` | `not_found_error` | "Resource not found" (e.g. `Video not found` with `param: "video_id"`). | Error (PERMANENT REJECTION, model-scope) | Check the resource id. | `https://docs.reka.ai/vision/errors.md` |
| `429` | `rate_limit_error` | "Wait until your rate limit is restored and retry, or upgrade your API tier for higher limits." | Error (TRANSIENT OVERLOAD) | Wait for the window, or move up a tier. | `https://docs.reka.ai/vision/errors.md` |
| `500` | `server_error` | Server error. | Error (TRANSIENT OVERLOAD) | "Retry with backoff. If this persists, contact Reka at contact@reka.ai." | `https://docs.reka.ai/vision/errors.md` |

## Not established

- **`403`, `402`, `405`, `408`, `409`, `413`, `422`, `425`** and any non-standard 5xx. The published status lists are 400/401/404/429/5xx (chat) and 400/401/404/429/500 (vision). Checked: `https://docs.reka.ai/errors.md` and `https://docs.reka.ai/vision/errors.md`, plus the Reka documentation index `https://docs.reka.ai/llms.txt`.
- **Whether a `429` carries `Retry-After` or any rate-limit header.** Neither page names one. Checked: both pages.
- **The numeric rate limits or tier table.** The vision page mentions "upgrade your API tier" but no tier document appears in the index. Checked: `https://docs.reka.ai/llms.txt`.
- **Any dated authenticated probe capture.** The folder README records an unauthenticated route probe.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.