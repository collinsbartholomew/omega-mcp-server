# ZENMUX — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

ZenMux is the most fully documented gateway in this folder set, and its limit
model is the clearest: **the pay-as-you-go plan has no rate limit and no
concurrency limit; the subscription plan has both.** "Pay As You Go — No rate
limits — supports high-concurrency calls… Concurrency: Unlimited", against
"Builder Plan (Subscription) — Rate Limit: 10–15 RPM — Concurrency: Weekly Limit
applies — Restrictions: Not allowed for production use". Evidence:
`https://zenmux.ai/docs/guide/quickstart.html` (fetched 2026-12-14).

That single table settles the routing question for this provider: a PAYG key needs
no pacing, and a subscription key needs both a per-minute cap and a weekly
concurrency budget — and is contractually barred from production. The transition
between them is a key-type change, not a plan upgrade.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Base URLs (four protocols) | OpenAI Chat Completions and OpenAI Responses → `https://zenmux.ai/api/v1`; Anthropic Messages → `https://zenmux.ai/api/anthropic`; Google Gemini/Vertex → `https://zenmux.ai/api/vertex-ai` | Four base URLs, one gateway; "you can call any model through any supported protocol" | `https://zenmux.ai/docs/guide/quickstart.html#supported-api-protocols` (fetched 2026-12-14) |
| Protocol agnosticism | "One of ZenMux's core strengths is protocol agnolism — you can call any model through any supported protocol. For example, use the OpenAI SDK to call Claude models, or the Anthropic SDK to call Gemini models." | The SDK is decoupled from the model family | same |
| Retry policy — the documented line | "Implement retry logic for retryable errors: **Retryable: 429, 500, 502, 503, 504** · **Non-retryable: 400, 402, 403, 404, 413, 422**" | The only provider here that publishes its own retry classification | `https://zenmux.ai/docs/guide/advanced/error-codes.html` (fetched 2026-12-14) |
| Backoff policy | "Use exponential backoff for retries — Gradually increase the interval between retries (e.g., 1s → 2s → 4s → 8s), and add random jitter to avoid the "thundering herd" effect." | A documented schedule **and** a jitter requirement | same |
| Which header to branch on | "Always handle errors programmatically based on the `type` field — Use `type` for code logic; `message` is for display only." | `type` is the stable key, `message` is prose | same |
| Correlation header | "Save the X-ZenMux-RequestId from response headers — Including this ID when contacting support helps expedite issue resolution." | One header, and it must be preserved through a relay | same |
| Provider identity is hidden | "For security and abstraction purposes, provider information in responses is anonymized. If you need to trace the request path, provide the X-ZenMux-RequestId from the response headers to the support team." | **The caller cannot learn which provider served a request**, unlike OpenRouter or Vercel | same (FAQ) |
| Model substitution is visible | "The response annotates the actual model used to facilitate monitoring and analysis" — and the fallback doc's check is `if response.model != "anthropic/claude-sonnet-4"` | Model-level failover is detectable from the response | `https://zenmux.ai/docs/guide/advanced/fallback.html` (fetched 2026-12-14) |
| Failover — the architecture | "Most large language models are integrated with multiple providers. If a provider experiences a service incident, ZenMux automatically switches to other available providers to ensure service continuity." "Multi-level redundancy: 2–3 providers for mainstream models" | Provider-level failover is the default, with 2–3 providers per mainstream model | `https://zenmux.ai/docs/about/models-and-providers.html`; `https://zenmux.ai/docs/guide/advanced/provider-routing.html` (fetched 2026-12-14) |
| Failover — the mechanisms | "Real-time health checks: Continuously monitor all providers' service status", "Intelligent failover: Millisecond-level switching to backup providers", "Seamless transitions: Failover without user impact", "Multi-level redundancy" | Health-checked, sub-second, transparent | `https://zenmux.ai/docs/guide/advanced/provider-routing.html` (fetched 2026-12-14) |
| Default routing | "ZenMux uses the following default routing strategy: **Performance first: Sort by first token latency from low to high**; **Smart switching: If the origin provider is unavailable, automatically switch to other providers**" | Latency is the default selector; no price or throughput ranking | same |
| Global acceleration | "Leverage Cloudflare's edge network for low global latency" | The edge network is part of the routing path | same |
| Provider pinning by id | "model_slug:provider_slug" — e.g. `anthropic/claude-3.7-sonnet:amazon-bedrock`, where "The :amazon-bedrock suffix tells ZenMux to route the request specifically to the designated provider, with no extra configuration" | A suffix pins the provider, and it needs no routing object | `https://zenmux.ai/docs/guide/advanced/provider-routing.html#a-simple-way-to-specify-providers` (fetched 2026-12-14) |
| Provider routing object | `provider.routing` with `type` and `providers` — e.g. `{"type":"order","providers":["anthropic/anthropic_endpoint","google-vertex/VertexAIAnthropic"]}` | An alternative to the suffix; "The fallback mechanism can be used with provider routing. If all specified providers fail, the system automatically switches to the fallback model" | `https://zenmux.ai/docs/guide/advanced/fallback.html#using-with-provider-routing` (fetched 2026-12-14) |
| Routing parameter validation | `Parameter type of provider.routing is not valid` and `Parameter providers of provider.routing is not valid` ("Provider routing list is empty") | Two documented 400s guard the routing object | `https://zenmux.ai/docs/guide/advanced/error-codes.html` (fetched 2026-12-14) |
| Model fallback — global | "ZenMux supports configuring a global fallback model in the console. All requests will automatically use this model as a backup when failures occur… Save the settings; they take effect immediately" | A console-level default applies to every request | `https://zenmux.ai/docs/guide/advanced/fallback.html#global-fallback-model-configuration` (fetched 2026-12-14) |
| Model fallback — per request | `provider.fallback` — e.g. `"provider": {"fallback": "google/gemini-2.5-flash-lite"}` | One string, one model | same |
| Model fallback — priority | "Per-request `provider.fallback`" > "Global Default Fallback Model" > "No fallback: If neither is configured, errors are returned directly on failure" | A three-level precedence with a documented no-fallback default | `https://zenmux.ai/docs/guide/advanced/fallback.html#priority-rules` (fetched 2026-12-14) |
| Fallback — trigger conditions | Six documented triggers: "Primary model unavailable: Upstream API returns 5xx errors (Service unavailable errors 502/503) or times out (Model response timeout)"; "Authentication failure: Invalid API key or insufficient permissions (401/403 errors)"; "Rate limiting: Request frequency limit reached for the model service (Rate limit reached)"; "Model not found: Invalid model identifier (404 error)"; "Temporary service failure: Primary model service temporarily unavailable"; "Provider routing failed: None of the specified providers can serve the primary model" | Fallover covers `5xx`, `401`, `403`, `429`, `404`, and timeouts | `https://zenmux.ai/docs/guide/advanced/fallback.html#fallback-trigger-conditions` (fetched 2026-12-14) |
| Fallback — execution | "Reissue the request to the fallback model with the same parameters" | The same body is re-sent, not reshaped | same |
| Fallback — one level only | "Currently, only one fallback model is supported. If the fallback model itself fails, the system returns an error. **no secondary fallback occurs**" | A single level, unlike OpenRouter's `models` array | same (FAQ) |
| Fallback — cost warning | "Selecting expensive flagship models as fallback (increases emergency costs)" is listed under "Avoid" | Fallback can silently raise spend | `https://zenmux.ai/docs/guide/advanced/fallback.html#best-practices` (fetched 2026-12-14) |
| Fallback — latency | "Fallback is only triggered when the primary model fails; it does not affect performance under normal conditions. Once triggered, switching to the fallback model typically completes within seconds, with actual latency depending on the primary model timeout and fallback model response speed." | Sub-second normally; seconds when triggered | same (FAQ) |
| Plan structure | Four Builder tiers: Free $0 / 5 Flows per 5 hours / basic models / no API access; Starter $20/mo / 50 Flows / 4 bonus resets per month; Max $100/mo / 300 Flows / 3 resets; Ultra $200/mo / 800 Flows / all models / 2 resets | A quota ladder measured in Flows, not requests | `https://zenmux.ai/docs/guide/subscription.html` (fetched 2026-12-14) |
| Plan gating on API access | "The Free plan does not support API calls — The Free plan can only be used in Studio Chat on the web (roughly 5 conversations per 5 hours) and provides no API Request access." | A $0 account cannot reach the API at all | same |
| Plan vs PAYG rate limit | "Pay As You Go — No rate limits — supports high-concurrency calls… Concurrency: Unlimited"; "Builder Plan (Subscription) — Rate Limit: 10–15 RPM — Concurrency: Weekly Limit applies" | The rate limit is a property of the key type | `https://zenmux.ai/docs/guide/quickstart.html` (fetched 2026-12-14) |
| Plan vs PAYG production rule | "If your project is already live or heading toward commercialization, you must use the Pay As You Go plan. The subscription plan is strictly for personal development and learning — production use is prohibited." | Production traffic must be on PAYG | same |
| Tier transitions | "Upgrade your plan — Switch to a higher-tier subscription for a larger quota"; "Pay-As-You-Go — Create a Pay-As-You-Go API Key for unlimited usage". Also: "Once spots sell out, you'll need to wait for the next batch" for the Builder Plan | Upgrades are within-plan or cross-plan; entry into Builder is batch-limited | `https://zenmux.ai/docs/guide/advanced/error-codes.html`; `https://zenmux.ai/docs/guide/subscription.html` (fetched 2026-12-14) |
| Quota windows | "5-hour quota" for every paid Builder tier; quotas "automatically replenish within the rolling time window"; "bonus window resets" of 4/3/2 per month for Starter/Max/Ultra | A 5-hour rolling window plus a bounded number of manual resets | `https://zenmux.ai/docs/guide/subscription.html`; `https://zenmux.ai/docs/guide/advanced/error-codes.html` (fetched 2026-12-14) |
| Two funding systems, both 402 | A prepaid balance (Credits, "1 Credit = 1 USD") and a subscription quota (Flows, "a Flow's USD-equivalent value floats") | A 402 can come from either, and the FAQ's first entry is dedicated to telling them apart | `https://zenmux.ai/docs/guide/subscription.html`; `https://zenmux.ai/docs/guide/advanced/error-codes.html#faq` (fetched 2026-12-14) |
| Flow accounting | "Flow is the composite billing unit for ZenMux subscriptions, accounting for both token consumption and API call overhead." `GET /api/v1/management/flow_rate` returns `base_usd_per_flow` and `effective_usd_per_flow`, the latter of which "may be higher than the base rate if the account has flagged usage anomalies" | A subscription request costs a variable number of Flows, and the rate can degrade | `https://zenmux.ai/docs/api/platform/flow-rate.html` (fetched 2026-12-14) |
| Management-plane auth | "This endpoint only accepts Management API Keys. Standard API Keys are not supported." | A third credential type: Management API Key, alongside PAYG keys and subscription keys (`sk-ss-v1-` prefix) | same |
| Management-plane rate limits | "Each endpoint has its own independent rate limit counter. The maximum number of requests per minute is configured at the platform level. Exceeding the limit returns a 422 error." | Per-endpoint counters on the management plane, with an unpublished number | same |
| Key prefixes | "Subscription API key (prefixed with sk-ss-v1-)" | The prefix identifies the funding system | `https://zenmux.ai/docs/api/platform/get-generation.html` (fetched 2026-12-14) |
| Key capability differences | "This endpoint only supports billing queries for Pay As You Go API keys. If you call this endpoint with a subscription-plan API key (prefixed with sk-ss-v1-), billing-related fields (such as usage, ratingResponses, etc.) will not be returned." | The key type determines what data you can read back | same |
| Billing latency | "Billing data (cost-related fields such as usage, ratingResponses, etc.) is not currently returned synchronously with the request. After the request completes, you must query it via this endpoint **3–5 minutes later**." | Cost is not available at request time; it needs a delayed poll | same |
| Metering is synchronous | "Metering data (e.g., token usage in the nativeTokens field) is returned synchronously with the request in the protocol's native format" — `usage` on Chat Completions/Responses/Messages, `usageMetadata` on Vertex | Tokens are immediate; money is not | same |
| Generation lookup | `GET https://zenmux.ai/api/v1/management/generation?id=<generation_id>`; "The previous endpoint GET /api/v1/generation is deprecated. Please migrate to the new URL… The old URL will be removed in a future release." | A deprecated inference-era route replaced by a management-plane one | same |
| Deprecation policy exists | The old URL "will be removed in a future release" | Migration is the caller's job, with a named deadline policy | same |
| Pricing transparency | "ZenMux uses a transparent billing system to ensure every call is precisely measured and billed. Pricing varies by model, and the same model may be priced differently across providers." | Per-provider pricing for the same model | `https://zenmux.ai/docs/about/pricing-and-cost.html` (fetched 2026-12-14) |
| Billing items | Eleven named items: `prompt`, `completion`, `image`, `request`, `web_search`, `input_cache_read`, `input_cache_write`, `input_cache_write_5_min`, `input_cache_write_1_h`, `internal_reasoning` | A per-request base fee (`request`) exists, as does a web-search fee | same |
| Cache TTL pricing | `input_cache_write_5_min` and `input_cache_write_1_h` are separate line items | Two cache lifetimes, separately priced | same |
| Cost introspection | A published "Raw Meta Information" payload with `generationId`, `accountId`, `apiKeyId`, `authorSlug`, `modelSlug`, `providerSlug`, `endpointSlug`, `appId`, `createdAt`, `generationTime`, `latency`, `moderationLatency`, `streamed`, `cancelled`, `tokensPrompt`, `tokensCompletion`, `tokensReasoning`, `throughput`, `nativeTokens*`, `nativeFeeTokens` | Per-request cost is inspectable in full, including the native token breakdown | same |
| Cancellation is recorded | `cancelled` and `streamed` are fields in the raw meta payload | A cancelled stream is distinguishable in the record | same |
| Streaming — enabling | "You can enable streaming output by setting the stream parameter to true" | Standard OpenAI semantics | `https://zenmux.ai/docs/guide/advanced/streaming.html` (fetched 2026-12-14) |
| Streaming — cancellation billing | "**Even if you cancel a streaming request mid-flight, you will still be billed for the request.** Once the upstream provider has successfully processed the request, the request is charged — cancelling the client-side stream does not reverse charges that the provider has already incurred." | Aborting is not a cost saving on this platform | same |
| Streaming — keep-alive | "you may receive SSE comments like `: ZENMUX PROCESSING`… a keep-alive signal sent every 10 seconds to prevent connection timeouts" | A 10-second heartbeat, to be skipped by the parser | `https://zenmux.ai/docs/guide/advanced/error-codes.html#streaming-request-edge-cases` (fetched 2026-12-14) |
| Streaming — disconnect handling | "the server will clean up the in-progress stream and release resources. Client-initiated disconnections do not produce error responses" | No error body on a client abort | same |
| Streaming — failure shape | "the stream will terminate or emit a failure event within the stream", and clients must handle "HTTP status code evaluation", "Event stream completeness checks", "Business-level end markers", "In-stream error event parsing" | Four concrete parser duties | same |
| Auth — three credential forms | "Authorization: Bearer \<key\>, x-api-key, or x-goog-api-key" | Three accepted headers, covering the OpenAI, Anthropic and Google client conventions | same |
| Auth — the 403 that means no key | "You have no permission to access this resource" with cause "The API Key provided in the request is invalid, expired, or missing" | A missing credential answers **403**, not 401 | same; probe 2026-12-14 |
| Model catalog | `GET /api/v1/models` returns `200` unauthenticated — 233 models, each with `id`, `display_name`, `created`, `owned_by`, `input_modalities`, `output_modalities`, `capabilities`, `context_length`, `max_tokens`, `pricings`, `publish_time` | The catalog is public and carries per-model pricing | probe 2026-12-14, `GET https://zenmux.ai/api/v1/models` (172,824 bytes) |
| Catalog — pricing shape | `pricings` is per-item, e.g. `{"completion":[{"value":6.2,"unit":"perMTokens","currency":"USD"}]}` | A structured, currency-and-unit-qualified pricing object | same |
| Catalog — capabilities | `capabilities` is an object, e.g. `{"reasoning": true}` | Capability flags are per-model and machine-readable | same |
| Free-model marking | Two of the 233 probed models carry `-free` suffixes: `z-ai/glm-4.7-flash-free` and `z-ai/glm-4.6v-flash-free` | Free-ness is visible in the id, as a `-free` **suffix** (not the `:free` used by OpenRouter). **This folder's README records "Marks free ids with a suffix: false"; the public catalog as probed 2026-12-14 carries two free-suffixed ids. The README was left unchanged per the operator's instruction and the divergence is recorded here rather than resolved by guesswork.** | probe 2026-12-14 |
| Model badges | The plan UI marks models "Limited-Time Offer", "Free (free model)", "Rate Limit (subject to an additional rate limit)", and "PAYG Only" | **A model can carry an additional rate limit of its own**, independent of the plan | `https://zenmux.ai/docs/guide/subscription.html` (fetched 2026-12-14) |
| Model list is volatile | "The ZenMux model list changes continuously: new models launch, limited-time premium models rotate in and out, and some models move between plans — always treat the pricing page as the source of truth." | The catalog is not a stable contract | same |
| Protocol conversion | Four protocols, "all 12 pairwise converters", published per-field mapping tables (e.g. `max_tokens`/`max_completion_tokens` → `max_tokens`, "Defaults to 4096 when omitted"; `stop` → `stop_sequences`, "String values become arrays"; `tool_choice` "auto / required / none → auto / any / none") | Cross-protocol calls have documented lossy mappings | `https://zenmux.ai/docs/api/protocol-conversion.html` (fetched 2026-12-14) |
| Conversion caveat | "Protocol conversion only maps field shapes. It does not guarantee that every model supports the resulting capability." | A successful conversion is not a capability guarantee | same |
| Conversion unsupported fields | A per-cell grid of "Not supported" — e.g. `top_k` is "Not supported" from Chat Completions, `audio input` only from Gemini, `seed` only from Gemini/Chat Completions, `logprobs` from Chat Completions/Responses but not Messages | Field support is a 4×4 matrix, not a yes/no | same |
| Streaming converts | "Streaming — All" | Streaming survives conversion in all 12 directions | same |
| Reasoning, tools, web search convert | "Function tools — All", "tool_choice — All", "Web search — All", "Reasoning / thinking — All" | The agent-critical fields convert in every direction | same |
| Docs hosting | VitePress at `https://zenmux.ai/docs/...`; `docs.zenmux.ai` 301-redirects there. Pages are server-rendered with an `.html` suffix and a `Copy Page` action | Docs are plain HTML, readable without JS | probes 2026-12-14 |
| Support | "Technical support: [email protected]"; "Business cooperation: [email protected]"; a Discord and an X account | Two distinct support addresses, one per problem class | `https://zenmux.ai/docs/guide/advanced/fallback.html` (fetched 2026-12-14) |

