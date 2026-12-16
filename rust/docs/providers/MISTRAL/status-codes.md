# MISTRAL — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Mistral publishes a full error glossary, and the crucial distinction is encoded in
the `code` rather than the status: a `429` can be a rate limit (`1300`), a **zero
limit on Free mode**, or the platform being out of capacity (`3505`/`3801`) —
three different answers under one status. The same is true of `503`.

TRANSIENT OVERLOAD: `429` with `1300` (per-second/per-minute limits) or
`3505`/`3801`, and `500`, `502`, `503`, `504`. PERMANENT until the caller acts:
`400`, `401`, `402`, `403`, `404`, `422`, and `429` where the limit is monthly or
`0` ("A monthly limit or a limit of `0` doesn't clear by retrying").

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Bad request — "the request is malformed, or it contains a value that the model or endpoint doesn't accept." Codes: `1500` (`Invalid model: <name>` or `Missing model parameter.`), `3051` (an argument value the model doesn't support), `3054` (`top_p must be 1 when using greedy sampling.`), `3059` (`Prompt <N> > <M> maximum context length`). | Error (PERMANENT REJECTION) | Read `message` and `code`, then validate the body against the API reference. For `1500`, list models with `GET /v1/models`; for `3054`, send `top_p: 1` with `temperature: 0` — "even if your request doesn't set `top_p`, because some models default to a value below `1`." | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` (fetched 2026-12-14) |
| `401` | Unauthorized — the API key is missing, invalid or expired. "For a missing or invalid key, the response body is `{"detail": "Invalid API Key"}`, with no `code` field." | Error (PERMANENT REJECTION, account-scope) | Verify the key; ensure the header reads `Authorization: Bearer YOUR_API_KEY`. "Billing problems return `402`, not `401`." | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `402` | Payment required — a billing condition blocks the request. Codes: `2308` (`Out of credits.`), `2303` (`API budget exhausted.`), `2314` (`You need a subscription to access this API.`), `2306` (`Your organization needs a plan to use the API.`), `2304` (`Vibe budget exhausted.`), `2302` (`Please resolve your last payment failure.`), `2309`–`2313` (spending limits on org/workspace/user group/user/API key), `2300` (`Customer monthly spending limit reached.`). | Error (PERMANENT REJECTION, account-scope) | Read `message` — "it says which condition applies" — then top up, fix the payment, enable pay-as-you-go, or wait for the limit to reset. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `403` | Forbidden — "your account does not have permission to access the requested resource": a model not on your tier, deleting a base model, workspace-level restrictions, `2305` (`Organization is inactive.`), `2306` (`API tier activation is pending.`), `2307` (`Billing spend check denied.`). | Error (PERMANENT REJECTION, account-scope) | Check tier and model access; for `2305`–`2307`, contact support. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `404` | Not found — invalid endpoint path or resource ID, a deleted file/job/conversation, or a URL typo. Note: "An unknown model name in the request body returns `400` with code `1500`, not `404`." | Error (PERMANENT REJECTION, model-scope) | Verify the resource ID and path using the list endpoints. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `422` | Validation error — well-formed JSON but a field is missing or wrong: `Field required`, a wrong data type, an out-of-enum value, a field the endpoint doesn't accept (`store` sent by some OpenAI clients → `Extra inputs are not permitted`), or array length over the limit. | Error (PERMANENT REJECTION) | Read the `detail` list — `loc` names the field, `msg` says what's wrong — and add, fix or remove that field. Note the different body shape: 422 returns `{"detail": [...]}`. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `429` | Too many requests — three distinct causes: (a) more requests or tokens than the model's rate limit allows (`code 1300`, `Rate limit exceeded`); (b) Free mode, where "the main chat models have a limit of `0`" and the `x-ratelimit-limit-req-minute` response header is `0`; (c) the model is out of capacity (`code 3505` or `3801`, `Not enough capacity available for this request, please retry later.`) — "which isn't your rate limit". Also: concurrent request limit reached. | Error (mixed: (a) per-second/per-minute is transient; a monthly limit or `0` is not; (c) is the platform's capacity, not the account's) | Check `Retry-After` and the `x-ratelimit-limit-*` / `-remaining-*` headers to see which limit was hit. "For per-second and per-minute limits and for capacity errors, retry with exponential backoff. A monthly limit or a limit of `0` doesn't clear by retrying." On Free mode, enable pay-as-you-go. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `500` | Internal server error — "an unexpected error occurred on the server side." | Error (TRANSIENT OVERLOAD) | Retry after a brief delay; if it persists, check `status.mistral.ai` or contact support. Code `1000` can also appear as a 500. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `502` | Bad gateway — "the server received an invalid response from an upstream service." | Error (TRANSIENT OVERLOAD) | "Wait 30 to 60 seconds and retry. This is typically transient." | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `503` | Service unavailable — "temporarily overloaded or under maintenance, or the model is out of capacity. Capacity errors carry code `3505` or `3801`." Codes `1100` (`unreachable_backend`, `Internal server error`), `3800` (`Service unavailable.`). | Error (TRANSIENT OVERLOAD) | Retry with exponential backoff, check `status.mistral.ai`, and "If the model is out of capacity, you can also switch to another model for a while." | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |
| `504` | Gateway timeout — "the request took too long to process": very long prompts or high `max_tokens`, or a server under heavy load. | Error (TRANSIENT OVERLOAD, but a persistent one needs a smaller request) | Reduce input size or `max_tokens`; "If using streaming, ensure your client handles the connection properly"; retry after a brief delay. | `https://docs.mistral.ai/llms/resources/error-glossary/llms.txt` |

## Not established

- **The `4xx` status that carries `1300` when the limit is a monthly one** — the docs say monthly limits do not clear by retrying but do not name the status. Checked: the whole glossary.
- **Any other 4xx** (`408`, `409`, `413`, `425`) and any non-standard 5xx. Checked: the glossary's full status list is 400/401/402/403/404/422/429/500/502/503/504.
- **The Agents/Converses error envelope's status mapping** — the docs note `"object": "Error"`, `"type": "invalid_request_error"` and a numeric code for those APIs but do not map them to statuses. Checked: the glossary's "Some responses use a different shape" list.
- **No dated authenticated probe capture is on disk.**

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.