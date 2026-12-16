# ENVOYGATEWAY — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Agent Router (formerly **Envoy AI Gateway**, theagentrouter.ai) is self-hosted
software with **no fixed URL** — the operator runs it, on their own host, with
their own configuration. So there is no provider-operated status-code table. What
the project documents is narrow and specific: exactly one gateway-generated status
(`429`), and one documented failover trigger configuration.

`ENVOYGATEWAY` is the workspace inventory's slot name; the project renamed itself
to **Agent Router** on 10 September 2026 and is now an Agentic AI Foundation
project. "Same code, same maintainers, same release cadence and Apache 2.0
license. Nothing you deploy is renamed: CRDs and API group are unchanged
(`AIGatewayRoute`, `AIServiceBackend`, `BackendSecurityPolicy`, and the
`aigateway.envoyproxy.io` API group stay as they are); the CLI is still `aigw`;
the `envoy-ai-gateway-system` namespace is unchanged; container images, Helm
charts, and the Go module path are unchanged."

The decisive routing fact about this provider is the **timing of the charge**,
documented verbatim and quoted in full below: token usage "is charged after the
response completes", and the budget check at request time "us[es] usage that has
already been charged". The consequence is that **the request that crosses the
limit succeeds and the next one gets the `429`** — so a `429` on this gateway is
never evidence about the request it landed on.

TRANSIENT OVERLOAD (bench it): `429` from either quota mechanism, and the statuses
the operator lists in the `BackendTrafficPolicy` retry policy (`retryOn.httpStatusCodes`
— the worked example uses `500` — plus the triggers `connect-failure` and
`retriable-status-codes`). Whether an upstream `429` triggers failover is an
operator decision, and the project's documented example does not include it.

