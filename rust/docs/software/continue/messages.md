# Continue — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** Continue (continuedev/continue @ `5522c6f`, 2026-07-20,
read 2026-12-14) is an IDE extension + headless core, so its "messages" are
TypeScript string literals in `core/`, `packages/config-yaml/`, and
`extensions/vscode/`. Where a message is built with template interpolation, the
template is given verbatim with `${…}` placeholders. Message carriers are noted:
`console.error/warn/log`, the VS Code toast (`vscode.window.showErrorMessage` or
the abstracted `ide.showToast`), thrown `Error`s, and the config-error pipeline
(`ConfigValidationError.message`), which the IDE renders to the user.

## Config pipeline — `config.yaml` / blocks / registry

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| thrown (fatal) | `Failed to parse config: ${e.message}` — wrapper around a zod failure (`formatZodError`) or any YAML parse throw | The YAML is not schema-valid or not parseable at all. | Read the zod issue list after the prefix; the load is interrupted. | `packages/config-yaml/src/load/unroll.ts` `parseConfigYaml`. |
| thrown (fatal) | `Failed to parse config: ${formatZodError(e)}` (from `parseAssistantUnrolled`) | An *unrolled* assistant failed the schema. | Fix the offending block; note the console noise below. | `packages/config-yaml/src/load/unroll.ts` `parseAssistantUnrolled`. |
| console.error | `Failed to parse unrolled assistant: ${e.message}\n\n${configYaml}` | Same as above, with the whole offending YAML dumped to the log. | Use the log copy to locate the error; the thrown error only carries the zod text. | `packages/config-yaml/src/load/unroll.ts` `parseAssistantUnrolled` catch. |
| thrown (fatal) | `Failed to parse block: ${formatZodError(e)}` | A single block file (model/rule/prompt/…) failed its schema. | Fix that block; siblings still load. | `packages/config-yaml/src/load/unroll.ts` `parseBlock`. |
| thrown (fatal) | `Block ${packageIdentifierToShorthandSlug(id)} not found` | The registry returned no content for the referenced block. | Fix the `uses:` slug/path. | `packages/config-yaml/src/load/unroll.ts` (loadBlockFromRegistry path). |
| thrown (fatal) | `Missing required input(s) for block "${blockName}": ${missingInputNames.join(", ")}. Please provide these values in the "with" block.` | A templated block had unresolved `${{ inputs.* }}` variables. | Add the inputs under `with:` when using the block. | `packages/config-yaml/src/load/unroll.ts` (unresolved-inputs check). |
| thrown (fatal) | `Slug-based package resolution is not supported` | The local registry client was asked for a hub slug. | Use file-based blocks (`uriType: "file"`); hub slugs aren't resolved locally. | `packages/config-yaml/src/registryClient.ts` `getContent`. |
| thrown (fatal) | `Unknown package identifier type: ${uriType}` | A package identifier that is neither `file` nor `slug`. | Programmer error. | `packages/config-yaml/src/registryClient.ts`. |
| thrown (fatal) | `No rootPath provided for relative file path` | A relative block path with no registry root. | Make the path absolute or set the root. | `packages/config-yaml/src/registryClient.ts` `getContentFromFilePath`. |
| thrown (fatal) | `Error loading local assistants${e instanceof Error ? ":\n" + e.message : ""}` | The local-assistant discovery pass threw; wrapped as a **fatal** `ConfigValidationError`. | Check `.continue/agents`, `.continue/assistants` YAML files. | `core/config/ConfigHandler.ts` `loadProfiles`. |
| thrown (fatal) | `Profile ${profileId} not found` | A selected profile ID no longer exists among loaded profiles. | Re-select a profile; the selection is persisted per workspace under `lastSelectedProfileForWorkspace`. | `core/config/ConfigHandler.ts` `setSelectedProfileId`. |
| console.error | `Profile ${profileId} not found` | `openConfigProfile` couldn't find the profile to open. | Same. | `core/config/ConfigHandler.ts` `openConfigProfile`. |
| Logger.error | `Errors loading config: ${errors}` | Non-fatal (or fatal) config errors collected for the active profile after reload. | The IDE displays these; check each `message`. | `core/config/ConfigHandler.ts` `reloadConfig`. |

