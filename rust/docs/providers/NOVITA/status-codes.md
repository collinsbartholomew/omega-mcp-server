# NOVITA — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Novita's auth failure is `403`, not `401`** — the inventory and README record
this correction from the 2026-12-13 docs pass ("the auth failure is **403, not
401** — so a 401-shaped auth check would misfile a Novita rejection"), and the
first-party error reference corroborates it: the LLM table maps `INVALID_API_KEY`
to **403** (described "API Key not provided"), while `FAILED_TO_AUTH` maps to
401. A missing key and a bad key both land on 403; only authentication *failure*
lands on 401. TRANSIENT OVERLOAD: `429` (`RATE_LIMIT_EXCEEDED`,
`TOKEN_LIMIT_EXCEEDED` — "Wait and retry"), `503`/`504` ("Backend timeout or
service unavailable, often caused by high system load or throttling" — "Enable
retry mechanism: Use exponential backoff"), `500` ("Internal server error…
Contact support"). PERMANENT REJECTION: `400`, `401`, `403` (model access
denied, identity verification, insufficient balance, access denied), `404`
(`MODEL_NOT_FOUND`).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | Invalid request — `INVALID_REQUEST_BODY` ("Request parameter validation failed" / "Request body format error, see message for details"). | Error (PERMANENT REJECTION) | "Review the error message details and check whether the parameter formats, field names, or value ranges comply with the API documentation." | `https://docs.novita.ai/guides/error` (fetched 2026-12-14; "Error Code 400") · `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14; LLM table) |
| `401` | Authentication failed — `FAILED_TO_AUTH` ("Authentication failed"). | Error (PERMANENT REJECTION) | Fix the authentication; note this is the *auth-failure* status, distinct from the bad/missing-key 403 below. | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14; LLM table) |
| `403` | Access denied due to insufficient permissions — and, on the LLM surface, the documented status for a **missing or invalid API key** (`INVALID_API_KEY`, described "API Key not provided"), plus `NOT_ENOUGH_BALANCE` ("Insufficient balance") and `ACCESS_DENY` ("Access denied"). Documented 403 causes on the platform: `model_access_denied` (key valid but the model is outside its access range) and "Model requires identity verification". | Error (PERMANENT REJECTION, account/key-scope — the 401-shaped check misfiles here) | For `model_access_denied`: "Call a model that is within the key's access range, or Ask your team admin to adjust the key's model access." For identity verification: complete verification or use a key from a verified account. For a missing/bad key, the Common Error Codes 401 guidance applies (correct `Authorization: Bearer <API Key>` form). | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14; LLM table) · `https://docs.novita.ai/guides/error` (fetched 2026-12-14; "Error Code 403", "Error Code 401") · `rust/docs/providers/NOVITA/README.md` (corrected 2026-12-13) · `rust/configs/providers.100.md` (NOVITA row) |
| `404` | Model not found — `MODEL_NOT_FOUND`. | Error (PERMANENT REJECTION, model-scope) | Use a valid model ID from the catalog. | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14; LLM table) |
| `429` | Rate limit exceeded — `RATE_LIMIT_EXCEEDED` ("Too many requests, please try again later") and `TOKEN_LIMIT_EXCEEDED` ("Token limit exceeded, please try again later"). | Error (TRANSIENT OVERLOAD) | "Retry Later: Wait a short period before retrying your request; Optimize Requests: Reduce request frequency"; to raise limits, contact support via Discord or sales. The docs also say to first "Check if the limit is due to **TPM** (tokens per minute) or **RPM** (requests per minute)". | `https://docs.novita.ai/api-reference/basic-error-code` (fetched 2026-12-14) · `https://docs.novita.ai/guides/llm-rate-limits` (fetched 2026-12-14; "When You Hit Rate Limits") · `https://docs.novita.ai/guides/error` (fetched 2026-12-14; "Error Code 429") |
| `500` | Internal server error — "typically caused by backend exceptions or model engine crashes." | Error (PERMANENT until the platform fixes it — "usually require platform-side resolution") | "Contact support to investigate logs and system resources; Optionally, try switching models or falling back to a less resource-intensive configuration." | `https://docs.novita.ai/guides/error` (fetched 2026-12-14; "Error Code 500") |
| `503` | Service unavailable — `SERVICE_NOT_AVAILABLE` ("Service unavailable"). Documented 503/504 causes: "GPU or CPU overload on model service nodes; Long generation time on non-streaming requests exceeds gateway timeout; Failures in downstream services (e.g., Redis, model engine); Traffic shaping module activated surge protection and returned 503." | Error (TRANSIENT OVERLOAD — the documented retryable overload family) | "**Enable retry mechanism**: Use exponential backoff to prevent repeated overload; **Switch to streaming mode**… **Optimize client settings**: Ensure `client_timeout` and `proxy_timeout` exceed 60 seconds; **Avoid peak periods**." | `https://docs.novita.ai/guides/error` (fetched 2026-12-14; "Error Code 503 / 504") |
| `504` | Backend timeout (documented together with 503): "Backend timeout or service unavailable, often caused by high system load or throttling." | Error (TRANSIENT OVERLOAD, timeout-shaped) | Same 503/504 recovery list: exponential backoff, streaming mode, timeouts over 60 s, off-peak retries. | `https://docs.novita.ai/guides/error` (fetched 2026-12-14; "Error Code 503 / 504") |

## Not established

- **A documented `413`, `422`, or `408` on the LLM inference path.** Not in the LLM table or the common-codes guide. Checked: `https://docs.novita.ai/api-reference/basic-error-code` and `/guides/error` (both fetched 2026-12-14).
- **Verbatim `429` bodies.** The guide names the message ("A rate limit exceeded message in the response body") without a sample. Checked: `/guides/llm-rate-limits` (fetched 2026-12-14).
- **Rate-limit response headers.** Not documented on the fetched pages. Checked: same pages.
- **Numeric RPM/TPM values per tier.** The rate-limits page renders the tier table but its "Default Rate Limit by Tier (RPM / TPM)" values did not render in the fetched page. Checked: `https://docs.novita.ai/guides/llm-rate-limits` (fetched 2026-12-14).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.