PERMANENT REJECTION (refuse it): everything the operator does not list. Because
the retry policy is `BackendTrafficPolicy` configuration, the same upstream status
can be a hard rejection on one deployment and a failover trigger on another —
which makes this the least introspectable provider in the inventory.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | OK — generation complete, proxied from a provider backend. "Your agent speaks one API. You describe providers, credentials, tools, and limits once." | Info | — | `https://www.theagentrouter.ai/` (fetched 2026-12-14; "Capabilities") · `/docs/capabilities/traffic/usage-based-ratelimiting.md` (README/repo docs) |
| `429` | Too Many Requests — the only gateway-generated status either quota mechanism documents. From `QuotaPolicy`: "When all related backend's quota are exceeded, requests are rejected with a `429 Too Many Requests` status code." And: "When all related quota buckets for that model are exceeded, subsequent matching requests receive `429 Too Many Requests`." From usage-based rate limiting: "If the existing charged usage is over the limit, the request is rejected with a 429 status code." | Error (TRANSIENT OVERLOAD — bench it, but against an operator-configured token budget) | Do not retry immediately against the same route. Check whether the operator published a `Retry-After` — the docs do not document one. The only documented recovery is "until enough usage expires from the rate-limit window". | `/docs/capabilities/traffic/quota-policy.md` · `/docs/capabilities/traffic/usage-based-ratelimiting.md` (theagentrouter/agent-router repo, fetched 2026-12-14) |
| `429` — the timing rule | "**Rate Limit Timing**: Token usage is charged after the response completes. When a request is received: Envoy checks the token budget using usage that has already been charged; If the existing charged usage is over the limit, the request is rejected with a 429 status code; If the request is admitted, AI Gateway extracts token usage from the completed response and charges it towards the total." | Error (TRANSIENT OVERLOAD — but attributed to the *previous* request, not this one) | A `429` is evidence that an *earlier* request exhausted the budget. Never attribute the `429`'s cost to the rejected request; attribute it to the last admitted one. | `/docs/capabilities/traffic/usage-based-ratelimiting.md` (fetched 2026-12-14; "Token Usage Behavior", item 2) |
| `429` — streaming | "For streaming responses, token usage is only known after the stream completes and the final usage data has been observed. AI Gateway does not interrupt an already admitted stream if that stream pushes the token count over the configured limit. Instead, the stream completes, its token usage is charged at stream end, and later matching requests are rejected with `429 Too Many Requests` until enough usage expires from the rate-limit window. For example, with a 1,000-token hourly limit, a request that is admitted while the bucket is empty can stream 1,200 tokens successfully. The bucket is then 200 tokens over the limit, and subsequent matching requests are limited until the window has enough capacity again." | Error (TRANSIENT OVERLOAD — the overshoot is by design, not a bug) | An admitted stream is never cut off mid-flight; the overshoot appears on the *next* request. A bench that measures the ceiling by streaming will measure a limit that is systematically exceeded by the length of the last stream. | `/docs/capabilities/traffic/usage-based-ratelimiting.md` (fetched 2026-12-14; "Streaming responses") |
| `429` — QuotaPolicy vs usage-based rate limiting | Two different "all" vs "any" rules. `QuotaPolicy`: "In `Shared` mode, a request is denied only when **all** applicable quota buckets are exhausted; the quota is evaluated for the selected backend." Usage-based rate limiting: "A request is denied when **any** matched rate limit is exceeded." | Error (TRANSIENT OVERLOAD) | The same `429` means "the platform's provider budget is gone" on one policy and "this client hit one of its limits" on the other. The two policies have different scopes — "Backend- and model-scoped" vs "Route/Gateway-scoped" — and a deployment can run both at once. | `/docs/capabilities/traffic/quota-policy.md` (fetched 2026-12-14; "Choosing a Policy" table) |
| `429` — suspended tenant via dynamic metadata | "With token charging, a suspended tenant (`requests_per_unit: 0`) can still complete one already-admitted request before subsequent matching requests are denied. Request-count charging (no response cost) denies immediately." | Error (PERMANENT REJECTION of the tenant, expressed as a `429`) | A `requests_per_unit: 0` override is "a real zero limit and suspends the matching tenant; it does not mean 'use the fallback'". Retrying once more is expected and harmless; retrying beyond that is futile. | `/docs/capabilities/traffic/quota-policy.md` (fetched 2026-12-14; "Dynamic Bucket Limits with `fromMetadata`") |
| `5xx` / `connect-failure` (failover triggers) | The documented failover trigger configuration, not a gateway-emitted code: `retryOn: {httpStatusCodes: [500], triggers: [connect-failure, retriable-status-codes]}`. "With fallback, you can configure multiple upstream providers for a single route, so that if the primary provider fails (due to network errors, 5xx responses, or other health check failures), traffic is automatically routed to a healthy fallback provider." | Error (TRANSIENT OVERLOAD — retried/failed-over by the gateway if configured) | Read the operator's `BackendTrafficPolicy` to know which statuses fail over. The example lists only `500`; adding `429` or `503` is the operator's choice. | `/docs/capabilities/traffic/provider-fallback.md` (fetched 2026-12-14; "Configuring Fallback Behavior") |
| `429` from an *upstream* provider | Not documented as a failover trigger. The provider-fallback example's `httpStatusCodes` list contains only `500`, and the docs do not state that an upstream `429` is retried or failed over. | Error (PERMANENT REJECTION unless the operator adds it) | Treat an upstream `429` as terminal on a default configuration; only a deliberately configured deployment will fail over on it. | `/docs/capabilities/traffic/provider-fallback.md` (fetched 2026-12-14) |
| Quota checks fail open by default | "By default, `controller.quotaRateLimitFailureModeDeny` is `false`. If the dedicated service is absent or unreachable, quota checks fail open and requests continue without enforcement. Set it to `true` if unavailable quota enforcement should reject requests instead." | Info/Warning — the absence of a `429` is not evidence that the quota is enforced | A `429`-free deployment may be unenforced, not unconstrained. Ask the operator which failure mode is set. | `/docs/capabilities/traffic/quota-policy.md` (fetched 2026-12-14; "Prerequisites" tip) |
| Quota silently not applied | "A `perModelQuotas` entry only applies when its `modelName` matches the `modelNameOverride` set on the `AIGatewayRoute` rule's `backendRefs` for the targeted backend. If they do not match, the quota is silently **not** applied." | Info — a silent misconfiguration, not a status | A model whose quota is not applied will never return `429`, which is indistinguishable from an enforced-but-untouched quota. Only the operator can tell the difference. | `/docs/capabilities/traffic/quota-policy.md` (fetched 2026-12-14; the `warning` admonition) |
| Shadow-mode quota | "When `shadowMode` is enabled on a bucket rule, all quota checks are performed (cache lookups, counter updates, telemetry), but the outcome is never enforced — the request always succeeds even if the quota is exceeded." "Shadow mode is configured per bucket rule. It cannot be set on the `defaultBucket`." | Info | A shadow bucket produces telemetry and no `429`s — useful for an operator rolling out a rule, and invisible to a caller. | `/docs/capabilities/traffic/quota-policy.md` (fetched 2026-12-14; "Shadow Mode") |
| Local router route | The standalone router serves an OpenAI-compatible API on the operator's own host: "That starts an OpenAI-compatible router at localhost:1975… Then point any OpenAI-compatible client at `http://localhost:1975/v1`", with the worked example `curl http://localhost:1975/v1/chat/completions`. | Info | The route shape is `{host}:1975/v1/chat/completions` for the local `aigw run` deployment, and `{gateway-host}/...` in Kubernetes. There is no fixed URL to probe. | `https://github.com/theagentrouter/agent-router` README (fetched 2026-12-14; "Quick start") |

