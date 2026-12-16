# HELICONEGATEWAY — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Helicone's AI Gateway documents its status surface as a table of "Common Error
Scenarios" plus two separate lists that name *which codes trigger which automatic
behaviour*. Those three lists are not identical, and the differences are the
routing-relevant part:

| Source | Codes named |
| - | - |
| Error scenarios table | `400`, `401`, `403`, `429`, `500`, `503` |
| Retry triggers | `429`, `500`, `502`, `503`, `504` — "Requests that fail with client errors (4xx except 429) are not retried" |
| Failover triggers | `429`, `401`, `400`, `408`, `500+` |

**TRANSIENT OVERLOAD — bench it:** `429`, `500`, `502`, `503`, `504`, and `408`.
Helicone's own retry policy names all five of the first list ("Helicone
automatically retries requests that fail with these status codes"), and its
failover policy adds `408` explicitly: "408 — Timeout errors".

**PERMANENT REJECTION — refuse it:** `400`, `401`, `403`. All three are in the
retry policy's exclusion — "Requests that fail with client errors (4xx except
429) are not retried, as these typically indicate issues with the request
itself."

**The two statuses whose meaning flips entirely:** `429` and `401`.

- A `429` is not only a rate limit here. Helicone's table defines it as
  "**Insufficient credits**", with the remedy "Add credits OR configure provider
  keys" — a billing failure wearing a rate-limit status. It only appears as a
  rate limit in the *caller-configured* policy ("If a request is rate-limited, a
  429 rate limit error will be returned") and in the failover/retry lists. Read
  the body before deciding whether to wait or to pay.
- A `401` is both a caller credential failure and a failover trigger. "The
  gateway automatically tries the next provider when encountering these errors:
  … 401 — Authentication errors." So an invalid *provider* key (BYOK) causes
  failover, while an invalid *Helicone* key fails the request outright. The two
  are told apart by the message, and only one of them is retryable by routing.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success — the request completed either through Pass-Through Billing (PTB) or through the caller's own provider keys (BYOK) | Info | None. Note which path served it: "When one method fails, it falls back to alternatives", so a success may have consumed credits the caller did not intend to spend | `https://docs.helicone.ai/gateway/concepts/error-handling.md#how-fallback-works` (fetched 2026-12-14) |
| `400` | Bad Request — "Invalid request format", "Missing required field". Also the context-length trigger: "400 — Context length errors" causes failover | Error (PERMANENT REJECTION for a malformed body); a `400` that is a context-length error causes automatic failover to another provider | Fix the request body or parameters. If failover was configured, a context-length `400` has already been routed around | `https://docs.helicone.ai/gateway/concepts/error-handling.md#common-error-scenarios`; `https://docs.helicone.ai/gateway/provider-routing.md#failover-triggers` (fetched 2026-12-14) |
| `401` | Unauthorized — "Authentication failed", "Check your provider API key in settings", example message "Invalid OpenAI API key". Two distinct causes: an invalid Helicone key, or an invalid BYOK provider key | Error (PERMANENT REJECTION of the request; a *provider*-key 401 is a **failover trigger**, not a dead end) | For a Helicone key: check the key itself (the probe bodies are plain text, not JSON). For a BYOK key: "Check your provider API key in settings", and know that "Your keys are always tried first, then Helicone's managed keys as fallback" | `https://docs.helicone.ai/gateway/concepts/error-handling.md#common-error-scenarios`; `https://docs.helicone.ai/gateway/provider-routing.md#bring-your-own-keys-byok` (fetched 2026-12-14) |
| `403` | Forbidden — "Access forbidden", "Wallet suspended, model blocked" | Error (PERMANENT REJECTION; also the top of the error-priority order) | "Contact support@helicone.ai". Helicone ranks it first precisely because it is the least caller-fixable: "403 Forbidden → Critical access issue, contact support" | `https://docs.helicone.ai/gateway/concepts/error-handling.md#priority-order` (fetched 2026-12-14) |
| `408` | Request Timeout — "Timeout errors", a failover trigger | Error (TRANSIENT OVERLOAD) | Wait and retry, or rely on automatic failover to the next provider | `https://docs.helicone.ai/gateway/provider-routing.md#failover-triggers` (fetched 2026-12-14) |
| `429` | Too Many Requests — in Helicone's own error table this means "**Insufficient credits** / No Helicone credits, no BYOK", remedy "Add credits OR configure provider keys". It *also* means a caller-configured rate limit: "If a request is rate-limited, a `429` rate limit error will be returned" | Error (PERMANENT REJECTION when it is the billing case; TRANSIENT OVERLOAD when it is a rate limit or a provider 429) | Read the body. Billing case → add credits at `/credits` or configure provider keys at `/settings/providers`. Rate-limit case → "Retry with exponential backoff" or enable retries. Helicone's own sample classify function calls the 429 "rate_limit" and `retryable: true`, and its retry example treats it as retryable — so the docs themselves admit both readings | `https://docs.helicone.ai/gateway/concepts/error-handling.md#common-error-scenarios`; `https://docs.helicone.ai/features/advanced-usage/custom-rate-limits.md#extracting-rate-limit-response-headers`; `https://docs.helicone.ai/features/advanced-usage/retries.md#retry-triggers` (fetched 2026-12-14) |
| `500` | Internal Server Error — "Upstream provider error", "Provider API timeout" | Error (TRANSIENT OVERLOAD; retried and failed over) | "Check provider status or retry" | `https://docs.helicone.ai/gateway/concepts/error-handling.md#common-error-scenarios` (fetched 2026-12-14) |
| `502` | Bad Gateway — named only in the retry-trigger list: "502 - Bad gateway" | Error (TRANSIENT OVERLOAD) | Retried automatically up to `Helicone-Retry-Num` (default 5) with exponential backoff | `https://docs.helicone.ai/features/advanced-usage/retries.md#retry-triggers` (fetched 2026-12-14) |
| `503` | Service Unavailable — "Provider temporarily down, retry later", "Provider maintenance" | Error (TRANSIENT OVERLOAD) | Retry later; automatic retries handle it if enabled | `https://docs.helicone.ai/gateway/concepts/error-handling.md#common-error-scenarios` (fetched 2026-12-14) |
| `504` | Gateway Timeout — named only in the retry-trigger list: "504 - Gateway timeout" | Error (TRANSIENT OVERLOAD) | Retried automatically; also a failover trigger as `500+` | `https://docs.helicone.ai/features/advanced-usage/retries.md#retry-triggers`; `https://docs.helicone.ai/gateway/provider-routing.md#failover-triggers` (fetched 2026-12-14) |
| `5xx` (general) | Server errors, as a failover class — "500+ — Server errors" | Error (TRANSIENT OVERLOAD) | Failover handles it: "Instantly tries the next provider on errors (rate limits, timeouts, server errors, etc.)" | `https://docs.helicone.ai/gateway/provider-routing.md#failover-triggers` (fetched 2026-12-14) |

## Dated probes (2026-12-14, unauthenticated, this workspace)

| Probe | Result |
| - | - |
| `GET https://ai-gateway.helicone.ai/v1/models` | `200`, 9,443 bytes, 111 entries, each with only `created`, `id`, `object`, `owned_by` |
| `POST /v1/chat/completions` with no `Authorization` header | `401`, `content-type: text/plain;charset=UTF-8`, `content-length: 32`, body `Invalid Helicone API key (hshed)` — **plain text, not JSON**, and no `www-authenticate` |
| `POST /v1/chat/completions` with `Authorization: Bearer sk-bogus-0000` | `401`, same content-type, body `Invalid Helicone API key` |

The two 401 bodies differ by exactly five characters — ` (hshed)` — and the
no-auth variant is the longer of the two. Probe captured 2026-12-14 with `curl`
from this workspace; no API key was used.

## Not established

- **A complete status-code catalogue.** Helicone's docs contain no page
  enumerating status codes. The rows above come from the "Common Error Scenarios"
  table, the "Priority Order" list, the retry-trigger list and the failover-trigger
  list. Checked: `https://docs.helicone.ai/gateway/concepts/error-handling.md`,
  `https://docs.helicone.ai/features/advanced-usage/retries.md`,
  `https://docs.helicone.ai/gateway/provider-routing.md`,
  `https://docs.helicone.ai/features/advanced-usage/custom-rate-limits.md`,
  `https://docs.helicone.ai/gateway/overview.md`, and the documentation index at
  `https://docs.helicone.ai/llms.txt`.
- **`402`, `404`, `410`, `412`, `413`, `422` on this gateway.** None appears in any
  Helicone page. There is no documented payment-required status distinct from the
  429 credits case, and no documented not-found status. Checked: the same five
  pages.
- **The error envelope.** Helicone's two documented examples use
  `{"error":{"message":…,"type":…,"code":…}}` — `{"error":{"message":"Authentication failed","type":"invalid_api_key","code":401}}` for a BYOK failure and
  `{"error":{"message":"Insufficient credits","type":"request_failed","code":429}}`
  for a credits failure. The 2026-12-14 probes returned **plain text**, not that
  envelope, so the JSON shape is documented for gateway-level errors while the
  gateway's own auth rejection is text. Which envelope applies to which failure
  class is not stated. Checked: the error-handling page (two JSON examples) and
  the probes above.
- **Whether a `429` from a rate limit carries `Helicone-RateLimit-*` headers or a
  `Retry-After`.** The rate-limits page documents the three
  `Helicone-RateLimit-*` headers for *caller-configured* policies and says
  nothing about the response to a platform or provider 429. Checked:
  `https://docs.helicone.ai/features/advanced-usage/custom-rate-limits.md#extracting-rate-limit-response-headers`.
- **Any documented error message for a `403`.** The table's example column says
  "Wallet suspended, model blocked" as examples of the *situation*, not as
  verbatim text. Checked: the error-handling page.
- **Whether a `429` means credits or a rate limit from the status alone.** The
  docs never disambiguate. Checked: the error-handling page and the rate-limits
  page; the body text is the only signal, and no body examples for the two 429
  cases are both published.
- **Any in-stream error event or SSE failure envelope.** No Helicone page
  describes one. Checked: the same five pages.
- **A live capture of any limited-path message** (429, 403, 500). Each needs a key
  with an exhausted credit balance or a blocked wallet. Checked: the
  error-handling and rate-limits pages, which print shapes rather than captures.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.