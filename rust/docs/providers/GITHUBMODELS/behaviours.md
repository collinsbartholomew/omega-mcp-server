# GITHUBMODELS — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Retirement | "As of July 30, 2026, GitHub Models has been fully retired. The playground, model catalog, inference API, and bring your own key (BYOK) are no longer available to any customer." | The slot has no capability to route to; any routing entry for it is dead weight, not a fallback. | `https://docs.github.com/en/github-models` (fetched 2026-12-14) |
| Probe trap | The inventory's `probe:200` was "misleading: the 200 is a plain-text `OK` health answer on *every* route including `POST /chat/completions`, with or without a credential, so a discovery step probing `GET /models` concludes this provider is alive and keyless. It is neither." | A keyless `GET /models` probe reports alive-and-keyless for a retired service — the exact failure this folder exists to prevent. The discovery step must special-case DO-NOT-SHIP slots instead of trusting 200s. | `rust/docs/providers/GITHUBMODELS/README.md` (corrected 2026-12-13 by the docs pass) · `rust/configs/providers.100.md` (GITHUBMODELS row) |
| Credential surface | No credential produces a different answer: the health answer is identical with or without a GitHub PAT (`ghp_`, `github_pat_`). | An auth-check-shaped probe reports nothing; the retirement is detectable only from documentation, not from responses. | `rust/docs/providers/GITHUBMODELS/README.md` (same correction) |
| Routing consequence | DO NOT SHIP: remove the slot from routing/inventory; do not bench, do not fail over to it, and do not infer liveness or keylessness from a 200 on it. | Any pipeline that keeps the slot "just in case" will silently send traffic into a health endpoint that always answers 200 and never completes a call. | `rust/docs/providers/GITHUBMODELS/README.md` ("DO NOT SHIP") · `rust/configs/providers.100.md` (same) |
| Replacement surface (documented) | "For new and existing projects that need AI model access, Azure AI Foundry offers a broad model catalog. To build AI-powered workflows directly on GitHub, you can use GitHub Copilot." Also: "GitHub Models was a separate service from GitHub Copilot and is unrelated to GitHub Copilot services." | The documented migration target is Azure AI Foundry (or Copilot for GitHub-side workflows) — a re-homing decision, not a retry policy. | `https://docs.github.com/en/github-models` (fetched 2026-12-14) |
| Rate limits, retries, streaming, timeouts, pagination, idempotency | No platform surface remains to document any of them. | Nothing to bench; the provider's behaviours file records only the retirement and its routing consequence. | `https://docs.github.com/en/github-models` (fetched 2026-12-14) — no API reference remains on the page |

## Not established

- **Any historical rate limits, headers or error surface.** The service's docs are gone; the surviving research intentionally did not preserve the old surface because it no longer applies. Checked: `https://docs.github.com/en/github-models` (fetched 2026-12-14) and `rust/docs/providers/GITHUBMODELS/README.md`.
- **The exact host/path that answers the health `OK`** (e.g. whether the answer comes from an edge cache or the retired host). Only the behaviour — plain-text `OK` on every route — is recorded. Checked: the README's probe record (2026-12-13).