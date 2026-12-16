# Continue — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** Continue (continuedev/continue @ `5522c6f`, 2026-07-20,
read 2026-12-14) — an IDE extension whose config/state lives under `~/.continue`
with `config.yaml` preferred over legacy `config.json`. "The original platform
documents it" here means the OSS repo itself (source comments, defaults, and the
docs at `docs/customize/deep-dives/configuration.mdx`), since there is no
runtime contract document.

## Config-resolution precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Global dir override | `CONTINUE_GLOBAL_DIR` overrides `~/.continue`; a relative value resolves against `process.cwd()`. Everything (config, sessions, indexes, logs) hangs off this one directory. | A writer must resolve the same override or it writes to the wrong place. | `core/util/paths.ts` (`CONTINUE_GLOBAL_DIR` IIFE: `path.isAbsolute(configPath) ? configPath : path.resolve(process.cwd(), configPath)`, else `path.join(os.homedir(), ".continue")`). |
| YAML over JSON | `getPrimaryConfigFilePath()` returns `config.yaml` when it exists, else `config.json`; `doLoadConfig` then takes the YAML branch when `overrideConfigYaml` is set, pre-read content exists, **or** the YAML file exists — otherwise the JSON branch. | YAML presence silently disables the JSON path. | `core/util/paths.ts` `getPrimaryConfigFilePath`; `core/config/profile/doLoadConfig.ts`. |
| config.yaml auto-creation | `getConfigYamlPath()` writes `YAML.stringify(defaultConfig)` when the file doesn't exist **and** no `config.json` exists, or when it exists but is empty; then `chmod 0600` on non-Windows. | A fresh install always has a valid YAML; an empty YAML is regenerated, not treated as fatal. | `core/util/paths.ts` `getConfigYamlPath` + `setConfigFilePermissions`. |
| Legacy edit routing | `editConfigFile` writes YAML if `config.yaml` exists, else `config.json`; non-object files are skipped with a console warning. | Programmatic edits never create a second source of truth. | `core/util/paths.ts` `editConfigFile`/`editConfigYaml`/`editConfigJson`. |
| Legacy `config.ts` | Compiled via esbuild to `~/.continue/out/config.js` (`getConfigJsPath`); scaffold files written on demand: `config.ts`, `types/core/index.d.ts` (the full `Types`), `package.json` (`continue-config`), `tsconfig.json` (module System, outFile `./out/config.js`). esbuild is no longer auto-installed (toast + opt-out if missing). | Advanced users can modify the JSON config programmatically; missing esbuild degrades to a warning, not a crash. | `core/util/paths.ts` `getConfigTsPath`/`getTsConfigPath`; `core/config/load.ts` (esbuild-missing branch); HEAD commit "docs: remove Sign in link (login flow retired)". |
| `.continuerc.json` (workspace) | One per workspace root, discovered by listing the workspace dir for entries ending `.continuerc.json` (files and symlinks), parsed as JSONC, merged over the base config via `mergeJson(config, workspaceConfig, workspaceConfig.mergeBehavior, …)`. Default merge behavior is `"merge"`; `"overwrite"` replaces whole top-level properties. Discovery failure is swallowed (`console.debug("Failed to load workspace configs: …")`, returns `[]`). | Workspace files can be merged or wholesale-replacing; a broken workspace config is invisible, not fatal. | `core/config/json/loadRcConfigs.ts`; docs `docs/customize/deep-dives/configuration.mdx` §How to Use `.continuerc.json`. |
| Merge keys | Array merge is by identity: `models` by `title`, `contextProviders` by `name` (plus `params.url` when both are `http`), `slashCommands` and `customCommands` by `name`. | Two blocks with the same key collapse to one — a writer must not emit duplicate titles. | `core/config/load.ts` (`configMergeKeys`). |
| Remote (hub) config | When `ideSettings.remoteConfigServerUrl` is set, the cached copy at `~/.continue/.configs/<hostname>/config.json` is merged over the local config; parse failure logs `Error loading remote config:` and keeps the local config. Keyed by URL hostname; an unparseable URL lands in directory `None`. | Remote config is a local-file overlay, not a live fetch, at load time. | `core/config/load.ts`; `core/util/paths.ts` `getPathToRemoteConfig`/`getConfigJsonPathForRemote`. |
| Env interpolation (JSON) | A `config.json` `env` array lists variable names; every `"VAR"` occurrence in the raw file text is string-replaced with `process.env` merged over `~/.continue/.env` before the second JSONC parse. | Secrets can be injected without editing values; interpolation is textual, so it also hits keys/comments. | `core/config/load.ts` `resolveSerializedConfig`; `core/util/paths.ts` `getContinueDotEnv` (dotenv-parsed `~/.continue/.env`). |
| dotenv at import | `core/util/paths.ts` calls `dotenv.config()` at module load (loads `.env` from the process CWD, in addition to the explicit `~/.continue/.env` reads). | Launch directory can leak env vars into the extension process — relevant for reproducibility. | `core/util/paths.ts` (top-level `dotenv.config()`). |
| Platform gate (Linux) | On Linux, if `isSupportedLanceDbCpuTargetForLinux(ide)` is false, `config.disableIndexing` is forced to `true` after merges. | Indexing silently disables on unsupported CPU targets — routing to embeddings providers will not happen. | `core/config/load.ts` (`if (os.platform() === "linux" && !isSupportedLanceDbCpuTargetForLinux(ide))`). |
| Telemetry default | `allowAnonymousTelemetry` defaults to `true` when undefined. | Privacy-relevant default; a writer that omits the key enables telemetry. | `core/config/load.ts`. |
| Reload cascade | `ConfigHandler.cascadeInit` → load profiles → pick profile (persisted per workspace in GlobalContext key `lastSelectedProfileForWorkspace`, workspace id = workspace dirs joined with `&`) → `reloadConfig`, which clears non-current profiles' configs, merges injected errors, notifies listeners, and logs. `updateIdeSettings` aborts the in-flight cascade first (`abortCascade`). | Config reload is abortable and last-write-wins; listeners see one atomic `ConfigResult`. | `core/config/ConfigHandler.ts`. |
| File-watch UX | When the active config file changes on disk, the IDE toasts `Config updated` with `Don't show again` (persisted in GlobalContext `showConfigUpdateToast`). | Editing the YAML is a supported workflow — the extension hot-reloads. | `core/core.ts`; docs `configuration.mdx` ("When you save a config file from the IDE, Continue will automatically refresh…"). |
| IDE-level JSON schemas | The extension contributes three VS Code JSON validations: `**/.continue*/config.json` → `config_schema.json`, `.continuerc.json` → `continue_rc_schema.json`, `**/config.yaml` → `config-yaml-schema.json`. The latter two are build-generated (zod → `config-yaml-schema.json` via `packages/config-yaml/src/scripts/generateJsonSchema.ts`, copied by `extensions/vscode/scripts/generate-copy-config.js`). | Editor squiggles come from generated artifacts, so a schema drift shows up as stale editor validation before it shows up at load. | `extensions/vscode/package.json` §contributes.jsonValidation; `extensions/vscode/scripts/generate-copy-config.js`; `extensions/vscode/src/activation/activate.ts` (copy list). |
| Rules and prompt files | At load: `.continuerules` files, markdown rules in `.continue/rules`, and cached codebase rules are unshifted onto `config.rules`; invokable rules convert to slash commands; v1 `.prompt` files still load as slash commands. | Multiple rule sources accumulate (no priority fallback). | `core/config/profile/doLoadConfig.ts` (`loadRules`); `core/config/getWorkspaceContinueRuleDotFiles.ts`; `core/promptFiles/getPromptFiles.ts`. |
| Selected models | `rectifySelectedModelsFromGlobalContext(newConfig, profileId)` re-applies the user's per-role model choice from GlobalContext on every load. | Per-profile model selection survives reloads and file edits. | `core/config/selectedModels.ts`; `core/config/profile/doLoadConfig.ts`. |

