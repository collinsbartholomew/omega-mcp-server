# PORTKEY — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Portkey (now Prisma AIRS AI Gateway) documents its status surface on three
separate pages that do not overlap cleanly, and the overlap is the important
part. The inference API publishes five "Common Errors" — including **two
non-standard codes, `246` and `446`**, that exist nowhere else in this folder
set. The Admin API publishes nine codes under `AB01`–`AB09`. The limits guide
publishes a three-row table of what happens when a cap is hit. A caller reading
only one of the three will mis-handle the others.

**TRANSIENT OVERLOAD — bench it:** `408`, `429`, and the `5xx` range which the
docs call "an error with Portkey's servers (these are rare)". `429` clears by
itself: "Blocked temporarily. Clears automatically as the time window rolls
forward."

**PERMANENT REJECTION — refuse it:** `401`, `403`, `404`, `409`, `412`, and the
`AB*` client errors. `412` in particular is a *spend* rejection, not a load
signal: "Blocked immediately. No spend is incurred. Clears after reset or manual
action."

**The trap:** `412` is "Budget exhausted" in the inference table but the limits
guide uses it for *budget, token, or request* caps alike — so a `412` is never a
rate-limit analogue, and retrying it is pointless. Conversely `429` is the only
limit-like code that self-clears.

**A second trap:** `446` is a *guardrail denial* and `246` is a *guardrail
success* — a 2xx that means "the request was rejected by policy". A caller that
maps non-2xx to failure will treat a blocked request as a success and pass the
guardrail verdict to the model.

## Codes

### General rule, in Portkey's own words

"Portkey uses conventional response codes to indicate the success or failure of an
API request. In general: Codes in the `2xx` range indicate success. Codes in the
`4xx` range indicate an error that failed given the information provided. Codes
in the `5xx` range indicate an error with Portkey's servers (these are rare)."

Evidence: `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md`
(fetched 2026-12-14).

### Inference API — Common Errors

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `2xx` | Success | Info | — | same |
| `246` | **Guardrail checks failed (request successful)** — a non-standard code | Warning (a *successful* request that a guardrail intervened on) | Read the guardrail verdict in the body; the request completed, so nothing blocks, but the verdict is actionable | `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md` (fetched 2026-12-14) |
| `408` | Request timed out | Error (TRANSIENT OVERLOAD) — "Portkey OR Provider" | Retry, or rely on fallback: "By default, fallback triggers on any **non-2xx** status code" | same; `https://docs.portkey.ai/docs/product/ai-gateway/fallbacks.md` (fetched 2026-12-14) |
| `412` | Budget exhausted — "Portkey OR Provider" | Error (PERMANENT REJECTION of this attempt; clears on reset or manual action, not on a wait) | "Blocked immediately. No spend is incurred. Clears after reset or manual action." Do not bench this; it is a spend cap | `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md`; `https://docs.portkey.ai/docs/guides/use-cases/enforcing-limits-and-budgets.md#what-happens-when-a-limit-is-hit` (fetched 2026-12-14) |
| `429` | Request rate limited — "Portkey OR Provider" | Error (**TRANSIENT OVERLOAD**) | "Blocked temporarily. Clears automatically as the time window rolls forward." Retry after the window, or make fallback trigger on it: `{"strategy":{"mode":"fallback","on_status_codes":[429]}}` | `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md`; `https://docs.portkey.ai/docs/guides/use-cases/enforcing-limits-and-budgets.md#what-happens-when-a-limit-is-hit` (fetched 2026-12-14) |
| `446` | **Guardrail checks failed (request denied)** — a non-standard code | Error (PERMANENT REJECTION by policy, not by a limit) | The request never reached the provider. Read the guardrail reason; retrying the same input fails identically | `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md` (fetched 2026-12-14) |
| `5xx` | "an error with Portkey's servers (these are rare)" | Error (TRANSIENT OVERLOAD) | Retry, or fall back: the documented retry config lists `on_status_codes: [429, 500, 502, 503, 504]` | `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md`; `https://docs.portkey.ai/docs/guides/use-cases/enterprise-ready-unified-api.md#intelligent-retry-logic` (fetched 2026-12-14) |

