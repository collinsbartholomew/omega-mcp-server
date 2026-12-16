# GPT4ALL — behaviours

Everything else that affects agentic work, so long as the original platform
documents it: rate limits and the headers that report them, retry and backoff
semantics, streaming behaviour, concurrency limits, tier transitions, timeouts,
pagination, idempotency, and every scenario that changes what a call should do.

GPT4All's docs cover the desktop app and the Python bindings and nothing about
the HTTP server, so every behaviour below is derived from the **server's own
source** — the executable specification — and re-verified against upstream on
2026-12-14 (`gpt4all-chat/src/server.cpp`, byte-identical to the original
capture at `/home/omega/.cache/docs/gpt4all-server.cpp`; defaults from
`gpt4all-chat/src/mysettings.cpp`). No live server was run on this host.

The behaviours that dominate routing: **the API ships inside the desktop app
and is off by default** (401 everywhere until toggled); it binds **loopback
only, on port 4891**; it **cannot stream** and has **no tool calling**; sampling
parameters come from the **app's settings UI, not the request**; an **unknown
model silently falls back to the default**; generation is **serialized through
the single loaded model in the GUI's own context**; and there is **no rate
limit, retry, idempotency, pagination or authentication of any kind**.

## Behaviours

| Behaviour | What it is | Effect on routing | Evidence |
|---|---|---|---|
| API is opt-in (off by default) | The server exists inside the GPT4All chat application and is gated by the `serverChat` setting, whose **default is `false`**. While off, every route (including `GET /v1/models` and both 405 routes) answers `401` with an empty body. | A default GPT4All installation refuses every OpenAI-style call with a body-less 401. A routing layer must not read the 401 as "bad key" — there is no key; it means "server disabled". | `gpt4all-chat/src/mysettings.cpp` (defaults table: `{ "serverChat", false }`) · `server.cpp` (identical gate on every route) |
| Default port 4891, loopback only | `Server::start` reads `MySettings::networkPort()` (**default 4891**), has a `QTcpServer` listen on `QHostAddress::LocalHost` (127.0.0.1 — hard-coded; no flag, no remote bind in this file), then binds the `QHttpServer`. Boot failures log `Server ERROR: Failed to listen on port <port>` / `Server ERROR: Failed to HTTP server to socket <port>` and the API silently does not come up. | The port matches this folder's inventory (`http://localhost:4891/v1`), confirmed from source. The server is unreachable off-host by construction, so no TLS and no exposure decision exists at this layer. | `server.cpp` (`Server::start`) · `mysettings.cpp` (`{ "networkPort", 4891 }`) |
| Port collision = no server | The listen failure path only `qWarning()`s and returns — the server never starts. Unlike TGENWEBUI's random-port fallback, GPT4All has none. | If 4891 is taken (e.g. by the legacy Docker API), the app's API is absent: connection-refused, not a different port. | `server.cpp` (`Server::start` failure branch) |
| Endpoint inventory | `GET /v1/models`, `GET /v1/models/<arg>`, `POST /v1/completions`, `POST /v1/chat/completions` — that is the entire surface. No embeddings, images, audio, moderation, rerank, tokenize, health, models-load, or Anthropic surface. | A client that expects `/v1/embeddings` or `/v1/responses` gets the framework's default for an unregistered path (Qt `QHttpServer`'s 404, not a documented body). | `server.cpp` (the eight route registrations, including the four 405 method-routes) |
| CORS: reflect any origin | An after-request handler appends `Access-Control-Allow-Origin: *` to **every** response (including errors). | Browser clients work from any origin without a preflight contract — unlike a localhost-pinned default (TGENWEBUI) or llama.cpp's configurable defaults. | `server.cpp` (`addAfterRequestHandler`) |
| Authentication: none | There is no key, token, cookie or signature check anywhere in the server; the only access control is the on/off `serverChat` gate. | Anyone who can reach port 4891 on the host can use the full API — mitigate with the loopback bind or a reverse proxy. The legacy Docker API's example was `openai.api_key = "not needed for a local LLM"`. | `server.cpp` (no auth code in any route) · legacy `gpt4all-api` README (pinned commit, captured 2026-12-14) |
| Model selection: exact name/filename, silent default fallback | Both inference handlers loop the **selectable model list** (installed models only) and match `request.model` against `info.name()` **or** `info.filename()`; on no match, `defaultModelInfo()` is used — no error, no warning to the caller, and the response's `model` field reports the default. | A typo'd model name returns a **200 served by whatever model is the app default**. Callers that must pin a model should read the response's `model` field; there is no 404 to route on. | `server.cpp` (`handleCompletionRequest`/`handleChatRequest` resolution loops) |
| Model loading is stateful and blocking | Both handlers call `setShouldBeLoaded(true)` and then `loadModel(modelInfo)`; the source notes "this resets the context, regardless of whether this model is already loaded", and `requestResetResponseState()` blocks on a queued connection. Model switching is a **global state change on the running app**, not a per-request parameter. | Two requests naming different models interleave through one loaded model; the second load evicts/resets the first's context. A multi-model workflow is inherently serialized behind the GUI app's single model slot. | `server.cpp` (the load sequence in both handlers) |
| Sampling comes from the UI, not the request | The generated `LLModel::PromptContext` takes `n_predict` from `max_tokens` and `temp`/`top_p`/`min_p` from the request, but `top_k`, `n_batch`, `repeat_penalty` and `repeat_last_n` from `MySettings` (the app's per-model settings). The source's own comment: "FIXME(jared): taking parameters from the UI inhibits reproducibility of results". | A request cannot pin `top_k`/`repeat_penalty`; results depend on host-side GUI state. Two hosts with different settings answer the same prompt differently. | `server.cpp` (the `promptCtx` initializers in both handlers, with the FIXME) |
| Response fields | `id` is the constant `"placeholder"`; `created` is epoch seconds; `usage` counts prompt/completion/total tokens; `finish_reason` is `"length"` when `responseTokens == request.max_tokens` else `"stop"`; `logprobs` is `null` in every choice; `echo: true` on completions prefixes the prompt onto the text. | No usable idempotency key exists (`id` is constant); `finish_reason` is an equality test, so a generation that stops one token *before* `max_tokens` reports `"stop"`. | `server.cpp` (the response builders) |
| Chat surface scope | `messages` supports exactly the roles `system`, `user`, `assistant`; `tools`, `tool_choice`, `functions`, `function_call`, `response_format`, `logit_bias`, `logprobs`, `top_logprobs` (alone), `best_of`, `suffix` (non-empty), `seed`, `stop`, `stream`, `stream_options`, `frequency_penalty`/`presence_penalty` (non-zero) are all rejected at 400. `user`, `service_tier` and `parallel_tool_calls` are validated-and-ignored. | This is one of the most restrictive OpenAI-compatible surfaces in the inventory: **no streaming and no tool calling at all**, and a small parameter set that is enforced by 400 rather than ignored. | `server.cpp` (`ChatRequest::parseImpl`, `BaseCompletionRequest::parseImpl`, `CompletionRequest::parseImpl`) |
| Streaming: not supported | `stream: true` is a 400 (`'stream' is not supported`). There is no SSE path, no chunked path, and no `stream_options`. | Clients must use non-streaming mode; the whole completion arrives in one response. A streaming-only client (many agent harnesses) cannot use this backend as-is. | `server.cpp` (`BaseCompletionRequest::parseImpl`) |
| Concurrency | No concurrency limit, queue or admission control exists in the server; requests are handled on the Qt event loop/threads the app runs. The *effective* serialization comes from the single loaded model and the reset-response-state handoff, not from any limiter. | No 429-style rejection to bench; the risk is silent cross-request interference through shared model/chat state, not a documented limit. | `server.cpp` (no limiter; the blocking `requestResetResponseState` connection) · absence verified across the file |
| Rate limits, retry, backoff, idempotency, pagination | **None documented or implemented.** No `Retry-After`, no rate headers, no idempotency keys, no page/cursor parameters on `/v1/models`. | The router gets no platform guidance; a retry policy for 500s (model not loaded yet) is entirely the caller's, since no header signals when a retry is useful. | Absence verified across `server.cpp`, `mysettings.cpp`, the desktop docs and the legacy API README (captured 2026-12-14) |
| Timeouts | No server-side request timeout exists; a long generation simply holds the response open. | A hung backend holds the HTTP request open indefinitely — the only ceiling is whatever the caller's own client sets. | Absence verified across `server.cpp` |
| Tier transitions / billing | No tiers, plans, balances or usage accounting — GPT4All is free software with cloud-free local inference ("No API calls or GPUs required"). | Nothing to bench tier-wise; no spend surface exists. | README (cached capture, `/home/omega/.cache/docs/gpt4all-readme.md`) · absence in `server.cpp` |
| LocalDocs references in chat responses | When `localDocsShowReferences()` is enabled, each chat choice carries a `references` array of LocalDocs hits (`file`, `title`, `author`, `date`, `text`, `page`, `from`, `to`), or `null` when empty. | The chat endpoint doubles as a LocalDocs RAG surface: a chat response can contain citation data an OpenAI client will silently drop. | `server.cpp` (`resultToJson`, `handleChatRequest`) |
| System requirements shape the deployment | "The Windows and Linux builds require Intel Core i3 2nd Gen / AMD Bulldozer, or better"; the Linux build "is x86-64 only (no ARM)"; macOS "requires Monterey 12.6 or newer. Best results with Apple Silicon M-series processors." The README's own pointer: "See the full System Requirements … for more details." | A host that cannot run the app cannot run the API at all — the failure mode is "no server", not "server error". | README (cached capture) |
| The Python bindings are a separate surface | `pip install gpt4all` + `from gpt4all import GPT4All` gives in-process inference (`model.chat_session()`, `model.generate(...)`) — **no HTTP**. The HTTP API is the desktop app's. | Choosing the bindings vs the server is choosing an embedding vs an HTTP target; only the latter carries the status surface in this folder. | README (cached capture) |
| Legacy Docker API server (historical) | `gpt4all-api` was a FastAPI+Docker OpenAI-compatible server (announced "June 28th, 2023"), now **removed from the repository** — the README links it only at the pinned commit `cef74c2b…`. Its own README carried: "NOTICE: We are considering to deprecate this API as it has become challenging to maintain and test." Docs were served at `localhost:80/docs` and the example base URL was the same `http://localhost:4891/v1`. | Deployments still citing the Docker images are on a frozen, deprecated code path; the supported surface is the desktop app's built-in server described in this folder. | README (cached capture, release-history entry + pinned link) · legacy README captured 2026-12-14 (`/tmp/gpt4all-api-readme.md`) · repo listing (404, 2026-12-14) |

## Not established

- **Any live behaviour** (bodies as they arrive over the wire, the 401's exact
  header set, the framework 404 for unregistered paths, response timing). The
  server ships inside the Qt desktop application; none was run on this host —
  no display, no model, and installing the GUI app was outside this pass.
  Checked: the desktop docs (no server documentation exists there), the source,
  and the repo tree.
- **The settings-UI label and location of the `serverChat` toggle** (the key
  name and default are source-facts; the visible control's wording was not
  captured). Checked: `mysettings.cpp`; the QML sources were not fetched.
- **Whether the port or bind address can be changed beyond the settings key**
  (only `networkPort`'s existence and 4891 default are confirmed; no CLI/env
  surface for it appears in `server.cpp`). Checked: `server.cpp`,
  `mysettings.cpp`.
- **Any 404 body for an unregistered path** — the `QHttpServer` default is not
  documented by GPT4All and was not observed live. Checked: the route
  registrations (only four paths exist).
- **Behaviour with two models requested in quick succession** (loads are
  blocking and context-resetting per the source; the HTTP-visible interleaving
  was not measured). Checked: `server.cpp`'s load sequence.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.