## Malformed-config behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Fatal vs non-fatal | Any `fatal: true` validation error short-circuits the load (`config: undefined`, `configLoadInterrupted: true`) — for both the JSON and YAML paths. Non-fatal errors accumulate and are surfaced together. | There is no partial config; callers must check `configLoadInterrupted` before use. | `core/config/load.ts`; `core/config/yaml/loadYaml.ts`; `packages/config-yaml/src/validation.ts`. |
| Parse throws | Bad YAML/JSONC surfaces as thrown `Failed to parse config: …` / `Failed to parse config.json: …` — aborting that config source entirely. | Fix syntax before anything else; no fallback to defaults. | `packages/config-yaml/src/load/unroll.ts`; `core/config/load.ts`. |
| Empty YAML | An empty (whitespace-only) `config.yaml` is rewritten from `defaultConfig` rather than failing. | Self-healing. | `core/util/paths.ts` `getConfigYamlPath` (`isEmpty` check). |
| Non-object config files | Editing a YAML/JSON config that parses to a non-object is skipped with `config.yaml is not a valid object` / `config.json is not a valid object`. | Edits are dropped, not applied. | `core/util/paths.ts` `editConfigYaml`/`editConfigJson`. |
| Block-level failures | One bad block throws `Failed to parse block: …`; local-block unrolling collects errors into the same `ConfigValidationError[]` list instead of aborting siblings. | Blocks fail independently. | `packages/config-yaml/src/load/unroll.ts` `parseBlock`; `core/config/yaml/loadYaml.ts` (`unrollLocalYamlBlocks`). |
| Duplicate detection | `BlockDuplicationDetector` tracks identifiers per block type (`rules`, `context`, and each `BLOCK_TYPES` entry) while injecting local blocks. | Duplicate local blocks are detected during injection — dedupe before writing. | `packages/config-yaml/src/load/blockDuplicationDetector.ts`. |
| Profile-selection drift | `setSelectedProfileId` throws `Profile ${id} not found` if the persisted ID vanished; `cascadeInit` falls back to `profiles[0]` when the persisted selection no longer matches. | Stale persisted selections self-heal to the first profile. | `core/config/ConfigHandler.ts`. |
| MCP errors as config errors | Every connected MCP server's `errors[]` is pushed into the config-load errors as `fatal: false`; only `status === "connected"` servers contribute tools/slash commands/submenus. | A broken MCP server degrades the config, never blocks it. | `core/config/profile/doLoadConfig.ts`. |