### Admin API — the `AB` error codes

"Below is a list of error codes returned by the Portkey Admin API. These help
with debugging failed requests and ensuring proper authentication, permissions,
and request formatting." Every one carries an HTTP status and a `Type` of either
Client Error or Server Error. Evidence:
`https://docs.portkey.ai/docs/api-reference/admin-api/error.md` (fetched
2026-12-14).

| Error Code | HTTP Status | Message (verbatim) | Type | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `AB01` | `400` | `Request Validation Error` | Client Error | "You're either missing required parameters, using incorrect data types (e.g., sending a number instead of a string), passing values that are not within the allowed set (enum violations)" | same |
| `AB02` | `404` | `Request Validation Error` | Client Error | Same class as AB01, surfacing as a 404 | same |
| `AB03` | `403` | `User not allowed to access the resource` | Client Error | "Your API key does **not have the right permissions** for this request." "Go to app.portkey.ai → **API Keys**, and check the permissioning for your key. Ensure it includes the required scopes for the endpoint you're calling." | same |
| `AB04` | `500` | `Internal Server Error` | Server Error | Retry; a server-side fault | same |
| `AB05` | `401` | `Unauthorized access` | Client Error | "This indicates that the user is not authorized to access the resource, often due to incorrect API key permissions." | same |
| `AB06` | `429` | `Rate limit exceeded` | Client Error | Back off and retry | same |
| `AB07` | `409` | `Resource already exists` | Client Error | Change the identifier, or fetch the existing resource | same |
| `AB08` | `404` | `Resource not found` | Client Error | Fix the id | same |
| `AB09` | `402` | `Subscription exhausted` | Client Error | "Usage is blocked due to insufficient credits" — add credits | same; the same text appears in the Error Library as `account_billing_error` |

### The limits guide's three outcomes

"All checks happen before a request reaches the provider. A blocked request costs
nothing." Evidence:
`https://docs.portkey.ai/docs/guides/use-cases/enforcing-limits-and-budgets.md#what-happens-when-a-limit-is-hit`
(fetched 2026-12-14).

| Situation | Response | Notes (verbatim) |
| - | - | - |
| Budget, token, or request cap reached | **`412`** | "Blocked immediately. No spend is incurred. Clears after reset or manual action." |
| Rate limit exceeded | **`429`** | "Blocked temporarily. Clears automatically as the time window rolls forward." |
| API key past its expiry date | **`401`** | "Blocked until the key is renewed or replaced." |

### Dated probe (2026-12-14, this workspace, unauthenticated)

Every Portkey route answers `401` with the same body. Probed:

| Route | Status and body |
| - | - |
| `POST https://api.portkey.ai/v1/chat/completions` | `401` — `{"status":"failure","message":"Portkey Error: Invalid API Key. Error Code: 03","error":{"message":"Portkey Error: Invalid API Key. Error Code: 03","code":"03"}}` |
| `GET https://api.portkey.ai/v1/models` | `401` — identical body |
| `GET https://api.portkey.ai/v1/` | `401` — identical body |

The body carries the message **twice** — once at the top level under
`"status": "failure"`, and once nested under `error` with a short `"code": "03"`.
This is a different envelope from the `{"success":false,"data":{"message":…,"errorCode":"AB03"}}`
shape published for the Admin API's permission error, so Portkey has at least
three body shapes in circulation.

Note also the auth rule from the AB03 page: the inference plane is called with
`x-portkey-api-key`, not `Authorization` — "curl -X POST https://api.portkey.ai/v1/providers
-H "x-portkey-api-key: YOUR_ADMIN_KEY"". Evidence:
`https://docs.portkey.ai/docs/help-center/you-do-not-have-enough-permissions.md`
(fetched 2026-12-14).

