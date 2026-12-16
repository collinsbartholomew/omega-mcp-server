# VERCELAIGATEWAY — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Vercel's error envelope is `{"error":{"message":"…","type":"…"}}`, and on a `404`
it also carries `param` and a duplicated `code`. The messages are unusually
self-describing: the 403 family is disambiguated *by the message*, not by the type,
and the quota 402s embed the scope, the current spend, the limit and a dashboard
link in one sentence. That makes them reliable recognition targets — and it makes
the two 401s the important pair, because they differ in wording and mean
different things.

Every quoted string below is verbatim from Vercel's documentation or from a dated
probe in this workspace.

## Envelope shapes

```json
{ "error": { "message": "Rate limit exceeded", "type": "rate_limit_exceeded" } }
```

```json
{
  "error": {
    "message": "Project budget exceeded. Current spend: $200.00, limit: $200.00. Team owners can edit this budget in AI Gateway Budgets & Spend (https://vercel.com/d?to=%2F%5Bteam%5D%2F%7E%2Fai-gateway%2Fbudgets%3Fdimension%3Dproject&title=AI+Gateway+Budgets+%26+Spend).",
    "type": "quota_for_entity_exceeded"
  }
}
```

Evidence: `https://vercel.com/docs/ai-gateway/rate-limits.md#when-a-request-exceeds-a-limit`
and `https://vercel.com/docs/ai-gateway/observability-and-spend/budgets.md#when-a-budget-is-exceeded`
(fetched 2026-12-14).

## Authentication errors

| Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `Missing Authorization header` | No credential was sent at all | Send `Authorization: Bearer $AI_GATEWAY_API_KEY` | probe 2026-12-14; also `https://vercel.com/docs/ai-gateway/authentication-and-byok.md` |
| `401` | `Authentication failed. Check that your Vercel credential is valid and has access to AI Gateway.` | A credential was sent and was refused — the message names two distinct causes, an invalid credential **or** a valid credential without AI Gateway access | Re-export the key, and check the key's team scope and purpose (`purpose` must be `ai-gateway`) | probe 2026-12-14, `POST /v1/chat/completions` with a malformed bearer |

## Rate limit

| Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` | `Rate limit exceeded` with `type": "rate_limit_exceeded"` | "An AI Gateway or upstream provider rate limit was exceeded" | "Retry after a short wait. The paid tier removes the free tier's rate limits." If the body is *not* this shape, it is the provider's own 429 | `https://vercel.com/docs/ai-gateway/rate-limits.md#when-a-request-exceeds-a-limit` (fetched 2026-12-14); `https://vercel.com/docs/ai-gateway/faq.md` |
| `429` | (header, not a body field) `retry-after` — "either a number of seconds or an HTTP date" | The wait the server is asking for | Parse it defensively: the documented parser falls through to exponential backoff on anything unparseable, "so a malformed header can't collapse the wait to zero and turn the loop into a burst of requests" | `https://vercel.com/docs/ai-gateway/rate-limits.md#retry-a-rate-limited-request` (fetched 2026-12-14) |

## Budget and credit errors

| Status | Message (verbatim, template) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `402` | `Project budget exceeded. Current spend: $200.00, limit: $200.00. Team owners can edit this budget in AI Gateway Budgets & Spend (<dashboard link>).` — `type: quota_for_entity_exceeded` | "A team, project, API key, or user budget has reached its limit" | "Wait for the budget to refresh or raise its limit." The scope is named in the message, so the same wording appears for team, project, API key and user with that noun swapped | `https://vercel.com/docs/ai-gateway/observability-and-spend/budgets.md#when-a-budget-is-exceeded` (fetched 2026-12-14) |
| `402` | `API key budget exceeded. Current spend: $10.00, limit: $10.00. Team owners can edit this budget in AI Gateway Budgets & Spend (<dashboard link>).` — `type: quota_for_entity_exceeded` | The key-scoped budget is spent | Raise the key's budget; the re-added budget "doesn't reset its spend", so "raise `limitAmount` by the amount you want to allow instead" | same |
| `402` | (no verbatim text published) — the FAQ distinguishes it only by type: "A `402` whose `type` is not `quota_for_entity_exceeded`: The team does not have a positive credit balance. Every request needs one, including BYOK requests" | A non-positive credit balance | "Add AI Gateway Credits" | `https://vercel.com/docs/ai-gateway/faq.md#why-did-my-ai-gateway-request-fail` (fetched 2026-12-14) |
| `403` | (no verbatim text published) — `403` with `customer_verification_required` | "The team must add a valid payment method before using free credits" | "Add a payment method from the link in the error response" — the remedy link is in the body | same |
| `403` | (no verbatim text published, described by what the message names) — "a `403` whose message names the free tier" | "The model is not in the free-tier subset and requires purchased credits" | "Choose a free-tier model or add AI Gateway Credits" | same |
| `403` | (no verbatim text published, described by what the message names) — "a `403` whose message names team restrictions" | "A model or provider allowlist blocks the request" | "Choose an allowed model, or ask a team owner to update the allowlist" | same |
| `403` | (no verbatim text) — "Hobby teams and teams on a Pro trial can't use regional endpoints, and their requests to one fail with HTTP 403" | The team's plan cannot use `eu.ai-gateway.vercel.sh` / `us.ai-gateway.vercel.sh` | "To stop the charge, send requests to `https://ai-gateway.vercel.sh`" | `https://vercel.com/docs/ai-gateway/pricing.md#regional-hosting` (fetched 2026-12-14) |

## Routing metadata: the messages that are not errors

Two non-error strings live in `providerAttempts[]` and are worth recognising,
because they show up in a *successful* response:

