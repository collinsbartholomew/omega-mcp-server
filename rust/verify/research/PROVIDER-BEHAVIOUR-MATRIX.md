# Provider behaviour matrix — the real-world layer above the per-family docs

**Status:** research only. No source file was read for editing purposes, no cargo run, no service touched. This file is one of the two artifacts written for the operator's instruction *"EXPAND ON ALL RESEARCH AND ANALYSIS AND PUT REALWORLD SCENARIOS ON ALL YOUR TESTS"*.
**Date:** 2026-12-16 · **Model:** stepfun-ai/step-5-preview.
**Scope:** all 100 provider folders in `rust/docs/providers/` (the folder count is 100; `PROGRESS.md` and `README.md` in that directory are files, not families). Every row cites a `file:line` in this workspace or a doc URL recorded inside the family's own `behaviours.md`/`status-codes.md`/`messages.md`. A pair I cannot cite goes in **Section NE** (not established) rather than being guessed.
**Method:** the four per-family docs (`README.md`, `status-codes.md`, `messages.md`, `behaviours.md`) already hold the format-level facts. This file is the layer above them: what a *real* deployment does to a router, a bench, and an operator, and what the tool (`omega-bridge` + `omega-autosvc`) believes because of it. Tool-side rules that apply to **every** family are stated once in **Section 0** with code citations, then each scenario section references them.

**Verdict labels used below**
- `LIES` — the family answers 200 (or another healthy-looking status) on a route while serving nothing on the inference path.
- `TRUTHFUL-200` — a 200 is real evidence of liveness, but *not* of keyless inference (public catalog, gated inference).
- `DEAD` — the endpoint is gone (DNS, retirement, decommission) and no client-side repair exists.
- `CHARGES-BEFORE` / `CHARGES-AFTER` — whether money moves before or after the response the caller is waiting on.
- `RETRYABLE` / `TERMINAL` / `OPERATOR` — bench-and-rotate, stand-down, or a human must act.
- `NE` — not established from any cited source; listed in Section NE.

---

## Section 0 — cross-cutting tool-side rules (apply to every family)

These are the tool's own answers to the operator's six questions, cited to code. Every scenario section below is read through this lens.

### 0.1 The status table that decides rotate vs stand-down vs caller's problem

`limit_scope()` maps an upstream status to what the bridge benches (`rust/crates/omega-bridge/src/upstream.rs:35-80`):

| status | scope | what the tool does | operator meaning |
|---|---|---|---|
| `0` (transport failure) | **Account** | "the host did not answer at all, so no model on the account is reachable until it does" (`upstream.rs:37-39`) | stand-down the account; DNS/host problem |
| auth failure (`401/403/402` via `is_auth_failure`, body-consulted) | **Account** | "The key itself is rejected, out of credit, or forbidden: no model on the key will answer while that holds" (`upstream.rs:41-44`) | OPERATOR — fix the key or the bill |
| `429` | **Model** | "A rate limit is per model… a model's limit must leave that account serving every other model and every other account serving that one" (`upstream.rs:45-51`); a 429 "rotates to the second account and benches only the pair" (test `server.rs:3506`) | RETRYABLE after the wait; bench-and-rotate |
| `404`, `410` | **Model** | "The model is not routable on this key" (`upstream.rs:52-53`) | TERMINAL for that pair (retired/decommissioned id) |
| `423` | **Model** | Scaleway quota lock — "not transient and it is not the caller's" (`upstream.rs:54-59`) | OPERATOR (config change) |
| `≥500` (incl. non-standard `529`) | **Model** | "the queue depth of that model's endpoint, so it benches that pair for the short stand-down and nothing else… covers the non-standard 529 that Baseten, OVH (where discoverable) and IONOS answer" (`upstream.rs:68-75`) | RETRYABLE — short overload stand-down |
| `400/408/409/413/422/425` | **None** | "Request-level statuses… the caller's to fix" (`upstream.rs:76-78`); passed through untouched (`server.rs:1541-1543`) | the caller's request is wrong |

The short stand-down is the operator's budget: `overload_bench` defaults to **30 s** (`server.rs:38-41,67`), applied by `short_stand_down(after, bench)` (`upstream.rs:118`). A queue depth "clears in" the bench window; a 429's own `Retry-After` can extend it (`retry_after_from`, `upstream.rs:107-133`, accepts whole seconds or HTTP-date).

The body is consulted **only** where the bare status table says `None` (`limit_scope_with_body`, `upstream.rs:88-104`): AI21 "publishes no error documentation at all, and the audit recorded its missing credential arriving as **400** while a wrong key arrives as 401" — judged on status alone the bridge "would file AI21's rejected key as 'the caller's to fix', relay it without benching, and offer the same dead key the next request" (`upstream.rs:92-101`). This is the one place a family's undocumented status *changes the verdict*: AI21's dead key is Account-scoped by body, not by status.

### 0.2 The silent-200 defence (the `liveness_is_health_answer` caveat, enforced in code)

A 2xx that carries no completion is treated as a lying health answer: "GitHub Models answers a plain-text `OK` on every route, credential or not. Relaying it hands an agent a 200 it cannot parse, and calling it a success clears the bench that was protecting the family, so the dead account stays in rotation forever" (`server.rs:1555-1561`). The bridge benches the **account** for the short stand-down, continues rotation, and answers the caller with `SILENT_UPSTREAM_STATUS = 502` (`upstream.rs:413,429`; `server.rs:1583-1596`). The machine-readable caveat list is `rust/crates/omega-autosvc/provider-probes.json`: `githubmodels` and `hyperbolic` carry `liveness_is_health_answer: true`; `qianfan` carries `rate_limit_before_auth: true`. **What the tool believes:** a 200 from these families is never evidence of a served model; the rotation keeps protecting the family until a real completion appears.

### 0.3 Where the tool puts the credential, and where it must not

- **Default:** `Authorization: Bearer <key>` (`credential_headers`, `server.rs:403-409`).
- **Family override:** an account that names its own key header sends the **bare key** under that name — "an account that names its own key header (`x-api-key` for AgentRouter) sends the bare key under that name, because the WAF in front of that upstream refuses a bearer token" (`server.rs:396-402,410-415`). The operator's live family `AGENTROUTER` (`agentrouter.org`, Anthropic-style gateway) is exactly this: `api_key_header: "x-api-key"` plus three WAF wire-image headers (`User-Agent: claude-cli/…`, `anthropic-version`, `anthropic-beta`) that must ride along because "AgentRouter's `/v1/models` route only answers to the Claude Code wire-image headers" (`rust/crates/omega-autosvc/src/config.rs:1611-1628`; round-trip test `config.rs:1688-1707`).
- **Client credentials never leak upstream:** `WITHHELD_UPSTREAM_HEADERS = [authorization, x-goog-api-key, x-api-key, api-key, host, content-length]` (`upstream.rs:196-202`); the account's key replaces whatever the client sent.
- **Inbound:** the bridge accepts `Authorization: Bearer`, `x-goog-api-key`, or `x-api-key` headers (`server.rs:1287-1296`), and a `?key=` **query** credential **only on the Gemini surface** — "The query-string credential is a URL component and only the Gemini surface's contract puts a key there, so it is accepted nowhere else… every other surface authenticates through headers alone" (`server.rs:1273-1277,1298-1303`; test `the_query_credential_authorises_the_gemini_route`, `server.rs:1126-1129`).

### 0.4 The nested-model-id rule and what the bridge serves back

`served_id(family, upstream_id)` = family + "/" + the provider's own id **in full**, stripping any leading family prefix so the prefix appears exactly once; "Nested ids (`moonshotai/kimi-k3.1-pro`) keep every segment" (`catalog.rs:111-118`; test `served_id("nvidia", "nvidia/moonshotai/kimi-k3.1-pro")`, `catalog.rs:918`). `family_of` = the segment **before the first slash** (`catalog.rs:246-252`), so a two-slash id still resolves to its family. The served `CatalogEntry.id` carries "exactly one family prefix" while `CatalogEntry.model` "keeps the full id the provider accepts" (`catalog.rs:378-382`). The bare id passed upstream strips the family prefix: `bare_model_id("nvidia2/moonshotai/kimi-k3.1-pro", "nvidia2") → "moonshotai/kimi-k3.1-pro"` (`rust/crates/omega-autosvc/src/agents.rs:461-462,484-486`).

Free markers are **per-family data, not a constant** (`catalog.rs:120-231`): OpenRouter/TokenHarbor/HMS use `:free`, ZenMux uses `-free`, TokenRouter publishes **both** spellings in one catalog, NVIDIA marks nothing (every model free). The bridge writes the **hyphen** spelling for a `Both` family because "a `:free` id collides with the method separator the Gemini surface splits a model id on (`models/<id>:generateContent`)" (`catalog.rs:160-165`). The Gemini surface answers `models/nvidia/g:free:generateContent` with upstream `"model":"g:free"` and a response `"modelVersion":"nvidia/g:free"` (`rust/crates/omega-bridge/src/gemini.rs` test `a_generate_content_call_is_translated_and_back`).

---

## Section 1 — the health answer that lies

*Which families return 200 on a health probe while serving nothing, and what does the tool believe?*

