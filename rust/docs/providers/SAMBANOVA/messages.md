# SAMBANOVA — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

SambaNova documents its error envelope as "the OpenAI error format with an
additional `request_id` field for tracing" and prints two verbatim examples
(quoted below, fetched 2026-12-14); the Anthropic-format endpoints use a
different shape, also documented verbatim. Nothing below is invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Envelope shape (any error, OpenAI-format endpoints) | `{"error": {"message": "<human-readable description of the error>", "type": "<error type>", "param": "<parameter that caused the error, or null>", "code": "<error code, or null>"}, "request_id": "<unique identifier for this request>"}` | The documented error object: `message`, `type` (e.g. `invalid_request_error`), `param`, `code`, plus `request_id`. | Parse `error.code` programmatically; save `request_id` for support ("Provide this to SambaNova support when reporting issues"). | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14; "Error response format") |
| `400` (example, verbatim) | `{"error": {"message": "Decimal above maximum value. Expected a value between 0 and 1, but got 100 instead.", "type": "invalid_request_error", "param": "top_p", "code": "decimal_above_max_value"}, "request_id": "2a8b3c4d-1234-5678-abcd-ef0123456789"}` | `top_p` = 100 exceeds the allowed 0–1 range. | Correct the parameter value; `error.param` and `error.code` name it exactly. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14; "Error message example") |
| `400` `unknown_parameter` | `{"error": {"message": "Unknown parameter: 'batch_size'.", "type": "invalid_request_error", "param": "batch_size", "code": "unknown_parameter"}, "request_id": "..."}` | The request body carries a parameter the endpoint does not accept (SambaCloud and SambaStack 3.0.1+; "The parameter is not ignored"). | Remove the named parameter; "If your request contains several, remove the named parameter and retry until the request succeeds." | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14; "Unknown request parameters") |
| `400` (Messages/Count tokens shape) | `{"type": "error", "error": {"type": "invalid_request_error", "message": "Unknown parameter: 'batch_size'."}, "request_id": "..."}` | The Messages and Count tokens endpoints return the **Anthropic error format, "which has no `param` or `code` field"**. | Parse the Anthropic shape on those routes; the OpenAI-shaped fields are absent. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `400` (nested unknown field) | No verbatim string published; "`error.message` names the object that contains the field" (e.g. inside `stream_options`) and the error has no `code` or `param`. | An unknown field inside a nested fixed-field object. | Remove the named field. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `408` `stream_idle_timeout` | "A started stream sent no chunk for too long. On chat completions, the error arrives as the last event of the stream, after HTTP 200." | A mid-stream idle timeout on an already-200 response. | Retry the request — the failure is in-stream, not on the HTTP status. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `429` family | No verbatim bodies published for `insufficient_quota`, `rate_limit_per_minute`, `rate_limit_hourly`, `rate_limit_daily`, `rate_limit_requests`; the documented action for each window code is "Wait the number of seconds in the `Retry-After` header, then retry." | A per-minute/hourly/daily or non-minute-window limit was hit. | Honour `Retry-After`; `insufficient_quota` instead requires a plan upgrade. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |
| `503` `model_overloaded` | No verbatim body published; "The response has no `Retry-After` header." | The model's queue is full. | Retry with backoff or reduce frequency. | `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14) |

## Not established

- **Verbatim bodies for `401`/`410`/`429`/`500`/`503`** — only the codes, descriptions and suggestions are published; the two JSON samples above are the only printed bodies. Checked: `https://docs.sambanova.ai/docs/en/api-reference/using-the-api/api-error-codes` (fetched 2026-12-14).
- **A verbatim `model_deprecated`/`model_not_available` string.** Not printed. Checked: same page.
- **Authentication-failure message text** beyond the code name `invalid_authentication`. Checked: same page.