## Timeouts and concurrency

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Local-server probes | Ollama and Lemonade health/install checks use `AbortSignal.timeout(3000)` — a 3-second ceiling. | A hung local server fails fast into the "may not be running" error class. | `core/util/ollamaHelper.ts`; `core/util/lemonadeHelper.ts`. |
| Provider fetch retry envelope | `BaseLLM.fetch` wraps every provider call in `withExponentialBackoff(fn, 5, 0.5)` — 5 tries, 0.5 s initial delay, doubling when no `Retry-After`. | Provider calls can take ~15 s of pure backoff before surfacing. | `core/llm/index.ts` (fetch return); `core/util/withExponentialBackoff.ts`. |
| LLM retry schedule | `withLLMRetry`: 5 attempts, 2 s base, 90 s max (Bedrock capacity can need 59+ s), jitter 0.4. | Long AWS capacity waits are expected, not errors. | `core/llm/utils/retry.ts` (`withLLMRetry`). |
| Header-aware delay | When the error carries headers, the delay comes from `retry-after` / `x-ratelimit-reset` / `ratelimit-reset` (seconds or HTTP-date), ±5% jitter, hard-capped at `maxDelay`. | The provider's clock wins over local backoff. | `core/llm/utils/retry.ts` `calculateDelay`. |
| Autocomplete debounce | `AutocompleteDebouncer.delayAndShouldDebounce(delay)` assigns each request a UUID, clears the prior timeout, and resolves `true` (debounce) if a newer request arrived; per-request `AbortController`s are keyed by `completionId`. | Only the newest completion runs; aborts are deliberate. | `core/autocomplete/util/AutocompleteDebouncer.ts`; `extensions/vscode/src/autocomplete/completionProvider.ts` (`loggingService.createAbortController`, `token.aborted` checks). |
| Abort semantics | Abort errors are never retried (`isAbortError` → false in `shouldRetry`), abort logging is suppressed (`console.debug` guard), and HTTP 499 is passed through as a normal response. | User cancellation is a clean stop, not an error path. | `core/llm/utils/retry.ts`; `core/llm/index.ts`. |
| MCP singleton | One `MCPManagerSingleton` process-wide; statuses (`disabled`/`connecting`/`connected`/`error`/`authenticating`/`not-connected`) are sampled at config load. | MCP state is shared across profiles; a bad server doesn't block others. | `core/context/mcp/MCPManagerSingleton.ts`; `core/index.d.ts` (`MCPConnectionStatus`). |
| Model auto-detect fan-out | `AUTODETECT` models trigger `llm.listModels()` and construct one LLM per discovered name inside `Promise.all`; failures log `Error listing models:` and skip that provider. | Discovery is parallel and fault-isolated. | `core/config/load.ts` (`intermediateToFinalConfig`). |
| Config cascade abort | `abortCascade()` cancels the in-flight cascade (e.g. on IDE-settings change) and immediately installs a fresh controller. | A settings change supersedes the previous load rather than racing it. | `core/config/ConfigHandler.ts`. |

