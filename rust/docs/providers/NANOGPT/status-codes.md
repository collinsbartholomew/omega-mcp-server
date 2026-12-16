# NANOGPT — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD (retry with exponential backoff and jitter, honour
`Retry-After`): `408`, `429`, `500`, `503`, connection failures.
PERMANENT REJECTION (correct the request or credentials first): `400`, `401`,
`402`, `403`, `404`, `409`, `413`, `410`.
The published retry rule: "Retry: `408`, `429`, `500`, `503` (use exponential
backoff and respect `Retry-After`). Do not blindly retry: `400`, `401`, `402`,
`403`, `404`, `409`, `413`."

NanoGPT's docs publish a status table, error-type strings, machine-readable error
codes and a verbatim auth-throttle body (`/tmp/pdocs/ng-errorhandling.md`, from
`https://docs.nano-gpt.com/api-reference/miscellaneous/error-handling`), plus the
limits mechanics (`/tmp/pdocs/ng-ratelimits.md`). The dated probe
`/tmp/probe-results.txt` (2026-12-14T05:25Z) confirmed `GET /api/v1/models` → 200
and `POST /api/v1/chat/completions` → `401` `missing_api_key` with an
`X-Request-Id: req_cdd2e8b4-4c7f-4b05-acd8-9c31209f6f1f` response header.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. A stream that fails mid-flight keeps `200` and carries an error frame with `finish_reason: "error"` — "If an error happens mid-stream, treat it as a failed request". | Info / Warning | For streams, classify by the frame payload, not the HTTP status; log the `X-Request-ID` captured before the stream started. | `/tmp/pdocs/ng-errorhandling.md` (Streaming Errors) |
| `400` | Invalid request / validation failed, type `invalid_request_error`. Documented codes: `missing_required_parameter`, `invalid_parameter_value`, `invalid_json`, `invalid_json_schema`, `tool_choice_unsupported`, `image_input_not_supported`, `conflicting_moderation_model`, `inline_moderation_requires_api_key`, `empty_moderation_input`, `unsupported_moderation_input`, `unsupported_input_modality`, `unsupported_batch_input`; content codes `content_policy_violation`, `context_length_exceeded`, `empty_response`. A safety block "is intended to avoid charging for the blocked generation request". | Error (PERMANENT REJECTION) | "Fix the request, then retry" — correct the named `param`/field; do not blind-retry. A `content_policy_violation` needs different content, not a wait. | `/tmp/pdocs/ng-errorhandling.md` (Status Codes; Error Codes; Content Policy and Empty Responses) |
| `401` | Missing/invalid API key, type `authentication_error`. Probe-confirmed body: `{"error":{"message":"Invalid Authentication","type":"invalid_request_error","code":"missing_api_key","status":401}}` with an `X-Request-Id` response header. | Error (PERMANENT REJECTION) | "Do not retry until credentials are fixed." Include the `X-Request-ID` header (when present) in support tickets. | `/tmp/pdocs/ng-errorhandling.md` (Overview; Status Codes); `/tmp/probe-results.txt` (2026-12-14) |
| `402` | Insufficient balance — "Add funds or disable paid enhancements, then retry." Verbatim legacy body: `{"error":"Insufficient balance","requiredBalance":0.0035,"status":402}`; some responses add structured fields such as `requiredBalance`. Related codes: `memory_balance_required`, `webSearch_balance_required`, `both_balance_required`. | Error (PERMANENT REJECTION, account-scope) | Add balance (or the feature's balance), then the request can run; the code names which feature lacks funding. | `/tmp/pdocs/ng-errorhandling.md` (Status Codes; Error Codes; Balance Errors) |
| `403` | Authenticated but not permitted, type `permission_denied_error` or `permission_error`. Also carries `claude_request_declined`: "this request can't be sent to Claude on this account for now. Retrying it unchanged won't help; other models are not affected. Nothing is charged." | Error (PERMANENT REJECTION, account-scope) | "Choose an allowed model/feature or change permissions." For `claude_request_declined`, route to a different model — an identical retry cannot succeed. | `/tmp/pdocs/ng-errorhandling.md` (Status Codes; Error Codes) |
| `404` | Resource not found, type `not_found_error`; codes `model_not_found`, `no_fallback_available` context. One documented exception: a `404` from the Request Billing lookup "can mean accounting is still pending. Wait at least its `Retry-After: 30` delay plus jitter before looking up the same ID again… stop on `200`, permanent errors, or no later than 24 hours after the original request. A `404` can also mean expired, absent, or inaccessible records, so it never proves zero cost." | Error (PERMANENT REJECTION on the inference path; TRANSIENT-adjacent on the billing-lookup path only) | "Check the model/resource ID." For billing lookup, retry after the 30-second `Retry-After` + jitter, bounded by 24 hours. | `/tmp/pdocs/ng-errorhandling.md` (Status Codes; Retry Guidance — billing lookup exception) |
| `408` / `504` | Timeout. | Error (TRANSIENT OVERLOAD) | "Retry with backoff." | `/tmp/pdocs/ng-errorhandling.md` (Status Codes; Retry Guidance) |
| `409` | Conflict — "Resolve state (duplicate/redeemed/already processed)". | Error (PERMANENT REJECTION until the state is resolved) | Resolve the underlying state (e.g. a redeemed deposit); a blind retry repeats a completed operation. | `/tmp/pdocs/ng-errorhandling.md` (Status Codes) |
| `410` | Gone, permanent on the Feedback API's retrieval path. The Feedback API maps both permanent `410` and temporary `503` to the code `feedback_unavailable`, "so clients must check the HTTP status before retrying." | Error (PERMANENT REJECTION) | Branch on the HTTP status, not the error code; do not retry a 410. | `/tmp/pdocs/ng-errorhandling.md` (Overview) |
| `413` | Payload too large — "Reduce payload size and retry; for images, send HTTPS URLs or resize them." The website host `https://nano-gpt.com` "rejects request bodies over about 4.5 MB with HTTP 413, compressed or not"; the direct host's application body limit for authenticated Chat Completions/Responses/Messages JSON is 32 MiB, "enforced on both compressed and decompressed bodies". | Error (PERMANENT REJECTION until the body shrinks) | Switch to the direct API host for large attachments, or shrink/URL-ify the payload; per-endpoint multipart/file limits still apply. | `/tmp/pdocs/ng-errorhandling.md` (Status Codes); `/tmp/pdocs/ng-hosts.md` |
| `429` | Rate limited, type `rate_limit_error`. Four documented shapes: (a) endpoint throughput ("This can be a per-second throughput limit, a per-key daily limit, or an authentication throttle"); (b) per-key limits with codes `api_key_rpd_limit` / `api_key_weekly_request_limit` / `api_key_monthly_request_limit` / `api_key_usd_limit` / `api_key_weekly_usd_limit` / `api_key_monthly_usd_limit` / `api_key_input_token_limit` / `api_key_weekly_input_token_limit` / `api_key_monthly_input_token_limit` / subscription-allowance codes / `api_account_monthly_usd_limit`; (c) `rate_limit_exceeded` (endpoint limit reached); (d) `authentication_rate_limited` — the credential throttle: "No model provider is contacted and nothing is charged", applied per credential, escalating "up to 15 minutes". Also `api_key_usage_unavailable` ("Retry after five seconds"). | Error (TRANSIENT OVERLOAD in all four shapes — but the fix differs: wait for throughput/daily resets, raise the key's limits for the caps, and fix the key itself for the auth throttle) | "Wait (use `Retry-After` if present), then retry." For the auth throttle: "stop retrying with that key until `Retry-After` has elapsed, and check the key itself. Retrying with the same key does not shorten the wait; rotating IP addresses does not help." Daily limits reset at 00:00 UTC and the `Retry-After` gives the seconds until reset. | `/tmp/pdocs/ng-errorhandling.md` (Status Codes; Authentication Rate Limiting); `/tmp/pdocs/ng-ratelimits.md` (When a limit is reached) |
| `500` | Server error, types `server_error` / `api_error`. | Error (TRANSIENT OVERLOAD) | "Retry with backoff." | `/tmp/pdocs/ng-errorhandling.md` (Status Codes; Error Types; Retry Guidance) |
| `503` | Temporarily unavailable, types `service_unavailable` / `api_error`. Also carries `claude_route_temporarily_unavailable`: "Claude isn't available on this account for this request for now. Wait for the `Retry-After` header before retrying; other models are not affected. Nothing is charged." And `account_usage_unavailable`: "Usage couldn't be checked for this account. Retry shortly." | Error (TRANSIENT OVERLOAD) | "Retry with backoff; consider changing model if persistent." For `claude_route_temporarily_unavailable`, honour `Retry-After` or move to another model. | `/tmp/pdocs/ng-errorhandling.md` (Status Codes; Error Codes) |

## Not established

- **The full per-endpoint code table for the Feedback API** — only the summary (`feedback_unavailable` on both `410` and `503`) is captured; the endpoint page was not fetched. Checked: `/tmp/pdocs/ng-errorhandling.md` (Overview, pointing at the Feedback API page).
- **Numeric per-minute and per-day limits for free models.** The rate-limits page states "free models have their own per-minute and per-day limits" without publishing the numbers. Checked: `/tmp/pdocs/ng-ratelimits.md` (Endpoint limits section).
- **Concurrency and burst numbers for subscription-covered text inference.** "Requests covered by a subscription have concurrency and burst limits" — only the Overflow-to-pay-as-you-go thresholds (16 at once, 60 a minute) are published. Checked: `/tmp/pdocs/ng-ratelimits.md`.
- **Any 5xx outside 500/503/504, and any 4xx outside the documented set** (e.g. `408`'s exact trigger, `422`). The published table is the documented surface. Checked: `/tmp/pdocs/ng-errorhandling.md`.
- **Server-side timeout values** (the window behind `408`/`504`) and **idempotency keys**. Not published. Checked: `/tmp/pdocs/ng-errorhandling.md`, `/tmp/pdocs/ng-chat.md`, `/tmp/pdocs/ng-hosts.md`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.