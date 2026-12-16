# NEBIUS — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Nebius Token Factory publishes exactly one verbatim message string on the
inference path (quoted below, fetched 2026-12-14) plus header-based signals.
Nothing else is established; the gaps are named in "Not established" rather than
invented.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `529` | `System is overloaded` — the docs quote the message verbatim: "some fail with an HTTP `529` error and the message `System is overloaded`" | The endpoint (Serverless or Dedicated) is busy; requests can also "take longer to start". | Retry with exponential backoff and random jitter; on continued 529s, send to a fallback model (Serverless) or raise max replicas (Dedicated). | `https://docs.tokenfactory.nebius.com/ai-models-inference/rate-limits` (fetched 2026-12-14; "Busy Endpoints and Handling 529s") |
| `429` | No verbatim body published; the documented signal is the status plus headers (`Retry-After`, `x-ratelimit-remaining-requests`, `x-ratelimit-remaining-tokens`). | The project's active (dynamically scaled) limit was exceeded. | Honour `Retry-After`; track remaining counters; the limit rescales on the rolling 15-minute cadence. | `https://docs.tokenfactory.nebius.com/ai-models-inference/rate-limits` (fetched 2026-12-14) |
| `200` with `x-ratelimit-over-limit: yes` | Header value `yes` — "your request was successful, you are over your nominal limit, and subsequent requests may be throttled if you continue to exceed your quota. Treat this as an early warning." | An over-limit request was served at lower priority with spare capacity. | Slow down; do not read the success as headroom. | `https://docs.tokenfactory.nebius.com/ai-models-inference/rate-limits` (fetched 2026-12-14; "Over-the-Limit Processing") |

## Not established

- **Any other verbatim message** (auth failures, `model_not_found`, malformed-request bodies, 5xx). The fetched docs publish none. Checked: `https://docs.tokenfactory.nebius.com/llms.txt` (fetched 2026-12-14 — no error-code page in the index) and `/ai-models-inference/rate-limits` (fetched 2026-12-14).
- **A JSON error-envelope shape.** Not published. Checked: same pages.