## Config pipeline — `config.json` (legacy path)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| thrown (fatal) | `Failed to parse config.json: ${e}` | `~/.continue/config.json` (or a remote-config copy) could not be JSONC-parsed. | Fix the JSON; the load is interrupted. | `core/config/load.ts` `resolveSerializedConfig` caller. |
| console.warn | `Error loading remote config: ${e}` | The remote-config cache (`~/.continue/.configs/<host>/config.json`) failed to parse; the local config is used instead. | Non-fatal: delete the cache to re-fetch. | `core/config/load.ts`. |
| console.warn | `config.json is not a valid object` | `editConfigJson` read a non-object (e.g. a bare array/string); the edit is skipped. | Rewrite the file as an object. | `core/util/paths.ts` `editConfigJson`. |
| console.warn | `config.yaml is not a valid object` | `editConfigYaml` read a non-object; the edit is skipped. | Same, for the YAML path. | `core/util/paths.ts` `editConfigYaml`. |
| console.warn | `Failed to set permissions on ${filePath}: ${error}` | `chmod 0600` failed on the config file (e.g. exotic filesystem). | Non-fatal; the file keeps its old mode. | `core/util/paths.ts` `setConfigFilePermissions`. |
| console.warn | `Migration ${id} failed ${e}` | A one-shot migration (marker file in `~/.continue/.migrations/`) threw. | Non-fatal; the marker file exists so it won't rerun. | `core/util/paths.ts` `migrate`. |
| console.log | `Running migration: ${id}` | Migration marker absent; running it now. | Informational. | same. |
| toast (error) | Multi-line: `config.ts has been deprecated and esbuild is no longer automatically installed by Continue.` / `To use config.ts, install esbuild manually:` / `    ${installCmd}` | A `config.ts` exists but esbuild can't be resolved from `~/.continue`. | Install esbuild or migrate to config.yaml; the build opts out. | `core/config/load.ts` (config.ts candidate `require` failure branch). |

## Config validation — literal `ConfigValidationError` texts

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| fatal: true | `The 'models' field should be an array.` | `config.json` models isn't an array. | Fix the type; load interrupted. | `core/config/validation.ts`. |
| fatal: true | `Model at index ${index} has an invalid or missing 'title'.` | Empty/non-string title. | Give every model a unique title (titles are the merge key). | same. |
| fatal: true | `Model at index ${index} has an invalid 'provider'.` | Non-string provider. | Fix. | same. |
| fatal: false | `Model "${title}" has a contextLength of ${contextLength} and a maxTokens of ${maxTokens}. This leaves only ${difference} tokens for input context and will likely result in your inputs being truncated.` | contextLength − maxTokens < 1000. | Raise contextLength or lower maxTokens; load continues. | `core/config/validation.ts` (JSON) and `packages/config-yaml/src/validation.ts` (YAML). |
| fatal: false | `${modelDescription.model} is not trained for tab-autocomplete, and will result in low-quality suggestions. See the docs to learn more about why: https://docs.continue.dev/features/tab-autocomplete#i-want-better-completions-should-i-use-gpt-4` | Autocomplete model name matches `mistral`/`instruct` (excluding `deepseek`, `codestral`, `coder`). | Pick a fill-in-the-middle-capable model for autocomplete. | `core/config/validation.ts`; `packages/config-yaml/src/validation.ts` (roles include `autocomplete`). |
| fatal: true | `The 'slashCommands' field should be an array if defined.` / `Slash command at index ${index} has an invalid or missing 'name'.` / `…'description'.` | Malformed slash commands. | Fix each entry. | `core/config/validation.ts`. |
| fatal: true | `The 'contextProviders' field should be an array if defined.` / `Context provider at index ${index} has an invalid or missing 'name'.` | Malformed context providers. | Fix. | same. |
| fatal: true | `The 'embeddingsProvider' field should be an object if defined.` / `The 'reranker' field should be an object if defined.` | Type errors. | Fix. | same. |
| fatal: true | `The '${flag}' field should be a boolean if defined.` for `allowAnonymousTelemetry`, `disableIndexing`, `disableSessionTitles` | Boolean flags given non-booleans. | Fix. | same. |
| fatal: true (YAML) | `Model "${model.name}" has an API key containing unicode characters. API keys should only contain ASCII characters.` | A non-ASCII `apiKey` (often a smart-quoted paste). | Replace with an ASCII key. | `packages/config-yaml/src/validation.ts`. |
| fatal: true (YAML) | `Model "${model.name}" has a request header "${key}" containing unicode characters. Request headers should only contain ASCII characters.` | Non-ASCII header name/value. | Fix the header. | same. |
| fatal: false (YAML) | `${model.model} is not trained for tab-autocomplete, and will result in low-quality suggestions. See the docs to learn more about why: https://docs.continue.dev/features/tab-autocomplete#i-want-better-completions-should-i-use-gpt-4` | Same autocomplete advice, on the YAML `roles: ["autocomplete"]` path. | Same. | same. |
| non-fatal | `Error converting invokable rule ${rule.name} to slash command: ${msg}` | An invokable rule failed conversion at load. | Fix the rule; other rules load. | `core/config/profile/doLoadConfig.ts`. |

