# COARENA — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Current live state (probe 2026-12-14): the entire domain is in maintenance.**
Every route — `/`, `/docs`, `/v1/models`, `/api/v1`, `/api/v1/models`,
`/api/v1/chat/completions`, `/api/v1/responses`, `/status`, and unknown paths
alike — answers `503` with body `{"error":"maintenance_mode","message":"CoArena
is in maintenance mode. Please try again later."}`, header `Retry-After: 300`
and header `X-CoArena-Maintenance: active`, served by CloudFront. There is no
reachable non-maintenance route, so the codes below are the platform's
**documented** pre-maintenance catalogue, recovered from the dated Wayback
captures cited per row, plus the live maintenance status itself.

TRANSIENT OVERLOAD (retry after the stated wait): `503` family — the current
`maintenance_mode` (wait the `Retry-After: 300`), and the documented
`model_api_disabled`, `model_unavailable`, `upstream_capacity`,
`server_draining`, `quota_unavailable`, `server_busy` (`503 server_error` /
`overloaded_error`), `upstream_error` (`502`), `upstream_timeout` (`504`),
`request_timeout` (`408`), `rate_limit_exceeded` / `concurrency_limit_exceeded`
(`429 rate_limit_error` with `retry-after`), `insufficient_quota` (`429
insufficient_quota` on OpenAI routes — the daily free-usage limit, which adds
`x-should-retry: false`).

