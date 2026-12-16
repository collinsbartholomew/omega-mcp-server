# VERTEXAI — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

This family routes through the per-resource Google API pattern
`https://{region}-aiplatform.googleapis.com/v1/projects/{project}/locations/{location}/endpoints/openapi/…`.
Proven live on 2026-12-14: `POST …/endpoints/openapi/chat/completions` answers
`401 UNAUTHENTICATED` / `CREDENTIALS_MISSING` — the route pattern exists and the
method behind it is `google.cloud.aiplatform.v1.PredictionService.ChatCompletions`.
The base URL stays **unverified**: the pattern cannot be confirmed end-to-end
without a real project, and no project exists in this workspace.

The error surface is the Google Cloud API error model, not an OpenAI-shaped one.
Two bodies to expect: the live `PredictionService` REST form — a JSON **array**
wrapping `{"error":{code, message, status, details[]}}` — and the canonical
`{"error":{…}}` form described by AIP-193. Branch on `error.status` (the
canonical code) and `error.details[].reason`, never on the HTTP status alone.

TRANSIENT OVERLOAD (retry — Google's own rule: "retrying no more than two times.
The minimum delay is one second with subsequent requests backing up
exponentially"): `429` `RESOURCE_EXHAUSTED` (API quota; server overload from
shared capacity; daily logprobs limit), `500` `UNKNOWN`/`INTERNAL` (server
throttled/overloaded, dependency failure), `503` `UNAVAILABLE`, `504`
`DEADLINE_EXCEEDED` (client deadline too short), `408` (request timeout — the
retry-strategy page lists it retryable), `502`/network-level errors.

