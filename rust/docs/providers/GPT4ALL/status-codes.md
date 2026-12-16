# GPT4ALL — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

GPT4All publishes **no error documentation**: its docs site covers the desktop
app and the Python bindings, and nothing about the HTTP server's failure modes.
The status map below is reconstructed from the **API server's own source** —
the platform's executable specification — and was **re-verified against the
current upstream tree on 2026-12-14**: `gpt4all-chat/src/server.cpp` (853 lines,
byte-identical to the capture from the original pass,
`/home/omega/.cache/docs/gpt4all-server.cpp`, re-downloaded and diffed
identical), with defaults from `gpt4all-chat/src/mysettings.cpp` (re-fetched
2026-12-14). No live server was run on this host (the server lives inside the
Qt desktop application; no display or model was provisioned), so every row is
source-derived — and the source is unusually explicit: every rejection body is
a literal string in the code.

The routing-relevant shape of this surface:

- **The server is disabled by default** (`serverChat: false`), and while it is
  disabled **every route answers 401 with an empty body** — not a JSON error.
- **400 is strict schema rejection**: unknown keys, wrong types, out-of-range
  values and *any* unsupported OpenAI parameter are all `400` with the
  OpenAI-shaped envelope. GPT4All rejects most of the OpenAI parameter surface
  (`stream`, `stop`, `seed`, `tools`, `functions`, `response_format`,
  `logprobs`, …) that other providers accept.
- **500 is an empty body**: every backend failure (model cannot load,
  generation throws) answers `500` with `Content-Length: 0` — the real error
  text goes to the application's log/UI, never to the HTTP caller.
