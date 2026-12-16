# WANDBINFERENCE — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

W&B Inference is now documented by CoreWeave, and its documentation is the
thinnest in this folder set — one product page, one API reference, one usage-limits
page, one privacy page, and seven support articles. That thinness is itself the
finding: **this platform documents exactly one limit, and it is a concurrency
limit.**

There is no request-rate limit, no token-per-minute limit, and no header of any
kind that reports either. "Concurrency limits protect service quality by capping
how many requests a project or user can have in flight at once." The remedy for
exceeding it is queueing, not backoff-and-retry — "Implement request queuing or
throttling in your application" is listed first, and "Use exponential backoff when
retrying failed requests" second.

Three other behaviours are load-bearing and easy to miss. **The limit is scoped
per project and per user, not per key**: "CoreWeave applies concurrency limits per
Weights & Biases project and per user. For example, if you have three projects in
a team, each project has its own concurrency limit quota." So splitting an account
into more projects gives each one its own ceiling — the only documented
load-spreading lever here. **Streaming is recommended for reasoning models**
because "non-streaming requests can time out if the model takes a long time to
start producing output." And **usage attribution is a header, not a body field**:
`OpenAI-Project: [YOUR-TEAM]/[YOUR-PROJECT]`.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Base URL | `https://api.inference.wandb.ai/v1` | — | `https://docs.coreweave.com/products/inference/serverless/api-reference.md#base-url` (fetched 2026-12-14) |
| Endpoints | Two documented methods: **Chat Completions** (`/chat/completions`) and **List Models** (`/models`), both OpenAI-compatible | A deliberately small surface | `https://docs.coreweave.com/products/inference/serverless/api-reference.md#available-methods` (fetched 2026-12-14) |
| Wire format | "This endpoint follows the OpenAI format for sending messages and receiving responses" | Drop-in for the OpenAI SDK | `https://docs.coreweave.com/products/inference/serverless/api-reference/chat-completions.md` (fetched 2026-12-14) |
| The one documented limit | Concurrency, per project and per user: "Concurrency limits protect service quality by capping how many requests a project or user can have in flight at once. If you exceed the concurrency limit, the API returns a `429 Concurrency limit reached for requests` response. To fix this error, reduce the number of concurrent requests." | The only paced quantity; in-flight, not per-minute | `https://docs.coreweave.com/products/inference/serverless/usage-limits.md#concurrency-limits` (fetched 2026-12-14) |
| Concurrency scoping | "CoreWeave applies concurrency limits per Weights & Biases project and per user. For example, if you have three projects in a team, each project has its own concurrency limit quota." | **More projects means more independent ceilings** — the documented way to spread load | same |
| Concurrency — numbers | Not published for any plan: "Review your plan's concurrency limits and upgrade if needed" | The ceiling is not knowable in advance | same |
| Concurrency — raising it | "If your use case requires increased limits, contact Support to discuss your requirements." | Sales/support, not self-serve | same |
| No request-rate limit | None documented. The usage-limits page documents concurrency, spending caps, and allowances; no RPM appears anywhere | A caller has no per-minute pacing target to respect | `https://docs.coreweave.com/products/inference/serverless/usage-limits.md` (fetched 2026-12-14) |
| No rate-limit headers | No `Retry-After`, no `X-RateLimit-*`, no quota-reading header is named in any article or page | There is nothing to poll for remaining allowance | same; the seven support articles |
| Retry — the documented remedy for 429 | "Implement request queuing or throttling in your application. Use exponential backoff when retrying failed requests." | Queue first, retry second | `https://docs.coreweave.com/support/inference/articles/api-error-code-429-concurrency-limit-rea.md` (fetched 2026-12-14) |
| Retry — the documented remedy for 500 | "**Retry after a brief wait.** Wait a few seconds, then retry your request. For automated retries, use exponential backoff. Contact support if the error persists" | Exponential backoff, no count or ceiling given | `https://docs.coreweave.com/support/inference/articles/api-error-code-500-the-server-had-an-err.md` (fetched 2026-12-14) |
| Retry — the documented remedy for 503 | "**Retry after a short delay**: Wait a few seconds before retrying your request. Use exponential backoff to avoid adding to the congestion." Plus "Spread out requests… Implement request queuing to smooth traffic spikes." | Same shape, plus explicit congestion avoidance | `https://docs.coreweave.com/support/inference/articles/api-error-code-503-the-engine-is-current.md` (fetched 2026-12-14) |
| Retry — the general shape | "Use exponential backoff for retries" appears in the 429 and 500 articles; no attempt limit, no maximum delay, no jitter strategy is specified | The policy is a direction, not a parameter set | the 429 and 500 articles |
| Streaming — enabling | "Setting the `stream` option to `true` returns the model's response incrementally as a stream of chunks" | Standard OpenAI semantics | `https://docs.coreweave.com/products/inference/serverless/response-settings/streaming.md` (fetched 2026-12-14) |
| Streaming — the terminal chunk | "Chunks that carry generated text have entries in `choices`. The last chunk of every stream has an empty `choices` array and a `usage` object with `prompt_tokens`, `completion_tokens`, and `total_tokens`." | Same convention OpenRouter documents and deliberately deviates from | same |
| Streaming — the recommendation for reasoning models | "All hosted models support streaming output. We recommend streaming for reasoning models, since non-streaming requests can time out if the model takes a long time to start producing output." | Streaming is the safer default for reasoning models | same |
| Streaming — error handling | Not documented. The streaming page covers only the happy path and the final usage chunk | An in-stream failure is unevidenced | same |
| Auth — API key | "Create an API key in Forge settings… For the OpenAI Python client, set the `api_key` parameter. For direct API calls, send `Authorization: Bearer API_KEY`." | One credential, one header | `https://docs.coreweave.com/products/inference/serverless/api-reference.md#authentication` (fetched 2026-12-14) |
| Auth — federated access token | "To exchange your application's existing identity token for a bearer credential, see Authenticate serverless inference with workload identity federation" | A second, keyless auth path exists | same |
| Auth — team and project | "If you belong to more than one team or want to attribute usage to a project, specify the team and project names. In code samples, these appear as `[YOUR-TEAM]/[YOUR-PROJECT]`. If you don't specify these, Serverless Inference uses your default team and the project name `inference`." | Defaults exist, so attribution is optional | same |
| Auth — the attribution header | `OpenAI-Project: [YOUR-TEAM]/[YOUR-PROJECT]` — "For optional usage attribution, set the `OpenAI-Project` header to `team/project`" | A non-standard header carries the project scope | `https://docs.coreweave.com/products/inference/serverless/api-reference/list-models.md`; `.../api-error-code-404-model-not-found.md` (fetched 2026-12-14) |
| Auth — the 401 that is not a credential error | "A `401` error with the message "Authentication failed" means your authentication credentials are incorrect, **or your Forge team name or project name is incorrect**." Three causes including two naming errors | A 401 can be a typo in the team or project, not a bad key | `https://docs.coreweave.com/support/inference/articles/api-error-code-401-authentication-failed.md` (fetched 2026-12-14) |
| Model id format | "Model IDs are case-sensitive and typically use the format `provider/model-name` (for example, `meta-llama/Llama-3.3-70B-Instruct`)" | Case matters | `https://docs.coreweave.com/support/inference/articles/api-error-code-404-model-not-found.md` (fetched 2026-12-14) |
| Model catalog | `GET /v1/models` returns "a list of model objects in OpenAI-compatible format" with `id`, `object`, `created`, `owned_by`, `root` per entry — the sample shows `"created": 0` and `"owned_by": "system"` for every entry | A minimal listing: no pricing, no context length, no capability, no free marking | `https://docs.coreweave.com/products/inference/serverless/api-reference/list-models.md` (fetched 2026-12-14) |
| Catalog is gated | The probe returned `401` unauthenticated — unlike OpenRouter's, ZenMux's and Helicone's public catalogs | A caller cannot enumerate models without a key | probe 2026-12-14 |
| Pricing | "Serverless Inference is priced per token, and the rate depends on the model. For model pricing, see Serverless Inference pricing." Per-model pricing lives on a separate marketing page, not in the API | No machine-readable pricing | `https://docs.coreweave.com/products/inference/serverless/usage-limits.md#pricing` (fetched 2026-12-14) |
| Allowances by plan | Each Forge plan has an Inference *allowance* ("also called Inference credits on the pricing page"), used first; "Each month, you're billed for the previous month's usage beyond the allowance" | A monthly included grant, then metered overage | `https://docs.coreweave.com/products/inference/serverless/usage-limits.md#inference-allowances-and-billing-by-plan` (fetched 2026-12-14) |
| Plan behaviour on exhaustion | Free and Academic: "Inference stops until you activate pay-as-you-go for Inference or upgrade your plan." Pro: "Inference continues." Enterprise: "Depends on your contract." | Free/Academic hard-stop; Pro runs on | same |
| Tier transitions — activation | "On Free and Academic plans, activate pay-as-you-go for Inference to keep using Serverless Inference after you use up the included allowance. You activate pay-as-you-go per product, so activating it for Inference doesn't affect other products such as Sandboxes." "Activation doesn't charge your card… You can cancel pay-as-you-go at any time" | A per-product, cancellable, card-free switch | `https://docs.coreweave.com/products/inference/serverless/usage-limits.md#activate-pay-as-you-go` (fetched 2026-12-14) |
| Tier transitions — upgrade paths | "To upgrade your plan, open the Billing page and, in the **Plan summary** section, click **Explore plans** or **Talk to sales**." | Self-serve browse, sales-assisted upgrade | same |
| Pay-as-you-go visibility | "The **Pay-as-you-go** panel on the Billing page is shown only to organization admins and billing admins. Enterprise organizations and some custom plans don't have a **Pay-as-you-go** panel, because their Inference usage is billed under their contract." | A plan-dependent UI difference | same |
| Spending caps | "Each plan has a default spending cap on Serverless Inference usage beyond the included allowance… When your organization reaches its cap, Inference requests return a `402` error." | A hard, published cap that turns into a 402 | `https://docs.coreweave.com/products/inference/serverless/usage-limits.md#default-spending-caps` (fetched 2026-12-14) |
| Cap values by plan | Free **$100/month**; Academic **$100/month**; Pro **$6,000/month**; Enterprise **$700,000/year** | The only published dollar figures on the platform | same |
| Raising a cap | Free: "Upgrade to Pro or Enterprise". Academic: "Contact Support for manual review". Pro and Enterprise: "Contact your account executive or Support for manual review" | Not self-serve above Free | same |
| Spending alerts | "To see Inference usage over time and configure usage and spending alerts: In the tab bar, click **Usage & Alerts**. In the sidebar, click **Inference**." | A warning channel exists | `https://docs.coreweave.com/products/inference/serverless/usage-limits.md#view-billing-and-usage-information` (fetched 2026-12-14) |
| Billing visibility roles | "Organization admins and billing admins can review the organization's plan, Inference allowance, and usage history from the Billing page in Forge." | Two roles can read spend | same |
| Geographic restriction | "Serverless Inference is available only from supported geographic locations, due to compliance and regulatory requirements, including U.S. trade controls. Serverless Inference determines your location from your IP address at the time of each request, and returns a `403` error for requests from other locations." | Per-request IP geolocation, not a per-account flag | `https://docs.coreweave.com/products/inference/serverless/usage-limits.md#geographic-restrictions` (fetched 2026-12-14) |
| Geo list is deliberately unpublished | "CoreWeave doesn't publish the full list of locations that Serverless Inference blocks, because the list changes as regulatory requirements change. To confirm whether your location is supported, email Support." | A caller cannot pre-check its own eligibility | same |
| Zero data retention | "CoreWeave Serverless Inference for models hosted and served directly by CoreWeave uses a zero data retention (ZDR) architecture by default. Customer prompts and model responses ("Inference Content") are processed to fulfill inference requests and are not stored or logged to persistent memory during normal service operations. CoreWeave does not use Inference Content to train models." | ZDR by default, scoped to CoreWeave-hosted models | `https://docs.coreweave.com/products/inference/serverless/privacy-and-security.md` (fetched 2026-12-14) |
| Metadata retained | "Operational metadata, such as token counts and request latency, is retained to operate and bill the service." | Billing metadata survives ZDR | same |
| Exception log window | "In exceptional error conditions, diagnostic logs may contain fragments of Inference Content and are retained for up to 14 days." | A bounded 14-day exception retention | same |
| Opt-in logging changes the posture | "If a customer enables optional services, such as Agent Lens, that log or store Inference Content, such Inference Content is subject to the retention and data use practices of those services." | An opt-in product can defeat ZDR | same |
| Parameter support varies | "Not every model supports every parameter. The endpoint ignores parameters that it doesn't recognize instead of returning an error, so check parameter names for typos." | **A typo is silent** — no error, no message | `https://docs.coreweave.com/products/inference/serverless/api-reference/chat-completions.md` (fetched 2026-12-14) |
| Parameter ranges | `temperature` "Values from 0 through 2 are supported across models"; `top_p` "must be greater than 0 and less than or equal to 1"; `frequency_penalty` and `presence_penalty` "values from -2 through 2"; `top_logprobs` "values from 0 through 20. Positive values require `logprobs` set to `true`" | Published ranges, per parameter | same |
| `max_tokens` vs `max_completion_tokens` | "`max_completion_tokens`… Sets a positive upper bound on generated tokens, including visible output and reasoning tokens"; "`max_tokens`… Accepted for compatibility with older OpenAI clients. Use `max_completion_tokens` in new code." | A deprecation direction, stated in one line | same |
| `seed` | "Seeds the sampler so that repeated requests with the same parameters are more likely to return the same output." | **"More likely", not guaranteed** — a soft determinism claim | same |
| Streaming and reasoning `effort` | `reasoning_effort` accepts "`low`, `medium`, and `high`; additional accepted values and their behavior depend on the model" | A parameter whose valid set is per-model | same |
| Playground | "Navigate to https://forge.coreweave.com/inference to explore available models and try them out in the Playground." | A hosted UI for trying models | `https://docs.coreweave.com/products/inference/serverless.md` (fetched 2026-12-14) |
| Usage examples and integrations | Published usage examples, an OpenClaw integration tutorial, and a UI guide | A small but real supporting surface | same |
| Dedicated Inference is separate | "To manage Dedicated Inference gateways, deployments, and capacity claims, see the Dedicated Inference API reference. To compare Serverless Inference, Dedicated Inference, and Inference on CKS, see About CoreWeave Inference." | Three deployment options; this folder covers only Serverless | `https://docs.coreweave.com/products/inference/serverless/api-reference.md` (fetched 2026-12-14) |
| Docs redirect | `https://docs.wandb.ai/inference/` 301-redirects to `https://docs.coreweave.com/products/inference/serverless` | The W&B docs host is retired in favour of CoreWeave's | probe 2026-12-14 |
| Docs index is gated | `https://docs.coreweave.com/inference/llms.txt` returns a login redirect, while individual `/docs/**/*.md` pages are public | The index is behind auth; the pages are not | probes 2026-12-14 |
| Support channel | One address for everything: `forge-support@coreweave.com` — quoted in the 401, 402, 403-gateway, 404 and 500 articles and the usage-limits page | A single support address | all seven articles |

