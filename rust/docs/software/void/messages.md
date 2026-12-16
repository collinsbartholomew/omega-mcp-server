# Void — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** the literal, template-level strings in the Void extension
(`src/vs/workbench/contrib/void/**`) — the provider messages it constructs, the tool/edit
errors it throws, and the settings-pane label templates. Provider bodies relayed verbatim
are not re-printed. Two families matter for routing: the `Invalid <Provider> API key.`
family and the `Rate limit reached. <error>` prefix.

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| 401 | `Invalid <Provider Title> API key.` | `invalidApiKeyMessage(providerName)` — `Invalid ${displayInfoOfProviderName(providerName).title} API key.` Raised on an `OpenAI.APIError`/`Anthropic.APIError` with `status === 401`, and on a Gemini-path error whose message contains `API key` | Replace the key; a retry with the same key fails | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:57`; call sites `:205, 385, 575, 833-835` |
| 429 | `Rate limit reached. <error>` | Only on the Gemini-path catch: `error.message?.includes('429')` → the prefix plus the stringified error | Back off; note the detection is a substring test on the message, not a status check | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:836-838` |
| any | `<error>` (stringified error) | Every other failure: `onError({ message: error + '', fullError: error })` | Read the provider's own text | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:206, 386, 576, 842-845` |
| empty completion | `Void: Response from model was empty.` | Stream finished with no text, no reasoning and no tool call — treated as an error, not a result | Retry | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:373-375, 817-819` |
| bad provider | `Void providerName was invalid: <providerName>.` | A provider name outside the hardcoded list reached `newOpenAICompatibleSDK` | Only the listed providers are constructible | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:169` |
| bad headers | `Error parsing OpenAI-Compatible headers: <s> is not a valid JSON.` | `parseHeadersJSON` failure on the `headersJSON` provider field | Fix the JSON | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:63-69` |
| no FIM | `Model <modelName> does not support FIM.` | Model has no FIM capability and was not remapped | Use a FIM-capable model | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:184-185` |
| no FIM (remapped) | `Model <modelName_> (<modelName>) does not support FIM.` | Same, when the model name was remapped by capabilities — note the parenthesised original | Same | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:187-188` |
| list errors | `onError_({ error })` — the model-list path returns the **stringified error**, with no prefix and no status mapping | Model listing failed | Read the stringified error | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:417-419, 434-436` |
| unknown setting | `displayInfo: Unknown setting name: "<settingName>"` | A provider setting name not in `displayInfoOfProviderName`'s list | Internal; the settings schema drifted | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:234` |
| unknown provider | `descOfProviderName: Unknown provider name: "<providerName>"` | Same, for the provider description map | Internal | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:110` |
| service init | `InitializeModel error: <e>` | Model-service initialisation failed (console.log) | Fix the provider config | `src/vs/workbench/contrib/void/common/voidModelService.ts:52` |
| one-click switch | `One-click switch is not possible in this environment.` | Extension transfer unsupported here | Use manual setup | `src/vs/workbench/contrib/void/browser/extensionTransferService.ts:190` |
| home dir | `$HOME not found` / `variable for $HOME location not found` | Home directory not resolvable | Fix the environment | `src/vs/workbench/contrib/void/browser/extensionTransferService.ts:193, 236` |
| Windows paths | `variable for %APPDATA% location not found` / `variable for %USERPROFILE% location not found` | Windows env vars missing | Fix the environment | `src/vs/workbench/contrib/void/browser/extensionTransferService.ts:279, 281` |
| unsupported transfer | `os '<os>' not recognized or editor type '<fromEditor>' not supported for this OS` | One-click switch matrix miss | Use manual setup | `src/vs/workbench/contrib/void/browser/extensionTransferService.ts:322` |
| terminal | `Kill Terminal: Terminal with ID <terminalId> did not exist.` | Terminal id unknown | Re-check the id | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:175` |
| terminal | `Read Terminal: Terminal with ID <terminalId> does not exist.` | Same | Re-check the id | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:216` |
| terminal | `Read Terminal: The requested terminal has not yet been rendered and therefore has no scrollback buffer available.` | Terminal exists but has no scrollback yet | Wait and retry | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:221` |
| terminal | `Unexpected internal error: Terminal with ID <persistentTerminalId> did not exist.` | Internal invariant | Report | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:273` |
| terminal invariant | `This should never be reached by pigeonhole principle` | Exhaustiveness assertion | Report | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:121` |
| terminal invariant | `Unexpected internal error: Promise.any should have resolved with a reason.` | Internal | Report | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:362` |
| tool params | `Invalid LLM output: <argName> was null.` | A required tool argument was null | Fix the tool schema / ask again | `src/vs/workbench/contrib/void/browser/toolsService.ts:35` |
| edit | `Error: editing a message with role !=='user'` | Only user messages may be edited | Edit a user message | `src/vs/workbench/contrib/void/browser/chatThreadService.ts:1304` |
| edit | `Current thread should never be undefined` | Internal invariant | Report | `src/vs/workbench/contrib/void/browser/chatThreadService.ts:1600` |
| edit | `MCP tool <toolName> not found` | MCP tool missing from the server | Check the MCP server | `src/vs/workbench/contrib/void/browser/chatThreadService.ts:687` |
| edit | `No Search/Replace blocks were received!` | The model returned no editable blocks | Re-prompt or switch models | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1618` |
| edit | `Error applying Search/Replace blocks: File does not exist.` | Target file missing | Re-check the path | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1621` |
| edit | `Has overlap` | Two Search/Replace blocks overlap | Re-generate the edit | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1633, 1654, 1851` |
| edit | `Edit was interrupted by the user.` | The user stopped the edit | Stop; not a failure | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1559, 2001` |
| edit | `Void: diff.type not recognized on: <lastDiff>` | Unknown diff type | Internal | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1000` |
| edit | `Void: diff.type not recognized on: <from>` | Same, fourth-of-four variants | Internal | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1379` |
| edit | `Void error: <diff>.type not recognized` | Same | Internal | `src/vs/workbench/contrib/void/browser/editCodeService.ts:2161, 2253` |
| edit | `featureName <from> is invalid` | Invalid feature name | Internal | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1424` |
| edit invariant | `Void 1` | Placeholder thrown in two branches of `editCodeService` | Internal; the message carries no information | `src/vs/workbench/contrib/void/browser/editCodeService.ts:588, 1483` |
| cache | `Cache size must be greater than 0` | Autocomplete cache misconfigured | Fix the config | `src/vs/workbench/contrib/void/browser/autocompleteService.ts:76` |
| select item | `No URI on the provided editor or in AddItemInputs.` | No editor URI for the picked consistent item | Pick from an open editor | `src/vs/workbench/contrib/void/browser/helperServices/consistentItemService.ts:363` |

