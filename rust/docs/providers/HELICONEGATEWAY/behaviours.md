# HELICONEGATEWAY — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

Helicone's AI Gateway is unusual in this folder set in that it documents **no
platform-level rate limit for the caller at all**. Its overview advertises "No
Rate Limits — Skip provider tier restrictions - use credits with 0% markup", and
the routing page claims that with credits "you avoid provider rate limits". What
it documents instead is a rate-limit system the *caller* imposes on its own
traffic, expressed as a header. That is the inverse of the usual shape, and it
means a bench against this gateway measures Helicone's customer-defined ceiling,
not Helicone's own.

The second structural fact: **helicone retries and helicone fails over on
different code sets.** Retries cover `429, 500, 502, 503, 504` and exclude "4xx
except 429". Failover covers `429, 401, 400, 408, 500+`. A `401` is not retried
but *is* failed over; a `502` is retried but is not named as a failover trigger
(though it falls inside `500+`). Both are on by default where they are on by
default, and the docs give an explicit preference: "If you're using the AI
Gateway, automatic failover is usually better than retries."

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Base URL | `https://ai-gateway.helicone.ai` (the docs' cURL examples omit `/v1`; the folder README records `/v1` as the probed base) | Two base-URL spellings appear in the docs; both work against the same host | `https://docs.helicone.ai/gateway/overview.md#quick-example`; `https://docs.helicone.ai/features/advanced-usage/retries.md#quick-start` (fetched 2026-12-14) |
| Endpoint shape | "Helicone AI Gateway provides a unified API for 100+ LLM providers through the OpenAI SDK format." Requests are translated per provider: "Helicone converts your request to the correct provider format (Anthropic, Google, etc.)" | One wire format in, many out | `https://docs.helicone.ai/gateway/overview.md#how-it-works` (fetched 2026-12-14) |
| Platform rate limits for the caller | None documented. The overview's feature card says "No Rate Limits — Skip provider tier restrictions - use credits with 0% markup"; the routing page says credits let you "avoid provider rate limits" | There is no Helicone-side ceiling to respect; the only limits that apply are the provider's and the caller's own policy | `https://docs.helicone.ai/gateway/overview.md#why-use-ai-gateway`; `https://docs.helicone.ai/gateway/provider-routing.md` (fetched 2026-12-14) |
| Caller-configured rate limits — the header | `Helicone-RateLimit-Policy: "[quota];w=[time_window];u=[unit];s=[segment]"`. `quota` is required and is "Maximum number of requests (or cost in cents) allowed within the time window"; `w` is required, "Time window in seconds. Minimum is 60 seconds"; `u` is `request` (default) or `cents`; `s` is `user`, a custom property name, or omitted for global | The caller sets the ceiling, per request, and it can be cost-based | `https://docs.helicone.ai/features/advanced-usage/custom-rate-limits.md#configuration-reference` (fetched 2026-12-14) |
| Rate-limit scopes | Three: **Global** ("Applies the same limit across all requests using your API key"), **Per-User** ("Applies separate limits for each user ID", requires `Helicone-User-Id`), **Per-Property** ("Applies separate limits for each custom property value", requires e.g. `Helicone-Property-Organization`) | Scoping is by header, not by key | same |
| Rate-limit header format origin | "This header format follows the IETF standard for rate limit headers (except for our custom segment field)" | A caller familiar with the draft standard can read it | same |
| Rate-limit response headers | `Helicone-RateLimit-Limit` ("the request/cost quota allowed in the time window"), `Helicone-RateLimit-Policy` ("the active rate limit policy"), `Helicone-RateLimit-Remaining` ("the remaining quota in the time window") — returned only "If your rate limit policy is **active**" | Three headers, all optional, all describing the caller's own policy | `https://docs.helicone.ai/features/advanced-usage/custom-rate-limits.md#extracting-rate-limit-response-headers` (fetched 2026-12-14) |
| Rate limits and provider policy | "Each model provider has their own rate limit for your key. Helicone's rate limit is bounded by your provider's policy." | The caller's policy is a floor under the provider's ceiling, not a replacement | same |
| Token-based limiting | Not available: "**Token-based rate limiting** - Limit by number of tokens instead of just request count or cost" is listed under Coming Soon | No TPM-style limit is possible today | same |
| Multiple policies | Not available: "**Multiple rate limit policies** - Apply multiple rate limiting criteria to a single request (e.g., limit by both request count AND cost simultaneously)" — Coming Soon | One policy per request | same |
| Rate-limit latency cost | "Using rate limits adds a small amount of latency to your requests. This feature is deployed with Cloudflare's key-value data store… The latency add-on is minimal compared to multi-second OpenAI requests." | Enabling the feature costs a little latency | same |
| Retries — the switch | `Helicone-Retry-Enabled: true` | Retries are opt-in per request | `https://docs.helicone.ai/features/advanced-usage/retries.md#quick-start` (fetched 2026-12-14) |
| Retries — default backoff | "Helicone uses **exponential backoff**… Starts with a short delay (default 1 second), Doubles the wait time after each failed attempt, Caps the maximum wait time (default 10 seconds)… Example: With default settings, retries happen at: 1s → 2s → 4s → 8s → 10s" | A published, fixed schedule | same |
| Retries — the four knobs | `Helicone-Retry-Num` (default `5`, "Set to "0" to disable retries for specific requests"), `Helicone-Retry-Factor` (default `2`), `Helicone-Retry-Min-Timeout` (default `1000` ms), `Helicone-Retry-Max-Timeout` (default `10000` ms). "All header values must be strings. Numbers should be quoted" | Four tunables, all strings | `https://docs.helicone.ai/features/advanced-usage/retries.md#configuration` (fetched 2026-12-14) |
| Retries — trigger codes | `429`, `500`, `502`, `503`, `504` — "Requests that fail with client errors (4xx except 429) are not retried, as these typically indicate issues with the request itself." | The retryable set is exactly the transient set | `https://docs.helicone.ai/features/advanced-usage/retries.md#retry-triggers` (fetched 2026-12-14) |
| Retries vs failover — the stated preference | "If you're using the AI Gateway, automatic failover is usually better than retries. However, retries are ideal when you **must** use a specific provider endpoint (e.g., EU-hosted models for compliance, fine-tuned models, or region-specific deployments)." | Two mechanisms with a documented division of labour | same |
| Retries — per-attempt logging | "Each retry attempt is logged separately in Helicone, allowing you to track retry patterns and success rates." | Retry visibility is a first-class feature | same |
| Failover — default behaviour | "Zero configuration required… The gateway automatically: Finds all providers offering this model, Routes to the cheapest available provider, Fails over instantly if a provider has issues… Your request succeeds even when providers fail." | Failover is on with no setup | `https://docs.helicone.ai/gateway/provider-routing.md#using-provider-routing` (fetched 2026-12-14) |
| Routing priority | "1. Your provider keys (BYOK) if configured 2. Helicone's managed keys (credits) - automatic fallback at 0% markup" | BYOK is always attempted before credits | `https://docs.helicone.ai/gateway/provider-routing.md#how-it-works` (fetched 2026-12-14) |
| Provider selection | "**Selection:** Routes to the cheapest provider first. Equal-cost providers are load balanced." | Cost is the primary selector, load balancing the tiebreak | same |
| Failover triggers | `429` "Rate limit errors", `401` "Authentication errors", `400` "Context length errors", `408` "Timeout errors", `500+` "Server errors" | A distinct, wider set than the retry triggers | `https://docs.helicone.ai/gateway/provider-routing.md#failover-triggers` (fetched 2026-12-14) |
| Model registry | "The gateway uses the Model Registry to find all providers supporting your requested model, then applies smart routing" | The registry is the source of provider candidates | same |
| Billing-method fallback | "The AI Gateway supports two billing methods: Pass-Through Billing (PTB) — Pay-as-you-go with Helicone credits. Simple, no provider account needed. Bring Your Own Keys (BYOK) — Use your own provider API keys. You're billed directly by the provider. **Automatic Fallback**: When you configure both methods, the gateway tries PTB first. If it fails (e.g., insufficient credits), it automatically falls back to BYOK." | A second, orthogonal failover axis: billing method | `https://docs.helicone.ai/gateway/concepts/error-handling.md#how-fallback-works` (fetched 2026-12-14) |
| Which error wins | "the gateway returns the **most actionable error**" in the order 403 → 401 → 400 → 500 → 429, with the rationale "If you configured BYOK, errors from your provider keys (401, 500) are more actionable than PTB's "insufficient credits" (429). You chose BYOK for a reason!" | The reported status depends on the caller's configuration, not only on the failure | `https://docs.helicone.ai/gateway/concepts/error-handling.md#priority-order` (fetched 2026-12-14) |
| Model id — provider pinning | `model: "gpt-4o-mini/openai"` — "Only route through OpenAI… The gateway only attempts this provider. No automatic failover to other providers." | A suffix removes failover | `https://docs.helicone.ai/gateway/provider-routing.md#lock-to-specific-provider` (fetched 2026-12-14) |
| Model id — own deployment | `model: "gpt-4o-mini/azure/clm1a2b3c"` — "Target a specific deployment you've configured in Provider Settings… Requests only go through your configured deployment. The deployment ID (CUID) is shown in your Provider Settings." | Two levels of pinning: provider, then deployment | same |
| Model id — manual fallback chain | `model: "gpt-4o-mini/azure,gpt-4o-mini/openai,gpt-4o-mini"` — "Gateway tries each provider in the exact order you specify." | An ordered chain replaces the cheapest-first selection | same |
| Model id — exclusion | `model: "!openai,gpt-4o-mini"` — "The gateway tries all available providers except those you've excluded. Exclude multiple providers with commas: `"!openai,!anthropic,gpt-4o-mini"`." | A negative filter, comma-separated | same |
| Unknown models | "The gateway forwards **any** model/provider combination, even models not yet in our registry. Unknown models only route through your BYOK deployments." | An unregistered model is not rejected — it just loses the credits path | same |
| BYOK priority and fallback | "Your keys are always tried first, then Helicone's managed keys as fallback. This gives you control over provider accounts while maintaining reliability." | BYOK is a preference with a safety net | `https://docs.helicone.ai/gateway/provider-routing.md#bring-your-own-keys-byok` (fetched 2026-12-14) |
| Markup | "0% markup" on credits: "You pay exactly what providers charge (0% markup) and avoid provider rate limits." | Cost parity with the provider | `https://docs.helicone.ai/gateway/provider-routing.md#how-it-works`; `https://docs.helicone.ai/gateway/overview.md#helicone-vs-openrouter` (fetched 2026-12-14) |
| The comparison Helicone itself publishes | A feature table against OpenRouter: Helicone claims "0% markup" vs "5.5% markup", and yes for "Session Tracking", "Prompt Management", "Caching", "Custom Rate Limits", "LLM Security", "Open Source", "BYOK", "Automatic Fallbacks" | Helicone's own positioning is observability-first rather than access-first | `https://docs.helicone.ai/gateway/overview.md#helicone-vs-openrouter` (fetched 2026-12-14) |
| Custom provider endpoint | `Helicone-Target-URL: "https://your-private-llm.company.com"` combined with a retry header, documented for "Using a self-hosted or specialized endpoint" with `baseURL: "https://gateway.helicone.ai/v1"` | A private upstream is addressable through the gateway | `https://docs.helicone.ai/features/advanced-usage/retries.md#custom-provider-endpoint` (fetched 2026-12-14) |
| Token-limit handling | "Token Limit Exception Handlers — Automatically handle requests that exceed a model's context window using truncate, middle-out, or fallback strategies" | Three strategies exist for an over-long prompt, including provider fallback | `https://docs.helicone.ai/features/advanced-usage/token-limit-exception-handlers.md` (index entry, fetched 2026-12-14) |
| Prompt caching | "Cache frequently-used context across LLM providers for reduced costs and faster responses" — a listed Helicone feature and part of its "Helicone vs OpenRouter" table | Cross-provider caching is claimed | `https://docs.helicone.ai/gateway/concepts/prompt-caching.md`; `https://docs.helicone.ai/gateway/overview.md#helicone-vs-openrouter` (fetched 2026-12-14) |
| Web search | ":online suffix" — "Enable web search capabilities for Anthropic models through Helicone's Gateway using the :online suffix" | A suffix switches on a capability, like `:free` elsewhere | `https://docs.helicone.ai/gateway/web-search.md` (index entry, fetched 2026-12-14) |
| Context editing | "Automatically manage conversation context by clearing old tool uses and thinking blocks for long-running AI agent sessions" | A long-session maintenance feature, on by configuration | `https://docs.helicone.ai/gateway/concepts/context-editing.md` (index entry, fetched 2026-12-14) |
| Observability | "complete observability built-in": "You get the response back while we capture metrics, costs, and errors." The comparison table lists "Full-featured (sessions, users, custom properties, cost tracking)" | Logging is a core feature, not an add-on | `https://docs.helicone.ai/gateway/overview.md#how-it-works` (fetched 2026-12-14) |
| Alerts | "Get notified when your LLM applications hit error thresholds or cost limits" | A threshold alerting surface exists | `https://docs.helicone.ai/features/alerts.md` (index entry, fetched 2026-12-14) |
| Security | "Enable robust security measures in your LLM applications to protect against prompt injections, detect anomalies, and prevent data exfiltration." | An opt-in security layer | `https://docs.helicone.ai/features/advanced-usage/llm-security.md` (index entry, fetched 2026-12-14) |
| Prompt management | "Deploy and iterate prompts through the AI Gateway without code changes" | Prompts are a managed, versionable resource | `https://docs.helicone.ai/gateway/prompt-integration.md` (index entry, fetched 2026-12-14) |
| HQL | "Query your Helicone analytics data directly using SQL with row-level security and built-in limits" | An analytics query language with its own limits | `https://docs.helicone.ai/features/hql.md` (index entry, fetched 2026-12-14) |
| Catalog probe | `GET /v1/models` → `200`, 111 entries, each carrying only `created`, `id`, `object`, `owned_by` — an OpenAI-style listing with **no pricing, no context window, no modality** | The live catalog is thin: a caller cannot classify free vs paid or capability from it | probe 2026-12-14 |

## Not established

- **Any platform-level concurrency limit.** No Helicone page names a maximum
  number of simultaneous requests, connections or streams. Checked:
  `https://docs.helicone.ai/gateway/overview.md`,
  `https://docs.helicone.ai/gateway/provider-routing.md`,
  `https://docs.helicone.ai/features/advanced-usage/retries.md`,
  `https://docs.helicone.ai/features/advanced-usage/custom-rate-limits.md`,
  `https://docs.helicone.ai/gateway/concepts/error-handling.md`, and the index at
  `https://docs.helicone.ai/llms.txt`.
- **Any documented client-side timeout or read deadline.** No page names one;
  `408` appears only as a failover trigger with no value. Checked: the same five
  pages.
- **Streaming behaviour.** Nothing describes an SSE stream, a terminal event, a
  keep-alive, or an in-stream error envelope for this gateway. Checked: the same
  five pages.
- **Any pagination on any endpoint.** `GET /v1/models` returns one 9,443-byte
  body with no cursor (probed); no other listing endpoint's pagination is
  documented. Checked: the same five pages plus the probe.
- **Any idempotency mechanism.** No `Idempotency-Key`, request-id echo, or
  deduplication window is documented for inference. Checked: the same five pages.
- **Tier structure or transitions.** There is no tier ladder. The only
  tier-adjacent facts are the two billing methods (PTB and BYOK) and the
  fallback between them. Checked: `error-handling.md`, `provider-routing.md`,
  and the index.
- **Whether retries and failover compose or are exclusive.** The pages describe
  each independently; whether a single request can both retry and fail over, and
  in what order, is not stated. Checked: `retries.md` and `provider-routing.md`.
- **The free-tier request allowance the folder README records ("Free tier (10k
  requests)").** No Helicone page in the fetched set states it, so it is not
  re-asserted here as a documented row. Checked: `https://docs.helicone.ai/llms.txt`
  in full — the index contains no pricing or free-tier page for the gateway.
- **The full status-code list.** Helicone publishes no catalogue. Checked: the
  five pages above.
- **A live capture of `Helicone-RateLimit-*` headers, or of a `429`.** Both need
  a key with an active policy or an exhausted balance. Checked: the
  custom-rate-limits page, which prints the header names only.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.