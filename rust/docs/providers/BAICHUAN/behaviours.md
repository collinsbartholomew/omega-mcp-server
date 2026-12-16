# BAICHUAN — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| **The documentation is unreachable** | `platform.baichuan-ai.com` is a JavaScript-only SPA: `/docs/api`, `/docs-v2/api`, `/docs-v2/api-reference`, `/docs/errCode` and `/llms.txt` all return the same 312-byte shell, and `/` redirects to `/homePage` (118 bytes). No `llms.txt` index, no `.md` page twins, no static error page. | Nothing about rate limits, streaming, retries or concurrency can be established from the platform's own documentation from this host. Every row below is from a dated live probe; everything else is in Not-established. | 2026-12-14 fetches, recorded in `/tmp/cn-docs/bc-*.txt` |
| Base URL | `https://api.baichuan-ai.com/v1` (the inventory's base; the `/v1` prefix is part of the path, and the 404 body echoes `path":"/v1/nonexistent"`). | The path structure is confirmed by the echoed route in the 404 body. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` · `rust/configs/providers.100.md` |
| Auth scheme | `Authorization: Bearer <key>`, per the 401 message: "You need to provide your API key in an Authorization header using Bearer auth (i.e. Authorization: Bearer YOUR_KEY)." | Standard bearer; the message spells out the header name and scheme. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |
| Key creation location | `https://platform.baichuan-ai.com/console/apikey` — named inside the 401 message itself. | The error text is a self-contained setup guide, so an operator sees the console path without opening docs. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |
| **Two error envelopes on one base** | Auth errors use the OpenAI shape `{"error":{"code","param","type","message"}}`; routing errors use a **Spring** shape `{"timestamp","status","error","path"}`. | A bridge must dispatch on shape as well as status: a parser that only reads `error.code`/`error.type` will find nothing on a 404 and throw, and one that expects the Spring shape on a 401 will mis-read it. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| The only machine-readable code | `api_key_empty` (with `type":"authentication_error"` and `param":null`) on the 401 path. | The `code` field is the stable identifier; `type` is the OpenAI-style slug. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |
| Auth precedes routing | `GET /models` and `POST /chat/completions` both returned `401`; only the unknown path returned `404`. | Body-validation errors cannot be discovered without a key; a wrong path is visible immediately. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| The 404 echoes the request path | `"path":"/v1/nonexistent"` in the body. | The error body reports which route was tried, so a mis-routed call is self-documenting without a request-id. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |
| No correlation header observed | Neither the 401 nor the 404 carried a request-id or trace header. | A support bundle must rely on the timestamp in the 404 body; there is no documented request-id to quote. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| No rate-limit or retry headers observed | Not documented, not present on the probed responses. | The router cannot pace from headers on Baichuan; it must observe 429s (which were unreachable) or rely on its own budget. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |

## Not established

- **Any rate limit, concurrency limit or rate-limit header.** Not published, not observable. Checked: the doc host (JS shell) and `/tmp/cn-docs/probes/rest.txt`.
- **Any retry or backoff guidance.** Not published. Checked: the doc host.
- **Streaming behaviour, keep-alives, or mid-stream error frames.** Not published. Checked: the doc host.
- **Tier transitions or account levels.** Not published. Checked: the doc host.
- **Any timeout** (server-side or recommended client-side). Not published. Checked: the doc host.
- **Pagination** on any endpoint. Not published. Checked: the doc host.
- **Idempotency** (no idempotency-key parameter or statement is published). Checked: the doc host.
- **Whether a wrong key yields a distinct code from a missing key.** Only `api_key_empty` was observable. Checked: the probes.
- **Any status beyond 200/401/404** — in particular `400`, `402`, `403`, `429`, `500`, `503`. Checked: the probes.
- **Whether the API supports the Anthropic or Responses protocols** (only `/v1/chat/completions` and `/v1/models` were probed). Checked: the probes.
- **The model catalogue** (a key is required and the docs are unreachable). Checked: the probes and the doc host.