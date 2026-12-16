# HMS — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

One envelope everywhere: OpenAI-shaped
`{"error":{"message":…,"type":…,"code":…}}` plus extra top-level fields on the
quota refusal (`limit`, `used`, `reset_at`, `retry_after_s`). There is no
Anthropic-compatible surface — the only routes are `/v1/chat/completions` and
the bespoke `/v1/systemone`.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error":{"message":"Missing API key. Send Authorization: Bearer <key>.","type":"authentication_error","code":"missing_api_key"}}` | No credential on `GET /v1/models`, `POST /v1/chat/completions` or `POST /v1/systemone`. | Add `Authorization: Bearer hms-…`. Note the literal placeholder `<key>` in the message. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/hms.txt` |
| `401` | `invalid_api_key` (code; message text not published) | The key is wrong (the docs pair it with `missing_api_key` under 401). | "Sign in to rotate the key if you lost it." | `https://100milionseek.top/docs` (fetched 2026-12-14; Errors table) |
| `400` | `invalid_json` / `invalid_messages` (codes; message text not published) | "The request body is not valid." | "Check the JSON and the messages array." | `https://100milionseek.top/docs` (fetched 2026-12-14; Errors table) |
| `400` | `context_length_exceeded` | "The input is longer than the context window" (198K tokens). | "Shorten the conversation or drop old messages." Refused "before it reaches the model." | `https://100milionseek.top/docs` (fetched 2026-12-14) |
| `400` | `invalid_max_tokens` | `max_tokens` above 64K. | Clamp to ≤ 65536. | `https://100milionseek.top/docs` (fetched 2026-12-14) |
| `404` | `{"error":{"message":"Unknown endpoint.","type":"not_found_error","code":"not_found"}}` | Unknown route — observed on `POST /v1/responses` (no Responses route exists) and `GET /v1/nope`. The `model_not_found` code covers an unknown model id. | Use the served routes; "Use `deepseek-v4.1-flash-free`." | Live probes 2026-12-14 `/tmp/mcp-docs/probes/hms.txt` |
| `413` | `body_too_large` | "The body is larger than 4 MB." | "Send less text per request." | `https://100milionseek.top/docs` (fetched 2026-12-14) |
| `429` | `{"error":{"message":"You have used today's 100,000,000 tokens. The allowance resets at 2026-11-13T00:00:00.000Z (00:00 UTC).","type":"rate_limit_error","code":"daily_quota_exceeded","limit":100000000,"used":100000412,"reset_at":"2026-11-13T00:00:00.000Z","retry_after_s":30512}}` | The allowance is spent. The message quotes the reset instant twice (once in prose, once as `reset_at`) and adds machine-readable `limit`, `used` and `retry_after_s`. Response headers: `Retry-After: 30512`, `x-quota-remaining: 0`. | Wait until `reset_at` (00:00 UTC) or buy a pass. Note `used` can read slightly over `limit` (100000412 vs 100000000) — the in-flight request that crossed the line was allowed to finish. | `https://100milionseek.top/docs` (fetched 2026-12-14; the verbatim example) |
| `429` | `session_limit_reached` | "Too many requests from your account at once" (over the 5-concurrent limit). | Wait for a running request to finish; do not queue a sixth call. | `https://100milionseek.top/docs` (fetched 2026-12-14; Parallel requests, Errors table) |
| `503` | `upstream_saturated` / `upstream_busy` | "The service is at full capacity." | Retry after the `Retry-After` seconds; free traffic is slowed under load (QoS), pass traffic keeps `x-qos: full`. | `https://100milionseek.top/docs` (fetched 2026-12-14) · `https://100milionseek.top/pricing` (fetched 2026-12-14; Extra retries when busy) |
| `502` | `upstream_error` | "The model failed to answer." | Retry — "Failed requests do not count against your allowance." | `https://100milionseek.top/docs` (fetched 2026-12-14; Errors table) |
| Model-output field, not an error | `reasoning_content` on the assistant message | "The model sends its thinking in a separate `reasoning_content` field. Some clients do not know this field and paste it into the answer." | Enable the client's reasoning/thinking display, update the client, or switch to one that supports `reasoning_content`. | `https://100milionseek.top/` (fetched 2026-12-14; FAQ) |
| Judge-route output shape | `/v1/systemone`: "model, state and questions in, one probability per question out" | The bespoke JEV judge call on model `jev-1.13-free`; "Quota 0.2 per token" — each token on this route counts as 0.2 against the allowance. | Use only for judging; the route needs a key and is counted at a fifth of face value. | `https://100milionseek.top/docs` (fetched 2026-12-14; Endpoints) · `https://100milionseek.top/` (fetched 2026-12-14; JEV FAQ entry) |

## Not established

- **The verbatim 401 body for a wrong key** (only the no-key body was observed live; `invalid_api_key` is documented as a code). Checked: live probes 2026-12-14 and `/docs`.
- **Verbatim bodies for the 400/404/413/502/503 rows** — the docs' Errors table gives status and code with a one-line meaning but no body samples; only the 429 daily-quota example body is published verbatim. Checked: `/docs` in full.
- **Any mid-stream error frame or SSE failure channel.** The docs confirm streaming but publish no stream-error semantics. Checked: `/docs`, `/` FAQ, `/api/status` (`model.streaming: true`).
- **Whether `/v1/systemone` shares the `/v1` error envelope.** Its 401 body was observed identical to the chat route's, but no error body from the judge route itself (e.g. a malformed questions array) was observed or documented. Checked: `/docs` (Endpoints row is one line), live probes.