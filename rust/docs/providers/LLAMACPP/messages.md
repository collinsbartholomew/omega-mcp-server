# LLAMACPP — messages

The literal message text or shape this provider returns, mapped to the status code
that carries it, so a message can be recognised rather than guessed at. The
bridge answers a provider's own words when it relays an error; this table is how
a reader knows which words mean what.

Every string below is verbatim from llama.cpp's own `tools/server/README.md`. The
envelope contract is OpenAI's: "`llama-server` returns errors in the same format
as OAI: https://github.com/openai/openai-openapi" — an `error` object with
`code`, `message` and `type` — extended with llama.cpp-specific `type` values.
No invented text.

## Messages

| Status | Message (verbatim where possible) | What it means | What the caller must do | Evidence |
|---|---|---|---|---|
| `401` | `{"error": {"code": 401, "message": "Invalid API Key", "type": "authentication_error"}}` | The server runs with `--api-key` / `LLAMA_API_KEY` / `--api-key-file` and the request's credential is absent or wrong. Multiple keys are supported (comma-separated list, or one per line in the key file, `#` comments allowed). | Send a configured key; if several keys exist, rotate through them per deployment policy. Remember `GET /health` never checks the key. | `tools/server/README.md` "API errors" (fetched 2026-12-13; captured at `/home/omega/.cache/docs/llamacpp-server.md`) |
| `400` | `{"error": {"code": 400, "message": "Failed to parse grammar", "type": "invalid_request_error"}}` | Invalid grammar (GBNF) was sent to the native `/completions` endpoint. | Fix the grammar payload; re-sending cannot succeed. | `/home/omega/.cache/docs/llamacpp-server.md` (custom error types, "Interactive mode") |
| `501` | `{"error": {"code": 501, "message": "This server does not support metrics endpoint.", "type": "not_supported_error"}}` | `/metrics` (or `/slots`) is disabled on this server: `/metrics` needs the `--metrics` flag (default disabled) and `/slots` can be turned off with `--no-slots` (default enabled). | Enable the flag at startup or drop the call; a 501 here is configuration, not load — do not retry. | `/home/omega/.cache/docs/llamacpp-server.md` (custom error types; `--metrics`, `--slots`, `--no-slots` params) |
| `503` | `{"error": {"code": 503, "message": "Loading model", "type": "unavailable_error"}}` | `GET /health` while the model is still loading. | Poll `/health` until it answers `{"status": "ok"}` (200); no `Retry-After` is documented. | `/home/omega/.cache/docs/llamacpp-server.md` (GET /health response format) |
| `200` (health) | `{"status": "ok"}` | The model is loaded and the server is ready. | Safe to send work. | `/home/omega/.cache/docs/llamacpp-server.md` (GET /health response format) |
| Generic shape | `{"error": {"code": <n>, "message": "<text>", "type": "<type>"}}` — "the same format as OAI", with custom llama.cpp types "specific to functionalities of llama.cpp" beyond OAI's error types. | The envelope is stable even where the strings are undocumented. | Classify by `type` first (`authentication_error`, `invalid_request_error`, `not_supported_error`, `unavailable_error`), then `code`; for undocumented strings, relay the message verbatim rather than mapping it to a guess. | `/home/omega/.cache/docs/llamacpp-server.md` ("API errors": "Apart from error types supported by OAI, we also have custom types that are specific to functionalities of llama.cpp") |

## Not established

- **The `404`/unknown-model text** on the OpenAI-compatible surface or in router mode. No verbatim body is printed anywhere in the README. Checked: the whole captured file (status-code grep finds only 200/400/401/501/503).
- **The text for a full slot pool at request time** (as opposed to the `/slots?fail_on_no_slot=1` probe). The 503-with-no-slot behaviour is documented for the slots endpoint only; the inference-time answer is not. Checked: GET /slots section.
- **A `429` or rate-limit message of any kind.** Not documented; the runtime has no account-level metering. Checked: the whole captured file.
- **Any live capture.** No llama-server was run from this host during this pass. Checked: no listener on the documented port during the pass; the folder rests on the README captured 2026-12-13 (URL re-verified 2026-12-14).

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.