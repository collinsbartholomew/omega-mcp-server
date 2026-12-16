# TOKENROUTER — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

TokenRouter is a prepaid-wallet gateway whose limit model is **balance-tiered
concurrency**, not a request quota. That is the single most consequential fact in
this folder: a caller that paces requests per minute is optimising the wrong
quantity, and the ceiling it must respect moves as the balance moves.

"To keep the Platform stable and secure and to manage the risks of a prepaid
service, each account has a maximum number of concurrent (simultaneous) requests
based on its current real-time balance. Maintaining a higher balance raises your
available concurrency." The published schedule:

| Account real-time balance | Maximum concurrency |
| - | - |
| Over $500 | Standard concurrency limit |
| $200–$500 | 80 |
| $100–$200 | 30 |
| $30–$100 | 15 |
| $10–$30 | 10 |
| Over $0 up to $10 | 5 |

Evidence: `https://www.tokenrouter.com/docs/rate-limits-concurrency/` ("Last
Updated: Sep 2, 2026", fetched 2026-12-14). "These thresholds and values may
change at any time." Note what the top row does **not** do: "Over $500" buys "the
standard concurrency limit", a phrase the docs never define numerically — so the
largest tier is an unnamed constant, and the doc declines to say what it is.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Base URL | `https://api.tokenrouter.com/v1` | — | `https://www.tokenrouter.com/docs/faq/` item 13 (fetched 2026-12-14) |
| Wire formats | "TokenRouter supports both OpenAI-compatible and Claude SDK integrations." A model page lists per-model "API formats: openai, openai-response" and routes `POST /v1/chat/completions` and `POST /v1/responses` | Two formats, per-model routes | `https://www.tokenrouter.com/docs/faq/`; `https://www.tokenrouter.com/models/deepseek/deepseek-v4.1-flash-1017-free/` (fetched 2026-12-14) |
| Integration cost | "getting started is as simple as switching your base URL to https://api.tokenrouter.com/v1 and using your TokenRouter API key" | Drop-in for an existing OpenAI/Anthropic client | `https://www.tokenrouter.com/docs/faq/` item 13 (fetched 2026-12-14) |
| Concurrency limit — the mechanism | "each account has a maximum number of concurrent (simultaneous) requests based on its current real-time balance" | Concurrency, not rate, is the enforced quantity on the inference plane | `https://www.tokenrouter.com/docs/rate-limits-concurrency/` (fetched 2026-12-14) |
| Concurrency — the schedule | See the table above: 5 / 10 / 15 / 30 / 80, and an undefined "standard" above $500 | The ceiling is a step function of the wallet balance | same |
| Concurrency — volatility | "These thresholds and values may change at any time." | The schedule is not a contract | same |
| Concurrency — the three outcomes | "Requests exceeding your current concurrency limit may be queued, throttled, or rejected." | An over-limit request is not necessarily a failure — it may be queued | same |
| Concurrency — independence from balance suspension | "Concurrency limits are separate from, and applied in addition to, any suspension or limitation of the Services for insufficient balance or other reasons under the Terms of Use." | Two independent failure modes: a concurrency ceiling and a balance suspension | same |
| Rate limits — the Terms' scope | "we apply usage limits to the Services, including limits on request rate, requests per minute (RPM), concurrency (the number of simultaneous or in-flight requests permitted for an account), throughput, and similar operational parameters (collectively, "Usage Limits")" | Four named quantities; only concurrency has a published schedule | `https://www.tokenrouter.com/docs/conditions-of-use/` §3.7 (fetched 2026-12-14) |
| Rate limits — they are dynamic | "Usage Limits may be dynamic and may vary based on your account's real-time balance, funding status, historical usage, model or provider selected, risk signals, and other operational and compliance criteria we determine from time to time." | The limit is a function of inputs the caller cannot observe | same |
| Rate limits — the prepaid rationale | "because the Services operate on a prepaid basis, accounts with lower real-time balances may be subject to reduced concurrency and reduced request rates in order to limit the risk of negative balances, non-payment, and abuse. Maintaining a higher real-time balance may result in higher applicable Usage Limits, up to the standard limits for the applicable Service." | The limit is a credit-risk control, not a capacity control — paying raises it | same |
| Rate limits — not an SLA | "Usage Limits are an operating characteristic of the Services and do not constitute a warranty, guarantee, or service level commitment regarding throughput, latency, concurrency, or availability, except as expressly set forth in a separate written agreement signed by ATR." | No throughput guarantee outside a signed agreement | same |
| Rate limits — mutability | "We may add, remove, modify, raise, or lower Usage Limits at any time in our sole discretion, with or without individual notice." | The operator can be re-benched without notice | same |
| Rate limits — escaping them is a violation | "use the Services in a manner that circumvents usage limitations, billing controls, privacy controls, routing controls, or technical safeguards" is prohibited, as is "registering multiple accounts with false identities to circumvent usage limits, billing rules, or security controls" | Multi-account rotation to dodge a limit is a documented ToS violation | `https://www.tokenrouter.com/docs/conditions-of-use/` (fetched 2026-12-14) |
| Raising a limit | "TokenRouter can support custom RPM and TPM limits for enterprise customers and high-volume use cases… Higher limits may depend on the selected models, provider capacity, usage patterns, commercial terms, and technical feasibility. To request higher rate limits, please contact our business team through the Contact Us form." | Raising a limit is a sales conversation, not a self-serve action | `https://www.tokenrouter.com/docs/faq/` item 9 (fetched 2026-12-14) |
| Management-plane rate limits | "Every endpoint is additionally protected by a per-management-key, per-endpoint rate limiter (ManagementKeyRateLimit), applied right after authentication. The limit is keyed by (management_key_id, endpoint), so each endpoint is counted independently — exhausting one endpoint does not block the others for the same key." | Per-endpoint counters on the management plane | `https://www.tokenrouter.com/docs/management-api-documentation/` (fetched 2026-12-14) |
| Management-plane limiter backend | "When a Redis backend is enabled the limiter uses a sliding window; otherwise it falls back to an in-process limiter. Both share the same per-endpoint thresholds below." | Two implementations, same thresholds | same |
| Management-plane thresholds | `GET /api/management/api-keys`, `GET /api/management/org/api-keys`, `PUT /api/management/api-keys/enable`, `PUT /api/management/api-keys/disable`, `PUT /api/management/api-keys/quota`, `GET /api/management/self/wallet`, `GET /api/management/member/wallet` → **10 requests / 60s**. `GET /api/management/export/hour/usages` → **2 / 60s**. `GET /api/management/hour/usages` → **60 / 60s**. "(any other endpoint — default)" → **60 / 60s** | The export endpoint is the tightest at 2 per minute | same |
| Management-plane limit response | `429` with `too many requests, please try again later` | One documented message for the whole class | same |
| Failover | "To improve production reliability, TokenRouter supports multi-provider routing and fallback. When a provider becomes unavailable or unstable, TokenRouter can route requests to another available provider where supported" — and "the system can automatically switch to available channels when one route degrades or fails" | Failover is on by default, with no caller configuration documented | `https://www.tokenrouter.com/docs/faq/` item 3; `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` (fetched 2026-12-14) |
| Failover — the caveat | "TokenRouter can route the request to another available provider for the same or compatible model, **depending on routing configuration and provider availability**." "This process is designed to be transparent to users" | Failover is best-effort and model-scoped; the caller cannot always tell it happened | `https://www.tokenrouter.com/docs/faq/` item 10 (fetched 2026-12-14) |
| Failover — the same provider name appears twice | "switching your base URL to https://api.tokenrouter.com/v1 and using your TokenRouter API key" | A drop-in for an existing client | `https://www.tokenrouter.com/docs/faq/` item 13 |
| Routing architecture | "Dynamic Global Routing: Leverage globally distributed service nodes that automatically select the optimal path based on real-time network conditions." "With multi-channel upstream support, official model access, and self-hosted inference cloud, TokenRouter automatically maintains continuity when a route becomes unstable." | Three upstream classes: multi-channel, official, and self-hosted cloud | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §2.1 (fetched 2026-12-14) |
| Concurrency for enterprise | "Global High-Concurrency, Low-Latency Delivery: Backed by global service nodes and deep partnerships with model providers, TokenRouter offers more stable capacity, higher concurrency, and lower latency for cross-region enterprises." | Enterprise accounts get higher ceilings | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §3.1 (fetched 2026-12-14) |
| Caching | "Smart Caching: Reduce unnecessary token usage and lower cost through intelligent request filtering and result reuse." | A caching layer exists; no API or header is documented for it | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §2.1 (fetched 2026-12-14) |
| Cost governance | "Real-Time Cost Governance: Monitor and control usage with automated mechanisms before, during, and after requests to reduce the risk of abnormal spend." | Controls exist at three points in a request's life | same |
| Billing units | "usage may be billed by input tokens, output tokens, cached tokens, requests, images, videos, audio, or reasoning tokens" | Seven billing units depending on model and provider | `https://www.tokenrouter.com/docs/faq/` item 6 (fetched 2026-12-14) |
| Platform fee | "No, TokenRouter currently does not charge platform fees for using Personal or Enterprise software features." | Zero software fee; model usage still charged | `https://www.tokenrouter.com/docs/faq/` item 8 (fetched 2026-12-14) |
| Payment rails | "TokenRouter primarily uses Stripe as its payment channel and uses US dollars as the base billing currency… TokenRouter does not charge users any payment processing fee for Stripe payments." | Stripe, USD, no processing fee | `https://www.tokenrouter.com/docs/faq/` item 11 (fetched 2026-12-14) |
| Data retention | "TokenRouter adheres to strict Zero Data Retention (ZDR) policies. The platform only logs request metadata (like the model used, timestamp, and cost) and never stores your prompts or generated completions." | No prompt/response retention by default | `https://www.tokenrouter.com/docs/faq/` item 4 (fetched 2026-12-14) |
| Metadata retained | "request timestamps, model identifiers, token counts, latency metrics, account identifiers, billing records, IP addresses, and request headers, for routing, billing, security, fraud prevention, abuse prevention, analytics, support, and compliance" | A defined metadata set is kept even under ZDR | same |
| No-training posture | "We does not use any User Inputs, Outputs, or derivatives thereof to train, fine-tune, improve, or develop any AI model… We seek to include providers in our routing pool that are subject to no-training commitments for API-submitted data" | A routing-pool selection criterion, not a guarantee per provider | `https://www.tokenrouter.com/docs/conditions-of-use/` §4.4 (fetched 2026-12-14) |
| Identity shielding | "ATR may act as a secure proxy and forward Inputs to third-party Model Providers or managed enterprise endpoints. Where technically feasible and operationally appropriate, ATR aggregates requests under its own enterprise identity and strips, abstracts, or withholds user-identifiable metadata, such as end-user IP addresses, device identifiers, and similar end-user identity markers" | Upstream requests are de-identified where feasible | `https://www.tokenrouter.com/docs/conditions-of-use/` §4.3 (fetched 2026-12-14) |
| Default storage policy | "Inputs and Outputs are ordinarily processed in active memory and are purged after the applicable response is delivered." Content is written to persistent logs only for opt-in debugging, incident investigation, or legal requirement | In-memory by default | `https://www.tokenrouter.com/docs/conditions-of-use/` §4.5 (fetched 2026-12-14) |
| Security standards | "encryption in transit using TLS 1.2 or higher, role-based or least-privilege access controls, logging and auditing of privileged access, and restriction of internal access to authorized personnel with a need to know" | A documented baseline | `https://www.tokenrouter.com/docs/conditions-of-use/` §4.7 (fetched 2026-12-14) |
| API key validity | "TokenRouter API Keys are not permanent and have a maximum validity period of 30 days. We may, in our sole discretion, require Customer to create new keys to resume service" | **Every key expires in 30 days at most** — a rotation schedule is mandatory, not optional | `https://www.tokenrouter.com/docs/conditions-of-use/` §4.2 (fetched 2026-12-14) |
| Key format | `sk-` prefix, masked in listings as `sk-abcd**********wxyz`; "The key is located by its full plaintext value (with or without the sk- prefix)" | Two accepted spellings for the same key | `https://www.tokenrouter.com/docs/management-api-documentation/` §1.3 (fetched 2026-12-14) |
| Key lifecycle | `status` is `1->enable 2->disable`; `expired_time` is `-1->Never-Expires 1xxxxxxxx->Expiry date UTC timestamp`; `unlimited_quota` is `true->No-Limit false->Limit by remain_quota` | Three independent key properties, each with an in-band enum | `https://www.tokenrouter.com/docs/management-api-documentation/` §1.1 (fetched 2026-12-14) |
| Key masking | "Returned key values are masked; internal auto-increment ids are never exposed." | The management API will not return a usable secret | same |
| Per-key quota | `PUT /api/management/api-keys/quota` with `unlimited_quota` and `remain_quota`; "When unlimited_quota is true the key becomes unlimited and remain_quota is ignored" | Per-key spend caps via the management plane | `https://www.tokenrouter.com/docs/management-api-documentation/` §2.1 (fetched 2026-12-14) |
| Management auth | "Every endpoint requires a Management Key passed in the Authorization header as a Bearer token" — a **different key type** from the inference API key | Two credentials in play | `https://www.tokenrouter.com/docs/management-api-documentation/` (fetched 2026-12-14) |
| Management middleware | "The middleware (ManagementKeyForAuth) resolves the key to its owning user and writes the user / org context for the handlers." | Auth is a named, ordered middleware — hence the documented bypass `401` | same |
| Management rate limiter | "(ManagementKeyRateLimit), applied right after authentication" | The limiter runs after auth, which is why its documented failure mode is a `401` | same |
| Org key listing | `GET /api/management/org/api-keys` — "Available only when the management key's owner belongs to an organization"; "you are not currently an enterprise super administrator" otherwise | Org listing is super-admin-gated | `https://www.tokenrouter.com/docs/management-api-documentation/` §1.2 (fetched 2026-12-14) |
| Pagination — key listing | `page` (default 1) and `page_size` (server default); response carries `page`, `page_size`, `total`, `items` | Offset pagination with a total count | `https://www.tokenrouter.com/docs/management-api-documentation/` §1.1 (fetched 2026-12-14) |
| Pagination — usage listing | `page` (fallbacks: `p`), `page_size` (max 1000, fallbacks `ps`, `size`), plus a documented cap message "The current requested page size is limited to 3000 items." for values over 3000 | Three parameter aliases and **two different caps** (1000 documented, 3000 enforced) | `https://www.tokenrouter.com/docs/management-api-documentation/` §4.2 (fetched 2026-12-14) |
| Time-range window | Both usage endpoints: "If neither is provided: defaults to the last 10 minutes (end = now, start = now − 600)". "If only one is provided: the missing bound is filled in (end defaults to now; start defaults to end − 600)." "The range must not exceed 1 hour" | A hard 1-hour ceiling on any usage query | `https://www.tokenrouter.com/docs/management-api-documentation/` §4.1–4.2 (fetched 2026-12-14) |
| Range inclusivity | The JSON listing's range is "strictly limited to 1 hour (inclusive)"; the CSV export's is "must not exceed 1 hour" | The two endpoints differ at the boundary | same |
| CSV export shape | Columns `request_id, email, key_name, model_name, task_id, prompt_tokens, completion_tokens, cache_creation_tokens, cache_tokens, cost, created_at`; "cost is computed as quota ÷ QuotaPerUnit, rounded to 6 decimal places"; "The file is UTF-8 with a BOM (Excel-friendly). Rows are streamed in batches (no enforced ordering on created_at)." | A BOM and no ordering guarantee | `https://www.tokenrouter.com/docs/management-api-documentation/` §4.1 (fetched 2026-12-14) |
| Usage totals | `total` is "Total number of matched records over the whole range"; `total_cost` is "Sum of cost over the whole matched range (SUM(quota) ÷ QuotaPerUnit, rounded to 4 decimals). **Not limited to the current page.**" | Totals are range-scoped, not page-scoped | `https://www.tokenrouter.com/docs/management-api-documentation/` §4.2 (fetched 2026-12-14) |
| Wallet caching | "Results are cached in Redis for 1 minute" on both wallet endpoints | A 60-second staleness window on balance reads | `https://www.tokenrouter.com/docs/management-api-documentation/` §3.1–3.2 (fetched 2026-12-14) |
| Wallet fields | `topUpBalance`, `voucherEfficientAmount`, `toppedUpSpent`, `voucherSpent`; member wallet: `quotaTotal`, `quotaRemaining`, `quotaSpent` | Two balance concepts: purchased top-up and non-expired voucher | same |
| Voucher semantics | `voucherEfficientAmount` is "Currently valid (non-expired) voucher balance" | Promotional credit is tracked separately and expires | same; `https://www.tokenrouter.com/docs/conditions-of-use/` §5.7 (fetched 2026-12-14) |
| Voucher legal status | "all such credits and incentives have no cash value, are non-transferable, and are non-refundable. We may revoke, suspend, modify, or expire such credits or incentives at any time in the event of abuse, misuse, fraud, misrepresentation, sanctions risk, or breach" | Vouchers are revocable at will | `https://www.tokenrouter.com/docs/conditions-of-use/` §5.7 (fetched 2026-12-14) |
| Refunds | "all Fees, prepaid balances, wallet top-ups, committed amounts, and other sums paid or payable … are non-cancellable, non-refundable, non-interest-bearing, and non-transferable." A balance "does not create a deposit account, stored-value account, escrow account, trust account, or any right of withdrawal or redemption" | Prepaid balance is a contractual prepayment, not money | `https://www.tokenrouter.com/docs/conditions-of-use/` §5.6 (fetched 2026-12-14) |
| Member quotas (enterprise) | "Once an enterprise administrator creates a member and completes quota allocation, that member can log in and start using TokenRouter's features." | Members are provisioned, not self-serve | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §3.4 (fetched 2026-12-14) |
| Enterprise roles | "Super Admin, Admin, and Member" | Three roles | same |
| Enterprise billing | "All usage is billed to the organization account, with centralized billing and permission management. No more personal top-ups or reimbursement processes." | One payer | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §3.1 (fetched 2026-12-14) |
| Enterprise analytics | "View activity, cost, and usage trends from an organization-wide perspective. Analyze by model, member, time, and more" | Org-wide dimensions | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §3.1 (fetched 2026-12-14) |
| Audit trail | "Every request, every token consumed, and every access record can be traced back to the corresponding member and model for internal governance, review, and audit." | Per-token traceability | same |
| Usage Logs filters | Enterprise: "Filter request records by member, model, API Key, time range, and other dimensions." Personal: "Use filters to narrow results by key, time, or other criteria." | Log query dimensions | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §2.7, §3.5 (fetched 2026-12-14) |
| Support | "Join the TokenRouter Discord community" or the Contact Us form; a status page at `https://status.tokenrouter.com` | Discord-first support | `https://www.tokenrouter.com/docs/faq/` item 5 (fetched 2026-12-14) |
| Service status | "Click Service Status to view TokenRouter service availability, incidents and scheduled maintenance." | A dedicated status page | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §4 (fetched 2026-12-14) |
| Model catalog | "The Models page helps you browse available models and compare pricing… View input, output, and cache pricing on each model card." 188 model URLs in the sitemap | Pricing is per-model and public on the website | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §2.4; `https://www.tokenrouter.com/sitemaps/models.xml` (fetched 2026-12-14) |
| Catalog via API is gated | `GET /v1/models` returns `401` unauthenticated | The machine-readable catalog needs a key, unlike the public model pages | probe 2026-12-14 |
| Free-model id conventions — two of them | Two of the 188 catalog URLs carry free markers: `models/deepseek/deepseek-v4.1-flash-1017-free/` and `models/nvidia/nemotron-3-nano-omni-30b-a3b-reasoning%3Afree/`. Both resolve to pages showing "Input price: $0.0000 per 1M tokens" and "Output price: $0.0000 per 1M tokens", and both pages state the identifier to use verbatim: `deepseek/deepseek-v4.1-flash-1017-free` and `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free` | Free-ness is visible in the id, and the two suffixes differ. **This folder's README records "Marks free ids with a suffix: false"; the catalog as probed 2026-12-14 carries two free-marked ids under two different conventions. The README was left as-is per the operator's instruction, and the divergence is recorded here rather than resolved by guesswork.** | `https://www.tokenrouter.com/sitemaps/models.xml` and the two model pages above (fetched 2026-12-14) |
| Docs hosting | The whole docs site is a React SPA that also ships a server-rendered `tr-seo-static` fallback; the Content Management System at `cms.tokenrouter.com` rejects unauthenticated API access with `403` | Docs are readable without JS via the prerendered HTML | probes 2026-12-14 |
| Docs freshness | The rate-limits page is stamped "Last Updated: Sep 2, 2026"; the Conditions of Use "Last Updated: November 25, 2026" | Both policies are dated and recent | `https://www.tokenrouter.com/docs/rate-limits-concurrency/`; `https://www.tokenrouter.com/docs/conditions-of-use/` (fetched 2026-12-14) |

## Not established

- **Any inference-plane rate-limit numbers or headers.** The only published schedule
  is the concurrency one; no RPM/TPM default is given, and no `Retry-After` or
  `X-RateLimit-*` header is named anywhere. Checked: the rate-limits-concurrency
  page, the Conditions of Use §3.7, the FAQ item 9, and the management API
  reference.
- **Retry and backoff semantics anywhere.** No page documents a retry count, a
  backoff schedule, jitter, or a `Retry-After` honouring rule for either plane.
  Checked: the six TokenRouter documents listed in this file plus the docs sitemap.
- **Streaming behaviour** — SSE framing, terminal events, keep-alives, in-stream
  errors, cancellation. Nothing is documented. Checked: the same six documents.
- **Any documented client-side or server-side timeout.** No page names one; `408`
  appears nowhere in TokenRouter's documentation. Checked: the same six documents.
- **Any idempotency mechanism.** No `Idempotency-Key`, request-id echo, or
  deduplication window is documented for inference. The `request id` in the 401
  body is a correlation handle, not an idempotency token, and the Usage Logs'
  `request_id` is likewise a log key. Checked: the management API reference, the
  feature guide, the FAQ and the Terms.
- **Tier structure or transitions.** There is no tier ladder: the two named
  editions are Personal and Enterprise, described as a product split ("Personal
  balance" vs "Unified enterprise balance"), not as upgradeable states, and the
  concurrency schedule is driven by balance rather than by edition. Checked:
  `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` §1 and the
  rate-limits-concurrency page.
- **Whether the concurrency schedule differs between Personal and Enterprise.** The
  page says nothing about edition. Checked: the rate-limits-concurrency page in
  full.
- **The value of the "Standard concurrency limit" for balances over $500.** It is
  named but never quantified. Checked: the same page.
- **What "queued" and "throttled" concretely do** — whether a queued request
  eventually completes, and how long a throttled one waits. Checked: the same page.
- **A live capture of any limited-path message.** Every 2026-12-14 probe was
  unauthenticated. Checked: the probes recorded in `status-codes.md`.
- **The models API's schema** — `GET /v1/models` returns `401` unauthenticated, so
  its response shape (and whether it carries pricing, context length or free markers)
  could not be observed. Checked: probe 2026-12-14. The public model *pages* carry
  pricing, but the API payload is unestablished.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.