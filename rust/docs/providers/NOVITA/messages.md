# NOVITA — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Novita publishes error *names* per surface (LLM, image/video/audio, GPU,
billing) with status codes and short descriptions — quoted verbatim below
(fetched 2026-12-14) — and one named message string for the 429 case. No JSON
samples are printed, and none are invented here.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `403` (LLM) | `INVALID_API_KEY` — description in the LLM table: "API Key not provided" | The documented LLM-surface status for a missing/invalid key is 403, not 401 — the folder's key routing fact. | Send a valid `Authorization: Bearer <API Key>` with an existing `sk_` key. | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14; LLM table) |
| `401` (LLM) | `FAILED_TO_AUTH` — "Authentication failed" | Authentication failure on the LLM surface. | Fix the credential. | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14; LLM table) |
| `403` (LLM, model scope) | `model_access_denied` — "The API key is valid, but it is not allowed to call the requested model. The key's model access is restricted, and the requested model is outside its range." | Key valid, model outside the key's access range. | Call a model within the key's range or ask the team admin to adjust the key's model access. | `https://docs.novita.ai/guides/error` (fetched 2026-12-14; "Error Code 403") |
| `403` (LLM, balance/access) | `NOT_ENOUGH_BALANCE` — "Insufficient balance"; `ACCESS_DENY` — "Access denied" | Balance or access fault on the LLM surface. | Fund the balance; fix access. | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14; LLM table) |
| `404` (LLM) | `MODEL_NOT_FOUND` — "Model not found" | Unknown model ID. | Use a valid catalog model. | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14; LLM table) |
| `400` (LLM) | `INVALID_REQUEST_BODY` — "Request body format error, see message for details" | Malformed request body. | Follow the `message` field's details; fix formats/field names/ranges. | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14) · `https://docs.novita.ai/guides/error` (fetched 2026-12-14) |
| `429` (LLM) | `RATE_LIMIT_EXCEEDED` — "Too many requests, please try again later"; `TOKEN_LIMIT_EXCEEDED` — "Token limit exceeded, please try again later" | RPM or TPM ceiling hit. | Retry later / reduce frequency; the 429 body carries "A rate limit exceeded message". | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14) · `https://docs.novita.ai/guides/llm-rate-limits` (fetched 2026-12-14) |
| `503` (LLM) | `SERVICE_NOT_AVAILABLE` — "Service unavailable" | Backend overload/timeout/throttling. | Exponential backoff; streaming mode; client/proxy timeouts over 60 s. | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14) · `https://docs.novita.ai/guides/error` (fetched 2026-12-14) |
| Other-errors guidance | "For undefined or undocumented errors: First, refer to the `message` field in the API response; Next, check request logs or console traces; Finally, contact Novita support or submit a ticket." | The documented diagnostic path for unknown errors. | Read `message`, check logs, then ticket. | `https://docs.novita.ai/guides/error` (fetched 2026-12-14; "Other Errors") |

## Not established

- **A JSON error-envelope sample.** The docs document names/statuses/descriptions, not bodies. Checked: `https://docs.novita.ai/api-reference/basic-error-code` and `/guides/error` (fetched 2026-12-14).
- **Verbatim text for the `429` body** beyond "a rate limit exceeded message". Checked: `/guides/llm-rate-limits` (fetched 2026-12-14).
- **Image/video/audio/GPU/billing message bodies** — the tables give names and one-line descriptions only (e.g. `BILLING_BALANCE_NOT_ENOUGH` 400 "Insufficient balance"; `API_NOT_FOUND` 404; `NEED_REAL_NAME_VERIFY` 403 "Enterprise verification not completed"). Checked: `/api-reference/basic-error-code` (fetched 2026-12-14).