```json
"providerAttempts": [
  { "provider": "vertex",   "credentialType": "system", "success": false,
    "error": "Service temporarily unavailable",
    "startTime": 1754639042520, "endTime": 1754639058200, "statusCode": 503 },
  { "provider": "google",   "credentialType": "system", "success": false,
    "error": "Service temporarily unavailable",
    "startTime": 1754639058200, "endTime": 1754639058484, "statusCode": 503 }
]
```

```json
"providerAttempts": [
  { "provider": "novita", "credentialType": "byok",   "success": false,
    "error": "Unauthorized",
    "startTime": 1754639042520, "endTime": 1754639042710 },
  { "provider": "novita", "credentialType": "system", "success": true,
    "startTime": 1754639042710, "endTime": 1754639043353 }
]
```

`Service temporarily unavailable` and `Unauthorized` are recorded per attempt
while the request as a whole succeeds — `Unauthorized` here specifically means a
BYOK credential failed and the request fell back to Vercel's keys. Evidence:
`https://vercel.com/docs/ai-gateway/models-and-providers/model-fallbacks.md#example-provider-metadata-with-model-fallbacks`
and `https://vercel.com/docs/ai-gateway/models-and-providers/provider-filtering-and-ordering.md#provider-metadata-output`
(fetched 2026-12-14).

The non-error warning shape, for an ignored advisory field:

```json
{
  "provider_metadata": {
    "gateway": {
      "warnings": [
        { "type": "unsupported", "feature": "cache_ttl",
          "details": "Unsupported cache_ttl; the hint was ignored." }
      ]
    }
  }
}
```

"For streaming requests, the warning appears on the terminal `response.completed`
or `response.incomplete` event." Evidence:
`https://vercel.com/docs/ai-gateway/models-and-providers/automatic-caching.md#cache-lifetime`
(fetched 2026-12-14).

## SDK-level messages that do not match the HTTP status

"SDK error classes can differ from the HTTP status. A budget rejection can
surface as `GatewayInternalServerError` in AI SDK 7 or
`ProviderInternalServerError` in the Python beta. Check the quota details before
retrying."

| Status | SDK message / class | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `402` (quota) | `GatewayInternalServerError` (AI SDK 7) / `ProviderInternalServerError` (Python beta) | A budget rejection wearing a server-error class | Do not retry on the class alone; inspect the quota fields first | `https://vercel.com/docs/ai-gateway/observability-and-spend/budgets.md#when-a-budget-is-exceeded` (fetched 2026-12-14) |
| `429` | (AI SDK) automatic retry with exponential backoff, `maxRetries` defaulting to `2` | The SDK retries before the caller sees anything | Nothing; the wait is already applied | `https://vercel.com/docs/ai-gateway/rate-limits.md#retry-a-rate-limited-request` (fetched 2026-12-14) |

## Probe-captured bodies (2026-12-14, this workspace, no API key)

| Probe | Status and body |
| - | - |
| `GET /v1/credits` | `401` — `{"error":{"message":"Missing Authorization header","type":"authentication_error"}}` |
| `POST /v1/chat/completions`, no `Authorization` | `401` — `{"error":{"message":"Missing Authorization header","type":"authentication_error"}}` |
| `POST /v1/chat/completions`, `Bearer vck_bogus0000…` | `401` — `{"error":{"message":"Authentication failed. Check that your Vercel credential is valid and has access to AI Gateway.","type":"authentication_error"}}` |
| `GET /v1/generation` | `401` — `{"error":{"message":"Missing Authorization header","type":"authentication_error"}}` |
| `GET /v1/nonexistent-route-xyz` | `404` — `{"error":{"message":"The requested resource was not found: /v1/nonexistent-route-xyz","type":"not_found_error","param":null,"code":"not_found_error"}}` |

## Not established

- **A verbatim capture of any limited-path message.** Every 429, 402 and 403 body
  above is the documentation's example or shape, not a capture, because each needs
  a key with an exhausted limit or a blocked team. Checked: the rate-limits,
  budgets and FAQ pages — all print shapes rather than captures.
- **The verbatim text of the free-tier, allowlist, and `customer_verification_required`
  403s.** The FAQ describes them by what the message *names*, and quotes none of
  them. Checked: `https://vercel.com/docs/ai-gateway/faq.md#why-did-my-ai-gateway-request-fail`.
- **The verbatim text of the `only`-filter failure.** "the request fails with an
  error indicating the allowed providers" — the wording is not printed. Checked:
  `https://vercel.com/docs/ai-gateway/models-and-providers/provider-filtering-and-ordering.md#restrict-providers-with-the-only-filter`.
- **The verbatim text of the conditional-fallback `400`.** Same — "rejects a
  conditional object with a `400` error", without the message. Checked:
  `https://vercel.com/docs/ai-gateway/models-and-providers/model-fallbacks.md#using-the-models-option`.
- **Any in-stream error message.** Nothing in the AI Gateway docs describes an SSE
  error event or its text. Checked: the model-fallbacks,
  provider-filtering-and-ordering, rate-limits and automatic-caching pages.
- **Any provider-specific 429 body, or a list of which providers use which
  shape.** "A provider's `429` can carry that provider's own error body instead of
  the AI Gateway error shape" is the whole statement. Checked: the rate-limits
  page.
- **A message for a request rejected by a `has` model filter** (the capability
  filter, as distinct from the provider `only` filter). Checked:
  `https://vercel.com/docs/ai-gateway/models-and-providers/model-filtering.md`
  — that page is referenced but its own error text was not retrieved, so it is
  recorded here rather than assumed.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.