PERMANENT REJECTION (correct credentials, scope, terms or request first):
`401` family (`invalid_api_key`, `api_key_revoked`, `api_key_expired`,
`api_keys_disabled`, `conflicting_credentials`, `sign_in_required`), `403`
family (`insufficient_scope`, `model_api_terms_required`, `account_blocked`,
`account_withdrawn`, `region_not_supported`, `billing_suspended`,
`session_required`, `api_labels_not_enabled`, `vault_requires_session`,
`withdrawn`), `402` (`payment_required`, `insufficient_balance`), `400` family
(`invalid_json`, `invalid_request`, `unsupported_parameter`,
`unsupported_value`, `context_length_exceeded`, `assistant_prefill_unsupported`,
`unsupported_content`, `content_filtered`, `limit_at_max`, `model_api_off`,
`model_off`, `provider_restricted`, `model_region_restricted`), `404` family
(`model_not_found`, `previous_response_not_found`, `request_not_found`,
`not_found`), `409` (`limit_request_pending`, `consent_version_stale`,
`idempotency_in_progress`), `413` (`request_too_large`), `422`
(`idempotency_key_reused`), `501` (`not_implemented`).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `503` `maintenance_mode` | **Live 2026-12-14**: every route on the domain answers `{"error":"maintenance_mode","message":"CoArena is in maintenance mode. Please try again later."}` with `Retry-After: 300` and `X-CoArena-Maintenance: active`. The whole site, docs included, is down for maintenance — no route escapes. | Error (TRANSIENT OVERLOAD — platform-wide) | Do not enable this family in routing while a probe says maintenance. Re-probe no faster than the 300-second `Retry-After` hint — probing sooner is wasted traffic against a CloudFront edge answer that cannot tell you anything new. Treat the window end as unknown until a probe answers non-503. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/coarena.txt` (9 routes, all 503 maintenance mode) |
| `401` `invalid_api_key` | That API key is not valid. | Error (PERMANENT REJECTION) | Replace the key; keys are minted on the account page and shown once. | `https://web.archive.org/web/20261121125147/https://coarena.ai/developers` (captured 2026-11-21; Error codes table) |
| `401` `api_key_revoked` | That API key has been revoked. "Create a new one from your account page." | Error (PERMANENT REJECTION) | Create a new key; revocation is global "within 10 seconds". | Same archived developers page (Error codes; Keys section) |
| `401` `api_key_expired` | That API key has expired — every key has a lifetime of 30, 90 or 365 days chosen at minting (90 preselected). | Error (PERMANENT REJECTION) | Mint a new key with a longer lifetime. | Same archived developers page |
| `401` `api_keys_disabled` | "API keys are not enabled on this deployment." | Error (PERMANENT REJECTION, deployment-scope) | Nothing the caller can fix; the deployment disabled personal keys. | Same archived developers page |
| `401` `conflicting_credentials` | A second Coarena key left in `ANTHROPIC_API_KEY` alongside the one in use (Claude Code case): "a second Coarena key there is a 401 `conflicting_credentials`". | Error (PERMANENT REJECTION, client-config) | `unset ANTHROPIC_API_KEY` or hold one key per env var. | Same archived developers page (Claude Code block) |
| `401` `sign_in_required` | No account is behind the request — a signed-out write on a browser route. `error` reads "sign in to participate". | Error (PERMANENT REJECTION, route-scope) | Use a signed-in browser for that route; it is not a Model API route. | Same archived developers page (Errors preamble) |
| `403` `insufficient_scope` | "The key lacks the scope; `required` names it." Model API calls need `inference:write`; history reads need `inference:read`. | Error (PERMANENT REJECTION, key-scope) | Mint a key with the required scope. | Same archived developers page (Errors; Scopes) |
| `403` `model_api_terms_required` | Terms not accepted: "Accepted once per account … Until then a call answers 403 `model_api_terms_required`." No key can accept the terms — it is a signed-in browser act. | Error (PERMANENT REJECTION until accepted) | Accept the Model API terms on the account page, then retry. | Same archived developers page (Terms; Error codes) |
| `403` `account_blocked` / `account_withdrawn` / `withdrawn` | The account is blocked, or has withdrawn its contributions ("so it cannot make a new key"). | Error (PERMANENT REJECTION, account-scope) | Account action required; no retry helps. | Same archived developers page (Error codes table, Model API section) |
| `403` `limit_request_no_calls` | A limit increase was requested before the first call. | Error (PERMANENT REJECTION, sequencing) | Make the first call, then ask (`POST /api/v1/limits/requests` is documented as available "after your first one"). | `https://web.archive.org/web/20261209195737/https://coarena.ai/docs` (captured 2026-12-09; Asking for more) · archived developers page (Error codes) |
| `403` `session_required` | "Only a signed-in browser may do this" — key management, accepting terms, withdrawing the account, writing the vault. | Error (PERMANENT REJECTION, route-scope) | Use the browser for account acts; keys cannot. | Same archived developers page (Errors) |
| `403` `api_labels_not_enabled` / `vault_requires_session` | Voting/labelling through the API is not enabled for this account; the act would use saved sign-ins or memory. | Error (PERMANENT REJECTION, account-scope) | Account change required; not on the inference path. | Same archived developers page (Errors; Scopes) |
| `403` `region_not_supported` | The caller's region is not served. | Error (PERMANENT REJECTION, geo) | No caller-side fix. | Same archived developers page (Error codes table, Model API section) |
| `403` `billing_suspended` | Billing on the account is suspended. | Error (PERMANENT REJECTION until billing restored) | Restore billing in the dashboard. | Same archived developers page (Error codes table, Model API section) |
| `402` `payment_required` / `insufficient_balance` | A paid model was called without credits: `insufficient_quota` type on OpenAI routes, `permission_error` on Anthropic's. | Error (PERMANENT REJECTION until topped up) | Buy credits or use the free models. | Same archived developers page (Error codes table, Model API section) |
| `400` `invalid_json` | "The body is not JSON." `error` reads "invalid JSON body". | Error (PERMANENT REJECTION) | Fix the body. | Same archived developers page (Errors) |
| `400` `invalid_request` | The request is malformed. | Error (PERMANENT REJECTION) | Fix per the message. | Same archived developers page (Error codes table, Model API section) |
| `400` `unsupported_parameter` / `unsupported_value` | A parameter the route does not take, or a value outside its accepted set. | Error (PERMANENT REJECTION) | Remove the parameter or clamp the value; `x-coarena-dropped-params` names what a routed call left out. | Same archived developers page (Error codes; Routing) |
| `400` `context_length_exceeded` | "A request's input is capped at 1,000,000 tokens on the models pinned above, counted roughly: past the cap every call is a 400 until the session is shorter." | Error (PERMANENT REJECTION until the session shrinks) | Compact or shorten the session; `/compact` works any time before the cap. | Same archived developers page (Claude Code block) |
| `400` `assistant_prefill_unsupported` | An assistant prefill was sent to a model that does not take one. | Error (PERMANENT REJECTION) | Drop the prefill. | Same archived developers page (Error codes table, Model API section) |
| `400` `unsupported_content` / `content_filtered` | The request or its content was refused by the model or the safety layer. | Error (PERMANENT REJECTION of this content) | Change the content; not an overload condition. | Same archived developers page (Error codes table, Model API section) |
| `400` `limit_at_max` | A limit increase asked beyond the documented maximum (`usd_per_day` up to $100,000; `requests_per_minute` up to 600; `requests_per_day` up to 100,000). | Error (PERMANENT REJECTION) | Ask within the caps, or contact Coarena. | Same archived developers page (Limits; Error codes) |
| `400` `model_api_off` / `model_off` / `model_api_disabled` | The Model API, or the named model, is switched off deployment-side. | Error (`model_api_off`/`model_off` PERMANENT while off; `model_api_disabled` is the `503 server_error` form) | Wait for re-enable or pick another model — both are platform-side states, not caller-fixable. | Same archived developers page (Error codes table, Model API section) |
| `400` `provider_restricted` | The provider of the requested model "is switched off for your account" — a routed call then answers with `x-coarena-substitution-reason: provider_restricted`. | Error (PERMANENT REJECTION, account-scope) | Request a different model, or have the provider restriction lifted. | Same archived developers page (Error codes; Routing headers) |
| `400` `model_region_restricted` | The model is not offered in the caller's region. | Error (PERMANENT REJECTION, geo) | Pick a region-available model. | Same archived developers page (Error codes table, Model API section) |
| `404` `model_not_found` | Unknown model id. | Error (PERMANENT REJECTION) | Use an id from `GET /api/v1/models` (the list needs no key). | Same archived developers page (Error codes table, Model API section) |
| `404` `previous_response_not_found` | A Responses-API call referenced a previous response id that does not exist. | Error (PERMANENT REJECTION) | Fix or drop the `previous_response_id`. | Same archived developers page (Error codes table, Model API section) |
| `404` `request_not_found` / `not_found` | Unknown request id, or a generic not-found. | Error (PERMANENT REJECTION) | Use an id the response carried (any of `chatcmpl-`, `resp_`, `msg_`, `cmpl-`, or the `x-coarena-request-id` header). | Same archived developers page (Error codes; Ids) |
| `408` `request_timeout` | The request timed out. | Error (TRANSIENT OVERLOAD — timeout-shaped) | Retry; "Longest call 10 minutes. A call ends early if the model sends nothing for 10 minutes". | Same archived developers page (Limits; Error codes) |
| `409` `limit_request_pending` | A limit-increase ask is already open — "One open ask at a time". | Error (state conflict — withdraw the open ask first) | `DELETE /api/v1/limits/requests/current`, then re-ask. | Same archived developers page (Limits; Error codes) |
| `409` `consent_version_stale` | The terms changed since the account accepted them; `held` and `required` name the versions. | Error (PERMANENT REJECTION until re-accepted) | Accept the current terms in a signed-in browser, then retry — no key can accept them. | Same archived developers page (Terms changes) |
| `409` `idempotency_in_progress` | The first request with this `Idempotency-Key` is still running. Retry after `Retry-After: 2`. | Warning (in-flight duplicate) | Wait 2 seconds and re-poll. (Documented for `POST /api/battles`.) | Same archived developers page (Idempotency keys) |
| `413` `request_too_large` | The body is over the route's cap. | Error (PERMANENT REJECTION) | Send less. | Same archived developers page (Error codes table, Model API section) |
| `413` `payload_too_large` | Generic form on newer routes: "The body is larger than the route accepts." | Error (PERMANENT REJECTION) | Send less. | Same archived developers page (Errors) |
| `422` `idempotency_key_reused` | The `Idempotency-Key` "was already used with a different body". | Error (PERMANENT REJECTION of the reuse) | Use a fresh key for a different body. | Same archived developers page (Errors; Idempotency keys) |
| `429` `rate_limit_exceeded` | Over a per-minute limit: 30 requests/minute per key, per account, and per account per model; concurrency 2 per account (`concurrency_limit_exceeded` is the dedicated code). | Error (TRANSIENT OVERLOAD) | Wait the `retry-after` seconds; each minute limit "counts the last 60 seconds exactly". Ask for up to 600 rpm via `POST /api/v1/limits/requests`. | Same archived developers page (Limits; What you hit a limit) |
| `429` `concurrency_limit_exceeded` | More than 2 calls at once per account. | Error (TRANSIENT OVERLOAD) | Wait for a slot; the pool must be ≤ 2 concurrent for this family. | Same archived developers page (Error codes table, Model API section) |
| `429` `insufficient_quota` | The daily free-usage allowance is spent: "Today's free usage is used up. It resets at 00:00 UTC, …". The body carries `error.limit_increase.ask` (`POST /api/v1/limits/requests`, e.g. `{"usd_per_day": 5}`), and the response adds `x-should-retry: false`. | Error (TRANSIENT OVERLOAD on the UTC day — not retryable today) | Wait for 00:00 UTC, or ask for a higher daily limit. `x-should-retry: false` is the explicit do-not-retry marker; on Anthropic routes this code maps to `rate_limit_error`, not `insufficient_quota`. | `https://web.archive.org/web/20261209195737/https://coarena.ai/docs` (captured 2026-12-09; The daily-limit 429) · archived developers page (What you hit a limit) |
| `501` `not_implemented` | The route or operation is not implemented on this deployment. | Error (PERMANENT REJECTION — capability gap) | Do not retry; use another route. | Same archived developers page (Error codes table, Model API section) |
| `502` `upstream_error` | The upstream model provider failed. | Error (TRANSIENT OVERLOAD) | Retry. | Same archived developers page (Error codes table, Model API section) |
| `503` `upstream_capacity` | No upstream capacity for the model. | Error (TRANSIENT OVERLOAD) | Retry with backoff or another model. | Same archived developers page (Error codes table, Model API section) |
| `503` `model_unavailable` | The model is unavailable upstream. | Error (TRANSIENT OVERLOAD) | Retry or another model. | Same archived developers page (Error codes table, Model API section) |
| `503` `server_draining` | The server is draining (a deploy or restart). | Error (TRANSIENT OVERLOAD) | Retry; a drained call "can end a call in progress". | Same archived developers page (Error codes table, Model API section) |
| `503` `quota_unavailable` | The quota system is unavailable. | Error (TRANSIENT OVERLOAD) | Retry. | Same archived developers page (Error codes table, Model API section) |
| `503` `server_busy` | The server is busy. | Error (TRANSIENT OVERLOAD) | Retry with backoff. | Same archived developers page (Error codes table, Model API section) |
| `504` `upstream_timeout` | The upstream did not answer in time. | Error (TRANSIENT OVERLOAD — timeout-shaped) | Retry. | Same archived developers page (Error codes table, Model API section) |
| Mid-stream failure after `200` | A non-streamed reply "that runs past 20 seconds gets its 200 then, padded with a newline every 10 seconds until it is done; an error after that point arrives in the body." | Error (delivered inside the body after a 200) | Parse the body's `error`/`code` even on 200; do not treat the 200 as success without checking. | Same archived developers page (Long answers) |

## Not established

- **When the maintenance window ends, and whether the maintenance state itself carries a code.** The live 503 body is `{"error":"maintenance_mode","message":…}` — a single string, no code field, no `limit_increase`, no documented expiry. Checked: 9 live probes on 2026-12-14 (`/tmp/mcp-docs/probes/coarena.txt`).
- **Whether the archived pre-maintenance catalogue still applies verbatim.** The captures are dated 2026-11-21 (developers, API version 2026-11-02/2026-11-04) and 2026-12-09 (docs); the maintenance response does not carry a version marker. Checked: both captures; live probes.
- **Any status for `x-should-retry` beyond the daily-limit 429** — the header is documented only there. Checked: the archived developers page (Limits section).
- **Numeric values for the free daily allowance** (token or dollar amounts) — the docs say "The free models, a daily allowance" and the 429 message quotes the reset time, but no allowance size is published. Checked: archived `/docs` and `/developers`.
- **Model count at maintenance time** — the 2026-11-21 capture lists 24 models, the 2026-12-09 capture says "33 models today", and neither is live-verifiable now. Checked: both captures.