# GPT4ALL — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Every string below is **verbatim from `gpt4all-chat/src/server.cpp`** — the
OpenAI-compatible server built into the GPT4All desktop application
(`/home/omega/.cache/docs/gpt4all-server.cpp`, re-downloaded and diffed
**byte-identical** to upstream `main` on 2026-12-14). GPT4All publishes no error
documentation; the source is the specification. No live server was run on this
host (the server needs the Qt app, a display and a downloaded model).

The envelope is OpenAI-shaped **with a fixed `type`**: every `InvalidRequestError`
body is `{"error": {"message": …, "type": "invalid_request_error", "param": null,
"code": null}}` — `type` is the constant string `invalid_request_error`, and
`param`/`code` are always null apart from the one `method_not_supported` case.
The two 405 routes and the "no body" statuses (401/500) are the only places the
shape differs.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `400` | `Unrecognized request argument supplied: <key>` | The parser takes keys off the CBOR map as it goes and rejects whatever is left — **unknown fields are fatal, not ignored**. The first remaining key is named. | Remove the unrecognized argument; the supported set is small (see status-codes.md). | `server.cpp` (`BaseCompletionRequest::parse`: `if (!request.isEmpty()) throw InvalidRequestError(fmt::format("Unrecognized request argument supplied: {}", request.keys().constFirst().toString()))`) |
| `400` | `you must provide a model parameter` · `you must provide a messages parameter` · `you must provide a prompt parameter` · `you must provide a role parameter` · `you must provide a content parameter` | A required field is missing or null. `model`, `prompt` (completions), `messages` (chat), and per-message `role`/`content` are the required fields. | Send the named parameter. | `server.cpp` (`takeValue`: `if (required && value.isNull()) throw InvalidRequestError(fmt::format("you must provide a {} parameter", key))`) |
| `400` | `'<value>' is not of type '<type>' - '<key>'` (type names: `boolean`, `integer`, `number`, `string`, `array`, `object`) | Type mismatch on a named field. Note the message embeds the *offending value*, not just the name. | Fix the field's type. | `server.cpp` (`takeValue` type check + `s_typeNames` map) |
| `400` | `<num> is less than the minimum of <min> - '<key>'` · `<num> is greater than the maximum of <max> - '<key>'` | Range violation. Enforced ranges: `frequency_penalty` −2..2 (though any non-zero value then trips its "not supported" error), `max_tokens` min 1, `n` min 1, `temperature` 0..2, `top_p`/`min_p` 0..1, `logprobs` min 0, `top_logprobs` min 0. | Fix the value. | `server.cpp` (`takeValue` min/max checks; the ranges are in the `reqValue` calls) |
| `400` | `error parsing request JSON: <error string>` · `error parsing request JSON: not an object` | The body is not valid JSON, or is valid JSON but not a JSON object. The second variant is hard-coded for the `.isObject()` failure; the first is Qt's `QJsonParseError::errorString()`. | Send a well-formed JSON object. | `server.cpp` (`requestFromJson`) |
| `400` | `Invalid type for 'messages': expected a non-empty array of objects, but got '<value>' instead.` | `messages` is present but is not a non-empty array. | Send a non-empty array of message objects. | `server.cpp` (`ChatRequest::parseImpl`) |
| `400` | `Invalid type for 'messages[<i>]': expected an object, but got '<value>' instead.` | Element `<i>` of `messages` is not an object; the offending value is quoted. | Fix that element. | `server.cpp` (`ChatRequest::parseImpl`) |
| `400` | `Invalid 'messages[<i>].role': expected one of 'system', 'assistant', or 'user', but got '<value>' instead.` | Only three roles exist in this implementation — note there is **no `tool` role and no `function` role** (unlike OpenAI). | Map tool/function history into user/assistant messages, or drop it. | `server.cpp` (`ChatRequest::parseImpl`, the role else-branch) |
| `400` | `Invalid 'messages[<i>]': unrecognized key: '<key>'` | A message object carries a key beyond `role`/`content` (e.g. `name`, `tool_calls`, `tool_call_id`). | Strip per-message extra keys. | `server.cpp` (`ChatRequest::parseImpl`, `msg.isEmpty()` check after taking `role`/`content`) |
| `400` | `The 'top_logprobs' parameter is only allowed when 'logprobs' is enabled.` | `top_logprobs` sent without `logprobs` (and `logprobs` itself is rejected outright below). | Drop both; logprobs are unsupported. | `server.cpp` (`ChatRequest::parseImpl`) |
| `400` | `You requested that the server return more choices than it will generate (HINT: you must set 'n' (currently <n>) to be at most 'best_of' (currently <b>), or omit either parameter if you don't specifically want to use them.)` | `n > best_of` on completions. | Equalize or drop the pair. | `server.cpp` (`CompletionRequest::parseImpl`, the `n`/`best_of` comparison) |
| `400` | `'stream' is not supported` | `stream: true` — **GPT4All's built-in server cannot stream**. | Drop `stream`; the whole response arrives at once. | `server.cpp` (`BaseCompletionRequest::parseImpl`: `value = reqValue("stream", Boolean); if (value.isTrue()) throw InvalidRequestError("'stream' is not supported")`) |
| `400` | `'stop' is not supported` · `'seed' is not supported` · `'stream_options' is not supported` · `'frequency_penalty' is not supported` · `'presence_penalty' is not supported` | Unsupported generation parameters. `frequency_penalty`/`presence_penalty` are rejected when present **and non-zero** (a zero passes through); the others are rejected when present at all. | Remove them; sampling is largely server-side (see behaviours.md). | `server.cpp` (`BaseCompletionRequest::parseImpl`) |
| `400` | `'best_of' is not supported` · `'logit_bias' is not supported` · `'logprobs' is not supported` · `'suffix' is not supported` | Unsupported completions parameters. `suffix` is rejected only when non-empty; `best_of` is rejected when `best_of > n` (below that it is simply ignored — the message only appears in one direction). | Remove them. | `server.cpp` (`CompletionRequest::parseImpl`) |
| `400` | `'tools' is not supported` · `'tool_choice' is not supported` · `'functions' is not supported` · `'function_call' is not supported` · `'response_format' is not supported` · `'logit_bias' is not supported` | Unsupported chat parameters — **GPT4All's API server has no tool-calling and no structured-output surface**. (`service_tier` and `parallel_tool_calls` are *validated but ignored*, and `user` is likewise accepted and unused.) | Use plain chat completions; tool calling needs a different runtime. | `server.cpp` (`ChatRequest::parseImpl`) |
| `405` | `{"error": {"message": "Only POST requests are accepted.", "type": "invalid_request_error", "param": null, "code": "method_not_supported"}}` | `GET` on `/v1/completions` or `/v1/chat/completions`. | Use POST. | `server.cpp` (hand-written JSON on the GET routes) |
| `405` | `{"error": {"message": "Not allowed to POST on /v1/models. (HINT: Perhaps you meant to use a different HTTP method?)", "type": "invalid_request_error", "param": null, "code": null}}` · the same with `/v1/models/*` | `POST` on the model routes. | Use GET. | `server.cpp` (hand-written JSON) |
| `401` | *(empty body — the bare status code)* | `serverChat` is false: the API is switched off in the app's settings. This is the default state of a fresh installation. | Enable the server in the GPT4All settings UI. No credential exists to send. | `server.cpp` (the `serverChat()` gate on every route) · `mysettings.cpp` (`{ "serverChat", false }` default) |
| `500` | *(empty body — the bare status code)* | One of: no default model (`modelInfo.filename().isEmpty()`), a failed model load, or an exception from the generation backend. The human-readable text exists only **outside** the HTTP response: `ERROR: couldn't load default model <requested model>` and `ERROR: couldn't load model <name>` go to `std::cerr`, and a generation exception's text goes to the app's chat UI (`m_chatModel->setResponseValue(e.what())`) — the caller sees neither. | Check the desktop app's log. Because the body is empty, distinguish causes only by the app's stderr; after loading a model, the same request can succeed, so a retry-after-fix is the correct move. | `server.cpp` (`makeError`, the two error paths in both handlers) |
| `200` (models list) | `{"object":"list","data":[{"id":"<name>","object":"model","created":0,"owned_by":"humanity","root":"<name>","parent":null,"permissions":[{"id":"placeholder","object":"model_permission","created":0,"allow_create_engine":false,"allow_sampling":false,"allow_logprobs":false,"allow_search_indices":false,"allow_view":true,"allow_fine_tuning":false,"organization":"*","group":null,"is_blocking":false}]}]}` | The installed-model list; `owned_by: "humanity"` is a hard-coded constant, and the permission object is a literal placeholder. | Everything is `allow_view`-only and non-configurable: treat permissions as decoration. | `server.cpp` (`modelToJson`) |
| `200` (single model) | The same object for a match; **an empty JSON object `{}` when no model matches** (`GET /v1/models/<id>` with an unknown id iterates, finds nothing, and returns the default-constructed `QJsonObject`) | `GET /v1/models/<unknown>` answers `{}` — a 200 with an empty body, not a 404. | Treat `{}` as "unknown model"; there is no 404 path. | `server.cpp` (`/v1/models/<arg>` route) |
| `200` (completion) | `{"id":"placeholder","object":"text_completion","created":<epoch seconds>,"model":"<the model that actually served>","choices":[{"index":0,"text":"<prompt prefix when echo>","logprobs":null,"finish_reason":<"length" or "stop">}],"usage":{…}}` | `id` is the constant `"placeholder"`; `created` is `QDateTime::currentSecsSinceEpoch()`; `finish_reason` is `"length"` iff `responseTokens == request.max_tokens` else `"stop"` (an equality check, not a ≥ check). | Do not rely on `id` for idempotency; read `model` to detect the silent default-model fallback. | `server.cpp` (`handleCompletionRequest`) |
| `200` (chat) | `{"id":"placeholder","object":"chat.completion","created":<epoch>,"model":"<served model>","choices":[{"index":0,"message":{"role":"assistant","content":"<text>"},"finish_reason":…,"logprobs":null,"references":[…]}],…}` | Chat shape, with one addition: when `localDocsShowReferences()` is on, each choice gains a **`references`** array of LocalDocs hits (`file`, `title`, `author`, `date`, `text`, `page`, `from`, `to`) — or `null` when empty. | The `references` field is a GPT4All extension that an OpenAI client will ignore; a GPT4All-aware client can use it for citations. | `server.cpp` (`handleChatRequest`, `resultToJson`) |

## Not established

- **Any live capture of these strings.** No GPT4All server was run on this host
  (Qt app + display + model required); every row above is source-verbatim.
  Checked: the whole `server.cpp` against upstream `main` (identical,
  2026-12-14).
- **The exact `std::cerr` formatting of the model-load errors** (the strings
  are in the source; the surrounding log format — timestamps, Qt category — is
  the app's logger and was not observed). Checked: `server.cpp`.
- **The settings-UI label** that toggles `serverChat` (the QML/key name is
  `serverChat`; the visible label text was not captured). Checked:
  `mysettings.cpp` defaults table.
- **Any rate-limit, retry, overload or capacity message of any kind.** None
  exists in the source. Checked: the whole of `server.cpp` and `mysettings.cpp`.
- **The legacy `gpt4all-api` FastAPI server's messages.** It was removed from
  the repository; its README (pinned commit, captured 2026-12-14) carries the
  deprecation notice but no error documentation, and its source is no longer in
  the tree. Checked: the repo listing (404) and the pinned README
  (`/tmp/gpt4all-api-readme.md`).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.