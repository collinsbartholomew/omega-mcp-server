# Void — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as a
limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** Void is a VS Code fork plus a bundled extension; it serves no HTTP
of its own, so its "own" statuses are the **HTTP statuses it makes as a client** of model
providers, together with the **error conditions it maps them into** (there is no error-code
enum — the extension branches on `error instanceof OpenAI.APIError && error.status === 401`
and on provider message substrings). Void also has **internal state statuses** (autocomplete
cache and lifecycle states) which are recorded separately.

## HTTP statuses it makes as a client

Only four statuses are named explicitly in `electron-main/llmMessage/sendLLMMessage.impl.ts`;
everything else is passed through as `error + ''`.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `OpenAI.APIError` with `status === 401` → `onError({ message: invalidApiKeyMessage(providerName) })` at **three** sites (FIM `completions.create`, the streaming chat loop, and the model-list path) | Error | Replace the key; a retry with the same key fails | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:205, 385, 575` |
| `401` | `Anthropic.APIError` with `status === 401` → same message, on the Anthropic stream `'error'` event | Error | Same | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:575` |
| `429` | Detected by a **substring match on the error message** (`error?.message?.includes('429')`), not by a status field — only on the OpenAI chat path | Error | Back off; note the detection is fragile and only covers the chat path | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:836-838` |
| any `>= 400` | All other failures → `onError({ message: error + '', fullError: error })` — the raw error is stringified | Error | Read the stringified provider error | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:206, 386, 576, 842-845` |
| `401`-lookalike | The Gemini path matches on the message text rather than a status: `error.message?.includes('API key')` → `invalidApiKeyMessage(providerName)` | Error | Do not assume a status is available | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:833-835` |

## Error conditions that are not HTTP statuses

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| empty stream | `!fullTextSoFar && !fullReasoningSoFar && !toolName` after the stream completes → `Void: Response from model was empty.` (two identical sites: OpenAI-compatible and Gemini) | Error | Retry; a zero-content completion is an error, not a result | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:373-375, 817-819` |
| no `/v1` suffix | `newOpenAICompatibleSDK` throws `Void providerName was invalid: <providerName>.` for any provider not in its hardcoded list | Error | Only the listed providers are constructible | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:169` |
| bad headers JSON | `parseHeadersJSON` throws `Error parsing OpenAI-Compatible headers: <s> is not a valid JSON.` | Error | Fix the `headersJSON` field | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:63-69` |
| no FIM support | `Model <name> does not support FIM.` / `Model <name_> (<name>) does not support FIM.` (two variants depending on whether the model was remapped) | Error | Use a FIM-capable model | `src/vs/workbench/contrib/void/electron-main/llmMessage/sendLLMMessage.impl.ts:184-188, 587-591` |
| bad model name | `Ollama: completed call, but content is null` | Error | Change the model | (grep, not present in the materialised checkout) — see Not established |
| unreadable settings | `_readState` catch-all → `readS = defaultState()`; a decrypt/JSON failure silently resets to defaults | Error | Note that provider settings are lost, not reported | `src/vs/workbench/contrib/void/common/voidSettingsService.ts:336-341` |
| editing a non-user message | `Error: editing a message with role !=='user'` | Error | Only user messages are editable | `src/vs/workbench/contrib/void/browser/chatThreadService.ts:1304` |
| missing thread | `Current thread should never be undefined` | Error | Internal invariant | `src/vs/workbench/contrib/void/browser/chatThreadService.ts:1600` |
| no Search/Replace blocks | `No Search/Replace blocks were received!` | Error | The model returned no editable blocks | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1618` |
| editing a missing file | `Error applying Search/Replace blocks: File does not exist.` | Error | Re-check the path | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1621` |
| block overlap | `Has overlap` (also used as a `content` value for the invalid-str error) | Error | Re-generate the edit | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1633, 1654, 1851` |
| user interrupt | `Edit was interrupted by the user.` (two sites) | Info | Stop | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1559, 2001` |
| unknown diff type | `Void: diff.type not recognized on: <lastDiff>` / `Void error: <diff>.type not recognized` (four sites) | Error | Internal invariant | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1000, 1379, 2161, 2253` |
| invalid feature name | `featureName <from> is invalid` | Error | Internal | `src/vs/workbench/contrib/void/browser/editCodeService.ts:1424` |
| missing MCP tool | `MCP tool <toolName> not found` | Error | Check the MCP server | `src/vs/workbench/contrib/void/browser/chatThreadService.ts:687` |
| invalid tool params | tool message with `type: 'invalid_params'`, `result: null`, `content: getErrorMessage(error)` | Error | Fix the tool arguments | `src/vs/workbench/contrib/void/browser/chatThreadService.ts:634-635` |
| stringify failure | `content: this.toolErrMsgs.errWhenStringifying(error)` | Error | Inspect | `src/vs/workbench/contrib/void/browser/chatThreadService.ts:719` |
| terminal missing | `Kill Terminal: Terminal with ID <id> did not exist.` / `Read Terminal: Terminal with ID <id> does not exist.` | Error | Re-check the terminal id | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:175, 216` |
| terminal not rendered | `Read Terminal: The requested terminal has not yet been rendered and therefore has no scrollback buffer available.` | Warning | Wait and retry | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:221` |
| invariant | `This should never be reached by pigeonhole principle` | Error | Internal | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:121` |
| invariant | `Unexpected internal error: Terminal with ID <id> did not exist.` | Error | Internal | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:273` |
| invariant | `Unexpected internal error: Promise.any should have resolved with a reason.` | Error | Internal | `src/vs/workbench/contrib/void/browser/terminalToolService.ts:362` |
| invalid LLM output | `Invalid LLM output: <argName> was null.` | Error | Tool returned a null argument | `src/vs/workbench/contrib/void/browser/toolsService.ts:35` |
| cache size | `Cache size must be greater than 0` | Error | Fix the cache config | `src/vs/workbench/contrib/void/browser/autocompleteService.ts:76` |

## Internal state statuses (not HTTP)

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `'pending'` / `'finished'` / `'error'` | Autocomplete cache item status — an item is counted as pending while not finished/error, and an `'error'` item is skipped from the cache | Info | A cached error is a terminal cache state | `src/vs/workbench/contrib/void/browser/autocompleteService.ts:692-705, 742, 862` |
| `'default'` / `'autodetected'` / `'custom'` | `VoidStatefulModelInfo.type` — how a model entered the list: from built-in defaults, from provider autodetection, or added by the user | Info | Distinguishes a registry model from a user model | `src/vs/workbench/contrib/void/common/voidSettingsTypes.ts:38-45` |

**Two rows removed from this section on 2026-12-17 — cross-client contamination.** The
2026-12-14 table carried a `ConversationExecutionStatus` row (idle/running/paused/…) and a
sandbox-status row (`STARTING`/`RUNNING`/`MISSING` → 410/503/409) sourced from
`OpenHands/software-agent-sdk` and `OpenHands/legacy`. Those are **OpenHands'** state
machines, not Void's: verified against Void's own source at the materialised checkout
(`/home/omega/@OMEGA/@PROJECTS/repos-src/void` @ `6703a7d`, `voideditor/void`), which
contains no `ConversationExecutionStatus` and no sandbox statuses anywhere in
`src/vs/workbench/contrib/void/` — Void is a VS Code fork plus extension and serves no
sandbox surface. The rows belong to `rust/docs/software/openhands/status-codes.md`, which
already documents both state machines from OpenHands' own source, and they were cut here
rather than re-attributed: a status row sourced from another client's repository is a
defect, not a shared fact.

## Not established

- Any HTTP status Void *serves*: the extension is an in-editor component; the VS Code fork's
  own HTTP surfaces (the `void-server` remote server, `product.json` `serverApplicationName`)
  were not read.
- The full set of `HTTPException`-like statuses Void raises: the extension has no
  status-raising helper — every failure is a thrown `Error` or an `onError({ message })`
  callback, which is why this table is condition-shaped.
- **Void has no conversation-execution state machine and no sandbox statuses of its own** —
  the two rows that claimed otherwise on 2026-12-14 were OpenHands' (removed above). Void's
  only internal state statuses are the autocomplete-cache states in the table.
- `Ollama: completed call, but content is null` — grep found this string but it was not
  present in the materialised checkout; do not treat it as established for this revision.
- Void's provider-settings error surface beyond the `_readState` catch: the encrypted store's
  decrypt-failure path was read but the cipher's own error text was not.
- Autocomplete/`status: 'error'` cache eviction timing was not read.