# SARVAM — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: `429` with `rate_limit_exceeded_error` or
`model_rate_limit_exceeded_error` or `audio_duration_busy_error`, plus `500`,
`502`, `503`. PERMANENT until the caller acts: `400`, `402`, `403`, `404`, `409`,
`413`, `422`, and `429` with `seat_budget_exhausted_error`.

**Auth failures use HTTP `403`, not `401`.** Sarvam says so explicitly and twice:
"Treat `403` with `invalid_api_key_error` as an authentication problem… The
exception is Document AI (`/doc-ai/v1/*`), which returns `401 UNAUTHORIZED`."
A caller written against the usual 401 convention will misread an auth rejection
as a permission problem and retry forever.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. | Info | Nothing. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (fetched 2026-12-14) |
| `400` | `invalid_request_error` — "Bad parameters, payload, or file". Speech-to-Text returns `400` for validation errors "not `422`", and STT job endpoints return `400` with `invalid_request_error` for an unknown job ID instead of `404`. | Error (PERMANENT REJECTION) | "Fix request; do not retry blindly." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (error-code table, HTTP status quick reference, Common pitfalls) |
| `402` | `insufficient_quota_error` — "Credit balance is empty". "A `402` means the organisation's credit balance is empty, not that you are being rate limited. The balance is shared by every workspace, API key and product." | Error (PERMANENT REJECTION, account-scope) | Add credits in Billing, then retry once. "Do not put `402` in your exponential-backoff retry set. It will not clear on its own, and retrying only burns your own request budget." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Out of credits) |
| `403` | `invalid_api_key_error` — "Missing, malformed, or unknown API key" (also `TIER_LIMIT_REACHED` for a saved-voice limit of 50 on Starter). | Error (PERMANENT REJECTION, account-scope — this is Sarvam's auth signal) | Check the `api-subscription-key` header; for `TIER_LIMIT_REACHED`, delete a saved voice to free a slot. Do not retry. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Warning callout, quick reference) |
| `404` | `not_found_error` — "Resource does not exist" (with the STT job-ID exception above). | Error (PERMANENT REJECTION, model-scope) | Check the resource id. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `405` | Wrong HTTP method — documented as a concrete pitfall: document/STT download requires `POST` with `job_id` + `files`, not `GET`. | Error (PERMANENT REJECTION) | Use the documented method and body shape. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Common pitfalls) |
| `409` | Conflict — "on doc translation export: Translation not yet `Completed` for that language." | Error (a state precondition, PERMANENT until the state changes) | "Check each language's `state` in `translations[]` from `live-status`; export only languages where `state` is `Completed`." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `413` | `invalid_request_error` — payload too large. | Error (PERMANENT REJECTION) | Reduce the payload. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `422` | `unprocessable_entity_error` — "Schema valid but business rule failed"; also plain `invalid_request_error` on endpoints that reject an unknown field name. | Error (PERMANENT REJECTION) | "Compare with OpenAPI / guides." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `429` | Four different codes behind one status: `rate_limit_exceeded_error` ("Your account has hit its requests-per-minute limit"), `model_rate_limit_exceeded_error` ("The model or its upstream provider is saturated, which is not your quota"), `seat_budget_exhausted_error` ("A seat in your organisation has used its spend budget for the period"), `audio_duration_busy_error` ("The gateway's audio-duration readers are busy"). | Error (mixed: the first and third and fourth are different kinds of "not now") | "Back off and retry" for the rate and capacity codes, and "honour `Retry-After` when it is present"; **top up for `seat_budget_exhausted_error`** — "retrying will not clear it". "Only the first is your own quota." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Rate limits and capacity) |
| `500` | `internal_server_error` — "Server-side failure, retry with backoff". | Error (TRANSIENT OVERLOAD) | Retry with backoff. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `502` | `model_call_failed` — "Model backend unreachable, retry". | Error (TRANSIENT OVERLOAD) | Retry. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `503` | `model_overloaded` — "Model overloaded, retry with backoff". Also documented for a `glm5.3` Chat V2 case with more than four `stop` sequences, where "SDKs may **auto-retry** `503` for this case". | Error (TRANSIENT OVERLOAD — except the glm5.3 stop-sequence case, which is a caller limit) | Retry with backoff; for the glm5.3 case, "Send at most four stops". | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| WebSocket close codes | `1003` `invalid_subscription_key` (missing/invalid key), `1008` `inactivity_timeout` ("No audio received for 60 seconds"), `1011` server error, `4000` `invalid_request`/`invalid_model` (missing or invalid connection parameter). | Error / Info | A `chunk_too_large` error is explicitly **not fatal** — "the session stays open, so send smaller audio chunks." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Speech-to-Text WebSocket errors) |
| `401` (Document AI only) | `401 UNAUTHORIZED` for a missing or invalid key on `/doc-ai/v1/*`. | Error (PERMANENT REJECTION, account-scope) | Fix the key on that path only. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Warning callout) |

## Not established

- **The `500` status on non-model paths** — the table names `internal_server_error` at 500 but no other 5xx variants. Checked: the whole `errors-troubleshooting.md` page.
- **Whether a `429`/`503` always carries `Retry-After`.** The docs say "honour `Retry-After` when it is present" for model capacity only, implying it is not always there. Checked: the same page.
- **Any dated authenticated probe capture.** The folder README records an unauthenticated route probe answered 200.
- **The full per-endpoint code list** — the docs note that endpoints add product-specific codes (for example Document AI page limits: 20 for Parse and Classify, 500 for Extract and Split) that live in each API guide's Errors section, which was not fetched.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.