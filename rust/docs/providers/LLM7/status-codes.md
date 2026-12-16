# LLM7 — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

LLM7 publishes an **OpenAPI 3.1 document at a public URL** and nowhere else
publishes a status-code table, so the codes below come from three places, in order
of strength: (a) the OpenAPI `responses` blocks at
`https://api.llm7.io/openapi.json`, (b) dated unauthenticated probes performed on
2026-12-14, and (c) the platform's own failure counters, which name the status
classes it records.

The critical fact for routing: **LLM7's rate limit is a token quota, not a request
quota**, and it is answered in a body, not in a header. A keyless probe of
`https://api.llm7.io/v1/usage/token-quota` on 2026-12-14 returned
`{"tier":"anonymous","public_label":"anonymous:ip","used_tokens":0,"limit_tokens":100,"remaining_tokens":100,"window_seconds":86400,"bucket_seconds":3600,"retry_after_seconds":0}`
— 100 tokens per 24-hour window, bucketed hourly, keyed by IP. That body carries
`retry_after_seconds`, so the retry interval is discoverable without waiting for a
rejection.

The platform's public statistics record a `rate_limited_429` counter per model, so
`429` is a distinct, tracked status. A separate `timeouts` counter is kept apart
from `server_errors_5xx`, which means the platform distinguishes a slow upstream
from a failed one. `success_rate` is derived from all of them. Those counters are
the best available evidence of which classes actually occur, and they are quoted
in the rows below.