## Missing / invalid key behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Unicode keys/headers | A non-ASCII `apiKey` or request-header key/value in YAML is **fatal** (`fatal: true`). | Fix the key; nothing loads until then. | `packages/config-yaml/src/validation.ts`. |
| Secret locations | Secrets resolve in a typed order — user → package → org → on-prem proxy/models add-on — else `SecretType.NotFound`; env sources are distinguishable (`local_env:` from `~/.continue/.env`, `process_env:`). | A missing secret is a typed, reportable state, not a silent empty string. | `packages/config-yaml/src/interfaces/SecretResult.ts`. |
| Provider-specific key errors | 401s are remapped per host (Mistral↔Codestral), CometAPI has typed `AUTHENTICATION_ERROR`(401)/`QUOTA_EXCEEDED`(429) classes, and local-server connection failures branch on install-state. | Never treat all 401s alike; the host decides the message. | `core/llm/index.ts` `parseError`; `core/llm/llms/CometAPI.ts`. |
| Hub login retired | HEAD commit (2026-07-20): "docs: remove Sign in link (login flow retired)" — the Continue Hub login flow is gone from the extension. | Hub-secret resolution paths (`SecretType.User/Organization`) have no new credentials entering them; local/env secrets carry the load. | repo HEAD `5522c6f`. |

## Rate-limit behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Retry classes | 429 (including body-embedded `"code": 429` for Gemini/VertexAI), 5xx, `ENOTFOUND`/`ECONNRESET`/`ECONNREFUSED`/`ETIMEDOUT`, AWS retryable names (`ThrottlingException`, `ServiceUnavailableException`, `InternalServerError`, `RequestTimeout`, `ModelNotReadyException`, `ModelTimeoutException`, `ResourceNotFoundException`), timeouts, `overloaded`, `malformed json` — all retried; other 4xx and aborts are not. | The classification is per-error, not per-status alone. | `core/llm/utils/retry.ts` `defaultShouldRetry`. |
| Backoff schedule | 3 attempts (1 s base, 30 s cap, 0.3 jitter) for generic; 5 attempts (2 s, 90 s, 0.4) for LLM paths; the `BaseLLM.fetch` envelope is 5 tries from 0.5 s. | Multiple nested schedules apply — a single provider call can be retried by both layers. | `core/llm/utils/retry.ts`; `core/llm/index.ts`. |
| `Retry-After` | Honoured (seconds or HTTP-date) before exponential fallback, ±5% jitter, capped at `maxDelay`. | Respect the upstream reset time. | `core/llm/utils/retry.ts` `calculateDelay`. |
| 429 logging | `Hit rate limit. Retrying in ${delay} seconds (attempt ${n})` is logged on each rate-limit retry. | Recognition token for rate-limit pauses in logs. | `core/util/withExponentialBackoff.ts`. |
| 499 pass-through | Status 499 (client cancellation) returns as a normal response from the fetch override — not an error, not retried. | Don't classify 499 as a provider failure. | `core/llm/index.ts` `fetch`. |
| No quota-aware model switch | Unlike Copilot CLI's `continueOnAutoMode`, Continue has no auto model-switch on rate limit; retries then surface the error. | A limit ends the turn with the error text from `messages.md`. | verified absence: grep of `core/llm` + `packages` for rate-limit switch logic finds only the retry paths above. |

