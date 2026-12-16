# GITHUBMODELS — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

The only message this provider still produces is a health answer, quoted verbatim
from the 2026-12-13 probe correction, and GitHub's retirement notice, quoted
verbatim from the live docs (fetched 2026-12-14). There is no error-message
catalogue to map, because there is no API.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` (any route, with or without a credential) | A plain-text `OK` health answer | The host is up and answering a health check; it is **not** answering an inference or catalog request — the correction records the same `OK` on `POST /chat/completions` and on `GET /models`. | Never treat this `OK` as availability or as a keyless-capability answer. Retire the route. | `rust/docs/providers/GITHUBMODELS/README.md` (corrected 2026-12-13 by the docs pass) |
| Documentation page | "GitHub Models has been retired. As of July 30, 2026, GitHub Models has been fully retired. The playground, model catalog, inference API, and bring your own key (BYOK) are no longer available to any customer." | First-party retirement notice; everything the slot might serve is gone. | Take the slot out of the live inventory. The docs' replacement paths: "For new and existing projects that need AI model access, Azure AI Foundry offers a broad model catalog" and GitHub Copilot for GitHub-side workflows. | `https://docs.github.com/en/github-models` (fetched 2026-12-14) |
| Documentation page (scope note) | "GitHub Models was a separate service from GitHub Copilot and is unrelated to GitHub Copilot services." | The retirement does not touch Copilot; do not fail over Copilot-shaped routing on this fact. | Keep Copilot-facing routes separate from this retired slot. | `https://docs.github.com/en/github-models` (fetched 2026-12-14) |

## Not established

- **Any error message, code, or body shape from the retired service.** The surviving research records only the plain-text `OK` health answer; GitHub's pages publish no error reference for a retired service. Checked: `https://docs.github.com/en/github-models` (fetched 2026-12-14) and `rust/docs/providers/GITHUBMODELS/README.md`.
- **Headers on the health answer** (any rate-limit or request-id header). Not recorded in the surviving research. Checked: the README's probe record (2026-12-13).