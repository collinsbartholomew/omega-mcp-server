# TOKENROUTER — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TokenRouter documents status codes on exactly one page — the Management API
reference — and it documents them as **status + message + cause** triples. It
documents none for the inference plane, where the only status a probe can produce
without a key is a `401` whose `code` field is the empty string.

That asymmetry is the routing fact. On the management plane, `401`, `403` and
`429` are fully specified with causes. On the inference plane, the documented
behaviour is a *concurrency* model rather than a rate-limit model — "Requests
exceeding your current concurrency limit may be queued, throttled, or rejected" —
with no status attached to the rejection. A caller cannot map an inference
rejection to a status from TokenRouter's documentation at all.

**TRANSIENT OVERLOAD — bench it:** `429` on the management plane ("too many
requests, please try again later … Per-endpoint window limit reached"), which
self-clears when the 60-second window rolls. On the inference plane, an over-limit
concurrency rejection is explicitly ambiguous between queued, throttled and
rejected, so the safe reading is "wait".

**PERMANENT REJECTION — refuse it:** every management `401` and `403`, and every
validation error. `403` in particular splits three ways — disabled key, expired
key, banned user — and each needs a different human action.

**The trap on this platform:** a management `401` can mean "the limiter ran
without a valid management_key_id in context (auth middleware bypassed)". That is
a `401` caused by an internal ordering fault, not by a caller credential, and
retrying it with a better key cannot fix it. It is the only `401` in this folder
set whose documented cause is on the server's side of the middleware.

## Codes

### Inference plane

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success | Info | — | `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/` (fetched 2026-12-14) |
| `401` | Unauthorized. Body: `{"error":{"code":"","message":"Unauthorized. (request id: <26-char id>)","type":"api_error"}}` | Error (PERMANENT REJECTION) | Send a valid API key. Note `code` is the **empty string** — the HTTP status is the only numeric signal, and `request id` is the correlation handle for support | probe 2026-12-14, `POST /v1/chat/completions` and `GET /v1/models` |
| `429` (not documented for this plane) | The documented inference limit is *concurrency*, not request rate: "each account has a maximum number of concurrent (simultaneous) requests based on its current real-time balance". "Requests exceeding your current concurrency limit may be queued, throttled, or rejected." No status is attached | Not established | Treat as a wait, since "queued" and "throttled" are both non-terminal outcomes | `https://www.tokenrouter.com/docs/rate-limits-concurrency/` (fetched 2026-12-14) |
| `402` (not documented) | "accounts with lower real-time balances may be subject to reduced concurrency and reduced request rates" is the balance-mechanism statement; no status is published for an exhausted balance | Not established | Top up: "Maintain sufficient balance to avoid service interruptions" | `https://www.tokenrouter.com/docs/conditions-of-use/` §3.7 and §5.4 (fetched 2026-12-14) |

### Management plane

The full table, verbatim from
`https://www.tokenrouter.com/docs/management-api-documentation/` (fetched
2026-12-14). All three statuses appear twice on that page — once under
"Authentication" and once under "Rate Limiting".

| Status | Message (verbatim) | Cause | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|---|
| `401` | `No Authorization request header provided` | "Missing Authorization header." | Error (PERMANENT REJECTION) | Send `Authorization: Bearer <YOUR_MANAGEMENT_KEY>` | same |
| `401` | `management key is invalid` | "Key not found (or soft-deleted)." | Error (PERMANENT REJECTION) | Check the key; also the documented cause when "Limiter ran without a valid management_key_id in context (auth middleware bypassed)" | same |
| `403` | `management key has been disabled` | "Key status is not enabled." | Error (PERMANENT REJECTION) | Re-enable the key | same |
| `403` | `management key has expired` | "Key past its ExpiresTime." | Error (PERMANENT REJECTION) | Create a new key — and note the platform-wide 30-day maximum: "TokenRouter API Keys are not permanent and have a maximum validity period of 30 days" | same; `https://www.tokenrouter.com/docs/conditions-of-use/` §4.2 (fetched 2026-12-14) |
| `403` | `User has been banned` | "Owning user is not enabled." | Error (PERMANENT REJECTION) | Contact support | same |
| `429` | `too many requests, please try again later` | "Per-endpoint window limit reached." | Error (**TRANSIENT OVERLOAD**) | Wait for the 60-second window. "each endpoint is counted independently — exhausting one endpoint does not block the others for the same key" | same |

### Management validation errors — message published, status not

These are documented as `message` + `cause` only. **No HTTP status is published
for any of them**, so none is guessed at here:

| Message (verbatim) | Cause | Endpoint |
| - | - | - |
| `you are not currently an enterprise super administrator` | "Current account has no org_id." | `GET /api/management/org/api-keys` |
| `key is required` | "Empty key." | `PUT /api/management/api-keys/enable`, `…/disable`, `…/quota` |
| `api key not found` | "Key does not exist or does not belong to the current account." | `PUT /api/management/api-keys/enable` |
| `remain_quota is required when not unlimited` | "unlimited_quota is not true and remain_quota was omitted." | `PUT /api/management/api-keys/quota` |
| `remain_quota must be >= 0` | "Negative remain_quota." | `PUT /api/management/api-keys/quota` |
| `member's email information is missing` | "Empty email path parameter." | `GET /api/management/member/wallet` |
| `start_timestamp must not be later than end_timestamp` | "start > end." | `GET /api/management/export/hour/usages`, `GET /api/management/hour/usages` |
| `time range must not exceed 1 hour` | "Range wider than 1 hour." | both usage endpoints |
| `The current requested page size is limited to 3000 items.` | "page_size greater than 3000." | `GET /api/management/hour/usages` |

Evidence: `https://www.tokenrouter.com/docs/management-api-documentation/`
(fetched 2026-12-14).

### One documented case where a validation error is a `200`

"Errors (returned as JSON with HTTP 200 before the CSV stream begins)" — for
`GET /api/management/export/hour/usages`, the two range errors above are returned
with **HTTP 200** and a JSON body, before the CSV stream starts. A caller that
maps non-2xx to failure will write a corrupt CSV file. Evidence: same page.

## Dated probes (2026-12-14, this workspace, unauthenticated)

| Probe | Result |
| - | - |
| `POST https://api.tokenrouter.com/v1/chat/completions` with no `Authorization` | `401` — `{"error":{"code":"","message":"Unauthorized. (request id: 20261214094820928778442AfwJKZRD)","type":"api_error"}}` |
| `POST https://api.tokenrouter.com/v1/chat/completions` with `Bearer sk-bogus` | `401` — `{"error":{"code":"","message":"Unauthorized. (request id: 2026121409482315623281811Nbdhdt)","type":"api_error"}}` |
| `GET https://api.tokenrouter.com/v1/models` | `401` — same envelope, 111 bytes |
| `GET https://api.tokenrouter.com/api/management/api-keys` with no `Authorization` | `401` — `{"message":"No Authorization request header provided","success":false}` |
| `GET …/api/management/api-keys` with `Bearer sk-bogus` | `401` — `{"message":"management key is invalid","success":false}` |
| `GET …/api/management/self/wallet`, no auth and bogus key | identical 401 pair |
| `GET …/api/management/hour/usages`, no auth and bogus key | identical 401 pair |
| `GET https://www.tokenrouter.com/sitemaps/models.xml` | `200`, 188 model URLs, two of them free-marked |
| `GET https://www.tokenrouter.com/docs/rate-limits-concurrency/` | `200`, server-rendered HTML with the full policy text |
| `https://cms.tokenrouter.com/api/docs?populate=*` | `403` — the docs CMS rejects unauthenticated API access |

The two 401 envelopes differ in shape: the inference plane returns
`{"error":{code,message,type}}` with `code` empty, while the management plane
returns `{"message":…,"success":false}` with **no `error` wrapper and no status
field**. A single parser will not handle both. Probes captured 2026-12-14 with
`curl` from this workspace; no API key was used.

## Not established

- **Any status code on the inference plane beyond `401`.** No TokenRouter page
  documents a `429`, `500`, `502`, `503`, `408` or any other code for
  `/v1/chat/completions`, `/v1/responses` or `/v1/models`. Checked:
  `https://www.tokenrouter.com/docs/tokenrouter-feature-guide/`,
  `https://www.tokenrouter.com/docs/rate-limits-concurrency/`,
  `https://www.tokenrouter.com/docs/faq/`,
  `https://www.tokenrouter.com/docs/management-api-documentation/`,
  `https://www.tokenrouter.com/docs/conditions-of-use/`, and the 15-entry docs
  sitemap at `https://www.tokenrouter.com/sitemaps/docs.xml`.
- **What status a concurrency rejection carries.** "Requests exceeding your current
  concurrency limit may be queued, throttled, or rejected" names no code for any
  of the three outcomes. Checked: the rate-limits-concurrency page in full.
- **What status an insufficient balance carries on the inference plane.** The
  Terms say usage may be limited for "insufficient balance" and that "accounts
  with lower real-time balances may be subject to reduced concurrency and reduced
  request rates"; no status is published. Checked: `conditions-of-use` §3.7, §5.4,
  and the FAQ.
- **Any rate-limit response header — `Retry-After`, `X-RateLimit-*`, or
  equivalent.** None is named for any plane. Checked: the management API reference
  (which names its limiters and their thresholds but no response header) and the
  rate-limits-concurrency page.
- **The inference plane's rate-limit numbers.** The FAQ says custom "RPM and TPM
  limits" exist for enterprise customers, and the Terms reference "requests per
  minute (RPM)", but no default numbers are published for the inference plane.
  Checked: the FAQ item 9 and `conditions-of-use` §3.7.
- **Whether a `429` on the management plane carries a `Retry-After`.** Only the
  message is documented. Checked: the management API reference's Rate Limiting
  section.
- **A live capture of any limited-path message.** Every 2026-12-14 probe was
  unauthenticated. Checked: the probes recorded above.
- **Any idempotency header or request-deduplication mechanism.** None is
  documented. Checked: the management API reference, the feature guide, the FAQ and
  the Terms.
- **Whether the `429` limiter's in-process fallback differs observably from the
  Redis sliding window.** "When a Redis backend is enabled the limiter uses a
  sliding window; otherwise it falls back to an in-process limiter. Both share the
  same per-endpoint thresholds below." Which backend is live, and whether the
  caller can tell, is not stated. Checked: the management API reference.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.