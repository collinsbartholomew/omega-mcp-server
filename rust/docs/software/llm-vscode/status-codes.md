# llm-vscode — status codes

Every status code this software returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

**Interpretation used:** llm-vscode is **open source (Apache-2.0)** —
github.com/huggingface/llm-vscode (the VS Code extension) plus its LSP backend
github.com/huggingface/llm-ls (both active, last pushed 2026-09-23, read
2026-12-13). The folder's README records the repo as "not found" because the
operator's hint (`hint/llm-vscode`) 404s; the real repository is
`huggingface/llm-vscode` and this folder's tables are read from it. The client is
a VS Code extension over a language server, so its "statuses" are (a) the LSP
error code and the `Error` enum of llm-ls, (b) the extension's own message
classification, and (c) the panics/exit behaviour of the `llm-ls` binary. No
numeric CLI exit-code table is published; what the binary does is recorded
verbatim from source.

## LSP-level status (llm-ls → VS Code)

Source: `crates/llm-ls/src/error.rs` (`crate::llm-ls` in github.com/huggingface/llm-ls).

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| JSON-RPC `InternalError` | Every `Error` variant is converted by `internal_error()` into an LSP error with `code: tower_lsp::jsonrpc::ErrorCode::InternalError`, `message` = the error's `Display` text, and the message is also logged with `tracing::error!` | Error | Read the message; it is the enum text below | llm-ls `crates/llm-ls/src/error.rs` (`internal_error`, `impl From<Error> for LspError`) |
| `no encoding kind provided by the client` | The LSP client never told the server its position encoding | Error (protocol) | Set the encoding in the client; retry | error.rs (`EncodingKindMissing`) |
| `http error: {0}` | A reqwest transport failure on the model call | Error (network) | Check the endpoint URL/network | error.rs (`Http`) |
| `io error: {0}` | Filesystem failure (e.g. tokenizer path) | Error (io) | Check paths/permissions | error.rs (`Io`) |
| `inference api error: {0}` | The HF Inference API returned `{"error": "..."}` | Error (upstream) | Read the upstream message | error.rs (`InferenceApi`) + backend.rs (`APIError`) |
| `You are attempting to parse a result in the API inference format when using the `tgi` backend` | A `Generations` (array) response arrived where TGI returns a single `Generation` | Error (protocol) | Point the TGI backend at a compatible server | error.rs (`InvalidBackend`) |
| `invalid header value: {0}` | The auth token could not be turned into a header value | Error (config) | Fix the token (invalid characters) | error.rs (`InvalidHeaderValue`) |
| `range out of bounds: {0:?}` / `index out of bounds: {0}` / `line out of bounds: {0} >= {1}` / `slice out of bounds: {0}..{1}` | Position mapping into the document rope failed | Error (document) | Re-sync the document; retry | error.rs (`InvalidRange`, `OutOfBoundIndexing`, `OutOfBoundLine`, `OutOfBoundSlice`) |
| `invalid repository id` / `invalid tokenizer path` | A HuggingFace repo id or tokenizer path was malformed | Error (config) | Fix `llm.tokenizer` | error.rs (`InvalidRepositoryId`, `InvalidTokenizerPath`) |
| `llama.cpp error: {0}` / `ollama error: {0}` / `tgi error: {0}` | The respective backend returned an `{"error": ...}` body | Error (upstream) | Read the message | error.rs + backend.rs |
| `openai error: {0}` | An OpenAI-compatible backend returned `{"detail": [{loc, msg, type}, ...]}`; Display renders `{loc}: {msg} ({type})` per entry, newline-separated | Error (upstream) | The relayed provider error — match it, don't guess | error.rs (`OpenAI`) + backend.rs (`OpenAIError` Display) |
| `rope error: {0}` / `serde json error: {0}` / `tokenizer error: {0}` / `tree-sitter language error: {0}` / `tokio join error: {0}` / `tree-sitter parse error: timeout possibly exceeded` | Internal parse/tokenizer/tree-sitter failures; the tree-sitter one explicitly names a possible timeout | Error (internal) | Reduce context or retry | error.rs |
| `unknown backend: {0}` / `unknown encoding kind: {0}` | An unrecognized backend or encoding string arrived | Error (config/protocol) | Use a supported value | error.rs |

## Extension-level classification (llm-vscode)

Source: `src/extension.ts` (`provideInlineCompletionItems` catch block).

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| message contains "is currently loading" | The backend reported the model is loading | **Warning** (`showWarningMessage`) | Wait; retry after the model loads | huggingface/llm-vscode `src/extension.ts` |
| message equals "Canceled" | The request was cancelled by the editor | Info (silent) | Nothing — no message is shown | `src/extension.ts` |
| any other message | The LSP error text is shown verbatim | **Error** (`showErrorMessage(err_msg)`) | The message is the llm-ls error text above | `src/extension.ts` |

## Model-loading / authentication states

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| "You are currently unauthenticated and will get rate limited. To reduce rate limiting, login with your API Token and consider subscribing to PRO: https://huggingface.co/pricing#pro" | Shown when `api_token` is `None` **and** the HuggingFace backend URL contains `api-inference.huggingface.co`; rate-limited at most once per `MAX_WARNING_REPEAT = 3600` seconds (`unauthenticated_warn_at`) | Warning | Log in via `Llm: Login` | llm-ls `crates/llm-ls/src/main.rs` (~line 532-539) |
| (no message) | `CompletionType::Empty` → the server returns an empty completion list without calling the backend | Info | Nothing | llm-ls main.rs (`get_completions`) |

## `llm-ls` binary behaviour

Source: `crates/llm-ls/src/main.rs`.

| Status/Code | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `--socket <PORT>` | clap arg: "Wether to use a tcp socket for data transfer"; when given, binds `127.0.0.1:{port}`; otherwise serves over stdin/stdout (the path VS Code uses) | Info (mode) | Pass `--socket` for the socket mode; set `llm.lsp.port` to match | llm-ls main.rs (`Args`, ~line 786-798) |
| `panic!("failed to bind tcp listener to {addr}")` | The socket port could not be bound | Error (crash) | Choose a free port | llm-ls main.rs |
| `panic!("failed to accept new connections on {addr}")` | Accepting a connection failed | Error (crash) | Retry | llm-ls main.rs |
| normal exit | The process serves until the LSP session ends; no exit codes are documented | Info | — | llm-ls main.rs (`main` runs the server) |

## Not established

- No numeric exit-code table is published for `llm-ls` (the only codes that
  exist are Rust's default: 101 on panic, 0 on clean shutdown) — recorded, not
  guessed.
- HTTP status codes are not mapped by llm-ls at all: `parse_generations` reads
  the response **body** (`res.text()`) and classifies by JSON shape, so a
  non-2xx with an `{"error": …}` body is reported as that error message, and any
  other non-2xx surfaces as `serde json error: {0}` (from `serde_json::from_str`).
  Checked: `crates/llm-ls/src/backend.rs` (`parse_*_text` functions take `text`,
  never a status code) and `main.rs` (`request_completion`).