| family | the real-world scenario | verdict | what the tool believes | citation |
|---|---|---|---|---|
| GITHUBMODELS | Retired 30 July 2026 (playground, catalog, inference API, BYOK all gone), but the host still answers a plain-text `OK` **on every route including `POST /chat/completions`, with or without a credential** — a discovery step probing `GET /models` concludes the provider is alive and keyless. It is neither. | `LIES` + `DEAD` | DO NOT SHIP; `liveness_is_health_answer: true`; the silent-200 defence benches the account and answers 502 (§0.2) | `rust/docs/providers/GITHUBMODELS/README.md:5`; `provider-probes.json`; `server.rs:1555-1561,4738` |
| HYPERBOLIC | Inference endpoint decommissioned: **every** inference request returns 404 code `40401` "This inference endpoint has been decommissioned and is no longer available", unconditional across model, body and credential — while `GET /` answers 200, so a host-liveness probe reports it healthy while every model call fails. | `LIES` + `DEAD` | DO NOT SHIP; `liveness_is_health_answer: true` | `rust/docs/providers/HYPERBOLIC/README.md:5`; `provider-probes.json` |
| QIANFAN | `GET /models` answers **429 before auth**, so a discovery probe that expects 401 first reads a rate limit and must not conclude the key is bad. | `TRUTHFUL-200` inverted (a *limit* masquerades as auth state) | `rate_limit_before_auth: true` — a keyless 429 is not evidence about the key | `provider-probes.json`; `rust/docs/providers/QIANFAN/status-codes.md:12,56-57` |
| YI01 | `GET /v1/models` answers **410 `model_service_closed`** while chat answers 400 `invalid_request_error`, both probed twice; the docs host is unreachable. | `DEAD` | DO NOT SHIP — confirmed permanent rejection; 410 is Model-scope (`upstream.rs:52-53`) | `rust/docs/providers/YI01/README.md:5` |
| ANYSCALE | Live probe returned 404 ("Thank you for using Anyscale") — the Endpoints service is sunset; the historical bearer auth (`esecret_…`) authenticates against nothing. | `DEAD` | DO NOT SHIP until confirmed; not repairable client-side | `rust/docs/providers/ANYSCALE/README.md:5`; `ANYSCALE/behaviours.md:15` |
| LAMBDA | **No DNS record exists** for `api.lambdalabs.com` (nor the three alternates). | `DEAD` | UNRESOLVABLE — transport failure is Account-scope (§0.1) | `rust/docs/providers/LAMBDA/README.md:5` |
| DMXAPI | The inventory's `api.dmxapi.cn/v1` serves an **expired TLS certificate**; live, `GET https://www.dmxapi.com/models` (no `/v1`) answers **200 with the relay panel's HTML** (title "New API"), not a documented catalog — the route-existence signal moved to `/v1/...` paths, and the documented 404 fix is a *base-URL* fix ("try including /v1 or the trailing slash"). | `LIES` (200 HTML where a catalog should be) | a 404 from this relay is a URL-shape signal — check the base URL before treating the route as dead | `rust/docs/providers/DMXAPI/README.md:5`; `DMXAPI/behaviours.md:15` |
| GEMINI | `models.list` (`GET /v1beta/models`) "only validate[s] that your API key exists and don't check project tier eligibility or billing status. A `200 OK` response from `models.list` doesn't guarantee that inference calls… are enabled for your project." A restricted/unverified/leaked key answers **403** `permission_denied`, and "creating a new key in the same project does not resolve free-tier restriction". | `TRUTHFUL-200` (catalog 200 ≠ inference enabled) | probe an inference route for the real answer; a 403 is account-scope, not a limit | `rust/docs/providers/GEMINI/status-codes.md:34-35`; `GEMINI/behaviours.md:13,16` |
| GITEEAI | The original flag read "302, redirect target unknown"; the target is now established — `ai.gitee.com` redirects to `moark.com`, and the old `api.gitee.com/v1` **302-redirects to the Gitee website and serves no API** (probe-verified). The shipped base is the corrected `api.moark.com/v1`. | `DEAD` (old base) / corrected | the corrected base ships; the old one is a website redirect, not an API | `rust/docs/providers/GITEEAI/README.md:5` |
| LIGHTNINGAI | The old `lightning.ai/api/v1` now answers **410 "moved to platform.lightning.ai"**. | `DEAD` (old base) | flag recorded; new base ships | `rust/docs/providers/LIGHTNINGAI/README.md:5` |
| COARENA | Live probe (2026-12-13) returned **503 `{"error":"maintenance_mode"}`** — the site is in maintenance, not dead. | `TRUTHFUL-200` inverted (503 maintenance is transient) | bench the pair (≥500 is Model-scope, §0.1); not a DEAD verdict | `rust/docs/providers/COARENA/README.md:5` |
| AI21 | `probe:200. no OpenAI-compatible HTTP surface` — and AI21 "publishes no error documentation at all"; its missing credential arrives as **400**, wrong key as **401** (`upstream.rs:92-101`). | `TRUTHFUL-200` (200 on a non-OpenAI surface) | the body-consult path (§0.1) is what saves a dead key here: status alone would file it as the caller's | `rust/docs/providers/AI21/README.md:5`; `upstream.rs:88-104` |
| WATSONX | `probe:200 on /ml/v1/foundation_model_specs. no OpenAI-compatible HTTP surface`; bespoke wire, IAM bearer. | `TRUTHFUL-200` | catalog 200 proves liveness, not the chat surface | `rust/docs/providers/WATSONX/README.md:5` |
| STABILITY | `probe:401 on /v1/engines/list (route exists). no OpenAI-compatible HTTP surface`; bespoke wire. | `TRUTHFUL-200` (gated) | route exists and is credential-gated | `rust/docs/providers/STABILITY/README.md:5` |
| Public-catalog routers (catalog 200 keyless, inference gated) | `probe:200 (catalog public / carries pricing)` with inference still requiring a key: **CHUTES, CLINE, DEEPINFRA, FEATHERLESS, HELICONEGATEWAY, KILOCODE, NANOGPT, NOVITA, OLLAMACLOUD, OPENCODEZEN, OPENROUTER, OPPER, OVH, REQUESTY, SAMBANOVA, SARVAM, VENICE, VERCELAIGATEWAY, WAFER, ZENMUX**. Requesty's is explicit: "Catalogue and pricing are public; only inference is gated — a public scrape benches nothing about the key." | `TRUTHFUL-200` | a 200 catalog proves liveness + price, never keyless inference; the tool must probe an inference route | `README.md:5` of each; `REQUESTY/behaviours.md:32`; `OPENROUTER/behaviours.md:87` |
| LLM7 | `probe:200 with no auth. Free, no key.` — genuinely keyless. | `TRUTHFUL-200` | the one family where a keyless 200 *is* the serving answer | `rust/docs/providers/LLM7/README.md:5` |
| Local servers with open health routes | **TGI**: `/health`, `/metrics`, `/v1/models` stay open under `--api-key`; "a keyed TGI is all-or-nothing on inference and open on health/metrics/models"; a single failed generation flips the backend-health flag, so `/health` 503s until a success flips it back. **LLAMACPP**: `GET /health` exempt ("validates liveness, never the credential"). **SGLANG**: health/liveness/readiness/metrics exempt by prefix; "A keyed deployment is still fully enumerable via `/health`, `/metrics`, `/v1/models`". **LOCALAI**: `/healthz`, `/readyz` exempt (bootstrap); `/version` 401s without a key. **OLLAMA/VLLM**: no key, `/metrics` public. **LMSTUDIO**: default deployments are open; "a key sent to a default server is ignored (no documented 401 path)". **TGENWEBUI**: no rate limit at all. **GPT4ALL**: "no key, token, cookie or signature check anywhere". | `TRUTHFUL-200` (health ≠ credential) | a 200 health on a local server proves the process is up, not that the credential works | `TGI/behaviours.md:18-25,33`; `TGI/status-codes.md:56`; `LLAMACPP/behaviours.md:13`; `SGLANG/behaviours.md:35`; `LOCALAI/status-codes.md:46`; `OLLAMA/behaviours.md`; `VLLM/behaviours.md:29`; `LMSTUDIO/behaviours.md:22`; `TGENWEBUI/status-codes.md:26`; `GPT4ALL/behaviours.md:32` |

**Scenario that changed a verdict:** GITHUBMODELS and HYPERBOLIC were originally `probe:200` in the inventory and would have shipped as healthy; the docs pass corrected both to DO NOT SHIP, and the `liveness_is_health_answer` caveat plus the silent-200 defence (§0.2) are the tool's permanent answer. DMXAPI's "200" is a *panel HTML page*, not a catalog — a naive liveness check passes it.

---

## Section 2 — the billing model that bites

*Who charges before the response, who after, who caps by request, who by token, who by plan? What does a 402 mean here vs there?*

