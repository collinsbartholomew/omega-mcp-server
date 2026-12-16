# XAI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

xAI publishes its status table per endpoint (quoted below, fetched 2026-12-14).
TRANSIENT OVERLOAD: `429` (rate limit — "Reduce your request rate or increase
your rate limit on Grok Console", retry with exponential backoff honouring
`Retry-After`), the SDK's `OverloadedError` class mapped to `529`, and SDK-level
transient HTTP failures on read-only requests. PERMANENT REJECTION: `400` (also
covers an incorrect API key — a key fault can arrive as 400, not 401), `401`,
`403`, `404`, `405`, `415`, `422`. `202` is an Info state (deferred work queued).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `202` | Accepted — for `/v1/chat/deferred-completion/{request_id}`: "Your deferred chat completion request is queued for processing, but the response is not yet available." | Info (async state, not an error) | Wait for the request to finish processing; poll the deferred-completion endpoint. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14; "2XX status codes") |
| `400` | Bad Request (all endpoints) — "A `POST` request body specified an invalid argument, or a `GET` request with a dynamic route has an invalid URL param." **Also: "An incorrect API key was supplied."** | Error (PERMANENT REJECTION — note the key fault can land here, not only at 401) | Check the request body/URL; if the key is wrong, fix the credential. Do not retry the same body. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14; "4XX status codes") |
| `401` | Unauthorized (all endpoints) — "No authorization header or an invalid authorization token was provided." | Error (PERMANENT REJECTION) | Supply an `Authorization: Bearer <XAI_API_KEY>` header; get a new key on the Grok Console if needed. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `403` | Forbidden (all endpoints) — "Your API key or team doesn't have permission to perform the action" or "Your API key or team is blocked." | Error (PERMANENT REJECTION, account-scope) | Ask the team admin for permission. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `404` | Not Found (all endpoints) — "A model specified in a `POST` request body was not found" or "The endpoint URL is invalid (misspelled URL)." | Error (PERMANENT REJECTION, model/route-scope) | Check the request body and endpoint URL against the API Reference. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `405` | Method Not Allowed (all endpoints) — "The request method is not allowed. For example, sending a `POST` to an endpoint that only supports `GET`." | Error (PERMANENT REJECTION) | Use the documented method for the endpoint. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `415` | Unsupported Media Type (POST endpoints) — "The `POST` request has an empty body" or "The `Content-Type: application/json` header is missing." | Error (PERMANENT REJECTION) | Add a valid request body and set `Content-Type: application/json`. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `422` | Unprocessable Entity (POST endpoints) — "A field in the `POST` request body has an invalid format." | Error (PERMANENT REJECTION) | Check the request body against the API Reference. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `429` | Too Many Requests (inference endpoints) — "You are sending requests too frequently and have reached the rate limit." | Error (TRANSIENT OVERLOAD — the documented retryable limit) | "Reduce your request rate or increase your rate limit on Grok Console"; the SDK retries with backoff honouring `Retry-After`. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) · `https://docs.grok.com/developers/rate-limits` (fetched 2026-12-14; "Handling rate limit errors") |
| `529` | Overloaded — exists as the SDK error class `OverloadedError` in the TypeScript SDK's exported error list; the HTTP-level causes page does not enumerate a 529. | Error (TRANSIENT OVERLOAD if the server issues it; SDK-class evidence only) | Treat as overload (retry with backoff) when it appears; note the HTTP status table itself doesn't list it — see "Not established". | `https://docs.grok.com/developers/sdk/typescript/configuration` (fetched 2026-12-14; "Errors" — `OverloadedError (529)`) |
| Connection failure / client timeout (no HTTP status) | SDK classes `APIConnectionError`, `TimeoutError`, `AbortError`; timeouts are client-configurable (`timeout` default 3,600,000 ms = 1 hour per attempt; `idleTimeout` default 60,000 ms; both capped at 24 hours). | Error (TRANSIENT OVERLOAD on the connection layer, or a client abort) | Retry connection failures; an `AbortError` is the caller's own cancellation — no server action. | `https://docs.grok.com/developers/sdk/typescript/configuration` (fetched 2026-12-14; "Timeouts, retries, and cancellation"; client-options table) |

## Not established

- **A documented `500`/`502`/`503` on the inference path.** The debugging page's table lists only 400/401/403/404/405/415/422/429 and 202; no 5xx row appears, though the SDK retries "transient HTTP failures" on read-only requests and exports `OverloadedError`. Checked: `https://docs.grok.com/developers/debugging` and `/developers/sdk/typescript/configuration` (both fetched 2026-12-14).
- **Verbatim error bodies.** The page describes causes/solutions per status but prints no JSON sample. Checked: same page.
- **Whether `400`'s "incorrect API key" case carries a distinct code.** Only the cause text is published. Checked: same page.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.