## Not established

Listed rather than guessed:

- **Any request-rate or token-rate limit, and any header reporting one.** The
  usage-limits page documents concurrency, allowances and spending caps only.
  Checked: `https://docs.coreweave.com/products/inference/serverless/usage-limits.md`
  in full, all seven support articles, and the API reference.
- **The concurrency-limit numbers for any plan.** "Review your plan's concurrency
  limits" is the whole statement. Checked: the usage-limits page's Concurrency
  section and the 429 article.
- **Any documented idempotency key or request-deduplication header.** None is
  named. Checked: the API reference, the chat-completions reference, the
  list-models reference and the error articles.
- **Any pagination on any endpoint.** `GET /v1/models` returns one list with no
  cursor or page parameter; no other listing endpoint is documented. Checked: the
  list-models reference and the probe.
- **Any documented client-side or server-side timeout.** `503` is capacity
  overload, not a deadline; the streaming page warns non-streaming reasoning
  requests "can time out" without a value. Checked: the streaming page and the
  error articles.
- **Streaming error semantics** — in-stream failure events, keep-alives,
  cancellation behaviour, and whether a mid-stream failure is recoverable. The
  streaming page documents only the happy path and the final usage chunk. Checked:
  `https://docs.coreweave.com/products/inference/serverless/response-settings/streaming.md`.
