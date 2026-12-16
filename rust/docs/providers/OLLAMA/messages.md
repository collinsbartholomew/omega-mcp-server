# OLLAMA — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Ollama's docs give the envelope shapes and two verbatim examples but not a
message catalogue — the local runtime is deliberately terse. Everything quoted
below is verbatim from `https://docs.ollama.com/api/errors` (fetched 2026-12-13,
captured at `/home/omega/.cache/docs/ollama-errors.md`); no local server was
available on this host to capture more (probe 2026-12-14: nothing on
`127.0.0.1:11434`, no `ollama` binary installed).

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| Any (local API) | `{"error": "the model failed to generate a response"}` | The documented envelope for the local API: a single `error` string property in `application/json`. | Read the `error` string; there is no `code`/`type` tree to branch on for native endpoints. | `https://docs.ollama.com/api/errors` ("Errors are returned in the `application/json` format with the following structure, with the error message in the `error` property") |
| `401` (cloud through the local server) | The 401 response "may include a `signin_url`" — a URL the user opens to sign in to Ollama. | The local server holds no cloud credential, or it is invalid; the platform offers the sign-in flow in-band. | Surface the `signin_url` to the user, or run `ollama signin`. Distinguish this from a direct-cloud 401, which is a key problem. | `https://docs.ollama.com/api/errors` ("For cloud requests through the local server, a `401` response may include a `signin_url`") |
| `403` (cloud disabled) | A bare `error` string with no `error.message` — "Errors from the local cloud proxy can return an `error` string without `error.message` when they occur before compatibility handling. Examples include `403` when cloud is disabled". | The local server had cloud disabled (`disable_ollama_cloud: true` in `~/.ollama/server.json`, or `OLLAMA_NO_CLOUD=1`); the log line `Ollama cloud disabled: true` confirms it. | Enable cloud in the server config or use local models; the caller cannot fix this — it is operator-side configuration. | `https://docs.ollama.com/api/errors` · disable procedure at `https://docs.ollama.com/faq` ("How do I disable Ollama's cloud features?") |
| `502` (cloud unreachable through the proxy) | A bare `error` string without `error.message` — "`502` when the proxy cannot reach Ollama's cloud". | The local server's outbound path to ollama.com failed. | Retry after a brief wait; check network/proxy. Handle both the bare-string and structured shapes. | `https://docs.ollama.com/api/errors` |
| Streaming (native `/api/chat`, `/api/generate`) | An NDJSON line mid-stream: `{"model":"gemma4","created_at":"2025-10-26T17:21:21.231094Z","response":"can","done":false}` … `{"error":"an error was encountered while running the model"}` | A mid-stream failure object in `application/x-ndjson`; the HTTP status is already committed (typically `200`) and "will not be changed". | Parse every stream line for an `error` key, even on 200; do not replay automatically — the caller consumed tokens before the failure. | `https://docs.ollama.com/api/errors` ("Streaming errors", with the verbatim example) |
| OpenAI-compatible endpoints | Structured objects "with fields such as `error.message` and `error.type`" (OpenAI's standard envelope). | `/v1/*` endpoints return the OpenAI-shaped error rather than the bare `error` string. | Branch on `error.type` per the OpenAI taxonomy when calling `/v1/*`; expect the native envelope on `/api/*`. | `https://docs.ollama.com/api/errors` ("OpenAI-compatible and Anthropic-compatible endpoints generally return structured error objects with fields such as `error.message` and `error.type`") |
| Anthropic-compatible endpoints | `error.type` distinguishes `authentication_error`, `permission_error`, `rate_limit_error`, `overloaded_error`. | The Anthropic-compatible surface carries a typed error. | Branch on `error.type`; a `rate_limit_error` here is the retry-with-`Retry-After` case, `overloaded_error` the transient-overload case. | `https://docs.ollama.com/api/errors` ("Anthropic-compatible errors distinguish `authentication_error`, `permission_error`, `rate_limit_error`, and `overloaded_error`") |
| Streaming (OpenAI/Anthropic-compatible) | Server-sent events (`text/event-stream`) carrying errors "using the corresponding API's event format". | The compatible surfaces do not use NDJSON error objects; they use SSE with the upstream API's error events. | Use the matching SDK's stream error handling; do not apply native-NDJSON parsing to `/v1` streams. | `https://docs.ollama.com/api/errors` ("OpenAI-compatible and Anthropic-compatible streams use server-sent events (`text/event-stream`). Handle errors in those streams using the corresponding API's event format.") |

## Not established

- **The verbatim string for a 404 "model doesn't exist".** The docs name the cause but print no body for it. Checked: the whole of `https://docs.ollama.com/api/errors` (fetched 2026-12-13); no local server to provoke it (probe 2026-12-14).
- **The verbatim strings for 400, 402, 413, 429, 500 on the local runtime.** Same situation: causes are documented, bodies are not. Checked: same page and probe.
- **Whether the local 429 exists at all.** No local rate limit is documented — the 429 row is scoped to cloud usage and balance reporting — so a verbatim local 429 string is not established. Checked: `https://docs.ollama.com/api/errors` and `https://docs.ollama.com/api/balance`.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.