TRANSIENT OVERLOAD (bench it): `429` (the documented `rate_limited_429` counter;
the anonymous quota's `retry_after_seconds` gives the wait), plus the
`server_errors_5xx` and `timeouts` counters, which the statistics keep separate
from client errors — an upstream/provider fault, not a caller fault.

PERMANENT REJECTION (refuse it): `401` (verified by dated probe), the
`client_errors_4xx` class, and `422` (`HTTPValidationError` — a malformed request,
not an overload). Note that the anonymous token quota is *also* a rejection in
its effect: once `remaining_tokens` reads `0` the caller must wait for the hourly
bucket or the 24-hour window to roll, which is far longer than a backoff, and no
amount of retrying clears it.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | OK — the normal answer for inference, and for every public catalogue/statistics route. | Info | — | `https://api.llm7.io/openapi.json` (fetched 2026-12-14; `200` on `/v1/models`, `/public/v1/models`, `/public/v1/models/{slug}`, `/public/v1/statistics/*`, `/v1/videos/{task_id}`, `/healthz`, `/readyz`, `/ping`, `/metrics`) |
| `200` (quota body) | `GET /v1/usage/token-quota` answers `200` with `{"tier":"anonymous","public_label":"anonymous:ip","used_tokens":0,"limit_tokens":100,"remaining_tokens":100,"window_seconds":86400,"bucket_seconds":3600,"retry_after_seconds":0}`. | Info (the routing signal — a limit reported *before* any rejection) | Read `remaining_tokens` and `retry_after_seconds` before a call; do not spend the anonymous allowance on a bench that needs more than 100 tokens. | Dated probe 2026-12-14: `https://api.llm7.io/v1/usage/token-quota` (unauthenticated) |
| `200` (model statistics body) | Per-model failure counters, so an operator can classify without guessing: `client_errors_4xx`, `server_errors_5xx`, `timeouts`, `rate_limited_429`, `cancelled_requests`, `success_rate`, `latency_observations`, `latency_p50_ms`, `latency_p95_ms`, `ttft_observations`. | Info | Use these counters to pick a model; `server_errors_5xx` and `timeouts` are the transient family and `client_errors_4xx` the rejection family. | Dated probe 2026-12-14: `https://api.llm7.io/public/v1/models/statistics?sort=latency_p95&order=desc` |
| `202` | Accepted — the only documented non-200 success, on `POST /v1/email-verifications` and `POST /internal/email-verifications`. | Info | The verification is queued; poll/receive the code out of band. | `https://api.llm7.io/openapi.json` (fetched 2026-12-14; `202` on both email-verification create routes) |
| `401` | Unauthorized — verified by a dated unauthenticated probe: `GET https://api.llm7.io/v1/balance` without a credential returned `401 Unauthorized`. | Error (PERMANENT REJECTION) | Supply the credential. Note the asymmetry with the catalogue: the model list, statistics and quota routes are all keyless, while `/v1/balance` is not. | Dated probe 2026-12-14: `https://api.llm7.io/v1/balance` (unauthenticated) → `401` |
| `404` | Not Found — the OpenAPI documents no `404` response anywhere. | Error (PERMANENT REJECTION) — *inferred shape only* | Not established as a documented code; treat an unknown-model `404` as plausible but unverified (see "Not established"). | `https://api.llm7.io/openapi.json` (fetched 2026-12-14; no `404` in any `responses` block) |
| `422` | Unprocessable Entity — `HTTPValidationError`, the documented validation failure on nearly every parameterised route: `POST /internal/email-verifications`, `POST /internal/ip-bans`, `POST /v1/videos`, `GET /public/v1/models`, `GET /public/v1/models/{slug}`, `GET /public/v1/models/{slug}/history`, `GET /public/v1/models/{slug}/metrics`, `GET /public/v1/statistics/summary`, `GET /public/v1/model-comparisons/{left}/{right}`, `GET /internal/usage`, `GET /internal/balance/user`, `GET /v1/balance/topups`, `GET /v1/usage/token-quota`. | Error (PERMANENT REJECTION — a malformed request, not an overload) | Read `detail[].loc` to find the offending field; the platform is a validating proxy, so a bad parameter never reaches a model. | `https://api.llm7.io/openapi.json` (fetched 2026-12-14; `422` responses with `#/components/schemas/HTTPValidationError`) |
| `429` | Too Many Requests — the rate limit. The platform's own statistics record it as a distinct counter (`rate_limited_429`), and the quota endpoint publishes `retry_after_seconds` for it. | Error (TRANSIENT OVERLOAD — bench it, but against the quota body) | Wait the `retry_after_seconds` published in the quota body; the anonymous window is 24 hours with 1-hour buckets, so a burst can lock the caller out for the rest of a bucket rather than for seconds. | Dated probe 2026-12-14: `https://api.llm7.io/v1/usage/token-quota` · `https://api.llm7.io/public/v1/models/statistics` (counter `rate_limited_429`) |
| `4xx` (as a class) | `client_errors_4xx` — the platform's aggregate counter for the whole class, reported per model and per window (for example `requests_total: 1950069, client_errors_4xx: 6677` over 30 days). | Error (PERMANENT REJECTION class) | Treat these as caller faults; do not bench for them. | Dated probe 2026-12-14: `https://api.llm7.io/public/v1/statistics/summary` |
| `5xx` (as a class) | `server_errors_5xx` — the platform's aggregate counter, kept separate from `timeouts`. Over 30 days: `server_errors_5xx: 20166` against `timeouts: 2950` and `cancelled: 662`, `success_rate: 0.986`. | Error (TRANSIENT OVERLOAD class — the majority recorded failure) | Retry with backoff; this class dominates LLM7's recorded failures, so an agent loop must expect it. | Dated probe 2026-12-14: `https://api.llm7.io/public/v1/statistics/summary` |
| `timeout` (not an HTTP status) | The platform counts `timeouts` separately from `server_errors_5xx`, so a slow upstream is its own failure class, not a 5xx. | Warning/Error (TRANSIENT OVERLOAD) | Retry; a timeout is not evidence that the request was malformed. | Dated probe 2026-12-14: `https://api.llm7.io/public/v1/statistics/summary` |
| `cancelled` (not an HTTP status) | `cancelled_requests` / `cancelled` — a tracked class distinct from failures (662 over 30 days). | Info/Warning | Usually the caller's own abandonment; not a bench signal. | Dated probe 2026-12-14: `https://api.llm7.io/public/v1/statistics/summary` |

## Not established

- **Any status-code table published by LLM7 as prose.** The site at `https://llm7.io` is a client-rendered application; `https://llm7.io/docs` and `https://llm7.io/pricing` both return `404`, and the homepage HTML carries no documentation text. Checked: `https://llm7.io/`, `https://llm7.io/docs`, `https://llm7.io/api`, `https://llm7.io/pricing` (all fetched 2026-12-14).
- **A verbatim error body for `429`, or any header (`Retry-After`, `X-RateLimit-*`) on the inference path.** The quota body publishes `retry_after_seconds`; no page or spec states whether the inference `429` also carries a header. Checked: `https://api.llm7.io/openapi.json` and the probe routes above (2026-12-14).
- **Whether inference itself answers keyless.** `/v1/models`, `/public/v1/models*`, `/public/v1/statistics/*` and `/v1/usage/token-quota` are all keyless (probed 2026-12-14); `/v1/balance` is not (`401`). Nothing documents which key, if any, `POST /v1/chat/completions` requires, and the anonymous quota is a *token* allowance that a probe would consume. Checked: the routes listed above plus `https://api.llm7.io/openapi.json` (its `Proxy` catch-all covers `/{path}` with no security scheme declared). The workspace note "probe:200 with no auth. Free, no key." in `rust/docs/providers/LLM7/README.md` and `rust/configs/providers.100.md` refers to a route probe, and is consistent with the keyless catalogue; it is not re-verified here for an inference call.
- **Any documented `400`, `403`, `413` or `5xx` code.** The OpenAPI declares none; `403` in particular is absent even though the spec contains IP-ban and email-ban routes, so a ban is more likely to surface as `429` or `401` than as `403`. Checked: `https://api.llm7.io/openapi.json` (every `responses` block read).
- **The tier names and numeric limits for the non-anonymous tiers.** The quota endpoint reports `"tier": "anonymous"`, so other tiers exist, but no numeric limits for any of them are published. Checked: `https://api.llm7.io/v1/usage/token-quota` (anonymous) and `/openapi.json`.
- **What raises an anonymous caller out of the 100-token window.** The OpenAPI documents an email-verification flow with Turnstile tokens and a `/v1/balance` route with top-ups, and an internal `SubscriptionRenewalRequest` carrying `allowance_usd` (default `12.00`) — but no page states how a verified email maps to a quota. Checked: `https://api.llm7.io/openapi.json` (`/v1/email-verifications*`, `/internal/subscriptions/renewal`, `/v1/balance`).
- **Whether the model-level `tier` field (`"pro"`, `"turbo"`) is a *caller* tier or a *model* tier.** The catalogue reports `tier` per model while the quota endpoint reports the caller's own `tier`; the two are separate namespaces in the two payloads and neither page explains the relationship. Checked: `https://api.llm7.io/v1/models` (per-model `tier`) and `https://api.llm7.io/v1/usage/token-quota` (caller `tier`).
- **Streaming in-stream error events, HTTP timeouts, pagination cursors on the inference path, and any idempotency key.** None are documented. Checked: `https://api.llm7.io/openapi.json` (all paths and components read) and the probe routes above.
- **Whether a `429` is charged.** Nothing is documented about charging on the inference path; the `usage_based_only` flag on models concerns pricing mode, not failure charging. Checked: `/v1/models` and `/public/v1/models/{slug}` payloads.