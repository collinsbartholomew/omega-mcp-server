# llm-vscode — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

**Interpretation used:** llm-vscode is open source (Apache-2.0,
github.com/huggingface/llm-vscode + github.com/huggingface/llm-ls, read
2026-12-13), so this table is written from the source and the README: how the
extension resolves configuration and with what precedence, its request/stream
behaviour, its credential handling, its rate-limit warning, and the concrete
provider-configuration channels it accepts. The last section answers the
operator's "every provider" question: this client accepts **any
OpenAI-compatible endpoint** via documented settings — no gap.

## Config resolution and precedence

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| Host settings file location | VS Code's own user `settings.json`, per platform: Windows `%APPDATA%\Code\User\settings.json`; macOS `$HOME/Library/Application\ Support/Code/User/settings.json`; Linux `$HOME/.config/Code/User/settings.json`. A non-default **profile** writes to `…/Code/User/profiles/<profile ID>/settings.json` instead, created only when a setting is modified for that profile; the workspace file is `.vscode/settings.json` under the opened folder | The `llm.*` keys an operator sets live in one of these files, and which one depends on the active profile. VS Code's own precedence applies: default ← user ← profile ← workspace ← folder | `microsoft/vscode-docs` `docs/configure/settings.md` (*Settings JSON file* → *User settings.json location*, *Workspace settings.json location*, and the profiles section) |
| Configuration surface | All settings are VS Code configuration properties under the `llm.*` namespace, read with `vscode.workspace.getConfiguration("llm")`; the full list is in `package.json` `contributes.configuration.properties` | Workspace settings override user settings by VS Code's own rules — the extension's settings follow editor precedence | huggingface/llm-vscode `package.json`; `src/extension.ts` |
| Template write target | Choosing `llm.configTemplate` rewrites the template's keys via `config.update(key, val, vscode.ConfigurationTarget.Global)` — the template is written to the **Global** (user) settings, then a workspace setting on the same key still wins | A template choice can be silently overridden by a workspace setting | `src/extension.ts` (`handleConfigTemplateChange`) |
| Backend selection | `llm.backend` enum: `huggingface` (default), `ollama`, `openai` ("any OpenAI compatible API"), `tgi` | The backend picks both the request body shape and the URL construction rule | `package.json`; README ("Backend"); llm-ls `crates/custom-types/src/llm_ls.rs` (`Backend`) |
| Model selection | `llm.modelId` (default `bigcode/starcoder`; note the default template is `hf/bigcode/starcoder2-15b`, whose `modelId` is `bigcode/starcoder2-15b`) | The model id is passed to the LSP and used in the HF URL path | `package.json`; `src/configTemplates.ts` |
| Custom endpoint | `llm.url` (string or null; "when null will use the default url for the Inference API" — `https://api-inference.huggingface.co`); for other backends "it will error for other backends as there is no sensible default URL" | A custom base URL is a first-class setting | README ("URL construction"); llm-ls `llm_ls.rs` (`hf_default_url`, `HF_INFERENCE_API_HOSTNAME`) |
| URL path completion | `build_url` appends the right path unless `llm.disableUrlPathCompletion` is true: HF → `{url}/models/{model}`; OpenAI/LlamaCpp → `{url}/v1/completions` (with suffix-aware variants); Ollama → `{url}/api/generate` | The URL is normalized for you; a mis-set base URL is repaired, not rejected | llm-ls `crates/llm-ls/src/main.rs` (`build_url`) |
| Suggestion scope | `llm.documentFilter` (default `{pattern: "**"}`; accepts `DocumentFilter | DocumentFilter[]`) and `llm.enableAutoSuggest` (default true; automatic triggers suppressed when false) | Which documents get suggestions is a config decision | `package.json`; `src/extension.ts`; README |
| Context sizing | `llm.contextWindow` (default 2048; templates set 1024) + `llm.tokenizer` (null → character counting; `{path}` local file; `{repository, api_token}` download from HF; `{url, to}` HTTP download) | The prompt is trimmed to the token budget — a wrong context window changes routing/quality silently | `package.json`; README ("Tokenizer"); llm-ls `llm_ls.rs` (`TokenizerConfig`) |
| FIM shape | `llm.fillInTheMiddle.{enabled,prefix,middle,suffix}` (defaults `<fim_prefix>/<fim_middle>/<fim_suffix>`; templates carry per-model tokens) | Fill-in-the-middle tokens are per-model config | `package.json`; `src/configTemplates.ts` |
| Output cleanup | `llm.tokensToClear` (default `["<|endoftext|>"]`) removes tokens from the generated text; `format_generations` also truncates single-line completions at the first newline | Visible completions are post-processed, not raw | `package.json`; llm-ls main.rs (`format_generations`) |
| Malformed/missing config | No config-file parse errors exist (settings are typed VS Code properties with defaults); a bad `llm.tokenizer` path/repo surfaces as `invalid tokenizer path` / `invalid repository id`; a backend other than `huggingface` with `url: null` has "no sensible default URL" and errors | Missing config fails at request time, not startup | llm-ls error.rs; README ("URL construction") |