## Not established

- **Any status-code table published by the project.** Only `429` is documented as gateway-generated, and only in the two quota pages. No page enumerates the codes the proxy can return. Checked: `https://www.theagentrouter.ai/`, `/docs`, `/docs/capabilities/`, `/docs/capabilities/traffic/quota-policy.md`, `/docs/capabilities/traffic/usage-based-ratelimiting.md`, `/docs/capabilities/traffic/provider-fallback.md`, `/docs/capabilities/traffic/agent-substrate.md`, `/docs/capabilities/traffic/model-virtualization.md`, `/docs/capabilities/traffic/header-body-mutations.md`, the repo README, and the docs page index in the repo (all fetched 2026-12-14).
- **A `Retry-After` header on the `429`.** Not documented anywhere in either quota page. Checked: `/docs/capabilities/traffic/quota-policy.md` and `/docs/capabilities/traffic/usage-based-ratelimiting.md` (fetched 2026-12-14, full read of both).
- **A verbatim `429` body.** Not published. Checked: the same two pages, full read.
- **Kong-style remaining-quota headers** (`X-AI-RateLimit-*` or similar). None are documented; the quota and usage pages describe Redis-backed counters and Envoy's rate limit protocol but publish no client-facing headers. Checked: `/docs/capabilities/traffic/quota-policy.md`, `/docs/capabilities/traffic/usage-based-ratelimiting.md`.
- **Statuses for authentication, ACL, and route-matching failures.** The docs describe "Upstream Authentication", credential isolation, and MCP access control, but no status mapping. Checked: `/docs/capabilities/security/`, `/docs/capabilities/traffic/quota-policy.md` (ReferenceGrant/CEL material read), the docs index.
- **Whether a `503`/`504` from a provider triggers failover by default.** Only `500` appears in the example's `httpStatusCodes`. Checked: `/docs/capabilities/traffic/provider-fallback.md`.
- **Anything observable on the operator's host.** Agent Router has no fixed URL, so no dated probe of any status code was possible. Checked: `rust/docs/providers/ENVOYGATEWAY/README.md` (Verification date 2026-12-13; method "not established from this host — see the inventory row") and `rust/configs/providers.100.md` (ENVOYGATEWAY row: `self-hosted gateway; no fixed URL — operator's own proxy host. Envoy proxy project.`).