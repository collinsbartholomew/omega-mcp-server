# llm-vscode — messages

The literal message text or shape this software returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

**Interpretation used:** llm-vscode is open source (Apache-2.0,
github.com/huggingface/llm-vscode + github.com/huggingface/llm-ls, read
2026-12-13), so its message surface is in the source: the TypeScript strings of
the extension, the `#[error("…")]` texts of llm-ls, and the shapes of the errors
it relays from model backends. Every string below is verbatim from those files;
`{…}` marks an interpolated field. The folder README's "repo not found" note
refers to the operator's `hint/llm-vscode` hint; the real repository was located
and is the source of this table (README left untouched).

## Extension UI strings (llm-vscode `src/extension.ts`)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| info | `Llm: Already logged in` | `llm.login` ran while a token is already stored | Nothing | huggingface/llm-vscode `src/extension.ts` |
| info | `Llm: Logged in from cache: ~/.cache/huggingface/token {tokenPath}` | The token was read from the `huggingface-cli` cache file at `~/.cache/huggingface/token` | Nothing | `src/extension.ts` (login) |
| input prompt | `Please enter your API token (find yours at hf.co/settings/token):` (placeholder `Your token goes here ...`) | The interactive token prompt | Paste an HF token (or any provider key, since the token is sent as `Bearer`) | `src/extension.ts` (login) |
| info | `Llm: Logged in succesfully` (the misspelling is in the source) | Token stored in VS Code secrets | Nothing | `src/extension.ts` |
| info | `Llm: Logged out` | Token deleted from secrets | Log back in | `src/extension.ts` |
| warning | `{err_msg}` where `err_msg.includes("is currently loading")` | The backend is loading the model | Wait and retry | `src/extension.ts` (completion catch) |
| error | `{err_msg}` (any other LSP error, shown verbatim) | The llm-ls error text | Read the llm-ls message (messages below) | `src/extension.ts` |
| (silent) | `Canceled` | The editor cancelled the request | Nothing — no message | `src/extension.ts` |
| info | `Searching for nearby code in the stack...` | Code-attribution request started | Wait | `src/extension.ts` (attribution) |
| info | `No code found in the stack` | No matching Stack sequence found | Nothing | `src/extension.ts` |
| info | `Highlighted code was found in the stack.` + `Go to stack search` action | Stack matches found; the action opens `https://huggingface.co/spaces/bigcode/search` | Click the action for the full index | `src/extension.ts` |
| hover | `This code might be in the stack!` | Hover text on highlighted spans | — | `src/extension.ts` |

## llm-ls error strings (`crates/llm-ls/src/error.rs`, verbatim)

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| LSP InternalError | `no encoding kind provided by the client` | Client encoding missing | Configure the client | llm-ls `crates/llm-ls/src/error.rs` |
| network | `http error: {0}` | reqwest failure | Check endpoint/network | error.rs |
| io | `io error: {0}` | File failure | Check paths | error.rs |
| upstream (HF) | `inference api error: {0}` | HF returned `{"error": …}` | Read the message | error.rs + `backend.rs` `APIError` |
| upstream (HF) | body shape: `{"error": "..."}` | The parsed API error body | Relay verbatim | backend.rs (`APIError { error }`) |
| protocol | `You are attempting to parse a result in the API inference format when using the `tgi` backend` | Array response on a TGI backend | Fix the backend URL | error.rs |
| config | `invalid header value: {0}` | Token not usable as a header | Fix the token | error.rs |
| document | `range out of bounds: {0:?}` / `index out of bounds: {0}` / `line out of bounds: {0} >= {1}` / `slice out of bounds: {0}..{1}` | Position mapping failed | Re-sync the buffer | error.rs |
| config | `invalid repository id` / `invalid tokenizer path` | Bad tokenizer config | Fix `llm.tokenizer` | error.rs |
| upstream | `llama.cpp error: {0}` / `ollama error: {0}` / `tgi error: {0}` | Backend returned `{"error": …}` | Read the message | error.rs |
| upstream (OpenAI) | `openai error: {0}` rendered as `{loc}: {msg} ({type})` per entry, newline-separated | OpenAI-compatible backend returned `{"detail":[{"loc","msg","type"}]}` | Match the relayed detail | error.rs + backend.rs (`OpenAIError` Display) |
| internal | `rope error: {0}` / `serde json error: {0}` / `tokenizer error: {0}` / `tree-sitter language error: {0}` / `tokio join error: {0}` | Internal failures | Retry / file an issue | error.rs |
| internal | `tree-sitter parse error: timeout possibly exceeded` | Parse timed out | Reduce context | error.rs |
| config | `unknown backend: {0}` / `unknown encoding kind: {0}` | Unrecognized value | Use a supported value | error.rs |

## llm-ls operational strings

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| warning (per hour) | `You are currently unauthenticated and will get rate limited. To reduce rate limiting, login with your API Token and consider subscribing to PRO: https://huggingface.co/pricing#pro` | No token + default HF Inference API URL; rate-limited to once per 3600 s | Log in | llm-ls `crates/llm-ls/src/main.rs` |
| panic | `failed to bind tcp listener to {addr}` | `--socket` port bind failed | Use another port | llm-ls main.rs |
| panic | `failed to accept new connections on {addr}` | Socket accept failed | Retry | llm-ls main.rs |
| log line | `{model} computed generations in {time} ms` | Info-level timing log (with `LLM_LOG_LEVEL`) | Diagnostics | llm-ls main.rs (`request_completion`) |
| log line | `sending request to backend` (with `headers`, `url`, `body` in debug) | Request log before each model call | Diagnostics | llm-ls main.rs |

## Not established

- No vendor-published message catalogue beyond the README/settings
  descriptions; all strings above are read from source.
- Model-backend-specific messages (from Ollama, TGI, or any OpenAI-compatible
  server) are relayed verbatim from their `{"error": …}` /
  `{"detail": …}` bodies — their wording belongs to those providers, not to this
  client, and is not duplicated here.