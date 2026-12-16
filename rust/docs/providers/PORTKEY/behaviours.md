# PORTKEY — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

Portkey's behaviour surface is unusual in this folder set: **it has almost no
platform-imposed limits, and it publishes no limit numbers at all.** Its
tackling-rate-limiting guide quotes *other* providers' numbers in detail (OpenAI
Tier 1 "500 Requests per Minute / 10,000 Tokens per Minute / 10,000 Requests per
Day", Anthropic Tier 1 "50 RPM / 50,000 TPM / 1 Million Tokens per Day", Cohere
"Production Key: 10,000 RPM", Anyscale "Endpoints: 30 concurrent requests",
Perplexity "24 RPM / 16,000 TPM", Together "Paid: 100 RPM") while stating none of
its own. Every number Portkey gives for itself is a number *the caller* sets.

The second structural fact: **failover and retry are two separate mechanisms with
two different trigger sets.** Fallback "triggers on any **non-2xx** status code"
by default and can be narrowed with `on_status_codes`; retry has its own
`attempts` and `on_status_codes`. The docs describe each independently and never
state how they compose on a single request.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Base URL | `https://api.portkey.ai/v1` | — | probe 2026-12-14; also `https://docs.portkey.ai/docs/product/ai-gateway/fallbacks.md` |
| Wire format | OpenAI-compatible, plus Anthropic Messages, Responses/OpenResponses and a REST API; a single SDK (`portkey-ai`, Python and Node) fronts them | One client for every provider | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#quick-start-your-first-unified-request` (fetched 2026-12-14) |
| Model id format | `@provider-slug/model-name` — "Portkey uses `@provider-slug/model-name` to specify both the provider and model. This keeps your code explicit about which provider serves each request." | The provider is chosen by the id, not by a header | same |
| Providers are dashboard objects | "Navigate to the Portkey dashboard and add your first AI Provider… Portkey encrypts and stores them securely. Give it a memorable slug like `@openai-prod` or `@anthropic-dev`." | Routing targets are configured resources, not raw keys | same |
| Fallback — the default trigger | "By default, fallback triggers on any **non-2xx** status code." | Everything non-successful fails over, including a caller's own 4xx | `https://docs.portkey.ai/docs/product/ai-gateway/fallbacks.md#trigger-on-specific-status-codes` (fetched 2026-12-14) |
| Fallback — narrowing | `on_status_codes: [429, 503]`, or `[429]` alone for the rate-limit-only case | Narrowing to 429 keeps the request on the primary through every other failure | same |
| Fallback — the documented example set | `"strategy": {"mode":"fallback","on_status_codes":[429, 500, 502, 503, 504]}` | The transient set, spelled out | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#understanding-failover-strategy` (fetched 2026-12-14) |
| Fallback — the three shapes | Between models (`targets[].override_params.model`), between providers (`targets[].provider`, model from the request), and multi-tier | Three composition styles for one strategy | `https://docs.portkey.ai/docs/product/ai-gateway/fallbacks.md#examples` (fetched 2026-12-14) |
| Fallback — ordering | "Targets execute in order. Portkey tries OpenAI first. If it fails with a trigger status code, Portkey immediately tries Anthropic. If Anthropic fails, it moves to Bedrock." | Strict priority, not weighted | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#understanding-failover-strategy` (fetched 2026-12-14) |
| Fallback — per-target overrides | "Since different providers use different model names, `override_params` lets you specify the correct model for each provider" | Each target can carry its own parameters | same |
| Fallback — composability | "Fallback targets are fully composable — each target can be a load balancer, a conditional router, or another fallback. Any strategy can nest inside any other." | Arbitrary nesting; the fallback chain is not a flat list | `https://docs.portkey.ai/docs/product/ai-gateway/fallbacks.md#combine-with-other-strategies` (fetched 2026-12-14) |
| Fallback — tracing | "Portkey logs all requests in a fallback chain. To trace: 1. Filter logs by `Config ID` to see all requests using that config 2. Filter by `Trace ID` to see all attempts for a single request" | Failover is fully auditable | same |
| Fallback — the caveats | "Ensure fallback LLMs are compatible with your use case", "A single request may invoke multiple LLMs", "Each LLM has different latency and pricing" | A fallback is a different model with different cost and behaviour | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#considerations` (fetched 2026-12-14) |
| Retry — the config | `{"retry":{"attempts":5,"on_status_codes":[429,500,502,503,504]}}` | Retries stay on the same provider | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#intelligent-retry-logic` (fetched 2026-12-14) |
| Retry — attempt bounds | "Set between 1 and 5 attempts based on your latency tolerance. More attempts mean better reliability but potentially longer wait times." | The maximum is 5 | same |
| Retry vs failover | "Retries handle temporary failures without failing over to another provider." | Two orthogonal mechanisms | same |
| Retry — what it replaces | "Configure retry attempts and Portkey manages exponential backoff automatically. No custom retry loops needed." | The caller does not write its own loop | same |
| Retry — the problem it solves | "**Manual retry logic is error-prone.** Teams write custom exponential backoff, track retry counts, and handle edge cases differently for each provider." | Consistency is the explicit goal | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#the-problem-with-multiple-llm-providers` (fetched 2026-12-14) |
| Load balancing | `{"strategy":{"mode":"loadbalance"}}` with `targets[].weight` — "Portkey will split the traffic 1/3rd equally among the 3" for three accounts at `weight: 1` | Horizontal scaling across provider accounts | `https://docs.portkey.ai/docs/guides/getting-started/tackling-rate-limiting.md#3-load-balance-among-multiple-llms` (fetched 2026-12-14) |
| Load balancing — the claim | "With Loadbalance on different accounts, you can effectively multiply your rate limits and make your app much more robust." | The documented remedy for a rate limit is *more accounts*, not backoff | same |
| Fallback is reactive, loadbalancing proactive | "Fallback is still reactive - it only gets triggered once you actually get an error. Portkey also lets you tackle rate limiting proactively" | Two different postures toward the same problem | same |
| Routing strategy modes | `fallback`, `loadbalance`, and `conditional` — "Every Portkey routing strategy — conditional, load balancing, fallback — can be nested inside any other. This guide covers five real-world patterns." | Three composable primitives | `https://docs.portkey.ai/docs/guides/use-cases/combining-routing-strategies.md` (index entry, fetched 2026-12-14); `https://docs.portkey.ai/docs/product/ai-gateway/fallbacks.md#combine-with-other-strategies` |
| Configs are saved objects | "Save your configuration in Portkey's dashboard to get a config ID. Then reference it in your code" — e.g. `config: "pc-failover-prod"` | Routing policy is a named server-side resource, not only inline JSON | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#implementing-failover-in-code` (fetched 2026-12-14) |
| Config creation/use | "[Create](…#creating-configs) and [use](…#using-configs) configs in your requests" | Documented lifecycle for a config | `https://docs.portkey.ai/docs/product/ai-gateway/configs.md` (fetched 2026-12-14) |
| Limits — five levels | "Portkey lets you enforce limits at five independent levels. Every request passes through each applicable check before reaching the provider" — 1. API Key, 2. Workspace, 3. Integration (Provider), 4. Usage Limit Policies, 5. Rate Limit Policies | Limits are a stack, and every applicable one must pass | `https://docs.portkey.ai/docs/guides/use-cases/enforcing-limits-and-budgets.md` (fetched 2026-12-14) |
| Limits — what each level supports | API Key: "Budget, Token, Rate limits (per minute / hour / day / week)". Workspace: same, but "Request-count budgets are not available at the workspace level — cost and token budgets only." Integration: "Budget, Token, Rate limits" plus "per-workspace sub-limits within an integration". Usage Limit Policies: "Budget, Token, Request count" with resets "Weekly, monthly, every N days, or never". Rate Limit Policies: "Rate limits (per minute / hour / day / week) on requests or tokens" | Support differs by level — a request-count cap cannot be set at the workspace level | same |
| Limits — the four types | Budget ("Dollar spend"), Token ("Tokens used per request"), Request count ("Number of calls made"), Rate limit ("Requests or tokens per time window") | Four measured quantities, with different reset semantics | same |
| Limits — accumulation vs window | "Budget and token limits accumulate over time. Once the cap is hit, further requests are blocked until the limit resets or is manually cleared." vs "Rate limits enforce a ceiling over a rolling time window and recover on their own — no manual action needed." | Budgets need manual or scheduled action; rate limits self-heal | same |
| Limits — the integration level's purpose | "An integration is your connection to a specific provider. Limits set here apply across every workspace using that integration — it's the most reliable place to enforce a hard ceiling on provider spend." | The provider connection is a first-class limit scope | same |
| Limits — mirroring a provider cap | "If your deployment has a hard rate limit on the provider side, mirror it on the integration. Portkey rejects excess requests cleanly before they ever hit the provider." | Portkey can front-run a provider's limit | same |
| Limit policies — conditions and group-by | "Policies are rules you define once and apply dynamically to a filtered slice of traffic… You define two things: **conditions** (which requests does this policy match?) and **group by** (does every matching request share one counter, or does each unique value get its own?)" | Dynamic scoping without per-key management | same |
| Limit policies — the metadata dependency | "Tag every request with a user identifier in metadata. A single policy gives each user their own independent monthly budget. No key rotation when users join or leave." | Policies read request metadata | same |
| Enforcement point | "All checks happen before a request reaches the provider. A blocked request costs nothing." | A blocked request is not a provider call | `https://docs.portkey.ai/docs/guides/use-cases/enforcing-limits-and-budgets.md#what-happens-when-a-limit-is-hit` (fetched 2026-12-14) |
| Limit alerts | "Set an alert threshold at 80% of the budget. The team gets a heads-up before access is blocked, with time to act." | A warning channel exists independent of enforcement | same |
| Auth — API keys | `PORTKEY_API_KEY` via the `x-portkey-api-key` header for Admin API calls; the SDK takes `api_key` | Two header conventions in play | `https://docs.portkey.ai/docs/help-center/you-do-not-have-enough-permissions.md` (fetched 2026-12-14) |
| Auth — two key types | **Workspace API keys** ("Single workspace only"; subtypes **User** "For UI/Playground operations" and **Service** "For backend automations") and **Admin API keys** ("Scope: Entire organization"; "Subtypes: Service only") | The key type decides which routes work at all | same |
| Auth — the hard gate | "Data-plane APIs (`/v1/chat/completions`, `/v1/responses`, etc.) require **Workspace API keys**. Org-level operations (audit logs, user management) require **Admin API keys**." | A key of the wrong type is a 403, not a 401 | same |
| Auth — cross-workspace access | "Admin API keys access workspace-level resources (providers, configs, prompts, integrations) by passing `workspace_id` as a query parameter (for `GET`/list requests) or in the request body (for `POST`/`PUT` requests). Use a workspace UUID or slug. Workspace API keys are locked to their own workspace and can't access other workspaces." | One escape hatch from workspace scoping, with a documented placement rule | same |
| Auth — granular scopes | "Every API key has **permission scopes** that control which operations it can perform. Scopes are granular — `providers.list` does **not** grant `providers.read`. Each action requires its own scope." | Scope names are per-action, not per-resource | same |
| Auth — the Playground trap | "**Most common cause of AB03.** Playground, Prompt Studio, and Model Catalog test requests require a **Workspace User API key**. Service keys don't work — the UI needs to authenticate your individual session." And: "**Multiple User keys?** Ensure **all** User API keys have `completions.write` enabled — Portkey may use any of them for UI operations." | A service key cannot drive the UI; several keys all need the scope | same |
| Auth — role-based budget control | Budget write permissions are split by scope and resource: "Every team role except Contributor" can view; "Owners and Budget Managers" can set team/user/default budgets; "that project's admins" can also set a project budget; "Owners and Members (anyone who can edit the key)" can set an API key budget. "API key budgets are the one exception to the Budget Manager grant." | Budget rights are not one grant | `https://docs.portkey.ai/docs/guides/use-cases/enforcing-limits-and-budgets.md`; the roles table is on the budgets product page |
| Observability — failover visibility | "Portkey's observability dashboard shows exactly what happens during failover. You can see which providers were attempted, why they failed, and which one ultimately succeeded. **Each attempt appears in the trace.** Failed requests show their status codes and error messages. The successful request shows response time and tokens used." | Every attempt is recorded, including the failures | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#monitoring-failover-beta` (fetched 2026-12-14) |
| Observability — retry logging | (Helicone's counterpart is documented; for Portkey the same holds via traces) "Each attempt appears in the trace" | Retry and failover attempts are both traceable | same |
| Error standardization claim | "**Standardized errors simplify handling.** All providers return consistent error codes through Portkey's gateway. One error handler works for all providers." | Portkey claims a normalized error surface — but separately states provider errors "are returned as they are", so the two claims must be read together | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#how-portkey-solves-these-problems`; `https://docs.portkey.ai/docs/support/common-errors-and-resolutions.md` (fetched 2026-12-14) |
| The one-SDK claim | "**One SDK replaces many.** Use the same client and methods regardless of whether you're calling OpenAI, Anthropic, or Bedrock. The API signature remains consistent." | Provider differences are absorbed by the gateway | `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md` (fetched 2026-12-14) |
| Instant failover claim | "When one provider fails, requests automatically route to your backup providers in milliseconds. Your application stays online." | Failover latency is claimed to be sub-perceptual | same |
| Provider outage scenario | "Your production app uses GPT-4. OpenAI goes down at 3am… What happens: Gateway automatically fails over to Azure OpenAI, then AWS Bedrock if needed. Your app stays online, customers never notice." | Zero code change during an outage | same |
| Azure-credits scenario | "Tries your Azure deployment first (using credits), but falls back to other providers if Azure fails. Balances credit usage with reliability." | A fallback chain is also a credit-burning order | `https://docs.portkey.ai/docs/guides/getting-started/tackling-rate-limiting.md` (fetched 2026-12-14) |
| EU-compliance scenario | "GDPR requires EU customer data to stay in EU regions… Requests ONLY go through your Frankfurt deployment. No data leaves the EU." — achieved with `model: "gpt-4/azure/eu-frankfurt-deployment"`, a CUID from Provider Settings | Data residency is expressed as a model id, and it removes failover | `https://docs.portkey.ai/docs/guides/getting-started/tackling-rate-limiting.md`; `https://docs.portkey.ai/docs/gateway/provider-routing.md#use-your-own-deployment` (fetched 2026-12-14) |
| Guardrails | `246` and `446` — "Guardrail checks failed (request denied)" and "(request successful)" | A policy verdict can arrive on a 2xx | `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md` (fetched 2026-12-14) |
| Guardrails — streaming | "Learn how to consume sync output guardrail results from streaming responses and implement client-side retry, fallback, and error handling logic." | Guardrail results arrive inside a stream, and handling is the caller's job | `https://docs.portkey.ai/docs/guides/use-cases/streaming-output-guardrails.md` (index entry, fetched 2026-12-14) |
| Guardrails — custom plugins | "Build custom guardrail plugins for the Portkey Gateway and test them locally." | Guardrails are extensible by the caller | `https://docs.portkey.ai/docs/guides/use-cases/creating-partner-guardrails.md` (index entry, fetched 2026-12-14) |
| PII guardrails | "Portkey Guardrails is a powerful tool for protecting Personally Identifiable Information (PII) in your AI applications." | A documented guardrail use case | `https://docs.portkey.ai/docs/guides/use-cases/guardrail-pii-use-case.md` (index entry, fetched 2026-12-14) |
| Cost tracking via metadata | "Attach metadata to requests for per-user and per-feature cost visibility" | Metadata drives both policies and reporting | `https://docs.portkey.ai/docs/guides/use-cases/track-costs-using-metadata.md` (fetched 2026-12-14) |
| Free-tier metering | "Tag requests by plan type. Free-tier users share no counter with paid users, and their request limit resets monthly automatically." | A per-plan policy is the documented way to meter a free tier | `https://docs.portkey.ai/docs/guides/use-cases/enforcing-limits-and-budgets.md` (fetched 2026-12-14) |
| Per-tier rate limits | "Starter customers get 5 requests per minute; growth customers get 20. Two policies, defined once — updating a customer's tier just means changing a metadata value." | Tier changes are metadata edits, not config changes | same |
| Smart fallback with model-optimized prompts | "While Fallback ensures reliability, it also means that you'll be running a prompt optimized for one LLM on another, which can often lead to significant differences in the final output." | A documented quality risk of failover | `https://docs.portkey.ai/docs/guides/use-cases/smart-fallback-with-model-optimized-prompts.md` (index entry, fetched 2026-12-14) |
| Testing resilience | "Testing Application Resilience with Fallbacks" is a published use case | Failover is expected to be tested, not assumed | `https://docs.portkey.ai/docs/guides/use-cases/fallbacks-test.md` (index entry, fetched 2026-12-14) |
| Load balancer patterns | "Setting up resilient Load balancers with failure-mitigating Fallbacks… if you hit the API too much, you can get rate limited. Loadbalancing is a proven way to scale usage horizontally" | The two mechanisms are designed to be combined | `https://docs.portkey.ai/docs/guides/use-cases/setting-up-resilient-load-balancers-with-failure-mitigating-fallbacks.md` (index entry, fetched 2026-12-14) |
| Catalog — provider errors documented, not raised | 561 upstream errors across 8 providers are catalogued with solutions in the Error Library | Portkey's own error surface is tiny by comparison; the heavy lifting is upstream | `https://portkey.ai/error-library`; `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md` (fetched 2026-12-14) |
| Docs scale | 817 pages in the latest index; the full index is at `https://docs.portkey.ai/docs/_llms/latest.txt` | Deep documentation surface | `https://portkey.ai/docs/llms.txt` (fetched 2026-12-14) |
| Docs host | `docs.portkey.ai` serves Mintlify `.md` pages; the marketing site `portkey.ai` is a Framer SPA. The Cloudflare-526 seen from this host last time is not reproducible now — both hosts answered 200 on 2026-12-14 | The .md route works from this workspace today | probes 2026-12-14: `https://portkey.ai/docs/llms.txt` → 200; `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md` → 200 |

## Not established

- **Any platform-imposed rate limit, in any unit, with any number.** Portkey
  publishes none. The only limits described are the caller's own budget/token/
  request/rate policies. Checked: `tackling-rate-limiting.md`,
  `enforcing-limits-and-budgets.md`, `error-codes.md` (inference and admin), and
  the 322-line `https://portkey.ai/docs/_llms/latest.txt` index.
- **Any rate-limit response header — `Retry-After`, `X-RateLimit-*`, or
  equivalent.** None is named for any limit. Checked: the same four sources.
- **Whether a `429` from Portkey differs in body from a `429` passed through from
  a provider.** The inference error table marks both "Portkey OR Provider" and no
  disambiguation field is documented. Checked: the inference error-codes page.
- **Retry/backoff parameters — factor, initial delay, maximum delay, jitter.** The
  docs say "Portkey manages exponential backoff automatically" and give
  `attempts` only. No delay values are published. Checked:
  `enterprise-ready-unified-api.md#intelligent-retry-logic`.
- **How retry and failover compose on one request.** Each is documented alone;
  no page states whether a request can both retry and fail over, or in what
  order. Checked: `fallbacks.md`, `enterprise-ready-unified-api.md`.
- **Streaming behaviour** — SSE framing, terminal events, keep-alives, in-stream
  errors, cancellation. Nothing is documented for the gateway's own streaming
  path. Checked: the inference error-codes page, the fallbacks page, the
  enterprise unified-API guide, and the index (which lists no streaming page for
  the gateway itself).
- **Any concurrency limit in requests.** No page names one. Checked: the four
  sources listed first in this section.
- **Any documented client-side timeout or read deadline.** No page names one;
  `408` appears only in the "Portkey OR Provider" error table. Checked: the same
  four sources.
- **Any pagination on any endpoint.** No page names a cursor or page parameter.
  Checked: the same four sources.
- **Any idempotency mechanism** — no `Idempotency-Key`, request-id echo, or
  deduplication window is documented for inference. Checked: the same four
  sources.
- **Tier structure or transitions.** There is no tier ladder; the only
  tier-adjacent concepts are the two key types (Workspace/Admin) and the granular
  permission scopes. Checked: the AB03 help page and the index.
- **A live capture of `Retry-After` or of any `429` body.** Every 2026-12-14 probe
  from this workspace was unauthenticated. Checked: the probes in this folder's
  `status-codes.md`.
- **The budget write limits' HTTP surface.** The rate-limits numbers on the
  management page (1,000/hour per user, 2,000/hour per team) are stated; the
  response headers and body for an over-limit write are not. Checked: the budgets
  page.
- **What `246` and `446` look like on the wire.** Listed as status codes; no body
  example. Checked: the inference error-codes page.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.