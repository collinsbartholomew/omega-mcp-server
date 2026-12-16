# STABILITY — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Stability AI publishes a **complete status table in two places that agree with each
other**: the API-reference page's "Errors" section and the FAQ's "What happens
when a request fails?". Both are quoted below and were fetched 2026-12-14. The
table is short, closed, and unusually explicit about which class is retryable:
"Anything in the `5xx` range is a server error and is safe to retry."

The single TRANSIENT OVERLOAD code is `429`, and its block length is published:
"You can make up to 150 requests in any 10-second window. If you exceed the
limit, the API returns `429` and blocks your requests for 60 seconds." There is
no documented `Retry-After` header, no rate-limit response headers, and no
`429` body shape — the wait is a sentence in the docs, not a machine-readable
field, so a caller must hard-code 60 seconds.

The single 5xx code documented by name is `500` ("Something went wrong on our
side. Retry the request, and contact support if it keeps failing."). The FAQ
generalises the retry rule to the whole 5xx class, which is the safer reading for
a bench: treat any 5xx as transient.

Everything else in the table is a PERMANENT REJECTION, and this platform has more
of them than most: `400`, `401`, `402`, `403`, `404`, `410`, `413`, `422`. Two of
those are worth extra attention because they are invisible on an OpenAI-compatible
path — `402` (out of credits, not `429`) and `403` (content moderation). A caller
that maps "not a rate limit" to "retry" will hammer a moderation flag.

One code is neither: `202`, the documented "still generating" answer from the
async result poll. It is a normal state, not an error, and must not be retried as
a failure.

Two dated probes were run on 2026-12-14 to check the legacy surface:
`GET https://api.stability.ai/v1/engines/list` without a credential returned
`401 Unauthorized`, confirming the workspace's recorded `probe:401` on that route
and confirming that no chat/LLM surface is reachable there.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | OK — generation complete. With `Accept: audio/*` the body is the raw bytes of the file; with `application/json` it is `{"audio": "<base64>", "seed": …, "finish_reason": "SUCCESS"}`. Raw audio responses also carry the `seed` and `finish-reason` response headers. | Info | Match the `Accept` header to the parser. On JSON responses `finish_reason` and `seed` are in the body, not the headers. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Responses") · `/api-reference/audio-results/fetch-audio-result.md` ("AudioGenerationSuccess", "AudioJSONResponse", `headers` notes) |
| `202` | Accepted — the async generation is still running. Body `{"id": "<generation id>", "status": "in-progress"}`. | Info (a normal polling state, **not** an error and not retriable-as-failure) | Keep polling `GET /v2beta/audio/results/{id}`. The submit already returned the id, so this is the in-flight signal. | `https://docs.stability.ai/api-reference/audio-results/fetch-audio-result.md` (fetched 2026-12-14; `'202'` response, `status` enum `in-progress`) · `/api-reference/index.md` ("Async generations") |
| `400` | Bad Request — "One or more parameters are invalid. Check `errors` for details." / "the request was malformed, and the body explains what to fix." Documented error `name` is `bad_request`. | Error (PERMANENT REJECTION) | Read the `errors` array: "`errors` – One or more error messages indicating what went wrong." The example is `["prompt: is required"]`. Fix the named field; there is no retry that changes the outcome. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") · `/faq.md` ("What happens when a request fails?") · `/api-reference/audio-results/fetch-audio-result.md` (`Error` schema, `example: bad_request`) |
| `401` | Unauthorized — "The API key is missing or invalid." / "Requests with a missing or invalid key return `401`." | Error (PERMANENT REJECTION) | Supply `Authorization: Bearer <STABILITY_API_KEY>`. Confirmed by a dated unauthenticated probe: `GET https://api.stability.ai/v1/engines/list` → `401 Unauthorized`. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Authentication", "Errors") · dated probe 2026-12-14: `https://api.stability.ai/v1/engines/list` (unauthenticated) · `rust/docs/providers/STABILITY/README.md` (recorded `probe:401` on `/v1/engines/list`) |
| `402` | Payment Required — "Your account doesn't have enough credits." / "the account is out of credits." | Error (PERMANENT REJECTION — a quota, explicitly *not* a rate limit) | Buy credits on the Billing dashboard ($1 USD per 100 credits; 1 credit = $0.01). Retrying will not succeed. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") · `/faq.md` · `/pricing.md` ("1 credit equals $0.01", "$1 USD per 100 credits") |
| `403` | Forbidden — "The request was flagged by content moderation." | Error (PERMANENT REJECTION of the content, not a limit) | Do not retry the same content. This is a moderation verdict, not an overload, and it is not the `429` rate-limit path. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") |
| `404` | Not Found — on the result route, the documented error is `generation_not_found` with the message "id: the generation either does not exist or has expired." | Error (PERMANENT REJECTION) | The id is wrong, or the result has expired — "Results are stored for 24 hours." Re-run the generation; do not poll forever. | `https://docs.stability.ai/api-reference/audio-results/fetch-audio-result.md` (fetched 2026-12-14; `GenerationNotFound` example, `Error` schema) · `/api-reference/index.md` ("Async generations": "Results are stored for 24 hours.") |
| `410` | Gone — "The endpoint has been retired and no longer accepts requests." | Error (PERMANENT REJECTION, route-scope) | Move to the `/v2beta` equivalent. The docs name `410` as the retirement signal, so a caller can distinguish "wrong URL" (`404`/`400`) from "URL was withdrawn". | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") |
| `413` | Payload Too Large — "The request body is too large." | Error (PERMANENT REJECTION) | Reduce the upload. Generation endpoints take `multipart/form-data` with audio as file fields, so the body scales with the input audio file. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors", "Requests") |
| `422` | Unprocessable Entity — "The request was well-formed but couldn't be processed, for example because an input audio file or language isn't supported." | Error (PERMANENT REJECTION of this input) | Change the input: a different audio file, or a language the model supports. Retrying the identical request will fail identically. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") |
| `429` | Too Many Requests — "You exceeded the rate limit." "You can make up to 150 requests in any 10-second window. If you exceed the limit, the API returns `429` and blocks your requests for 60 seconds." | Error (TRANSIENT OVERLOAD — bench it) | Wait out the 60-second block, then throttle to under 150 requests per 10 seconds. The FAQ adds "should retry with backoff". No `Retry-After` header is documented, so the 60 seconds is a documented constant, not a machine-readable value. | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Rate limits", "Errors") · `/faq.md` ("What are the rate limits?", "What happens when a request fails?") · `/api-reference/audio-results/fetch-audio-result.md` (embedded OpenAPI description: "rate-limited to 150 requests every 10 seconds… timed out for 60 seconds") |
| `500` | Internal Server Error — "Something went wrong on our side. Retry the request, and contact support if it keeps failing." The documented error `name` is `internal_error` with the message "An unexpected server error has occurred, please try again later." | Error (TRANSIENT OVERLOAD — the documented single 5xx code) | Retry; contact support with the error `id` if it persists. The FAQ generalises to "Anything in the `5xx` range is a server error and is safe to retry." | `https://docs.stability.ai/api-reference/index.md` (fetched 2026-12-14; "Errors") · `/faq.md` · `/api-reference/audio-results/fetch-audio-result.md` (`InternalError` example) |

## Not established

- **Any `Retry-After` or rate-limit response header** (`x-ratelimit-*`, `retry-after`). The only response headers documented are `x-request-id`, `finish-reason`, `seed` and `content-type`. Checked: `https://docs.stability.ai/api-reference/index.md`, `/faq.md`, `/api-reference/audio-results/fetch-audio-result.md` (`headers` component), `/getting-started.md`, `/pricing.md` (all fetched 2026-12-14).
- **A verbatim `429` body.** The table names the status and the 60-second block but publishes no body for it. Checked: the pages above.
- **`502`, `503`, `504`, and any other 5xx by name.** Only `500` is named; the FAQ generalises the retry rule to the whole 5xx class without enumerating codes. Checked: `/api-reference/index.md` ("Errors") and `/faq.md` ("What happens when a request fails?").
- **`408`, `409`, `418`, `423`, `425`, `451`, and any other 4xx** beyond the eight documented. The published table is closed at those codes. Checked: `/api-reference/index.md` ("Errors") and `/faq.md`.
- **Whether the per-10-second limit is per key or per account.** The docs say "the API allows 150 requests every 10 seconds" without naming the scope. Checked: `/api-reference/index.md` ("Rate limits") and `/faq.md` ("What are the rate limits?").
- **A numeric request timeout for synchronous generations.** The FAQ says "Anything long enough to run past the request window returns a job ID immediately" but no window length is published. Checked: `/faq.md` ("How are longer Stable Audio jobs handled?") and `/api-reference/index.md` ("Async generations").
- **Any status code on a chat, completion or embedding route.** No such route exists in the current API — the platform documents audio generation and editing only, and the legacy `/v1/engines/list` route answered `401` on the dated 2026-12-14 probe. Checked: `https://docs.stability.ai/llms.txt` (the full page index contains no chat/LLM reference) and the dated probe of `https://api.stability.ai/v1/engines/list`.
- **The exact status the legacy REST v1 surface returns for a live route.** The dated probe reached only the unauthenticated `401`. With a key, `410` is the documented retirement code, but the workspace note `probe:401 on /v1/engines/list (route exists). no OpenAI-compatible HTTP surface; needs its own adapter` in `rust/docs/providers/STABILITY/README.md` and `rust/configs/providers.100.md` was recorded keyless and is reproduced here only as a keyless result. Checked: `https://api.stability.ai/v1/engines/list` (unauthenticated, 2026-12-14).