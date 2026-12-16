# REKA — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

Reka's documentation is two short pages: an errors page and a Vision errors page.
What follows is all they establish; the rest of the folder is unestablished.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Two error contracts | `/v1/chat/completions` and `/v1/models` "come back in the OpenAI error envelope, so error handling written for the OpenAI SDK works unchanged." The Vision API "uses a different error shape". | A single client can face two envelopes on the same provider, so the router's parser must be surface-aware. | `https://docs.reka.ai/errors.md` (fetched 2026-12-14) · `https://docs.reka.ai/vision/errors.md` |
| Model-ID naming rule | "IDs have no namespace prefix, so `reka/glm5.3` is a `404`." | A caller that namespaces its Reka ids (as with many other providers) gets a model-scoped 404, not a 400. | `https://docs.reka.ai/errors.md` |
| Model discovery | "Use an ID from `GET /v1/models`." | The catalogue endpoint is the authority for routable ids. | `https://docs.reka.ai/errors.md` |
| Rate-limit semantics | "Rate or capacity limit" — a single `429` covering both the caller's own rate and model capacity. | A 429 cannot be split into "yours" and "theirs" on this provider: back off either way. | `https://docs.reka.ai/errors.md` |
| Tier mechanism | The Vision page's 429 remedy is "Wait until your rate limit is restored and retry, **or upgrade your API tier for higher limits**." | A tier exists and raises limits, but no tier table or spend ladder is published. | `https://docs.reka.ai/vision/errors.md` |
| Request ID | "Every response includes an `X-Request-ID` header" (chat) — and on the Vision API, "Every response includes an `X-Request-ID` header for log correlation. The response body does not repeat it." | A correlation id on every response, header-only on the Vision surface: a caller must keep the header to escalate. | `https://docs.reka.ai/errors.md` · `https://docs.reka.ai/vision/errors.md` |
| Support escalation | "contact contact@reka.ai with the request ID" (chat) and "contact Reka at contact@reka.ai" (Vision). | A single support address and a request id as the diagnostic minimum. | `https://docs.reka.ai/errors.md` · `https://docs.reka.ai/vision/errors.md` |
| Retry semantics | The only advice is "Retry with backoff" for `429` and `5xx` — no attempt count, no jitter, no `Retry-After`. | Recovery is the caller's own policy; nothing is prescribed. | `https://docs.reka.ai/errors.md` |
| Rate-limit headers | None documented. | A caller cannot pace itself from Reka's responses. | Not established — checked both pages |
| Streaming | Documented as a capability on the Chat Completions surface (via the index), but no stream contract, end marker or mid-stream error behaviour is published in the error pages. | Treat stream completion per OpenAI convention; nothing platform-specific exists. | Not established — checked `https://docs.reka.ai/errors.md`, `https://docs.reka.ai/vision/errors.md`, `https://docs.reka.ai/llms.txt` |
| Concurrency | Not documented. | No open-session ceiling exists in the docs. | Not established — same check |
| Timeouts | Not documented. | The router's own timeout is the only deadline. | Not established — same check |
| Pagination | Not documented for the inference path. | No pagination concern for the calls a router makes. | Not established — same check |
| Idempotency | Not documented. | A retried call is a second charge against the rate limit. | Not established — same check |
| Tier transitions | Only "upgrade your API tier" is mentioned, with no process. | A manual upgrade with no published mechanics. | `https://docs.reka.ai/vision/errors.md` |