- **Whether concurrency counts a request that is queued rather than rejected.**
  "Requests exceeding your current concurrency limit may be queued" is not stated;
  the article says "additional requests are rejected with a `429` status code".
  Checked: the 429 article.
- **Whether a `429` carries `Retry-After`.** No header is named. Checked: the 429
  article and the usage-limits page.
- **Whether the geo-block is applied before or after authentication.** The probe
  was unauthenticated and answered 401, so the order is unestablished from this
  workspace. Checked: the probes and the geographic-restrictions section, which
  says only "determines your location from your IP address at the time of each
  request".
- **The full list of blocked countries.** Deliberately unpublished. Checked: the
  geographic-restrictions section.
- **Per-model pricing in machine-readable form.** "For model pricing, see
  Serverless Inference pricing" links to a marketing page, and `GET /v1/models`
  is gated. Checked: the usage-limits page, the models reference, and the probe.
- **A live capture of any limited-path message.** Every 2026-12-14 probe was
  unauthenticated and answered 401. Checked: the probes in `status-codes.md`.
- **Whether a model is free, and how.** The list-models response carries no
  pricing field, the catalog is gated, and no page in the Serverless Inference set
  mentions a free-tier model set. The free tier on this platform is an
  *allowance* on a plan, not a `:free` model variant. Checked: the usage-limits
  page, the pricing page reference, the list-models reference and the probe.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.