# SCALEWAY — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD: `429` (quota or concurrency), `500`, `503`, `504`.
PERMANENT REJECTION until the caller acts: `400`, `401`, `403`, `404`, `416`,
`422`, and `423 Model Locked`.

`423` is Scaleway's signature answer: a model disabled by a quota or consumption
limit configuration, which the bridge's mapping treats as a **model-scope** bench
— the account keeps serving every other model.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Bad Request — payload format or content is incorrect: "The body may be too large, or fails to parse, or the `content-type` is mismatched." Also returned when the input (or input plus `max_completion_tokens`) exceeds the model's context window, on an invalid JSON body, and for the OCR grounding trigger-word misspelling (`Text must be "grounding"`). | Error (PERMANENT REJECTION) | Fix the body: reduce the input below the model's window, drop or lower `max_completion_tokens`, valid JSON, or spell `grounding` exactly. Do not retry unchanged. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` · `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `401` | Unauthorized — "The `authorization` header is missing." | Error (PERMANENT REJECTION, account-scope) | Send the API secret key. Do not retry. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` |
| `403` | Forbidden — the key does not exist or lacks the permissions, the IAM permission set is missing (`GenerativeApisFullAccess` or narrower), or the endpoint URL is the wrong project's. | Error (PERMANENT REJECTION, account-scope) | Provide a valid secret key with the right permission set, and use the project URL `https://api.scaleway.ai/{project_id}/v1` (no `project_id` means the `default` project). | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` · `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `404` | Route Not Found — "The requested resource could not be found. Check if your request is being made to the correct endpoint." | Error (PERMANENT REJECTION, model-scope) | Check the endpoint; also documented for calling the older `/v1/completions` shape on a chat-only deployment — reconfigure the tool for `/v1/chat/completions` or proxy-rewrite it. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` · `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `416` | Range Not Satisfiable — "max_completion_tokens is limited for this model": the value is too high and not supported by the model in use. | Error (PERMANENT REJECTION) | Remove the `max_completion_tokens` field or reduce it below what the model supports, or pick a model that supports a higher value. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` (416 section) |
| `422` | Model Not Found — "The `model` key is present in the request payload, but the corresponding model is not found." Also Missing Model — "The `model` key is missing from the request payload." | Error (PERMANENT REJECTION, model-scope) | Use a supported model id, or supply `model`. The model is not routable on this key. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` · `rust/crates/omega-bridge/src/upstream.rs` (`422` → None, caller's) |
| `423` | Model Locked — "This model has been disabled from quotas or consumption limits": the account is blocked or has no valid payment method, the project rate limit is set to 0, or the daily/monthly user rate limit is set to 0. | Error (model-scope limit, not a momentary overload) | Validate the payment method, or set the rate limit above 0. This is a configuration state, so retrying the same request does not clear it — but the rest of the account is unaffected, which is why it belongs on the model-scope side of the bridge's decision (see the note at the end of this section on how `rust/crates/omega-bridge/src/upstream.rs` `limit_scope` currently treats it). | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` (423 section) |
| `429` | Too Many Requests / Too Many Tokens — "You are exceeding your current quota for the requested model, calculated in requests per minute" / "in tokens per minute." | Error (TRANSIENT OVERLOAD — quota window) | Smooth the request rate and stay under the Organization quota; use the `x-ratelimit-*` headers to pace. Add a payment method and validate identity to raise the quota automatically. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` · `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` |
| `429` | Too Many Requests — concurrent-request threshold: "You kept too many API requests open at the same time (number of HTTP sessions opened in parallel)." | Error (TRANSIENT OVERLOAD — concurrency) | Limit parallel open sessions, including requests that have not yet received a complete response. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` (429 concurrency section) |
| `500` | API error — "An unexpected internal error has occurred within Scaleway's systems." | Error (TRANSIENT OVERLOAD) | Retry; if it persists, open a support ticket. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` |
| `504` | Gateway Timeout — "The query is too long to process (even if context-length stays between the supported context window and the maximum tokens)" or "The model goes into an infinite loop while processing the input (which is a known structural issue with several AI models)." | Error (TRANSIENT OVERLOAD, but a persistent one needs a different fix) | Reduce the query length; a looping model is a structural issue, so retrying reproduces it. | `/home/omega/.cache/omega-probe/docs/scw-troubleshooting-fixing-common-issues.mdx` (504 section) |
| `200` with a later `5xx` | "For streaming responses via SSE, 5xx errors may occur after a 200 response has been returned." | Warning | A stream that dies after the 200 has no status to classify: treat a premature end as a failed request. | `/home/omega/.cache/omega-probe/docs/scw-api-cli-understanding-errors.mdx` |

## Not established

- **`503`.** The 5xx family is described generically ("codes in the `5xx` range show an error from Scaleway servers"; the troubleshooting page covers 504) but no 503 row is published. Checked: both `.mdx` files on disk, and `scw-api-cli-using-chat-api.mdx`, `scw-api-cli-openai-compatibility.mdx`, `scw-inference-sdk.go`.
- **`408`, `409`, `413`, `425`, `499`.** None appears in any Scaleway doc page captured. Checked: the same six files.
- **Whether `429` or `423` carries a `Retry-After` header.** Only the `x-ratelimit-*` family (including `x-ratelimit-reset-requests` / `-reset-tokens`) is documented. Checked: `scw-costs-and-limits-rate-limits.mdx`.

**Bridge note (checked 2026-12-14):** `rust/crates/omega-bridge/src/upstream.rs` `limit_scope` maps `401..=403` to `LimitScope::Account` (so a Scaleway `402` is account-scope, as this row states) but has **no arm for `423`**, so `limit_scope(423)` currently returns `LimitScope::None` through the catch-all. The `423 Model Locked` row above is written as model-scoped on Scaleway's own semantics (the limit is per model, and the rest of the account is unaffected); if the bridge is to bench it as a model-scope limit, `limit_scope` needs a `423` arm. No other status in this folder is affected.
- **The verbatim error bodies.** The two envelope shapes (recent models vs legacy models) are published without an example message. Checked: `scw-api-cli-understanding-errors.mdx` (Tabs section).
- **No dated authenticated probe of a Scaleway call is on disk.**

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.