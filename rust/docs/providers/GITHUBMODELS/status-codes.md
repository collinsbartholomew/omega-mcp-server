# GITHUBMODELS — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**This provider is retired — do not ship.** There is no transient/rejection split
to make, because there is no API left to answer either way: GitHub's own
documentation states the service is "fully retired" (30 July 2026) with the
playground, model catalog, inference API and BYOK gone. The only response the
route still produces is the misleading health answer below. The routing
consequence: a status-table-driven decision cannot save this route — the route
must be removed from the inventory, not benched.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | **Not a success** — a plain-text `OK` health answer on *every* route, including `POST /chat/completions`, with or without a credential. Recorded in the 2026-12-13 docs-pass correction: "the 200 is a plain-text `OK` health answer on *every* route including `POST /chat/completions`, with or without a credential, so a discovery step probing `GET /models` concludes this provider is alive and keyless. It is neither." | Warning (misleading liveness signal — looks healthy, serves nothing) | Do not route traffic here. Remove the slot from the live inventory; a probe that records `probe:200` for this provider must be overridden by this folder's DO-NOT-SHIP status, not trusted. | `rust/docs/providers/GITHUBMODELS/README.md` (corrected 2026-12-13 by the docs pass; "Live probe result") · `rust/configs/providers.100.md` (GITHUBMODELS row) |
| `401` / `403` (their absence) | No authentication-bearing status is produced, because the 200 health answer precedes and replaces every credential check. | Info (absence of a signal) | An auth-shaped probe cannot detect the retirement; the retirement itself (doc fact) is the only reliable signal. | `rust/docs/providers/GITHUBMODELS/README.md` (same correction) |
| Any `4xx`/`5xx` from a real inference call | Not established — no inference endpoint exists to produce one. | — | — | See "Not established". |

## Not established

- **Any error status the retired host could return under a different path or credential.** The corrected probe found the plain-text `OK` health answer on every route tried; no `4xx`/`5xx`/`401` surface was observed. Checked: the README's probe record (2026-12-13) and `https://docs.github.com/en/github-models` (fetched 2026-12-14) — the doc page documents no API surface at all, only the retirement notice.
- **Whether the health answer attaches any headers or body beyond plain-text `OK`.** Not recorded in the surviving research. Checked: `rust/docs/providers/GITHUBMODELS/README.md` and `rust/configs/providers.100.md`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.