PERMANENT REJECTION (fix the request or credentials first): `400`
`INVALID_ARGUMENT`/`FAILED_PRECONDITION` (validation; allowlist/policy; input
token limit), `401` `UNAUTHENTICATED`, `403` `PERMISSION_DENIED`, `404`
`NOT_FOUND`, `409` `ABORTED`/`ALREADY_EXISTS`, `499` `CANCELLED` (the client's
own disconnect — "typically means the client closed the connection"; raise the
client-side timeout, no server action).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` `UNAUTHENTICATED` | Missing/invalid/expired OAuth token. Live verbatim (array-wrapped): `{"error":{"code":401,"message":"Request is missing required authentication credential. Expected OAuth 2 access token, login cookie or other valid authentication credential. See https://developers.google.com/identity/sign-in/web/devconsole-project.","status":"UNAUTHENTICATED","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"CREDENTIALS_MISSING","domain":"googleapis.com","metadata":{"service":"aiplatform.googleapis.com","method":"google.cloud.aiplatform.v1.PredictionService.ChatCompletions"}}]}}` | Error (PERMANENT REJECTION) | "Verify that the Authorization header contains a valid access token" — this family authenticates with OAuth 2 access tokens / ADC, not an API key: no `<PROVIDER>_API_KEY` swap works. `gcloud auth print-access-token` generates one. Match `details[].reason == "CREDENTIALS_MISSING"`. | Live probe 2026-12-14 `/tmp/mcp-docs/probes/vertexai.txt` · `https://docs.cloud.google.com/gemini/platform/reference/models/api-errors` (fetched 2026-12-14) |
| `400` `INVALID_ARGUMENT` / `FAILED_PRECONDITION` | "Request fails API validation, or you tried to access a model that requires allowlisting or is disallowed by the organization's policy"; documented cause "Request exceeds the model's input token limit." | Error (PERMANENT REJECTION) | "Review the model-specific limits"; fix the payload. Retrying unchanged never succeeds (AIP-194: "Retrying a request with an invalid argument will never succeed"). | api-errors page (fetched 2026-12-14) · `https://google.aip.dev/194` (fetched 2026-12-14) |
| `403` `PERMISSION_DENIED` | "Client doesn't have sufficient permission to call the API" — e.g. the service account cannot read the Cloud Storage bucket hosting image/video resources. | Error (PERMANENT REJECTION) | "Verify that all necessary APIs are enabled, and the service account has the right permission"; the Agent Platform per-product per-project service account (P4SA) must be able to read referenced inputs. Do not retry until permission is fixed. | api-errors page (fetched 2026-12-14) · AIP-194 ("PERMISSION_DENIED: a client should not retry until it has permission") |
| `404` `NOT_FOUND` | "No valid object is found from the designated URL" — e.g. an image file missing from its storage URL. | Error (PERMANENT REJECTION) | "Check and fix the file location." Note: Google front-ends also emit a plain-HTML `404` for unknown URL shapes — observed on `…/endpoints/openapi/models` and an unknown subpath (`Server: ESF`, `Error 404 (Not Found)` HTML page) — which is a routing miss, not the API error envelope. | api-errors page · live probe 2026-12-14 `/tmp/mcp-docs/probes/vertexai.txt` |
| `429` `RESOURCE_EXHAUSTED` | Three documented causes: "1. API quota over the limit. 2. Server overload due to shared server capacity. 3. You've reached the daily limit for requests using logprobs." The quota-framework message differs: pay-as-you-go → "Resource exhausted, please try again later."; Provisioned Throughput → "Too many requests. Exceeded the Provisioned Throughput." | Error (TRANSIENT OVERLOAD) | "1. Check the quota limits; if needed, apply for a higher quota. 2. Retry after a few seconds. If the error persists after a prolonged period of time (hours), contact support. 3. Consider purchasing Provisioned Throughput." Also: prefer the global endpoint, ramp up gradually (acceleration limits), smooth traffic. Per AIP-194 this code is "generally" non-auto-retryable because retries "may not be expected to work for several hours" — treat it as a limit, bench it. | api-errors page (fetched 2026-12-14) · `https://docs.cloud.google.com/gemini/platform/models/deploy/error-code-429` (fetched 2026-12-14) · AIP-194 |
| `499` `CANCELLED` | "Request is cancelled by the client" — "typically means the client closed the connection before the server could respond." | Info/Warning (client-side) | "Check logs and increase client-side timeout." No server-side action; do not count it against the provider's error rate. | api-errors page · retry-strategy page (`https://docs.cloud.google.com/gemini/platform/models/retry-strategy`, fetched 2026-12-14) |
| `500` `UNKNOWN` / `INTERNAL` | "Server error due to overload or dependency failure" — documented example "Request is throttled, because the service is temporarily overloaded." | Error (TRANSIENT OVERLOAD) | "Retry after a few seconds. If the error persists after a prolonged period of time (hours), contact support." | api-errors page (fetched 2026-12-14) |
| `503` `UNAVAILABLE` | "Service is temporarily unavailable. Server isn't responding to the incoming requests." | Error (TRANSIENT OVERLOAD) | "The unavailable status might be temporary. However, if the error persists, contact support." AIP-194: UNAVAILABLE "generally results from network hiccups, and is generally transient" — the one code it marks retryable unconditionally. | api-errors page · AIP-194 |
| `504` `DEADLINE_EXCEEDED` | "The request didn't finish within the deadline. If the client sets a deadline shorter than the server's default deadline, it might cause 504 errors" — documented example: a client deadline of 10 seconds. | Error (TRANSIENT OVERLOAD — timeout-shaped) | "Remove the deadline setting to use the server default, or set a longer deadline." | api-errors page (fetched 2026-12-14) |
| `502` (mapping-table row) | "Network error occurred before reaching the server. Typically a network outage or misconfiguration." | Error (TRANSIENT OVERLOAD — network layer) | Retry with backoff; check connectivity. (Mapped from the canonical Google errors table; no gRPC code.) | `https://web.archive.org/web/20240228220619/https://cloud.google.com/apis/design/errors` (captured 2024-02-28; HTTP→gRPC table) |
| `501` `NOT_IMPLEMENTED` | "API method not implemented by the server." | Error (PERMANENT REJECTION — capability gap) | Do not retry; the method does not exist on this deployment. | Same archived errors table |
| `409` `ABORTED` | "Concurrency conflict, such as read-modify-write conflict." | Error (state conflict) | AIP-194: retry "at a level higher (the entire transaction)", not the individual request. | Same archived errors table · AIP-194 |
| `409` `ALREADY_EXISTS` | "The resource that a client tried to create already exists." | Error (PERMANENT REJECTION of the create) | Do not retry until the resource is deleted. | Same archived errors table · AIP-194 |
| `408` (retryable class) | Request timeout — listed by the retry-strategy page among retryable HTTP codes ("408 (Request Timeout), 429 …, and 5xx"). Not in the canonical api-errors table. | Error (TRANSIENT OVERLOAD) | Retry with the platform's backoff rule. | retry-strategy page (fetched 2026-12-14) |
| Quota detail (429 sub-type) | `google.rpc.QuotaFailure` error detail — "The client should look for `google.rpc.QuotaFailure` error detail for more information" when 429 is quota-driven. | Error (TRANSIENT OVERLOAD, quota-scope) | Read `details[]` for the `QuotaFailure` violation to see which quota bound; raise it via a Quota Increase Request (QIR). | Same archived errors table (429 row) |
| Retry info detail | `google.rpc.RetryInfo` — "For all other errors … see `google.rpc.RetryInfo` for guidance" on when retrying is applicable. | Info (machine-readable retry hint) | Honour `RetryInfo.retryDelay` when present in `details`. | Same archived errors table (Retrying Errors) |
| SLA-shaped 5XX under Provisioned Throughput | "For standard Provisioned Throughput, when you use less than your purchased amount, errors that might otherwise be 429 are returned as 5XX and count toward the SLA error rate. For Single Zone Provisioned Throughput, … capacity-related 429 errors are treated as 5XX but don't count toward the SLA error rate. When you exceed your purchased amount, the additional requests are processed on-demand as pay-as-you-go." | Warning (billing-shape, not a new status) | A 5XX here may be a capacity 429 in disguise — classify with the account's throughput plan in mind. | error-code-429 page (fetched 2026-12-14) |

## Not established

- **The `endpoints/openapi` route's own error catalogue** (e.g. a model-not-enabled or endpoint-not-found code specific to published endpoints): the live probe only reached the auth layer; the aiplatform REST reference was not reachable from this host. Checked: live probes; `https://docs.cloud.google.com` Gemini-platform pages (the current docs tree migrated the generative-AI pages to `/gemini/platform/…`; no per-endpoint openapi error table found), the Google Cloud universe REST reference is not fetchable from here.
- **The exact status when the project/location/endpoint does not exist** behind a valid credential (would be `404 NOT_FOUND` by the model, but unverified). Checked: api-errors page (model-level NOT_FOUND only), AIP-193.
- **Per-key headers on the responses** (no `x-ratelimit-*` or quota headers are documented on the captured pages for this surface). Checked: api-errors, error-code-429, retry-strategy pages.
- **Streaming error delivery on this route** (the OpenAI-compat chat-completions surface streams SSE; no mid-stream error frame is documented for it). Checked: api-errors page; retry-strategy page (covers HTTP statuses only).
- **Whether the per-resource route accepts API keys as well as OAuth tokens** — the live 401 says "Expected OAuth 2 access token, login cookie or other valid authentication credential"; API-key auth is documented for the Gemini Developer API (a different surface), not for aiplatform. Checked: live probe body; api-errors page (solutions mention access tokens and `gcloud auth print-access-token` only).