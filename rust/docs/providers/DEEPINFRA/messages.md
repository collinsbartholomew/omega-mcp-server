# DEEPINFRA — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

DeepInfra's chat documentation prints one verbatim error body (quoted in full
below, fetched 2026-12-14) and names two other message strings; the rest of the
surface is message names only. Nothing is invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` `engine_overloaded` | `{"error": {"message": "Model busy, retry later", "type": "invalid_request_error", "param": null, "code": "engine_overloaded"}}` | A `fail_fast: true` request was rejected because the model is at capacity — "The 429 arrives as soon as the request would have been queued". | Retry later or fail over; no charge ("A rejected request never reaches the model, so no inference happens and nothing is billed."). | `https://docs.deepinfra.com/chat/overview` (fetched 2026-12-14; "Fail fast") |
| `429` (concurrency) | `Rate limited` — the documented message when the concurrent-request limit is exceeded. | Per-account concurrency ceiling hit (200 concurrent requests per public model by default). | Retry after a short delay, slow down, or request a limit increase. | `https://docs.deepinfra.com/account/rate-limits` (fetched 2026-12-14; "Rate limit errors") |
| `429` (dedicated endpoint) | `Model busy` — the message when a private dedicated endpoint's "instances are busy and its queue is full". | Your own deployment is saturated. | Raise `max_instances` to let it scale further. | `https://docs.deepinfra.com/account/rate-limits` (fetched 2026-12-14) |
| `400` (context) | No verbatim string published; the documented statement is "A 400 error is returned when the total context size is exceeded." | Continuation past the model's total context window was attempted. | Shorten the conversation or start a smaller continuation. | `https://docs.deepinfra.com/chat/overview` (fetched 2026-12-14; "Continuing responses beyond the limit") |

## Not established

- **Error bodies for any other status** (auth, model-not-found, payload-too-large). DeepInfra's fetched docs publish none. Checked: `https://docs.deepinfra.com/chat/overview`, `/account/rate-limits`, `/llms.txt` (all fetched 2026-12-14).
- **A full error-message catalogue.** No error-codes page exists in the docs index (checked `/llms.txt`, fetched 2026-12-14).