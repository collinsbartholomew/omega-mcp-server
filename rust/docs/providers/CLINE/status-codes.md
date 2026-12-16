# CLINE — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

TRANSIENT OVERLOAD (retry with exponential backoff, small attempt limit):
`429`, `500`, `502`, `503`, connection failures, and mid-stream `error` frames
that are transient in nature.
PERMANENT REJECTION (correct the request or credentials first): `400`, `401`,
`402`, `403`, `404`.

Cline publishes an HTTP-error table, a mid-stream error table, and a per-error
retry table (`/tmp/pdocs/cl-errors.md`, from `https://docs.cline.bot/api/errors`).
The dated unauthenticated probe `/tmp/probe-results.txt` (2026-12-14T05:25Z)
confirmed `GET /api/v1/models` → 200 (public catalogue) and
`POST /api/v1/chat/completions` → 401 with the re-authentication message below.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. A stream that fails after starting keeps `200`: mid-stream errors "appear as a chunk with `finish_reason: "error"`" — "Mid-stream errors do not produce an HTTP error code (the connection was already 200 OK)." | Info / Warning | "Always check `finish_reason` in your streaming handler"; a mid-stream `error` is retried as a full request when the code is transient. | `/tmp/pdocs/cl-errors.md` (Mid-Stream Errors WARNING) |
| `400` | Bad Request — "Malformed request body, missing required fields". | Error (PERMANENT REJECTION) | "Check your JSON syntax and required parameters"; the docs' retry table has no retry for 400. | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry — 400 absent from the retryable set) |
| `401` | Unauthorized — "Invalid or missing API key". Probe-confirmed verbatim body: `{"error":"Unauthorized: Please make sure you're using the latest version of Cline and re-authenticate your Cline account."}` with an `X-Request-Id` response header. | Error (PERMANENT REJECTION) | "Verify your API key in the `Authorization` header"; retry table says No — "Fix your API key". Account auth tokens can also go stale and need re-authentication. | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry); `/tmp/probe-results.txt` (2026-12-14); `/tmp/pdocs/cl-auth.md` |
| `402` | Payment Required — "Insufficient credits". | Error (PERMANENT REJECTION, account-scope) | "Add credits at [app.cline.bot](https://app.cline.bot)"; retry table says No — "Add credits". | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry) |
| `403` | Forbidden — "Key does not have access to this resource". | Error (PERMANENT REJECTION, account-scope) | "Check key permissions". | `/tmp/pdocs/cl-errors.md` (HTTP Errors) |
| `404` | Not Found — "Invalid endpoint or model ID". | Error (PERMANENT REJECTION, model-scope) | "Verify the URL and model ID format" (`provider/model-name`, e.g. `anthropic/claude-sonnet-4-6`). | `/tmp/pdocs/cl-errors.md` (HTTP Errors); `/tmp/pdocs/cl-models.md` (Model ID Format) |
| `429` | Too Many Requests — "Rate limit exceeded". | Error (TRANSIENT OVERLOAD) | "Wait and retry with exponential backoff"; the retry table says "Exponential backoff (start at 1s)". The general advice is to "Add delays between requests / Reduce the number of concurrent requests / Contact support if you need higher limits". | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry; Rate Limits) |
| `500` | Internal Server Error — "Server-side issue". | Error (TRANSIENT OVERLOAD) | "Retry after a short delay" — retry table: "Retry once after 1s". | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry) |
| `502` | Bad Gateway — "Upstream provider error". | Error (TRANSIENT OVERLOAD) | "Retry after a short delay" — retry table: "Retry up to 3 times with backoff". | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry) |
| `503` | Service Unavailable — "Service temporarily down". | Error (TRANSIENT OVERLOAD) | "Retry after a short delay" — retry table: "Retry up to 3 times with backoff". | `/tmp/pdocs/cl-errors.md` (HTTP Errors; When to Retry) |
| Mid-stream (no HTTP status; carried inside a 200 stream) | Chunk with `finish_reason: "error"` and an `error` object: codes `context_length_exceeded`, `content_filter`, `rate_limit`, `server_error`. | Warning (mixed — `rate_limit`/`server_error` are transient; `context_length_exceeded`/`content_filter` are request-side) | "Retry the full request for transient errors"; check `finish_reason` first because the HTTP status is already 200. | `/tmp/pdocs/cl-errors.md` (Mid-Stream Errors; When to Retry) |

## Not established

- **Whether `429` carries `Retry-After` or any `x-ratelimit-*` header.** The docs prescribe exponential backoff but never mention a header; no captured rate-limit response is on disk (the 2026-12-14 probe answered 401, not 429). Checked: `/tmp/pdocs/cl-errors.md` (whole page), `/tmp/probe-results.txt`.
- **Numeric rate limits** (RPM, concurrency, or quota sizes) for the standard API. The only published limit facts are qualitative: "standard rate limits can throttle heavy agentic workflows", ClinePass gives "2-5x the API rate limits", and the advice to reduce concurrency. Checked: `/tmp/pdocs/cl-errors.md` (Rate Limits), `/tmp/pdocs/cl-clinepass.md`.
- **Any status beyond the published table** (`408`, `409`, `413`, `422`, `504`, `529`). The catalogue enumerates only 400/401/402/403/404/429/500/502/503 plus mid-stream codes. Checked: `/tmp/pdocs/cl-errors.md`.
- **The exact status that answers when a ClinePass quota window (5-hour/weekly/monthly) is exhausted** — the quota is documented, its exhaustion response is not. Checked: `/tmp/pdocs/cl-clinepass.md` (Usage).
- **Whether free-model usage returns a distinct code on the API path** — free models are "not supported through the Cline API" at all, so no such code is documented. Checked: `/tmp/pdocs/cl-freemodels.md`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.