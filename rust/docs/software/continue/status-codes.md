# Continue — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

## Interpretation used for this document

Continue (continuedev/continue, Apache-2.0) is primarily a VS Code/JetBrains
extension plus a headless core binary, so it has no CLI exit-code table published
anywhere. Four families of "own status" are used here, and each row says which
family it belongs to:

1. **`exit`** — process exit codes from Continue's two executables: the
   `config-yaml` package CLI and the headless `binary/` core.
2. **`enum`** — Continue's own error/state codes: `ConfigValidationError.fatal`,
   `ConfigResult.configLoadInterrupted`, `SecretType`, `MCPConnectionStatus`,
   `CometAPIError` codes, `LLMError`, and the message-level `FinishReason`-style
   statuses the agents core records.
3. **`http-serve`** — HTTP statuses Continue's own server surface returns: the
   VS Code extension's CORS proxy (Express, port 65433).
4. **`http-classify`** — HTTP statuses Continue reads while calling *providers*
   (`core/llm`): the 404/401 remaps, the 499 cancellation pass-through, and the
   retry classification (429/5xx/network/AWS/timeout/overloaded).
5. **`proto`** — status/op codes of the internal IDE↔core messenger protocol
   (`reportError`, `IndexResultType`, indexing progress statuses).

Repo paths are relative to a shallow clone of `github.com/continuedev/continue`
at `5522c6f` (2026-07-20, "docs: remove Sign in link (login flow retired)
(#13005)"), read 2026-12-14.

## `exit` — process exit codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `exit 0` | `packages/config-yaml` CLI: "✅ Config file is valid!" | Info | Treat the config as schema-valid. | `packages/config-yaml/src/cli.ts`: `console.log("✅ Config file is valid!"); process.exit(0)`. |
| `exit 1` | config-yaml CLI: no file path argument given. | Error | Pass the YAML file path; stderr says `Please provide a YAML file path`. | `packages/config-yaml/src/cli.ts`. |
| `exit 1` | config-yaml CLI: validation errors found. | Error | stderr prints `❌ Config file validation failed:` then one `- {message}` line per error; fix each. | `packages/config-yaml/src/cli.ts`. |
| `exit 1` | config-yaml CLI: the file could not be read/parsed at all (bad YAML, zod throw). | Error | stderr prints `Error processing file: {error.message}`; see the parse messages in `messages.md`. | `packages/config-yaml/src/cli.ts`. |
| `exit 1` | Headless core binary: startup failure (IPC/TCP messenger setup, core construction). | Error | The process writes `./error.log` with an ISO timestamp + the error, prints `Error: {e}`, then exits 1. A wrapper should read `error.log` — the log file, not stderr, is the durable record. | `binary/src/index.ts`: `catch (e) { fs.writeFileSync("./error.log", \`${new Date().toISOString()} ${e}\n\`); console.log("Error: ", e); process.exit(1); }`. |

## `enum` — error and state codes

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `fatal: true` (in `ConfigValidationError`) | A config error that aborts loading: `loadSerializedConfig` returns `config: undefined, configLoadInterrupted: true`, and `loadConfigYaml` does the same for YAML. | Error | No partial config is served — the IDE shows the errors and keeps the previous/empty state. Do not attempt model calls against a half-loaded config. | `core/config/load.ts` (`if (errors?.some((error) => error.fatal)) return { errors, config: undefined, configLoadInterrupted: true }`); `core/config/yaml/loadYaml.ts` (same pattern). |
| `fatal: false` | A warning that does **not** block loading (unicode API key is `fatal: true`, but contextLength/maxTokens proximity and autocomplete-model advice are `fatal: false`). | Warning | Config loads; surface the text but proceed. | `packages/config-yaml/src/validation.ts` (`fatal: false` rows); `core/config/validation.ts` (contextLength row). |
| `configLoadInterrupted: true` | Marker on `ConfigResult` meaning this load produced no usable config; `ConfigHandler.reloadConfig` propagates it and `loadConfig()` returns it to callers. | Error | Callers must check this flag before reading `config`; it is also set when there is no current profile at all. | `packages/config-yaml/src/validation.ts` (`ConfigResult`); `core/config/ConfigHandler.ts` `reloadConfig`/`loadConfig`. |
| `SecretType.NotFound` (`not_found`) | A secret referenced by a block was not found in user/package/org secrets, the on-prem proxy, or the models add-on. | Error | The block renders with the secret unresolved; fix the secret location. Enum values: `user`, `package`, `organization`, `not_found`, `models_add_on`, `local_env`, `process_env`. | `packages/config-yaml/src/interfaces/SecretResult.ts` (`SecretType` enum + `NotFoundSecretLocation`). |
| `SecretType.LocalEnv` / `ProcessEnv` | Secret resolved from `~/.continue/.env` or the process environment. | Info | These two env sources are distinguishable in the encoded location string (`local_env:NAME` / `process_env:NAME`). | same file, `encodeSecretLocation`. |
| `Invalid secret type: …` | `encodeSecretLocation`/`decodeSecretLocation` threw on an unknown type. | Error | Programmer error; not user-fixable. | same file (`throw new Error(\`Invalid secret type: …\`)`). |
| `MCPConnectionStatus` | Statuses of a configured MCP server: `"disabled"`, `"connecting"`, `"connected"`, `"error"`, `"authenticating"`, `"not-connected"` (the initial value). | Info/Error | Only `connected` servers contribute tools; every server's `errors[]` is merged into the config-load errors as `fatal: false`. | `core/index.d.ts` (`MCPConnectionStatus` union); `core/context/mcp/MCPConnection.ts:66` (`public status: MCPConnectionStatus = "not-connected"`); `core/config/profile/doLoadConfig.ts` (server errors pushed as non-fatal config errors). |
| `CometAPIError` codes | CometAPI provider's own error enum: `AUTHENTICATION_ERROR` (401) and `QUOTA_EXCEEDED` (429), with default messages `Invalid CometAPI API key` / `CometAPI quota exceeded`. | Error | Map to auth-failure vs quota classes; both extend `CometAPIError` with `name` set to the subclass name. | `core/llm/llms/CometAPI.ts` (`CometAPIAuthenticationError`, `CometAPIQuotaExceededError`). |
| `LLMError` | Any provider error surfaced to the indexing pipeline is wrapped in `LLMError` (carries the `llm` instance). | Error | `CodebaseIndexer` re-throws `LLMError` as *critical* (it aborts indexing) while other errors become per-index warnings; `handleIndexingError` sends it to the IDE via the `reportError` messenger request. | `core/llm/index.ts` (`export class LLMError`); `core/indexing/CodebaseIndexer.ts` (`cause instanceof LLMError` → `throw cause`; `handleIndexingError` → `this.messenger.request("reportError", e)`). |
| `InteractionStatus` | `"in_progress" | "success" | "error" | "cancelled"` — the terminal status stamps Continue's own protocol on an interaction. | Info | A harness reading the core protocol should switch on this string. | `core/llm/index.ts` (`type InteractionStatus`). |
| `TEIEmbedError` | Hugging Face Text-Embeddings-Inference provider's error class. | Error | Embeddings-path failures are typed separately from chat errors. | `core/llm/llms/HuggingFaceTEI.ts:104`. |

## `http-serve` — the extension's own HTTP surface

The VS Code extension starts an Express CORS proxy so browser/webview code can
call third-party APIs without CORS failures. It forwards the upstream status
verbatim; a proxy-level failure answers 500.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| upstream status (forwarded) | Every response from the URL in the `x-continue-url` request header is forwarded with its own status code (`res.status(response.statusCode \|\| 500)`), minus the upstream `Access-Control-Allow-Origin` header (the `cors()` middleware supplies its own). | Info | Read the status as the *upstream's* — this proxy is transparent. | `extensions/vscode/src/activation/proxy.ts`. |
| `500 Internal Server Error` | The proxy's own outbound request errored (DNS, connection, TLS). | Error | `console.error(error)` then `res.sendStatus(500)` — a 500 here means "the proxy could not reach the target", not "the target said 500". Distinguish by checking whether `x-continue-url` resolved. | `extensions/vscode/src/activation/proxy.ts` (`proxy.on("error", …)`). |
| (listen error) | `app.listen(65433)` failing — e.g. the port is already bound (a second Continue window). | Warning | The error handler is deliberately silent (`server.on("error", …)` with the body commented out): the proxy just doesn't start. Treat CORS-dependent webview features as unavailable. | `extensions/vscode/src/activation/proxy.ts` (`const PROXY_PORT = 65433`; `startProxy`). |

## `http-classify` — statuses Continue reads from providers

`BaseLLM.fetch` maps non-OK responses through `parseError` before throwing, and
the retry decorators classify the result. These decide rejection vs. limit vs.
retry.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `404` (host without `/v1`, model pattern matched, Ollama) | Model not found on an Ollama-shaped endpoint: `The model "<name>" was not found. To download it, run \`ollama run <name>\`.` | Error | Install the model; no retry. Matched via the regex `/model '(.*)' not found/` **and** `resp.url.match("127.0.0.1:11434")`. | `core/llm/index.ts` `parseError`. |
| `404` (no `/v1`, body mentions `/api/chat`) | Old Ollama without `/api/chat`. | Error | `The /api/chat endpoint was not found. This may mean that you are using an older version of Ollama that does not support /api/chat. Upgrading to the latest version will solve the issue.` | same. |
| `404` (any other non-`/v1` URL) | Almost always a wrong `apiBase`. | Error | `This may mean that you forgot to add '/v1' to the end of your 'apiBase' in config.json.` | same. |
| `404` on `api.openai.com` | Key has no credits / wrong project. | Error | `You may need to add pre-paid credits before using the OpenAI API.` | same. |
| `401` on `api.mistral.ai` vs `codestral.mistral.ai` | Key/endpoint mismatch, remapped into an actionable sentence naming the right `apiBase`. | Error | Two distinct messages: Codestral key on the Mistral API and vice versa (`You are using a Mistral API key, which is not compatible with the Codestral API. Please either obtain a Codestral API key, or use the Mistral API by setting 'apiBase' to 'https://api.mistral.ai/v1' in config.json.` and its mirror). | same. |
| `499` | Client-side cancellation. | Info | Returned to the caller **as a normal response** (`if (resp.status === 499) { return resp; }`) rather than converted into an error — never retry or re-map it. | `core/llm/index.ts` `fetch` override. |
| any other non-OK | Default mapping: `HTTP <status> <statusText> from <url>\n\n<body>`. | Error | The raw status survives in the message text; classification is left to the retry layer. | `core/llm/index.ts` `parseError` fallback. |

### Retry classification (which statuses become a retry)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `429` | Rate limit — retried. | Warning | `defaultShouldRetry` returns true for 429 (also for a body-embedded `"code": 429`, which is how Gemini/VertexAI signal it), and `withExponentialBackoff` sleeps `Retry-After` seconds (or 1s·2^attempt) before retrying, logging `Hit rate limit. Retrying in <delay> seconds (attempt <n>)`. | `core/llm/utils/retry.ts` (`defaultShouldRetry`, `calculateDelay`); `core/util/withExponentialBackoff.ts`. |
| `5xx` | Server errors — retried (`status >= 500 && status < 600`). | Warning | Same backoff path. | `core/llm/utils/retry.ts`. |
| other `4xx` | Client errors — **not** retried. | Error | Fail fast; fix the request. | same (`if (status >= 400 && status < 500) { return false; }`). |
| network errors | `ENOTFOUND`, `ECONNRESET`, `ECONNREFUSED`, `ETIMEDOUT` — retried. | Warning | Same path. | same. |
| timeouts / overloaded streams | `TimeoutError`, messages containing `timeout`/`TIMEOUT`, `overloaded`, or `malformed json` — retried. | Warning | Covers Anthropic-style `overloaded` and interrupted SSE streams. | same. |
| aborts | Abort-signal errors — never retried (`isAbortError` → false). | Info | User cancellation ends the call. | same; `core/util/isAbortError.ts`. |
| `Retry-After` / `x-ratelimit-reset` / `ratelimit-reset` headers | When present, the delay is parsed from the header (seconds or HTTP-date) instead of exponential backoff, jittered ±5% and hard-capped at `maxDelay`. | Warning | Honour the provider's own clock before your backoff table. | `core/llm/utils/retry.ts` `calculateDelay`. |
| defaults | `maxAttempts: 3`, `baseDelay: 1000ms`, `maxDelay: 30000ms`, `jitterFactor: 0.3`; `withLLMRetry()` uses `maxAttempts: 5`, `baseDelay: 2000`, `maxDelay: 90000`, `jitterFactor: 0.4`; `withExponentialBackoff` defaults `maxTries = 5`, `initialDelaySeconds = 1` and throws `Failed to make API call after <maxTries> retries` when exhausted. | Info | LLM calls get the longer schedule. | `core/llm/utils/retry.ts` (`DEFAULT_RETRY_OPTIONS`, `withLLMRetry`); `core/util/withExponentialBackoff.ts`. |

### `proto` — codes on the internal IDE↔core protocol

The extension and the core binary talk over a typed messenger (IPC in production,
TCP in development). Its "status" surface is the request/response table, not HTTP.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `reportError: [any, void]` | A one-way request the core sends to the IDE carrying an `LLMError` from the indexing pipeline. | Error | The IDE handler decides how to surface it (toast/log); a headless harness should log it. | `core/protocol/ide.ts:89`; `core/indexing/CodebaseIndexer.ts` `handleIndexingError` (`this.messenger.request("reportError", e)`). |
| `IndexResultType` | `compute` / `del` / `addTag` / `removeTag` / `updateLastUpdated` — the operations an index batch reports as complete. | Info | A session replay must apply the same op codes to reproduce index state. | `core/indexing/types.ts` (`IndexResultType`). |
| `IndexingProgressUpdate.status: "failed"` | An indexing pass threw; the update carries `desc: "Indexing failed: <err>"`, `status: "failed"`, and minimal stack info. | Error | Other indexes continue; only `LLMError` causes abort. | `core/indexing/CodebaseIndexer.ts` (`errorToProgressUpdate`, fallback update). |

## Not established

- **A published exit-code table for the IDE extension.** VS Code extensions do
  not exit; the `exit` rows cover only the two Node executables. The JetBrains
  plugin's process model was not traced.
- **Continue's own HTTP API surface beyond the CORS proxy.** The extension's
  webviews talk to the core over the messaging protocol (`core/protocol`,
  IPC or TCP in development), not HTTP; the TCP messenger's wire errors were not
  transcribed.
- **Any rate-limit-specific error enum.** Unlike some clients, Continue has no
  `RateLimitError` class; 429 handling is the boolean/retry-path classification
  above (verified by grepping `core/` and `packages/` for `429`, `RateLimit`,
  `Retry-After` — the only hits are the files cited here).
- **JetBrains-side status surfaces** (`extensions/intellij`) were not inspected;
  all rows above come from `extensions/vscode`, `core/`, and `packages/`.