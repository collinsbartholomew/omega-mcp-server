# DEEPINFRA — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

DeepInfra publishes no separate error-code page; its documented inference-path
statuses are the `429` family and a context-length `400` (quoted below, fetched
2026-12-14). TRANSIENT OVERLOAD: `429` — three documented shapes: the
concurrent-request limit ("HTTP **429** with a `Rate limited` message"), a busy
public model ("You may occasionally receive **429** errors when a public model
becomes very busy, even if you're under the limit. Auto-scaling will kick in
shortly."), the `fail_fast` rejection (code `engine_overloaded`, "A rejected
request never reaches the model, so no inference happens and nothing is
billed."), and the dedicated-endpoint `429 Model busy`. PERMANENT REJECTION:
`400` when continuation "cannot extend past the model's total context window"
("A 400 error is returned when the total context size is exceeded").

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Total context size exceeded — "response continuation cannot extend past the model's total context window. A 400 error is returned when the total context size is exceeded." | Error (PERMANENT REJECTION — request too large for the model's context) | Shorten the conversation/output, or continue from a smaller base; check the model's context size. | `https://docs.deepinfra.com/chat/overview` (fetched 2026-12-14; "Continuing responses beyond the limit") |
| `429` `Rate limited` | The per-account concurrent-request limit on public models is exceeded: "You'll receive HTTP **429** with a `Rate limited` message when the limit is exceeded." | Error (TRANSIENT OVERLOAD on concurrency) | "Retry after a short delay · Slow down your request rate · Apply for a limit increase" (Dashboard → Account). | `https://docs.deepinfra.com/account/rate-limits` (fetched 2026-12-14; "Rate limit errors") |
| `429` busy public model | "You may occasionally receive **429** errors when a public model becomes very busy, even if you're under the limit. Auto-scaling will kick in shortly." | Error (TRANSIENT OVERLOAD — model busy, capacity-shaped) | "Retry after a brief wait." | `https://docs.deepinfra.com/account/rate-limits` (fetched 2026-12-14; note) |
| `429` `engine_overloaded` (`fail_fast`) | "The 429 arrives as soon as the request would have been queued" — a `fail_fast: true` request rejected because the model is at capacity; body `{"error": {"message": "Model busy, retry later", "type": "invalid_request_error", "param": null, "code": "engine_overloaded"}}`. "A rejected request never reaches the model, so no inference happens and nothing is billed." | Error (TRANSIENT OVERLOAD — an opt-in fast-fail instead of queueing) | Retry later or fail over — the docs frame this for "latency-sensitive callers that would rather go somewhere else than sit in a queue". | `https://docs.deepinfra.com/chat/overview` (fetched 2026-12-14; "Fail fast") |
| `429` `Model busy` (dedicated endpoints) | "Private dedicated endpoints have no rate limits… When a dedicated endpoint is overloaded (its instances are busy and its queue is full), it returns **429** `Model busy`." | Error (TRANSIENT OVERLOAD — capacity saturation of your own deployment) | "Raise `max_instances` to let it scale further." | `https://docs.deepinfra.com/account/rate-limits` (fetched 2026-12-14) |
| `429` (flex tier) | On `service_tier: "flex"`: "When a model is busy, a flex request may wait up to 10 minutes for available capacity before it runs or is rejected with an HTTP 429, so use it for work you can retry." | Error (TRANSIENT OVERLOAD after a documented 10-minute wait) | Use flex only for retryable work; retry after the rejection. | `https://docs.deepinfra.com/chat/overview` (fetched 2026-12-14; "Flex") |

## Not established

- **A full status-code catalogue** (`401`/`403`/`404`/`5xx` bodies and messages). No error reference page exists on the fetched docs; only the rows above are documented. Checked: `https://docs.deepinfra.com/llms.txt` (fetched 2026-12-14 — no error-codes page listed), `/chat/overview`, `/account/rate-limits` (fetched 2026-12-14).
- **The verbatim `Rate limited` body and the exact `Model busy` message shape** (quoted as message names, not full JSON). Checked: `/account/rate-limits` (fetched 2026-12-14).
- **An authenticated/failed-auth status.** Not documented on the fetched pages. Checked: same pages.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.