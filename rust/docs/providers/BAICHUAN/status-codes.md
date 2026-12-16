# BAICHUAN — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Baichuan publishes **no error-code or status-code catalogue that is reachable from
this host**. The documentation site (`platform.baichuan-ai.com/docs/…`) is a
JavaScript-only single-page application: every URL tried — `/docs/api`,
`/docs-v2/api`, `/docs-v2/api-reference`, `/docs/errCode`, `/llms.txt` — returned the
same 312-byte shell, and `platform.baichuan-ai.com/` redirects to `/homePage` (118
bytes). No `llms.txt` or `.md` twin exists.

Every row below therefore comes from a dated live probe. Only two statuses were
reachable unauthenticated; the gaps are recorded in the Not-established section
rather than guessed.

TRANSIENT OVERLOAD: none observed. No rate-limit or overload status could be
reached.
PERMANENT REJECTION: `401` (no key), `404` (unknown path).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. | Info | Nothing to correct. | — (not reachable unauthenticated; no catalogue) |
| `401` | Unauthorized — no credential. Body: `{"error":{"code":"api_key_empty","param":null,"type":"authentication_error","message":"You didn't provide an API key. You need to provide your API key in an Authorization header using Bearer auth (i.e. Authorization: Bearer YOUR_KEY). You can obtain an API key from https://platform.baichuan-ai.com/console/apikey."}}` | Error (PERMANENT REJECTION, account-scope) | Supply the key in the `Authorization` header. **Observed live**, identical on `GET /models` and `POST /chat/completions` at `https://api.baichuan-ai.com/v1`. The `code` field (`api_key_empty`) is the only machine-readable identifier Baichuan exposes, and the message names the console URL for key creation. | 2026-12-14 probes `/tmp/cn-docs/probes/rest.txt` |
| `404` | Not found — unknown path. Body: `{"timestamp":"2026-12-14T09:52:30.817+00:00","status":404,"error":"Not Found","path":"/v1/nonexistent"}` | Error (PERMANENT REJECTION, route-scope) | Fix the path. Note the body is a **Spring-style** error object (`timestamp`, `status`, `error`, `path`) — a different shape from the OpenAI envelope used for the 401, and it echoes the request path back. | 2026-12-14 probe `/tmp/cn-docs/probes/rest.txt` |

## Not established

- **Any error-code or status-code catalogue.** Baichuan's docs are a JS-only SPA; no `llms.txt`, `.md` twin, or static error page was reachable. Checked: `https://platform.baichuan-ai.com/docs/errCode`, `/docs/llms.txt`, `/docs/api`, `/docs-v2/api`, `/docs-v2/api-reference` (all returned the 312-byte shell) and `https://platform.baichuan-ai.com/` (118-byte redirect to `/homePage`).
- **Any status beyond 200/401/404** — in particular `400`, `402`, `403`, `429`, `500`, `503`. None was reachable without a credential. Checked: `/tmp/cn-docs/probes/rest.txt`.
- **The verbatim English text of a rate-limit, balance, invalid-model or content-safety error.** Only the 401 and 404 bodies are known. Checked: the probes.
- **Whether a `429` would carry `Retry-After` or rate-limit headers.** Not documented; the observed 401/404 carried no such headers. Checked: the probes.
- **Whether the numeric `code` field appears on other error paths** (only `api_key_empty` was observed). Checked: the probes.
- **Whether the `404`'s `timestamp` is UTC or local** (the observed value carries a `+00:00` offset, so it is UTC in this instance, but the format is Spring's default and not documented). Checked: the probe.
- **Any per-model or per-tier limit.** Not published anywhere reachable. Checked: the doc host.
- **Whether `api.baichuan-ai.com` is the only API host** (the inventory lists one base). Checked: the probes and the inventory row.