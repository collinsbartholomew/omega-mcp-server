# HYPERBOLIC — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Inference decommission | The inference API is removed: every model call returns `404` code `40401` "This inference endpoint has been decommissioned and is no longer available", "unconditional across model, body and credential" (2026-12-13 correction, re-confirmed by dated probe 2026-12-14). | There is no inference behaviour left to route to. The slot is DO-NOT-SHIP: remove it from the live inventory rather than benching or failing over into it. | `rust/docs/providers/HYPERBOLIC/README.md` (corrected 2026-12-13) · `rust/configs/providers.100.md` (HYPERBOLIC row) · Dated probe 2026-12-14 (`POST /v1/chat/completions` → 404/40401) |
| Probe trap (root 200) | "`GET /` returns 200, so a host-liveness probe reports it healthy while every model call fails" — the 2026-12-13 correction's words; the 2026-12-14 probe saw `GET /` → `200 {"msg":"Hello! Welcome to Hyperbolic AI Inference."}`. | A liveness probe against the root reports alive; a keyless `GET /models`-style discovery on this host would likewise conclude nothing useful. Discovery must special-case DO-NOT-SHIP slots instead of trusting 200s. | `rust/docs/providers/HYPERBOLIC/README.md` · Dated probe 2026-12-14 (`GET /` → 200 greeting) |
| Route surface state | The versioned inference routes are gone: `GET /v1/` → `404 {"detail":"Not Found"}`; the model call → 404/40401. | Both the discovery route and the inference route are absent; no partial surface remains. | Dated probe 2026-12-14 |
| Docs surface state | The documentation's inference pages no longer resolve: `/docs/inference/errors`, `/docs/inference/quickstart`, `/docs/inference/overview`, `/docs/changelog` all return 404 (the site nav still lists them). | There is no first-party error catalogue to cite; this folder's rows rest on the probes and the surviving correction. | `https://docs.hyperbolic.ai/docs/inference/errors` etc. (fetched 2026-12-14; all 404) |
| Credential independence | The 40401 answer is "unconditional across… credential" — the same body arrives with or without a key. | An auth-shaped probe cannot detect the retirement; only the docs pass could. | `rust/docs/providers/HYPERBOLIC/README.md` (2026-12-13) · Dated probe 2026-12-14 (uncredentialed request, same 40401 body shape as recorded) |
| GPU marketplace continues | The marketing site still advertises on-demand H100/H200/B200 instances, Managed Kubernetes and "Inference" as a product line, but the documented inference API surface is gone. | The slot's scope is the OpenAI-compatible inference endpoint only; the GPU marketplace is a different product this folder does not cover. | `https://hyperbolic.ai/` (fetched 2026-12-14) |
| Rate limits, retries, streaming, concurrency, tiers, timeouts, pagination, idempotency | No inference surface remains to document any of them. | Nothing to bench; the behaviours record is the decommission plus its routing consequence. | Dated probes 2026-12-14 (no headers, no second status observed) |

## Not established

- **Any live behaviour of the GPU marketplace surface** (instances, pricing, quotas). Out of this folder's scope and not investigated. Checked: the marketing site only (fetched 2026-12-14).
- **Whether the inference endpoint returns anything other than 404/40401** under any model, body or credential. The established correction says unconditional; the 2026-12-14 probe re-confirmed one shape. Checked: `rust/docs/providers/HYPERBOLIC/README.md` and the dated probe.
- **A decommission date or announcement page.** Not published on the fetched docs. Checked: the 404s above.