| family | billing model | the real-world scenario | 402 means | citation |
|---|---|---|---|---|
| ENVOYGATEWAY (Agent Router) | **Charges AFTER the response.** "Token usage is charged after the response completes. When a request is received: Envoy checks the token budget using usage that has already been charged; If the existing charged usage is over the limit, the request is rejected with a 429." Streaming: "AI Gateway does not interrupt an already admitted stream… the stream completes, its token usage is charged at stream end, and later matching requests are rejected with 429 until enough usage expires." | **The first 429 is retrospective.** The request that crosses the limit *succeeds*; the *next* one is refused. Per-request cost attribution is systematically wrong, and any concurrent bench overshoots by design (worked example: a 1,000-token hourly limit admits a stream that produces 1,200 tokens, leaving the bucket 200 over). Quota enforcement **fails open by default** (`quotaRateLimitFailureModeDeny: false`) — a quota-service outage means no enforcement. A `perModelQuotas` entry whose `modelName` does not match the route's `modelNameOverride` is **silently not applied** — indistinguishable from an untouched quota. | n/a (no 402; billing is the operator's quota bucket) | `ENVOYGATEWAY/behaviours.md` (charge-timing, streaming, fail-open, model-name-match rows; docs theagentrouter.ai `/docs/capabilities/traffic/usage-based-ratelimiting.md`, `/quota-policy.md`) |
| KILOCODE | **Charges BEFORE the response.** "balance is checked before proxying and updated atomically after usage"; microdollar precision; zero balance fails the request before it reaches the provider. | A zero-balance key fails *before* the provider is touched — the 402/limit is pre-flight, not post-hoc. | account-scope, pre-flight | `KILOCODE/behaviours.md:28` |
| ANTHROPIC | Per-token, with **monthly spend caps by tier** (Start $500, Build $1,000, Scale $200,000, Custom none). | At the cap, "usage pauses until 00:00 UTC on the first day of the next month; requests return the `enforced_spend_limit_reached` 429" — **the one 429 that is not overload**, with **no `retry-after`**, and SDK automatic retries fail too. | `402 billing_error` = "an issue with billing or payment information"; no SDK class maps to 402 — catch `APIStatusError` and compare `status_code`. | `ANTHROPIC/behaviours.md:20,25`; `ANTHROPIC/status-codes.md:26,33`; `ANTHROPIC/messages.md:35` |
| OPENAI | Per-token, per-org/project. | "The 429 family splits across TRANSIENT OVERLOAD and PERMANENT REJECTION; **the split is by `error.code`, never by status alone**": `rate_limit_exceeded`/`slow_down` are retryable; `credit_balance_exhausted` and spend-limit codes are not — "Retrying billing, spend, or quota errors won't restore API access." `Retry-After` "appears only on temporary 429s and overload 503s — a 429 without it may be a billing error whose code must be read instead." | insufficient credits | `OPENAI/behaviours.md:18,25`; `OPENAI/status-codes.md:31-32,37` |
| OPENROUTER | Per-token with credits; **in-flight budget** is a separate 402 case. | "A `402` without the header is not a wait-and-retry case"; `error.metadata.limit_source` discriminates: `openrouter_in_flight_budget` → **TRANSIENT** (carries `Retry-After`), `openrouter_key_limit` → wait for reset, `openrouter_credits` → add credits. "None of [the SDKs] retries a `402` on its own." | two faces: transient in-flight budget vs permanent credit exhaustion | `OPENROUTER/status-codes.md:44,84`; `OPENROUTER/behaviours.md:38-39` |
| VENICE | x402 crypto payment. | "**`402` on Venice is not an insufficient-balance answer.** It is an x402 payment challenge… The first call returns `402 Payment Required` with a `PAYMENT-REQUIRED` header containing an `accepts` array" (Base or Solana, USDC). "Sending USDC straight to a `payTo` address does not top up your balance. Credit is only added when a signed `PAYMENT-SIGNATURE` settles through `POST /x402/top-up`." A reused nonce or a >5-minute-old message answers **401**. | a *payment precondition*, recoverable without an account — the bridge's `limit_scope(402)=Account` arm notes "Venice answers it as *missing credentials* via an x402 challenge, the rest as an insufficient balance" (`upstream.rs:60-66`) | `VENICE/status-codes.md:9-11,25-26`; `upstream.rs:60-66` |
| KIMICODING | **Per-plan** (membership subscription with included quota), not per-token; no published RPM/TPM table. | "Every client shares one quota pool, so a bench run on a subscription key consumes the user's actual plan." **Extra Usage** is an overflow valve: "When subscription quota runs out, requests continue against the Extra Usage balance without waiting for a refresh… the failure mode becomes spend rather than `429`. A bench on such an account sees no rate wall at all." Legacy plans keep a 7-day window; new plans had it removed — "The same bench can hit a weekly wall on one key and not on another." | n/a (plan quota, not a 402) | `KIMICODING/behaviours.md:10,15-19,27` |
| CHUTES | Prepaid credits; per-token/request/step/time rates. | "Private deployments also bill activated instances including idle time — **'instance limits alone do not cap spending.'**" A private-invocation 402 "may depend on the private chute owner's balance, not the caller's." | caller's **or the chute owner's** balance | `CHUTES/behaviours.md:29`; `CHUTES/status-codes.md:21` |
| COHERE | Per-token with a **per-key** billing cap. | "Maximum billing reached for **this API key** as set in your dashboard"; "Your billing capacity will reset at the beginning of next month" — an over-limit key recovers without a purchase. | per-key billing limit, monthly reset | `COHERE/status-codes.md:25`; `COHERE/behaviours.md:20` |
| CLINE | Pay-as-you-go credits. | Exhaustion answers `402 Insufficient credits`; "Add credits at app.cline.bot"; retry table says **No**. | insufficient credits | `CLINE/behaviours.md:20`; `CLINE/status-codes.md:28,41` |
| FEATHERLESS | Prepaid credits, roll over, email alerts at $5 and $0. | "At a zero or negative balance API calls are blocked; only successful requests are charged" — "An account-scope block indistinguishable from a key problem to a caller that only sees a status." | account-scope block | `FEATHERLESS/behaviours.md:30` |
| FRIENDLI | Prepaid credits, $10 minimum, Auto Recharge. | "an empty balance blocks the whole account, not a model"; promotional credits are consumed first and may be scope-restricted/expiring. | account-scope | `FRIENDLI/behaviours.md:24` |
| HUNYUAN | TC3-signed cloud API with **ten distinct billing-state codes**. | `ResourceUnavailable.InArrears`, `.LowBalance`, `.NotExist`, `.StopUsing`, `ResourceInsufficient.ChargeResourceExhaust`, `FailedOperation.ServiceStopArrears`, `.ServiceNotActivated`, `.UserUnAuthError`, `.SetPayModeExceed`, `.PartnerAccountUnSupport` — "A router that treats all of them as 'auth failure' will send the operator to the wrong console page." | various billing states, not one 402 | `HUNYUAN/behaviours.md:25` |
| IONOS | Per-token, with disconnect billing rules. | "`499 CLIENT_DISCONNECTED`: Tokens generated before the disconnect are billed… canceling only limits further generation"; for `502`, "an answer that was not completed is not billed." | n/a (499/502 billing rules) | `IONOS/behaviours.md:28` |
| LIGHTNINGAI | Org credits; 1 credit = $1; machines billed per second. | "the same credits pay for compute, so a heavy inference bench competes with Studios/jobs for the balance." | credit draw | `LIGHTNINGAI/behaviours.md:17` |
| NANOGPT | Subscription **or** paygo **or** subscription-first; BYOK with a 5% platform fee. | "Billing after a disconnect": save `X-Request-ID`, then Request Billing "for 24 hours… a missing record does not mean zero cost." "Explicit provider selection… is always billed pay-as-you-go… and for subscription users bypasses subscription coverage for that request." A subscription-only key "refuses balance requests." | n/a (mode-dependent) | `NANOGPT/behaviours.md:23,29,31` |
| PERPLEXITY | Per-token, signup credits. | "**Requests rejected with a `429` are not billed.**" | n/a (429 is free) | `PERPLEXITY/behaviours.md:31` |
| TOKENHARBOR | One USD wallet, per-token, top-up packs $10/$50/$100, no expiry, **no sign-up credit**. | "New accounts start at $0"; optional per-model markup (currently 0%). | wallet balance | `TOKENHARBOR/behaviours.md:42` |
| TOKENROUTER | **Seven billing units**: "input tokens, output tokens, cached tokens, requests, images, videos, audio, or reasoning tokens." | A cost model that assumes one token = one unit is measuring the wrong quantity. | n/a | `TOKENROUTER/behaviours.md:63` |
| WAFER | Per-token with **three rate components per request** (uncached prompt, cached prompt, generated incl. reasoning), micro-cent precision. | "Each of the three amounts is rounded to the nearest microcent per request, with halves rounded up… A cost model that only reads `cents_per_million` will mis-price every request on models that publish micro-cents." "For `402`, add credits first." | add credits | `WAFER/behaviours.md:41,45` |
| ZENMUX | PAYG or subscription (`sk-ss-v1-`); **eleven** billing items incl. a per-request base fee. | "Billing data… is not currently returned synchronously… you must query it via this endpoint **3–5 minutes later**." "**Even if you cancel a streaming request mid-flight, you will still be billed for the request.**" | n/a | `ZENMUX/behaviours.md:56,60,65,70` |
| HELICONEGATEWAY | Pass-Through Billing (PTB, Helicone credits) **or** BYOK, with automatic fallback. | "When you configure both methods, the gateway tries PTB first. If it fails (e.g., insufficient credits), it automatically falls back to BYOK." Caller-configured ceiling via `Helicone-RateLimit-Policy: "[quota];w=[window];u=[request\|cents];s=[segment]"` — the quota can be **cost in cents**, and `w` minimum is 60 s. | PTB credits | `HELICONEGATEWAY/behaviours.md:32,51` |
| REQUESTY | Per-token; **only successful requests billed**. | "You only pay for successful requests that return tokens. Failed attempts do not incur costs." | top up (402 = No-retry) | `REQUESTY/behaviours.md:19,22` |
| BEDROCK | Per-token; **quota ≠ bill**. | "You're only billed for your actual token usage — the `max_tokens` reservation and burndown affect quota, not the bill." "A quota-shaped 429 does not mean money was spent." | n/a | `BEDROCK/behaviours.md:28` |
| GEMINI | Per-token, project-scoped free/paid tier. | `402 payment_required` — "Don't retry: the request won't [succeed]"; a restricted project answers 403, and upgrading to paid does not unlock free-tier quota retroactively. | payment required, do not retry | `GEMINI/status-codes.md:16,34` |
| AIMLAPI | Per-token; realtime sessions have a **mint reservation**. | `402 insufficient_quota` — "To start a session, your balance must be at least $1 and cover the first reservation." | balance must cover the session start | `AIMLAPI/status-codes.md:58` |
| COARENA | Per-token with credits; free models by id. | `402 payment_required`/`insufficient_balance` — "A paid model was called without credits"; `insufficient_quota` type on OpenAI routes, `permission_error` on Anthropic's. | buy credits or use free models | `COARENA/status-codes.md:64` |
| CEREBRAS | Free trial then Pay-as-You-Go credits. | `402 PaymentRequired` — the trial/credit boundary: "API and Playground access stop… until you purchase credits." | purchase credits | `CEREBRAS/status-codes.md:23` |
| ARCEE | Per-1M-token USD rates; cached input priced differently. | `402 Insufficient Balance` — "the account is out of credit… no model on this key answers while it holds." | top up | `ARCEE/status-codes.md:19`; `ARCEE/behaviours.md:27` |
| BASETEN | Per-token; deployment billing. | `402` — "an unresolved billing issue on the account (exhausted credits, no payment method on file)… Do not retry; no model on this key answers while it holds." | fix billing | `BASETEN/status-codes.md:23` |
| CLOUDFLAREGATEWAY | Unified Billing (Cloudflare credits) **or** BYOK. | `402 2052` "Insufficient Unified Billing balance… Add credits… or use your own provider key (BYOK)"; `402 2021` is two cases: BYOK provider rejected payment, or insufficient AI Gateway credits. `400 2044` "Customer-provided provider credentials are required" when wholesale is blocked. | balance or BYOK | `CLOUDFLAREGATEWAY/status-codes.md:28,32-33` |
| DASHSCOPE / DASHSCOPEINTL | Per-token; **rate-limit tier moves with monthly spend**. | Tier is spend-based, adjusts on a calendar (notification on the 10th, effective the 15th, upward-only): "a bench in the first half of a month measures the *previous* month's tier. Capacity grows on a fixed calendar, not continuously." | n/a | `DASHSCOPE/behaviours.md:12,19,40` |
| CLOUDFLAREWORKERS | **Neuron allocation**, per-task-type RPM. | "The documented free tier is a **daily 10,000-neuron allocation**; exhausting it returns `429` code `3036` with the upgrade message." "The free-tier boundary is a neuron allowance, not an RPM wall; a bench must stop at the allocation, not at the RPM." Per-model neuron costs are **not published**. | n/a | `CLOUDFLAREWORKERS/behaviours.md:12,16,30-31` |
| MINIMAXINTL | Per-token; **M Plan** is a separate credential class. | `2056` (over the M Plan resource limit — wait for the next period), `2057` (non-M-Plan key), `2062` (over the M Plan rate limit **or** not subscribed). "M Plan keys cannot call non-M-Plan interfaces, and its limits reset on time periods rather than a sliding window." | n/a | `MINIMAXINTL/behaviours.md:28` |
| DMXAPI | Pass-through with a discount on recharge. | "Spend is pass-through with a discount on recharge; billing exhaustion would surface as the token/group quota (**403**) rather than a dedicated balance code." | n/a (403, not 402) | `DMXAPI/behaviours.md:24` |
| MOONSHOT / MOONSHOTINTL | Per-token; **billing data has a readiness gate**. | "Day-T billing data is queryable from T+1 07:00 (UTC+8); before that the endpoint returns `400 data_not_ready`." A reconciliation job that runs before the gate gets a hard 400, not stale data. | n/a | `MOONSHOT/behaviours.md:51`; `MOONSHOTINTL/behaviours.md:44` |
| LITELLM | Virtual keys with **per-key budgets** and expiry; master key for management. | "Virtual keys… with per-key `models` lists, budgets and expiry" — a budget-exhausted virtual key is an access-control event (`token_not_found_in_db`, `expired_key`, `*_model_access_denied`), "an access-control surface no other local target has." | n/a | `LITELLM/behaviours.md:42` |