### Statuses that appear in the Error Library

Portkey's Error Library catalogues **561 upstream provider errors** across eight
providers — 417 distinct error codes and 126 distinct error types — each with a
verbatim message and a solution. These are provider errors Portkey documents and
explains, not Portkey's own statuses. The full catalogue is in `messages.md`; its
coverage by provider is:

| Provider in the Error Library | Entries |
| - | - |
| `openai` | 291 |
| `azure-openai` | 133 |
| `google` | 42 |
| `anthropic` | 30 |
| `mistral-ai` | 26 |
| `anyscale` | 19 |
| `together-ai` | 10 |
| `cohere` | 6 |
| `palm` | 3 |

Extracted 2026-12-14 from the Error Library's Framer search index at
`https://framerusercontent.com/sites/x2drnTmYgOkd3UDjGCuyk/searchIndex-iGri9FlDuMHT.json`
(the `/error-library` route itself is a Framer SPA and serves no static HTML
body). The library is linked from the inference error page as
`https://portkey.ai/error-library`.

Portkey's own rule for these: "Provider-specific error codes are passed through
by Portkey. For debugging these errors, refer to our Error Library." And from the
support page: "Errors exclusively originating from Portkey are **prefixed with
"Portkey Error".** While errors originating from your LLM providers (or
frameworks) are **returned as they are**, without any transformations." Evidence:
`https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md` and
`https://docs.portkey.ai/docs/support/common-errors-and-resolutions.md` (fetched
2026-12-14).

## Not established

- **A complete status-code catalogue for the inference plane.** The five "Common
  Errors" plus the three limit outcomes are the whole of what is published; there
  is no per-code reference for `/v1/chat/completions` equivalent to the Admin
  API's `AB` table. Checked:
  `https://docs.portkey.ai/docs/api-reference/inference-api/error-codes.md`,
  `https://docs.portkey.ai/docs/api-reference/admin-api/error.md`,
  `https://docs.portkey.ai/docs/guides/use-cases/enforcing-limits-and-budgets.md`,
  `https://docs.portkey.ai/docs/support/common-errors-and-resolutions.md`, and the
  322-line `https://portkey.ai/docs/_llms/latest.txt` index.
- **What HTTP status `246` and `446` carry, if any, beyond the number itself.**
  They are listed as "Status Code" values in Portkey's own table, which is
  unusual — `246` is a 2xx and `446` is a 4xx, but no page states whether a real
  HTTP line with those numbers is emitted or whether they are values inside a
  200/400 body. Checked: the inference error-codes page in full.
- **The full `AB` list.** Nine codes `AB01`–`AB09` are documented; whether the
  enumeration is complete is not stated. Checked: the Admin API error page.
- **Whether `AB09`'s `402` carries a `Retry-After` or a reset instant.** No
  header is documented for it. Checked: the Admin API error page and the limits
  guide.
- **Whether a `429` from Portkey carries a `Retry-After` header.** Only the
  self-clearing property is documented. Checked: the limits guide, the inference
  error-codes page and the tackling-rate-limiting guide.
- **The error-library entries' HTTP statuses.** Only 13 of 561 entries mention an
  HTTP status in their body text ("The HTTP 400 Bad Request error…"); the rest
  carry no status, so the catalogue in `messages.md` deliberately carries no
  status column. Checked: the Framer search index extraction (see above).
- **A verbatim `412`, `429`, `408`, `246` or `446` body from a live request.**
  Every probe above was unauthenticated and answered 401. Checked: the four pages
  listed first in this section.
- **Whether the guardrail codes `246`/`446` also appear on non-inference routes.**
  They are listed only in the inference error table. Checked: the same page.
- **Whether Portkey's own `429` and a provider's `429` are distinguishable in the
  body.** The table marks both "Portkey OR Provider"; no disambiguation field is
  documented. Checked: the inference error-codes page.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.