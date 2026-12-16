# SARVAM — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Sarvam publishes exactly one verbatim error body — the out-of-credits case — and a
whole vocabulary of `error.code` strings. Its own SDK example prints the advice
that a reader most needs: "Check SARVAM_API_KEY, auth uses 403, not 401".

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Most REST errors, envelope | `{"error": {"message": "Human-readable description", "code": "invalid_request_error"}}` | The documented error envelope: a nested `error` with `message` and `code`. | Branch on `error.code`, then read `message`. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (fetched 2026-12-14) |
| `402` | `{"error": {"message": "No credits available.", "code": "insufficient_quota_error"}}` | The organisation's credit balance is empty, "shared by every workspace, API key and product". | "Add credits on **Settings → Billing**… Retry the failed request once credits land. No key rotation or redeploy is needed." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Out of credits) |
| `429` carrying a seat budget | `error.code: "seat_budget_exhausted_error"`, and "The response also carries a `spend_limits` snapshot" | A seat used its spend budget for the period. | "Top up or raise the budget; read `error.spend_limits`. Waiting does not help." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Rate limits and capacity) |
| `403` | `error.code: "invalid_api_key_error"` — and the docs' own one-line summary: "`403` on every call — Wrong or missing `api-subscription-key`" | An auth failure reported as forbidden. | "Set `SARVAM_API_KEY`; handle **403** not 401." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Common pitfalls) |
| SDK-example wording | `Check SARVAM_API_KEY, auth uses 403, not 401` — the string the official Python SDK example prints on a 403 | The platform's canonical instruction for this trap. | Match the branch on `e.status_code == 403`, not 401. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (SDK handling, Python) |
| SDK-example wording | `Credits exhausted, add credits on Settings -> Billing` (Python) / the JS comment `// 402 = out of credits, 429 = rate limit / capacity / seat budget` | The SDK examples encode the same four-way split. | Read `e.body["error"]["code"]` on a 429 before choosing a response. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (SDK handling, Python and JavaScript) |
| `403` | `TIER_LIMIT_REACHED` — "when you reach your saved-voice limit (50 on Starter)" | A saved-voice slot limit. | "delete a saved voice to free a slot". | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `400` on Chat | "Missing `model`" — "Pass `model="sarvam-105b"` or `model="sarvam-105b-conversations"`." | A chat request without a model. | Add `model`. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Common pitfalls) |
| `400` on Chat V2 (`glm5.3`) | Omitted payload; the cause is `logprobs: true` or "**`top_logprobs` present** (including `0`)" | A model-specific parameter rejection. | "Omit **`top_logprobs` entirely**; use `logprobs: false` or omit `logprobs`." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `503` on Chat V2 (`glm5.3`) | More than four `stop` sequences | A per-model limit reported as overload — and "SDKs may **auto-retry** `503` for this case". | "Send at most four stops." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `400` on Document AI digitisation | No error at all — "Document AI returns no error: it ignores the field and processes the document with the default language (Indic)" | A silently ignored `language_code` field (the correct name is `language`). | Use `language`, "flat in Document AI, nested as `job_parameters.language` in the legacy API". | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `400` on parse | Sent `"markdown"` as `output_format` | A wrong enum value. | "Use `"md"` or `"html"` only (parse rejects `"json"`)". | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| `409` on doc translation export | "Translation not yet `Completed` for that language" | A state precondition on export. | "Check each language's `state` in `translations[]` from `live-status`." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| TTS responses | A base64 string where raw bytes were expected | The API returns base64 by design. | "`base64.b64decode(response.audios[0].audio)`" (TTS REST) and "`base64.b64decode(response.audio)`" (Instant Voice Cloning). | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| WebSocket error event | `error` event with (`code`, `message`, `is_fatal`, `status_code`) — realtime `/speech-to-text-realtime/ws` | A structured WebSocket error with an explicit fatality flag. | For fatal errors the socket closes; a `chunk_too_large` is **not** fatal, so "the session stays open, so send smaller audio chunks." | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Speech-to-Text WebSocket errors) |
| WebSocket, legacy | `{"type": "error", "data": {"message": "..."}}` followed by a `1000` close; a missing/invalid key is rejected with `403` during the handshake; invalid connection parameters close with `4000` | A second, older error shape. | Handle both shapes; the legacy socket uses `1000` for after-open errors. | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` |
| Support escalation | "Note **timestamp**, **endpoint**, and **`error.code`** from the response body… Check [API Status](https://status.sarvam.ai/) for incidents." | The platform's diagnostic minimum. | Include `error.request_id` in support tickets "when present". | `https://docs.sarvam.ai/api/getting-started/errors-troubleshooting.md` (Support workflow; Common pitfalls) |

## Not established

- **Any verbatim message other than `No credits available.`** The docs name codes and causes, not strings. Checked: the whole `errors-troubleshooting.md` page.
- **The `message` wording for the four `429` codes**, for `500`/`502`/`503`, and for the Document AI page-limit codes.
- **The `spend_limits` snapshot's fields.** Named only as "a `spend_limits` snapshot".