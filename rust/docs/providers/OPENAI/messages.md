# OPENAI — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

OpenAI's own tables give an overview string per code (quoted below verbatim from
the error-codes guide, fetched 2026-12-14) and SDK exception classes; the JSON
envelope is the documented `{"error": {...}}` shape with `error.type`,
`error.code` and `error.param` fields used throughout the guide ("inspect
`error.code`", "`error.param` set to `service_tier`"). Every string below is
quoted from the docs; nothing is invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `Invalid `service_tier` argument: The requested service tier is not allowed for this project.` (type `invalid_request_error`, `error.param` = `service_tier`) | The requested or resolved service tier is blocked for the project. | Set an allowed `service_tier`, or update project/org allowed-tier settings. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `401` | `Invalid Authentication` | Credentials invalid — revoked key, key from another org/project, or a key lacking endpoint permissions. | Use the correct key and organization; generate a new key if unsure. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `401` | `Incorrect API key provided` | Typo, extra space, deleted/deactivated key, or a locally cached revoked key. | Clear the cache, verify the key in the header, generate a new one if unsure. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `401` | `You must be a member of an organization to use the API` | The account is not part of an organization (left/removed, org deleted). | Get invited to an organization or request a new one; do not retry the call. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `401` | `IP not authorized` | The request IP does not match the project/organization IP allowlist. | Send from an allowed IP or update the allowlist. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `403` | `Country, region, or territory not supported` | Access from an unsupported geography. | No retry from that network; see the supported-countries page. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `429` | `Credit balance exhausted` (`error.code` `credit_balance_exhausted`) | Organization prepaid credits are depleted. | Add credits; retrying does not restore access. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `429` | `Rate limit reached for requests` | Requests or tokens sent too quickly. | Pace requests; honour `Retry-After` when present, else exponential backoff with jitter. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `429` | `Slow down` (type `rate_limit_error`, code `slow_down`) | Request rate increased faster than the service can safely handle — a ramp error, possible inside RPM/TPM limits. | Follow `Retry-After` when present; reduce rate and ramp gradually. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `429` | `Organization spend limit reached` (`organization_spend_limit_exceeded`) | Org-wide monthly hard spend limit hit. | Increase/remove the limit or wait for the monthly reset. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `429` | `Project spend limit reached` (`project_spend_limit_exceeded`) | This project's monthly hard spend limit hit; other projects may continue. | Fix the project limit; other projects are unaffected. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `429` | `API key spend limit reached` (`api_key_spend_limit_exceeded`) | This key's monthly hard spend limit hit. | Raise the key's limit or wait for the monthly reset. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `429` | `Organization usage limit reached` (`organization_usage_limit_exceeded`) | OpenAI-assigned monthly usage limit reached. | Request a higher approved usage limit or contact support. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `500` | `The server had an error while processing your request` | Issue on OpenAI's servers. | Retry after a brief wait; check status.openai.com if it persists. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| `503` | `Model temporarily overloaded` (type `service_unavailable_error`, code `server_is_overloaded`) | The model lacks capacity right now. | Follow `Retry-After` when present, then retry with increasing delay. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14) |
| WebSocket mode | `previous_response_not_found` | The `previous_response_id` cannot be resolved from available state. | Retry with full input context and `previous_response_id` set to `null`. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14; "WebSocket mode errors") |
| WebSocket mode | `websocket_connection_limit_reached` | The connection hit the 60-minute limit. | Open a new WebSocket connection and continue. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14; "WebSocket mode errors") |
| SDK layer (no HTTP status) | Python `APIConnectionError` / `APITimeoutError` / `AuthenticationError` / `BadRequestError` / `ConflictError` / `InternalServerError` / `NotFoundError` / `PermissionDeniedError` / `RateLimitError` / `UnprocessableEntityError` | SDK-raised classes; the docs map them to the HTTP codes above and tell callers to inspect `error.code` because "Other errors can use the same HTTP statuses". | Catch `RateLimitError` and `InternalServerError` both (429 and 503 respectively) and inspect the code before deciding. | `https://platform.openai.com/docs/guides/error-codes` (fetched 2026-12-14; "Python library error types" table) · `https://platform.openai.com/docs/guides/rate-limits` (fetched 2026-12-14; "Update existing error handlers") |
| Response header on any call | `x-request-id` | Correlates a failure with OpenAI's logs — the docs tell you to include it when contacting support. | Save it with the failure; do not share the API key. | `https://platform.openai.com/docs/guides/rate-limits` (fetched 2026-12-14; "Model availability" step 4) |

## Not established

- **The verbatim `model_not_found` body.** The docs name the `error.code` `model_not_found` and the model-availability steps but print no verbatim body for it. Checked: `https://platform.openai.com/docs/guides/error-codes` and `/docs/guides/rate-limits` (both fetched 2026-12-14); no authenticated probe capture for OPENAI is on disk.
- **The classic `context_length_exceeded` wording** ("This model's maximum context length is … tokens") does not appear anywhere in the current error-codes guide; the older wording is not in the fetched page, so no row is written for it. Checked: the whole fetched error-codes page.