## Request behaviour, timing, streaming

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Request delay (debounce) | `llm.requestDelay` default 150 ms; the extension waits that long before each automatic request, checking cancellation **every 10 ms** ("a workaround for the lack of a debounce function in vscode") | Fast typing does not fire a request per keystroke | `src/extension.ts` (`delay`); `package.json` |
| No retry | No retry/backoff exists anywhere in the path: a failed request sets an error state and the call ends | One shot per keystroke-pause; failures are surfaced, not retried | llm-ls main.rs (`request_completion`); `src/extension.ts` |
| Streaming | Requests are single POSTs with `stream: false` forced for Ollama/OpenAI/LlamaCpp (`build_body` inserts `"stream": false`); no SSE handling exists | Non-streaming completions only — a streaming-only endpoint will fail | llm-ls `crates/llm-ls/src/backend.rs` (`build_body`) |
| Body construction | `build_body` inserts `inputs` (+ `parameters.return_full_text: false`) for HF/TGI, and `prompt` + `model` + `stream:false` for Ollama/OpenAI/LlamaCpp; `llm.requestBody` is spread in and "sent as is" | Arbitrary provider parameters ride along per model | backend.rs (`build_body`); `package.json` (`llm.requestBody`) |
| Auth headers | `Authorization: Bearer {api_token}` when a token exists; `User-Agent: {NAME}/{VERSION}; rust/unknown; ide/{ide}` | The HF/login token is the bearer for whatever endpoint is configured | backend.rs (`build_*_headers`) |
| TLS bypass | `llm.tlsSkipVerifyInsecure` (default false) selects `unsafe_http_client` built with `.danger_accept_invalid_certs(true)` | A per-setting TLS bypass exists — a security-relevant switch | llm-ls main.rs (client construction) |
| LSP transport | `llm-ls` spawned over stdio (bundled binary path or `llm.lsp.binaryPath`, `~` expanded); env `RUST_BACKTRACE=1` and `LLM_LOG_LEVEL` from `llm.lsp.logLevel` (default `warn`); `--socket <port>` mode binds `127.0.0.1:{port}` (set `llm.lsp.port` client-side) | The binary path, port and log level are config | `src/extension.ts`; llm-ls main.rs |

## Credential handling and rate limits

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| Token storage | The API token is stored in VS Code's secret storage (`ctx.secrets`, key `apiToken`), never in settings | No credential lands in `settings.json` | `src/extension.ts` |
| Token sources | `Llm: Login` reads `~/.cache/huggingface/token` first ("Llm: Logged in from cache: ~/.cache/huggingface/token …") and otherwise prompts | A `huggingface-cli` login is inherited | `src/extension.ts`; README ("HF API token") |
| Token as provider key | The stored token is passed to the LSP as `apiToken` and becomes the `Bearer` header for the configured backend | One token serves whichever endpoint `llm.url` names | `src/extension.ts`; backend.rs |
| Tokenizer auth | `tokenizer.api_token: null` means "use the token you set with `Llm: Login`"; the extension injects the secret when `repository` is set and `api_token` is null | Tokenizer downloads authenticate with the same credential | `src/extension.ts`; README ("Tokenizer") |
| Unauthenticated warning | Once per hour (`MAX_WARNING_REPEAT = 3600` s), when no token is set and the HF default URL is used: "You are currently unauthenticated and will get rate limited…" | The only rate-limit mechanism is this advisory + HF's own throttling | llm-ls main.rs |
| Tier guidance | README: "When using the Inference API, you will probably encounter some limitations. Subscribe to the *PRO* plan to avoid getting rate limited in the free tier." | Tier guidance is documentation, not client behaviour | README |

## The operator's "every provider" test — what llm-vscode DOES accept

llm-vscode is the strongest case in this batch: it is OSS and its documented
settings express a full provider configuration.

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|---|
| 1. Backend + URL + model (the primary channel) | `llm.backend = "openai"` + `llm.url = "https://your-endpoint/v1"` + `llm.modelId = "your-model"` (+ `llm.requestBody` for provider parameters) — documented as "any OpenAI compatible API (e.g. llama-cpp-python)" | **Any** OpenAI-compatible provider is configurable through settings | README ("Backend"); `package.json`; backend.rs (`build_body`, `build_url`) |
| 2. Ollama / TGI / HF | `llm.backend = "ollama"` (`{url}/api/generate`), `"tgi"`, or the default `huggingface` (`{url}/models/{model}`) | Four first-class backends, each with its own body shape | README; llm-ls `llm_ls.rs` |
| 3. Credential | The `Llm: Login` token becomes the Bearer header for the configured URL; alternatively point `llm.url` at a local server that needs no key | The key is not tied to HF | `src/extension.ts`; backend.rs |
| 4. Per-model parameter presets | `llm.requestBody` is merged verbatim into the POST body (e.g. `{"parameters": {"max_new_tokens": 60, "temperature": 0.2, "top_p": 0.95}}`) | Provider-native options pass through unmodified | `package.json`; backend.rs |
| 5. Tokenizer/context sizing | `llm.tokenizer` (local path / HF repo / URL) + `llm.contextWindow` | The prompt is bounded by the tokenizer of the configured model | README; llm-ls main.rs (`build_prompt`) |
| 6. Templates | `llm.configTemplate` dropdown (StarCoder2-15B, CodeLlama-13B, Phind, WizardCoder, DeepSeek-Coder, Ollama CodeLlama, Custom) rewrites the settings to Global scope | One-click provider/model presets | `package.json`; `src/configTemplates.ts`; `src/extension.ts` |
| 7. Document scope | `llm.documentFilter` + `llm.enableAutoSuggest` | Suggestions can be limited to file patterns | `package.json`; README |

**Gap:** none for OpenAI-compatible providers — this client takes a base URL, a
model id, a bearer token, and an arbitrary request body through documented
settings, and the URL construction handles path completion. (Documentation
limitation: the folder's README says the repo was not found; the actual repo is
`huggingface/llm-vscode`, Apache-2.0, and all rows above cite it. The README was
left untouched per instructions.)

## Not established

- Concurrency limits: the extension fires one request per keystroke-pause; no
  parallel-request cap is documented.
- Session/state handling beyond the LSP document map and the VS Code secret
  store is not documented.
- Pagination/idempotency: not applicable to single-shot completions and not
  documented.
- MCP: not supported by this extension (it is a completion provider; no MCP
  surface exists in either repository).