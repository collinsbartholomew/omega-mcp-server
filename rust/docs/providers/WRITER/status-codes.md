# WRITER — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

Two corrections to the earlier inventory row, both with fresh evidence
(probes 2026-12-14 and docs fetched 2026-12-14):

1. **The base URL is verified live.** `https://api.writer.com` answers with
   Writer's own error envelope (`{"tpe":…,"errors":[…],"extras":…}`): a 401 body
   on every existing route, a 404 body on non-existent ones. The "WAF-blocked
   docs" finding was about `dev.writer.com`-style page fetches from the build
   host, not the API host; the documented chat route is `POST /v1/chat`.
2. **There is no OpenAI-compatible HTTP surface.** The documented inference
   route is `POST /v1/chat` (bespoke path; OpenAI-shaped body/response but not
   the `/v1/chat/completions` contract), and live probes confirm there is **no**
   `/v1/messages` (404) and **no** `/v1/responses` (404). The family needs its
   own adapter; a client that speaks only the OpenAI or Anthropic wire formats
   cannot use it directly.

TRANSIENT OVERLOAD (wait and retry — the platform's own advice is "exponential
backoff"): `429` (`QuotaExceeded` for the 400 rpm / 25,000 tpm limits, and
`CompletionModelQuotaError` for the model's quota), `500`
(`CompletionModelInternalError`, `InternalError`), `503`
(`CompletionModelUnavailableError`, `ServiceUnavailable`, and the guardrail
`InternalError`/503 form), plus the streamed equivalents.

PERMANENT REJECTION (fix the request, key or permissions first): `401`
(`BadCredentials`, `BadToken`), `403` (`InsufficientAccessRights`,
`CompletionModelUnauthorizedError`), `400` (`BadRequest`,
`InvalidInputParameters`, `InvalidContentType`, the guardrail blocks,
`CompletionModelUnsafeRequestError`, `CompletionModelNoPredictionError`), `404`
(`ResourceNotFound`), `409` (`Conflict`), `410` (`Gone`), `413`
(`PayloadTooLarge`), `422` (`UnprocessableEntity`), `507`
(`InsufficientStorage`).

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` `BadCredentials` | Invalid or missing API key — "Missing Authorization header, invalid API key format". Verbatim shape: `{"tpe":"Unauthorized","errors":[{"description":"Invalid token","key":"fail.unauthorized.badToken","extras":{}}],"extras":{}}`. Observed live as `{"tpe":"fail.auth","errors":[{"description":"No API key passed in","key":"fail.auth.generic","extras":"status_code_401"}],"extras":null}` on every existing route. | Error (PERMANENT REJECTION) | Send `Authorization: Bearer <api-key>`; check key format and permissions. Live note: the no-key body uses `tpe: "fail.auth"` while the docs' example uses `tpe: "Unauthorized"` — match on `errors[].key` (`fail.auth.generic` / `fail.unauthorized.badToken`), not on `tpe`. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/writer.txt` · `https://dev.writer.com/api-reference/error-codes` (fetched 2026-12-14; HTTP status table, 401 example) |
| `401` `BadToken` | API key expired. Keys carry a chosen expiration (no expiration, 30/60/90 days, 1 year, or a custom date). | Error (PERMANENT REJECTION) | Create a new key; legacy keys (previous API-agent model) stop working entirely on 2027-01-01. | `https://dev.writer.com/api-reference/api-keys` (fetched 2026-12-14; legacy deprecation notice) · error-codes page (401 table) |
| `403` `InsufficientAccessRights` | Valid credentials, insufficient permissions: "API key lacks required permissions … wrong API key type". Verbatim shape: `{"tpe":"Forbidden","errors":[{"description":"Insufficient access rights","key":"fail.forbidden.insufficientAccessRights","extras":{}}],"extras":{}}`. On the model path: `CompletionModelUnauthorizedError`-shaped "Model access denied — account lacks access to requested model". | Error (PERMANENT REJECTION, key-scope) | Grant the key the matching permission category (Models / Knowledge graphs and files / Playbooks / Usage and spend) or use a key that has it. Each category is all-or-nothing per key. | error-codes page (403 table; Chat completions table) · api-keys page (permission categories) |
| `400` `BadRequest` | Invalid request parameters or malformed body — "Missing required fields, invalid format"; on chat: "Malformed messages array or role", "Invalid stream or `stream_options`". Verbatim shape: `{"tpe":"BadRequest","errors":[{"description":"Invalid input parameters","key":"fail.badRequest.invalidParameters","extras":{}}],"extras":{}}`. | Error (PERMANENT REJECTION) | Check required fields (`model`, `messages` with ≥1 item), data formats and valid JSON. | error-codes page (400 table; Chat completions table) |
| `400` `InvalidInputParameters` | Invalid parameter values — out-of-range values or unsupported options; "Model name not supported or malformed", "Empty prompt or invalid encoding". | Error (PERMANENT REJECTION) | Validate parameter values against the endpoint reference; use a supported model id. | error-codes page (400 table; Text generation table) |
| `400` `InvalidContentType` | Malformed JSON or wrong content-type; "Invalid `temperature`, `max_tokens`, or other parameters"; "Malformed tools or `tool_choice`". | Error (PERMANENT REJECTION) | Send `Content-Type: application/json` with valid JSON and well-formed tool definitions. | error-codes page (400 table; Chat completions table) |
| `400` `CompletionModelUnsafeRequestError` | Content-policy violation: "Request contains prohibited content". | Error (PERMANENT REJECTION of this content) | Change the request content; retrying the same body is refused again. | error-codes page (Chat completions table; AI model-specific errors) |
| `400` `GuardrailBlockedError` | Content blocked by a configured guardrail. Verbatim shape: `{"tpe":"BadRequest","errors":[{"description":"Content blocked by guardrail: PII detected","key":"fail.guardrail.blocked","extras":{"guardrail_name":"pii-filter","entity_type":"CREDIT_CARD"}}],"extras":{}}`. Also covers Bedrock guardrail violations (PII, content filter, denied topic) and Azure Content Safety (harmful category threshold, Prompt Shields injection detection). | Error (PERMANENT REJECTION of this content — account-scope config) | Review the blocked entity type/violation reason in the response, remove or mask the sensitive content, then retry; check guardrail configuration if blocks are unexpected. | error-codes page (Guardrails section with example) |
| `400` `CompletionModelNoPredictionError` | "Model couldn't generate a prediction." | Error (model-output defect — retry or fix the request) | Retry once; if it persists, adjust the request or contact support. | error-codes page (AI model-specific errors) |
| `404` `ResourceNotFound` | Requested resource doesn't exist — "Invalid resource ID, deleted resource". Verbatim shape: `{"tpe":"NotFound","errors":[{"description":"Resource is not found","key":"fail.notFound.resource","extras":{}}],"extras":{}}`. Live, unknown routes answer `{"errors":[{"description":"Not found","extras":"status_code_404","key":"fail.not_found.generic"}],"extras":null,"tpe":"fail.not_found"}`. | Error (PERMANENT REJECTION, route-scope) | Verify the resource id and the endpoint URL. Live-probed non-existent routes (404, not 401): `/v1/messages`, `/v1/responses`, `/v1/completion`, `/v1/llm/*`, `/v1/nonexistent` — routing precedes auth for these, so a 404 is the definitive "no such route" signal. | Live probes 2026-12-14 `/tmp/mcp-docs/probes/writer.txt` · error-codes page (404 table) |
| `409` `Conflict` | Request conflicts with current state — "Duplicate resource, version conflict". Documented instances: `BadRequest`/409 "File already in graph", `BadRequest`/409 "Job already running" on the applications jobs route. | Error (state conflict) | Check for the existing resource or running job before re-creating; wait for the running job. | error-codes page (HTTP status table; Knowledge Graphs and Applications tables) |
| `410` `Gone` | "Resource was permanently removed — deleted/expired resource". Documented on `GET /v1/files/{file_id}` as `ResourceNotFound`/410 "File gone". | Error (PERMANENT REJECTION) | Drop the deleted/expired resource id; re-upload if needed. | error-codes page (HTTP status table; Get file table) |
| `413` `PayloadTooLarge` | Request body too large — "Exceeds configured size limits"; also `BadRequest`/413 on the files upload route. | Error (PERMANENT REJECTION) | Send a smaller body; no documented size figure for the chat route. | error-codes page (HTTP status table; Files API table) |
| `422` `UnprocessableEntity` | Semantically invalid request — "Fails business rules/constraints". | Error (PERMANENT REJECTION) | Fix the business-rule violation. | error-codes page (HTTP status table) |
| `429` `QuotaExceeded` | Rate limit exceeded — "Too many requests in time period". Verbatim shape: `{"tpe":"TooManyRequests","errors":[{"description":"Quota exceeded","key":"fail.tooManyRequests.quotaExceeded","extras":{}}],"extras":{}}`. Documented limits: 400 RPM and 25,000 TPM (per endpoint/account; custom limits via Sales). | Error (TRANSIENT OVERLOAD) | "Implement exponential backoff"; pause or slow the request rate; check limits in the dashboard; upgrade for higher limits. | error-codes page (429 table; How to Fix) · `https://dev.writer.com/api-reference/rate-limits` (fetched 2026-12-14) |
| `429` `CompletionModelQuotaError` | "Model quota exceeded — model-specific usage limit reached"; the model-errors family lists it as `CompletionModelQuotaError`/429 with verbatim `{"tpe":"CompletionModelQuotaError","errors":[{"description":"Model usage quota exceeded","key":"fail.model.quotaExceeded","extras":{}}],"extras":{}}`. | Error (TRANSIENT OVERLOAD on the quota window — model-scope) | Back off; if the quota is periodic, resume after the window; consider a different model or plan. No reset semantics documented. | error-codes page (429 table; AI model-specific errors with example) |
| `500` `InternalError` / `CompletionModelInternalError` | Unexpected server error / "Internal error in model inference". Verbatim shape: `{"tpe":"InternalServerError","errors":[{"description":"Internal server error","key":"fail.internalServerError.generic","extras":{}}],"extras":{}}`. | Error (TRANSIENT OVERLOAD) | "Retry the request after a short delay; check if the issue persists; contact support if the error continues." | error-codes page (500 table; AI model-specific errors) |
| `503` `ServiceUnavailable` / `CompletionModelUnavailableError` | "Service temporarily unavailable — maintenance, high load"; on chat: "Model service is down for maintenance". Verbatim shape: `{"tpe":"ServiceUnavailable","errors":[{"description":"Service temporarily unavailable","key":"fail.serviceUnavailable.temporary","extras":{}}],"extras":{}}`. | Error (TRANSIENT OVERLOAD) | "Wait and retry after some time; check service status page; implement retry logic with exponential backoff." | error-codes page (503 table; How to Fix) |
| `507` `InsufficientStorage` | Storage quota exhausted (files API: `QuotaExceeded`/507 "Account storage limit reached"). | Error (account-scope PERMANENT until quota freed) | Delete files or raise the storage quota; not a retry condition. | error-codes page (HTTP status table; Files API table) |
| Model-error family (any status) | Documented additional types for AI generation endpoints: `CompletionModelUnavailableError`, `CompletionModelInternalError`, `CompletionModelQuotaError`, `CompletionModelUnauthorizedError`, `CompletionModelUnderlyingRequestError`, `CompletionModelUnsafeRequestError`, `CompletionModelNoPredictionError`, `CompletionModelUnderlyingRequestError`. | Error (mixed — see per-code rows) | Match on `errors[].key` (`fail.model.*`); the `tpe` field carries the type name. | error-codes page (AI model-specific errors) |
| `403` `CSRF validation failed` (edge) | Live: `POST https://api.writer.com/llm/chat/completions` answered `403` with a `text/plain` body "CSRF validation failed" — an edge/WAF rule, not the API envelope. | Error (edge-block) | Do not use the `/llm/...` path; the documented route is `/v1/chat`. A plain-`text/plain` 403 from this host is the edge, not the API. | Live probe 2026-12-14 `/tmp/mcp-docs/probes/writer.txt` |
| Legacy surface (2027-01-01) | The Applications API (`/v1/applications/*`, incl. async jobs and retry) is deprecated 2027-01-01 and callable only by legacy API keys, which stop working the same date. Migration: WRITER MCP + playbooks. | Warning (scheduled removal) | Do not build new integrations on `/v1/applications`; the inference-relevant surface is `/v1/chat` + `/v1/models` + files/KG. | `https://dev.writer.com/api-reference/application-api/generate-application-job` (fetched 2026-12-14; deprecation notice) · `https://dev.writer.com/api-reference/api-keys` |

## Not established

- **The `Retry-After` header on 429s** — the docs recommend exponential backoff but never mention a `Retry-After` or any rate-limit response header. Checked: `/api-reference/rate-limits`, `/api-reference/error-codes`; no authenticated call was made to observe the 429 headers.
- **Whether the 400 RPM / 25,000 TPM limits are per key or per account**, and per-endpoint scope. Checked: `/api-reference/rate-limits` ("our endpoints enforce the following rate limits" — scope not stated).
- **The request-size limit for the chat route** (413 is documented, its threshold is not). Checked: error-codes page; the files-API and PDF-parser rows mention size limits without figures on the captured pages.
- **Stream mid-failure semantics** (an SSE stream that fails after opening). Checked: `/home/streaming` — SSE chunk format documented, no error-frame or heartbeat semantics.
- **Server-side timeouts** for `/v1/chat`. Checked: chat-completion reference, streaming page — none published.
- **Verbatim bodies for most service-specific codes** — the docs' tables give type/status/description/causes; verbatim bodies are published only for the 401/403/400/404/429/500/503 examples and the guardrail example. Checked: error-codes page in full.