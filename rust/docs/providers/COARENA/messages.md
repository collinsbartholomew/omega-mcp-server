# COARENA — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Two envelopes, as documented pre-maintenance: OpenAI routes answer
`{"error": {"message", "type", "param", "code"}}` and `/api/v1/messages`
answers Anthropic's shape "with the same code inside `error`". Newer site routes
use `{"error": …, "code": …, "message": …, …extras}` and the docs say to
"branch on `code`". **Live today (2026-12-14) every route answers the
maintenance body instead** — no code field, one message, two headers.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `503` | `{"error":"maintenance_mode","message":"CoArena is in maintenance mode. Please try again later."}` — with headers `Retry-After: 300` and `X-CoArena-Maintenance: active`, `Server: CloudFront` | The whole domain is in maintenance. Observed on every probed route including `/` and `/docs`. | Honor the 300-second hint before re-probing; keep the family out of routing while `X-CoArena-Maintenance: active` persists. No code field — match on the `error` string or the header. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/coarena.txt` |
| `429` | `{"error":{"type":"insufficient_quota","code":"insufficient_quota","message":"Today's free usage is used up. It resets at 00:00 UTC, …","limit_increase":{"ask":{"method":"POST","url":"https://coarena.ai/api/v1/limits/requests","body":{"usd_per_day":5}}}}}` | The daily free-usage allowance is spent. The message quotes the reset instant and embeds the remedy: how and where to ask for a higher daily limit. Response headers: `Retry-After` plus `x-should-retry: false`. | Wait for 00:00 UTC, or POST the embedded `usd_per_day` ask. `x-should-retry: false` means do not retry today. On `/v1/messages` the same code arrives as Anthropic-shaped with type `rate_limit_error`. | `https://web.archive.org/web/20261209195737/https://coarena.ai/docs` (captured 2026-12-09; "The daily-limit 429", verbatim) |
| `429` | `rate_limit_exceeded` / `concurrency_limit_exceeded` with `retry-after`; "When a key's limit is hit, `limit` names which." | Over a per-minute limit (30 per key/account/model) or the 2-call concurrency limit. | Wait `retry-after` seconds; each minute limit counts the last 60 seconds exactly. | `https://web.archive.org/web/20261121125147/https://coarena.ai/developers` (captured 2026-11-21; What you hit a limit) |
| `401` | `error` is "sign in to participate", `code` `sign_in_required` | A signed-out write on a browser route. | These are site routes, not Model API routes; authenticate in a browser. | Same archived developers page (Errors preamble) |
| `400` | `error` is "invalid JSON body", `code` `invalid_json` | The body is not JSON. | Fix the body. | Same archived developers page (Errors) |
| `403` | `code` `model_api_terms_required` (message not published verbatim) | Model API terms not accepted for the account. | Accept the terms on the account page in a signed-in browser — "No key can accept them." | Same archived developers page (Terms; Error codes) |
| `409` | `code` `consent_version_stale`, with `held` and `required` naming the versions | The terms changed since acceptance. | Re-accept in a signed-in browser, then retry. | Same archived developers page (Terms changes) |
| `502` / `503` / `504` | `upstream_error` / `upstream_capacity`, `model_unavailable`, `server_draining`, `quota_unavailable`, `server_busy` / `upstream_timeout` (message texts not published) | Upstream or platform capacity/timeout conditions. | Retry with backoff; pick another model if one model is persistently unavailable. | Same archived developers page (Error codes table, Model API section) |
| `408` | `request_timeout` | The call exceeded the longest-call rule (10 minutes; also ends early if the model sends nothing for 10 minutes). | Retry; name a `max_tokens` to bound the billed output of an early-ended call. | Same archived developers page (Limits) |
| `404` | `model_not_found` / `previous_response_not_found` / `request_not_found` / `not_found` | Unknown model, previous-response id, or request id. | Use ids from `GET /api/v1/models` or from the response's own id fields/`x-coarena-request-id`. | Same archived developers page (Error codes table, Model API section) |
| Substitution notice (200, not an error) | Headers `x-coarena-substituted-from`, `x-coarena-substituted-to`, `x-coarena-substitution-reason` (`cost_routing` or `provider_restricted`), plus `x-coarena-model` and the body's `model` | A free-tier call answered by a lower-cost model, or the requested model's provider is switched off for the account. "It always names the model that wrote it." | Read `model`/headers on every answer; a bench that logs only the requested model records the wrong model. | Same archived developers page (Routing) |
| Dropped-params notice (200, not an error) | `x-coarena-dropped-params` | "A routed call sends no thinking or reasoning state another model made; `x-coarena-dropped-params` names what was left out." | Expect missing reasoning state across a substitution; do not assume continuity. | Same archived developers page (Your conversation) |
| Streaming padding (200) | A non-streamed reply past 20 seconds "gets its 200 then, padded with a newline every 10 seconds until it is done; an error after that point arrives in the body." | Keep-alive padding on a slow non-streamed reply; the body may end in an error. | Send `stream: true` for long answers; on a 200, still check the body for an error before accepting. | Same archived developers page (Long answers) |
| Feedback rating forms | `"rating": "up"` / `"down"`, also `good`/`bad`, `1`/`-1`, `true`/`false`; `null` takes the rating away. Note ≤ 2,000 characters; tags from the fixed set (`correct`, `helpful`, `fast`, `wrong`, `unhelpful`, `refused`, `too_slow`, `bad_format`, `unsafe`, `concise`, `thorough`, `creative`, `good_code`, `followed_instructions`, `made_up`, `incomplete`, `too_long`, `off_topic`, `bad_code`, `ignored_instructions`). "The same body twice changes nothing." | `POST /api/v1/feedback` accepts several spellings of the same rating and is idempotent by body. | Send any documented spelling; duplicates are no-ops. | Same archived developers page (Rate a reply) · `https://web.archive.org/web/20261209195737/https://coarena.ai/docs` (captured 2026-12-09; Feedback) |

## Not established

- **Verbatim message text for most codes.** The archived developers page publishes code, status and type per row but message text only for the quoted rows above (`sign_in_required`, `invalid_json`, and the daily-limit 429 example). Checked: the archived Error codes table (46 codes) and the Errors preamble in full.
- **The maintenance message's provenance** — whether `maintenance_mode` is a CloudFront-level rule (all probes carry `Server: CloudFront`) or an application banner; the body shape matches neither the OpenAI nor the Anthropic documented envelope. Checked: 9 live probes 2026-12-14.
- **Whether the maintenance response ever differs by route or method.** Nine routes/methods probed, all identical. Checked: `/tmp/mcp-docs/probes/coarena.txt`.
- **Any message for `x-should-retry`** beyond the daily-limit 429, or its exact value set. Checked: archived developers page (Limits).