## Not established

- **The inference-plane rate-limit numbers.** "Rate limits depend on your
  subscription plan tier." The only published inference numbers are the Builder
  Plan's "10–15 RPM" and its weekly concurrency cap. Checked:
  `https://zenmux.ai/docs/guide/advanced/error-codes.html#faq`,
  `https://zenmux.ai/docs/guide/quickstart.html`,
  `https://zenmux.ai/docs/guide/subscription.html`.
- **The "Weekly Limit" for subscription concurrency.** Named, never quantified.
  Checked: the quickstart's plan-comparison table.
- **Whether a `429` carries `Retry-After` or any rate-limit header.** Only
  `X-ZenMux-RequestId` is named. Checked: the error-codes page in full.
- **The management plane's per-endpoint request-per-minute values.** "The maximum
  number of requests per minute is configured at the platform level" — no number.
  Checked: `https://zenmux.ai/docs/api/platform/flow-rate.html`.
- **Any documented idempotency key or request-deduplication header** for
  inference. The `generationId` identifies a completed generation for lookup, not
  for deduplication. Checked: the quickstart, the error-codes page, the pricing
  page and the get-generation page.
- **Any documented client-side or server-side timeout value.** `524` is
  "Provider timed out" and the fallback doc mentions "Model response timeout" as a
  trigger, but neither states a duration. Checked: the error-codes page and the
  fallback page.
- **Whether provider-level failover retries more than once.** "All providers
  failed after multiple retries" appears as a `502` cause, but the retry count is
  not given. Checked: the error-codes page.
- **Pagination on any endpoint.** `GET /v1/models` returns one 233-entry body with
  no cursor; the management endpoints' pagination is not described. Checked: the
  probe and the management API pages.
- **Tier transitions for PAYG.** The plan-comparison table describes PAYG as
  "Restrictions: None" and the subscription doc describes going the other way
  ("use a Pay-As-You-Go API Key"), but no downgrade or cancellation policy for
  PAYG is published. Checked: the quickstart and subscription pages.
- **What happens to a subscription when its quota window rolls.** "Quotas
  automatically replenish within the rolling time window" — the window length is
  5 hours per the plan table, but whether a `quote_exceeded` state clears
  automatically mid-window is not stated. Checked: the error-codes page's 402
  section.
- **A live capture of any limited-path message.** Every 2026-12-14 probe was
  unauthenticated and answered 403. Checked: the probes in `status-codes.md`.
- **Whether the `-free` suffixed ids behave differently in availability or rate.**
  Two exist in the catalog; no page describes their behaviour. Checked: the
  subscription doc's badge list ("Free (free model)") and the catalog probe.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.