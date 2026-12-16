# HELICONEGATEWAY — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Helicone's messages are thin. The docs publish two JSON error examples, a table of
example *situations* ("Invalid OpenAI API key", "Wallet suspended, model blocked",
"Missing required field", "No Helicone credits, no BYOK", "Provider API timeout",
"Provider maintenance"), and a priority ordering. The only verbatim strings
available are the two probe-captured plain-text 401s and the two JSON examples.

One asymmetry matters for a relay: **Helicone's own authentication rejection is
plain text, not JSON.** The 2026-12-14 probes returned `content-type:
text/plain;charset=UTF-8` with a bare English sentence, while the two documented
gateway-level error bodies are JSON. A bridge that JSON-decodes every non-2xx
body will fail on this provider's most common failure.

## Verbatim messages by status

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `Invalid Helicone API key` | A credential was sent and refused. Content-type `text/plain;charset=UTF-8`, `content-length: 25` | Check the key. Compare with the no-auth variant below — the presence or absence of ` (hshed)` is the only difference | probe 2026-12-14, `POST /v1/chat/completions` with `Authorization: Bearer sk-bogus-0000` |
| `401` | `Invalid Helicone API key (hshed)` | No credential was sent at all. `content-length: 32` — exactly 7 bytes longer, all of them ` (hshed)` | Send `Authorization: Bearer $HELICONE_API_KEY` | probe 2026-12-14, `POST /v1/chat/completions` with no `Authorization` header |
| `401` | `{"error":{"message":"Authentication failed","type":"invalid_api_key","code":401}}` | A **BYOK provider key** failed — the example in the docs is "PTB Fails, BYOK Fails" | "Check your provider API key in settings" | `https://docs.helicone.ai/gateway/concepts/error-handling.md` (Scenario 3, fetched 2026-12-14) |
| `401` | `Invalid OpenAI API key` (the docs' example column, not a quoted body) | A provider-side auth failure surfacing through the gateway | Check the provider key in `/settings/providers` | `https://docs.helicone.ai/gateway/concepts/error-handling.md#common-error-scenarios` (fetched 2026-12-14) |
| `400` | `Missing required field` (the docs' example column, not a quoted body) | A malformed request body | "Fix your request body or parameters" | same |
| `403` | `Wallet suspended`, `model blocked` (the docs' example column, not quoted bodies) | "Access forbidden" — a suspended wallet or a blocked model | "Contact support@helicone.ai" | same |
| `429` | `{"error":{"message":"Insufficient credits","type":"request_failed","code":429}}` | Helicone's own definition of this status: "**Insufficient credits**", reached when there are "No Helicone credits, no BYOK" | "Add credits OR configure provider keys" — add credits at `/credits`, or configure keys at `/settings/providers`. **This is not a wait-and-retry case**, despite the status | `https://docs.helicone.ai/gateway/concepts/error-handling.md` (Scenario 4, fetched 2026-12-14) |
| `500` | `Provider API timeout` (the docs' example column, not a quoted body) | "Upstream provider error" | "Check provider status or retry" | `https://docs.helicone.ai/gateway/concepts/error-handling.md#common-error-scenarios` (fetched 2026-12-14) |
| `503` | `Provider maintenance` (the docs' example column, not a quoted body) | "Provider temporarily down, retry later" | Retry later | same |

## Which error reaches the caller — the documented priority

"When both billing methods fail, the gateway returns the **most actionable
error**", in this order:

1. **403 Forbidden** → "Critical access issue, contact support"
2. **401 Unauthorized** → "Fix your provider API key"
3. **400 Bad Request** → "Fix your request format"
4. **500 Server Error** → "Provider issue or configuration problem"
5. **429 Rate Limit** → "Only shown if all attempts hit rate limits"

"**Why this order?** If you configured BYOK, errors from your provider keys (401,
500) are more actionable than PTB's "insufficient credits" (429). You chose BYOK
for a reason!" So the same physical failure can surface as a 401 or a 429
depending only on whether BYOK is configured. Evidence:
`https://docs.helicone.ai/gateway/concepts/error-handling.md#priority-order`
(fetched 2026-12-14).

The four documented fallback scenarios and the error each returns:

| Scenario | Result | Error returned |
| - | - | - |
| "PTB Succeeds" — "You have Helicone credits" | "Request completes using Pass-Through Billing" | "None - successful response" |
| "PTB Fails, BYOK Succeeds" — "No Helicone credits, but valid provider API key configured" | "Request completes using your provider key" | "None - successful response (PTB's 429 is hidden since BYOK succeeded)" |
| "PTB Fails, BYOK Fails" | "Request fails" | "BYOK's error (401, 500, etc.) - NOT PTB's 429" |
| "No BYOK Configured, PTB Fails" | "Request fails" | "429 Insufficient credits" — "No alternative billing method available" |

Evidence: `https://docs.helicone.ai/gateway/concepts/error-handling.md#fallback-scenarios`
(fetched 2026-12-14).

## Error source attribution

"When you see an error, you can determine which billing method it came from":

- **PTB Errors**: "429: "Insufficient credits" → Add credits at `/credits`";
  "403: "Wallet suspended" → Contact support"
- **BYOK Errors**: "401: "Invalid API key" → Check provider keys in
  `/settings/providers`"; "500: "Provider error" → Check provider status";
  "503: "Service unavailable" → Provider having issues"

Evidence: `https://docs.helicone.ai/gateway/concepts/error-handling.md#understanding-error-sources`
(fetched 2026-12-14). This is the practical recognition rule: a `429` is a
credits problem, a `401` is a provider-key problem, a `403` is a wallet problem.

## Rate-limit response headers

These are Helicone's own, for a caller-configured policy (not for a platform or
provider 429):

```bash
Helicone-RateLimit-Limit: "number"      // the request/cost quota allowed in the time window
Helicone-RateLimit-Policy: "[quota];w=[time_window];u=[unit];s=[segment]"  // the active rate limit policy
Helicone-RateLimit-Remaining: "number"  // the remaining quota in the time window
```

"If your rate limit policy is **active**, the following headers will be
returned." "If a request is rate-limited, a `429` rate limit error will be
returned." Evidence:
`https://docs.helicone.ai/features/advanced-usage/custom-rate-limits.md#extracting-rate-limit-response-headers`
(fetched 2026-12-14). Note the scope boundary: these three headers describe the
caller's own policy; they are not documented as appearing on a provider 429.

## Probe-captured bodies (2026-12-14, this workspace, no API key)

| Probe | Status, content-type and body |
| - | - |
| `POST /v1/chat/completions`, no `Authorization` | `401`, `text/plain;charset=UTF-8`, `content-length: 32` — `Invalid Helicone API key (hshed)` |
| `POST /v1/chat/completions`, `Bearer sk-bogus-0000` | `401`, `text/plain;charset=UTF-8`, `content-length: 25` — `Invalid Helicone API key` |

Response headers on the no-auth 401, in full: `date`, `content-type:
text/plain;charset=UTF-8`, `content-length: 32`, `server: cloudflare`, `cf-ray`.
No `retry-after`, no `www-authenticate`, no rate-limit header of any kind.

## Not established

- **A verbatim capture of any limited-path message.** Every 429, 403, 500 and
  503 string above is the documentation's example column, not a capture — each
  needs a key with an exhausted credit balance, a suspended wallet or a failing
  provider. Checked: `https://docs.helicone.ai/gateway/concepts/error-handling.md`.
- **The verbatim text of the "model blocked" and "Wallet suspended" 403s.** The
  docs list them as examples of the situation, not as quoted bodies. Checked:
  the same page.
- **Whether the plain-text 401s are the only plain-text errors, or whether 429
  and 403 are also text.** The two probe captures are both 401s; the JSON
  examples are for a BYOK 401 and a PTB 429. Which envelope a given failure uses
  is not stated. Checked: the error-handling page and the probes above.
- **Any in-stream error message or SSE failure envelope.** No Helicone page
  describes one. Checked: `https://docs.helicone.ai/gateway/concepts/error-handling.md`,
  `https://docs.helicone.ai/gateway/provider-routing.md`,
  `https://docs.helicone.ai/features/advanced-usage/retries.md`.
- **The exact wording of the `Helicone-RateLimit-Policy` rejection.** The docs say
  only "a 429 rate limit error will be returned". Checked:
  `https://docs.helicone.ai/features/advanced-usage/custom-rate-limits.md`.
- **Whether a provider's own error body passes through unmasked.** The docs say
  BYOK errors are surfaced in preference to PTB errors, and show a normalized
  Helicone envelope for one of them, but say nothing about whether the provider's
  original message is retained. Checked: the error-handling page.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.