## Config pipeline — CLI and binary (Node executables)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| stderr, exit 1 | `Please provide a YAML file path` | `packages/config-yaml` CLI invoked with no argument. | Pass the file path. | `packages/config-yaml/src/cli.ts`. |
| stdout, exit 0 | `✅ Config file is valid!` | Validation passed. | Proceed. | same. |
| stderr, exit 1 | `❌ Config file validation failed:` followed by `- ${error.message}` lines | One line per validation error. | Fix each. | same. |
| stderr, exit 1 | `Error processing file: ${error.message}` | Read/parse threw before validation. | Fix YAML syntax. | same. |
| stdout (binary) | `[binary] Waiting for connection` / `[binary] Connected` (TCP dev mode), `[binary] Core started`, and `[info] Starting Continue core...` appended to `~/.continue/logs/core.log` | Headless core lifecycle. | In `CONTINUE_DEVELOPMENT=true` the core waits for the IDE over TCP; otherwise IPC. | `binary/src/index.ts`. |
| stdout + `./error.log`, exit 1 | `Error: ${e}` with `${new Date().toISOString()} ${e}` written to `./error.log` | Core startup failure. | Read `error.log`; the stderr line is only a echo. | `binary/src/index.ts`. |
| stdout (proxy) | `Proxy server is running on port ${PROXY_PORT}` (65433) | The VS Code extension's CORS proxy bound successfully. | If absent, the port was taken and the handler stayed silent. | `extensions/vscode/src/activation/proxy.ts`. |

