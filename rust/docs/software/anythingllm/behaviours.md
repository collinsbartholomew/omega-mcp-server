# AnythingLLM — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** AnythingLLM is a self-hosted Express server that also acts as an
outbound client of ~39 LLM providers. Both sides are recorded: its own timeout/retry
patches and request-body limits, and the config-resolution rules (env vars, per-provider
naming conventions, defaults, and the OpenAI-compatible escape hatch).

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Config format | Environment variables / `.env` — no file-based provider list; providers are managed in the UI and stored in the DB, while server-side (bootstrap) providers come from env | A writer sets env vars only; UI-managed providers cannot be written from a file | `rust/configs/software.40.md` row 37; `server/.env.example` |
| dotenv selection | `server/index.js` loads `.env.${NODE_ENV}` when `NODE_ENV === "development"`, otherwise plain `.env`; `server/utils/http/index.js` repeats the same pattern at import time | Two files decide the same values depending on NODE_ENV | `server/index.js:1-4`; `server/utils/http/index.js:1-4` |
| Body size limits | `FILE_LIMIT = "500mb"` for the main body parser, `EMBED_BODY_LIMIT = "1mb"` for embed routes. The comment states the 500 mb cap is deliberate: "body-parser buffers the body as one string, so this must stay under V8's max string length (~512MB) or the parse can never succeed" | A body over the limit never parses (not "rejected" — rejected at the V8 string limit) | `server/index.js:55-58` |
| HTTP logging | Request logging only when `NODE_ENV === "development"` **and** `ENABLE_HTTP_LOGGER` is truthy | No request log in production by default | `server/index.js:60-63`; `collector/.env.example` (`ENABLE_HTTP_LOGGER`, `ENABLE_HTTP_LOGGER_TIMESTAMPS`) |
| undici timeout patch | `patchSdkTimeouts()` raises undici's global dispatcher `headersTimeout`/`bodyTimeout` from the 5-minute default to **at least 10 minutes** (`DEFAULT_TIMEOUT_MS = 600_000`) so the transport does not kill connections before the SDK does | Default outbound timeout is 10 min, not 5 | `server/utils/boot/patchSdkTimeouts.js:4-6, 57-64` |
| Override for slow local models | `ANYTHINGLLM_FETCH_TIMEOUT` (ms) raises **both** the undici dispatcher and the SDK-level AbortController deadline; a non-positive/non-integer value logs a warning and keeps the 600 s default | Local models can get a longer deadline | `server/utils/boot/patchSdkTimeouts.js:3, 21-35, 57-62` |
| Invalid override warning | `ANYTHINGLLM_FETCH_TIMEOUT="<value>" is not a valid positive integer — using default 600000ms.` (cyan `[SDK Timeout Patch]` prefix) | A typo silently becomes the default | `server/utils/boot/patchSdkTimeouts.js:28-34` |
| SDK retry patch | `ANYTHINGLLM_MAX_RETRIES` seeds `optionsInput.maxRetries` once on the first `makeRequest` call so the SDK keeps its own count; default **`DEFAULT_MAX_RETRIES = 0`**. An invalid value warns and keeps 0 | Outbound SDK retries are **disabled by default** — the app retries, the SDK does not | `server/utils/boot/patchSdkTimeouts.js:5, 36-46, 88-106` |
| Invalid retry warning | `ANYTHINGLLM_MAX_RETRIES="<value>" is not a valid non-negative integer — using default 0.` | Same | `server/utils/boot/patchSdkTimeouts.js:40-46` |
| Patch scope | Only the `openai` and `@anthropic-ai/sdk` clients are patched; `buildRequest` gets `options.timeout` only when it is not already set | Other SDKs keep their own timeouts | `server/utils/boot/patchSdkTimeouts.js:70-115` |
| Patch timing | "Must be called before any provider module is required" — `index.js` calls it immediately after `dotenv` | Order matters: env → patch → providers | `server/utils/boot/patchSdkTimeouts.js:15-16`; `server/index.js:7` |
| undici unavailable | `undici not available — transport-level timeout not patched.` | Degrades to the SDK default | `server/utils/boot/patchSdkTimeouts.js:66-68` |
| SDK not installed | `SDK not installed` (silent catch) | Only the installed SDKs are patched | `server/utils/boot/patchSdkTimeouts.js:116-118` |
| Timeout log line | `undici global dispatcher — headersTimeout & bodyTimeout <N>s` and `<Label> SDK — timeout <N>s, maxRetries <N>` | Visible confirmation of the effective values | `server/utils/boot/patchSdkTimeouts.js:58-63, 110-114` |
| Collector port | `COLLECTOR_PORT` (default implied 8888, commented example) — "The server must use the same COLLECTOR_PORT value when running services separately" | Split deployments must agree on the port | `collector/.env.example:4` |
| Provider selection | `LLM_PROVIDER` selects one of ~39 provider modules; each module reads its own `<PREFIX>_API_KEY` / `<PREFIX>_LLM_MODEL_PREF` / token-limit env vars | A writer must follow the per-provider naming convention, not a shared one | `server/.env.example` (whole file), `server/utils/AiProviders/*/index.js` |
| Generic OpenAI escape hatch | `LLM_PROVIDER='generic-openai'` with `GENERIC_OPEN_AI_BASE_PATH`, `GENERIC_OPEN_AI_MODEL_PREF`, `GENERIC_OPEN_AI_MODEL_TOKEN_LIMIT`, `GENERIC_OPEN_AI_API_KEY` | This is the documented route to point AnythingLLM at an OpenAI-compatible endpoint | `server/.env.example:90-94`; `server/utils/AiProviders/genericOpenAi/index.js:28-53` |
| Custom headers | `GENERIC_OPEN_AI_CUSTOM_HEADERS="X-Custom-Auth:my-secret-key,X-Custom-Header:my-value"` — CSV `Name:value` pairs parsed by `parseCustomHeaders()` | Extra auth headers for a proxy | `server/.env.example:95`; `server/utils/AiProviders/genericOpenAi/index.js:34, 70-` |
| Max-token field name | `GENERIC_OPEN_AI_MODEL_MAX_TOKEN_KEY` overrides the request field for the output budget; defaults to `max_tokens` | Backends wanting `max_completion_tokens` are supported | `server/.env.example:96`; `server/utils/AiProviders/genericOpenAi/index.js:38-56` |
| Max tokens fallback | `GENERIC_OPEN_AI_MAX_TOKENS` parsed with `toValidNumber(..., 1024)`; a non-numeric value becomes 1024 | Silent default | `server/utils/AiProviders/genericOpenAi/index.js:45-47`; `server/utils/http/index.js:107-114` |
| Token-limit split | When set, the generic provider splits the prompt window into `history 15%`, `system 15%`, `user 70%` of the token limit | Routing of history vs system vs user content is a fixed proportion | `server/utils/AiProviders/genericOpenAi/index.js:55-58` |
| API-key scopes | `ApiKey.scopes = { full, chat, workspace, documents, openai, embeds, mcp, users, sso }`; `instanceWideScopes = ["mcp","users","sso"]`; a `scope` of `null` means full access; **unknown scopes are dropped**, and a list left with no known scope is an error (never read as full access) | Scope filtering is allow-list based with a strict fallback | `server/models/apiKeys.js:20-31, 34-37, 43-44, 52-64, 82-93` |
| Workspace limits | `scopeConfig` is JSON `{"workspaceIds":[1,2]}`; `null` means every workspace | A key can be narrowed to workspaces | `server/models/apiKeys.js:13` |
| Key generation | `ApiKey.getBySecret(bearerKey)` — the bearer token is a `secret` column on `api_keys`, not a hash-prefixed derivation visible in this module | n/a | `server/utils/middleware/validApiKey.js:22`; `server/models/apiKeys.js:9-14` |
| Auth model | Two distinct gates: `validApiKey` (bearer, `/api/v1/*`) and session/user auth (`multiUserMode(response)`) for UI routes | 401 vs 403 depends on which gate fails | `server/utils/http/index.js:42-66`; `server/endpoints/api/userManagement/index.js:49-52` |
| JWT | `makeJWT` signs with `JWT_SECRET`, default expiry `"30d"` (documented as customizable via docs.anythingllm.com/configuration) | Session lifetime default | `server/utils/http/index.js:31-34, 56-58`; `server/.env.example:2` |
| JWT failure | `Cannot create JWT as JWT_SECRET is unset.` | A thrown Error, not an HTTP status | Fix the env | `server/utils/http/index.js:56-58` |
| Body parsing robustness | `reqBody` accepts a JSON string or an object; `safeJsonParse` is used for nested fields; `toBoundedInt(value, fallback, {min,max})` returns the fallback for anything that is not a finite integer — "so bad input never reaches Prisma as NaN, where `take`/`skip` would throw" | Malformed pagination params silently clamp | `server/utils/http/index.js:11-14, 107-135` |
| URL validation | `isValidUrl` accepts only `http:` and `https:` protocols (returns false on any parse failure) | Other schemes are rejected before any outbound call | `server/utils/http/index.js:98-106` |
| HTML entity decoding | `decodeHtmlEntities` decodes `&#34; ' < > &` — used for the DMR response, which is HTML-entity encoded | Needed when reading progress percentages from Docker Model Runner | `server/utils/http/index.js:143-152` |
| OpenAI-compat "models" | `GET /v1/openai/models` maps each **workspace** to a model whose `id` is the workspace slug | A model id is a workspace slug, not an LLM name | `server/endpoints/api/openai/index.js:57-81` |
| Streaming | The chat-completions endpoint documents streaming support (`stream = false` destructured from the body) and the image endpoint aborts via `response.on("close", ...)` | Streaming is supported on the OpenAI-compat route | `server/endpoints/api/openai/index.js:117, 239-243` |
| Abort handling | Image generation: `const abortController = new AbortController(); response.on("close", () => abortController.abort());` then `if (isAbortError(e)) return response.end()` | A client disconnect ends the response with no body | `server/endpoints/api/openai/index.js:239-243, 285-286` |
| Boot ordering | `index.js` requires, in order: dotenv → `utils/logger` → `patchSdkTimeouts` → `modelPricing` (boots the model pricing cache refresh) → Express setup | The pricing cache refresh runs at boot | `server/index.js:1-9` |

## Not established

- Any per-request concurrency cap, request queue, or rate limiter in `server/`: none was
  found in `index.js`, `middleware/`, or the endpoints (only `httpLogger.js` exists in
  `middleware/`).
- Retry/backoff at the app level for chat calls: `ANYTHINGLLM_MAX_RETRIES` only seeds the
  SDK's own retry budget; no application-level retry loop was found.
- The collector's concurrency/worker behaviour was not read.
- Whether any streaming chunk-size or idle-timeout exists: no such setting was found in
  `server/.env.example` or the boot patch.