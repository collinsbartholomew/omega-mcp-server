# Cherry Studio — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal, template-level strings Cherry Studio's own code
emits — the Data API's default messages (`ERROR_MESSAGES`), the AI Core error codes and
their message templates, the API-gateway fallback string, and the provider-response reader's
fallback. Anything relayed verbatim from an upstream provider is the provider's message and
belongs in that provider's folder; only Cherry's *fallbacks and wrappers* are here.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 400 | `Bad request: Invalid request format or parameters` | `ErrorCode.BAD_REQUEST` default | Fix the request | `src/shared/data/api/errors.ts:152` |
| 400 | `Invalid operation: Operation not allowed in current state` | `ErrorCode.INVALID_OPERATION` default | Change the operation | `src/shared/data/api/errors.ts:153` |
| 401 | `Unauthorized: Authentication required` | `ErrorCode.UNAUTHORIZED` default | Authenticate | `src/shared/data/api/errors.ts:154` |
| 404 | `Not found: Requested resource does not exist` | `ErrorCode.NOT_FOUND` default | Fix the id | `src/shared/data/api/errors.ts:155` |
| 405 | `Method not allowed: HTTP method not supported for this endpoint` | `ErrorCode.METHOD_NOT_ALLOWED` default | Use the right method | `src/shared/data/api/errors.ts:156` |
| 409 | `Conflict: Resource already exists or conflicts with existing data` | `ErrorCode.CONFLICT` default | Rename / resolve | `src/shared/data/api/errors.ts:157` |
| 422 | `Validation error: Request data does not meet requirements` | `ErrorCode.VALIDATION_ERROR` default | Fix the named fields | `src/shared/data/api/errors.ts:158` |
| 429 | `Rate limit exceeded: Too many requests` | `ErrorCode.RATE_LIMIT_EXCEEDED` default | Back off | `src/shared/data/api/errors.ts:159` |
| 403 | `Permission denied: Insufficient permissions for this operation` | `ErrorCode.PERMISSION_DENIED` default | Fix permissions | `src/shared/data/api/errors.ts:160` |
| 500 | `Internal server error: An unexpected error occurred` | `ErrorCode.INTERNAL_SERVER_ERROR` default | Report | `src/shared/data/api/errors.ts:163` |
| 500 | `Database error: Failed to access or modify data` | `ErrorCode.DATABASE_ERROR` default | Check the DB | `src/shared/data/api/errors.ts:164` |
| 503 | `Service unavailable: The service is temporarily unavailable` | `ErrorCode.SERVICE_UNAVAILABLE` default | Retry later | `src/shared/data/api/errors.ts:165` |
| 504 | `Timeout: Request timed out waiting for response` | `ErrorCode.TIMEOUT` default | Retry later | `src/shared/data/api/errors.ts:166` |
| 500 | `Migration error: Failed to migrate data` | `ErrorCode.MIGRATION_ERROR` default | Report | `src/shared/data/api/errors.ts:168` |
| 423 | `Resource locked: Resource is currently locked by another operation` | `ErrorCode.RESOURCE_LOCKED` default | Retry after the lock clears | `src/shared/data/api/errors.ts:169` |
| 409 | `Concurrent modification: Resource was modified by another user` | `ErrorCode.CONCURRENT_MODIFICATION` default | Refresh and retry | `src/shared/data/api/errors.ts:170` |
| 409 | `Data inconsistent: Data integrity violation detected` | `ErrorCode.DATA_INCONSISTENT` default | Do not retry; repair | `src/shared/data/api/errors.ts:171` |
| internal | `Internal server error` | The client-facing message for an error with **no** HTTP status. `safeMessage`: provider errors (carrying a real status) surface their own message; unexpected internal errors are gated behind `isDev` so internal detail never ships in production | In production an internal failure reads exactly `Internal server error` | `src/main/features/apiGateway/errors.ts:109-113` |
| any | `HTTP <status>` | Fallback when a failed `Response` has an empty body — `fallback ?? \`HTTP ${response.status}\`` | Read the status | `src/main/ai/provider/custom/readErrorMessage.ts:12` |
| any | `<first 300 chars of body>` | Non-JSON, non-empty error body is truncated to 300 chars | Provider text is truncated | `src/main/ai/provider/custom/readErrorMessage.ts:22` |
| any | `''` (empty) | `readErrorMessage` returns `''` when `response.text()` rejects and no fallback was given — note the empty string, not a message | Treat empty as "no readable body" | `src/main/ai/provider/custom/readErrorMessage.ts:13-19` |
| — | `RECURSIVE_DEPTH_EXCEEDED` — `Maximum recursive depth (<maxDepth>) exceeded at depth <currentDepth>` | `RecursiveDepthError` | Reduce recursion | `packages/aiCore/src/core/errors/index.ts:44-53` |
| — | `MODEL_RESOLUTION_FAILED` — `Failed to resolve model: <modelId>` | `ModelResolutionError` (carries `modelId`, `providerId`) | Fix the model id | `packages/aiCore/src/core/errors/index.ts:60-66` |
| — | `PARAMETER_VALIDATION_FAILED` — `Invalid parameter '<paramName>': <reason>` | `ParameterValidationError` (carries the offending `value`) | Fix the parameter | `packages/aiCore/src/core/errors/index.ts:73-81` |
| — | `PLUGIN_EXECUTION_FAILED` — `Plugin '<pluginName>' failed in hook '<hookName>'` | `PluginExecutionError` | Fix the plugin | `packages/aiCore/src/core/errors/index.ts:88-100` |
| — | `PROVIDER_CONFIG_ERROR` — `Provider '<providerId>' configuration error: <reason>` | `ProviderConfigError` | Fix the provider config | `packages/aiCore/src/core/errors/index.ts:107-113` |
| — | `TEMPLATE_LOAD_FAILED` — `Failed to load template: <templateName>` | `TemplateLoadError` | Fix the template | `packages/aiCore/src/core/errors/index.ts:120-124` |
| — | `Failed to resolve image model: <modelId> for provider: <providerId>` / `Failed to resolve image model: <modelId>` | `ImageModelResolutionError` (the `for provider:` clause is omitted when `providerId` is falsy) | Fix the image model | `packages/aiCore/src/core/runtime/errors.ts:26-40` |
| — | `ImageGenerationError` (message is caller-supplied) | Base class for image-generation failures; carries `providerId`, `modelId`, `cause` | Read the message and cause | `packages/aiCore/src/core/runtime/errors.ts:8-24` |
| — | `Error parsing OpenAI-Compatible headers: <s> is not a valid JSON.` | `parseHeadersJSON` failure — Void/OpenAI-compatible header string is not JSON | Fix the headers string | *Not Cherry Studio* — see `rust/docs/software/void/messages.md` |
| Dev startup | `CS_DEV_USER_DATA_SUFFIX <value> must be a single path component (no path separator, drive colon, Windows-reserved character or trailing dot).` | `resolveDevUserDataSuffix()` **throws during startup** when the env var is not a single path component; blank values fall back to `Dev`, a value that would normalize onto the packaged dir aborts startup instead | Fix or unset the env var | `src/main/core/paths/constants.ts:40-56` |

## Not established

- User-facing i18n copy: the renderer's translated strings (`packages/chatbox-i18n`-style
  catalogues) were not read; Cherry Studio localises most UI text.
- `AiStreamManager.onError` / `processMessage` serialised-error text: the
  `SerializedError` plain-object shape (`statusCode`, `message`) is referenced by the
  gateway but its construction site was not read.
- Utility-process, miniApp, OAuth and binaryManager error messages were not read.