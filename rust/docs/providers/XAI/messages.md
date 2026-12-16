# XAI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

xAI documents status codes with cause/solution prose rather than a verbatim
message catalogue; the strings quoted below are the docs' own words (fetched
2026-12-14) plus the SDK's structured-error field names. Nothing is invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `202` | (state, not a message) "Your deferred chat completion request is queued for processing, but the response is not yet available." | A deferred chat completion is queued. | Wait for processing; poll `/v1/chat/deferred-completion/{request_id}`. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `400` | No single published string; documented causes: "A `POST` request body specified an invalid argument, or a `GET` request with a dynamic route has an invalid URL param" and "An incorrect API key was supplied." | Malformed request — or a wrong key, which can surface as 400 on this API. | Check the request body/URL or the credential. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `401` | No verbatim string published; the documented fix names the header form: "Supply an `Authorization: Bearer <XAI_API_KEY>` header." | No or invalid authorization token. | Send the bearer header; mint a new key on the Grok Console if needed. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `403` | No verbatim string published; causes: "Your API key or team doesn't have permission to perform the action" and "Your API key or team is blocked." | Permission or team block. | Ask the team admin. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `404` | No verbatim string published; causes: "A model specified in a `POST` request body was not found" and "The endpoint URL is invalid (misspelled URL)." | Unknown model or wrong URL. | Check both against the API Reference. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| `415` | No verbatim string published; causes: "The `POST` request has an empty body" and "The `Content-Type: application/json` header is missing." | Missing body/header on POST. | Add the body and the JSON content type. | `https://docs.grok.com/developers/debugging` (fetched 2026-12-14) |
| Structured error fields (any status) | "Structured API errors expose `error.type`, `error.code`, and `error.param` when returned by the server." | The machine-readable error surface on the wire. | Parse `error.type`/`error.code`/`error.param`; relay the message text. | `https://docs.grok.com/developers/sdk/typescript/configuration` (fetched 2026-12-14; "Debugging requests") |
| Request-correlation headers | The SpaceXSI request ID is "available at `response.http.requestId` and `error.requestId`"; every request also sends an SDK-generated UUID in the `x-client-request-id` header, "This ID stays constant across retries", exposed at `response.http.clientRequestId`/`error.clientRequestId`. | Correlate a failure with xAI's logs; the client ID is stable across SDK retries and available even if the request never reached the server. | Save both IDs with failures; supply your own correlation ID by setting `x-client-request-id` in request headers. | `https://docs.grok.com/developers/sdk/typescript/configuration` (fetched 2026-12-14; "Debugging requests") |

## Not established

- **A verbatim message catalogue.** The debugging page gives causes/solutions, not literal strings, for any status. Checked: `https://docs.grok.com/developers/debugging` (fetched 2026-12-14).
- **Verbatim bodies for `429`/`403`/`400`-key cases.** Not printed. Checked: same page.
- **A sample JSON error envelope.** Only the structured field names (`error.type`, `error.code`, `error.param`) are documented. Checked: `https://docs.grok.com/developers/sdk/typescript/configuration` (fetched 2026-12-14).