# LLAMACPP — status codes

Every status code this provider returns, with the reason for it and what the caller
must do. The routing decision is only as good as this table: a status treated as
a limit when it is a rejection benches the wrong thing, and a status treated as a
rejection when it is a transient overflow drops a call that a five-second wait
would have cleared.

`llama-server` documents a small, precise set of codes. Its error envelope is
OpenAI-shaped by contract — "returns errors in the same format as OAI" — so
`error.code`, `error.message` and `error.type` travel together, and llama.cpp
extends the type vocabulary with `not_supported_error` and `unavailable_error`.

The two 503 lanes must not be confused: `Loading model` (health probe while a
model loads — a wait-and-retry signal) and the no-slot 503 (capacity — all
parallel slots are busy). Both are transient; neither is an account rejection,
because this runtime has no account.

## Codes

| Status | Meaning | Info / Warning / Error | What the caller must do | Evidence |
|---|---|---|---|---|
| `200` | Success. `GET /health` answers `{"status": "ok"}` when "the model is successfully loaded and the server is ready". | Info | Use `/health` (or `/v1/health`) as the load-completion gate before sending real work. | `tools/server/README.md` ("API Endpoints → GET /health"), fetched 2026-12-13; captured at `/home/omega/.cache/docs/llamacpp-server.md`; URL re-verified 2026-12-14 (`https://raw.githubusercontent.com/ggml-org/llama.cpp/master/tools/server/README.md` → 200) |
| `400` | Bad Request — documented case: "When the server receives invalid grammar via */completions* endpoint": `{"error": {"code": 400, "message": "Failed to parse grammar", "type": "invalid_request_error"}}`. | Error (PERMANENT REJECTION of this attempt) | Fix the grammar (GBNF) payload; re-sending the same body cannot succeed. | `/home/omega/.cache/docs/llamacpp-server.md` ("Interactive mode" section, custom error types) |
| `401` | Unauthorized — `{"error": {"code": 401, "message": "Invalid API Key", "type": "authentication_error"}}`, returned when the server runs with `--api-key` (or `LLAMA_API_KEY`, or `--api-key-file`) and the request does not carry a valid key. Multiple keys may be configured comma-separated / one per line. | Error (PERMANENT REJECTION until the credential is fixed) | Send the configured key; note `GET /health` is exempt — it "is public (no API key check)" — so a health check never validates the key. | `/home/omega/.cache/docs/llamacpp-server.md` ("API errors"; `--api-key` / `--api-key-file` params; `/health` exemption) |
| `501` | Not Implemented — llama.cpp's own `not_supported_error`: "When /metrics or /slots endpoint is disabled": `{"error": {"code": 501, "message": "This server does not support metrics endpoint.", "type": "not_supported_error"}}`. Triggered because `/metrics` requires the `--metrics` flag (default disabled) and the slots endpoint can be disabled with `--no-slots` (default enabled). | Error (PERMANENT REJECTION — the deployment lacks the endpoint) | Enable the flag, or drop the call. This is configuration, not a transient: retrying cannot create the endpoint. | `/home/omega/.cache/docs/llamacpp-server.md` (custom error types; `--metrics` / `--slots` / `--no-slots` params) |
| `503` (health, model loading) | Service Unavailable — `GET /health` answers HTTP 503 with `{"error": {"code": 503, "message": "Loading model", "type": "unavailable_error"}}` while "the model is still being loaded". | Error (TRANSIENT OVERLOAD — load in progress) | Poll `/health` until 200, or retry after a brief wait; no `Retry-After` is documented, so the poll interval is the caller's choice. | `/home/omega/.cache/docs/llamacpp-server.md` (GET /health response format) |
| `503` (no slot) | Service Unavailable — the slots endpoint itself: "If query param `?fail_on_no_slot=1` is set, this endpoint will respond with status code 503 if there is no available slots." Slots are the server's concurrency units (`-np/--parallel`, default -1 = auto). | Error (TRANSIENT OVERLOAD — all parallel slots busy) | Retry with backoff, or raise `-np` to widen the slot pool. `?fail_on_no_slot=1` is the documented capacity probe; without the flag the endpoint answers 200 with the slot state. | `/home/omega/.cache/docs/llamacpp-server.md` (GET /slots) |

## Not established

- **A documented `404` for an unknown model** (single-model or router mode), a `429` of any kind, `413`, `408`, or any authentication status when no key is configured**.** The README documents no 404/429/413 path; with no key configured there is no documented rejection code at all. Checked: the whole of `/home/omega/.cache/docs/llamacpp-server.md` (grep for status codes: only 200/400/401/501/503 appear).
- **The verbatim 400 body for malformed JSON or missing fields** (the OAI-shaped envelope is documented by reference to the OpenAI OpenAPI spec; only the grammar case prints a literal body). Checked: the "API errors" section.
- **Behaviour when the router cannot load a model** (e.g. a broken GGUF or an undownloaded `-hf` model): the docs say a failed measurement is retried after a successful load, but the HTTP result a caller sees during the gap is not printed. Checked: "Memory-based unloading" section.
- **Any live capture.** No llama-server was run from this host during this pass; the README records the 2026-12-13 doc verification and the folder rests on it. Checked: nothing was listening on the documented port during this pass.

Fill from the platform's own documentation and from live responses. Cite the
source for each row; an uncited row is a guess, and a guess is what this folder
exists to prevent.