**Scenario that changed a verdict:** ENVOYGATEWAY was assumed to charge per-request like a gateway; the docs prove it charges **after** the response, so the first 429 is retrospective and every concurrent bench overshoots — the billing model *is* the rate-limit model. VENICE's 402 was assumed to be "out of credit"; it is an x402 crypto-payment challenge recoverable without an account, which is why `upstream.rs:60-66` treats 402 as Account-scope but names Venice as the exception that proves the rule.

---

## Section 3 — the rate limit that isn't

*Who answers 429 with Retry-After and honours it, who answers 429 and ignores it, who answers a different status for the same condition, who queues silently?*

| family | the real-world scenario | verdict | citation |
|---|---|---|---|
| LOCALAI | "When a model config sets a MaxConcurrent limit, extra requests are **rejected with 429 and a Retry-After (whole seconds, floor 1) instead of queueing**." Process-wide ceiling `--max-concurrent-backend-requests` (default 1024): excess inference gets 429+Retry-After while "UI and administrative endpoints remain available" — so a 429 on inference is unambiguously the ceiling, not the server dying. Model-load failure cooldown: live v5.2.0 sequence load→500, +2s→503 `Retry-After: 8`, then `Retry-After: 20`, doubling to a 5-minute cap. **The chats layer absorbs a cold load for up to 15 minutes** (`--chats-model-load-wait`), but the raw inference endpoints "hand back 503/429 immediately. Two different patience profiles on one server." | honours Retry-After; refuses rather than queues at the model level | `LOCALAI/behaviours.md:34-43,64`; `LOCALAI/messages.md:59` |
| TGI | "**Refusal instead of queueing at 128 concurrent requests** (`try_acquire`, non-blocking, 429 before validation)." The acquire happens *before* validation — "an overloaded server rejects every request, including one that would fail validation, so a 429 never implies the request was well-formed." **No `Retry-After` header is set on this path** — "the interval is the caller's". Streams keep their HTTP 200 even when they fail; a permit is held for the life of a stream; a single failed generation flips the whole server's health flag. | 429 without Retry-After; refuses, never queues | `TGI/behaviours.md:18-25,39`; `TGI/status-codes.md:54,56` |
| TGENWEBUI | "it **rejects rather than queues** everywhere, and **no rate limit**, no documented 429, no Retry-After and no rate limit of any kind." | no 429 at all | `TGENWEBUI/behaviours.md:16`; `TGENWEBUI/status-codes.md:26` |
| SGLANG | "Beyond `--max-running-requests`, requests are admitted into the scheduler's **waiting queue** and run as slots free… Only the Rust frontend's *stage* queues refuse (503); the scheduler itself backpressures by queueing." "A burst is absorbed as latency, not errors — until a stage queue fills, at which point it is a 503. Two different overload regimes: queueing (latency) then refusal (503)." | queues silently (scheduler), then 503 (stage queue) | `SGLANG/behaviours.md:38` |
| OLLAMA | "If memory is insufficient, **all new requests will be queued** until the new model can be loaded… queued requests will be processed in order." `OLLAMA_MAX_QUEUE` default **512**: "maximum queued requests before the server rejects with `503`." Eviction and queueing are memory-driven, not request-driven — "Routing that assumes a warm cache breaks here silently." | queues silently, then 503 at the queue ceiling | `OLLAMA/behaviours.md:20,22` |
| VLLM | "Numeric concurrency limits (max in-flight requests, scheduler queue depth)" are **not documented**; queue depth is visible via `/metrics` at runtime. "vLLM does not provide isolation between tenants… Requests from different callers are scheduled together and share the same caches." | no documented limit; shared fate | `VLLM/behaviours.md:30,44` |
| DASHSCOPE / DASHSCOPEINTL | **Three rate-limiting modes on one account**: (1) synchronous *soft* TPM that "moves with the account's Model Studio monthly spending tier"; (2) asynchronous dynamic limiting for video models — "Tasks that exceed the concurrency quota are submitted successfully and enter a **waiting queue (task status PENDING**…)", "On video models there is no 429 for oversubscription — the job is accepted and waits. A caller that equates 'accepted' with 'running' mis-reads progress"; a personal-certified account is capped at concurrency 1; (3) static RPM/TPM rejection. "A bench that mixes models measures a mixture of three regimes." | queues silently (video), soft-limits (mainstream), rejects (static) | `DASHSCOPE/behaviours.md:12,23`; `DASHSCOPEINTL/behaviours.md:14` |
| OPENAI | `Retry-After` on transient 429/503. **SDKs may not honour it**: "Some SDKs cap the wait (Java and Ruby retry after 8 s by default even when `Retry-After: 56` is returned)." "Handler code must not assume the full `Retry-After` was honoured." | honours when present; SDKs may ignore | `OPENAI/behaviours.md:18,22,24` |
| ANTHROPIC | `retry-after` (seconds) on most 429s, **never on the spend-cap 429**; `anthropic-ratelimit-*-remaining/reset` headers are the live pacing signal, "remaining values are rounded to the nearest thousand." | honours, except spend-cap (which is terminal, §2) | `ANTHROPIC/behaviours.md:25` |
| DIGITALOCEAN | A published retry formula: "Find the header with the soonest, non-zero reset… Wait until `max(reset_timestamp - now, 1s)`… add a small jitter of 250-500 ms." "**If a `Retry-After` header is present, use that value instead**" — it "comes from upstream providers such as Anthropic or OpenAI that DigitalOcean forwards." Backoff safety net `min(base × 2^attempt + jitter, 60s)`, `base = 500 ms`, cap 5 retries — "the only provider in this folder set to publish both a formula and a cap." | honours Retry-After over its own projection | `DIGITALOCEAN/behaviours.md:22-24` |
| FIREWORKS | "For `429` responses, honor the `Retry-After` header; if it is absent, retry with exponential backoff and jitter." **Elastic Burst**: enterprise/Tier 3+ get temporary above-ceiling capacity "not guaranteed"; "a bench during burst measures above-ceiling capacity that can vanish." | honours; burst ceiling is illusory | `FIREWORKS/behaviours.md:16` |
| WAFER | "Retry `429` after the `Retry-After` delay… **Wafer already retries some failures internally before sending the first byte, so a `429` means those retries didn't succeed.**" | honours; a 429 is post-internal-retry | `WAFER/behaviours.md:41` |
| SARVAM | "honour `Retry-After` when it is present — stated for the **model-capacity case only**, implying it is not always present." | honours when present; absent elsewhere | `SARVAM/behaviours.md:19` |
| FEATHERLESS | "`Retry-After` header plus `retry_after` in the body, in seconds; 'When there is no reliable wait estimate, **both are omitted**.' After a stream has started the hint is in the body only." | honours when present; omits both when no estimate | `FEATHERLESS/behaviours.md:16` |
| OPENROUTER | `Retry-After` "On `429` and `503` responses, and on `402` responses whose `error.metadata.limit_source` is `openrouter_in_flight_budget`… A `402` without the header is not a wait-and-retry case." "Successful inference responses do **not** include `X-RateLimit-*` headers" — they exist only on failure. Per-IP key-management limits "don't include `X-RateLimit-*` headers, so wait a few seconds and retry with exponential backoff" (numbers unpublished). | honours; headers failure-only | `OPENROUTER/behaviours.md:29,36,38-40` |
| NANOGPT | An auth-throttle 429 "is **not** a throughput limit — 'it does not mean your traffic volume is too high'." Every keyed endpoint sets `x-nanogpt-auth-rate-limit-reason: credential_blocked \| ip_restricted \| missing_credential_throttled`; escalating duration "up to 15 minutes." "Routing must separate the auth throttle from real rate limits; the reason header is the discriminator." | a 429 that is an auth event, not a rate event | `NANOGPT/behaviours.md:20` |
| QIANFAN | `429` carries **eleven codes** spread across RPM, TPM and Coding-Plan quota; the Coding-Plan quota 429s are PERMANENT (operator), the RPM/TPM ones TRANSIENT. `GET /models` 429s **before auth** (§1). | different statuses/codes for the same "429" condition | `QIANFAN/status-codes.md:12,26,56-57`; `provider-probes.json` |
| NOVITA | **Auth failure is 403, not 401**: `INVALID_API_KEY` → 403 "API Key not provided", `FAILED_TO_AUTH` → 401. "A missing key and a bad key both land on 403; only authentication *failure* lands on 401… a 401-shaped auth check would misfile a Novita rejection." The documented tier endpoint `/v3/openai/v1/user/quota/list` is **dead (404)**. | a different status for the auth condition | `NOVITA/status-codes.md:9-15`; `NOVITA/README.md:5` |
| ZENMUX | "A missing credential answers **403, not 401**" ("The API Key provided in the request is invalid, expired, or missing"). | different status for the auth condition | `ZENMUX/behaviours.md:75` |
| IONOS | `529 user_overloaded` ("Your own requests are being throttled") vs `529 server_overloaded` ("Capacity is currently exhausted across the entire service") — "**Unlike a `429` response, a `529` response does not mean your contract has exceeded its quota** or that your requests alone caused the overload." Both carry `Retry-After`. "This is exactly the case the bridge's short overload stand-down is for: it is not a key limit." | 529 ≠ 429 for the same "too much" condition | `IONOS/status-codes.md:40-41` |
| NEBIUS | "A `529` isn't a rate limit error. A `429` [means] your project reached its rate limit. A `529` means the endpoint is busy." "a 529 is not cured by slowing down, and a 429 is not cured by retrying into a busy endpoint." OpenAI SDKs retry 529 by default. | 429 vs 529 are different conditions | `NEBIUS/behaviours.md:19,21` |
| BASETEN | `529` Overloaded (non-standard) — "Baseten shed the request because capacity was exhausted, or the queue crossed its hard load-shedding limit. Can occur even when the organisation is within its rate limits." "**Some clients treat unrecognised 5xx codes as fatal, so check the client retries `529`.**" | 529 transient; client-dependent fatality | `BASETEN/status-codes.md:33` |
| OVH | The folder's earlier material recorded OVH answering 529 for no serving capacity, "but **no OVH documentation states it and no dated probe capture exists on disk**" — the whole docs index, the 10 MB bundle, and both OpenAPI captures were checked; "Only an authenticated probe can confirm or retire this row." | 529 **not established** | `OVH/status-codes.md:29` |
| KIMICODING | "Six of the nine 429 messages are non-retryable; three are. A blanket retry-on-429 policy wastes the caller's time and obscures the real state." The primary control is a **5-hour rolling window**, not a per-minute figure; "a fresh window is not a guaranteed window at full rate." | 429 splits retryable/non-retryable by message | `KIMICODING/behaviours.md:16,23` |
| PERPLEXITY | "Requests rejected with a `429` are not billed." | 429 is free | `PERPLEXITY/behaviours.md:31` |
| CLOUDFLAREWORKERS | Per-task-type RPM ceilings: "Text Generation 300; Text Embeddings 3000… A text-generation bench meets 300 RPM while an embeddings bench meets 3000 — the router cannot reuse one number across modalities." Free boundary is the 10,000-neuron/day allocation (429 code `3036`). | limits differ by modality, not by key | `CLOUDFLAREWORKERS/behaviours.md:12,16` |
| HELICONEGATEWAY | The caller sets the ceiling per request: `Helicone-RateLimit-Policy: "[quota];w=[window];u=[request\|cents];s=[segment]"`, `u` is `request` (default) or `cents`, `s` is `user`/custom/global. "Multiple rate limit policies" is Coming Soon — one policy per request. Retries are opt-in (`Helicone-Retry-Enabled: true`). | the limit is caller-configured, can be cost-based | `HELICONEGATEWAY/behaviours.md:32,38,40` |
| REQUESTY | Published retryable set: "The reference implementation retries only `(429, 502, 503, 529)`, `max_retries=3`, `delay = base * 2**attempt + uniform(0, 0.5)`, `delay = max(delay, Retry-After)`." `401/403` No, `402` No, `500` Maybe (once). | honours Retry-After as a floor | `REQUESTY/behaviours.md:19` |
| GEMINI | "Limits are applied **per project, not per API key**; RPD quotas reset at midnight Pacific time." "Several keys in one project share one allowance; a bench keyed to project scope must not multiply per-key headroom." **No documented `Retry-After` header** on the REST API despite the convention. | project-scoped, no Retry-After documented | `GEMINI/behaviours.md:13,35` |
| COHERE | `499` is a client-disconnect status (see §2 billing). | n/a | `COHERE/status-codes.md:10` |
| SCALEWAY | A `423` locked-by-quota response: "It is not transient and it is not the caller's, so the model is out of reach on this key until the configuration changes" — mapped to Model-scope in the bridge. | a different status (423) for a quota condition | `SCALEWAY/status-codes.md` (via `upstream.rs:54-59`) |
| ENVOYGATEWAY | Two mechanisms both return `429` with **opposite** "all vs any" enforcement (QuotaPolicy backend/model-scoped vs usage-based route/client-scoped); "A deployment can run both, and a caller cannot tell them apart from the status alone." Fail-open by default; shadow mode measures without enforcing; a `modelName` mismatch silently skips the quota. | two indistinguishable 429 sources | `ENVOYGATEWAY/behaviours.md` (quota-policy / usage-based rows) |
| CHUTES | "no mention of `Retry-After`, `x-ratelimit-*` headers or any 5xx variant appears anywhere in the 42k-line capture"; the error guide lists only 400/422, 401, 403, 402, 404, 429, 5xx. | Retry-After **not established** | `CHUTES/status-codes.md:33` |