## Settings-pane label templates (user-visible copy)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| n/a | `Get your [API Key here](https://console.anthropic.com/settings/keys).` | `subTextMdOfProviderName('anthropic')` | Click through | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:115` |
| n/a | `Get your [API Key here](https://platform.openai.com/api-keys).` | For `openAI` | Click through | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:116` |
| n/a | `Get your [API Key here](https://platform.deepseek.com/api_keys).` | For `deepseek` | Click through | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:117` |
| n/a | `Get your [API Key here](https://openrouter.ai/settings/keys). Read about [rate limits here](https://openrouter.ai/docs/api-reference/limits).` | For `openRouter` — the only one that also links rate limits | Click through | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:118` |
| n/a | `Get your [API Key here](https://aistudio.google.com/apikey). Read about [rate limits here](https://ai.google.dev/gemini-api/docs/rate-limits#current-rate-limits).` | For `gemini` | Click through | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:119` |
| n/a | `Get your [API Key here](https://console.groq.com/keys).` / `https://console.x.ai` / `https://console.mistral.ai/api-keys` | For `groq` / `xAI` / `mistral` | Click through | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:120-122` |
| n/a | `Use any provider that's OpenAI-compatible (use this for llama.cpp and more).` | For `openAICompatible` | Point it at any OpenAI-compatible endpoint | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:123` |
| n/a | `You must authenticate before using Vertex with Void. Read more about endpoints [here](...), and regions [here](...)` | For `googleVertex` | Authenticate first | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:124` |
| n/a | `Read more about endpoints [here](...), and get your API key [here](...)` | For `microsoftAzure` | Follow the links | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:125` |
| n/a | `Connect via a LiteLLM proxy or the AWS [Bedrock-Access-Gateway](...). LiteLLM Bedrock setup docs are [here](...)` | For `awsBedrock` | Set up a proxy | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:126` |
| n/a | `Read more about custom [Endpoints here](...)` | For `ollama` | Follow the link | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:127` |
| n/a | `API Key` / `API Version` / `Resource` (azure) / `Project` (vertex) / `(never)` | `displayInfoOfProviderName` titles; `models` and `_didFillInProviderSettings` are deliberately given the placeholder title/placeholder `(never)` | Internal | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:143, 201-204, 221-233` |

## Not established

- Any provider message Void *relays* verbatim: not re-printed here (provider folders).
- The full user-facing copy of the Void settings pane and chat UI (JSX/markdown in
  `voidSettingsPane.ts`, `sidebarPane.ts`, `react/src/**`) was not read.
- `Ollama: completed call, but content is null` — grep reported this string but it was not
  present in the materialised checkout; not established for this revision.
- The `_readState` decrypt failure leaves no message at all — the `catch` block only swaps in
  `defaultState()`, so there is no literal text to record.