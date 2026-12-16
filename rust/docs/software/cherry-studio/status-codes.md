# Cherry Studio — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Cherry Studio is an Electron app with two distinct status surfaces,
both of which are recorded:

1. **The store it persists to** — providers/models live in **SQLite**
   (`user_provider` / `user_model` tables defined by
   `src/main/data/db/schemas/userProvider.ts` and `userModel.ts`), not in a config file.
   Its Data API (`src/shared/data/api/errors.ts`) defines a real
   **status-code enum with an HTTP-status map**, which is the closest thing the product has
   to a documented status table.
2. **The API Gateway it serves** — `src/main/features/apiGateway/errors.ts` maps an HTTP
   status to per-dialect error `type`/`code`/`status` strings (OpenAI, Anthropic, Google and
   Cherry REST envelopes), plus SSE error frames.

The provider-facing "status" the user sees is usually the upstream's own status relayed
through, which is why both surfaces are separated below.

## Data API error codes (`src/shared/data/api/errors.ts`)

`ErrorCode` enum → `ERROR_STATUS_MAP` → default message. The enum's own comments state the
intended "use when" for each.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `BAD_REQUEST` → **400** | "Malformed request syntax or invalid parameters" | Error | Fix the request | `src/shared/data/api/errors.ts:40-41, 128-129` |
| `INVALID_OPERATION` → **400** | "Operation is not valid in current state" — deleting a root message without cascade, a move that would create a cycle, or any business-rule violation that is not a validation error | Error | Change the operation | `src/shared/data/api/errors.ts:65-70, 130` |
| `UNAUTHORIZED` → **401** | "Authentication required or credentials invalid" | Error | Re-authenticate | `src/shared/data/api/errors.ts:44-45, 129` |
| `PERMISSION_DENIED` → **403** | "Authenticated but lacks required permissions" | Error | Fix permissions | `src/shared/data/api/errors.ts:60, 130` |
| `NOT_FOUND` → **404** | "Requested resource does not exist" | Error | Fix the id | `src/shared/data/api/errors.ts:48-49, 130` |
| `METHOD_NOT_ALLOWED` → **405** | "HTTP method not supported for this endpoint" | Error | Use the right method | `src/shared/data/api/errors.ts:52-53, 130` |
| `CONFLICT` → **409** | "Resource conflict, e.g. duplicate name or unique constraint violation" | Error | Rename / resolve the conflict | `src/shared/data/api/errors.ts:56-57, 131` |
| `CONCURRENT_MODIFICATION` → **409** | "Optimistic lock conflict, resource was modified after read" — multi-window editing the same topic, version mismatch on update, stale data | Error | Refresh and retry or notify the user | `src/shared/data/api/errors.ts:100-105, 141` |
| `DATA_INCONSISTENT` → **409** | "Data integrity violation or inconsistent state detected" — **not retryable**; "requires investigation or data repair" | Error | Do not retry; repair | `src/shared/data/api/errors.ts:106-113, 142` |
| `VALIDATION_ERROR` → **422** | "Request body fails validation rules" (carries `fieldErrors: Record<string, string[]>`) | Error | Fix the named fields | `src/shared/data/api/errors.ts:59, 131`; details type at 214-217 |
| `RESOURCE_LOCKED` → **423** | "Resource is temporarily locked by another operation" — a file being exported, a migration in progress, or a background-held resource. **Retryable: yes** | Warning | Retry after the lock clears | `src/shared/data/api/errors.ts:88-95, 143` |
| `RATE_LIMIT_EXCEEDED` → **429** | "Too many requests, retry after delay" | Warning | Back off | `src/shared/data/api/errors.ts:63, 131` |
| `INTERNAL_SERVER_ERROR` → **500** | "Unexpected server error" | Error | Report | `src/shared/data/api/errors.ts:77-78, 135` |
| `DATABASE_ERROR` → **500** | "Database operation failed (connection, query, constraint)" | Error | Check the DB | `src/shared/data/api/errors.ts:81-82, 136` |
| `MIGRATION_ERROR` → **500** | "Data migration process failed" | Error | Report; migration state is broken | `src/shared/data/api/errors.ts:85-86, 144` |
| `SERVICE_UNAVAILABLE` → **503** | "Service temporarily unavailable, retry later" | Warning | Retry later | `src/shared/data/api/errors.ts:73-74, 137` |
| `TIMEOUT` → **504** | "Request timed out waiting for response" | Error | Retry later | `src/shared/data/api/errors.ts:70-71, 138` |