**Scenario that changed a verdict:** LocalAI was assumed to queue like a typical local server; it **refuses with 429+Retry-After at the model level** and only the *chats* layer waits (15 min) — two patience profiles on one server. TGI's 429 arrives *before* validation with no Retry-After, so a well-formed and a malformed request are indistinguishable from the status. IONOS's 529 `server_overloaded` is explicitly *not* a 429 — the platform's capacity, not the account's quota — which is exactly the bridge's short-stand-down case. OVH's 529 could not be confirmed from any cited source and is recorded as NE.

---

## Section 4 — the credential shape

*Bearer / custom header (`x-api-key`) / query (`?key=`) / OAuth. Where does the tool put it, and where must it not?*

Tool-side placement is §0.3. The family-side shapes:

| family | credential shape | the real-world scenario / where it must not go | citation |
|---|---|---|---|
| AGENTROUTER (operator's live family, `agentrouter.org`) | **`x-api-key`** (bare key) + three WAF wire-image headers (`User-Agent: claude-cli/…`, `anthropic-version: 2023-06-01`, `anthropic-beta: max-tokens-2024-04-09`) | "the WAF in front of that upstream refuses a bearer token"; `/v1/models` "only answers to the Claude Code wire-image headers." The bridge sends the bare key under the named header and rides the extra headers on top (`credential_headers`, `server.rs:396-419`). A daemon that dropped `api_key_header`/`extra_headers` "could read the operator's config but could not route through it." | `rust/crates/omega-autosvc/src/config.rs:1611-1628,1688-1707`; `server.rs:396-419` |
| ANTHROPIC | `x-api-key` header (probe:401 "x-api-key header required"); also `Authorization: Bearer` per the errors doc. Claude Code maps `ANTHROPIC_API_KEY` → `X-Api-Key`, `ANTHROPIC_AUTH_TOKEN` → `Authorization: Bearer`. | The right key in the wrong header is a credential rejection. | `ANTHROPIC/README.md:5`; `ANTHROPIC/behaviours.md:36`; `claude-code/behaviours.md:183` |
| CLOUDFLAREGATEWAY | Cloudflare token in **`cf-aig-authorization`**; provider credentials in the format AI Gateway recognizes per provider — "Anthropic Messages requires `x-api-key`, while OpenAI uses `Authorization: Bearer`." BYOK alias via `cf-aig-byok-alias` or the `default` alias. | "Header placement is the failure mode: the right key in the wrong header is a credential rejection." | `CLOUDFLAREGATEWAY/behaviours.md:14` |
| COARENA | `Authorization: Bearer coa_…` **or** `x-api-key`; scopes `inference:write`/`inference:read`. | "One credential shape, two header spellings." | `COARENA/behaviours.md:20` |
| HMS | `Authorization: Bearer hms-…` only — "**No `x-api-key` alternative**." | A client that sends `x-api-key` to HMS is unauthenticated. | `HMS/behaviours.md:13` |
| LOCALAI | Accepts **four** transports: `Authorization: Bearer`, `x-api-key`, `xi-api-key`, token cookie — "all four live-probed (three headers worked; the cookie is the legacy path)." Missing and wrong keys return the **identical** body. | "check key presence first" — a 401 never distinguishes missing from wrong. | `LOCALAI/behaviours.md:27`; `LOCALAI/status-codes.md:46`; `LOCALAI/messages.md:46` |
| OLLAMA / OLLAMACLOUD | `Authorization: Bearer` primary; the hosted Anthropic-compatible Messages API also accepts `x-api-key`, with "a valid `Authorization` credential takes precedence. If the header is missing or empty, or the credential is invalid, Ollama tries `x-api-key`." | "an SDK that sends both must expect Authorization to win." Keys "do not expire." | `OLLAMACLOUD/behaviours.md:18`; `OLLAMA/behaviours.md:16` |
| OPENROUTER | API key `sk-or-v1-…` (73 chars) in `Authorization` **or** `x-api-key` ("For clients built on the Anthropic SDK"); access-token JWT (`typ: at+jwt`, ES256, ≤15 min); OIDC token; RFC 8693 workload-identity exchange. | "OpenAI and Anthropic SDKs fall back to `OPENAI_API_KEY` or `ANTHROPIC_API_KEY` when you don't pass a key explicitly" — a wrong-provider key answers `401 Invalid API key: this is not an OpenRouter API key`. | `OPENROUTER/behaviours.md:78-79,110`; `OPENROUTER/messages.md:22,28` |
| OPENCODEZEN | `Authorization: Bearer` with four credential kinds (personal `oc_sk_`, service-account, exchanged `oc_at_`, legacy `sk-`); "The model lists also accept `x-api-key`." | "Each key works in one workspace… No workspace header is needed." A shared key pools one budget. | `OPENCODEZEN/behaviours.md:21` |
| TGENWEBUI | `/v1/messages` is gated by `verify_anthropic_key`, which reads **`x-api-key`**; "`Authorization: Bearer` does **not** work there (live-probed 401)." Other routes use exact-string `Bearer` equality. | "A client speaking Anthropic natively must send `x-api-key`; an OpenAI-style `Authorization` header is rejected on that surface only." | `TGENWEBUI/behaviours.md:30,32`; `TGENWEBUI/messages.md:55` |
| TOKENHARBOR | OpenAI routes `Authorization: Bearer thk_…`; Anthropic route `/v1/messages` accepts `x-api-key` **or** Bearer — "pass your `thk_live_` key in either header." | "a client that only speaks `x-api-key` works on `/v1/messages` but not on `/v1/chat/completions`." | `TOKENHARBOR/behaviours.md:22` |
| ZENMUX | "Authorization: Bearer \<key\>, x-api-key, or x-goog-api-key" — **three accepted headers** covering the OpenAI, Anthropic and Google conventions. A *missing* credential answers 403. Management endpoints accept only Management API Keys. | three header conventions, one key class (plus a separate management class) | `ZENMUX/behaviours.md:56,74-75` |
| ZHIPU | `{id}.{secret}` pair in an `Authorization` header; "A caller that sends only the secret, or sends it as a query parameter, gets 1001." Auth precedes routing — `GET /nonexistent` returns the same 401. | the query parameter is explicitly refused | `ZHIPU/behaviours.md:24,26,29` |
| AZUREOPENAI | API key in the **`api-key`** header, **or** Entra ID token in `Authorization: Bearer`. | "Key rotation vs token renewal are different failure modes." Per-resource URL. | `AZUREOPENAI/behaviours.md:27` |
| BEDROCK | AWS SigV4 **or** Bedrock API key (`Authorization: Bearer $OPENAI_API_KEY`); `--aws-sigv4 "aws:amz:us-east-1:bedrock"`. | "Credential type differs by endpoint; the OpenAI-shaped SDK client works with either by pointing `base_url`/`api_key`." | `BEDROCK/behaviours.md:21` |
| VERTEXAI | **OAuth 2 access tokens / ADC / login cookies** — the 401 text names all three; "No API-key header for this surface." | "a token refresh is a gcloud/ADC operation. The family cannot be key-rotated like the `*_AGENT_<n>` families." Base URL UNVERIFIED — do not ship. | `VERTEXAI/behaviours.md:14`; `VERTEXAI/README.md:5` |
| WATSONX | IBM Cloud **IAM access token** in `Authorization: Bearer`. | "credential lifetime is IBM's token model rather than a static API key." | `WATSONX/behaviours.md:18` |
| HUNYUAN | **TC3-HMAC-SHA256 signature**; "`AuthFailure.SignatureExpire`: Timestamp and server time may differ by no more than **five minutes**." | "a drifting clock produces auth failures that look like credential failures. This is a tighter skew budget than most providers publish." | `HUNYUAN/behaviours.md:16` |
| QIANFAN | `bce-v3` IAM token; probe:403 AccessDenied without IAM. | signature auth; 429-before-auth caveat (§1). | `QIANFAN/README.md:5`; `provider-probes.json` |
| SPARK | `APIKey:APISecret` base64 Basic; batch surface uses a distinct `APIPassword` bearer. | "the batch surface uses a distinct credential name." | `SPARK/behaviours.md:26` |
| OCI | OCI Generative AI **API keys** (testing) **or** OCI IAM (production). | "a key that works in one may not be valid in the other." | `OCI/behaviours.md:20` |
| ARK | API Key (recommended, **long-lived**) **or** Access Key (AK/SK). | "rotation is the only revocation path for the recommended method." Auth precedes routing. | `ARK/behaviours.md:26-27` |
| KIMICODING | `KIMI_API_KEY` **or** a CLI login token (`credentials/<name>.json` with access/refresh/expires); "an API key wins over a CLI login." | "a caller sharing a machine must know which one is in effect." | `KIMICODING/behaviours.md:44` |
| LITELLM | Virtual keys (`Authorization: Bearer <virtual-key>`) with per-key models/budgets/expiry; master key for management; JWT tenant auth. | the gateway's own 401/403 family is an access-control surface. | `LITELLM/behaviours.md:42` |
| KONGAI | **Two independent layers**: upstream provider auth (injected by the gateway, "eliminating the need for clients to pass API keys") + AI Consumer auth (policy layer, `targets[].allow_auth_override`). | "A caller may need *no* key at all for the upstream… while still needing a consumer credential for the gateway. Two very different failure modes follow from confusing the layers." | `KONGAI/behaviours.md:29` |
| PORTKEY | `x-portkey-api-key` for Admin API calls; workspace scoping via `workspace_id` query/body. | "Two header conventions in play." | `PORTKEY/behaviours.md:61,64` |
| TOKENROUTER | Inference key + a **different** Management Key ("Every endpoint requires a Management Key passed in the Authorization header as a Bearer token"). | "Two credentials in play." | `TOKENROUTER/behaviours.md:77` |
| LIGHTNINGAI | `LIGHTNING_API_KEY` (platform/SDK) or `LIGHTNING_MODEL_API_KEY` (Model API in OpenCode); service-account `lit_sa_…`; `lightning login` browser flow. | "Two env conventions exist… key rotation is first-class (a dedicated revoke-and-mint)." | `LIGHTNINGAI/behaviours.md:16` |
| CLINE | API keys **and** account auth tokens share one header; "Deleted keys stop working immediately." | "a revoked or stale token is a 401 with the re-authentication message." | `CLINE/behaviours.md:26` |
| AIMLAPI | Bearer; realtime forbids a credential in the URL. | "**Never put a credential in the URL** (`400 credential_in_query`, valid key or not). Two credential headers, or a header plus a client secret, are refused (`400 ambiguous_credential`)." An API key with a browser `Origin` is refused. | `AIMLAPI/behaviours.md:58` |
| GEMINI | API key (`AIza…`); the bridge accepts the `?key=` query credential **only on the Gemini surface** (§0.3). A restricted/leaked key answers 403. | "Creating a new key in the same project does not resolve free-tier restriction." | `GEMINI/status-codes.md:34`; `server.rs:1273-1303` |
| Local servers | **LLAMACPP** `--api-key` (comma list / file / `LLAMA_API_KEY`), `Authorization: Bearer`; `/health` exempt. **TGI** `--api-key`/`API_KEY`, case-insensitive whole-string equality, "no constant-time compare, no key list, no scopes"; health/metrics/models open. **SGLANG** `--api-key` (normal) + `--admin-api-key` (admin), per-route levels in `auth_levels.json`, `secrets.compare_digest`; "The absence of a 401 does not mean 'no key needed' — check which routes are admin." **LMSTUDIO** default off; a key sent to a default server is ignored. **GPT4ALL** no auth at all. **XINFERENCE** "database-backed auth is on by default since v3.0", `XINFERENCE_AUTH_ADVANCED=false` makes it keyless. | a local server's health route is open even when inference is keyed; admin routes may reject the normal key | `LLAMACPP/behaviours.md:13`; `TGI/behaviours.md:33`; `SGLANG/behaviours.md:35`; `LMSTUDIO/behaviours.md:22`; `GPT4ALL/behaviours.md:32`; `XINFERENCE/README.md:5` |

**Where the tool must NOT put the credential** (client-side rules that constrain any writer):
- **codex-cli** refuses an inline `bearer_token`: "`mcp_servers.{name}` uses unsupported `bearer_token`; set `bearer_token_env_var`" (`codex-rs/config/src/mcp_edit.rs:39-56`, via `PLUGIN-MCP-SURFACE.md` §3); and `PROJECT_LOCAL_CONFIG_DENYLIST` refuses `model_provider`, `model_providers`, `openai_base_url`, `chatgpt_base_url` etc. from a project's `.codex/` — "Project-local config comes from repository contents, so it should not get to choose where a user's credentials are sent" (`codex-cli/behaviours.md:20`).
- **claude-code**: project/local settings **cannot** set `CLAUDE_CONFIG_DIR` or the OpenTelemetry exporter variables (`claude-code/behaviours.md:46`); nine policy-source variables are pinned on every build (`:52`).
- **zed**: "Keys saved through Zed are stored in the system keychain, not in `settings.json`… A written `settings.json` must never contain a key" (`zed/behaviours.md:46`); env vars beat the keychain (`:47`).
- **trae**: `${workspaceFolder}` is the **only** supported variable in `.trae/mcp.json` (`PLUGIN-MCP-SURFACE.md` §19).
- **warp**: `/tui-migrate-setup` "copies compatible settings and global MCP definitions from the app; **credentials and OAuth state are never copied**" (`SOFTWARE-REPAIR-SURFACE.md` risk table).
- **AIMLAPI realtime**: a credential in the URL is `400 credential_in_query` regardless of key validity (`AIMLAPI/behaviours.md:58`).

---

## Section 5 — the failure that is retryable vs terminal

*401 vs 403 vs 429 vs 5xx vs 529. Which is a bench-and-rotate, which is a stand-down, which is the operator's?*

The bridge's answer is §0.1 (`limit_scope`, `upstream.rs:35-80`). Per-family nuances that change the verdict:

| family | the real-world scenario | verdict shift | citation |
|---|---|---|---|
| ANTHROPIC | The spend-cap 429 (`enforced_spend_limit_reached`) is **PERMANENT until 00:00 UTC on the first of next month**, with no `retry-after`; "retries (including SDK automatic retries) fail until access resumes." A 529 `overloaded_error` is the benchmarkable transient overload; "A `503` whose body carries `overloaded_error` counts as a 5xx, not as a 529." | 429 splits: rate-limit (retryable) vs spend-cap (terminal, operator) | `ANTHROPIC/status-codes.md:15,33,36`; `ANTHROPIC/messages.md:35` |
| OPENAI | "The 429 family splits across TRANSIENT OVERLOAD and PERMANENT REJECTION; the split is by `error.code`, never by status alone." `slow_down` "can occur even when your traffic is within its requests-per-minute and tokens-per-minute limits… a ramp signal, not a quota wall — benching the provider would be wrong." Video overload migrated 429→503. | 429 splits by code; 503 is now an overload signal | `OPENAI/status-codes.md:31-32,37`; `OPENAI/behaviours.md:25` |
| OPENROUTER | 402 `openrouter_in_flight_budget` is **TRANSIENT** (carries Retry-After); 402 `openrouter_credits` is PERMANENT. "A `402` without the header is not a wait-and-retry case." SDKs don't retry 402 on their own. | 402 splits by `limit_source` | `OPENROUTER/status-codes.md:44`; `OPENROUTER/behaviours.md:38-39` |
| KIMICODING | "Six of the nine 429 messages are non-retryable; three are." Quota errors are "account usage issues — retrying is pointless; wait for the window to reset, purchase extra usage, or upgrade your plan." Enterprise personal-window exhaustion is indistinguishable from a personal key by error text. | 429 splits by message; quota 429 = operator | `KIMICODING/behaviours.md:23-24` |
| QIANFAN | `429` codes split TRANSIENT (RPM/TPM) from PERMANENT (Coding-Plan quota); `403` AccessDenied without IAM. | 429/403 split by code | `QIANFAN/status-codes.md:12,26,56-57` |
| NANOGPT | An auth-throttle 429 "is not a throughput limit"; the `x-nanogpt-auth-rate-limit-reason` header is the discriminator; escalating refusal "up to 15 minutes." The billing-lookup 404 is TRANSIENT-adjacent (retry after `Retry-After: 30` + jitter, bounded by 24 h) while the inference-path 404 is PERMANENT. | 429 = auth event; 404 splits by path | `NANOGPT/behaviours.md:20`; `NANOGPT/status-codes.md:34` |
| IONOS | `529 user_overloaded` (your throttling) vs `529 server_overloaded` (the platform's) — the latter "does not mean your contract has exceeded its quota." `499` client disconnect: tokens before the disconnect are billed. | 529 splits by cause; 499 bills | `IONOS/status-codes.md:40-41`; `IONOS/behaviours.md:28` |
| NEBIUS | "A `529` isn't a rate limit error. A `429` [means] your project reached its rate limit. A `529` means the endpoint is busy." | 429 ≠ 529 cause | `NEBIUS/behaviours.md:19` |
| BASETEN | 529 "Can occur even when the organisation is within its rate limits"; "Some clients treat unrecognised 5xx codes as fatal, so check the client retries `529`." | 529 transient but client-dependent | `BASETEN/status-codes.md:33` |
| OVH | 529 "no serving capacity" recorded in earlier material but **no documentation states it and no probe capture exists** — NE. | 529 not established | `OVH/status-codes.md:29` |
| REQUESTY | Published retryable set `(429, 502, 503, 529)` + `500` once; `401/403` No, `402` No. | explicit retryable set | `REQUESTY/behaviours.md:19` |
| WAFER | "Wafer already retries some failures internally before sending the first byte, so a `429` means those retries didn't succeed." Retryable set: `429` + all `5xx` + a missing terminal stream event. | a 429 is post-internal-retry | `WAFER/behaviours.md:41` |
| TGI | 429 `Overloaded` raised **before validation**, non-blocking, no Retry-After; "TGI refuses, it does not queue." 503 is a health-only signal (backend-health flag flipped by a single failed generation). | 429 transient, 503 service-level | `TGI/status-codes.md:54,56` |
| TGENWEBUI | "There is no documented 429, no Retry-After and no rate limit of any kind." | no overload signal at all | `TGENWEBUI/status-codes.md:26` |
| COHERE | `499` client-disconnect; 402 per-key billing limit with monthly reset. | n/a | `COHERE/status-codes.md:10,25` |
| SCALEWAY | `423` locked-by-quota — "not transient and it is not the caller's" → Model-scope, operator config change. | 423 = operator | `upstream.rs:54-59` |
| AI21 | No error documentation; missing credential = 400, wrong key = 401. The body-consult path is what makes a dead key Account-scope instead of caller-scope. | undocumented status rescued by body | `upstream.rs:88-104` |
| Local servers | TGI/LocalAI/SGLang/Ollama/vLLM/TGENWEBUI overload semantics as in §3; a local 503 is a queue/health signal, not a billing event. | per §3 | §3 rows |

**The operator's triage, stated once:** 401/403/402 (and transport failure 0) are **Account-scope → OPERATOR** (fix the key, the bill, or the host); 429 is **Model-scope → bench-and-rotate** the pair, retryable after `Retry-After` *unless the family documents a non-retryable 429 code* (Anthropic spend-cap, OpenAI `credit_balance_exhausted`, Kimi quota, Qianfan Coding-Plan); ≥500/529 is **Model-scope → short overload stand-down (30 s)**; 404/410 is **Model-scope → terminal for that pair**; 400/413/422/408/409/425 is **the caller's**, passed through untouched.

---

## Section 6 — the nested model id

*NVIDIA hosts other providers' models (`nvidia/moonshotai/kimi-k3.1-pro`), so a served id carries two slashes. How does each family's id nest, and what does the bridge serve back?*

The bridge rule is §0.4 (`served_id` keeps every segment, `family_of` is the segment before the first slash, exactly one family prefix is served, the bare upstream id strips the family prefix). Per-family nesting conventions:

| family | id nesting | the real-world scenario | what the bridge serves back | citation |
|---|---|---|---|---|
| NVIDIA | `nvidia/<vendor>/<model>` — e.g. `nvidia/moonshotai/kimi-k3.1-pro`, `nvidia/nemotron-3.5-super-vl-120b-a12b`. NVIDIA "hosts other providers' models," so a served id carries **two slashes**. | The Cline SDK registry, Continue and Kilo Code all ship NVIDIA clients against `integrate.api.nvidia.com/v1/` with `nvidia/`-prefixed ids — "Independent OSS clients agree on the base URL and wire API." Every model the family serves is free, so it marks **no** free suffix (`FreeMarker::None`). | `served_id("nvidia","nvidia/moonshotai/kimi-k3.1-pro")` keeps both vendor and model segments; `family_of` still resolves `nvidia`; the bare upstream id is `moonshotai/kimi-k3.1-pro`. | `NVIDIA/behaviours.md:16,19`; `catalog.rs:111-118,918`; `agents.rs:461-462,484-486`; `catalog.rs:225-228` |
| OPENROUTER | `<author>/<slug>` with variant suffixes (`openai/gpt-4:free`), `canonical_slug`, and provider-endpoint slugs (`google-vertex/us-east5`, `deepinfra/turbo`). "The id is not always the slug." | 11 of 466 probed catalog ids carried `:free` on 2026-12-14. Free marker = **Colon** (`:free`). | family = author segment; nested author/slug preserved; `:free` kept as the family's own spelling. | `OPENROUTER/behaviours.md:47,56,91`; `catalog.rs:126-129,210-212` |
| TOKENROUTER | `<vendor>/<model>` — `deepseek/deepseek-v4.1-flash-1017-free` and `nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free`, **both free spellings in one catalog**, each at $0.0000/1M. | "The README records 'Marks free ids with a suffix: false'; the catalog as probed carries two free-marked ids under two different conventions. The divergence is recorded here rather than resolved by guesswork." | Free marker = **Both**; the bridge writes the **hyphen** spelling when marking (a `:free` id collides with the Gemini method separator). | `TOKENROUTER/behaviours.md:102`; `catalog.rs:130-135,216-217,160-165` |
| ZENMUX | `<vendor>/<model>` (`z-ai/glm-4.7-flash-free`); provider pinning by `model_slug:provider_slug` suffix (`anthropic/claude-3.7-sonnet:amazon-bedrock`). | "Two of 233 probed models carry `-free`." Free marker = **Hyphen**. | family = vendor segment; `:provider` suffix is part of the id, not a separator. | `ZENMUX/behaviours.md:37`; `catalog.rs:133-134,218-219` |
| TOKENHARBOR | free ids marked `:free` (shipped family, `free_suffix: true`); "the allowance endpoint's free-model list carries the `:free` ids." | "whose docs publish no free-marked id. The row keeps the bridge's historical `:free` spelling until that family's own docs name a different one." | Free marker = **Colon**. | `catalog.rs:213-215` |
| CLOUDFLAREWORKERS | `@cf/<author>/<model>` — e.g. `@cf/baai/bge-large-en-v1.5`, `@cf/runwayml/stable-diffusion-v1-5-img2img`. | The `@cf/` prefix plus author plus model is a **three-segment** id; per-task-type RPM limits attach to the model. | the `@cf` prefix is part of the provider's own id; `family_of` resolves `cloudflareworkers` from the served prefix. | `CLOUDFLAREWORKERS/behaviours.md:12` |
| OPPER | Tier endpoints are first-class model ids: `<provider>[:<location>]:<tier>/<model>` — `openai:priority/gpt-5.4`, `gemini:flex/gemini-3.8-flash`, `vertexai:eu:priority/gemini-3.6-flash`. | "Tier endpoints are never picked for a request that doesn't ask for a tier… they drop into fallback chains like any other id." | the tier/colon segments are part of the provider id; the bridge serves them under the `opper/` family prefix. | `OPPER/behaviours.md:15,17` |
| VERCELAIGATEWAY | `-fast` suffix variant (`anthropic/claude-opus-5-fast`); virtual models `vmc/<slug>`. | "A slug that *ends* in `-fast`… is fast mode: the same model on a faster serving path at a higher per-token cost, with fallback to the base model." "A virtual model carries its own fallback chain, which replaces the request's `models` list when set." | the suffix/vmc slug is part of the provider id. | `VERCELAIGATEWAY/behaviours.md:70,72` |
| COARENA | Flat model ids (`grok-4-7`, `hy4`, `kimi-k3-1-pro`, `mimo-v2-6-pro`); 24 models on the 2026-11-21 capture. | "The free/paid split is by model id, and credits unlock every model." | no nesting beyond the family prefix. | `COARENA/behaviours.md:36` |
| GEMINI (bridge surface) | `models/<family>/<id>:generateContent` — the Gemini method separator is a **colon**, which is why a `:free` id collides with it. | The bridge translates `models/nvidia/g:free:generateContent` → upstream `/chat/completions` with `"model":"g:free"`, and answers `"modelVersion":"nvidia/g:free"`. | the served id re-acquires the family prefix on the way back out. | `gemini.rs` test; `catalog.rs:160-165` |
| HMS | `has_pricing` + `free_suffix` per defaults; "catalog mixes free/paid ids." | Free marker = **Colon** (historical spelling kept). | `:free` per the family row. | `HMS/README.md:5`; `catalog.rs:213-215` |

**Scenario that changed a verdict:** NVIDIA's `nvidia/moonshotai/kimi-k3.1-pro` was assumed to break a "one slash = family" parser. It does not: `family_of` takes the segment before the *first* slash (`catalog.rs:246-252`) and `served_id` keeps every nested segment (`catalog.rs:111-118`), with the test at `catalog.rs:918` pinning the exact two-slash case. The `:free`-vs-`-free` collision with the Gemini method separator (`catalog.rs:160-165`) is the second non-obvious verdict: a `Both`-spelling family is *marked* with the hyphen so a marked id never contains a colon.

---

## Section NE — not established (recorded, not guessed)

These are family × scenario pairs with **no citable evidence** in the four per-family docs, the probe results, or the tool code. They are listed so the registry ships with explicit holes instead of silent ones. Each entry names what was checked.

**Health (Section 1) — no lying-health evidence beyond the rows above:** the remaining families answer a credential-gated 401/403/400/429 on probe (README `Live probe result`), which is a truthful liveness signal, not a lie; no family among them is recorded answering 200 while serving nothing. Checked: all 100 `README.md:5` probe lines; `provider-probes.json`.

**Billing (Section 2) — billing model not established:** for the families below, the README records `Catalog carries per-model pricing: false` and `Tier / allowance endpoint: -`, and no `behaviours.md` billing row exists, so the charge timing (before/after), the cap unit (request/token/plan) and the 402 meaning are **not established**. Checked: each family's `README.md` identity table and `behaviours.md`.
AI21, ARCEE (pricing page only, no charge-timing), AWANLLM, BAICHUAN, CLOUDFLAREWORKERS (neuron cost table not published, `behaviours.md:31`), COHERE (per-key cap known, charge timing not), DASHSCOPEINTL (tier table known, charge timing not), DEEPINFRA, DEEPSEEK, DMXAPI (pass-through known, 402 not), DIGITALOCEAN, FEATHERLESS (balance gate known, charge timing not), FRIENDLI (credits known, charge timing not), FIREWORKS, FRIENDLI, GEMINI (402 known, charge timing not), GROQ, HELICONEGATEWAY (PTB/BYOK known, charge timing not), HMS, HUNYUAN (billing states known, charge timing not), IONOS (499/502 billing known, charge timing not), KILOCODE (pre-proxy check known, charge timing not), KIMICODING (plan known, charge timing not), LIGHTNINGAI (credits known, charge timing not), LLM7, LITELLM (budgets known, charge timing not), LMSTUDIO, LLAMACPP, LOCALAI, MINIMAX, MINIMAXINTL (M Plan known, charge timing not), MISTRAL, MOONSHOT, MOONSHOTINTL, NANOGPT (modes known, charge timing not), NEBIUS, NOVITA, OLLAMA, OLLAMACLOUD, OPENCODEZEN, OPENROUTER (in-flight 402 known, charge timing not), OPPER, OVH, PERPLEXITY (429-free known, charge timing not), PORTKEY, QIANFAN, REKA, REQUESTY (successful-only known, charge timing not), SAMBANOVA, SARVAM, SCALEWAY, SGLANG, SILICONFLOW, SILICONFLOWINTL, SPARK, STEPFUN, TGENWEBUI, TGI, TOGETHER, TOKENROUTER (units known, charge timing not), UPSTAGE, VENICE (x402 known, charge timing not), VERCELAIGATEWAY, VLLM, WAFER (components known, charge timing not), WANDBINFERENCE, WATSONX, WRITER, XAI, XIAOMIMIMO, XINFERENCE, YI01, ZAI, ZENMUX (items known, charge timing not), ZHIPU.
*(This is the majority of the inventory: most families publish a price per model but not the charge timing or the cap unit, and AGENTS.md rule 38 forbids inferring it.)*

**Rate limit (Section 3) — Retry-After / queueing not established:** the families below mention `Retry-After` only incidentally or not at all in a cited row, and no queueing behaviour is documented. Checked: each family's `behaviours.md`/`status-codes.md` for a rate-limit row.
The `Retry-After`-mentioning set is large (81 of 100 families name it somewhere), but for **CHUTES** ("no mention of `Retry-After`… anywhere in the 42k-line capture", `CHUTES/status-codes.md:33`), **OVH** (529 unconfirmed, `OVH/status-codes.md:29`), **GEMINI** (no documented REST Retry-After header, `GEMINI/behaviours.md:35`), and the local servers whose limits are operator-set (vLLM, SGLang, TGI, TGENWEBUI, LocalAI cluster mode) the precise honour/ignore behaviour is **not established** beyond the rows in Section 3.

**Credential shape (Section 4) — auth shape not established:** for the families below the README records a key prefix but no `behaviours.md` auth row naming the header/scheme, so the exact credential shape beyond "bearer" is **not established**. Checked: each family's `README.md` identity table and `behaviours.md`.
ARCEE (bearer, `rcai-` prefix — shape known, no custom-header evidence), AWANLLM, BAICHUAN (bearer per the 401 message — known), CEREBRAS, CHUTES, COHERE, DEEPINFRA, DEEPSEEK, DIGITALOCEAN (DO API token — known), FIREWORKS, FRIENDLI, GROQ, KILOCODE, KONGAI (two layers — known), LAMBDA, LLM7, LMDSTUDIO/LMSTUDIO (placeholder key — known), MISTRAL, MOONSHOT, MOONSHOTINTL, NEBIUS, NOVITA, OLLAMA (known), OPENCODEZEN (known), OVH, PERPLEXITY, PORTKEY (known), QIANFAN (known), REKA, REQUESTY, SAMBANOVA, SARVAM, SCALEWAY (UUID secret key — known), SILICONFLOW, SILICONFLOWINTL, SPARK (known), STEPFUN, TOGETHER, UPSTAGE, WANDBINFERENCE, WRITER, XAI, XIAOMIMIMO, YI01, ZAI, ZHIPU (known).

**Nested model id (Section 6) — nesting convention not established:** the families below publish flat or single-slash model ids in their docs; whether any of them hosts third-party models under a vendor segment (as NVIDIA does) is **not established**. Checked: each family's `behaviours.md`/`status-codes.md`/`messages.md` for a model-id row.
All families other than those rowed in Section 6. In particular the READMEs of COHERE, DEEPSEEK, MISTRAL, MOONSHOT, TOGETHER, XAI, etc. do not record a vendor-segment convention, and no probe captured a two-slash id for them.

**Cross-cutting:** `provider-probes.json` is a probe-**caveat** list (three families), **not** a base-URL→dead map; it omits ANYSCALE and LAMBDA entirely (`RECOVERY-REMAINING-CLASSES.md`, closing section). A dead-provider registry must be newly derived from the four READMEs that state it in prose (ANYSCALE, HYPERBOLIC, GITHUBMODELS, LAMBDA), because GITHUBMODELS and HYPERBOLIC answer 200 on `GET /` and a liveness/DNS-style check would wrongly clear them.

---

## Coverage ledger

Every one of the 100 families is accounted for in at least one scenario section above; the table marks which scenarios have a citable row per family. `H` = health (§1), `B` = billing (§2), `R` = rate limit (§3), `C` = credential (§4), `F` = failure triage (§5), `N` = nested id (§6). A blank cell means the pair is in Section NE for that family.

| family | H | B | R | C | F | N |
|---|---|---|---|---|---|---|
| AI21 | ✓ | | ✓ | ✓ | ✓ | |
| AIMLAPI | ✓ | ✓ | | ✓ | | |
| ANTHROPIC | ✓ | ✓ | ✓ | ✓ | ✓ | |
| ANYSCALE | ✓ | | | | | |
| ARCEE | ✓ | ✓ | | ✓ | | |
| ARK | ✓ | | | ✓ | | |
| AWANLLM | ✓ | | | | | |
| AZUREOPENAI | ✓ | | | ✓ | | |
| BAICHUAN | ✓ | | | ✓ | | |
| BASETEN | ✓ | ✓ | | | ✓ | |
| BEDROCK | ✓ | ✓ | | ✓ | | |
| CEREBRAS | ✓ | ✓ | | | | |
| CHUTES | ✓ | ✓ | ✓ | | | |
| CLINE | ✓ | ✓ | | ✓ | | |
| CLOUDFLAREGATEWAY | ✓ | ✓ | | ✓ | | |
| CLOUDFLAREWORKERS | ✓ | ✓ | ✓ | | | ✓ |
| COARENA | ✓ | ✓ | | ✓ | | ✓ |
| COHERE | ✓ | ✓ | ✓ | | ✓ | |
| DASHSCOPE | ✓ | ✓ | ✓ | | | |
| DASHSCOPEINTL | ✓ | | ✓ | | | |
| DEEPINFRA | ✓ | | | | | |
| DEEPSEEK | ✓ | | | | | |
| DIGITALOCEAN | ✓ | | ✓ | ✓ | | |
| DMXAPI | ✓ | ✓ | | | | |
| ENVOYGATEWAY | | ✓ | ✓ | | | |
| FEATHERLESS | ✓ | ✓ | ✓ | | | |
| FIREWORKS | ✓ | | ✓ | | | |
| FRIENDLI | ✓ | ✓ | | | | |
| GEMINI | ✓ | ✓ | ✓ | ✓ | | ✓ |
| GITEEAI | ✓ | | | | | |
| GITHUBMODELS | ✓ | | | | | |
| GPT4ALL | ✓ | | | ✓ | | |
| GROQ | ✓ | | | | | |
| HELICONEGATEWAY | ✓ | ✓ | ✓ | | | |
| HMS | ✓ | | | ✓ | | ✓ |
| HUNYUAN | ✓ | ✓ | | ✓ | | |
| HYPERBOLIC | ✓ | | | | | |
| IONOS | ✓ | ✓ | ✓ | | ✓ | |
| KILOCODE | ✓ | ✓ | | | | |
| KIMICODING | ✓ | ✓ | ✓ | ✓ | ✓ | |
| KONGAI | ✓ | | | ✓ | | |
| LAMBDA | ✓ | | | | | |
| LIGHTNINGAI | ✓ | ✓ | | ✓ | | |
| LITELLM | ✓ | ✓ | | ✓ | | |
| LMSTUDIO | ✓ | | | ✓ | | |
| LLAMACPP | ✓ | | | ✓ | | |
| LLM7 | ✓ | | | | | |
| LOCALAI | ✓ | | ✓ | ✓ | | |
| MINIMAX | ✓ | | | | | |
| MINIMAXINTL | ✓ | ✓ | | | | |
| MISTRAL | ✓ | | | | | |
| MOONSHOT | ✓ | ✓ | | | | |
| MOONSHOTINTL | ✓ | ✓ | | | | |
| NANOGPT | ✓ | ✓ | ✓ | | ✓ | |
| NEBIUS | ✓ | | ✓ | | ✓ | |
| NOVITA | ✓ | | ✓ | | | |
| NVIDIA | ✓ | | | | | ✓ |
| OCI | ✓ | | | ✓ | | |
| OLLAMA | ✓ | | ✓ | ✓ | | |
| OLLAMACLOUD | ✓ | | | ✓ | | |
| OPENAI | ✓ | ✓ | ✓ | | ✓ | |
| OPENCODEZEN | ✓ | | | ✓ | | |
| OPENROUTER | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| OPPER | ✓ | ✓ | | | | ✓ |
| OVH | ✓ | | ✓ | | ✓ | |
| PERPLEXITY | ✓ | ✓ | ✓ | | | |
| PORTKEY | ✓ | | | ✓ | | |
| QIANFAN | ✓ | | ✓ | ✓ | ✓ | |
| REKA | ✓ | | | | | |
| REQUESTY | ✓ | ✓ | ✓ | | ✓ | |
| SAMBANOVA | ✓ | | | | | |
| SARVAM | ✓ | | ✓ | | | |
| SCALEWAY | ✓ | | ✓ | | ✓ | |
| SGLANG | ✓ | | ✓ | ✓ | | |
| SILICONFLOW | ✓ | | | | | |
| SILICONFLOWINTL | ✓ | | | | | |
| SPARK | ✓ | | | ✓ | | |
| STABILITY | ✓ | | | ✓ | | |
| STEPFUN | ✓ | | | | | |
| TGENWEBUI | ✓ | | ✓ | ✓ | ✓ | |
| TGI | ✓ | | ✓ | ✓ | ✓ | |
| TOGETHER | ✓ | | | | | |
| TOKENHARBOR | ✓ | ✓ | | ✓ | | ✓ |
| TOKENROUTER | ✓ | ✓ | | ✓ | | ✓ |
| UPSTAGE | ✓ | | | | | |
| VENICE | ✓ | ✓ | | | | |
| VERCELAIGATEWAY | ✓ | | | | | ✓ |
| VERTEXAI | ✓ | | | ✓ | | |
| VLLM | ✓ | | ✓ | | | |
| WAFER | ✓ | ✓ | ✓ | | ✓ | |
| WANDBINFERENCE | ✓ | | | | | |
| WATSONX | ✓ | | | ✓ | | |
| WRITER | ✓ | | | | | |
| XAI | ✓ | | | | | |
| XIAOMIMIMO | ✓ | | | | | |
| XINFERENCE | ✓ | | | ✓ | | |
| YI01 | ✓ | | | | | |
| ZAI | ✓ | | | | | |
| ZENMUX | ✓ | ✓ | | ✓ | | ✓ |
| ZHIPU | ✓ | | | ✓ | | |

---

## Row counts

- **Section 0 (cross-cutting):** 4 rule tables (limit_scope, silent-200, credential placement, nested-id) — apply to all 100 families.
- **Section 1 (health):** 15 family rows + 2 grouped rows (public-catalog routers, local servers) = **17 rows** covering 34 families explicitly + 21 grouped.
- **Section 2 (billing):** **36 rows** (one per family with a citable billing model).
- **Section 3 (rate limit):** **27 rows**.
- **Section 4 (credential):** **31 rows** + 6 "where the tool must not put it" rows = **37 rows**.
- **Section 5 (failure triage):** **18 rows**.
- **Section 6 (nested id):** **11 rows**.
- **Section NE:** 5 not-established blocks (health, billing, rate limit, credential, nested id) + 1 cross-cutting gap.
- **Coverage ledger:** 100 family rows × 6 scenario columns.

**Scenarios that changed a verdict:** (1) GITHUBMODELS/HYPERBOLIC from `probe:200`-ship to DO NOT SHIP via `liveness_is_health_answer` + the silent-200 defence; (2) ENVOYGATEWAY's charge-**after**-response making the first 429 retrospective; (3) VENICE's 402 as an x402 challenge, not a balance error; (4) LocalAI refusing (not queueing) at the model level with two patience profiles; (5) TGI's 429-before-validation with no Retry-After; (6) IONOS/NEBIUS 529 ≠ 429; (7) NVIDIA's two-slash id resolved by `family_of`-before-first-slash; (8) the `:free`/`-free` collision with the Gemini method separator; (9) AI21's undocumented 400 rescued to Account-scope by the body-consult path.