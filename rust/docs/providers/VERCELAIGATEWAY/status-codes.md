# VERCELAIGATEWAY — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Vercel's AI Gateway documents its status surface as a **status + `type` + `message`
triple**, not as a bare code. The FAQ's opening instruction is explicit: "Match
the response status, type, and message to its cause. A `403` has several possible
causes, so check the error message before choosing a resolution." That is not a
courtesy — a single `403` on this platform can mean a missing payment method, a
non-free-tier model, a team allowlist block, or an unavailable regional endpoint.

**TRANSIENT OVERLOAD — bench it:** `429` ("A `429` response is not a failure of
your request. The same request can succeed later without changes, so retry it
rather than editing it."), plus the upstream `5xx` family that arrives inside
`providerAttempts` with a `statusCode` field. A `429` "on either tier may come
from the upstream provider rather than from AI Gateway", but "Whether a `429`
comes from AI Gateway or the provider, the retry behavior below is the same."

**PERMANENT REJECTION — refuse it:** `400`, `401`, `403`, `404`, and a `402` whose
`type` is not the budget case. There is no `Retry-After` documented for any of
them.

**The ambiguous one:** `402`. Two very different bodies share it. "A `402` whose
`type` is not `quota_for_entity_exceeded`" is "the team does not have a positive
credit balance" — add credits. "A `402` with `quota_for_entity_exceeded`" is a
spent budget — "Wait for the budget to refresh or raise its limit." One is a
top-up, the other is a clock. Read `error.type` before deciding which.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success — "the response comes from the first successful model/provider combination" | Info | Read `providerMetadata.gateway.routing.finalProvider` (or `modelAttempts`) to know which model and provider actually served it; "The Python beta can omit routing details from its normalized message metadata. To confirm which model served a request, inspect the raw AI Gateway response or the request logs" | `https://vercel.com/docs/ai-gateway/models-and-providers/model-fallbacks.md#how-failover-works`; `.../provider-filtering-and-ordering.md#provider-metadata-output` (fetched 2026-12-14) |
| `400` | Bad Request — a rejected conditional decision-fallback object: "AI Gateway rejects a conditional object with a `400` error on any other request type, and when the conditional object names the primary model itself" | Error (PERMANENT REJECTION) | Use a conditional object only on a decision request, and never name the primary model as its own fallback | `https://vercel.com/docs/ai-gateway/models-and-providers/model-fallbacks.md#using-the-models-option` (fetched 2026-12-14) |
| `401` | Unauthorized — "The API key or OIDC token is missing, invalid, or revoked" | Error (PERMANENT REJECTION) | "Export a current AI Gateway key and retry" | `https://vercel.com/docs/ai-gateway/faq.md#why-did-my-ai-gateway-request-fail` (fetched 2026-12-14) |
| `401` | Unauthorized — a credential that exists but is wrong: `{"error":{"message":"Authentication failed. Check that your Vercel credential is valid and has access to AI Gateway.","type":"authentication_error"}}` | Error (PERMANENT REJECTION) | The message names both failure modes — invalid credential **and** no AI Gateway access — so check the key's team scope, not only its value | probe 2026-12-14, `POST /v1/chat/completions` with a malformed bearer token |
| `401` | Unauthorized — a malformed request body is *not* the cause here: with no `Authorization` header at all the body is `{"error":{"message":"Missing Authorization header","type":"authentication_error"}}` | Error (PERMANENT REJECTION) | Send `Authorization: Bearer $AI_GATEWAY_API_KEY` | probe 2026-12-14, `GET /v1/credits`, `POST /v1/chat/completions`, `GET /v1/generation` — all three answer identically |
| `402` | Payment Required, credit balance — "A `402` whose `type` is not `quota_for_entity_exceeded`: The team does not have a positive credit balance. Every request needs one, including BYOK requests" | Error (PERMANENT REJECTION) | "Add AI Gateway Credits" | `https://vercel.com/docs/ai-gateway/faq.md` (fetched 2026-12-14) |
| `402` | Payment Required, quota exceeded — "A `402` with `quota_for_entity_exceeded`: A team, project, API key, or user budget has reached its limit" | Error (PERMANENT REJECTION of this attempt; clears on the budget's window) | "Wait for the budget to refresh or raise its limit". `error.message` names the scope and the figures, e.g. "Project budget exceeded. Current spend: $200.00, limit: $200.00…" — so the caller can compute the reset from the refresh period (daily midnight UTC, weekly Monday midnight UTC, monthly the first midnight UTC, `none` never) | `https://vercel.com/docs/ai-gateway/faq.md`; `https://vercel.com/docs/ai-gateway/observability-and-spend/budgets.md#when-a-budget-is-exceeded` (fetched 2026-12-14) |
| `403` | Forbidden, verification — "`403` with `customer_verification_required`: The team must add a valid payment method before using free credits" | Error (PERMANENT REJECTION) | "Add a payment method from the link in the error response" — the remedy is inside the body | `https://vercel.com/docs/ai-gateway/faq.md` (fetched 2026-12-14) |
| `403` | Forbidden, free tier — "`403` whose message names the free tier: The model is not in the free-tier subset and requires purchased credits" | Error (PERMANENT REJECTION) | "Choose a free-tier model or add AI Gateway Credits" | `https://vercel.com/docs/ai-gateway/faq.md` (fetched 2026-12-14) |
| `403` | Forbidden, allowlist — "`403` whose message names team restrictions: A model or provider allowlist blocks the request" | Error (PERMANENT REJECTION) | "Choose an allowed model, or ask a team owner to update the allowlist" | `https://vercel.com/docs/ai-gateway/faq.md` (fetched 2026-12-14) |
| `403` | Forbidden, regional endpoint on an ineligible plan — "Hobby teams and teams on a Pro trial can't use regional endpoints, and their requests to one fail with HTTP 403" | Error (PERMANENT REJECTION) | "To stop the charge, send requests to `https://ai-gateway.vercel.sh`" | `https://vercel.com/docs/ai-gateway/pricing.md#regional-hosting` (fetched 2026-12-14) |
| `404` | Not Found — `{"error":{"message":"The requested resource was not found: /v1/nonexistent-route-xyz","type":"not_found_error","param":null,"code":"not_found_error"}}` | Error (PERMANENT REJECTION) | Fix the path; note the body carries both `type` and a duplicate `code`, plus `param: null` | probe 2026-12-14, `GET /v1/nonexistent-route-xyz` |
| `404` | Not Found — an `only` filter that matches nothing: "If none of the specified providers are available for the model, the request fails with an error indicating the allowed providers" | Error (PERMANENT REJECTION) | Widen `only`, or use `order` instead — "The `only` filter removes every provider you don't list. If the providers you list are down, rate limited, or out of capacity, the request fails instead of falling back to another provider" | `https://vercel.com/docs/ai-gateway/models-and-providers/provider-filtering-and-ordering.md#restrict-providers-with-the-only-filter` (fetched 2026-12-14) |
| `429` | Too Many Requests — "An AI Gateway or upstream provider rate limit was exceeded" | Error (**TRANSIENT OVERLOAD**) | "Retry after a short wait. The paid tier removes the free tier's rate limits." The gateway's own body is `{"error":{"message":"Rate limit exceeded","type":"rate_limit_exceeded"}}`; "A provider's `429` can carry that provider's own error body instead of the AI Gateway error shape" | `https://vercel.com/docs/ai-gateway/rate-limits.md#when-a-request-exceeds-a-limit`; `https://vercel.com/docs/ai-gateway/faq.md` (fetched 2026-12-14) |
| `429` | Too Many Requests — budget writes: "you can make up to 1,000 budget changes per hour per user and 2,000 per hour per team. Past that, requests return `429` until the window resets" | Error (TRANSIENT OVERLOAD — window-bounded) | Wait for the hour window; this is a management-plane limit, not an inference one | `https://vercel.com/docs/ai-gateway/observability-and-spend/budgets.md#add-or-change-an-api-key-budget` (fetched 2026-12-14) |
| `5xx` (upstream) | Provider-side failure surfaced inside the routing metadata rather than as the response status — the documented `modelAttempts` example shows two provider attempts each with `"statusCode": 503` and `"error": "Service temporarily unavailable"`, then a successful `statusCode: 200` attempt | Error (TRANSIENT OVERLOAD, usually invisible to the caller) | None when failover succeeds: "AI Gateway retries a failed request across the model's other eligible providers". When it does not, the last provider's status and error reach the caller | `https://vercel.com/docs/ai-gateway/models-and-providers/model-fallbacks.md#how-failover-works`; `https://vercel.com/docs/ai-gateway/faq.md#what-happens-when-a-provider-has-an-outage` (fetched 2026-12-14) |

## Statuses that are not the response status

Three cases where a status code exists but is not on the HTTP line the caller
reads:

1. **A budget rejection can surface as an SDK class, not a status.** "SDK error
   classes can differ from the HTTP status. A budget rejection can surface as
   `GatewayInternalServerError` in AI SDK 7 or `ProviderInternalServerError` in
   the Python beta. Check the quota details before retrying." A caller that maps
   SDK class to retry policy will retry a permanent rejection. Evidence:
   `https://vercel.com/docs/ai-gateway/observability-and-spend/budgets.md#when-a-budget-is-exceeded`.
2. **Per-provider attempt statuses live in `providerAttempts[].statusCode`**, and
   a failed BYOK attempt can precede a successful system-credential attempt for
   the same model and provider (`error: "Unauthorized"`, then `success: true`).
   Evidence:
   `https://vercel.com/docs/ai-gateway/models-and-providers/provider-filtering-and-ordering.md#provider-metadata-output`.
3. **`retry-after` is a header, not a body field**, and it is optional: "Some
   `429` responses include a `retry-after` header with the number of seconds to
   wait. Honor it when it is present." Evidence:
   `https://vercel.com/docs/ai-gateway/rate-limits.md#when-a-request-exceeds-a-limit`.

## Dated probes (2026-12-14, unauthenticated, this workspace)

| Probe | Result |
| - | - |
| `GET https://ai-gateway.vercel.sh/v1/models` | `200`, 611,148 bytes, 534 model entries |
| `GET https://ai-gateway.vercel.sh/v1/credits` | `401` — `{"error":{"message":"Missing Authorization header","type":"authentication_error"}}` |
| `POST /v1/chat/completions` with no `Authorization` header | `401` — `{"error":{"message":"Missing Authorization header","type":"authentication_error"}}` |
| `POST /v1/chat/completions` with `Authorization: Bearer vck_bogus…` | `401` — `{"error":{"message":"Authentication failed. Check that your Vercel credential is valid and has access to AI Gateway.","type":"authentication_error"}}` |
| `GET /v1/models/openai/gpt-4o/endpoints` | `200` |
| `GET /v1/nonexistent-route-xyz` | `404` — `{"error":{"message":"The requested resource was not found: /v1/nonexistent-route-xyz","type":"not_found_error","param":null,"code":"not_found_error"}}` |
| `GET /v1/generation` | `401` — `{"error":{"message":"Missing Authorization header","type":"authentication_error"}}` |

Every probe above returned `HTTP/2`. Probes captured 2026-12-14 with `curl` from
this workspace; no API key was used.

## Not established

- **A complete status-code catalogue.** Vercel publishes no page enumerating its
  status codes the way OpenRouter or Groq do. The rows above are assembled from
  the FAQ's error table, the rate-limits page, the budgets page, the fallbacks
  page, the pricing page and the probes. Checked:
  `https://vercel.com/docs/ai-gateway/faq.md`,
  `https://vercel.com/docs/ai-gateway/rate-limits.md`,
  `https://vercel.com/docs/ai-gateway/observability-and-spend/budgets.md`,
  `https://vercel.com/docs/ai-gateway/models-and-providers/model-fallbacks.md`,
  `https://vercel.com/docs/ai-gateway/models-and-providers/provider-filtering-and-ordering.md`,
  `https://vercel.com/docs/ai-gateway/pricing.md`,
  `https://vercel.com/docs/ai-gateway/models-and-providers/automatic-caching.md`,
  and `https://vercel.com/docs/ai-gateway.md`.
- **Any status code for a mid-stream failure.** No AI Gateway page describes an
  SSE error event, an in-stream error envelope, or what happens when a provider
  dies after the first token. The fallback page is explicit that failover is
  per-model and per-provider before the response, and says nothing about after a
  token. Checked: the model-fallbacks, provider-filtering-and-ordering, and
  rate-limits pages, plus the AI Gateway overview.
- **A verbatim `429` capture.** The body shape is documented; a live one needs an
  exhausted free-tier or provider limit. Checked: the rate-limits page, which
  prints the shape rather than a capture.
- **Which HTTP status a provider's own outage reaches the caller with** once all
  providers for all models in the chain have failed. The documented example shows
  `503` inside `providerAttempts`, but the terminal status of a fully-failed
  request is not stated. Checked: the model-fallbacks page.
- **Whether a `429` from AI Gateway itself carries `X-RateLimit-*` headers, or
  only `retry-after`.** Only `retry-after` is named. Checked: the rate-limits
  page in full.
- **`408`, `412`, `413`, `422`, `502`, `503`, `504` as AI Gateway's own statuses.**
  None appears in any AI Gateway page. The only `503` on record is the one inside
  the `modelAttempts` example. Checked: the same eight pages listed above.
- **Any documented idempotency key or request-deduplication header** for
  inference. Checked: the authentication, model-fallbacks, provider-ordering,
  caching and FAQ pages — no `Idempotency-Key` or equivalent is named anywhere.
- **The numbers behind "lower limit per model" on the free tier.** "Limits can
  change, so this page describes behavior rather than fixed numbers." Checked:
  `https://vercel.com/docs/ai-gateway/rate-limits.md`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.