## API Gateway: status → dialect error `type` / `code` / `status`

`src/main/features/apiGateway/errors.ts`. Three mappings exist and they deliberately differ
(Anthropic uses `api_error` for 5xx; OpenAI always emits both a `type` and a `code`).

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` or `403` | OpenAI envelope `type: "authentication_error"` / `code: "invalid_api_key"` for 401; Anthropic `type: "authentication_error"`; generic `typeForStatus` → `"authentication_error"`; Google `status: "UNAUTHENTICATED"` (401) / `"PERMISSION_DENIED"` (403) | Error | Fix the key; a retry with the same key fails | `src/main/features/apiGateway/errors.ts:18-26, 116-121, 145-148, 60-62` |
| `403` | OpenAI envelope `type: "forbidden_error"`, `code: "forbidden"` | Error | Fix permissions | `src/main/features/apiGateway/errors.ts:146-147` |
| `404` | OpenAI `type: "not_found_error"` / `code: "not_found"`; Anthropic `type: "not_found_error"`; Google `status: "NOT_FOUND"` | Error | Fix the id | `src/main/features/apiGateway/errors.ts:149, 23, 63` |
| `429` | OpenAI `type: "rate_limit_error"` / `code: "rate_limit_exceeded"`; Anthropic `type: "rate_limit_error"`; generic → `"rate_limit_error"`; Google `status: "RESOURCE_EXHAUSTED"` | Warning | Back off and retry | `src/main/features/apiGateway/errors.ts:150, 24, 64` |
| `>= 500` | OpenAI `type: "server_error"` / `code: "internal_error"`; **Anthropic `type: "api_error"`** (Anthropic's 5xx vocabulary); generic → `"server_error"` | Error | Retry with backoff | `src/main/features/apiGateway/errors.ts:151, 25, 116-121, 66` |
| `500` | Google `status: "INTERNAL"` | Error | Retry | `src/main/features/apiGateway/errors.ts:67-68` |
| `503` | Google `status: "UNAVAILABLE"` | Warning | Retry later | `src/main/features/apiGateway/errors.ts:69-70` |
| `504` | Google `status: "DEADLINE_EXCEEDED"` | Error | Retry later | `src/main/features/apiGateway/errors.ts:71-72` |
| `400` | Google `status: "INVALID_ARGUMENT"`; OpenAI falls to `type: "invalid_request_error"` / `code: "bad_request"` | Error | Fix the request | `src/main/features/apiGateway/errors.ts:61-62, 152-153` |
| other 4xx | Google `status: "INVALID_ARGUMENT"` (default branch), OpenAI `invalid_request_error` / `bad_request` | Error | Inspect | `src/main/features/apiGateway/errors.ts:74-75, 152-153` |
| other 5xx | Google `status: "INTERNAL"` (`status >= 500` default branch) | Error | Retry | `src/main/features/apiGateway/errors.ts:73-75` |
| no status at all | `statusCode = status ?? 500` — an error with no `status`/`statusCode` field becomes **500** | Error | Assume 500; the message is gated behind `isDev` for internal errors | `src/main/features/apiGateway/errors.ts:126-133, 162-166, 109-113` |
| `-32000` | `MCP_TRANSPORT_ERROR = -32000` — JSON-RPC 2.0 transport error frame, written with `id: null` (the SDK's own Streamable HTTP transport writes `id: null` for errors with no request to attribute them to) | Error | Match the JSON-RPC envelope, not an HTTP status | `src/main/features/apiGateway/errors.ts:39-50` |

## API Gateway SSE error frames

`buildStreamErrorFrame(outputFormat, error)` — the same envelopes as the HTTP handlers, per
dialect, so streaming and non-streaming shapes match.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `event: error\ndata: {"type":"error","error":{...}}` | Anthropic stream frame | Error | Parse the named `error` event | `src/main/features/apiGateway/errors.ts:186-189` |
| `data: {"error":{"code":N,"message":..,"status":..}}` (no named event) | Gemini stream frame — "Gemini SSE delivers a mid-stream error as a plain `data:` frame carrying the standard error envelope (no named event)" | Error | Do not require a named event for Gemini | `src/main/features/apiGateway/errors.ts:190-194` |
| `data: {"error":{...}}` | OpenAI chat stream frame | Error | Standard OpenAI shape | `src/main/features/apiGateway/errors.ts:199` |
| `event: error\ndata: {"type":"error","code":..,"message":..}` | OpenAI **Responses** stream frame — `type: 'error'` is the event discriminator here, "distinct from the OpenAI error `type`" carried inside the envelope | Error | Two different `type` meanings; do not conflate | `src/main/features/apiGateway/errors.ts:195-199` |

## Other status surfaces

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `HTTP <status>` | Fallback message from `readErrorMessage(response)` when a failed response body is empty; when a localized `fallback` is passed it is used verbatim | Error | Read the status; the string is `HTTP 429`, etc. | `src/main/ai/provider/custom/readErrorMessage.ts:12-19` |
| first 300 chars of a non-JSON body | `readErrorMessage` returns `text.slice(0, 300)` when the body is not JSON and non-empty | Error | Truncated provider text | `src/main/ai/provider/custom/readErrorMessage.ts:22` |
| `SQLITE_CONSTRAINT_UNIQUE` / `SQLITE_CONSTRAINT_FOREIGN_KEY` | SQLite constraint codes surfaced as `unique` / `foreign_key` in `SqliteConstraint`; the real `SqliteError` is found by walking the Drizzle `.cause` chain (max depth 5), because Drizzle's outer message is `Failed to run the query ...` | Error | Match on `kind`, not the outer Drizzle message; `columns`/`constraintName` are informational only | `src/main/data/db/sqliteErrors.ts:1-30, 55-70` |
| `persisted provider` fields | `user_provider.isEnabled` **defaults to `false`**; `user_model.isEnabled` defaults to `true`, `isHidden` and `isDeprecated` default to `false` | Info | A newly written provider row is disabled until enabled | `src/main/data/db/schemas/userProvider.ts:76`; `src/main/data/db/schemas/userModel.ts:94-100` |
| `user_model_custom_config_check` | SQLite CHECK: a fully custom model (`presetModelId IS NULL`) **must** have `name AND capabilities AND supportsStreaming` all non-null | Error | Supply all three for a custom model | `src/main/data/db/schemas/userModel.ts:113-117` |
| `user_model_provider_model_unique` | UNIQUE index on `(providerId, modelId)` | Error | One row per (provider, model) pair | `src/main/data/db/schemas/userModel.ts:118` |

## Not established

- Application process exit codes for the Electron app: no `process.exit`-code table was
  found in the main-process source read.
- `UtilityProcessError` / `remoteError` codes (`src/main/core/utilityProcess/`) and
  `src/main/features/miniApp/errors.ts`, `src/main/services/oauth/errors.ts`,
  `src/main/services/binaryManager/commandError.ts` were not read.
- The full `ErrorCode` retryability matrix: the file has an `isRetryable` concept and
  `DataApiErrorFactory`, but only the per-code comments/quoted defaults were transcribed.