- **There is no 429, no 503, no rate limit and no retry guidance of any kind.**

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. `GET /v1/models` answers `{"object":"list","data":[…]}` (only *installed* models appear; each entry carries `id`/`object`/`created`/`owned_by`/`root`/`parent`/`permissions`, with `created: 0`, `owned_by: "humanity"` and a placeholder permission object). `POST /v1/completions` answers `{"id":"placeholder","object":"text_completion","created":<epoch>,"model":<loaded model>,…}` and `POST /v1/chat/completions` answers the same with `"object":"chat.completion"` and an assistant `message`. | Info | Use the response's `model` field to learn **which model actually served** the request (see the unknown-model row at 200/500: an unmatched model name silently falls back to the default). | `gpt4all-chat/src/server.cpp` (`modelToJson`, `handleCompletionRequest`, `handleChatRequest` — captured `/home/omega/.cache/docs/gpt4all-server.cpp`; re-verified identical to upstream `main` 2026-12-14) |
| `401` | Unauthorized — **the server-disabled gate**: every route starts with `if (!MySettings::globalInstance()->serverChat()) return QHttpServerResponse(QHttpServerResponder::StatusCode::Unauthorized);` and `serverChat` defaults to **false**. The response is the bare status code — **no body, no `WWW-Authenticate` header** (nothing in the code sets one). | Error (PERMANENT REJECTION — the deployment has the API switched off) | Enable the server in the GPT4All app's settings (the "server" toggle behind `serverChat`); there is no key to send. This is the single most likely status on a default installation: a fresh GPT4All install answers 401 with an empty body on every OpenAI-style call. | `gpt4all-chat/src/server.cpp` (all four inference routes + both 405 routes begin with the identical `serverChat()` check) · `gpt4all-chat/src/mysettings.cpp` (defaults table: `{ "networkPort", 4891 }`, `{ "serverChat", false }`) |
| `400` | Bad Request — the app's own `InvalidRequestError` (a `std::invalid_argument` subclass), serialized as `{"error": {"message": <exception text>, "type": "invalid_request_error", "param": null, "code": null}}`. Strict parsing means **anything unexpected is a 400**: unknown keys (`Unrecognized request argument supplied: <key>`), missing required fields (`you must provide a <key> parameter`), type mismatches (`'<value>' is not of type '<type>' - '<key>'`), range violations (`<num> is less than the minimum of <min> - '<key>'`, `… greater than the maximum of <max> …`), malformed JSON (`error parsing request JSON: <reason>`), and every unsupported parameter (see messages.md for the full verbatim list, including `'stream' is not supported`, `'stop' is not supported`, `'tools' is not supported`, `'response_format' is not supported`). | Error (PERMANENT REJECTION of this attempt) | Fix the request to the **small supported parameter set** (`model`, `max_tokens`, `temperature`, `top_p`, `min_p`, `n`; plus `prompt`/`echo` for completions and `messages` for chat). Re-sending the identical body cannot succeed. | `gpt4all-chat/src/server.cpp` (`InvalidRequestError::asResponse`, `BaseCompletionRequest::parseImpl`, `takeValue`, `CompletionRequest::parseImpl`, `ChatRequest::parseImpl`, `requestFromJson`) |
| `405` | Method Not Allowed — documented by hand-written JSON bodies: `POST /v1/models` → `{"error": {"message": "Not allowed to POST on /v1/models. (HINT: Perhaps you meant to use a different HTTP method?)", "type": "invalid_request_error", "param": null, "code": null}}`; `POST /v1/models/<id>` → the same for `/v1/models/*`; `GET /v1/completions` and `GET /v1/chat/completions` → `{"error": {"message": "Only POST requests are accepted.", "type": "invalid_request_error", "param": null, "code": "method_not_supported"}}`. (These routes also carry the `serverChat()` 401 gate, identical to the rest.) | Error (PERMANENT REJECTION — method error) | Use the documented method for the path. Note this is the **only** place a GPT4All error body carries a non-null `code` (`method_not_supported`). | `gpt4all-chat/src/server.cpp` (the four after-routes, verbatim JSON) |
| `500` | Internal Server Error — **with an empty body**: `makeError` returns `QHttpServerResponse(StatusCode::InternalServerError)` and nothing else. It is returned for: no default model resolvable (`modelInfo.filename().isEmpty()` — no model has been downloaded/selected; the message `ERROR: couldn't load default model <name>` goes to `std::cerr`), a failed model load (`ERROR: couldn't load model <name>` on stderr), and any exception thrown by the generation backend (`promptInternal`/`promptInternalChat` — in that case the exception text is written to the app's chat UI and the response is stopped, but the HTTP caller gets the bare 500). | Error (neither a clean bench nor a clean refusal — the cause is invisible to the caller) | Diagnose from the desktop app's log. **A 500 here is capacity/deployment, not credentials or schema**: the model isn't loaded, can't load, or generation failed — so retrying *after the model is loaded* can succeed, and there is no `Retry-After` to wait for. Because the body is empty, a client cannot distinguish the three 500 causes over HTTP. | `gpt4all-chat/src/server.cpp` (`makeError`, `handleCompletionRequest`, `handleChatRequest`) |

## Not established

- **Any live capture.** No GPT4All server was run on this host during this pass:
  the API server is built into the Qt desktop application (needs a display and a
  downloaded model), none was provisioned, and the legacy standalone
  `gpt4all-api` FastAPI/Docker server was removed from the repository (the README
  links it only at the historical commit
  `cef74c2be20f5b697055d5b8b506861c7b997fab`; its README, captured 2026-12-14 at
  `/tmp/gpt4all-api-readme.md`, carries the notice "We are considering to
  deprecate this API as it has become challenging to maintain and test" and
  shows `openai.api_base = "http://localhost:4891/v1"`). Checked: the current
  repo tree (`gpt4all-api` → 404), the app source, and the desktop docs.
- **The status for an unknown model.** The source resolves `request.model`
  against `info.name()` and `info.filename()` and **falls back to the default
  model when nothing matches** — there is no 404 path and no error body for an
  unknown model; the answer's `model` field reports the default model. Whether
  a caller should treat this as a silent substitution (it is one) is the
  routing-relevant fact; the status is 200. Checked:
  `handleCompletionRequest`/`handleChatRequest` (the fallback loop and
  `defaultModelInfo()`).
- **The 409/429/503 surface.** None exists in the source: no rate limiter, no
  queue, no overload code, no conflict path. Checked: the whole of
  `server.cpp` (grep for status codes: only 200/400/401/405/500 appear).
- **Whether the port can be changed beyond the settings key.** The source binds
  `QHostAddress::LocalHost` on `MySettings::networkPort()` (default 4891) with
  no CLI flag and no non-loopback option in this file; the app's settings UI
  writes the key. Whether any other component re-binds is outside this file.
  Checked: `server.cpp` (`Server::start`) and `mysettings.cpp` (`networkPort`
  accessor/default).
- **Authentication of any kind.** There is no key, no token and no header check
  anywhere in the API server; the only gate is the `serverChat` boolean, which
  is all-or-nothing. Checked: the whole of `server.cpp`.
- **Streaming of any kind.** `stream: true` is rejected with 400
  (`'stream' is not supported`) — there is no SSE path. Checked:
  `BaseCompletionRequest::parseImpl`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.