# REQUESTY — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD (retry with backoff and jitter, small attempt limit, honour
`Retry-After`): `429` (both variants), `502`, `503`, `504`, `529`, `424`, plus
`500` with the documented "retry once, then support" rule.
PERMANENT REJECTION (correct the request or credentials first): `400`, `401`,
`402`, `403`, `404`, `412`, `413`, `422`.
`499` is neither: it records the caller's own disconnect.

Requesty publishes a complete error catalogue with verbatim messages
(`/tmp/pdocs/rq-error-codes.md`, from `https://docs.requesty.ai/features/error-codes`),
including its own retry classification table. Every row below cites it. The
`origin` field in the body — `"router"` (Requesty caught it before a provider) or
`"provider"` (an upstream returned it) — is the primary split: the docs say it
"helps you determine whether to fix your request (`router`) or retry / failover
(`provider`)". The dated unauthenticated probe `/tmp/probe-results.txt`
(2026-12-14T05:25Z) confirmed `GET /v1/models` → 200 and `POST /v1/chat/completions`
→ `401 {"error":{"origin":"router","message":"Unauthorized"}}`.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. An SSE stream that fails after it has started keeps `200` and carries the failure as a `502` router error inside the stream. | Info / Warning | For streams, classify by the payload, not the status. | `/tmp/pdocs/rq-error-codes.md` (Provider Errors — `502` "There was a problem with the provider stream") |
| `400` | Bad request, origin `router`: malformed body / missing fields / invalid JSON ("Invalid request format", "Request body is empty"); model not in `provider/model` form ("Invalid model, expected: \"provider/model\""); invalid model params; unknown routing policy ("Routing policy is unknown"); guardrail misconfiguration ("Request security policy not found"); guardrail block ("Request violated security policy"); context-window overflow (four documented variants); `max_tokens` vs `thinking.budget_tokens`. | Error (PERMANENT REJECTION) | Fix the payload, model ID, policy name, guardrail config, or context budget; do not retry. | `/tmp/pdocs/rq-error-codes.md` (Request Validation; Model & Routing; Security & Guardrails; Context Length Errors) |
| `401` | Unauthorized, origin `router`: "No `Authorization` header was provided, or it is empty." Probe-confirmed verbatim: `{"error":{"origin":"router","message":"Unauthorized"}}`. | Error (PERMANENT REJECTION) | Include `Authorization: Bearer sk-...`. | `/tmp/pdocs/rq-error-codes.md` (Authentication & Authorization); `/tmp/probe-results.txt` (2026-12-14) |
| `402` | Insufficient balance, origin `router`: "Your organization's balance has been exhausted." | Error (PERMANENT REJECTION, account-scope) | Top up at app.requesty.ai/settings or contact the org admin; the docs' own retry table says No. | `/tmp/pdocs/rq-error-codes.md` (Authentication & Authorization; Error Recovery table "402 → No — Top up account balance") |
| `403` | Forbidden, origin `router`, five documented causes: "Invalid authorization token" (invalid, expired or revoked key); "Your account has been restricted..." (policy violation); "Requests from this IP address are not allowed for your organization..." (allowed-IPs policy); "Provider blocked by policy" (model not in approved models / access list; also listed under Security & Guardrails for org routing policy); `requesty.sample` restricted to the enterprise plan. | Error (PERMANENT REJECTION, account-scope) | Generate a new key, contact support, send from an allowed address, use an approved model, or drop the `sample` object; do not retry. | `/tmp/pdocs/rq-error-codes.md` (Authentication & Authorization; Security & Guardrails) |
| `404` | Provider and/or model not supported, origin `router`: the combination does not exist in Requesty's model library. | Error (PERMANENT REJECTION, model-scope) | Check the model library; verify provider/model spelling. | `/tmp/pdocs/rq-error-codes.md` (Model & Routing) |
| `412` | Reached monthly spend limit for API key, origin `router`: the monthly spending cap for the key or project has been reached. | Error (PERMANENT REJECTION until the cycle resets — a dated limit, not an overload) | Wait for the next billing cycle or have an admin increase the spend limit. | `/tmp/pdocs/rq-error-codes.md` (Authentication & Authorization); `/tmp/pdocs/rq-api-limits.md` (Per-API Key Spend Limits) |
| `413` | Request body exceeds the size limit, origin `router`: 50 MB for chat completions, messages, responses, embeddings, decisions, image generation and speech; 32 MB for audio transcriptions; 20 MB for image edits. | Error (PERMANENT REJECTION) | "Send fewer or smaller images and files, or compact the conversation history" — drop older base64-image turns. | `/tmp/pdocs/rq-error-codes.md` (Request Validation) |
| `422` | Routing policy uses forbidden models or BYOK is missing, origin `router`: every model in the policy is outside the access list or needs unconfigured BYOK credentials. | Error (PERMANENT REJECTION) | Add the policy's models to the access list or configure the BYOK provider keys. | `/tmp/pdocs/rq-error-codes.md` (Model & Routing) |
| `424` | Invalid provider response format / provider response missing usage, origin `router`: the provider returned an unparseable response or omitted token usage. | Error (TRANSIENT OVERLOAD — "This is typically a transient provider issue") | Retry; if persistent, contact support. Note the missing-usage variant affects accounting, so a caller must not assume a usage block exists. | `/tmp/pdocs/rq-error-codes.md` (Provider Errors) |
| `429` | Too many requests — three distinct meanings. (a) origin `provider`: upstream rate limit. (b) origin `router`: "Your organization reached its limit of concurrent requests" — the in-flight limit, "your balance multiplied by your organization tier's multiplier". (c) origin `router`: "You reached your user-level limit of concurrent requests" — user/group/service-account in-flight limit. | Error (TRANSIENT OVERLOAD — the docs' retry table marks 429 retryable: "Respect `Retry-After` header, exponential backoff") | Reduce request frequency, retry once a slot frees, raise the in-flight limit via balance/tier, or build a routing policy that fails over so the application never sees it. | `/tmp/pdocs/rq-error-codes.md` (Provider Errors; Rate Limiting; Error Recovery table); `/tmp/pdocs/rq-inflight.md` (entire page) |
| `499` | Client closed connection / "Stream interrupted, please try again", origin `router`: the caller disconnected before completion, or the stream broke after data flowed. | Warning (the caller's own failure — not a platform rejection) | Ensure the HTTP client has a sufficient timeout; for streams keep the connection open until the end; retry the interrupted stream. | `/tmp/pdocs/rq-error-codes.md` (Connection & Client Errors) |
| `500` | Internal server error, origin `router`, three documented causes: "Internal server error"; "Get API key configuration failed"; "Apply rate-limit failed" (the rate-limiting system itself errored). "Smart routing failed" and "Routing policy is corrupted" also answer 500. | Error (MIXED — the docs' table says "Maybe: Retry once, then contact support if persistent"; the config/policy-compile failures are caller-fixable) | Retry once; for `Apply rate-limit failed` treat as transient infrastructure; for `Routing policy is corrupted` re-create the policy; include the `x-request-id` in support tickets. | `/tmp/pdocs/rq-error-codes.md` (Internal Errors; Model & Routing; Error Recovery table) |
| `502` | Provider is down: Bad Gateway, origin `provider` — the upstream returned 502. Also origin `router`: "There was a problem with the provider stream" — the provider sent an error inside an SSE stream after streaming had started. | Error (TRANSIENT OVERLOAD) | Retry after a short delay; set up a fallback policy for automatic failover; for the in-stream variant, retry and if consistent try another provider/model. | `/tmp/pdocs/rq-error-codes.md` (Provider Errors; Error Recovery table "502/503 → Yes") |
| `503` | The provider timed out, please try again, origin `router`: the upstream did not respond within the timeout window. | Error (TRANSIENT OVERLOAD) | Retry; for long-running requests pick models with higher timeout allowances or use a fallback policy. | `/tmp/pdocs/rq-error-codes.md` (Provider Errors; Error Recovery table) |
| `504` | Provider is down: Gateway timeout, origin `provider`: the upstream returned a 504. | Error (TRANSIENT OVERLOAD) | "Retry after a short delay." Set up automatic failover with a routing policy. | `/tmp/pdocs/rq-error-codes.md` (Provider Errors) |
| `529` | The provider is overloaded, please try again, origin `provider`: the upstream is under high load — "common with Anthropic". | Error (TRANSIENT OVERLOAD — the docs' canonical overload signal) | Wait and retry with backoff, or use a fallback policy to route to an alternative provider automatically. | `/tmp/pdocs/rq-error-codes.md` (Provider Errors; Error Recovery table "529 → Yes — Provider overloaded, retry with backoff") |

## Not established

- **Whether a `429`/`502`/`503`/`504`/`529` carries `Retry-After`.** The retry strategy reads `Retry-After` "when present" but no captured response with the header is on disk; the 2026-12-14 probe answered 401, not a rate limit. Checked: `/tmp/pdocs/rq-error-codes.md`, `/tmp/pdocs/rq-inflight.md`, `/tmp/probe-results.txt`.
- **Any 5xx outside the documented 500/502/503/504 set** (for example `501`, `505`, `508`). The catalogue enumerates only these; the published OpenAI-style catalogue is the whole documented surface. Checked: `/tmp/pdocs/rq-error-codes.md`.
- **Per-key numeric request limits beyond the free-model tiers and the in-flight formula.** No RPM/TPM table for paid traffic is published — paid pacing is delegated to upstreams. Checked: `/tmp/pdocs/rq-api-limits.md` ("Requesty does not limit how many requests you send per minute, it limits how many can be in flight at the same time"), `/tmp/pdocs/rq-freemodels.md`.
- **Server-side request timeouts and idempotency keys.** Not documented. Checked: `/tmp/pdocs/rq-error-codes.md`, `/tmp/pdocs/rq-quickstart.md`, `/tmp/pdocs/rq-streaming.md`, `/tmp/pdocs/rq-fallback.md`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.