## LLM provider messages (verbatim remaps and wrappers)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| any non-OK provider response | `HTTP ${resp.status} ${resp.statusText} from ${resp.url}\n\n${text}` | Default error shape after `parseError`. | The status text is embedded; match on this shape when a provider-specific remap doesn't apply. | `core/llm/index.ts` `parseError`. |
| 404 (Ollama-shaped) | `The model "${model}" was not found. To download it, run \`ollama run ${model}\`.` | Model missing on a local Ollama. | Run the printed command. | same (regex match + `127.0.0.1:11434`). |
| 404 (old Ollama) | `The /api/chat endpoint was not found. This may mean that you are using an older version of Ollama that does not support /api/chat. Upgrading to the latest version will solve the issue.` | Outdated Ollama. | Upgrade Ollama. | same. |
| 404 (other, no `/v1`) | `This may mean that you forgot to add '/v1' to the end of your 'apiBase' in config.json.` | Wrong `apiBase`. | Append `/v1`. | same. |
| 404 (api.openai.com) | `You may need to add pre-paid credits before using the OpenAI API.` | No credits. | Add credits. | same. |
| 401 (Mistral/Codestral mix-up) | `You are using a Mistral API key, which is not compatible with the Codestral API. Please either obtain a Codestral API key, or use the Mistral API by setting 'apiBase' to 'https://api.mistral.ai/v1' in config.json.` | Key from the wrong service. | Swap key or `apiBase`; the mirror message points at `https://codestral.mistral.ai/v1`. | same. |
| network throw (tags/show) | `Error fetching tags: ${e.message}` (body contains `/api/tags`) or `HTTP ${status} ${statusText} from ${url}\n\n${body}` (body contains `/api/show`) | Ollama metadata endpoints failing. | Fix the local server. | `core/llm/index.ts` `fetch` catch. |
| ECONNREFUSED 127.0.0.1:11434 | `Unable to connect to local Ollama instance. Ollama may not be running.` (installed) / `Unable to connect to local Ollama instance. Ollama may not be installed or may not running.` (not installed) | Ollama down or absent. | Start/install Ollama; the VS Code layer adds `Start Ollama` / `Download Ollama` actions. | `core/llm/index.ts`; `extensions/vscode/src/util/errorHandling.ts`. |
| ECONNREFUSED localhost:8000 (Lemonade) | Linux: `Unable to connect to local Lemonade instance. Please ensure Lemonade is running. Visit http://lemonade-server.ai for setup instructions.` Windows installed: `…Lemonade server may not be running.` Windows not installed: `…Lemonade may not be installed or may not be running.` | Local Lemonade server down/absent. | Start/install Lemonade; the VS Code layer offers `Start Lemonade` / `Setup Instructions` (Windows-only for start). | same. |
| toast (VS Code, Ollama) | `Model "${modelName}" is not found in Ollama. You need to install it.` with action `Install Model` | A model is missing and the provider is a model installer. | Click the action; the generic handler also links `https://ollama.ai/download` and `https://lemonade-server.ai`. | `extensions/vscode/src/util/errorHandling.ts`. |
| autocomplete error | `Continue Autocomplete Error: ${e.message}` (title; body carries the provider message) with a `Documentation` action linking `https://docs.continue.dev/features/tab-autocomplete` | Any inline-completion failure not claimed by the Ollama/Lemonade handlers. | Read the appended provider message. | `extensions/vscode/src/autocomplete/completionProvider.ts` `onError`. |
| CometAPI defaults | `Invalid CometAPI API key` / `CometAPI quota exceeded` | `CometAPIAuthenticationError` / `CometAPIQuotaExceededError` defaults. | Map code (`AUTHENTICATION_ERROR`=401, `QUOTA_EXCEEDED`=429) as in `status-codes.md`. | `core/llm/llms/CometAPI.ts`. |
| console.warn (retry) | `Retry attempt ${attempt} after ${delay}ms delay. Error: ${error.message \|\| error}` | `withRetry`'s default `onRetry`. | Informational; the schedule is in `status-codes.md`. | `core/llm/utils/retry.ts` `defaultOnRetry`. |
| console.log (rate limit) | `Hit rate limit. Retrying in ${delay} seconds (attempt ${attempt + 1})` | `withExponentialBackoff` saw a 429/overloaded/malformed-stream. | Wait out the retry; `Retry-After` is honoured when present. | `core/util/withExponentialBackoff.ts`. |
| thrown (retry exhausted) | `Failed to make API call after ${maxTries} retries` | `withExponentialBackoff` gave up (default 5 tries, 0.5s initial delay at the `BaseLLM.fetch` call site). | Treat as a provider outage. | `core/util/withExponentialBackoff.ts`; call site `core/llm/index.ts` (`withExponentialBackoff(() => customFetch(url, init), 5, 0.5)`). |

## Indexing / docs / MCP messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| progress update | `Indexing failed: ${err}` with `status: "failed"` | An indexing pass threw. | Check the attached debug stack-info; non-LLM errors don't abort other indexes. | `core/indexing/CodebaseIndexer.ts` (`errorToProgressUpdate`/fallback). |
| console.log | `error when indexing: ${err}` | Same path, logged. | — | same. |
| toast (warning) | `Failed to rerank retrieval results\n${e}` | Reranking in the docs retrieval path failed. | Results are unranked, not missing. | `core/context/providers/DocsContextProvider.ts`. |
| toast (info) | `Docs indexing completed` / `Successfully indexed ${startUrl}` | Docs crawler milestones. | — | `core/indexing/docs/DocsService.ts`. |
| toast (error) | `Failed to install Chromium` | The docs crawler's Chromium download failed. | Retry or check network. | `core/indexing/docs/crawlers/ChromiumCrawler.ts`. |
| toast (error, MCP) | `OAuth failed: ${errorMessage}` | An MCP server's OAuth flow failed. | Re-run the connection; check the server. | `core/context/mcp/MCPOauth.ts`. |
| console.warn (MCP) | `Failed to fetch MCP prompt content for ${prompt.name} from server ${server.name}:` | A prompt's content couldn't be fetched at config load. | The UI shows a fallback; non-fatal. | `core/config/profile/doLoadConfig.ts`. |
| console.warn (certs) | `Empty certificate found at ${path}` / `Error reading NODE_EXTRA_CA_CERTS file: ${path}` / `Error loading custom certificate from ${path}:` | TLS material problems in the fetch package. | Corporate-MITM setups: check `NODE_EXTRA_CA_CERTS` and custom-cert config. | `packages/fetch/src/certs.ts`. |

