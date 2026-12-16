# LMSTUDIO — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overload drops a call that a five-second wait
would have cleared.

**LM Studio publishes no error documentation at all.** This table is therefore
empty, and that is the finding, not a gap in the research: the platform's own
docs cover the API surface (endpoints, payload parameters, JIT loading, idle
TTL, auto-evict, authentication) and never once document a status code, an
error body, a rate limit or a retry rule.

What was checked, so that the absence is auditable:

- The complete developer-docs sitemap captured on 2026-12-13
  (`/home/omega/.cache/docs/lm-docs-sitemap.xml`, 176 URLs) **and re-fetched live
  on 2026-12-14** (`https://lmstudio.ai/docs/sitemap.xml` — identical 176 URLs,
  zero diff). No page matches error / status-code / troubleshoot / failure. The
  only "status" pages are CLI status commands (`server-status`, `daemon-status`,
  `link-status`) and `download-status` — service-state commands, not error
  catalogues.
- Every developer-API page captured on 2026-12-13: core server
  (`/home/omega/.cache/docs/lm-server.html`), authentication
  (`lm-auth.html`), serve-on-local-network (`lm-net.html`), idle TTL and
  auto-evict (`lm-idle.html`), REST v1 overview (`lm-rest.html`),
  OpenAI-compatibility overview (`lm-oai-compat.html`), chat completions
  (`lm-chat.html`), list models (`lm-models.html`).
- A live-server probe on 2026-12-14: nothing was listening on the documented
  port (`http://localhost:1234/v1/models` → connection refused), no `lms` CLI
  was installed, and no LM Studio state directory existed on this host — so no
  live status could be established either.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| — | **No status code is documented anywhere by the platform.** No row belongs in this table until LM Studio publishes one or a live server is run from this host. | — | — | Absence verified against the full docs sitemap (176 URLs, re-fetched 2026-12-14) and all eight captured developer-API pages (2026-12-13); see the Not established section |

## Not established

- **Any status code, including the obvious `400`/`401`/`404`/`429`/`500`.** None is documented. The only auth-adjacent fact is behavioural: authentication is **off by default**, so on a default server there is no documented `401` to return; once enabled, requests "will need to include a valid API Token" (`Authorization: Bearer $LM_API_TOKEN`), but the rejection code for a wrong token is never printed. Checked: `https://lmstudio.ai/docs/developer/core/authentication` (fetched 2026-12-13; captured at `/home/omega/.cache/docs/lm-auth.html`) and the whole sitemap.
- **The status behaviour of `GET /v1/models` when JIT loading is off** (the docs say the list "may include all downloaded models when Just-In-Time loading is enabled" — the empty/different case is not documented). Checked: `https://lmstudio.ai/docs/developer/openai-compat/models` (captured at `/home/omega/.cache/docs/lm-models.html`).
- **Every transient/overload code.** A local single-tenant runtime has no published queue limit or overload code; the TTL/auto-evict page documents unloading behaviour but no rejection. Checked: `https://lmstudio.ai/docs/developer/core/ttl-and-auto-evict` (captured at `/home/omega/.cache/docs/lm-idle.html`).
- **Any live code.** No LM Studio server exists on this host to probe (2026-12-14: port 1234 refused; `which lms` → not found). Installing LM Studio is a GUI-application download and was not performed in this pass.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.