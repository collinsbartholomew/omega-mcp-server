# TOKENROUTER — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

TokenRouter's messages are unusually well documented — but only on the management
plane, where the reference gives `message` + `cause` for every failure. The
inference plane has exactly one published message, and it arrives in an envelope
unlike the management one.

Two shapes are in circulation and they are not compatible:

- **Inference:** `{"error":{"code":"","message":"Unauthorized. (request id: …)","type":"api_error"}}`
  — `code` is the empty string, so the HTTP status is the only numeric signal.
- **Management:** `{"message":"No Authorization request header provided","success":false}`
  — no `error` wrapper, no `type`, and a `success` boolean instead.

A relay that decodes `error.message` on every non-2xx will fail on this provider's
most common failure mode on the management plane.

## Inference plane

| Status | Message (verbatim) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `Unauthorized. (request id: 20261214094820928778442AfwJKZRD)` | No credential, or a refused one — the two are **indistinguishable in the body**; both the no-header and the bogus-bearer probes returned the same text with a different request id | Send a valid API key; quote the request id to support | probe 2026-12-14, `POST /v1/chat/completions` |
| `401` | `Unauthorized. (request id: 2026121409482315623281811Nbdhdt)` | Same message with a bogus bearer token | Same | probe 2026-12-14 |
| `401` | `Unauthorized. (request id: …)` — full envelope `{"error":{"code":"","message":"…","type":"api_error"}}` | The catalog route is also gated: `GET /v1/models` returns the identical envelope unauthenticated | Send the key on every route, including reads | probe 2026-12-14, `GET /v1/models` |

The `request id` is a 26-character timestamp-prefixed string
(`20261214094820928778442AfwJKZRD`) — it begins with the UTC instant
`20261214094820`, which makes it self-dating and useful for correlating against
the Usage Logs page.

## Management plane — every documented message

All quoted from `https://www.tokenrouter.com/docs/management-api-documentation/`
(fetched 2026-12-14).

### Authentication (shared by every endpoint)

| Status | Message (verbatim) | Cause (verbatim) | What the caller must do |
| - | - | - | - |
| `401` | `No Authorization request header provided` | "Missing Authorization header." | "Authorization: Bearer \<YOUR_MANAGEMENT_KEY\>" |
| `401` | `management key is invalid` | "Key not found (or soft-deleted)." | Re-issue the key |
| `403` | `management key has been disabled` | "Key status is not enabled." | Re-enable it |
| `403` | `management key has expired` | "Key past its ExpiresTime." | Create a new key |
| `403` | `User has been banned` | "Owning user is not enabled." | Contact support |

### Rate limiting

| Status | Message (verbatim) | Cause (verbatim) | What the caller must do |
| - | - | - | - |
| `429` | `too many requests, please try again later` | "Per-endpoint window limit reached." | Wait out the 60-second window; switch to a different endpoint if you need throughput now |
| `401` | `management key is invalid` | "Limiter ran without a valid management_key_id in context (auth middleware bypassed)." | Not a caller fix — the middleware did not populate the key id. Report it with the request |

That second row is the one to recognise: a `401` with a perfectly valid key is a
server-side ordering fault, and no retry with a different credential will clear it.

### Per-endpoint validation messages

| Endpoint | Message (verbatim) | Cause (verbatim) |
| - | - | - |
| `GET /api/management/org/api-keys` | `you are not currently an enterprise super administrator` | "Current account has no org_id." |
| `PUT /api/management/api-keys/enable` | `key is required` | "Empty key." |
| `PUT /api/management/api-keys/enable` | `api key not found` | "Key does not exist or does not belong to the current account." |
| `PUT /api/management/api-keys/disable` | `key is required` | "Empty key." |
| `PUT /api/management/api-keys/quota` | `key is required` | "Empty key." |
| `PUT /api/management/api-keys/quota` | `remain_quota is required when not unlimited` | "unlimited_quota is not true and remain_quota was omitted." |
| `PUT /api/management/api-keys/quota` | `remain_quota must be >= 0` | "Negative remain_quota." |
| `PUT /api/management/api-keys/quota` | `api key not found` | "Key not found or not owned by the current account." |
| `GET /api/management/member/wallet` | `member's email information is missing` | "Empty email path parameter." |
| `GET /api/management/export/hour/usages` | `start_timestamp must not be later than end_timestamp` | "start > end." |
| `GET /api/management/export/hour/usages` | `time range must not exceed 1 hour` | "Range wider than 1 hour." |
| `GET /api/management/hour/usages` | `start_timestamp must not be later than end_timestamp` | "start > end." |
| `GET /api/management/hour/usages` | `time range must not exceed 1 hour` | "Range wider than 1 hour." |
| `GET /api/management/hour/usages` | `The current requested page size is limited to 3000 items.` | "page_size greater than 3000." |

**The 200-with-error-body case:** for `GET /api/management/export/hour/usages`,
the docs label the first two rows "Errors (returned as JSON with HTTP 200 before
the CSV stream begins)". A caller that writes the response body to a file on a 2xx
will produce a JSON file named `.csv`.

## Probe-captured bodies (2026-12-14, this workspace, no key)

| Probe | Status and body |
| - | - |
| `POST /v1/chat/completions`, no `Authorization` | `401` — `{"error":{"code":"","message":"Unauthorized. (request id: 20261214094820928778442AfwJKZRD)","type":"api_error"}}` |
| `POST /v1/chat/completions`, `Bearer sk-bogus` | `401` — `{"error":{"code":"","message":"Unauthorized. (request id: 2026121409482315623281811Nbdhdt)","type":"api_error"}}` |
| `GET /v1/models` | `401` — identical envelope |
| `GET /api/management/api-keys`, no `Authorization` | `401` — `{"message":"No Authorization request header provided","success":false}` |
| `GET /api/management/api-keys`, `Bearer sk-bogus` | `401` — `{"message":"management key is invalid","success":false}` |
| `GET /api/management/self/wallet`, no auth / bogus key | identical 401 pair |
| `GET /api/management/hour/usages`, no auth / bogus key | identical 401 pair |

## Not established

- **Any inference-plane message beyond the one `401`.** No page publishes an
  error body for `/v1/chat/completions`, `/v1/responses` or `/v1/models`. Checked:
  the feature guide, the rate-limits-concurrency page, the FAQ, the management API
  reference, the Conditions of Use, and the 15-entry docs sitemap.
- **The status the concurrency rejection carries, or its message.** "Requests
  exceeding your current concurrency limit may be queued, throttled, or rejected"
  is the whole statement. Checked:
  `https://www.tokenrouter.com/docs/rate-limits-concurrency/`.
- **The status or message of an insufficient-balance rejection on the inference
  plane.** Checked: the Conditions of Use §3.7/§5.4 and the FAQ — neither names
  one.
- **Any rate-limit response header.** Checked: the management API reference's Rate
  Limiting section and the rate-limits-concurrency page.
- **Whether the 429 body carries a `Retry-After`.** Only the message is quoted.
  Checked: the management API reference.
- **Any in-stream error message or SSE failure envelope.** No page describes
  streaming error behaviour for either plane. Checked: the six documents above.
- **A live capture of any limited-path message.** Every 2026-12-14 probe was
  unauthenticated. Checked: the probes above.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.