## Streaming behaviour

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Default on | `stream` defaults to `true` in the schema; the schema description notes it is "Currently only respected by the 'anthropic' provider. Otherwise will always stream." | Every non-Anthropic provider streams regardless of the flag. | `extensions/vscode/config_schema.json` (`BaseCompletionOptions.stream`, default true, description). |
| Stream-retry | The retry decorator wraps async generators: a mid-stream failure creates a fresh generator and continues yielding (the consumer sees one logical stream). | Streamed output can silently restart after a transient failure. | `core/llm/utils/retry.ts` (`createRetryableAsyncGenerator`, `isAsyncGenerator` branch). |
| Abort during stream | Aborts are not retried; generator consumers check `token.aborted` (autocomplete skips post-processing when aborted). | Clean cancellation without retry storms. | `core/llm/utils/retry.ts`; `extensions/vscode/src/autocomplete/completionProvider.ts`. |
| Reusable generators | `core/autocomplete/generation/{GeneratorReuseManager,ListenableGenerator}.ts` manage shared/multicast generators for completions. | Completions are multicast to listeners rather than re-fetched. | same files. |
| Prompt logging | Every LLM interaction is formatted by `LLMLogFormatter` into `~/.continue/logs/prompt.log` (opened as a write stream at binary startup). | Full request/response audit on disk. | `binary/src/index.ts`; `core/llm/logFormatter.ts`. |

## Session and state handling

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Global state files | `~/.continue/sessions/sessions.json` (list; created as `[]` if missing), `~/.continue/sessions/<sessionId>.json`, `~/.continue/index/globalContext.json` (GlobalContext), `~/.continue/sharedConfig.json` (shared config, migrated on load), `~/.continue/.migrations/<id>` markers, `~/.continue/.diffs/`, `~/.continue/logs/{core.log,prompt.log}`. | All durable state is flat files under one directory — a writer must create parents the same way. | `core/util/paths.ts` (all getters create directories on demand). |
| Index artifacts | `~/.continue/index/`: `index.sqlite`, `lancedb/`, `docs.sqlite`, `autocompleteCache.sqlite`; `~/.continue/.utils/` holds `repo_map.txt`, the `esbuild` binary, and `.chromium-browser-snapshots`. | Indexing state is per-install, not per-workspace. | same. |
| Config-folder indexing guard | `getContinueRcPath()` writes `~/.continue/.continuerc.json` = `{"disableIndexing": true}` (created on demand) to stop the indexer from recursing into the config folder. | A side-effect file a fixture set must expect. | `core/util/paths.ts`. |
| Telemetry events | Per-event JSONL under `~/.continue/dev_data/<schema>/<event>.jsonl` (`tokensGenerated`, `chat`, `chatFeedback`, `quickEdit`, `autocomplete`); legacy V1 files are moved into the `0.1.0` schema folder once. | Event schemas are versioned directories; the migration runs at most once per file. | `core/util/paths.ts` (`migrateV1DevDataFiles`, `getDevDataFilePath`). |
| Config migrations | `migrate(id, cb)` writes a marker file, runs the callback, and on failure logs `Migration … failed` — the marker still exists, so it never reruns. | Migrations are once-only and fail-silent. | `core/util/paths.ts` `migrate`; `core/config/profile/doLoadConfig.ts` (`migrateJsonSharedConfig`). |
| IDE integration | IPC messenger in production; `CONTINUE_DEVELOPMENT=true` switches the core binary to a TCP messenger (`[binary] Waiting for connection`). | Dev vs prod transports differ; a harness reproducing the binary must speak the right one. | `binary/src/index.ts`. |
| CORS proxy | Express proxy on `65433`, target taken from the `x-continue-url` header, CORS headers stripped from the upstream response and re-added by middleware. | Browser-originated provider calls route through this port; bind failure is silent. | `extensions/vscode/src/activation/proxy.ts`. |
| Deprecation notices | Provider `deprecationMessage`s toast once per provider title (deduped via GlobalContext `shownDeprecatedProviderWarnings`). | Repeated loads don't nag. | `core/config/profile/doLoadConfig.ts`. |

## Not established

- **VS Code settings (`continuedev.continue.*` keys) and their precedence vs
  config.yaml.** The extension contributes many `contributes.configuration`
  keys; their interaction with `config.yaml` was not traced.
- **JetBrains behaviours** (`extensions/intellij`) — config path handling there
  was not inspected; the `getConfigYamlPath(ideType)` signature hints at
  per-IDE differences that remain unverified.
- **Indexing concurrency limits** (how many codebase/docs index jobs run at
  once): the batched loop in `CodebaseIndexer` collects per-batch warnings, but
  no worker-count constant was located.
- **Any documented `Retry-After` behaviour on the ide→core protocol** — the
  protocol is internal and undocumented.