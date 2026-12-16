# MISTRAL — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Mistral prints both the envelope and a long table of verbatim messages. Four body
shapes exist, so a reader must check the shape before looking for a `code` — the
401 and 422 shapes carry **no** `code` field at all.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Most errors, canonical envelope | `{"object": "error", "message": "Rate limit exceeded", "type": "rate_limited", "param": null, "code": "1300", "raw_status_code": 429}` | The standard shape: `object`, `message`, `type`, `param`, `code` (a four-digit code **sent as a string**) and `raw_status_code`. | Branch on `code` and `type`. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` (Error response format) |
| `401` | `{"detail": "Invalid API Key"}` — "with no `code` field" | A missing or invalid key uses a different shape entirely. | Match on `detail`, not `code`; "Billing problems return `402`, not `401`." | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` (401 section) |
| `422` | `{"detail": [...]}` — "with one item per invalid field", where "`loc` names the field and `msg` says what's wrong" | Validation failures use FastAPI's `detail` list, so several fields can be reported at once. | Read every item in `detail`. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` (422 section) |
| Agents / Conversations APIs | `"object": "Error"`, `"type": "invalid_request_error"`, and a **numeric** `code` | A different envelope on those APIs. | Do not assume the string-code shape on agent endpoints. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` (Some responses use a different shape) |
| OpenAI-compatible endpoint | The error is "wrappe[d] in an `error` object, as OpenAI clients expect", but "401 errors and some 500 errors use the native `{"detail": ...}` body." | The wrapper is partial: a 401 through the OpenAI-compatible path does not look like an OpenAI error. | Handle both shapes on the compatibility endpoint. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `400` | `code 1500` → `Invalid model: <name>` or `Missing model parameter.` | An unknown/misspelled model, or no `model` field. | Check `model`; list models with `GET /v1/models`. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `400` | `code 3054` → `top_p must be 1 when using greedy sampling.` | `temperature: 0` with `top_p` below 1 — "even if your request doesn't set `top_p`, because some models default to a value below `1`." | Send `top_p: 1` explicitly with `temperature: 0`. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `400` | `code 3059` → `Prompt <N> > <M> maximum context length` | The prompt exceeds the model's context window. | Shorten or split the input. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `400` | `code 3051` → names the argument and the problem | An argument value the model doesn't support (too many images, an unsupported `reasoning_effort`). | Change the named argument. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `402` | `code 2308` → `Out of credits. Top up your balance to restore access.` | Prepaid balance is at zero. | Add credits or turn on auto recharge. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `402` | `code 2300` → `Customer monthly spending limit reached. Increase your limit to restore access.` | The monthly overage spending cap is reached. | Ask an admin to raise the cap, or wait for next month. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `402` | `code 2302` → `Please resolve your last payment failure to restore access.` | A recent invoice failed. | Update the payment method and pay the failed invoice. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `402` | `code 2303` → `API budget exhausted.` | Included monthly usage is exhausted and pay-as-you-go isn't on. | Enable pay-as-you-go with a positive balance. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `402` | `code 2314` → `You need a subscription to access this API.` | The plan includes no API usage, as in Free mode. | Enable pay-as-you-go or move to a paid plan. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `402` | `code 2304` → `Vibe budget exhausted.` | The Vibe Code budget bundled in the plan is spent. | Wait for the included usage to reset. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `402` | `code 2306` → `Your organization needs a plan to use the API. Choose one on https://admin.mistral.ai/subscription/upgrade?source=api_key_pending` | The organization has no plan (only a personal org can use Free mode). | Choose a paid plan or enable pay-as-you-go. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `402` | `codes 2309`–`2313` → `Organization spending limit of <amount> <currency> reached.` (and the same for workspace, user group, user, API key), "and when it resets" | A spending limit at one of five scopes was reached. | Wait for the reset named in the message, or ask an admin to raise it. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `403` | `code 2305` → `Organization is inactive.` | The org is inactive. | Contact support. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `403` | `code 2306` → `API tier activation is pending.` | API access is pending activation. | Contact support. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `403` | `code 2307` → `Billing spend check denied.` | Billing put access on hold, e.g. during a payment dispute. | Contact support. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `422` | `Field required` / `Extra inputs are not permitted` (for a field such as `store` sent by some OpenAI clients) | A missing required field or a field the endpoint doesn't accept. | Add/fix/remove the field named in `detail[].loc`. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `429` | `code 1300` → `Rate limit exceeded` | The org exceeded the model's rate limit; limits "can apply per second, per minute, or per month". | Check `Retry-After` and the `x-ratelimit-limit-*` / `-remaining-*` headers; retry with backoff for second/minute limits — a monthly limit does not clear by retrying. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `429` | `code 3505` or `3801` → `Not enough capacity available for this request, please retry later.` | The model is out of capacity — "which isn't your rate limit". | Retry with backoff, or use another model for a while. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `500` | `code 1000` → `Service unavailable.` | An unexpected server-side error (the same message is also listed for 500 and 503). | Retry with backoff; check `status.mistral.ai`. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` (Common error codes) |
| `503` | `code 1100` → `Internal server error` (type `unreachable_backend`) | The service could not reach a backend. | Retry with backoff; check `status.mistral.ai`. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `503` | `code 3800` → `Service unavailable.` | Service unavailable/overloaded/undertenance. | Retry with backoff. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| Any code | Unknown code — "if you get a code that isn't listed and the `message` doesn't explain it, contact support with the full error body." | The list is explicitly incomplete. | Do not fail closed on an unknown code. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` (Common error codes note) |

## Not established

- **The full code list.** Mistral states the common-code table "isn't a complete list"; only the codes quoted above are published.
- **Any message for `404`.** The 404 section names causes (invalid path, deleted resource, URL typo) without a message string. Checked: the glossary.
- **The `type` strings for codes other than those in the common table** (`internal_server_error`, `unreachable_backend`, `rate_limited`, `invalid_model`, `billing_wallet_depleted`, `billing_customer_monthly_spending_limit_reached`, `billing_payment_failure`, `billing_api_budget_exhausted`, `billing_vibe_budget_exhausted`, `billing_organization_inactive`, `billing_api_tier_pending`, `billing_spend_check_denied`, `billing_spend_limit_*`, `billing_no_api_budget_configured`, `invalid_request_invalid_args`, `invalid_request_greedy_sampling`, `invalid_request_prompt_too_long`, `backend_out_of_capacity`).
- **In-stream error events** for SSE responses. Checked: the glossary and the index.