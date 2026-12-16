# ANYSCALE — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**The service is sunset. Permanent rejection — remove from routing.** Live probes
2026-12-14: every path on `api.endpoints.anyscale.com` — `/`, `/v1`,
`/v1/models`, `/v1/chat/completions`, and unknown paths alike — answers HTTP
`404` with a **static AmazonS3 sunset page** (`Server: AmazonS3`,
`Content-Type: text/html`, `Last-Modified: Thu, 01 Aug 2024 21:04:05 GMT`), the
page Anyscale published when it removed multi-tenant access. The response is a
frozen object from 2024-08-01: it cannot change, no retry can clear it, and no
credential exists that would change it. This is the only status the host
returns; the historical Endpoints-era catalogue is documented below it, from
dated Anyscale docs captures, for the record.

The routing rule follows directly: a 404 from this host is PERMANENT REJECTION,
not TRANSIENT OVERLOAD — the multi-tenant Endpoints API was withdrawn and the
successor (the Hosted Anyscale Platform) is a different product with a different
auth, billing and deployment model, not a base-URL swap.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `404` (sunset page) | Every route answers a static HTML page: "Thank you for using Anyscale's Public Endpoints API. Effective August 1, 2024 Anyscale Endpoints API is available exclusively through the fully Hosted Anyscale Platform. Multi-tenant access to LLM models has been removed." Headers: `Server: AmazonS3`, `Content-Type: text/html`, `Last-Modified: Thu, 01 Aug 2024 21:04:05 GMT`. Observed identically on `/`, `/v1`, `/v1/models`, `/v1/chat/completions` and `/nope`. | Error (PERMANENT REJECTION — service withdrawn) | Remove the family from routing; do not retry, do not bench, do not re-probe sooner than the slowest cadence. The successor path is the Hosted Anyscale Platform (console.anyscale.com), a self-deployed per-second-billed product — not an OpenAI-compatible multi-tenant endpoint. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/anyscale.txt` (5 routes, identical 404) |
| `404` — why it is not an overload | The body is not an API error envelope (`{"error":…}`) and carries no retry hint; it is a static S3 object whose `Last-Modified` predates the removal (2024-08-01). There is no `Retry-After`, no maintenance header, no JSON. | Error (PERMANENT REJECTION) | Classify by shape: an HTML body with `Server: AmazonS3` on this host is the sunset page — bench nothing, route nothing. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/anyscale.txt` |
| Historical (pre-sunset) `401` | Documented era: bearer-token auth with keys issued on the Credentials page, env `ANYSCALE_API_KEY`, key format `esecret_…`. Key revocation was self-service on the Credentials page. The auth-era status codes are not published as a table on the captured pages. | Error (PERMANENT REJECTION — historical) | No longer applicable; no credential can authenticate against the withdrawn API. | `https://web.archive.org/web/20240715120406/https://docs.anyscale.com/endpoints/text-generation/authenticate/` (captured 2024-07-15) · `https://web.archive.org/web/20240715120406/https://docs.anyscale.com/endpoints/text-generation/query-a-model/` (captured 2024-07-15) |
| Historical (pre-sunset) concurrency limit | "Anyscale Endpoints rate limits work a little differently than other comparable platforms. The limits depend on the number of concurrent requests in flight, not on the number of tokens or requests per second. You aren't limited in the number of requests you send, but based on how many you send at once. The current default limit is 30 concurrent requests." | Error (limit-shaped — historical) | No longer applicable. Documented for the record: the only published limit was concurrency, not RPM/TPM. | Archived `query-a-model` (captured 2024-07-15; "Rate limiting") |

## Not established

- **Any other status code from this host.** Five routes probed on 2026-12-14 all returned the same static 404; no JSON error body, 429, 401 or 503 exists to observe. Checked: `/tmp/mcp-docs/probes/anyscale.txt`.
- **A published Endpoints-era error-code table.** The captured Anyscale docs pages (query-a-model, authenticate, deprecations index) publish the sunset notice, auth and the concurrency limit but no status-code catalogue; nothing like a 429 body or a `Retry-After` header is documented in the captures. Checked: the 2024-07-15 captures of `/endpoints/text-generation/query-a-model/` and `/authenticate/`; the Wayback index for `/endpoints/text-generation/*` lists no error-reference page.
- **Whether the hosted successor has an OpenAI-compatible surface.** The current Anyscale docs (fetched 2026-12-14 from `https://docs.anyscale.com/`) describe services/jobs on the Hosted Platform via Ray Serve; no multi-tenant OpenAI-compatible LLM endpoint is documented. Checked: `https://docs.anyscale.com/llms.txt` (fetched 2026-12-14) — `/services.md`, `/jobs.md` are the developer surfaces.