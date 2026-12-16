# LAMBDA — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Unresolvable base | Four candidate inference hostnames — `api.lambdalabs.com`, `lambda-dev-api.lambdalabs.com`, `api.lambda.ai`, `api.lambdalabs.ai` — have no DNS record. The inventory's earlier "docs redirects; base verified from docs redirect target" was "wrong" per the 2026-12-13 correction. | The slot cannot be probed or routed: a DNS failure is a client-side permanent defect, not a provider status. Discovery must remove it, not bench it. | Dated DNS check 2026-12-14 (all four fail `Name or service not known`) · `rust/docs/providers/LAMBDA/README.md` (corrected 2026-12-13) · `rust/configs/providers.100.md` (LAMBDA row) |
| Product shape | Lambda's public site documents GPU rental: "Supercomputers for training and inference", 1-Click Clusters, Instances (NVIDIA GB300 NVL72, HGX B300, B200, H200), single-tenant clusters — with "Launch GPU instance" as the primary action. | The company sells compute, not a hosted inference endpoint; an OpenAI-compatible inference slot has nothing to attach to. | `https://lambda.com/` (fetched 2026-12-14) |
| "LLM index" is not an API | The site's LLM index ("Lambda's catalog of model cards… Search by model name to get architecture breakdowns, hardware requirements, deployment guides, and throughput benchmarks on NVIDIA GPUs") lists models for self-hosted deployment. | A catalogue of model cards ≠ an inference API; no base URL or endpoint is documented anywhere on the fetched pages. | `https://lambda.com/inference-models` (fetched 2026-12-14) |
| Domain move | The site notes "Lambda has a new address: lambda.com" (from lambdalabs.com), pointing to docs at `https://docs.lambda.com`. | The brand-domain move does not create an inference API; the DNS check covers both old and new candidate spellings. | `https://lambda.com/` (fetched 2026-12-14) |
| Base URL as shipped | The README's slot base `https://api.lambdalabs.com/v1` matches none of the resolvable hosts; the correction says "Do not ship until a real inference base is established." | Any settings row carrying this base is dead configuration. | `rust/docs/providers/LAMBDA/README.md` |
| Rate limits, retries, streaming, concurrency, tiers, timeouts, pagination, idempotency | No host exists to document them. | Nothing to bench; the behaviours record is the unresolvable base plus its routing consequence. | Dated DNS check 2026-12-14 |

## Not established

- **Any API behaviour of any kind.** No host resolves; the public docs describe GPU rental only. Checked: the four hostnames (dated DNS check 2026-12-14), `https://lambda.com/`, `https://lambda.com/inference-models` (fetched 2026-12-14).
- **Whether a hosted inference product exists in beta or behind a different hostname.** Not documented on the fetched pages. Checked: same pages.
- **Any headers, limits, or error semantics.** Nothing to measure. Checked: same sources.