## Toast / UX messages in the IDE shell

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| toast (info) | `Config updated` with action `Don't show again` (persisted in GlobalContext key `showConfigUpdateToast`) | The active config file changed on disk and reloaded. | Nothing; suppression is remembered. | `core/core.ts` (file-watcher branch). |
| toast (warning) | `Model already exists in config. Update the API key in the config file.` | "Add model" flow found the same provider+model already configured. | Edit the key in the file; the config file is opened for you. | `core/core.ts` (`listModels`/add-model handler). |
| toast (error) | `No active editor to apply edits to` | Apply/quick-edit invoked with no open editor. | Open a file first. | `extensions/vscode/src/apply/ApplyManager.ts`; `extensions/vscode/src/extension/VsCodeMessenger.ts`. |
| toast (error) | `Config not loaded` | Apply invoked before config finished loading. | Wait for the config cascade; retry. | `extensions/vscode/src/apply/ApplyManager.ts`. |
| toast (error) | `Please configure a model to use Quick Edit` | Quick Edit invoked with no model selected. | Select a model in the hub. | `extensions/vscode/src/quickEdit/QuickEditQuickPick.ts`. |
| console.error | `Error in isFileWithinFolder: ${error}` | URI/folder comparison threw. | Non-fatal; the function returns false. | `core/util/paths.ts` `isFileWithinFolder`. |
| deprecation toast | `ide.showToast("warning", provider.deprecationMessage)` — **text is per-provider**, shown once per provider title (deduped via GlobalContext `shownDeprecatedProviderWarnings`) | A context provider is deprecated. | Migrate off it; the toast won't repeat. | `core/config/profile/doLoadConfig.ts`. |
| VS Code startup warning | Two `showWarningMessage` calls exist at `extensions/vscode/src/extension/VsCodeExtension.ts:125` and `extensions/vscode/src/extension.ts:20` (activation-time notices; text is environment-dependent). | Activation notices. | Read the warning text when present. | same files. |
| toast (error, session) | `No session ID found. Please start a new session first.` | A session command ran before any session existed. | Start a session first. | `extensions/vscode/src/commands.ts` (share/session command guard). |
| toast (error, session) | `Failed to save session: ${error.message}` | Session serialization/write failed. | Check disk/permissions on `~/.continue/sessions/`. | `extensions/vscode/src/commands.ts`. |
| toast (error, install) | `Failed to install '${modelName}': ${message}` | Model installer failed. | Read the appended provider message. | `extensions/vscode/src/commands.ts`. |
| toast (error, license) | `Invalid license key. Please check your license key and try again.` / `Failed to set enterprise license key: ${msg}` | Enterprise license key rejected or unsettable. | Fix the key. | `extensions/vscode/src/commands.ts`. |
| toast (warning, debug) | `No active debug session found, therefore no debug context will be provided for the llm.` | Debug-context request with no active debug session. | Start debugging to include debug context. | `extensions/vscode/src/util/ideUtils.ts`. |
| toast (warning, Chromium) | `Download progress can be viewed in the developer console.` with action `Install Chromium` | The docs crawler needs to download Chromium. | Click the action; a failure toasts `Failed to install Chromium`. | `core/indexing/docs/crawlers/ChromiumCrawler.ts`. |

## Not established

- **A messages catalog for the GUI.** `gui/` (the React webview) renders most
  config errors into the hub UI from the `ConfigValidationError` objects above,
  but its localized/UI-side strings were not extracted; only the core-produced
  strings are listed here.
- **JetBrains-side strings** (`extensions/intellij`) were not inspected.
- **The zod `formatZodError` body.** Every parse failure is *wrapped* in
  `Failed to parse config: …`, but the exact zod formatting function output
  (path lists, expected/received) is produced by
  `packages/config-yaml/src/...` helper code and is not reproduced per-case here;
  the wrapper prefix is the stable recognition token.