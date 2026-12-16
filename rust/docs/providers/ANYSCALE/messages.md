# ANYSCALE — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

The host answers no API envelope at all. Every route — inference, model list,
root, unknown — returns the same **HTML sunset page** as a static S3 object
(`Content-Type: text/html`, `Server: AmazonS3`, `Last-Modified: Thu, 01 Aug 2024
21:04:05 GMT`). The message is free text in `<p>` elements, not JSON; a matcher
written for `{"error":…}` will find nothing and must key on the body text or the
headers instead.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `404` | `<p>Thank you for using Anyscale's Public Endpoints API.</p>` `<p>Effective August 1, 2024 Anyscale Endpoints API is available exclusively through the fully Hosted Anyscale Platform. Multi-tenant access to LLM models has been removed.</p><p>With the Hosted Anyscale Platform, you can access the latest GPUs billed by <a href="https://www.anyscale.com/pricing">the second</a>, and deploy models on your own dedicated instances. Enjoy full customization to build your end-to-end applications with Anyscale. <a href="https://console.anyscale.com/register/ha">Get started</a> today.</p>` | The multi-tenant Endpoints API was withdrawn effective 2024-08-01; the only successor is the fully Hosted Anyscale Platform (per-second GPU billing, customer-dedicated instances, signup at `console.anyscale.com/register/ha`). The page is a frozen S3 object — `Last-Modified: Thu, 01 Aug 2024 21:04:05 GMT`. | Remove the family from routing. This is PERMANENT REJECTION: no retry, backoff or credential changes anything. Treat the HTML body (not a status heuristics table) as the signal: `Server: AmazonS3` + this text = sunset. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/anyscale.txt` (identical on `/`, `/v1`, `/v1/models`, `/v1/chat/completions`, `/nope`) |
| (none) | No `Retry-After`, no `X-*` headers, no JSON, no request id on any response | The host emits no machine-readable error surface at all — nothing to parse beyond status + body. | Do not build a matcher that expects an envelope; key on `Content-Type: text/html` + `Server: AmazonS3`. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/anyscale.txt` (header dump shows only `Server`, `Content-Type`, `Last-Modified`) |
| Historical (pre-sunset) | Docs-era env conventions: `ANYSCALE_BASE_URL="https://api.endpoints.anyscale.com/v1"`, `ANYSCALE_API_KEY` holding an `esecret_…` key; docs instructed "not all arguments are currently supported and will be ignored by the backend". | How the service used to be called. Documented on the archived pages that also carried the sunset notice. | Historical record only; both env conventions now resolve to the sunset page. | `https://web.archive.org/web/20240715120406/https://docs.anyscale.com/endpoints/text-generation/query-a-model/` (captured 2024-07-15) |

## Not established

- **Any JSON message, error code, or machine-readable field from this host.** None exists on any probed route; the response is HTML only. Checked: 5 live probes 2026-12-14.
- **The Endpoints-era error message texts** (401/429 wording): the archived docs publish auth mechanics and the concurrency limit but no sample error bodies. Checked: 2024-07-15 captures of `/endpoints/text-generation/authenticate/` and `/query-a-model/`; the Wayback URL index for `/endpoints/text-generation/*` lists no error-reference page.
- **Whether Anyscale's Hosted Platform exposes any OpenAI-compatible endpoint** (and thus any message catalogue): the current docs describe Ray Serve services/jobs, not a hosted LLM gateway. Checked: `https://docs.anyscale.com/llms.txt` fetched 2026-12-14.