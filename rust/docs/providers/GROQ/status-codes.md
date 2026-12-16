# GROQ — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Groq publishes a flat status-code list plus two non-standard custom codes (quoted
below, fetched 2026-12-14). TRANSIENT OVERLOAD: `429` (rate limit — "Implement
request throttling and respect rate limits"), `498` (flex tier capacity exceeded —
"You can try again later"), `500`, `502`, `503` — and note the billing rule:
"You will not be charged for requests that return server error codes."
PERMANENT REJECTION: `400`, `401`, `403`, `404`, `413`, `422` (with a documented
retry hint for hallucination-shaped 422s), `424` (dependency failure — a
Remote MCP auth problem, not a rate limit). `499` is the caller's own
cancellation; `206` is an informational partial-content state.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | OK — "The request was successfully executed. No further action is needed." | Info | — | `https://console.groq.com/docs/errors` (fetched 2026-12-14; "Success Codes") |
| `206` | Partial Content — "Only part of the resource is being delivered, usually in response to range headers sent by the client." | Info (expected for range requests) | Confirm the range request was intended; otherwise remove range headers. | `https://console.groq.com/docs/errors` (fetched 2026-12-14; "Informational Codes") |
| `400` | Bad Request — "The server could not understand the request due to invalid syntax." | Error (PERMANENT REJECTION) | "Review the request format and ensure it is correct." | `https://console.groq.com/docs/errors` (fetched 2026-12-14; "Client Error Codes") |
| `401` | Unauthorized — "lacks valid authentication credentials for the requested resource." | Error (PERMANENT REJECTION) | Ensure the request includes valid credentials and the API key is valid. | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `403` | Forbidden — "not allowed due to permission restrictions." | Error (PERMANENT REJECTION, account-scope) | Ensure the necessary permissions, or that permissions are configured correctly, for the resource. | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `404` | Not Found — "The requested resource could not be found." | Error (PERMANENT REJECTION, model/route-scope) | Check the request URL and the existence of the resource. | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `413` | Request Entity Too Large — "The request body is too large." | Error (PERMANENT REJECTION) | "Please reduce the size of the request body." | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `422` | Unprocessable Entity — "The request was well-formed, but could not be followed due to semantic errors or model hallucinations." | Error (PERMANENT REJECTION of this attempt — but the docs say "retry your request" for hallucination-shaped cases) | "Verify the data provided for correctness and completeness or retry your request." | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `424` | Failed Dependency — "The request failed because the dependent request failed. This may occur when using Remote MCP in the case of authentication issues." | Error (dependency/auth fault — not a limit, not this provider's own failure) | Fix the dependent request's authentication (Remote MCP credentials); do not bench Groq's inference for it. | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `429` | Too Many Requests — "Too many requests were sent in a given timeframe." | Error (TRANSIENT OVERLOAD) | "Implement request throttling and respect rate limits." | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `498` | Custom: Flex Tier Capacity Exceeded — "a custom status code we use and will return in the event that the flex tier is at capacity and the request won't be processed. You can try again later." | Error (TRANSIENT OVERLOAD — flex-tier capacity, explicitly non-billing) | Retry later; this is the flex tier's capacity signal. | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `499` | Custom: Request Cancelled — "a custom status code we use in our logs page to signify when the request is cancelled by the caller." | Info/Warning (client-side, logs-visible) | No server action; investigate client timeouts/cancellations if frequent. | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `500` | Internal Server Error — "A generic error occurred on the server." | Error (TRANSIENT OVERLOAD; no charge) | "Try the request again later or contact support if the issue persists." | `https://console.groq.com/docs/errors` (fetched 2026-12-14; "Server Error Codes") |
| `502` | Bad Gateway — "The server received an invalid response from an upstream server. This may be a temporary issue; retrying the request might resolve it." | Error (TRANSIENT OVERLOAD; no charge) | Retry with backoff. | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |
| `503` | Service Unavailable — "The server is not ready to handle the request, often due to maintenance or overload." | Error (TRANSIENT OVERLOAD; no charge) | "Wait before retrying the request." | `https://console.groq.com/docs/errors` (fetched 2026-12-14) |

## Not established

- **The `x-ratelimit-*` header names and the `retry-after` behaviour.** The errors page documents none; the rate-limits page points to the account Limits page for exact values and documents no response headers. Checked: `https://console.groq.com/docs/errors` and `/docs/rate-limits` (both fetched 2026-12-14).
- **A verbatim `429` body or a rate-limit `error.type`/`error.code` value.** The error-object structure page documents only `message` and `type` fields with one example. Checked: same pages.
- **Streaming error events.** Not documented on the fetched pages. Checked: same pages.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.