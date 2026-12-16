# LibreChat — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Config path resolution | `configPath = process.env.CONFIG_PATH \|\| defaultConfigPath` where the default is `<projectRoot>/librechat.yaml`; a path matching `/^https?:\/\//` is fetched with axios instead of read from disk (`isRemoteConfigPath`) | `CONFIG_PATH` relocates or remote-hosts the whole config | LibreChat `packages/api/src/app/loader.ts`, `api/server/services/Config/loadCustomConfig.js` |
| Startup vs reload | `mode` defaults to `'startup'` and can be `'reload'`: at startup a source failure logs once (error or info) and returns `null` (defaults); in reload mode every failure throws `ConfigReloadError` | A bad config never crashes the boot path (except invalid schema → exit 1), but never silently swaps live config | LibreChat `packages/api/src/app/loader.ts` (`failSourceLoad`) |
| Validation gate | `configSchema.strict().safeParse` — unknown keys are rejected; failure logs the full issue list and either exits (1), bypasses (`CONFIG_BYPASS_VALIDATION=true` → defaults), or throws (reload) | Strict schema: extra keys are fatal, not ignored | LibreChat `packages/api/src/app/loader.ts` |
| Special-cased keys before the generic error | `persistence`, `outputProtection`, `imageOutputType`, stt/tts `unrecognized_keys` each have their own error/warning first | The generic message is a fallback | LibreChat `packages/api/src/app/loader.ts` |
| Digest reporting | On success the parsed config is hashed to a 12-char digest (comments, formatting and key order excluded) and logged/`onLoad`-reported | Use the digest to detect a real change, not a re-save | LibreChat `packages/api/src/app/loader.ts` (`hashCustomConfig`) |
| Custom endpoint expansion | For each `endpoints.custom[]` entry `expandCustomEndpoint(endpoint)` runs after validation; the expanded copies are discarded (AppService serves them) — the config file stays as written | Models list is what the file says; expansion is per-request | LibreChat `packages/api/src/app/loader.ts` |
| Remote config fetch budget | `serviceRequestBudget()`: axios `timeout: 10 000` + `AbortSignal.timeout(10 000)`; also used for startup, auth refresh and email delivery where `timeouts` config can't reach | A slow config host kills the boot rather than degrading | LibreChat `packages/api/src/utils/timeouts.ts` |
| Outbound timeouts | `librechat.yaml` `timeouts` keys override defaults: `directoryMs` 30 s, `ragMs` 30 s, `ocrMs` 300 s, `actionsMs` 300 s, `moderationMs` 10 s, `titleMs` 180 s, `imageFetchMs` 30 s, `fileFetchMs` 300 s, `toolsMs` 60 s, `speechMs` 300 s, `imageGenerationMs` 300 s. Each request is bounded **both** as socket idle time and as wall-clock (a response that keeps trickling bytes is still cut) | Every outbound call has a declared budget; overruns are named errors, not hangs | LibreChat `packages/api/src/utils/timeouts.ts` (`DEFAULT_OUTBOUND_TIMEOUTS_MS`, `outboundRequestBudget`) |
| Code API 429 wait policy | `withCodeApiRateLimit` waits out 429s while a shared budget (`createCodeApiRateLimitBudget`, default `CODE_API_RATE_LIMIT_WAIT_DEFAULT_MS = 20 000`) covers the server's `Retry-After`; `Retry-After` header beats the `retry_after_seconds` body field; minimum enforced wait 1000 ms; zero-delay hints are clamped to avoid spinning; the wait is shared by every request of one operation | Multi-request operations (windowed reads, batch uploads) survive a limiter window closing mid-flight | LibreChat `packages/api/src/utils/code.ts` |
| Code API upload admission | Per-scope queue (`route` × `tenantId ?? 'legacy'` × `principalId`) with default concurrency 3 (`endpoints.agents.codeApiUploadConcurrency` overrides); a throttled bucket holds only its own slots; aborted callers leave the queue immediately; on failure the source is disposed | Uploads are serialized 3-at-a-time per user+route by default | LibreChat `packages/api/src/utils/code.ts` (`withCodeApiUploadSlot`, `withCodeApiUploadRecovery`) |
| Code API transport hygiene | Dedicated `http.Agent`/`https.Agent` with `keepAlive: false` for code-server requests (follow-redirects leaks `socket.destroy` as a timeout listener; tainted sockets re-entering the global pool kill unrelated requests after the idle timeout) | Keeps unrelated fetches alive | LibreChat `packages/api/src/utils/code.ts` |
| Message rate limits | Per-IP and per-user message buckets, 40/min each by default (`MESSAGE_IP_MAX`, `MESSAGE_USER_MAX`, `*_WINDOW` in minutes); violation is logged (score `MESSAGE_VIOLATION_SCORE`) before `denyRequest` | A chatty agent loop can hit 40/min/user long before a provider limit | LibreChat `packages/api/src/middleware/resourceLimiters.ts` |
| Tool-call rate limit | 1 per hour per user by default (`tool_call_limiter`, `window = 1/60` minutes), body `Too many tool call requests. Try again later` | Strong default constraint — likely to be raised in any real agentic deployment | LibreChat `packages/api/src/middleware/resourceLimiters.ts` |
| Agent run limits | `createAgentRateLimiter` per user and per API key (`AGENT_RUN_USER_MAX`/`AGENT_RUN_KEY_MAX`, window minutes default 1); 429 carries `Retry-After` and the configured JSON body; **no violation recorded** on the limit path | Agent runs are separately budgeted from messages | LibreChat `packages/api/src/agents/limits/rate.ts` |
| Agent run concurrency | `createAgentRunConcurrency` (`createRunSlots`, `AGENT_RUN_CONCURRENT_MAX`) with a lease (`AGENT_RUN_CONCURRENT_LEASE`); a failing slot store is logged, not fatal | Parallel cloud runs are slot-limited per account | LibreChat `api/server/middleware/limiters/messageLimiters.js` |
| Limiter store | Limiters use a shared store (`limiterCache`, Redis when `cacheConfig.USE_REDIS`) — must be built at startup, since express-rate-limit rejects limiters created while a request is being handled | Counters are cluster-wide with Redis | LibreChat `packages/api/src/agents/limits/rate.ts`, `api/server/middleware/limiters/messageLimiters.js` |
| Model validation | `MODEL_PATTERN = /^[a-zA-Z0-9][a-zA-Z0-9_.:/@+-]*$/`, `MAX_MODEL_STRING_LENGTH = 256`; endpoints with `userProvide` skip the model-list check entirely | User-provided endpoints route any model string | LibreChat `api/server/middleware/validateModel.js` |
| Violation scoring | `ILLEGAL_MODEL_REQ_SCORE` (default 1) and per-prefix `*_VIOLATION_SCORE` are logged with each violation (`ViolationTypes.*`) | Abuse scoring is config-driven | LibreChat `api/server/middleware/validateModel.js`, `packages/api/src/middleware/resourceLimiters.ts` |
| configPaths | `api/config/paths.js` fixes the on-disk layout: `uploads`, `client`, `dist`, `publicPath`, `imageOutput` (`client/public/images`), `structuredTools` (`app/clients/tools/structured`), `pluginManifest` (`app/clients/tools/manifest.json`) | Tool/artifact discovery is path-based, not config-based | LibreChat `api/config/paths.js` |
| Custom config hook | `loadCustomConfig.js` wires the loader with `loadYaml`, the default `<repoRoot>/librechat.yaml`, secret-redaction (`redactConfigSecretMaps`) and `recordLoadedConfig` on load | Secrets in librechat.yaml are redacted before logging | LibreChat `api/server/services/Config/loadCustomConfig.js` |

## Not established

- **Session/state handling** (conversation persistence, temporary conversations,
  `announceErrorTurn`/`stampConvoLastResponse` bookkeeping) — the files were
  located but the semantics were not traced.
- **Streaming behaviour of the main chat route** (SSE frame shapes, `final`/`error`
  message flags) — `sendError`'s emitted shape is listed in messages.md as
  unestablished.
- **Concurrency of chat turns** (beyond agent-run slots and upload admission) —
  not found in the files read.