# LibreChat — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

All strings are verbatim from the source (JS template literals shown as written).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Missing/invalid YAML (startup, info) | `Custom config file missing or YAML format invalid.\n\nCheck out the latest config file guide for configurable options and features.\nhttps://www.librechat.ai/docs/configuration/librechat_yaml\n\n` | No (or empty) librechat.yaml | Boot proceeds with defaults | LibreChat `packages/api/src/app/loader.ts` |
| YAML load error object | `Config file YAML format is invalid:` (with the error object logged) | `loadYaml` returned an Error-shaped value | Fix the YAML | LibreChat `packages/api/src/app/loader.ts` |
| YAML parse failure | `Failed to parse the YAML config from {configPath}` | String content could not be parsed (remote config path) | Fix the remote file | LibreChat `packages/api/src/app/loader.ts` |
| Invalid config | `Invalid custom config file at {configPath}:\n{JSON.stringify(result.error, null, 2)}` | Zod strict() rejected the config | Read the issues in the message | LibreChat `packages/api/src/app/loader.ts` |
| Invalid config (fatal) | `Exiting due to invalid configuration. Set CONFIG_BYPASS_VALIDATION=true to bypass this check.` | The process is about to `process.exit(1)` | Set the env var or fix the YAML | LibreChat `packages/api/src/app/loader.ts` |
| Bypass enabled | `CONFIG_BYPASS_VALIDATION is enabled. Continuing with default configuration despite validation errors.` (warn) | Boot continues on defaults despite errors | Fix the config anyway | LibreChat `packages/api/src/app/loader.ts` |
| Remote fetch failure | `Failed to fetch the remote config file from {configPath}` (non-timeout) | axios GET failed | Fix the URL/network | LibreChat `packages/api/src/app/loader.ts` |
| Remote fetch timeout | `Timed out fetching the remote config file from {configPath}` | `SERVICE_REQUEST_TIMEOUT_MS` = 10 s elapsed | Raise availability of the config host; boot refuses to default | LibreChat `packages/api/src/app/loader.ts`, `packages/api/src/utils/timeouts.ts` |
| imageOutputType | `\nPlease specify a correct \`imageOutputType\` value (case-sensitive).\n\nThe available options are:\n- jpeg\n- png\n- webp\n\nRefer to the latest config file guide for more information:\nhttps://www.librechat.ai/docs/configuration/librechat_yaml` | Wrong image output type | Use one of the three | LibreChat `packages/api/src/app/loader.ts` |
| stt/tts migration | `\nThe Speech-to-text and Text-to-speech configuration format has recently changed.\nIf you're getting this error, please refer to the latest documentation:\n\nhttps://www.librechat.ai/docs/configuration/stt_tts` | stt/tts keys rejected | Migrate the section | LibreChat `packages/api/src/app/loader.ts` |
| Persistence invalid | `Invalid persistence configuration` · `Invalid configuration containing persistence selection` | `persistence` block failed its schema | Fix the block | LibreChat `packages/api/src/app/loader.ts` |
| Output protection | `Invalid configuration containing output protection` | `outputProtection` present and schema failed | Fix the block | LibreChat `packages/api/src/app/loader.ts` |
| Reload failure | `Failed to reload custom config from {configPath}` (wrapping any non-ConfigReloadError) | A live reload failed | Keep serving the previous config | LibreChat `packages/api/src/app/loader.ts` |
| Config loaded | `Custom config file loaded (digest: {digest})` (info, 12-char hash of the parsed config — comments/format/key order don't change it) | Successful load | Use the digest to detect real config changes | LibreChat `packages/api/src/app/loader.ts` (`hashCustomConfig`, `CONFIG_DIGEST_LENGTH = 12`) |
| Theme tokens | `interface.theme in {configPath} names tokens this version ignores:\n- {tokens}` | Unknown theme tokens (warn) | Remove stale tokens | LibreChat `packages/api/src/app/loader.ts` |
| Model validation | `Model not provided` · `Invalid model identifier` · `Models not loaded` · `Endpoint models not loaded` · `Illegal model request` | The five `handleError` texts of `validateModel` | See status-codes.md rows | LibreChat `api/server/middleware/validateModel.js` |
| Message limiter | Violation logged with type `MESSAGE_LIMIT` and details `{type, max, limiter, windowInMinutes, ...getRateLimitReset(...)}`, then `denyRequest` | Per-IP/user message budget hit | Back off | LibreChat `packages/api/src/middleware/resourceLimiters.ts` |
| Tool-call limiter | `Too many tool call requests. Try again later` (429 JSON) | 1/hour/user default | Wait | LibreChat `packages/api/src/middleware/resourceLimiters.ts` |
| Prompt-usage limiter | `Too many prompt usage requests. Try again later` | 30/min/user | Wait | LibreChat `packages/api/src/middleware/resourceLimiters.ts` |
| File limiters | `Too many file upload requests. Try again later` · `Too many file usage requests. Try again later` | Upload/usage budgets | Wait | LibreChat `packages/api/src/middleware/resourceLimiters.ts` |
| Fork/import/stt/tts/share | `Too many requests. Try again later` (fork) · `Too many conversation import requests. Try again later` · `Too many STT requests. Try again later` · `Too many TTS requests. Try again later` · `Too many shared link requests. Try again later` | Per-feature budgets | Wait | LibreChat `packages/api/src/middleware/resourceLimiters.ts` |
| Login limiters | `Too many login attempts, please try again after {minutes} minutes.` · `Too many accounts created, please try again after {minutes} minutes` · `Too many passkey attempts, please try again after {minutes} minutes.` | Auth budgets | Wait | LibreChat `packages/api/src/auth/rateLimits.ts` |
| Code API rate limit | `Code API rate limit reached while {label}{ (retry in {seconds}s)}.` (named error `CodeApiRateLimitError`, code `CODE_API_RATE_LIMITED`, status 429) | The shared wait budget ran out | Back off; the message names the operation | LibreChat `packages/api/src/utils/code.ts` (`codeApiRateLimitError`) |
| Upload admission | `Code API upload recovery requires an authenticated principal` · `Code API upload concurrency must be a positive integer (got {n})` | Misconfigured upload scope/concurrency | Fix config/authenticate | LibreChat `packages/api/src/utils/code.ts` |
| Aborted upload | `The operation was aborted` (when no signal reason) | Client aborted mid-upload | — | LibreChat `packages/api/src/utils/code.ts` (`abortReason`) |
| Outbound timeout | `Exceeded timeouts.{key} ({ms} ms); raise it in librechat.yaml if this upstream is legitimately slow` — carried by the error config (`timeoutErrorMessage`) for keys `directoryMs` (30 s), `ragMs` (30 s), `ocrMs` (300 s), `actionsMs` (300 s), `moderationMs` (10 s), `titleMs` (180 s), `imageFetchMs` (30 s), `fileFetchMs` (300 s), `toolsMs` (60 s), `speechMs` (300 s), `imageGenerationMs` (300 s); overruns surface as `OutboundTimeoutError` | A per-call budget ran out (idle socket or wall-clock deadline — a trickling response is still cut) | Raise the corresponding `timeouts.<key>` in librechat.yaml | LibreChat `packages/api/src/utils/timeouts.ts` |

## Not established

- **The chat-stream error notice text** (what `sendError` in
  `api/server/middleware/error.js` writes into the SSE turn) — the message body it
  carries is composed by the caller; no fixed catalogue exists in the file.
- **Custom-endpoint provider errors** are passed through verbatim from the
  upstream provider; not rewritten by LibreChat.